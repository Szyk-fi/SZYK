//! MEMBRANE: scanned synthesis played with the 16 pads.
//!
//! An 8x8 grid of masses joined by springs is simulated at a slow "haptic"
//! rate. The oscillator does not model a string: it *scans* the surface along
//! a fixed path and uses the 64 heights as its wavetable, so the timbre is
//! whatever shape the surface currently has.
//!
//! - Pads: each pad pins the 2x2 block of masses under it at its pressure.
//! - Note on: strikes the surface (position depends on the note) and starts a voice.
//! - Joystick X: spring stiffness (how fast the timbre moves).
//! - Joystick Y: damping (how long a strike rings in the timbre).
//! - L1: freeze the surface. R1: flatten it.
//!
//! As a ROVE app:
//! - A pad both plays a note (minor pentatonic up from Root) and pins the surface under it, so playing is
//!   what reshapes the timbre. Routed notes play it without pinning anything.
//! - Settings: Root, Stiffness, Damping. Opens with Stiffness selected. Stick X pushes Stiffness, Y Damping.
//! - L1: freeze the surface. Stick click: flatten it.
//! - R1 opens the menu (every setting as a row); the panel's dials are the same settings.
//! - It takes routed notes (`notes_in`), has a mixer channel, publishes its sound on the audio bus before
//!   the fader, and two of its settings have modulation inputs. All of that is `szyk_kit`'s `Host` / `Audio`.

use super::szyk_kit::{draw_menu, fill, shade, show_percent, small, szyk_host_methods, title, Audio, Host, ParamDef, RoveSynth, PAD_SCALE};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::Arc;

const NAME: &str = "Membrane";

const P_ROOT: usize = 0;
const P_STIFF: usize = 1;
const P_DAMP: usize = 2;
static DEFS: [ParamDef; 3] = [
    // A2 by default: low enough that the 64-point table still has harmonics to spare.
    ParamDef { label: "Root", lo: 24.0, hi: 72.0, default: 45.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Stiffness", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Damping", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
];

// What the audio thread publishes in `host.scope`: 0..64 the mass heights, then:
const S_TABLE: usize = 64; // ..128: the wavetable being read
const S_VOICES: usize = 128; // how many notes are held (pads and routed notes)
const S_LEVEL: usize = 129; // the output peak

const BG: Rgb565 = Rgb565::new(1, 3, 5);
const TITLE: Rgb565 = Rgb565::new(8, 52, 28);
const DIM: Rgb565 = Rgb565::new(9, 26, 16);
const LOW: Rgb565 = Rgb565::new(2, 10, 12);
const HIGH: Rgb565 = Rgb565::new(20, 63, 26);
const DIP: Rgb565 = Rgb565::new(24, 14, 20);

pub struct MembraneApp {
    host: Host,
    /// The slide (`slide_kit`, the "Duk" look in `membrane_slide.rs`).
    slide: Option<crate::ui_kit::slide_kit::Slide>,
}

impl MembraneApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        Self { host: Host::new(NAME, &DEFS, &[P_STIFF, P_DAMP], 130, &modbus, &mixer, &bus), slide: Some(crate::ui_kit::slide_kit::Slide::new(&super::membrane_slide::SPEC)) }
    }

    /// What the slide's pictures read besides the settings: the heights (curve), the wave being read (trace), the
    /// pads held (lane 0), the voices and the level.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let read = |from: usize, n: usize| (from..from + n).map(|i| self.host.scope[i].get()).collect::<Vec<f32>>();
        let pads = self.host.surface.controls().pads.to_vec();
        crate::ui_kit::slide_kit::Live { meters: vec![("Voices".into(), self.host.scope[S_VOICES].get()), ("Level".into(), self.host.scope[S_LEVEL].get())], lanes: vec![pads], curve: read(0, 64), trace: read(S_TABLE, 64), ..Default::default() }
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

/// A fresh app for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> MembraneApp {
    MembraneApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()))
}

/// The name of setting `i` (the slide's tests check their indices against it).
#[cfg(test)]
pub fn control_name(i: usize) -> &'static str {
    DEFS[i].label
}

/// The text of setting `i` (the slide's tests).
#[cfg(test)]
pub fn control_text(i: usize, app: &MembraneApp) -> String {
    app.host.params.text(i)
}

impl App for MembraneApp {
    szyk_host_methods!();

    crate::slide_app_hooks!();

