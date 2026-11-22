//! Etch's tests: the pattern model, the humanising, the library, editing and recording, the audio engine, the motor's
//! tracking of the curve (the owner's requirement: the platter moves at the rate of the curve on the screen), saving, and
//! the touch screen.

use super::control::*;
use super::edit::*;
use super::engine::*;
use super::humanise::*;
use super::library;
use super::model::*;
use super::record::*;
use super::ui::*;
use super::*;
use crate::ui_kit::{Face, H, W};

/// Audio frames to one tick of the screen.
pub const TICK_FRAMES: usize = 1600;
const SR: f64 = 48_000.0;

pub struct Rig {
    pub app: EtchApp,
    pub eng: Box<Engine>,
    pub out: Vec<f32>,
    pub input: Input,
    /// Every audio block's cost, microseconds.
    pub block_us: Vec<f64>,
    /// How far the playhead (the transport's beat) and the audio clock differ after each tick, in frames.
    pub clock_gap: Vec<f64>,
}

impl Rig {
    pub fn new() -> Rig {
        let app = EtchApp::bare(Arc::new(Clock::new()));
        Rig { app, eng: Engine::new(SR as f32), out: Vec::new(), input: Input::default(), block_us: Vec::new(), clock_gap: Vec::new() }
    }
    pub fn audio(&mut self, frames: usize) {
        let sh = Arc::clone(&self.app.sh);
        self.eng.begin(&sh, self.app.own.reading());
        let (mut l, mut r) = ([0.0f32; CHUNK], [0.0f32; CHUNK]);
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(256).min(CHUNK);
            let snap = self.app.transport.snap();
            let t = std::time::Instant::now();
            self.eng.run(&sh, &snap, &mut l[..n], &mut r[..n]);
            self.block_us.push(t.elapsed().as_secs_f64() * 1e6);
            self.app.transport.end_block(n, SR as f32);
            self.out.extend_from_slice(&l[..n]);
            done += n;
        }
    }
    pub fn tick(&mut self) {
        let i = self.input;
        self.app.tick(&i);
        self.audio(TICK_FRAMES);
        // the screen's playhead against the audio thread's clock
        let snap = self.app.transport.snap();
        if snap.running {
            let spb = 60.0 / snap.bpm as f64;
            let gap = (snap.beat - self.app.sh.beat_end()) * spb * SR;
            self.clock_gap.push(gap);
        }
    }
    pub fn run(&mut self, ticks: usize) {
        for _ in 0..ticks {
            self.tick();
        }
    }
    pub fn seconds(&mut self, s: f32) {
        self.run((s * 30.0).round() as usize);
    }
    pub fn tap(&mut self, pad: usize) {
        self.input.grid[pad] = true;
        self.run(1);
        self.input.grid[pad] = false;
        self.run(1);
    }
    pub fn touch(&mut self, x: f32, y: f32) {
        self.app.pointer(x, y);
        self.run(1);
        self.app.pointer(-1.0, -1.0);
        self.run(1);
    }
    pub fn touch_hit(&mut self, id: HitId) {
        let h = hits(self.app.menu, 8).into_iter().find(|h| h.id == id).unwrap_or_else(|| panic!("{id:?} is on the screen"));
        let (x, y) = h.centre();
        self.touch(x, y);
    }
    /// A rig playing `pat` at `bpm` with the torque limit at `torque` percent (humanising off).
    pub fn playing(pat: Pattern, bpm: i32, torque: i32) -> Rig {
        let mut r = Rig::new();
        r.app.pat = pat;
        r.app.gen += 1;
        r.app.sh.t.set(P_TEMPO, bpm);
        r.app.sh.t.set(P_TORQUE, torque);
        r.app.sh.t.set(H_ON, 0);
        r.app.set_mode(M_PLAY as usize);
        r.run(2);
        r.app.toggle_play();
        r
    }
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}

fn entry(name: &str) -> &'static library::Entry {
    library::all().iter().find(|e| e.name == name).unwrap_or_else(|| panic!("{name} is in the library"))
}

fn deg(rad: f64) -> f64 {
    rad.to_degrees()
}

// ---------------------------------------------------------------------------------------------- the pattern

#[test]
fn a_blank_pattern_is_valid_at_every_length() {
    for bars in 1..=4 {
        let p = Pattern::blank(bars);
        assert_eq!(p.validate(), Ok(()), "{bars} bars");
        assert_eq!(p.len(), bars as f32 * 4.0);
    }
}

#[test]
fn every_library_pattern_survives_text() {
    for e in library::all() {
        let back = Pattern::from_text(&e.pattern.to_text()).unwrap_or_else(|| panic!("{} reads back", e.name));
        assert_eq!(back.validate(), Ok(()), "{}", e.name);
        assert_eq!(back.nodes.len(), e.pattern.nodes.len());
        assert_eq!(back.gates.len(), e.pattern.gates.len());
        for (a, b) in back.nodes.iter().zip(&e.pattern.nodes) {
            assert!((a.t - b.t).abs() < 1e-3 && (a.p - b.p).abs() < 1e-3 && a.smooth == b.smooth, "{}", e.name);
        }
    }
}

#[test]
fn garbage_is_made_valid_or_refused() {
    assert!(Pattern::from_text("").is_none());
    assert!(Pattern::from_text("x|y|z").is_none());
    let mut p = Pattern::blank(2);
    p.bpm = 900;
    p.swing = 200;
    p.bars = 9;
    p.nodes = vec![Node { t: 5.0, p: 99.0, smooth: true }, Node { t: -3.0, p: f32::NAN, smooth: false }, Node { t: 5.0, p: 0.0, smooth: true }];
    p.gates = vec![Gate { t0: 3.0, t1: 1.0, level: 7.0, attack: -1.0, release: 99.0 }, Gate::open(0.0, 1000.0)];
    p.name = "a very long name that cannot be kept in full".into();
    p.sanitise();
    assert_eq!(p.validate(), Ok(()), "{p:?}");
}

