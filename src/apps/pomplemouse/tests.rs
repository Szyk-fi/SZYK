//! POMPLEMOUSE end to end: the voice models, the note machinery, the effects, scenes, the app and its screen.
use super::engine::*;
use super::fx::*;
use super::m_boom::LANE_NOTES;
use super::params::*;
use super::scenes::*;
use super::seq::*;
use super::*;
use crate::apps::studio::tests::alloc_guard;
use std::sync::atomic::AtomicUsize;

pub(super) const SR: f32 = 48_000.0;
pub(super) const FR: usize = 512;

static N: AtomicUsize = AtomicUsize::new(0);

pub(super) struct Rig {
    pub a: PomplemouseApp,
    pub p: Processor,
    pub modbus: Arc<ModBus>,
    pub bus: Arc<AudioBus>,
}

pub(super) fn rig() -> Rig {
    let modbus = Arc::new(ModBus::new());
    let bus = Arc::new(AudioBus::new());
    let clock = Arc::new(Clock::new());
    clock.set_bpm(120.0);
    let dir = std::env::temp_dir().join(format!("pomplemouse-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let a = PomplemouseApp::with_dir(Arc::clone(&modbus), Arc::new(MixerBus::new()), Arc::clone(&bus), clock, dir);
    let w = Wiring { modbus: Arc::clone(&modbus), bus: Arc::clone(&bus), src: a.src };
    let p = Processor::new(a.shared(), w);
    Rig { a, p, modbus, bus }
}

impl Rig {
    pub fn sh(&self) -> Arc<Shared> {
        self.a.shared()
    }
    /// Sets control `p` to the real value `v`.
    pub fn real(&self, p: usize, v: f32) {
        let m = self.sh().models();
        self.sh().set(p, norm_of(kind_of(p, m), v));
    }
    pub fn pick(&self, p: usize, i: usize) {
        self.sh().set(p, if let PKind::Pick(l) = kind_of(p, self.sh().models()) { pick_norm(l.len(), i) } else { 0.0 });
    }
    /// All effects off, the master neutral: the dry voice.
    pub fn dry(&self) {
        let sh = self.sh();
        sh.set(T_MIX, 0.0);
        sh.set(R_MIX, 0.0);
        self.pick(M_TYPE, 0);
        self.pick(P_SRC, 0);
        sh.set(F_SWEEP, 0.5);
        self.pick(A_MODE, 0);
        self.pick(S_ON, 0);
    }
    pub fn model(&mut self, layer: usize, m: usize) {
        self.a.pick_model(layer, m);
    }
    pub fn key(&self, n: u8, v: u8) {
        self.sh().key_vel[n as usize].store(v, Ordering::Relaxed);
    }
    pub fn run(&mut self, blocks: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(blocks * FR * 2);
        let mut buf = vec![0.0f32; FR * 2];
        for _ in 0..blocks {
            buf.iter_mut().for_each(|x| *x = 0.0);
            self.p.process(&mut buf, 2, SR);
            out.extend_from_slice(&buf);
        }
        out
    }
    pub fn secs(&mut self, s: f32) -> Vec<f32> {
        self.run((s * SR / FR as f32).ceil() as usize)
    }
    pub fn start(&self) {
        self.sh().transport.start();
        self.sh().transport.end_block(0, SR);
    }
}

pub(super) fn mono(a: &[f32]) -> Vec<f32> {
    a.chunks(2).map(|f| (f[0] + f[1]) * 0.5).collect()
}
fn peak(a: &[f32]) -> f32 {
    a.iter().fold(0.0, |m, v| m.max(v.abs()))
}
fn rms(a: &[f32]) -> f32 {
    (a.iter().map(|v| v * v).sum::<f32>() / a.len().max(1) as f32).sqrt()
}

/// Pitch by normalised autocorrelation, in Hz (0 if there is none).
fn pitch(x: &[f32], lo: f32, hi: f32) -> f32 {
    let n = x.len().min(8192);
    let x = &x[..n];
    let (l0, l1) = ((SR / hi) as usize, (SR / lo) as usize);
    let mut best = (0.0f32, 0usize);
    let e0: f32 = x.iter().map(|v| v * v).sum();
    for lag in l0..l1.min(n / 2) {
        let c: f32 = (0..n - lag).map(|i| x[i] * x[i + lag]).sum();
        let c = c / e0.max(1e-9);
        if c > best.0 {
            best = (c, lag);
        }
    }
    if best.1 == 0 { 0.0 } else { SR / best.1 as f32 }
}

const NAMES: [&str; N_MODELS] = ["LADDER", "CHORUS", "PAD", "SCREAM", "CUBE", "DUO", "KEYS", "VOCO", "POCKET", "BOOM", "SNAP", "PIANO"];

fn note_for(m: usize) -> u8 {
    if MODELS[m].arch == Arch::Drum { 36 } else { 57 }
}

/// Share of the energy above about 1 kHz.
fn brightness(x: &[f32]) -> f32 {
    let mut hp = 0.0;
    let mut prev = 0.0;
    let mut e = 0.0;
    for v in x {
        hp = 0.88 * (hp + v - prev);
        prev = *v;
        e += hp * hp;
    }
    e / x.iter().map(|v| v * v).sum::<f32>().max(1e-9)
}

// ---------------------------------------------------------------- the voice models

#[test]
fn every_model_sounds_stays_finite_and_lets_go() {
    for m in 0..N_MODELS {
        let mut r = rig();
        r.dry();
        r.model(0, m);
        let n = note_for(m);
        r.key(n, 100);
        let held = mono(&r.secs(1.5));
        r.key(n, 0);
        let tail = mono(&r.secs(5.0));
        assert!(held.iter().chain(tail.iter()).all(|v| v.is_finite()), "{} non-finite", NAMES[m]);
        let pk = peak(&held);
        assert!(pk > 0.02 && pk < 1.2, "{}: peak {pk}", NAMES[m]);
        let end = peak(&tail[tail.len() - 7200..]);
        assert!(end < 0.01 * pk.max(0.1) + 0.0005, "{}: still sounding {end} after release (held {pk})", NAMES[m]);
    }
}

#[test]
fn the_pitched_models_play_the_note_that_was_asked_for() {
    for m in [0usize, 1, 2, 4, 5, 6, 11] {
        let mut r = rig();
        r.dry();
        r.model(0, m);
        r.key(57, 100);
        let x = mono(&r.secs(1.2));
        let x = &x[SR as usize / 2..];
        let f = pitch(x, 55.0, 1760.0);
        // within 40 cents of the note or one of its octaves (a strong second harmonic reads an octave up)
        let cents = 1200.0 * (f / 220.0).log2();
        let off = (cents - 1200.0 * (cents / 1200.0).round()).abs();
        assert!(f > 0.0 && off < 40.0, "{}: {f:.1} Hz is {off:.0} cents off 220 Hz", NAMES[m]);
    }
}

#[test]
fn octave_and_bend_move_the_pitch() {
    let mut r = rig();
    r.dry();
    r.model(0, 0);
    r.sh().set(panel(0, m_ladder::LVL2), 0.0);
    r.sh().set(panel(0, m_ladder::LVL3), 0.0);
    r.key(57, 100);
    let x = mono(&r.secs(1.0));
    let base = pitch(&x[SR as usize / 2..], 150.0, 330.0);
    r.key(57, 0);
    r.secs(3.0);
    r.pick(G_OCT, 3); // +1
    r.key(57, 100);
    let x = mono(&r.secs(1.0));
    let up = pitch(&x[SR as usize / 2..], 360.0, 660.0);
    assert!((base / 220.0 - 1.0).abs() < 0.03 && (up / base - 2.0).abs() < 0.06, "an octave up doubles the pitch: {base} -> {up}");
    r.key(57, 0);
    r.secs(3.0);
    r.key(57, 100);
    r.pick(G_OCT, 2);
    r.sh().bend.set(1.0);
    r.secs(0.2);
    let x = mono(&r.secs(1.0));
    let f2 = pitch(&x[SR as usize / 2..], 100.0, 1800.0);
    let c2 = 1200.0 * (f2 / 220.0).log2();
    let c2 = c2 - 1200.0 * (c2 / 1200.0).round();
    assert!((c2 - 200.0).abs() < 45.0, "a full bend is a whole tone: {f2} Hz, {c2} cents");
}

#[test]
fn polyphony_and_voice_stealing() {
    for m in [1usize, 2, 6, 8, 11] {
        let mut r = rig();
        r.dry();
        r.model(0, m);
        for n in [48u8, 52, 55, 59] {
            r.key(n, 100);
        }
        r.secs(0.3);
        assert!(r.sh().voices.load(Ordering::Relaxed) >= 4, "{}: {} voices for a four note chord", NAMES[m], r.sh().voices.load(Ordering::Relaxed));
        for n in 40u8..64 {
            r.key(n, 100);
        }
        let x = r.secs(0.5);
        assert!(x.iter().all(|v| v.is_finite()) && peak(&x) < 1.6, "{}: 24 notes are finite and bounded", NAMES[m]);
        assert!(r.sh().voices.load(Ordering::Relaxed) <= MODELS[m].voices, "{}: never more than {} voices", NAMES[m], MODELS[m].voices);
    }
    for (m, want) in [(0usize, 1usize), (3, 1), (4, 1), (5, 2)] {
        let mut r = rig();
        r.dry();
        r.model(0, m);
        for n in [48u8, 52, 55] {
            r.key(n, 100);
        }
        r.secs(0.3);
        assert_eq!(r.sh().voices.load(Ordering::Relaxed), want, "{} voices", NAMES[m]);
    }
}

#[test]
fn the_filter_opens_with_the_cutoff_knob() {
    for m in [0usize, 1, 4, 6] {
        let bright = |cut: f32| {
            let mut r = rig();
            r.dry();
            r.model(0, m);
            r.sh().set(panel(0, MODELS[m].cutoff), cut);
            r.sh().set(panel(0, MODELS[m].env), 0.0);
            r.key(45, 100);
            let x = mono(&r.secs(1.0));
            brightness(&x[SR as usize / 2..])
        };
        let (lo, hi) = (bright(0.15), bright(0.9));
        assert!(hi > lo * 1.5, "{}: cutoff 0.15 -> {lo}, 0.9 -> {hi}", NAMES[m]);
    }
}

#[test]
fn the_oscillators_do_not_alias() {
    // a bright saw at A6: the energy at inharmonic frequencies must stay far below the harmonics
    let mut r = rig();
    r.dry();
    r.model(0, 0);
    r.sh().set(panel(0, m_ladder::CUTOFF), 1.0);
    r.sh().set(panel(0, m_ladder::ENVAMT), 0.0);
    r.sh().set(panel(0, m_ladder::RESO), 0.0);
    r.sh().set(panel(0, m_ladder::DRIVE), 0.0);
    r.sh().set(panel(0, m_ladder::LVL1), 1.0);
    r.sh().set(panel(0, m_ladder::LVL2), 0.0);
    r.sh().set(panel(0, m_ladder::LVL3), 0.0);
    r.key(84, 100);
    let x = mono(&r.secs(1.0));
    let x = &x[SR as usize / 2..SR as usize / 2 + 8192];
    let f0 = pitch(x, 600.0, 3000.0);
    assert!(f0 > 900.0, "{f0}");
    let mut spec = vec![0.0f32; 4096];
    for (k, s) in spec.iter_mut().enumerate() {
        let w = 2.0 * std::f32::consts::PI * k as f32 / 8192.0;
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            let win = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / 8192.0).cos();
            re += v * win * (w * i as f32).cos();
            im += v * win * (w * i as f32).sin();
        }
        *s = re * re + im * im;
    }
    let bin = |f: f32| (f / SR * 8192.0).round() as usize;
    let harm: f32 = (1..=6).map(|h| (bin(f0 * h as f32).saturating_sub(2)..bin(f0 * h as f32) + 3).filter(|k| *k < 4096).map(|k| spec[k]).fold(0.0, f32::max)).fold(0.0, f32::max);
    let mut off: Vec<f32> = (bin(800.0)..bin(20_000.0)).filter(|k| (1..=40).all(|h| ((*k as f32) - bin(f0 * h as f32) as f32).abs() > 4.0)).map(|k| spec[k]).collect();
    off.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let loud = off[off.len() * 98 / 100];
    assert!(loud < harm * 1e-3, "alias energy {loud} against harmonic {harm}");
}

