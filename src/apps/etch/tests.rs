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
        // the tests below were written for patterns played as drawn; Scratch length has tests of its own
        app.sh.t.set(P_LENGTH, 100);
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
        let h = self.app.hit_list(8).into_iter().find(|h| h.id == id).unwrap_or_else(|| panic!("{id:?} is on the screen"));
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
    let (t, r) = track_with(p, 140, 25, 1.0, &|r: &mut Rig| r.app.set_feel_preset(1));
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
            assert!((r.app.motor.torque - torque_for(&r.app.sh.t)).abs() < 1e-3, "{} vs {}", r.app.motor.torque, torque_for(&r.app.sh.t));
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

// ============================================================================================== parametric library

use super::techniques::{self as tq, Kind, Tech};

fn idx(name: &str) -> usize {
    library::all().iter().position(|e| e.name == name).unwrap_or_else(|| panic!("{name} is in the library"))
}

/// The nodes and gates of two patterns agree to `tol` (float rounding of a sum against a typed number).
fn same_pattern(a: &Pattern, b: &Pattern, tol: f32) -> Result<(), String> {
    if a.bars != b.bars || a.sound != b.sound || a.bpm != b.bpm || a.swing != b.swing || a.name != b.name {
        return Err(format!("{}: bars/sound/bpm/swing/name differ", a.name));
    }
    if a.nodes.len() != b.nodes.len() || a.gates.len() != b.gates.len() {
        return Err(format!("{}: {}+{} against {}+{} nodes and gates", a.name, a.nodes.len(), a.gates.len(), b.nodes.len(), b.gates.len()));
    }
    for (i, (x, y)) in a.nodes.iter().zip(&b.nodes).enumerate() {
        if (x.t - y.t).abs() > tol || (x.p - y.p).abs() > tol || (x.smooth != y.smooth && i + 1 < a.nodes.len()) {
            return Err(format!("{}: node {i} {x:?} against {y:?}", a.name));
        }
    }
    for (i, (x, y)) in a.gates.iter().zip(&b.gates).enumerate() {
        if (x.t0 - y.t0).abs() > tol || (x.t1 - y.t1).abs() > tol || (x.level - y.level).abs() > tol || (x.attack - y.attack).abs() > tol || (x.release - y.release).abs() > tol {
            return Err(format!("{}: gate {i} {x:?} against {y:?}", a.name));
        }
    }
    Ok(())
}

#[test]
fn the_default_numbers_make_the_old_library() {
    // the library was a table of text; it is kept (legacy_library) and every default must make its patterns again
    let old = super::legacy_library::all();
    let new = library::all();
    assert_eq!(old.len(), new.len());
    for (o, n) in old.iter().zip(new.iter()) {
        assert_eq!(o.name, n.name);
        assert_eq!((o.category, o.difficulty, &o.description), (n.category, n.difficulty, &n.description), "{}", o.name);
        same_pattern(&o.pattern, &n.pattern, 1e-5).unwrap_or_else(|e| panic!("{e}"));
    }
}

#[test]
fn every_technique_number_has_a_range_a_step_and_a_default_inside_it() {
    for k in Kind::ALL {
        let mut keys: Vec<&str> = k.specs().iter().map(|s| s.key).collect();
        let n = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), n, "{k:?}: keys are unique");
        for sp in k.specs() {
            assert!(sp.min < sp.max && sp.step > 0.0, "{k:?} {}", sp.key);
            assert!(sp.label.chars().count() <= 14, "{} fits its place", sp.label);
            if sp.unit == tq::Unit::Choice {
                assert_eq!(sp.max as usize + 1, sp.choices.len(), "{}", sp.key);
            }
        }
    }
    for e in library::all() {
        assert_eq!(e.defaults.len(), e.tech.count(), "{}", e.name);
        for (i, v) in e.defaults.iter().enumerate() {
            let (sp, _) = e.tech.spec(i).expect("a spec for every number");
            assert!(*v >= sp.min - 1e-6 && *v <= sp.max + 1e-6, "{} {}: default {v} outside {}..{}", e.name, sp.key, sp.min, sp.max);
            assert!(!tq::show(sp, *v).is_empty());
            assert!(e.tech.label(i).chars().count() <= 18, "{}", e.tech.label(i));
        }
    }
}

#[test]
fn technique_numbers_step_snap_and_stay_inside_their_range() {
    let sp = &Kind::Backspin.specs()[0];
    assert_eq!(tq::nudge(sp, 1.4, 1, 1), tq::snap_to(sp, 1.45));
    assert_eq!(tq::nudge(sp, 4.0, 1, 1), 4.0, "the top is a stop, not a wrap");
    assert_eq!(tq::nudge(sp, 0.25, -1, 1), 0.25);
    assert!((tq::nudge(sp, 1.4, 1, 10) - 1.9).abs() < 1e-4, "ten steps");
    let sh = &Kind::Backspin.specs()[2];
    assert_eq!(tq::nudge(sh, 2.0, 1, 1), 0.0, "a choice goes round");
    assert_eq!(tq::nudge(sh, 0.0, -1, 1), 2.0);
    assert_eq!(tq::clamp_to(sp, f32::NAN), sp.min);
    assert_eq!(tq::show(sp, 1.4), "1.40 TURNS");
    assert_eq!(tq::show(sh, 1.0), "EVEN");
}

#[test]
fn generation_is_pure_and_valid_at_both_ends_of_every_number() {
    for e in library::all() {
        let again = e.tech.generate(&e.defaults);
        assert_eq!(again.0, e.pattern.nodes, "{}: the same numbers make the same nodes", e.name);
        assert_eq!(again.1, e.pattern.gates, "{}: and the same gates", e.name);
        for i in 0..e.tech.count() {
            let (sp, _) = e.tech.spec(i).unwrap();
            for v in [sp.min, sp.max, (sp.min + sp.max) / 2.0] {
                let mut vals = e.defaults.clone();
                vals[i] = tq::snap_to(sp, v);
                let p = e.make(&e.pattern, &vals);
                assert_eq!(p.validate(), Ok(()), "{} with {} = {}", e.name, sp.key, vals[i]);
                let (a, b) = (p.nodes[0].p, p.nodes.last().unwrap().p);
                assert!((a - b).abs() < 1e-4, "{} with {} = {}: begins and ends at rest so it repeats", e.name, sp.key, vals[i]);
                
            }
        }
    }
}

#[test]
fn a_walk_over_every_number_at_once_stays_valid() {
    let mut rng = Rng::new(7);
    for e in library::all() {
        for _ in 0..60 {
            let vals: Vec<f32> = (0..e.tech.count()).map(|i| {
                let (sp, _) = e.tech.spec(i).unwrap();
                tq::snap_to(sp, sp.min + rng.unit() * (sp.max - sp.min))
            }).collect();
            let p = e.make(&e.pattern, &vals);
            assert_eq!(p.validate(), Ok(()), "{} with {:?}", e.name, vals);
            let r = Rendered::plain(&p);
            for k in 0..(p.len() * 16.0) as usize {
                let t = k as f32 / 16.0;
                assert!((0.0..=1.0).contains(&r.fader(t)) && (POS_MIN..=POS_MAX).contains(&r.pos(t)), "{} at {t}", e.name);
            }
        }
    }
}

#[test]
fn backspin_numbers_do_what_they_say() {
    let e = &library::all()[idx("BACKSPIN-FORWARD")];
    let with = |k: usize, v: f32| {
        let mut vals = e.defaults.clone();
        vals[k] = v;
        e.make(&e.pattern, &vals)
    };
    let low = |p: &Pattern| p.nodes.iter().map(|n| n.p).fold(f32::MAX, f32::min);
    // SPIN BACK: the record goes back that far behind where it began (0.25, 1.4 and 3 turns)
    for back in [0.25f32, 1.4, 3.0] {
        let p = with(0, back);
        assert!((low(&p) + back).abs() < 1e-4, "{back} turns back: lowest {}", low(&p));
        let r = Rendered::plain(&p);
        let deepest = (0..400).map(|k| r.pos(k as f32 / 100.0)).fold(f32::MAX, f32::min);
        assert!(deepest > -back - 1e-3, "the curve never goes past the node ({deepest})");
    }
    // SPIN TIME: a longer spin ends later; the sum is held inside the bar
    let (a, b) = (with(1, 0.5), with(1, 2.0));
    let end = |p: &Pattern| p.nodes.iter().find(|n| n.p < -1.0).map(|n| n.t).unwrap();
    assert!(end(&b) > end(&a) + 1.0, "{} against {}", end(&a), end(&b));
    // the three shapes: halfway through the spin, the snap-back is furthest along and the slow one least
    let half = |shape: f32| {
        let p = with(2, shape);
        let r = Rendered::plain(&p);
        let t0 = 1.0 + 0.5; // push time + hold
        r.pos(t0 + 0.5)
    };
    let (fast, even, slow) = (half(0.0), half(1.0), half(2.0));
    assert!(fast < even - 0.05 && even < slow - 0.05, "snap back {fast}, even {even}, slow then fast {slow}");
    // PUSH BEFORE and HOLD
    assert!((with(3, 0.5).nodes[1].p - 0.5).abs() < 1e-5);
    assert!(with(5, 0.0).nodes.len() < e.pattern.nodes.len(), "no hold, no node for it");
    // FADER CLOSE and OPEN move the gate edges
    let g = |p: &Pattern| (p.gates[0].t1, p.gates[1].t0);
    let (c0, o0) = g(&e.pattern);
    let (c1, _) = g(&with(7, 0.5));
    let (_, o1) = g(&with(8, 0.5));
    assert!((c1 - c0 - 0.4).abs() < 1e-4 && (o1 - o0 - 0.4).abs() < 1e-4, "{c0} {c1} {o0} {o1}");
    // too much for a bar: scaled to fit, still a whole pattern that ends at rest
    let mut vals = e.defaults.clone();
    (vals[1], vals[4], vals[5], vals[6]) = (3.0, 2.0, 2.0, 2.0);
    let p = e.make(&e.pattern, &vals);
    assert_eq!(p.validate(), Ok(()));
    assert!(p.nodes[p.nodes.len() - 2].t <= 3.76, "the way back is never shorter than a sixteenth");
}

