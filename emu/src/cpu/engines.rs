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
    Shutdown,
}

/// Asynchronous secondary ATS3085S BT co-processor worker (`krono-bt-cpu` OS thread).
/// Models the dual-core IPC mailbox handshake; BLE RF radio / Classic audio DSP are not emulated.
pub(super) struct BtEngine {
    tx: Sender<BtCmd>,
    join: Option<JoinHandle<()>>,
    pub(super) ready: Arc<AtomicBool>,
    pub(super) irq_pending: Arc<AtomicBool>,
    pub(super) mailbox_acks: Arc<AtomicU64>,
}

impl BtEngine {
    pub(super) fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<BtCmd>();
        let ready = Arc::new(AtomicBool::new(false));
        let irq_pending = Arc::new(AtomicBool::new(false));
        let mailbox_acks = Arc::new(AtomicU64::new(0));
        let r_ref = Arc::clone(&ready);
        let i_ref = Arc::clone(&irq_pending);
        let a_ref = Arc::clone(&mailbox_acks);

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
        }
    }

    pub(super) fn send(&self, cmd: BtCmd) {
        let _ = self.tx.send(cmd);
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