#[test]
fn the_drum_kits_are_balanced_and_each_lane_sounds() {
    for m in [9usize, 10] {
        let mut peaks = Vec::new();
        for (lane, note) in LANE_NOTES.iter().enumerate() {
            let mut r = rig();
            r.dry();
            r.model(0, m);
            r.key(*note, 100);
            let mut x = mono(&r.secs(0.05));
            r.key(*note, 0);
            x.extend(mono(&r.secs(1.0)));
            let pk = peak(&x);
            assert!(pk > 0.03, "{} lane {lane}: peak {pk}", NAMES[m]);
            assert!(x.iter().all(|v| v.is_finite()));
            peaks.push(pk);
        }
        let (lo, hi) = peaks.iter().fold((9.0f32, 0.0f32), |a, p| (a.0.min(*p), a.1.max(*p)));
        assert!(hi / lo < 8.0, "{}: lane peaks span {lo}..{hi}: {peaks:?}", NAMES[m]);
        assert!(hi < 1.0, "{}: loudest lane {hi}", NAMES[m]);
    }
}

#[test]
fn the_two_kits_sound_different() {
    let mut f = Vec::new();
    for m in [9usize, 10] {
        let mut r = rig();
        r.dry();
        r.model(0, m);
        r.key(36, 100);
        r.secs(0.05);
        r.key(36, 0);
        f.push(mono(&r.secs(0.6)));
    }
    let d: f32 = f[0].iter().zip(&f[1]).map(|(a, b)| (a - b).abs()).sum::<f32>() / f[0].len() as f32;
    assert!(d > 0.01, "the kits differ by {d}");
}