#[test]
fn the_other_techniques_numbers_do_what_they_say() {
    let make = |name: &str, k: usize, v: f32| {
        let e = &library::all()[idx(name)];
        let mut vals = e.defaults.clone();
        vals[k] = v;
        e.make(&e.pattern, &vals)
    };
    // baby: strokes a bar and stroke length
    let p = make("BABY", 1, 8.0);
    assert_eq!(p.nodes.len(), 9);
    assert!((make("BABY", 0, 0.9).nodes[1].p - 0.9).abs() < 1e-5);
    assert!(make("BABY", 2, 1.0).nodes.iter().all(|n| !n.smooth), "linear");
    assert!((make("BABY", 3, 40.0).gates[0].level - 0.4).abs() < 1e-5);
    // flares: clicks make gates (a push of one click is two gates)
    let flare = |c: f32| make("FLARE 1-CLICK", 2, c);
    assert_eq!(flare(0.0).gates.len(), 2, "no click: one open push each");
    assert_eq!(flare(1.0).gates.len(), 4);
    assert_eq!(flare(3.0).gates.len(), 8);
    assert!(make("FLARE 1-CLICK", 5, 1.0).gates.len() > 4, "flares on the pull too");
    // stab rhythm and length
    assert_eq!(make("STAB", 2, 4.0).gates.len(), 16, "sixteenths");
    assert!((make("STAB", 3, 0.3).gates[0].t1 - 0.3).abs() < 1e-5);
    assert!((make("STAB", 4, 0.1).gates[0].t0 - 0.1).abs() < 1e-5, "the offset moves the stab");
    // tear: cycles
    assert_eq!(make("TEAR", 2, 4.0).nodes.len(), 4 * 4 + 1);
    // scribble: duration and rate; twiddle's taps follow the rate
    assert!(make("SCRIBBLE", 2, 1.0).nodes.len() < library::all()[idx("SCRIBBLE")].pattern.nodes.len());
    assert_eq!(make("TWIDDLE", 1, 4.0).gates.len(), 8);
    // transformer cuts a beat, crab groups and taps
    assert_eq!(make("TRANSFORMER", 1, 4.0).gates.len(), 16);
    assert_eq!(make("CRAB", 1, 2.0).gates.len(), 8);
    // drag, hydroplane
    assert!((make("DRAG", 0, 0.8).nodes[1].p + 0.8).abs() < 1e-5);
    let slow = make("HYDROPLANE", 2, 60.0);
    let fast = make("HYDROPLANE", 2, 6.0);
    let amp = |p: &Pattern| p.nodes.iter().map(|n| n.p).fold(0.0f32, f32::max);
    let tail = |p: &Pattern| p.nodes.iter().rev().take(6).map(|n| n.p).fold(0.0f32, f32::max);
    assert!(tail(&slow) > tail(&fast) && amp(&slow) == amp(&fast), "a longer decay dies away later");
    // chirp: where in the push and how long
    let c = make("CHIRP", 2, 30.0);
    assert!((c.gates[0].t0 - 0.15).abs() < 1e-5, "{:?}", c.gates[0]);
    // a fill exposes the numbers of both parts, labelled by bar
    let f = &library::all()[idx("BABY>CHIRP FILL")];
    assert_eq!(f.tech.count(), 5 + 7);
    assert_eq!(f.tech.label(0), "1 STROKE");
    assert_eq!(f.tech.label(5), "2 STROKE");
    let mut vals = f.defaults.clone();
    vals[5] = 0.9;
    let p = f.make(&f.pattern, &vals);
    assert!(p.nodes.iter().any(|n| (n.p - 0.9).abs() < 1e-5) && p.bars == 2);
    assert_eq!(Tech::fill(Kind::Baby, Kind::Push).bars(), 2);
}

#[test]
fn a_technique_state_survives_text_and_a_stranger_is_refused() {
    let mut st = library::fresh(idx("BACKSPIN-FORWARD"));
    st.vals[0] = 2.25;
    st.edited = true;
    let back = library::state_from_text(&library::state_to_text(&st)).expect("reads back");
    assert_eq!(back.entry, st.entry);
    assert!(back.edited);
    assert!((back.vals[0] - 2.25).abs() < 1e-4);
    assert!(library::state_from_text("NOT A PATTERN|P|1,2").is_none());
    assert!(library::state_from_text("garbage").is_none());
    let wrong = library::state_from_text("BABY|P|0.5,4").expect("the wrong count gives the defaults");
    assert_eq!(wrong.vals, library::all()[0].defaults);
}

// ============================================================================================== the adjust screen

fn bare_rig() -> Rig {
    let mut r = Rig::new();
    r.run(2);
    r
}

#[test]
fn loading_a_library_pattern_attaches_its_technique_at_its_defaults() {
    let mut r = bare_rig();
    let i = idx("BACKSPIN-FORWARD");
    r.app.load_library(i, false);
    let t = r.app.tech.clone().expect("a technique");
    assert_eq!((t.entry, t.edited), (i, false));
    assert_eq!(t.vals, library::all()[i].defaults);
    assert_eq!(r.app.pat.nodes, library::all()[i].pattern.nodes);
}

#[test]
fn a_number_regenerates_the_pattern_and_reset_brings_the_defaults_back() {
    let mut r = bare_rig();
    r.app.load_library(idx("BACKSPIN-FORWARD"), false);
    let before = r.app.pat.clone();
    r.app.fld_step(Fld::Tech(0), 1, 10);
    assert!((r.app.tech.as_ref().unwrap().vals[0] - 1.9).abs() < 1e-4);
    assert_ne!(r.app.pat.nodes, before.nodes, "the curve changed");
    assert!((r.app.pat.nodes.iter().map(|n| n.p).fold(f32::MAX, f32::min) + 1.9).abs() < 1e-3);
    assert_eq!(r.app.pat.name, "BACKSPIN-FORWARD");
    assert!(!r.app.tech.as_ref().unwrap().edited, "a number is not a hand edit");
    // a run of steps is one undo step
    r.app.fld_step(Fld::Tech(0), 1, 1);
    r.app.fld_step(Fld::Tech(0), 1, 1);
    r.app.undo();
    assert!((r.app.tech.as_ref().unwrap().vals[0] - 1.4).abs() < 1e-4, "undo brings the numbers back with the pattern");
    assert_eq!(r.app.pat.nodes, before.nodes);
    r.app.redo();
    assert!(r.app.tech.as_ref().unwrap().vals[0] > 1.8);
    // reset
    r.app.fld_act(Fld::TechReset);
    assert_eq!(r.app.tech.as_ref().unwrap().vals, library::all()[idx("BACKSPIN-FORWARD")].defaults);
    assert_eq!(r.app.pat.nodes, before.nodes);
}

#[test]
fn a_hand_edit_makes_it_edited_and_a_number_never_costs_the_edit() {
    let mut r = bare_rig();
    r.app.load_library(idx("BABY"), false);
    r.app.set_mode(M_DRAW as usize);
    // touching a node to choose it is not an edit
    let f = r.app.frame_of(&r.app.pat);
    let n = r.app.pat.nodes[1];
    r.touch(f.x(n.t), f.y(n.p));
    assert_eq!(r.app.sel_node, Some(1));
    assert!(!r.app.tech.as_ref().unwrap().edited, "choosing a node leaves it parametric");
    // dragging it is
    r.app.pointer(f.x(n.t), f.y(n.p));
    r.app.pointer(f.x(n.t), f.y(n.p) - 30.0);
    r.app.pointer(-1.0, -1.0);
    assert!(r.app.tech.as_ref().unwrap().edited, "a dragged node: edited");
    let edited = r.app.pat.clone();
    // a number now only proposes: the pattern is not touched until KEEP, REGENERATE or MERGE is chosen
    r.app.fld_step(Fld::Tech(0), 1, 1);
    assert_eq!(r.app.pat, edited, "the hand edit is not lost");
    assert!(r.app.pending().is_some() && r.app.status.contains("MERGE WOULD KEEP"), "{}", r.app.status);
    r.app.fld_act(Fld::TechKeep);
    assert!(r.app.pending().is_none(), "KEEP AS EDITED drops the proposal");
    assert_eq!(r.app.tech.as_ref().unwrap().vals, library::all()[idx("BABY")].defaults, "the numbers are as they were");
    // regenerating asks first, then replaces, and undo brings the edit back
    r.app.fld_act(Fld::TechKeep);
    assert_eq!(r.app.pat, edited, "the first tap only asks");
    assert!(r.app.status.contains("AGAIN"));
    r.app.fld_act(Fld::TechKeep);
    assert_eq!(r.app.pat.nodes, library::all()[idx("BABY")].pattern.nodes);
    assert!(!r.app.tech.as_ref().unwrap().edited);
    r.app.undo();
    assert_eq!(r.app.pat, edited);
    assert!(r.app.tech.as_ref().unwrap().edited, "undo brings the state back too");
    // KEEP AS EDITED by choice
    r.app.load_library(idx("BABY"), false);
    r.app.fld_act(Fld::TechKeep);
    assert!(r.app.tech.as_ref().unwrap().edited);
}

#[test]
fn every_kind_of_hand_edit_is_noticed() {
    for what in 0..7 {
        let mut r = bare_rig();
        r.app.load_library(idx("TEAR"), false);
        r.app.set_mode(M_DRAW as usize);
        r.app.sel_node = Some(1);
        r.app.sel_gate = Some(0);
        match what {
            0 => r.app.tool(Tool::Seg),
            1 => r.app.tool(Tool::Level),
            2 => r.app.tool(Tool::Fade),
            3 => r.app.tool(Tool::Delete),
            4 => r.app.tool(Tool::Clear),
            5 => {
                r.app.set_mode(M_EDIT as usize);
                r.app.tool(Tool::Reverse)
            }
            _ => {
                let f = r.app.frame_of(&r.app.pat);
                r.touch(f.x(0.9), f.y(0.45));
            }
        }
        let edited = r.app.tech.as_ref().map_or(true, |t| t.edited);
        assert!(edited, "edit kind {what} is noticed");
    }
}

