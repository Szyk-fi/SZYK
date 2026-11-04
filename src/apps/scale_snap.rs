//! Scale Snap: a pitch quantizer. `Scale Snap: In` takes a V/Oct CV (1.0 on the bus = 5 V = 60 semitones, the same
//! convention as every V/Oct jack), `Scale Snap: Out` is that pitch moved to the nearest note of the chosen scale and
//! root. Original design; it stands in for the "Quantizer" of the Rove patch book (docs/PATCH_BOOK.md).
//!
//! * Scale and Root: the 16 scales of `music_scales` and the 12 roots. Chromatic rounds to the nearest semitone.
//! * Transpose: -12..+12 semitones added after the snap.
//! * Mode `Track`: the output follows the input continuously. Mode `Sample`: the output only updates on a rising edge
//!   of `Scale Snap: Sample`, a sample-and-hold quantizer.
//! * A little hysteresis (0.08 semitone) keeps a noisy input that sits between two notes from chattering.
//! * `Scale Snap: Changed` pulses (about 10 ms) each time the output note changes.
//!
//! Input 0 V is middle C (note 60). Audio thread: atomics and locals only.

use crate::app::{App, Input, RowShape};
use crate::apps::kids_kit::{self as kit, Size2};
use crate::audio::AudioProcessor;
use crate::display::FrameBuffer;
use crate::modbus::{GateJack, ModBus, VOCT_SEMITONES_PER_UNIT};
use crate::app::music_scales::{intervals, ROOT_NAMES, SCALE_TYPES};
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::Arc;

pub const NAME: &str = "Scale Snap";
pub const ID: &str = "scale_snap";
pub const OUT: &str = "Scale Snap: Out";
pub const CHANGED: &str = "Scale Snap: Changed";
const TRIG_SECONDS: f32 = 0.010;
const HYSTERESIS: f32 = 0.08;
const LABELS: [&str; 5] = ["Scale", "Root", "Transpose", "Mode", "Output"];

fn in_scale(note: i32, scale: usize, root: usize) -> bool {
    let pc = (note - root as i32).rem_euclid(12);
    intervals(scale).contains(&pc)
}

/// The note of `scale` on `root` nearest to `semis` (a pitch in semitones from C-1... any origin; the scale repeats
/// every 12). A tie goes to the lower note.
pub fn snap(semis: f32, scale: usize, root: usize) -> i32 {
    let base = semis.floor() as i32;
    let lower = (0..=12).map(|d| base - d).find(|n| in_scale(*n, scale, root)).unwrap_or(base);
    let upper = (0..=13).map(|d| base + d).find(|n| *n as f32 >= semis && in_scale(*n, scale, root)).unwrap_or(base + 1);
    if (semis - lower as f32) <= (upper as f32 - semis) { lower } else { upper }
}

struct Params {
    scale: AtomicUsize,
    root: AtomicUsize,
    transpose: AtomicI32,
    sample: AtomicBool,
    /// The output note (MIDI, after transpose) for the screen.
    note: AtomicI32,
    input: AtomicF32,
}

pub struct ScaleSnapApp {
    modbus: Arc<ModBus>,
    params: Arc<Params>,
    input: Arc<AtomicF32>,
    sample: GateJack,
    src: [usize; 2],
    row: usize,
}

