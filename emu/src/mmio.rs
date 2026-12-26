use chrono::{Datelike, Local, NaiveDateTime, Timelike};
use std::collections::{HashMap, VecDeque};

/// Simulated watch sensors & actuator state for custom OS / GPS / health playground testing.
#[derive(Debug, Clone)]
pub struct SensorState {
    pub hr_bpm: u8,
    pub spo2_pct: u8,
    pub steps: u32,
    pub temp_c: f32,
    pub backlight_pct: u8,
    pub motor_on: bool,
    pub wdt_kicks: u64,
    pub nmea_rx: VecDeque<u8>,
}

impl Default for SensorState {
    fn default() -> Self {
        Self {
            hr_bpm: 72,
            spo2_pct: 98,
            steps: 0,
            temp_c: 36.6,
            backlight_pct: 80,
            motor_on: false,
            wdt_kicks: 0,
            nmea_rx: VecDeque::new(),
        }
    }
}

impl SensorState {
    /// Queues a checksummed `$GPGGA` NMEA sentence into the virtual GNSS UART RX buffer.
    pub fn push_nmea_gga(&mut self, lat_deg: f64, lon_deg: f64, sats: u8) {
        let ns = if lat_deg >= 0.0 { 'N' } else { 'S' };
        let ew = if lon_deg >= 0.0 { 'E' } else { 'W' };
        let la = lat_deg.abs();
        let lo = lon_deg.abs();
        let la_d = la.floor() as u32;
        let la_m = (la - la_d as f64) * 60.0;
        let lo_d = lo.floor() as u32;
        let lo_m = (lo - lo_d as f64) * 60.0;
        let body = format!(
            "GPGGA,120000.00,{la_d:02}{la_m:07.4},{ns},{lo_d:03}{lo_m:07.4},{ew},1,{sats:02},0.9,10.0,M,0.0,M,,"
        );
        let cs = body.bytes().fold(0u8, |a, b| a ^ b);
        let line = format!("${body}*{cs:02X}\r\n");
        self.nmea_rx.extend(line.bytes());
    }

    pub fn pop_nmea_byte(&mut self) -> Option<u8> {
        self.nmea_rx.pop_front()
    }
}

#[derive(Debug, Clone)]
pub struct MmioAccess {
    pub is_write: bool,
    pub pc: u64,
    pub addr: u64,
    pub size: usize,
    pub value: u64,
}

#[derive(Debug, Default)]
pub struct MmioState {
    pub regs: HashMap<u64, u64>,
    pub overrides: HashMap<u64, u64>,
    pub read_counts: HashMap<u64, usize>,
    pub write_counts: HashMap<u64, usize>,
    pub total_reads: usize,
    pub auto_unblock: bool,
    pub pendsv_pending: bool,
    pub pmuadc_irq_pending: bool,
    pub timer0_irq_pending: bool,
    pub de_irq_pending: bool,
    pub lcdc_irq_pending: bool,
    pub sdma2_irq_pending: bool,
    pub i2c0_irq_pending: bool,
    pub i2c1_irq_pending: bool,
    pub gpio_irq_pending: bool,
    pub btc_irq_pending: bool,
    /// Virtual BT mailbox HCI command trigger `(cmd_addr, cmd_len)` from `0x4000_3020/3024`.
    pub btc_hci_trigger: Option<(u32, u32)>,
    pub btc_hci_evt_addr: u32,
    pub dma0_irq_pending: Option<u32>,
    pub dma0_spi_trigger: Option<(u32, u32, u32)>,
    pub spi2_reg: u8,
    pub vglite_submits: usize,
    /// Last VGLite command buffer trigger `(psram_addr, qword_count)` from `0x4007_0500/0504`.
    pub vglite_cmd_trigger: Option<(u32, u32)>,
    /// Verified `DAC_0` (`0x4005_c000`) enable, FIFO state & bounded PCM sample ring sink.
    pub dac_enabled: bool,
    pub dac_fifo_enabled: bool,
    pub dac_pcm_samples: usize,
    pub dac_pcm_ring: VecDeque<u32>,
    i2c_xfer_rem: [u32; 2],
    i2c_tx_phase: [u8; 2],
    i2c_slave_addr: [u8; 2],
    i2c_reg: [u8; 2],
    i2c_is_read: [bool; 2],
    pub touch_x: u16,
    pub touch_y: u16,
    pub touch_pressed: bool,
    pub sdma2_trigger: Option<(u32, u32, u32, u32)>,
    pub de_wb_trigger: Option<(u64, u32, u32, u32, u32, u32)>,
    /// ATS3085S DE path/writeback fill trigger (`0x4006_c400` bit 31): `(dst, stride, size, rgb565)`.
    pub de_fill_trigger: Option<(u64, u32, u32, u32)>,
    pub vtor: u64,
    pub nvic_iser0: u32,
    pub nvic_iser1: u32,
    pub fb_addr: Option<u64>,
    pub fb_frame_count: usize,
    pub psram_fb_addr: Option<u64>,
    pub psram_fb_seq: usize,
    /// Tracked `(surface_ptr, fb_data_ptr)` pairs from `surface_get_draw_buf` for real
    /// multi-view `view_cache` screen compositing (avoids showing offscreen preload buffers).
    pub view_surfaces: Vec<(u64, u64)>,
    /// Active `plate_dial_ctx*` captured when the watchface initializes (for live 1s hand ticks).
    pub plate_dial_ctx: Option<u64>,
    pub rtc_override: Option<NaiveDateTime>,
    pub battery_pct: u8,
    pub sensors: SensorState,
    poll_counts: HashMap<(u64, u64), usize>,
    timer_ticks: u64,
    pub auto_events: Vec<String>,
    pub recent: Vec<MmioAccess>,
}

const MAX_RECENT: usize = 64;
const MAX_AUTO_EVENTS: usize = 64;

impl MmioState {
    pub fn new() -> Self {
        let mut regs = HashMap::new();
        // Initialize Actions RTC (0x4000_c000) enabled with the host's real local clock
        // so unmodified firmware displays current time & weekday instead of resetting to 2016-12-31.
        let now = Local::now();
        let ymd = (((now.year() % 100) as u64) << 16) | ((now.month() as u64) << 8) | (now.day() as u64);
        let hms = ((now.hour() as u64) << 16) | ((now.minute() as u64) << 8) | (now.second() as u64);
        let ms10 = (now.nanosecond() / 10_000_000) as u64;
        regs.insert(0x4000_c000, 0x10);
        regs.insert(0x4000_c014, ms10);
        regs.insert(0x4000_c018, hms);
        regs.insert(0x4000_c01c, ymd);
        Self {
            regs,
            auto_unblock: true,
            vtor: crate::ota::VTOR_ADDR,
            battery_pct: 78,
            ..Default::default()
        }
    }