#[test]
fn the_curve_passes_through_its_nodes_and_never_overshoots_them() {
    for e in library::all() {
        let r = Rendered::plain(&e.pattern);
        for n in &e.pattern.nodes {
            assert!((r.pos(n.t) - n.p).abs() < 1e-3, "{} at node {}", e.name, n.t);
        }
        for w in e.pattern.nodes.windows(2) {
            let (lo, hi) = (w[0].p.min(w[1].p), w[0].p.max(w[1].p));
            for k in 0..=20 {
                let t = w[0].t + (w[1].t - w[0].t) * k as f32 / 20.0;
                let v = r.pos(t);
                assert!(v >= lo - 1e-3 && v <= hi + 1e-3, "{} overshoots between {}..{}: {v}", e.name, w[0].t, w[1].t);
            }
        }
    }
}

#[test]
fn swing_warps_and_unwarps() {
    for s in [0.0f32, 0.1, 0.2, 0.33] {
        for k in 0..=64 {
            let t = k as f32 * 0.0625;
            assert!((unwarp(warp(t, s), s) - t).abs() < 1e-3, "swing {s} at {t}");
        }
        assert!((warp(1.0, s) - 1.0).abs() < 1e-4, "a beat is a beat");
    }
}

// ---------------------------------------------------------------------------------------------- the library

#[test]
fn the_library_is_twenty_four_original_patterns_in_three_categories() {
    let all = library::all();
    assert_eq!(all.len(), 24);
    for c in 0..library::CATEGORIES.len() {
        assert_eq!(library::count_of(c), 8, "{}", library::CATEGORIES[c]);
        assert_eq!(library::of_category(c).len(), 8);
    }
    let mut names: Vec<&str> = all.iter().map(|e| e.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 24, "names are unique");
    for want in ["BABY", "FORWARD", "BACKSPIN-FORWARD", "CHIRP", "TEAR", "SCRIBBLE", "STAB", "TRANSFORMER", "HYDROPLANE", "ORBIT", "DRAG", "TWIDDLE", "CRAB"] {
        assert!(all.iter().any(|e| e.name == want), "{want}");
    }
    assert!(all.iter().filter(|e| e.name.starts_with("FLARE")).count() >= 2, "1- and 2-click flares");
    assert!(all.iter().filter(|e| e.category == 2).count() >= 6, "fills and combos");
}

#[test]
fn every_library_pattern_validates_and_is_described() {
    for e in library::all() {
        assert_eq!(e.pattern.validate(), Ok(()), "{}", e.name);
        assert!(e.name.chars().count() <= NAME_MAX, "{}", e.name);
        assert_eq!(e.pattern.name, e.name, "the pattern carries its name");
        assert!((1..=5).contains(&e.difficulty), "{} difficulty", e.name);
        assert!(!e.description.is_empty(), "{}", e.name);
        assert_eq!(e.origin, "original", "{}", e.name);
        let len = e.pattern.len();
        assert!((e.pattern.nodes[0].t).abs() < 1e-4 && (e.pattern.nodes.last().unwrap().t - len).abs() < 1e-4, "{}", e.name);
        let (a, b) = (e.pattern.nodes[0].p, e.pattern.nodes.last().unwrap().p);
        assert!((a - b).abs() < 0.26, "{} ends {} from where it began", e.name, (a - b).abs());
        let r = Rendered::plain(&e.pattern);
        for k in 0..(len * 16.0) as usize {
            let t = k as f32 / 16.0;
            assert!((0.0..=1.0).contains(&r.fader(t)), "{} fader at {t}", e.name);
            assert!((POS_MIN..=POS_MAX).contains(&r.pos(t)), "{} position at {t}", e.name);
        }
    }
}

#[test]
fn library_sounds_are_built_in() {
    let s = Sounds::new();
    for e in library::all() {
        if !e.pattern.sound.is_empty() {
            assert!((0..s.count()).any(|i| s.name_of(i) == e.pattern.sound), "{} wants {}, which is not built in", e.name, e.pattern.sound);
        }
    }
}

#[test]
fn library_descriptions_fit_the_panel() {
    for e in library::all() {
        let lines = wrap(&e.description, Face::R14, 0.0, LIB_W - 8, 99);
        assert!(lines.len() <= 3, "{} takes {} lines: {}", e.name, lines.len(), e.description);
    }
}

#[test]
fn the_library_can_be_played_by_the_motor_at_the_default_tempo() {
    for e in library::all() {
        let spb = 60.0 / 92.0f64;
        let r = Rendered::plain(&e.pattern);
        let h = 0.01;
        let mut worst_rpm = 0.0f64;
        let mut worst_tq = 0.0f64;
        let n = (e.pattern.len() as f64 * spb / h) as i32;
        for k in 1..n {
            let t = k as f64 * h / spb;
            let (a, b, c) = (r.pos((t - h / spb) as f32) as f64, r.pos(t as f32) as f64, r.pos((t + h / spb) as f32) as f64);
            let v = (c - a) / (2.0 * h);
            let acc = (c - 2.0 * b + a) / (h * h) * TAU;
            worst_rpm = worst_rpm.max((v * 60.0).abs());
            worst_tq = worst_tq.max(crate::platter::INERTIA * acc.abs() * 1e3);
        }
        eprintln!("DEMAND {:18} {:5.0} rpm {:5.2} mN m", e.name, worst_rpm, worst_tq);
        assert!(worst_rpm < 400.0, "{} reaches {worst_rpm:.0} rpm", e.name);
        assert!(worst_tq < crate::platter::MAX_TORQUE_MNM as f64 + crate::platter::COULOMB_MNM as f64, "{} asks {worst_tq:.1} mN m", e.name);
    }
}