#[test]
fn the_voice_input_drives_the_vocoder() {
    let mut r = rig();
    r.dry();
    r.model(0, 7);
    let src = r.bus.register("Test Voice");
    let idx = r.bus.index_of("Test Voice").unwrap();
    assert!(r.a.set_audio_input(0, Some(idx)));
    r.sh().set(V_IN, 0.0);
    r.key(48, 100);
    let mut out = Vec::new();
    let mut metered = 0.0f32;
    for b in 0..80 {
        {
            let mut s = src.lock().unwrap();
            s.clear();
            for i in 0..FR {
                let t = (b * FR + i) as f32 / SR;
                s.push((t * 2.0 * std::f32::consts::PI * 180.0).sin() * 0.25 * (1.0 + (t * 6.0).sin()));
            }
        }
        out.extend(mono(&r.run(1)));
        metered = metered.max(r.sh().in_level.get());
    }
    assert!(metered > 0.05, "the input is metered ({metered})");
    assert!(peak(&out) > 0.02 && out.iter().all(|v| v.is_finite()));
}

// ---------------------------------------------------------------- arpeggiator and sequencer

fn trace_on(r: &mut Rig) {
    r.p.trace = Some(Vec::new());
}

fn ons(r: &Rig) -> Vec<(i64, u8)> {
    r.p.trace.as_ref().unwrap().iter().filter_map(|(t, k)| if let Kind::On { note, .. } = k { Some((*t, *note)) } else { None }).collect()
}
fn offs(r: &Rig) -> Vec<(i64, u8)> {
    r.p.trace.as_ref().unwrap().iter().filter_map(|(t, k)| if let Kind::Off { note, .. } = k { Some((*t, *note)) } else { None }).collect()
}

#[test]
fn the_arpeggiator_steps_on_the_exact_sample_in_every_mode() {
    for (mode, want) in [(1usize, vec![48u8, 52, 55, 48, 52, 55]), (2, vec![55, 52, 48, 55, 52, 48]), (3, vec![48, 52, 55, 52, 48, 52]), (5, vec![48, 52, 55, 48, 52, 55])] {
        let mut r = rig();
        r.dry();
        r.model(0, 4);
        r.pick(A_MODE, mode);
        r.pick(A_RATE, 3); // 1/16
        r.pick(A_OCT, 0);
        r.real(A_GATE, 50.0);
        r.real(A_SWING, 0.0);
        r.pick(G_OCT, 2);
        for n in [48u8, 52, 55] {
            r.key(n, 100);
        }
        trace_on(&mut r);
        r.start();
        r.secs(2.0);
        let o = ons(&r);
        let notes: Vec<u8> = o.iter().take(6).map(|x| x.1).collect();
        assert_eq!(notes, want, "mode {mode}");
        // 120 bpm, sixteenths: 6000 samples apart exactly
        for w in o.windows(2).take(12) {
            assert_eq!(w[1].0 - w[0].0, 6000, "mode {mode}: steps are {} apart", w[1].0 - w[0].0);
        }
        // the gate is half a step
        let f = offs(&r);
        assert!(f.iter().any(|(t, _)| (*t - o[0].0 - 3000).abs() <= 1), "mode {mode}: gate length");
    }
}

