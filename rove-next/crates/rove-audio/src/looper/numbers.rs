//! The looper's track count, control and report numbers, and sizes.
/// Tracks of the classic four-loop looper.
pub const TRACKS: usize = 4;
/// Most tracks one looper can be built with (a studio instrument's clips).
pub const MAX_TRACKS: usize = 8;
/// Longest loop a track holds. 60 s of stereo, twice for undo, is 46 MB a
/// track at 48 kHz: small next to the device's 8 GB.
pub const MAX_SECONDS: usize = 60;

/// Per-track mode parameter: `track * 4 + MODE`.
pub const MODE: u32 = 0;
/// Per-track playback level parameter: `track * 4 + LEVEL`.
pub const LEVEL: u32 = 1;
/// How loud the live input passes through, 0..1.
pub const DRY: u32 = 48;

pub const STOP: u8 = 0;
pub const PLAY: u8 = 1;
pub const RECORD: u8 = 2;
pub const OVERDUB: u8 = 3;
pub const CLEAR: u8 = 4;
pub const UNDO: u8 = 5;

/// Report ids, read back with [`Processor::report`]: `track * 4 + n`.
pub const STATUS: u32 = 0;
pub const POSITION: u32 = 1;
pub const SECONDS: u32 = 2;
pub const CAN_UNDO: u32 = 3;
/// The base loop's length in seconds (0 while every track is empty).
pub const BASE_SECONDS: u32 = 48;

/// Values of the STATUS report.
pub const EMPTY: f32 = 0.0;
pub const STOPPED: f32 = 1.0;
pub const PLAYING: f32 = 2.0;
pub const RECORDING: f32 = 3.0;
pub const OVERDUBBING: f32 = 4.0;

/// Frames until the next mode command takes effect (sent as a raw value,
/// not a declared control). A studio sends this just before a command so
/// the command lands exactly on the next bar line, not when the screen was
/// touched. It applies to one command, then resets to 0 (at once).
pub const QUEUE_IN: u32 = 49;
/// Frames every recording lasts (raw value; 0 = until the player stops it).
/// With a length set the looper follows a bar grid instead of its first
/// loop: every take is exactly that long, so loops on different loopers
/// started on the same bar line stay in time with each other.
pub const RECORD_FRAMES: u32 = 50;
/// Report: 1 while a queued command waits for its frame: `QUEUED + track`.
pub const QUEUED: u32 = 56;

pub fn buffer_bytes(rate: u32) -> u64 {
    buffer_bytes_for(rate, TRACKS, MAX_SECONDS)
}

/// Memory for a looper of `tracks` tracks holding `seconds` each.
pub fn buffer_bytes_for(rate: u32, tracks: usize, seconds: usize) -> u64 {
    // tracks x 2 buffers x 2 channels.
    (tracks * 2 * 2 * seconds) as u64 * u64::from(rate) * std::mem::size_of::<f32>() as u64
}
