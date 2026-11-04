//! Thin safe wrapper around the real Mutable Instruments Clouds
//! granular processor (vendor/eurorack, compiled by build.rs via the
//! bridge in vendor/bridge/clouds_bridge.cc).
//!
//! Clouds processes internally at a fixed 32kHz stereo
//! (`clouds::kMaxBlockSize`-chunked) -- see vendor/eurorack/clouds/
//! dsp/frame.h. Unlike Plaits (a pure generator, needing a persistent
//! streaming resampler across blocks), Clouds is block-in/block-out:
//! each `render` call resamples that block's mono input down to
//! 32kHz, runs it through the real engine, and resamples the stereo
//! result back up to the device rate, folding L/R to mono to match
//! every other app in this sim. Resampling restarts at each block's
//! own t=0 rather than carrying a phase across calls -- correct here
//! (unlike Plaits) because a block's input/output genuinely start
//! fresh at that block's time offset; there's no free-running
//! generator phase to keep continuous.

use std::ffi::c_void;
use std::os::raw::c_int;

const CLOUDS_SAMPLE_RATE: f32 = 32000.0;

unsafe extern "C" {
    fn clouds_processor_create() -> *mut c_void;
    fn clouds_processor_destroy(handle: *mut c_void);
    fn clouds_processor_grains(handle: *mut c_void, out: *mut f32, max_grains: c_int) -> c_int;
    fn cloudsp_processor_create() -> *mut c_void;
    fn cloudsp_processor_destroy(handle: *mut c_void);
    fn cloudsp_processor_grains(handle: *mut c_void, out: *mut f32, max_grains: c_int) -> c_int;
    #[allow(clippy::too_many_arguments)]
    fn cloudsp_processor_render(
        handle: *mut c_void,
        playback_mode: c_int,
        position: f32,
        size: f32,
        pitch: f32,
        density: f32,
        texture: f32,
        dry_wet: f32,
        stereo_spread: f32,
        feedback: f32,
        reverb: f32,
        freeze: c_int,
        trigger: c_int,
        reverse: c_int,
        in_interleaved: *const f32,
        out_interleaved: *mut f32,
        num_frames: c_int,
    );
    #[allow(clippy::too_many_arguments)]
    fn clouds_processor_render(
        handle: *mut c_void,
        playback_mode: c_int,
        position: f32,
        size: f32,
        pitch: f32,
        density: f32,
        texture: f32,
        dry_wet: f32,
        stereo_spread: f32,
        feedback: f32,
        reverb: f32,
        freeze: c_int,
        trigger: c_int,
        in_interleaved: *const f32,
        out_interleaved: *mut f32,
        num_frames: c_int,
    );
}

/// Mirrors clouds::Parameters, reduced to what this app drives (the
/// same knobs exposed on the real module's panel).
pub struct CloudsParams {
    /// Which firmware runs: 0 = stock Clouds, 1 = Clouds Parasite (Matthias Puech, MIT).
    pub firmware: usize,
    /// Parasite only: play the grains backwards (the firmware's own Reverse toggle).
    pub reverse: bool,
    pub playback_mode: i32, // 0=Granular, 1=Stretch, 2=Looping Delay, 3=Spectral (Parasite: 4=Oliverb, 5=Resonestor)
    pub position: f32,      // 0..1
    pub size: f32,          // 0..1
    pub pitch: f32,         // semitones, -48..48 (real hardware's own range)
    pub density: f32,       // 0..1
    pub texture: f32,       // 0..1
    pub dry_wet: f32,       // 0..1
    pub stereo_spread: f32, // 0..1
    pub feedback: f32,      // 0..1
    pub reverb: f32,        // 0..1
    pub freeze: bool,
    pub trigger: bool,
}

/// Firmwares this module can run (index = `CloudsParams::firmware`).
pub const FIRMWARES: [&str; 2] = ["Stock", "Parasite"];
/// Switching firmware crossfades the old engine into the new over this many device-rate frames.
const FADE_FRAMES: usize = 1536;

/// Both engines are built up front (`new`, off the audio thread). Only the selected one runs, except for the
/// length of a crossfade after a switch, when the outgoing one runs too and the two are blended: no
/// allocation, no state built on the audio thread.
pub struct Granulator {
    stock: *mut c_void,
    parasite: *mut c_void,
    active: usize,
    fade_from: Option<usize>,
    fade_pos: usize,
    in_interleaved: Vec<f32>,
    out_interleaved: Vec<f32>,
    out_old: Vec<f32>,
}

// The handles are heap pointers with no shared mutable state outside
// what we control here; only ever touched from the audio callback
// thread.
unsafe impl Send for Granulator {}

/// The most grains Clouds can play at once.
pub const MAX_GRAINS: usize = 64;

/// One live grain as the engine reports it.
#[derive(Clone, Copy, Default)]
pub struct GrainView {
    /// Where it reads from in the buffer, 0 (oldest) to 1 (newest).
    pub position: f32,
    /// Its length as a fraction of the buffer.
    pub length: f32,
    /// 0 just started, 1 finished.
    pub age: f32,
    /// 0 left, 1 right.
    pub pan: f32,
    pub gain: f32,
}

impl Granulator {
    /// The grains playing now (Granular mode only), copied into `out`
    /// without allocating; returns how many.
    pub fn grains(&self, out: &mut [GrainView; MAX_GRAINS]) -> usize {
        let mut raw = [0.0f32; MAX_GRAINS * 5];
        let n = unsafe { if self.active == 0 { clouds_processor_grains(self.stock, raw.as_mut_ptr(), MAX_GRAINS as c_int) } else { cloudsp_processor_grains(self.parasite, raw.as_mut_ptr(), MAX_GRAINS as c_int) } }.clamp(0, MAX_GRAINS as c_int) as usize;
        for (i, g) in out.iter_mut().take(n).enumerate() {
            *g = GrainView { position: raw[i * 5], length: raw[i * 5 + 1], age: raw[i * 5 + 2], pan: raw[i * 5 + 3], gain: raw[i * 5 + 4] };
        }
        n
    }