    /// Virtual I2C slave responses for the Zeblaze Btalk 3 GPS attached sensors:
    /// - I2C_0 @ 0x15: CST816T touch controller (CHIP_ID = 0xB5, live touch regs 0x02..0x06)
    /// - I2C_1 @ 0x18/0x19: LIS2DH12 accelerometer (WHO_AM_I = 0x33, resting flat +1g on Z)
    /// - I2C_1 @ 0x44: HX3918/HX3690L PPG sensor (chip ID = 0x27)
    fn read_virtual_i2c_slave(&self, bus: usize, slave: u8, reg: u8) -> u8 {
        match (bus, slave, reg) {
            // CST816T touch controller on I2C_0 (0x15)
            (0, 0x15, 0x01) => 0x00, // gesture ID
            (0, 0x15, 0x02) => u8::from(self.touch_pressed),
            (0, 0x15, 0x03) => ((self.touch_x >> 8) as u8 & 0x0f) | if self.touch_pressed { 0x80 } else { 0x40 },
            (0, 0x15, 0x04) => (self.touch_x & 0xff) as u8,
            (0, 0x15, 0x05) => (self.touch_y >> 8) as u8 & 0x0f,
            (0, 0x15, 0x06) => (self.touch_y & 0xff) as u8,
            (0, 0x15, 0xa7) => 0xb5, // CST816T CHIP_ID
            (0, 0x15, 0xa9) => 0x01, // FW version
            // LIS2DH12 accelerometer on I2C_1 (0x18 / 0x19)
            (1, 0x18 | 0x19, 0x0f) => 0x33, // WHO_AM_I
            (1, 0x18 | 0x19, 0x28..=0x2b) => 0x00, // X/Y = 0g
            (1, 0x18 | 0x19, 0x2c) => 0x00, // Z_L
            (1, 0x18 | 0x19, 0x2d) => 0x40, // Z_H (+1g @ ±2g scale)
            // HX3918 / HX3690L PPG on I2C_1 (0x44)
            (1, 0x44, 0x00) => 0x27,
            (1, 0x44, 0x02) => self.sensors.hr_bpm,
            (1, 0x44, 0x03) => self.sensors.spo2_pct,
            _ => 0x00,
        }
    }

    pub fn advance_timer(&mut self, delta: u64) {
        self.timer_ticks = self.timer_ticks.wrapping_add(delta);
    }

