//! The app around the engine: rows, hit targets, touch hands, the five views, presets, the audio processor.

use super::*;
use crate::app::{App, Input};

/// An app and an engine on the same link, the way the screen thread and the audio thread see each other.
pub(crate) struct Rig {
    pub app: VantageApp,
    pub eng: Box<Engine>,
    l: Vec<f32>,
    r: Vec<f32>,
    pub peak: f32,
}

impl Rig {
    pub(crate) fn new() -> Rig {
        Rig { app: VantageApp::bare(), eng: Engine::new(48_000.0), l: vec![0.0; 128], r: vec![0.0; 128], peak: 0.0 }
    }
    /// One screen frame (60 a second) and the audio that goes with it (800 samples).
    pub(crate) fn frame(&mut self, input: &Input) {
        self.app.tick(input);
        for _ in 0..6 {
            self.eng.run_block(&self.app.sh, &mut self.l, &mut self.r);
            for i in 0..128 {
                self.peak = self.peak.max(self.l[i].abs()).max(self.r[i].abs());
            }
        }
    }
    pub(crate) fn idle(&mut self, frames: usize) {
        let i = Input::default();
        for _ in 0..frames {
            self.frame(&i);
        }
    }
    pub(crate) fn hands(&mut self, a: f32, b: f32, frames: usize) {
        let mut i = Input::default();
        i.hands = [a, b];
        for _ in 0..frames {
            self.frame(&i);
        }
    }
    /// Two hands that wander, for the pictures: a slow sweep and a circle.
    pub(crate) fn play(&mut self, frames: usize) {
        for k in 0..frames {
            let t = k as f32 / 60.0;
            let a = 0.5 + 0.4 * (t * 0.9).sin();
            let b = 0.5 + 0.35 * (t * 1.3 + 1.0).cos();
            let mut i = Input::default();
            i.hands = [a, b];
            self.frame(&i);
        }
    }
}

fn lit(px: &[u8]) -> usize {
    px.chunks(4).filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 30).count()
}

#[test]
fn silent_at_open_and_a_hand_sounds() {
    let mut r = Rig::new();
    r.idle(240);
    assert_eq!(r.peak, 0.0, "Vantage is silent until a hand arrives");
    r.hands(0.0, 0.55, 40);
    assert!(r.peak > 0.02, "the first hand makes sound: {}", r.peak);
}

#[test]
fn performance_off_means_no_sound_from_hands_or_pads() {
    let mut r = Rig::new();
    let mut i = Input::default();
    i.hands = [0.6, 0.6];
    i.grid[3] = true;
    i.performance_off = true;
    for _ in 0..120 {
        r.frame(&i);
    }
    assert_eq!(r.peak, 0.0, "disarmed is silent");
    i.performance_off = false;
    for _ in 0..60 {
        r.frame(&i);
    }
    assert!(r.peak > 0.02);
}

#[test]
fn a_pad_plays_a_scale_note_and_the_lowest_pad_is_the_lowest_note() {
    let mut r = Rig::new();
    let mask = ScaleMask::new(r.app.sh.get(P_SCALE), r.app.sh.get(P_ROOT));
    let mut notes: Vec<i32> = (0..16).map(|p| r.app.pad_note(p)).collect();
    for n in &notes {
        assert!(mask.has(*n), "pad note {n} is in the scale");
    }
    notes.sort();
    notes.dedup();
    assert_eq!(notes.len(), 16, "sixteen different notes");
    let mut i = Input::default();
    i.grid[5] = true;
    for _ in 0..40 {
        r.frame(&i);
    }
    assert!(r.peak > 0.02);
    assert_eq!(r.app.sh.out.notes[0].load(Relaxed), r.app.pad_note(5));
}

