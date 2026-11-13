//! MURMUR: one partial per jack.
//!
//! An additive voice of up to 320 sine partials that behave like a flock:
//! each one wanders slightly in pitch and level. With more than two outputs
//! every partial is sent to its own channel (`k % channels`), so on a full
//! expander chain the spectrum is physically spread over 320 jacks. On two
//! channels it folds down to an equal-power stereo spread.
//!
//! - Joystick X: stretch. Centre is harmonic, left compresses, right stretches
//!   the series into bell-like inharmonic spectra.
//! - Joystick Y: where the cloud sits in the spectrum (low to high partials).
//! - Pads: 16 spectral bands. With any pad down, only pressed bands sound.
//! - L1: narrow the cloud. R1: freeze the wandering.
//!
//! In this app (simulator wiring):
//! - Called Murmur here because a Swarm app already exists.
//! - The drone sounds while any pad is held; which pads are held chooses
//!   the spectral bands, so a pad shape is a chord of the spectrum.
//! - Knob 1: root note (press: back to A1). Knob 2: number of partials.
//! - The simulator's output is stereo, so the one-jack-per-partial routing
//!   is not audible here; it engages when `channels` is above 2.
//!
//! Not wired yet, on purpose, until it is agreed with Max: note-bus input
//! (`notes_in`), a mixer channel / audio-bus output, and modulation inputs.
//! The manifest declares none of them, so nothing claims what it can't do.

use super::szyk_kit::{fill, shade, small, title, RoveSynth, Surface};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::util::AtomicF32;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::Arc;

const DEFAULT_ROOT: f32 = 33.0; // A1: 96 partials of 55 Hz reach 5 kHz, so the whole cloud is audible
const MIN_ROOT: f32 = 21.0;
const MAX_ROOT: f32 = 60.0;
const DEFAULT_PARTIALS: f32 = 96.0;
const PARTIAL_STEP: f32 = 16.0; // one expander's worth of jacks

const BG: Rgb565 = Rgb565::new(2, 3, 7);
const TITLE: Rgb565 = Rgb565::new(27, 40, 31);
const DIM: Rgb565 = Rgb565::new(11, 20, 18);
const BAR_LOW: Rgb565 = Rgb565::new(4, 8, 14);
const BAR_HIGH: Rgb565 = Rgb565::new(28, 50, 31);

pub struct MurmurApp {
    surface: Arc<Surface>,
    root: Arc<AtomicF32>,
    partials: Arc<AtomicF32>,
    /// Published by the audio thread for the screens: 0..16 the loudest partial of each band, 16..336 every
    /// partial's level, 336 how many partials there are, 337 whether the drone is held, 338 the output peak.
    bands: Arc<Vec<AtomicF32>>,
}

impl MurmurApp {
    pub fn new() -> Self {
        Self {
            surface: Surface::new(),
            root: Arc::new(AtomicF32::new(DEFAULT_ROOT)),
            partials: Arc::new(AtomicF32::new(DEFAULT_PARTIALS)),
            bands: super::szyk_kit::scope(339),
        }
    }
}