impl ScaleSnapApp {
    pub fn new(modbus: Arc<ModBus>) -> Self {
        let input = modbus.register("Scale Snap: In");
        let sample = GateJack::register(&modbus, "Scale Snap: Sample");
        let src = [modbus.declare_source(ID, OUT).expect("room for Scale Snap: Out"), modbus.declare_source(ID, CHANGED).expect("room for Scale Snap: Changed")];
        ScaleSnapApp {
            modbus,
            params: Arc::new(Params { scale: AtomicUsize::new(1), root: AtomicUsize::new(0), transpose: AtomicI32::new(0), sample: AtomicBool::new(false), note: AtomicI32::new(60), input: AtomicF32::new(0.0) }),
            input,
            sample,
            src,
            row: 0,
        }
    }
    fn value(&self, row: usize) -> String {
        let p = &self.params;
        match row {
            0 => SCALE_TYPES[p.scale.load(Ordering::Relaxed) % SCALE_TYPES.len()].0.to_string(),
            1 => ROOT_NAMES[p.root.load(Ordering::Relaxed) % 12].to_string(),
            2 => format!("{:+} st", p.transpose.load(Ordering::Relaxed)),
            3 => (if p.sample.load(Ordering::Relaxed) { "Sample" } else { "Track" }).into(),
            _ => crate::util::note_name(p.note.load(Ordering::Relaxed)),
        }
    }
    fn nudge(&mut self, row: usize, d: i32) {
        let p = &self.params;
        match row {
            0 => p.scale.store((p.scale.load(Ordering::Relaxed) as i32 + d).rem_euclid(SCALE_TYPES.len() as i32) as usize, Ordering::Relaxed),
            1 => p.root.store((p.root.load(Ordering::Relaxed) as i32 + d).rem_euclid(12) as usize, Ordering::Relaxed),
            2 => p.transpose.store((p.transpose.load(Ordering::Relaxed) + d).clamp(-12, 12), Ordering::Relaxed),
            3 => p.sample.store(d > 0, Ordering::Relaxed),
            _ => {}
        }
    }
}

impl App for ScaleSnapApp {
    fn hint(&self) -> String {
        "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} L1 + SELECT RESET".into()
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        (0..5).map(|i| (LABELS[i].to_string(), self.value(i), false)).collect()
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        self.nudge(index, delta);
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let p = &self.params;
        vec![
            RowShape::choice(p.scale.load(Ordering::Relaxed), SCALE_TYPES.len()),
            RowShape::choice(p.root.load(Ordering::Relaxed), 12),
            RowShape::slider(p.transpose.load(Ordering::Relaxed) as f32, -12.0, 12.0),
            RowShape::choice(p.sample.load(Ordering::Relaxed) as usize, 2),
            RowShape::Readout,
        ]
    }
    fn slint_selected(&self) -> usize {
        self.row
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        let p = &self.params;
        let norms = [
            p.scale.load(Ordering::Relaxed) as f32 / (SCALE_TYPES.len() - 1) as f32,
            p.root.load(Ordering::Relaxed) as f32 / 11.0,
            (p.transpose.load(Ordering::Relaxed) + 12) as f32 / 24.0,
            p.sample.load(Ordering::Relaxed) as u8 as f32,
        ];
        (0..4).map(|i| crate::app::Param { label: LABELS[i].into(), value: self.value(i), norm: Some(norms[i]) }).collect()
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        let p = &self.params;
        for s in saved {
            let Some(n) = s.norm.filter(|n| n.is_finite()).map(|n| n.clamp(0.0, 1.0)) else { continue };
            match s.label.as_str() {
                "Scale" => p.scale.store((n * (SCALE_TYPES.len() - 1) as f32).round() as usize, Ordering::Relaxed),
                "Root" => p.root.store((n * 11.0).round() as usize, Ordering::Relaxed),
                "Transpose" => p.transpose.store((n * 24.0).round() as i32 - 12, Ordering::Relaxed),
                "Mode" => p.sample.store(n >= 0.5, Ordering::Relaxed),
                _ => {}
            }
        }
    }
    fn tick(&mut self, input: &Input) {
        if input.navigation_steps != 0 {
            self.row = (self.row as i32 + input.navigation_steps.signum()).clamp(0, 3) as usize;
        }
        if input.knob2 != 0 {
            self.nudge(self.row, input.knob2.signum());
        }
        if input.knob2_press {
            let p = &self.params;
            match self.row {
                0 => p.scale.store(1, Ordering::Relaxed),
                1 => p.root.store(0, Ordering::Relaxed),
                2 => p.transpose.store(0, Ordering::Relaxed),
                _ => p.sample.store(false, Ordering::Relaxed),
            }
        }
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        let bg = kit::rgb(10, 10, 12);
        let panel = kit::rgb(30, 30, 36);
        let ink = kit::rgb(255, 218, 138);
        let dim = kit::rgb(130, 130, 140);
        kit::clear(fb, bg);
        kit::text(fb, NAME, 12, 7, Size2::Medium, kit::WHITE, -1);
        for i in 0..5 {
            let y = 38 + i as i32 * 34;
            kit::round_rect(fb, 8, y, 300, 30, 6, if i == self.row { kit::blend(panel, kit::WHITE, 0.18) } else { panel });
            kit::text(fb, LABELS[i], 16, y + 9, Size2::Small, if i == self.row { kit::WHITE } else { dim }, -1);
            kit::text(fb, &self.value(i), 300, y + 9, Size2::Small, ink, 1);
        }
        let (scale, root) = (self.params.scale.load(Ordering::Relaxed), self.params.root.load(Ordering::Relaxed));
        let out = self.params.note.load(Ordering::Relaxed);
        for k in 0..12i32 {
            let x = 330 + k * 24;
            let on = in_scale(k, scale, root);
            let now = (out - self.params.transpose.load(Ordering::Relaxed)).rem_euclid(12) == k;
            kit::round_rect(fb, x, 60, 20, 60, 4, if now { ink } else if on { kit::blend(panel, kit::WHITE, 0.35) } else { panel });
        }
        kit::text(fb, &format!("IN {:+.2}  OUT {}", self.params.input.get() * VOCT_SEMITONES_PER_UNIT, crate::util::note_name(out)), 330, 140, Size2::Small, dim, -1);
        kit::footer(fb, "V/OCT IN, NOTES OF THE SCALE OUT: PATCH OUT TO ANY V/OCT", panel, dim);
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(SnapProcessor {
            params: Arc::clone(&self.params),
            input: Arc::clone(&self.input),
            sample: self.sample.clone(),
            modbus: Arc::clone(&self.modbus),
            src: self.src,
            held: 60,
            held_in: 0.0,
            changed_blocks: 0,
        }))
    }
}

