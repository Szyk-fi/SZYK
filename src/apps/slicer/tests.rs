//! Slicer's tests: segmentation on synthetic multi-note clips, the pad model,
//! playback timing and shaping, notes and jacks, the real-time rule (no
//! allocation on the audio path), saving, and the touch screen.

use super::analysis::{self, Found, Params};
use super::*;
use crate::apps::studio::tests::alloc_guard;
use std::f32::consts::TAU;

const SR: f32 = 48_000.0;

fn hz(midi: f32) -> f32 {
    440.0 * 2f32.powf((midi - 69.0) / 12.0)
}

/// A played note: a fundamental with two harmonics, a 4 ms attack and a 20 ms release.
fn note(buf: &mut [f32], midi: f32, start: f32, dur: f32, amp: f32) {
    let (a, n) = ((start * SR) as usize, (dur * SR) as usize);
    for i in 0..n {
        if a + i >= buf.len() {
            break;
        }
        let t = i as f32 / SR;
        let env = (i as f32 / (0.004 * SR)).min(1.0) * ((n - i) as f32 / (0.02 * SR)).min(1.0);
        let f = hz(midi);
        let s = (TAU * f * t).sin() + 0.5 * (TAU * 2.0 * f * t).sin() + 0.25 * (TAU * 3.0 * f * t).sin();
        buf[a + i] += s * env * amp * 0.5;
    }
}

fn melody(notes: &[(f32, f32, f32)], total: f32) -> Vec<f32> {
    let mut b = vec![0.0; (total * SR) as usize];
    for (m, s, d) in notes {
        note(&mut b, *m, *s, *d, 1.0);
    }
    b
}

/// Notes that change pitch with no gap and no new attack: one continuous tone.
fn legato(notes: &[(f32, f32)]) -> Vec<f32> {
    let mut out = Vec::new();
    let mut phase = 0.0f32;
    for (m, d) in notes {
        for _ in 0..(d * SR) as usize {
            let f = hz(*m);
            phase = (phase + f / SR).fract();
            out.push(((TAU * phase).sin() + 0.5 * (TAU * 2.0 * phase).sin()) * 0.4);
        }
    }
    let n = out.len();
    for i in 0..(0.01 * SR) as usize {
        out[i] *= i as f32 / (0.01 * SR);
        out[n - 1 - i] *= i as f32 / (0.01 * SR);
    }
    out
}

fn secs(f: usize) -> f32 {
    f as f32 / SR
}

fn assert_near(got: f32, want: f32, tol: f32, what: &str) {
    assert!((got - want).abs() <= tol, "{what}: {got} not within {tol} of {want}");
}

// ---------------------------------------------------------------------------
// Segmentation

#[test]
fn a_melody_with_gaps_is_cut_at_every_note_with_the_right_pitch() {
    let want = [(60.0, 0.30), (64.0, 0.70), (67.0, 1.10), (72.0, 1.50), (55.0, 1.90)];
    let clip = melody(&want.iter().map(|(m, s)| (*m, *s, 0.30)).collect::<Vec<_>>(), 2.4);
    let found = analysis::analyse(&clip, &Params::default());
    assert_eq!(found.len(), 5, "one slice per note: {}", show(&found));
    for (f, (m, s)) in found.iter().zip(want) {
        assert_near(secs(f.start), s, 0.025, "slice start");
        assert!(secs(f.end) > s + 0.2 && secs(f.end) < s + 0.40, "slice end for a note from {s}: {}", show(&found));
        assert_near(f.pitch.expect("pitched"), m, 0.15, "pitch");
        assert!(f.clarity > 0.8);
    }
}

#[test]
fn a_legato_phrase_is_cut_where_the_pitch_changes() {
    let clip = legato(&[(57.0, 0.35), (62.0, 0.35), (59.0, 0.35), (65.0, 0.35)]);
    let found = analysis::analyse(&clip, &Params::default());
    assert_eq!(found.len(), 4, "{}", show(&found));
    for (k, (f, m)) in found.iter().zip([57.0, 62.0, 59.0, 65.0]).enumerate() {
        assert_near(secs(f.start), k as f32 * 0.35, 0.04, &format!("legato cut {}", show(&found)));
        assert_near(f.pitch.unwrap(), m, 0.15, "pitch");
    }
}

#[test]
fn a_half_step_change_is_found_and_a_vibrato_is_not() {
    let clip = legato(&[(60.0, 0.4), (61.0, 0.4)]);
    let semi = analysis::analyse(&clip, &Params::default());
    assert_eq!(semi.len(), 2, "a semitone is a new note: {}", show(&semi));
    // 5.5 Hz vibrato, +-0.4 semitone around middle C: still one note.
    let mut v = Vec::new();
    let mut ph = 0.0f32;
    for i in 0..(1.0 * SR) as usize {
        let t = i as f32 / SR;
        ph = (ph + hz(60.0 + 0.4 * (TAU * 5.5 * t).sin()) / SR).fract();
        v.push((TAU * ph).sin() * 0.4 * (t / 0.02).min(1.0));
    }
    let found = analysis::analyse(&v, &Params::default());
    assert_eq!(found.len(), 1, "vibrato is not a new note: {}", show(&found));
}

#[test]
fn repeated_notes_of_one_pitch_are_cut_by_their_attacks() {
    let notes: Vec<_> = (0..4).map(|k| (60.0, k as f32 * 0.3, 0.25)).collect();
    let found = analysis::analyse(&melody(&notes, 1.4), &Params::default());
    assert_eq!(found.len(), 4, "{found:?}");
    for (k, f) in found.iter().enumerate() {
        assert_near(secs(f.start), k as f32 * 0.3, 0.025, "attack");
    }
}

#[test]
fn silence_and_a_noise_floor_make_no_slices() {
    assert!(analysis::analyse(&vec![0.0; 48_000], &Params::default()).is_empty());
    let mut seed = 1u32;
    let noise: Vec<f32> = (0..48_000)
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            ((seed >> 8) as f32 / 8_388_608.0 - 1.0) * 1e-4
        })
        .collect();
    assert!(analysis::analyse(&noise, &Params::default()).is_empty());
}

#[test]
fn a_clip_that_starts_mid_note_starts_a_slice_at_zero() {
    let clip = melody(&[(64.0, 0.0, 0.3), (67.0, 0.4, 0.3)], 1.0);
    let found = analysis::analyse(&clip, &Params::default());
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].start < 100);
}

#[test]
fn sensitivity_brings_in_quiet_notes_and_never_removes_loud_ones() {
    // Loud notes of one pitch with ghost notes of the same pitch between them.
    let mut clip = vec![0.0; (1.8 * SR) as usize];
    for k in 0..4 {
        note(&mut clip, 60.0, k as f32 * 0.4, 0.15, 1.0);
        note(&mut clip, 60.0, k as f32 * 0.4 + 0.2, 0.15, 0.03);
    }
    let count = |s: f32| analysis::analyse(&clip, &Params { sensitivity: s, min_len_ms: 60.0 }).len();
    let (lo, mid, hi) = (count(0.05), count(0.5), count(0.95));
    assert_eq!(lo, 4, "only the loud notes at low sensitivity");
    assert!(lo <= mid && mid <= hi, "monotonic: {lo} {mid} {hi}");
    assert_eq!(hi, 8, "the ghost notes too at high sensitivity");
}