// ---------------------------------------------------------------------------------------------- humanise

fn humanised(p: &Pattern, seed: u32, take: u32) -> Rendered {
    let h = Humanise { on: true, timing: 60, drift: 50, push: 30, lag: 50, ghost: 50, tired: 50, each: false, seed };
    apply(p, &h, take, 3.0)
}

#[test]
fn the_same_seed_gives_the_same_take_every_time() {
    let p = &entry("CRAB").pattern;
    let (a, b) = (humanised(p, 7, 0), humanised(p, 7, 0));
    for k in 0..400 {
        let t = k as f32 * p.len() / 400.0;
        assert_eq!(a.pos(t), b.pos(t));
        assert_eq!(a.fader(t), b.fader(t));
    }
    assert_eq!(a.nodes, b.nodes);
    assert_eq!(a.gates, b.gates);
}

#[test]
fn another_seed_or_take_gives_another_performance() {
    let p = &entry("CRAB").pattern;
    let base = humanised(p, 7, 0);
    assert_ne!(base.nodes, humanised(p, 8, 0).nodes);
    let each = |take| apply(p, &Humanise { on: true, timing: 60, drift: 50, push: 30, lag: 50, ghost: 50, tired: 50, each: true, seed: 7 }, take, 3.0);
    assert_ne!(each(0).nodes, each(1).nodes, "with EACH a new take every repeat");
    assert_eq!(base.nodes, humanised(p, 7, 1).nodes, "without it every repeat is the same take");
}

#[test]
fn humanising_stays_inside_its_bounds() {
    let max = Humanise { on: true, timing: 100, drift: 100, push: 100, lag: 100, ghost: 100, tired: 100, each: false, seed: 3 };
    for e in library::all() {
        let plain = Rendered::plain(&e.pattern);
        for take in 0..4 {
            let r = apply(&e.pattern, &max, take, 20.0);
            assert!(r.nodes.windows(2).all(|w| w[1].t > w[0].t), "{} times rise", e.name);
            assert!((r.nodes[0].t).abs() < 1e-4 && (r.nodes.last().unwrap().t - e.pattern.len()).abs() < 1e-4, "{} ends stay", e.name);
            for g in &r.gates {
                assert!(g.t0 >= -1e-4 && g.t1 <= e.pattern.len() + 1e-4 && g.t1 > g.t0, "{} gate {}..{}", e.name, g.t0, g.t1);
                assert!((0.0..=1.0).contains(&g.level));
            }
            for k in 0..(e.pattern.len() * 8.0) as usize {
                let t = k as f32 / 8.0;
                let v = r.pos(t);
                assert!(v.is_finite() && (v - plain.pos(t)).abs() < 1.0, "{} strays {} turns at {t}", e.name, (v - plain.pos(t)).abs());
                assert!((0.0..=1.0).contains(&r.fader(t)), "{} fader {} at {t}", e.name, r.fader(t));
            }
        }
    }
}

#[test]
fn humanise_off_is_the_plain_pattern() {
    let p = &entry("TEAR").pattern;
    let r = apply(p, &Humanise::OFF, 0, 0.0);
    let plain = Rendered::plain(p);
    for k in 0..200 {
        let t = k as f32 * p.len() / 200.0;
        assert_eq!(r.pos(t), plain.pos(t));
        assert_eq!(r.fader(t), plain.fader(t));
    }
}

#[test]
fn push_moves_the_pattern_in_time_by_exactly_its_amount() {
    let p = &entry("BABY").pattern;
    let h = Humanise { push: 100, on: true, ..Humanise::OFF };
    let r = apply(p, &h, 0, 0.0);
    let plain = Rendered::plain(p);
    let mut changed = false;
    for k in 8..120 {
        let t = k as f32 * 0.03125;
        if (r.pos(t) - plain.pos(t)).abs() > 1e-4 {
            changed = true;
        }
    }
    assert!(changed, "push changes the timing");
    let mut best = f32::MAX;
    for s in [-MAX_PUSH, MAX_PUSH] {
        let e: f32 = (8..120).map(|k| k as f32 * 0.03125).map(|t| (r.pos(t) - plain.pos(t + s)).abs()).fold(0.0, f32::max);
        best = best.min(e);
    }
    assert!(best < 2e-3, "push is a plain time offset: {best}");
}

#[test]
fn a_tired_hand_grows_with_the_age_of_the_take() {
    let p = &entry("SCRIBBLE").pattern;
    let h = Humanise { tired: 100, on: true, ..Humanise::OFF };
    let range = |age: f32| {
        let r = apply(p, &h, 0, age);
        r.nodes.iter().map(|n| n.p).fold(f32::MIN, f32::max) - r.nodes.iter().map(|n| n.p).fold(f32::MAX, f32::min)
    };
    assert!(range(0.0) >= range(16.0) - 1e-6, "the strokes shrink as the hand tires");
    assert!(range(16.0) >= range(0.0) * (1.0 - TIRED_SHRINK) - 1e-3, "and only so far");
}

// ---------------------------------------------------------------------------------------------- editing

