//! BENT: a classic acid voice you circuit-bend with the pads.
//!
//! A saw/sub oscillator into a 4-pole ladder filter with a decay envelope,
//! in the family of early-80s bass synths. The twist: sixteen points in the
//! signal and control path are exposed as "solder points", one per pad.
//! Touch two pads and those two nodes are shorted together: each is pulled
//! towards the other, with strength set by pressure. Shorting the output to
//! the pitch CV, or the envelope to filter stage 2, does what it would do on
//! a real board, minus the smoke.
//!
//! Pad map (row-major):
//!   SAW   SQR   SUB    NOISE
//!   F.IN  POLE1 POLE2  POLE3
//!   POLE4 RESO  OUT    ENV
//!   LFO   PITCH CUTOFF GND
//!
//! - Joystick X: cutoff. Joystick Y: resonance.
//! - L1: latch the bends currently held (up to 8). Second action: clear latched bends.
//!
//! As a ROVE app:
//! - The pads are the solder points, so the voice is played by a built-in 16-step line (start/stop with the
//!   transport button). Bend it as it runs. A routed note transposes the running line (in place of Root); with
//!   the line stopped, routed notes play the voice themselves.
//! - Settings: Tempo, Root, Cutoff, Resonance, Env mod, Decay. Knob 1: Root. Knob 2: Tempo. Stick X pushes
//!   Cutoff, Y Resonance. L1: latch the bends held. Stick click: clear the latched ones.
//! - The filter is a four-pole ladder with a saturating input and feedback, in the Moog/transistor-ladder
//!   family. It is NOT a component model of any specific instrument's filter (a TB-303's is a diode ladder
//!   with a different slope), and the app does not claim to be one.
//! - R1 opens the menu (every setting as a row); the panel's dials are the same settings.
//! - It takes routed notes (`notes_in`), has a mixer channel, publishes its sound on the audio bus before
//!   the fader, and two of its settings have modulation inputs. All of that is `szyk_kit`'s `Host` / `Audio`.

use super::szyk_kit::{draw_menu, fill, line, mono_step, shade, show_percent, small, szyk_host_methods, title, Audio, Host, ParamDef, RoveSynth};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const NAME: &str = "Bent";

const P_TEMPO: usize = 0;
const P_ROOT: usize = 1;
const P_CUTOFF: usize = 2;
const P_RESO: usize = 3;
const P_ENV: usize = 4;
const P_DECAY: usize = 5;
static DEFS: [ParamDef; 6] = [
    ParamDef { label: "Tempo", lo: 60.0, hi: 200.0, default: 126.0, step: 2.0, show: |v| format!("{v:.0} BPM") },
    ParamDef { label: "Root", lo: 24.0, hi: 60.0, default: 36.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Cutoff", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Resonance", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    // How far the envelope opens the filter, and how long it takes to close again.
    ParamDef { label: "Env mod", lo: 0.0, hi: 6.0, default: 3.0, step: 0.25, show: |v| format!("{v:.2} oct") },
    ParamDef { label: "Decay", lo: 50.0, hi: 800.0, default: 250.0, step: 10.0, show: |v| format!("{v:.0} ms") },
];

/// (semitones above root, accent, slide into this step). Sixteen 16th notes.
const PATTERN: [(u8, bool, bool); 16] = [
    (0, true, false), (0, false, false), (12, false, true), (0, false, false),
    (3, true, false), (0, false, true), (7, false, false), (0, false, false),
    (0, true, false), (12, false, false), (10, false, true), (0, false, false),
    (5, true, false), (0, false, false), (10, false, true), (12, false, false),
];
/// A step's gate is open for this fraction of the step unless the next step slides.
const GATE_FRACTION: f32 = 0.55;

// What the audio thread publishes in `host.scope`: 0..16 the node voltages, then:
const S_LATCHED: usize = 16; // how many bends are latched
const S_STEP: usize = 17; // the step sounding now (-1 stopped)
const S_LEVEL: usize = 18; // the output peak
const S_PAIRS: usize = 19; // ..35: the latched bends as pairs of node indexes

const BG: Rgb565 = Rgb565::new(3, 3, 2);
const TITLE: Rgb565 = Rgb565::new(31, 50, 6);
const DIM: Rgb565 = Rgb565::new(14, 24, 8);
const NODE: Rgb565 = Rgb565::new(6, 10, 5);
const HOT: Rgb565 = Rgb565::new(31, 40, 4);
const WIRE: Rgb565 = Rgb565::new(31, 20, 8);

pub struct BentApp {
    host: Host,
    running: Arc<AtomicBool>,
}

impl BentApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        Self { host: Host::new(NAME, &DEFS, &[P_CUTOFF, P_RESO], 35, &modbus, &mixer, &bus), running: Arc::new(AtomicBool::new(false)) }
    }

    fn node_centre(i: usize) -> (i32, i32) {
        (150 + (i % 4) as i32 * 115, 95 + (i / 4) as i32 * 58)
    }
}