impl App for MurmurApp {
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let c = self.surface.controls();
        vec![
            ("Root".into(), format!("{:.0}", self.root.get()), false),
            ("Partials".into(), format!("{:.0}", self.partials.get()), false),
            ("Stretch".into(), format!("{:.2}", 1.0 + 0.3 * c.joy_x), false),
            ("Cloud".into(), format!("{:.0}%", (c.joy_y * 0.5 + 0.5) * 100.0), false),
        ]
    }

    fn play_surface(&self) -> bool {
        true
    }

    fn slint_extra(&mut self) -> SlintExtra {
        let c = self.surface.controls();
        let n = (self.bands[336].get() as usize).clamp(1, engine::MAX_PARTIALS);
        let levels: Vec<f32> = (0..n).map(|k| self.bands[16 + k].get()).collect();
        SlintExtra::Szyk(super::szyk_kit::murmur_extra(&levels, c.pads, self.root.get() as u8, 1.0 + 0.3 * c.joy_x, c.joy_y * 0.5 + 0.5, self.bands[337].get() > 0.5, self.bands[338].get()))
    }

    fn tick(&mut self, input: &Input) {
        self.surface.read(input);
        if input.knob1 != 0 {
            self.root.set((self.root.get() + input.knob1 as f32).clamp(MIN_ROOT, MAX_ROOT));
        }
        if input.knob1_press {
            self.root.set(DEFAULT_ROOT);
        }
        if input.knob2 != 0 {
            let n = self.partials.get() + input.knob2 as f32 * PARTIAL_STEP;
            self.partials.set(n.clamp(PARTIAL_STEP, engine::MAX_PARTIALS as f32));
        }
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(MurmurProcessor {
            surface: Arc::clone(&self.surface),
            root: Arc::clone(&self.root),
            partials: Arc::clone(&self.partials),
            bands: Arc::clone(&self.bands),
            engine: engine::Murmur::new(48_000.0, DEFAULT_PARTIALS as usize),
            rate: 0.0,
            sounding: None,
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, "Murmur", TITLE);
        small(fb, &format!("Root {:.0} (knob 1)   {:.0} partials (knob 2)", self.root.get(), self.partials.get()), 20, 56, DIM);
        // Sixteen bands, low partials on the left: the same split the pads select.
        let pads = self.surface.controls().pads;
        for b in 0..16 {
            let level = self.bands[b].get().clamp(0.0, 1.0).sqrt(); // sqrt: quiet high bands stay visible
            let h = (level * 200.0) as u32;
            let x = 40 + b as i32 * 35;
            fill(fb, x, 80, 28, 200, BAR_LOW);
            fill(fb, x, 280 - h as i32, 28, h, shade(BAR_LOW, BAR_HIGH, 0.3 + 0.7 * level));
            if pads[b] > 0.02 {
                fill(fb, x, 286, 28, 4, TITLE);
            }
        }
        small(fb, "Hold pads: sound those bands.  Stick X: stretch  Y: cloud position", 20, 328, DIM);
        small(fb, "L1: narrow cloud   R1: freeze drift", 20, 344, DIM);
    }
}

struct MurmurProcessor {
    surface: Arc<Surface>,
    root: Arc<AtomicF32>,
    partials: Arc<AtomicF32>,
    bands: Arc<Vec<AtomicF32>>,
    engine: engine::Murmur,
    rate: f32,
    sounding: Option<u8>,
}

