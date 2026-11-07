//! ROVE Retro -- a multi-console Retro *platform*, not a one-off
//! emulator, built on a genuinely different architecture than the
//! Libretro/dlopen design originally sketched for it.
//!
//! **Why not Libretro's real "dynamically load any `.so` core"
//! model**: that depends on a dynamic linker and a real OS mapping
//! executable pages at runtime. The actual target hardware (an
//! STM32N6 microcontroller -- see `main.rs`'s own doc comment, and
//! `display.rs`'s AMS317PN01 panel) has neither: no OS, no MMU, no
//! `dlopen`. A frontend built around runtime core-loading would work
//! great on this desktop sim and then simply not exist as a concept
//! once ported to firmware -- a dead end, not a simplification to
//! revisit later.
//!
//! **What does translate**: linking every supported system straight
//! into the firmware image at *build* time, the same way
//! `plaits_ffi.rs`/`clouds_ffi.rs` already statically link Mutable
//! Instruments' real DSP code into this binary instead of loading it
//! from disk -- then picking *which one* to run with a plain in-
//! firmware `match` at runtime (the `Console` menu row below), not a
//! ROM-drive full of `.so` files. Compiling in NES/SNES/dozens of
//! arcade boards and branching on an enum is completely ordinary bare-
//! metal code; it's dynamically *loading* a core from storage that
//! doesn't translate, not having more than one statically linked in.
//!
//! **Why not real MAME for "Arcade"**: MAME itself is a multi-million-
//! line C++ codebase built around a dynamic driver-loading model and
//! desktop-class resource assumptions -- the same "dead end on real
//! hardware" problem Libretro's dlopen model has above, just at a much
//! larger scale, and not something any amount of vendoring effort
//! changes. What's actually wired in for `Console::Arcade` is
//! [`phosphor-machines`](https://github.com/patsoffice/phosphor-emulator),
//! a genuinely different thing: a from-scratch, actively developed,
//! pure-Rust re-implementation of dozens of *specific* classic boards
//! (Pac-Man, Galaga, Donkey Kong, Dig Dug, Frogger, Joust, Robotron,
//! Defender/Williams hardware, Asteroids, Tempest, Xevious, and more --
//! see `phosphor_machines::registry::all()`), each a small, well-
//! documented, real 8-bit-era board -- exactly the same "one well-
//! defined system, not a sprawling generalist emulator" scope this
//! project already applied to NES and SNES individually. Real
//! precedent exists for this *class* of hardware on MCU-class chips
//! (e.g. the `galagino` project running Galaga/Pac-Man/Donkey Kong on
//! an ESP32), which is a meaningfully better sign for real-hardware
//! feasibility than SNES got -- though, same caveat as SNES, actually
//! unverified on the real STM32N6 board.
//!
//! **Why NES came first, then SNES, then Arcade**: full 65816+PPU+APU
//! (SNES-class) emulation is a heavy workload that struggles even on
//! 300MHz+ ARM9/ARM11-class chips from 2000s-2010s handhelds -- an
//! STM32N6's Cortex-M55 (no MMU, on-chip RAM in the single-digit-MB
//! range, an NPU that doesn't help general CPU emulation) is a much
//! harder target for it than for NES or the individually much simpler
//! 8-bit arcade boards. Whether SNES specifically is real-time-feasible
//! on the real board is unverified and unverifiable from this desktop
//! sim; each was implemented here because it was asked for, with that
//! caveat intact, not because the underlying concern was resolved.
//!
//! **The actual cores**: [`tetanes_core`](https://docs.rs/tetanes-core)
//! for NES, [`super_sabicom`](https://docs.rs/super-sabicom) for SNES,
//! `phosphor-core`/`phosphor-machines` for Arcade, and
//! [`rboy`](https://github.com/mvdnes/rboy) for Game Boy/Game Boy Color
//! -- all real, vendored (the arcade and Game Boy cores via git
//! dependency, since neither is on crates.io) rather than hand-written
//! from scratch, the same "borrow a real, proven implementation instead
//! of reinventing complex DSP/emulation" call this project already
//! makes for `vendor/eurorack`'s Mutable Instruments code. All pure
//! Rust today (this crate already requires `std`, so that's not a
//! regression), though a real firmware port would still need to
//! confirm each (or a `no_std` equivalent) fits the N6's actual RAM
//! budget -- not something verifiable from a desktop sim. Of these
//! four, Game Boy has the *best* real-hardware precedent: genuine
//! GB-class emulation already runs on MCU-class chips (ESP32 and
//! similar), meaningfully more encouraging than the SNES/arcade
//! caveats above.
//!
//! **Neo Geo is a fifth, different case**: no complete, vendorable
//! system emulator exists for it anywhere in the Rust ecosystem (see
//! `neogeo_core.rs`'s own module doc comment for what was actually
//! checked). Its 68000/Z80 CPUs and its YM2610 sound chip are real,
//! vendored crates, same as the other four's cores -- but the memory
//! map and video are hand-written against public hardware
//! documentation instead of borrowed, a deliberate, flagged exception
//! to this file's usual "vendor a real implementation" rule. Video
//! (fix/text layer and sprites), sound, VBlank, and Metal Slug 3's own
//! NEO-SMA and CMC42 protection chips (real 68000 program decryption/
//! bankswitching and real sprite/fix-layer graphics decryption, both
//! reimplemented from MAME's own source) all work; most other real
//! cartridges' own protection chips aren't implemented at all yet.
//!
//! **What's real here**: ROM scanning per console (ROMs are
//! copyrighted and must stay user-supplied -- see `.gitignore`'s
//! `roms/`; for Arcade this means a directory of individually-named
//! chip dumps per game, matching a real MAME romset's own file names --
//! see `scan_arcade_roms`), loading and running an actual game via
//! whichever core, real video (each core's own rendered frame,
//! converted to RGBA and blitted/scaled into the device's own
//! `FrameBuffer`) and real audio (game audio pushed through `AudioBus`
//! exactly like every other app's output -- so Beads/Umbra/Tape/
//! the mixer can process live game audio, per the original ask), real
//! controller input (the 4x4 grid mapped to a standard pad per console,
//! generically by control *kind* for Arcade -- see
//! `apply_arcade_pad_input` -- since arcade control schemes vary by
//! game), a real PS5 DualSense (see gamepad.rs), and real save states
//! (each core's own serialize/deserialize, to per-ROM files outside the
//! repo).
//!
//! **What's deliberately not attempted yet** (matches the spec's own
//! "missing for full products" list): cover art/metadata, a favorites
//! list, player 2 and analog controls (trackball/spinner/wheel -- see
//! `apply_arcade_pad_input`'s own doc comment), and any in-game overlay
//! beyond the plain menu below (no long-press gesture exists in `Input`
//! to hang one off of). F3 (this OS's real Start/Stop button, see
//! `App::running`) already does the one overlay action that matters
//! most for a game: Pause/Resume.

use crate::app::{App, Input};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
#[path = "retro_audio.rs"]
mod audio;
#[path = "retro_video.rs"]
mod video;
use crate::apps::neogeo_core::NeoGeoMachine;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::paramlist::ParamList;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use crate::util::{accelerate, AtomicF32};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use meru_interface::EmulatorCore;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tetanes_core::control_deck::ControlDeck;
use tetanes_core::input::{JoypadBtn, Player};

/// The NTSC family's real frame period -- 1 / 60.0988 Hz, not a
/// rounded 1/60s. Both consoles here happen to share it (SNES NTSC is
/// the same rate). See `tick`'s real-time pacing loop for why this
/// matters.
const FRAME_SECONDS: f32 = 1.0 / 60.0988;

const NES_EXTENSIONS: [&str; 1] = ["nes"];

// Matches `super_sabicom::CORE_INFO.file_extensions` exactly -- the
// real distributed formats for this console (sfc/smc are the common
// ones; swc/fig are older copier-specific headers the core also
// accepts).
const SNES_EXTENSIONS: [&str; 4] = ["sfc", "smc", "swc", "fig"];



const GB_EXTENSIONS: [&str; 2] = ["gb", "gbc"];
/// The real Game Boy's own refresh rate -- distinct enough from the
/// NES/SNES family's 60.0988Hz (and from arcade boards' own per-game
/// rates) to matter for the same real-time-pacing reason those already
/// get their own rate.
const GB_FRAME_SECONDS: f32 = 1.0 / 59.7275;

/// Where a real, user-supplied SNK BIOS dump goes, if the user has one
/// -- shared system firmware, not part of any individual cartridge
/// folder, so it lives in its own subdirectory of `NEOGEO_ROMS_DIR`
/// rather than needing to be copied into every cartridge's own folder.
/// `scan_neogeo_roms` only lists folders containing a `p1.rom`-suffixed
/// file, so a BIOS-only folder here never shows up as a fake
/// "cartridge". See `neogeo_core.rs`'s own module doc comment for why
/// none is vendored.
/// The real Neo Geo's own hardware-derived refresh rate: a 24MHz clock
/// / 4 = 6MHz pixel clock / 384 pixels-per-line = 15.625kHz horizontal
/// rate / 264 lines -- see
/// <https://wiki.neogeodev.org/index.php?title=Framerate>. Distinct
/// from every other console/arcade rate already in this file.
const NEOGEO_FRAME_SECONDS: f32 = 1.0 / 59.1856;

// --- Retro's own palette: a CRT-adjacent dark charcoal/green, distinct
// from every DSP app's own identity since this screen is mostly a game
// video surface, not a synth panel. ---

const RETRO_BG: Rgb565 = Rgb565::new(1, 3, 2);
const RETRO_TITLE: Rgb565 = Rgb565::new(24, 55, 19);
const RETRO_ACCENT: Rgb565 = Rgb565::new(6, 45, 12);
// Readable on the dark background (about 6:1); the first value of this colour was 2.3:1 and the rows were hard to read.
const RETRO_DIM: Rgb565 = Rgb565::new(20, 42, 18);
const RETRO_CHIP_BG: Rgb565 = RETRO_ACCENT;

/// Which system is currently selected -- the "Console" menu row this
/// whole refactor is for, so switching doesn't mean diving into a
/// submenu. Only affects which ROM library `Rom` browses and which
/// core `load_selected_rom` builds; a game already running keeps
/// running on whichever core loaded it regardless of what `Console`
/// is set to afterward.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Console {
    Nes,
    Snes,
    /// Not "MAME" itself (see the module doc comment for why real MAME
    /// has no realistic path here) -- a fixed set of individually
    /// implemented classic boards from `phosphor-machines`. Its own
    /// registry (see `scan_arcade_roms`), not a fixed extension list,
    /// decides what shows up: arcade "ROMs" are a whole directory of
    /// individually named chip dumps per game, not one self-contained
    /// file the way a console cartridge is.
    Arcade,
    /// Game Boy / Game Boy Color -- see `rboy`'s own doc comment
    /// (Cargo.toml) for why this is the best-precedented of the four
    /// for real STM32N6 feasibility.
    Gb,
    /// Neo Geo -- unlike the other four, no complete vendorable system
    /// emulator exists to borrow (see `neogeo_core.rs`'s own module
    /// doc comment); the 68000/Z80 CPU cores and the YM2610 sound chip
    /// are real, vendored implementations, but the memory map and
    /// video are hand-written against public hardware documentation.
    /// Metal Slug 3's real NEO-SMA protection (68000 decryption and
    /// bankswitching) and its separate CMC42 graphics-decryption chip
    /// (sprite/fix-layer C-ROM data) are both implemented, reimplemented
    /// from MAME's own source -- but `detect_neogeo_protection` only
    /// applies them to a P2 ROM that's actually the real, full-size
    /// (8MB) encrypted layout; a smaller P2 is treated as an
    /// already-decrypted dump (confirmed against this repo's own real
    /// cartridge folder: its file timestamps predate MAME's ~2008
    /// public disclosure of NEO-SMA, and its raw, only-word-swapped P1
    /// already carries the documented real SSP ($0010F300) and a
    /// legitimate entry-point jump, with no decryption needed at all).
    ///
    /// Sprite auto-animation is real. CMC42's exact left/right sprite
    /// orientation is still flagged unverified in `neogeo_core.rs`.
    /// Most other real cartridges' own protection chips aren't
    /// implemented at all -- those will surface the same "emulation
    /// error, reload the ROM" this app already shows for any other
    /// core's crash.
    ///
    /// **A real BIOS now loads if the user supplies one** (see
    /// `NEOGEO_BIOS_DIR`, `load_neogeo_bios`, and `NeoGeoBus`'s own doc
    /// comment) -- a real cartridge's own code makes a legitimate call
    /// into $C00000+ (the fixed BIOS ROM window every cartridge relies
    /// on for standard system services), which previously read back
    /// zeroed memory and ran off into it as bogus "code" with no BIOS
    /// mapped there. With a real BIOS supplied, that call now runs real
    /// code and returns properly, and a real, running Metal Slug 3
    /// session does start writing real tilemap data into VRAM (confirmed:
    /// 2336 real, non-zero VRAM words within the first ~100 frames).
    ///
    /// **Still no visible video, though**: after that initial burst,
    /// execution parks for a very long time (confirmed sustained across
    /// 1000+ real emulated frames, i.e. tens of seconds of in-game time)
    /// in a tight busy-wait inside the BIOS itself (`TST.B $10FE8C` /
    /// `BNE`), polling a plain work-RAM byte. Several real, concrete
    /// leads were checked and ruled out rather than guessed away:
    /// - VBlank interrupts are confirmed still firing and reaching the
    ///   cartridge's real vector-25 handler ($002654) throughout --
    ///   not a broken interrupt path.
    /// - The Z80 sound CPU is confirmed alive and doing real work: it
    ///   receives a real command (0x03) via NMI, executes a large,
    ///   varied real initialization sequence (confirmed via PC tracing:
    ///   dozens of distinct real addresses, including a real per-entry
    ///   loop over what looks like a channel/voice table), and settles
    ///   into its own real idle loop -- not crashed or stuck immediately.
    /// - The real watchdog-kick address ($300001, per MAME's own
    ///   `neogeo.cpp` -- a real hardware watchdog resets the system
    ///   after ~0.13s unless kicked, and MAME's own source notes some
    ///   games deliberately let it expire once to reinitialize backup
    ///   RAM) is being written continuously (hundreds of thousands of
    ///   times over the run) -- ruling out "deliberately waiting to be
    ///   reset": a cartridge that wanted that would stop kicking, not
    ///   keep servicing it.
    /// - The polled byte was confirmed to genuinely read 0 at least once
    ///   very early (frame 0), so it isn't hardwired to a stuck value at
    ///   the storage level -- something legitimately clears it early on
    ///   but then never again for a long, sustained stretch.
    ///
    /// None of this pins down what real, not-yet-modeled piece of
    /// hardware or timing is supposed to clear that byte on an ongoing
    /// basis. Further progress here would benefit from a real reference
    /// trace (e.g. running this exact ROM in MAME with its debugger) to
    /// see what actually clears it on real hardware -- something this
    /// session doesn't have access to.
    NeoGeo,
}
const CONSOLE_NAMES: [&str; 5] = ["NES", "SNES", "Arcade", "Game Boy", "Neo Geo"];
const CONSOLES: [Console; 5] = [Console::Nes, Console::Snes, Console::Arcade, Console::Gb, Console::NeoGeo];

impl Console {
    fn name(self) -> &'static str {
        CONSOLE_NAMES[CONSOLES.iter().position(|&c| c == self).unwrap()]
    }
    fn extensions(self) -> &'static [&'static str] {
        match self {
            Console::Nes => &NES_EXTENSIONS,
            Console::Snes => &SNES_EXTENSIONS,
            Console::Gb => &GB_EXTENSIONS,
            // Unused -- `rescan_roms` takes the registry-driven
            // `scan_arcade_roms` path for this console instead of
            // `scan_roms`/extension matching.
            Console::Arcade => &[],
            // Unused -- `rescan_roms` takes the directory-scanning
            // `scan_neogeo_roms` path instead, the same reason Arcade
            // does (a cart is a folder of individually named chip
            // dumps, not one self-contained file).
            Console::NeoGeo => &[],
        }
    }
}

/// Either core, loaded and running -- see the module doc comment for
/// why this is a `match`-selected enum of statically-linked cores
/// rather than a dynamically loaded one.
enum Deck {
    Nes(Box<ControlDeck>),
    Snes(Box<super_sabicom::Snes>),
    Arcade(Box<dyn phosphor_core::core::machine::FrontendMachine>),
    /// The second element is *this app's own* handle onto the audio
    /// `rboy::Device::enable_audio` was given (see `GbAudioSink`) --
    /// `rboy`'s audio path is push-based (a callback trait), unlike
    /// the other three cores' pull-based `audio_samples()`/
    /// `audio_buffer()`/`fill_audio()`, so this is what lets the app
    /// drain what the callback already pushed after each `do_cycle`
    /// burst.
    Gb(Box<rboy::device::Device>, Arc<Mutex<(Vec<f32>, Vec<f32>)>>),
    /// See `neogeo_core`'s own module doc comment for exactly what's
    /// real here (68000/Z80 CPUs, memory map, fix-layer video) and
    /// what isn't yet (sprites, sound, most cartridges' protection
    /// chips).
    NeoGeo(Box<NeoGeoMachine>),
}

/// Real SNES hardware's APU/S-DSP always renders audio at a fixed
/// 32000Hz -- confirmed directly off `super_sabicom::Snes::
/// audio_buffer().sample_rate` at runtime, not assumed -- and
/// `super_sabicom` has no `set_sample_rate`-style knob to resample
/// that internally the way `tetanes_core::ControlDeck` does for NES.
/// Queueing those samples straight into `AudioBridge` at 32000Hz while
/// the real audio thread drains the queue at the device's actual rate
/// (48000Hz here, a 1.5x mismatch) starves it roughly a third of the
/// time -- periodic silence gaps, i.e. exactly "glitchy sound" with a
/// perfectly fine frame rate, since video isn't rate-mismatched at
/// all. This is a small persistent linear resampler (state carried
/// across calls, same idea `sample_drum.rs`'s own linear-interpolation
/// playback already uses) that turns SNES's fixed 32000Hz stream into
/// the real device rate before it ever reaches the queue.
#[derive(Default)]
struct LinearResampler {
    /// Fractional read position into `pending`, in input frames (not
    /// samples -- one frame = one L+R pair here).
    pos: f32,
    /// Interleaved input samples not yet fully consumed, carried over
    /// from the previous call so resampling stays continuous across
    /// per-emulated-frame audio chunks instead of restarting (and
    /// clicking) at 0 every time.
    pending: Vec<f32>,
}

impl LinearResampler {
    /// `input`/output are both interleaved `channels`-wide frames.
    fn resample(&mut self, input: &[f32], in_rate: f32, out_rate: f32, channels: usize) -> Vec<f32> {
        if in_rate <= 0.0 || out_rate <= 0.0 || channels == 0 {
            return Vec::new();
        }
        self.pending.extend_from_slice(input);
        let in_frames = self.pending.len() / channels;
        if in_frames < 2 {
            return Vec::new();
        }
        let ratio = in_rate / out_rate;
        let mut out = Vec::new();
        while self.pos + 1.0 < in_frames as f32 {
            let i0 = self.pos as usize;
            let frac = self.pos - i0 as f32;
            for c in 0..channels {
                let a = self.pending[i0 * channels + c];
                let b = self.pending[(i0 + 1) * channels + c];
                out.push(a + (b - a) * frac);
            }
            self.pos += ratio;
        }
        let consumed_frames = (self.pos as usize).min(in_frames.saturating_sub(1));
        self.pending.drain(0..consumed_frames * channels);
        self.pos -= consumed_frames as f32;
        out
    }
}

struct RomEntry {
    name: String,
    path: PathBuf,
    /// Set only for `Console::Arcade` -- which registered
    /// `phosphor_machines` driver this directory's ROMs belong to (see
    /// `scan_arcade_roms`). NES/SNES entries load directly from `path`
    /// (one self-contained file); an Arcade entry loads via this
    /// machine's own `create` factory against a `RomSet` built from
    /// the whole directory instead.
    machine: Option<&'static phosphor_machines::registry::MachineEntry>,
    /// File size in bytes (0 for a folder-shaped game: arcade and Neo Geo).
    size_bytes: u64,
}

impl RomEntry {
    fn new(name: String, path: PathBuf, machine: Option<&'static phosphor_machines::registry::MachineEntry>) -> Self {
        let size_bytes = std::fs::metadata(&path).ok().filter(|m| m.is_file()).map_or(0, |m| m.len());
        RomEntry { name, path, machine, size_bytes }
    }
}

/// Recursively finds every file under `dir` matching one of
/// `extensions` (case-insensitive), sorted for a stable browse order --
/// same convention `sample_drum.rs`'s own `scan_samples` uses for its
/// (also user-supplied, also outside the repo) library.
fn scan_roms(dir: &Path, extensions: &[&str]) -> Vec<RomEntry> {
    let mut out = Vec::new();
    scan_dir(dir, extensions, &mut out);
    out
}

fn scan_dir(dir: &Path, extensions: &[&str], out: &mut Vec<RomEntry>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            scan_dir(&path, extensions, out);
        } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| extensions.iter().any(|ext| e.eq_ignore_ascii_case(ext))) {
            let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("?").to_string();
            out.push(RomEntry::new(name, path, None));
        }
    }
}

#[path = "retro_zip.rs"]
mod retro_zip;

