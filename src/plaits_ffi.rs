//! Thin safe wrapper around the real Mutable Instruments Plaits voice
//! (vendor/eurorack, compiled by build.rs into a static lib via the
//! bridge in vendor/bridge/plaits_bridge.cc). This is the boundary where
//! "real DSP, real C++" meets the rest of this otherwise pure-Rust sim.
//!
//! Plaits renders internally at a fixed 48kHz (`plaits::kSampleRate`) --
//! see plaits/dsp/dsp.h. Whatever the actual output device's rate is,
//! `PlaitsVoice::render` resamples (linear interpolation) from 48kHz to
//! it, rather than letting pitch drift with the device's sample rate.
//!
//! A voice made with `with_palette` carries a second engine beside the stock one: the Plaits Palette firmware
//! (vendor/alt/palette, bridged by vendor/bridge/plaits_palette_bridge.cc, namespaces renamed so both link into one
//! binary). `set_firmware` switches between them with an equal-power cross-fade of `FADE_FRAMES` frames at 48 kHz; both
//! voices are made up front, so a switch never allocates. `PlaitsVoice::new` is the stock voice alone, as before, for the
//! apps that host Plaits voices without the choice.

use std::ffi::c_void;
use std::os::raw::c_int;

const PLAITS_SAMPLE_RATE: f32 = 48000.0;
/// How many 48kHz-rate samples to render per refill. Matches
/// plaits::kMaxBlockSize is not required here -- the bridge chunks
/// internally -- this is just a reasonable batch size to amortize the
/// FFI call overhead.
const REFILL_SIZE: usize = 32;
/// The firmware indices of `PlaitsVoice::set_firmware`: the stock Plaits and the Palette fork.
pub const FIRMWARE_STOCK: usize = 0;
pub const FIRMWARE_PALETTE: usize = 1;
/// How long a firmware switch takes to cross-fade, in 48 kHz frames (the same 1536 frames as the other alternate firmwares).
pub const FADE_FRAMES: usize = 1536;

unsafe extern "C" {
    fn plaits_voice_render_held(
        handle: *mut c_void,
        engine: c_int,
        note: f32,
        harmonics: f32,
        timbre: f32,
        morph: f32,
        decay: f32,
        lpg_colour: f32,
        trigger: f32,
        level: f32,
        out: *mut f32,
        size: c_int,
    );
    // The Palette fork (vendor/bridge/plaits_palette_bridge.cc).
    fn pplaits_voice_create() -> *mut c_void;
    fn pplaits_voice_destroy(handle: *mut c_void);
    fn pplaits_engine_count() -> c_int;
    fn pplaits_seed(seed: u32);
    #[allow(clippy::too_many_arguments)]
    fn pplaits_voice_render(
        handle: *mut c_void,
        engine: c_int,
        note: f32,
        harmonics: f32,
        timbre: f32,
        morph: f32,
        decay: f32,
        lpg_colour: f32,
        trigger: f32,
        level: f32,
        level_patched: c_int,
        out: *mut f32,
        size: c_int,
    );
    fn plaits_voice_create() -> *mut c_void;
    fn plaits_voice_destroy(handle: *mut c_void);
    #[allow(clippy::too_many_arguments)]
    fn plaits_voice_render(
        handle: *mut c_void,
        engine: c_int,
        note: f32,
        harmonics: f32,
        timbre: f32,
        morph: f32,
        decay: f32,
        lpg_colour: f32,
        trigger: f32,
        level: f32,
        out: *mut f32,
        size: c_int,
    );
}

/// Parameters for one render call — mirrors plaits::Patch/Modulations,
/// reduced to what this app actually drives.
pub struct PlaitsParams {
    pub engine: i32,
    pub note: f32,
    pub harmonics: f32,
    pub timbre: f32,
    pub morph: f32,
    pub decay: f32,
    pub lpg_colour: f32,
    pub trigger: bool,
}