    /// Drains `dac_pcm_ring` into a standard 44-byte RIFF/WAVE 16-bit stereo PCM buffer
    /// (low 16 bits = left sample, high 16 bits = right sample).
    pub fn drain_dac_pcm_wav_bytes(&mut self, sample_rate: u32) -> Vec<u8> {
        let frames = self.dac_pcm_ring.len();
        let data_bytes = (frames * 4) as u32;
        let channels: u16 = 2;
        let bits_per_sample: u16 = 16;
        let block_align: u16 = channels * (bits_per_sample / 8);
        let byte_rate: u32 = sample_rate.saturating_mul(block_align as u32);
        let mut out = Vec::with_capacity(44 + data_bytes as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36u32 + data_bytes).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
        out.extend_from_slice(&1u16.to_le_bytes());  // audio format = PCM
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&bits_per_sample.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());
        while let Some(word) = self.dac_pcm_ring.pop_front() {
            out.extend_from_slice(&word.to_le_bytes());
        }
        out
    }

    /// Streams queued `DAC_0` stereo 16-bit little-endian PCM words directly into any writer
    /// (file, pipe, or live host audio sink) and returns the number of frames written.
    pub fn stream_dac_pcm_to_writer<W: std::io::Write>(&mut self, w: &mut W) -> std::io::Result<usize> {
        let mut frames = 0usize;
        while let Some(word) = self.dac_pcm_ring.pop_front() {
            w.write_all(&word.to_le_bytes())?;
            frames += 1;
        }
        w.flush()?;
        Ok(frames)
    }

    /// Spawns a persistent host audio player (`pw-cat`/`paplay`/`aplay`) accepting raw
    /// stereo 16-bit little-endian PCM on stdin for continuous live streaming.
    pub fn spawn_host_audio_sink(sample_rate: u32) -> Option<(&'static str, std::process::Child)> {
        use std::process::{Command, Stdio};
        let candidates: [(&'static str, Vec<String>); 3] = [
            (
                "pw-cat",
                vec![
                    "--playback".into(),
                    "--format=s16".into(),
                    "--channels=2".into(),
                    format!("--rate={sample_rate}"),
                    "-".into(),
                ],
            ),
            (
                "paplay",
                vec![
                    "--raw".into(),
                    "--format=s16le".into(),
                    "--channels=2".into(),
                    format!("--rate={sample_rate}"),
                ],
            ),
            (
                "aplay",
                vec![
                    "-q".into(),
                    "-f".into(),
                    "S16_LE".into(),
                    "-c".into(),
                    "2".into(),
                    "-r".into(),
                    sample_rate.to_string(),
                    "-t".into(),
                    "raw".into(),
                    "-".into(),
                ],
            ),
        ];
        for (bin, args) in &candidates {
            if let Ok(child) = Command::new(bin)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                return Some((bin, child));
            }
        }
        None
    }

    /// Attempts to play queued `DAC_0` stereo PCM16LE audio live via `pw-cat`, `paplay`, or `aplay`.
    /// Returns the name of the host player used and frames streamed.
    pub fn play_dac_pcm_live(&mut self, sample_rate: u32) -> std::io::Result<(&'static str, usize)> {
        if let Some((bin, mut child)) = Self::spawn_host_audio_sink(sample_rate) {
            let mut frames = 0usize;
            if let Some(mut stdin) = child.stdin.take() {
                frames = self.stream_dac_pcm_to_writer(&mut stdin)?;
            }
            let _ = child.wait();
            return Ok((bin, frames));
        }
        Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no host audio player found (tried pw-cat, paplay, aplay)",
        ))
    }

    #[inline]
    pub fn any_irq_pending(&self) -> bool {
        self.pendsv_pending
            || self.sdma2_irq_pending
            || self.de_irq_pending
            || self.lcdc_irq_pending
            || self.dma0_irq_pending.is_some()
            || self.i2c0_irq_pending
            || self.i2c1_irq_pending
            || self.gpio_irq_pending
            || self.btc_irq_pending
            || self.pmuadc_irq_pending
            || self.timer0_irq_pending
    }

    /// Latches a GPIO interrupt pending bit (`grp`: 0=GPIOA, 1=GPIOB, 2=GPIOC) and raises
    /// `gpio_acts_isr` (`IRQ 37`, `exc 53`).
    pub fn trigger_gpio_irq(&mut self, grp: usize, pin: u32) {
        if grp <= 2 && pin < 32 {
            let pd_addr = 0x4006_8240 + (grp as u64) * 4;
            let cur = self.regs.get(&pd_addr).copied().unwrap_or(0);
            self.regs.insert(pd_addr, cur | (1u64 << pin));
            self.gpio_irq_pending = true;
        }
    }

    pub fn read(&mut self, pc: u64, addr: u64, size: usize) -> u64 {
        let val = if let Some(&ov) = self.overrides.get(&addr) {
            ov
        } else {
            let base = match addr {
                0x4000_0100 => self.regs.get(&addr).copied().unwrap_or(0) | 0x1000_0000,
                0x4007_0004 => 0x7fff_ffff, // VGLite GPU HW_IDLE = all engines idle
                0x4007_0010 => {
                    // VGLite VG_INTR_ACK: read-to-clear event complete flag (set on 0x4007_0504 submit).
                    let cur = self.regs.get(&0x4007_0010).copied().unwrap_or(0);
                    self.regs.insert(0x4007_0010, 0);
                    cur
                }
                0x4000_4208 => self.regs.get(&0x4000_4208).copied().unwrap_or(0),
                0x4000_4214 => {
                    // PMUADC BATADC_DATA (14-bit): scale battery_pct (0..=100) across 3400..=4200 mV
                    // (centered around ~0x0c00 at typical charge).
                    let mv = 3400u32 + (self.battery_pct.min(100) as u32) * 8;
                    ((mv * 0x0c00) / 3800) as u64 & 0x3fff
                }
                0x4000_420c..=0x4000_4210 | 0x4000_4218..=0x4000_423c => 0x0c00,
                0x4003_0004 => 0x0000_0010, // SPI_2 STA: TX_EMPTY=1, TX_FULL=0, RX_EMPTY=0, BUSY=0
                0x4003_000c => 0x0000_0033, // SPI_2 RXDAT: virtual LIS2DH12 WHO_AM_I (0x33)
                0x4004_4014 | 0x4004_8014 => {
                    // I2C_RXDAT: serve virtual slave register byte and auto-increment register ptr.
                    let idx = if addr >= 0x4004_8000 { 1 } else { 0 };
                    self.i2c_xfer_rem[idx] = self.i2c_xfer_rem[idx].saturating_sub(1);
                    let slave = self.i2c_slave_addr[idx];
                    let reg = self.i2c_reg[idx];
                    self.i2c_reg[idx] = reg.wrapping_add(1);
                    self.read_virtual_i2c_slave(idx, slave, reg) as u64
                }
                0x4004_401c | 0x4004_801c => {
                    // I2C_FIFOCTL: TX/RX FIFO reset bits (0x06) are self-clearing.
                    self.regs.get(&addr).copied().unwrap_or(0) & !0x06
                }
                0x4004_4020 | 0x4004_8020 => {
                    // I2C_FIFOSTAT: ACKed transfer (NACK bit 1 = 0, TX_FULL bit 5 = 0).
                    // Set TC (bit 0) once remaining bytes reach 0; set RX_EMPTY (bit 2) when no RX bytes remain.
                    let idx = if addr >= 0x4004_8000 { 1 } else { 0 };
                    if self.i2c_xfer_rem[idx] == 0 {
                        if self.i2c_is_read[idx] { 0x05 } else { 0x01 }
                    } else {
                        0x00
                    }
                }
                0x4006_8230..=0x4006_8238 => {
                    // GPIO_A/B/C IDATA: default pulled-up high; GPIOB pin 31 (TP_INT) active-low.
                    let base = self.regs.get(&addr).copied().unwrap_or(0xffff_ffff);
                    if addr == 0x4006_8234 && self.touch_pressed {
                        base & !(1u64 << 31)
                    } else {
                        base
                    }
                }
                0x4006_8240..=0x4006_8248 => self.regs.get(&addr).copied().unwrap_or(0),
                0x4005_c008 => 0x0000_0010,
                // Virtual GNSS UART_1 RX data & status (serves queued $GPGGA NMEA bytes)
                0x4003_c008 => self.sensors.pop_nmea_byte().unwrap_or(0) as u64,
                0x4003_c00c => if self.sensors.nmea_rx.is_empty() { 0x10 } else { 0x00 },
                0x4000_c014 | 0x4000_c018 | 0x4000_c01c => {
                    // Actions RTC (0x4000_c000): serve deterministic override (for tests) or live host local clock.
                    let now = self.rtc_override.unwrap_or_else(|| Local::now().naive_local());
                    match addr {
                        0x4000_c014 => (now.and_utc().timestamp_subsec_nanos() / 10_000_000) as u64,
                        0x4000_c018 => {
                            ((now.hour() as u64) << 16)
                                | ((now.minute() as u64) << 8)
                                | (now.second() as u64)
                        }
                        _ => {
                            (((now.year() % 100) as u64) << 16)
                                | ((now.month() as u64) << 8)
                                | (now.day() as u64)
                        }
                    }
                }
                0x4000_c108 | 0x4000_c128 | 0x4000_c148 => {
                    self.timer_ticks = self.timer_ticks.wrapping_add(64);
                    self.regs
                        .get(&addr)
                        .copied()
                        .unwrap_or(0)
                        .wrapping_add(self.timer_ticks)
                        & 0xffff_ffff
                }
                0x4000_c000..=0x4000_cfff => self.regs.get(&addr).copied().unwrap_or(0),
                0xe000_e010 => self.regs.get(&addr).copied().unwrap_or(0) | 0x0001_0000,
                0xe000_e018 => {
                    self.timer_ticks = self.timer_ticks.wrapping_add(64);
                    0x00ff_ffffu64.wrapping_sub(self.timer_ticks & 0x00ff_ffff)
                }
                0xe000_ed90 => 0x0000_0800,
                _ => self.regs.get(&addr).copied().unwrap_or(0),
            };

            if self.auto_unblock
                && !(0x4000_c000..=0x4000_cfff).contains(&addr)
                && !(0x4004_4000..=0x4004_8fff).contains(&addr)
                && !(0x4006_8000..=0x4006_8fff).contains(&addr)
                && addr != 0x4003_c008
                && !(addr == 0x4003_c00c && !self.sensors.nmea_rx.is_empty())
            {
                let cnt = {
                    let e = self.poll_counts.entry((pc, addr)).or_insert(0);
                    *e += 1;
                    *e
                };

                if cnt == 16 && self.auto_events.len() < MAX_AUTO_EVENTS {
                    self.auto_events.push(format!(
                        "[MMIO-AUTO] Unblocking poll @ pc=0x{pc:08x} addr=0x{addr:08x} ({})",
                        describe_addr(addr)
                    ));
                }

                if cnt >= 16 {
                    let phase = ((cnt - 16) / 4) % 38;
                    match phase {
                        0 => 0xffff_ffff,
                        1 => 0x0000_0000,
                        2 => (!base) & 0xffff_ffff,
                        3 => base.wrapping_add((cnt as u64) << 8),
                        4 => base | 0x0000_0001,
                        5 => base & !0x0000_0001,
                        p => 1u64 << (p - 6),
                    }
                } else {
                    base
                }
            } else {
                base
            }
        };
        *self.read_counts.entry(addr).or_insert(0) += 1;
        self.total_reads += 1;
        if self.recent.len() >= MAX_RECENT {
            self.recent.remove(0);
        }
        self.recent.push(MmioAccess {
            is_write: false,
            pc,
            addr,
            size,
            value: val,
        });
        val
    }

    pub fn write(&mut self, pc: u64, addr: u64, size: usize, value: u64) {
        if addr == 0x4000_4208
            || addr == 0x4000_301c
            || addr == 0x4001_c000
            || addr == 0x4006_c30c
            || addr == 0x4006_4048
            || addr == 0x4007_8004
            || addr == 0x4004_4008
            || addr == 0x4004_8008
            || (0x4006_8240..=0x4006_8248).contains(&addr)
        {
            let cur = self.regs.get(&addr).copied().unwrap_or(0);
            self.regs.insert(addr, cur & !value);
        } else {
            self.regs.insert(addr, value);
        }
        if addr == 0x4004_4010 || addr == 0x4004_8010 {
            // I2C_TXDAT: consume one byte; byte 0 = (addr7 << 1) | rw, byte 1 = register offset.
            let idx = if addr >= 0x4004_8000 { 1 } else { 0 };
            self.i2c_xfer_rem[idx] = self.i2c_xfer_rem[idx].saturating_sub(1);
            let b = (value & 0xff) as u8;
            match self.i2c_tx_phase[idx] {
                0 => {
                    self.i2c_slave_addr[idx] = b >> 1;
                    self.i2c_is_read[idx] = (b & 1) != 0;
                    self.i2c_tx_phase[idx] = 1;
                }
                1 => {
                    self.i2c_reg[idx] = b;
                    self.i2c_tx_phase[idx] = 2;
                }
                _ => {
                    self.i2c_reg[idx] = self.i2c_reg[idx].wrapping_add(1);
                }
            }
        } else if addr == 0x4004_401c || addr == 0x4004_801c {
            // I2C_FIFOCTL reset bits (0x06) clear immediately once reset finishes.
            self.regs.insert(addr, value & !0x06);
            if (value & 0x06) != 0 {
                let idx = if addr >= 0x4004_8000 { 1 } else { 0 };
                self.i2c_xfer_rem[idx] = 0;
                self.i2c_tx_phase[idx] = 0;
                self.i2c_is_read[idx] = false;
            }
        } else if addr == 0x4004_4018 && value != 0 {
            // I2C_0 CMD: for RX, queue DATCNT (+0x24) bytes; for TX, drain FIFO immediately so TC=1.
            let cnt = self.regs.get(&0x4004_4024).copied().unwrap_or(0) as u32;
            self.i2c_xfer_rem[0] = if self.i2c_is_read[0] { cnt } else { 0 };
            // Reset TX phase on START (bit 0) or RESTART (bit 1) when not continuing a write-then-read.
            if (value & 0x01) != 0 && (value & 0x02) == 0 {
                self.i2c_tx_phase[0] = 0;
            }
            let cur = self.regs.get(&0x4004_4008).copied().unwrap_or(0);
            self.regs.insert(0x4004_4008, cur | 0x04);
            self.i2c0_irq_pending = true;
        } else if addr == 0x4004_8018 && value != 0 {
            // I2C_1 CMD: for RX, queue DATCNT (+0x24) bytes; for TX, drain FIFO immediately so TC=1.
            let cnt = self.regs.get(&0x4004_8024).copied().unwrap_or(0) as u32;
            self.i2c_xfer_rem[1] = if self.i2c_is_read[1] { cnt } else { 0 };
            if (value & 0x01) != 0 && (value & 0x02) == 0 {
                self.i2c_tx_phase[1] = 0;
            }
            let cur = self.regs.get(&0x4004_8008).copied().unwrap_or(0);
            self.regs.insert(0x4004_8008, cur | 0x04);
            self.i2c1_irq_pending = true;
        } else if addr == 0x4001_8004 {
            // Actions CACHE_OP_CTL: bit 0 (START/BUSY) self-clears immediately once the
            // cache invalidate/writeback finishes (avoids spinning in 0x100c_458a).
            self.regs.insert(addr, value & !1);
        } else if addr == 0x4000_c200 && (value & 1) != 0 {
            // Watchdog kick register (tracks liveness for custom OS testing).
            self.sensors.wdt_kicks = self.sensors.wdt_kicks.wrapping_add(1);
            self.regs.insert(addr, value & !1);
        } else if (0x4006_0000..=0x4006_03ff).contains(&addr) {
            // Actions PWM controller (0x4006_0000, stride 0x100 per channel, 4 channels).
            // ch 0 -> backlight duty %, ch 1 -> vibration motor enable.
            self.regs.insert(addr, value);
            let ch = (addr - 0x4006_0000) >> 8;
            let base = 0x4006_0000 + (ch << 8);
            let ctl = self.regs.get(&base).copied().unwrap_or(0);
            let high = self.regs.get(&(base + 0x0c)).copied().unwrap_or(0);
            let low = self.regs.get(&(base + 0x10)).copied().unwrap_or(0);
            if ch == 0 {
                if (ctl & 1) == 0 {
                    self.sensors.backlight_pct = 0;
                } else if high + low > 0 {
                    self.sensors.backlight_pct = ((high * 100) / (high + low)).min(100) as u8;
                }
            } else if ch == 1 {
                self.sensors.motor_on = (ctl & 1) != 0;
            }
        } else if (0x4001_c104..=0x4001_ca04).contains(&addr)
            && ((addr - 0x4001_c104) % 0x100) == 0
            && (value & 1) != 0
        {
            // Actions DMA_0 (0x4001_c000): channel ch = (addr - 0x4001_c104) / 0x100.
            // Completes SPI_2 (0x4003_0008/0x4003_000c) transfers immediately, latches DMA_IP (bit ch),
            // and pends IRQ 27 + ch (exc 43 + ch) when enabled in DMA_IE (0x4001_c004).
            let ch = ((addr - 0x4001_c104) / 0x100) as u32;
            let ch_base = 0x4001_c100 + (ch as u64) * 0x100;
            let src = self.regs.get(&(ch_base + 0x08)).copied().unwrap_or(0) as u32;
            let dst = self.regs.get(&(ch_base + 0x10)).copied().unwrap_or(0) as u32;
            let bc = self.regs.get(&(ch_base + 0x18)).copied().unwrap_or(0) as u32;
            self.regs.insert(addr, 0);
            if src == 0x4003_000c || dst == 0x4003_0008 {
                self.dma0_spi_trigger = Some((src, dst, bc));
            }
            let ip = self.regs.get(&0x4001_c000).copied().unwrap_or(0);
            let ie = self.regs.get(&0x4001_c004).copied().unwrap_or(0);
            let bit = 1u64 << ch;
            self.regs.insert(0x4001_c000, ip | bit);
            if (ie & bit) != 0 {
                self.dma0_irq_pending = Some(27 + ch);
            }
        }
        if addr == 0x4000_3010 && value == 1 {
            // BTC_RESET (0x4000_3010): releasing BT CPU from reset (0 -> 1) latches BTC_IP
            // (0x4000_301c bit 0) and pends mailbox IRQ 50 (exc 66).
            let cur = self.regs.get(&0x4000_301c).copied().unwrap_or(0);
            self.regs.insert(0x4000_301c, cur | 0x01);
            self.btc_irq_pending = true;
        } else if addr == 0x4000_3024 && value > 0 {
            // Virtual BT mailbox HCI trigger (0x4000_3020 = cmd_addr, 0x4000_3024 = cmd_len,
            // 0x4000_3028 = optional evt_addr) wired to `krono-bt-cpu`.
            let cmd_addr = self.regs.get(&0x4000_3020).copied().unwrap_or(0) as u32;
            let len = (value as u32).min(260);
            if cmd_addr != 0 && len >= 3 {
                self.btc_hci_trigger = Some((cmd_addr, len));
            }
            self.regs.insert(addr, value);
        } else if addr == 0x4000_3028 {
            self.btc_hci_evt_addr = value as u32;
            self.regs.insert(addr, value);
        }
        if addr == 0x4000_4204 && value != 0 {
            self.pmuadc_irq_pending = true;
            self.regs.insert(0x4000_4208, value);
        } else if addr == 0x4000_4200 && (value & 0x0fff) != 0 {
            // Complete newly enabled PMUADC channels (including temp ch3 = 0x08) immediately
            // when their interrupt mask bits are enabled in PMUADC_INTMASK (0x4000_4204).
            let mask = self.regs.get(&0x4000_4204).copied().unwrap_or(0) & value & 0x0fff;
            if mask != 0 {
                let cur = self.regs.get(&0x4000_4208).copied().unwrap_or(0);
                self.regs.insert(0x4000_4208, cur | mask);
                self.pmuadc_irq_pending = true;
            }
        }
        if addr == 0xe000_ed08 {
            self.vtor = value & 0xffff_ff80;
        } else if addr == 0xe000_ed04 {
            if (value & (1 << 28)) != 0 {
                self.pendsv_pending = true;
            } else if (value & (1 << 27)) != 0 {
                self.pendsv_pending = false;
            }
            // Write-only PENDSVCLR/PENDSVSET bits never stick in ICSR reads
            self.regs.insert(addr, if self.pendsv_pending { 1 << 28 } else { 0 });
        } else if addr == 0xe000_e100 {
            self.nvic_iser0 |= value as u32;
        } else if addr == 0xe000_e104 {
            self.nvic_iser1 |= value as u32;
        } else if addr == 0xe000_e180 {
            self.nvic_iser0 &= !(value as u32);
        } else if addr == 0xe000_e184 {
            self.nvic_iser1 &= !(value as u32);
        } else if addr == 0x4005_c000 {
            // Actions DAC_0 DIGCTL: bit 0 enables DAC audio output.
            self.dac_enabled = (value & 1) != 0;
            self.regs.insert(addr, value);
        } else if addr == 0x4005_c004 {
            // Actions DAC_0 FIFOCTL: bits [1:0] enable audio FIFOs.
            self.dac_fifo_enabled = (value & 3) != 0;
            self.regs.insert(addr, value);
        } else if addr == 0x4005_c00c || addr == 0x4005_c010 {
            // Actions DAC_0 DAT_FIFO0 / DAT_FIFO1: capture PCM sample words into bounded ring sink.
            if self.dac_enabled && self.dac_fifo_enabled {
                if self.dac_pcm_ring.len() >= 4096 {
                    self.dac_pcm_ring.pop_front();
                }
                self.dac_pcm_ring.push_back(value as u32);
                self.dac_pcm_samples += 1;
            }
            self.regs.insert(addr, value);
        } else if addr == 0x4007_0000 {
            // VGLite VG_HW_CONTROL: bit 9 (0x200) is soft-reset, self-clears immediately.
            self.regs.insert(addr, value & !0x200);
        } else if addr == 0x4007_0504 && value != 0 {
            // VGLite VG_CMD_BUFFER_CTRL (0x4007_0500 = addr, 0x4007_0504 = 64-bit word count/start):
            // record submission and latch EVENT_COMPLETE (bit 0) on VG_INTR_ACK (0x4007_0010).
            let cmd_addr = self.regs.get(&0x4007_0500).copied().unwrap_or(0) as u32;
            self.vglite_submits += 1;
            self.vglite_cmd_trigger = Some((cmd_addr, value as u32));
            let cur = self.regs.get(&0x4007_0010).copied().unwrap_or(0);
            self.regs.insert(0x4007_0010, cur | 0x01);
        } else if addr == 0x4006_c400 && (value & 0x8000_0000) != 0 {
            // Actions DE PATH_FILL / WB_FILL (cmd type 7, used when dst/stride isn't 4-byte aligned
            // or width is odd — e.g. 429px/439px notification scroll bands and 400px card bodies).
            let dst_addr = self.regs.get(&0x4006_c410).copied().unwrap_or(0);
            let dst_stride = self.regs.get(&0x4006_c414).copied().unwrap_or(0) as u32;
            let size = self.regs.get(&0x4006_c404).copied().unwrap_or(0) as u32;
            let color = self.regs.get(&0x4006_c438).copied().unwrap_or(0) as u32;
            if dst_addr != 0 && size != 0 {
                self.de_fill_trigger = Some((dst_addr, dst_stride, size, color));
            }
            // Clear start bit (bit 31) and raise completion/status bit 7 (W1C via 0x80) + IRQ 49.
            self.regs.insert(0x4006_c400, (value & !0x8000_0000) | 0x80);
            self.de_irq_pending = true;
        } else if addr == 0x4006_c01c && (value & 1) != 0 {
            // Actions DE (0x4006_c000) enable/start writeback
            let wb_addr = self.regs.get(&0x4006_c31c).copied().unwrap_or(0);
            let wb_stride = self.regs.get(&0x4006_c320).copied().unwrap_or(0) as u32;
            let fill_pos = self.regs.get(&0x4006_c324).copied().unwrap_or(0) as u32;
            let fill_size = self.regs.get(&0x4006_c328).copied().unwrap_or(0) as u32;
            let fill_color = self.regs.get(&0x4006_c32c).copied().unwrap_or(0) as u32;
            let ctl = self.regs.get(&0x4006_c000).copied().unwrap_or(0) as u32;
            if wb_addr != 0 {
                let changed = self.fb_addr != Some(wb_addr);
                self.fb_addr = Some(wb_addr);
                self.fb_frame_count += 1;
                self.de_wb_trigger = Some((wb_addr, wb_stride, fill_pos, fill_size, fill_color, ctl));
                if (changed || self.fb_frame_count <= 5) && self.auto_events.len() < MAX_AUTO_EVENTS {
                    let l0 = self.regs.get(&0x4006_c108).copied().unwrap_or(0);
                    let l1 = self.regs.get(&0x4006_c208).copied().unwrap_or(0);
                    let l2 = self.regs.get(&0x4006_c708).copied().unwrap_or(0);
                    self.auto_events.push(format!(
                        "[DE] frame #{} wb=0x{wb_addr:08x} stride=0x{wb_stride:x} fill=0x{fill_size:x} col=0x{fill_color:08x} l0=0x{l0:08x} l1=0x{l1:08x} l2=0x{l2:08x}",
                        self.fb_frame_count
                    ));
                }
            }
            // Signal DE writeback complete (sta bit 31 = 0x8000_0000) and pend IRQ 49 (exc 65).
            self.regs.insert(0x4006_c30c, 0x8000_0000);
            self.de_irq_pending = true;
        } else if addr == 0x4007_8104 && (value & 1) != 0 {
            // LCDC_SDMA (0x4007_8100): transfer completes immediately -> clear START (0x4007_8104 = 0)
            // and raise LCDC transfer-complete IRQ 43 (bit 3 = 0x08 on 0x4006_4048, NOT TE bit 5).
            self.regs.insert(0x4007_8104, 0);
            let cur = self.regs.get(&0x4006_4048).copied().unwrap_or(0);
            self.regs.insert(0x4006_4048, cur | 0x08);
            self.lcdc_irq_pending = true;
        } else if addr == 0x4007_8204 && (value & 1) != 0 {
            // SDMA ch2 (dma2d_lite_acts @ 0x4007_8200): SADDR=0x4007_8208, DADDR=0x4007_8210, BC=0x4007_8218.
            let ctl = self.regs.get(&0x4007_8200).copied().unwrap_or(0) as u32;
            let src = self.regs.get(&0x4007_8208).copied().unwrap_or(0) as u32;
            let dst = self.regs.get(&0x4007_8210).copied().unwrap_or(0) as u32;
            let len = self.regs.get(&0x4007_8218).copied().unwrap_or(0) as u32;
            self.regs.insert(0x4007_8204, 0);
            let cur = self.regs.get(&0x4007_8004).copied().unwrap_or(0);
            self.regs.insert(0x4007_8004, cur | 0x02);
            self.sdma2_trigger = Some((ctl, dst, src, len));
            self.sdma2_irq_pending = true;
        } else if addr == 0x4006_c31c && value != 0 {
            let changed = self.fb_addr != Some(value);
            self.fb_addr = Some(value);
            if changed && self.auto_events.len() < MAX_AUTO_EVENTS {
                self.auto_events.push(format!(
                    "[DISP] DE wb_addr=0x{value:08x} @ mmio 0x{addr:08x}"
                ));
            }
        }
        if !self.poll_counts.is_empty() {
            self.poll_counts.retain(|k, _| k.1 != addr);
        }
        *self.write_counts.entry(addr).or_insert(0) += 1;
        if self.recent.len() >= MAX_RECENT {
            self.recent.remove(0);
        }
        self.recent.push(MmioAccess {
            is_write: true,
            pc,
            addr,
            size,
            value,
        });
    }

    pub fn top_reads(&self, n: usize) -> Vec<(u64, usize)> {
        let mut items: Vec<(u64, usize)> = self.read_counts.iter().map(|(&k, &v)| (k, v)).collect();
        items.sort_by(|a, b| b.1.cmp(&a.1));
        items.truncate(n);
        items
    }

    pub fn top_writes(&self, n: usize) -> Vec<(u64, usize)> {
        let mut items: Vec<(u64, usize)> = self.write_counts.iter().map(|(&k, &v)| (k, v)).collect();
        items.sort_by(|a, b| b.1.cmp(&a.1));
        items.truncate(n);
        items
    }
}