#[test]
fn arp_swing_and_octaves() {
    let mut r = rig();
    r.dry();
    r.model(0, 4);
    r.pick(A_MODE, 1);
    r.pick(A_RATE, 3);
    r.pick(A_OCT, 1); // two octaves
    r.real(A_SWING, 50.0);
    r.pick(G_OCT, 2);
    for n in [48u8, 52] {
        r.key(n, 100);
    }
    trace_on(&mut r);
    r.start();
    r.secs(1.5);
    let o = ons(&r);
    let notes: Vec<u8> = o.iter().take(5).map(|x| x.1).collect();
    assert_eq!(notes, vec![48, 52, 60, 64, 48], "two octaves");
    assert_eq!(o[1].0 - o[0].0, 6000 + 3000, "odd steps are late by half a step at 50% swing");
    assert_eq!(o[2].0 - o[1].0, 6000 - 3000);
}

#[test]
fn the_pattern_sequencer_plays_notes_accents_slides_ties_and_ratchets() {
    let mut r = rig();
    r.dry();
    r.model(0, 0);
    r.pick(S_ON, 1);
    r.pick(S_RATE, 3);
    r.real(S_LEN, 16.0);
    r.real(S_GATE, 50.0);
    // step 1: C2 accent; step 2: ratchet 3; step 3: slide into 4; step 5: tied
    let st = |note, accent, slide, tie, ratchet| Step { note, on: true, accent, slide, tie, ratchet };
    let steps = [
        (0, st(36, true, false, false, 1)),
        (1, st(40, false, false, false, 3)),
        (2, st(43, false, false, false, 1)),
        (3, st(47, false, true, false, 1)),
        (5, st(38, false, false, true, 1)),
        (6, st(38, false, false, false, 1)),
    ];
    for i in 0..16 {
        r.a.put_step(i, Step { note: 36, on: false, accent: false, slide: false, tie: false, ratchet: 1 });
    }
    for (i, s) in steps {
        r.a.put_step(i, s);
    }
    trace_on(&mut r);
    r.start();
    r.secs(2.7);
    let t = r.p.trace.as_ref().unwrap();
    let ons_: Vec<(i64, u8, bool, bool)> = t.iter().filter_map(|(t, k)| if let Kind::On { note, legato, accent, .. } = k { Some((*t, *note, *legato, *accent)) } else { None }).collect();
    let first = ons_[0].0;
    assert!(first <= 600, "the first step lands at the start ({first})");
    assert!(ons_[0].3, "accent");
    let r3: Vec<_> = ons_.iter().filter(|o| o.1 == 40).take(3).collect();
    assert_eq!(r3.len(), 3);
    assert_eq!(r3[1].0 - r3[0].0, 2000, "a ratchet of three splits the step in three");
    assert!(ons_.iter().any(|o| o.1 == 47 && o.2), "slide is legato");
    let offs_: Vec<(i64, u8)> = t.iter().filter_map(|(t, k)| if let Kind::Off { note, .. } = k { Some((*t, *note)) } else { None }).collect();
    let on5 = ons_.iter().find(|o| o.1 == 38).unwrap();
    let off5 = offs_.iter().find(|o| o.1 == 38 && o.0 > on5.0).unwrap();
    assert!(off5.0 - on5.0 > 6000, "a tied note is held beyond its step ({})", off5.0 - on5.0);
    let a0: Vec<i64> = ons_.iter().filter(|o| o.1 == 43).map(|o| o.0).collect();
    assert_eq!(a0[1] - a0[0], 16 * 6000, "the pattern repeats after 16 steps exactly");
}

#[test]
fn drum_pattern_timing_is_sample_exact() {
    let mut r = rig();
    r.dry();
    r.model(0, 9);
    r.pick(S_ON, 1);
    r.pick(S_RATE, 3);
    r.real(S_LEN, 16.0);
    for l in 1..8 {
        r.sh().set(DR_LANE + l, 0.0);
    }
    r.start();
    let x = mono(&r.secs(4.1));
    // every later kick is the first one again, a whole number of sixteenths later: find each by correlation
    let tpl = &x[..3000];
    assert!(peak(tpl) > 0.05, "the first kick sounds at the start ({})", peak(tpl));
    for k in 1..8usize {
        let centre = k * 24_000;
        let mut best = (f32::MIN, 0usize);
        for lag in centre - 60..centre + 60 {
            let c: f32 = tpl.iter().zip(&x[lag..lag + 3000]).map(|(a, b)| a * b).sum();
            if c > best.0 {
                best = (c, lag);
            }
        }
        assert!((best.1 as i64 - centre as i64).abs() <= 1, "kick {k} is at {} not {centre}", best.1);
    }
}

#[test]
fn the_sequencer_follows_the_transport_tempo() {
    let mut r = rig();
    r.dry();
    r.model(0, 9);
    r.pick(S_ON, 1);
    r.pick(S_RATE, 3);
    r.sh().transport.set_bpm(150.0);
    r.start();
    trace_on(&mut r);
    r.secs(2.0);
    let o: Vec<(i64, u8)> = r.p.trace.as_ref().unwrap().iter().filter_map(|(t, k)| if let Kind::On { note: 36, src: Src::Drum, .. } = k { Some((*t, 36)) } else { None }).collect();
    assert!(o.len() > 4);
    assert_eq!(o[1].0 - o[0].0, 4 * 4800, "kicks one beat (19200 samples) apart at 150 bpm");
}

#[test]
fn stopping_the_transport_releases_the_sequencer() {
    let mut r = rig();
    r.dry();
    r.model(0, 4);
    r.pick(S_ON, 1);
    r.pick(S_RATE, 3);
    r.a.put_step(0, Step { note: 36, on: true, accent: false, slide: false, tie: true, ratchet: 1 });
    r.start();
    r.secs(0.5);
    r.sh().transport.stop();
    r.sh().transport.end_block(0, SR);
    let x = mono(&r.secs(4.0));
    assert!(peak(&x[x.len() - 7200..]) < 0.005, "silent after stop: {}", peak(&x[x.len() - 7200..]));
}