#[test]
fn every_edit_gives_a_valid_pattern() {
    for e in library::all() {
        let p = &e.pattern;
        let len = p.len();
        let r = (len * 0.25, len * 0.75);
        let all = (0.0, len);
        for (what, q) in [
            ("quantise", quantise(p, all, 0.25)),
            ("quantise 1/4", quantise(p, r, 1.0)),
            ("stretch", stretch(p, r, 1.5)),
            ("squash", stretch(p, r, 0.5)),
            ("reverse", reverse(p, r)),
            ("reverse all", reverse(p, all)),
            ("transpose", transpose(p, r, 0.125)),
            ("paste", paste(p, &copy(p, r), len * 0.1)),
        ] {
            assert_eq!(q.validate(), Ok(()), "{} {what}", e.name);
        }
        if let Some(d) = double(p) {
            assert_eq!(d.validate(), Ok(()), "{} double", e.name);
            assert_eq!(d.bars, p.bars * 2);
        } else {
            assert!(p.bars * 2 > MAX_BARS, "{} could be doubled", e.name);
        }
        if let Some(h) = halve(p) {
            assert_eq!(h.validate(), Ok(()), "{} halve", e.name);
        }
    }
}

#[test]
fn reverse_plays_the_range_backwards() {
    let p = &entry("FORWARD").pattern;
    let all = (0.0, p.len());
    let q = reverse(p, all);
    let (a, b) = (Rendered::plain(p), Rendered::plain(&q));
    for k in 1..8 {
        let t = p.len() * k as f32 / 8.0;
        assert!((a.pos(t) - b.pos(p.len() - t)).abs() < 0.06, "at {t}: {} vs {}", a.pos(t), b.pos(p.len() - t));
    }
}

#[test]
fn snap_goes_to_the_grid_and_stays_inside() {
    assert_eq!(snap(1.1, 0.25, 8.0), 1.0);
    assert_eq!(snap(1.2, 0.25, 8.0), 1.25);
    assert!(snap(9.0, 0.25, 8.0) <= 8.0);
    assert!(snap(-1.0, 0.25, 8.0) >= 0.0);
    assert_eq!(snap(1.13, 0.0, 8.0), 1.13, "snap off");
}

#[test]
fn undo_and_redo_walk_the_history() {
    let mut h = History::default();
    let a = Pattern::blank(1);
    let mut b = Pattern::blank(2);
    b.name = "B".into();
    let mut c = Pattern::blank(3);
    c.name = "C".into();
    h.push(&a);
    h.push(&b);
    let back = h.undo(&c).expect("something to undo");
    assert_eq!(back, b);
    let back2 = h.undo(&back).expect("and more");
    assert_eq!(back2, a);
    assert!(h.undo(&back2).is_none(), "the start");
    assert!(h.can_redo());
    assert_eq!(h.redo(&back2).unwrap(), b);
    h.push(&b);
    assert!(!h.can_redo(), "a new edit ends the redo");
}

// ---------------------------------------------------------------------------------------------- recording

#[test]
fn reduction_keeps_every_point_within_its_tolerance() {
    let series: Vec<f32> = (0..384).map(|i| (i as f32 * 0.05).sin() * 0.4 + (i as f32 * 0.3).sin() * 0.03).collect();
    for eps in SIMPLIFY_EPS {
        let keep = reduce(&series, eps);
        assert!(keep.len() >= 2 && keep[0] == 0 && *keep.last().unwrap() == series.len() - 1);
        for w in keep.windows(2) {
            for i in w[0]..=w[1] {
                let f = (i - w[0]) as f32 / (w[1] - w[0]) as f32;
                let v = series[w[0]] + (series[w[1]] - series[w[0]]) * f;
                assert!((series[i] - v).abs() <= eps + 1e-5, "eps {eps}: point {i} is {} off", (series[i] - v).abs());
            }
        }
    }
    assert!(reduce(&series, 0.03).len() < reduce(&series, 0.002).len(), "a looser tolerance keeps fewer");
}

#[test]
fn a_recorded_take_becomes_a_small_editable_pattern() {
    let n = 8 * RES;
    let pos: Vec<f32> = (0..n).map(|i| (i as f32 / RES as f32 * 1.5).sin() * 0.3).collect();
    let fad: Vec<f32> = (0..n).map(|i| if (i / (RES / 2)) % 2 == 0 { 1.0 } else { 0.0 }).collect();
    let flags = vec![FL_SEEN | FL_TOUCH | FL_FADER; n];
    let take = Take { pos: &pos, fad: &fad, flags: &flags };
    let old = Pattern::blank(2);
    for s in 0..SIMPLIFY.len() {
        let p = merge(&old, &take, false, s);
        assert_eq!(p.validate(), Ok(()), "simplify {s}");
        assert!(p.nodes.len() <= MAX_NODES);
    }
    let tight = merge(&old, &take, false, 0);
    let loose = merge(&old, &take, false, SIMPLIFY.len() - 1);
    assert!(loose.nodes.len() < tight.nodes.len(), "{} vs {}", loose.nodes.len(), tight.nodes.len());
    assert!(loose.nodes.len() < 40, "a take is reduced to a few nodes ({})", loose.nodes.len());
    assert!(tight.gates.len() >= 8, "the fader's cuts are found: {}", tight.gates.len());
    let r = Rendered::plain(&tight);
    for i in (0..n).step_by(17) {
        assert!((r.pos(i as f32 / RES as f32) - pos[i]).abs() < 0.03, "cell {i}");
    }
}

