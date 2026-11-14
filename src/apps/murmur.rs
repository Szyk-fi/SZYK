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
//! As a ROVE app:
//! - Called Murmur because a Swarm app already exists.
//! - The drone sounds while a pad is held (which pads chooses the spectral bands) or while a routed note is
//!   (every band, on the lowest note held, in place of Root).
//! - Settings: Root, Partials, Stretch, Cloud. Knob 1: Root. Knob 2: Partials. Stick X pushes Stretch, Y Cloud.
//! - L1: narrow the cloud. Stick click: freeze / release the drift.
//! - The simulator's output is stereo, so the one-jack-per-partial routing is not audible here; it engages
//!   when `channels` is above 2.
//! - R1 opens the menu (every setting as a row); the panel's dials are the same settings.
//! - It takes routed notes (`notes_in`), has a mixer channel, publishes its sound on the audio bus before
//!   the fader, and two of its settings have modulation inputs. All of that is `szyk_kit`'s `Host` / `Audio`.

use super::szyk_kit::{draw_menu, fill, shade, show_percent, small, szyk_host_methods, title, Audio, Host, ParamDef, RoveSynth};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::Arc;

const NAME: &str = "Murmur";

const P_ROOT: usize = 0;
const P_PARTIALS: usize = 1;
const P_STRETCH: usize = 2;
const P_CLOUD: usize = 3;
static DEFS: [ParamDef; 4] = [
    // A1 by default: 96 partials of 55 Hz reach 5 kHz, so the whole cloud is audible.
    ParamDef { label: "Root", lo: 21.0, hi: 60.0, default: 33.0, step: 1.0, show: super::szyk_kit::show_root },
    // One step is one expander's worth of jacks.
    ParamDef { label: "Partials", lo: 16.0, hi: 320.0, default: 96.0, step: 16.0, show: |v| format!("{v:.0}") },
    // The exponent of the series: partial k sits at root x k^stretch. 1.00 is the harmonic series.
    ParamDef { label: "Stretch", lo: 0.7, hi: 1.3, default: 1.0, step: 0.01, show: |v| format!("{v:.2}") },
    ParamDef { label: "Cloud", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
];

// What the audio thread publishes in `host.scope`: 0..16 the loudest partial of each band, then:
const S_LEVELS: usize = 16; // ..336: every partial's level
const S_COUNT: usize = 336; // how many partials there are
const S_SOUNDING: usize = 337; // the drone is held
const S_LEVEL: usize = 338; // the output peak
const S_ROOT: usize = 339; // the note the drone is on (a routed note overrides Root)
const S_FROZEN: usize = 340; // the drift is frozen

const BG: Rgb565 = Rgb565::new(2, 3, 7);
const TITLE: Rgb565 = Rgb565::new(27, 40, 31);
const DIM: Rgb565 = Rgb565::new(11, 20, 18);
const BAR_LOW: Rgb565 = Rgb565::new(4, 8, 14);
const BAR_HIGH: Rgb565 = Rgb565::new(28, 50, 31);

pub struct MurmurApp {
    host: Host,
}

impl MurmurApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        Self { host: Host::new(NAME, &DEFS, &[P_STRETCH, P_CLOUD], 341, &modbus, &mixer, &bus) }
    }
}

impl App for MurmurApp {
    szyk_host_methods!();

    fn tick(&mut self, input: &Input) {
        self.host.tick(input, [P_ROOT, P_PARTIALS]);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.host.menu {
            return SlintExtra::None;
        }
        let scope = &self.host.scope;
        let n = (scope[S_COUNT].get() as usize).clamp(1, engine::MAX_PARTIALS);
        let levels: Vec<f32> = (0..n).map(|k| scope[S_LEVELS + k].get()).collect();
        SlintExtra::Szyk(self.host.dress(super::szyk_kit::murmur_extra(&levels, self.host.surface.controls().pads, &self.host.params, scope[S_ROOT].get() as u8, scope[S_FROZEN].get() > 0.5, scope[S_SOUNDING].get() > 0.5, scope[S_LEVEL].get())))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(MurmurProcessor { audio: self.host.audio(), engine: engine::Murmur::new(48_000.0, DEFS[P_PARTIALS].default as usize), rate: 0.0, sounding: None, frozen: false }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        small(fb, &format!("Root {} (knob 1)   {} partials (knob 2)", self.host.params.text(P_ROOT), self.host.params.text(P_PARTIALS)), 20, 56, DIM);
        // Sixteen bands, low partials on the left: the same split the pads select.
        let pads = self.host.surface.controls().pads;
        for b in 0..16 {
            let level = self.host.scope[b].get().clamp(0.0, 1.0).sqrt(); // sqrt: quiet high bands stay visible
            let h = (level * 200.0) as u32;
            let x = 40 + b as i32 * 35;
            fill(fb, x, 80, 28, 200, BAR_LOW);
            fill(fb, x, 280 - h as i32, 28, h, shade(BAR_LOW, BAR_HIGH, 0.3 + 0.7 * level));
            if pads[b] > 0.02 {
                fill(fb, x, 286, 28, 4, TITLE);
            }
        }
        small(fb, "Hold pads: sound those bands.  Stick X: stretch  Y: cloud position", 20, 328, DIM);
        small(fb, "L1: narrow cloud   Stick click: freeze drift   R1: menu", 20, 344, DIM);
    }
}

struct MurmurProcessor {
    audio: Audio,
    engine: engine::Murmur,
    rate: f32,
    sounding: Option<u8>,
    frozen: bool,
}

impl AudioProcessor for MurmurProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let partials = self.audio.params.get(P_PARTIALS) as usize;
        if self.rate != sample_rate {
            self.engine = engine::Murmur::new(sample_rate, partials);
            self.rate = sample_rate;
            self.sounding = None;
        }
        let mut c = self.audio.controls((P_STRETCH, Some(0)), (P_CLOUD, Some(1)));
        // A stick click toggles the freeze (the engine wants it held).
        if c.r1 {
            self.frozen = !self.frozen;
        }
        c.r1 = self.frozen;
        // The drone sounds while a pad is held (those bands) or a routed note is (every band, on that note).
        let set_root = crate::song_key::pad_root(self.audio.params.get(P_ROOT) as u8);
        self.audio.key_edges(set_root, |_, _| {});
        let key = self.audio.lowest_held();
        let root = key.unwrap_or(set_root);
        let any = key.is_some() || c.pads.iter().any(|p| *p > 0.02);
        match (any, self.sounding) {
            (true, held) if held != Some(root) => {
                self.engine.note_on(root, 1.0); // also how a change of root reaches a held drone
                self.sounding = Some(root);
            }
            (false, Some(note)) => {
                self.engine.note_off(note);
                self.sounding = None;
            }
            _ => {}
        }
        self.engine.set_partials(partials);
        self.engine.set_transpose(self.audio.transpose());
        self.engine.set_controls(&c);
        self.engine.render(buffer, channels);