impl App for BentApp {
    szyk_host_methods!();

    fn running(&self) -> Option<bool> {
        Some(self.running.load(Ordering::Relaxed))
    }

    fn toggle_running(&mut self) {
        self.running.fetch_xor(true, Ordering::Relaxed);
    }

    fn tick(&mut self, input: &Input) {
        self.host.tick(input, [P_ROOT, P_TEMPO]);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.host.menu {
            return SlintExtra::None;
        }
        let scope = &self.host.scope;
        let nodes: Vec<f32> = (0..16).map(|i| scope[i].get()).collect();
        let latched = (0..(scope[S_LATCHED].get() as usize).min(8)).map(|i| (scope[S_PAIRS + 2 * i].get() as usize, scope[S_PAIRS + 2 * i + 1].get() as usize)).collect();
        SlintExtra::Szyk(self.host.dress(super::szyk_kit::bent_extra(super::szyk_kit::BentView {
            names: &engine::NODE_NAMES,
            nodes: &nodes,
            pads: self.host.surface.controls().pads,
            latched,
            step: scope[S_STEP].get() as i32,
            pattern: &PATTERN,
            params: &self.host.params,
            level: scope[S_LEVEL].get(),
        })))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(BentProcessor {
            audio: self.host.audio(),
            running: Arc::clone(&self.running),
            engine: engine::Bent::new(48_000.0),
            rate: 0.0,
            step: 0,
            until_step: 0.0,
            until_gate_off: f32::MAX,
            last: 0,
            was_running: false,
            key: None,
            key_prev: [false; 128],
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        let state = if self.running.load(Ordering::Relaxed) { "RUNNING" } else { "STOPPED" };
        small(fb, &format!("{state}   root {} (knob 1)   {} (knob 2)   latched {:.0}/8", self.host.params.text(P_ROOT), self.host.params.text(P_TEMPO), self.host.scope[S_LATCHED].get()), 20, 56, DIM);
        let pads = self.host.surface.controls().pads;
        // Wires first so the nodes sit on top of them: pressed pads chain in pad order,
        // exactly the pairing the engine uses.
        let mut prev: Option<usize> = None;
        for i in 0..16 {
            if pads[i] > 0.05 {
                if let Some(a) = prev {
                    line(fb, Self::node_centre(a), Self::node_centre(i), WIRE, 3);
                }
                prev = Some(i);
            }
        }
        for i in 0..16 {
            let (cx, cy) = Self::node_centre(i);
            let v = self.host.scope[i].get().abs().min(1.0);
            let c = if pads[i] > 0.05 { HOT } else { shade(NODE, TITLE, v * 0.6) };
            fill(fb, cx - 46, cy - 20, 92, 40, c);
            small(fb, engine::NODE_NAMES[i], cx - 3 * engine::NODE_NAMES[i].len() as i32, cy + 4, BG);
        }
        small(fb, "Hold two pads: short those two points.  Stick X: cutoff  Y: resonance", 20, 328, DIM);
        small(fb, "L1: latch the bends held   Stick click: clear latched   R1: menu", 20, 344, DIM);
    }
}

struct BentProcessor {
    audio: Audio,
    running: Arc<AtomicBool>,
    engine: engine::Bent,
    rate: f32,
    step: usize,
    until_step: f32,
    until_gate_off: f32,
    last: u8,
    was_running: bool,
    /// The routed note playing the voice while the line is stopped.
    key: Option<u8>,
    key_prev: [bool; 128],
}

impl AudioProcessor for BentProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine = engine::Bent::new(sample_rate);
            self.rate = sample_rate;
        }
        let c = self.audio.controls((P_CUTOFF, Some(0)), (P_RESO, Some(1)));
        self.engine.set_controls(&c);
        self.engine.set_env(self.audio.params.get(P_ENV), self.audio.params.get(P_DECAY) / 1000.0);
        self.engine.set_transpose(self.audio.transpose());
        let run = self.running.load(Ordering::Relaxed);
        let step_len = sample_rate * 60.0 / self.audio.params.get(P_TEMPO).max(1.0) / 4.0;
        if run != self.was_running {
            // Either way the voice starts clean: no step and no routed note left hanging.
            self.engine.note_off(self.last);
            if let Some(k) = self.key.take() {
                self.engine.note_off(k);
            }
            self.step = 0;
            self.until_step = 0.0;
        }
        self.was_running = run;