impl AudioProcessor for MurmurProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine = engine::Murmur::new(sample_rate, self.partials.get() as usize);
            self.rate = sample_rate;
            self.sounding = None;
        }
        let c = self.surface.controls();
        let root = self.root.get() as u8;
        let any = c.pads.iter().any(|p| *p > 0.02);
        match (any, self.sounding) {
            (true, held) if held != Some(root) => {
                self.engine.note_on(root, 1.0); // also how a root change reaches a held drone
                self.sounding = Some(root);
            }
            (false, Some(note)) => {
                self.engine.note_off(note);
                self.sounding = None;
            }
            _ => {}
        }
        self.engine.set_partials(self.partials.get() as usize);
        self.engine.set_controls(&c);
        self.engine.render(buffer, channels);

        let levels = self.engine.levels();
        let mut peak = [0.0f32; 16];
        for (k, a) in levels.iter().enumerate() {
            let b = (k * 16 / levels.len()).min(15);
            peak[b] = peak[b].max(*a);
        }
        for b in 0..16 {
            self.bands[b].set(peak[b]);
        }
        for (k, a) in levels.iter().enumerate() {
            self.bands[16 + k].set(*a);
        }
        self.bands[336].set(levels.len() as f32);
        self.bands[337].set(if self.sounding.is_some() { 1.0 } else { 0.0 });
        super::szyk_kit::publish_level(&self.bands[338], buffer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_pads_sound_their_bands_and_releasing_them_goes_quiet() {
        let mut app = MurmurApp::new();
        let mut p = app.audio_processor().unwrap();
        let mut buffer = vec![0.0f32; 512];
        app.tick(&Input { grid: std::array::from_fn(|i| i == 0 || i == 3), ..Default::default() });
        for _ in 0..200 {
            p.process(&mut buffer, 2, 48_000.0);
        }
        assert!(buffer.iter().any(|s| s.abs() > 0.005), "held pads must be audible");
        assert!(buffer.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        // Only the pressed bands may carry level: band 0 and 3 up, band 9 silent.
        assert!(app.bands[0].get() > 0.01 && app.bands[3].get() > 0.001, "pressed bands sound");
        assert!(app.bands[9].get() < 1e-3, "an unpressed band stays silent while pads are held");

        app.tick(&Input::default());
        for _ in 0..1200 {
            p.process(&mut buffer, 2, 48_000.0);
        }
        assert!(buffer.iter().all(|s| s.abs() < 0.001), "releasing every pad must decay to silence");
    }

    #[test]
    fn the_panel_draws_one_spoke_per_partial_and_an_arc_per_held_band() {
        let mut app = MurmurApp::new();
        let mut p = app.audio_processor().unwrap();
        let mut buffer = vec![0.0f32; 512];
        app.tick(&Input { grid: std::array::from_fn(|i| i == 0 || i == 3), ..Default::default() });
        for _ in 0..200 {
            p.process(&mut buffer, 2, 48_000.0);
        }
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("Murmur must hand its panel over") };
        assert_eq!((x.kind, x.dials.len(), x.paths.len()), (1, 4, 4));
        assert_eq!(x.paths[0].matches('M').count(), 96, "a guide spoke for each of the 96 partials");
        assert_eq!(x.paths[2].matches('A').count(), 2, "an arc for each held band");
        assert!(x.paths[1].matches('M').count() < 30, "only the held bands' partials are lit");
    }

    #[test]
    fn above_two_channels_every_partial_gets_its_own_output() {
        // The claim in the name of the routing: partial k appears on channel k % channels, alone.
        let mut e = engine::Murmur::new(48_000.0, 32);
        e.note_on(36, 1.0);
        e.set_controls(&super::super::szyk_kit::Controls::default());
        let mut out = vec![0.0f32; 32 * 9600];
        e.render(&mut out, 32);
        let tail = &out[32 * 4800..];
        let live = (0..32).filter(|ch| tail.chunks(32).any(|f| f[*ch].abs() > 1e-4)).count();
        assert!(live >= 24, "most of 32 partials should be audible on their own channel, got {live}");
        // One partial per channel means each channel is a single sine: its zero-crossing rate
        // must rise with the channel number.
        let zc = |ch: usize| tail.chunks(32).map(|f| f[ch]).collect::<Vec<_>>().windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        assert!(zc(1) > zc(0) && zc(7) > zc(3), "higher channels must carry higher partials");
    }
}