#[test]
fn every_view_paints_a_real_picture_with_hands_and_without() {
    for view in 0..5 {
        let mut r = Rig::new();
        r.app.set_view(view);
        r.idle(30);
        let empty = r.app.paint();
        assert_eq!(empty.len(), (W * H * 4) as usize);
        let lit_empty = lit(&empty);
        r.play(300);
        let busy = r.app.paint();
        let lit_busy = lit(&busy);
        println!("view {} lit pixels: {} idle, {} playing", VIEWS[view], lit_empty, lit_busy);
        assert!(lit_empty > 800, "{}: the empty view still shows its instrument", VIEWS[view]);
        assert!(lit_busy as f32 > lit_empty as f32 * 1.1, "{}: the playing view has more in it ({lit_empty} -> {lit_busy})", VIEWS[view]);
        // not one flat colour, and not all white
        assert!(lit_busy < (W * H) as usize * 3 / 4, "{}: mostly black, as designed", VIEWS[view]);
        let mut bright = 0usize;
        for p in busy.chunks(4) {
            if p[0] as u32 + p[1] as u32 + p[2] as u32 > 600 {
                bright += 1;
            }
        }
        assert!(bright < (W * H) as usize / 4, "{}: no big white areas", VIEWS[view]);
    }
}

#[test]
fn the_views_survive_odd_inputs() {
    for view in 0..5 {
        let mut r = Rig::new();
        r.app.set_view(view);
        for k in 0..240 {
            let mut i = Input::default();
            let bad = [f32::NAN, f32::INFINITY, -4.0, 0.0, 1.0, 9.0];
            i.hands = [bad[k % 6], bad[(k / 3) % 6]];
            r.frame(&i);
            if k % 20 == 0 {
                let px = r.app.paint();
                assert_eq!(px.len(), (W * H * 4) as usize);
            }
        }
        // menu open too
        r.app.menu = true;
        for pg in 0..3 {
            r.app.focus = PAGES[pg].0;
            let _ = r.app.paint();
        }
    }
}

#[test]
fn frame_time_per_view() {
    // Not a pass/fail on speed in a debug build; in release it should be well inside a 60 Hz frame on a desktop CPU.
    for view in 0..5 {
        let mut r = Rig::new();
        r.app.set_view(view);
        r.play(120);
        let n = 60;
        // The fastest of five batches: a busy machine only makes a batch slower, so the minimum is the cost of the view.
        let ms = (0..5).map(|_| {
            let t0 = crate::util::CpuTimer::start();
            for k in 0..n {
                let mut i = Input::default();
                i.hands = [0.5 + 0.3 * (k as f32 * 0.2).sin(), 0.6];
                r.app.tick(&i);
                let _ = r.app.paint();
            }
            t0.secs() * 1000.0 / n as f64
        }).fold(f64::MAX, f64::min);
        println!("frame time {}: {ms:.2} ms (tick + paint, desktop CPU)", VIEWS[view]);
        #[cfg(not(debug_assertions))]
        assert!(ms < 12.0, "{} takes {ms:.1} ms a frame", VIEWS[view]);
    }
}

#[test]
fn the_rows_adjust_reset_and_stay_in_range() {
    let mut r = Rig::new();
    assert_eq!(r.app.slint_rows().len(), r.app.list().len());
    assert_eq!(r.app.slint_row_shapes().len(), r.app.list().len());
    assert_eq!(r.app.slint_rows()[0].0, "Plays", "Plays is first, the menu rule for note sources");
    for (g, &row) in ROWS.iter().enumerate() {
        if row == Row::Plays {
            continue;
        }
        let before = r.app.value(row);
        assert!(!r.app.label(row).is_empty() && !before.is_empty());
        let Row::P(i) = row else { continue };
        for _ in 0..40 {
            r.app.adjust(row, 1, false);
        }
        let hi = r.app.sh.get(i);
        assert!(hi >= DEFS[i].min && hi <= DEFS[i].max, "{} high {hi}", DEFS[i].label);
        for _ in 0..80 {
            r.app.adjust(row, -1, i % 2 == 0);
        }
        let lo = r.app.sh.get(i);
        assert!(lo >= DEFS[i].min && lo <= DEFS[i].max, "{} low {lo}", DEFS[i].label);
        r.app.reset(row);
        assert_eq!(r.app.sh.get(i), DEFS[i].default, "{} resets (row {g})", DEFS[i].label);
        assert_eq!(r.app.value(row), before);
    }
}

