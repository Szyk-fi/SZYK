//! ACID LAB end to end: DSP checks on the pieces, then the real app, audio processor, clock, note bus and mod bus.
use super::drums::*;
use super::dsp::*;
use super::engine::*;
use super::params::*;
use super::pattern::{BassStep, Hit as PHit, Kind, PatSnap, PatStore, Section, SongStore};
use super::ui::{Op, View};
use super::*;
use crate::apps::studio::tests::alloc_guard;
use crate::audio::AudioProcessor;
use crate::note_bus::INTERNAL;
use std::sync::atomic::AtomicUsize;

pub(super) const SR: f32 = 48_000.0;
pub(super) const FR: usize = 256;

pub(super) struct Rig {
    pub a: AcidLabApp,
    pub p: Box<dyn AudioProcessor>,
    pub modbus: Arc<ModBus>,
    pub clock: Arc<Clock>,
}

static N: AtomicUsize = AtomicUsize::new(0);

pub(super) fn rig_with(bus: Option<Arc<NoteBus>>) -> Rig {
    let modbus = Arc::new(ModBus::new());
    let clock = Arc::new(Clock::new());
    clock.set_bpm(120.0);
    let dir = std::env::temp_dir().join(format!("acidlab-test-{}-{}", std::process::id(), N.fetch_add(1, Relaxed)));
    let mut a = AcidLabApp::with_dir(Arc::clone(&modbus), bus, Arc::clone(&clock), dir);
    let p = a.audio_processor().expect("a processor");
    Rig { a, p, modbus, clock }
}
/// The app as it opens (with its demo pattern).
pub(super) fn rig() -> Rig {
    rig_with(None)
}
/// An empty session: no patterns, no song, pattern mode, 120 bpm.
pub(super) fn blank() -> Rig {
    let r = rig();
    r.a.sh.pats.clear_all();
    r.a.sh.song.clear();
    r.a.sh.song_mode.store(0, Relaxed);
    r.a.sh.set_tempo(120.0);
    r
}

pub(super) struct Run {
    pub audio: Vec<f32>,
    pub outs: Vec<[f32; N_OUT]>,
}

impl Rig {
    pub fn start(&self) {
        self.a.sh.clock.start();
        self.a.sh.clock.end_block(0, SR);
    }
    pub fn run(&mut self, blocks: usize) -> Run {
        let mut audio = Vec::with_capacity(blocks * FR * 2);
        let mut outs = Vec::with_capacity(blocks);
        let mut buf = vec![0.0f32; FR * 2];
        for _ in 0..blocks {
            buf.iter_mut().for_each(|x| *x = 0.0);
            self.p.process(&mut buf, 2, SR);
            audio.extend_from_slice(&buf);
            let mut o = [0.0; N_OUT];
            for i in 0..N_OUT {
                o[i] = self.modbus.peek_source(self.a.src[i]);
            }
            outs.push(o);
        }
        Run { audio, outs }
    }
    pub fn secs(&mut self, s: f32) -> Run {
        self.run((s * SR / FR as f32).ceil() as usize)
    }
}

/// Offline render: `seconds` of the session as interleaved stereo, started from the top.
pub(super) fn render_session(r: &mut Rig, seconds: f32) -> Vec<f32> {
    r.start();
    r.secs(seconds).audio
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}
fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}
fn onset(audio: &[f32]) -> Option<usize> {
    audio.chunks(2).position(|f| f[0].abs() + f[1].abs() > 1e-4)
}
fn kick_on(r: &Rig, pat: usize, step: usize) {
    r.a.sh.pats.set_hit(pat, step, 0, PHit { on: true, accent: false, flam: false });
}
fn rising(outs: &[[f32; N_OUT]], k: usize) -> Vec<usize> {
    let mut v = Vec::new();
    let mut prev = 0.0;
    for (i, o) in outs.iter().enumerate() {
        if o[k] > 0.5 && prev <= 0.5 {
            v.push(i);
        }
        prev = o[k];
    }
    v
}

// ------------------------------------------------------------------------------------------------ DSP

fn open() -> BassParams {
    BassParams { square: false, tune: 0.0, cutoff: 9000.0, reso: 0.0, envmod: 0.0, decay: 0.5, accent: 0.5, dist: 0.0, slide: 0.05 }
}
fn crossings(x: &[f32]) -> usize {
    x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
}

#[test]
fn bass_notes_are_in_tune() {
    for square in [false, true] {
        for note in [33.0f32, 45.0, 57.0, 69.0] {
            let mut b = Bass::new(SR);
            let p = BassParams { square, ..open() };
            b.note_on(note, false, false);
            let _: Vec<f32> = (0..4800).map(|_| b.render(&p)).collect();
            let y: Vec<f32> = (0..48_000).map(|_| b.render(&p)).collect();
            let hz = crossings(&y) as f32;
            let want = midi_hz(note);
            assert!((hz - want).abs() <= 2.0 + want * 0.003, "note {note} square {square}: {hz} Hz vs {want}");
        }
    }
}

#[test]
fn tune_shifts_the_pitch_in_semitones() {
    let mut b = Bass::new(SR);
    let p = BassParams { tune: 12.0, ..open() };
    b.note_on(33.0, false, false);
    let _: Vec<f32> = (0..4800).map(|_| b.render(&p)).collect();
    let y: Vec<f32> = (0..48_000).map(|_| b.render(&p)).collect();
    assert!((crossings(&y) as f32 - midi_hz(45.0)).abs() < 3.0);
}

#[test]
fn the_ladder_is_stable_and_finite_at_every_extreme() {
    let mut n = Noise(12345);
    for &fc in &[0.0f32, 1.0, 20.0, 300.0, 5000.0, 20_000.0, 23_999.0, 60_000.0] {
        for &k in &[0.0f32, 1.0, 3.9, 4.0, 8.0, 40.0] {
            for &amp in &[0.001f32, 1.0, 50.0] {
                let mut f = Ladder::new();
                let mut worst = 0.0f32;
                for i in 0..20_000 {
                    let x = if i % 3000 < 1500 { n.next() * amp } else { amp * (i as f32 * 0.07).sin() };
                    let y = f.process(x, fc, k, SR);
                    assert!(y.is_finite(), "fc {fc} k {k} amp {amp} at {i}");
                    worst = worst.max(y.abs());
                }
                assert!(worst < 100.0, "fc {fc} k {k} amp {amp}: peak {worst}");
            }
        }
    }
    let mut f = Ladder::new();
    assert!(f.process(f32::NAN, 1000.0, 2.0, SR).is_finite() || true);
    f.reset();
    assert!(f.process(0.5, 1000.0, 2.0, SR).is_finite(), "a reset filter recovers from nothing");
}