/// The engine itself. Kept free of anything simulator-specific (it only
/// uses `szyk_kit`'s math and the `RoveSynth` interface) so the same code
/// builds `no_std` for the STM32N6.
mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, RoveSynth};

    pub const MAX_PARTIALS: usize = 320;
    const CTRL_DIV: u32 = 64;

    pub struct Murmur {
        sr: f32,
        n: usize,
        phase: [f32; MAX_PARTIALS],
        inc: [f32; MAX_PARTIALS],
        amp: [f32; MAX_PARTIALS],
        target: [f32; MAX_PARTIALS],
        drift: [f32; MAX_PARTIALS],
        f0: f32,
        note: u8,
        gate: bool,
        env: f32,
        stretch: f32,
        center: f32,
        width: f32,
        freeze: bool,
        pads: [f32; 16],
        rng: Rng,
        tick: u32,
    }

    impl Murmur {
        pub fn new(sample_rate: f32, partials: usize) -> Self {
            let mut s = Self {
                sr: sample_rate,
                n: partials.clamp(1, MAX_PARTIALS),
                phase: [0.0; MAX_PARTIALS],
                inc: [0.0; MAX_PARTIALS],
                amp: [0.0; MAX_PARTIALS],
                target: [0.0; MAX_PARTIALS],
                drift: [0.0; MAX_PARTIALS],
                f0: 110.0,
                note: 0,
                gate: false,
                env: 0.0,
                stretch: 1.0,
                center: 0.2,
                width: 0.35,
                freeze: false,
                pads: [0.0; 16],
                rng: Rng(0x5eed_1234),
                tick: 0,
            };
            for k in 0..MAX_PARTIALS {
                s.phase[k] = s.rng.bipolar() * 0.5 + 0.5;
            }
            s
        }

        pub fn set_partials(&mut self, partials: usize) {
            self.n = partials.clamp(1, MAX_PARTIALS);
        }

        /// Current level of each partial (for LEDs or the display).
        pub fn levels(&self) -> &[f32] {
            &self.amp[..self.n]
        }

        fn control(&mut self) {
            let any_pad = self.pads.iter().any(|p| *p > 0.02);
            let nyq = 0.45 * self.sr;
            for k in 0..self.n {
                if !self.freeze {
                    self.drift[k] = clamp(self.drift[k] * 0.995 + self.rng.bipolar() * 0.02, -1.0, 1.0);
                }
                let h = (k + 1) as f32;
                let f = self.f0 * libm::powf(h, self.stretch) * (1.0 + 0.006 * self.drift[k]);
                let x = k as f32 / self.n as f32;
                let d = (x - self.center) / self.width;
                let cloud = libm::expf(-d * d);
                let band = (x * 16.0) as usize % 16;
                let gate = if any_pad { self.pads[band] } else { 1.0 };
                let shimmer = 0.75 + 0.25 * self.drift[(k * 7 + 3) % self.n];
                if f < nyq {
                    self.inc[k] = f / self.sr;
                    self.target[k] = cloud * gate * shimmer / libm::sqrtf(h);
                } else {
                    self.target[k] = 0.0;
                }
            }
        }
    }

    impl RoveSynth for Murmur {
        fn note_on(&mut self, note: u8, _vel: f32) {
            self.note = note;
            self.f0 = mtof(note as f32);
            self.gate = true;
        }

        fn note_off(&mut self, note: u8) {
            if note == self.note {
                self.gate = false;
            }
        }

        fn set_controls(&mut self, c: &Controls) {
            self.pads = c.pads;
            self.stretch = 1.0 + 0.3 * c.joy_x;
            self.center = c.joy_y * 0.5 + 0.5;
            self.width = if c.l1 { 0.08 } else { 0.35 };
            self.freeze = c.r1;
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let attack = 1.0 - libm::expf(-1.0 / (0.05 * self.sr));
            let release = 1.0 - libm::expf(-1.0 / (0.8 * self.sr));
            let per_ch = if channels <= 2 { self.n } else { (self.n / channels).max(1) };
            let master = 3.0 / libm::sqrtf(per_ch as f32);
            for frame in out.chunks_mut(channels) {
                if self.tick == 0 {
                    self.control();
                }
                self.tick = (self.tick + 1) % CTRL_DIV;
                let target = if self.gate { 1.0 } else { 0.0 };
                self.env += (target - self.env) * if self.gate { attack } else { release };

                for s in frame.iter_mut() {
                    *s = 0.0;
                }
                for k in 0..self.n {
                    self.amp[k] += (self.target[k] - self.amp[k]) * 0.002;
                    self.phase[k] += self.inc[k];
                    if self.phase[k] >= 1.0 {
                        self.phase[k] -= 1.0;
                    }
                    if self.amp[k] < 1.0e-4 {
                        continue;
                    }
                    let v = sin01(self.phase[k]) * self.amp[k];
                    match channels {
                        1 => frame[0] += v,
                        2 => {
                            // Interleave partials left/right-ish across the field, equal power.
                            let pan = ((k * 37) % 100) as f32 / 99.0;
                            frame[0] += v * libm::sqrtf(1.0 - pan);
                            frame[1] += v * libm::sqrtf(pan);
                        }
                        _ => frame[k % channels] += v,
                    }
                }
                for s in frame.iter_mut() {
                    *s = sat(*s * master * self.env);
                }
            }
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let _ = ctx; // nothing shared is taken yet (no note bus, mixer or modulation; see the module notes)
    Box::new(MurmurApp::new())
}