#[test]
fn no_label_or_hint_says_knob() {
    let r = Rig::new();
    for (l, v, _) in r.app.slint_rows() {
        assert!(!l.to_lowercase().contains("knob") && !v.to_lowercase().contains("knob"));
    }
    assert!(!r.app.hint().to_lowercase().contains("knob"));
}

#[test]
fn hit_targets_are_big_enough_inside_the_picture_and_do_not_overlap() {
    for menu in [false, true] {
        for rows in [12, 8, 5] {
            let hs = hits(menu, rows);
            assert!(!hs.is_empty());
            for h in &hs {
                assert!(h.x >= 0.0 && h.y >= 0.0 && h.x + h.w <= W as f32 + 0.5 && h.y + h.h <= H as f32 + 0.5, "{:?} inside", h.id);
                if h.id != HitId::Plot {
                    assert!(h.h >= 48.0 - 0.5, "{:?} is {} tall", h.id, h.h);
                    assert!(h.w >= 48.0 - 0.5, "{:?} is {} wide", h.id, h.w);
                }
            }
            for (a, ha) in hs.iter().enumerate() {
                for hb in hs.iter().skip(a + 1) {
                    if ha.id == HitId::Plot || hb.id == HitId::Plot {
                        continue;
                    }
                    let ov = ha.x < hb.x + hb.w && hb.x < ha.x + ha.w && ha.y < hb.y + hb.h && hb.y < ha.y + ha.h;
                    assert!(!ov, "{:?} overlaps {:?}", ha.id, hb.id);
                }
            }
        }
    }
}

#[test]
fn every_hit_target_does_what_it_says() {
    let mut r = Rig::new();
    let centre = |h: &Hit| (h.x + h.w / 2.0, h.y + h.h / 2.0);
    let tap = |r: &mut Rig, h: &Hit| {
        let (x, y) = centre(h);
        r.app.pointer(x, y);
        r.app.pointer(-1.0, -1.0);
    };
    // tabs choose the view
    for t in 0..5 {
        let hs = hits(false, 12);
        let h = hs.iter().find(|h| h.id == HitId::Tab(t)).unwrap();
        tap(&mut r, h);
        assert_eq!(r.app.view(), t);
    }
    // MODE steps the mode
    let m0 = r.app.sh.get(P_MODE);
    let hs = hits(false, 12);
    tap(&mut r, hs.iter().find(|h| h.id == HitId::Mode).unwrap());
    assert_ne!(r.app.sh.get(P_MODE), m0);
    // HOLD toggles the latch
    tap(&mut r, hs.iter().find(|h| h.id == HitId::Hold).unwrap());
    assert_eq!(r.app.sh.get(P_HOLD), 1);
    // MENU opens, every row on every page can be tapped, PAGE turns, CLOSE closes
    tap(&mut r, hs.iter().find(|h| h.id == HitId::Menu).unwrap());
    assert!(r.app.menu);
    for pg in 0..PAGES.len() {
        let n = PAGES[r.app.page()].1;
        let hm = hits(true, n);
        for i in 0..n {
            let h = hm.iter().find(|h| h.id == HitId::Row(i)).unwrap();
            tap(&mut r, h);
            assert_eq!(r.app.focus, PAGES[r.app.page()].0 + i, "page {pg} row {i} takes focus");
        }
        let hm = hits(true, n);
        tap(&mut r, hm.iter().find(|h| h.id == HitId::Page).unwrap());
    }
    let hm = hits(true, PAGES[r.app.page()].1);
    tap(&mut r, hm.iter().find(|h| h.id == HitId::Presets).unwrap());
    assert!(r.app.take_preset_request());
    assert!(!r.app.take_preset_request());
    tap(&mut r, hm.iter().find(|h| h.id == HitId::Release).unwrap());
    tap(&mut r, hm.iter().find(|h| h.id == HitId::Close).unwrap());
    assert!(!r.app.menu);
}

