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

pub struct WorkerHandle {
    commands: mpsc::Sender<Command>,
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
    pub fn spawn(
        options: Options,
        mut ring: rtrb::Producer<f32>,
        counters: Arc<DeviceCounters>,
    ) -> Result<WorkerHandle, String> {
        let (tx, rx) = mpsc::channel();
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
                loop {
                    while let Ok(command) = rx.try_recv() {
                        if !worker.apply(command) {
                            return;
                        }
                    }
                    let mut rendered = false;
                    while ring.slots() >= BLOCK * 2 {
                        worker.render(&mut left, &mut right);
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
            snapshot: shared,
            thread: Some(thread),
        })
    }
}