#[test]
fn overdub_keeps_what_the_hand_did_not_touch() {
    let old = entry("BABY").pattern.clone();
    let n = old.cells();
    let pos = vec![0.0f32; n];
    let fad = vec![1.0f32; n];
    let flags: Vec<u8> = (0..n).map(|i| if i >= n / 2 { FL_SEEN | FL_TOUCH } else { FL_SEEN }).collect();
    let take = Take { pos: &pos, fad: &fad, flags: &flags };
    let kept = merge(&old, &take, true, 1);
    let replaced = merge(&old, &take, false, 1);
    let (o, k, p) = (Rendered::plain(&old), Rendered::plain(&kept), Rendered::plain(&replaced));
    let t = old.len() * 0.25;
    assert!((k.pos(t) - o.pos(t)).abs() < 0.03, "overdub leaves the first half");
    assert!(p.pos(t).abs() < 0.03, "a new take replaces it ({})", p.pos(t));
    let t2 = old.len() * 0.75;
    assert!(k.pos(t2).abs() < 0.03, "the touched half is the new take's");
}

#[test]
fn recording_the_hand_makes_a_pattern() {
    let mut r = Rig::new();
    r.app.pat = Pattern::blank(1);
    r.app.pat.name = "TAKE".into();
    r.app.sh.t.set(P_TAKES, 0);
    r.app.sh.t.set(P_TEMPO, 120);
    r.run(2);
    r.app.toggle_rec();
    assert!(r.app.rec);
    let mut tk = 0;
    while r.app.rec && tk < 30 * 40 {
        let t = tk as f64 / 30.0;
        // after the count-in (4 beats = 2 s at 120) the hand swings the platter a quarter turn out and back, fader held
        if t > 2.0 {
            let ph = (t - 2.0) / 2.0 * TAU;
            r.app.sim.hand_to(0.25 * TAU * (1.0 - ph.cos()) * 0.5, 1.0 / 30.0);
            // the fader held (HOLD CUTS) in the second and fourth half-second
            r.input.shoulders[0] = ((t - 2.0) * 2.0) as i64 % 2 == 1;
        } else {
            r.app.sim.grab();
            r.input.shoulders[0] = false;
        }
        r.tick();
        tk += 1;
    }
    assert!(!r.app.rec, "one take, then REC stops by itself");
    let p = &r.app.pat;
    assert_eq!(p.validate(), Ok(()));
    assert!(p.nodes.len() >= 3, "the swing was kept: {} nodes", p.nodes.len());
    let top = p.nodes.iter().map(|n| n.p).fold(f32::MIN, f32::max);
    assert!(top > 0.15, "a quarter turn was recorded ({top})");
    assert!(p.gates.len() >= 2, "the fader's cuts were recorded: {:?}", p.gates);
    let open: f32 = p.gates.iter().map(|g| g.t1 - g.t0).sum();
    assert!(open > 1.0 && open < 3.0, "about half the bar is open ({open} beats)");
}

// ---------------------------------------------------------------------------------------------- the engine

#[test]
fn it_is_silent_when_stopped_and_the_platter_rests() {
    let mut r = Rig::new();
    r.seconds(1.0);
    assert_eq!(peak(&r.out), 0.0);
    assert!(!r.app.transport.running());
}

#[test]
fn the_sound_follows_the_platter_and_the_fader_gates_it() {
    let mut r = Rig::new();
    r.app.sim.grab();
    r.app.sim.turn(6.0, 1.0);
    r.input.shoulders[0] = true; // the default is HOLD CUTS: L1 held shuts the fader
    r.seconds(1.0);
    let shut = peak(&r.out);
    r.out.clear();
    r.input.shoulders[0] = false;
    r.app.sim.turn(6.0, 1.0);
    r.seconds(1.0);
    let open = peak(&r.out);
    eprintln!("ENGINE fader shut {shut:.4} open {open:.4}");
    assert!(open > 0.01, "the turned platter sounds with the fader open ({open})");
    assert!(shut < open * 0.2, "and is gated with the fader shut ({shut} vs {open})");
}

#[test]
fn the_audio_thread_does_not_allocate() {
    let mut r = Rig::new();
    r.app.toggle_play();
    r.seconds(1.0);
    let sh = Arc::clone(&r.app.sh);
    let mut eng = Engine::new(SR as f32);
    let snap = r.app.transport.snap();
    let (mut l, mut rr) = ([0.0f32; 256], [0.0f32; 256]);
    eng.begin(&sh, r.app.own.reading());
    let ((), n) = crate::apps::studio::tests::alloc_guard::count(|| {
        for _ in 0..2000 {
            eng.run(&sh, &snap, &mut l, &mut rr);
        }
    });
    assert_eq!(n, 0, "the audio thread asked the allocator {n} times");
}

// ---------------------------------------------------------------------------------------------- the motor against the curve

/// What a run of play measured.
struct Track {
    max_deg: f64,
    max_ms: f64,
    rms_deg: f64,
    delay_ms: f64,
    flagged: u32,
    ticks: usize,
    worst_gap: f64,
    mean_gap: f64,
}