struct SnapProcessor {
    params: Arc<Params>,
    input: Arc<AtomicF32>,
    sample: GateJack,
    modbus: Arc<ModBus>,
    src: [usize; 2],
    /// The note (before transpose) the output sits on.
    held: i32,
    held_in: f32,
    changed_blocks: u32,
}

impl AudioProcessor for SnapProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let frames = (buffer.len() / channels.max(1)).max(1) as f32;
        let dt = frames / sample_rate.max(1.0);
        let (scale, root) = (self.params.scale.load(Ordering::Relaxed) % SCALE_TYPES.len(), self.params.root.load(Ordering::Relaxed) % 12);
        let edge = self.sample.poll();
        let live = if self.params.sample.load(Ordering::Relaxed) { edge } else { true };
        let x = self.input.get();
        self.params.input.set(x);
        if live {
            let semis = 60.0 + x.clamp(-2.0, 2.0) * VOCT_SEMITONES_PER_UNIT;
            let cand = snap(semis, scale, root);
            // Hysteresis: stay put unless the new note is clearly closer. A held note that left the scale moves at once.
            let keep = cand != self.held && in_scale(self.held, scale, root) && (semis - self.held as f32).abs() - (semis - cand as f32).abs() < HYSTERESIS;
            if !keep && cand != self.held {
                self.held = cand;
                self.changed_blocks = ((TRIG_SECONDS / dt).ceil() as u32).max(2);
            }
            self.held_in = x;
        }
        let out_note = self.held + self.params.transpose.load(Ordering::Relaxed);
        self.params.note.store(out_note, Ordering::Relaxed);
        self.modbus.set_source(self.src[0], ((out_note - 60) as f32 / VOCT_SEMITONES_PER_UNIT).clamp(-1.0, 1.0));
        self.modbus.set_source(self.src[1], if self.changed_blocks > 0 { 1.0 } else { 0.0 });
        self.changed_blocks = self.changed_blocks.saturating_sub(1);
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let modbus: Arc<ModBus> = ctx.get();
    Box::new(ScaleSnapApp::new(modbus))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    #[test]
    fn snap_finds_the_nearest_note_of_every_scale_and_root() {
        // C major: 61 (C#) sits between C and D, 60.5 ties to the lower note; 63 (D#) is nearer D (62) or E (64): tie to lower.
        assert_eq!(snap(60.0, 1, 0), 60);
        assert_eq!(snap(60.4, 1, 0), 60);
        assert_eq!(snap(60.6, 1, 0), 60, "C# is not in C major: 60.6 is nearer C");
        assert_eq!(snap(61.2, 1, 0), 62, "and 61.2 is nearer D");
        assert_eq!(snap(61.0, 1, 0), 60, "a tie goes down");
        assert_eq!(snap(65.9, 1, 0), 65);
        assert_eq!(snap(-5.0, 1, 0), -5, "below zero works (G in C major is -5)");
        // Chromatic rounds.
        for x in [60.2f32, 61.7, 59.51, 48.49] { assert_eq!(snap(x, 0, 0), x.round() as i32); }
        // Every scale and root: the result is always in the scale, and no other scale note is closer.
        for scale in 0..SCALE_TYPES.len() {
            for root in 0..12 {
                for k in 0..240 {
                    let x = 40.0 + k as f32 * 0.1;
                    let n = snap(x, scale, root);
                    assert!(in_scale(n, scale, root), "scale {scale} root {root} x {x} -> {n}");
                    let best = (30..90).filter(|m| in_scale(*m, scale, root)).map(|m| (x - m as f32).abs()).fold(f32::MAX, f32::min);
                    assert!(((x - n as f32).abs() - best).abs() < 1e-4, "scale {scale} root {root} x {x}: {n} is not the nearest");
                }
            }
        }
        // Another root: D major pentatonic 3 -> F# etc.
        assert_eq!(snap(66.0, 6, 2), 66);
        assert_eq!(snap(65.0, 6, 2), 64, "F is not in D major pentatonic (D E F# A B); E is nearer than F#");
    }

    fn rig() -> (ScaleSnapApp, Arc<ModBus>) {
        let modbus = Arc::new(ModBus::new());
        (ScaleSnapApp::new(Arc::clone(&modbus)), modbus)
    }

    fn feed(p: &mut Box<dyn AudioProcessor>, modbus: &ModBus, semis: f32) -> (f32, f32) {
        let input = modbus.index_of("Scale Snap: In").unwrap();
        let mut buf = vec![0.0f32; 1024];
        modbus.get(input).unwrap().set(semis / VOCT_SEMITONES_PER_UNIT);
        p.process(&mut buf, 2, SR);
        (modbus.peek_source(modbus.source_index(OUT).unwrap()) * VOCT_SEMITONES_PER_UNIT, modbus.peek_source(modbus.source_index(CHANGED).unwrap()))
    }

    #[test]
    fn the_output_jack_is_the_snapped_pitch_and_changed_pulses_on_a_new_note() {
        let (mut app, modbus) = rig();
        let mut p = app.audio_processor().unwrap();
        // 1.3 semitones above C: C# is not in C major, D (2) is nearer than C (0).
        let (out, ch) = feed(&mut p, &modbus, 1.3);
        assert!((out - 2.0).abs() < 0.01, "got {out}");
        assert!(ch > 0.5, "a new note pulses Changed");
        assert!(modbus.is_source_live(modbus.source_index(OUT).unwrap()));
    }

    #[test]
    fn track_follows_sample_holds_until_the_edge_transpose_adds_and_hysteresis_stops_chatter() {
        let (mut app, modbus) = rig();
        app.params.scale.store(1, Ordering::Relaxed);
        let mut p = app.audio_processor().unwrap();
        // C major: 3.2 semitones above C snaps to E (4)? D# is not in the scale: 3 is between D (2) and E (4), tie lower;
        // 3.2 is nearer E.
        let (out, ch) = feed(&mut p, &modbus, 3.2);
        assert!((out - 4.0).abs() < 0.01, "got {out}");
        assert!(ch > 0.5, "a new note pulses Changed");
        for _ in 0..8 { feed(&mut p, &modbus, 3.2); }
        assert_eq!(feed(&mut p, &modbus, 3.2).1, 0.0, "and the pulse ends");
        // Chatter: sitting right at the middle between E (4) and D (2) at 3.0 +- 0.03 stays on E.
        for k in 0..20 { let (o, _) = feed(&mut p, &modbus, 3.0 + if k % 2 == 0 { 0.03 } else { -0.03 }); assert!((o - 4.0).abs() < 0.01, "chatter {o}"); }
        // Transpose.
        app.params.transpose.store(7, Ordering::Relaxed);
        let (o, _) = feed(&mut p, &modbus, 3.2);
        assert!((o - 11.0).abs() < 0.01, "E + a fifth, got {o}");
        app.params.transpose.store(0, Ordering::Relaxed);
        // Sample mode: only an edge on Sample takes the input.
        app.params.sample.store(true, Ordering::Relaxed);
        let sample = modbus.index_of("Scale Snap: Sample").unwrap();
        let (o, _) = feed(&mut p, &modbus, 9.1);
        assert!((o - 4.0).abs() < 0.01, "no edge, no change: {o}");
        modbus.get(sample).unwrap().set(1.0);
        let (o, _) = feed(&mut p, &modbus, 9.1);
        assert!((o - 9.0).abs() < 0.01, "an edge takes A (9): {o}");
        modbus.get(sample).unwrap().set(0.0);
        let (o, _) = feed(&mut p, &modbus, 0.0);
        assert!((o - 9.0).abs() < 0.01, "held after the edge: {o}");
    }

    #[test]
    fn rows_shapes_and_screen_follow_the_contract() {
        let (mut app, _) = rig();
        assert!(crate::contract::hint_problems(&app.hint()).is_empty());
        assert_eq!(app.slint_rows().len(), 5);
        assert_eq!(app.slint_row_shapes().len(), 5);
        app.adjust_setting(0, 1);
        assert_eq!(app.value(0), SCALE_TYPES[2].0);
        let mut fb = FrameBuffer::new();
        app.draw(&mut fb);
    }

    #[test]
    fn settings_save_and_come_back_as_a_patch_keeps_them() {
        let (a, _) = rig();
        a.params.scale.store(3, Ordering::Relaxed);
        a.params.root.store(2, Ordering::Relaxed);
        a.params.transpose.store(-5, Ordering::Relaxed);
        a.params.sample.store(true, Ordering::Relaxed);
        let saved = a.instance_params();
        let (mut b, _) = rig();
        b.restore_params(&saved);
        let p = &b.params;
        assert_eq!((p.scale.load(Ordering::Relaxed), p.root.load(Ordering::Relaxed), p.transpose.load(Ordering::Relaxed), p.sample.load(Ordering::Relaxed)), (3, 2, -5, true));
        assert_eq!(b.value(0), "Dorian");
    }

    #[test]
    fn the_audio_path_allocates_nothing() {
        let (mut app, modbus) = rig();
        let mut p = app.audio_processor().unwrap();
        for i in 0..8 { feed(&mut p, &modbus, i as f32); }
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut buf = vec![0.0f32; 1024];
        let input = modbus.index_of("Scale Snap: In").unwrap();
        let ((), n) = crate::apps::studio::tests::alloc_guard::count(|| {
            for i in 0..200 { modbus.get(input).unwrap().set((i % 24) as f32 / 60.0); p.process(&mut buf, 2, SR); }
        });
        assert_eq!(n, 0, "the audio path made {n} allocator calls");
    }
}