/// Finds every registered `phosphor_machines` driver that has a
/// matching ROM directory under `dir` -- a MAME-format romset (e.g.
/// `pacman.zip`) extracted into a folder of the same name (see
/// `MachineEntry::rom_names`, which lists every valid name MAME itself
/// accepts for that game, in priority order). Registry-driven rather
/// than a hardcoded list, so a new machine `phosphor_machines` adds
/// upstream shows up here automatically the next time this crate is
/// updated, with zero changes to this app.
fn scan_arcade_roms(dir: &Path) -> Vec<RomEntry> {
    let mut out = Vec::new();
    for entry in phosphor_machines::registry::all() {
        for &rom_name in entry.rom_names {
            let candidate = dir.join(rom_name);
            if candidate.is_dir() {
                out.push(RomEntry::new(entry.name.to_string(), candidate, Some(entry)));
                break;
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Finds every subdirectory of `dir` that looks like a real Neo Geo
/// cartridge dump -- containing at least one file whose name ends in
/// `p1.rom` (case-insensitive; real dumps are conventionally named
/// like `256-p1.rom`, prefixed by the game's own MAME set number, so
/// matching the suffix rather than an exact name works across sets).
/// No registry exists for this the way `phosphor_machines` provides
/// for Arcade -- Neo Geo doesn't have an equivalent open catalog of
/// every cart's exact file layout -- so the folder's own name becomes
/// the display name directly, same as NES/SNES/GB's plain filename
/// convention.
fn scan_neogeo_roms(dir: &Path) -> Vec<RomEntry> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        // A cartridge can also be one `.zip` holding the same files (unpacked on load, see `retro_zip`).
        if path.is_file() && path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
            if retro_zip::has_suffix(&path, "p1.rom") {
                let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("?").to_string();
                out.push(RomEntry::new(name, path, None));
            }
            continue;
        }
        if !path.is_dir() {
            continue;
        }
        let Ok(files) = std::fs::read_dir(&path) else { continue };
        let has_p1 = files.flatten().any(|f| f.file_name().to_str().is_some_and(|n| n.to_ascii_lowercase().ends_with("p1.rom")));
        if has_p1 {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("?").to_string();
            out.push(RomEntry::new(name, path, None));
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Loads the specific ROM files `neogeo_core::NeoGeoMachine::new`
/// needs out of a cartridge folder `scan_neogeo_roms` already
/// confirmed contains at least a P1 ROM -- matching by filename suffix
/// (`p1.rom`, `p2.rom`, `m1.rom`, `s1.rom`, `c1.rom` through `c8.rom`,
/// and `v1.rom` through `v4.rom`, case-insensitive) rather than
/// requiring an exact naming convention, since the numeric prefix
/// varies by cart. Missing files simply come back empty --
/// `NeoGeoMachine::new` and `neogeo_core`'s decode functions already
/// treat an empty ROM as "no data for this yet" rather than panicking.
pub(crate) fn load_neogeo_cartridge(dir: &Path) -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>, Vec<Vec<u8>>, Vec<u8>) {
    let dir = &retro_zip::cartridge_dir(dir);
    let find = |suffix: &str| -> Vec<u8> {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .find(|f| f.file_name().to_str().is_some_and(|n| n.to_ascii_lowercase().ends_with(suffix)))
            .and_then(|f| std::fs::read(f.path()).ok())
            .unwrap_or_default()
    };
    let p1 = find("p1.rom");
    let p2 = find("p2.rom");
    let m1 = find("m1.rom");
    let s1 = find("s1.rom");
    let c_roms = (1..=8).map(|n| find(&format!("c{n}.rom"))).collect();
    // V-ROMs (ADPCM sample data) concatenate in order, same convention
    // as the C-ROMs' odd/even split in `concat_c_roms`.
    let v_rom = (1..=4).flat_map(|n| find(&format!("v{n}.rom"))).collect();
    (p1, p2, m1, s1, c_roms, v_rom)
}

/// Detects a Neo Geo cartridge's real protection chip -- no per-game
/// registry exists (see `scan_neogeo_roms`'s own doc comment), so this
/// combines the folder-name convention already used there with a real
/// structural check on the P2 ROM's own size. Only Metal Slug 3/3A's
/// NEO-SMA is implemented so far (see `neogeo_core::Protection`'s own
/// doc comment).
///
/// The name alone isn't enough: MAME's real, still-encrypted `mslug3`
/// romset splits its banked program data across two real 4MB chips
/// (`256-pg1.p1` + `256-pg2.p2`, 8MB combined -- confirmed directly
/// from MAME's own `ROM_START(mslug3)`) plus a real, separately-dumped
/// 256KB ROM embedded in the SMA chip itself (`green.neo-sma`) that
/// supplies part of the fixed bank; encrypted carts also have no S1
/// dump at all (an MVS board without SMA has none -- the fix layer's
/// graphics come from the C-ROMs instead). A folder named
/// "metalslug3"/"mslug3" but shaped like a single, already-decrypted
/// 4MB P2 with its own standalone S1 file (confirmed against a real,
/// legally-owned dump whose C/M/P/S/V file timestamps are all
/// 2001-2003 -- years before MAME's ~2008 public disclosure of the
/// NEO-SMA algorithm) is a pre-decrypted release, not a raw MAME dump:
/// running this project's own from-scratch SMA/CMC42 decryption
/// against data that's already been decrypted once just re-scrambles
/// it into garbage (confirmed: the CPU ran for 30,000,000 real
/// instructions afterward without a single VRAM or palette write).
/// Only apply SMA when the P2 data is actually large enough to be the
/// real encrypted layout.
pub(crate) fn detect_neogeo_protection(rom_name: &str, p2_len: usize) -> crate::apps::neogeo_core::Protection {
    let name_lower = rom_name.to_ascii_lowercase();
    let name_matches = name_lower.contains("mslug3") || name_lower.contains("metal slug 3") || name_lower.contains("metalslug3");
    if name_matches && p2_len >= 0x800000 {
        crate::apps::neogeo_core::Protection::SmaMslug3
    } else {
        crate::apps::neogeo_core::Protection::None
    }
}

/// `super_sabicom`'s frame buffer is `Color { r, g, b }` pixels, not
/// packed RGBA bytes -- converts once per frame into the same RGBA8
/// shape `blit_frame`/the Slint preview both already expect, so
/// neither has to know which core produced the pixels.
fn snes_frame_to_rgba(fb: &meru_interface::FrameBuffer) -> (usize, usize, Vec<u8>) {
    let mut rgba = Vec::with_capacity(fb.buffer.len() * 4);
    for c in &fb.buffer {
        rgba.extend_from_slice(&[c.r, c.g, c.b, 255]);
    }
    (fb.width, fb.height, rgba)
}

/// Both `phosphor_machines` and `rboy` render into a flat RGB24 buffer
/// (3 bytes/pixel, no alpha) rather than returning their own owned
/// pixel type -- converts into the same RGBA8 shape `blit_frame`/the
/// Slint preview both already expect.
fn rgb24_to_rgba(rgb: &[u8]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(rgb.len() / 3 * 4);
    for px in rgb.as_chunks::<3>().0 {
        rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
    }
    rgba
}

fn arcade_frame_to_rgba(machine: &dyn phosphor_core::core::machine::FrontendMachine) -> (usize, usize, Vec<u8>) {
    let (w, h) = machine.display_size();
    let mut rgb = vec![0u8; w as usize * h as usize * 3];
    machine.render_frame(&mut rgb);
    (w as usize, h as usize, rgb24_to_rgba(&rgb))
}

/// `rboy::device::Device::enable_audio` takes ownership of a `Box<dyn
/// AudioPlayer>`, calling `play()` from inside `do_cycle` whenever its
/// internal `blip_buf` mixer has a batch ready -- push-based, unlike
/// the other three cores' pull-based audio methods. This is the other
/// half of that callback: it just appends into a buffer this app kept
/// its own `Arc<Mutex<..>>` handle to (see `Deck::Gb`), so `tick()` can
/// drain what got pushed after each `do_cycle` burst, same as it pulls
/// from the other cores' own buffers.
struct GbAudioSink {
    buffer: Arc<Mutex<(Vec<f32>, Vec<f32>)>>,
    rate: u32,
}

impl rboy::AudioPlayer for GbAudioSink {
    fn play(&mut self, left_channel: &[f32], right_channel: &[f32]) {
        let mut buf = self.buffer.lock().unwrap();
        buf.0.extend_from_slice(left_channel);
        buf.1.extend_from_slice(right_channel);
    }
    fn samples_rate(&self) -> u32 {
        self.rate
    }
    fn underflowed(&self) -> bool {
        // Always "yes, give me fresh samples" -- this app has no
        // double-buffering of its own to protect; `tick()`'s own
        // `MAX_QUEUED_AUDIO_SAMPLES` cap already bounds the shared
        // ring buffer downstream.
        true
    }
}

/// A best-effort readable message out of a `catch_unwind` payload --
/// `panic!("{x}")`/`.expect("...")`-style panics carry a `&str` or
/// `String`, which covers the vast majority in practice (including
/// `super_sabicom`'s own arithmetic-overflow panics, which come from
/// the compiler's built-in overflow checks, not a custom message).
fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    payload.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_else(|| "core panicked (no message)".into())
}

/// Generic pad mapping for *any* registered `phosphor_machines` board --
/// unlike NES/SNES, arcade control schemes vary per game (a joystick
/// with 1 button, 2, 4, an 8-way vs 4-way stick, Coin/Start being
/// mandatory), so this reads each machine's own declared
/// `input_controls()` by *kind* (a real, typed enum -- `DigitalDirection`/
/// `Coin`/`Start`/`Action`/`Button` -- not a guess from its display
/// name) rather than hardcoding one game's layout. Coin/Start get fixed
/// pads (mandatory on every real cabinet: without a credit and a start
/// press, no game lets you move); the D-Pad gets its usual 0-3; every
/// other button-like control claims the next free pad in declaration
/// order. Player 2 and analog controls (trackball/spinner/wheel) are
/// deliberately out of scope for this first pass -- see the module doc
/// comment's own "not attempted yet" list.
fn apply_arcade_pad_input(machine: &mut dyn phosphor_core::core::machine::FrontendMachine, grid: &[bool; 16]) {
    use phosphor_core::core::machine::{Direction, InputEvent, InputKind};
    let mut next_button_pad = 4usize;
    for control in machine.input_controls() {
        if matches!(control.player, Some(player) if player != 1) {
            continue;
        }
        let pad = match control.kind {
            InputKind::DigitalDirection { direction: Direction::Up } => Some(0),
            InputKind::DigitalDirection { direction: Direction::Down } => Some(1),
            InputKind::DigitalDirection { direction: Direction::Left } => Some(2),
            InputKind::DigitalDirection { direction: Direction::Right } => Some(3),
            InputKind::Coin => Some(14),
            InputKind::Start => Some(15),
            InputKind::Action(_) | InputKind::Button => {
                if next_button_pad <= 13 {
                    let assigned = next_button_pad;
                    next_button_pad += 1;
                    Some(assigned)
                } else {
                    None // more buttons than this sim's 16 pads can cover -- extremely rare, drops the extras rather than panicking
                }
            }
            InputKind::Service | InputKind::AnalogAxis { .. } => None,
        };
        if let Some(pad) = pad {
            machine.handle_input(InputEvent::Button { id: control.id, pressed: grid[pad] });
        }
    }
}

// ===========================================================================================
// The app proper: menu, library, per-game settings, controls, save states, pacing, ports.
// ===========================================================================================

const NUM_SAVE_SLOTS: usize = 4;
/// Memory cards the Neo Geo menu offers (slot 0 is no card).
const NUM_CARD_SLOTS: usize = 4;
/// Turbo rates in presses per second.
const TURBO_RATES: [f32; 5] = [5.0, 7.5, 10.0, 15.0, 30.0];
const TURBO_NAMES: [&str; 5] = ["5 Hz", "7.5 Hz", "10 Hz", "15 Hz", "30 Hz"];
const SPEEDS: [f32; 4] = [0.5, 1.0, 1.5, 2.0];

/// Frames the clock may run in one UI tick to catch up: the frames a tick holds at this speed plus slack for jitter
/// (4 at 100%, a 66 ms stall), never a burst of eight.
fn catch_up_frames(speed: f32) -> usize {
    (speed * 3.0).ceil() as usize + 1
}
const SPEED_NAMES: [&str; 4] = ["50%", "100%", "150%", "200%"];
const LEAVE_NAMES: [&str; 2] = ["Pause", "Keep playing"];
/// The hardware pads Retro reads, in one place. The device's 4x4 pads, a gamepad's D-pad / shoulders /
/// Select / Start (controller_map.rs) and the computer keyboard (keys 1-4, Q-R, A-F, Z-V) all arrive as these.
mod pads {
    pub const UP: usize = 0;
    pub const DOWN: usize = 1;
    pub const LEFT: usize = 2;
    pub const RIGHT: usize = 3;
    pub const B: usize = 4;
    pub const A: usize = 5;
    pub const Y: usize = 6;
    pub const X: usize = 7;
    pub const L: usize = 8;
    pub const R: usize = 9;
    pub const SELECT: usize = 10;
    pub const START: usize = 11;
    pub const TURBO_A: usize = 12;
    pub const TURBO_B: usize = 13;
    pub const COIN: usize = 14;
    pub const START_2: usize = 15;
}
/// How far the joystick must be pushed to count as a D-pad direction.
const STICK_DEADZONE: f32 = 0.5;
/// Mod-bus input jacks that press a pad, in pad order: `(jack name, pad)`.
const BUTTON_JACKS: [(&str, usize); 8] = [
    ("Retro: Up", pads::UP),
    ("Retro: Down", pads::DOWN),
    ("Retro: Left", pads::LEFT),
    ("Retro: Right", pads::RIGHT),
    ("Retro: A", pads::A),
    ("Retro: B", pads::B),
    ("Retro: Select", pads::SELECT),
    ("Retro: Start", pads::START),
];
const OUT_LEVEL: &str = "Retro: Level";
const OUT_HIT: &str = "Retro: Sound Trig";
const OUT_LUMA: &str = "Retro: Luma";
const OUT_BUTTONS: &str = "Retro: Buttons";
const IN_VOLUME: &str = "Retro: Volume";
const IN_PAUSE: &str = "Retro: Pause";
const IN_RESET: &str = "Retro: Reset";
/// Saves a changed per-game setting this many UI frames after the last change.
const SETTINGS_FLUSH_TICKS: u32 = 45;

impl Console {
    fn slug(self) -> &'static str {
        match self {
            Console::Nes => "nes",
            Console::Snes => "snes",
            Console::Arcade => "arcade",
            Console::Gb => "gb",
            Console::NeoGeo => "neogeo",
        }
    }
    /// What the save slots hold for this system (the menu says it).
    fn state_kind(self) -> &'static str {
        match self {
            _ => "slot",
        }
    }
}

/// The folders ROMs are looked for in, each holding one folder per system (`nes`, `snes`, `arcade`, `gb`,
/// `neogeo`): the project's own `roms/` (never committed) and the SD card's `roms/`.
fn default_roots() -> Vec<PathBuf> {
    vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("roms"), crate::apps::sd_browser::sd_root().join("roms")]
}

fn default_saves_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("saves")
}