#[test]
fn a_node_and_a_gate_can_be_typed_in_to_a_64th() {
    let mut r = bare_rig();
    r.app.load_library(idx("BABY"), false);
    r.app.sel_node = Some(1);
    let n = r.app.pat.nodes[1];
    r.app.fld_step(Fld::NodeT, 1, 1);
    assert!((r.app.pat.nodes[1].t - (n.t + 1.0 / 64.0)).abs() < 1e-6, "{}", r.app.pat.nodes[1].t);
    r.app.fld_step(Fld::NodeT, -1, 3);
    assert!((r.app.pat.nodes[1].t - (n.t - 2.0 / 64.0)).abs() < 1e-6);
    r.app.fld_step(Fld::NodeP, 1, 4);
    assert!((r.app.pat.nodes[1].p - ((n.p * 64.0).round() / 64.0 + 4.0 / 64.0)).abs() < 1e-3, "{} from {}", r.app.pat.nodes[1].p, n.p);
    r.app.fld_step(Fld::NodeShape, 1, 1);
    assert!(!r.app.pat.nodes[1].smooth);
    assert!(r.app.tech.as_ref().unwrap().edited, "typing a node is a hand edit");
    // the ends stay at the ends; a node cannot cross its neighbour
    r.app.sel_node = Some(0);
    let first = r.app.pat.nodes[0];
    r.app.fld_step(Fld::NodeT, 1, 5);
    assert_eq!(r.app.pat.nodes[0], first);
    r.app.sel_node = Some(1);
    r.app.fld_step(Fld::NodeT, 1, 640);
    assert!(r.app.pat.nodes[1].t < r.app.pat.nodes[2].t, "stays before the next");
    assert_eq!(r.app.pat.validate(), Ok(()));
    // gates
    r.app.sel_gate = Some(0);
    r.app.fld_step(Fld::GateLevel, -1, 25);
    assert!((r.app.pat.gates[0].level - 0.75).abs() < 1e-6);
    r.app.fld_step(Fld::GateT0, 1, 8);
    assert!((r.app.pat.gates[0].t0 - 0.125).abs() < 1e-6);
    r.app.fld_step(Fld::GateT1, -1, 16);
    assert!((r.app.pat.gates[0].t1 - 3.75).abs() < 1e-6);
    r.app.fld_step(Fld::GateAttack, 1, 7);
    r.app.fld_step(Fld::GateRelease, 1, 3);
    let g = r.app.pat.gates[0];
    assert!((g.attack - 0.07).abs() < 1e-6 && (g.release - 0.03).abs() < 1e-6, "{g:?}");
    assert_eq!(r.app.pat.validate(), Ok(()));
    // out of range stops at the end
    r.app.fld_step(Fld::GateLevel, 1, 500);
    assert_eq!(r.app.pat.gates[0].level, 1.0);
    r.app.fld_step(Fld::GateLevel, -1, 500);
    assert_eq!(r.app.pat.gates[0].level, 0.0);
    assert_eq!(r.app.pat.validate(), Ok(()));
}

#[test]
fn the_pattern_numbers_swing_bars_sound() {
    let mut r = bare_rig();
    r.app.fld_step(Fld::PatSwing, 1, 12);
    assert_eq!(r.app.pat.swing, 12);
    r.app.fld_step(Fld::PatSwing, 1, 99);
    assert_eq!(r.app.pat.swing, 40);
    r.app.fld_step(Fld::PatBars, 1, 1);
    assert_eq!(r.app.pat.bars, 2);
    assert_eq!(r.app.pat.validate(), Ok(()));
    r.app.fld_step(Fld::PatBars, 1, 1);
    assert_eq!(r.app.pat.bars, 3);
    assert_eq!(r.app.pat.validate(), Ok(()));
    assert!((r.app.pat.nodes.last().unwrap().t - 12.0).abs() < 1e-4, "three bars of the loop it was");
    r.app.fld_step(Fld::PatBars, 1, 1);
    r.app.fld_step(Fld::PatBars, 1, 1);
    assert_eq!(r.app.pat.bars, 4, "four is the most");
    r.app.fld_step(Fld::PatBars, -1, 3);
    assert_eq!(r.app.pat.bars, 1);
    assert_eq!(r.app.pat.validate(), Ok(()));
    let was = r.app.sounds.index;
    r.app.fld_step(Fld::PatSound, 1, 1);
    assert_ne!(r.app.sounds.index, was);
    assert_eq!(r.app.pat.sound, clean_name(&r.app.sounds.current.name));
    // the tempo, whole and fine
    r.app.fld_step(Fld::Set(P_TEMPO), 1, 7);
    assert_eq!(r.app.sh.get(P_TEMPO), 99);
    r.app.fld_step(Fld::Set(P_TEMPO_FINE), 1, 3);
    r.run(2);
    assert!((r.app.transport.bpm() - 99.3).abs() < 0.01, "{}", r.app.transport.bpm());
    assert_eq!(r.app.pat.bpm, 99);
}

#[test]
fn the_adjust_screen_opens_pages_and_its_buttons_work() {
    let mut r = bare_rig();
    r.touch_hit(HitId::Adjust);
    assert!(r.app.adjust_open);
    assert_eq!(r.app.tools().len(), 8);
    assert_eq!(r.app.tools()[0].cap, "TECH");
    assert!(r.app.tools()[0].on);
    let before = r.app.pat.nodes[1].p;
    r.touch_hit(HitId::AdjPlus(0));
    assert!((r.app.pat.nodes[1].p - (before + 0.05)).abs() < 1e-4, "STROKE +0.05: {}", r.app.pat.nodes[1].p);
    r.touch_hit(HitId::AdjMinus(0));
    assert!((r.app.pat.nodes[1].p - before).abs() < 1e-4);
    r.touch_hit(HitId::AdjTab(3));
    assert_eq!(r.app.adj_page, 3);
    let t0 = r.app.sh.get(P_TEMPO);
    r.touch_hit(HitId::AdjPlus(0));
    assert_eq!(r.app.sh.get(P_TEMPO), t0 + 1);
    // a page with more than six fields shows five and MORE
    r.touch_hit(HitId::AdjTab(7));
    assert_eq!(r.app.adj_slots().len(), 6);
    assert!(r.app.adj_slots()[5].label.starts_with("MORE"));
    r.touch_hit(HitId::AdjTile(5));
    assert_eq!(r.app.adj_sub, 1);
    r.touch_hit(HitId::AdjTile(5));
    assert_eq!(r.app.adj_sub, 0, "round again");
    // close
    r.touch_hit(HitId::Adjust);
    assert!(!r.app.adjust_open);
}

#[test]
fn a_held_button_repeats_and_speeds_up_and_a_drag_runs_a_number() {
    let mut r = bare_rig();
    r.touch_hit(HitId::Adjust);
    r.touch_hit(HitId::AdjTab(7));
    r.app.sh.t.set(H_TIMING, 0);
    let h = r.app.hit_list(8).into_iter().find(|h| h.id == HitId::AdjPlus(1)).unwrap();
    let (x, y) = h.centre();
    r.app.pointer(x, y);
    r.run(1);
    assert_eq!(r.app.sh.get(H_TIMING), 1, "a touch is one step");
    r.run(10);
    assert_eq!(r.app.sh.get(H_TIMING), 1, "it waits before it repeats");
    r.run(20);
    let slow = r.app.sh.get(H_TIMING);
    assert!(slow > 3, "then repeats: {slow}");
    r.run(60);
    let fast = r.app.sh.get(H_TIMING);
    assert!(fast - slow > 3 * (slow - 1), "and speeds up the longer it is held: {slow} then {fast}");
    r.app.pointer(-1.0, -1.0);
    r.run(1);
    let at = r.app.sh.get(H_TIMING);
    r.run(30);
    assert_eq!(r.app.sh.get(H_TIMING), at, "letting go stops it");
    // a drag along the value: one step for ten pixels
    r.app.sh.t.set(H_DRIFT, 50);
    let h = r.app.hit_list(8).into_iter().find(|h| h.id == HitId::AdjMid(2)).unwrap();
    let (x, y) = h.centre();
    r.app.pointer(x, y);
    r.app.pointer(x + 42.0, y);
    r.app.pointer(x + 42.0, y);
    assert_eq!(r.app.sh.get(H_DRIFT), 54);
    r.app.pointer(x - 8.0, y);
    assert_eq!(r.app.sh.get(H_DRIFT), 50 - 0, "back to where it began (a drag moves by the distance)");
    r.app.pointer(-1.0, -1.0);
}

#[test]
fn the_dials_move_the_chosen_number_on_the_adjust_screen() {
    let mut r = bare_rig();
    r.touch_hit(HitId::Adjust);
    r.app.adj_select_page(7);
    let at = r.app.adj_fields(7).iter().position(|f| *f == Fld::Set(H_TIMING)).expect("timing is on the page");
    r.app.adj_focus = 0;
    r.app.adj_nav(-1, 0, 0);
    assert!(r.app.adj_focus > 0, "up and down choose");
    r.app.adj_focus = at;
    r.app.sh.t.set(H_TIMING, 20);
    let t = r.app.sh.get(H_TIMING);
    r.app.adj_nav(0, 1, 0);
    assert_eq!(r.app.sh.get(H_TIMING), t + 5, "the first dial: five steps");
    r.app.adj_nav(0, 0, -1);
    assert_eq!(r.app.sh.get(H_TIMING), t + 4, "the second: one");
    r.app.adj_reset_focus();
    assert_eq!(r.app.sh.get(H_TIMING), DEFS[H_TIMING].default, "select puts it back");
}

#[test]
fn adjust_screen_touch_targets_are_big_and_apart() {
    let mut r = bare_rig();
    r.touch_hit(HitId::Adjust);
    for page in 0..8 {
        r.app.adj_select_page(page);
        for tech in [false, true] {
            if tech {
                r.app.load_library(idx("BACKSPIN>BABY FILL"), false);
            }
            let v = r.app.hit_list(8);
            for h in &v {
                if matches!(h.id, HitId::Graph | HitId::Fader) {
                    continue;
                }
                assert!(h.w >= 48 && h.h >= 48, "page {page}: {:?} is {}x{}", h.id, h.w, h.h);
                assert!(h.x >= 0 && h.y >= 0 && h.x + h.w <= W as i32 && h.y + h.h <= H as i32, "{:?} leaves the picture", h.id);
            }
            for (i, a) in v.iter().enumerate() {
                for b in &v[i + 1..] {
                    let overlap = a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
                    assert!(!overlap, "page {page}: {:?} and {:?} overlap", a.id, b.id);
                }
            }
        }
    }
}

#[test]
fn the_library_tabs_fit_and_the_status_after_a_load_is_true() {
    // the three tabs' words sit inside their own tab and well inside the screen edge
    let tw = LIB_W / 3;
    for (k, name) in library::CATEGORIES.iter().enumerate() {
        let w = crate::ui_kit::width(name, Face::C14, 0.0);
        let room = if k == 2 { LIB_W - 2 * tw } else { tw };
        assert!(w + 10 <= room, "{name} is {w} px in a tab of {room}");
    }
    let mut r = bare_rig();
    r.app.load_library(idx("TEAR"), false);
    assert!(r.app.status.contains("HOLD A PAD TO SAVE"));
    r.app.save_slot(0);
    r.app.load_library(idx("TEAR"), false);
    assert!(!r.app.status.contains("HOLD A PAD"), "already saved: no hint ({})", r.app.status);
    // a touch of anything else clears it
    r.app.say("OLD NEWS");
    r.touch_hit(HitId::Rail(0));
    assert!(r.app.status.is_empty(), "{}", r.app.status);
}