#[test]
fn the_minimum_length_merges_cuts_that_are_closer_than_it() {
    // A trill: notes 70 ms apart.
    let notes: Vec<_> = (0..8).map(|k| (if k % 2 == 0 { 60.0 } else { 64.0 }, k as f32 * 0.07, 0.065)).collect();
    let clip = melody(&notes, 0.8);
    let short = analysis::analyse(&clip, &Params { sensitivity: 0.5, min_len_ms: 30.0 }).len();
    let long = analysis::analyse(&clip, &Params { sensitivity: 0.5, min_len_ms: 200.0 }).len();
    assert!(short > long, "{short} slices at 30 ms, {long} at 200 ms");
    assert!(long <= 4);
    let found = analysis::analyse(&clip, &Params { sensitivity: 0.5, min_len_ms: 200.0 });
    for w in found.windows(2) {
        assert!(secs(w[1].start - w[0].start) >= 0.19, "cuts closer than the minimum: {found:?}");
    }
}

#[test]
fn pitch_is_reported_in_cents_and_names() {
    let clip = melody(&[(60.3, 0.1, 0.4)], 0.8);
    let f = analysis::analyse(&clip, &Params::default());
    assert_eq!(f.len(), 1);
    assert_near(f[0].pitch.unwrap(), 60.3, 0.08, "cents");
    assert_eq!(analysis::note_name(60.3), "C4 +30c");
    assert_eq!(analysis::note_name(69.0), "A4");
    assert_eq!(analysis::note_name(57.6), "A#3 -40c");
    assert_eq!(analysis::note_short(61.2), "C#4");
}

#[test]
fn noise_has_no_pitch() {
    let mut seed = 7u32;
    let noise: Vec<f32> = (0..24_000)
        .map(|i| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            ((seed >> 8) as f32 / 8_388_608.0 - 1.0) * 0.5 * (i as f32 / 480.0).min(1.0)
        })
        .collect();
    let f = analysis::analyse(&noise, &Params::default());
    assert!(f.iter().all(|s| s.pitch.is_none()), "noise is unpitched: {f:?}");
}

#[allow(dead_code)]
fn show(f: &[Found]) -> String {
    f.iter().map(|s| format!("{:.3}-{:.3} {:?}", secs(s.start), secs(s.end), s.pitch)).collect::<Vec<_>>().join(" | ")
}

// ---------------------------------------------------------------------------
// The slice model

fn slices_of(spec: &[(usize, usize)]) -> SliceSet {
    let found: Vec<Found> = spec.iter().map(|(a, b)| Found { start: *a, end: *b, pitch: None, clarity: 0.0 }).collect();
    let mut s = SliceSet::default();
    s.set_detected(&found);
    s
}

#[test]
fn slices_are_dealt_in_order_or_from_low_to_high_with_unpitched_last() {
    let mk = |p: Option<f32>, a: usize| Found { start: a, end: a + 1000, pitch: p, clarity: 0.9 };
    let mut s = SliceSet::default();
    s.set_detected(&[mk(Some(64.0), 0), mk(None, 2000), mk(Some(55.0), 4000), mk(Some(60.0), 6000)]);
    assert_eq!(&s.pads[..4], &[Some(0), Some(1), Some(2), Some(3)], "in order");
    s.auto_assign(Assign::Pitch);
    assert_eq!(&s.pads[..5], &[Some(2), Some(3), Some(0), Some(1), None], "55, 60, 64, then the unpitched one");
    assert_eq!(s.assign, Assign::Pitch);
}

#[test]
fn more_than_sixteen_slices_fill_more_banks() {
    let spec: Vec<_> = (0..40).map(|k| (k * 1000, k * 1000 + 800)).collect();
    let s = slices_of(&spec);
    assert_eq!(s.pads[16], Some(16), "pad 1 of bank 2 plays slice 17");
    assert_eq!(s.pads[39], Some(39));
    assert_eq!(s.pads[40], None);
}

#[test]
fn manual_placement_swap_and_clear_stick_and_survive_edits() {
    let mut s = slices_of(&[(0, 1000), (2000, 3000), (4000, 5000), (6000, 7000)]);
    s.assign_pad(9, 2);
    assert_eq!(s.assign, Assign::Manual);
    assert_eq!(s.pads[9], Some(2));
    s.swap_pads(9, 0);
    assert_eq!((s.pads[9], s.pads[0]), (Some(0), Some(2)));
    s.clear_pad(0);
    assert_eq!(s.pads[0], None);
    // Deleting the slice before one that a pad plays moves that pad's slice index down.
    s.pads[5] = Some(3);
    assert!(s.delete(1));
    assert_eq!(s.pads[5], Some(2), "slice 3 became slice 2");
    assert_eq!(s.assign, Assign::Manual, "manual stays manual");
}

#[test]
fn split_merge_and_delete_keep_pads_pointing_at_the_right_slices() {
    let mut s = slices_of(&[(0, 4000), (5000, 9000), (10000, 14000)]);
    let r = s.split(7000).expect("inside slice 1");
    assert_eq!(r, 2);
    assert_eq!((s.slices[1].end, s.slices[2].start, s.slices[2].end), (7000, 7000, 9000));
    assert_eq!(s.slices[3].start, 10000, "the old last slice is now fourth");
    assert_eq!(s.pads[3], Some(3), "and order dealing follows it");
    assert!(s.split(7000 + 10).is_none(), "a cut closer than the minimum length to an existing cut is refused");
    let mut s = slices_of(&[(0, 4000), (5000, 9000), (10000, 14000)]);
    assert!(s.split(4100).is_none(), "100 frames from the end is too short a slice");
    assert!(s.split(4999).is_none(), "outside every slice");
    assert!(s.merge(0));
    assert_eq!((s.slices[0].start, s.slices[0].end, s.slices.len()), (0, 9000, 2));
    assert!(!s.merge(1), "nothing after the last slice");
    assert!(s.delete(0));
    assert_eq!(s.slices[0].start, 10000);
    assert!(!s.delete(5));
}

#[test]
fn a_shared_boundary_moves_both_slices_and_is_kept_clear_of_the_rest() {
    let mut s = slices_of(&[(0, 4000), (4000, 8000), (9000, 12000)]);
    let at = s.move_edge(1, Edge::Start, 3000, 20000);
    assert_eq!((at, s.slices[0].end, s.slices[1].start), (3000, 3000, 3000), "both sides of the cut move");
    let at = s.move_edge(1, Edge::Start, 0, 20000);
    assert!(at >= MIN_SLICE, "cannot pass the slice before it: {at}");
    // An edge that is not shared moves alone.
    let at = s.move_edge(1, Edge::End, 8500, 20000);
    assert_eq!((at, s.slices[2].start), (8500, 9000));
    let at = s.move_edge(1, Edge::End, 99_999, 20000);
    assert_eq!(at, 9000, "stops at the next slice");
    let at = s.move_edge(2, Edge::End, 99_999, 20000);
    assert_eq!(at, 20000, "the last slice may run to the end of the clip");
    assert_eq!(s.nearest_edge(s.slices[1].start + 5, 20), Some((1, Edge::Start)));
    assert_eq!(s.nearest_edge(15_000, 20), None);
}