fn scan_console(console: Console, roots: &[PathBuf]) -> Vec<RomEntry> {
    let mut out: Vec<RomEntry> = Vec::new();
    for root in roots {
        let dir = root.join(console.slug());
        let found = match console {
            Console::Arcade => scan_arcade_roms(&dir),
            Console::NeoGeo => scan_neogeo_roms(&dir),
            _ => scan_roms(&dir, console.extensions()),
        };
        for r in found {
            if !out.iter().any(|o| o.name == r.name) {
                out.push(r);
            }
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

/// What the user supplied for the Neo Geo system, from `roms/neogeo/bios` of any root: the BIOS (a 128 KB dump such
/// as `sp-s2.sp1` or `uni-bios_*.rom`), and optionally `sfix.sfix` (the system's own fix layer font) and
/// `000-lo.lo` (its sprite shrink table). Each is empty when there is none. Nothing here ships with the project.
#[derive(Default, Clone)]
struct NeoGeoSystem {
    bios: Vec<u8>,
    bios_name: String,
    sfix: Vec<u8>,
    lo: Vec<u8>,
}

fn find_neogeo_system(roots: &[PathBuf]) -> NeoGeoSystem {
    let mut sys = NeoGeoSystem::default();
    for root in roots {
        let dir = root.join("neogeo").join("bios");
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut files: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        files.sort();
        for p in files {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
            if name.starts_with('.') {
                continue;
            }
            let is_sfix = name.starts_with("sfix");
            let is_lo = name.ends_with(".lo");
            let is_z80 = name.starts_with("sm1");
            let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            if is_sfix && sys.sfix.is_empty() {
                sys.sfix = std::fs::read(&p).unwrap_or_default();
            } else if is_lo && sys.lo.is_empty() {
                sys.lo = std::fs::read(&p).unwrap_or_default();
            } else if !is_sfix && !is_lo && !is_z80 && sys.bios.is_empty() && size >= 0x20000 {
                sys.bios = std::fs::read(&p).unwrap_or_default();
                sys.bios_name = name;
            }
        }
    }
    sys
}

/// A file name made of what every file system takes.
fn safe_name(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ' | '(' | ')') { c } else { '_' }).collect()
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("couldn't create {}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// What is kept per game (`saves/<system>/<game>.settings.json`).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct GameSettings {
    scale: usize,
    filter: usize,
    volume: f32,
    speed: usize,
    turbo: usize,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self { scale: 0, filter: 0, volume: 0.8, speed: 1, turbo: 2 }
    }
}

impl GameSettings {
    /// A file from an older or damaged save can hold anything: bring every field back into range.
    fn sanitized(mut self) -> Self {
        self.scale = self.scale.min(video::SCALE_NAMES.len() - 1);
        self.filter = self.filter.min(video::FILTER_NAMES.len() - 1);
        self.speed = self.speed.min(SPEEDS.len() - 1);
        self.turbo = self.turbo.min(TURBO_RATES.len() - 1);
        self.volume = if self.volume.is_finite() { self.volume.clamp(0.0, 1.0) } else { 0.8 };
        self
    }
}

/// What is kept for the app as a whole (`saves/retro.json`).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Global {
    console: usize,
    /// The last game picked on each system, by name.
    last: std::collections::BTreeMap<String, String>,
    keep_playing: bool,
    /// On-screen buttons in the game view: 0 Auto (shown until a key or the stick is used), 1 On, 2 Off.
    touch: usize,
    /// The Neo Geo memory card in the slot: 0 none, 1 to `NUM_CARD_SLOTS` the card kept in `saves/neogeo/memcard-N.bin`.
    /// One card works in every game, as a real one does.
    card: usize,
}

/// The controls as the games see them: what is held, whatever device it came from.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Pad {
    grid: [bool; 16],
}

/// The pads a game reads: the 4x4 grid, the joystick as a D-pad, the shoulders as L / R, the mod-bus button
/// jacks, and the two turbo keys as the primary face buttons pressed at the turbo rate. `turbo_on` is the
/// phase of the turbo clock (the rate is the setting's).
fn effective_pad(input: &Input, jacks: &[bool; 8], turbo_on: bool, turbo_allowed: bool) -> Pad {
    let mut g = input.grid;
    let [sx, sy] = input.stick;
    g[pads::LEFT] |= sx < -STICK_DEADZONE;
    g[pads::RIGHT] |= sx > STICK_DEADZONE;
    g[pads::DOWN] |= sy < -STICK_DEADZONE;
    g[pads::UP] |= sy > STICK_DEADZONE;
    g[pads::L] |= input.shoulders[0];
    g[pads::R] |= input.shoulders[1];
    for (&on, (_, pad)) in jacks.iter().zip(BUTTON_JACKS.iter()) {
        g[*pad] |= on;
    }
    if turbo_allowed {
        let (ta, tb) = (g[pads::TURBO_A], g[pads::TURBO_B]);
        g[pads::A] |= ta && turbo_on;
        g[pads::B] |= tb && turbo_on;
        // Held turbo keys are not buttons of their own on these systems.
        g[pads::TURBO_A] = false;
        g[pads::TURBO_B] = false;
    }
    // Opposite directions cancel, as on a real D-pad.
    if g[pads::LEFT] && g[pads::RIGHT] {
        g[pads::LEFT] = false;
        g[pads::RIGHT] = false;
    }
    if g[pads::UP] && g[pads::DOWN] {
        g[pads::UP] = false;
        g[pads::DOWN] = false;
    }
    Pad { grid: g }
}

impl RomEntry {
    fn size_text(&self) -> String {
        if self.size_bytes == 0 {
            "folder".into()
        } else if self.size_bytes < 1024 * 1024 {
            format!("{} KB", self.size_bytes.div_ceil(1024))
        } else {
            format!("{:.1} MB", self.size_bytes as f32 / 1048576.0)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    Console,
    Library,
    Play,
    SaveSlot,
    SaveState,
    LoadState,
    Reset,
    MemoryCard,
    Scale,
    Filter,
    Volume,
    Speed,
    Turbo,
    TouchControls,
    Leaving,
}
const MENU: [Row; 15] = [
    Row::Console,
    Row::Library,
    Row::Play,
    Row::SaveSlot,
    Row::SaveState,
    Row::LoadState,
    Row::Reset,
    Row::MemoryCard,
    Row::Scale,
    Row::Filter,
    Row::Volume,
    Row::Speed,
    Row::Turbo,
    Row::TouchControls,
    Row::Leaving,
];

impl Row {
    fn label(self) -> &'static str {
        match self {
            Row::Console => "System",
            Row::Library => "Library",
            Row::Play => "Play",
            Row::SaveSlot => "Save Slot",
            Row::SaveState => "Save",
            Row::LoadState => "Load",
            Row::Reset => "Reset",
            Row::MemoryCard => "Memory Card",
            Row::Scale => "Scale",
            Row::Filter => "Filter",
            Row::Volume => "Volume",
            Row::Speed => "Speed",
            Row::Turbo => "Turbo Rate",
            Row::TouchControls => "Touch Controls",
            Row::Leaving => "On Leaving",
        }
    }
}

// ===========================================================================================
// Touch controls: the buttons drawn over the full-screen game view (the Slint `RetroGameView`)
// ===========================================================================================

/// The smallest side of any on-screen button, in panel pixels (a fingertip).
pub const TOUCH_MIN_PX: i32 = 36;
const TOUCH_MODE_NAMES: [&str; 3] = ["Auto", "On", "Off"];
/// Pointer codes of the game view (`slint_pointer_pick`): 100 + pad presses it, 200 + pad lets go.
const TOUCH_PRESS: i32 = 100;
const TOUCH_RELEASE: i32 = 200;
/// Opens the menu.
const TOUCH_MENU: i32 = 300;
/// A tap on the picture itself: shows the buttons (Auto), or opens the menu when the buttons are Off.
const TOUCH_PICTURE: i32 = 301;
/// Pauses or resumes.
const TOUCH_PAUSE: i32 = 302;
/// Lets go of every button.
const TOUCH_ALL_UP: i32 = 310;

#[derive(Clone, Debug, PartialEq)]
struct TouchButton {
    /// A pad index (0..16) for a game button, or one of the TOUCH_ codes.
    code: i32,
    label: String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

/// Where the buttons go on the 800x480 panel for a system. `arcade_buttons` is how many buttons the arcade
/// board declares (at most 10 are drawn).
fn touch_layout(console: Console, arcade_buttons: usize, paused: bool) -> Vec<TouchButton> {
    let mut v: Vec<TouchButton> = Vec::new();
    let mut add = |code: i32, label: &str, x: i32, y: i32, w: i32, h: i32| v.push(TouchButton { code, label: label.to_string(), x, y, w, h });
    add(TOUCH_MENU, "MENU", 300, 8, 96, 44);
    add(TOUCH_PAUSE, if paused { "RESUME" } else { "PAUSE" }, 404, 8, 96, 44);
    // the D-pad, bottom left: 64 px cells around (110, 360)
    add(pads::UP as i32, "\u{25B2}", 78, 264, 64, 64);
    add(pads::DOWN as i32, "\u{25BC}", 78, 392, 64, 64);
    add(pads::LEFT as i32, "\u{25C0}", 14, 328, 64, 64);
    add(pads::RIGHT as i32, "\u{25B6}", 142, 328, 64, 64);
    // the four face cells, bottom right
    let (top, bottom, left, right) = ((658, 264), (658, 392), (594, 328), (722, 328));
    let mut face = |pad: usize, label: &str, at: (i32, i32)| add(pad as i32, label, at.0, at.1, 64, 64);
    match console {
        Console::Nes | Console::Gb => {
            face(pads::B, "B", left);
            face(pads::A, "A", right);
        }
        Console::Snes => {
            face(pads::X, "X", top);
            face(pads::B, "B", bottom);
            face(pads::Y, "Y", left);
            face(pads::A, "A", right);
        }
        Console::NeoGeo => {
            face(pads::A, "A", left);
            face(pads::B, "B", bottom);
            face(pads::X, "C", right);
            face(pads::Y, "D", top);
        }
        Console::Arcade => {
            for i in 0..arcade_buttons.min(10) {
                let (col, row) = ((i % 3) as i32, (i / 3) as i32);
                face(4 + i, &format!("{}", i + 1), (594 + col * 64, 392 - row * 64));
            }
        }
    }
    let (sel, start, sel_label) = match console {
        Console::Arcade => (pads::COIN, pads::START_2, "COIN"),
        Console::NeoGeo => (pads::SELECT, pads::START, "COIN"),
        _ => (pads::SELECT, pads::START, "SELECT"),
    };
    add(sel as i32, sel_label, 292, 420, 100, 44);
    add(start as i32, "START", 408, 420, 100, 44);
    if console == Console::Snes {
        add(pads::L as i32, "L", 8, 8, 110, 44);
        add(pads::R as i32, "R", 682, 8, 110, 44);
    }
    v
}

/// The Files app asks Retro to open a ROM: the path waits here until Retro is entered.
static REQUESTED_ROM: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Asks Retro to load `path` next time it is entered (used by the Files app on a ROM file). Returns whether
/// the file's extension is one of Retro's systems.
pub fn request_rom(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    // A Neo Geo game is a folder of ROM files (the same folders the Library lists), or a .zip of them.
    let known = is_neogeo_folder(path) || CONSOLES.iter().any(|c| c.extensions().contains(&ext.as_str()));
    if known {
        *REQUESTED_ROM.lock().unwrap_or_else(|e| e.into_inner()) = Some(path.to_path_buf());
    }
    known
}

/// Whether `path` is a Neo Geo cartridge folder: a directory holding a file that ends in `p1.rom`.
fn is_neogeo_folder(path: &Path) -> bool {
    path.is_dir() && std::fs::read_dir(path).is_ok_and(|d| d.flatten().any(|f| f.file_name().to_str().is_some_and(|n| n.to_ascii_lowercase().ends_with("p1.rom"))))
}

fn console_of_ext(ext: &str) -> Option<Console> {
    let ext = ext.to_ascii_lowercase();
    CONSOLES.iter().copied().find(|c| c.extensions().contains(&ext.as_str()))
}

struct Jacks {
    buttons: Vec<crate::modbus::GateJack>,
    pause: crate::modbus::GateJack,
    reset: crate::modbus::GateJack,
    volume: crate::modbus::CvJack,
}

pub struct RetroApp {
    sensitivity: Arc<AtomicF32>,
    nav_speed: Arc<AtomicF32>,
    list: ParamList,
    console: Console,
    roms: Vec<RomEntry>,
    /// Indices into `roms` that match the library search.
    view: Vec<usize>,
    search: String,
    rom_index: usize,
    save_slot: usize,
    slot_saved: [bool; NUM_SAVE_SLOTS],
    settings: GameSettings,
    settings_key: String,
    settings_flush: Option<u32>,
    global: Global,
    shared: Arc<audio::Shared>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    modbus: Arc<ModBus>,
    outs: audio::Outs,
    src_luma: Option<usize>,
    src_buttons: Option<usize>,
    jacks: Jacks,
    deck: Option<Deck>,
    loaded_rom_name: Option<String>,
    /// The system of the running game (the menu's System row can show another one).
    loaded_console: Option<Console>,
    running: bool,
    /// Paused by leaving the app (and so resumed on coming back), not by the player.
    auto_paused: bool,
    active: bool,
    configured_sample_rate: f32,
    last_frame: Option<(usize, usize, Vec<u8>)>,
    frame_gen: u64,
    frames_total: u64,
    /// The last frame placed on the 800x480 panel, and what it was made from.
    composed: Vec<u8>,
    composed_key: Option<(u64, usize, usize)>,
    status: String,
    last_tick: Instant,
    frame_accum: f32,
    /// Whether the menu or library is showing (`true`) or the game fills the screen (`false`).
    menu_visible: bool,
    in_library: bool,
    resampler: LinearResampler,
    gb_prev_grid: [bool; 16],
    /// The memory card slot (0 none) that is in the running Neo Geo, so its file is the one written back.
    card_in: usize,
    /// The pads held on the last tick, so frames run for the app in the background keep their input.
    held: Input,
    /// Pads held by the on-screen buttons (touch), merged into `held` every tick.
    touch: [bool; 16],
    /// A key, pad or the stick was used since the last touch: the Auto mode hides the on-screen buttons.
    touch_hw: bool,
    roots: Vec<PathBuf>,
    saves_root: PathBuf,
}

impl RetroApp {
    pub fn new(sensitivity: Arc<AtomicF32>, nav_speed: Arc<AtomicF32>, modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>) -> Self {
        Self::with_roots(sensitivity, nav_speed, modbus, audio_bus, mixer_bus, default_roots(), default_saves_root())
    }

    pub fn with_roots(sensitivity: Arc<AtomicF32>, nav_speed: Arc<AtomicF32>, modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>, roots: Vec<PathBuf>, saves_root: PathBuf) -> Self {
        let (mix_level, ext_mix_level) = mixer_bus.register("Retro", &modbus);
        let outs = audio::Outs { level: modbus.declare_source("Retro", OUT_LEVEL), hit: modbus.declare_source("Retro", OUT_HIT) };
        let src_luma = modbus.declare_source("Retro", OUT_LUMA);
        let src_buttons = modbus.declare_source("Retro", OUT_BUTTONS);
        let jacks = Jacks {
            buttons: BUTTON_JACKS.iter().map(|(n, _)| crate::modbus::GateJack::register(&modbus, n)).collect(),
            pause: crate::modbus::GateJack::register(&modbus, IN_PAUSE),
            reset: crate::modbus::GateJack::register(&modbus, IN_RESET),
            volume: crate::modbus::CvJack::register(&modbus, IN_VOLUME),
        };
        let global: Global = std::fs::read(saves_root.join("retro.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let console = CONSOLES[global.console.min(CONSOLES.len() - 1)];
        let mut app = Self {
            sensitivity,
            nav_speed,
            list: ParamList::new(),
            console,
            roms: Vec::new(),
            view: Vec::new(),
            search: String::new(),
            rom_index: 0,
            save_slot: 0,
            slot_saved: [false; NUM_SAVE_SLOTS],
            settings: GameSettings::default(),
            settings_key: String::new(),
            settings_flush: None,
            global,
            shared: Arc::new(audio::Shared::new()),
            mix_level,
            ext_mix_level,
            bus_out: audio_bus.register("Retro"),
            modbus,
            outs,
            src_luma,
            src_buttons,
            jacks,
            deck: None,
            loaded_rom_name: None,
            loaded_console: None,
            running: false,
            auto_paused: false,
            active: false,
            configured_sample_rate: 48_000.0,
            last_frame: None,
            frame_gen: 0,
            frames_total: 0,
            composed: Vec::new(),
            composed_key: None,
            status: String::new(),
            last_tick: Instant::now(),
            frame_accum: 0.0,
            menu_visible: true,
            in_library: false,
            resampler: LinearResampler::default(),
            gb_prev_grid: [false; 16],
            card_in: 0,
            held: Input::default(),
            touch: [false; 16],
            touch_hw: false,
            roots,
            saves_root,
        };
        app.rescan_roms();
        app
    }

    // ----------------------------------------------------------------------------- library

    fn saves_dir(&self, console: Console) -> PathBuf {
        self.saves_root.join(console.slug())
    }

    fn state_path(&self, console: Console, rom_name: &str, slot: usize) -> PathBuf {
        self.saves_dir(console).join(format!("{}.slot{slot}.state", safe_name(rom_name)))
    }

    fn settings_path(&self, console: Console, rom_name: &str) -> PathBuf {
        self.saves_dir(console).join(format!("{}.settings.json", safe_name(rom_name)))
    }

    fn rom_name(&self) -> &str {
        self.roms.get(self.rom_index).map(|r| r.name.as_str()).unwrap_or("(none)")
    }

    fn no_selection_status(&self) -> String {
        if self.console == Console::NeoGeo && find_neogeo_system(&self.roots).bios.is_empty() {
            return "Neo Geo needs your own BIOS dump in roms/neogeo/bios/ (project or SD card); games in roms/neogeo/<name>/".into();
        }
        if self.roms.is_empty() {
            format!("no {} games: copy your own ROMs to roms/{} or the SD card's roms/{}", self.console.name(), self.console.slug(), self.console.slug())
        } else {
            "pick a game, press to play".into()
        }
    }

    fn apply_search(&mut self) {
        let q = self.search.to_lowercase();
        self.view = (0..self.roms.len()).filter(|&i| q.is_empty() || self.roms[i].name.to_lowercase().contains(&q)).collect();
    }

    /// Re-scans the current system's library, keeping the selection by name.
    fn rescan_roms(&mut self) {
        let previous = self.roms.get(self.rom_index).map(|r| r.name.clone()).or_else(|| self.global.last.get(self.console.slug()).cloned());
        self.roms = scan_console(self.console, &self.roots);
        self.apply_search();
        self.rom_index = previous.as_deref().and_then(|name| self.roms.iter().position(|r| r.name == name)).unwrap_or(0);
        self.load_game_settings();
        if self.loaded_rom_name.is_none() {
            self.status = self.no_selection_status();
        }
    }

    fn select_rom(&mut self, index: usize) {
        if index < self.roms.len() && index != self.rom_index {
            self.flush_settings();
            self.rom_index = index;
            self.load_game_settings();
        }
    }

    /// The settings key: the game being played, else the selected one, else the defaults.
    fn current_key(&self) -> String {
        match (&self.loaded_rom_name, self.roms.get(self.rom_index)) {
            (Some(n), _) => n.clone(),
            (None, Some(r)) => r.name.clone(),
            _ => "_default".into(),
        }
    }

    fn settings_console(&self) -> Console {
        self.loaded_console.unwrap_or(self.console)
    }

    fn load_game_settings(&mut self) {
        let key = self.current_key();
        let console = self.settings_console();
        self.settings = std::fs::read(self.settings_path(console, &key)).ok().and_then(|b| serde_json::from_slice::<GameSettings>(&b).ok()).unwrap_or_default().sanitized();
        self.settings_key = key;
        self.settings_flush = None;
        self.refresh_slots();
        self.push_settings_to_audio();
    }

    fn touch_settings(&mut self) {
        self.settings_flush = Some(SETTINGS_FLUSH_TICKS);
        self.composed_key = None;
        self.push_settings_to_audio();
    }

    fn flush_settings(&mut self) {
        if self.settings_flush.take().is_some() {
            let path = self.settings_path(self.settings_console(), &self.settings_key.clone());
            if let Ok(json) = serde_json::to_vec_pretty(&self.settings) {
                if let Err(e) = write_atomic(&path, &json) {
                    self.status = format!("couldn't keep settings: {e}");
                }
            }
        }
    }

    fn save_global(&mut self) {
        self.global.console = CONSOLES.iter().position(|&c| c == self.console).unwrap_or(0);
        if let Some(r) = self.roms.get(self.rom_index) {
            self.global.last.insert(self.console.slug().into(), r.name.clone());
        }
        if let Ok(json) = serde_json::to_vec_pretty(&self.global) {
            let _ = write_atomic(&self.saves_root.join("retro.json"), &json);
        }
    }

    fn push_settings_to_audio(&mut self) {
        let cv = self.jacks.volume.read().map(|v| v.clamp(0.0, 1.0)).unwrap_or(1.0);
        self.shared.volume.set(self.settings.volume * cv);
        self.shared.muted.store((SPEEDS[self.settings.speed] - 1.0).abs() > 0.01, Ordering::Relaxed);
    }

    fn refresh_slots(&mut self) {
        let console = self.settings_console();
        let name = self.settings_key.clone();
        for s in 0..NUM_SAVE_SLOTS {
            self.slot_saved[s] = self.state_path(console, &name, s).is_file();
        }
    }

    // ----------------------------------------------------------------------------- games

    fn load_selected_rom(&mut self) {
        let Some(rom) = self.roms.get(self.rom_index) else {
            self.status = self.no_selection_status();
            return;
        };
        self.load_rom_entry(self.rom_index, rom.path.clone(), rom.name.clone(), rom.machine);
    }

    fn load_rom_entry(&mut self, index: usize, rom_path: PathBuf, rom_name: String, machine_entry: Option<&'static phosphor_machines::registry::MachineEntry>) {
        self.flush_settings();
        let console = self.console;
        let rate = self.configured_sample_rate.max(1.0);
        let system = if console == Console::NeoGeo { find_neogeo_system(&self.roots) } else { NeoGeoSystem::default() };
        let bios_missing = console == Console::NeoGeo && system.bios.is_empty();
        let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<Deck, String> {
            match console {
                Console::Nes => {
                    let mut deck = ControlDeck::new();
                    deck.set_sample_rate(rate);
                    deck.load_rom_path(&rom_path).map(|_| Deck::Nes(Box::new(deck))).map_err(|e| e.to_string())
                }
                Console::Snes => std::fs::read(&rom_path)
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| super_sabicom::Snes::try_from_file(&bytes, None, &Default::default()).map_err(|e| e.to_string()))
                    .map(|snes| Deck::Snes(Box::new(snes))),
                Console::Arcade => match machine_entry {
                    Some(entry) => phosphor_machines::rom_loader::RomSet::from_directory(&rom_path)
                        .map_err(|e| e.to_string())
                        .and_then(|romset| (entry.create)(&romset).map_err(|e| e.to_string()))
                        .map(Deck::Arcade),
                    None => Err("this entry has no machine driver attached".into()),
                },
                Console::Gb => std::fs::read(&rom_path).map_err(|e| e.to_string()).and_then(|bytes| {
                    // Always CGB mode: a Game Boy Color runs plain Game Boy cartridges too.
                    rboy::device::Device::new_cgb_from_buffer(bytes, false, None).map_err(|e| e.to_string()).map(|mut device| {
                        let sink_buf = Arc::new(Mutex::new((Vec::new(), Vec::new())));
                        device.enable_audio(Box::new(GbAudioSink { buffer: Arc::clone(&sink_buf), rate: rate as u32 }), true);
                        Deck::Gb(Box::new(device), sink_buf)
                    })
                }),
                Console::NeoGeo => {
                    let (p1, p2, m1, s1, c_roms, v_rom) = load_neogeo_cartridge(&rom_path);
                    if p1.is_empty() {
                        Err("no P1 ROM found in this cartridge folder".into())
                    } else {
                        let protection = detect_neogeo_protection(&rom_name, p2.len());
                        let mut machine = NeoGeoMachine::new(p1, p2, m1, s1, c_roms, v_rom, protection, system.bios.clone());
                        machine.set_system_roms(system.sfix.clone(), system.lo.clone());
                        Ok(Deck::NeoGeo(Box::new(machine)))
                    }
                }
            }
        }))
        .unwrap_or_else(|p| Err(format!("the core crashed while loading: {}", panic_message(p))));
        match built {
            Ok(deck) => {
                self.rom_index = index.min(self.roms.len().saturating_sub(1));
                self.loaded_rom_name = Some(rom_name.clone());
                self.loaded_console = Some(console);
                self.deck = Some(deck);
                self.restore_backup();
                self.card_in = 0;
                self.insert_card();
                self.running = true;
                self.auto_paused = false;
                self.last_frame = None;
                self.composed_key = None;
                self.frame_accum = 0.0;
                self.frames_total = 0;
                self.last_tick = Instant::now();
                self.shared.ring.clear();
                self.resampler = LinearResampler::default();
                self.gb_prev_grid = [false; 16];
                self.status = if bios_missing { format!("playing {rom_name} without a BIOS: put your own dump in roms/neogeo/bios/") } else { format!("playing {rom_name}") };
                self.menu_visible = false;
                self.in_library = false;
                self.load_game_settings();
                self.save_global();
            }
            Err(e) => {
                self.deck = None;
                self.loaded_rom_name = None;
                self.loaded_console = None;
                self.running = false;
                self.status = format!("couldn't load {rom_name}: {e}");
            }
        }
    }

    /// Where the loaded Neo Geo game keeps its backup RAM (`saves/neogeo/<game>.backup`): the high scores, settings
    /// and credits the BIOS stores, which then survive between sessions without a save state.
    fn backup_path(&self) -> Option<PathBuf> {
        Some(self.saves_dir(Console::NeoGeo).join(format!("{}.backup", safe_name(self.loaded_rom_name.as_ref()?))))
    }

    /// Where memory card `slot` (1 to `NUM_CARD_SLOTS`) is kept: 2 KB in `saves/neogeo/memcard-<slot>.bin`.
    fn card_path(&self, slot: usize) -> PathBuf {
        self.saves_dir(Console::NeoGeo).join(format!("memcard-{slot}.bin"))
    }

    /// Writes the inserted card back to its file if the game changed it.
    fn flush_card(&mut self) {
        let path = self.card_path(self.card_in);
        if self.card_in == 0 {
            return;
        }
        if let Some(Deck::NeoGeo(m)) = self.deck.as_mut() {
            if let Some(bytes) = m.take_memory_card_if_dirty() {
                let _ = write_atomic(&path, &bytes);
            }
        }
    }

    /// Puts the card the menu picked into the running Neo Geo (taking the old one out first, written back), or
    /// takes the card out. A card file that does not exist yet starts blank.
    fn insert_card(&mut self) {
        self.flush_card();
        let slot = self.global.card.min(NUM_CARD_SLOTS);
        let path = self.card_path(slot);
        let bytes = if slot == 0 { None } else { Some(std::fs::read(&path).unwrap_or_default()) };
        if let Some(Deck::NeoGeo(m)) = self.deck.as_mut() {
            m.insert_memory_card(bytes.as_deref());
            self.card_in = slot;
        } else {
            self.card_in = 0;
        }
    }

    fn restore_backup(&mut self) {
        let Some(path) = self.backup_path() else { return };
        if let Some(Deck::NeoGeo(m)) = self.deck.as_mut() {
            if let Ok(bytes) = std::fs::read(&path) {
                m.restore_backup(&bytes);
            }
        }
    }

    fn flush_backup(&mut self) {
        self.flush_card();
        let Some(path) = self.backup_path() else { return };
        if let Some(Deck::NeoGeo(m)) = self.deck.as_mut() {
            if let Some(bytes) = m.take_backup_if_dirty() {
                let _ = write_atomic(&path, &bytes);
            }
        }
    }

    /// Stops the running game and goes back to the menu.
    fn unload(&mut self) {
        self.flush_backup();
        self.flush_settings();
        self.deck = None;
        self.loaded_rom_name = None;
        self.loaded_console = None;
        self.running = false;
        self.auto_paused = false;
        self.last_frame = None;
        self.composed_key = None;
        self.shared.ring.clear();
        self.menu_visible = true;
        self.load_game_settings();
    }

    /// Plays the selected game, or comes back to it when it is already the one running.
    fn play_selected(&mut self) {
        if self.loaded_rom_name.as_deref() == self.roms.get(self.rom_index).map(|r| r.name.as_str()) && self.loaded_console == Some(self.console) && self.deck.is_some() {
            self.running = true;
            self.auto_paused = false;
            self.menu_visible = false;
            self.in_library = false;
            self.status = format!("playing {}", self.rom_name());
        } else {
            self.load_selected_rom();
        }
    }

    fn reset(&mut self) {
        if self.loaded_rom_name.is_some() && self.loaded_console == Some(self.console) {
            let name = self.rom_name().to_string();
            self.load_selected_rom();
            if self.deck.is_some() {
                self.status = format!("reset {name}");
            }
        } else if self.loaded_rom_name.is_some() {
            // The System row shows another system: reset the game that is running.
            let console = self.console;
            self.console = self.loaded_console.unwrap_or(console);
            let name = self.loaded_rom_name.clone().unwrap_or_default();
            self.rescan_roms_keep(&name);
            self.load_selected_rom();
        } else {
            self.status = "no game to reset".into();
        }
    }

    fn rescan_roms_keep(&mut self, name: &str) {
        self.roms = scan_console(self.console, &self.roots);
        self.apply_search();
        if let Some(i) = self.roms.iter().position(|r| r.name == name) {
            self.rom_index = i;
        }
    }

    fn set_console(&mut self, console: Console) {
        if console == self.console {
            return;
        }
        self.flush_settings();
        self.save_global();
        self.console = console;
        self.search.clear();
        self.roms = Vec::new();
        self.rom_index = 0;
        self.rescan_roms();
        self.list.selected = MENU.iter().position(|&r| r == Row::Library).unwrap_or(0);
    }

    fn state_supported(&self) -> bool {
        self.loaded_console.is_some()
    }

    fn save_state(&mut self) {
        let slot = self.save_slot;
        let (Some(console), Some(rom_name)) = (self.loaded_console, self.loaded_rom_name.clone()) else {
            self.status = "no game running to save".into();
            return;
        };
        let path = self.state_path(console, &rom_name, slot);
        let Some(deck) = self.deck.as_mut() else {
            self.status = "no game running to save".into();
            return;
        };
        let bytes: Result<Vec<u8>, String> = match deck {
            Deck::Nes(deck) => {
                let mut buf = Vec::new();
                deck.save_state(&mut buf).map(|_| buf).map_err(|e| e.to_string())
            }
            Deck::Snes(snes) => Ok(snes.save_state()),
            Deck::Arcade(machine) => machine.save_state().ok_or_else(|| "this game doesn't support save states".to_string()),
            // The whole console (CPU, video, sound registers, cartridge RAM), as rboy's own serde snapshot.
            Deck::Gb(device, _) => {
                let mut buf = Vec::new();
                ciborium::into_writer(&**device, &mut buf).map(|_| buf).map_err(|e| e.to_string())
            }
            Deck::NeoGeo(machine) => Ok(machine.save_state()),
        };
        match bytes.and_then(|b| write_atomic(&path, &b)) {
            Ok(()) => {
                self.status = format!("saved state to slot {}", slot + 1);
                self.slot_saved[slot] = true;
            }
            Err(e) => self.status = format!("save failed: {e}"),
        }
    }

    fn load_state(&mut self) {
        let slot = self.save_slot;
        let (Some(console), Some(rom_name)) = (self.loaded_console, self.loaded_rom_name.clone()) else {
            self.status = "no game running to load onto".into();
            return;
        };
        let path = self.state_path(console, &rom_name, slot);
        let gb_rate = self.configured_sample_rate.max(1.0) as u32;
        let Some(deck) = self.deck.as_mut() else {
            self.status = "no game running to load onto".into();
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            self.status = format!("slot {} is empty", slot + 1);
            return;
        };
        let result: Result<(), String> = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match deck {
            Deck::Nes(deck) => deck.load_state(std::io::Cursor::new(bytes)).map_err(|e| e.to_string()),
            Deck::Snes(snes) => snes.load_state(&bytes).map_err(|e| e.to_string()),
            Deck::Arcade(machine) => machine.load_state(&bytes).map_err(|e| e.to_string()),
            Deck::Gb(device, sink) => match ciborium::de::from_reader::<rboy::device::Device, _>(std::io::Cursor::new(&bytes)) {
                Ok(mut fresh) => {
                    // The snapshot has no audio output (it is not part of the console): attach the same sink again.
                    fresh.enable_audio(Box::new(GbAudioSink { buffer: Arc::clone(sink), rate: gb_rate }), true);
                    **device = fresh;
                    let mut buf = sink.lock().unwrap_or_else(|e| e.into_inner());
                    buf.0.clear();
                    buf.1.clear();
                    Ok(())
                }
                // A slot written by the earlier versions held only the cartridge battery (raw RAM).
                Err(_) => device.loadram(&bytes).map_err(|e| format!("not a Game Boy state: {e}")),
            },
            Deck::NeoGeo(machine) => machine.load_state(&bytes),
        }))
        .unwrap_or_else(|p| Err(panic_message(p)));
        match result {
            Ok(()) => {
                self.shared.ring.clear();
                self.resampler = LinearResampler::default();
                self.gb_prev_grid = [false; 16];
                self.status = format!("loaded slot {}", slot + 1);
            }
            Err(e) => self.status = format!("slot {} could not be loaded: {e}", slot + 1),
        }
    }

    // ----------------------------------------------------------------------------- controls

    fn jack_levels(&self) -> [bool; 8] {
        let mut out = [false; 8];
        for (o, j) in out.iter_mut().zip(self.jacks.buttons.iter()) {
            *o = j.gate();
        }
        out
    }

    fn turbo_phase(&self) -> bool {
        let rate = TURBO_RATES[self.settings.turbo];
        ((self.frames_total as f32 * rate * 2.0 / 60.0) as u64) % 2 == 0
    }

    fn pad(&self) -> Pad {
        let arcade = self.loaded_console == Some(Console::Arcade);
        effective_pad(&self.held, &self.jack_levels(), self.turbo_phase(), !arcade)
    }

    fn apply_pad_input(&mut self) {
        let pad = self.pad();
        let g = pad.grid;
        let Some(deck) = self.deck.as_mut() else { return };
        match deck {
            Deck::Nes(deck) => {
                let joy = deck.joypad_mut(Player::One);
                // B and Y are the NES B button, A and X the A button: four face keys, two buttons.
                let map = [
                    (JoypadBtn::Up, g[pads::UP]),
                    (JoypadBtn::Down, g[pads::DOWN]),
                    (JoypadBtn::Left, g[pads::LEFT]),
                    (JoypadBtn::Right, g[pads::RIGHT]),
                    (JoypadBtn::B, g[pads::B] || g[pads::Y]),
                    (JoypadBtn::A, g[pads::A] || g[pads::X]),
                    (JoypadBtn::Select, g[pads::SELECT]),
                    (JoypadBtn::Start, g[pads::START]),
                ];
                for (button, down) in map {
                    joy.set_button(button, down);
                }
            }
            Deck::Snes(snes) => {
                const NAMES: [(usize, &str); 12] = [
                    (pads::UP, "Up"),
                    (pads::DOWN, "Down"),
                    (pads::LEFT, "Left"),
                    (pads::RIGHT, "Right"),
                    (pads::B, "B"),
                    (pads::A, "A"),
                    (pads::Y, "Y"),
                    (pads::X, "X"),
                    (pads::L, "L"),
                    (pads::R, "R"),
                    (pads::SELECT, "Select"),
                    (pads::START, "Start"),
                ];
                let buttons: Vec<(String, bool)> = NAMES.iter().map(|&(p, n)| (n.to_string(), g[p])).collect();
                snes.set_input(&meru_interface::InputData { controllers: vec![buttons, vec![], vec![], vec![]] });
            }
            Deck::Arcade(machine) => apply_arcade_pad_input(machine.as_mut(), &g),
            Deck::Gb(device, _) => {
                let map = [
                    (pads::UP, rboy::KeypadKey::Up, g[pads::UP]),
                    (pads::DOWN, rboy::KeypadKey::Down, g[pads::DOWN]),
                    (pads::LEFT, rboy::KeypadKey::Left, g[pads::LEFT]),
                    (pads::RIGHT, rboy::KeypadKey::Right, g[pads::RIGHT]),
                    (pads::B, rboy::KeypadKey::B, g[pads::B] || g[pads::Y]),
                    (pads::A, rboy::KeypadKey::A, g[pads::A] || g[pads::X]),
                    (pads::SELECT, rboy::KeypadKey::Select, g[pads::SELECT]),
                    (pads::START, rboy::KeypadKey::Start, g[pads::START]),
                ];
                // rboy takes press and release events, not levels: only changes are sent.
                for (slot, key, now) in map {
                    if now != self.gb_prev_grid[slot] {
                        if now {
                            device.keydown(key);
                        } else {
                            device.keyup(key);
                        }
                        self.gb_prev_grid[slot] = now;
                    }
                }
            }
            // [Up, Down, Left, Right, A, B, C, D], then Start and Select (the Neo Geo's Coin key).
            Deck::NeoGeo(machine) => {
                machine.bus.set_p1_input([g[pads::UP], g[pads::DOWN], g[pads::LEFT], g[pads::RIGHT], g[pads::A], g[pads::B], g[pads::X], g[pads::Y]], g[pads::START], g[pads::SELECT]);
                // Player two comes from a MIDI keyboard or pad controller: C4 D4 E4 F4 are Up Down Left Right, G4 A4 B4 C5
                // are A B C D, D5 is Start.
                let k = &self.held.midi_keys.0;
                let on = |n: usize| k[n] > 0;
                machine.bus.set_p2_input([on(60), on(62), on(64), on(65), on(67), on(69), on(71), on(72)], on(74));
            }
        }
    }

    // ----------------------------------------------------------------------------- the clock

    fn sync_sample_rate(&mut self) {
        let rate = self.shared.sample_rate.get();
        if rate > 0.0 && (rate - self.configured_sample_rate).abs() > 0.5 {
            self.configured_sample_rate = rate;
            if let Some(Deck::Nes(deck)) = self.deck.as_mut() {
                deck.set_sample_rate(rate);
            }
        }
    }

    fn frame_seconds(&self) -> f32 {
        let native = match self.deck.as_ref() {
            Some(Deck::Arcade(machine)) => (1.0 / machine.frame_rate_hz()) as f32,
            Some(Deck::Gb(..)) => GB_FRAME_SECONDS,
            Some(Deck::NeoGeo(..)) => NEOGEO_FRAME_SECONDS,
            _ => FRAME_SECONDS,
        };
        native / SPEEDS[self.settings.speed]
    }

    /// Hands game audio to the speakers (skipped at speeds other than 100%, which would only be noise).
    fn queue_audio(&self, samples: impl Iterator<Item = f32>) {
        if self.shared.muted.load(Ordering::Relaxed) {
            return;
        }
        for s in samples {
            if !self.shared.ring.push(s) {
                break;
            }
        }
    }

    /// Emulates exactly one frame of the loaded game: video, audio, and a core crash caught and reported.
    fn run_frame(&mut self) -> Result<(), String> {
        let mut audio_out: Vec<f32> = Vec::new();
        let mut frame: Option<(usize, usize, Vec<u8>)> = None;
        let stepped: Result<(), String> = match self.deck.as_mut() {
            Some(Deck::Nes(deck)) => match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| deck.clock_frame())) {
                Ok(Ok(_)) => {
                    // The NES's own output: 256x240 RGBA.
                    frame = Some((256, 240, deck.frame_buffer().to_vec()));
                    audio_out.reserve(deck.audio_samples().len() * 2);
                    for &s in deck.audio_samples() {
                        audio_out.push(s);
                        audio_out.push(s);
                    }
                    Ok(())
                }
                Ok(Err(e)) => Err(e.to_string()),
                Err(panic) => Err(panic_message(panic)),
            },
            Some(Deck::Snes(snes)) => match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| snes.exec_frame(true))) {
                Ok(()) => {
                    frame = Some(snes_frame_to_rgba(snes.frame_buffer()));
                    let audio = snes.audio_buffer();
                    let mut interleaved = Vec::with_capacity(audio.samples.len() * 2);
                    for sample in &audio.samples {
                        interleaved.push(sample.left as f32 / 32768.0);
                        interleaved.push(sample.right as f32 / 32768.0);
                    }
                    audio_out = self.resampler.resample(&interleaved, audio.sample_rate as f32, self.configured_sample_rate.max(1.0), 2);
                    Ok(())
                }
                Err(panic) => Err(panic_message(panic)),
            },
            Some(Deck::Arcade(machine)) => match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| machine.run_frame())) {
                Ok(()) => {
                    frame = Some(arcade_frame_to_rgba(machine.as_ref()));
                    let mut pcm = vec![0i16; 4096];
                    let written = machine.fill_audio(&mut pcm);
                    let channels = machine.audio_channels().max(1) as usize;
                    let mut interleaved = Vec::with_capacity(written * 2 / channels);
                    for f in pcm[..written].chunks(channels) {
                        let l = f[0] as f32 / 32768.0;
                        let r = if channels >= 2 { f[1] as f32 / 32768.0 } else { l };
                        interleaved.push(l);
                        interleaved.push(r);
                    }
                    audio_out = self.resampler.resample(&interleaved, machine.audio_sample_rate().max(1) as f32, self.configured_sample_rate.max(1.0), 2);
                    Ok(())
                }
                Err(panic) => Err(panic_message(panic)),
            },
            Some(Deck::Gb(device, audio_buf)) => match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // Runs until the LCD finishes a frame, capped so a core bug cannot hang the thread.
                let mut iterations = 0;
                while !device.check_and_reset_gpu_updated() && iterations < 200_000 {
                    device.do_cycle();
                    iterations += 1;
                }
            })) {
                Ok(()) => {
                    frame = Some((rboy::SCREEN_W, rboy::SCREEN_H, rgb24_to_rgba(device.get_gpu_data())));
                    let mut buf = audio_buf.lock().unwrap_or_else(|e| e.into_inner());
                    for (&l, &r) in buf.0.iter().zip(buf.1.iter()) {
                        audio_out.push(l);
                        audio_out.push(r);
                    }
                    buf.0.clear();
                    buf.1.clear();
                    Ok(())
                }
                Err(panic) => Err(panic_message(panic)),
            },
            Some(Deck::NeoGeo(machine)) => match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let booting = !machine.booted();
                if !machine.run_frame() {
                    panic!("the 68000 stopped at {:06X}", machine.cpu.pc);
                }
                let frame = machine.bus.render_frame();
                let audio = machine.take_audio();
                (frame, audio, machine.audio_sample_rate(), booting)
            })) {
                Ok(((w, h, rgba), interleaved, native_rate, booting)) => {
                    frame = Some((w, h, rgba));
                    // The BIOS start-up runs ahead of the clock and stays silent.
                    if !booting {
                        audio_out = self.resampler.resample(&interleaved, native_rate, self.configured_sample_rate.max(1.0), 2);
                    }
                    Ok(())
                }
                Err(panic) => Err(panic_message(panic)),
            },
            None => Err("no game loaded".into()),
        };
        stepped?;
        if let Some(f) = frame {
            self.last_frame = Some(f);
            self.frame_gen += 1;
        }
        self.frames_total += 1;
        if self.frames_total % 120 == 0 {
            self.flush_backup();
        }
        self.queue_audio(audio_out.into_iter());
        Ok(())
    }

    /// Runs the frames the wall clock says are due (never more than a handful, so a stall catches up gradually).
    fn pump(&mut self) {
        self.pump_at(Instant::now());
    }

    /// `pump` at a given instant (the tests drive a virtual clock through it).
    fn pump_at(&mut self, now: Instant) {
        let dt = now.saturating_duration_since(self.last_tick).as_secs_f32();
        self.last_tick = now;
        if !self.running || self.deck.is_none() {
            return;
        }
        let frame_seconds = self.frame_seconds();
        // The Neo Geo's BIOS start-up (about 4.5 s) is run ahead of the clock.
        let booting = matches!(self.deck.as_ref(), Some(Deck::NeoGeo(m)) if !m.booted());
        // A stall (a slow frame, the window being dragged) is not made up by a burst of games running several times
        // too fast: at most `catch_up_frames` behind the clock are caught up, the rest of the stall is dropped.
        let cap = if booting { 24 } else { catch_up_frames(SPEEDS[self.settings.speed]) };
        self.frame_accum = if booting { cap as f32 * frame_seconds } else { (self.frame_accum + dt.min(0.25)).min(cap as f32 * frame_seconds) };
        let mut ran = 0;
        while self.frame_accum >= frame_seconds && ran < cap {
            self.apply_pad_input();
            if let Err(e) = self.run_frame() {
                self.status = format!("emulation error, reload the game: {e}");
                self.running = false;
                self.deck = None;
                self.loaded_rom_name = None;
                self.loaded_console = None;
                self.menu_visible = true;
                break;
            }
            self.frame_accum -= frame_seconds;
            ran += 1;
        }
    }

    /// Reads the patch jacks and publishes what the game is doing. Once per UI frame, on or off screen.
    fn service_jacks(&mut self) {
        for j in self.jacks.buttons.iter_mut() {
            j.poll();
        }
        self.jacks.pause.poll();
        if self.jacks.reset.poll() {
            self.reset();
        }
        if self.loaded_rom_name.is_some() {
            // A high Pause jack holds the game; letting go resumes it (unless the player paused).
            if self.jacks.pause.gate() && self.running && !self.auto_paused {
                self.running = false;
                self.auto_paused = true;
            } else if !self.jacks.pause.gate() && self.auto_paused && self.active {
                self.running = true;
                self.auto_paused = false;
            }
        }
        self.push_settings_to_audio();
        let pad = self.pad();
        let held = pad.grid[..12].iter().filter(|b| **b).count() as f32 / 6.0;
        if let Some(i) = self.src_buttons {
            self.modbus.set_source(i, held.min(1.0));
        }
        if let Some(i) = self.src_luma {
            let l = self.last_frame.as_ref().map_or(0.0, |(_, _, f)| video::luma(f));
            self.modbus.set_source(i, l);
        }
    }

    // ----------------------------------------------------------------------------- the picture

    /// The frame placed on a `w` x `h` area with the game's scale and filter. Cached per frame.
    fn composed_frame(&mut self, w: usize, h: usize) -> Option<&[u8]> {
        let (sw, sh, rgba) = self.last_frame.as_ref()?;
        let key = (self.frame_gen, w, h ^ (self.settings.scale << 20) ^ (self.settings.filter << 24));
        if self.composed_key != Some(key) {
            video::compose(rgba, *sw, *sh, self.settings.scale, self.settings.filter, w, h, &mut self.composed);
            self.composed_key = Some(key);
        }
        Some(&self.composed)
    }

    // ----------------------------------------------------------------------------- the menu

    fn slot_text(&self) -> String {
        format!("slot {}", self.save_slot + 1)
    }

    fn row_value(&self, row: Row) -> String {
        match row {
            Row::Console => self.console.name().to_string(),
            Row::Library => {
                if self.roms.is_empty() {
                    "empty".into()
                } else {
                    format!("{} games", self.roms.len())
                }
            }
            Row::Play => match &self.loaded_rom_name {
                Some(n) if self.loaded_console == Some(self.console) && n == self.rom_name() => if self.running { "playing".into() } else { "paused".into() },
                _ => self.rom_name().to_string(),
            },
            Row::SaveSlot => format!("{}", self.save_slot + 1),
            Row::SaveState => {
                let c = self.loaded_console.unwrap_or(self.console);
                format!("{} {}", c.state_kind(), self.save_slot + 1)
            }
            Row::LoadState => {
                if self.slot_saved[self.save_slot] {
                    self.slot_text()
                } else {
                    "empty".into()
                }
            }
            Row::Reset => "restart".into(),
            Row::MemoryCard => {
                if self.console != Console::NeoGeo {
                    "Neo Geo only".into()
                } else if self.global.card == 0 {
                    "none".into()
                } else {
                    format!("card {}", self.global.card)
                }
            }
            Row::Scale => video::SCALE_NAMES[self.settings.scale].into(),
            Row::Filter => video::FILTER_NAMES[self.settings.filter].into(),
            Row::Volume => format!("{:.0}%", self.settings.volume * 100.0),
            Row::Speed => SPEED_NAMES[self.settings.speed].into(),
            Row::Turbo => TURBO_NAMES[self.settings.turbo].into(),
            Row::TouchControls => TOUCH_MODE_NAMES[self.global.touch.min(2)].into(),
            Row::Leaving => LEAVE_NAMES[self.global.keep_playing as usize].into(),
        }
    }

    fn menu_rows(&self) -> Vec<(String, String)> {
        MENU.iter().map(|&r| (r.label().to_string(), self.row_value(r))).collect()
    }

    /// The library as list rows: Back, then every game that matches the search.
    fn library_rows(&self) -> Vec<(String, String)> {
        let mut rows = vec![("Back".to_string(), if self.search.is_empty() { "to the menu".to_string() } else { format!("filter: {}", self.search) })];
        for &i in &self.view {
            let r = &self.roms[i];
            let value = if self.loaded_rom_name.as_deref() == Some(r.name.as_str()) && self.loaded_console == Some(self.console) { "playing".to_string() } else { r.size_text() };
            rows.push((r.name.clone(), value));
        }
        if self.view.is_empty() && !self.roms.is_empty() {
            rows.push(("No game matches".to_string(), self.search.clone()));
        }
        rows
    }

    fn display_rows(&self) -> Vec<(String, String)> {
        if self.in_library { self.library_rows() } else { self.menu_rows() }
    }

    fn row_len(&self) -> usize {
        if self.in_library { self.library_rows().len() } else { MENU.len() }
    }

    fn open_library(&mut self) {
        self.in_library = true;
        self.apply_search();
        // Start on the selected game.
        self.list.selected = self.view.iter().position(|&i| i == self.rom_index).map_or(0, |p| p + 1);
    }

    fn close_library(&mut self) {
        self.in_library = false;
        self.list.selected = MENU.iter().position(|&r| r == Row::Library).unwrap_or(0);
    }

    fn step_pick(cur: usize, n: usize, d: i32) -> usize {
        (cur as i32 + d.signum()).rem_euclid(n as i32) as usize
    }

    /// A left/right edit of the selected menu row.
    fn edit_row(&mut self, row: Row, d: i32) {
        let sens = self.sensitivity.get();
        match row {
            Row::Console => {
                let cur = CONSOLES.iter().position(|&c| c == self.console).unwrap_or(0);
                self.set_console(CONSOLES[Self::step_pick(cur, CONSOLES.len(), d)]);
            }
            Row::Library => {
                if d > 0 {
                    self.open_library();
                }
            }
            Row::Play => {
                if !self.roms.is_empty() {
                    let next = Self::step_pick(self.rom_index, self.roms.len(), d);
                    self.select_rom(next);
                }
            }
            Row::SaveSlot => {
                self.save_slot = Self::step_pick(self.save_slot, NUM_SAVE_SLOTS, d);
            }
            Row::MemoryCard => {
                self.global.card = Self::step_pick(self.global.card.min(NUM_CARD_SLOTS), NUM_CARD_SLOTS + 1, d);
                self.insert_card();
                self.status = if self.global.card == 0 { "memory card: none".into() } else { format!("memory card {} (saves/neogeo/memcard-{}.bin)", self.global.card, self.global.card) };
                self.save_global();
            }
            Row::Scale => {
                self.settings.scale = Self::step_pick(self.settings.scale, video::SCALE_NAMES.len(), d);
                self.touch_settings();
            }
            Row::Filter => {
                self.settings.filter = Self::step_pick(self.settings.filter, video::FILTER_NAMES.len(), d);
                self.touch_settings();
            }
            Row::Volume => {
                self.settings.volume = (self.settings.volume + accelerate(d) * sens * 0.01).clamp(0.0, 1.0);
                self.touch_settings();
            }
            Row::Speed => {
                let next = (self.settings.speed as i32 + d.signum()).clamp(0, SPEEDS.len() as i32 - 1) as usize;
                self.settings.speed = next;
                self.frame_accum = 0.0;
                self.touch_settings();
            }
            Row::Turbo => {
                self.settings.turbo = (self.settings.turbo as i32 + d.signum()).clamp(0, TURBO_RATES.len() as i32 - 1) as usize;
                self.touch_settings();
            }
            Row::TouchControls => {
                self.global.touch = Self::step_pick(self.global.touch.min(2), TOUCH_MODE_NAMES.len(), d);
                self.status = format!("touch controls: {}", TOUCH_MODE_NAMES[self.global.touch]);
                self.save_global();
            }
            Row::Leaving => {
                self.global.keep_playing = !self.global.keep_playing;
                self.save_global();
            }
            Row::SaveState | Row::LoadState | Row::Reset => {}
        }
    }

    /// A press of the selected menu row.
    fn press_row(&mut self, row: Row) {
        match row {
            Row::Library => self.open_library(),
            Row::Play => self.play_selected(),
            Row::SaveState => self.save_state(),
            Row::LoadState => self.load_state(),
            Row::Reset => self.reset(),
            Row::Console | Row::SaveSlot | Row::MemoryCard | Row::Scale | Row::Filter | Row::Volume | Row::Speed | Row::Turbo | Row::TouchControls | Row::Leaving => self.edit_row(row, 1),
        }
    }

    /// Menu and library input for one UI frame.
    fn menu_input(&mut self, input: &Input) {
        let len = self.row_len();
        self.list.navigate_input(input, len, self.nav_speed.get() as i32);
        if self.list.selected >= len {
            self.list.selected = len.saturating_sub(1);
        }
        if self.in_library {
            // Follow the cursor: the game under it is the selected one (and its settings the ones shown).
            if self.list.selected >= 1 {
                if let Some(&i) = self.view.get(self.list.selected - 1) {
                    self.select_rom(i);
                }
            }
            let on_back = self.list.selected == 0;
            if input.knob2 < 0 || (on_back && (input.knob2_press || input.knob2 > 0)) {
                self.close_library();
            } else if !on_back && (input.knob2_press || input.knob2 > 0) && !self.view.is_empty() {
                let i = self.view[self.list.selected - 1];
                self.rom_index = i;
                self.play_selected();
            }
            return;
        }
        let row = MENU[self.list.selected.min(MENU.len() - 1)];
        if input.knob2 != 0 {
            self.edit_row(row, input.knob2);
        }
        if input.knob2_press {
            self.press_row(row);
        }
    }

    // ----------------------------------------------------------------------------- touch

    /// Whether the on-screen buttons are drawn: On / Off, or (Auto) until a key or the stick is used.
    fn touch_visible(&self) -> bool {
        match self.global.touch {
            1 => true,
            2 => false,
            _ => !self.touch_hw,
        }
    }

    fn arcade_button_count(&self) -> usize {
        use phosphor_core::core::machine::InputKind;
        match self.deck.as_ref() {
            Some(Deck::Arcade(machine)) => machine.input_controls().into_iter().filter(|c| matches!(c.player, None | Some(1)) && matches!(c.kind, InputKind::Action(_) | InputKind::Button)).count(),
            _ => 0,
        }
    }

    fn open_menu_from_game(&mut self) {
        self.menu_visible = true;
        self.in_library = false;
        self.touch = [false; 16];
    }

    /// One touch event of the game view (see the TOUCH_ codes). Anything else is ignored.
    fn touch_event(&mut self, code: i32) {
        let press = TOUCH_PRESS..TOUCH_PRESS + 16;
        let release = TOUCH_RELEASE..TOUCH_RELEASE + 16;
        match code {
            c if press.contains(&c) => {
                self.touch[(c - TOUCH_PRESS) as usize] = true;
                self.touch_hw = false;
            }
            c if release.contains(&c) => self.touch[(c - TOUCH_RELEASE) as usize] = false,
            TOUCH_MENU => self.open_menu_from_game(),
            TOUCH_PAUSE => {
                self.toggle_running();
                self.touch_hw = false;
            }
            TOUCH_PICTURE => {
                if !self.touch_visible() {
                    if self.global.touch == 2 {
                        self.open_menu_from_game();
                    } else {
                        self.touch_hw = false;
                    }
                }
            }
            TOUCH_ALL_UP => self.touch = [false; 16],
            _ => {}
        }
    }

    /// Takes a ROM the Files app asked for.
    fn take_requested_rom(&mut self) {
        let Some(path) = REQUESTED_ROM.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_string();
        let folder = is_neogeo_folder(&path);
        let console_found = if folder { Some(Console::NeoGeo) } else { console_of_ext(&ext) };
        let Some(console) = console_found else {
            self.status = format!("{} is not a game Retro knows", path.display());
            return;
        };
        if console != self.console {
            self.set_console(console);
        }
        let name = if folder { path.file_name() } else { path.file_stem() }.and_then(|s| s.to_str()).unwrap_or("?").to_string();
        // A file from outside the library folders still plays: it is added to the list for this session.
        if !self.roms.iter().any(|r| r.path == path) {
            let entry = RomEntry::new(name.clone(), path.clone(), None);
            self.roms.push(entry);
            self.roms.sort_by_key(|a| a.name.to_lowercase());
            self.apply_search();
        }
        if let Some(i) = self.roms.iter().position(|r| r.path == path) {
            self.rom_index = i;
            self.load_game_settings();
            self.load_selected_rom();
        }
    }
}