// ============================================================================================== settings

#[test]
fn the_settings_that_were_there_keep_their_labels_ranges_and_defaults() {
    // a saved patch keeps a setting by its label and its place in its range: none of these may change
    let old: [(&str, i32, i32, i32, i32, bool); 23] = [
        ("Mode", 0, 3, 0, 1, true), ("Level", 0, 100, 80, 5, false), ("Tempo", 40, 220, 92, 1, false), ("Transport", 0, 1, 0, 1, true),
        ("Platter torque", 10, 100, 100, 5, false), ("Cue", 0, 100, 0, 1, false), ("Snap", 0, 4, 2, 1, true), ("Fader curve", 0, 2, 1, 1, true),
        ("Fader hold", 0, 1, 0, 1, true), ("Click", 0, 1, 1, 1, true), ("Overdub", 0, 1, 0, 1, true), ("Takes", 0, 2, 0, 1, true),
        ("Simplify", 0, 3, 2, 1, true), ("Chain", 0, 1, 0, 1, true), ("Humanise", 0, 1, 1, 1, true), ("Humanise timing", 0, 100, 10, 1, false),
        ("Humanise drift", 0, 100, 8, 1, false), ("Humanise push", -100, 100, 0, 1, false), ("Humanise fader lag", 0, 100, 10, 1, false),
        ("Humanise ghosts", 0, 100, 0, 1, false), ("Humanise tired hand", 0, 100, 0, 1, false), ("Fresh each loop", 0, 1, 0, 1, true), ("Humanise seed", 1, 999, 1, 1, false),
    ];
    for (i, (label, min, max, def, step, wrap)) in old.iter().enumerate() {
        let d = &DEFS[i];
        assert_eq!((d.label, d.min, d.max, d.default, d.step, d.wrap), (*label, *min, *max, *def, *step, *wrap), "setting {i}");
    }
    let mut labels: Vec<&str> = DEFS.iter().map(|d| d.label).collect();
    labels.sort();
    labels.dedup();
    assert_eq!(labels.len(), NP, "labels are the saved keys: unique");
    // an old patch (only those) restores, and the new settings are at their defaults
    let mut a = EtchApp::bare(Arc::new(Clock::new()));
    a.sh.t.set(P_TEMPO, 120);
    a.sh.t.set(H_SEED, 77);
    let saved: Vec<crate::app::Param> = a.instance_params().into_iter().filter(|p| old.iter().any(|o| o.0 == p.label) || p.norm.is_none()).collect();
    let mut b = EtchApp::bare(Arc::new(Clock::new()));
    b.sh.t.set(M_CEIL, 30);
    b.restore_params(&saved);
    assert_eq!((b.sh.get(P_TEMPO), b.sh.get(H_SEED)), (120, 77));
    assert_eq!(b.sh.get(M_CEIL), 30, "a setting the patch does not know is left alone");
    assert_eq!(b.tech.as_ref().map(|t| t.entry), Some(0).filter(|_| b.tech.is_some()).or(b.tech.as_ref().map(|t| t.entry)));
}

#[test]
fn every_setting_is_on_exactly_one_page_of_the_sheet() {
    let a = EtchApp::bare(Arc::new(Clock::new()));
    let sheet = a.sheet();
    for i in 0..NP {
        assert_eq!(sheet.iter().filter(|r| **r == Row::P(i)).count(), 1, "{} is on one page", DEFS[i].label);
    }
    assert_eq!(sheet.iter().filter(|r| **r == Row::Sound).count(), 1);
    assert!(a.groups().iter().any(|g| g.0 == "MOTOR"), "a MOTOR page");
    for (name, rows) in a.groups() {
        assert!(rows.len() <= kit::ROWS_PER_PAGE, "{name} fits a page");
    }
    assert_eq!(a.pages(), 5);
    // the pages and their rows cover the sheet in order
    let mut at = 0;
    for k in 0..a.pages() {
        assert_eq!(a.page_start(k), at);
        at += a.groups()[k].1.len();
    }
    assert_eq!(at, sheet.len());
}

#[test]
fn the_new_settings_save_and_restore_under_their_labels() {
    let mut a = EtchApp::bare(Arc::new(Clock::new()));
    for (i, v) in [(P_TEMPO_FINE, 7), (P_PITCH, -5), (P_GRID, 24), (P_COUNTIN, 2), (P_CLICKLVL, 55), (P_REDUCE, 12), (P_QSTR, 60), (P_STRETCH, 200), (P_SHIFT, 16), (M_LEAD, 0), (M_LEADMS, 25), (M_HOLDK, 120), (M_LAGDEG, 12), (M_INERTIA, 42), (M_CEIL, 52)] {
        a.sh.t.set(i, v);
    }
    let saved = a.instance_params();
    let mut b = EtchApp::bare(Arc::new(Clock::new()));
    b.restore_params(&saved);
    for i in 0..NP {
        assert_eq!(a.sh.get(i), b.sh.get(i), "{} came back", DEFS[i].label);
    }
}

#[test]
fn the_presets_set_the_numbers_beside_them_and_custom_is_custom() {
    let mut r = bare_rig();
    assert_eq!(r.app.sh.get(M_CEIL), 52);
    assert!(r.app.value(Row::TorquePreset).contains("7.6 V"), "the default is the BO2008 at 7.6 V");
    r.app.adjust(Row::TorquePreset, 1, false);
    assert_eq!(r.app.sh.get(M_CEIL), 39);
    r.app.adjust(Row::TorquePreset, 1, false);
    assert_eq!(r.app.sh.get(M_CEIL), 28);
    r.app.adjust(Row::TorquePreset, 1, false);
    assert_eq!(r.app.sh.get(M_CEIL), 80, "round to the old estimate");
    r.app.adjust(Row::InertiaPreset, 1, false);
    assert_eq!(r.app.sh.get(M_INERTIA), 2000, "from the default 4.2 round to the old estimate");
    r.app.adjust(Row::InertiaPreset, 1, false);
    assert_eq!(r.app.sh.get(M_INERTIA), 27);
    r.app.adjust(Row::InertiaPreset, 1, false);
    assert_eq!(r.app.sh.get(M_INERTIA), 42);
    r.app.sh.t.set(M_INERTIA, 33);
    assert_eq!(r.app.value(Row::InertiaPreset), "CUSTOM");
    r.app.reset(Row::InertiaPreset);
    assert_eq!(r.app.sh.get(M_INERTIA), 42);
    for (name, v) in TORQUE_PRESETS.iter().chain(INERTIA_PRESETS.iter()) {
        assert!(!name.is_empty() && *v > 0);
    }
    assert_eq!(TORQUE_PRESETS.map(|p| p.1), [80, 52, 39, 28]);
    assert_eq!(INERTIA_PRESETS.map(|p| p.1), [2000, 27, 42]);
}

// ============================================================================================== count-in, click, pitch

#[test]
fn the_count_in_is_set_before_recording_and_zero_records_at_once() {
    for (bars, beats) in [(0, 0.0f32), (1, 4.0), (2, 8.0)] {
        let mut r = bare_rig();
        r.app.sh.t.set(P_COUNTIN, bars);
        r.app.toggle_rec();
        assert_eq!(r.app.sh.cin.get(), beats, "{bars} bars");
        assert_eq!(r.app.sh.count_in(), beats as f64);
        r.seconds(0.5);
        let recording_now = r.app.sh.count_in() <= r.app.transport.snap().beat;
        assert_eq!(recording_now, bars == 0, "{bars} bars: recording after half a second is {recording_now}");
        r.app.toggle_rec();
        r.run(2);
    }
}

#[test]
fn the_click_level_is_the_loudness_of_the_click() {
    let loud = |level: i32| {
        let mut r = bare_rig();
        r.app.sh.t.set(P_CLICKLVL, level);
        r.app.sh.t.set(P_CLICK, 1);
        r.app.toggle_rec();
        r.seconds(0.4);
        peak(&r.out)
    };
    let (low, high) = (loud(20), loud(100));
    assert!(low > 0.01, "a click is heard ({low})");
    assert!((high / low - 5.0).abs() < 0.6, "five times the level, five times the click: {low} then {high}");
    assert!(loud(0) < 1e-4, "zero is silent");
}

#[test]
fn the_pitch_reads_the_sound_faster_or_slower_for_the_same_platter() {
    let rate = |st: i32| {
        let mut r = Rig::playing(sweep(2), 100, 100);
        r.app.sh.t.set(P_PITCH, st);
        r.seconds(0.7);
        r.app.sh.out.rate.get().abs()
    };
    let base = rate(0);
    assert!(base > 0.01, "{base}");
    assert!((rate(12) / base - 2.0).abs() < 0.05, "an octave up reads twice as fast");
    assert!((rate(-12) / base - 0.5).abs() < 0.03);
}

// ============================================================================================== editing numbers

#[test]
fn quantise_strength_stretch_factor_and_shift_step_are_used() {
    let mut r = bare_rig();
    r.app.load_library(idx("BABY"), false);
    r.app.pat.nodes[1].t = 0.9;
    r.app.sh.t.set(P_SNAP, 0); // 1/4
    r.app.sh.t.set(P_GRID, 0);
    r.app.set_mode(M_EDIT as usize);
    r.app.sh.t.set(P_QSTR, 50);
    r.app.tool(Tool::Quant);
    assert!((r.app.pat.nodes[1].t - 0.95).abs() < 1e-4, "half way to the grid: {}", r.app.pat.nodes[1].t);
    r.app.sh.t.set(P_QSTR, 100);
    r.app.tool(Tool::Quant);
    assert!((r.app.pat.nodes[1].t - 1.0).abs() < 1e-4, "all the way");
    // stretch
    let len = r.app.pat.len();
    r.app.sh.t.set(P_STRETCH, 200);
    assert_eq!(r.app.stretch_factor(), 2.0);
    r.app.sel = Some((0.0, 2.0));
    r.app.tool(Tool::Stretch);
    assert!(r.app.pat.nodes.iter().any(|n| (n.t - 2.0).abs() < 0.05) && r.app.pat.len() == len);
    // shift
    r.app.sel = None;
    let p0 = r.app.pat.nodes[1].p;
    r.app.sh.t.set(P_SHIFT, 16);
    assert_eq!(r.app.shift_step(), 0.25);
    r.app.tool(Tool::Up);
    assert!((r.app.pat.nodes[1].p - (p0 + 0.25)).abs() < 1e-4);
    // a custom grid in 64ths is the snap grid
    r.app.sh.t.set(P_GRID, 12);
    assert!((r.app.grid() - 12.0 / 64.0).abs() < 1e-6);
    r.app.sh.t.set(P_GRID, 0);
    assert_eq!(r.app.grid(), SNAP_BEATS[0]);
    // the reduction: custom tolerance beats the level
    assert_eq!(r.app.reduce_eps(), SIMPLIFY_EPS[2]);
    r.app.sh.t.set(P_REDUCE, 40);
    assert!((r.app.reduce_eps() - 0.04).abs() < 1e-6);
}