// ---------------------------------------------------------------- layers

#[test]
fn stack_and_split_play_two_models() {
    let mut r = rig();
    r.dry();
    r.model(0, 0);
    r.model(1, 6);
    r.pick(G_LAYERS, 1);
    r.key(57, 100);
    r.secs(0.4);
    assert!(r.sh().voices.load(Ordering::Relaxed) >= 2, "two models sound together");
    r.key(57, 0);
    r.secs(3.0);
    r.pick(G_LAYERS, 2);
    r.real(G_SPLIT, 60.0);
    r.key(48, 100);
    r.secs(0.3);
    let a = r.sh().env[0].get();
    let b = r.sh().env[1].get();
    assert!(a > 0.05 && b < 0.001, "below the split only A sounds ({a}, {b})");
    r.key(48, 0);
    r.secs(3.0);
    r.key(72, 100);
    r.secs(0.3);
    assert!(r.sh().env[1].get() > 0.05, "above the split B sounds");
}

#[test]
fn a_drum_layer_and_a_bass_layer_split_the_sequencer_by_kind() {
    let mut r = rig();
    r.dry();
    r.model(0, 9);
    r.model(1, 4);
    r.pick(G_LAYERS, 1);
    r.pick(S_ON, 1);
    r.pick(S_TARGET, 2);
    r.pick(S_RATE, 3);
    r.start();
    trace_on(&mut r);
    r.secs(1.0);
    let t = r.p.trace.as_ref().unwrap();
    assert!(t.iter().any(|(_, k)| matches!(k, Kind::On { src: Src::Drum, .. })));
    assert!(t.iter().any(|(_, k)| matches!(k, Kind::On { src: Src::Seq, .. })));
}

// ---------------------------------------------------------------- effects

#[test]
fn the_tape_echo_repeats_at_the_synced_time_and_decays() {
    let mut r = rig();
    r.dry();
    r.model(0, 9);
    r.sh().set(T_MIX, 1.0);
    r.pick(T_SYNC, 3); // 1/8 = 0.25 s at 120 bpm
    r.real(T_FB, 0.5);
    r.real(T_WOW, 0.0);
    r.pick(T_HEADS, 0);
    r.key(36, 100);
    r.secs(0.04);
    r.key(36, 0);
    let x = mono(&r.secs(2.0));
    let env: Vec<f32> = x.chunks(480).map(peak).collect();
    let around = |t: f32| {
        let c = (t * 100.0) as usize;
        env[c.saturating_sub(4)..(c + 5).min(env.len())].iter().fold(0.0f32, |m, v| m.max(*v))
    };
    let (r1, r2) = (around(0.25), around(0.5));
    assert!(r1 > 0.02, "first repeat {r1}");
    assert!(r2 < r1 && r2 > 0.003, "second repeat {r2} below {r1}");
}

#[test]
fn the_tape_echo_is_stable_at_full_feedback_and_never_denormal() {
    let mut e = TapeEcho::new();
    let p = EchoP { mix: 1.0, time: 0.31, fb: 1.0, tone: 0.5, wow: 1.0, drive: 1.0, heads: 7, sr: SR };
    let mut rng = dsp::Rng::new(5);
    let mut mx = 0.0f32;
    for i in 0..(SR as usize * 20) {
        let x = if i < 4800 { rng.next() * 0.8 } else { 0.0 };
        let (l, r) = e.process(&p, x, x);
        assert!(l.is_finite() && r.is_finite(), "non-finite at {i}");
        mx = mx.max(l.abs()).max(r.abs());
        if i > 100_000 {
            assert!(l == 0.0 || l.abs() > 1e-30, "denormal {l} at {i}");
        }
    }
    assert!(mx < 4.0, "bounded: {mx}");
    let mut e = TapeEcho::new();
    let p = EchoP { fb: 0.5, wow: 0.0, ..p };
    let mut last = 0.0f32;
    for i in 0..(SR as usize * 12) {
        let x = if i < 100 { 0.5 } else { 0.0 };
        let (l, _) = e.process(&p, x, x);
        if i > SR as usize * 11 {
            last = last.max(l.abs());
        }
    }
    assert!(last < 1e-3, "tail {last}");
}

#[test]
fn modulation_effects_and_reverb_are_stable_and_audible() {
    for kind in 1..4usize {
        let mut m = ModFx::new();
        let p = ModP { kind, rate: 0.8, depth: 0.7, fb: 0.6, mix: 0.5, sr: SR };
        let mut rng = dsp::Rng::new(9);
        let mut d = 0.0f32;
        for i in 0..SR as usize * 2 {
            let x = (i as f32 * 0.03).sin() * 0.4 + rng.next() * 0.05;
            let (l, r) = m.process(&p, x, x);
            assert!(l.is_finite() && r.is_finite() && l.abs() < 3.0);
            d += (l - x).abs();
        }
        assert!(d > 100.0, "kind {kind} changes the sound ({d})");
    }
    let mut rv = Reverb::new();
    rv.set_rate(SR);
    let mut tail = 0.0f32;
    for i in 0..SR as usize * 10 {
        let x = if i == 0 { 1.0 } else { 0.0 };
        let (l, r) = rv.process(0.9, 0.5, x, x);
        assert!(l.is_finite() && r.is_finite());
        if i > SR as usize * 9 {
            tail = tail.max(l.abs()).max(r.abs());
        }
    }
    assert!(tail < 0.01, "the room dies away ({tail})");
}