impl App for RetroApp {
    fn on_enter(&mut self) {
        self.active = true;
        self.last_tick = Instant::now();
        self.rescan_roms();
        if self.auto_paused && self.loaded_rom_name.is_some() && !self.jacks.pause.gate() {
            self.running = true;
            self.auto_paused = false;
        }
        self.take_requested_rom();
        // The game comes back full screen when one is playing.
        if self.loaded_rom_name.is_some() && self.running {
            self.menu_visible = false;
        }
        if self.list.selected >= self.row_len() {
            self.list.selected = 0;
        }
    }

    fn on_exit(&mut self) {
        self.active = false;
        self.flush_backup();
        self.flush_settings();
        self.save_global();
        // Nothing stays pressed in a game that is left (or runs on in the background).
        self.held = Input::default();
        self.touch = [false; 16];
        if self.loaded_rom_name.is_some() && self.running && !self.global.keep_playing {
            self.running = false;
            self.auto_paused = true;
        }
        self.in_library = false;
    }

    fn needs_background_audio(&self) -> bool {
        self.global.keep_playing && self.running && self.deck.is_some()
    }

    fn background_tick(&mut self) {
        // The screen's own tick does this while it is the one shown.
        if !self.active {
            self.service_jacks();
            if self.running && self.global.keep_playing {
                self.pump();
            }
        }
    }