/// How many engines the compiled Palette recipe has (the app's table must agree; a test checks it).
pub fn palette_engine_count() -> usize {
    unsafe { pplaits_engine_count() as usize }
}

/// Seeds the Palette engines' per-thread random generator (the golden test needs a known start).
#[allow(dead_code)] // only the tests call it
pub fn seed_palette(seed: u32) {
    unsafe { pplaits_seed(seed) }
}

/// The cross-fade gains `(incoming, outgoing)` at frame `pos` of a firmware switch: sin and cos of a quarter turn, so the
/// squares always sum to one (equal power). Frame 0 is all outgoing, `FADE_FRAMES` all incoming.
pub fn fade_gains(pos: usize) -> (f32, f32) {
    let t = (pos as f32 / FADE_FRAMES as f32).min(1.0);
    (t * std::f32::consts::FRAC_PI_2).sin_cos()
}

pub struct PlaitsVoice {
    handle: *mut c_void,
    /// The Palette voice, or null for a voice made with `new`.
    palette: *mut c_void,
    /// Which one sounds (`FIRMWARE_*`).
    firmware: usize,
    /// While a switch cross-fades: the firmware being faded out and the engine it was on, and how far the fade is.
    fading: bool,
    from_firmware: usize,
    from_engine: i32,
    fade_pos: usize,
    /// The engine of the latest block, so a switch knows what the outgoing firmware was playing.
    last_engine: i32,
    src: Vec<f32>,
    /// Read position into `src`, in source-sample units (fractional).
    phase: f32,
    /// `Some(level)` patches Plaits' LEVEL input, so the voice's low-pass gate
    /// follows it and a held note sustains like a normal synth's; `None` is the
    /// module's own behaviour, each trigger a pluck that dies away by itself.
    pub held_level: Option<f32>,
}

// The handle is a heap pointer with no shared mutable state outside what
// we control here; only ever touched from the audio callback thread.
unsafe impl Send for PlaitsVoice {}

impl PlaitsVoice {
    pub fn new() -> Self {
        let handle = unsafe { plaits_voice_create() };
        Self {
            handle,
            palette: std::ptr::null_mut(),
            firmware: FIRMWARE_STOCK,
            fading: false,
            from_firmware: FIRMWARE_STOCK,
            from_engine: 0,
            fade_pos: 0,
            last_engine: 0,
            // Room for the refill and its trimmed history, so the audio thread never grows it.
            src: Vec::with_capacity(256),
            phase: 0.0,
            held_level: None,
        }
    }

    /// A voice that can also be the Palette firmware (`set_firmware`): both are made now, never on the audio thread.
    pub fn with_palette() -> Self {
        let mut v = Self::new();
        v.palette = unsafe { pplaits_voice_create() };
        v
    }

    /// Which firmware sounds now (`FIRMWARE_*`); during a switch, the one being faded in.
    #[allow(dead_code)] // the tests read it
    pub fn firmware(&self) -> usize {
        self.firmware
    }

    /// Whether a firmware switch is cross-fading.
    #[allow(dead_code)] // the tests read it
    pub fn fading(&self) -> bool {
        self.fading
    }

    /// Asks for `firmware`. A voice without a Palette stays stock. The switch is an equal-power cross-fade over `FADE_FRAMES`
    /// frames: the outgoing firmware keeps rendering the engine it was on, the incoming one starts on the engine now chosen.
    /// A request made while a fade is running waits for it (the caller asks every block), so the sound never jumps.
    pub fn set_firmware(&mut self, firmware: usize) {
        let firmware = if self.palette.is_null() { FIRMWARE_STOCK } else { firmware.min(FIRMWARE_PALETTE) };
        if firmware == self.firmware || self.fading {
            return;
        }
        self.from_firmware = self.firmware;
        self.from_engine = self.last_engine;
        self.firmware = firmware;
        self.fade_pos = 0;
        self.fading = true;
    }