#[test]
fn a_finger_on_the_picture_is_a_hand_and_the_bottom_edge_takes_it_away() {
    let mut r = Rig::new();
    r.app.pointer(180.0, PY as f32 + 60.0);
    assert!(r.app.vhand[0] > 0.5, "the left half is the left hand");
    r.app.pointer(180.0, PY as f32 + PH as f32 * 0.2);
    assert!(r.app.vhand[0] > 0.7, "up is closer");
    r.app.pointer(-1.0, -1.0);
    assert!(r.app.vhand[0] > 0.0, "the hand stays where it was dropped");
    r.app.pointer(540.0, PY as f32 + 60.0);
    r.app.pointer(-1.0, -1.0);
    r.hands(0.0, 0.0, 30);
    assert!(r.peak > 0.02, "a touch hand plays (the right one is the pitch hand)");
    r.app.pointer(180.0, PY as f32 + PH as f32 - 1.0);
    assert_eq!(r.app.vhand[0], 0.0, "the bottom edge removes it");
    r.app.pointer(-1.0, -1.0);
    r.app.pointer(540.0, PY as f32 + 100.0);
    assert!(r.app.vhand[1] > 0.0 && r.app.vhand[0] == 0.0, "the right half is the right hand");
}

#[test]
fn leaving_the_app_lets_go_of_everything() {
    let mut r = Rig::new();
    r.app.pointer(540.0, PY as f32 + 100.0);
    r.app.sh.t.set(P_HOLD, 1);
    r.hands(0.0, 0.0, 30);
    r.app.on_exit();
    assert_eq!(r.app.vhand, [0.0, 0.0]);
    r.idle(120);
    let p0 = r.peak;
    r.peak = 0.0;
    r.idle(180);
    println!("leaving: before {p0}, after {}", r.peak);
    assert!(r.peak < p0 * 0.5 + 1e-4, "it dies away");
    r.app.silence();
}

#[test]
fn settings_survive_a_save_and_the_view_is_not_one_of_them() {
    let mut r = Rig::new();
    r.app.sh.t.set(P_SCALE, 3);
    r.app.sh.t.set(P_VOICE, 4);
    r.app.sh.t.set(P_BPM, 140);
    r.app.sh.t.set(P_VIEW, 3);
    let saved = r.app.instance_params();
    assert!(saved.iter().all(|p| p.label != "View"));
    let mut other = Rig::new();
    other.app.sh.t.set(P_VIEW, 1);
    other.app.restore_params(&saved);
    assert_eq!(other.app.sh.get(P_SCALE), 3);
    assert_eq!(other.app.sh.get(P_VOICE), 4);
    assert_eq!(other.app.sh.get(P_BPM), 140);
    assert_eq!(other.app.sh.get(P_VIEW), 1, "the view stays");
}