#[test]
fn the_pump_ducks_on_the_clock_and_on_the_kick() {
    let env_of = |x: &[f32]| -> Vec<f32> { x.chunks(480).map(rms).collect() };
    let mut r = rig();
    r.dry();
    r.model(0, 2);
    r.pick(P_SRC, 2);
    r.real(P_DEPTH, 1.0);
    r.pick(P_DIV, 0);
    r.real(P_REL, 0.25);
    r.key(48, 100);
    r.start();
    r.secs(1.0);
    let x = mono(&r.secs(2.0));
    let e = env_of(&x);
    let (lo, hi) = e.iter().fold((9.0f32, 0.0f32), |a, v| (a.0.min(*v), a.1.max(*v)));
    assert!(lo < hi * 0.35, "the pump dips the pad ({lo} vs {hi})");
    let dips: Vec<usize> = (1..e.len() - 1).filter(|i| e[*i] < hi * 0.4 && e[*i] <= e[i - 1] && e[*i] < e[i + 1]).collect();
    assert!(dips.len() >= 3, "{dips:?}");
    // keyed by the kick played by the pattern on the other layer
    let mut r = rig();
    r.dry();
    r.model(0, 9);
    r.model(1, 2);
    r.pick(G_LAYERS, 1);
    r.pick(P_SRC, 1);
    r.real(P_DEPTH, 1.0);
    r.pick(S_ON, 1);
    r.pick(S_TARGET, 2);
    r.sh().set(G_LEVEL_A, 0.0);
    r.key(48, 100);
    r.start();
    let x = mono(&r.secs(3.0));
    let e = env_of(&x[24_000..]);
    let (lo, hi) = e.iter().fold((9.0f32, 0.0f32), |a, v| (a.0.min(*v), a.1.max(*v)));
    assert!(lo < hi * 0.5, "kick-keyed ducking ({lo} vs {hi})");
}

#[test]
fn the_master_sweep_the_limiter_and_the_level_work() {
    let level = |sweep: f32| {
        let mut r = rig();
        r.dry();
        r.model(0, 2);
        r.sh().set(F_SWEEP, sweep);
        r.key(60, 100);
        r.secs(0.5);
        rms(&mono(&r.secs(0.5)))
    };
    let (flat, low, high) = (level(0.5), level(0.05), level(0.95));
    assert!(low < flat * 0.9 && high < flat * 1.05, "sweeps cut: flat {flat}, low-pass side {low}, high-pass side {high}");
    let mut r = rig();
    r.dry();
    r.model(0, 1);
    r.sh().set(G_MASTER, 1.0);
    r.sh().set(L_DRIVE, 1.0);
    for n in 36u8..72 {
        r.key(n, 127);
    }
    let x = r.secs(1.0);
    assert!(peak(&x) <= 1.0, "limited peak {}", peak(&x));
}

// ---------------------------------------------------------------- scenes

#[test]
fn scenes_store_everything_and_recall_it() {
    let mut r = rig();
    r.model(0, 5);
    r.sh().set(panel(0, 3), 0.9);
    r.a.pick_model(1, 3);
    r.sh().set(T_FB, 0.8);
    r.a.store_scene(0);
    let saved = r.sh().snapshot();
    r.model(0, 9);
    r.sh().set(T_FB, 0.1);
    r.pick(A_MODE, 4);
    r.a.store_scene(1);
    r.a.recall_scene(0);
    let now = r.sh().snapshot();
    for i in 0..N_PARAMS {
        if in_scene(i) {
            assert!((saved[i] - now[i]).abs() < 1e-6, "{} came back as {} not {}", defs()[i].label, now[i], saved[i]);
        }
    }
    let dir = r.a.save_dir.clone();
    let b = PomplemouseApp::with_dir(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), Arc::new(Clock::new()), dir);
    assert!(b.scenes.get(0).is_some() && b.scenes.get(1).is_some() && b.scenes.get(2).is_none(), "scenes survive a restart");
}

#[test]
fn a_morph_glides_the_knobs_and_switches_the_choices_half_way() {
    let mut r = rig();
    r.model(0, 0);
    r.sh().set(T_FB, 0.2);
    r.a.store_scene(0);
    r.model(0, 6);
    r.sh().set(T_FB, 0.8);
    r.a.store_scene(1);
    r.pick(SC_MORPH, 2); // 2 bars: 4 s at 120 bpm
    r.a.recall_scene(0);
    assert!(r.a.morph.is_some());
    r.a.morph = None;
    let s0 = r.a.scenes.get(0).unwrap().vals.clone();
    r.a.apply(&s0);
    r.a.recall_scene(1);
    assert!(r.a.morph.is_some());
    r.a.morph_for(1.0);
    assert_eq!(r.sh().models()[0], 0, "the model has not switched a quarter of the way in");
    assert!((r.sh().n(T_FB) - 0.35).abs() < 0.05, "the feedback knob is a quarter of the way: {}", r.sh().n(T_FB));
    r.a.morph_for(1.5);
    assert_eq!(r.sh().models()[0], 6, "the model switches after half way");
    r.a.morph_for(2.0);
    assert!(r.a.morph.is_none());
    assert!((r.sh().n(T_FB) - 0.8).abs() < 1e-4);
}

#[test]
fn a_morph_makes_no_clicks_through_the_audio() {
    let mut r = rig();
    r.dry();
    r.model(0, 1);
    r.a.store_scene(0);
    r.model(0, 2);
    r.sh().set(panel(0, 2), 0.9);
    r.a.store_scene(1);
    r.pick(SC_MORPH, 1);
    let s0 = r.a.scenes.get(0).unwrap().vals.clone();
    r.a.apply(&s0);
    r.key(48, 100);
    r.a.recall_scene(1);
    let mut out = Vec::new();
    for _ in 0..120 {
        r.a.morph_for(1.0 / 60.0);
        out.extend(mono(&r.secs(1.0 / 60.0)));
    }
    assert!(out.iter().all(|v| v.is_finite()) && peak(&out) < 1.3);
}

// ---------------------------------------------------------------- the app