        // Routed notes: while the line runs, the lowest one held transposes it (in place of Root); while it is
        // stopped they play the voice themselves, one at a time, newest first. The pads stay solder points.
        let set_root = crate::song_key::pad_root(self.audio.params.get(P_ROOT) as u8);
        self.audio.key_edges(set_root, |_, _| {});
        let root = if run { self.audio.lowest_held().unwrap_or(set_root) } else { set_root };
        if !run {
            let held = self.audio.held();
            let down: [bool; 128] = std::array::from_fn(|n| held[n] != 0);
            let (off, on) = mono_step(&mut self.key, &mut self.key_prev, &down);
            if let Some(n) = off {
                self.engine.note_off(n);
            }
            if let Some(n) = on {
                self.engine.note_on(n, if held[n as usize] > 100 { 1.0 } else { 0.6 }); // a hard-played note is an accent
            }
        }

        for frame in buffer.chunks_mut(channels) {
            if run {
                if self.until_step <= 0.0 {
                    let (offset, accent, slide) = PATTERN[self.step];
                    if !slide {
                        self.engine.note_off(self.last); // a fresh gate: the engine only glides across overlapping notes
                    }
                    self.last = root + offset;
                    self.engine.note_on(self.last, if accent { 1.0 } else { 0.6 });
                    self.step = (self.step + 1) % PATTERN.len();
                    // Hold the gate through the step if the next one slides, else close it early.
                    self.until_gate_off = if PATTERN[self.step].2 { f32::MAX } else { step_len * GATE_FRACTION };
                    self.until_step += step_len;
                }
                self.until_step -= 1.0;
                self.until_gate_off -= 1.0;
                if self.until_gate_off <= 0.0 {
                    self.engine.note_off(self.last);
                    self.until_gate_off = f32::MAX;
                }
            }
            self.engine.render(frame, channels);
        }