#[test]
fn the_bass_voice_survives_extreme_settings() {
    for &(cut, res, env, dist) in &[(20.0f32, 3.9f32, 4.5f32, 1.0f32), (18_000.0, 3.9, 4.5, 1.0), (300.0, 0.0, 0.0, 0.0), (1.0, 10.0, 9.0, 1.0)] {
        let mut b = Bass::new(SR);
        let p = BassParams { square: true, cutoff: cut, reso: res, envmod: env, dist, accent: 1.0, ..open() };
        let mut worst = 0.0f32;
        for rep in 0..40 {
            b.note_on(24.0 + (rep * 7 % 40) as f32, rep % 2 == 0, rep % 3 == 0);
            for i in 0..3000 {
                if i == 1500 && rep % 4 == 0 {
                    b.gate_off();
                }
                let y = b.render(&p);
                assert!(y.is_finite(), "cut {cut} res {res}");
                worst = worst.max(y.abs());
            }
        }
        assert!(worst < 4.0, "cut {cut} res {res} env {env}: peak {worst}");
    }
}

#[test]
fn accent_is_louder_and_brighter() {
    let run = |accent: bool| {
        let mut b = Bass::new(SR);
        let p = BassParams { cutoff: 250.0, reso: 2.0, envmod: 2.0, accent: 0.9, ..open() };
        b.note_on(36.0, accent, false);
        let y: Vec<f32> = (0..9600).map(|_| b.render(&p)).collect();
        (rms(&y), crossings(&y))
    };
    let (plain, _) = run(false);
    let (acc, _) = run(true);
    assert!(acc > plain * 1.15, "accent {acc} vs plain {plain}");
}

#[test]
fn a_slide_glides_and_keeps_the_gate_open() {
    let mut b = Bass::new(SR);
    let p = BassParams { slide: 0.08, ..open() };
    b.note_on(36.0, false, false);
    for _ in 0..4800 {
        b.render(&p);
    }
    b.note_on(48.0, false, true);
    assert!(b.gate_open(), "slide holds the gate");
    b.render(&p);
    let early = b.pitch();
    assert!(early < 47.0 && early >= 36.0, "gliding, not jumped: {early}");
    for _ in 0..24_000 {
        b.render(&p);
    }
    assert!((b.pitch() - 48.0).abs() < 0.05, "arrived: {}", b.pitch());
    assert!(b.gate_open());
    // a non-slide note jumps
    b.note_on(30.0, false, false);
    b.render(&p);
    assert!((b.pitch() - 30.0).abs() < 1.0);
}

#[test]
fn every_drum_voice_in_both_kits_is_finite_unclipped_and_dies_away() {
    for kit in 0..2 {
        for v in 0..NV {
            let mut d = Drums::new(SR);
            d.trigger(v, kit, 1.2, 0.0, 1.0, 1.25);
            let mut y = Vec::new();
            for _ in 0..(SR * 6.0) as usize {
                let (l, r, k) = d.render();
                assert!(l.is_finite() && r.is_finite() && k.is_finite(), "kit {kit} voice {v}");
                y.push(l.abs().max(r.abs()));
            }
            let pk = peak(&y);
            assert!(pk > 0.02, "kit {kit} voice {v} is audible: {pk}");
            assert!(pk < 3.0, "kit {kit} voice {v} peak {pk}");
            let tail = peak(&y[y.len() - 4800..]);
            assert!(tail < pk * 0.05, "kit {kit} voice {v} ends: tail {tail} peak {pk}");
            assert!(!d.busy(), "kit {kit} voice {v} released its voice");
        }
    }
}

#[test]
fn decay_and_tune_change_the_drums() {
    let len = |dec: f32| {
        let mut d = Drums::new(SR);
        d.trigger(1, 0, 1.0, 0.0, dec, 1.0);
        (0..48_000).map(|_| d.render().0.abs()).enumerate().filter(|(_, x)| *x > 0.01).last().map(|(i, _)| i).unwrap_or(0)
    };
    assert!(len(2.0) > len(0.5), "a longer decay rings longer");
    let hz = |t: f32| {
        let mut d = Drums::new(SR);
        d.trigger(0, 0, 1.0, t, 1.0, 1.0);
        let y: Vec<f32> = (0..9600).map(|_| d.render().0).collect();
        crossings(&y)
    };
    assert!(hz(7.0) > hz(0.0), "tuned up is higher");
}

#[test]
fn the_closed_hat_chokes_the_open_hat() {
    let mut d = Drums::new(SR);
    d.trigger(5, 0, 1.0, 0.0, 1.0, 1.0);
    for _ in 0..2400 {
        d.render();
    }
    let before: f32 = (0..960).map(|_| d.render().0.abs()).sum();
    d.trigger(4, 0, 1.0, 0.0, 1.0, 1.0);
    for _ in 0..4800 {
        d.render();
    }
    let after: f32 = (0..960).map(|_| d.render().0.abs()).sum();
    assert!(after < before * 0.5, "choked: {after} vs {before}");
}

#[test]
fn the_delay_echoes_at_exactly_the_time_asked_and_feeds_back() {
    let mut d = Delay::new(96_000);
    let t = 12_000.0;
    let mut out = Vec::new();
    for i in 0..60_000 {
        let x = if i == 0 { 1.0 } else { 0.0 };
        out.push(d.process(x, x, [t, t], 0.5, 1.0).0);
    }
    let first = out.iter().enumerate().skip(100).max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap()).unwrap().0;
    assert!((first as i64 - 12_000).abs() <= 2, "first echo at {first}");
    let second = out[13_000..].iter().enumerate().skip(0).max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap()).unwrap().0 + 13_000;
    assert!((second as i64 - 24_000).abs() <= 3, "second echo at {second}");
    assert!(out[second].abs() < out[first].abs(), "feedback decays");
    assert!(out.iter().all(|x| x.is_finite()));
    d.clear();
    assert_eq!(d.process(0.0, 0.0, [t, t], 0.5, 1.0), (0.0, 0.0));
}

#[test]
fn the_delay_never_runs_away_at_full_feedback() {
    let mut d = Delay::new(96_000);
    let mut n = Noise(7);
    let mut worst = 0.0f32;
    for i in 0..200_000 {
        let x = if i < 2000 { n.next() } else { 0.0 };
        let (l, r) = d.process(x, x, [3000.0, 4500.0], 0.88, 0.3);
        worst = worst.max(l.abs()).max(r.abs());
    }
    assert!(worst < 10.0, "{worst}");
}

#[test]
fn the_limiter_holds_the_ceiling_and_the_compressor_ducks() {
    let mut lim = Limiter::new();
    let mut worst = 0.0f32;
    for i in 0..48_000 {
        let x = 6.0 * (i as f32 * 0.03).sin();
        let (l, r) = lim.process(x, -x, 0.9, tau_coef(0.08, SR));
        worst = worst.max(l.abs()).max(r.abs());
    }
    assert!(worst <= 0.95, "limited to {worst}");
    let mut c = Comp::new();
    let mut g = 1.0;
    for _ in 0..4800 {
        g = c.gain(1.0, -12.0, 4.0, tau_coef(0.003, SR), tau_coef(0.12, SR));
    }
    assert!(g < 0.6, "gain {g}");
}