        let scope = &self.audio.scope;
        let levels = self.engine.levels();
        let mut peak = [0.0f32; 16];
        for (k, a) in levels.iter().enumerate() {
            let b = (k * 16 / levels.len()).min(15);
            peak[b] = peak[b].max(*a);
            scope[S_LEVELS + k].set(*a);
        }
        for b in 0..16 {
            scope[b].set(peak[b]);
        }
        scope[S_COUNT].set(levels.len() as f32);
        scope[S_SOUNDING].set(if self.sounding.is_some() { 1.0 } else { 0.0 });
        scope[S_ROOT].set(root as f32);
        scope[S_FROZEN].set(if self.frozen { 1.0 } else { 0.0 });
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_app() -> MurmurApp {
        MurmurApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()))
    }

    fn keys(notes: &[u8]) -> crate::app::MidiKeys {
        let mut k = crate::app::MidiKeys::default();
        for n in notes {
            k.0[*n as usize] = 100;
        }
        k
    }

    #[test]
    fn held_pads_sound_their_bands_and_releasing_them_goes_quiet() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        let mut buffer = vec![0.0f32; 512];
        app.tick(&Input { grid: std::array::from_fn(|i| i == 0 || i == 3), ..Default::default() });
        for _ in 0..200 {
            p.process(&mut buffer, 2, 48_000.0);
        }
        assert!(buffer.iter().any(|s| s.abs() > 0.005), "held pads must be audible");
        assert!(buffer.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        // Only the pressed bands may carry level: band 0 and 3 up, band 9 silent.
        assert!(app.host.scope[0].get() > 0.01 && app.host.scope[3].get() > 0.001, "pressed bands sound");
        assert!(app.host.scope[9].get() < 1e-3, "an unpressed band stays silent while pads are held");

        app.tick(&Input::default());
        for _ in 0..1200 {
            p.process(&mut buffer, 2, 48_000.0);
        }
        assert!(buffer.iter().all(|s| s.abs() < 0.001), "releasing every pad must decay to silence");
    }

    #[test]
    fn a_routed_note_sounds_every_band_on_that_note() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        let mut buffer = vec![0.0f32; 512];
        app.tick(&Input { midi_keys: keys(&[40, 52]), ..Default::default() });
        for _ in 0..200 {
            p.process(&mut buffer, 2, 48_000.0);
        }
        assert!(buffer.iter().any(|s| s.abs() > 0.005), "a routed note holds the drone");
        assert!(app.host.scope[9].get() > 1e-3, "with no pad held every band is open");
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!() };
        assert_eq!(x.labels[0], "E2", "the drone is on the lowest routed note (40), not on Root");
        assert_eq!(x.dials[0].value, "A1", "and the Root setting is untouched");
    }

    #[test]
    fn a_stick_click_freezes_the_drift_and_another_lets_it_go() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        let mut buffer = vec![0.0f32; 512];
        let hold = |click: bool| Input { grid: std::array::from_fn(|i| i == 2), stick_click: click, ..Default::default() };
        app.tick(&hold(true));
        p.process(&mut buffer, 2, 48_000.0);
        app.tick(&hold(false));
        for _ in 0..4 {
            p.process(&mut buffer, 2, 48_000.0);
        }
        assert!(app.host.scope[S_FROZEN].get() > 0.5, "one click, however many blocks see it, freezes once");
        app.tick(&hold(true));
        p.process(&mut buffer, 2, 48_000.0);
        assert!(app.host.scope[S_FROZEN].get() < 0.5, "the next click lets the drift go");
    }

    #[test]
    fn the_panel_draws_one_spoke_per_partial_and_an_arc_per_held_band() {
        let mut app = new_app();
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
        assert_eq!(x.dials.iter().map(|d| d.setting.as_str()).collect::<Vec<_>>(), ["Root", "Partials", "Stretch", "Cloud"]);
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
        /// Frequency ratio applied to the root (V/Oct).
        bend: f32,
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
                bend: 1.0,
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

        /// Shifts the root by `semitones` (a pitch CV).
        pub fn set_transpose(&mut self, semitones: f32) {
            self.bend = pow2(semitones / 12.0);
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
                let f = self.f0 * self.bend * libm::powf(h, self.stretch) * (1.0 + 0.006 * self.drift[k]);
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
    Box::new(MurmurApp::new(ctx.get(), ctx.get(), ctx.get()))
}
