use super::bus::SharedBus;
use super::display::{composite_de_frame_bus, execute_de_fill_bus, execute_sdma2_bus};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct DeLayerSnapshot {
    pub(super) addr: u32,
    pub(super) size: u32,
    pub(super) pos: u32,
    pub(super) stride: u32,
    pub(super) len: u32,
    pub(super) def_color: u32,
}

#[derive(Debug)]
pub(super) enum GpuJob {
    DeFill {
        seq: u64,
        dst_addr: u64,
        dst_stride: u32,
        size: u32,
        color: u32,
    },
    DeComposite {
        seq: u64,
        wb_addr: u64,
        wb_stride: u32,
        fill_pos: u32,
        fill_size: u32,
        fill_color: u32,
        ctl: u32,
        ctl1: u32,
        abmp_ctl: u32,
        sc_sz: u32,
        sc_step: u32,
        sc_ph: u32,
        layers: [DeLayerSnapshot; 3],
    },
    Sdma2 {
        seq: u64,
        ctl: u32,
        dst: u32,
        src: u32,
        len: u32,
        line_len: u32,
        line_cnt: u32,
        src_str: u32,
        dst_str: u32,
        fill_c0: u32,
    },
    Shutdown,
}

/// Asynchronous ATS3085S Display Engine / PATH_FILL / SDMA2 hardware engine running on a
/// dedicated `krono-gpu-de` OS thread against the shared zero-copy host SRAM/PSRAM bus.
pub(super) struct GpuEngine {
    tx: Sender<GpuJob>,
    join: Option<JoinHandle<()>>,
    next_seq: u64,
    done_state: Arc<(Mutex<u64>, Condvar)>,
    pub(super) jobs_submitted: Arc<AtomicU64>,
    pub(super) jobs_completed: Arc<AtomicU64>,
}

impl GpuEngine {
    pub(super) fn spawn(bus: SharedBus) -> Self {
        let (tx, rx) = mpsc::channel::<GpuJob>();
        let done_state = Arc::new((Mutex::new(0u64), Condvar::new()));
        let done_ref = Arc::clone(&done_state);
        let jobs_submitted = Arc::new(AtomicU64::new(0));
        let jobs_completed = Arc::new(AtomicU64::new(0));
        let comp_ref = Arc::clone(&jobs_completed);

        let join = thread::Builder::new()
            .name(String::from("krono-gpu-de"))
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    let seq = match job {
                        GpuJob::Shutdown => break,
                        GpuJob::DeFill {
                            seq,
                            dst_addr,
                            dst_stride,
                            size,
                            color,
                        } => {
                            execute_de_fill_bus(&bus, dst_addr, dst_stride, size, color);
                            seq
                        }
                        GpuJob::DeComposite {
                            seq,
                            wb_addr,
                            wb_stride,
                            fill_pos,
                            fill_size,
                            fill_color,
                            ctl,
                            ctl1,
                            abmp_ctl,
                            sc_sz,
                            sc_step,
                            sc_ph,
                            layers,
                        } => {
                            composite_de_frame_bus(
                                &bus,
                                wb_addr,
                                wb_stride,
                                fill_pos,
                                fill_size,
                                fill_color,
                                ctl,
                                ctl1,
                                abmp_ctl,
                                sc_sz,
                                sc_step,
                                sc_ph,
                                &layers,
                            );
                            seq
                        }
                        GpuJob::Sdma2 {
                            seq,
                            ctl,
                            dst,
                            src,
                            len,
                            line_len,
                            line_cnt,
                            src_str,
                            dst_str,
                            fill_c0,
                        } => {
                            execute_sdma2_bus(
                                &bus, ctl, dst, src, len, line_len, line_cnt, src_str, dst_str,
                                fill_c0,
                            );
                            seq
                        }
                    };
                    comp_ref.fetch_add(1, Ordering::Release);
                    let (lock, cv) = &*done_ref;
                    let mut done = lock.lock().unwrap();
                    if seq > *done {
                        *done = seq;
                    }
                    cv.notify_all();
                }
            })
            .expect("spawn krono-gpu-de thread");

        Self {
            tx,
            join: Some(join),
            next_seq: 0,
            done_state,
            jobs_submitted,
            jobs_completed,
        }
    }

    pub(super) fn alloc_seq(&mut self) -> u64 {
        self.next_seq += 1;
        self.jobs_submitted.fetch_add(1, Ordering::Relaxed);
        self.next_seq
    }

    pub(super) fn submit(&self, job: GpuJob) {
        let _ = self.tx.send(job);
    }

    /// Blocks only until all submitted hardware jobs up to `target_seq` complete, guaranteeing
    /// memory visibility via Acquire/Release ordering before the M4F enters IRQ 49 / IRQ 39.
    pub(super) fn wait_idle(&self) {
        let target = self.next_seq;
        if target == 0 {
            return;
        }
        let (lock, cv) = &*self.done_state;
        let mut done = lock.lock().unwrap();
        while *done < target {
            done = cv.wait(done).unwrap();
        }
    }
}