fn track(pat: Pattern, bpm: i32, torque: i32, loops: f32) -> (Track, Rig) {
    let mut r = Rig::playing(pat, bpm, torque);
    let len = r.app.pat.len() as f64;
    let spb = 60.0 / bpm as f64;
    let ticks = (len * spb * loops as f64 * 30.0).ceil() as usize;
    let mut samples: Vec<(f64, f64)> = Vec::new(); // (beat, platter angle less zero)
    let (mut max, mut sq, mut worst_ms) = (0.0f64, 0.0f64, 0.0f64);
    let mut n = 0;
    for k in 0..ticks {
        r.tick();
        if k < 12 {
            continue; // the first third of a second: the platter takes up the curve
        }
        let err = r.app.lag.err; // platter less curve at the tick's start, radians
        max = max.max(err.abs());
        sq += err * err;
        n += 1;
        let b = r.app.transport.snap().beat - TICK_FRAMES as f64 / SR / spb;
        samples.push((b, r.app.reading.angle - r.app.sh.zero()));
        let h = 0.01 / spb;
        let rate = ((r.app.pos_abs(b + h) - r.app.pos_abs((b - h).max(0.0))) as f64 / (2.0 * h) / spb * TAU).abs();
        if rate > 1.0 {
            worst_ms = worst_ms.max(err.abs() / rate * 1e3);
        }
    }
    let mut best = (f64::MAX, 0.0);
    for d in -60..=100 {
        let ms = d as f64;
        let e: f64 = samples.iter().map(|(b, a)| (a - r.app.pos_abs((b - ms / 1e3 / spb).max(0.0)) as f64 * TAU).powi(2)).sum::<f64>() / samples.len().max(1) as f64;
        if e < best.0 {
            best = (e, ms);
        }
    }
    let gaps: Vec<f64> = r.clock_gap.iter().skip(2).map(|g| g.abs()).collect();
    let t = Track {
        max_deg: deg(max),
        max_ms: worst_ms,
        rms_deg: deg((sq / n.max(1) as f64).sqrt()),
        delay_ms: best.1,
        flagged: r.app.lag.frames_flagged,
        ticks,
        worst_gap: gaps.iter().cloned().fold(0.0, f64::max),
        mean_gap: gaps.iter().sum::<f64>() / gaps.len().max(1) as f64,
    };
    (t, r)
}

fn long(p: &Pattern, bars: u8) -> Pattern {
    let mut q = p.clone();
    while q.bars < bars {
        q = double(&q).expect("it doubles");
    }
    q
}

/// A smooth sweep the motor can follow at any of the tempi: a quarter turn out and back each bar.
fn sweep(bars: u8) -> Pattern {
    let mut p = Pattern::blank(bars);
    p.nodes.clear();
    for b in 0..bars as usize {
        let t = b as f32 * 4.0;
        p.nodes.push(Node { t, p: 0.0, smooth: true });
        p.nodes.push(Node { t: t + 2.0, p: 0.25, smooth: true });
    }
    p.nodes.push(Node { t: bars as f32 * 4.0, p: 0.0, smooth: true });
    p
}

#[test]
fn the_platter_keeps_to_the_curve_when_the_motor_has_the_torque() {
    // the owner's requirement: the platter moves at the rate of the curve. Several tempi and lengths; the tolerance is stated.
    const TOL_DEG: f64 = 12.0;
    const TOL_MS: f64 = 40.0;
    for (bpm, bars) in [(70, 1u8), (92, 2), (120, 4), (140, 2)] {
        let (t, _) = track(sweep(bars), bpm, 100, 1.0);
        eprintln!("TRACK sweep {bpm} BPM {bars} bars: max {:.2} deg ({:.1} ms), rms {:.2} deg, delay {:.0} ms, flagged {}", t.max_deg, t.max_ms, t.rms_deg, t.delay_ms, t.flagged);
        assert!(t.max_deg < TOL_DEG, "{bpm} BPM {bars} bars: {:.2} deg off", t.max_deg);
        assert!(t.max_ms < TOL_MS, "{bpm} BPM {bars} bars: {:.1} ms behind", t.max_ms);
        assert_eq!(t.flagged, 0, "the lag flag stays down when the torque suffices");
    }
}

#[test]
fn library_patterns_track_at_the_default_tempo() {
    for name in ["BABY", "FORWARD", "ORBIT", "CHIRP", "HYDROPLANE"] {
        let p = entry(name).pattern.clone();
        let (t, _) = track(long(&p, 2), 92, 100, 1.0);
        eprintln!("TRACK {name} 92 BPM: max {:.2} deg ({:.1} ms), rms {:.2} deg, delay {:.0} ms, flagged {}", t.max_deg, t.max_ms, t.rms_deg, t.delay_ms, t.flagged);
        assert!(t.max_deg < 25.0, "{name}: {:.2} deg", t.max_deg);
    }
}

#[test]
fn the_screen_playhead_and_the_audio_clock_agree_within_a_block() {
    for (bpm, bars) in [(70, 1u8), (92, 2), (120, 4), (180, 2)] {
        let (t, _) = track(sweep(bars), bpm, 100, 1.0);
        eprintln!("CLOCK {bpm} BPM {bars} bars: worst {:.1} frames, mean {:.1}, over {} ticks", t.worst_gap, t.mean_gap, t.ticks);
        assert!(t.worst_gap <= 256.0, "{bpm} BPM: the playhead and the audio clock differ by {:.1} frames", t.worst_gap);
    }
}

#[test]
fn the_motor_is_commanded_the_curves_value() {
    // one clock: the beat the screen draws, the beat the motor is commanded from and the beat the audio counts
    let mut r = Rig::playing(sweep(2), 100, 100);
    r.seconds(1.3);
    let spb = 60.0 / 100.0;
    for _ in 0..40 {
        r.app.tick(&r.input.clone());
        let b = r.app.transport.snap().beat;
        let cmd = r.app.motor.hold.expect("playing commands a held angle");
        let ahead = cmd + r.app.motor.hold_rate as f64 * TICK_S / 2.0;
        let at_mid = r.app.sh.zero() + r.app.pos_abs(b + TICK_S / 2.0 / spb) as f64 * TAU;
        assert!(deg((ahead - at_mid).abs()) < 0.5, "the commanded angle is the curve's, {:.3} deg off", deg((ahead - at_mid).abs()));
        r.audio(TICK_FRAMES);
    }
}