    fn tick(&mut self, input: &Input) {
        self.sync_sample_rate();
        self.held = *input;
        if self.menu_visible {
            // however the menu came up (a knob, a tap, an emulation error), nothing stays held under it
            self.touch = [false; 16];
        }
        let hw = input.grid.iter().any(|b| *b) || input.stick[0].abs() > STICK_DEADZONE || input.stick[1].abs() > STICK_DEADZONE || input.shoulders[0] || input.shoulders[1];
        if hw {
            self.touch_hw = true;
        }
        for (h, t) in self.held.grid.iter_mut().zip(self.touch.iter()) {
            *h |= *t;
        }
        if let Some(n) = self.settings_flush.as_mut() {
            *n = n.saturating_sub(1);
            if *n == 0 {
                self.flush_settings();
            }
        }
        // Knob 1 or the stick click is the way to the menu and back (Home leaves the app).
        if (input.knob1_press || input.stick_click) && self.loaded_rom_name.is_some() {
            self.menu_visible = !self.menu_visible;
            self.in_library = false;
            self.touch = [false; 16];
            if !self.menu_visible && self.auto_paused && !self.jacks.pause.gate() {
                self.running = true;
                self.auto_paused = false;
            }
        }
        if self.menu_visible {
            self.menu_input(input);
        }
        self.service_jacks();
        self.pump();
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if !self.menu_visible {
            Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(Rgb565::BLACK)).draw(fb).ok();
            if let Some(rgba) = self.composed_frame(WIDTH, HEIGHT).map(|s| s.to_vec()) {
                video::blit_rgba(fb, &rgba, WIDTH, HEIGHT, 0, 0);
            }
            return;
        }
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(RETRO_BG)).draw(fb).ok();
        let title = MonoTextStyle::new(&SPLEEN_16X32, RETRO_TITLE);
        let heading = if self.in_library { format!("Retro -- {} library", self.console.name()) } else { format!("Retro -- {}", self.console.name()) };
        Text::new(&heading, Point::new(16, 30), title).draw(fb).ok();

        let rows = self.display_rows();
        let visible = if self.in_library { 12 } else { MENU.len() };
        self.list.draw_themed(fb, 16, 56, 22, visible.min(rows.len()), &rows, RETRO_BG, RETRO_DIM, RETRO_CHIP_BG);

        let video_x = 330;
        let video_y = 44;
        let video_w = WIDTH as i32 - video_x - 16;
        let video_h = HEIGHT as i32 - video_y - 30;
        Rectangle::new(Point::new(video_x, video_y), Size::new(video_w as u32, video_h as u32)).into_styled(PrimitiveStyle::with_stroke(RETRO_DIM, 1)).draw(fb).ok();
        let (iw, ih) = ((video_w - 2) as usize, (video_h - 2) as usize);
        if let Some(rgba) = self.composed_frame(iw, ih).map(|s| s.to_vec()) {
            video::blit_rgba(fb, &rgba, iw, ih, video_x + 1, video_y + 1);
        } else {
            let dim = MonoTextStyle::new(&SPLEEN_6X12, RETRO_DIM);
            Text::new("no game loaded", Point::new(video_x + 12, video_y + 20), dim).draw(fb).ok();
        }
        let dim = MonoTextStyle::new(&SPLEEN_6X12, RETRO_DIM);
        // Under the picture, not under the list: with 14 rows the list reaches the bottom of the panel.
        let status: String = self.status.chars().take(((WIDTH as i32 - video_x - 16) / 6) as usize).collect();
        Text::new(&status, Point::new(video_x, HEIGHT as i32 - 14), dim).draw(fb).ok();
    }

    fn hint(&self) -> String {
        if !self.menu_visible && self.loaded_console == Some(Console::NeoGeo) {
            "PADS 1-4 DIR \u{B7} 6 A \u{B7} 5 B \u{B7} 8 C \u{B7} 7 D \u{B7} 11 COIN \u{B7} 12 START \u{B7} KNOB 1 MENU".into()
        } else if !self.menu_visible {
            "KNOB 1 OR STICK CLICK MENU \u{B7} F3 PAUSE \u{B7} TAP FOR BUTTONS".into()
        } else if self.in_library {
            "\u{2191}\u{2193} GAME \u{B7} PRESS PLAY \u{B7} \u{25C0} BACK".into()
        } else {
            "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} PRESS DO IT".into()
        }
    }

    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.display_rows().into_iter().map(|(n, v)| (n, v, false)).collect()
    }

    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        use crate::app::RowShape;
        if self.in_library {
            return self
                .library_rows()
                .iter()
                .enumerate()
                .map(|(i, (_, v))| if i == 0 || v == "playing" { RowShape::Plain } else if v.ends_with("KB") || v.ends_with("MB") { RowShape::Readout } else { RowShape::Plain })
                .collect();
        }
        MENU.iter()
            .map(|&r| match r {
                Row::Console => RowShape::choice(CONSOLES.iter().position(|&c| c == self.console).unwrap_or(0), CONSOLES.len()),
                Row::SaveSlot => RowShape::choice(self.save_slot, NUM_SAVE_SLOTS),
                Row::MemoryCard => RowShape::choice(self.global.card.min(NUM_CARD_SLOTS), NUM_CARD_SLOTS + 1),
                Row::Scale => RowShape::choice(self.settings.scale, video::SCALE_NAMES.len()),
                Row::Filter => RowShape::choice(self.settings.filter, video::FILTER_NAMES.len()),
                Row::Volume => RowShape::Slider(self.settings.volume),
                Row::Speed => RowShape::choice(self.settings.speed, SPEEDS.len()),
                Row::Turbo => RowShape::choice(self.settings.turbo, TURBO_RATES.len()),
                Row::Leaving => RowShape::choice(self.global.keep_playing as usize, 2),
                Row::Library => RowShape::Readout,
                _ => RowShape::Plain,
            })
            .collect()
    }

    fn slint_selected(&self) -> usize {
        self.list.selected
    }

    fn slint_library_search(&mut self, query: &str) {
        self.search = query.trim().chars().take(40).collect();
        self.apply_search();
        if self.in_library {
            self.list.selected = 0.min(self.row_len().saturating_sub(1));
        }
    }

    /// Touch. On the menu panel: 0..=4 picks a system, 20 shows the game (or starts the selected one), 21 loads
    /// the selected game afresh. In the full-screen game view: 100 + pad presses an on-screen button, 200 + pad
    /// lets go, 300 menu, 301 a tap on the picture, 302 pause / resume, 310 let go of everything. Anything else
    /// (a release, a stray position) is ignored.
    fn slint_pointer_pick(&mut self, x: f32, _y: f32) {
        if !x.is_finite() {
            return;
        }
        let code = x as i32;
        if !self.menu_visible {
            self.touch_event(code);
            return;
        }
        match code {
            0..=4 => {
                self.in_library = false;
                self.set_console(CONSOLES[code as usize]);
            }
            20 => {
                if self.loaded_rom_name.is_some() {
                    self.running = true;
                    self.auto_paused = false;
                    self.menu_visible = false;
                    self.in_library = false;
                } else {
                    self.load_selected_rom();
                }
            }
            21 => self.load_selected_rom(),
            _ => {}
        }
    }

    fn running(&self) -> Option<bool> {
        if self.loaded_rom_name.is_some() { Some(self.running) } else { None }
    }

    fn toggle_running(&mut self) {
        if self.loaded_rom_name.is_some() {
            self.running = !self.running;
            self.auto_paused = false;
            self.last_tick = Instant::now();
            self.frame_accum = 0.0;
        }
    }

    fn wants_fullscreen(&self) -> bool {
        !self.menu_visible
    }

    fn transport_action(&self) -> Option<&'static str> {
        self.running().map(|running| if running { "PAUSE" } else { "RESUME" })
    }

    fn slint_extra(&mut self) -> crate::app::SlintExtra {
        let full = !self.menu_visible;
        let (frame_w, frame_h, frame_rgba) = if full {
            match self.composed_frame(video::PANEL_W, video::PANEL_H) {
                Some(buf) => (video::PANEL_W as u32, video::PANEL_H as u32, buf.to_vec()),
                None => (0, 0, Vec::new()),
            }
        } else {
            match &self.last_frame {
                Some((w, h, rgba)) => (*w as u32, *h as u32, rgba.clone()),
                None => (0, 0, Vec::new()),
            }
        };
        let layout = if full { touch_layout(self.loaded_console.unwrap_or(self.console), self.arcade_button_count(), !self.running) } else { Vec::new() };
        crate::app::SlintExtra::Retro(crate::app::RetroExtra {
            touch_visible: full && self.touch_visible(),
            paused: !self.running,
            touch_codes: layout.iter().map(|b| b.code).collect(),
            touch_labels: layout.iter().map(|b| b.label.clone()).collect(),
            touch_rects: layout.iter().flat_map(|b| [b.x, b.y, b.w, b.h]).collect(),
            touch_down: layout.iter().map(|b| (0..16).contains(&b.code) && self.touch[b.code as usize]).collect(),
            consoles: CONSOLE_NAMES.iter().map(|c| c.to_string()).collect(),
            loaded_name: self.loaded_rom_name.clone().unwrap_or_default(),
            rom_count: self.roms.len() as i32,
            console_name: self.console.name().to_string(),
            rom_name: self.rom_name().to_string(),
            running: self.running,
            menu_visible: self.menu_visible,
            status: self.status.clone(),
            frame_w,
            frame_h,
            frame_rgba,
        })
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(audio::RetroAudioProcessor::new(Arc::clone(&self.shared), Arc::clone(&self.bus_out), Arc::clone(&self.mix_level), Arc::clone(&self.ext_mix_level), Arc::clone(&self.modbus), self.outs)))
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(RetroApp::new(ctx.named("sensitivity"), ctx.named("nav_speed"), ctx.get::<ModBus>(), ctx.get::<AudioBus>(), ctx.get::<MixerBus>()))
}