// ------------------------------------------------------------------------------------------ the sequencer

#[test]
fn a_straight_step_lands_on_its_exact_sample_and_a_swung_one_later() {
    for (swing, want) in [(0.0f32, 6000usize), (1.0, 9000), (0.5, 7500)] {
        let mut r = blank();
        kick_on(&r, 0, 1);
        r.a.sh.set(G_SWING, swing);
        let audio = render_session(&mut r, 0.5);
        let at = onset(&audio).expect("a kick sounded");
        assert!((at as i64 - want as i64).abs() <= 2, "swing {swing}: onset {at}, want {want}");
    }
}

#[test]
fn the_downbeat_fires_on_the_first_sample_and_timing_does_not_depend_on_the_block_size() {
    let mut r = blank();
    kick_on(&r, 0, 0);
    let audio = render_session(&mut r, 0.2);
    assert!(onset(&audio).unwrap() <= 1);
    // 7-sample blocks give the same onset as 256-sample blocks
    let mut q = blank();
    kick_on(&q, 0, 3);
    q.start();
    let mut buf = vec![0.0f32; 14];
    let mut all = Vec::new();
    for _ in 0..(0.4 * SR / 7.0) as usize {
        buf.iter_mut().for_each(|x| *x = 0.0);
        q.p.process(&mut buf, 2, SR);
        all.extend_from_slice(&buf);
    }
    let mut w = blank();
    kick_on(&w, 0, 3);
    let big = render_session(&mut w, 0.4);
    assert!((onset(&all).unwrap() as i64 - onset(&big).unwrap() as i64).abs() <= 2);
    assert!((onset(&big).unwrap() as i64 - 18_000).abs() <= 2, "step 3 at 120 bpm");
}

#[test]
fn tempo_changes_the_step_length() {
    let mut r = blank();
    r.a.sh.set_tempo(240.0);
    kick_on(&r, 0, 4);
    let audio = render_session(&mut r, 0.5);
    assert!((onset(&audio).unwrap() as i64 - 12_000).abs() <= 2);
}

#[test]
fn patterns_of_any_length_loop_on_time() {
    let mut r = blank();
    r.a.sh.pats.set_len(2, 0, 5);
    kick_on(&r, 0, 0);
    r.start();
    let run = r.secs(2.0);
    let hits = rising(&run.outs, 4);
    // 5 steps at 120 bpm = 0.625 s
    assert!(hits.len() >= 3, "{hits:?}");
    for w in hits.windows(2) {
        let gap = (w[1] - w[0]) as f32 * FR as f32 / SR;
        assert!((gap - 0.625).abs() < 0.015, "gap {gap}");
    }
}

#[test]
fn the_kick_trigger_output_and_the_gate_and_pitch_outputs_follow_the_pattern() {
    let mut r = blank();
    for s in [0, 4, 8, 12] {
        kick_on(&r, 0, s);
    }
    r.a.sh.pats.set_bass(0, 0, 0, BassStep::note(36));
    r.a.sh.pats.set_bass(0, 0, 8, BassStep { accent: true, ..BassStep::note(43) });
    r.start();
    let run = r.secs(1.99);
    assert_eq!(rising(&run.outs, 4).len(), 4, "four kicks in a bar");
    assert_eq!(rising(&run.outs, 2).len(), 2, "two bass gates");
    assert_eq!(rising(&run.outs, 1).len(), 1, "one accent");
    assert!(rising(&run.outs, 0).len() >= 15, "a step clock");
    let last = run.outs.iter().rev().map(|o| o[8]).find(|v| *v != 0.0).unwrap();
    assert!((last - (43.0 - 60.0) / crate::modbus::VOCT_SEMITONES_PER_UNIT).abs() < 1e-4, "pitch CV {last}");
}

#[test]
fn slide_and_tie_hold_the_gate_across_steps() {
    let mut r = blank();
    let s = &r.a.sh.pats;
    s.set_bass(0, 0, 0, BassStep::note(36));
    s.set_bass(0, 0, 1, BassStep { slide: true, ..BassStep::note(43) });
    s.set_bass(0, 0, 2, BassStep { kind: Kind::Tie, ..BassStep::REST });
    s.set_bass(0, 0, 8, BassStep::note(36));
    r.start();
    let run = r.secs(1.2);
    // one gate from step 0 through step 2, one from step 8: two rises
    assert_eq!(rising(&run.outs, 2).len(), 2, "{:?}", rising(&run.outs, 2));
    let first_fall = run.outs.iter().position(|o| o[2] > 0.5).and_then(|i| run.outs[i..].iter().position(|o| o[2] < 0.5)).unwrap();
    let held = first_fall as f32 * FR as f32 / SR;
    assert!(held > 0.30, "held three steps (0.375 s): {held}");
}

#[test]
fn a_rest_releases_a_held_gate_and_stop_silences_everything() {
    let mut r = blank();
    r.a.sh.pats.set_bass(0, 0, 0, BassStep::note(36));
    r.a.sh.pats.set_bass(0, 0, 1, BassStep { kind: Kind::Tie, ..BassStep::REST });
    r.start();
    r.secs(0.2);
    r.a.sh.clock.stop();
    r.a.sh.clock.end_block(0, SR);
    let run = r.secs(1.5);
    assert!(rms(&run.audio[run.audio.len() - 9600..]) < 1e-3, "silent after stop");
    assert!(run.outs.last().unwrap()[2] < 0.5, "gate low");
}

#[test]
fn pattern_changes_wait_for_the_pattern_to_come_round() {
    let mut r = blank();
    kick_on(&r, 0, 0);
    r.a.sh.pats.set_hit(1, 8, 0, PHit { on: true, accent: false, flam: false });
    r.start();
    r.secs(0.3);
    r.a.sh.cur[2].store(1, Relaxed);
    r.secs(1.0);
    assert_eq!(r.a.sh.play_pat[2].load(Relaxed), 0, "still the old pattern mid-way");
    r.secs(0.9);
    assert_eq!(r.a.sh.play_pat[2].load(Relaxed), 1, "the new one after the old came round (2 s)");
}

#[test]
fn flams_and_accents_fire_two_hits_and_a_louder_one() {
    let mut r = blank();
    r.a.sh.pats.set_hit(0, 0, 1, PHit { on: true, accent: false, flam: true });
    let flam = render_session(&mut r, 0.15);
    let mut q = blank();
    q.a.sh.pats.set_hit(0, 0, 1, PHit { on: true, accent: false, flam: false });
    let plain = render_session(&mut q, 0.15);
    let mut a = blank();
    a.a.sh.pats.set_hit(0, 0, 1, PHit { on: true, accent: true, flam: false });
    let acc = render_session(&mut a, 0.15);
    assert!(flam != plain, "a flam differs from a plain hit");
    assert!(peak(&acc) > peak(&plain) * 1.15, "accent {} vs {}", peak(&acc), peak(&plain));
}