    fn tick(&mut self, input: &Input) {
        if let Some(mut s) = self.slide.take() {
            self.host.tick_slide(input, [P_ROOT, P_STIFF], &mut s);
            self.slide = Some(s);
            return;
        }
        self.host.tick(input, [P_ROOT, P_STIFF]);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        if self.host.menu {
            return SlintExtra::None; // the shell's own list of `slint_rows`
        }
        let pads = self.host.surface.controls().pads;
        let read = |from: usize, n: usize| (from..from + n).map(|i| self.host.scope[i].get()).collect::<Vec<f32>>();
        SlintExtra::Szyk(self.host.dress(super::szyk_kit::membrane_extra(&read(0, 64), &read(S_TABLE, 64), pads, &self.host.params, self.host.scope[S_VOICES].get() as usize, self.host.scope[S_LEVEL].get())))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(MembraneProcessor { audio: self.host.audio(), engine: engine::Membrane::new(48_000.0), rate: 0.0, held: [None; 16] }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        small(fb, &format!("Root {}   Stiffness {}", self.host.params.text(P_ROOT), self.host.params.text(P_STIFF)), 20, 56, DIM);
        // The surface, seen from above: brighter = pushed up, magenta = pulled below rest.
        let (x0, y0, cell) = (200, 70, 30);
        for i in 0..64 {
            let h = self.host.scope[i].get();
            let c = if h >= 0.0 { shade(LOW, HIGH, h) } else { shade(LOW, DIP, -h) };
            fill(fb, x0 + (i % 8) as i32 * cell, y0 + (i / 8) as i32 * cell, cell as u32 - 2, cell as u32 - 2, c);
        }
        small(fb, "Pads: play + pin the surface.  Stick X: stiffness  Y: damping", 20, 328, DIM);
        small(fb, "L1: freeze   Stick click: flatten   R1: menu", 20, 344, DIM);
    }
}

struct MembraneProcessor {
    audio: Audio,
    engine: engine::Membrane,
    rate: f32,
    /// The note each pad started, so a root change mid-hold still releases the right voice.
    held: [Option<u8>; 16],
}

impl AudioProcessor for MembraneProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            // Plain struct, no heap: rebuilding here allocates nothing.
            self.engine = engine::Membrane::new(sample_rate);
            self.rate = sample_rate;
            self.held = [None; 16];
        }
        let c = self.audio.controls((P_STIFF, Some(0)), (P_DAMP, Some(1)));
        let root = crate::song_key::pad_root(self.audio.params.get(P_ROOT) as u8);
        for i in 0..16 {
            match (c.pads[i] > 0.02, self.held[i]) {
                (true, None) => {
                    let note = root + PAD_SCALE[crate::pad_order::rank(i)];
                    self.engine.note_on(note, c.pads[i]);
                    self.held[i] = Some(note);
                }
                (false, Some(note)) => {
                    self.engine.note_off(note);
                    self.held[i] = None;
                }
                _ => {}
            }
        }
        // Routed notes (a keyboard, a sequencer) play it too; only the pads pin the surface.
        self.audio.key_edges(root, |note, vel| if vel > 0 { self.engine.note_on(note, vel as f32 / 127.0) } else { self.engine.note_off(note) });
        self.engine.set_transpose(self.audio.transpose());
        self.engine.set_controls(&c);
        self.engine.render(buffer, channels);

        let scope = &self.audio.scope;
        for (slot, h) in scope.iter().zip(self.engine.surface().iter()) {
            slot.set(*h);
        }
        for (slot, v) in scope[S_TABLE..S_TABLE + 64].iter().zip(self.engine.table().iter()) {
            slot.set(*v);
        }
        let voices = self.held.iter().filter(|h| h.is_some()).count() + self.audio.held().iter().filter(|v| **v != 0).count();
        scope[S_VOICES].set(voices as f32);
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_app() -> MembraneApp {
        let mut a = MembraneApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
        a.slide = None; // these tests drive the menu and its panel; the slide has its own tests
        a
    }

    fn keys(notes: &[u8]) -> crate::app::MidiKeys {
        let mut k = crate::app::MidiKeys::default();
        for n in notes {
            k.0[*n as usize] = 100;
        }
        k
    }

    fn run(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> Vec<f32> {
        let mut buffer = vec![0.0f32; 512];
        for _ in 0..blocks {
            p.process(&mut buffer, 1, 48_000.0);
        }
        buffer
    }

    #[test]
    fn a_held_pad_sounds_and_a_released_one_goes_quiet() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        app.tick(&Input { grid: std::array::from_fn(|i| i == 5), ..Default::default() });
        let on = run(&mut p, 40);
        assert!(on.iter().any(|s| s.abs() > 0.01), "a held pad must be audible");
        assert!(on.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        app.tick(&Input::default());
        let off = run(&mut p, 400);
        assert!(off.iter().all(|s| s.abs() < 0.001), "releasing every pad must decay to silence");
    }

    #[test]
    fn a_routed_note_plays_it_and_letting_go_ends_it() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        app.tick(&Input { midi_keys: keys(&[57]), ..Default::default() });
        let on = run(&mut p, 40);
        assert!(on.iter().any(|s| s.abs() > 0.01), "a note from a keyboard or a sequencer strikes the surface and sounds");
        app.tick(&Input::default());
        let off = run(&mut p, 400);
        assert!(off.iter().all(|s| s.abs() < 0.001), "the routed note ending must decay to silence");
    }

    #[test]
    fn the_fader_silences_the_output_but_not_the_audio_bus_send() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        app.host.gain.0.set(0.0);
        app.tick(&Input { grid: std::array::from_fn(|i| i == 5), ..Default::default() });
        let out = run(&mut p, 40);
        assert!(out.iter().all(|s| *s == 0.0), "fader down: nothing reaches the mixer");
        let sent = app.host.bus_out.lock().unwrap().clone();
        assert!(sent.len() == 512 && sent.iter().any(|s| s.abs() > 0.01), "the bus carries the sound before the fader");
    }

    #[test]
    fn stick_and_modulation_push_a_setting_and_leave_it_where_it_was() {
        let app = new_app();
        let audio = app.host.audio();
        assert_eq!(audio.effective(P_STIFF, 0.0, Some(0)), 0.5);
        assert_eq!(audio.effective(P_STIFF, 1.0, Some(0)), 1.0, "the stick pushes up to half the range");
        app.host.cvs[0].set(-0.3);
        assert!((audio.effective(P_STIFF, 0.0, Some(0)) - 0.2).abs() < 1e-6, "the modulation input adds");
        assert_eq!(app.host.params.get(P_STIFF), 50.0, "the setting itself never moved");
    }

    #[test]
    fn r1_opens_the_menu_and_the_dials_are_the_menu_rows() {
        let mut app = new_app();
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("the play screen is the panel") };
        assert!(x.menu, "the panel shows MENU");
        // A dial drag: the shell looks the dial's setting up by name and steps it.
        let i = app.instrument_settings().iter().position(|s| s.label == x.dials[1].setting).expect("the Stiffness dial names a setting");
        app.adjust_setting(i, 5);
        assert_eq!(app.slint_rows()[i].1, "60%");
        assert!(app.reset_setting(&x.dials[1].setting) && app.slint_rows()[i].1 == "50%", "a double tap puts it back");
        assert!(x.dials[3].setting.is_empty(), "ENERGY is a reading, not a setting");

        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(matches!(app.slint_extra(), SlintExtra::None), "R1: the shell's list of rows takes the screen");
        app.tick(&Input { navigation_steps: 1, nav_x: -3, knob2: -3, ..Default::default() });
        assert_eq!((app.slint_selected(), app.slint_rows()[2].1.as_str()), (2, "44%"), "the D-pad picks a row and changes it");
        let saved = app.instance_params();
        app.tick(&Input { knob1_press: true, ..Default::default() });
        assert_eq!(app.slint_rows()[2].1, "50%", "SELECT puts the row back");
        app.restore_params(&saved);
        assert_eq!(app.slint_rows()[2].1, "44%", "saved parameters come back exactly");
        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(matches!(app.slint_extra(), SlintExtra::Szyk(_)), "R1 again: back to the play screen");
    }

    #[test]
    fn the_panel_shows_the_surface_the_pins_and_the_scan() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        app.tick(&Input { grid: std::array::from_fn(|i| i == 5 || i == 10), ..Default::default() });
        run(&mut p, 40);
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("Membrane must hand its panel over") };
        assert_eq!((x.kind, x.dials.len(), x.paths.len()), (0, 4, 3));
        assert_eq!(x.values.len(), 6, "two held pads are two pins (x, y, pressure each)");
        assert!(x.status_on && x.level > 0.01, "a sounding surface says so and shows a level");
        assert!(x.paths[2].matches('L').count() == 63, "the scan is the 64-point table");
    }

    #[test]
    fn pinning_a_second_pad_changes_the_waveform_not_just_the_level() {
        // Scanned synthesis claims the surface IS the wavetable. Prove it: same note,
        // a different pad held as well, and the normalised wave shape must differ.
        let shape = |extra: Option<usize>| {
            let mut app = new_app();
            let mut p = app.audio_processor().unwrap();
            app.tick(&Input { grid: std::array::from_fn(|i| i == 0 || Some(i) == extra), stick: [0.0, 1.0], ..Default::default() });
            let b = run(&mut p, 300);
            let peak = b.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(1e-9);
            b.iter().map(|s| s / peak).collect::<Vec<_>>()
        };
        let (a, b) = (shape(None), shape(Some(15)));
        let diff = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum::<f32>() / a.len() as f32;
        assert!(diff > 0.02, "a second pinned pad must reshape the wave (mean difference {diff})");
    }
}

