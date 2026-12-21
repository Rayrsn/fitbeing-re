use std::collections::HashMap;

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
    pub vtor: u64,
    pub nvic_iser0: u32,
    pub fb_addr: Option<u64>,
    pub fb_frame_count: usize,
    poll_counts: HashMap<(u64, u64), usize>,
    timer_ticks: u64,
    pub auto_events: Vec<String>,
    pub recent: Vec<MmioAccess>,
}

const MAX_RECENT: usize = 64;
const MAX_AUTO_EVENTS: usize = 64;

impl MmioState {
    pub fn new() -> Self {
        Self {
            auto_unblock: true,
            vtor: crate::ota::VTOR_ADDR,
            ..Default::default()
        }
    }

    pub fn advance_timer(&mut self, delta: u64) {
        self.timer_ticks = self.timer_ticks.wrapping_add(delta);
    }

    pub fn read(&mut self, pc: u64, addr: u64, size: usize) -> u64 {
        let val = if let Some(&ov) = self.overrides.get(&addr) {
            ov
        } else {
            let base = match addr {
                0x4000_0100 => self.regs.get(&addr).copied().unwrap_or(0) | 0x1000_0000,
                0x4000_4208 => self.regs.get(&0x4000_4208).copied().unwrap_or(0),
                0x4000_420c..=0x4000_423c => 0x0c00,
                0x4005_c008 => 0x0000_0010,
                0x4000_c000..=0x4000_cfff => {
                    self.timer_ticks = self.timer_ticks.wrapping_add(64);
                    self.regs
                        .get(&addr)
                        .copied()
                        .unwrap_or(0)
                        .wrapping_add(self.timer_ticks)
                        & 0xffff_ffff
                }
                0xe000_e010 => self.regs.get(&addr).copied().unwrap_or(0) | 0x0001_0000,
                0xe000_e018 => {
                    self.timer_ticks = self.timer_ticks.wrapping_add(64);
                    0x00ff_ffffu64.wrapping_sub(self.timer_ticks & 0x00ff_ffff)
                }
                0xe000_ed90 => 0x0000_0800,
                _ => self.regs.get(&addr).copied().unwrap_or(0),
            };

            if self.auto_unblock && !(0x4000_c000..=0x4000_cfff).contains(&addr) {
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
        if addr == 0x4000_4208 {
            let cur = self.regs.get(&addr).copied().unwrap_or(0);
            self.regs.insert(addr, cur & !value);
        } else {
            self.regs.insert(addr, value);
        }
        if addr == 0x4000_4204 && value != 0 {
            self.pmuadc_irq_pending = true;
            self.regs.insert(0x4000_4208, value);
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
        } else if addr == 0xe000_e180 {
            self.nvic_iser0 &= !(value as u32);
        } else if (0x4007_0000..0x4009_0000).contains(&addr)
            && (value & 3) == 0
            && ((0x3400_0000..0x3480_0000).contains(&value)
                || (0x3800_0000..0x3880_0000).contains(&value)
                || (0x2ff0_0000..0x3010_0000).contains(&value))
        {
            let changed = self.fb_addr != Some(value);
            self.fb_addr = Some(value);
            self.fb_frame_count += 1;
            if changed && self.auto_events.len() < MAX_AUTO_EVENTS {
                self.auto_events.push(format!(
                    "[DISP] Framebuffer ptr=0x{value:08x} @ mmio 0x{addr:08x} ({})",
                    describe_addr(addr)
                ));
            }
        }
        self.poll_counts.retain(|k, _| k.1 != addr);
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
        0x4000_4000..=0x4000_4fff => "PMU (power)",
        0x4000_c000..=0x4000_cfff => "WDT/Timers",
        0x4000_e000..=0x4000_efff => "UART/SPI/I2C",
        0x4000_f000..=0x4000_ffff => "SYS/IRQ Ctrl",
        0x4006_8000..=0x4006_8fff => "GPIO",
        0x4006_c000..=0x4006_cfff => "DMA",
        0x4007_8000..=0x4007_8fff => "LCD/DE/GPU",
        0x4008_0000..=0x4008_0fff => "DMA2D/VGLite",
        0xe000_e010..=0xe000_e01f => "SysTick",
        0xe000_e100..=0xe000_e4ff => "NVIC",
        0xe000_ed00..=0xe000_ed8f => "SCB (VTOR/ICSR)",
        0xe000_0000..=0xe00f_ffff => "Cortex-M4 SCS",
        _ => "Actions MMIO",
    }
}