pub fn describe_addr(addr: u64) -> &'static str {
    match addr {
        0x4000_0000..=0x4000_0fff => "CMU/RMU (clocks/reset)",
        0x4000_1000..=0x4000_1fff => "CMU/CLK",
        0x4000_3000..=0x4000_3fff => "BT IPC/Reset",
        0x4000_4000..=0x4000_4fff => "PMU (power)",
        0x4000_c000..=0x4000_cfff => "WDT/Timers",
        0x4000_e000..=0x4000_efff => "UART/SPI/I2C",
        0x4000_f000..=0x4000_ffff => "SYS/IRQ Ctrl",
        0x4003_0000..=0x4003_0fff => "SPI_2 (sensors)",
        0x4004_4000..=0x4004_8fff => "I2C (i2c_acts)",
        0x4005_c000..=0x4005_cfff => "Audio (I2STX/DAC)",
        0x4006_0000..=0x4006_0fff => "PWM (4ch, stride 0x100)",
        0x4006_4000..=0x4006_4fff => "LCDC",
        0x4006_8000..=0x4006_8fff => "GPIO",
        0x4006_c000..=0x4006_cfff => "DE (Display Engine)",
        0x4007_0000..=0x4007_0fff => "VGLite GPU",
        0x4007_8000..=0x4007_8fff => "LCDC_SDMA",
        0x4008_0000..=0x4008_0fff => "DMA2D/GPU",
        0xe000_e010..=0xe000_e01f => "SysTick",
        0xe000_e100..=0xe000_e4ff => "NVIC",
        0xe000_ed00..=0xe000_ed8f => "SCB (VTOR/ICSR)",
        0xe000_0000..=0xe00f_ffff => "Cortex-M4 SCS",
        _ => "Actions MMIO",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtc_uses_override_and_live_clock() {
        let mut mm = MmioState::new();
        let fixed = chrono::NaiveDate::from_ymd_opt(2026, 12, 22)
            .and_then(|d| d.and_hms_opt(10, 15, 30))
            .unwrap();
        mm.rtc_override = Some(fixed);
        assert_eq!(mm.read(0, 0x4000_c018, 4), (10 << 16) | (15 << 8) | 30);
        assert_eq!(mm.read(0, 0x4000_c01c, 4), (26 << 16) | (12 << 8) | 22);
        mm.rtc_override = None;
        let ymd = mm.read(0, 0x4000_c01c, 4);
        assert!((ymd >> 16) >= 25, "expected real host year >= 2025, got {ymd:#x}");
    }

    #[test]
    fn pmuadc_batadc_scales_with_battery_pct() {
        let mut mm = MmioState::new();
        mm.auto_unblock = false;
        mm.battery_pct = 0;
        let low = mm.read(0, 0x4000_4214, 4);
        mm.battery_pct = 100;
        let high = mm.read(0, 0x4000_4214, 4);
        assert!(high > low && high <= 0x3fff, "low={low:#x} high={high:#x}");
    }

    #[test]
    fn i2c_fifo_state_machine_tracks_datcnt_and_tc() {
        let mut mm = MmioState::new();
        mm.auto_unblock = false;
        mm.write(0, 0x4004_401c, 4, 0x06); // FIFO reset self-clears
        assert_eq!(mm.read(0, 0x4004_401c, 4) & 0x06, 0);
        // TX drains immediately when CMD starts -> TC (bit 0) set.
        mm.write(0, 0x4004_4024, 4, 2); // DATCNT = 2
        mm.write(0, 0x4004_4010, 4, 0x2a); // slave 0x15 write
        mm.write(0, 0x4004_4010, 4, 0x01); // reg 0x01
        mm.write(0, 0x4004_4018, 4, 0x8f03); // CMD start
        assert!(mm.i2c0_irq_pending);
        assert_eq!(mm.read(0, 0x4004_4020, 4), 0x01); // TX TC set immediately
        // RX queues DATCNT bytes -> FIFOSTAT stays 0 until drained, then RX_EMPTY|TC (0x05).
        mm.i2c0_irq_pending = false;
        mm.write(0, 0x4004_401c, 4, 0x06); // FIFO reset between TX and RX messages (matches i2c_acts)
        mm.write(0, 0x4004_4024, 4, 2); // DATCNT = 2
        mm.write(0, 0x4004_4010, 4, 0x2b); // slave 0x15 read
        mm.write(0, 0x4004_4018, 4, 0x8f03); // CMD start
        assert!(mm.i2c0_irq_pending);
        assert_eq!(mm.read(0, 0x4004_4020, 4), 0x00);
        let _ = mm.read(0, 0x4004_4014, 4);
        assert_eq!(mm.read(0, 0x4004_4020, 4), 0x00);
        let _ = mm.read(0, 0x4004_4014, 4);
        assert_eq!(mm.read(0, 0x4004_4020, 4), 0x05); // RX_EMPTY | TC
    }

    #[test]
    fn gpio_irq_pd_w1c_and_idata_active_low_tp_int() {
        let mut mm = MmioState::new();
        assert_eq!(mm.read(0, 0x4006_8234, 4) & (1 << 31), 1 << 31);
        mm.touch_pressed = true;
        assert_eq!(mm.read(0, 0x4006_8234, 4) & (1 << 31), 0);
        mm.trigger_gpio_irq(1, 31);
        assert!(mm.gpio_irq_pending);
        assert_eq!(mm.read(0, 0x4006_8244, 4) & (1 << 31), 1 << 31);
        mm.write(0, 0x4006_8244, 4, 1 << 31); // W1C
        assert_eq!(mm.read(0, 0x4006_8244, 4) & (1 << 31), 0);
    }

    #[test]
    fn virtual_i2c_slaves_return_chip_ids_and_live_touch() {
        let mut mm = MmioState::new();
        mm.auto_unblock = false;
        mm.touch_x = 0x0123;
        mm.touch_y = 0x00ab;
        mm.touch_pressed = true;
        // CST816T CHIP_ID (0x15 reg 0xA7 -> 0xB5) on I2C_0
        mm.write(0, 0x4004_401c, 4, 0x06);
        mm.write(0, 0x4004_4018, 4, 0x01); // START
        mm.write(0, 0x4004_4010, 4, 0x15 << 1);
        mm.write(0, 0x4004_4010, 4, 0xa7);
        assert_eq!(mm.read(0, 0x4004_4014, 4), 0xb5);
        // Live touch coordinates (0x02..0x06)
        mm.write(0, 0x4004_4018, 4, 0x01);
        mm.write(0, 0x4004_4010, 4, 0x15 << 1);
        mm.write(0, 0x4004_4010, 4, 0x02);
        assert_eq!(mm.read(0, 0x4004_4014, 4), 0x01); // pressed
        assert_eq!(mm.read(0, 0x4004_4014, 4), 0x81); // X_H | down event
        assert_eq!(mm.read(0, 0x4004_4014, 4), 0x23); // X_L
        assert_eq!(mm.read(0, 0x4004_4014, 4), 0x00); // Y_H
        assert_eq!(mm.read(0, 0x4004_4014, 4), 0xab); // Y_L
        // LIS2DH12 WHO_AM_I (0x19 reg 0x0F -> 0x33) and Z_H (+1g) on I2C_1
        mm.write(0, 0x4004_801c, 4, 0x06);
        mm.write(0, 0x4004_8018, 4, 0x01);
        mm.write(0, 0x4004_8010, 4, 0x19 << 1);
        mm.write(0, 0x4004_8010, 4, 0x0f);
        assert_eq!(mm.read(0, 0x4004_8014, 4), 0x33);
        mm.write(0, 0x4004_8018, 4, 0x01);
        mm.write(0, 0x4004_8010, 4, 0x19 << 1);
        mm.write(0, 0x4004_8010, 4, 0x2d);
        assert_eq!(mm.read(0, 0x4004_8014, 4), 0x40);
        // HX3918 chip ID (0x44 reg 0x00 -> 0x27) on I2C_1
        mm.write(0, 0x4004_8018, 4, 0x01);
        mm.write(0, 0x4004_8010, 4, 0x44 << 1);
        mm.write(0, 0x4004_8010, 4, 0x00);
        assert_eq!(mm.read(0, 0x4004_8014, 4), 0x27);
    }

    #[test]
    fn pmuadc_ctl_completes_masked_temp_channel() {
        let mut mm = MmioState::new();
        mm.auto_unblock = false;
        mm.write(0, 0x4000_4204, 4, 0x08); // INTMASK ch3 (temp)
        mm.write(0, 0x4000_4208, 4, 0x08); // clear pending
        mm.pmuadc_irq_pending = false;
        mm.write(0, 0x4000_4200, 4, 0x08); // enable ch3 conversion
        assert!(mm.pmuadc_irq_pending);
        assert_eq!(mm.read(0, 0x4000_4208, 4) & 0x08, 0x08);
    }

    #[test]
    fn spi2_reports_ready_status_and_lis2dh12_whoami() {
        let mut mm = MmioState::new();
        mm.auto_unblock = false;
        assert_eq!(mm.read(0, 0x4003_0004, 4), 0x10); // TX_EMPTY=1, TX_FULL=0, RX_EMPTY=0, BUSY=0
        assert_eq!(mm.read(0, 0x4003_000c, 4), 0x33); // LIS2DH12 WHO_AM_I
    }

    #[test]
    fn dma0_completes_spi2_transfer_and_pends_channel_irq() {
        let mut mm = MmioState::new();
        mm.auto_unblock = false;
        // Enable DMA_0 ch 5 TC interrupt (IRQ = 27 + 5 = 32)
        mm.write(0, 0x4001_c004, 4, 1 << 5);
        mm.write(0, 0x4001_c608, 4, 0x4003_000c); // SADDR0 = SPI_2 RXDAT
        mm.write(0, 0x4001_c610, 4, 0x2ff7_8000); // DADDR0
        mm.write(0, 0x4001_c618, 4, 1); // BC = 1
        mm.write(0, 0x4001_c604, 4, 1); // START ch 5
        assert_eq!(mm.read(0, 0x4001_c604, 4), 0); // START self-clears
        assert_eq!(mm.dma0_irq_pending, Some(32));
        assert_eq!(mm.dma0_spi_trigger, Some((0x4003_000c, 0x2ff7_8000, 1)));
        assert_eq!(mm.read(0, 0x4001_c000, 4) & (1 << 5), 1 << 5);
        // W1C clears DMA_IP bit 5
        mm.write(0, 0x4001_c000, 4, 1 << 5);
        assert_eq!(mm.read(0, 0x4001_c000, 4) & (1 << 5), 0);
    }

    #[test]
    fn sensor_state_emits_valid_checksummed_gpgga_nmea() {
        let mut s = SensorState::default();
        assert_eq!(s.hr_bpm, 72);
        assert_eq!(s.spo2_pct, 98);
        s.push_nmea_gga(37.7749, -122.4194, 8);
        let mut bytes = Vec::new();
        while let Some(b) = s.pop_nmea_byte() {
            bytes.push(b);
        }
        let line = String::from_utf8(bytes).expect("ascii nmea");
        assert!(line.starts_with("$GPGGA,"));
        assert!(line.ends_with("\r\n"));
        let trimmed = line.trim();
        let (body, cs_hex) = trimmed[1..].split_once('*').expect("checksum");
        let computed = body.bytes().fold(0u8, |a, b| a ^ b);
        assert_eq!(u8::from_str_radix(cs_hex, 16).unwrap(), computed);
        assert!(body.contains(",N,") && body.contains(",W,"));

        // Verify UART_1 MMIO drains queued NMEA bytes, HX3918 exposes HR/SpO2, and WDT counts kicks.
        let mut mm = MmioState::new();
        mm.auto_unblock = false;
        mm.sensors.hr_bpm = 84;
        mm.sensors.spo2_pct = 99;
        assert_eq!(mm.read_virtual_i2c_slave(1, 0x44, 0x02), 84);
        assert_eq!(mm.read_virtual_i2c_slave(1, 0x44, 0x03), 99);
        assert_eq!(mm.read(0, 0x4003_c00c, 4), 0x10); // RX empty
        mm.sensors.push_nmea_gga(37.7749, -122.4194, 9);
        assert_eq!(mm.read(0, 0x4003_c00c, 4), 0x00); // data ready
        assert_eq!(mm.read(0, 0x4003_c008, 4), b'$' as u64);
        mm.write(0, 0x4000_c200, 4, 1);
        assert_eq!(mm.sensors.wdt_kicks, 1);
    }

    #[test]
    fn pwm_channels_drive_backlight_duty_and_motor_state() {
        let mut mm = MmioState::new();
        mm.auto_unblock = false;
        // ch 0 @ 0x4006_0000: high=30, low=70, enable=1 -> backlight 30%
        mm.write(0, 0x4006_000c, 4, 30);
        mm.write(0, 0x4006_0010, 4, 70);
        mm.write(0, 0x4006_0000, 4, 1);
        assert_eq!(mm.sensors.backlight_pct, 30);
        // Disable ch 0 -> 0%
        mm.write(0, 0x4006_0000, 4, 0);
        assert_eq!(mm.sensors.backlight_pct, 0);
        // ch 1 @ 0x4006_0100: motor on/off
        mm.write(0, 0x4006_0100, 4, 1);
        assert!(mm.sensors.motor_on);
        mm.write(0, 0x4006_0100, 4, 0);
        assert!(!mm.sensors.motor_on);
    }

    #[test]
    fn dac0_tracks_digctl_fifoctl_and_ready_status() {
        let mut mm = MmioState::new();
        mm.auto_unblock = false;
        assert_eq!(mm.read(0, 0x4005_c008, 4), 0x10); // TX FIFO ready
        assert!(!mm.dac_enabled && !mm.dac_fifo_enabled);
        mm.write(0, 0x4005_c000, 4, 0x0002_0001);
        mm.write(0, 0x4005_c004, 4, 0x03);
        assert!(mm.dac_enabled && mm.dac_fifo_enabled);
        mm.write(0, 0x4005_c00c, 4, 0x1234_5678);
        mm.write(0, 0x4005_c010, 4, 0x9abc_def0);
        assert_eq!(mm.dac_pcm_samples, 2);
        let wav = mm.drain_dac_pcm_wav_bytes(16_000);
        assert_eq!(wav.len(), 44 + 8);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 44);
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 8);
        assert_eq!(u32::from_le_bytes(wav[44..48].try_into().unwrap()), 0x1234_5678);
        assert_eq!(u32::from_le_bytes(wav[48..52].try_into().unwrap()), 0x9abc_def0);
        assert!(mm.dac_pcm_ring.is_empty());
        mm.write(0, 0x4005_c004, 4, 0x00);
        mm.write(0, 0x4005_c000, 4, 0x00);
        assert!(!mm.dac_enabled && !mm.dac_fifo_enabled);
        // Disabled writes must not enqueue PCM samples.
        mm.write(0, 0x4005_c00c, 4, 0xdead_beef);
        assert_eq!(mm.dac_pcm_samples, 2);

        // Verify raw PCM16LE streaming helper drains exact bytes.
        mm.write(0, 0x4005_c000, 4, 0x01);
        mm.write(0, 0x4005_c004, 4, 0x03);
        mm.write(0, 0x4005_c00c, 4, 0x0011_0022);
        mm.write(0, 0x4005_c010, 4, 0x0033_0044);
        let mut sink = Vec::new();
        let frames = mm.stream_dac_pcm_to_writer(&mut sink).expect("stream pcm");
        assert_eq!(frames, 2);
        assert_eq!(sink, [0x22, 0x00, 0x11, 0x00, 0x44, 0x00, 0x33, 0x00]);
        assert!(mm.dac_pcm_ring.is_empty());
    }

    #[test]
    fn vglite_submit_latches_and_clears_intr_ack() {
        let mut mm = MmioState::new();
        mm.auto_unblock = false;
        assert_eq!(mm.read(0, 0x4007_0004, 4), 0x7fff_ffff); // HW_IDLE
        assert_eq!(mm.read(0, 0x4007_0010, 4), 0);
        mm.write(0, 0x4007_0500, 4, 0x3810_0000); // VG_CMD_BUFFER_ADDR
        mm.write(0, 0x4007_0504, 4, 16); // VG_CMD_BUFFER_CTRL
        assert_eq!(mm.vglite_submits, 1);
        assert_eq!(mm.vglite_cmd_trigger, Some((0x3810_0000, 16)));
        // Soft-reset bit 9 (0x200) on VG_HW_CONTROL self-clears immediately.
        mm.write(0, 0x4007_0000, 4, 0x204);
        assert_eq!(mm.read(0, 0x4007_0000, 4), 0x004);
        assert_eq!(mm.read(0, 0x4007_0010, 4), 1); // EVENT_COMPLETE
        assert_eq!(mm.read(0, 0x4007_0010, 4), 0); // read-to-clear
    }

    #[test]
    fn btc_reset_release_pends_mailbox_irq50() {
        let mut mm = MmioState::new();
        mm.auto_unblock = false;
        mm.write(0, 0x4000_3010, 4, 0); // assert BTC reset
        assert!(!mm.btc_irq_pending);
        mm.write(0, 0x4000_3010, 4, 1); // release BTC reset
        assert!(mm.btc_irq_pending);
        assert_eq!(mm.read(0, 0x4000_301c, 4) & 0x01, 0x01);
        mm.write(0, 0x4000_301c, 4, 0x01); // W1C clear
        assert_eq!(mm.read(0, 0x4000_301c, 4) & 0x01, 0);
    }
}