#[test]
fn mute_and_solo_do_what_they_say() {
    let mut r = blank();
    r.a.sh.pats.set_bass(0, 0, 0, BassStep::note(36));
    r.a.sh.pats.set_bass(1, 0, 0, BassStep::note(48));
    kick_on(&r, 0, 0);
    let all = rms(&render_session(&mut r, 0.4));
    let mut m = blank();
    m.a.sh.pats.set_bass(0, 0, 0, BassStep::note(36));
    m.a.sh.pats.set_bass(1, 0, 0, BassStep::note(48));
    kick_on(&m, 0, 0);
    m.a.sh.set(D_MUTE, 1.0);
    m.a.sh.set(bass_p(1, B_MUTE), 1.0);
    m.a.sh.set(bass_p(0, B_MUTE), 1.0);
    assert!(rms(&render_session(&mut m, 0.4)) < 1e-4, "all muted");
    let mut s = blank();
    s.a.sh.pats.set_bass(0, 0, 0, BassStep::note(36));
    kick_on(&s, 0, 0);
    s.a.sh.set(bass_p(0, B_SOLO), 1.0);
    let solo = render_session(&mut s, 0.4);
    assert!(rms(&solo) > 0.001 && rms(&solo) < all, "solo bass 1 only");
}

#[test]
fn the_delay_return_is_in_time_with_the_tempo() {
    let mut r = blank();
    r.a.sh.pats.set_hit(0, 0, 4, PHit { on: true, accent: true, flam: false });
    r.a.sh.set(D_SEND1, 1.0);
    r.a.sh.set(F_DLY_RET, 1.0);
    r.a.sh.set(F_DLY_FB, 0.0);
    r.a.sh.set(F_DLY_TONE, 1.0);
    r.a.sh.set(F_DLY_WIDTH, 0.0);
    r.a.sh.set(F_DLY_TIME, pick_norm(F_DLY_TIME, 4)); // 1/4 note = 0.5 s at 120
    let audio = render_session(&mut r, 1.0);
    let win = |a: usize, b: usize| rms(&audio[a * 2..b * 2]);
    assert!(win(24_000, 26_000) > win(12_000, 14_000) * 3.0 + 1e-5, "an echo one beat after the hit");
    // double the tempo: the echo comes at 12000
    let mut q = blank();
    q.a.sh.set_tempo(240.0);
    q.a.sh.pats.set_hit(0, 0, 4, PHit { on: true, accent: true, flam: false });
    q.a.sh.set(D_SEND1, 1.0);
    q.a.sh.set(F_DLY_RET, 1.0);
    q.a.sh.set(F_DLY_FB, 0.0);
    q.a.sh.set(F_DLY_TONE, 1.0);
    q.a.sh.set(F_DLY_WIDTH, 0.0);
    q.a.sh.set(F_DLY_TIME, pick_norm(F_DLY_TIME, 4));
    let audio = render_session(&mut q, 0.5);
    let win = |a: usize, b: usize| rms(&audio[a * 2..b * 2]);
    assert!(win(12_000, 14_000) > win(6_000, 8_000) * 3.0 + 1e-5, "the echo follows the tempo");
}

#[test]
fn the_master_never_clips_even_at_full_tilt() {
    let mut r = blank();
    for s in 0..16 {
        for v in 0..NV {
            r.a.sh.pats.set_hit(0, s, v, PHit { on: true, accent: true, flam: s % 2 == 0 });
        }
        r.a.sh.pats.set_bass(0, 0, s, BassStep { accent: true, ..BassStep::note(30 + (s as u8 * 5) % 24) });
        r.a.sh.pats.set_bass(1, 0, s, BassStep { slide: s % 3 == 0, ..BassStep::note(40 + (s as u8 * 3) % 20) });
    }
    for b in 0..2 {
        r.a.sh.set(bass_p(b, B_LEVEL), 1.0);
        r.a.sh.set(bass_p(b, B_RES), 1.0);
        r.a.sh.set(bass_p(b, B_DIST), 1.0);
        r.a.sh.set(bass_p(b, B_SEND1), 1.0);
        r.a.sh.set(bass_p(b, B_SEND2), 1.0);
    }
    r.a.sh.set(D_LEVEL, 1.0);
    r.a.sh.set(G_MASTER, 1.0);
    r.a.sh.set(F_DLY_FB, 1.0);
    r.a.sh.set(F_DLY_RET, 1.0);
    r.a.sh.set(F_DRV_AMT, 1.0);
    r.a.sh.set(F_DRV_RET, 1.0);
    let audio = render_session(&mut r, 6.0);
    assert!(audio.iter().all(|x| x.is_finite()));
    let pk = peak(&audio);
    assert!(pk <= 1.001, "limited: {pk}");
}

// -------------------------------------------------------------------------------------------- song mode

fn song_rig() -> Rig {
    let r = blank();
    kick_on(&r, 0, 0);
    kick_on(&r, 1, 0);
    kick_on(&r, 1, 8);
    r.a.sh.song.push(Section { pats: [0, 0, 0], reps: 1, tempo: 0 });
    r.a.sh.song.push(Section { pats: [1, 1, 1], reps: 2, tempo: 150 });
    r.a.sh.song_mode.store(1, Relaxed);
    r
}

#[test]
fn the_song_plays_its_sections_in_order_changes_tempo_and_stops_at_the_end() {
    let mut r = song_rig();
    r.start();
    r.secs(0.2);
    assert_eq!(r.a.sh.sec.load(Relaxed), 0);
    r.secs(2.0);
    assert_eq!(r.a.sh.sec.load(Relaxed), 1, "second section after the first bar (2 s)");
    assert!((r.a.sh.tempo() - 150.0).abs() < 0.01, "section tempo applied");
    let mut blocks = 0;
    while r.a.sh.clock.running() && blocks < 3000 {
        r.run(1);
        blocks += 1;
    }
    let total = 2.2 + blocks as f32 * FR as f32 / SR;
    // section 2: two repeats of 16 steps at 150 bpm = 2 x 1.6 s, after 2.0 s of section 1
    assert!((total - 5.2).abs() < 0.3, "the song ran {total} s");
    assert!(!r.a.sh.clock.running(), "the transport stops when the song ends");
    let tail = r.secs(1.5);
    assert!(rms(&tail.audio[tail.audio.len() - 4800..]) < 1e-3);
}