        let scope = &self.audio.scope;
        for (slot, v) in scope.iter().zip(self.engine.nodes().iter()) {
            slot.set(*v);
        }
        let latched = self.engine.latched_count();
        scope[S_LATCHED].set(latched as f32);
        // `step` already points at the next step, so the one sounding is the one before it.
        scope[S_STEP].set(if run { ((self.step + PATTERN.len() - 1) % PATTERN.len()) as f32 } else { -1.0 });
        for (i, b) in self.engine.bends().take(latched).enumerate() {
            scope[S_PAIRS + 2 * i].set(b.a as f32);
            scope[S_PAIRS + 2 * i + 1].set(b.b as f32);
        }
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_app() -> BentApp {
        BentApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()))
    }

    fn keys(notes: &[u8]) -> crate::app::MidiKeys {
        let mut k = crate::app::MidiKeys::default();
        for n in notes {
            k.0[*n as usize] = 100;
        }
        k
    }

    fn render(app: &mut BentApp, p: &mut Box<dyn AudioProcessor>, input: &Input, blocks: usize) -> Vec<f32> {
        let mut all = Vec::new();
        let mut buffer = vec![0.0f32; 512];
        for _ in 0..blocks {
            app.tick(input);
            p.process(&mut buffer, 1, 48_000.0);
            all.extend_from_slice(&buffer);
        }
        all
    }

    #[test]
    fn the_line_plays_while_running_and_stops_when_stopped() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        assert_eq!(app.running(), Some(false));
        let idle = render(&mut app, &mut p, &Input::default(), 20);
        assert!(idle.iter().all(|s| s.abs() < 1e-6), "stopped and unbent, it is silent");
        app.toggle_running();
        let on = render(&mut app, &mut p, &Input::default(), 200);
        assert!(on.iter().any(|s| s.abs() > 0.05), "running, the line must be audible");
        assert!(on.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        app.toggle_running();
        let off = render(&mut app, &mut p, &Input::default(), 100);
        assert!(off[off.len() - 512..].iter().all(|s| s.abs() < 0.001), "stopping must decay to silence");
    }

    #[test]
    fn routed_notes_play_the_voice_when_stopped_and_transpose_the_line_when_running() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        let played = render(&mut app, &mut p, &Input { midi_keys: keys(&[48]), ..Default::default() }, 40);
        assert!(played.iter().any(|s| s.abs() > 0.05), "stopped, a routed note plays the voice");
        let let_go = render(&mut app, &mut p, &Input::default(), 60);
        assert!(let_go[let_go.len() - 512..].iter().all(|s| s.abs() < 0.001), "and letting go ends it");

        // Running: the pitch of the first step follows the held note. Count upward zero crossings of step 1.
        let first_step = |held: &[u8]| {
            let mut app = new_app();
            let mut p = app.audio_processor().unwrap();
            app.toggle_running();
            let a = render(&mut app, &mut p, &Input { midi_keys: keys(held), stick: [1.0, -1.0], ..Default::default() }, 8);
            a.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
        };
        let (at_root, an_octave_up) = (first_step(&[]), first_step(&[48]));
        assert!(an_octave_up as f32 > at_root as f32 * 1.6, "holding C3 lifts the line an octave above Root C2: {at_root} vs {an_octave_up} cycles");
    }

    #[test]
    fn shorting_the_output_to_ground_pulls_the_level_down() {
        // The physical claim of a short: tie OUT (pad 10) to GND (pad 15) and the output drops.
        let rms = |pads: &[usize]| {
            let mut app = new_app();
            let mut p = app.audio_processor().unwrap();
            app.toggle_running();
            let input = Input { grid: std::array::from_fn(|i| pads.contains(&i)), pad_pressure: [1.0; 16], ..Default::default() };
            let a = render(&mut app, &mut p, &input, 300);
            (a.iter().map(|s| s * s).sum::<f32>() / a.len() as f32).sqrt()
        };
        let (clean, shorted) = (rms(&[]), rms(&[10, 15]));
        assert!(shorted < clean * 0.8, "OUT shorted to GND must be quieter: clean {clean}, shorted {shorted}");
    }

    #[test]
    fn shorting_the_output_into_the_pitch_changes_the_sound_and_stays_bounded() {
        let take = |pads: &[usize]| {
            let mut app = new_app();
            let mut p = app.audio_processor().unwrap();
            app.toggle_running();
            let input = Input { grid: std::array::from_fn(|i| pads.contains(&i)), pad_pressure: [1.0; 16], ..Default::default() };
            render(&mut app, &mut p, &input, 300)
        };
        let (clean, bent) = (take(&[]), take(&[10, 13]));
        assert!(bent.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "a bend may be ugly but never unbounded");
        let diff = clean.iter().zip(&bent).map(|(a, b)| (a - b).abs()).sum::<f32>() / clean.len() as f32;
        assert!(diff > 0.02, "OUT into PITCH must audibly change the line (mean difference {diff})");
    }

    #[test]
    fn random_storms_never_drive_the_engine_non_finite() {
        // The engine alone under 60 seeded storms of random pads, pressures, latches, clears, stick positions,
        // notes and envelope settings. Before the pull on a node was capped, seed 0 went non-finite at block 66.
        use super::super::szyk_kit::{math::Rng, Controls};
        let mut rng = Rng(1);
        for seed in 0..60u32 {
            rng.0 = 0x9e37_79b9u32.wrapping_mul(seed + 1) | 1;
            let mut e = engine::Bent::new(48_000.0);
            let mut buf = [0.0f32; 256];
            for block in 0..300 {
                let mut c = Controls::default();
                for p in 0..16 {
                    if rng.next_u32() % 3 == 0 {
                        c.pads[p] = 0.3 + 0.7 * (rng.bipolar() * 0.5 + 0.5);
                    }
                }
                c.l1 = rng.next_u32() % 2 == 0;
                c.r1 = rng.next_u32() % 40 == 0;
                c.joy_x = rng.bipolar();
                c.joy_y = rng.bipolar();
                if rng.next_u32() % 5 == 0 {
                    e.note_on((rng.next_u32() % 128) as u8, 1.0);
                }
                if rng.next_u32() % 9 == 0 {
                    e.note_off((rng.next_u32() % 128) as u8);
                }
                e.set_env((rng.bipolar() * 0.5 + 0.5) * 6.0, 0.05 + (rng.bipolar() * 0.5 + 0.5) * 0.75);
                e.set_transpose(rng.bipolar() * 60.0);
                e.set_controls(&c);
                e.render(&mut buf, 1);
                assert!(buf.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "seed {seed}, block {block}: a non-finite or out-of-range sample");
            }
        }
    }

    #[test]
    fn a_storm_of_bends_stays_finite_and_the_voice_recovers() {
        // Found by the repo's input-storm walk: a point shorted to several others at once used to run away to
        // NaN (the same short latched several times over was the worst case). Every pad held hard (15 live shorts),
        // L1 pressed eight times, the stick at its extremes, the line running.
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        app.toggle_running();
        let all = |l1: bool, stick: [f32; 2]| Input { grid: [true; 16], pad_pressure: [1.0; 16], shoulders: [l1, false], stick, ..Default::default() };
        let mut out = render(&mut app, &mut p, &all(false, [1.0, 1.0]), 50);
        // L1 again and again over the same held pads: the same shorts asked for eight times over.
        for _ in 0..8 {
            out.extend(render(&mut app, &mut p, &all(true, [-1.0, 1.0]), 3));
            out.extend(render(&mut app, &mut p, &all(false, [-1.0, 1.0]), 3));
        }
        out.extend(render(&mut app, &mut p, &all(false, [1.0, -1.0]), 200));
        assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "no bend, however many, may produce a non-finite or out-of-range sample");
        // Let go of everything and clear: the plain line must be back, audible and in range.
        render(&mut app, &mut p, &Input { stick_click: true, ..Default::default() }, 1);
        let after = render(&mut app, &mut p, &Input::default(), 200);
        assert!(after.iter().all(|s| s.is_finite() && s.abs() <= 1.0) && after.iter().any(|s| s.abs() > 0.05), "the voice plays normally again afterwards");
    }

    #[test]
    fn the_panel_draws_a_wire_for_each_short_and_marks_the_step_that_is_sounding() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        let hold = |pads: [usize; 2], l1: bool| Input { grid: std::array::from_fn(|i| pads.contains(&i)), shoulders: [l1, false], ..Default::default() };
        render(&mut app, &mut p, &hold([1, 4], false), 2);
        render(&mut app, &mut p, &hold([1, 4], true), 2);
        app.toggle_running();
        render(&mut app, &mut p, &hold([10, 13], false), 30);
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("Bent must hand its panel over") };
        assert_eq!((x.kind, x.dials.len(), x.labels.len()), (2, 4, 16));
        assert_eq!(x.paths[0].matches('C').count(), 1, "one live wire: OUT to PITCH");
        assert_eq!(x.paths[1].matches('C').count(), 1, "one latched wire: SQR to F.IN");
        assert!(x.paths[1].starts_with("M 157.0 38.0"), "the latched wire starts on SQR's solder dot: {}", x.paths[1]);
        assert!((0.0..16.0).contains(&x.values[16]), "running, a step is marked: {}", x.values[16]);
        assert_eq!(x.values.len(), 49);
        assert_eq!(x.dials.iter().map(|d| d.setting.as_str()).collect::<Vec<_>>(), ["Root", "Tempo", "Cutoff", "Resonance"]);
    }

    #[test]
    fn l1_latches_a_bend_a_stick_click_clears_it_and_r1_is_the_menu() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        let hold = Input { grid: std::array::from_fn(|i| i == 1 || i == 4), ..Default::default() };
        render(&mut app, &mut p, &hold, 2);
        render(&mut app, &mut p, &Input { shoulders: [true, false], grid: hold.grid, ..Default::default() }, 2);
        render(&mut app, &mut p, &Input::default(), 2);
        assert_eq!(app.host.scope[S_LATCHED].get(), 1.0, "the held bend stays after the pads are released");
        render(&mut app, &mut p, &Input { shoulder_press: [false, true], shoulders: [false, true], ..Default::default() }, 1);
        assert!(matches!(app.slint_extra(), SlintExtra::None) && app.slint_rows().len() == 6, "R1 opens the menu of six settings");
        assert_eq!(app.host.scope[S_LATCHED].get(), 1.0, "and clears nothing");
        render(&mut app, &mut p, &Input { stick_click: true, ..Default::default() }, 1);
        render(&mut app, &mut p, &Input::default(), 1);
        assert_eq!(app.host.scope[S_LATCHED].get(), 0.0, "a stick click clears latched bends");
    }
}

