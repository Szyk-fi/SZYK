//! THROAT: a vocal tract you squeeze with the 16 pads.
//!
//! A glottal pulse (plus breath noise) is sent down a tube of short sections, each with its own width. Where the
//! width changes, part of the wave is reflected: a Kelly-Lochbaum waveguide, the classic physical model of the
//! vocal tract. The tube is 17 cm long whatever the sample rate (24 sections at 48 kHz). The 16 pads are 16
//! places along it, glottis first, lips last; pressing a pad narrows the tube there, so vowels are shapes of the
//! hand. A tight squeeze hisses, a full one stops the sound until it is let go.
//!
//! What it is not: a model of anyone's voice, or a speech synthesiser. The source is a plain Rosenberg pulse and
//! the walls are rigid.
//!
//! As a ROVE app:
//! - Pads: squeeze the tube there (pad 1 at the glottis, pad 16 at the lips). Touching any pad also voices it
//!   at Root, so it plays on its own; routed notes voice it at their pitch (one voice, newest note wins).
//! - Settings: Root, Tension (pressed to breathy-loose), Breath, Vibrato. Opens with Tension selected.
//!   The stick pushes Tension (X) and Breath (Y).
//! - L1: hold the shape (the tube stays as it is when the pads are let go). Stick click: let it go.
//! - R1 opens the menu. Notes, mixer channel, audio bus, jacks and modulation come from `szyk_kit`.

use super::szyk_kit::{capture, draw_menu, fill, mono_step, polyline, scene, show_percent, small, strip_wave, szyk_host_methods, title, Audio, Host, ParamDef, RoveSynth};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::Arc;

const NAME: &str = "Throat";

const P_ROOT: usize = 0;
const P_TENSION: usize = 1;
const P_BREATH: usize = 2;
const P_VIBRATO: usize = 3;
static DEFS: [ParamDef; 4] = [
    ParamDef { label: "Root", lo: 24.0, hi: 72.0, default: 45.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Tension", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Breath", lo: 0.0, hi: 100.0, default: 20.0, step: 2.0, show: show_percent },
    ParamDef { label: "Vibrato", lo: 0.0, hi: 100.0, default: 30.0, step: 2.0, show: show_percent },
];

// `host.scope`: 0..16 the tube's width at the 16 pads, then:
const S_WAVE_IN: usize = 16; // ..48: the pressure along the tube, glottis to lips
const S_OUT: usize = 48; // ..112: the sound at the lips
const S_HELD: usize = 112; // 1 while the shape is held
const S_VOICED: usize = 113;
const S_LEVEL: usize = 114;

const BG: Rgb565 = Rgb565::new(3, 2, 3);
const TITLE: Rgb565 = Rgb565::new(31, 40, 22);
const DIM: Rgb565 = Rgb565::new(15, 22, 13);

pub struct ThroatApp {
    host: Host,
    /// The slide (`throat_slide.rs`, the "Rörledning" look); `None`: the Szyk panel and its menu.
    slide: Option<crate::ui_kit::slide_kit::Slide>,
}

impl ThroatApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        Self { host: Host::new(NAME, &DEFS, &[P_TENSION, P_BREATH], 115, &modbus, &mixer, &bus), slide: Some(crate::ui_kit::slide_kit::Slide::new(&super::throat_slide::SPEC)) }
    }

    /// What the slide's pictures read besides the settings: the 16 widths, the pressure along the tube, the pads,
    /// the sound at the lips and the level.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let sc = &self.host.scope;
        let widths: Vec<f32> = (0..16).map(|i| sc[i].get()).collect();
        let wave: Vec<f32> = (0..32).map(|i| sc[S_WAVE_IN + i].get()).collect();
        let pads: Vec<f32> = self.host.surface.controls().pads.to_vec();
        let trace: Vec<f32> = (0..64).map(|i| sc[S_OUT + i].get()).collect();
        let meters = vec![("Level".into(), sc[S_LEVEL].get()), ("Voiced".into(), sc[S_VOICED].get()), ("Held".into(), sc[S_HELD].get())];
        crate::ui_kit::slide_kit::Live { meters, lanes: vec![widths, wave, pads], trace, ..Default::default() }
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn crate::app::play_kit::PlayHost) -> R) -> R {
        f(&mut crate::ui_kit::slide_kit::ParamsHost(&self.host.params))
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }
}