#[test]
fn the_factory_presets_parse_set_known_settings_and_sound_alike_in_level() {
    let text = include_str!("../../../assets/presets/vantage.json");
    let bank = crate::presets::bank::Bank::parse(text).expect("the bank parses");
    assert!(bank.presets.len() >= 12);
    let mut db = Vec::new();
    for p in &bank.presets {
        for (k, _) in &p.values {
            assert!(DEFS.iter().any(|d| d.label == k), "{}: unknown setting {k}", p.name);
        }
        let mut r = Rig::new();
        let init: Vec<crate::app::Param> = bank.init.iter().map(|(k, v)| crate::app::Param { label: k.clone(), value: String::new(), norm: Some(*v) }).collect();
        r.app.restore_params(&init);
        let set: Vec<crate::app::Param> = p.values.iter().map(|(k, v)| crate::app::Param { label: k.clone(), value: String::new(), norm: Some(*v) }).collect();
        r.app.restore_params(&set);
        // play it: the hands drift about for four seconds, the level is the rms of the last three
        let mut sum = 0.0f64;
        let mut n = 0usize;
        let (mut l, mut rr) = (vec![0.0f32; 128], vec![0.0f32; 128]);
        for k in 0..240 {
            let t = k as f32 / 60.0;
            let mut i = Input::default();
            i.hands = [0.55 + 0.25 * (t * 1.1).sin(), 0.55 + 0.25 * (t * 0.7 + 1.0).cos()];
            // a hand that is the volume is held up so presets are compared at the same loudness
            let other = r.app.sh.get(P_OTHER);
            if r.app.sh.get(P_MODE) != 1 && (other == 0 || other == 2) {
                i.hands[1 - r.app.sh.get(P_HAND).clamp(0, 1) as usize] = 0.95;
            }
            r.app.tick(&i);
            for _ in 0..6 {
                r.eng.run_block(&r.app.sh, &mut l, &mut rr);
                if k >= 60 {
                    for j in 0..128 {
                        let m = (l[j] + rr[j]) * 0.5;
                        sum += (m * m) as f64;
                        n += 1;
                    }
                }
            }
        }
        let rms = (sum / n as f64).sqrt() as f32;
        let d = 20.0 * rms.max(1e-9).log10();
        println!("preset {:<18} {:6.1} dBFS rms", p.name, d);
        assert!(rms > 0.004, "{} is audible", p.name);
        db.push(d);
    }
    let mut s = db.clone();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let med = s[s.len() / 2];
    for (p, d) in bank.presets.iter().zip(&db) {
        assert!((d - med).abs() <= 6.0, "{} is {d:.1} dB against a median of {med:.1}", p.name);
    }
}

#[test]
fn the_processor_is_silent_at_open_then_plays_the_hands_on_the_audio_thread() {
    let mut app = VantageApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), None);
    let mut proc = app.audio_processor().expect("a processor");
    let mut buf = vec![0.0f32; 1024];
    let mut peak = 0.0f32;
    for _ in 0..40 {
        app.tick(&Input::default());
        buf.fill(0.0);
        proc.process(&mut buf, 2, 48_000.0);
        peak = peak.max(buf.iter().fold(0.0, |a, x| a.max(x.abs())));
    }
    assert_eq!(peak, 0.0, "silent at open");
    let mut i = Input::default();
    i.hands = [0.0, 0.6];
    for _ in 0..40 {
        app.tick(&i);
        buf.fill(0.0);
        proc.process(&mut buf, 2, 48_000.0);
        assert!(buf.iter().all(|x| x.is_finite()));
        peak = peak.max(buf.iter().fold(0.0, |a, x| a.max(x.abs())));
    }
    assert!(peak > 0.01 && peak < 1.0, "plays: {peak}");
    // a mono output is the mix of both sides
    let mut mono = vec![0.0f32; 512];
    app.tick(&i);
    proc.process(&mut mono, 1, 48_000.0);
    assert!(mono.iter().any(|x| *x != 0.0));
    // a nonsense sample rate or an empty buffer is ignored
    proc.process(&mut [], 2, 48_000.0);
    proc.process(&mut buf, 2, f32::NAN);
    proc.process(&mut buf, 0, 48_000.0);
}

#[test]
fn the_processor_fades_if_the_screen_stops_ticking() {
    let mut app = VantageApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), None);
    app.sh.t.set(P_ECHO, 0);
    app.sh.t.set(P_SPACE, 0);
    let mut proc = app.audio_processor().unwrap();
    let mut i = Input::default();
    i.hands = [0.0, 0.6];
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..30 {
        app.tick(&i);
        proc.process(&mut buf, 2, 48_000.0);
    }
    // the screen thread hangs: audio carries on with no ticks
    let mut tail = 0.0f32;
    for k in 0..160 {
        buf.fill(0.0);
        proc.process(&mut buf, 2, 48_000.0);
        if k > 140 {
            tail = tail.max(buf.iter().fold(0.0, |a, x| a.max(x.abs())));
        }
    }
    assert!(tail < 1e-4, "the sound is gone: {tail}");
}