#[test]
fn quantise_by_strength_zero_leaves_everything_and_one_is_quantise() {
    let p = library::all()[idx("TEAR")].pattern.clone();
    let mut q = p.clone();
    q.nodes[2].t += 0.07;
    assert_eq!(quantise_by(&q, (0.0, 4.0), 0.25, 0.0).nodes, q.nodes);
    assert_eq!(quantise_by(&q, (0.0, 4.0), 0.25, 1.0), quantise(&q, (0.0, 4.0), 0.25));
}

#[test]
fn with_bars_repeats_or_cuts_and_stays_valid() {
    for e in library::all() {
        for bars in 1..=4u8 {
            let p = with_bars(&e.pattern, bars);
            assert_eq!(p.validate(), Ok(()), "{} at {bars} bars", e.name);
            assert_eq!(p.bars, bars);
        }
    }
    let two = with_bars(&library::all()[0].pattern, 2);
    let r = Rendered::grid(&two);
    assert!((r.pos_grid(1.0) - r.pos_grid(5.0)).abs() < 1e-5, "the second bar is the first again");
}

// ============================================================================================== playing while a number changes

#[test]
fn a_number_changed_while_playing_arrives_at_the_next_loop_and_nothing_jumps() {
    let i = idx("BACKSPIN-FORWARD");
    let mut r = Rig::playing(library::all()[i].pattern.clone(), 70, 100);
    r.app.tech = Some(library::fresh(i));
    r.app.defer_gen = 0;
    let spb = 60.0 / 70.0f64;
    // play into the first loop
    r.seconds(1.0);
    let b = r.app.transport.snap().beat;
    assert!(b > 1.0 && b < 3.0, "inside the first loop: {b}");
    let total = 4.0f64;
    let beats: Vec<f64> = (0..40).map(|k| b + 0.05 + k as f64 * 0.05).take_while(|x| *x < total).collect();
    let now: Vec<f32> = beats.iter().map(|x| r.app.pos_abs(*x)).collect();
    let fader_bank = |r: &Rig, bank: usize| (0..r.app.sh.seq_cells.load(Relaxed) as usize).map(|c| r.app.sh.ftab[bank][c].load(Relaxed)).collect::<Vec<_>>();
    let (cur_before, next_before) = (fader_bank(&r, 0), fader_bank(&r, 1));
    // the change: a deeper spin back and a different fader close
    r.app.fld_step(Fld::Tech(0), 1, 12);
    r.app.fld_step(Fld::Tech(7), 1, 6);
    r.tick();
    let after: Vec<f32> = beats.iter().map(|x| r.app.pos_abs(*x)).collect();
    assert_eq!(now, after, "the loop that is playing is not touched");
    assert_eq!(fader_bank(&r, 0), cur_before, "nor is its fader");
    assert_ne!(fader_bank(&r, 1), next_before, "the next loop's fader has the change");
    let next_pos: Vec<f32> = (0..38).map(|k| r.app.pos_abs(total + 0.2 + k as f64 * 0.1)).collect();
    let new_low = r.app.pat.nodes.iter().map(|n| n.p).fold(f32::MAX, f32::min);
    assert!(next_pos.iter().cloned().fold(f32::MAX, f32::min) < -1.9 && new_low <= -1.9, "the next loop has the deeper spin ({new_low})");
    assert!(r.app.play.as_ref().unwrap().cur_gen != r.app.gen, "pending until the loop ends");
    // run through the boundary and a loop more: the platter never jumps and never lags beyond the flag
    let mut last = r.app.reading.angle;
    let mut worst = 0.0f64;
    let planned_max = (0..(8.0 * spb * 30.0) as usize).map(|k| {
        let b0 = b + k as f64 / 30.0 / spb;
        ((r.app.pos_abs(b0 + 1.0 / 30.0 / spb) - r.app.pos_abs(b0)) as f64 * TAU).abs()
    }).fold(0.0f64, f64::max);
    for _ in 0..(8.0 * spb * 30.0) as usize {
        r.tick();
        worst = worst.max((r.app.reading.angle - last).abs());
        last = r.app.reading.angle;
    }
    assert!(worst < planned_max * 1.4 + 0.1, "no jump: the largest step a tick was {worst:.3} rad, the curve's own {planned_max:.3}");
    assert!(r.app.play.as_ref().unwrap().cur_gen == r.app.gen, "the change has arrived");
    assert!(r.app.lag.max_err < 20f64.to_radians(), "{:.1} deg", r.app.lag.max_err.to_degrees());
}

#[test]
fn a_hand_edit_while_playing_is_applied_at_once_as_before() {
    let mut r = Rig::playing(library::all()[0].pattern.clone(), 100, 100);
    r.seconds(0.5);
    let g0 = r.app.play.as_ref().unwrap().cur_gen;
    r.app.pat.nodes[1].p += 0.2;
    r.app.gen += 1;
    r.tick();
    assert_ne!(r.app.play.as_ref().unwrap().cur_gen, g0);
    assert_eq!(r.app.play.as_ref().unwrap().cur_gen, r.app.gen);
}

#[test]
fn a_curve_faster_than_the_motor_says_so() {
    let mut r = bare_rig();
    r.app.load_library(idx("BACKSPIN-FORWARD"), false);
    r.app.sh.t.set(P_TEMPO, 200);
    r.app.apply_sync();
    r.app.fld_step(Fld::Tech(0), 1, 40);
    assert!(r.app.status.contains("RPM"), "{}", r.app.status);
}

// ============================================================================================== the motor page

fn track_with(pat: Pattern, bpm: i32, torque: i32, loops: f32, pre: &dyn Fn(&mut Rig)) -> (Track, Rig) {
    let mut r = Rig::playing(pat, bpm, torque);
    pre(&mut r);
    let len = r.app.pat.len() as f64;
    let spb = 60.0 / bpm as f64;
    let ticks = (len * spb * loops as f64 * 30.0).ceil() as usize;
    let (mut max, mut sq, mut worst_ms, mut n) = (0.0f64, 0.0f64, 0.0f64, 0);
    for k in 0..ticks {
        r.tick();
        if r.app.lag.flag && std::env::var("ETCH_DIAG").is_ok() {
            eprintln!("FLAG tick {k} of {ticks}: err {:.2} deg", deg(r.app.lag.err));
        }
        if k < 12 {
            continue;
        }
        let err = r.app.lag.err;
        max = max.max(err.abs());
        sq += err * err;
        n += 1;
        let b = r.app.transport.snap().beat - TICK_FRAMES as f64 / SR / spb;
        let h = 0.01 / spb;
        let rate = ((r.app.pos_abs(b + h) - r.app.pos_abs((b - h).max(0.0))) as f64 / (2.0 * h) / spb * TAU).abs();
        if rate > 1.0 {
            worst_ms = worst_ms.max(err.abs() / rate * 1e3);
        }
    }
    let t = Track { max_deg: deg(max), max_ms: worst_ms, rms_deg: deg((sq / n.max(1) as f64).sqrt()), delay_ms: 0.0, flagged: r.app.lag.frames_flagged, ticks, worst_gap: 0.0, mean_gap: 0.0 };
    (t, r)
}

#[test]
fn etchs_default_model_numbers_are_the_technics_default_scribble_has_too() {
    let a = EtchApp::bare(Arc::new(Clock::new()));
    assert_eq!(model_params(&a.sh.t), crate::platter::ModelParams::default(), "Scribble, which sets nothing, has the same");
    assert_eq!(model_params(&a.sh.t), crate::platter::ModelParams::technics());
    assert_eq!(torque_for(&a.sh.t), crate::platter::BO2008_STALL_MNM);
    assert_eq!(feel_preset_at(&a.sh.t), Some(0), "the TECHNICS SL-1200 preset is the default");
    for pct in [10, 25, 50, 100] {
        let mut b = EtchApp::bare(Arc::new(Clock::new()));
        b.sh.t.set(P_TORQUE, pct);
        assert!((torque_for(&b.sh.t) - 5.2 * pct as f32 / 100.0).abs() < 1e-5, "{pct}%");
    }
}

#[test]
fn the_feel_presets_set_the_models_numbers_and_the_old_ones_stay_reachable() {
    let mut r = bare_rig();
    r.app.set_feel_preset(1);
    assert_eq!(model_params(&r.app.sh.t), crate::platter::ModelParams::sim_estimate(), "SIM ESTIMATE (OLD) is the old model, whole");
    assert_eq!(r.app.value(Row::FeelPreset), "SIM ESTIMATE (OLD)");
    r.app.adjust(Row::FeelPreset, 1, false);
    assert_eq!(r.app.value(Row::FeelPreset), "TECHNICS SL-1200", "stepping goes round");
    assert_eq!(model_params(&r.app.sh.t), crate::platter::ModelParams::technics());
    r.app.sh.t.set(V_START, 900);
    assert_eq!(r.app.value(Row::FeelPreset), "CUSTOM");
    r.app.reset(Row::FeelPreset);
    assert_eq!(r.app.value(Row::FeelPreset), "TECHNICS SL-1200");
    // every number of the feel is a setting on the page of its own, and the old torque and inertia presets are still there
    let page = r.app.groups().into_iter().find(|g| g.0 == "PLATTER FEEL").expect("a PLATTER FEEL page");
    assert_eq!(page.1.len(), 6);
    assert_eq!(TORQUE_PRESETS[0].0, "SIM ESTIMATE (OLD)");
    assert_eq!(INERTIA_PRESETS[1].0, "LIGHT (2.7 G CM2)");
    assert_eq!(INERTIA_PRESETS[2].0, "STEEL DISC (4.2 G CM2)");
    // the numbers reach the platter
    r.app.sh.t.set(V_INERTIA, 100);
    r.run(2);
    assert!((r.app.sim.params().virt_inertia - 0.01).abs() < 1e-9, "{:?}", r.app.sim.params());
    r.app.sh.t.set(V_ON, 0);
    r.run(2);
    assert_eq!(r.app.sim.params().virt_inertia, 0.0, "the feel layer can be turned off");
}