#[cfg(test)]
impl RetroApp {
    /// Emulates `n` frames now, without the wall clock.
    fn step_frames(&mut self, n: usize) {
        for _ in 0..n {
            self.apply_pad_input();
            self.run_frame().expect("the frame ran");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::studio::tests::alloc_guard;
    use std::sync::atomic::AtomicUsize;

    // ----- legal test material: tiny programs written for this file, not anyone's game -----

    /// A 16 KB NROM cartridge that turns the APU's first square channel on (A 440 Hz tone) and writes a new
    /// backdrop colour every frame.
    fn nes_rom() -> Vec<u8> {
        let mut code: Vec<u8> = Vec::new();
        let mut put = |bytes: &[u8]| code.extend_from_slice(bytes);
        put(&[0x78, 0xD8, 0xA2, 0xFF, 0x9A]); // SEI CLD LDX #$FF TXS
        put(&[0xA9, 0x00, 0x8D, 0x00, 0x20, 0x8D, 0x01, 0x20]); // PPUCTRL = PPUMASK = 0
        put(&[0x2C, 0x02, 0x20, 0x10, 0xFB]); // wait for vblank
        put(&[0x2C, 0x02, 0x20, 0x10, 0xFB]);
        put(&[0xA9, 0x01, 0x8D, 0x15, 0x40]); // APU: pulse 1 on
        put(&[0xA9, 0xBF, 0x8D, 0x00, 0x40]);
        put(&[0xA9, 0xFD, 0x8D, 0x02, 0x40]);
        put(&[0xA9, 0x08, 0x8D, 0x03, 0x40]);
        put(&[0xA9, 0x00, 0x85, 0x00]); // counter = 0
        let main = 0xC000u16 + code.len() as u16;
        let mut put = |bytes: &[u8]| code.extend_from_slice(bytes);
        put(&[0x2C, 0x02, 0x20, 0x10, 0xFB]); // main: wait for vblank
        put(&[0xE6, 0x00]); // INC $00
        put(&[0xA9, 0x3F, 0x8D, 0x06, 0x20, 0xA9, 0x00, 0x8D, 0x06, 0x20]); // PPUADDR = $3F00
        put(&[0xA5, 0x00, 0x29, 0x3F, 0x8D, 0x07, 0x20]); // backdrop = counter & $3F
        put(&[0xA9, 0x00, 0x8D, 0x06, 0x20, 0x8D, 0x06, 0x20]); // PPUADDR = $0000
        put(&[0x4C, main as u8, (main >> 8) as u8]); // JMP main
        let mut prg = vec![0u8; 16384];
        prg[..code.len()].copy_from_slice(&code);
        for vector in [0x3FFA, 0x3FFC, 0x3FFE] {
            prg[vector] = 0x00;
            prg[vector + 1] = 0xC0;
        }
        let mut rom = vec![b'N', b'E', b'S', 0x1A, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        rom.extend(prg);
        rom.extend(vec![0u8; 8192]);
        rom
    }

    /// A 32 KB Game Boy cartridge: sound channel 1 on, the background palette changing.
    fn gb_rom() -> Vec<u8> {
        let mut rom = vec![0u8; 32768];
        rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
        rom[0x134..0x13A].copy_from_slice(b"RETRO ");
        let code: &[u8] = &[
            0x3E, 0x91, 0xE0, 0x40, 0x3E, 0xE4, 0xE0, 0x47, 0x3E, 0x80, 0xE0, 0x26, 0x3E, 0x77, 0xE0, 0x24, 0x3E, 0xFF, 0xE0, 0x25, 0x3E, 0x80, 0xE0, 0x11, 0x3E, 0xF0, 0xE0, 0x12, 0x3E, 0x00, 0xE0, 0x13, 0x3E,
            0x87, 0xE0, 0x14, 0x3C, 0xE0, 0x47, 0x18, 0xFB,
        ];
        rom[0x150..0x150 + code.len()].copy_from_slice(code);
        let mut x = 0u8;
        for b in &rom[0x134..=0x14C] {
            x = x.wrapping_sub(*b).wrapping_sub(1);
        }
        rom[0x14D] = x;
        rom
    }

    /// A 32 KB LoROM that shows a red screen and counts in work RAM.
    fn snes_rom() -> Vec<u8> {
        let mut rom = vec![0u8; 32768];
        let code: &[u8] = &[0x78, 0x18, 0xFB, 0xA9, 0x00, 0x8D, 0x21, 0x21, 0xA9, 0x1F, 0x8D, 0x22, 0x21, 0xA9, 0x00, 0x8D, 0x22, 0x21, 0xA9, 0x0F, 0x8D, 0x00, 0x21, 0xE6, 0x00, 0x80, 0xFC];
        rom[..code.len()].copy_from_slice(code);
        rom[0x7FC0..0x7FC0 + 21].copy_from_slice(b"RETRO TEST ROM       ");
        rom[0x7FD5] = 0x20;
        rom[0x7FD7] = 0x05;
        rom[0x7FD9] = 0x01;
        for v in (0x7FE0..0x8000).step_by(2) {
            rom[v] = 0x00;
            rom[v + 1] = 0x80;
        }
        rom[0x7FDC..0x7FE0].copy_from_slice(&[0xFF, 0xFF, 0x00, 0x00]);
        let sum = rom.iter().fold(0u32, |a, b| a + *b as u32) & 0xFFFF;
        let (sum, comp) = (sum as u16, !(sum as u16));
        rom[0x7FDC..0x7FDE].copy_from_slice(&comp.to_le_bytes());
        rom[0x7FDE..0x7FE0].copy_from_slice(&sum.to_le_bytes());
        rom
    }

    // ----- a scratch device: its own ROM and save folders, a bus of its own -----

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct Scratch {
        dir: PathBuf,
    }
    impl Scratch {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("portamax_retro_{}_{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Scratch { dir }
        }
        fn roms(&self) -> PathBuf {
            self.dir.join("roms")
        }
        fn put(&self, system: &str, file: &str, bytes: &[u8]) -> PathBuf {
            let d = self.roms().join(system);
            std::fs::create_dir_all(&d).unwrap();
            let p = d.join(file);
            std::fs::write(&p, bytes).unwrap();
            p
        }
        fn app(&self) -> RetroApp {
            self.app_on(Arc::new(ModBus::new()))
        }
        fn app_on(&self, modbus: Arc<ModBus>) -> RetroApp {
            RetroApp::with_roots(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), modbus, Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), vec![self.roms()], self.dir.join("saves"))
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn press(input: &mut Input, f: impl Fn(&mut Input)) -> Input {
        *input = Input::default();
        f(input);
        *input
    }

    fn block(proc: &mut dyn AudioProcessor, frames: usize) -> Vec<f32> {
        let mut b = vec![0.0f32; frames * 2];
        proc.process(&mut b, 2, 48_000.0);
        b
    }

    // ----- plumbing carried over from the original app -----

    #[test]
    fn linear_resampler_produces_the_right_output_rate_sustained_over_many_calls() {
        let mut r = LinearResampler::default();
        let (in_rate, out_rate, in_frames, calls) = (32000.0, 48000.0, 532, 120);
        let mut out_frames = 0usize;
        for i in 0..calls {
            let input: Vec<f32> = (0..in_frames * 2).map(|s| ((i * in_frames * 2 + s) as f32 * 0.01).sin()).collect();
            out_frames += r.resample(&input, in_rate, out_rate, 2).len() / 2;
        }
        let expected = (calls * in_frames) as f32 * (out_rate / in_rate);
        assert!((out_frames as f32 - expected).abs() / expected < 0.01, "expected ~{expected} frames, got {out_frames}");
    }

    #[test]
    fn panic_message_extracts_str_and_string_payloads_and_degrades_gracefully() {
        assert_eq!(panic_message(Box::new("attempt to subtract with overflow")), "attempt to subtract with overflow");
        assert_eq!(panic_message(Box::new(String::from("custom"))), "custom");
        assert_eq!(panic_message(Box::new(42i32)), "core panicked (no message)");
    }

    #[test]
    fn scan_arcade_roms_only_lists_registered_machines_with_a_real_rom_directory_present() {
        let s = Scratch::new();
        assert!(scan_arcade_roms(&s.dir).is_empty());
        let first = phosphor_machines::registry::all()[0];
        std::fs::create_dir_all(s.dir.join(first.rom_names[0])).unwrap();
        let found = scan_arcade_roms(&s.dir);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, first.name);
        assert!(found[0].machine.is_some_and(|m| std::ptr::eq(m, first)));
    }

    #[test]
    fn detect_neogeo_protection_recognizes_the_real_metalslug3_folder_name() {
        use crate::apps::neogeo_core::Protection;
        assert_eq!(detect_neogeo_protection("metalslug3", 0x800000), Protection::SmaMslug3);
        assert_eq!(detect_neogeo_protection("mslug3", 0x800000), Protection::SmaMslug3);
        assert_eq!(detect_neogeo_protection("kof98", 0x800000), Protection::None);
        assert_eq!(detect_neogeo_protection("metalslug3", 0x400000), Protection::None);
    }

    #[test]
    fn every_registered_arcade_machine_runs_bare_without_panicking() {
        for entry in phosphor_machines::registry::all() {
            let mut machine = (entry.create_bare)();
            for frame in 0..10 {
                machine.run_frame();
                let (w, h, rgba) = arcade_frame_to_rgba(machine.as_ref());
                assert!(w > 0 && h > 0, "{}: display_size", entry.name);
                assert_eq!(rgba.len(), w * h * 4, "{}", entry.name);
                let mut pcm = vec![0i16; 4096];
                assert!(machine.fill_audio(&mut pcm) <= pcm.len(), "{}", entry.name);
                let grid: [bool; 16] = std::array::from_fn(|pad| pad == frame % 16);
                apply_arcade_pad_input(machine.as_mut(), &grid);
            }
        }
    }

    // ----- library: the user's own games, from the project's roms/ and the SD card -----

    #[test]
    fn the_library_lists_games_from_every_root_without_duplicates_and_survives_nothing_at_all() {
        let s = Scratch::new();
        let app = s.app();
        assert!(app.roms.is_empty());
        assert!(app.status.contains("copy your own ROMs"), "an empty library says where games go: {}", app.status);
        assert!(scan_roms(Path::new("/definitely/not/a/portamax/path"), &["nes"]).is_empty());

        s.put("nes", "zebra.nes", &nes_rom());
        s.put("nes", "Alpha.NES", &nes_rom());
        s.put("nes", "readme.txt", b"not a game");
        let sd = s.dir.join("sd").join("roms").join("nes");
        std::fs::create_dir_all(&sd).unwrap();
        std::fs::write(sd.join("beta.nes"), nes_rom()).unwrap();
        std::fs::write(sd.join("zebra.nes"), nes_rom()).unwrap();
        let roots = vec![s.roms(), s.dir.join("sd").join("roms")];
        let list = scan_console(Console::Nes, &roots);
        let names: Vec<_> = list.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "beta", "zebra"], "sorted without regard to case, the same game on two cards once");
        assert!(list[0].size_text().ends_with("KB"));
    }

    #[test]
    fn a_game_a_user_dropped_in_shows_the_next_time_the_app_is_entered_and_the_selection_is_kept_by_name() {
        let s = Scratch::new();
        s.put("nes", "b.nes", &nes_rom());
        let mut app = s.app();
        app.on_enter();
        assert_eq!(app.roms.len(), 1);
        s.put("nes", "a.nes", &nes_rom());
        app.on_enter();
        assert_eq!(app.roms.len(), 2);
        assert_eq!(app.rom_name(), "b", "still on the game that was selected");
    }

    // ----- controls -----

    #[test]
    fn the_pad_reads_the_grid_the_stick_the_shoulders_the_jacks_and_cancels_opposites() {
        let none = [false; 8];
        let mut i = Input::default();
        i.stick = [0.9, 0.0];
        assert!(effective_pad(&i, &none, false, true).grid[pads::RIGHT]);
        i.stick = [-0.2, 0.2];
        let p = effective_pad(&i, &none, false, true);
        assert!(!p.grid[pads::LEFT] && !p.grid[pads::UP], "inside the dead zone");
        i = Input::default();
        i.shoulders = [true, false];
        let p = effective_pad(&i, &none, false, true);
        assert!(p.grid[pads::L] && !p.grid[pads::R]);
        let mut jacks = [false; 8];
        jacks[4] = true; // Retro: A
        assert!(effective_pad(&Input::default(), &jacks, false, true).grid[pads::A]);
        i = Input::default();
        i.grid[pads::LEFT] = true;
        i.grid[pads::RIGHT] = true;
        let p = effective_pad(&i, &none, false, true);
        assert!(!p.grid[pads::LEFT] && !p.grid[pads::RIGHT]);
        // Turbo: the key presses A at the turbo clock, and is not a button itself.
        i = Input::default();
        i.grid[pads::TURBO_A] = true;
        assert!(effective_pad(&i, &none, true, true).grid[pads::A]);
        assert!(!effective_pad(&i, &none, false, true).grid[pads::A]);
        assert!(!effective_pad(&i, &none, true, true).grid[pads::TURBO_A]);
        // An arcade cabinet uses those pads for its own buttons.
        assert!(effective_pad(&i, &none, true, false).grid[pads::TURBO_A]);
    }

    #[test]
    fn every_hardware_pad_is_one_pad_of_the_grid() {
        let all = [pads::UP, pads::DOWN, pads::LEFT, pads::RIGHT, pads::B, pads::A, pads::Y, pads::X, pads::L, pads::R, pads::SELECT, pads::START, pads::TURBO_A, pads::TURBO_B, pads::COIN, pads::START_2];
        let mut seen = [false; 16];
        for p in all {
            assert!(!seen[p], "pad {p} used twice");
            seen[p] = true;
        }
        assert!(seen.iter().all(|s| *s), "all sixteen pads have a meaning");
    }

    // ----- a game, end to end, on a cartridge written for the test -----

    fn nes_app(s: &Scratch) -> RetroApp {
        s.put("nes", "synthetic.nes", &nes_rom());
        let mut app = s.app();
        app.on_enter();
        app.load_selected_rom();
        assert!(app.deck.is_some(), "the NES test cartridge loads: {}", app.status);
        app
    }

    #[test]
    fn a_nes_cartridge_runs_with_video_audio_and_leaves_the_menu() {
        let s = Scratch::new();
        let mut app = nes_app(&s);
        assert_eq!(app.running(), Some(true));
        assert!(app.wants_fullscreen(), "a loaded game fills the screen");
        let mut proc = app.audio_processor().unwrap();
        app.step_frames(30);
        let (w, h, rgba) = app.last_frame.clone().expect("a frame");
        assert_eq!((w, h), (256, 240));
        assert_eq!(rgba.len(), w * h * 4);
        let first = rgba.clone();
        app.step_frames(5);
        assert_ne!(app.last_frame.as_ref().unwrap().2, first, "the cartridge repaints its backdrop every frame");
        let mut peak = 0.0f32;
        for _ in 0..8 {
            peak = peak.max(block(proc.as_mut(), 512).iter().fold(0.0, |a, b| a.max(b.abs())));
        }
        assert!(peak > 0.01, "the square wave reaches the speakers, got {peak}");
    }

    #[test]
    fn save_states_round_trip_per_slot_and_per_game() {
        let s = Scratch::new();
        let mut app = nes_app(&s);
        app.step_frames(20);
        app.save_slot = 2;
        app.save_state();
        assert!(app.status.contains("slot 3"), "{}", app.status);
        let path = app.state_path(Console::Nes, "synthetic", 2);
        assert!(path.is_file(), "{}", path.display());
        let saved = std::fs::read(&path).unwrap();
        assert!(saved.len() > 1000, "a real state, {} bytes", saved.len());
        app.step_frames(25);
        let after_25 = app.last_frame.clone().unwrap().2;
        let marker = app.frames_total;
        app.load_state();
        assert!(app.status.contains("loaded slot 3"), "{}", app.status);
        // the game continues from the saved moment: the same 25 frames give the same picture
        app.step_frames(25);
        assert_eq!(app.last_frame.clone().unwrap().2, after_25, "the state was restored exactly");
        assert!(app.frames_total > marker);
        // an empty slot is said, not a crash
        app.save_slot = 3;
        app.load_state();
        assert!(app.status.contains("empty"), "{}", app.status);
        // a damaged slot is refused and the game keeps running
        std::fs::write(app.state_path(Console::Nes, "synthetic", 3), b"garbage").unwrap();
        app.load_state();
        assert!(app.status.contains("could not be loaded"), "{}", app.status);
        app.step_frames(3);
        assert!(app.deck.is_some());
        // the menu's rows tell which slots hold something
        app.refresh_slots();
        assert!(app.slot_saved[2] && app.slot_saved[3] && !app.slot_saved[0]);
    }

    #[test]
    fn saving_follows_the_game_that_runs_not_the_system_the_menu_shows() {
        let s = Scratch::new();
        let mut app = nes_app(&s);
        app.step_frames(3);
        app.set_console(Console::Gb);
        app.save_state();
        assert!(app.state_path(Console::Nes, "synthetic", 0).is_file(), "saved beside the NES game it belongs to");
        assert!(!app.state_path(Console::Gb, "synthetic", 0).exists());
    }

    #[test]
    fn a_snes_cartridge_runs_and_round_trips_its_state() {
        let s = Scratch::new();
        s.put("snes", "synthetic.sfc", &snes_rom());
        let mut app = s.app();
        app.set_console(Console::Snes);
        app.load_selected_rom();
        assert!(app.deck.is_some(), "{}", app.status);
        app.step_frames(20);
        let (w, h, rgba) = app.last_frame.clone().unwrap();
        assert!(w >= 256 && h >= 224 && rgba.len() == w * h * 4);
        assert!(rgba.chunks(4).any(|p| p[0] > 100 && p[1] < 60), "the red screen");
        app.save_state();
        assert!(app.status.contains("saved"), "{}", app.status);
        app.step_frames(10);
        app.load_state();
        assert!(app.status.contains("loaded"), "{}", app.status);
        app.step_frames(2);
    }

    #[test]
    fn a_game_boy_cartridge_runs_makes_sound_and_keeps_its_battery() {
        let s = Scratch::new();
        s.put("gb", "synthetic.gb", &gb_rom());
        let mut app = s.app();
        app.set_console(Console::Gb);
        app.load_selected_rom();
        assert!(app.deck.is_some(), "{}", app.status);
        let mut proc = app.audio_processor().unwrap();
        app.step_frames(30);
        let (w, h, _) = app.last_frame.clone().unwrap();
        assert_eq!((w, h), (160, 144));
        let mut peak = 0.0f32;
        for _ in 0..30 {
            peak = peak.max(block(proc.as_mut(), 512).iter().fold(0.0, |a, b| a.max(b.abs())));
        }
        assert!(peak > 0.005, "the channel-1 tone is heard, got {peak}");
        // a full snapshot, not just the cartridge battery
        app.save_state();
        assert!(app.status.contains("saved"), "{}", app.status);
        let file = app.state_path(Console::Gb, "synthetic", 0);
        assert!(std::fs::metadata(&file).unwrap().len() > 8000, "the snapshot holds the whole console (VRAM, WRAM, ...)");
        app.step_frames(20);
        let (_, _, later) = app.last_frame.clone().unwrap();
        app.load_state();
        assert!(app.status.contains("loaded"), "{}", app.status);
        app.step_frames(1);
        assert!(app.last_frame.is_some() && later.len() == 160 * 144 * 4);
        // The snapshot has no sound chip (rboy's `Sound` is not serialised): a game that sets its sound registers
        // once, like this test cartridge, is silent after a load; a real game rewrites them with every note.
        app.step_frames(30);
        block(proc.as_mut(), 512);
        // a slot written by the older versions (raw cartridge RAM) still loads
        std::fs::write(&file, vec![0u8; 0x2000]).unwrap();
        app.load_state();
        assert!(!app.status.contains("empty"), "{}", app.status);
    }

    #[test]
    fn neo_geo_has_save_slots_like_the_other_systems_and_says_so_with_no_game() {
        let s = Scratch::new();
        let mut app = s.app();
        app.set_console(Console::NeoGeo);
        assert_eq!(app.row_value(Row::SaveState), "slot 1");
        assert_eq!(app.row_value(Row::LoadState), "empty");
        app.save_state();
        assert!(app.status.contains("no game"), "{}", app.status);
        app.load_state();
        assert!(app.status.contains("no game"), "{}", app.status);
    }

    #[test]
    fn a_broken_cartridge_is_refused_with_a_reason_and_the_app_goes_on() {
        let s = Scratch::new();
        s.put("nes", "broken.nes", b"this is not a cartridge");
        s.put("gb", "broken.gb", &[1, 2, 3]);
        s.put("snes", "broken.sfc", &[0; 10]);
        let mut app = s.app();
        for c in [Console::Nes, Console::Gb, Console::Snes, Console::Arcade, Console::NeoGeo] {
            app.set_console(c);
            app.load_selected_rom();
            assert!(app.deck.is_none() && app.running().is_none(), "{c:?}");
            assert!(!app.status.is_empty());
            app.tick(&Input::default());
        }
    }

    #[test]
    fn menu_back_and_pause_work_like_a_console() {
        let s = Scratch::new();
        let mut app = nes_app(&s);
        let mut i = Input::default();
        assert!(!app.menu_visible);
        app.tick(&press(&mut i, |i| i.knob1_press = true));
        assert!(app.menu_visible && !app.wants_fullscreen(), "knob 1 opens the menu");
        app.tick(&press(&mut i, |i| i.stick_click = true));
        assert!(!app.menu_visible, "the stick click closes it");
        assert_eq!(app.transport_action(), Some("PAUSE"));
        app.toggle_running();
        assert_eq!((app.running(), app.transport_action()), (Some(false), Some("RESUME")));
        let frames = app.frames_total;
        std::thread::sleep(std::time::Duration::from_millis(60));
        app.tick(&Input::default());
        assert_eq!(app.frames_total, frames, "a paused game does not advance");
        app.toggle_running();
        assert_eq!(app.running(), Some(true));
    }

    /// Drives `app.pump_at` with a virtual 60 Hz UI that jitters by +-4 ms, for `seconds` of game time.
    /// Returns (frames run, virtual seconds, most frames run in one tick).
    fn drive_clock(app: &mut RetroApp, seconds: f32) -> (u64, f32, u64) {
        let mut t = Instant::now();
        app.last_tick = t;
        app.frame_accum = 0.0;
        let (start, mut elapsed, mut worst, mut seed) = (app.frames_total, 0.0f32, 0u64, 12345u32);
        while elapsed < seconds {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let dt = std::time::Duration::from_micros(16_667 + ((seed >> 16) % 9) as u64 * 1000 - 4000);
            t += dt;
            elapsed += dt.as_secs_f32();
            let before = app.frames_total;
            app.pump_at(t);
            worst = worst.max(app.frames_total - before);
        }
        (app.frames_total - start, elapsed, worst)
    }

    #[test]
    fn every_system_runs_at_its_real_frame_rate_not_faster_and_never_in_bursts() {
        let s = Scratch::new();
        s.put("nes", "synthetic.nes", &nes_rom());
        s.put("gb", "synthetic.gb", &gb_rom());
        let mut app = s.app();
        app.on_enter();
        for (console, hz) in [(Console::Nes, 60.0988f32), (Console::Gb, 59.7275)] {
            app.set_console(console);
            app.load_selected_rom();
            assert!(app.deck.is_some(), "{} loads: {}", console.name(), app.status);
            app.menu_visible = false;
            let (frames, secs, worst) = drive_clock(&mut app, 20.0);
            let rate = frames as f32 / secs;
            assert!((rate - hz).abs() < 0.25, "{}: ran {rate:.3} frames a second, the system runs {hz}", console.name());
            assert!(worst <= 2, "{}: a tick ran {worst} frames in a burst", console.name());
            assert!((app.frame_seconds() - 1.0 / hz).abs() < 1e-6, "{}: wrong frame period", console.name());
            // A stall is not made up by a burst of fast game time.
            let before = app.frames_total;
            let later = app.last_tick + std::time::Duration::from_millis(600);
            app.pump_at(later);
            let burst = app.frames_total - before;
            assert!(burst as usize <= catch_up_frames(1.0), "{}: a 600 ms stall ran {burst} frames at once", console.name());
            // and the clock goes on normally afterwards
            let (_, _, worst) = drive_clock(&mut app, 2.0);
            assert!(worst <= 2, "{}: bursts after the stall ({worst})", console.name());
        }
        assert!((NEOGEO_FRAME_SECONDS - 1.0 / 59.1856).abs() < 1e-6 && (FRAME_SECONDS - 1.0 / 60.0988).abs() < 1e-6);
        assert!(catch_up_frames(0.5) >= 2 && catch_up_frames(1.0) <= 4 && catch_up_frames(2.0) >= 6);
    }

