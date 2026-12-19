//! Device service around the persistent host.
//!
//! Three threads, one owner each:
//! - the **render worker** owns `Host`, `Shell`, the registry and the store.
//!   It applies commands, renders 128-frame blocks ahead of time and pushes
//!   them into a lock-free SPSC ring. Anything slow (engine re-preparation on
//!   a Prepare control, launching, closing) happens here, never in the device
//!   callback;
//! - the **device callback** (`audio`) only pops finished frames from the ring
//!   and zero-fills if it runs dry, counting that as an underrun. It does not
//!   lock, allocate, log or touch the host;
//! - the **UI thread** sends `Command`s and reads a `Snapshot` the worker
//!   publishes a few dozen times a second.
//!
//! The ring depth is the added output latency: `RING_BLOCKS` blocks of 128
//! frames at 48 kHz. It is a development default, not a measured target
//! figure; RK3588 tuning has to be done on the board.
pub mod about;
pub mod arp;
pub mod busker;
pub mod catalog;
pub mod category;
pub mod clip_audio;
pub mod control;
pub mod decode;
pub mod dj;
pub mod dj_pads;
pub mod footswitch;
mod handle;
pub mod lane_file;
pub mod lanes;
pub mod messages;
pub mod null_output;
pub mod pads;
pub mod scope;
pub mod session_gen;
pub mod sets;
pub mod settings;
pub mod space;
pub mod studio;
pub mod view;
pub mod visual;
pub mod wave_raster;
pub mod worker;

#[cfg(feature = "hardware")]
pub mod audio;
#[cfg(feature = "hardware")]
pub mod hardware;
#[cfg(feature = "hardware")]
pub mod midi;

pub use handle::Swap;
pub use worker::{Command, ModuleView, Snapshot, Worker, WorkerHandle};

/// Fixed engine contract from ARCHITECTURE.md.
pub const SAMPLE_RATE: u32 = 48_000;
pub const BLOCK: usize = 128;
/// 4 blocks = 512 frames = 10.7 ms of buffered audio ahead of the device.
pub const RING_BLOCKS: usize = 4;
pub const RING_SAMPLES: usize = RING_BLOCKS * BLOCK * 2;
/// Room for eight blocks of stereo input; the render thread keeps at most
/// three queued (see `handle::take_input`), the rest absorbs callback bursts.
pub const INPUT_RING_SAMPLES: usize = 8 * BLOCK * 2;