#[test]
fn the_model_numbers_reach_the_platter_and_the_torque_limit_follows_the_ceiling() {
    let mut r = bare_rig();
    r.app.sh.t.set(M_CEIL, 28);
    r.app.sh.t.set(M_INERTIA, 42);
    r.run(2);
    let p = r.app.sim.params();
    assert!((p.torque_ceiling - 2.8).abs() < 1e-6 && (p.inertia_gcm2() - 4.2).abs() < 1e-6, "{p:?}");
    assert!((torque_for(&r.app.sh.t) - 2.8).abs() < 1e-6, "100% of the ceiling");
    r.app.sh.t.set(P_TORQUE, 50);
    assert!((torque_for(&r.app.sh.t) - 1.4).abs() < 1e-6, "a share of the ceiling");
    assert!(r.app.show(P_TORQUE).contains("1.4"));
}

#[test]
fn etch_tracks_the_whole_library_with_the_bo2008_numbers() {
    // the stated tolerance: the platter stays within 12 degrees of the curve and 40 ms of it, the flag stays down.
    // Every torque ceiling of the BO2008 and both inertias (real figures; whether the real motor does this is not measured)
    const TOL_DEG: f64 = 12.0;
    const TOL_MS: f64 = 40.0;
    let mut worst = (0.0f64, String::new());
    for (cname, ceil) in [("5.2", 52), ("3.9", 39), ("2.8", 28)] {
        for (iname, inertia) in [("2.7", 27), ("4.2", 42)] {
            for e in library::all() {
                let pre = move |r: &mut Rig| {
                    r.app.sh.t.set(M_CEIL, ceil);
                    r.app.sh.t.set(M_INERTIA, inertia);
                };
                let (t, _) = track_with(long(&e.pattern, 2), 92, 100, 1.0, &pre);
                if t.max_deg > worst.0 {
                    worst = (t.max_deg, format!("{} at {cname} mN m, {iname} g cm2", e.name));
                }
                assert!(t.max_deg < TOL_DEG, "{} at {cname} mN m, {iname} g cm2: {:.2} deg off", e.name, t.max_deg);
                assert!(t.max_ms < TOL_MS, "{} at {cname} mN m, {iname} g cm2: {:.1} ms behind", e.name, t.max_ms);
                // the flag is position error and nothing else, and there is no allowance: it never rises
                assert_eq!(t.flagged, 0, "{} at {cname} mN m, {iname} g cm2: the flag was up for {} of {} ticks", e.name, t.flagged, t.ticks);
            }
        }
    }
    eprintln!("BO2008 WORST {:.2} deg: {}", worst.0, worst.1);
}

#[test]
fn the_old_estimate_still_tracks_as_it_did() {
    for name in ["BABY", "FORWARD", "ORBIT", "CHIRP", "HYDROPLANE"] {
        let p = entry(name).pattern.clone();
        let (t, _) = track_with(long(&p, 2), 92, 100, 1.0, &|r: &mut Rig| r.app.set_feel_preset(1));
        assert!(t.max_deg < 25.0, "{name}: {:.2} deg", t.max_deg);
    }
}

#[test]
fn the_lag_flag_appears_when_the_ceiling_is_set_too_low() {
    // a ceiling of 1 mN m with the old (heavy) disc cannot turn a fast tear
    let p = long(&entry("TEAR").pattern, 2);
    let (low, r) = track_with(p.clone(), 140, 100, 1.0, &|r: &mut Rig| {
        r.app.set_feel_preset(1);
        r.app.sh.t.set(M_CEIL, 10);
    });
    eprintln!("LAG low ceiling: max {:.1} deg, flagged {} of {}", low.max_deg, low.flagged, low.ticks);
    assert!(low.flagged > 5 && low.max_deg > 20.0, "the flag is up ({} ticks, {:.1} deg)", low.flagged, low.max_deg);
    assert!(r.app.lag.max_err > 0.3);
    // the same pattern with the old ceiling is fine
    let (ok, _) = track_with(p, 140, 100, 1.0, &|r: &mut Rig| r.app.set_feel_preset(1));
    assert!(ok.flagged < low.flagged / 2, "{} against {}", ok.flagged, low.flagged);
    // and the real light disc with a small share of a 1 mN m ceiling: it falls behind, and that is what raises the flag
    let (steel, _) = track_with(entry("BABY 16THS").pattern.clone(), 190, 10, 2.0, &|r: &mut Rig| {
        r.app.sh.t.set(M_CEIL, 10);
        r.app.sh.t.set(M_INERTIA, 42);
    });
    assert!(steel.flagged > 5, "{} ticks flagged", steel.flagged);
}

#[test]
fn lead_off_and_extra_lead_change_how_the_motor_is_told_the_curve() {
    let (with, _) = track_with(sweep(2), 100, 100, 1.0, &|_| {});
    let (without, _) = track_with(sweep(2), 100, 100, 1.0, &|r: &mut Rig| r.app.sh.t.set(M_LEAD, 0));
    eprintln!("LEAD on {:.2} deg, off {:.2} deg", with.max_deg, without.max_deg);
    assert!(without.max_deg > with.max_deg, "the lead helps: {:.2} against {:.2}", with.max_deg, without.max_deg);
    // with the lead off the command stands still for the tick
    let mut r = Rig::playing(sweep(2), 100, 100);
    r.app.sh.t.set(M_LEAD, 0);
    r.seconds(0.6);
    assert_eq!(r.app.motor.hold_rate, 0.0);
    r.app.sh.t.set(M_LEAD, 1);
    r.seconds(0.2);
    assert_ne!(r.app.motor.hold_rate, 0.0);
    // extra lead aims further ahead: the commanded angle is further along the curve's direction
    let mut a = Rig::playing(sweep(2), 100, 100);
    a.seconds(0.7);
    a.app.tick(&a.input.clone());
    let base = a.app.motor.hold.unwrap();
    let mut b = Rig::playing(sweep(2), 100, 100);
    b.app.sh.t.set(M_LEADMS, 40);
    b.seconds(0.7);
    b.app.tick(&b.input.clone());
    assert!((b.app.motor.hold.unwrap() - base).abs() > 1e-4, "the extra lead moves the aim");
}

#[test]
fn the_lag_flag_threshold_is_a_setting() {
    // a threshold of 1 degree flags a small lag that the default of 6 does not
    let run = |deg: i32| {
        let (t, _) = track_with(sweep(2), 100, 100, 1.0, &|r: &mut Rig| {
            r.app.sh.t.set(M_LAGDEG, deg);
            r.app.sh.t.set(M_LEAD, 0);
        });
        t.flagged
    };
    let (tight, loose) = (run(1), run(45));
    assert!(tight > loose, "{tight} flagged at 1 degree, {loose} at 45");
    assert_eq!(loose, 0, "a wide threshold never flags");
}

#[test]
fn hold_stiffness_is_a_setting_and_a_soft_loop_follows_looser() {
    let (stiff, _) = track_with(sweep(2), 100, 100, 1.0, &|_| {});
    let (soft, _) = track_with(sweep(2), 100, 100, 1.0, &|r: &mut Rig| r.app.sh.t.set(M_HOLDK, 10));
    eprintln!("HOLD stiff {:.2} deg, soft {:.2} deg", stiff.max_deg, soft.max_deg);
    assert!(soft.max_deg > stiff.max_deg, "a softer loop is further off: {:.2} against {:.2}", soft.max_deg, stiff.max_deg);
}

/// Prints the table of technique numbers for docs/ETCH.md (`cargo test --release --lib dump_technique_table -- --ignored --nocapture`).
#[test]
#[ignore]
fn dump_technique_table() {
    for e in library::all() {
        println!("### {}\n\n| Number | Range | Step | Default |\n|---|---|---|---|", e.name);
        for i in 0..e.tech.count() {
            let (sp, _) = e.tech.spec(i).unwrap();
            let r = if sp.unit == tq::Unit::Choice { sp.choices.join(" / ") } else { format!("{} to {}", tq::show(sp, sp.min), tq::show(sp, sp.max)) };
            let st = if sp.unit == tq::Unit::Choice { "-".to_string() } else { format!("{}", sp.step) };
            println!("| {} | {} | {} | {} |", e.tech.label(i), r, st, tq::show(sp, e.defaults[i]));
        }
        println!();
    }
}

#[test]
fn the_page_tile_of_the_sheet_turns_the_page_and_every_page_is_reached() {
    let mut r = bare_rig();
    r.touch_hit(HitId::Menu);
    assert!(r.app.menu);
    for want in [1usize, 2, 3, 4, 0] {
        r.touch_hit(HitId::Page);
        r.run(2);
        assert_eq!(r.app.page(), want, "focus {}", r.app.focus);
    }
}


// ============================================================================================== the lag flag is position error

#[test]
fn the_flag_is_position_error_and_the_torque_the_curve_asks_for_never_raises_it() {
    // what the platter does about it is not the flag's business: only how far it is from the curve
    assert!(frame::lag_over(0.2, LAG_FLAG_RAD), "12 degrees off against 6");
    assert!(!frame::lag_over(0.05, LAG_FLAG_RAD), "3 degrees off against 6");
    assert!(!frame::lag_over(-0.05, LAG_FLAG_RAD));
    assert!(frame::lag_over(-0.2, LAG_FLAG_RAD), "behind or ahead");
    // in play: the flag is only ever up within a few frames of an error beyond the threshold
    let p = long(&entry("TEAR").pattern, 2);
    let mut r = Rig::playing(p, 140, 100);
    r.app.set_feel_preset(1);
    r.app.sh.t.set(M_CEIL, 10);
    r.app.sh.t.set(M_HOLDK, 60);
    let thr = (r.app.sh.get(M_LAGDEG) as f64).to_radians();
    let (mut recent, mut worst_demand, mut ups, mut stray) = (0u32, 0.0f32, 0, 0);
    for _ in 0..120 {
        r.tick();
        recent = if r.app.lag.err.abs() > thr { LAG_HOLD_FRAMES } else { recent.saturating_sub(1) };
        worst_demand = worst_demand.max(r.app.lag.demand);
        if r.app.lag.flag {
            ups += 1;
            if recent == 0 {
                stray += 1;
            }
        }
    }
    assert!(ups > 5 && stray == 0, "the flag was up {ups} ticks, {stray} of them with no error beyond the threshold in the last {LAG_HOLD_FRAMES}");
    assert!(worst_demand > 0.0);
}