impl App for ThroatApp {
    szyk_host_methods!();

    crate::slide_app_hooks!();

    fn tick(&mut self, input: &Input) {
        if let Some(mut s) = self.slide.take() {
            self.host.tick_slide(input, [P_ROOT, P_TENSION], &mut s);
            self.slide = Some(s);
            return;
        }
        self.host.tick(input, [P_ROOT, P_TENSION]);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        if self.host.menu {
            return SlintExtra::None;
        }
        let pads = self.host.surface.controls().pads;
        let scope = &self.host.scope;
        // The tube from the side: glottis left, lips right, drawn as its two walls.
        let x = |i: f32| 40.0 + i * 440.0 / 15.0;
        let half = |i: usize| scope[i].get() * 62.0;
        let upper = polyline((0..16).map(|i| (x(i as f32), 130.0 - half(i))));
        let lower = polyline((0..16).map(|i| (x(i as f32), 130.0 + half(i))));
        // Where each pad sits, as ticks on the axis, and the axis itself.
        let mut axis = String::from("M 24 130 L 496 130 ");
        for i in 0..16 {
            axis.push_str(&format!("M {:.1} 236 l 0 8 ", x(i as f32)));
        }
        // Glottis and lips.
        axis.push_str("M 30 100 L 30 160 M 26 100 L 34 100 M 26 160 L 34 160 M 490 96 L 502 84 M 490 164 L 502 176 ");
        // The pressure wave travelling in the tube, drawn on its axis.
        let wave: Vec<f32> = (0..32).map(|i| scope[S_WAVE_IN + i].get()).collect();
        let top = wave.iter().fold(0.05f32, |m, v| m.max(v.abs()));
        let pressure = polyline(wave.iter().enumerate().map(|(i, v)| (40.0 + i as f32 * 440.0 / 31.0, 130.0 - v / top * 30.0)));
        let out: Vec<f32> = (0..64).map(|i| scope[S_OUT + i].get()).collect();
        let mut marks = Vec::new();
        for (i, p) in pads.iter().enumerate() {
            if *p > 0.02 {
                marks.extend([x(i as f32), 130.0 - half(i) - 12.0, 4.0 + 4.0 * p, 2.0, x(i as f32), 130.0 + half(i) + 12.0, 4.0 + 4.0 * p, 2.0]);
            }
        }
        let voiced = scope[S_VOICED].get() > 0.5;
        SlintExtra::Szyk(self.host.dress(scene(
            5,
            "THROAT",
            "VOCAL TRACT \u{B7} 16 SECTIONS",
            if scope[S_HELD].get() > 0.5 { "SHAPE HELD" } else if voiced { "VOICED" } else { "SILENT" },
            voiced,
            scope[S_LEVEL].get(),
            vec![self.host.params.dial(P_ROOT, false), self.host.params.dial(P_TENSION, true), self.host.params.dial(P_BREATH, false), self.host.params.dial(P_VIBRATO, false)],
            [axis, format!("{upper}{lower}"), pressure, strip_wave(&out)],
            pads,
            marks,
            "AT THE LIPS",
            "PADS squeeze the tube   STICK tension / breath   L1 hold   CLICK release   R1 menu",
        )))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(ThroatProcessor { audio: self.host.audio(), engine: engine::Throat::new(48_000.0), rate: 0.0, cur: None, prev: [false; 128] }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        small(fb, &format!("Root {}   Tension {}", self.host.params.text(P_ROOT), self.host.params.text(P_TENSION)), 20, 56, DIM);
        for i in 0..16 {
            let h = (self.host.scope[i].get() * 60.0) as i32;
            fill(fb, 60 + i as i32 * 36, 190 - h, 32, (2 * h).max(2) as u32, TITLE);
        }
        small(fb, "Pads: squeeze the tube (pad 1 glottis, pad 16 lips).  Stick: tension / breath", 20, 328, DIM);
        small(fb, "L1: hold the shape   Stick click: release   R1: menu", 20, 344, DIM);
    }
}

struct ThroatProcessor {
    audio: Audio,
    engine: engine::Throat,
    rate: f32,
    cur: Option<u8>,
    prev: [bool; 128],
}

impl AudioProcessor for ThroatProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine = engine::Throat::new(sample_rate); // plain struct, no heap
            self.rate = sample_rate;
        }
        let c = self.audio.controls((P_TENSION, Some(0)), (P_BREATH, Some(1)));
        let root = crate::song_key::pad_root(self.audio.params.get(P_ROOT) as u8);
        self.audio.key_edges(root, |_, _| {});
        let down: [bool; 128] = std::array::from_fn(|n| self.audio.held()[n] != 0);
        mono_step(&mut self.cur, &mut self.prev, &down);
        let touched = c.pads.iter().any(|p| *p > 0.02);
        // A routed note is the pitch while one is held; a touch alone voices it at Root.
        let pitch = self.cur.unwrap_or(root) as f32 + self.audio.transpose();
        self.engine.voice(self.cur.is_some() || touched, pitch, self.audio.params.norm(P_VIBRATO));
        self.engine.set_controls(&c);
        self.engine.render(buffer, channels);
        let scope = &self.audio.scope;
        for (slot, w) in scope.iter().zip(self.engine.widths().iter()) {
            slot.set(*w);
        }
        self.engine.pressure(&scope[S_WAVE_IN..S_WAVE_IN + 32]);
        capture(&scope[S_OUT..S_OUT + 64], buffer, channels, 8);
        scope[S_HELD].set(if self.engine.held() { 1.0 } else { 0.0 });
        scope[S_VOICED].set(if self.cur.is_some() || touched { 1.0 } else { 0.0 });
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