#[test]
fn when_the_torque_runs_out_the_lag_is_shown_not_hidden() {
    let p = long(&entry("TEAR").pattern, 2);
    let (t, r) = track(p, 140, 25, 1.0);
    eprintln!("LAG TEAR 140 BPM 25% torque: max {:.1} deg ({:.1} ms), flagged {} of {}", t.max_deg, t.max_ms, t.flagged, t.ticks);
    assert!(t.max_deg > 20.0, "the weak motor really does fall behind ({:.1} deg)", t.max_deg);
    assert!(t.flagged > 5, "and it says so ({} ticks flagged)", t.flagged);
    assert!(r.app.lag.max_err > 0.3, "the worst error is kept for the screen");
}

#[test]
fn a_hand_on_the_platter_is_not_called_a_lag() {
    let mut r = Rig::playing(sweep(2), 100, 100);
    r.seconds(1.0);
    r.app.sim.grab();
    r.app.sim.turn(2.0, 0.3);
    let before = r.app.lag.frames_flagged;
    r.seconds(1.0);
    assert_eq!(r.app.lag.frames_flagged, before, "the hand pulls it away; that is not the motor failing");
}

#[test]
fn the_motor_is_never_asked_for_more_than_its_limit() {
    for pct in [25, 50, 100] {
        let mut r = Rig::playing(entry("TEAR").pattern.clone(), 140, pct);
        r.run(3);
        for _ in 0..90 {
            r.tick();
            assert!(r.app.motor.torque <= crate::platter::MAX_TORQUE_MNM + 1e-3, "{} mN m", r.app.motor.torque);
            assert!((r.app.motor.torque - torque_of(pct)).abs() < 1e-3, "{} vs {}", r.app.motor.torque, torque_of(pct));
        }
    }
}

#[test]
fn a_looping_pattern_is_continuous_across_the_loop_point() {
    let mut r = Rig::playing(sweep(1), 120, 100);
    let mut last = None::<f64>;
    let mut worst = 0.0f64;
    for _ in 0..30 * 6 {
        r.tick();
        let a = r.app.reading.angle;
        if let Some(l) = last {
            worst = worst.max((a - l).abs());
        }
        last = Some(a);
    }
    assert!(deg(worst) < 10.0, "a jump of {:.1} deg at the loop point", deg(worst));
}

#[test]
fn a_chain_plays_its_patterns_one_after_the_other() {
    let mut r = Rig::new();
    r.app.slots[0] = Some(entry("BABY").pattern.clone());
    r.app.slots[1] = Some(entry("FORWARD").pattern.clone());
    r.app.chain = [0, 1, NO_SLOT, NO_SLOT];
    r.app.sh.t.set(P_CHAIN, 1);
    let pats = r.app.playing_patterns();
    assert_eq!(pats.len(), 2);
    let seq = Seq::build(&pats, &Humanise::OFF, 0);
    assert_eq!(seq.total, pats[0].len() + pats[1].len());
    let edge = pats[0].len();
    assert!((seq.pos(edge - 0.001) - seq.pos(edge + 0.001)).abs() < 0.02, "{} to {}", seq.pos(edge - 0.001), seq.pos(edge + 0.001));
    assert_eq!(seq.part_index(edge + 0.01), 1);
    assert_eq!(seq.part_index(edge - 0.01), 0);
    r.app.toggle_play();
    r.seconds(1.0);
    assert!(r.app.play.is_some());
}

// ---------------------------------------------------------------------------------------------- saving and recalling

#[test]
fn settings_and_patterns_are_saved_and_restored() {
    let mut a = Rig::new();
    a.app.sh.t.set(P_TEMPO, 111);
    a.app.sh.t.set(H_TIMING, 33);
    a.app.sh.t.set(H_SEED, 9);
    a.app.pat = entry("CRAB").pattern.clone();
    a.app.slots[3] = Some(entry("TEAR").pattern.clone());
    a.app.slots[15] = Some(entry("STAB").pattern.clone());
    a.app.chain = [3, 15, NO_SLOT, NO_SLOT];
    a.app.slot = 3;
    let saved = a.app.instance_params();
    let mut b = Rig::new();
    b.app.restore_params(&saved);
    assert_eq!(b.app.sh.get(P_TEMPO), 111);
    assert_eq!(b.app.sh.get(H_TIMING), 33);
    assert_eq!(b.app.sh.get(H_SEED), 9);
    assert_eq!(b.app.pat.name, "CRAB");
    assert_eq!(b.app.pat.nodes.len(), entry("CRAB").pattern.nodes.len());
    assert_eq!(b.app.slots[3].as_ref().map(|p| p.name.as_str()), Some("TEAR"));
    assert_eq!(b.app.slots[15].as_ref().map(|p| p.name.as_str()), Some("STAB"));
    assert!(b.app.slots[0].is_none());
    assert_eq!(b.app.chain, [3, 15, NO_SLOT, NO_SLOT]);
}