/// The engine itself. Kept free of anything simulator-specific (it only
/// uses `szyk_kit`'s math and the `RoveSynth` interface) so the same code
/// builds `no_std` for the STM32N6.
mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, RoveSynth};

    pub const NODES: usize = 16;
    const SAW: usize = 0;
    const SQR: usize = 1;
    const SUB: usize = 2;
    const NOISE: usize = 3;
    const FIN: usize = 4;
    const P1: usize = 5;
    const P2: usize = 6;
    const P3: usize = 7;
    const P4: usize = 8;
    const RESO: usize = 9;
    const OUT: usize = 10;
    const ENV: usize = 11;
    const LFO: usize = 12;
    const PITCH: usize = 13;
    const CUTOFF: usize = 14;
    const GND: usize = 15;

    pub const NODE_NAMES: [&str; NODES] = [
        "SAW", "SQR", "SUB", "NOISE", "F.IN", "POLE1", "POLE2", "POLE3", "POLE4", "RESO", "OUT",
        "ENV", "LFO", "PITCH", "CUTOFF", "GND",
    ];

    const MAX_BENDS: usize = 8;
    /// The most one node may be pulled towards its neighbours per sample (see `tick`). Below 0.5 so that two
    /// shorted nodes pulling on each other cannot ring at the sample rate either.
    const MAX_PULL: f32 = 0.45;
    /// Node voltages are kept inside this, like a rail: nothing on the board can leave it.
    const RAIL: f32 = 4.0;

    #[derive(Clone, Copy, Default)]
    pub struct Bend {
        pub a: u8,
        pub b: u8,
        pub gain: f32,
    }

    pub struct Bent {
        sr: f32,
        // voice
        note: f32,
        glide: f32,
        held: u8,
        gate: bool,
        phase: f32,
        sub_phase: f32,
        lfo_phase: f32,
        s: [f32; 4],
        fenv: f32,
        aenv: f32,
        accent: f32,
        /// Frequency ratio applied to the oscillators (V/Oct).
        bend: f32,
        // params
        cutoff_hz: f32,
        reso: f32,
        env_mod: f32,
        decay_s: f32,
        // bending
        v: [f32; NODES],
        live: [Bend; MAX_BENDS],
        live_n: usize,
        latched: [Bend; MAX_BENDS],
        latched_n: usize,
        l1_prev: bool,
        rng: Rng,
    }

    impl Bent {
        pub fn new(sample_rate: f32) -> Self {
            Self {
                sr: sample_rate,
                note: 36.0,
                glide: 36.0,
                held: 0,
                gate: false,
                phase: 0.0,
                sub_phase: 0.0,
                lfo_phase: 0.0,
                s: [0.0; 4],
                fenv: 0.0,
                aenv: 0.0,
                accent: 0.0,
                bend: 1.0,
                cutoff_hz: 400.0,
                reso: 0.6,
                env_mod: 3.0,
                decay_s: 0.25,
                v: [0.0; NODES],
                live: [Bend::default(); MAX_BENDS],
                live_n: 0,
                latched: [Bend::default(); MAX_BENDS],
                latched_n: 0,
                l1_prev: false,
                rng: Rng(0xbead_cafe),
            }
        }

        /// Shifts the oscillators by `semitones` (a pitch CV).
        pub fn set_transpose(&mut self, semitones: f32) {
            self.bend = pow2(semitones / 12.0);
        }

        pub fn set_env(&mut self, env_mod_octaves: f32, decay_s: f32) {
            self.env_mod = env_mod_octaves;
            self.decay_s = decay_s.max(0.01);
        }

        /// Active bends (latched first, then live) for drawing wires on screen.
        pub fn bends(&self) -> impl Iterator<Item = &Bend> {
            self.latched[..self.latched_n].iter().chain(self.live[..self.live_n].iter())
        }

        /// How many bends are latched (0..=8).
        pub fn latched_count(&self) -> usize {
            self.latched_n
        }

        /// Node voltages from the last sample, roughly -1..1, for a scope view.
        pub fn nodes(&self) -> &[f32; NODES] {
            &self.v
        }

        #[inline]
        fn blep(t: f32, dt: f32) -> f32 {
            if t < dt {
                let x = t / dt;
                x + x - x * x - 1.0
            } else if t > 1.0 - dt {
                let x = (t - 1.0) / dt;
                x * x + x + x + 1.0
            } else {
                0.0
            }
        }

        #[inline]
        fn tick(&mut self) -> f32 {
            // 1. Shorts: every bend pulls its two nodes towards each other.
            //
            // A node's pull is computed from last sample's voltages, so the total pull on one node must stay
            // below 1 or that node overshoots further every sample and runs away (found by the input-storm
            // audit: one point shorted to several others at once went to infinity, then NaN). A real node tied
            // to many others just sits at their average, which is what capping the total at MAX_PULL gives.
            let n = self.latched_n + self.live_n;
            let bend = |i: usize| if i < self.latched_n { self.latched[i] } else { self.live[i - self.latched_n] };
            let mut load = [0.0f32; NODES];
            for i in 0..n {
                let b = bend(i);
                load[b.a as usize] += b.gain;
                load[b.b as usize] += b.gain;
            }
            let share = |node: u8| if load[node as usize] > MAX_PULL { MAX_PULL / load[node as usize] } else { 1.0 };
            let mut inj = [0.0f32; NODES];
            for i in 0..n {
                let b = bend(i);
                let d = b.gain * (self.v[b.b as usize] - self.v[b.a as usize]);
                inj[b.a as usize] += d * share(b.a);
                inj[b.b as usize] -= d * share(b.b);
            }

            // 2. Control path.
            self.glide += (self.note - self.glide) * 0.0015;
            self.lfo_phase = wrap01(self.lfo_phase + 5.0 / self.sr);
            let lfo = clamp(sin01(self.lfo_phase) + inj[LFO], -1.5, 1.5);
            self.fenv *= libm::expf(-1.0 / (self.decay_s * self.sr));
            let target = if self.gate { 1.0 } else { 0.0 };
            self.aenv += (target - self.aenv) * if self.gate { 0.02 } else { 0.002 };
            let env = clamp(self.fenv + inj[ENV], 0.0, 1.5);
            let pitch_cv = (self.glide - 48.0) / 24.0;
            let pitch = pitch_cv + clamp(inj[PITCH], -1.5, 1.5);
            let freq = clamp(mtof(48.0 + pitch * 24.0) * self.bend, 8.0, 0.45 * self.sr);
            let cut_cv = clamp(inj[CUTOFF], -1.5, 1.5);
            let fc = clamp(
                self.cutoff_hz * pow2(self.env_mod * env * (1.0 + self.accent) + 3.0 * cut_cv),
                20.0,
                0.3 * self.sr,
            );

            // 3. Oscillators.
            let dt = freq / self.sr;
            self.phase = wrap01(self.phase + dt);
            self.sub_phase = wrap01(self.sub_phase + dt * 0.5);
            let saw = 2.0 * self.phase - 1.0 - Self::blep(self.phase, dt) + inj[SAW];
            let sqr_t = wrap01(self.phase + 0.5);
            let sqr = (if self.phase < 0.5 { 1.0 } else { -1.0 }) + Self::blep(self.phase, dt)
                - Self::blep(sqr_t, dt)
                + inj[SQR];
            let sub = sin01(self.sub_phase) + inj[SUB];
            let noise = self.rng.bipolar() + inj[NOISE];

            // 4. Ladder filter. Only SAW and SUB are wired in by default;
            //    SQR and NOISE reach the filter only if you bend them in.
            let fin = clamp(0.7 * saw + 0.35 * sub + inj[FIN] * 1.5, -4.0, 4.0);
            let fb = clamp(4.0 * self.reso * self.s[3] + inj[RESO] * 2.0, -6.0, 6.0);
            let g = 1.0 - libm::expf(-TAU * fc / self.sr);
            let mut x = sat(fin - fb);
            for i in 0..4 {
                self.s[i] = clamp(self.s[i] + g * (x - sat(self.s[i])) + 0.5 * inj[P1 + i], -2.0, 2.0);
                x = self.s[i];
            }
            let out = clamp(self.s[3] * self.aenv * (1.0 + 0.6 * self.accent) * 1.8 + inj[OUT], -3.0, 3.0);

            // 5. Publish node voltages for the next sample's shorts.
            self.v[SAW] = clamp(saw, -RAIL, RAIL);
            self.v[SQR] = clamp(sqr, -RAIL, RAIL);
            self.v[SUB] = clamp(sub, -RAIL, RAIL);
            self.v[NOISE] = clamp(noise, -RAIL, RAIL);
            self.v[FIN] = fin;
            self.v[P1] = self.s[0];
            self.v[P2] = self.s[1];
            self.v[P3] = self.s[2];
            self.v[P4] = self.s[3];
            self.v[RESO] = fb * 0.25;
            self.v[OUT] = out;
            self.v[ENV] = env;
            self.v[LFO] = lfo;
            self.v[PITCH] = pitch_cv;
            self.v[CUTOFF] = self.env_mod * env / 4.0;
            self.v[GND] = 0.0;

            // Belt and braces: if anything above ever went non-finite, drop the state and give silence for
            // this sample, so one bad sample can never stick.
            if !(out.is_finite() && self.v.iter().all(|x| x.is_finite())) {
                self.v = [0.0; NODES];
                self.s = [0.0; 4];
                self.fenv = 0.0;
                self.lfo_phase = 0.0;
                return 0.0;
            }
            sat(out)
        }
    }

    impl RoveSynth for Bent {
        fn note_on(&mut self, note: u8, vel: f32) {
            self.note = note as f32;
            if !self.gate {
                self.glide = self.note; // no slide unless notes overlap
            }
            self.held = note;
            self.gate = true;
            self.fenv = 1.0;
            self.accent = if vel > 0.8 { 1.0 } else { 0.0 };
        }

        fn note_off(&mut self, note: u8) {
            if note == self.held {
                self.gate = false;
            }
        }

        fn set_controls(&mut self, c: &Controls) {
            self.cutoff_hz = 60.0 * pow2((c.joy_x * 0.5 + 0.5) * 6.5);
            self.reso = 0.95 * (c.joy_y * 0.5 + 0.5);

            // Pressed pads, in pad order, are chained pairwise: 2 pads = 1 short, 3 pads = 2, ...
            self.live_n = 0;
            let mut prev: Option<usize> = None;
            for p in 0..16 {
                if c.pads[p] > 0.05 {
                    if let Some(a) = prev {
                        if self.live_n < MAX_BENDS {
                            let g = 0.5 * if c.pads[a] < c.pads[p] { c.pads[a] } else { c.pads[p] };
                            self.live[self.live_n] = Bend { a: a as u8, b: p as u8, gain: g };
                            self.live_n += 1;
                        }
                    }
                    prev = Some(p);
                }
            }
            if c.l1 && !self.l1_prev {
                for i in 0..self.live_n {
                    let b = self.live[i];
                    // The same two points soldered twice is still one wire.
                    let twice = self.latched[..self.latched_n].iter().any(|l| (l.a, l.b) == (b.a, b.b));
                    if !twice && self.latched_n < MAX_BENDS {
                        self.latched[self.latched_n] = b;
                        self.latched_n += 1;
                    }
                }
            }
            self.l1_prev = c.l1;
            if c.r1 {
                self.latched_n = 0;
            }
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            for frame in out.chunks_mut(channels) {
                let y = self.tick();
                for s in frame.iter_mut() {
                    *s = y;
                }
            }
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(BentApp::new(ctx.get(), ctx.get(), ctx.get()))
}