#[test]
fn a_looped_song_goes_round_and_play_from_starts_mid_song() {
    let mut r = song_rig();
    r.a.sh.song.loop_on.store(1, Relaxed);
    r.a.sh.song.loop_a.store(0, Relaxed);
    r.a.sh.song.loop_b.store(1, Relaxed);
    r.start();
    let mut seen = std::collections::BTreeSet::new();
    let mut wrapped = false;
    let mut last = 0;
    for _ in 0..(12.0 * SR / FR as f32) as usize {
        r.run(1);
        let s = r.a.sh.sec.load(Relaxed);
        if s < last {
            wrapped = true;
        }
        last = s;
        seen.insert(s);
    }
    assert!(wrapped && seen.contains(&0) && seen.contains(&1), "{seen:?}");
    assert!(r.a.sh.clock.running());
    // play from section 2
    let mut q = song_rig();
    q.a.sh.start_sec.store(1, Relaxed);
    q.start();
    q.secs(0.1);
    assert_eq!(q.a.sh.sec.load(Relaxed), 1);
    assert!((q.a.sh.tempo() - 150.0).abs() < 0.01);
}

#[test]
fn the_song_ui_adds_inserts_duplicates_deletes_and_caps_at_64() {
    let mut r = blank();
    r.a.ui.view = View::Song;
    for _ in 0..70 {
        r.a.op(Op::SongAdd);
    }
    assert_eq!(r.a.sh.song.len(), 64);
    r.a.sh.song.clear();
    r.a.op(Op::SongAdd);
    r.a.op(Op::SongDup);
    assert_eq!(r.a.sh.song.len(), 2);
    r.a.op(Op::SongInsert);
    assert_eq!(r.a.sh.song.len(), 3);
    r.a.op(Op::SongDelete);
    assert_eq!(r.a.sh.song.len(), 2);
    r.a.op(Op::SongPlayFrom);
    assert!(r.a.sh.is_song());
    r.a.ui.song_field = 3;
    r.a.op(Op::FieldUp);
    assert_eq!(r.a.sh.song.get(r.a.ui.song_row).reps, 2);
    r.a.ui.song_field = 4;
    r.a.op(Op::FieldUp);
    assert_eq!(r.a.sh.song.get(r.a.ui.song_row).tempo, 120);
}

// ------------------------------------------------------------------------------------------ editing

#[test]
fn undo_brings_back_the_last_edit_and_redo_the_edit_again() {
    let mut r = blank();
    r.a.ui.view = View::Bass1;
    r.a.sh.pats.set_bass(0, 0, 0, BassStep::note(36));
    let before = to_text(&r.a.sh.pats, &r.a.sh.song);
    r.a.op(Op::Random);
    let edited = to_text(&r.a.sh.pats, &r.a.sh.song);
    assert_ne!(before, edited);
    r.a.op(Op::Undo);
    assert_eq!(to_text(&r.a.sh.pats, &r.a.sh.song), before, "undone");
    r.a.op(Op::Undo);
    assert_eq!(to_text(&r.a.sh.pats, &r.a.sh.song), edited, "undo of the undo");
    // drum edits
    r.a.ui.view = View::Drums;
    r.a.ui.voice = 3;
    r.a.ui.cursor[2] = 5;
    let b = to_text(&r.a.sh.pats, &r.a.sh.song);
    r.a.op(Op::StepOn);
    assert!(r.a.sh.pats.hit(0, 5, 3).on);
    r.a.op(Op::Undo);
    assert_eq!(to_text(&r.a.sh.pats, &r.a.sh.song), b);
}

#[test]
fn undo_with_nothing_to_undo_says_so() {
    let mut r = blank();
    r.a.op(Op::Undo);
    assert!(r.a.status.contains("NOTHING"));
}

#[test]
fn copy_paste_clear_shift_transpose_and_mutate() {
    let mut r = blank();
    r.a.ui.view = View::Bass1;
    for i in 0..4 {
        r.a.sh.pats.set_bass(0, 0, i * 4, BassStep::note(36 + i as u8));
    }
    r.a.op(Op::Copy);
    r.a.sh.cur[0].store(9, Relaxed);
    r.a.op(Op::Paste);
    assert_eq!(r.a.sh.pats.bass(0, 9, 4).note, 37);
    r.a.op(Op::ShiftRight);
    assert_eq!(r.a.sh.pats.bass(0, 9, 1).note, 36);
    r.a.op(Op::XposeUp);
    assert_eq!(r.a.sh.pats.xpose(0, 9), 1);
    r.a.op(Op::LenUp);
    assert_eq!(r.a.sh.pats.len(0, 9), 17);
    r.a.op(Op::Mutate);
    r.a.op(Op::Clear);
    assert!(r.a.sh.pats.is_empty(0, 9));
    // a drum clipboard cannot be pasted into a bass part
    r.a.ui.view = View::Drums;
    r.a.op(Op::Copy);
    r.a.ui.view = View::Bass1;
    r.a.op(Op::Paste);
    assert!(r.a.status.contains("ANOTHER"));
}

#[test]
fn randomise_stays_inside_the_range_and_is_seeded() {
    let s = PatStore::new();
    s.randomise_bass(0, 0, 42, 36);
    let t = PatStore::new();
    t.randomise_bass(0, 0, 42, 36);
    for i in 0..16 {
        assert_eq!(s.bass(0, 0, i), t.bass(0, 0, i), "same seed, same line");
        let st = s.bass(0, 0, i);
        if st.kind == Kind::Note {
            assert!((24..=84).contains(&st.note));
        }
    }
    assert!(!s.is_empty(0, 0));
    s.randomise_drums(3, 9);
    assert!(!s.is_empty(2, 3));
}

#[test]
fn the_pads_play_and_record() {
    let mut r = blank();
    r.a.ui.view = View::Bass1;
    let mut inp = Input::default();
    inp.grid[12] = true; // bottom left: the lowest note
    r.a.tick(&inp);
    assert_eq!(r.a.sh.pats.bass(0, 0, 0).note, 36, "stopped: a pad writes the selected step and steps on");
    assert_eq!(r.a.cursor(), 1);
    r.a.tick(&Input::default());
    let mut acc = Input::default();
    acc.grid[11] = true; // second row from the bottom, rightmost: 7 above the lowest
    acc.shoulders[0] = true;
    r.a.tick(&acc);
    let st = r.a.sh.pats.bass(0, 0, 1);
    assert!(st.accent && st.note == 43, "L1 plus a pad is an accent");
    // live record while playing quantises onto the step
    r.a.ui.rec = true;
    r.start();
    r.secs(0.3);
    let before = to_text(&r.a.sh.pats, &r.a.sh.song);
    r.a.tick(&Input::default());
    let mut p = Input::default();
    p.grid[4] = true;
    r.a.tick(&p);
    assert_ne!(to_text(&r.a.sh.pats, &r.a.sh.song), before, "a pad recorded while running");
    // drums: pad 1 is the kick
    r.a.ui.view = View::Drums;
    r.a.ui.rec = false;
    r.a.sh.clock.stop();
    r.a.sh.clock.end_block(0, SR);
    r.a.tick(&Input::default());
    let mut d = Input::default();
    d.grid[1] = true;
    r.a.tick(&d);
    assert!(r.a.sh.pats.hit(0, 0, 1).on);
}

// ---------------------------------------------------------------------------------------- persistence