#[test]
fn state_round_trips_through_the_instance_params() {
    let mut r = rig();
    r.model(0, 8);
    r.model(1, 11);
    r.pick(A_MODE, 3);
    r.real(T_FB, 0.62);
    r.sh().set(panel(1, 4), 0.37);
    r.a.put_step(3, Step { note: 50, on: true, accent: true, slide: false, tie: false, ratchet: 2 });
    let saved = r.a.instance_params();
    let mut b = rig();
    b.a.restore_params(&saved);
    let (x, y) = (r.sh().snapshot(), b.sh().snapshot());
    for i in 0..N_PARAMS {
        if i != SC_CUR {
            assert!((x[i] - y[i]).abs() < 1e-5, "{}: {} vs {}", defs()[i].label, x[i], y[i]);
        }
    }
}

#[test]
fn the_same_input_gives_the_same_audio() {
    let play = || {
        let mut r = rig();
        r.model(0, 1);
        r.pick(A_MODE, 1);
        r.sh().set(T_MIX, 0.4);
        r.sh().set(R_MIX, 0.3);
        r.pick(M_TYPE, 1);
        for n in [48u8, 55, 60] {
            r.key(n, 100);
        }
        r.start();
        r.secs(2.0)
    };
    let (a, b) = (play(), play());
    assert!(a == b, "two identical runs differ");
}

#[test]
fn the_audio_thread_never_allocates() {
    for m in 0..N_MODELS {
        let mut r = rig();
        r.model(0, m);
        r.model(1, (m + 5) % N_MODELS);
        r.pick(G_LAYERS, 1);
        r.pick(A_MODE, 1);
        r.sh().set(T_MIX, 0.5);
        r.sh().set(R_MIX, 0.5);
        r.pick(M_TYPE, 2);
        r.pick(P_SRC, 3);
        for n in [48u8, 52, 55, 60] {
            r.key(n, 100);
        }
        r.start();
        r.secs(0.3);
        let mut buf = vec![0.0f32; FR * 2];
        for _ in 0..40 {
            let ((), n) = alloc_guard::count(|| r.p.process(&mut buf, 2, SR));
            assert_eq!(n, 0, "model {} allocated {n} times", NAMES[m]);
        }
    }
}

#[test]
fn midi_keys_pads_and_the_sustain_pedal_reach_the_voices() {
    let mut r = rig();
    r.dry();
    r.model(0, 11);
    let mut i = Input::default();
    i.midi_keys.0[60] = 90;
    r.a.tick(&i);
    r.secs(0.2);
    assert!(r.sh().voices.load(Ordering::Relaxed) >= 1);
    let mut i = Input::default();
    i.shoulders[0] = true;
    r.a.tick(&i);
    r.secs(0.5);
    assert!(r.sh().voices.load(Ordering::Relaxed) >= 1, "the piano sustains under the pedal");
    let mut i = Input::default();
    i.grid[5] = true;
    r.a.tick(&i);
    assert!(r.sh().key_vel[57].load(Ordering::Relaxed) > 0, "pad 6 (second row from the top, second from the left) is note 48 + 9");
    r.model(0, 9);
    let mut i = Input::default();
    i.grid[1] = true;
    r.a.tick(&i);
    assert!(r.sh().key_vel[LANE_NOTES[1] as usize].load(Ordering::Relaxed) > 0, "drum models put the pads on the lanes");
}

#[test]
fn the_mod_jacks_and_outputs_work() {
    let mut r = rig();
    r.dry();
    r.model(0, 4);
    r.key(48, 100);
    r.secs(0.3);
    assert!(r.modbus.peek_source(r.a.src[0]) > 0.5, "the gate output is high while a note sounds");
    assert!(r.modbus.peek_source(r.a.src[2]) > 0.05, "the envelope output follows");
    r.key(48, 0);
    r.secs(4.0);
    assert!(r.modbus.peek_source(r.a.src[0]) < 0.5, "and falls");
    let level = |cv: f32| {
        let mut r = rig();
        r.dry();
        r.model(0, 0);
        r.sh().set(panel(0, m_ladder::CUTOFF), 0.3);
        r.sh().set(panel(0, m_ladder::ENVAMT), 0.0);
        r.modbus.cv_write("Pomplemouse: Cutoff", cv);
        r.key(45, 100);
        r.secs(0.4);
        brightness(&mono(&r.secs(0.4)))
    };
    assert!(level(0.9) > level(0.0) * 1.3, "a cutoff CV opens the filter");
}

// ---------------------------------------------------------------- the screen

#[test]
fn every_page_draws_and_every_touch_target_is_big_enough() {
    let mut r = rig();
    for m in 0..N_MODELS {
        r.model(0, m);
        for v in ui::View::ALL {
            r.a.ui.view = v;
            for sub in 0..3 {
                let ix = r.a.ui.sub_ix();
                r.a.ui.sub[ix] = sub;
                r.a.paint();
                assert!(!r.a.ui.zones.is_empty());
                for z in &r.a.ui.zones {
                    assert!(z.w >= 36 && z.h >= 36, "{:?} {} sub {sub}: {:?} is {}x{}", v, NAMES[m], z.hit, z.w, z.h);
                    assert!(z.x >= 0 && z.y >= 0 && z.x + z.w <= 800 && z.y + z.h <= 480, "{:?}: {:?} leaves the screen", v, z.hit);
                }
            }
        }
    }
}