#[test]
fn a_pad_recalls_a_slot_and_a_long_press_saves_one() {
    let mut r = Rig::new();
    r.app.pat = entry("TEAR").pattern.clone();
    r.app.gen += 1;
    r.input.grid[5] = true;
    r.run(40);
    r.input.grid[5] = false;
    r.run(2);
    assert_eq!(r.app.slots[5].as_ref().map(|p| p.name.as_str()), Some("TEAR"), "held pad saves");
    r.app.pat = entry("BABY").pattern.clone();
    r.tap(5);
    assert_eq!(r.app.pat.name, "TEAR", "a tap recalls");
    let lit = r.app.lights();
    assert_ne!(lit[5], lit[6], "a filled slot is lit differently from an empty one");
}

#[test]
fn the_library_copies_into_the_pattern_not_by_reference() {
    let mut r = Rig::new();
    r.app.load_library(3, false);
    assert_eq!(r.app.pat.name, library::all()[3].name);
    let before = library::all()[3].pattern.nodes[1].p;
    r.app.pat.nodes[1].p += 0.2;
    assert_eq!(library::all()[3].pattern.nodes[1].p, before, "the library is not changed by editing a copy");
}

// ---------------------------------------------------------------------------------------------- the touch screen

#[test]
fn every_touch_target_is_big_enough() {
    for menu in [false, true] {
        for h in hits(menu, 8) {
            if matches!(h.id, HitId::Graph | HitId::Fader) {
                continue;
            }
            assert!(h.w >= 48 && h.h >= 48, "{:?} is {}x{}", h.id, h.w, h.h);
            assert!(h.x >= 0 && h.y >= 0 && h.x + h.w <= W as i32 && h.y + h.h <= H as i32, "{:?} leaves the picture", h.id);
        }
    }
}

#[test]
fn touch_targets_do_not_overlap() {
    let v = hits(false, 8);
    for (i, a) in v.iter().enumerate() {
        for b in &v[i + 1..] {
            let overlap = a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
            assert!(!overlap, "{:?} and {:?} overlap", a.id, b.id);
        }
    }
}

#[test]
fn touching_the_rail_changes_the_mode() {
    let mut r = Rig::new();
    for m in 0..MODES {
        r.touch_hit(HitId::Rail(m));
        assert_eq!(r.app.mode(), m);
    }
}

#[test]
fn touching_the_library_picks_a_pattern_and_a_second_touch_loads_it() {
    let mut r = Rig::new();
    r.touch_hit(HitId::Tab(1));
    assert_eq!(r.app.lib_cat, 1);
    r.touch_hit(HitId::Row(2));
    let want = library::of_category(1)[2];
    assert_eq!(r.app.lib_sel, Some(want));
    let before = r.app.pat.name.clone();
    r.touch_hit(HitId::Row(2));
    assert_eq!(r.app.pat.name, library::all()[want].name);
    assert_ne!(r.app.pat.name, before);
}

#[test]
fn drawing_adds_and_drags_nodes() {
    let mut r = Rig::new();
    r.app.pat = Pattern::blank(2);
    r.app.set_mode(M_DRAW as usize);
    let f = r.app.current_frame();
    let n0 = r.app.pat.nodes.len();
    r.touch(f.x(3.0), f.y(0.3));
    assert_eq!(r.app.pat.nodes.len(), n0 + 1, "a touch on empty graph adds a node");
    assert_eq!(r.app.pat.validate(), Ok(()));
    let ix = r.app.pat.nodes.iter().position(|n| (n.t - 3.0).abs() < 0.3).expect("the new node");
    let f = r.app.current_frame();
    r.app.pointer(f.x(r.app.pat.nodes[ix].t), f.y(r.app.pat.nodes[ix].p));
    r.run(1);
    r.app.pointer(f.x(5.0), f.y(-0.2));
    r.run(2);
    r.app.pointer(-1.0, -1.0);
    r.run(1);
    assert_eq!(r.app.pat.validate(), Ok(()));
    assert!(r.app.pat.nodes.iter().any(|n| (n.t - 5.0).abs() < 0.3 && (n.p + 0.2).abs() < 0.1), "{:?}", r.app.pat.nodes);
}

#[test]
fn drawing_a_gate_on_the_fader_lane() {
    let mut r = Rig::new();
    r.app.pat = Pattern::blank(2);
    r.app.pat.gates.clear();
    r.app.set_mode(M_DRAW as usize);
    let f = r.app.current_frame();
    r.touch(f.x(2.0), FY as f32 + 24.0);
    assert!(!r.app.pat.gates.is_empty(), "a touch on the lane makes a gate");
    assert_eq!(r.app.pat.validate(), Ok(()));
}

#[test]
fn every_mode_paints_a_picture_of_the_right_size() {
    let mut r = Rig::new();
    for m in 0..MODES {
        r.app.set_mode(m);
        r.run(1);
        let px = r.app.paint();
        assert!(px.iter().any(|&b| b != 0), "mode {m} painted something");
        assert_eq!(px.len() % 4, 0);
    }
    r.app.menu = true;
    let px = r.app.paint();
    assert!(!px.is_empty());
}

#[test]
fn the_audio_block_cost_is_small_in_every_mode() {
    let mut worst = Vec::new();
    for m in 0..MODES {
        let mut r = Rig::new();
        r.app.set_mode(m);
        if m == M_REC as usize {
            r.app.toggle_rec();
        } else if m == M_PLAY as usize {
            r.app.toggle_play();
        }
        r.seconds(2.0);
        let v: Vec<f64> = r.block_us.iter().skip(20).cloned().collect();
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        let max = v.iter().cloned().fold(0.0, f64::max);
        eprintln!("COST {} mean {:.1} us worst {:.1} us per 256-frame block", MODE_NAMES[m], mean, max);
        worst.push(mean);
    }
    assert!(worst.iter().all(|m| *m < 1000.0), "a block's budget is 5300 us: {worst:?}");
}