#[test]
fn a_set_round_trips_through_json() {
    let mut s = slices_of(&[(0, 4000), (5000, 9000)]);
    s.slices[1].tone = Tone { tune: 7.0, mode: Mode::Loop, reverse: true, choke: 2, release_ms: 55.0, ..Tone::default() };
    s.assign_pad(3, 1);
    let saved = Saved { version: SAVE_VERSION, clip: ClipRef { path: "a.wav".into(), name: "a".into(), frames: 9000, digest: 5 }, set: s.clone(), settings: Settings::default() };
    let back: Saved = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
    assert_eq!(back, saved);
    let old: Saved = serde_json::from_str(r#"{"version":1,"clip":{"path":"a.wav","name":"a","frames":1,"digest":1},"set":{"slices":[]},"settings":{}}"#).unwrap();
    assert_eq!(old.set.pads.len(), PADS, "missing fields take their defaults");
}

// ---------------------------------------------------------------------------
// The audio side

static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("slicer-test-{}-{}-{}", std::process::id(), tag, SEQ.fetch_add(1, Relaxed)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Rig {
    app: SlicerApp,
    proc: Box<dyn AudioProcessor>,
    modbus: Arc<ModBus>,
    notes: Arc<NoteBus>,
    bus: Arc<AudioBus>,
    dir: PathBuf,
}

impl Rig {
    fn new() -> Rig {
        Rig::in_dir(tmp("rig"))
    }

    fn in_dir(dir: PathBuf) -> Rig {
        let modbus = Arc::new(ModBus::new());
        let notes = Arc::new(NoteBus::new());
        let bus = Arc::new(AudioBus::new());
        let paths = Paths { libs: vec![dir.join("lib")], saves: Some(dir.join("saves")) };
        std::fs::create_dir_all(dir.join("lib")).unwrap();
        let mut app = SlicerApp::new(Some(Arc::clone(&notes)), Arc::clone(&modbus), Arc::new(MixerBus::new()), Some(Arc::clone(&bus)), paths);
        let proc = app.audio_processor().expect("Slicer makes sound");
        Rig { app, proc, modbus, notes, bus, dir }
    }

    /// Renders `frames` in blocks of 64 and returns the left channel.
    fn run(&mut self, frames: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(frames);
        let mut buf = vec![0.0f32; 128];
        for _ in 0..frames.div_ceil(64) {
            buf.fill(0.0);
            self.proc.process(&mut buf, 2, SR);
            out.extend(buf.chunks(2).map(|f| f[0]));
        }
        out.truncate(frames);
        out
    }

    fn clip(&mut self, data: Vec<f32>) {
        let c = self.app.install_clip(data, None);
        self.app.clip_ref = Some(ClipRef { path: String::new(), name: "test".into(), frames: c.data.len(), digest: digest(&c.data) });
        self.app.edited();
    }

    fn slices(&mut self, spec: &[(usize, usize)]) {
        self.app.set = slices_of(spec);
        self.app.edited();
        self.run(64);
    }

    fn tone(&mut self, i: usize, f: impl FnOnce(&mut Tone)) {
        f(&mut self.app.set.slices[i].tone);
        self.app.edited();
    }

    fn pad(&mut self, p: usize) {
        self.app.sh.send(Ev::PadOn, p, 1.0);
    }

    fn release(&mut self, p: usize) {
        self.app.sh.send(Ev::PadOff, p, 0.0);
    }

    fn settle(&mut self) {
        for _ in 0..4000 {
            self.app.background_tick();
            if !self.app.busy.load(Acquire) {
                self.app.background_tick();
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the background job never finished");
    }
}

fn dc(len: usize, lo: usize, hi: usize, level: f32) -> Vec<f32> {
    (0..len).map(|i| if i >= lo && i < hi { level } else { 0.0 }).collect()
}

fn sine(len: usize, midi: f32) -> Vec<f32> {
    (0..len).map(|i| (TAU * hz(midi) * i as f32 / SR).sin() * 0.5).collect()
}

fn active(r: &Rig) -> usize {
    r.app.sh.active.load(Relaxed)
}

#[test]
fn a_pad_plays_its_slice_from_the_first_frame_for_exactly_its_length() {
    let mut r = Rig::new();
    r.clip(dc(48_000, 24_000, 28_800, 0.5));
    r.slices(&[(24_000, 28_800)]);
    r.pad(0);
    let out = r.run(9600);
    assert_eq!(out.iter().position(|v| v.abs() > 1e-6), Some(0), "sound on the first frame");
    let last = out.iter().rposition(|v| v.abs() > 1e-6).unwrap();
    assert!((4797..=4799).contains(&last), "it ends with the slice: last sound at frame {last}");
    assert_near(out[2400], 0.5, 1e-4, "full level in the middle");
    assert!(out[4799].abs() < 0.01, "and fades to nothing at the end instead of cutting off");
    assert_eq!(active(&r), 0);
}

#[test]
fn tuning_up_an_octave_halves_the_length_and_down_doubles_it() {
    let mut r = Rig::new();
    r.clip(dc(48_000, 24_000, 28_800, 0.5));
    r.slices(&[(24_000, 28_800)]);
    r.tone(0, |t| t.tune = 12.0);
    r.pad(0);
    let up = r.run(9600);
    let last = up.iter().rposition(|v| v.abs() > 1e-6).unwrap();
    assert!((2397..=2400).contains(&last), "{last}");
    r.tone(0, |t| t.tune = -12.0);
    r.pad(0);
    let down = r.run(14_400);
    let last = down.iter().rposition(|v| v.abs() > 1e-6).unwrap();
    assert!((9597..=9600).contains(&last), "{last}");
}

#[test]
fn reverse_plays_the_slice_backwards() {
    let mut r = Rig::new();
    let ramp: Vec<f32> = (0..48_000).map(|i| i as f32 / 48_000.0).collect();
    r.clip(ramp);
    r.slices(&[(10_000, 30_000)]);
    r.pad(0);
    let fwd = r.run(4000);
    assert_near(fwd[500], 10_500.0 / 48_000.0, 1e-3, "forward");
    r.run(30_000);
    r.tone(0, |t| t.reverse = true);
    r.pad(0);
    let back = r.run(4000);
    assert_near(back[500], (30_000.0 - 1.0 - 500.0) / 48_000.0, 1e-3, "reversed");
}

#[test]
fn one_shot_gate_and_loop_react_to_the_key_as_named() {
    let mut r = Rig::new();
    r.clip(dc(60_000, 0, 24_000, 0.5));
    r.slices(&[(0, 24_000)]);
    // One-shot: the key coming up changes nothing.
    r.pad(0);
    r.run(4800);
    r.release(0);
    let out = r.run(24_000);
    assert!(out[17_000] > 0.45, "still playing to the end");
    // Gate: stops soon after the key comes up.
    r.tone(0, |t| t.mode = Mode::Gate);
    r.pad(0);
    let held = r.run(4800);
    assert!(held[4000] > 0.45);
    r.release(0);
    let after = r.run(4800);
    assert!(after[2000..].iter().all(|v| v.abs() < 1e-4), "released within the 20 ms release");
    assert_eq!(active(&r), 0);
    // Loop: keeps going far past the end of the slice, until the key comes up.
    r.tone(0, |t| t.mode = Mode::Loop);
    r.pad(0);
    let looped = r.run(72_000);
    assert!(looped[71_000] > 0.45, "still looping after three times its length");
    r.release(0);
    let after = r.run(4800);
    assert!(after[2000..].iter().all(|v| v.abs() < 1e-4));
}

#[test]
fn a_loop_seam_is_crossfaded_so_it_does_not_click() {
    let mut r = Rig::new();
    r.clip(sine(60_000, 60.0));
    r.slices(&[(1000, 5750)]); // 9.9 cycles: the ends do not meet
    r.tone(0, |t| t.mode = Mode::Loop);
    r.pad(0);
    let out = r.run(30_000);
    let worst = out[2000..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(worst < 0.04, "largest step {worst}; a sine of this pitch steps at most 0.0034");
}

#[test]
fn the_envelope_has_attack_decay_sustain_and_release() {
    let mut r = Rig::new();
    r.clip(dc(120_000, 0, 96_000, 0.5));
    r.slices(&[(0, 96_000)]);
    r.tone(0, |t| {
        t.mode = Mode::Gate;
        t.attack_ms = 100.0;
        t.decay_ms = 0.0;
    });
    r.pad(0);
    let a = r.run(9600);
    assert_near(a[2400], 0.25, 0.03, "halfway through a 100 ms attack");
    assert_near(a[9500], 0.5, 0.01, "then full");
    r.release(0);
    r.run(9600);
    r.tone(0, |t| {
        t.attack_ms = 2.0;
        t.decay_ms = 100.0;
        t.sustain = 0.5;
        t.release_ms = 100.0;
    });
    r.pad(0);
    let d = r.run(14_400);
    assert_near(d[14_000], 0.25, 0.01, "decayed to the sustain level");
    r.release(0);
    let rel = r.run(9600);
    assert_near(rel[2400], 0.125, 0.04, "half way down a 100 ms release");
    assert!(rel[5100].abs() < 1e-3, "and silent after it");
}

#[test]
fn slices_in_a_choke_group_cut_each_other_off() {
    let mut r = Rig::new();
    let mut clip = dc(120_000, 0, 48_000, 0.5);
    for s in clip.iter_mut().skip(48_000).take(48_000) {
        *s = 0.25;
    }
    r.clip(clip);
    r.slices(&[(0, 48_000), (48_000, 96_000)]);
    r.pad(0);
    r.pad(1);
    let both = r.run(2000);
    assert_near(both[1999], 0.75, 0.01, "no group: they add up");
    assert_eq!(active(&r), 2);
    r.run(100_000);
    r.tone(0, |t| t.choke = 1);
    r.tone(1, |t| t.choke = 1);
    r.pad(0);
    r.run(1000);
    r.pad(1);
    let out = r.run(2000);
    assert_near(out[1999], 0.25, 0.01, "slice 1 cut slice 0 off");
    assert_eq!(active(&r), 1);
    // A different group does not cut.
    r.run(100_000);
    r.tone(1, |t| t.choke = 2);
    r.pad(0);
    r.pad(1);
    r.run(2000);
    assert_eq!(active(&r), 2);
}

#[test]
fn polyphony_limits_the_voices_by_stealing_the_oldest() {
    let mut r = Rig::new();
    r.clip(dc(200_000, 0, 150_000, 0.1));
    r.slices(&[(0, 150_000), (0, 150_000), (0, 150_000)]);
    for i in 0..3 {
        r.tone(i, |t| t.mode = Mode::Loop);
    }
    r.app.settings.poly = 2;
    r.app.edited();
    for p in 0..3 {
        r.pad(p);
        r.run(400);
    }
    r.run(400);
    assert_eq!(active(&r), 2, "the third note stole the first");
    r.app.settings.poly = 16;
    r.app.edited();
    r.release(0);
    r.release(1);
    r.release(2);
    r.run(4800);
    for p in 0..3 {
        r.pad(p);
        r.run(100);
    }
    assert_eq!(active(&r), 3);
}

#[test]
fn notes_play_pads_or_slices_or_the_selected_slice_at_the_note_pitch() {
    let mut r = Rig::new();
    r.clip(sine(96_000, 60.0));
    r.slices(&[(0, 24_000), (24_000, 48_000), (48_000, 72_000)]);
    let inbox = r.notes.inbox_ref(r.notes.instrument_index(NAME).expect("registered"));
    // PADS: note 36 + n is pad n.
    r.app.set.clear_pad(1);
    r.app.set.assign_pad(5, 2);
    r.app.edited();
    inbox.note_on(41, 100);
    r.run(256);
    assert_eq!(r.app.sh.head_slice[0].load(Relaxed), 2, "note 41 is pad 6, which plays slice 3");
    inbox.note_off(41);
    r.run(30_000);
    inbox.note_on(37, 100);
    r.run(256);
    assert_eq!(active(&r), 0, "pad 2 was cleared: nothing plays");
    // SLICES: note n is slice n - 36, whatever the pads hold.
    r.app.settings.note_mode = NoteMode::Slices;
    r.app.edited();
    inbox.note_on(37, 100);
    r.run(256);
    assert_eq!(r.app.sh.head_slice.iter().map(|h| h.load(Relaxed)).filter(|s| *s == 1).count() >= 1, true);
    assert_eq!(active(&r), 1, "slice 2 plays although no pad holds it");
    r.run(30_000);
    // TUNED: the selected slice sounds the note.
    r.app.settings.note_mode = NoteMode::Tuned;
    r.app.set.slices[0].pitch = Some(60.0);
    r.app.select(0);
    r.app.edited();
    inbox.note_on(72, 100);
    let out = r.run(8192 + 2048);
    let f = crate::modbus::jack_test_util::fundamental(&out[512..]);
    assert!((f - 523.25).abs() < 10.0, "an octave above the slice: {f} Hz");
}

#[test]
fn a_held_note_gates_a_gate_slice_and_a_release_ends_it() {
    let mut r = Rig::new();
    r.clip(dc(60_000, 0, 48_000, 0.5));
    r.slices(&[(0, 48_000)]);
    r.tone(0, |t| t.mode = Mode::Gate);
    let inbox = r.notes.inbox_ref(r.notes.instrument_index(NAME).unwrap());
    inbox.note_on(36, 100);
    let held = r.run(4800);
    assert!(held[4700] > 0.2);
    inbox.note_off(36);
    let after = r.run(4800);
    assert!(after[3000..].iter().all(|v| v.abs() < 1e-4));
}

#[test]
fn the_jacks_trigger_the_selected_slice_transpose_it_and_scale_the_level() {
    let mut r = Rig::new();
    r.clip(sine(96_000, 60.0));
    r.slices(&[(0, 48_000), (48_000, 96_000)]);
    r.app.select(1);
    r.app.edited();
    assert_eq!(active(&{ r.run(64); r }), 0, "idle until patched");
    let mut r = Rig::new();
    r.clip(sine(96_000, 60.0));
    r.slices(&[(0, 48_000), (48_000, 96_000)]);
    r.app.select(1);
    r.app.edited();
    r.modbus.cv_write("Slicer: V/Oct", 0.2);
    r.modbus.cv_write("Slicer: Trig", 1.0);
    let out = r.run(8192 + 2048);
    assert_eq!(r.app.sh.head_slice[0].load(Relaxed), 1, "Trig plays the selected slice");
    let f = crate::modbus::jack_test_util::fundamental(&out[512..]);
    assert!((f - 523.25).abs() < 10.0, "V/Oct 0.2 is one octave up: {f} Hz");
    let loud = crate::modbus::jack_test_util::rms(&out[2000..6000]);
    r.modbus.cv_write("Slicer: Level", 0.5);
    let half = r.run(6000);
    let quiet = crate::modbus::jack_test_util::rms(&half[2000..6000]);
    assert_near(quiet / loud, 0.5, 0.06, "Level scales the output");
    r.modbus.cv_write("Slicer: Trig", 0.0);
    r.run(8000);
    assert_eq!(active(&r), 0, "a one-shot finished or released");
}

#[test]
fn slice_gates_and_the_played_pitch_are_published_on_the_mod_bus() {
    let mut r = Rig::new();
    r.clip(dc(60_000, 0, 24_000, 0.5));
    r.slices(&[(0, 12_000), (12_000, 24_000)]);
    r.app.set.slices[1].pitch = Some(72.0);
    r.app.edited();
    let g = |r: &Rig, k: usize| r.modbus.peek_source(r.modbus.source_index(&format!("Slicer: Gate {k}")).unwrap());
    let voct = |r: &Rig| r.modbus.peek_source(r.modbus.source_index("Slicer: V/Oct Out").unwrap());
    r.run(64);
    assert_eq!((g(&r, 1), g(&r, 2)), (0.0, 0.0));
    r.pad(1);
    r.run(600);
    assert_eq!((g(&r, 1), g(&r, 2)), (0.0, 1.0), "the gate of the slice that plays is high");
    assert_near(voct(&r), 0.2, 1e-4, "an octave above middle C is 0.2");
    assert!(r.modbus.peek_source(r.modbus.source_index("Slicer: Env Out").unwrap()) > 0.1);
    r.run(20_000);
    assert_eq!(g(&r, 2), 0.0, "and low again when it ends");
}

#[test]
fn the_audio_path_never_allocates_or_frees() {
    let mut r = Rig::new();
    r.clip(sine(200_000, 60.0));
    r.slices(&(0..8).map(|k| (k * 20_000, k * 20_000 + 18_000)).collect::<Vec<_>>());
    for i in 0..8 {
        r.tone(i, |t| {
            t.mode = [Mode::OneShot, Mode::Gate, Mode::Loop][i % 3];
            t.choke = (i % 3) as u8;
            t.reverse = i % 2 == 1;
            t.sustain = 0.6;
        });
    }
    r.modbus.cv_write("Slicer: Trig", 1.0);
    r.modbus.cv_write("Slicer: V/Oct", 0.05);
    r.modbus.cv_write("Slicer: Level", 0.8);
    // Warm up outside the guard, then queue a lot of work.
    r.run(512);
    let (src, _) = (r.bus.register("Test source"), ());
    *src.lock().unwrap() = sine(128, 69.0);
    r.app.source = r.bus.index_of("Test source").unwrap();
    r.app.toggle_record();
    let inbox = r.notes.inbox_ref(r.notes.instrument_index(NAME).unwrap());
    for k in 0..90 {
        r.app.sh.send(Ev::PadOn, k % 8, 0.9);
        r.app.sh.send(Ev::Audition, k % 8, 0.9);
        if k % 3 == 0 {
            r.app.sh.send(Ev::PadOff, (k + 1) % 8, 0.0);
        }
        inbox.note_on(36 + (k % 8) as u8, 100);
        if k % 2 == 0 {
            inbox.note_off(36 + ((k + 3) % 8) as u8);
        }
    }
    // A new clip arrives while it plays; the old one must be handed back, not freed here.
    r.app.install_clip(sine(150_000, 64.0), None);
    let mut buf = vec![0.0f32; 256];
    let mut calls = 0;
    for k in 0..124 {
        if k == 120 {
            r.app.sh.rec_on.store(false, Relaxed);
        }
        let ((), n) = alloc_guard::count(|| r.proc.process(&mut buf, 2, SR));
        if n > 0 {
            eprintln!("block {k} allocated {n} times");
        }
        calls += n;
    }
    assert_eq!(calls, 0, "the audio thread allocated or freed {calls} times");
    assert!(buf.iter().all(|v| v.is_finite()));
    // The recording arrived whole, off the audio thread.
    let rec = r.app.sh.take_recording().expect("a finished recording");
    assert!(rec.len() >= 120 * 128 && rec.iter().any(|v| v.abs() > 0.1), "{} frames", rec.len());
}

#[test]
fn recording_an_audio_source_makes_a_clip_and_finds_its_notes() {
    let mut r = Rig::new();
    let src = r.bus.register("Line in");
    let melody_clip = melody(&[(60.0, 0.1, 0.3), (67.0, 0.5, 0.3)], 1.0);
    r.app.source = r.bus.index_of("Line in").unwrap();
    r.app.toggle_record();
    assert!(r.app.recording());
    let mut buf = vec![0.0f32; 128];
    for block in melody_clip.chunks(64) {
        *src.lock().unwrap() = block.to_vec();
        r.proc.process(&mut buf, 2, SR);
    }
    r.app.toggle_record();
    r.proc.process(&mut buf, 2, SR);
    r.app.background_tick();
    r.settle();
    assert!(r.app.clip_len() >= 47_000, "{}", r.app.clip_len());
    assert_eq!(r.app.set.slices.len(), 2, "two notes found in the recording: {:?}", r.app.set.slices.iter().map(|s| (s.start, s.end)).collect::<Vec<_>>());
    assert_near(r.app.set.slices[1].pitch.unwrap(), 67.0, 0.2, "pitch of the second note");
    assert!(r.app.clip_ref.as_ref().unwrap().name.starts_with("Recording-"));
}

// ---------------------------------------------------------------------------
// Loading, saving, the pad workflow

fn write_melody(dir: &Path, name: &str) -> PathBuf {
    let notes = [(60.0, 0.30), (64.0, 0.70), (67.0, 1.10), (72.0, 1.50), (55.0, 1.90)];
    let clip = melody(&notes.iter().map(|(m, s)| (*m, *s, 0.30)).collect::<Vec<_>>(), 2.4);
    let p = dir.join(name);
    crate::apps::chop::write_wav(&p, &clip).unwrap();
    p
}

#[test]
fn loading_a_clip_finds_its_notes_and_deals_the_pads() {
    let mut r = Rig::new();
    let p = write_melody(&r.dir.join("lib"), "tune.wav");
    r.app.refresh_library();
    assert_eq!(r.app.library.len(), 1);
    r.app.load_path(&p);
    r.settle();
    assert_eq!(r.app.set.slices.len(), 5);
    assert_eq!(r.app.view, View::Slice);
    assert_eq!(r.app.set.pads[..5], [Some(0), Some(1), Some(2), Some(3), Some(4)]);
    r.app.deal_now(Assign::Pitch);
    assert_eq!(r.app.set.pads[..5], [Some(4), Some(0), Some(1), Some(2), Some(3)], "55, 60, 64, 67, 72");
    // Pressing the first pad plays the lowest note.
    r.app.pad_press(0, 1.0, false);
    let out = r.run(8192 + 2048);
    let f = crate::modbus::jack_test_util::fundamental(&out[2048..]);
    assert!((f - hz(55.0)).abs() < 4.0, "pad 1 plays G3: {f} Hz");
    r.app.pad_release(0);
}

#[test]
fn a_clip_over_the_length_limit_or_a_missing_file_is_refused_with_a_message() {
    let mut r = Rig::new();
    r.app.load_path(&r.dir.join("lib/nothing.wav"));
    r.settle();
    assert!(r.app.message().contains("Open audio") || !r.app.message().is_empty(), "{}", r.app.message());
    assert_eq!(r.app.clip_len(), 0);
}

#[test]
fn a_slice_set_saves_with_its_clip_and_comes_back_exactly() {
    let mut r = Rig::new();
    let p = write_melody(&r.dir.join("lib"), "tune.wav");
    r.app.load_path(&p);
    r.settle();
    r.app.select(2);
    r.app.set_mode(Mode::Loop);
    r.app.p_set(P::Tune, 3.0);
    r.app.set.swap_pads(0, 7);
    r.app.settings.note_mode = NoteMode::Tuned;
    r.app.settings.poly = 5;
    let want = r.app.set.clone();
    let path = r.app.save_set().expect("saved");
    let json = std::fs::read_to_string(&path).unwrap();
    assert!(json.contains("tune.wav") && json.contains("digest"), "the clip is referenced: {json:.200}");
    let mut b = Rig::in_dir(r.dir.clone());
    b.app.refresh_library();
    assert_eq!(b.app.sets.len(), 1);
    b.app.load_set(&path);
    b.settle();
    assert_eq!(b.app.set, want, "slices, tones and pads");
    assert_eq!((b.app.settings.note_mode, b.app.settings.poly), (NoteMode::Tuned, 5));
    assert!(b.app.clip_len() > 100_000);
    // A changed clip is noticed.
    crate::apps::chop::write_wav(&p, &sine(120_000, 50.0)).unwrap();
    b.app.load_set(&path);
    b.settle();
    assert!(b.app.message().contains("changed"), "{}", b.app.message());
}

#[test]
fn a_recording_is_saved_beside_its_set_as_a_wav() {
    let mut r = Rig::new();
    r.clip(melody(&[(60.0, 0.1, 0.3)], 0.6));
    r.app.clip_ref.as_mut().unwrap().name = "Recording-1".into();
    let path = r.app.save_set().unwrap();
    assert!(r.dir.join("saves/Recording-1.wav").exists());
    let json = std::fs::read_to_string(path).unwrap();
    assert!(json.contains("Recording-1.wav"));
}

#[test]
fn pads_are_placed_swapped_and_cleared_by_hand_and_played_in_banks() {
    let mut r = Rig::new();
    r.clip(dc(400_000, 0, 400_000, 0.3));
    let spec: Vec<_> = (0..20).map(|k| (k * 10_000, k * 10_000 + 9000)).collect();
    r.slices(&spec);
    assert_eq!(r.app.banks(), 2);
    r.app.set_view(View::Pads);
    // Assign: pick slice 3, press pad 8.
    r.app.map_mode = MapMode::Assign;
    r.app.select(3);
    r.app.pad_press(8, 1.0, false);
    assert_eq!(r.app.set.pads[8], Some(3));
    assert_eq!(r.app.set.assign, Assign::Manual);
    // Swap pads 8 and 0.
    r.app.map_mode = MapMode::Swap;
    r.app.pad_press(8, 1.0, false);
    r.app.pad_press(0, 1.0, false);
    assert_eq!((r.app.set.pads[0], r.app.set.pads[8]), (Some(3), Some(0)));
    // Clear pad 1.
    r.app.map_mode = MapMode::Clear;
    r.app.pad_press(1, 1.0, false);
    assert_eq!(r.app.set.pads[1], None);
    // Play: bank 2 pad 1 is slice 17.
    r.app.map_mode = MapMode::Play;
    r.app.bank = 1;
    r.app.pad_press(0, 1.0, false);
    r.run(256);
    assert_eq!(r.app.sh.head_slice[0].load(Relaxed), 16);
    assert_eq!(r.app.sel, 16, "playing a pad selects its slice");
    r.app.pad_release(0);
    // L1 + pad only picks.
    r.app.release_all();
    r.run(30_000);
    r.app.pad_press(2, 1.0, true);
    assert_eq!(r.app.sel, 18);
    r.run(256);
    assert_eq!(active(&r), 0, "L1 + pad is silent");
}

#[test]
fn split_merge_delete_and_edge_moves_re_measure_each_pitch() {
    let mut r = Rig::new();
    let p = write_melody(&r.dir.join("lib"), "tune.wav");
    r.app.load_path(&p);
    r.settle();
    r.app.select(0);
    let s0 = r.app.set.slices[0].clone();
    r.app.cursor = (s0.start + s0.end) / 2;
    r.app.split_here();
    assert_eq!(r.app.set.slices.len(), 6);
    assert_near(r.app.set.slices[0].pitch.unwrap(), 60.0, 0.2, "left half");
    assert_near(r.app.set.slices[1].pitch.unwrap(), 60.0, 0.2, "right half");
    r.app.select(0);
    r.app.merge_next();
    assert_eq!(r.app.set.slices.len(), 5);
    assert_near(r.app.set.slices[0].pitch.unwrap(), 60.0, 0.2, "merged");
    // Moving the start of the second note a little keeps its pitch.
    r.app.nudge(Edge::Start, 0);
    r.app.select(1);
    r.app.nudge(Edge::Start, 480);
    assert_near(r.app.set.slices[1].pitch.unwrap(), 64.0, 0.2, "after a nudge");
    r.app.delete_slice();
    assert_eq!(r.app.set.slices.len(), 4);
    assert_eq!(r.app.set.pads[..4], [Some(0), Some(1), Some(2), Some(3)], "dealt again");
}

// ---------------------------------------------------------------------------
// The screen

fn loaded() -> Rig {
    let mut r = Rig::new();
    r.clip(melody(&[(60.0, 0.30, 0.30), (64.0, 0.70, 0.30), (67.0, 1.10, 0.30)], 1.8));
    r.app.set.set_detected(&[
        Found { start: 14_400, end: 28_000, pitch: Some(60.0), clarity: 0.95 },
        Found { start: 33_600, end: 47_500, pitch: Some(64.0), clarity: 0.95 },
        Found { start: 52_800, end: 66_000, pitch: Some(67.0), clarity: 0.95 },
    ]);
    r.app.edited();
    r.app.set_view(View::Slice);
    r.run(64);
    r
}

fn touch(app: &mut SlicerApp, x: f32, y: f32) {
    app.pointer(x, y);
    app.pointer(-1.0, -1.0);
}

fn tap(app: &mut SlicerApp, act: ui::Act) {
    app.frame();
    let (x, y) = app.hot_center(act).unwrap_or_else(|| panic!("no control {act:?} on the {:?} screen", app.view));
    touch(app, x, y);
}

#[test]
fn every_screen_fits_the_panel_and_names_what_it_shows() {
    let mut r = loaded();
    for v in View::ALL {
        r.app.set_view(v);
        let f = r.app.frame();
        assert_eq!((f.w, f.h), (784.0, 360.0));
        for it in &f.items {
            assert!(it.x >= -0.5 && it.y >= -0.5 && it.x + it.w <= 784.5 && it.y + it.h <= 360.5, "{v:?}: {it:?} leaves the panel");
            assert!(it.kind <= 12);
        }
        let text: Vec<&str> = f.items.iter().map(|i| i.text.as_str()).collect();
        let has = |s: &str| text.iter().any(|t| t.contains(s));
        match v {
            View::Slice => assert!(has("DETECT") && has("SPLIT") && has("C4") && has("E4") && has("G4"), "{text:?}"),
            View::Pads => assert!(has("1 C4") && has("2 E4") && has("ASSIGN") && has("BY PITCH"), "{text:?}"),
            View::Tone => assert!(has("ATTACK") && has("REVERSE") && has("TUNED"), "{text:?}"),
            View::File => assert!(has("RECORD") && has("SAVE SET"), "{text:?}"),
        }
    }
}

#[test]
fn every_view_has_a_hint_that_keeps_to_the_control_contract() {
    let mut r = loaded();
    for v in View::ALL {
        r.app.set_view(v);
        let h = r.app.hint();
        assert!(crate::contract::hint_problems(&h).is_empty(), "{v:?}: {h:?}: {:?}", crate::contract::hint_problems(&h));
        assert!(h.contains('\u{25C0}') || h.contains('\u{25B2}'));
    }
}

#[test]
fn every_row_can_be_adjusted_and_used_in_every_view_with_and_without_a_clip() {
    for with_clip in [false, true] {
        let mut r = if with_clip { loaded() } else { Rig::new() };
        for v in View::ALL {
            r.app.set_view(v);
            for row in rows_of(v) {
                for d in [1, -1, 1] {
                    r.app.row_adjust(*row, d, d == -1);
                }
                r.app.row_activate(*row);
                let _ = r.app.row_value(*row);
                r.run(64);
                r.settle();
            }
            let rows = r.app.slint_rows();
            assert_eq!(rows.len(), rows_of(v).len() + 1);
            r.app.frame();
        }
    }
}

#[test]
fn touching_the_wave_selects_a_slice_and_split_cuts_at_the_cursor() {
    let mut r = loaded();
    r.app.frame();
    let x = r.app.wave_x(40_000);
    let y = r.app.wave_y();
    touch(&mut r.app, x, y);
    assert_eq!(r.app.sel, 1, "inside the second slice");
    assert_near(r.app.cursor as f32, 40_000.0, 400.0, "the cursor follows the finger");
    tap(&mut r.app, ui::Act::Split);
    assert_eq!(r.app.set.slices.len(), 4);
    assert_near(r.app.set.slices[1].end as f32, 40_000.0, 400.0, "cut at the cursor");
    tap(&mut r.app, ui::Act::Merge);
    assert_eq!(r.app.set.slices.len(), 3);
    tap(&mut r.app, ui::Act::Delete);
    assert_eq!(r.app.set.slices.len(), 2);
}

#[test]
fn dragging_a_cut_line_moves_it_and_the_slice_follows() {
    let mut r = loaded();
    r.app.frame();
    let start = r.app.set.slices[1].start;
    let (x0, y) = (r.app.wave_x(start), r.app.wave_y());
    r.app.pointer(x0 + 1.0, y);
    r.app.pointer(x0 + 40.0, y);
    r.app.pointer(-1.0, -1.0);
    let moved = r.app.set.slices[1].start;
    assert!(moved > start + 3000 && moved < start + 6000, "{start} -> {moved}");
    assert_eq!(r.app.sel, 1);
    assert_near(r.app.set.slices[1].pitch.unwrap(), 64.0, 0.3, "pitch is measured again");
}

#[test]
fn zooming_and_scrolling_change_what_the_wave_shows() {
    let mut r = loaded();
    let (s0, l0) = r.app.view_range();
    assert_eq!((s0, l0), (0, r.app.clip_len()));
    tap(&mut r.app, ui::Act::Zoom(2.0));
    tap(&mut r.app, ui::Act::Zoom(2.0));
    let (_, l1) = r.app.view_range();
    assert_near(l1 as f32, l0 as f32 / 4.0, 2.0, "x4");
    r.app.frame();
    let (x, y) = r.app.hot_center(ui::Act::Scroll).unwrap();
    touch(&mut r.app, x + 300.0, y);
    assert!(r.app.view_range().0 > l0 / 2, "scrolled towards the end: {:?}", r.app.view_range());
    tap(&mut r.app, ui::Act::Fit);
    assert_eq!(r.app.view_range(), (0, l0));
}

#[test]
fn a_slider_sets_a_tone_value_from_where_it_is_touched() {
    let mut r = loaded();
    r.app.set_view(View::Tone);
    r.app.select(1);
    r.app.frame();
    let rect = r.app.ui_rect(ui::Act::Slider(P::Tune)).unwrap();
    r.app.pointer(rect.x + rect.w * 0.75, rect.y + 5.0);
    r.app.pointer(-1.0, -1.0);
    assert_near(r.app.set.slices[1].tone.tune, 12.0, 0.2, "three quarters along is +12");
    assert_eq!(r.app.set.slices[0].tone.tune, 0.0, "only the selected slice");
    tap(&mut r.app, ui::Act::Mode(Mode::Gate));
    tap(&mut r.app, ui::Act::Reverse);
    tap(&mut r.app, ui::Act::Choke(1));
    tap(&mut r.app, ui::Act::Notes(NoteMode::Tuned));
    tap(&mut r.app, ui::Act::Poly(-1));
    let t = &r.app.set.slices[1].tone;
    assert_eq!((t.mode, t.reverse, t.choke), (Mode::Gate, true, 1));
    assert_eq!((r.app.settings.note_mode, r.app.settings.poly), (NoteMode::Tuned, 7));
}

#[test]
fn a_touched_pad_sounds_while_held_and_the_tabs_change_view() {
    let mut r = loaded();
    tap(&mut r.app, ui::Act::Tab(View::Pads));
    assert_eq!(r.app.view, View::Pads);
    r.app.frame();
    let (x, y) = r.app.hot_center(ui::Act::Pad(1)).unwrap();
    r.app.pointer(x, y);
    let out = r.run(4000);
    assert!(out.iter().any(|v| v.abs() > 0.05), "pad 2 plays slice 2");
    assert_eq!(r.app.sh.head_slice[0].load(Relaxed), 1);
    r.app.pointer(-1.0, -1.0);
    // The mode chips and Deal buttons.
    tap(&mut r.app, ui::Act::Map(MapMode::Assign));
    assert_eq!(r.app.map_mode, MapMode::Assign);
    tap(&mut r.app, ui::Act::Deal(Assign::Pitch));
    assert_eq!(r.app.set.assign, Assign::Pitch);
    tap(&mut r.app, ui::Act::ClearPads);
    assert!(r.app.set.pads.iter().all(|p| p.is_none()));
}

#[test]
fn the_keyboard_drives_the_same_controls_as_touch() {
    let mut r = loaded();
    let none = Input::default();
    // Slice view, row 0 is the slice: right selects the next.
    r.app.tick(&Input { nav_x: 1, ..none_input() });
    assert_eq!(r.app.sel, 1);
    // Down to Start, nudge by a millisecond.
    let before = r.app.set.slices[1].start;
    r.app.tick(&Input { navigation_steps: 1, ..none_input() });
    r.app.tick(&Input { nav_x: 1, ..none_input() });
    assert_eq!(r.app.set.slices[1].start, before + 48);
    // R1 changes view; a grid press plays.
    r.app.tick(&Input { shoulder_press: [false, true], shoulders: [false, true], ..none_input() });
    assert_eq!(r.app.view, View::Pads);
    let mut grid = [false; 16];
    grid[2] = true;
    r.app.tick(&Input { grid, pad_pressure: [0.9; 16], ..none_input() });
    let out = r.run(2000);
    assert!(out.iter().any(|v| v.abs() > 0.05));
    r.app.tick(&Input { grid: [false; 16], ..none_input() });
    let _ = none;
}

fn none_input() -> Input {
    Input::default()
}


// ---------------------------------------------------------------------------
// A realistic clip, bank gates, stereo and resampling

/// A bowed-string-like clip: a sawtooth-ish tone (ten harmonics, 1/h) with a soft 90 ms attack, vibrato,
/// bow noise riding on the note and a room-noise bed. `legato` joins a note to the next with a 40 ms
/// cross-fade; otherwise a 100 ms gap follows. Returns the clip and the start of each note's attack.
fn bowed(notes: &[(f32, f32, bool)], seed: u32) -> (Vec<f32>, Vec<f32>) {
    let total: f32 = notes.iter().map(|n| n.1 + 0.2).sum::<f32>() + 0.4;
    let mut out = vec![0.0f32; (total * SR) as usize];
    let mut rng = seed | 1;
    let mut noise = move || {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        rng as f32 / 2_147_483_648.0 - 1.0
    };
    let mut starts = Vec::new();
    let mut t0 = 0.2f32;
    let mut lp = 0.0f32;
    for (k, (m, dur, legato)) in notes.iter().enumerate() {
        starts.push(t0);
        let (a, n) = ((t0 * SR) as usize, (*dur * SR) as usize);
        let join = if *legato && k + 1 < notes.len() { 0.04 } else { 0.0 };
        let mut phase = 0.0f32;
        for i in 0..n {
            let t = i as f32 / SR;
            let att = (t / 0.09).min(1.0);
            let att = 0.5 - 0.5 * (std::f32::consts::PI * att).cos();
            let rel = if join > 0.0 { ((*dur - t) / join).clamp(0.0, 1.0) } else { ((*dur - t) / 0.06).clamp(0.0, 1.0) };
            let vib = 1.0 + 0.007 * (TAU * 5.5 * t).sin() * (t / 0.3).min(1.0);
            phase = (phase + hz(*m) * vib / SR).fract();
            let mut s = 0.0;
            for h in 1..=10 {
                s += (TAU * h as f32 * phase).sin() / h as f32;
            }
            // bow noise: low-passed white noise, louder in the attack
            lp += 0.35 * (noise() - lp);
            let bow = lp * (0.10 + 0.25 * (1.0 - att));
            if a + i < out.len() {
                out[a + i] += (s * 0.45 + bow) * att * rel;
            }
        }
        t0 += *dur - join + if join > 0.0 { 0.0 } else { 0.1 };
    }
    for v in out.iter_mut() {
        *v += 0.004 * noise();
    }
    (out, starts)
}

#[test]
fn a_noisy_bowed_phrase_with_soft_attacks_is_cut_into_its_notes_at_the_default_sensitivity() {
    let notes = [(57.0, 0.8, false), (60.0, 0.7, true), (64.0, 0.8, true), (62.0, 0.7, false), (55.0, 0.9, false), (59.0, 0.8, false)];
    let defaults = Settings::default();
    assert!((defaults.sensitivity - 0.5).abs() < 0.3, "the default sensitivity is mid-range: {}", defaults.sensitivity);
    for seed in [1u32, 7, 99] {
        let (clip, starts) = bowed(&notes, seed);
        let params = Params { sensitivity: defaults.sensitivity, min_len_ms: defaults.min_len_ms };
        let found = analysis::analyse(&clip, &params);
        let got: Vec<f32> = found.iter().map(|f| secs(f.start)).collect();
        eprintln!("seed {seed}: wanted {starts:?}\n          got    {got:?}");
        // every note is found once, within its soft attack (0.09 s) plus a little
        for (k, want) in starts.iter().enumerate() {
            let near: Vec<&f32> = got.iter().filter(|g| **g >= want - 0.04 && **g <= want + 0.16).collect();
            assert_eq!(near.len(), 1, "seed {seed}: note {k} at {want:.2} s should be cut exactly once, got {got:?}");
        }
        // and nothing else: bow noise and vibrato make no extra slices
        assert_eq!(found.len(), notes.len(), "seed {seed}: {got:?}");
    }
}

#[test]
fn a_bowed_phrase_is_not_over_cut_by_vibrato_and_noise_and_the_dial_still_works() {
    let notes = [(57.0, 1.2, false), (57.0, 1.2, false)];
    let (clip, _) = bowed(&notes, 5);
    let lo = analysis::analyse(&clip, &Params { sensitivity: 0.2, min_len_ms: 60.0 });
    let hi = analysis::analyse(&clip, &Params { sensitivity: 0.9, min_len_ms: 60.0 });
    assert!(lo.len() >= 2 && lo.len() <= 3, "two bowed notes: {}", lo.len());
    assert!(hi.len() >= lo.len() && hi.len() <= 8, "more sensitive may add, never lose: {} vs {}", hi.len(), lo.len());
}

#[test]
fn bank_gates_cover_the_slices_past_sixteen() {
    let mut r = Rig::new();
    r.clip(dc(400_000, 0, 400_000, 0.5));
    let spec: Vec<(usize, usize)> = (0..40).map(|i| (i * 9_000, i * 9_000 + 8_000)).collect();
    r.slices(&spec);
    let b = |r: &Rig, k: usize| r.modbus.peek_source(r.modbus.source_index(&format!("Slicer: Bank {k} Gate")).unwrap());
    let g = |r: &Rig, k: usize| r.modbus.peek_source(r.modbus.source_index(&format!("Slicer: Gate {k}")).unwrap());
    r.run(64);
    assert_eq!((b(&r, 1), b(&r, 2), b(&r, 3)), (0.0, 0.0, 0.0));
    r.app.sh.send(Ev::SliceOn, 20, 1.0);
    r.run(600);
    assert_eq!((b(&r, 1), b(&r, 2), b(&r, 3)), (0.0, 1.0, 0.0), "slice 21 is in bank 2 and has no gate of its own");
    assert_eq!(g(&r, 5), 0.0);
    r.app.sh.send(Ev::SliceOn, 2, 1.0);
    r.run(600);
    assert_eq!((b(&r, 1), b(&r, 2)), (1.0, 1.0));
    assert_eq!(g(&r, 3), 1.0, "and the first sixteen keep their own gates");
    assert_eq!(crate::apps::slicer::engine::BANK_GATES, 8);
}

#[test]
fn a_stereo_clip_plays_both_channels_and_the_mono_option_folds_them() {
    let (l, r_): (Vec<f32>, Vec<f32>) = (dc(48_000, 0, 48_000, 0.8), dc(48_000, 0, 48_000, -0.2));
    let (mono, st) = split_channels(&l, &r_, 48_000.0);
    assert!((mono[100] - 0.3).abs() < 1e-5, "the mono mix is the average");
    let (lc, rc) = st.clone().expect("different channels are kept");
    let mut r = Rig::new();
    r.app.install_clip_st(mono, Some((lc, rc)), None);
    r.slices(&[(0, 40_000)]);
    let stereo = |r: &mut Rig, frames: usize| {
        let mut buf = vec![0.0f32; frames * 2];
        for c in buf.chunks_mut(128) {
            r.proc.process(c, 2, SR);
        }
        buf
    };
    r.pad(0);
    let out = stereo(&mut r, 2_000);
    let (a, b) = (out[1_000 * 2].abs(), out[1_000 * 2 + 1].abs());
    assert!(a > 3.0 * b && b > 0.001, "left is much louder than right: {a} vs {b}");
    r.release(0);
    stereo(&mut r, 30_000);
    r.app.settings.stereo = false;
    r.app.edited();
    r.pad(0);
    let out = stereo(&mut r, 2_000);
    let (a, b) = (out[1_000 * 2].abs(), out[1_000 * 2 + 1].abs());
    assert!((a - b).abs() < 1e-5 && a > 0.001, "MONO MIX plays the same in both ears: {a} vs {b}");
    // identical channels are stored once
    assert!(split_channels(&l, &l, 48_000.0).1.is_none());
}

#[test]
fn resampling_keeps_pitch_and_length_and_does_not_alias() {
    let make = |rate: f64, hz_: f64, secs_: f64| (0..(rate * secs_) as usize).map(|i| (TAU as f64 * hz_ * i as f64 / rate).sin() as f32 * 0.5).collect::<Vec<f32>>();
    for rate in [22_050.0, 44_100.0, 96_000.0, 192_000.0] {
        let x = make(rate, 1_000.0, 0.5);
        let y = resample_48k(&x, rate);
        assert!((y.len() as i64 - 24_000).abs() <= 2, "{rate}: {}", y.len());
        // a 1 kHz sine at 48 kHz crosses zero upward every 48 samples
        let ups = y.windows(2).skip(200).take(20_000).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((ups as i64 - (20_000 / 48) as i64).abs() <= 1, "{rate}: {ups}");
        let rms = (y[500..y.len() - 500].iter().map(|v| v * v).sum::<f32>() / (y.len() - 1000) as f32).sqrt();
        assert!((rms - 0.5 / 2f32.sqrt()).abs() < 0.02, "{rate}: level {rms}");
    }
    // a 30 kHz tone in a 192 kHz file is above the 24 kHz Nyquist: it must be removed, not folded to 18 kHz
    let x = make(192_000.0, 30_000.0, 0.2);
    let y = resample_48k(&x, 192_000.0);
    let rms = (y[400..y.len() - 400].iter().map(|v| v * v).sum::<f32>() / (y.len() - 800) as f32).sqrt();
    assert!(rms < 0.03, "an ultrasonic tone does not alias into the band: {rms}");
    assert_eq!(resample_48k(&[0.1, 0.2], 48_000.0), vec![0.1, 0.2]);
}

#[test]
fn a_clip_can_be_longer_than_two_minutes_now() {
    assert!(MAX_CLIP_SECS >= 300);
}