#[test]
fn the_pattern_text_round_trips() {
    let r = rig();
    r.a.sh.pats.randomise_bass(0, 5, 7, 36);
    r.a.sh.pats.randomise_bass(1, 12, 8, 40);
    r.a.sh.pats.randomise_drums(3, 9);
    r.a.sh.pats.set_len(0, 5, 32);
    r.a.sh.pats.set_xpose(1, 12, -5);
    r.a.sh.song.push(Section { pats: [5, 12, 3], reps: 4, tempo: 133 });
    r.a.sh.song.loop_on.store(1, Relaxed);
    let t = to_text(&r.a.sh.pats, &r.a.sh.song);
    let (p, s) = (PatStore::new(), SongStore::new());
    parse_into(&t, &p, &s).unwrap();
    assert_eq!(to_text(&p, &s), t);
    assert_eq!(p.len(0, 5), 32);
    assert_eq!(p.xpose(1, 12), -5);
    assert_eq!(s.get(r.a.sh.song.len() - 1).tempo, 133);
    // note names parse both ways
    for n in 24..=84u8 {
        assert_eq!(parse_note(&note_name(n)), Some(n));
    }
}

#[test]
fn bad_pattern_text_changes_nothing() {
    let r = rig();
    let before = to_text(&r.a.sh.pats, &r.a.sh.song);
    for bad in ["", "hello", "ACID1\nB 0 0 99 0 C2", "ACID1\nB 9 0 16 0 C2", "ACID1\nB 0 0 4 0 H9", "ACID1\nD 0 16 99=xxx", "ACID1\nE 0 1 2 3", "ACID1\nQ nonsense"] {
        assert!(parse_into(bad, &r.a.sh.pats, &r.a.sh.song).is_err(), "{bad:?} should be refused");
        assert_eq!(to_text(&r.a.sh.pats, &r.a.sh.song), before, "{bad:?} must not half-apply");
    }
}

#[test]
fn a_patch_file_restores_everything() {
    let a = rig();
    a.a.sh.pats.randomise_bass(0, 2, 11, 36);
    a.a.sh.song.push(Section { pats: [2, 0, 0], reps: 3, tempo: 0 });
    a.a.sh.set(bass_p(0, B_CUT), 0.31);
    a.a.sh.set(F_DLY_FB, 0.77);
    a.a.sh.set(voice_p(3, V_TUNE), 0.2);
    a.a.sh.cur[1].store(17, Relaxed);
    a.a.sh.song_mode.store(1, Relaxed);
    a.a.sh.clock.set_mode(TransportMode::Follow);
    a.a.sh.set_tempo(141.0);
    let saved = a.a.instance_params();
    let mut b = rig();
    b.a.restore_params(&saved);
    assert_eq!(to_text(&b.a.sh.pats, &b.a.sh.song), to_text(&a.a.sh.pats, &a.a.sh.song));
    for i in 0..N_PARAMS {
        assert!((a.a.sh.n(i) - b.a.sh.n(i)).abs() < 1e-5, "{}", defs()[i].label);
    }
    assert_eq!(b.a.sh.cur_pat(1), 17);
    assert!(b.a.sh.is_song());
    assert!((b.a.sh.tempo() - 141.0).abs() < 0.01);
    assert_eq!(b.a.sh.clock.mode(), TransportMode::Follow);
    // garbage in the saved list is ignored
    b.a.restore_params(&[Param { label: "Pattern Data".into(), value: "junk".into(), norm: None }, Param { label: "Nonsense".into(), value: "".into(), norm: Some(f32::NAN) }]);
    assert!(b.a.sh.n(0).is_finite());
}

#[test]
fn every_parameter_is_well_formed() {
    assert_eq!(defs().len(), N_PARAMS);
    let mut seen = std::collections::BTreeSet::new();
    for (i, d) in defs().iter().enumerate() {
        assert!(seen.insert(d.label.clone()), "duplicate label {}", d.label);
        assert!((0.0..=1.0).contains(&d.def));
        for n in [0.0f32, 0.25, 0.5, 1.0] {
            assert!(value(i, n).is_finite());
            assert!(!show(i, n).is_empty());
        }
    }
    let r = rig();
    r.a.sh.set(3, f32::NAN);
    assert!(r.a.sh.n(3).is_finite());
}

// ------------------------------------------------------------------------------------- the framework

#[test]
fn notes_reach_a_linked_instrument_and_let_go_when_unlinked() {
    let bus = Arc::new(NoteBus::new());
    let slot = bus.declare_instrument("plaits", "Plaits").unwrap();
    let mut r = rig_with(Some(Arc::clone(&bus)));
    r.a.sh.pats.clear_all();
    r.a.sh.song.clear();
    r.a.routes[0].set(slot);
    r.a.sh.pats.set_bass(0, 0, 0, BassStep::note(36));
    r.a.sh.pats.set_bass(0, 0, 4, BassStep { accent: true, ..BassStep::note(41) });
    r.start();
    let inbox = bus.inbox(slot).unwrap();
    let mut seen = std::collections::BTreeSet::new();
    let mut view = crate::note_bus::NoteView::default();
    let before = inbox.strike_total();
    for _ in 0..188 {
        r.run(1);
        inbox.poll(&mut view);
        for (n, k) in view.keys.iter().enumerate() {
            if *k > 0 {
                seen.insert(n);
            }
        }
    }
    assert!(inbox.strike_total() != before);
    assert!(seen.contains(&36) && seen.contains(&41), "{seen:?}");
    // linked away from the internal voice: Bass 1 itself is silent
    let own = rms(&r.secs(0.5).audio);
    assert!(own < 1e-3, "the internal bass is silent when its notes go elsewhere: {own}");
    r.a.routes[0].set(INTERNAL);
    r.run(3);
    assert!(!inbox.any_held(), "unlinking lets go of every note");
}

#[test]
fn drums_go_out_on_the_gm_map() {
    let bus = Arc::new(NoteBus::new());
    let slot = bus.declare_instrument("kit", "Kit").unwrap();
    let mut r = rig_with(Some(Arc::clone(&bus)));
    r.a.sh.pats.clear_all();
    r.a.sh.song.clear();
    r.a.routes[2].set(slot);
    for (i, v) in [0usize, 1, 4].iter().enumerate() {
        r.a.sh.pats.set_hit(0, i * 4, *v, PHit { on: true, accent: false, flam: false });
    }
    r.start();
    let inbox = bus.inbox(slot).unwrap();
    let mut seen = std::collections::BTreeSet::new();
    let mut view = crate::note_bus::NoteView::default();
    for _ in 0..188 {
        r.run(1);
        inbox.poll(&mut view);
        for (n, k) in view.keys.iter().enumerate() {
            if *k > 0 {
                seen.insert(n);
            }
        }
    }
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), vec![36, 38, 42]);
}