    pub fn new() -> Self {
        let stock = unsafe { clouds_processor_create() };
        let parasite = unsafe { cloudsp_processor_create() };
        Self { stock, parasite, active: 0, fade_from: None, fade_pos: 0, in_interleaved: Vec::new(), out_interleaved: Vec::new(), out_old: Vec::new() }
    }

    /// The firmware that is playing now (the target of a fade in progress).
    pub fn active_firmware(&self) -> usize {
        self.active
    }

    fn run(&self, which: usize, params: &CloudsParams, frames: i32, input: &[f32], out: &mut [f32]) {
        unsafe {
            if which == 0 {
                clouds_processor_render(
                    self.stock, params.playback_mode.clamp(0, 3), params.position, params.size, params.pitch, params.density, params.texture,
                    params.dry_wet, params.stereo_spread, params.feedback, params.reverb, params.freeze as c_int, params.trigger as c_int,
                    input.as_ptr(), out.as_mut_ptr(), frames,
                );
            } else {
                cloudsp_processor_render(
                    self.parasite, params.playback_mode.clamp(0, 5), params.position, params.size, params.pitch, params.density, params.texture,
                    params.dry_wet, params.stereo_spread, params.feedback, params.reverb, params.freeze as c_int, params.trigger as c_int,
                    params.reverse as c_int, input.as_ptr(), out.as_mut_ptr(), frames,
                );
            }
        }
    }

    /// `input` and `output` are mono at `device_rate`, same length.
    pub fn render(&mut self, input: &[f32], output: &mut [f32], device_rate: f32, params: &CloudsParams) {
        let frames = input.len();
        let clouds_frames = ((frames as f32) * CLOUDS_SAMPLE_RATE / device_rate).round().max(1.0) as usize;

        // Size the crossfade scratch with the other buffers (the first blocks), so a later switch allocates nothing.
        if self.out_old.capacity() < clouds_frames * 2 {
            self.out_old.reserve_exact(clouds_frames * 2 - self.out_old.len());
        }

        let target = params.firmware.min(FIRMWARES.len() - 1);
        if target != self.active {
            // Hand over: the old engine keeps playing under a fade; a switch during a fade fades from the
            // engine that was last heard.
            self.fade_from = Some(self.active);
            self.fade_pos = 0;
            self.active = target;
        }

        self.in_interleaved.clear();
        self.in_interleaved.resize(clouds_frames * 2, 0.0);
        let in_step = device_rate / CLOUDS_SAMPLE_RATE; // device-rate samples per clouds-rate sample
        for i in 0..clouds_frames {
            let src_pos = i as f32 * in_step;
            let i0 = src_pos as usize;
            let frac = src_pos - i0 as f32;
            let s0 = input.get(i0).copied().unwrap_or(0.0);
            let s1 = input.get(i0 + 1).copied().unwrap_or(s0);
            let s = s0 + (s1 - s0) * frac;
            self.in_interleaved[i * 2] = s;
            self.in_interleaved[i * 2 + 1] = s;
        }

        self.out_interleaved.clear();
        self.out_interleaved.resize(clouds_frames * 2, 0.0);
        let mut ins = std::mem::take(&mut self.in_interleaved);
        let mut out_new = std::mem::take(&mut self.out_interleaved);
        self.run(self.active, params, clouds_frames as c_int, &ins, &mut out_new);
        let fading = self.fade_from;
        let mut out_old = std::mem::take(&mut self.out_old);
        if let Some(old) = fading {
            out_old.clear();
            out_old.resize(clouds_frames * 2, 0.0);
            self.run(old, params, clouds_frames as c_int, &ins, &mut out_old);
        }
        ins.clear();
        self.in_interleaved = ins;

        let out_step = CLOUDS_SAMPLE_RATE / device_rate; // clouds-rate samples per device-rate sample
        let last = clouds_frames.saturating_sub(1);
        let sample = |buf: &[f32], j: usize| {
            let src_pos = j as f32 * out_step;
            let i0 = (src_pos as usize).min(last);
            let i1 = (i0 + 1).min(last);
            let frac = (src_pos - i0 as f32).clamp(0.0, 1.0);
            let l = buf[i0 * 2] + (buf[i1 * 2] - buf[i0 * 2]) * frac;
            let r = buf[i0 * 2 + 1] + (buf[i1 * 2 + 1] - buf[i0 * 2 + 1]) * frac;
            (l + r) * 0.5
        };
        for (j, out) in output.iter_mut().enumerate() {
            let new = sample(&out_new, j);
            *out = if fading.is_some() {
                // Equal-power crossfade, old to new.
                let t = ((self.fade_pos + j) as f32 / FADE_FRAMES as f32).min(1.0);
                let (a, b) = ((t * std::f32::consts::FRAC_PI_2).cos(), (t * std::f32::consts::FRAC_PI_2).sin());
                sample(&out_old, j) * a + new * b
            } else {
                new
            };
        }
        if fading.is_some() {
            self.fade_pos += frames;
            if self.fade_pos >= FADE_FRAMES {
                self.fade_from = None;
            }
        }
        self.out_interleaved = out_new;
        self.out_old = out_old;
    }
}

impl Drop for Granulator {
    fn drop(&mut self) {
        unsafe {
            clouds_processor_destroy(self.stock);
            cloudsp_processor_destroy(self.parasite);
        }
    }
}