#[test]
fn touching_the_screen_does_what_it_shows() {
    let mut r = rig();
    let press = |r: &mut Rig, h: ui::Hit| {
        r.a.paint();
        let z = r.a.ui.zones.iter().find(|z| z.hit == h).copied().unwrap_or_else(|| panic!("no zone for {h:?}"));
        let (x, y) = ((z.x + z.w / 2) as f32, (z.y + z.h / 2) as f32);
        r.a.slint_pointer_pick(x, y);
        r.a.slint_pointer_pick(-1.0, -1.0);
    };
    press(&mut r, ui::Hit::Model(6));
    assert_eq!(r.sh().models()[0], 6);
    press(&mut r, ui::Hit::Edit(1));
    press(&mut r, ui::Hit::Model(9));
    assert_eq!(r.sh().models()[1], 9);
    assert!(r.sh().n(G_LAYERS) > 0.0, "choosing B switches the layers on");
    press(&mut r, ui::Hit::Tab(ui::View::Seq));
    press(&mut r, ui::Hit::Step(2));
    press(&mut r, ui::Hit::Op(ui::StepOp::Accent));
    assert!(unpack_step(r.sh().n(PAT_NOTE + 2), r.sh().n(PAT_FLAG + 2)).accent);
    press(&mut r, ui::Hit::Sub(1));
    press(&mut r, ui::Hit::Lane(3, 1));
    assert!(real_k(PKind::Bits(65535), r.sh().n(DR_LANE + 3)) as u32 >> 1 & 1 != 0);
    press(&mut r, ui::Hit::Tab(ui::View::Scenes));
    press(&mut r, ui::Hit::Store);
    press(&mut r, ui::Hit::Scene(3));
    assert!(r.a.scenes.get(3).is_some());
    press(&mut r, ui::Hit::Tab(ui::View::Fx));
    let before = r.sh().n(T_SYNC);
    press(&mut r, ui::Hit::Knob(T_SYNC));
    assert!(r.sh().n(T_SYNC) != before, "tapping a stepped control steps it");
    press(&mut r, ui::Hit::Play);
    assert!(r.sh().transport.running());
}

#[test]
fn hardware_navigation_reaches_every_control() {
    let mut r = rig();
    r.a.ui.view = ui::View::Panel;
    r.a.paint();
    let n = r.a.ui.items.len();
    assert!(n >= 14, "{n} focusable items");
    let before = r.sh().snapshot();
    for _ in 0..3 {
        let mut i = Input::default();
        i.navigation_steps = 1;
        r.a.tick(&i);
        r.a.paint();
    }
    let mut i = Input::default();
    i.knob2 = 3;
    r.a.tick(&i);
    assert!(r.sh().snapshot() != before, "knob 2 edits the focused control");
    let mut i = Input::default();
    i.shoulder_press[1] = true;
    r.a.tick(&i);
    assert_eq!(r.a.ui.view, ui::View::Arp);
}

#[test]
fn text_has_enough_contrast() {
    use skin::*;
    let lum = |c: u32| {
        let f = |s: u32| {
            let v = ((c >> s) & 255) as f32 / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(16) + 0.7152 * f(8) + 0.0722 * f(0)
    };
    let ratio = |a: u32, b: u32| {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    };
    for (fg, bg, what) in [(CREAM, PLUM_DEEP, "cream on plum"), (DIM, PLUM_DEEP, "dim on plum"), (PLUM_DEEP, CORAL, "plum on coral"), (PLUM_DEEP, ORANGE, "plum on orange"), (PLUM_DEEP, GOLD, "plum on gold"), (PLUM_DEEP, PINK, "plum on pink"), (PLUM_DEEP, TEAL, "plum on teal"), (GOLD, PLUM_DEEP, "gold on plum"), (TEAL, PLUM_DEEP, "teal on plum"), (CREAM, PLUM, "cream on plum 2")] {
        assert!(ratio(fg, bg) >= 4.5, "{what}: {:.2}", ratio(fg, bg));
    }
}

#[test]
fn the_menu_rows_are_consistent() {
    let r = rig();
    let rows = r.a.slint_rows();
    assert_eq!(rows.len(), r.a.slint_row_shapes().len());
    assert!(rows.iter().any(|x| x.0 == crate::clock::TRANSPORT_LABEL));
    let labels: Vec<_> = rows.iter().map(|x| x.0.clone()).collect();
    let mut u = labels.clone();
    u.sort();
    u.dedup();
    assert_eq!(u.len(), labels.len(), "row labels are unique");
}

/// `cargo test --release --lib pomplemouse::tests::cpu_per_model -- --ignored --nocapture`
/// Renders 10 s of a full chord per model (all effects on) and prints the share of one host core.
#[test]
#[ignore]
fn cpu_per_model() {
    for m in 0..N_MODELS {
        let mut r = rig();
        r.model(0, m);
        r.sh().set(T_MIX, 0.3);
        r.sh().set(R_MIX, 0.3);
        r.pick(M_TYPE, 1);
        r.pick(P_SRC, 3);
        let notes: Vec<u8> = if MODELS[m].arch == Arch::Drum { LANE_NOTES.to_vec() } else { vec![48, 52, 55, 59, 62, 65, 69, 72] };
        for n in &notes {
            r.key(*n, 100);
        }
        let _ = r.secs(0.5);
        let t = std::time::Instant::now();
        let _ = r.secs(10.0);
        let share = t.elapsed().as_secs_f32() / 10.0 * 100.0;
        println!("CPU {:<12} {:5.2} % of one core (8 notes, tape + chorus + reverb + pump on)", MODELS[m].name, share);
    }
    let mut r = rig();
    r.model(0, 1);
    r.model(1, 6);
    r.sh().set(G_LAYERS, 0.5);
    for n in [48u8, 52, 55, 59, 62, 65] {
        r.key(n, 100);
    }
    let t = std::time::Instant::now();
    let _ = r.secs(10.0);
    println!("CPU STACK CHORUS+KEYS {:5.2} %", t.elapsed().as_secs_f32() * 10.0);
}

#[test]
fn the_note_pads_rise_from_the_bottom_left_to_the_top_right() {
    let r = rig();
    let note = |pad: usize| r.a.pad_note_for(pad);
    assert_eq!((note(12), note(15), note(0), note(3)), (48, 51, 60, 63), "bottom row 48..51, top row 60..63");
    let ranked: Vec<u8> = (0..16).map(|k| note(crate::pad_order::pad_of(k))).collect();
    assert!(ranked.windows(2).all(|w| w[0] < w[1]), "{ranked:?}");
}