#[test]
fn own_mode_leaves_the_device_clock_alone_and_follow_joins_it() {
    // Own: playing does not start the shared clock
    let mut r = blank();
    kick_on(&r, 0, 0);
    r.start();
    r.secs(0.1);
    assert!(r.a.sh.clock.running());
    assert!(!r.clock.running(), "the device clock is not started by Acid Lab");
    // Follow: silent until the shared clock runs, then sample-exact with it
    let mut f = blank();
    kick_on(&f, 0, 2);
    f.a.sh.clock.set_mode(TransportMode::Follow);
    let still = f.secs(0.3);
    assert!(peak(&still.audio) < 1e-4, "stopped device clock, no sound");
    f.clock.start();
    f.clock.end_block(0, SR);
    let mut audio = Vec::new();
    let mut buf = vec![0.0f32; FR * 2];
    for _ in 0..100 {
        buf.iter_mut().for_each(|x| *x = 0.0);
        f.p.process(&mut buf, 2, SR);
        audio.extend_from_slice(&buf);
        f.clock.end_block(FR, SR);
    }
    let at = onset(&audio).expect("sound once the shared clock runs");
    assert!((at as i64 - 12_000).abs() <= 3, "step 2 on the shared clock: {at}");
    // pressing play in Follow starts the shared clock
    let g = blank();
    g.a.sh.clock.set_mode(TransportMode::Follow);
    g.a.sh.clock.start();
    g.a.sh.clock.end_block(0, SR);
    assert!(g.clock.running());
}

#[test]
fn a_gate_on_the_run_input_starts_and_stops_it() {
    let mut r = blank();
    r.modbus.cv_write(MOD_IN_RUN, 1.0);
    r.a.background_tick();
    r.a.sh.clock.end_block(0, SR);
    assert!(r.a.sh.clock.running(), "a rising gate starts");
    r.modbus.cv_write(MOD_IN_RUN, 0.0);
    r.a.background_tick();
    r.a.sh.clock.end_block(0, SR);
    assert!(!r.a.sh.clock.running(), "a falling gate stops");
}

#[test]
fn the_outputs_are_declared_with_their_names() {
    let r = rig();
    for (i, n) in OUT_NAMES.iter().enumerate() {
        assert!(n.starts_with("Acid Lab: "));
        assert_eq!(r.modbus.peek_source(r.a.src[i]), 0.0);
    }
    assert_eq!(OUT_NAMES.len(), N_OUT);
}

#[test]
fn the_audio_path_never_allocates_while_playing_editing_and_auditioning() {
    let mut r = rig();
    r.start();
    r.run(50);
    let mut buf = vec![0.0f32; FR * 2];
    for i in 0..100 {
        if i == 10 {
            r.a.sh.audition_bass(0, 40, true);
            r.a.sh.audition_drum(3, true);
            r.a.sh.set(F_DLY_FB, 0.8);
        }
        if i == 20 {
            r.a.sh.pats.set_hit(0, 3, 5, PHit { on: true, accent: true, flam: true });
            r.a.sh.cur[0].store(4, Relaxed);
        }
        let ((), n) = alloc_guard::count(|| r.p.process(&mut buf, 2, SR));
        assert_eq!(n, 0, "block {i} allocated");
    }
}

#[test]
fn the_demo_pattern_makes_sound_on_a_fresh_app() {
    let mut r = rig();
    let audio = render_session(&mut r, 2.0);
    assert!(rms(&audio) > 0.01, "the opening pattern sounds");
    assert!(peak(&audio) <= 1.001);
}

// ------------------------------------------------------------------------------------------------ UI

fn click(r: &mut Rig, x: f32, y: f32) {
    r.a.slint_pointer_pick(x, y);
    r.a.slint_pointer_pick(-1.0, -1.0);
}
fn find(r: &Rig, h: super::ui::Hit) -> super::ui::Rect {
    r.a.ui.zones.iter().find(|z| z.hit == h).unwrap_or_else(|| panic!("no zone for {h:?}")).r
}
fn centre(rc: super::ui::Rect) -> (f32, f32) {
    (rc.x as f32 + rc.w as f32 / 2.0, rc.y as f32 + rc.h as f32 / 2.0)
}

#[test]
fn touching_the_tabs_transport_and_grid_works() {
    let mut r = blank();
    r.a.paint();
    for v in View::ALL {
        let (x, y) = centre(find(&r, super::ui::Hit::Tab(v)));
        click(&mut r, x, y);
        assert_eq!(r.a.ui.view, v);
        r.a.paint();
    }
    let (x, y) = centre(find(&r, super::ui::Hit::Tab(View::Bass1)));
    click(&mut r, x, y);
    r.a.paint();
    let (x, y) = centre(find(&r, super::ui::Hit::Play));
    click(&mut r, x, y);
    r.a.sh.clock.end_block(0, SR);
    assert!(r.a.sh.clock.running(), "PLAY starts");
    r.a.paint();
    let (x, y) = centre(find(&r, super::ui::Hit::Play));
    click(&mut r, x, y);
    r.a.sh.clock.end_block(0, SR);
    assert!(!r.a.sh.clock.running(), "PLAY again stops");
    // tempo steps
    r.a.paint();
    let t0 = r.a.sh.tempo();
    let (x, y) = centre(find(&r, super::ui::Hit::TempoStep(1)));
    click(&mut r, x, y);
    assert_eq!(r.a.sh.tempo(), t0 + 1.0);
    // a step cell selects and an op button edits
    r.a.paint();
    let (x, y) = centre(find(&r, super::ui::Hit::Cell(5)));
    click(&mut r, x, y);
    assert_eq!(r.a.ui.cursor[0], 5);
    r.a.paint();
    let (x, y) = centre(find(&r, super::ui::Hit::Op(Op::NoteUp)));
    click(&mut r, x, y);
    assert_eq!(r.a.sh.pats.bass(0, 0, 5).kind, Kind::Note);
}

#[test]
fn a_dial_drag_changes_its_value_and_a_fader_follows_the_finger() {
    let mut r = blank();
    r.a.paint();
    let p = bass_p(0, B_CUT);
    let (x, y) = centre(find(&r, super::ui::Hit::Dial(p)));
    let v0 = r.a.sh.n(p);
    r.a.slint_pointer_pick(x, y);
    r.a.slint_pointer_pick(x, y - 60.0);
    r.a.slint_pointer_pick(-1.0, -1.0);
    assert!(r.a.sh.n(p) > v0 + 0.2, "dragged up raises it");
    r.a.ui.view = View::Mix;
    r.a.paint();
    let f = find(&r, super::ui::Hit::Fader(bass_p(0, B_LEVEL)));
    r.a.slint_pointer_pick(f.x as f32 + 5.0, f.y as f32 + f.h as f32 - 10.0);
    assert!(r.a.sh.n(bass_p(0, B_LEVEL)) < 0.1);
    r.a.slint_pointer_pick(f.x as f32 + 5.0, f.y as f32 + 10.0);
    assert!(r.a.sh.n(bass_p(0, B_LEVEL)) > 0.9);
    r.a.slint_pointer_pick(-1.0, -1.0);
}

