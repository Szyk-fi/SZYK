//! The app around the rings: rows, gestures, presets (distinct, loudness-matched, no click on a switch), saved state,
//! silence at open, the picture and the wiring.

use super::*;
use crate::app::{App, Input};

pub(crate) const SR: f32 = 48_000.0;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("orrery-test-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// An app and an engine on the same link and the same transport, the way the audio thread and the screen thread meet.
pub(crate) struct Rig {
    pub app: OrreryApp,
    pub eng: Box<Engine>,
    l: Vec<f32>,
    r: Vec<f32>,
    pub peak: f32,
    pub presses: u32,
    pub out: Vec<f32>,
    pub keep: bool,
}

impl Rig {
    pub(crate) fn new(name: &str) -> Rig {
        Rig::at(tmp(name))
    }
    pub(crate) fn at(dir: PathBuf) -> Rig {
        Rig { app: OrreryApp::bare(dir), eng: Engine::new(SR), l: vec![0.0; 128], r: vec![0.0; 128], peak: 0.0, presses: 0, out: Vec::new(), keep: false }
    }
    pub(crate) fn block(&mut self) {
        let snap = self.app.transport.snap();
        self.eng.render(&self.app.sh, &snap, SR, &mut self.l, &mut self.r);
        self.app.transport.end_block(128, SR);
        for i in 0..128 {
            self.peak = self.peak.max(self.l[i].abs()).max(self.r[i].abs());
            if self.keep {
                self.out.push(self.l[i]);
                self.out.push(self.r[i]);
            }
        }
    }
    /// One screen frame (60 a second) and the audio that goes with it (800 samples).
    pub(crate) fn frame(&mut self, input: &Input) {
        self.app.tick(input);
        for _ in 0..6 {
            self.block();
        }
    }
    pub(crate) fn idle(&mut self, frames: usize) {
        let i = Input::default();
        for _ in 0..frames {
            self.frame(&i);
        }
    }
    pub(crate) fn secs(&mut self, s: f32) {
        self.idle((s * 60.0) as usize);
    }
    pub(crate) fn pad(&mut self, p: usize) {
        let mut i = Input::default();
        i.grid[p] = true;
        self.frame(&i);
        self.frame(&Input::default());
    }
    pub(crate) fn input(&mut self, f: impl Fn(&mut Input)) {
        let mut i = Input::default();
        f(&mut i);
        self.frame(&i);
        self.frame(&Input::default());
    }
}

#[test]
fn silent_at_open_and_a_pad_press_starts_a_kick() {
    let mut r = Rig::new("open");
    r.idle(180);
    assert_eq!(r.peak, 0.0, "silent until the first natural action");
    assert!(!r.app.transport.running());
    assert_eq!(r.app.running(), Some(false));
    assert!(r.app.is_empty());
    assert!(!r.app.needs_background_audio());
    r.pad(5);
    r.idle(120);
    assert!(r.app.transport.running(), "a pad press starts the orrery");
    assert_eq!(r.app.active(), 1);
    assert_eq!(r.app.sh.ring(0), kick_start(5), "ring 1 is a kick on that pad's groove");
    assert!(r.peak > 0.02 && r.peak <= 1.0, "{}", r.peak);
}

#[test]
fn play_on_an_empty_orrery_starts_a_kick_and_stop_stops() {
    let mut r = Rig::new("play");
    assert_eq!(r.app.transport_action(), Some("PLAY"));
    r.app.toggle_running();
    r.idle(120);
    assert_eq!(r.app.sh.ring(0), starter_ring(0));
    assert!(r.peak > 0.02);
    assert_eq!(r.app.transport_action(), Some("STOP"));
    r.app.toggle_running();
    r.idle(240);
    assert_eq!(r.app.running(), Some(false));
}

#[test]
fn it_keeps_playing_when_left_and_silence_ends_it() {
    let mut r = Rig::new("stop");
    r.pad(2);
    r.app.add_ring();
    r.idle(120);
    assert!(r.app.needs_background_audio());
    assert!(r.app.self_running());
    r.app.on_exit();
    r.peak = 0.0;
    r.idle(240);
    assert!(r.peak > 0.005, "it keeps playing after the app is left");
    assert!(r.app.needs_background_audio());
    r.app.silence();
    r.idle(90);
    r.peak = 0.0;
    r.idle(120);
    assert_eq!(r.peak, 0.0, "silence() ends it");
    assert!(!r.app.needs_background_audio());
}

#[test]
fn the_rows_are_paged_eight_at_most_a_page_and_every_zone_is_48_px() {
    let a = OrreryApp::bare(tmp("rows12"));
    assert_eq!(ROWS.len(), PAGE_START[PAGES]);
    for p in 0..PAGES {
        let n = PAGE_START[p + 1] - PAGE_START[p];
        assert!(n <= 8 && n <= 12, "page {p} has {n} rows");
        assert_eq!(ROWS[PAGE_START[p + 1] - 1], Row::Page, "every page ends with PAGE");
    }
    // each page, seen from its first row
    let mut seen = 0;
    let mut a = a;
    for p in 0..PAGES {
        a.focus = PAGE_START[p];
        assert_eq!(page_of(a.focus), p);
        let rows = a.slint_rows();
        assert_eq!(rows.len(), PAGE_START[p + 1] - PAGE_START[p]);
        assert_eq!(a.slint_row_shapes().len(), rows.len());
        assert_eq!(a.slint_selected(), 0);
        for (l, v, _) in &rows {
            assert!(!l.to_lowercase().contains("knob"));
            assert!(!v.is_empty());
        }
        seen += rows.len();
    }
    assert_eq!(seen, ROWS.len());
    a.focus = PAGE_START[3];
    let t = a.slint_rows().iter().find(|(l, _, _)| l == TRANSPORT_LABEL).map(|x| x.1.clone());
    assert_eq!(t.as_deref(), Some("Own"));
    assert_eq!(VISIBLE, 8);
    assert!(ROW_H >= 48, "touch rows are at least 48 px");
    assert!(CELL_W >= 48 && CELL_H >= 48, "step cells are at least 48 px");
    assert!(ROWS.len() <= 40);
    // every touch zone is at least 48 px each way: the rows, the cells, the strip buttons
    assert_eq!(hit((GRID_X + CELL_W * 8 - 1) as f32, (GRID_Y + CELL_H * 2 - 1) as f32, 8), Some(HitId::Step(15)));
    assert_eq!(hit((GRID_X + CELL_W - 1) as f32, (GRID_Y + 1) as f32, 8), Some(HitId::Step(0)));
    assert_eq!(hit((GRID_X + CELL_W) as f32, (GRID_Y + 1) as f32, 8), Some(HitId::Step(1)));
    assert_eq!(hit((GRID_X + 1) as f32, (GRID_Y + CELL_H) as f32, 8), Some(HitId::Step(8)));
    assert_eq!(hit((STRIP_X + 1) as f32, (STRIP_Y + 47) as f32, 8), Some(HitId::Hold));
    assert_eq!(hit((STRIP_X + 69) as f32, (STRIP_Y + 1) as f32, 8), Some(HitId::Hold));
    assert_eq!(hit((STRIP_X + 74) as f32, (STRIP_Y + 1) as f32, 8), Some(HitId::Undo));
    assert_eq!(hit((STRIP_X + 143) as f32, (STRIP_Y + 47) as f32, 8), Some(HitId::Undo));
    for k in 0..SCENES {
        assert_eq!(hit((STRIP_X + 150 + 68 * k as i32) as f32, (STRIP_Y + 24) as f32, 8), Some(HitId::Scene(k)));
        assert_eq!(hit((STRIP_X + 150 + 68 * k as i32 + 63) as f32, (STRIP_Y + 47) as f32, 8), Some(HitId::Scene(k)));
    }
    assert!(STRIP_Y + 48 <= H && GRID_Y + CELL_H * 2 < STRIP_Y);
}

#[test]
fn rows_change_reset_and_stay_in_range() {
    let mut a = OrreryApp::bare(tmp("rows"));
    a.add_ring();
    for &row in ROWS.iter().filter(|r| !matches!(r, Row::Preset | Row::Sync | Row::Page | Row::Undo | Row::Rotate | Row::ClearRing | Row::Mix | Row::Scene)) {
        let before = a.value(row);
        for _ in 0..40 {
            a.adjust(row, 1, false);
            a.adjust(row, 1, true);
        }
        for _ in 0..3 {
            a.adjust(row, -1, true);
        }
        assert!(a.frac(row) >= 0.0 && a.frac(row) <= 1.0, "{}", a.label(row));
        assert!(!a.value(row).is_empty());
        if row == Row::Hits || row == Row::Ring {
            continue;
        }
        a.reset(row);
        if row != Row::Sound && row != Row::Ratio {
            assert_eq!(a.value(row), before, "{} resets to its default", a.label(row));
        }
    }
    // every row, however it is stepped, leaves a value and a fraction in range
    for &row in ROWS.iter() {
        for d in [-8, -2, -1, 1, 2, 8] {
            a.adjust(row, d, d.abs() > 1);
            assert!(a.frac(row).is_finite() && (0.0..=1.0).contains(&a.frac(row)), "{}", a.label(row));
            assert!(!a.value(row).is_empty());
        }
    }
    for _ in 0..300 {
        a.adjust(Row::Tempo, 1, true);
    }
    assert_eq!(a.bpm, MAX_BPM);
    for _ in 0..300 {
        a.adjust(Row::Tempo, -1, true);
    }
    assert_eq!(a.bpm, MIN_BPM);
    for _ in 0..40 {
        a.adjust(Row::Evolve, 1, false);
    }
    assert_eq!(a.sh.evolve_pct(), 100);
    // the sync row flips Own and Follow and comes back
    let mut b = OrreryApp::bare(tmp("rows-sync"));
    assert_eq!(b.value(Row::Sync), "Own");
    b.adjust(Row::Sync, 1, false);
    assert_eq!(b.value(Row::Sync), "Follow");
    b.reset(Row::Sync);
    assert_eq!(b.value(Row::Sync), "Own");
}

#[test]
fn select_resets_and_a_double_select_resets_the_rest() {
    let mut r = Rig::new("sel");
    r.app.adjust(Row::Key, 3, false);
    r.app.adjust(Row::Tempo, 5, true);
    r.app.focus = ROWS.iter().position(|x| *x == Row::Key).unwrap();
    let mut i = Input::default();
    i.nav_select = true;
    r.frame(&i);
    assert_eq!(r.app.value(Row::Key), key_name(1), "SELECT resets the focused row");
    assert_ne!(r.app.bpm, DEFAULT_BPM);
    r.frame(&i);
    assert_eq!(r.app.bpm, DEFAULT_BPM, "a second SELECT puts every row back");
}

#[test]
fn up_down_pick_a_row_and_the_dials_change_it() {
    let mut r = Rig::new("nav");
    r.app.add_ring();
    let mut i = Input::default();
    i.navigation_steps = 1;
    r.frame(&i);
    assert_eq!(r.app.focus, 1);
    let mut i = Input::default();
    i.knob2 = 1;
    r.frame(&i);
    assert_eq!(r.app.bpm, DEFAULT_BPM + 1, "left / right change the row");
    // L1 + left / right is the second dial: on EVOLVE it is drift
    r.app.focus = ROWS.iter().position(|x| *x == Row::Evolve).unwrap();
    let mut i = Input::default();
    i.shoulders[0] = true;
    i.knob2 = 1;
    r.frame(&i);
    assert_eq!(r.app.sh.drift(), 10);
    let mut i = Input::default();
    i.knob2 = 2;
    r.frame(&i);
    assert_eq!(r.app.sh.evolve_pct(), 10);
    // on HITS the dial sets the Euclidean count, L1 + dial spins
    r.app.focus = ROWS.iter().position(|x| *x == Row::Hits).unwrap();
    let h0 = r.app.sh.ring(0).hits();
    let mut i = Input::default();
    i.knob2 = 1;
    r.frame(&i);
    assert_eq!(r.app.sh.ring(0).mask, euclid(h0 + 1));
    let m = r.app.sh.ring(0).mask;
    let mut i = Input::default();
    i.shoulders[0] = true;
    i.knob2 = 1;
    r.frame(&i);
    assert_eq!(r.app.sh.ring(0).mask, rotl(m, 1));
}

#[test]
fn pads_toggle_steps_and_l1_pads_toggle_accents() {
    let mut r = Rig::new("pads");
    r.pad(0); // starts the kick
    let before = r.app.sh.ring(0);
    r.pad(3);
    assert_ne!(r.app.sh.ring(0).mask & 8, before.mask & 8, "pad 3 toggled step 3");
    r.pad(3);
    assert_eq!(r.app.sh.ring(0).mask, before.mask, "and back");
    // pad index = step: pad 4 is step 4
    let had = r.app.sh.ring(0).mask >> 4 & 1;
    r.pad(4);
    assert_ne!(r.app.sh.ring(0).mask >> 4 & 1, had);
    r.pad(4);
    // L1 + pad: accent
    let a0 = r.app.sh.ring(0).accent >> 8 & 1;
    r.input(|i| {
        i.shoulders[0] = true;
        i.grid[8] = true;
    });
    let ring = r.app.sh.ring(0);
    assert_eq!(ring.mask >> 8 & 1, 1, "an accent is on a hit");
    assert_ne!(ring.accent >> 8 & 1, a0);
    // a pad on an empty ring creates that ring from the plan without toggling anything
    r.app.select_ring(3);
    r.pad(7);
    assert_eq!(r.app.sh.ring(3), starter_ring(3));
}

#[test]
fn the_stick_picks_ring_and_sound_and_the_shoulders_add_and_drop() {
    let mut r = Rig::new("stick");
    r.pad(0);
    r.input(|i| i.shoulder_press[1] = true);
    assert_eq!(r.app.active(), 2);
    assert_eq!(r.app.ring, 1, "R1 adds the next ring of the plan and selects it");
    assert_eq!(r.app.sh.ring(1), starter_ring(1));
    for _ in 0..8 {
        r.input(|i| i.shoulder_press[1] = true);
    }
    assert_eq!(r.app.active(), 6, "six is the most");
    r.input(|i| i.stick[0] = -1.0);
    assert_eq!(r.app.ring, 4, "stick left selects the previous ring");
    r.input(|i| i.stick[0] = 1.0);
    assert_eq!(r.app.ring, 5);
    let s0 = sound_pos(r.app.sh.ring(5).fam, r.app.sh.ring(5).sound);
    r.input(|i| i.stick[1] = 1.0);
    assert_ne!(sound_pos(r.app.sh.ring(5).fam, r.app.sh.ring(5).sound), s0, "stick up changes the sound");
    // one press of the stick holds everything; with L1 it locks the ring
    assert!(!r.app.sh.hold.load(Relaxed));
    r.input(|i| i.stick_click = true);
    assert!(r.app.sh.hold.load(Relaxed), "stick click holds");
    r.input(|i| i.stick_click = true);
    assert!(!r.app.sh.hold.load(Relaxed));
    r.input(|i| {
        i.shoulders[0] = true;
        i.stick_click = true;
    });
    assert!(r.app.sh.ring(5).lock, "L1 + stick click locks the ring");
    r.input(|i| {
        i.shoulders[0] = true;
        i.stick_click = true;
    });
    assert!(!r.app.sh.ring(5).lock);
    r.input(|i| {
        i.shoulders[0] = true;
        i.shoulder_press[1] = true;
    });
    assert_eq!(r.app.active(), 5, "L1 + R1 drops the ring");
}

#[test]
fn scenes_are_kept_and_recalled_on_the_next_bar() {
    let mut r = Rig::new("moments");
    r.pad(0);
    r.app.add_ring();
    r.input(|i| {
        i.shoulders[0] = true;
        i.nav_select = true;
    });
    assert!(r.app.moments[0].is_some(), "L1 + SELECT keeps scene A");
    let kept = r.app.moments[0].unwrap();
    assert!(r.app.sh.has_scene(0));
    r.app.add_ring();
    r.app.add_ring();
    r.app.adjust(Row::Tempo, 5, true);
    assert_eq!(r.app.preset_ids().len(), presets().len(), "scenes are not on the PRESET row");
    // playing: the recall waits for the bar
    r.secs(1.0);
    assert!(r.app.view.running);
    r.app.recall_scene(0);
    assert_eq!(r.app.sh.scene_q.load(Relaxed), 1, "queued");
    assert_eq!(r.app.active(), 4, "nothing changed yet");
    r.secs(4.5);
    assert_eq!(r.app.sh.scene_q.load(Relaxed), 0);
    assert_eq!(r.app.state().rings, kept.rings, "the scene came back on a downbeat");
    assert_eq!(r.app.view.scene_now, 0);
    // stopped: at once
    r.app.toggle_running();
    r.secs(1.0);
    r.app.add_ring();
    r.app.recall_scene(0);
    assert_eq!(r.app.state().rings, kept.rings);
    // four scenes, the SCENE row picks the slot to keep into
    for k in 0..SCENES {
        r.app.scene_pick = k;
        r.app.capture();
    }
    assert!(r.app.moments.iter().all(|m| m.is_some()));
    assert_eq!(r.app.value(Row::Scene).split(' ').next(), Some("D"));
    // an empty scene says so and changes nothing
    let mut e = OrreryApp::bare(tmp("scene-empty"));
    e.add_ring();
    let before = e.state().rings;
    e.recall_scene(2);
    assert_eq!(e.state().rings, before);
    assert!(e.status.contains("EMPTY"));
}

#[test]
fn factory_presets_are_twenty_valid_and_distinct() {
    let ps = presets();
    assert_eq!(ps.len(), 20);
    let mut names = std::collections::HashSet::new();
    let mut kinds = std::collections::HashSet::new();
    for (i, p) in ps.iter().enumerate() {
        assert!(p.name.chars().count() <= 24 && names.insert(p.name.clone()), "{}", p.name);
        assert!(p.purpose.chars().count() >= 12);
        kinds.insert(p.category.clone());
        let o = preset_music(i).unwrap();
        assert!((1..=6).contains(&o.active()), "{}: {} rings", p.name, o.active());
        for r in o.rings.iter().filter(|r| r.on) {
            assert!(r.hits() >= 2 && r.hits() <= r.sound().max_hits() && max_run(r.mask) <= 3, "{}", p.name);
            assert_eq!(r.accent & !r.mask, 0);
        }
        // every preset names every ring, so loading one never leaves another's behind
        assert!(p.values.iter().filter(|(l, _)| l.ends_with(" On")).count() == 6, "{}", p.name);
        // the music survives the params the preset sheet carries
        assert_eq!(Orrery::from_params(&o.params()), o);
    }
    assert!(kinds.len() >= 4);
    // distinct: a different tempo, ring set, ratio set or at least eight steps apart
    for a in 0..ps.len() {
        for b in a + 1..ps.len() {
            let (x, y) = (preset_music(a).unwrap(), preset_music(b).unwrap());
            let ratios = |o: &Orrery| o.rings.iter().filter(|r| r.on).map(|r| (r.fam, r.sound, r.ratio)).collect::<Vec<_>>();
            let far = distance(&x.rings, &y.rings) >= 8 || ratios(&x) != ratios(&y);
            assert!(far, "{} and {} are too alike", ps[a].name, ps[b].name);
            assert!(x.bpm != y.bpm || ratios(&x) != ratios(&y) || x.swing != y.swing || x.evolve != y.evolve, "{} / {}", ps[a].name, ps[b].name);
        }
    }
    // the range from simple to wild: one-two rings with no evolve, and six rings evolving fast
    let simple = (0..20).filter(|i| preset_music(*i).unwrap().active() <= 2 && preset_music(*i).unwrap().evolve == 0).count();
    let wild = (0..20).filter(|i| preset_music(*i).unwrap().active() >= 5 && preset_music(*i).unwrap().evolve >= 30).count();
    assert!(simple >= 2 && wild >= 2, "{simple} simple, {wild} wild");
    // calm: only the evolving presets evolve, and only gently
    for (i, p) in ps.iter().enumerate() {
        let o = preset_music(i).unwrap();
        assert_eq!(o.evolve > 0, p.category == "Evolving", "{}: evolve {} in {}", p.name, o.evolve, p.category);
        assert!(o.evolve <= 40, "{}: evolve {}", p.name, o.evolve);
        assert_eq!(o.humanize, 0, "{} starts exactly on the grid", p.name);
    }
    // the analog drum kits: several presets, and four drum-machine ones in their own category
    let on_kits = (0..20).filter(|i| preset_music(*i).unwrap().rings.iter().any(|r| r.on && is_drums(r.fam))).count();
    assert!(on_kits >= 8, "{on_kits} presets use a drum kit");
    for name in ["House", "Boom Bap", "Electro", "Dub"] {
        assert!(ps.iter().any(|p| p.name == name && p.category == "Drum machine"), "{name}");
    }
    assert!((0..20).any(|i| preset_music(i).unwrap().rings.iter().filter(|r| r.on).map(|r| r.ratio).collect::<std::collections::HashSet<_>>().len() >= 3));
}

fn preset_loudness(i: usize) -> f32 {
    let mut r = Rig::new(&format!("loud{i}"));
    r.keep = true;
    r.app.load_preset(i);
    r.app.sh.volume.store(80, Relaxed);
    r.app.toggle_running();
    r.secs(2.0);
    r.out.clear();
    r.secs(14.0);
    let v = &r.out;
    (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt()
}

#[test]
fn presets_are_loudness_matched_within_a_few_db() {
    let mut rows = Vec::new();
    for i in 0..presets().len() {
        let l = preset_loudness(i);
        rows.push((presets()[i].name.clone(), 20.0 * l.max(1e-9).log10()));
    }
    let mean = rows.iter().map(|x| x.1).sum::<f32>() / rows.len() as f32;
    for (n, d) in &rows {
        println!("PRESET {n:22} {d:6.1} dB  ({:+.1} from the mean)", d - mean);
    }
    let lo = rows.iter().map(|x| x.1).fold(f32::MAX, f32::min);
    let hi = rows.iter().map(|x| x.1).fold(f32::MIN, f32::max);
    println!("PRESET spread {:.1} dB", hi - lo);
    assert!(hi - lo <= 2.0, "spread {:.1} dB", hi - lo);
    assert!(lo > -40.0, "{lo}");
}

#[test]
fn switching_presets_while_playing_makes_no_click() {
    let n = presets().len();
    let steady_of = |i: usize| -> f32 {
        let mut r = Rig::new(&format!("steady{i}"));
        r.keep = true;
        r.app.load_preset(i);
        r.app.toggle_running();
        r.secs(4.0);
        r.out.windows(2).skip(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
    };
    for &(a, b) in &[(0usize, 12usize), (5, 14), (13, 1), (9, 15), (16, 3), (19, 17)] {
        assert!(a < n && b < n);
        let mut r = Rig::new(&format!("sw{a}"));
        r.keep = true;
        r.app.load_preset(a);
        r.app.toggle_running();
        r.secs(4.0);
        let cut = r.out.len();
        r.app.load_preset(b);
        r.secs(3.0);
        let limit = steady_of(a).max(steady_of(b)) * 1.5 + 0.05;
        let after = &r.out[cut - 2..];
        let jump = after.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        let pk = after.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(pk <= 1.0, "{a} -> {b}: peak {pk}");
        assert!(jump <= limit, "{a} -> {b}: sample jump {jump} against {limit}");
        // right at the switch the sound is continuous: no step larger than the music itself makes
        let near = &r.out[cut - 2..cut + 400];
        let j2 = near.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(j2 <= limit, "{a} -> {b}: {j2} at the switch");
    }
}

#[test]
fn the_preset_row_steps_names_it_and_stars_an_edit() {
    let mut a = OrreryApp::bare(tmp("preset"));
    assert_eq!(a.value(Row::Preset), "EMPTY");
    a.adjust(Row::Preset, 1, false);
    assert_eq!(a.preset, Some(0));
    assert_eq!(a.value(Row::Preset), presets()[0].name.to_uppercase().chars().take(18).collect::<String>());
    assert!(!a.edited());
    a.adjust(Row::Swing, 1, false);
    assert!(a.edited() && a.value(Row::Preset).ends_with('*'), "a moved row marks the preset");
    a.adjust(Row::Preset, 1, false);
    assert_eq!(a.preset, Some(1));
    a.adjust(Row::Preset, -1, false);
    assert_eq!(a.preset, Some(0));
    a.adjust(Row::Preset, -1, false);
    assert!(a.is_empty() && a.value(Row::Preset) == "EMPTY", "the row passes through EMPTY");
    a.adjust(Row::Preset, -1, false);
    assert_eq!(a.preset, Some(presets().len() - 1), "and wraps");
    // SELECT on the row goes back to its starting value: the empty orrery
    a.reset(Row::Preset);
    assert!(a.is_empty() && a.value(Row::Preset) == "EMPTY");
    // from a custom orrery the first step goes to the first preset, not to nothing
    a.add_ring();
    assert_eq!(a.value(Row::Preset), "CUSTOM");
    a.adjust(Row::Preset, 1, false);
    assert_eq!(a.preset, Some(0));
    // the volume and the sync choice are the player's, not the preset's
    a.adjust(Row::Volume, -3, false);
    let v = a.sh.volume_pct();
    a.adjust(Row::Preset, 1, false);
    assert_eq!(a.sh.volume_pct(), v);
    a.adjust(Row::Preset, -1, false);
    a.adjust(Row::Preset, -1, false);
    assert_eq!(a.sh.volume_pct(), v, "clearing keeps it too");
}

#[test]
fn it_opens_empty_and_what_was_saved_comes_back_as_scenes_and_last_session() {
    let dir = tmp("save");
    let (want, kept) = {
        let mut r = Rig::at(dir.clone());
        r.pad(9);
        r.app.add_ring();
        r.app.add_ring();
        r.app.adjust(Row::Tempo, 7, true);
        r.app.adjust(Row::Evolve, 4, false);
        r.app.adjust(Row::Key, 5, false);
        r.app.capture();
        r.app.adjust(Row::Swing, 2, false);
        r.app.on_exit();
        (r.app.state(), r.app.moments[0].unwrap())
    };
    let mut r = Rig::at(dir.clone());
    assert!(r.app.is_empty() && !r.app.transport.running(), "it opens empty and silent whatever was saved");
    r.idle(60);
    assert_eq!(r.peak, 0.0);
    assert_eq!(r.app.moments[0], Some(kept), "the kept scene is back");
    assert!(r.app.sh.has_scene(0), "and ready to recall");
    assert_eq!(r.app.last.map(|o| o.rings), Some(want.rings), "and the last music is one step away");
    // step the PRESET row backwards from EMPTY: the last entry is LAST SESSION
    r.app.adjust(Row::Preset, -1, false);
    assert_eq!(r.app.value(Row::Preset), "LAST SESSION");
    assert_eq!(r.app.state().rings, want.rings);
    assert_eq!(r.app.bpm, want.bpm);
    assert_eq!(r.app.active(), 3);
    // a second instance has its own folder
    assert_ne!(files::dir_for(&crate::util::instance::save_key(ID)), files::dir_for("orrery-2"));
}

#[test]
fn a_damaged_or_old_file_opens_an_empty_orrery_without_panic() {
    for (i, text) in ["", "{", "null", "[1,2]", "{\"now\":{\"rings\":[{\"sound\":99}]}}", "{\"version\":7,\"future\":true}", "\u{0}\u{0}"].iter().enumerate() {
        let dir = tmp(&format!("bad{i}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(files::path_in(&dir), text).unwrap();
        let mut r = Rig::at(dir);
        r.idle(30);
        r.pad(1);
        r.secs(1.0);
        assert!(r.peak <= 1.0);
        assert!(r.app.state().bpm >= MIN_BPM);
    }
}

#[test]
fn the_sheet_params_round_trip_and_restore_a_whole_rhythm() {
    let mut a = OrreryApp::bare(tmp("params"));
    a.load_preset(11);
    let want = a.state();
    let params = a.instance_params();
    assert!(params.iter().any(|p| p.label == TRANSPORT_LABEL && p.value == "Own"));
    assert!(params.iter().all(|p| p.norm.is_some_and(|n| (0.0..=1.0).contains(&n))));
    let mut b = OrreryApp::bare(tmp("params2"));
    b.restore_params(&params);
    assert_eq!(b.state().rings, want.rings);
    assert_eq!(b.state().bpm, want.bpm);
    assert_eq!(b.preset, Some(11), "a sheet preset is recognised by its music");
    assert!(!b.edited());
    // a preset's own labels (no Volume, no Transport) leave the player's volume and sync alone
    let mut c = OrreryApp::bare(tmp("params3"));
    c.adjust(Row::Volume, -4, false);
    let v = c.sh.volume_pct();
    let p: Vec<Param> = presets()[3].values.iter().map(|(l, n)| Param { label: l.clone(), value: String::new(), norm: Some(*n) }).collect();
    c.restore_params(&p);
    assert_eq!(c.sh.volume_pct(), v);
    assert_eq!(c.state().rings, preset_music(3).unwrap().rings);
    // junk is ignored
    c.restore_params(&[Param { label: "R1 Sound".into(), value: String::new(), norm: Some(f32::NAN) }, Param { label: "zzz".into(), value: String::new(), norm: Some(0.4) }, Param { label: "R1 Hits".into(), value: String::new(), norm: None }]);
    assert_eq!(c.state().rings, preset_music(3).unwrap().rings);
}

#[test]
fn the_picture_is_the_right_size_and_not_empty_or_hard_edged() {
    let mut r = Rig::new("pic");
    r.pad(3);
    r.app.add_ring();
    r.app.add_ring();
    r.secs(2.0);
    let px = r.app.paint();
    assert_eq!(px.len(), (W * H * 4) as usize);
    let lit = px.chunks(4).filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 120).count();
    assert!(lit > 1500, "{lit} lit pixels");
    let SlintExtra::Screen(s) = r.app.slint_extra() else { panic!("a screen") };
    assert_eq!((s.width, s.height), (W as u32, H as u32));
    r.app.layout = snap::SNAP;
    let SlintExtra::Screen(s) = r.app.slint_extra() else { panic!("a screen") };
    assert_eq!((s.width, s.height), (SNAP_W as u32, SNAP_H as u32));
    assert_eq!(s.frame_rgba.len(), (SNAP_W * SNAP_H * 4) as usize);
    // the touch zones
    assert_eq!(hit(CENTRE.0 + R0 + DR * 2.0, CENTRE.1, 8), Some(HitId::Disc));
    assert_eq!(hit((ROW_X + 10) as f32, (ROW_Y + ROW_H + 5) as f32, 8), Some(HitId::Row(1)));
    assert_eq!(hit((ROW_X + 10) as f32, (ROW_Y + ROW_H * 7 + 5) as f32, 6), None, "no row there on a six-row page");
    assert_eq!(hit(1.0, 1.0, 8), None);
    let mut a = OrreryApp::bare(tmp("ptr"));
    a.add_ring();
    a.add_ring();
    a.pointer((ROW_X + 10) as f32, (ROW_Y + ROW_H * 3 + 5) as f32);
    assert_eq!(a.focus, 3);
    let r0 = a.ring;
    a.pointer(CENTRE.0, CENTRE.1 + R0 + DR);
    assert_ne!(a.ring, r0, "a tap on the disc picks the next ring that is on");
    assert!(a.sh.ring(a.ring).on);
}

#[test]
fn the_pad_lights_follow_the_focused_ring() {
    let mut r = Rig::new("lights");
    assert!(r.app.lights().iter().all(|c| *c == PadColor::Off));
    r.pad(0);
    r.secs(0.5);
    let l = r.app.lights();
    let ring = r.app.sh.ring(0);
    for i in 1..16 {
        if l[i] != PadColor::Green && l[i] != PadColor::Red {
            assert_eq!(l[i] != PadColor::Off, ring.mask >> i & 1 == 1, "pad {i}");
        }
    }
}

#[test]
fn the_wired_app_plays_through_its_processor_and_the_buses() {
    use crate::mixer_bus::MixerBus;
    let modbus = Arc::new(ModBus::new());
    let audio = Arc::new(AudioBus::new());
    let mixer = Arc::new(MixerBus::new());
    let mut app = OrreryApp::new(Clock::shared(), Arc::clone(&modbus), Arc::clone(&audio), Arc::clone(&mixer));
    let mut proc = app.audio_processor().expect("the processor");
    assert!(app.audio_processor().is_none(), "only once");
    let mut buf = vec![0.0f32; 800 * 2];
    for _ in 0..30 {
        proc.process(&mut buf, 2, SR);
    }
    assert!(buf.iter().all(|x| *x == 0.0), "silent at open");
    app.press_pad(0, false);
    let mut pk = 0.0f32;
    for _ in 0..240 {
        buf.iter_mut().for_each(|x| *x = 0.0);
        proc.process(&mut buf, 2, SR);
        assert!(buf.iter().all(|x| x.is_finite()));
        pk = pk.max(buf.iter().fold(0.0, |m, x| m.max(x.abs())));
    }
    assert!(pk > 0.01 && pk <= 2.0, "{pk}");
    let mut mono = vec![0.0f32; 400];
    proc.process(&mut mono, 1, SR);
    assert!(mono.iter().all(|x| x.is_finite()));
}

#[test]
fn a_tap_on_a_step_toggles_it_and_quick_taps_cycle_hit_accent_ghost_off() {
    let mut a = OrreryApp::bare(tmp("tap"));
    a.add_ring();
    a.ring = 0;
    a.sh.set_ring(0, &Ring { on: true, sound: 0, mask: 0, ..Ring::OFF });
    let at = |a: &OrreryApp, s: usize| a.sh.ring(0).step_state(s);
    let (x, y) = ((GRID_X + CELL_W * 2 + 10) as f32, (GRID_Y + 10) as f32);
    a.pointer(x, y);
    assert_eq!(at(&a, 2), 1, "a tap is a hit");
    a.time += 2.0;
    a.pointer(x, y);
    assert_eq!(at(&a, 2), 0, "a slow second tap toggles it off");
    a.time += 2.0;
    a.pointer(x, y);
    a.time += 0.2;
    a.pointer(x, y);
    assert_eq!(at(&a, 2), 2, "a quick second tap makes it an accent");
    a.time += 0.2;
    a.pointer(x, y);
    assert_eq!(at(&a, 2), 3, "and a third a ghost note");
    a.time += 0.2;
    a.pointer(x, y);
    assert_eq!(at(&a, 2), 0, "and a fourth takes it away");
    // the last cell is step 16
    a.time += 2.0;
    a.pointer((GRID_X + CELL_W * 8 - 2) as f32, (GRID_Y + CELL_H * 2 - 2) as f32);
    assert_eq!(at(&a, 15), 1);
}

#[test]
fn l1_and_a_pad_steps_a_step_round_hit_accent_ghost_hit() {
    let mut r = Rig::new("ghost");
    r.pad(0);
    r.app.sh.set_ring(0, &Ring { on: true, sound: 0, mask: 0, ..Ring::OFF });
    let l1pad = |r: &mut Rig| r.input(|i| {
        i.shoulders[0] = true;
        i.grid[6] = true;
    });
    l1pad(&mut r);
    assert_eq!(r.app.sh.ring(0).step_state(6), 2, "off to an accent");
    l1pad(&mut r);
    assert_eq!(r.app.sh.ring(0).step_state(6), 3, "accent to a ghost note");
    l1pad(&mut r);
    assert_eq!(r.app.sh.ring(0).step_state(6), 1, "ghost to a plain hit");
    r.pad(6);
    assert_eq!(r.app.sh.ring(0).step_state(6), 0, "a plain pad press takes it away");
}

#[test]
fn clear_fill_rotate_and_a_step_edit_are_each_one_undo() {
    let mut a = OrreryApp::bare(tmp("undo"));
    a.add_ring();
    let base = a.sh.ring(0);
    a.clear_ring();
    assert_eq!(a.sh.ring(0).mask, 0);
    assert!(a.can_undo());
    a.undo();
    assert_eq!(a.sh.ring(0), base, "CLEAR RING is undone");
    assert!(!a.can_undo());
    a.fill(7);
    assert_eq!(a.sh.ring(0).mask, euclid(7));
    a.undo();
    assert_eq!(a.sh.ring(0), base, "FILL is undone");
    a.spin(3);
    assert_eq!(a.sh.ring(0).mask, rotl(base.mask, 3));
    a.undo();
    assert_eq!(a.sh.ring(0), base, "ROTATE is undone");
    a.set_step(5, 3);
    assert_eq!(a.sh.ring(0).step_state(5), 3);
    a.undo();
    assert_eq!(a.sh.ring(0), base, "a step edit is undone");
    a.undo();
    assert!(a.status.contains("NOTHING"), "one level only");
    // the undo and clear rows do the same
    a.adjust(Row::ClearRing, 1, false);
    assert_eq!(a.sh.ring(0).mask, 0);
    a.adjust(Row::Undo, 1, false);
    assert_eq!(a.sh.ring(0), base);
}

#[test]
fn an_evolve_step_is_undone_from_the_app() {
    let mut r = Rig::new("evo-undo");
    r.app.add_ring();
    r.app.add_ring();
    r.app.adjust(Row::Evolve, 20, false);
    r.app.sh.seed.store(9, Relaxed);
    for _ in 0..4000 {
        r.frame(&Input::default());
        if r.app.undo_evo {
            break;
        }
    }
    assert!(r.app.undo_evo, "an evolve step was noticed");
    let after = r.app.state().rings;
    r.app.undo();
    assert_ne!(r.app.state().rings, after, "undo put the ring back");
}

#[test]
fn hold_is_one_press_and_shows_on_screen() {
    let mut r = Rig::new("hold");
    r.pad(0);
    r.secs(0.5);
    let before = r.app.paint();
    r.input(|i| i.stick_click = true);
    r.secs(0.2);
    assert!(r.app.view.hold && r.app.sh.hold.load(Relaxed));
    let held = r.app.paint();
    assert_ne!(before, held, "the picture changes: a HOLD pill and a lit button");
    assert!(r.app.hint_line().contains("HOLD") || r.app.status.contains("HOLD"));
    assert_eq!(r.app.value(Row::Hold), "HELD");
    // a tap on the strip button too
    r.app.pointer((STRIP_X + 10) as f32, (STRIP_Y + 10) as f32);
    assert!(!r.app.sh.hold.load(Relaxed));
}

#[test]
fn the_sound_row_walks_every_family_and_voice_and_the_ring_label_names_them() {
    let mut a = OrreryApp::bare(tmp("sound"));
    a.add_ring();
    a.kit = 3;
    let mut seen = std::collections::HashSet::new();
    for _ in 0..SOUND_COUNT {
        a.adjust(Row::Sound, 1, false);
        let r = a.sh.ring(0);
        seen.insert((r.fam, r.sound));
        assert_eq!(a.value(Row::Sound), r.name());
        assert!(r.sound < n_voices(r.fam) as u8);
    }
    assert_eq!(seen.len(), SOUND_COUNT, "every one of the {SOUND_COUNT} instruments is reachable");
    assert_eq!(a.sh.ring(0).fam, FAM_ORRERY, "and it comes round");
    // the coarse step jumps a family; drums start on the kit Analog Drums was left on
    a.adjust(Row::Sound, 1, true);
    assert_eq!(a.sh.ring(0).fam, FAM_DRUMS + 3);
    assert_eq!(a.sh.ring(0).sound, 0);
    assert!(a.value(Row::Sound).contains("BD"), "{}", a.value(Row::Sound));
    a.adjust(Row::Sound, 1, true);
    assert_eq!(a.sh.ring(0).fam, FAM_BASS);
    a.adjust(Row::Sound, 1, true);
    assert_eq!(a.sh.ring(0).fam, FAM_MALLET);
    a.adjust(Row::Sound, 1, true);
    assert_eq!(a.sh.ring(0).fam, FAM_CHORD);
    a.adjust(Row::Sound, 1, true);
    assert_eq!(a.sh.ring(0).fam, FAM_MIDI);
    assert_eq!(a.sh.ring(0).midi_ch, 1, "a MIDI OUT ring starts on channel 1");
    a.adjust(Row::Sound, 1, true);
    assert_eq!(a.sh.ring(0).fam, FAM_ORRERY);
    a.adjust(Row::Sound, -1, true);
    assert_eq!(a.sh.ring(0).fam, FAM_MIDI, "and back");
}

#[test]
fn the_out_rows_set_the_midi_channel_and_note_and_they_survive_a_save() {
    let dir = tmp("midi-save");
    let want = {
        let mut r = Rig::at(dir.clone());
        r.app.add_ring();
        r.app.adjust(Row::MidiCh, 3, false);
        r.app.adjust(Row::MidiNote, 60, true);
        assert_eq!(r.app.sh.ring(0).midi_ch, 1);
        r.app.sh.edit_ext(0, |x| {
            x.midi_ch = 5;
            x.midi_note = 38;
            x.micro = 4;
        });
        r.app.sh.ghost[0].store(0, Relaxed);
        r.app.sh.edit_pat3(0, |m, a, _| (m | 2, a, 2));
        r.app.adjust(Row::Humanize, 3, false);
        r.app.on_exit();
        r.app.state()
    };
    let r = Rig::at(dir);
    let last = r.app.last.expect("the last music came back");
    assert_eq!(last.rings[0], want.rings[0]);
    assert_eq!((last.rings[0].midi_ch, last.rings[0].midi_note, last.rings[0].micro), (5, 38, 4));
    assert_eq!(last.rings[0].ghost, 2);
    assert_eq!(last.humanize, want.humanize);
    assert_eq!(a_value_text(&r.app, Row::MidiCh), "-", "and the app itself opens empty");
}

fn a_value_text(a: &OrreryApp, r: Row) -> String {
    a.value(r)
}

#[test]
fn an_old_save_and_an_old_preset_sheet_still_load() {
    // the format before instruments, ghosts and humanize: "Sound" 0 to 11, no "Inst", no "Micro"
    let dir = tmp("old");
    std::fs::create_dir_all(&dir).unwrap();
    let old = r#"{"version":1,"preset":3,"ring":1,"now":{"bpm":100,"evolve":40,"drift":0,"swing":10,"seed":5,"key":3,"volume":70,"follow":false,
        "rings":[{"on":true,"lock":false,"sound":9,"ratio":4,"mask":4369,"accent":1,"chance":100,"mix":80,"degree":2}]},"moments":[null,null,null,null]}"#;
    std::fs::write(files::path_in(&dir), old).unwrap();
    let r = Rig::at(dir);
    if let Some(l) = r.app.last {
        let k = l.rings[0];
        assert!(k.on && k.fam == FAM_ORRERY && k.sound == 9 && k.mask == 4369 && k.micro == 0 && k.midi_ch == 0, "{k:?}");
    }
    let mut a = OrreryApp::bare(tmp("old2"));
    let p: Vec<Param> = [("R1 On", 1.0), ("R1 Sound", 9.0 / 11.0), ("R1 Ratio", 4.0 / 11.0), ("R1 Hits", 4369.0 / 65535.0)]
        .iter()
        .map(|(l, n)| Param { label: l.to_string(), value: String::new(), norm: Some(*n) })
        .collect();
    a.restore_params(&p);
    let k = a.sh.ring(0);
    assert!(k.on && k.fam == FAM_ORRERY && k.sound == 9 && k.mask == 4369, "{k:?}");
    assert_eq!(k.sound().name(), "BASS");
}

#[test]
fn the_picture_labels_the_rings_by_instrument_and_shows_bar_one_and_the_scenes() {
    let mut r = Rig::new("labels");
    r.app.load_preset(16); // House: a kit, chord
    r.app.toggle_running();
    r.secs(1.0);
    let px = r.app.paint();
    assert_eq!(px.len(), (W * H * 4) as usize);
    for k in 0..RINGS {
        let ring = r.app.sh.ring(k);
        if ring.on {
            assert!(ring.name().len() > 2, "{}", ring.name());
        }
    }
    assert!(r.app.sh.ring(0).name().starts_with("BOOM"), "{}", r.app.sh.ring(0).name());
    assert!(r.app.view.bars < 3);
    // no two frames of a running orrery are the same picture (it moves) but the same state paints the same twice
    let a = r.app.paint();
    let b = r.app.paint();
    assert_eq!(a, b);
}

#[test]
fn it_is_deterministic_at_evolve_zero_through_the_whole_app() {
    let run = |name: &str| {
        let mut r = Rig::new(name);
        r.keep = true;
        r.app.load_preset(4);
        r.app.toggle_running();
        r.secs(12.0);
        (r.out.clone(), r.app.state().rings)
    };
    let (a, ra) = run("det1");
    let (b, rb) = run("det2");
    assert_eq!(ra, rb);
    assert_eq!(a.len(), b.len());
    assert!(a == b, "same preset, same audio");
}

#[test]
fn a_hand_built_set_of_rings_sits_within_a_few_db_of_the_presets() {
    let loud = |setup: &dyn Fn(&mut Rig)| -> f32 {
        let mut r = Rig::new("hand");
        r.keep = true;
        setup(&mut r);
        r.app.sh.volume.store(80, Relaxed);
        if !r.app.transport.running() {
            r.app.toggle_running();
        }
        r.secs(2.0);
        r.out.clear();
        r.secs(14.0);
        let v = &r.out;
        20.0 * (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt().max(1e-9).log10()
    };
    let hand = loud(&|r| {
        r.pad(0);
        r.app.add_ring();
        r.app.add_ring();
    });
    let mut ps: Vec<f32> = (0..presets().len()).map(|i| loud(&move |r| {
        r.app.load_preset(i);
    })).collect();
    ps.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let med = ps[ps.len() / 2];
    println!("HANDBUILT {hand:.1} dB  presets median {med:.1} dB  ({:+.1})", hand - med);
    assert!((hand - med).abs() <= 2.5, "hand-built {hand:.1} dB vs presets {med:.1} dB");
}

/// RMS in dB of a preset's music (every ring mix scaled by `s`), after a warm-up, at volume 80.
fn loudness_at(i: usize, s: f32) -> f32 {
    let mut r = Rig::new(&format!("scale{i}"));
    r.keep = true;
    let mut o = preset_music(i).unwrap();
    for k in 0..RINGS {
        o.rings[k].mix = (o.rings[k].mix as f32 * s).round().clamp(0.0, 100.0) as u8;
    }
    r.app.load_state(&o, true, true);
    r.app.sh.volume.store(80, Relaxed);
    r.app.toggle_running();
    r.secs(2.0);
    r.out.clear();
    r.secs(14.0);
    let v = &r.out;
    20.0 * (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt().max(1e-9).log10()
}

/// `ORRERY_WRITE_MIXSCALE=<target dB>` prints the factor each preset's ring mixes need to sit at that level (or at the
/// most the mixes allow). Without it, this only prints the ceiling: the level of each preset with its loudest ring at 100.
#[test]
#[ignore = "a tool: ORRERY_WRITE_MIXSCALE=<dB> cargo test mix_scale_tool -- --ignored --nocapture"]
fn mix_scale_tool() {
    println!("GAINTABLE\n{}", super::beat_tests::derive_gains());
    let n = presets().len();
    let target: Option<f32> = std::env::var("ORRERY_WRITE_MIXSCALE").ok().and_then(|v| v.parse().ok());
    let mut out = Vec::new();
    for i in 0..n {
        let o = preset_music(i).unwrap();
        let top = o.rings.iter().filter(|r| r.on).map(|r| r.mix).max().unwrap_or(100) as f32;
        let cap = 100.0 / top;
        let at_cap = loudness_at(i, cap);
        println!("CEILING {:22} cap x{cap:.2} -> {at_cap:6.1} dB  (as authored {:6.1} dB)", presets()[i].name, loudness_at(i, 1.0));
        if let Some(t) = target {
            let (mut lo, mut hi) = (0.05f32, cap);
            if at_cap <= t {
                out.push((presets()[i].name.clone(), cap));
                continue;
            }
            for _ in 0..14 {
                let mid = (lo * hi).sqrt();
                if loudness_at(i, mid) > t { hi = mid } else { lo = mid }
            }
            out.push((presets()[i].name.clone(), (lo * hi).sqrt()));
        }
    }
    if target.is_some() {
        let body: Vec<String> = out.iter().map(|(n, s)| format!(" \"{}\": {:.3}", n, s)).collect();
        println!("MIXSCALE {{\n{}\n}}", body.join(",\n"));
    }
}