    #[test]
    fn the_clock_runs_the_frames_the_wall_clock_says_and_no_more_than_a_handful() {
        let s = Scratch::new();
        let mut app = nes_app(&s);
        app.last_tick = Instant::now() - std::time::Duration::from_secs(3);
        let before = app.frames_total;
        app.pump();
        let ran = app.frames_total - before;
        assert!((1..=8).contains(&ran), "a long stall catches up gradually, ran {ran}");
        app.settings.speed = 3; // 200%
        assert!((app.frame_seconds() - FRAME_SECONDS / 2.0).abs() < 1e-6);
        app.touch_settings();
        assert!(app.shared.muted.load(Ordering::Relaxed), "no game audio at 200%: it would be a squeal");
    }

    #[test]
    fn leaving_pauses_the_game_and_coming_back_resumes_it_unless_told_to_keep_playing() {
        let s = Scratch::new();
        let mut app = nes_app(&s);
        app.on_exit();
        assert_eq!(app.running(), Some(false));
        assert!(!app.needs_background_audio());
        app.on_enter();
        assert_eq!(app.running(), Some(true), "back where it was");
        assert!(!app.menu_visible);
        // keep playing
        app.menu_visible = true;
        app.edit_row(Row::Leaving, 1);
        assert!(app.global.keep_playing);
        app.on_exit();
        assert_eq!(app.running(), Some(true));
        assert!(app.needs_background_audio());
        let before = app.frames_total;
        app.last_tick = Instant::now() - std::time::Duration::from_millis(100);
        app.background_tick();
        assert!(app.frames_total > before, "the game runs on behind the launcher");
        // held keys do not stay held
        assert!(app.held.grid.iter().all(|g| !g));
    }

    // ----- menus -----

    #[test]
    fn every_menu_row_edits_presses_and_shows_something_on_every_system() {
        let s = Scratch::new();
        s.put("nes", "synthetic.nes", &nes_rom());
        s.put("gb", "synthetic.gb", &gb_rom());
        let mut app = s.app();
        app.on_enter();
        let mut i = Input::default();
        for console in CONSOLES {
            app.set_console(console);
            app.menu_visible = true;
            for (r, row) in MENU.iter().enumerate() {
                app.list.selected = r;
                for delta in [1, 1, -1, -1, 1] {
                    app.menu_visible = true;
                    app.in_library = false;
                    app.list.selected = r;
                    app.tick(&press(&mut i, |i| i.knob2 = delta));
                    app.in_library = false;
                    app.menu_visible = true;
                    app.list.selected = r;
                    app.tick(&press(&mut i, |i| i.knob2_press = true));
                }
                let rows = app.slint_rows();
                assert_eq!(rows.len(), app.slint_row_shapes().len());
                assert!(rows.iter().all(|(l, v, g)| !l.is_empty() && !v.is_empty() && !g), "{console:?} {row:?}: {rows:?}");
                assert!(!app.status.is_empty(), "{row:?} said nothing");
            }
            if app.deck.is_some() {
                app.unload();
            }
        }
    }

    #[test]
    fn the_menu_has_no_dead_ends_every_row_is_reachable_and_the_library_leads_back() {
        let s = Scratch::new();
        s.put("nes", "one.nes", &nes_rom());
        s.put("nes", "two.nes", &nes_rom());
        let mut app = s.app();
        app.on_enter();
        let mut i = Input::default();
        // walk down all rows and back up
        for r in 1..MENU.len() {
            app.tick(&press(&mut i, |i| i.navigation_steps = 1));
            assert_eq!(app.slint_selected(), r);
        }
        for _ in 0..MENU.len() * 2 {
            app.tick(&press(&mut i, |i| i.navigation_steps = -1));
        }
        assert!(app.slint_selected() < MENU.len());
        // Library row: press opens, Back leaves, left leaves, a game starts
        app.list.selected = MENU.iter().position(|r| *r == Row::Library).unwrap();
        app.tick(&press(&mut i, |i| i.knob2_press = true));
        assert!(app.in_library);
        let rows = app.slint_rows();
        assert_eq!(rows[0].0, "Back");
        assert_eq!(rows.len(), 3);
        app.list.selected = 0;
        app.tick(&press(&mut i, |i| i.knob2_press = true));
        assert!(!app.in_library, "Back leaves");
        assert_eq!(MENU[app.slint_selected()], Row::Library, "and the cursor is back on the Library row");
        app.tick(&press(&mut i, |i| i.knob2 = 1));
        assert!(app.in_library, "right opens the library as well");
        app.tick(&press(&mut i, |i| i.knob2 = -1));
        assert!(!app.in_library, "left goes back");
        app.tick(&press(&mut i, |i| i.knob2_press = true));
        app.tick(&press(&mut i, |i| i.navigation_steps = 1));
        assert_eq!(app.rom_name(), "two", "the cursor selects the game under it");
        app.tick(&press(&mut i, |i| i.knob2_press = true));
        assert_eq!(app.loaded_rom_name.as_deref(), Some("two"));
        assert!(!app.menu_visible && !app.in_library);
        // from the game back to the menu: the Play row says it is playing
        app.tick(&press(&mut i, |i| i.knob1_press = true));
        assert_eq!(app.row_value(Row::Play), "playing");
        app.list.selected = MENU.iter().position(|r| *r == Row::Play).unwrap();
        app.tick(&press(&mut i, |i| i.knob2_press = true));
        assert!(!app.menu_visible, "Play comes back to the running game, it does not restart it");
        assert!(app.frames_total < 3_000);
    }