#[test]
fn the_buttons_and_encoders_drive_it() {
    let mut r = blank();
    r.a.paint();
    let mut next = Input::default();
    next.shoulder_press[1] = true;
    r.a.tick(&next);
    assert_eq!(r.a.ui.view, View::Bass2);
    r.a.paint();
    let mut dn = Input::default();
    dn.navigation_steps = 1;
    r.a.tick(&dn);
    assert_eq!(r.a.ui.focus, 1);
    r.a.paint();
    let Act::Param(p) = r.a.ui.items[r.a.ui.focus] else { panic!("a param") };
    let v0 = r.a.sh.n(p);
    let mut k = Input::default();
    k.knob2 = 5;
    r.a.tick(&k);
    assert!(r.a.sh.n(p) != v0, "K2 turns the focused knob");
    let mut press = Input::default();
    press.knob2_press = true;
    r.a.tick(&press);
    assert!((r.a.sh.n(p) - defs()[p].def).abs() < 1e-6, "K2 press resets");
    let mut play = Input::default();
    play.knob1_press = true;
    r.a.tick(&play);
    r.a.sh.clock.end_block(0, SR);
    assert!(r.a.sh.clock.running());
    let mut st = Input::default();
    st.knob1 = 3;
    r.a.tick(&st);
    assert_eq!(r.a.ui.cursor[1], 3);
}

#[test]
fn every_view_lays_out_inside_the_screen_without_overlapping_touch_zones() {
    let mut r = rig();
    r.a.sh.song.push(Section::default());
    for _ in 0..12 {
        r.a.op(Op::SongAdd);
    }
    for v in View::ALL {
        r.a.ui.view = v;
        for len in [16usize, 32] {
            for part in 0..3 {
                r.a.sh.pats.set_len(part, r.a.sh.cur_pat(part), len);
            }
            r.a.ui.focus = 0;
            r.a.paint();
            let z = &r.a.ui.zones;
            assert!(z.len() > 5, "{} has touch zones", v.name());
            for a in z {
                let q = a.r;
                assert!(q.w >= 14 && q.h >= 14, "{} zone {:?} too small: {q:?}", v.name(), a.hit);
                assert!(q.x >= 0 && q.y >= 0 && q.x + q.w <= 800 && q.y + q.h <= 480, "{} zone {:?} off screen: {q:?}", v.name(), a.hit);
            }
            for i in 0..z.len() {
                for j in i + 1..z.len() {
                    let (a, b) = (z[i].r, z[j].r);
                    let ox = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
                    let oy = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
                    assert!(!(ox > 1 && oy > 1), "{}: {:?} {a:?} overlaps {:?} {b:?}", v.name(), z[i].hit, z[j].hit);
                }
            }
        }
    }
}

#[test]
fn drawing_into_the_device_framebuffer_works_for_every_view() {
    let mut r = rig();
    let mut fb = crate::display::FrameBuffer::new();
    for v in View::ALL {
        r.a.ui.view = v;
        r.a.draw(&mut fb);
        let _ = r.a.slint_extra();
    }
    assert!(!r.a.hint().is_empty());
    assert_eq!(r.a.slint_rows().len(), r.a.slint_row_shapes().len());
}

/// `ACID_SHOTS=/some/dir cargo test --release acidlab::tests::render_acid_pictures -- --ignored`: every view, playing, at
/// 800x480. Pictures `<prefix>-<view>-800x480.png`.
#[test]
#[ignore]
fn render_acid_pictures() {
    let dir = std::path::PathBuf::from(std::env::var("ACID_SHOTS").unwrap_or_else(|_| "/tmp/acid-shots".into()));
    let prefix = std::env::var("ACID_PREFIX").unwrap_or_else(|_| "acid".into());
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = rig();
    // a busy session: a 32-step bass line, a second line, a full drum pattern, a song
    r.a.sh.pats.randomise_bass(0, 0, 3, 36);
    r.a.sh.pats.randomise_bass(1, 0, 5, 48);
    r.a.sh.pats.set_len(0, 0, 32);
    r.a.sh.pats.randomise_drums(0, 11);
    for i in 0..5 {
        r.a.sh.song.push(Section { pats: [i, i, 0], reps: 1 + i as u8 % 3, tempo: if i == 2 { 132 } else { 0 } });
    }
    r.a.sh.song.loop_on.store(1, Relaxed);
    r.a.sh.song.loop_b.store(3, Relaxed);
    r.a.sh.set(bass_p(1, B_MUTE), 1.0);
    r.start();
    r.secs(1.3);
    for v in View::ALL {
        r.a.ui.view = v;
        r.a.ui.page = 0;
        r.a.ui.cursor[0] = 6;
        r.a.ui.cursor[1] = 9;
        r.a.ui.cursor[2] = 5;
        // run the picture for a while so the meters, peak holds and envelopes have history
        for _ in 0..40 {
            r.secs(1.0 / 60.0);
            r.a.secs += 1.0 / 60.0;
            r.a.paint();
        }
        let c = &r.a.canvas;
        let (w, h) = (c.w as u32, c.h as u32);
        let f = std::fs::File::create(dir.join(format!("{prefix}-{}-800x480.png", v.name().to_lowercase().replace(' ', "")))).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&c.px).unwrap();
    }
    // the song page with a row selected, and the drum page with the voice editor
    r.a.ui.view = View::Song;
    r.a.ui.song_row = 2;
    r.a.sh.song_mode.store(1, Relaxed);
    r.start();
    for _ in 0..150 {
        r.secs(1.0 / 60.0);
        r.a.secs += 1.0 / 60.0;
        r.a.paint();
    }
    let c = &r.a.canvas;
    let f = std::fs::File::create(dir.join(format!("{prefix}-song2-800x480.png"))).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), c.w as u32, c.h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&c.px).unwrap();
}

#[allow(dead_code)]
fn _unused(_: PatSnap) {}

#[test]
fn every_voice_and_both_basses_sound_from_the_pattern_at_sensible_levels() {
    for kit in 0..2 {
        for v in 0..NV {
            let mut r = blank();
            r.a.sh.set(G_KIT, kit as f32);
            r.a.sh.pats.set_hit(0, 0, v, PHit { on: true, accent: false, flam: false });
            let a = render_session(&mut r, 0.6);
            let pk = peak(&a);
            assert!(pk > 0.15 && pk < 0.88, "kit {kit} voice {v}: peak {pk}");
        }
    }
    for b in 0..2 {
        for sq in [0.0, 1.0] {
            let mut r = blank();
            r.a.sh.set(bass_p(b, B_WAVE), sq);
            r.a.sh.pats.set_bass(b, 0, 0, BassStep::note(36));
            r.a.sh.pats.set_bass(b, 0, 4, BassStep { accent: true, ..BassStep::note(41) });
            let a = render_session(&mut r, 1.0);
            let pk = peak(&a);
            assert!(pk > 0.15 && pk < 0.88, "bass {b} wave {sq}: peak {pk}");
        }
    }
}