impl Drop for GpuEngine {
    fn drop(&mut self) {
        let _ = self.tx.send(GpuJob::Shutdown);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

#[derive(Debug)]
pub(super) enum BtCmd {
    ResetReleased,
    HciCmd(Vec<u8>),
    Shutdown,
}

/// Builds a standard Bluetooth HCI Command Complete Event (`0x0e`).
fn hci_cmd_complete(opcode: u16, status: u8, payload: &[u8]) -> Vec<u8> {
    let mut evt = Vec::with_capacity(6 + payload.len());
    evt.push(0x04); // H4 Event packet indicator
    evt.push(0x0e); // Command Complete Event
    evt.push((4 + payload.len()) as u8);
    evt.push(1); // Num_HCI_Command_Packets
    evt.extend_from_slice(&opcode.to_le_bytes());
    evt.push(status);
    evt.extend_from_slice(payload);
    evt
}

/// Asynchronous secondary ATS3085S BT co-processor worker (`krono-bt-cpu` OS thread).
/// Handles dual-core IPC mailbox handshake and core Bluetooth HCI controller commands;
/// physical 2.4 GHz RF radio and Classic A2DP/HFP audio DSP are not emulated.
pub(super) struct BtEngine {
    tx: Sender<BtCmd>,
    join: Option<JoinHandle<()>>,
    pub(super) ready: Arc<AtomicBool>,
    pub(super) irq_pending: Arc<AtomicBool>,
    pub(super) mailbox_acks: Arc<AtomicU64>,
    pub(super) adv_enabled: Arc<AtomicBool>,
    pub(super) scan_enabled: Arc<AtomicBool>,
    pub(super) adv_data: Arc<std::sync::Mutex<Vec<u8>>>,
    pub(super) scan_rsp_data: Arc<std::sync::Mutex<Vec<u8>>>,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) random_addr: Arc<std::sync::Mutex<[u8; 6]>>,
    hci_rx: Arc<std::sync::Mutex<std::collections::VecDeque<Vec<u8>>>>,
}

impl BtEngine {
    pub(super) fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<BtCmd>();
        let ready = Arc::new(AtomicBool::new(false));
        let irq_pending = Arc::new(AtomicBool::new(false));
        let mailbox_acks = Arc::new(AtomicU64::new(0));
        let adv_enabled = Arc::new(AtomicBool::new(false));
        let scan_enabled = Arc::new(AtomicBool::new(false));
        let adv_data = Arc::new(std::sync::Mutex::new(Vec::new()));
        let scan_rsp_data = Arc::new(std::sync::Mutex::new(Vec::new()));
        let random_addr = Arc::new(std::sync::Mutex::new([0u8; 6]));
        let hci_rx = Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new()));
        let r_ref = Arc::clone(&ready);
        let i_ref = Arc::clone(&irq_pending);
        let a_ref = Arc::clone(&mailbox_acks);
        let adv_ref = Arc::clone(&adv_enabled);
        let scan_ref = Arc::clone(&scan_enabled);
        let adv_data_ref = Arc::clone(&adv_data);
        let scan_rsp_ref = Arc::clone(&scan_rsp_data);
        let rnd_ref = Arc::clone(&random_addr);
        let q_ref = Arc::clone(&hci_rx);

        let join = thread::Builder::new()
            .name(String::from("krono-bt-cpu"))
            .spawn(move || {
                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        BtCmd::Shutdown => break,
                        BtCmd::ResetReleased => {
                            r_ref.store(true, Ordering::Release);
                            a_ref.fetch_add(1, Ordering::Relaxed);
                            i_ref.store(true, Ordering::Release);
                        }
                        BtCmd::HciCmd(raw) => {
                            // Accepts either H4-prefixed `[0x01, op_lo, op_hi, len, ...]` or raw `[op_lo, op_hi, len, ...]`.
                            let off = if raw.first() == Some(&0x01)
                                && raw.len() >= 4
                                && raw.len() == 4 + (raw[3] as usize)
                            {
                                1
                            } else {
                                0
                            };
                            if raw.len() < off + 3 {
                                continue;
                            }
                            let opcode = u16::from_le_bytes([raw[off], raw[off + 1]]);
                            let params = &raw[off + 3..];
                            let evt = match opcode {
                                0x0406 => {
                                    // HCI_Disconnect -> Command Status (0x0f) + Disconnection Complete (0x05)
                                    let handle_lo = params.first().copied().unwrap_or(0x01);
                                    let handle_hi = params.get(1).copied().unwrap_or(0x00);
                                    let reason = params.get(2).copied().unwrap_or(0x16);
                                    if let Ok(mut q) = q_ref.lock() {
                                        if q.len() >= 64 {
                                            q.pop_front();
                                        }
                                        q.push_back(vec![0x04, 0x0f, 0x04, 0x00, 0x01, 0x06, 0x04]);
                                    }
                                    vec![0x04, 0x05, 0x04, 0x00, handle_lo, handle_hi, reason]
                                }
                                0x0c03 => {
                                    // HCI_Reset
                                    adv_ref.store(false, Ordering::Release);
                                    scan_ref.store(false, Ordering::Release);
                                    if let Ok(mut d) = adv_data_ref.lock() {
                                        d.clear();
                                    }
                                    if let Ok(mut d) = scan_rsp_ref.lock() {
                                        d.clear();
                                    }
                                    if let Ok(mut ra) = rnd_ref.lock() {
                                        *ra = [0u8; 6];
                                    }
                                    r_ref.store(true, Ordering::Release);
                                    hci_cmd_complete(opcode, 0x00, &[])
                                }
                                0x1001 => {
                                    // HCI_Read_Local_Version_Information (HCI/LMP 5.2, Actions 0x03e0)
                                    hci_cmd_complete(
                                        opcode,
                                        0x00,
                                        &[0x0b, 0x01, 0x00, 0x0b, 0xe0, 0x03, 0x01, 0x00],
                                    )
                                }
                                0x1003 => {
                                    // HCI_Read_Local_Supported_Features (BR/EDR + LE Supported Host bit)
                                    hci_cmd_complete(
                                        opcode,
                                        0x00,
                                        &[0xbf, 0xfe, 0x0f, 0xfe, 0xdb, 0xff, 0x5b, 0x87],
                                    )
                                }
                                0x1009 => {
                                    // HCI_Read_BD_ADDR (LE for F4:4E:FD:A2:F2:6F)
                                    hci_cmd_complete(
                                        opcode,
                                        0x00,
                                        &[0x6f, 0xf2, 0xa2, 0xfd, 0x4e, 0xf4],
                                    )
                                }
                                0x2002 => {
                                    // HCI_LE_Read_Buffer_Size (251-byte ACL, 4 buffers)
                                    hci_cmd_complete(opcode, 0x00, &[0xfb, 0x00, 0x04])
                                }
                                0x2003 => {
                                    // HCI_LE_Read_Local_Supported_Features (Enc + DataLenExt + 2M PHY)
                                    hci_cmd_complete(
                                        opcode,
                                        0x00,
                                        &[0x21, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
                                    )
                                }
                                0x2005 => {
                                    // HCI_LE_Set_Random_Address
                                    if params.len() >= 6 {
                                        if let Ok(mut ra) = rnd_ref.lock() {
                                            ra.copy_from_slice(&params[..6]);
                                        }
                                    }
                                    hci_cmd_complete(opcode, 0x00, &[])
                                }
                                0x2006 => {
                                    // HCI_LE_Set_Advertising_Parameters
                                    hci_cmd_complete(opcode, 0x00, &[])
                                }
                                0x2008 => {
                                    // HCI_LE_Set_Advertising_Data (len byte + up to 31 payload bytes)
                                    if let Some(&len) = params.first() {
                                        let n = (len as usize).min(31).min(params.len() - 1);
                                        if let Ok(mut d) = adv_data_ref.lock() {
                                            *d = params[1..1 + n].to_vec();
                                        }
                                    }
                                    hci_cmd_complete(opcode, 0x00, &[])
                                }
                                0x2009 => {
                                    // HCI_LE_Set_Scan_Response_Data (len byte + up to 31 payload bytes)
                                    if let Some(&len) = params.first() {
                                        let n = (len as usize).min(31).min(params.len() - 1);
                                        if let Ok(mut d) = scan_rsp_ref.lock() {
                                            *d = params[1..1 + n].to_vec();
                                        }
                                    }
                                    hci_cmd_complete(opcode, 0x00, &[])
                                }
                                0x200a => {
                                    // HCI_LE_Set_Advertising_Enable
                                    let en = params.first().copied().unwrap_or(0) != 0;
                                    adv_ref.store(en, Ordering::Release);
                                    hci_cmd_complete(opcode, 0x00, &[])
                                }
                                0x200c => {
                                    // HCI_LE_Set_Scan_Enable
                                    let en = params.first().copied().unwrap_or(0) != 0;
                                    scan_ref.store(en, Ordering::Release);
                                    hci_cmd_complete(opcode, 0x00, &[])
                                }
                                0x200e => {
                                    // HCI_LE_Create_Connection_Cancel
                                    hci_cmd_complete(opcode, 0x00, &[])
                                }
                                0x200f => {
                                    // HCI_LE_Read_White_List_Size (16 entries)
                                    hci_cmd_complete(opcode, 0x00, &[16])
                                }
                                0x202f => {
                                    // HCI_LE_Read_Maximum_Data_Length (251B TX/RX, 2120 us)
                                    hci_cmd_complete(
                                        opcode,
                                        0x00,
                                        &[0xfb, 0x00, 0x48, 0x08, 0xfb, 0x00, 0x48, 0x08],
                                    )
                                }
                                _ => hci_cmd_complete(opcode, 0x01, &[]),
                            };
                            if let Ok(mut q) = q_ref.lock() {
                                if q.len() >= 64 {
                                    q.pop_front();
                                }
                                q.push_back(evt);
                            }
                            a_ref.fetch_add(1, Ordering::Relaxed);
                            i_ref.store(true, Ordering::Release);
                        }
                    }
                }
            })
            .expect("spawn krono-bt-cpu thread");

        Self {
            tx,
            join: Some(join),
            ready,
            irq_pending,
            mailbox_acks,
            adv_enabled,
            scan_enabled,
            adv_data,
            scan_rsp_data,
            random_addr,
            hci_rx,
        }
    }

    pub(super) fn send(&self, cmd: BtCmd) {
        let _ = self.tx.send(cmd);
    }

    pub(super) fn pop_hci_event(&self) -> Option<Vec<u8>> {
        self.hci_rx.lock().ok()?.pop_front()
    }

    /// Returns `(scan_enabled, adv_data_len, scan_rsp_len)` for live telemetry.
    pub(super) fn adv_summary(&self) -> (bool, usize, usize) {
        let scan = self.scan_enabled.load(Ordering::Relaxed);
        let adv_n = self.adv_data.lock().map(|d| d.len()).unwrap_or(0);
        let rsp_n = self.scan_rsp_data.lock().map(|d| d.len()).unwrap_or(0);
        (scan, adv_n, rsp_n)
    }
}

