//! The render worker's thread and the handle the UI and MIDI keep to it.
use crate::{
    messages::{Command, DeviceCounters, Snapshot},
    worker::{Options, Worker},
    BLOCK,
};
use std::{
    sync::{atomic::Ordering, mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

const PUBLISH_EVERY: Duration = Duration::from_millis(30);

/// A new audio device's ring, handed to the render thread when the device
/// changes. The old ring is dropped there; the old stream after it.
pub enum Swap {
    Output(rtrb::Producer<f32>),
    Input(Option<rtrb::Consumer<f32>>),
}

pub struct WorkerHandle {
    commands: mpsc::Sender<Command>,
    swaps: mpsc::Sender<Swap>,
    snapshot: Arc<Mutex<Snapshot>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl WorkerHandle {
    pub fn send(&self, command: Command) {
        // A closed channel means the worker already stopped; nothing to do.
        let _ = self.commands.send(command);
    }

    pub fn sender(&self) -> mpsc::Sender<Command> {
        self.commands.clone()
    }

    pub fn swaps(&self) -> mpsc::Sender<Swap> {
        self.swaps.clone()
    }

    pub fn snapshot(&self) -> Snapshot {
        self.snapshot.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn stop(mut self) {
        self.send(Command::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for WorkerHandle {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Worker {
    /// Run on a dedicated thread until `Quit`. Renders ahead into `ring`
    /// whenever it has room for a whole interleaved block.
    /// `input`, when the device has one, carries interleaved stereo frames
    /// from the input callback; a block is taken only when it is all there.
    pub fn spawn(
        options: Options,
        mut ring: rtrb::Producer<f32>,
        mut input: Option<rtrb::Consumer<f32>>,
        counters: Arc<DeviceCounters>,
    ) -> Result<WorkerHandle, String> {
        let (tx, rx) = mpsc::channel();
        let (swap_tx, swap_rx) = mpsc::channel::<Swap>();
        let shared = Arc::new(Mutex::new(Snapshot::default()));
        let published = Arc::clone(&shared);
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("rove-render".into())
            .spawn(move || {
                let mut worker = match Worker::new(&options) {
                    Ok(w) => {
                        let _ = ready_tx.send(Ok(()));
                        w
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                let mut last_publish = Instant::now() - PUBLISH_EVERY;
                let (mut left, mut right) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
                let (mut in_l, mut in_r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
                loop {
                    while let Ok(swap) = swap_rx.try_recv() {
                        match swap {
                            Swap::Output(producer) => ring = producer,
                            Swap::Input(consumer) => input = consumer,
                        }
                    }
                    while let Ok(command) = rx.try_recv() {
                        if !worker.apply(command) {
                            return;
                        }
                    }
                    let mut rendered = false;
                    while ring.slots() >= BLOCK * 2 {
                        let live = input.as_mut().map(|ring| {
                            take_input(ring, &mut in_l, &mut in_r, &counters);
                            (&in_l, &in_r)
                        });
                        worker.render_input(&mut left, &mut right, live);
                        if let Ok(chunk) = ring.write_chunk_uninit(BLOCK * 2) {
                            let frames = left.iter().zip(&right).flat_map(|(l, r)| [*l, *r]);
                            let written = chunk.fill_from_iter(frames);
                            debug_assert_eq!(written, BLOCK * 2);
                        }
                        rendered = true;
                    }
                    if last_publish.elapsed() >= PUBLISH_EVERY {
                        let mut snap = worker.snapshot();
                        snap.underruns = counters.underruns.load(Ordering::Relaxed);
                        if let Ok(mut slot) = published.lock() {
                            *slot = snap;
                        }
                        last_publish = Instant::now();
                    }
                    if !rendered {
                        // Wake on the next command or after a fraction of a block.
                        match rx.recv_timeout(Duration::from_micros(700)) {
                            Ok(command) => {
                                if !worker.apply(command) {
                                    return;
                                }
                            }
                            Err(mpsc::RecvTimeoutError::Timeout) => {}
                            Err(mpsc::RecvTimeoutError::Disconnected) => return,
                        }
                    }
                }
            })
            .map_err(|e| format!("render thread: {e}"))?;
        ready_rx
            .recv()
            .map_err(|_| "render thread stopped during start".to_string())??;
        Ok(WorkerHandle {
            commands: tx,
            swaps: swap_tx,
            snapshot: shared,
            thread: Some(thread),
        })
    }
}

/// The input and output clocks drift and the input arrives in its own
/// callback sizes, so keep the input ring between one and `MAX_INPUT_BLOCKS`
/// blocks: short, play silence and count a dropout; long, skip the oldest
/// so live latency cannot grow.
const MAX_INPUT_BLOCKS: usize = 3;

fn take_input(
    ring: &mut rtrb::Consumer<f32>,
    left: &mut [f32; BLOCK],
    right: &mut [f32; BLOCK],
    counters: &DeviceCounters,
) {
    let block = BLOCK * 2;
    let extra = ring.slots().saturating_sub(block * MAX_INPUT_BLOCKS);
    if extra > 0 {
        // Whole frames only, so left and right never swap.
        if let Ok(chunk) = ring.read_chunk(extra - extra % 2) {
            chunk.commit_all();
        }
    }
    match ring.read_chunk(block) {
        Ok(chunk) => {
            let (a, b) = chunk.as_slices();
            for (i, s) in a.iter().chain(b).enumerate() {
                if i % 2 == 0 {
                    left[i / 2] = *s;
                } else {
                    right[i / 2] = *s;
                }
            }
            chunk.commit_all();
        }
        Err(_) => {
            left.fill(0.0);
            right.fill(0.0);
            counters.input_dropouts.fetch_add(1, Ordering::Relaxed);
        }
    }
}