mod engine {
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, RoveSynth};
    use crate::util::AtomicF32;

    const MAX: usize = 48;
    /// The tube at rest, glottis to lips: a narrow throat opening into the mouth (a neutral "uh").
    const REST: [f32; 16] = [0.45, 0.55, 0.7, 0.85, 0.95, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.95, 0.9];

    pub struct Throat {
        sr: f32,
        n: usize,
        /// The 16 widths the pads set (smoothed), and whether they are held where they are.
        width: [f32; 16],
        target: [f32; 16],
        hold: bool,
        /// Per section: right-going and left-going waves, and the reflection at the join to the next section.
        r: [f32; MAX],
        l: [f32; MAX],
        k: [f32; MAX],
        /// The narrowest place (a section index) and how tight it is, 0..1: where the hiss is made.
        tight: (usize, f32),
        phase: f32,
        lfo: f32,
        gate: bool,
        env: f32,
        pitch: f32,
        vibrato: f32,
        tension: f32,
        breath: f32,
        asp: f32,
        last: f32,
        since: usize,
        rng: Rng,
    }

    impl Throat {
        pub fn new(sr: f32) -> Self {
            // One section is the distance sound travels in one sample; 17 cm of them.
            let n = ((0.17 * sr / 343.0 + 0.5) as usize).clamp(8, MAX);
            let mut t = Self { sr, n, width: REST, target: REST, hold: false, r: [0.0; MAX], l: [0.0; MAX], k: [0.0; MAX], tight: (0, 0.0), phase: 0.0, lfo: 0.0, gate: false, env: 0.0, pitch: 45.0, vibrato: 0.3, tension: 0.6, breath: 0.2, asp: 0.0, last: 0.0, since: 0, rng: Rng(0x2545_F491) };
            t.joins();
            t
        }

        pub fn voice(&mut self, gate: bool, pitch: f32, vibrato: f32) {
            self.gate = gate;
            self.pitch = pitch;
            self.vibrato = vibrato;
        }

        pub fn widths(&self) -> &[f32; 16] {
            &self.width
        }

        pub fn held(&self) -> bool {
            self.hold
        }

        /// The pressure along the tube (both waves added), resampled to `out.len()` points.
        pub fn pressure(&self, out: &[AtomicF32]) {
            for (i, slot) in out.iter().enumerate() {
                let s = i * (self.n - 1) / (out.len() - 1).max(1);
                slot.set(self.r[s] + self.l[s]);
            }
        }

        /// The width of section `s`, read off the 16 pad widths.
        fn at(&self, s: usize) -> f32 {
            let p = s as f32 * 15.0 / (self.n - 1) as f32;
            let i = (p as usize).min(14);
            let f = p - i as f32;
            self.width[i] * (1.0 - f) + self.width[i + 1] * f
        }

        /// Move the widths a step towards the pads and work out the reflection at every join.
        fn joins(&mut self) {
            for (w, t) in self.width.iter_mut().zip(self.target.iter()) {
                *w += (*t - *w) * 0.2;
            }
            let mut tight = (0, 1.0f32);
            let mut area = self.at(0) * self.at(0);
            for s in 0..self.n - 1 {
                let w = self.at(s + 1);
                let next = w * w;
                self.k[s] = (area - next) / (area + next);
                if w < tight.1 && s > 1 {
                    tight = (s + 1, w);
                }
                area = next;
            }
            // Loudest when the gap is small but air still gets through; nothing flows through a shut tube.
            let t = clamp((0.33 - tight.1) / 0.3, 0.0, 1.0);
            self.tight = (tight.0, 4.0 * t * (1.0 - t));
        }
    }

    impl RoveSynth for Throat {
        fn note_on(&mut self, _note: u8, _vel: f32) {}
        fn note_off(&mut self, _note: u8) {}

        fn set_controls(&mut self, c: &Controls) {
            self.tension = 0.5 + 0.5 * c.joy_x;
            self.breath = 0.5 + 0.5 * c.joy_y;
            if c.r1 {
                self.hold = false;
            }
            let touched = c.pads.iter().any(|p| *p > 0.02);
            if c.l1 && touched {
                self.hold = true;
            }
            if touched || !self.hold {
                for i in 0..16 {
                    // A full press leaves a hair's width: the tube is shut and the sound stops.
                    let squeezed = REST[i] * (1.0 - 0.99 * c.pads[i]);
                    self.target[i] = if self.hold && c.pads[i] <= 0.02 { self.target[i] } else { squeezed.max(0.012) };
                }
            }
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let channels = channels.max(1);
            // The open part of the cycle: long and soft when loose, short and sharp when pressed.
            let open = 0.85 - 0.5 * self.tension;
            let (rise, fall) = (open * 0.68, open * 0.32);
            let breath = self.breath;
            for frame in out.chunks_mut(channels) {
                if self.since == 0 {
                    self.joins();
                }
                self.since = (self.since + 1) % 64;
                self.env += ((if self.gate { 1.0 } else { 0.0 }) - self.env) * if self.gate { 0.004 } else { 0.0008 };

                self.lfo = wrap01(self.lfo + 5.3 / self.sr);
                let cents = 45.0 * self.vibrato * sin01(self.lfo);
                let f = mtof(self.pitch + cents * 0.01).min(self.sr * 0.2);
                self.phase = wrap01(self.phase + f / self.sr);
                // Rosenberg pulse: the folds open along half a cosine, close along a quarter of one, stay shut.
                let p = self.phase;
                let pulse = if p < rise {
                    0.5 - 0.5 * sin01(p / rise * 0.5 + 0.25)
                } else if p < rise + fall {
                    sin01((p - rise) / fall * 0.25 + 0.25)
                } else {
                    0.0
                };
                let noise = self.rng.bipolar();
                // Breath is noise that comes through while the folds are open.
                self.asp += (noise - self.asp) * 0.35;
                let source = (pulse * (1.0 - 0.6 * breath) + self.asp * breath * (0.25 + 0.75 * pulse)) * self.env;

                // One sample of travel. In at the glottis (which reflects most of what comes back), out at the lips.
                let n = self.n;
                let mut carry = source + self.l[0] * 0.75;
                for s in 0..n - 1 {
                    let w = self.k[s] * (carry + self.l[s + 1]);
                    let right = carry - w;
                    self.l[s] = (self.l[s + 1] + w) * 0.999;
                    carry = self.r[s + 1];
                    self.r[s + 1] = right * 0.999;
                }
                // `carry` is now what reached the lips this sample.
                let lips = carry;
                self.l[n - 1] = lips * -0.85;
                // Air forced through a tight place hisses, just past it.
                if self.tight.1 > 0.0 {
                    let at = (self.tight.0 + 1).min(n - 1);
                    self.r[at] += noise * self.tight.1 * (0.01 + 0.08 * breath) * self.env;
                }
                // Sound leaving an opening loses its lows: a first difference.
                let radiated = lips - 0.9 * self.last;
                self.last = lips;
                let s = sat(radiated * 1.6);
                let s = if s.is_finite() { s } else { 0.0 };
                for o in frame.iter_mut() {
                    *o = s;
                }
            }
            if !self.r.iter().chain(self.l.iter()).all(|v| v.is_finite() && v.abs() < 100.0) {
                self.r = [0.0; MAX];
                self.l = [0.0; MAX];
                self.last = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_app() -> ThroatApp {
        let mut a = ThroatApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
        a.slide = None; // these tests drive the menu and its panel; the slide has its own tests
        a
    }

    fn run(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> Vec<f32> {
        let mut buffer = vec![0.0f32; 2048];
        for _ in 0..blocks {
            p.process(&mut buffer, 1, 48_000.0);
        }
        buffer
    }

    fn peak(b: &[f32]) -> f32 {
        b.iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    fn note(n: u8) -> crate::app::MidiKeys {
        let mut k = crate::app::MidiKeys::default();
        k.0[n as usize] = 100;
        k
    }

    /// Energy of `b` around `hz` (a single-bin Fourier sum).
    fn band(b: &[f32], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (i, s) in b.iter().enumerate() {
            let a = std::f32::consts::TAU * hz * i as f32 / 48_000.0;
            re += s * a.cos();
            im += s * a.sin();
        }
        (re * re + im * im).sqrt() / b.len() as f32
    }

    #[test]
    fn a_note_voices_it_at_its_pitch_and_letting_go_ends_it() {
        let mut app = new_app();
        app.host.params.set(P_VIBRATO, 0.0);
        let mut p = app.audio_processor().unwrap();
        app.tick(&Input { midi_keys: note(57), ..Default::default() }); // 220 Hz
        let on = run(&mut p, 12);
        assert!(peak(&on) > 0.05 && on.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "voiced and in range: {}", peak(&on));
        assert!(band(&on, 220.0) > 4.0 * band(&on, 247.0), "the pitch is the note's");
        app.tick(&Input::default());
        assert!(peak(&run(&mut p, 12)) < 0.001, "no note, no touch: silent");
    }

    #[test]
    fn a_touch_alone_voices_it_at_root() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        app.tick(&Input { grid: std::array::from_fn(|i| i == 9), pad_pressure: [0.3; 16], ..Default::default() });
        assert!(peak(&run(&mut p, 12)) > 0.03);
    }

    #[test]
    fn squeezing_the_tube_moves_the_formants() {
        // The same note through two shapes: the spectrum above the pitch must differ, and by a lot.
        let spectrum = |pad: Option<usize>| {
            let mut app = new_app();
            app.host.params.set(P_VIBRATO, 0.0);
            app.host.params.set(P_BREATH, 0.0);
            let mut p = app.audio_processor().unwrap();
            app.tick(&Input { midi_keys: note(45), grid: std::array::from_fn(|i| Some(i) == pad), pad_pressure: [0.85; 16], ..Default::default() });
            let b = run(&mut p, 14);
            (1..40).map(|h| band(&b, 110.0 * h as f32)).collect::<Vec<f32>>()
        };
        let (open, front, back) = (spectrum(None), spectrum(Some(13)), spectrum(Some(4)));
        let differs = |a: &[f32], b: &[f32]| {
            let (sa, sb) = (a.iter().sum::<f32>(), b.iter().sum::<f32>());
            a.iter().zip(b).map(|(x, y)| (x / sa - y / sb).abs()).sum::<f32>()
        };
        assert!(differs(&open, &front) > 0.25, "a squeeze near the lips: {}", differs(&open, &front));
        assert!(differs(&front, &back) > 0.25, "and one in the throat is a different vowel again: {}", differs(&front, &back));
    }

    #[test]
    fn a_full_squeeze_shuts_it_and_l1_holds_a_shape() {
        let mut app = new_app();
        app.host.params.set(P_BREATH, 0.0);
        let mut p = app.audio_processor().unwrap();
        let open = {
            app.tick(&Input { midi_keys: note(57), ..Default::default() });
            peak(&run(&mut p, 12))
        };
        app.tick(&Input { midi_keys: note(57), grid: std::array::from_fn(|i| i == 8 || i == 9), pad_pressure: [1.0; 16], ..Default::default() });
        let shut = peak(&run(&mut p, 12));
        assert!(shut < open * 0.2, "shut {shut} against open {open}");
        // Hold a half squeeze with L1, let the pads go: the width stays.
        app.tick(&Input { grid: std::array::from_fn(|i| i == 12), pad_pressure: [0.8; 16], shoulders: [true, false], ..Default::default() });
        run(&mut p, 4);
        app.tick(&Input::default());
        run(&mut p, 12);
        assert!(app.host.scope[12].get() < 0.5 && app.host.scope[S_HELD].get() == 1.0, "held: {}", app.host.scope[12].get());
        app.tick(&Input { stick_click: true, ..Default::default() });
        run(&mut p, 12);
        assert!(app.host.scope[12].get() > 0.9, "a stick click lets the shape go");
    }

    #[test]
    fn the_tube_is_17_cm_at_any_rate_and_a_storm_stays_finite() {
        for sr in [22_050.0, 44_100.0, 48_000.0, 96_000.0] {
            let mut e = engine::Throat::new(sr);
            let mut seed = 3u32;
            let mut next = || {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / 16_777_216.0
            };
            let mut out = vec![0.0f32; 256];
            for _ in 0..400 {
                let mut c = super::super::szyk_kit::Controls::default();
                for p in c.pads.iter_mut() {
                    *p = if next() > 0.6 { next() } else { 0.0 };
                }
                c.joy_x = next() * 2.0 - 1.0;
                c.joy_y = next() * 2.0 - 1.0;
                c.l1 = next() > 0.7;
                c.r1 = next() > 0.8;
                e.voice(next() > 0.2, 20.0 + next() * 90.0, next());
                e.set_controls(&c);
                e.render(&mut out, 1);
                assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "rate {sr}");
            }
        }
    }

    #[test]
    fn the_menu_and_the_panel_work() {
        let mut app = new_app();
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("the panel") };
        assert_eq!((x.kind, x.dials.len(), x.paths.len()), (5, 4, 4));
        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(app.host.menu && matches!(app.slint_extra(), SlintExtra::None));
        app.adjust_setting(P_BREATH, 5);
        assert_eq!(app.host.params.get(P_BREATH), 30.0);
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(ThroatApp::new(ctx.get(), ctx.get(), ctx.get()))
}

/// A fresh app for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> ThroatApp {
    ThroatApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()))
}

/// The name of setting `i` (the slide's tests check their indices against it).
#[cfg(test)]
pub fn control_name(i: usize) -> &'static str {
    DEFS[i].label
}