    /// One chunk from firmware `fw` on `engine`.
    fn render_chunk(&self, fw: usize, engine: i32, params: &PlaitsParams, chunk: &mut [f32; REFILL_SIZE]) {
        let trigger = if params.trigger { 8.0 } else { 0.0 };
        let (level, patched) = match self.held_level {
            Some(level) => (level, true),
            None => (1.0, false),
        };
        unsafe {
            if fw == FIRMWARE_PALETTE && !self.palette.is_null() {
                pplaits_voice_render(
                    self.palette,
                    engine,
                    params.note,
                    params.harmonics,
                    params.timbre,
                    params.morph,
                    params.decay,
                    params.lpg_colour,
                    trigger,
                    level,
                    patched as c_int,
                    chunk.as_mut_ptr(),
                    chunk.len() as c_int,
                );
            } else if patched {
                plaits_voice_render_held(
                    self.handle,
                    engine,
                    params.note,
                    params.harmonics,
                    params.timbre,
                    params.morph,
                    params.decay,
                    params.lpg_colour,
                    trigger,
                    level,
                    chunk.as_mut_ptr(),
                    chunk.len() as c_int,
                );
            } else {
                plaits_voice_render(
                    self.handle,
                    engine,
                    params.note,
                    params.harmonics,
                    params.timbre,
                    params.morph,
                    params.decay,
                    params.lpg_colour,
                    trigger,
                    1.0,
                    chunk.as_mut_ptr(),
                    chunk.len() as c_int,
                );
            }
        }
    }

    fn refill(&mut self, params: &PlaitsParams) {
        // Fixed-size, so this is a stack array, not a heap allocation --
        // `refill` runs per voice, roughly every REFILL_SIZE output
        // samples consumed, so up to 16x per block in Poly mode. A fresh
        // `Vec` here on every one of those calls was a real source of
        // audio-thread jitter.
        let mut chunk = [0.0f32; REFILL_SIZE];
        self.render_chunk(self.firmware, params.engine, params, &mut chunk);
        if self.fading {
            // Equal power: the incoming gain rises as sin, the outgoing falls as cos, so the sum of squares is 1 throughout.
            let mut old = [0.0f32; REFILL_SIZE];
            self.render_chunk(self.from_firmware, self.from_engine, params, &mut old);
            for (i, (new, old)) in chunk.iter_mut().zip(old.iter()).enumerate() {
                let (incoming, outgoing) = fade_gains(self.fade_pos + i);
                *new = *new * incoming + *old * outgoing;
            }
            self.fade_pos += REFILL_SIZE;
            if self.fade_pos >= FADE_FRAMES {
                self.fading = false;
            }
        }
        self.last_engine = params.engine;
        self.src.extend_from_slice(&chunk);
    }

    /// Renders `out.len()` mono samples at `device_rate`, resampled from
    /// Plaits' internal 48kHz.
    pub fn render(&mut self, out: &mut [f32], device_rate: f32, params: &PlaitsParams) {
        let ratio = PLAITS_SAMPLE_RATE / device_rate;

        for sample in out.iter_mut() {
            while self.src.len() < 2 || (self.phase as usize + 1) >= self.src.len() {
                self.refill(params);
            }
            let i = self.phase as usize;
            let frac = self.phase - i as f32;
            *sample = self.src[i] + (self.src[i + 1] - self.src[i]) * frac;

            self.phase += ratio;
            // Trim consumed history so `src` doesn't grow forever.
            if self.phase >= (REFILL_SIZE as f32) {
                let drop = (self.phase as usize).saturating_sub(1).min(self.src.len().saturating_sub(2));
                self.src.drain(0..drop);
                self.phase -= drop as f32;
            }
        }
    }
}

impl Drop for PlaitsVoice {
    fn drop(&mut self) {
        unsafe { plaits_voice_destroy(self.handle) };
        if !self.palette.is_null() {
            unsafe { pplaits_voice_destroy(self.palette) };
        }
    }
}