    #[test]
    fn the_library_search_filters_and_an_empty_result_is_still_a_valid_list() {
        let s = Scratch::new();
        for n in ["mario.nes", "metroid.nes", "zelda.nes"] {
            s.put("nes", n, &nes_rom());
        }
        let mut app = s.app();
        app.open_library();
        assert_eq!(app.slint_rows().len(), 4);
        app.slint_library_search("m");
        assert_eq!(app.slint_rows().len(), 3, "Back and two games");
        app.slint_library_search("zzz");
        let rows = app.slint_rows();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].0, "No game matches");
        let mut i = Input::default();
        app.list.selected = 1;
        app.tick(&press(&mut i, |i| i.knob2_press = true));
        assert!(app.deck.is_none(), "the placeholder row loads nothing");
        app.slint_library_search("");
        assert_eq!(app.slint_rows().len(), 4);
    }

    #[test]
    fn touch_picks_systems_starts_games_and_ignores_strays() {
        let s = Scratch::new();
        s.put("gb", "synthetic.gb", &gb_rom());
        let mut app = s.app();
        for (k, c) in CONSOLES.iter().enumerate() {
            app.slint_pointer_pick(k as f32, 0.0);
            assert_eq!(app.console, *c);
        }
        for stray in [-1.0, f32::NAN, f32::INFINITY, 5.0, 19.0, 22.0, 639.0, 1e9] {
            let console = app.console;
            app.slint_pointer_pick(stray, stray);
            assert_eq!(app.console, console, "{stray}");
        }
        app.slint_pointer_pick(3.0, 0.0);
        assert_eq!(app.console, Console::Gb);
        app.slint_pointer_pick(21.0, 0.0);
        assert!(app.deck.is_some(), "LOAD SELECTED: {}", app.status);
        app.menu_visible = true;
        app.slint_pointer_pick(20.0, 0.0);
        assert!(!app.menu_visible, "GAME VIEW goes back to the running game");
        app.slint_pointer_pick(0.0, 0.0);
        assert_eq!(app.console, Console::Gb, "no menu touches while the game fills the screen");
    }

    // ----- per-game settings -----

    #[test]
    fn settings_are_kept_per_game_and_come_back_in_a_new_session() {
        let s = Scratch::new();
        s.put("nes", "a.nes", &nes_rom());
        s.put("nes", "b.nes", &nes_rom());
        let mut app = s.app();
        app.on_enter();
        app.edit_row(Row::Scale, 1);
        app.edit_row(Row::Filter, 1);
        app.edit_row(Row::Filter, 1);
        app.edit_row(Row::Turbo, 1);
        app.settings.volume = 0.35;
        app.touch_settings();
        let a = app.settings.clone();
        assert_eq!((a.scale, a.filter, a.turbo), (1, 2, 3));
        app.edit_row(Row::Play, 1); // game b
        assert_eq!(app.rom_name(), "b");
        assert_eq!(app.settings, GameSettings::default(), "b has its own, untouched");
        app.on_exit();
        let mut again = s.app();
        again.on_enter();
        assert_eq!(again.global.last.get("nes").map(|s| s.as_str()), Some("b"), "the last game is remembered");
        again.edit_row(Row::Play, 1);
        assert_eq!(again.rom_name(), "a");
        assert_eq!(again.settings, a, "a's settings were saved to disk");
        assert!((again.shared.volume.get() - 0.35).abs() < 1e-4, "and the speakers use them");
    }

    #[test]
    fn a_damaged_or_out_of_range_settings_file_is_brought_back_into_range() {
        let s = Scratch::new();
        s.put("nes", "a.nes", &nes_rom());
        let dir = s.dir.join("saves").join("nes");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.settings.json"), br#"{"scale":99,"filter":-4,"volume":7.5,"speed":42,"turbo":1000}"#).unwrap();
        let app = s.app();
        assert_eq!(app.settings, GameSettings { scale: 0, filter: 0, volume: 0.8, speed: 1, turbo: 2 }.clone(), "an unreadable file falls back to the defaults");
        std::fs::write(dir.join("a.settings.json"), br#"{"scale":99,"volume":7.5,"speed":42,"turbo":1000}"#).unwrap();
        let app = s.app();
        assert_eq!(app.settings.scale, video::SCALE_NAMES.len() - 1);
        assert_eq!(app.settings.volume, 1.0);
        assert_eq!(app.settings.speed, SPEEDS.len() - 1);
        assert_eq!(app.settings.turbo, TURBO_RATES.len() - 1);
        std::fs::write(dir.join("a.settings.json"), b"\x00\x01 not json").unwrap();
        assert_eq!(s.app().settings, GameSettings::default());
    }

    #[test]
    fn game_names_cannot_escape_the_save_folder() {
        assert_eq!(safe_name("../../etc/passwd"), ".._.._etc_passwd");
        assert_eq!(safe_name("Sonic the Hedgehog (USA)"), "Sonic the Hedgehog (USA)");
        let s = Scratch::new();
        let app = s.app();
        assert!(app.state_path(Console::Nes, "../x", 0).starts_with(s.dir.join("saves").join("nes")));
    }

    // ----- ports -----

    #[test]
    fn the_mod_jacks_press_pads_pause_reset_and_set_the_volume() {
        let s = Scratch::new();
        let modbus = Arc::new(ModBus::new());
        let mut app = s.app_on(Arc::clone(&modbus));
        s.put("nes", "synthetic.nes", &nes_rom());
        app.on_enter();
        app.load_selected_rom();
        let jack = |name: &str| modbus.get(modbus.index_of(name).unwrap_or_else(|| panic!("no jack {name}"))).unwrap();
        jack("Retro: Right").set(1.0);
        app.tick(&Input::default());
        assert!(app.pad().grid[pads::RIGHT], "a patched gate holds the D-pad right");
        jack("Retro: Right").set(0.0);
        app.tick(&Input::default());
        assert!(!app.pad().grid[pads::RIGHT]);
        jack("Retro: Pause").set(1.0);
        app.tick(&Input::default());
        assert_eq!(app.running(), Some(false), "a high Pause gate holds the game");
        jack("Retro: Pause").set(0.0);
        app.tick(&Input::default());
        assert_eq!(app.running(), Some(true));
        app.shared.ring.clear();
        app.step_frames(10);
        let frames = app.frames_total;
        jack("Retro: Reset").set(1.0);
        app.tick(&Input::default());
        assert_eq!(app.status, "reset synthetic", "{}", app.status);
        assert!(app.frames_total <= frames, "a reset starts the game again");
        jack("Retro: Volume").set(0.5);
        app.tick(&Input::default());
        assert!((app.shared.volume.get() - 0.4).abs() < 1e-4, "0.8 x 0.5, got {}", app.shared.volume.get());
    }

    #[test]
    fn the_game_publishes_its_sound_level_a_trigger_on_hits_picture_brightness_and_button_activity() {
        let s = Scratch::new();
        let modbus = Arc::new(ModBus::new());
        let mut app = s.app_on(Arc::clone(&modbus));
        s.put("nes", "synthetic.nes", &nes_rom());
        app.on_enter();
        let mut proc = app.audio_processor().unwrap();
        let idx = |n: &str| modbus.source_index(n).unwrap_or_else(|| panic!("no output {n}"));
        let (level, hit, luma, buttons) = (idx(OUT_LEVEL), idx(OUT_HIT), idx(OUT_LUMA), idx(OUT_BUTTONS));
        // silence, then a loud burst: a trigger fires once, the level follows the sound
        for _ in 0..6 {
            block(proc.as_mut(), 480);
        }
        assert_eq!(modbus.take_source_peak(hit), 0.0);
        for k in 0..4800 {
            app.shared.ring.push(if k % 2 == 0 { 0.7 } else { -0.7 });
        }
        block(proc.as_mut(), 480);
        assert!(modbus.take_source_peak(hit) > 0.9, "a sound onset is a trigger");
        assert!(modbus.peek_source(level) > 0.5, "level follows the sound, got {}", modbus.peek_source(level));
        for _ in 0..4 {
            block(proc.as_mut(), 480);
        }
        assert_eq!(modbus.peek_source(hit), 0.0, "the trigger ends");
        for _ in 0..200 {
            block(proc.as_mut(), 480);
        }
        assert!(modbus.peek_source(level) < 0.05, "and the level falls away in silence");
        // picture and buttons
        app.load_selected_rom();
        app.step_frames(40);
        app.tick(&press(&mut Input::default(), |i| {
            i.grid[pads::A] = true;
            i.grid[pads::B] = true;
        }));
        assert!(modbus.peek_source(buttons) > 0.2, "two buttons held");
        assert!(modbus.peek_source(luma) > 0.0, "the backdrop is not black");
        assert!(["Retro: Level", "Retro: Sound Trig", "Retro: Luma", "Retro: Buttons"].iter().all(|n| modbus.source_index(n).is_some()));
    }

    #[test]
    fn the_audio_thread_never_allocates_with_a_game_playing_or_with_nothing() {
        let s = Scratch::new();
        let mut app = nes_app(&s);
        let mut proc = app.audio_processor().unwrap();
        let mut buf = vec![0.0f32; 1024];
        for _ in 0..3 {
            proc.process(&mut buf, 2, 48_000.0);
        }
        app.step_frames(60);
        for _ in 0..12 {
            let (_, allocs) = alloc_guard::count(|| proc.process(&mut buf, 2, 48_000.0));
            assert_eq!(allocs, 0, "a block with game audio in it allocated");
        }
        let (_, allocs) = alloc_guard::count(|| {
            for _ in 0..40 {
                proc.process(&mut buf, 2, 48_000.0)
            }
        });
        assert_eq!(allocs, 0, "an idle block allocated");
    }

    #[test]
    fn game_audio_keeps_order_through_the_ring_and_can_be_flushed() {
        let s = Scratch::new();
        let mut app = s.app();
        let mut proc = app.audio_processor().unwrap();
        for k in 0..64 {
            app.shared.ring.push(k as f32 / 100.0);
            app.shared.ring.push(-(k as f32) / 100.0);
        }
        app.shared.volume.set(1.0);
        app.shared.sample_rate.set(48_000.0);
        let out = block(proc.as_mut(), 64);
        assert!((out[2 * 10] - 0.10).abs() < 1e-5 && (out[2 * 10 + 1] + 0.10).abs() < 1e-5);
        app.shared.ring.push(0.9);
        app.shared.ring.push(0.9);
        app.shared.ring.clear();
        assert!(block(proc.as_mut(), 8).iter().all(|v| *v == 0.0), "a flushed ring is silence");
    }

    // ----- the picture -----

    #[test]
    fn the_game_fills_the_800_by_480_panel_in_every_scale_and_filter_and_sends_it_to_the_front_end() {
        let s = Scratch::new();
        let mut app = nes_app(&s);
        app.step_frames(10);
        for scale in 0..video::SCALE_NAMES.len() {
            for filter in 0..video::FILTER_NAMES.len() {
                app.settings.scale = scale;
                app.settings.filter = filter;
                app.touch_settings();
                match app.slint_extra() {
                    crate::app::SlintExtra::Retro(r) => {
                        assert!(!r.menu_visible);
                        assert_eq!((r.frame_w, r.frame_h), (800, 480), "scale {scale} filter {filter}");
                        assert_eq!(r.frame_rgba.len(), 800 * 480 * 4);
                        assert!(r.frame_rgba.chunks(4).any(|p| p[0] != 0 || p[1] != 0 || p[2] != 0), "the picture is there");
                    }
                    _ => panic!("Retro sends its own panel"),
                }
            }
        }
        // the menu preview is the raw frame
        app.menu_visible = true;
        if let crate::app::SlintExtra::Retro(r) = app.slint_extra() {
            assert_eq!((r.frame_w, r.frame_h), (256, 240));
        }
        // and the raster screen draws both views
        let mut fb = FrameBuffer::new();
        app.draw(&mut fb);
        app.menu_visible = false;
        app.draw(&mut fb);
    }

    /// A test card: border, colour bars, a diagonal, a 1-pixel grid and a ramp, so every scale and filter shows.
    fn test_card(w: usize, h: usize) -> Vec<u8> {
        let mut v = vec![0u8; w * h * 4];
        let bars = [[255u8, 255, 255], [255, 255, 0], [0, 255, 255], [0, 255, 0], [255, 0, 255], [255, 0, 0], [0, 0, 255]];
        for y in 0..h {
            for x in 0..w {
                let c: [u8; 3] = if x < 2 || y < 2 || x >= w - 2 || y >= h - 2 {
                    [255, 255, 255]
                } else if y < h / 3 {
                    bars[x * bars.len() / w]
                } else if x == y * w / h || x == w - 1 - y * w / h {
                    [255, 160, 0]
                } else if y > h * 3 / 4 {
                    let g = (x * 255 / w) as u8;
                    [g, g, g]
                } else if (x + y) % 8 == 0 {
                    [90, 90, 90]
                } else {
                    [20, 30, 60]
                };
                v[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        v
    }

    /// With `PORTAMAX_RETRO_STILLS=<dir>` the screens are written as PNG files to look at.
    #[test]
    fn stills_of_the_menu_the_library_and_every_scale_and_filter() {
        let Some(dir) = std::env::var_os("PORTAMAX_RETRO_STILLS").map(PathBuf::from) else { return };
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, rgba: &[u8], w: u32, h: u32| {
            let file = std::fs::File::create(dir.join(name)).unwrap();
            let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(rgba).unwrap();
        };
        let s = Scratch::new();
        for n in ["alpha", "bravo", "charlie"] {
            s.put("nes", &format!("{n}.nes"), &nes_rom());
        }
        s.put("gb", "tiny.gb", &gb_rom());
        let panel = |fb: &mut FrameBuffer| -> Vec<u8> { fb.panel_buffer().iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect() };
        let mut app = s.app();
        app.on_enter();
        let mut fb = FrameBuffer::new();
        app.draw(&mut fb);
        write("menu_empty_game.png", &panel(&mut fb), 800, 480);
        app.open_library();
        app.list.selected = 2;
        app.draw(&mut fb);
        write("library.png", &panel(&mut fb), 800, 480);
        app.close_library();
        app.load_selected_rom();
        app.step_frames(21);
        // The test cartridge shows one flat colour, which hides what scale and filter do: look at a test card.
        for (tag, (tw, th)) in [("nes", (256usize, 240usize)), ("gb", (160, 144))] {
            let card = test_card(tw, th);
            for (si, sn) in video::SCALE_NAMES.iter().enumerate() {
                for (fi, fname) in video::FILTER_NAMES.iter().enumerate() {
                    app.settings.scale = si;
                    app.settings.filter = fi;
                    app.touch_settings();
                    app.last_frame = Some((tw, th, card.clone()));
                    app.frame_gen += 1;
                    if let crate::app::SlintExtra::Retro(r) = app.slint_extra() {
                        write(&format!("game_{tag}_{}_{}.png", sn.replace(':', ""), fname.replace(' ', "_")), &r.frame_rgba, r.frame_w, r.frame_h);
                    }
                }
            }
        }
        app.menu_visible = true;
        app.draw(&mut fb);
        write("menu_playing.png", &panel(&mut fb), 800, 480);
        // a checkerboard shows what each filter really does to pixels
        let mut chk = Vec::new();
        for y in 0..24 {
            for x in 0..40 {
                chk.extend_from_slice(&if (x / 2 + y / 2) % 2 == 0 { [240u8, 200, 60, 255] } else { [30, 40, 120, 255] });
            }
        }
        for (fi, fname) in video::FILTER_NAMES.iter().enumerate() {
            let mut out = Vec::new();
            video::compose(&chk, 40, 24, 0, fi, 800, 480, &mut out);
            write(&format!("filters_{}.png", fname.replace(' ', "_")), &out, 800, 480);
        }
    }

    // ----- hand-off from the Files app -----

    #[test]
    fn the_files_app_can_hand_a_rom_to_retro() {
        let s = Scratch::new();
        let outside = s.dir.join("downloads").join("synthetic.gb");
        std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
        std::fs::write(&outside, gb_rom()).unwrap();
        assert!(!request_rom(Path::new("/x/notes.txt")), "not a game");
        assert!(!request_rom(Path::new("/x/noextension")));
        assert!(request_rom(&outside));
        let mut app = s.app();
        app.on_enter();
        assert_eq!(app.console, Console::Gb, "the system follows the file");
        assert_eq!(app.loaded_rom_name.as_deref(), Some("synthetic"), "{}", app.status);
        assert!(app.deck.is_some() && !app.menu_visible);
        assert!(REQUESTED_ROM.lock().unwrap().is_none(), "taken once");
    }

    // ----- touch controls and the audit walker -----

    #[test]
    fn the_touch_layout_has_big_targets_inside_the_panel_without_overlaps_on_every_system() {
        for console in CONSOLES {
            for n in [0usize, 1, 4, 10, 30] {
                for paused in [false, true] {
                    let l = touch_layout(console, n, paused);
                    assert!(l.iter().any(|b| b.code == TOUCH_MENU) && l.iter().any(|b| b.code == TOUCH_PAUSE), "{console:?}");
                    for b in &l {
                        assert!(b.w >= TOUCH_MIN_PX && b.h >= TOUCH_MIN_PX, "{console:?} {b:?} is smaller than a fingertip");
                        assert!(b.x >= 0 && b.y >= 0 && b.x + b.w <= 800 && b.y + b.h <= 480, "{console:?} {b:?} leaves the panel");
                        assert!(!b.label.is_empty());
                    }
                    for (i, a) in l.iter().enumerate() {
                        for b in &l[i + 1..] {
                            assert_ne!(a.code, b.code, "{console:?}: two buttons for one pad");
                            let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                            assert!(apart, "{console:?}: {a:?} overlaps {b:?}");
                        }
                    }
                }
            }
        }
        // the pause button says what it will do
        assert!(touch_layout(Console::Nes, 0, true).iter().any(|b| b.label == "RESUME"));
        assert!(touch_layout(Console::Nes, 0, false).iter().any(|b| b.label == "PAUSE"));
        // each system offers the buttons its games read
        let has = |c: Console, pad: usize| touch_layout(c, 0, false).iter().any(|b| b.code == pad as i32);
        assert!(has(Console::Nes, pads::A) && has(Console::Nes, pads::START) && !has(Console::Nes, pads::X));
        assert!(has(Console::Snes, pads::X) && has(Console::Snes, pads::L) && has(Console::Snes, pads::R));
        assert!(has(Console::NeoGeo, pads::Y) && has(Console::Arcade, pads::COIN) && has(Console::Arcade, pads::START_2));
    }

    #[test]
    fn touching_the_on_screen_buttons_holds_and_lets_go_of_pads_for_the_game() {
        let s = Scratch::new();
        let mut app = nes_app(&s);
        let idle = Input::default();
        assert!(!app.menu_visible);
        app.slint_pointer_pick((TOUCH_PRESS + pads::A as i32) as f32, 0.0);
        app.slint_pointer_pick((TOUCH_PRESS + pads::RIGHT as i32) as f32, 0.0);
        app.tick(&idle);
        let p = app.pad();
        assert!(p.grid[pads::A] && p.grid[pads::RIGHT] && !p.grid[pads::B], "two fingers at once");
        app.tick(&idle);
        assert!(app.pad().grid[pads::A], "held while the finger stays down");
        app.slint_pointer_pick((TOUCH_RELEASE + pads::A as i32) as f32, 0.0);
        app.tick(&idle);
        assert!(!app.pad().grid[pads::A] && app.pad().grid[pads::RIGHT]);
        // opposite directions cancel as with a real D-pad
        app.slint_pointer_pick((TOUCH_PRESS + pads::LEFT as i32) as f32, 0.0);
        app.tick(&idle);
        assert!(!app.pad().grid[pads::LEFT] && !app.pad().grid[pads::RIGHT]);
        app.slint_pointer_pick(TOUCH_ALL_UP as f32, 0.0);
        app.tick(&idle);
        assert_eq!(app.pad().grid, [false; 16]);
        // the touch reaches the emulated joypad
        app.slint_pointer_pick((TOUCH_PRESS + pads::START as i32) as f32, 0.0);
        app.tick(&idle);
        app.apply_pad_input();
        // a hardware key held at the same time still works
        let mut key = Input::default();
        key.grid[pads::B] = true;
        app.tick(&key);
        assert!(app.pad().grid[pads::B] && app.pad().grid[pads::START]);
    }

    #[test]
    fn the_menu_button_the_pause_button_and_a_tap_on_the_picture_do_what_they_say() {
        let s = Scratch::new();
        let mut app = nes_app(&s);
        let idle = Input::default();
        // pause and resume
        assert_eq!(app.running(), Some(true));
        app.slint_pointer_pick(TOUCH_PAUSE as f32, 0.0);
        assert_eq!(app.running(), Some(false));
        if let crate::app::SlintExtra::Retro(r) = app.slint_extra() {
            assert!(r.paused && r.touch_labels.iter().any(|l| l == "RESUME"));
        }
        app.slint_pointer_pick(TOUCH_PAUSE as f32, 0.0);
        assert_eq!(app.running(), Some(true));
        // the buttons are shown at first, and rect data comes in fours
        if let crate::app::SlintExtra::Retro(r) = app.slint_extra() {
            assert!(r.touch_visible, "no key used yet: Auto shows the buttons");
            assert_eq!(r.touch_rects.len(), r.touch_codes.len() * 4);
            assert_eq!(r.touch_labels.len(), r.touch_codes.len());
            assert_eq!(r.touch_down.len(), r.touch_codes.len());
        }
        // Auto: a key hides them, a tap on the picture brings them back (and does not open the menu)
        let mut key = Input::default();
        key.grid[pads::A] = true;
        app.tick(&key);
        assert!(!app.touch_visible());
        app.slint_pointer_pick(TOUCH_PICTURE as f32, 0.0);
        assert!(app.touch_visible() && !app.menu_visible);
        // a held button shows as held
        app.slint_pointer_pick((TOUCH_PRESS + pads::B as i32) as f32, 0.0);
        if let crate::app::SlintExtra::Retro(r) = app.slint_extra() {
            let i = r.touch_codes.iter().position(|&c| c == pads::B as i32).unwrap();
            assert!(r.touch_down[i]);
        }
        // the menu button opens the menu and lets go of everything
        app.slint_pointer_pick(TOUCH_MENU as f32, 0.0);
        assert!(app.menu_visible && app.touch == [false; 16]);
        if let crate::app::SlintExtra::Retro(r) = app.slint_extra() {
            assert!(!r.touch_visible && r.touch_codes.is_empty(), "no overlay on the menu");
        }
        // Off: the buttons stay away and a tap on the picture is the way to the menu
        app.slint_pointer_pick(20.0, 0.0);
        assert!(!app.menu_visible);
        app.global.touch = 2;
        assert!(!app.touch_visible());
        app.slint_pointer_pick(TOUCH_PICTURE as f32, 0.0);
        assert!(app.menu_visible, "tap to menu");
        // On: always drawn, even after keys
        app.slint_pointer_pick(20.0, 0.0);
        app.global.touch = 1;
        app.tick(&key);
        assert!(app.touch_visible());
        app.slint_pointer_pick(TOUCH_PICTURE as f32, 0.0);
        assert!(!app.menu_visible, "with the buttons on, a tap on the picture does nothing");
        app.tick(&idle);
    }

    #[test]
    fn game_view_touches_ignore_strays_and_the_menu_ignores_game_view_codes() {
        let s = Scratch::new();
        let mut app = nes_app(&s);
        for stray in [-1.0f32, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, 5.0, 99.0, 116.0, 199.0, 216.0, 303.0, 311.0, 1e9] {
            app.slint_pointer_pick(stray, stray);
            assert_eq!(app.touch, [false; 16], "{stray}");
            assert!(!app.menu_visible, "{stray}");
        }
        app.menu_visible = true;
        app.slint_pointer_pick((TOUCH_PRESS + 3) as f32, 0.0);
        app.slint_pointer_pick(TOUCH_PAUSE as f32, 0.0);
        assert_eq!(app.touch, [false; 16], "the menu has no game buttons");
        assert_eq!(app.running(), Some(true), "and no pause button");
        // leaving the app lets go of everything
        app.menu_visible = false;
        app.slint_pointer_pick((TOUCH_PRESS + 2) as f32, 0.0);
        app.on_exit();
        assert_eq!(app.touch, [false; 16]);
    }

    #[test]
    fn the_touch_controls_row_edits_and_is_kept() {
        let s = Scratch::new();
        let mut app = s.app();
        let row = MENU.iter().position(|r| *r == Row::TouchControls).expect("a menu row");
        assert_eq!(app.row_value(Row::TouchControls), "Auto");
        app.list.selected = row;
        let mut i = Input::default();
        app.tick(&press(&mut i, |i| i.knob2 = 1));
        assert_eq!(app.row_value(Row::TouchControls), "On");
        app.tick(&press(&mut i, |i| i.knob2_press = true));
        assert_eq!(app.row_value(Row::TouchControls), "Off");
        app.tick(&press(&mut i, |i| i.knob2_press = true));
        assert_eq!(app.row_value(Row::TouchControls), "Auto", "it wraps");
        app.tick(&press(&mut i, |i| i.knob2 = -1));
        assert_eq!(app.row_value(Row::TouchControls), "Off");
        let again = s.app();
        assert_eq!(again.row_value(Row::TouchControls), "Off", "kept in saves/retro.json");
    }

    /// A random walk over every input Retro has (knobs, the D-pad, the pointer codes of both views, the search,
    /// leaving and entering), 6000 steps, checking after each one that the screen is consistent, and in the end
    /// that every menu row, every screen and every touch code was visited and the way back to the menu is never
    /// more than two moves away.
    #[test]
    fn a_walker_visits_every_screen_row_and_link_and_is_never_stuck() {
        let s = Scratch::new();
        for n in ["one", "two", "three"] {
            s.put("nes", &format!("{n}.nes"), &nes_rom());
        }
        s.put("gb", "tiny.gb", &gb_rom());
        s.put("snes", "plain.sfc", &snes_rom());
        let mut app = s.app();
        app.on_enter();
        let mut screens = std::collections::BTreeSet::new();
        let mut rows_pressed = std::collections::BTreeSet::new();
        let mut rows_edited = std::collections::BTreeSet::new();
        let mut codes = std::collections::BTreeSet::new();
        let mut consoles = std::collections::BTreeSet::new();
        let pointer: Vec<i32> = (0..=4).chain([20, 21, -1, 999]).chain((0..16).flat_map(|p| [TOUCH_PRESS + p, TOUCH_RELEASE + p])).chain([TOUCH_MENU, TOUCH_PICTURE, TOUCH_PAUSE, TOUCH_ALL_UP]).collect();
        let mut rng = 0x2545_F491u32;
        let mut next = move || {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            rng
        };
        for step in 0..6000 {
            let mut i = Input::default();
            match next() % 20 {
                0 | 1 => i.knob2 = 1,
                2 => i.knob2 = -1,
                3 | 4 => i.knob2_press = true,
                5 | 6 => i.navigation_steps = 1,
                7 => i.navigation_steps = -1,
                8 => i.knob1_press = true,
                9..=12 => {
                    let code = pointer[(next() as usize) % pointer.len()];
                    codes.insert(code);
                    app.slint_pointer_pick(code as f32, 0.0);
                }
                13 => app.slint_library_search(["", "o", "zzz", "t"][(next() % 4) as usize]),
                14 => {
                    // leaving and coming back (without the Files hand-off, which other tests share)
                    app.on_exit();
                    app.active = true;
                    if app.auto_paused {
                        app.running = true;
                        app.auto_paused = false;
                    }
                }
                15 => i.stick_click = true,
                16 => i.grid[(next() % 16) as usize] = true,
                _ => {}
            }
            let (row_before, was_menu, was_lib) = (app.list.selected, app.menu_visible, app.in_library);
            app.tick(&i);
            if was_menu && !was_lib && row_before < MENU.len() {
                if i.knob2_press {
                    rows_pressed.insert(row_before);
                }
                if i.knob2 != 0 {
                    rows_edited.insert(row_before);
                }
            }
            // consistency after every step
            let rows = app.slint_rows();
            assert_eq!(rows.len(), app.slint_row_shapes().len(), "step {step}");
            assert!(!rows.is_empty() && app.slint_selected() < rows.len(), "step {step}: selected {} of {}", app.slint_selected(), rows.len());
            assert!(rows.iter().all(|(l, _, g)| !l.is_empty() && !g), "step {step}");
            assert!(!app.hint().is_empty());
            if !app.menu_visible {
                assert!(app.loaded_rom_name.is_some() && app.deck.is_some(), "step {step}: the game view needs a game");
            }
            assert!(!app.in_library || app.menu_visible, "step {step}: the library is part of the menu");
            if app.menu_visible {
                assert_eq!(app.touch, [false; 16], "step {step}: no button stays held on the menu");
            }
            let pad = app.pad();
            assert!(!(pad.grid[pads::LEFT] && pad.grid[pads::RIGHT]) && !(pad.grid[pads::UP] && pad.grid[pads::DOWN]));
            consoles.insert(app.console.name());
            screens.insert(match (app.menu_visible, app.in_library) {
                (false, _) => "game",
                (true, true) => "library",
                (true, false) => "menu",
            });
            let _ = app.slint_extra();
            if step % 50 == 0 {
                let mut fb = FrameBuffer::new();
                app.draw(&mut fb);
            }
        }
        assert_eq!(screens.len(), 3, "screens visited: {screens:?}");
        assert!(consoles.len() >= 3, "systems visited: {consoles:?}");
        let missing: Vec<_> = (0..MENU.len()).filter(|r| !rows_pressed.contains(r)).map(|r| MENU[r].label()).collect();
        assert!(missing.is_empty(), "rows never pressed: {missing:?}");
        let missing: Vec<_> = (0..MENU.len()).filter(|r| !rows_edited.contains(r)).map(|r| MENU[r].label()).collect();
        assert!(missing.is_empty(), "rows never edited: {missing:?}");
        assert!(pointer.iter().all(|c| codes.contains(c)), "every pointer code was sent");
        // the way back: from wherever the walk ended, two moves reach the menu
        let mut i = Input::default();
        for _ in 0..2 {
            if app.in_library {
                app.tick(&press(&mut i, |i| i.knob2 = -1));
            } else if !app.menu_visible {
                app.tick(&press(&mut i, |i| i.knob1_press = true));
            }
        }
        assert!(app.menu_visible && !app.in_library, "the menu is always two moves away");
    }

    /// Every file RETRO.md points at exists (links to games and saves folders aside), and the ports the manual
    /// lists are in the manifest.
    #[test]
    fn the_retro_manual_links_point_at_real_files_and_ports() {
        let doc = include_str!("../../docs/RETRO.md");
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut checked = 0;
        for token in doc.split('`').skip(1).step_by(2) {
            let t = token.trim();
            let looks_like_path = (t.starts_with("src/") || t.starts_with("docs/") || t.starts_with("apps/") || t.starts_with("tools/") || t.starts_with("assets/")) && !t.contains(' ') && !t.contains('<') && !t.contains('*') && !t.starts_with("src/devices/") && !t.starts_with("src/mame/"); // the last two are paths inside MAME's repository
            if looks_like_path {
                assert!(root.join(t).exists(), "docs/RETRO.md points at {t}, which does not exist");
                checked += 1;
            }
        }
        assert!(checked >= 4, "the manual names its source files ({checked})");
        let m = crate::manifest::discover(&root.join("apps")).into_iter().find(|m| m.id == "retro").expect("Retro is installed");
        for line in doc.lines().filter(|l| l.starts_with("| Retro: ")) {
            let ports = line.trim_start_matches("| ").split('|').next().unwrap_or("");
            for name in ports.split(',') {
                let name = name.trim().trim_start_matches("Retro: ");
                let full = format!("Retro: {name}");
                assert!(m.mod_inputs.iter().chain(m.mod_outputs.iter()).any(|n| n == &full) , "manual lists {full}, which the manifest lacks");
            }
        }
    }

    #[test]
    fn the_rows_have_shapes_for_every_value_and_the_manifest_matches_the_code() {
        let s = Scratch::new();
        let app = s.app();
        let rows = app.slint_rows();
        let shapes = app.slint_row_shapes();
        assert_eq!(rows.len(), shapes.len());
        let vol = MENU.iter().position(|r| *r == Row::Volume).unwrap();
        assert!(matches!(shapes[vol], crate::app::RowShape::Slider(f) if (f - 0.8).abs() < 1e-6));
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let m = crate::manifest::discover(dir).into_iter().find(|m| m.id == "retro").expect("Retro is installed");
        for j in BUTTON_JACKS.iter().map(|(n, _)| *n).chain([IN_VOLUME, IN_PAUSE, IN_RESET]) {
            assert!(m.mod_inputs.iter().any(|n| n == j), "manifest lacks input {j}");
        }
        for o in [OUT_LEVEL, OUT_HIT, OUT_LUMA, OUT_BUTTONS] {
            assert!(m.mod_outputs.iter().any(|n| n == o), "manifest lacks output {o}");
        }
        assert_ne!(m.category, "game", "the launcher has no Games section: that category fell into Utilities by accident");
    }
    /// The owner's own Neo Geo cartridge and BIOS through the whole app (opt-in: `PORTAMAX_USER_ROMS=1`, and
    /// `PORTAMAX_NEOGEO_STILLS=<dir>` for pictures; nothing is stored in the repository). Loads the first game in
    /// `roms/neogeo`, runs it, checks the picture is 320x224 and moving, that sound reached the ring, that Select
    /// puts a credit on screen and that the touch layout is the Neo Geo one; writes the 800x480 panel and a
    /// 1600x900 composed picture.
    #[test]
    fn a_users_neogeo_cartridge_runs_in_the_app() {
        if std::env::var_os("PORTAMAX_USER_ROMS").is_none() {
            return;
        }
        let roms = Path::new(env!("CARGO_MANIFEST_DIR")).join("roms");
        if scan_neogeo_roms(&roms.join("neogeo")).is_empty() || find_neogeo_system(&[roms.clone()]).bios.is_empty() {
            return;
        }
        let saves = std::env::temp_dir().join(format!("portamax_ng_saves_{}", std::process::id()));
        let mut app = RetroApp::with_roots(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), vec![roms], saves.clone());
        app.on_enter();
        app.set_console(Console::NeoGeo);
        app.load_selected_rom();
        assert!(app.deck.is_some(), "the cartridge loads: {}", app.status);
        let mut loud = 0usize;
        let mut hashes = std::collections::BTreeSet::new();
        for chunk in 0..14 {
            app.step_frames(100);
            while let Some(s) = app.shared.ring.pop() {
                if s.abs() > 1e-4 {
                    loud += 1;
                }
            }
            let (w, h, rgba) = app.last_frame.clone().expect("a frame");
            assert_eq!((w, h), (320, 224));
            hashes.insert(rgba.iter().fold(0u64, |a, &b| a.wrapping_mul(31).wrapping_add(b as u64)));
            if chunk == 3 || chunk == 13 {
                if let Some(dir) = std::env::var_os("PORTAMAX_NEOGEO_STILLS").map(PathBuf::from) {
                    std::fs::create_dir_all(&dir).unwrap();
                    let write = |name: String, rgba: &[u8], w: u32, h: u32| {
                        let mut enc = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(dir.join(name)).unwrap()), w, h);
                        enc.set_color(png::ColorType::Rgba);
                        enc.set_depth(png::BitDepth::Eight);
                        enc.write_header().unwrap().write_image_data(rgba).unwrap();
                    };
                    app.menu_visible = false;
                    let mut fb = FrameBuffer::new();
                    app.draw(&mut fb);
                    let panel: Vec<u8> = fb.panel_buffer().iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
                    write(format!("neogeo_800x480_f{}.png", (chunk + 1) * 100), &panel, 800, 480);
                    for (si, name) in [(0usize, "fit"), (1, "integer")] {
                        app.settings.scale = si;
                        app.settings.filter = 0;
                        app.touch_settings();
                        let big = app.composed_frame(1600, 900).unwrap().to_vec();
                        write(format!("neogeo_1600x900_{name}_f{}.png", (chunk + 1) * 100), &big, 1600, 900);
                    }
                    app.settings.scale = 0;
                    app.touch_settings();
                    app.menu_visible = true;
                    app.draw(&mut fb);
                    let menu: Vec<u8> = fb.panel_buffer().iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
                    write("neogeo_menu_800x480.png".into(), &menu, 800, 480);
                    app.menu_visible = false;
                }
            }
        }
        assert!(hashes.len() >= 4, "the picture moves ({} different pictures)", hashes.len());
        assert!(loud > 20_000, "the game makes sound ({loud} loud samples reached the ring)");
        // save, run on, load, run on: the same picture
        app.save_slot = 0;
        app.save_state();
        app.step_frames(20);
        let later = app.last_frame.clone().unwrap().2;
        app.load_state();
        app.step_frames(20);
        assert!(app.last_frame.clone().unwrap().2 == later, "the state restores the game exactly");
        let _ = std::fs::remove_dir_all(saves);
    }
}