// ============================================================================================== MERGE EDITS

fn backspin_rig() -> Rig {
    let mut r = bare_rig();
    r.app.load_library(idx("BACKSPIN-FORWARD"), false);
    r.app.set_mode(M_DRAW as usize);
    r.app.adjust_open = true;
    r
}

/// The hand edits of the tests: the foot of the spin moved, the first push later, the settle node deleted, a node added,
/// the first gate quieter, a gate added.
fn hand_edit_backspin(r: &mut Rig) {
    r.app.sel_node = Some(3);
    r.app.fld_step(Fld::NodeP, 1, 16);
    r.app.sel_node = Some(1);
    r.app.fld_step(Fld::NodeT, 1, 6);
    r.app.sel_node = Some(4);
    r.app.tool(Tool::Delete);
    r.app.sel_gate = Some(0);
    r.app.fld_step(Fld::GateLevel, -1, 30);
    r.app.pat.nodes.insert(3, Node { t: 2.0, p: 0.0, smooth: true });
    r.app.pat.gates.insert(1, Gate { t0: 2.7, t1: 3.0, level: 0.5, attack: 0.0, release: 0.0 });
    r.app.pat.sanitise();
    r.app.mark_edited();
    r.app.touched_pattern();
}

#[test]
fn a_pattern_that_was_not_edited_has_no_edits_and_every_edit_is_found_against_the_curve() {
    for (i, e) in library::all().iter().enumerate() {
        let base = e.make(&e.pattern, &e.defaults);
        assert!(merge::diff(&base, &base).is_empty(), "{}", e.name);
        // replaying nothing on the same curve is the same curve
        let r = merge::replay(&[], &base, &base).expect("whole");
        assert_eq!((r.pat.nodes.clone(), r.pat.gates.clone(), r.applied, r.dropped.len()), (base.nodes.clone(), base.gates.clone(), 0, 0), "{} ({i})", e.name);
    }
    let mut r = backspin_rig();
    let e = &library::all()[idx("BACKSPIN-FORWARD")];
    let base = e.make(&r.app.pat, &e.defaults);
    hand_edit_backspin(&mut r);
    let ops = merge::diff(&base, &r.app.pat);
    let words: Vec<String> = ops.iter().map(|o| o.describe()).collect();
    assert_eq!(ops.len(), 6, "{words:?}");
    assert!(ops.iter().any(|o| matches!(o, merge::EditOp::NodeMove { i: 3, dp, .. } if (dp - 0.25).abs() < 0.01)), "{words:?}");
    assert!(ops.iter().any(|o| matches!(o, merge::EditOp::NodeMove { i: 1, dt, .. } if (dt - 6.0 / 64.0).abs() < 1e-3)), "{words:?}");
    assert!(ops.iter().any(|o| matches!(o, merge::EditOp::NodeDelete { i: 4 })), "{words:?}");
    assert!(ops.iter().any(|o| matches!(o, merge::EditOp::NodeAdd { prev: 2, next: 3, .. })), "{words:?}");
    assert!(ops.iter().any(|o| matches!(o, merge::EditOp::GateChange { i: 0, d } if (d[2] + 0.3).abs() < 1e-3)), "{words:?}");
    assert!(ops.iter().any(|o| matches!(o, merge::EditOp::GateAdd { .. })), "{words:?}");
    // replayed on the curve it came from, the edits make the pattern they were found in
    let again = merge::replay(&ops, &base, &base).expect("whole");
    assert_eq!(again.dropped.len(), 0);
    assert_eq!(again.applied, 6);
    assert_eq!(again.pat.nodes.len(), r.app.pat.nodes.len());
    for (a, b) in again.pat.nodes.iter().zip(&r.app.pat.nodes) {
        assert!((a.t - b.t).abs() < 2e-3 && (a.p - b.p).abs() < 2e-3, "{a:?} against {b:?}");
    }
    assert_eq!(again.pat.gates.len(), r.app.pat.gates.len());
}

#[test]
fn a_number_moved_on_an_edited_pattern_offers_three_choices_and_changes_nothing_until_one_is_made() {
    let mut r = backspin_rig();
    hand_edit_backspin(&mut r);
    let edited = r.app.pat.clone();
    r.app.adj_select_page(0);
    assert!(r.app.adj_fields(0).contains(&Fld::TechReset), "before: all the numbers");
    r.app.fld_step(Fld::Tech(0), 1, 4);
    assert_eq!(r.app.pat, edited, "nothing is touched");
    let p = r.app.pending().expect("the new numbers wait");
    assert!((p.vals[0] - 1.6).abs() < 1e-4 && (p.kept, p.dropped) == (6, 0), "{p:?}");
    let f = r.app.adj_fields(0);
    assert_eq!(f, vec![Fld::Tech(0), Fld::TechKeep, Fld::TechRegen, Fld::TechMerge], "the number that moved and the three choices");
    let slots = r.app.adj_slots();
    assert_eq!(slots[1].label, "KEEP AS EDITED");
    assert_eq!(slots[2].label, "REGENERATE FROM NUMBERS");
    assert_eq!(slots[3].label, "MERGE EDITS");
    assert!(slots[0].value.contains("1.60"), "{}", slots[0].value);
    // any other change to the pattern ends the wait
    r.app.sel_node = Some(2);
    r.app.fld_step(Fld::NodeP, 1, 1);
    assert!(r.app.pending().is_none(), "the pattern moved on: the proposal is stale");
}

#[test]
fn merge_replays_every_hand_edit_on_the_new_curve_in_one_undo_step() {
    let mut r = backspin_rig();
    let e = &library::all()[idx("BACKSPIN-FORWARD")];
    hand_edit_backspin(&mut r);
    let before = r.app.pat.clone();
    let vals_before = r.app.tech.as_ref().unwrap().vals.clone();
    r.app.fld_step(Fld::Tech(0), 1, 4);
    r.app.fld_act(Fld::TechMerge);
    let t = r.app.tech.clone().unwrap();
    assert!(t.edited, "a merged pattern is EDITED");
    assert!((t.vals[0] - 1.6).abs() < 1e-4, "with the new numbers as its base: {:?}", t.vals);
    assert!(r.app.pending().is_none());
    let new_base = e.make(&r.app.pat, &t.vals);
    let p = &r.app.pat;
    assert_eq!(p.nodes.len(), 6, "5 generated nodes less the deleted one plus the added one: {:?}", p.nodes);
    // the foot of the spin: the new curve's -1.6, with the hand's +0.25 on it
    let foot = p.nodes.iter().map(|n| n.p).fold(f32::MAX, f32::min);
    assert!((foot - (-1.6 + 0.25)).abs() < 0.02, "the moved foot is at about -1.35: {foot} in {:?}", p.nodes);
    // the first push is later by the same 6/64 of a beat
    assert!((p.nodes[1].t - (new_base.nodes[1].t + 6.0 / 64.0)).abs() < 1e-3, "{}", p.nodes[1].t);
    // the settle node is gone, as the hand deleted it
    assert!(!p.nodes.iter().any(|n| (n.t - 3.2).abs() < 1e-3), "{:?}", p.nodes);
    // the node that was added sits as far above the new curve as it did above the old
    let old_base = e.make(&before, &vals_before);
    let (old_c, new_c) = (Rendered::grid(&old_base), Rendered::grid(&new_base));
    let added_before = before.nodes.iter().find(|n| (n.t - 2.0).abs() < 1e-3).copied().expect("it was added");
    let dp = added_before.p - old_c.pos_grid(added_before.t);
    let added_after = p.nodes.iter().find(|n| n.t > 1.6 && n.t < 2.4).copied().expect("and is still there");
    assert!((added_after.p - (new_c.pos_grid(added_after.t) + dp)).abs() < 5e-3, "{added_after:?} dp {dp}");
    // the gates: the first one quieter, one added
    assert!((p.gates[0].level - 0.7).abs() < 1e-3, "{:?}", p.gates);
    assert_eq!(p.gates.len(), 3);
    // nothing was dropped, and it says so
    assert!(r.app.status.contains("6 EDITS APPLIED, 0 DROPPED"), "{}", r.app.status);
    assert_eq!(r.app.merge_note.as_ref().map(|m| m.0.len()), Some(1));
    assert_eq!(p.validate(), Ok(()));
    // ONE undo step puts the edited pattern and its old numbers back
    let merged = r.app.pat.clone();
    r.app.undo();
    assert_eq!(r.app.pat, before);
    assert_eq!(r.app.tech.as_ref().unwrap().vals, vals_before);
    assert!(r.app.tech.as_ref().unwrap().edited);
    assert!(r.app.pending().is_none());
    r.app.redo();
    assert_eq!(r.app.pat, merged, "and redo brings the merge back");
    // the merged pattern and its numbers are saved and restored like any other
    let back = Pattern::from_text(&r.app.pat.to_text()).expect("reads back");
    assert_eq!(back.nodes.len(), r.app.pat.nodes.len());
    let st = library::state_from_text(&library::state_to_text(r.app.tech.as_ref().unwrap())).expect("reads back");
    assert!(st.edited && (st.vals[0] - 1.6).abs() < 1e-4);
    // and a second merge works from the new base
    r.app.fld_step(Fld::Tech(0), -1, 2);
    assert!(r.app.pending().is_some());
    r.app.fld_act(Fld::TechMerge);
    assert!((r.app.tech.as_ref().unwrap().vals[0] - 1.5).abs() < 1e-4);
    assert!(r.app.pat.nodes.iter().any(|n| (n.p - (-1.5 + 0.25)).abs() < 0.02), "the foot follows: {:?}", r.app.pat.nodes);
}