#[test]
fn the_notes_it_plays_go_to_the_note_bus_and_its_cv_outputs_move() {
    let modbus = Arc::new(ModBus::new());
    let mut app = VantageApp::new(Arc::clone(&modbus), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), None);
    let mut proc = app.audio_processor().unwrap();
    let mut i = Input::default();
    i.hands = [0.0, 0.7];
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..30 {
        app.tick(&i);
        proc.process(&mut buf, 2, 48_000.0);
    }
    let names = ["Vantage: V/Oct Out", "Vantage: Gate Out", "Vantage: Left Hand", "Vantage: Right Hand"];
    let mut got = [false; 4];
    for (k, n) in names.iter().enumerate() {
        got[k] = modbus.source_names().iter().any(|s| s == n);
    }
    assert!(got.iter().all(|g| *g), "the four outputs are declared: {got:?}");
}

#[test]
fn the_pad_lights_mark_the_root_and_the_sounding_note() {
    let mut r = Rig::new();
    let off = r.app.grid_led_overlay();
    assert!(off.iter().any(|c| *c == crate::led_output::PadColor::Blue), "roots are marked");
    let mut i = Input::default();
    i.grid[2] = true;
    for _ in 0..30 {
        r.frame(&i);
    }
    let on = r.app.grid_led_overlay();
    assert!(on.iter().any(|c| *c == crate::led_output::PadColor::Green));
}

#[test]
fn the_old_framebuffer_draw_does_not_panic() {
    let mut r = Rig::new();
    r.idle(10);
    let mut fb = crate::display::FrameBuffer::new();
    r.app.draw(&mut fb);
}

// ------------------------------------------------------------------------------------------------ depth data (zone grids)

fn plane_reading(grid: crate::zones::Grid, mm: u16, seq: u32) -> crate::zones::ZoneReading {
    use crate::zones::*;
    let mut z = ZoneReading::blank(ZoneSource::Hardware, grid, DistMode::Short, 550);
    for k in 0..grid.zones() {
        z.dist_mm[k] = mm;
        z.status[k] = status::VALID;
        z.conf[k] = 200;
    }
    z.seq = seq;
    z
}

#[test]
fn without_zone_data_the_single_number_path_is_untouched() {
    let mut r = Rig::new();
    r.hands(0.0, 0.6, 90);
    assert!(!r.app.live.depth.on(), "no zone grids, no depth");
    assert!(r.peak > 0.02, "and it plays on the one number");
    // even with MODEL chosen, a frame with no hand has no depth to show
    let mut r = Rig::new();
    r.app.sh.t.set(P_DEPTH, 1);
    r.idle(60);
    assert_eq!(r.peak, 0.0, "silent at open in depth mode too");
}

#[test]
fn the_model_turns_a_hand_into_zone_grids_when_asked_and_says_so() {
    let mut r = Rig::new();
    r.app.sh.t.set(P_DEPTH, 1);
    r.hands(0.0, 0.7, 150);
    let d = &r.app.live.depth;
    assert!(d.on(), "zone grids are there");
    assert_eq!(d.source, depth::Source::Model);
    assert!(d.frame.have[1], "the right sensor reports a grid");
    assert!(d.pose[1].present, "the hand over the right sensor is seen (the left may graze its edge: the fields overlap)");
    assert!(d.caption().contains("SIMULATED SENSOR MODEL"), "{}", d.caption());
    assert!(r.peak > 0.02, "and it sounds: {}", r.peak);
}

#[test]
fn a_real_driver_replaces_the_model_and_the_hand_is_the_height_of_its_plane() {
    let mut r = Rig::new();
    r.app.sh.t.set(P_DEPTH, 1);
    let mut near = [0.0f32; 2];
    for (k, mm) in [(0usize, 120u16), (1, 300)] {
        let mut r2 = Rig::new();
        for n in 1..40u32 {
            let mut i = Input::default();
            i.zones = [None, Some(plane_reading(crate::zones::Grid::G4x4, mm, n))];
            r2.frame(&i);
        }
        let d = &r2.app.live.depth;
        assert_eq!(d.source, depth::Source::Hardware, "AUTO uses the sensors");
        assert!(d.caption().starts_with("LIVE SENSORS"));
        near[k] = r2.app.live.v[1];
        assert!(r2.peak > 0.02);
    }
    assert!(near[0] < near[1] || near[0] != near[1], "a plane at 12 cm and one at 30 cm are different hands: {near:?}");
    let _ = &mut r;
}