impl Drop for BtEngine {
    fn drop(&mut self) {
        let _ = self.tx.send(BtCmd::Shutdown);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bt_engine_handles_hci_reset_version_bd_addr_and_adv() {
        let bt = BtEngine::spawn();
        let wait_evt = || -> Vec<u8> {
            for _ in 0..200 {
                if let Some(e) = bt.pop_hci_event() {
                    return e;
                }
                thread::sleep(std::time::Duration::from_millis(1));
            }
            panic!("timed out waiting for HCI event");
        };

        bt.send(BtCmd::HciCmd(vec![0x01, 0x03, 0x0c, 0x00])); // HCI_Reset
        let e1 = wait_evt();
        assert_eq!(&e1[..7], &[0x04, 0x0e, 0x04, 0x01, 0x03, 0x0c, 0x00]);
        assert!(bt.ready.load(Ordering::Acquire));

        bt.send(BtCmd::HciCmd(vec![0x01, 0x10, 0x00])); // Read_Local_Version_Information
        let e2 = wait_evt();
        assert_eq!(e2[6], 0x00);
        assert_eq!(e2[7], 0x0b); // HCI v5.2
        assert_eq!(&e2[11..13], &[0xe0, 0x03]); // Actions 0x03e0

        bt.send(BtCmd::HciCmd(vec![0x09, 0x10, 0x00])); // Read_BD_ADDR
        let e3 = wait_evt();
        assert_eq!(&e3[7..13], &[0x6f, 0xf2, 0xa2, 0xfd, 0x4e, 0xf4]);

        bt.send(BtCmd::HciCmd(vec![0x0a, 0x20, 0x01, 0x01])); // LE_Set_Advertising_Enable(1)
        let e4 = wait_evt();
        assert_eq!(e4[6], 0x00);
        assert!(bt.adv_enabled.load(Ordering::Acquire));

        bt.send(BtCmd::HciCmd(vec![0x03, 0x10, 0x00])); // Read_Local_Supported_Features
        let e5 = wait_evt();
        assert_eq!(e5[6], 0x00);
        assert_eq!(e5.len(), 15);

        bt.send(BtCmd::HciCmd(vec![0x03, 0x20, 0x00])); // LE_Read_Local_Supported_Features
        let e6 = wait_evt();
        assert_eq!(e6[6], 0x00);
        assert_eq!(e6[7], 0x21); // LE Enc + DataLenExt

        bt.send(BtCmd::HciCmd(vec![0x06, 0x20, 0x00])); // LE_Set_Advertising_Parameters
        assert_eq!(wait_evt()[6], 0x00);

        bt.send(BtCmd::HciCmd(vec![0x08, 0x20, 0x05, 0x04, 0x03, 0x09, b'K', b'R'])); // LE_Set_Adv_Data
        assert_eq!(wait_evt()[6], 0x00);
        assert_eq!(*bt.adv_data.lock().unwrap(), vec![0x03, 0x09, b'K', b'R']);

        bt.send(BtCmd::HciCmd(vec![0x09, 0x20, 0x03, 0x02, b'O', b'K'])); // LE_Set_Scan_Rsp_Data
        assert_eq!(wait_evt()[6], 0x00);
        assert_eq!(*bt.scan_rsp_data.lock().unwrap(), vec![b'O', b'K']);

        bt.send(BtCmd::HciCmd(vec![0x0c, 0x20, 0x02, 0x01, 0x00])); // LE_Set_Scan_Enable(1)
        assert_eq!(wait_evt()[6], 0x00);
        assert!(bt.scan_enabled.load(Ordering::Acquire));

        bt.send(BtCmd::HciCmd(vec![0x05, 0x20, 0x06, 1, 2, 3, 4, 5, 0xc6])); // LE_Set_Random_Address
        assert_eq!(wait_evt()[6], 0x00);
        assert_eq!(*bt.random_addr.lock().unwrap(), [1, 2, 3, 4, 5, 0xc6]);

        bt.send(BtCmd::HciCmd(vec![0x0f, 0x20, 0x00])); // LE_Read_White_List_Size
        let e_wl = wait_evt();
        assert_eq!(e_wl[6], 0x00);
        assert_eq!(e_wl[7], 16);

        bt.send(BtCmd::HciCmd(vec![0x2f, 0x20, 0x00])); // LE_Read_Maximum_Data_Length
        let e_dl = wait_evt();
        assert_eq!(e_dl[6], 0x00);
        assert_eq!(u16::from_le_bytes([e_dl[7], e_dl[8]]), 251);

        bt.send(BtCmd::HciCmd(vec![0x0e, 0x20, 0x00])); // LE_Create_Connection_Cancel
        assert_eq!(wait_evt()[6], 0x00);

        bt.send(BtCmd::HciCmd(vec![0x06, 0x04, 0x03, 0x40, 0x00, 0x13])); // Disconnect(0x0040, 0x13)
        let cs = wait_evt();
        let dc = wait_evt();
        assert_eq!(&cs[..7], &[0x04, 0x0f, 0x04, 0x00, 0x01, 0x06, 0x04]);
        assert_eq!(dc, vec![0x04, 0x05, 0x04, 0x00, 0x40, 0x00, 0x13]);
    }

    #[test]
    fn mmio_btc_hci_mailbox_round_trips_via_bt_engine() {
        let bus = crate::cpu::bus::SharedBus::new(vec![0u8; 4096], None).expect("shared bus");
        let mmio = std::rc::Rc::new(std::cell::RefCell::new(crate::mmio::MmioState::new()));
        let gpu = std::rc::Rc::new(std::cell::RefCell::new(GpuEngine::spawn(bus.clone())));
        let bt = std::rc::Rc::new(std::cell::RefCell::new(BtEngine::spawn()));
        let cmd_addr = 0x3800_0400u32;
        let evt_addr = 0x3800_0500u32;
        let hci_bd_addr = [0x01u8, 0x09, 0x10, 0x00]; // H4 HCI_Read_BD_ADDR
        assert!(bus.mem_write(cmd_addr as u64, &hci_bd_addr));

        crate::cpu::dispatch_mmio_write(&mmio, &gpu, &bt, &bus, 0, 0x4000_3028, 4, evt_addr as u64);
        crate::cpu::dispatch_mmio_write(&mmio, &gpu, &bt, &bus, 0, 0x4000_3020, 4, cmd_addr as u64);
        crate::cpu::dispatch_mmio_write(&mmio, &gpu, &bt, &bus, 0, 0x4000_3024, 4, hci_bd_addr.len() as u64);

        let mut evt = [0u8; 13];
        assert!(bus.mem_read(evt_addr as u64, &mut evt));
        assert_eq!(&evt[..7], &[0x04, 0x0e, 0x0a, 0x01, 0x09, 0x10, 0x00]);
        assert_eq!(&evt[7..13], &[0x6f, 0xf2, 0xa2, 0xfd, 0x4e, 0xf4]);
    }
}
