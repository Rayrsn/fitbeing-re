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