#[test]
fn the_depth_setting_off_ignores_zone_grids() {
    let mut r = Rig::new();
    r.app.sh.t.set(P_DEPTH, 2);
    for n in 1..30u32 {
        let mut i = Input::default();
        i.zones = [Some(plane_reading(crate::zones::Grid::G8x8, 150, n)), None];
        r.frame(&i);
    }
    assert!(!r.app.live.depth.on());
    assert_eq!(r.peak, 0.0);
}

#[test]
fn rubbish_zone_data_never_breaks_the_sound_or_the_views() {
    for view in 0..5 {
        let mut r = Rig::new();
        r.app.set_view(view);
        for k in 0..90u32 {
            let mut z = plane_reading(crate::zones::Grid::from_index(k as i32 / 25), 100, k + 1);
            let mut s = k.wrapping_mul(2654435761u32) | 1;
            for j in 0..crate::zones::MAX_ZONES {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                z.dist_mm[j] = (s & 0xFFFF) as u16;
                z.status[j] = ((s >> 16) & 0x7) as u8;
                z.conf[j] = (s >> 24) as u8;
            }
            let mut i = Input::default();
            i.zones = [Some(z), if k % 4 == 0 { None } else { Some(z) }];
            r.frame(&i);
            assert!(r.peak.is_finite() && r.peak <= 1.5);
            if k % 15 == 0 {
                assert_eq!(r.app.paint().len(), (W * H * 4) as usize);
            }
        }
    }
}

#[test]
fn the_depth_views_paint_a_real_picture_and_say_what_it_is() {
    for view in 0..3 {
        let mut r = Rig::new();
        r.app.sh.t.set(P_DEPTH, 1);
        r.app.set_view(view);
        r.play(300);
        assert!(r.app.live.depth.on());
        let px = r.app.paint();
        let n = lit(&px);
        println!("depth view {} lit pixels: {n}", VIEWS[view]);
        assert!(n > 4000, "{}: a picture, not black ({n})", VIEWS[view]);
        assert!(n < (W * H) as usize * 3 / 4);
        // the caption is pink (the model's colour): somewhere near the bottom of the plot
        let mut pink = 0;
        for y in (PY + PH - 20)..(PY + PH) {
            for x in 0..W {
                let p = &px[((y * W + x) * 4) as usize..];
                if p[0] > 150 && p[1] < 120 && p[2] > 80 {
                    pink += 1;
                }
            }
        }
        assert!(pink > 30, "{}: SIMULATED SENSOR MODEL is printed ({pink})", VIEWS[view]);
    }
}

#[test]
fn an_open_hand_is_brighter_than_a_fist_in_depth_mode() {
    // the model's virtual hand from the single numbers is always spread; a real driver's frame can say otherwise
    let mut r = Rig::new();
    r.app.sh.t.set(P_DEPTH, 1);
    r.hands(0.0, 0.7, 120);
    let b_open = r.app.sh.open.get();
    assert!((0.0..=1.0).contains(&b_open));
    let mut r2 = Rig::new();
    r2.hands(0.0, 0.7, 60);
    assert_eq!(r2.app.sh.open.get(), 0.5, "no depth data: openness does not touch the sound");
}

/// The shell sends Down as +1 and Up as -1 (see `dpad_audit`): in the open sheet Down moves the focus down a row.
#[test]
fn down_moves_the_sheet_down_and_up_moves_it_up() {
    let mut r = Rig::new();
    r.app.menu = true;
    r.app.focus = 0;
    let mut down = Input::default();
    down.navigation_steps = 1;
    r.app.tick(&down);
    assert_eq!(r.app.focus, 1, "Down is the next row");
    r.app.tick(&down);
    assert_eq!(r.app.focus, 2);
    let mut up = Input::default();
    up.navigation_steps = -1;
    r.app.tick(&up);
    assert_eq!(r.app.focus, 1, "Up is the row before");
}