#[test]
fn an_edit_whose_target_is_gone_is_dropped_and_listed_never_silently() {
    let mut r = backspin_rig();
    // the settle node (index 4) is moved by hand, and so is the foot (index 3)
    r.app.sel_node = Some(4);
    r.app.fld_step(Fld::NodeP, 1, 8);
    r.app.sel_node = Some(3);
    r.app.fld_step(Fld::NodeP, 1, 16);
    let before = r.app.pat.clone();
    // SETTLE (number 6) down to 0: the settle node is not made at all
    r.app.fld_step(Fld::Tech(6), -1, 14);
    let p = r.app.pending().expect("waiting").clone();
    assert!(p.vals[6].abs() < 1e-4);
    assert_eq!((p.kept, p.dropped), (1, 1), "the preview says what a merge would do");
    assert!(r.app.status.contains("KEEP 1 EDIT AND DROP 1"), "{}", r.app.status);
    r.app.fld_act(Fld::TechMerge);
    assert!(r.app.status.contains("1 EDIT APPLIED, 1 DROPPED"), "{}", r.app.status);
    let note = r.app.merge_note.clone().expect("the list stays on the graph");
    assert_eq!(note.0.len(), 2, "{:?}", note.0);
    assert!(note.0[1].starts_with("NODE 5 MOVED") && note.0[1].ends_with("GONE"), "{:?}", note.0);
    assert!(r.app.pat.nodes.iter().any(|n| (n.p - (-1.4 + 0.25)).abs() < 0.02), "the other edit landed: {:?}", r.app.pat.nodes);
    assert_eq!(r.app.pat.nodes.len(), 5, "no settle node");
    // any further change takes the note away; undo brings the whole old pattern back
    r.app.undo();
    assert_eq!(r.app.pat, before);
    assert!(r.app.merge_note.is_none());
}

#[test]
fn merge_is_refused_when_the_length_was_changed_and_regenerate_and_keep_still_work() {
    let mut r = backspin_rig();
    hand_edit_backspin(&mut r);
    let p = edit::with_bars(&r.app.pat, 2);
    r.app.replace(p);
    r.app.fld_step(Fld::Tech(0), 1, 2);
    let before = r.app.pat.clone();
    r.app.fld_act(Fld::TechMerge);
    assert_eq!(r.app.pat, before, "nothing changed");
    assert!(r.app.status.contains("LENGTH"), "{}", r.app.status);
    // REGENERATE asks twice and then replaces the edits with the new curve
    let mut q = backspin_rig();
    hand_edit_backspin(&mut q);
    q.app.fld_step(Fld::Tech(0), 1, 4);
    let edited = q.app.pat.clone();
    q.app.fld_act(Fld::TechRegen);
    assert_eq!(q.app.pat, edited, "the first tap only asks");
    q.app.fld_act(Fld::TechRegen);
    let t = q.app.tech.clone().unwrap();
    assert!(!t.edited && (t.vals[0] - 1.6).abs() < 1e-4);
    assert_eq!(q.app.pat.nodes, library::all()[idx("BACKSPIN-FORWARD")].make(&edited, &t.vals).nodes);
    q.app.undo();
    assert_eq!(q.app.pat, edited);
    // three numbers at a time at most
    let mut w = backspin_rig();
    hand_edit_backspin(&mut w);
    for i in 0..4 {
        w.app.fld_step(Fld::Tech(i * 3 % 7), 1, 1);
    }
    assert!(w.app.pending().is_some_and(|p| p.vals.iter().zip(&w.app.tech.as_ref().unwrap().vals).filter(|(a, b)| a != b).count() <= 3));
}

#[test]
fn saved_patterns_and_technique_lines_from_before_merge_still_load_and_the_text_is_unchanged() {
    // a line as it was saved before MERGE existed: the format is the same, so it reads and writes back as it was
    let old = "BACKSPIN-FORWARD|E|1.40000,1.00000,1.00000,0.25000,1.00000,0.50000,0.70000,0.10000,0.10000,0.03000,0.00000";
    let st = library::state_from_text(old).expect("an old line loads");
    assert!(st.edited);
    assert_eq!(st.vals, library::all()[idx("BACKSPIN-FORWARD")].defaults);
    assert_eq!(library::state_to_text(&st), old, "and is written exactly as before");
    let p = "P|".to_string() + &old.replace("|E|", "|P|").split_off(0);
    assert!(library::state_from_text(&p[2..]).is_some_and(|s| !s.edited));
    // a pattern line from the library reads back to the pattern, and merges (as an edited one) with no edits
    let e = &library::all()[idx("BACKSPIN-FORWARD")];
    let line = e.pattern.to_text();
    let back = Pattern::from_text(&line).expect("an old pattern line loads");
    let base = e.make(&back, &e.defaults);
    assert!(merge::diff(&base, &back).is_empty(), "a saved library pattern has no edits on it");
    let mut r = bare_rig();
    r.app.load_library(idx("BACKSPIN-FORWARD"), false);
    r.app.pat = back;
    r.app.tech = Some(st);
    r.app.gen += 1;
    r.app.fld_step(Fld::Tech(0), 1, 4);
    r.app.fld_act(Fld::TechMerge);
    assert!(!r.app.tech.as_ref().unwrap().edited, "nothing was edited: the merge is the new curve, and it is PARAMETRIC again");
    assert_eq!(r.app.pat.nodes, e.make(&r.app.pat, &r.app.tech.as_ref().unwrap().vals).nodes);
}

// ============================================================================================== the screen's small things

#[test]
fn the_library_numbers_follow_the_technique_numbers_live() {
    let mut r = bare_rig();
    r.app.load_library(idx("BACKSPIN-FORWARD"), false);
    let live = r.app.live_numbers().expect("the chosen technique is the one on the graph");
    assert_eq!(live.len(), 3);
    assert_eq!(live[0], ("SPIN BACK".to_string(), "1.40 T".to_string()));
    assert_eq!(live[1], ("SPIN TIME".to_string(), "1.00 B".to_string()));
    r.app.fld_step(Fld::Tech(0), 1, 30);
    assert_eq!(r.app.live_numbers().unwrap()[0].1, "2.90 T", "the number on the screen moved with the numbers");
    r.app.lib_sel = Some(idx("BABY"));
    assert!(r.app.live_numbers().is_none(), "another technique chosen: its words");
    assert_eq!(ui::plain(1.4), "1.4");
    assert_eq!(ui::plain(0.25), "0.25");
    assert_eq!(ui::plain(3.0), "3");
    assert_eq!(ui::plain(-1.0), "-1");
    assert_eq!(ui::plain(-0.001), "0");
}

#[test]
fn the_parametric_tag_is_in_the_header_and_never_over_the_graph() {
    // the header's tag rectangle (x from MENU_X - 8 - 112, y 12 to 36) is above the graph (from y 104) at every geometry
    for geo in [GEO_PLAY, GEO_ADJUST] {
        assert!(12 + 24 <= geo.gy, "the tag ends above the graph");
    }
    // and the plot leaves a gutter for the turn numbers: the first node's circle (7 px) and the number do not meet
    assert!(PLOT_L >= 26.0);
    let p = entry("BACKSPIN-FORWARD").pattern.clone();
    let f = Frame::of(&p);
    assert!(f.x(0.0) - 7.0 >= GX as f32 + 20.0 && f.x(f.len) + 7.0 <= (GX + GW) as f32);
    assert!((f.t(f.x(2.5)) - 2.5).abs() < 1e-4, "x and t are each other's inverse");
}

#[test]
#[ignore = "prints numbers for the docs"]
fn print_the_torque_each_library_pattern_would_ask_at_92_bpm() {
    // the most torque the curve asks of the platter (inertia x the curve's peak acceleration), for the real disc and
    // for the heavy virtual SL-1200 platter, against the BO2008's 5.2 mN m
    let spb = 60.0 / 92.0f64;
    let h = 0.005 / spb;
    let (j_real, j_virt) = (4.2e-7f64, 0.0295f64);
    println!("| Pattern | Peak accel (rad/s2) | Real disc 4.2 g cm2 (mN m) | Heavy virtual platter (mN m) |\n|---|---|---|---|");
    for e in library::all() {
        let p = long(&e.pattern, 2);
        let r = Rig::playing(p, 92, 100);
        let len = r.app.pat.len() as f64;
        let mut peak = 0.0f64;
        let mut b = h;
        while b < len - h {
            let a = (r.app.pos_abs(b + h) as f64 - 2.0 * r.app.pos_abs(b) as f64 + r.app.pos_abs(b - h) as f64) / (h * h * spb * spb) * TAU;
            peak = peak.max(a.abs());
            b += h;
        }
        println!("| {} | {:.0} | {:.2} | {:.0} |", e.name, peak, j_real * peak * 1e3, j_virt * peak * 1e3);
    }
}

/// The shell sends Down as +1 and Up as -1 (see `dpad_audit`): Down moves the sheet down and steps to the next mode.
#[test]
fn down_moves_the_sheet_and_the_mode_down_and_up_moves_them_up() {
    let mut r = Rig::new();
    r.app.menu = true;
    r.app.focus = 0;
    let mut down = Input::default();
    down.navigation_steps = 1;
    r.app.tick(&down);
    assert_eq!(r.app.focus, 1, "Down is the next row of the sheet");
    let mut up = Input::default();
    up.navigation_steps = -1;
    r.app.tick(&up);
    assert_eq!(r.app.focus, 0, "Up is the row before");
    r.app.menu = false;
    r.app.set_mode(0);
    r.app.tick(&down);
    assert_eq!(r.app.mode(), 1, "Down is the next mode on the rail");
    r.app.tick(&up);
    assert_eq!(r.app.mode(), 0, "Up is the one before");
}

#[test]
fn scratch_length_plays_each_beat_shorter_and_lands_where_it_did() {
    // the warp: identity at 100%, each beat's content in the first third at 33%, held to the beat's end
    assert_eq!(length_warp(2.5, 1.0), 2.5);
    assert!((length_warp(1.165, 0.33) - 1.5).abs() < 1e-4);
    assert_eq!(length_warp(1.5, 0.33), 2.0);
    assert_eq!(DEFS[P_LENGTH].default, 33);
    let p = library::all()[0].pattern.clone();
    let full = Seq::build_scaled(std::slice::from_ref(&p), &Humanise::OFF, 0, 1.0);
    let short = Seq::build_scaled(std::slice::from_ref(&p), &Humanise::OFF, 0, 0.33);
    assert_eq!(full.shift, short.shift, "a loop ends where it did");
    assert_eq!(full.cells(), short.cells(), "the fader table is the loop's length");
    let beats = p.len() as i32;
    for k in 0..beats {
        let k = k as f32;
        // every beat starts where it did, its content is done a third of the way in, and it holds until the next
        assert!((short.pos(k) - full.pos(k)).abs() < 1e-4);
        assert!((short.pos(k + 0.33) - full.pos(k + 1.0)).abs() < 1e-3);
        assert!((short.pos(k + 0.8) - full.pos(k + 1.0)).abs() < 1e-3);
        assert!((short.fader(k + 0.165) - full.fader(k + 0.5)).abs() < 1e-3);
    }
}