/// The engine itself. Kept free of anything simulator-specific (it only
/// uses `szyk_kit`'s math and the `RoveSynth` interface) so the same code
/// builds `no_std` for the STM32N6.
mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, RoveSynth};

    const N: usize = 8;
    const M: usize = N * N;
    const VOICES: usize = 4;
    const PHYS_DIV: u32 = 16;

    #[derive(Clone, Copy, Default)]
    struct Voice {
        note: u8,
        phase: f32,
        inc: f32,
        env: f32,
        gate: bool,
        age: u32,
    }

    pub struct Membrane {
        sr: f32,
        pos: [f32; M],
        vel: [f32; M],
        table_a: [f32; M],
        table_b: [f32; M],
        path: [u8; M],
        pads: [f32; 16],
        stiffness: f32,
        damping: f32,
        frozen: bool,
        /// Frequency ratio applied to every voice (V/Oct).
        bend: f32,
        voices: [Voice; VOICES],
        tick: u32,
        clock: u32,
    }

    impl Membrane {
        pub fn new(sample_rate: f32) -> Self {
            // Boustrophedon scan path: neighbours in the table are neighbours on the surface.
            let mut path = [0u8; M];
            let mut i = 0;
            for y in 0..N {
                for x in 0..N {
                    let xx = if y % 2 == 0 { x } else { N - 1 - x };
                    path[i] = (y * N + xx) as u8;
                    i += 1;
                }
            }
            Self {
                sr: sample_rate,
                pos: [0.0; M],
                vel: [0.0; M],
                table_a: [0.0; M],
                table_b: [0.0; M],
                path,
                pads: [0.0; 16],
                stiffness: 0.15,
                damping: 0.004,
                frozen: false,
                bend: 1.0,
                voices: [Voice::default(); VOICES],
                tick: 0,
                clock: 0,
            }
        }

        /// Shifts every voice by `semitones` (a pitch CV).
        pub fn set_transpose(&mut self, semitones: f32) {
            self.bend = pow2(semitones / 12.0);
        }

        /// Current surface heights, row-major 8x8, for the display.
        pub fn surface(&self) -> &[f32; M] {
            &self.pos
        }

        /// The wavetable the oscillator is reading right now (the surface along the scan path, DC removed).
        pub fn table(&self) -> &[f32; M] {
            &self.table_b
        }

        fn strike(&mut self, note: u8, vel: f32) {
            let cx = (note as usize * 3) % N;
            let cy = (note as usize * 5 / 2) % N;
            for y in 0..N {
                for x in 0..N {
                    let dx = x as f32 - cx as f32;
                    let dy = y as f32 - cy as f32;
                    let w = libm::expf(-(dx * dx + dy * dy) * 0.6);
                    self.vel[y * N + x] += 0.35 * vel * w;
                }
            }
        }

        fn physics(&mut self) {
            if !self.frozen {
                let k = self.stiffness;
                let mut acc = [0.0f32; M];
                for y in 0..N {
                    for x in 0..N {
                        let i = y * N + x;
                        // Fixed rim: neighbours outside the grid sit at height 0.
                        let l = if x > 0 { self.pos[i - 1] } else { 0.0 };
                        let r = if x < N - 1 { self.pos[i + 1] } else { 0.0 };
                        let u = if y > 0 { self.pos[i - N] } else { 0.0 };
                        let d = if y < N - 1 { self.pos[i + N] } else { 0.0 };
                        acc[i] = k * (l + r + u + d - 4.0 * self.pos[i]) - 0.002 * self.pos[i];
                    }
                }
                // A held pad acts like a finger: it drags its 2x2 block to its pressure.
                for p in 0..16 {
                    let pr = self.pads[p];
                    if pr > 0.02 {
                        let (px, py) = (p % 4, p / 4);
                        for oy in 0..2 {
                            for ox in 0..2 {
                                let i = (py * 2 + oy) * N + px * 2 + ox;
                                acc[i] += 0.3 * (pr - self.pos[i]);
                                self.vel[i] *= 0.7;
                            }
                        }
                    }
                }
                let keep = 1.0 - self.damping;
                for i in 0..M {
                    self.vel[i] = (self.vel[i] + acc[i]) * keep;
                    self.pos[i] = clamp(self.pos[i] + self.vel[i], -2.0, 2.0);
                }
            }
            // Publish a new DC-free wavetable and crossfade towards it.
            self.table_a = self.table_b;
            let mut mean = 0.0;
            for i in 0..M {
                mean += self.pos[i];
            }
            mean /= M as f32;
            for i in 0..M {
                self.table_b[i] = self.pos[self.path[i] as usize] - mean;
            }
        }

        #[inline]
        fn scan(&self, phase: f32, xf: f32) -> f32 {
            let f = phase * M as f32;
            let i = f as usize % M;
            let j = (i + 1) % M;
            let t = f - libm::floorf(f);
            let a = self.table_a[i] + (self.table_a[j] - self.table_a[i]) * t;
            let b = self.table_b[i] + (self.table_b[j] - self.table_b[i]) * t;
            a + (b - a) * xf
        }
    }

    impl RoveSynth for Membrane {
        fn note_on(&mut self, note: u8, vel: f32) {
            self.strike(note, vel);
            self.clock += 1;
            // Reuse a free voice, else steal the oldest.
            let mut best = 0;
            let mut best_age = u32::MAX;
            for (i, v) in self.voices.iter().enumerate() {
                let age = if !v.gate && v.env < 0.001 { 0 } else { v.age };
                if age < best_age {
                    best_age = age;
                    best = i;
                }
            }
            let v = &mut self.voices[best];
            v.note = note;
            v.inc = mtof(note as f32) / self.sr;
            v.gate = true;
            v.age = self.clock;
        }

        fn note_off(&mut self, note: u8) {
            for v in self.voices.iter_mut() {
                if v.gate && v.note == note {
                    v.gate = false;
                }
            }
        }

        fn set_controls(&mut self, c: &Controls) {
            self.pads = c.pads;
            self.stiffness = 0.02 + 0.38 * (c.joy_x * 0.5 + 0.5);
            self.damping = 0.0005 * pow2((c.joy_y * 0.5 + 0.5) * 6.5);
            self.frozen = c.l1;
            if c.r1 {
                self.pos = [0.0; M];
                self.vel = [0.0; M];
            }
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let attack = 1.0 - libm::expf(-1.0 / (0.004 * self.sr));
            let release = 1.0 - libm::expf(-1.0 / (0.35 * self.sr));
            for frame in out.chunks_mut(channels) {
                if self.tick == 0 {
                    self.physics();
                }
                let xf = self.tick as f32 / PHYS_DIV as f32;
                self.tick = (self.tick + 1) % PHYS_DIV;

                for (c, s) in frame.iter_mut().enumerate() {
                    // Each output reads the surface from a different start point: free stereo width.
                    let offset = c as f32 * 0.25 / channels.max(1) as f32;
                    let mut sum = 0.0;
                    for v in self.voices.iter() {
                        if v.env > 0.0005 || v.gate {
                            sum += self.scan(wrap01(v.phase + offset), xf) * v.env;
                        }
                    }
                    *s = sat(sum * 1.6);
                }
                for v in self.voices.iter_mut() {
                    let target = if v.gate { 1.0 } else { 0.0 };
                    let rate = if v.gate { attack } else { release };
                    v.env += (target - v.env) * rate;
                    v.phase = wrap01(v.phase + v.inc * self.bend);
                }
            }
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(MembraneApp::new(ctx.get(), ctx.get(), ctx.get()))
}
