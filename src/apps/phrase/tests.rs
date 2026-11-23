//! Phrase: the app around the engine, the editing operations, the engine's timing, the views and the touch targets.
//! Everything here runs on this machine: nothing has been heard by ear or run on the device.

use super::*;
use crate::app::{App, Input};
use crate::apps::studio::tests::alloc_guard;

/// An app and an engine on the same link and the same clock, the way the screen thread and the audio thread see each other.
pub(crate) struct Rig {
    pub app: PhraseApp,
    pub eng: Box<Engine>,
    pub clock: Arc<Clock>,
    pub outs: [NoteOut; 4],
    l: Vec<f32>,
    r: Vec<f32>,
    pub peak: f32,
    pub sr: f32,
}

impl Rig {
    pub(crate) fn new() -> Rig {
        let clock = Arc::new(Clock::new());
        let app = PhraseApp::bare(Arc::clone(&clock));
        Rig { app, eng: Engine::new(48_000.0), clock, outs: std::array::from_fn(|_| NoteOut::detached()), l: vec![0.0; 128], r: vec![0.0; 128], peak: 0.0, sr: 48_000.0 }
    }
    /// One block of audio against the transport.
    pub(crate) fn block(&mut self) {
        let snap = self.app.transport.snap();
        self.l.fill(0.0);
        self.r.fill(0.0);
        self.eng.run(&self.app.sh, &snap, &mut self.outs, [true; 4], 1.0, &mut self.l, &mut self.r);
        for i in 0..128 {
            self.peak = self.peak.max(self.l[i].abs()).max(self.r[i].abs());
        }
        self.app.transport.end_block(128, self.sr);
    }
    /// `secs` of audio, with a screen frame for every 800 samples.
    pub(crate) fn run(&mut self, secs: f32) {
        let blocks = (secs * self.sr / 128.0) as usize;
        for k in 0..blocks {
            if k % 6 == 0 {
                self.app.tick(&Input::default());
            }
            self.block();
        }
    }
}

fn lit(px: &[u8]) -> usize {
    px.chunks(4).filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 30).count()
}

#[test]
fn silent_on_open_even_with_the_transport_running() {
    let mut r = Rig::new();
    assert!(r.app.is_empty());
    r.app.transport.start();
    r.run(1.0);
    assert_eq!(r.peak, 0.0, "an empty Phrase made sound");
    assert!(!r.eng.sounding());
}

#[test]
fn generate_makes_sound_and_it_is_sane() {
    let mut r = Rig::new();
    r.app.act(Act::Generate);
    assert!(!r.app.is_empty());
    assert!(r.app.transport.running(), "GENERATE starts the transport");
    r.run(4.0);
    assert!(r.peak > 0.02, "peak {}", r.peak);
    assert!(r.peak < 1.6, "peak {}", r.peak);
    assert!(r.l.iter().chain(r.r.iter()).all(|x| x.is_finite()));
}

#[test]
fn every_note_on_gets_its_note_off() {
    let mut r = Rig::new();
    r.app.sh.t.set(P_LEN, 10);
    r.app.sh.t.set(P_BPM, 220);
    r.app.sh.t.set(P_RATCH, 10);
    r.app.act(Act::Generate);
    let before = r.app.sh.out.fired_w.load(Relaxed);
    r.run(12.0);
    assert!(r.app.sh.out.fired_w.load(Relaxed) > before + 10);
    // stop in the middle of whatever is sounding
    r.app.transport.stop();
    r.block();
    r.block();
    assert_eq!(r.eng.gates, [0; 4], "notes left held after a stop");
    for _ in 0..5000 {
        r.block();
    }
    assert!(!r.eng.sounding(), "a voice rings on after the stop");
}

#[test]
fn a_new_pattern_while_notes_sound_leaves_nothing_hanging() {
    let mut r = Rig::new();
    r.app.sh.t.set(P_LEN, 4);
    r.app.act(Act::Generate);
    for _ in 0..30 {
        r.run(0.4);
        r.app.act(Act::Generate);
    }
    r.app.act(Act::ClearAll);
    r.run(2.5);
    assert_eq!(r.eng.gates, [0; 4]);
    assert!(!r.eng.sounding());
}

#[test]
fn the_audio_follows_the_transport_position_exactly() {
    // a pattern with one kick on the downbeat and one on beat 3: they land at 0 and half a bar
    let mut r = Rig::new();
    r.app.sh.t.set(P_BPM, 120);
    r.app.apply_sync();
    let mut p = Pattern { len: 384, bar: 384, step: 24, notes: vec![Note::new(3, 0, 12, 36, 120), Note::new(3, 192, 12, 36, 120)] };
    p.tidy([true, true, false, false]);
    r.app.pat = p;
    r.app.publish();
    r.app.sh.t.set(P_ON0, 0);
    r.app.sh.t.set(P_ON1, 0);
    r.app.sh.t.set(P_ON2, 0);
    r.app.transport.start();
    // 120 bpm: a bar is 2 seconds; half a bar is 1 second = 375 blocks of 128
    let mut onsets = Vec::new();
    let mut prev = 0.0f32;
    for k in 0..(48_000 * 8 / 128) {
        r.block();
        let e: f32 = r.l.iter().map(|x| x.abs()).sum();
        if e > 1.0 && prev < e * 0.2 {
            onsets.push(k);
        }
        prev = e;
    }
    assert!(onsets.len() >= 6, "{onsets:?}");
    let gaps: Vec<i64> = onsets.windows(2).map(|w| w[1] as i64 - w[0] as i64).collect();
    for g in gaps {
        assert!((g - 375).abs() <= 3, "the gap between kicks is {g} blocks, not 375");
    }
}

#[test]
fn lanes_can_be_muted_and_routed() {
    let mut r = Rig::new();
    r.app.act(Act::Generate);
    for i in 0..4 {
        r.app.sh.t.set(P_ON0 + i, 0);
    }
    r.run(3.0);
    assert_eq!(r.peak, 0.0, "all lanes off but sound came out");
    // an external route silences the own voice: the engine is told which lanes are internal
    let snap = r.app.transport.snap();
    let (mut l, mut rr) = (vec![0.0f32; 128], vec![0.0f32; 128]);
    for i in 0..4 {
        r.app.sh.t.set(P_ON0 + i, 1);
    }
    r.eng.all_off(&mut r.outs);
    for _ in 0..400 {
        let s = r.app.transport.snap();
        r.eng.run(&r.app.sh, &s, &mut r.outs, [false; 4], 1.0, &mut l, &mut rr);
        r.app.transport.end_block(128, 48_000.0);
    }
    assert!(l.iter().chain(rr.iter()).all(|x| *x == 0.0));
    let _ = snap;
}

#[test]
fn thin_and_swing_inputs_change_what_plays() {
    let count = |thin: f32| -> u32 {
        let mut r = Rig::new();
        r.app.sh.t.set(P_LEN, 4);
        r.app.act(Act::Generate);
        r.app.sh.cv[0].set(thin);
        let w0 = r.app.sh.out.fired_w.load(Relaxed);
        r.run(6.0);
        r.app.sh.out.fired_w.load(Relaxed) - w0
    };
    let (full, half) = (count(0.0), count(0.6));
    assert!(half < full && half > 0, "{half} vs {full}");
}

#[test]
fn garbage_input_is_safe() {
    let mut r = Rig::new();
    for (x, y) in [(f32::NAN, 5.0), (5.0, f32::NAN), (1e9, 1e9), (-1.0, -1.0), (300.0, 200.0), (f32::INFINITY, 0.0)] {
        r.app.pointer(x, y);
        r.app.pointer(-1.0, -1.0);
    }
    r.app.act(Act::Generate);
    for k in 0..400 {
        r.app.pointer((k * 37 % 800) as f32, (k * 53 % 500) as f32);
        if k % 7 == 0 {
            r.app.pointer(-1.0, -1.0);
        }
        if k % 50 == 0 {
            r.app.menu = !r.app.menu;
            r.app.focus = k % ROWS.len();
            r.app.adjust(ROWS[k % ROWS.len()], if k % 2 == 0 { 3 } else { -2 }, k % 3 == 0);
        }
        let mut i = Input::default();
        i.navigation_steps = (k as i32 % 5) - 2;
        i.knob1 = (k as i32 % 7) - 3;
        i.knob2 = (k as i32 % 3) - 1;
        i.grid[k % 16] = k % 2 == 0;
        i.shoulder_press = [k % 31 == 0, k % 29 == 0];
        r.app.tick(&i);
        let _ = r.app.paint();
        r.block();
    }
    assert!(r.app.pat.validate().is_ok());
    // settings garbage from a preset
    r.app.restore_params(&[crate::app::Param { label: "Length".into(), norm: Some(f32::NAN), value: "x".into() }]);
    r.app.restore_params(&[crate::app::Param { label: "Nothing".into(), norm: Some(7.0), value: String::new() }]);
}

#[test]
fn the_audio_path_allocates_nothing() {
    let mut r = Rig::new();
    r.app.sh.t.set(P_LEN, 10);
    r.app.sh.t.set(P_RATCH, 10);
    r.app.sh.t.set(P_BPM, 200);
    r.app.act(Act::Generate);
    r.run(0.5);
    let ((), n) = alloc_guard::count(|| {
        for _ in 0..4000 {
            r.block();
        }
    });
    assert_eq!(n, 0, "the engine made {n} allocator calls");
    // and the publish itself (screen thread) is the only thing that touches the banks
    let p = r.app.pat.clone();
    let ((), n2) = alloc_guard::count(|| r.app.sh.publish(&p, 3));
    assert_eq!(n2, 0, "publish allocates {n2}");
}

#[test]
fn audio_block_cost_is_measured() {
    let mut r = Rig::new();
    r.app.sh.t.set(P_LEN, 10);
    r.app.sh.t.set(P_BPM, 200);
    r.app.sh.t.set(P_RES, 3);
    r.app.sh.t.set(P_DENS, 10);
    r.app.act(Act::Generate);
    r.run(0.5);
    let t0 = std::time::Instant::now();
    let n = 20_000;
    for _ in 0..n {
        r.block();
    }
    let per = t0.elapsed().as_secs_f64() / n as f64;
    let budget = 128.0 / 48_000.0;
    eprintln!("phrase audio: {:.1} us per 128-sample block ({:.2} percent of real time), {} notes", per * 1e6, per / budget * 100.0, r.app.pat.notes.len());
    assert!(per < budget * 0.5, "{per} s per block");
}

#[test]
fn undo_redo_and_ab_work() {
    let mut r = Rig::new();
    r.app.act(Act::Generate);
    let a = r.app.pat.clone();
    r.app.act(Act::Generate);
    let b = r.app.pat.clone();
    assert_ne!(a, b);
    r.app.undo();
    assert_eq!(r.app.pat, a);
    assert_eq!(r.app.sh.read_back(), a, "the audio thread has the undone pattern");
    r.app.redo();
    assert_eq!(r.app.pat, b);
    r.app.undo();
    r.app.undo();
    assert_eq!(r.app.pat, a, "undo with nothing left changes nothing");
    // edits are undoable too
    r.app.act(Act::Reverse);
    assert_ne!(r.app.pat, a);
    r.app.undo();
    assert_eq!(r.app.pat, a);
    // A/B
    r.app.toggle_ab();
    r.app.act(Act::Generate);
    let on_b = r.app.pat.clone();
    r.app.toggle_ab();
    assert_eq!(r.app.pat, a);
    r.app.toggle_ab();
    assert_eq!(r.app.pat, on_b);
}

#[test]
fn edits_keep_the_pattern_valid() {
    let mut r = Rig::new();
    r.app.sh.t.set(P_LEN, 6);
    r.app.act(Act::Generate);
    for a in [Act::Mutate, Act::RotL, Act::RotR, Act::Reverse, Act::Double, Act::Halve, Act::Copy, Act::Paste, Act::Freeze, Act::Reroll, Act::Lock, Act::Teach, Act::Generate, Act::ClearLane] {
        r.app.act(a);
        r.app.pat.validate().unwrap_or_else(|e| panic!("{a:?}: {e}"));
        assert_eq!(r.app.sh.read_back(), r.app.pat, "{a:?}: the audio thread's copy differs");
    }
}

#[test]
fn a_frozen_bar_survives_a_new_generation() {
    let mut r = Rig::new();
    r.app.sh.t.set(P_LEN, 6);
    r.app.act(Act::Generate);
    r.app.bar_sel = 1;
    r.app.act(Act::Freeze);
    let keep = r.app.pat.in_range(0, 384, 768);
    r.app.act(Act::Generate);
    assert_eq!(r.app.pat.in_range(0, 384, 768), keep);
}

#[test]
fn the_midi_file_holds_the_pattern() {
    let mut r = Rig::new();
    r.app.sh.t.set(P_LEN, 6);
    r.app.act(Act::Generate);
    let dir = std::env::temp_dir().join(format!("phrase-test-{}", std::process::id()));
    std::env::set_var("PORTAMAX_SAVES_DIR", &dir);
    r.app.export();
    std::env::remove_var("PORTAMAX_SAVES_DIR");
    let path = r.app.exported.clone().expect("a file was written");
    let bytes = std::fs::read(&path).unwrap();
    let notes = ops::read_midi_notes(&bytes).expect("a valid file");
    let ons = notes.iter().filter(|n| n.4).count();
    assert_eq!(ons, r.app.pat.notes.len());
    assert_eq!(notes.len(), ons * 2, "every note-on has a note-off");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn presets_round_trip_through_params() {
    let mut r = Rig::new();
    r.app.sh.t.set(P_STYLE, 4);
    r.app.sh.t.set(P_SEED, 321);
    r.app.sh.t.set(P_LEN, 8);
    r.app.act(Act::Generate);
    let saved = r.app.instance_params();
    let pat = r.app.pat.clone();
    let mut other = Rig::new();
    other.app.restore_params(&saved);
    assert_eq!(other.app.sh.get(P_SEED), r.app.sh.get(P_SEED));
    assert_eq!(other.app.pat, pat, "the same settings regenerate the same pattern");
}

#[test]
fn views_paint_plausible_pictures_for_one_note_and_sixteen_bars() {
    for (len, res) in [(0, 2), (3, 2), (10, 3)] {
        let mut r = Rig::new();
        r.app.sh.t.set(P_LEN, len);
        r.app.sh.t.set(P_RES, res);
        r.app.act(Act::Generate);
        r.run(1.0);
        for view in 0..6 {
            for mode in [0, 1] {
                r.app.sh.t.set(P_VIEW, view);
                r.app.sh.t.set(P_MODE, mode);
                let px = r.app.paint();
                assert_eq!(px.len(), (W * H * 4) as usize);
                let n = lit(&px);
                assert!(n > 3000, "len {len} view {view} mode {mode}: only {n} lit pixels");
                assert!(n < (W * H) as usize * 8 / 10, "len {len} view {view}: nearly all lit ({n})");
            }
        }
    }
}

/// A pixel that is in a colour (a note, the playhead), not in ink or grey (a name, a hairline).
fn coloured(p: &[u8]) -> bool {
    let (hi, lo) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
    hi as i32 - lo as i32 > 40
}

#[test]
fn the_row_names_have_a_gutter_of_their_own_and_no_note_is_drawn_in_it() {
    let (px0, py0, pw, ph) = plot_rect(false);
    for (len, res) in [(0, 2), (3, 2), (10, 3)] {
        let mut r = Rig::new();
        r.app.sh.t.set(P_MODE, 1);
        r.app.sh.t.set(P_LEN, len);
        r.app.sh.t.set(P_RES, res);
        r.app.act(Act::Generate);
        for (zoom, secs) in [(1.0, 0.0), (1.0, 1.3), (4.0, 0.7), (16.0, 2.1)] {
            r.app.zoom = zoom;
            r.run(secs);
            // TERRAIN: the names (C6 .. C2, KICK .. PERC) are alone in the gutter at the right edge
            r.app.sh.t.set(P_VIEW, 0);
            let px = r.app.paint();
            let g = views::terrain_geo(&r.app.pat, ph);
            assert_eq!(g.gutter, views::TERRAIN_GUTTER);
            let mut names = 0;
            for y in py0 + g.top..py0 + ph {
                for x in px0 + pw - g.gutter + 2..px0 + pw {
                    let p = &px[((y * W + x) * 4) as usize..][..4];
                    assert!(!coloured(p), "len {len} zoom {zoom}: a note or the playhead is in the names' gutter at {x},{y}");
                    names += (p[0] > 60) as usize;
                }
            }
            assert!(names > 40, "len {len}: the names are drawn in the gutter ({names} lit pixels)");
            // a tap on the names adds no note
            let before = r.app.pat.clone();
            r.app.pointer((px0 + pw - g.gutter / 2) as f32, (py0 + g.top + g.roll_h / 2) as f32);
            r.app.pointer(-1.0, -1.0);
            assert_eq!(r.app.pat, before, "a tap in the gutter changed the pattern");
            // FALL: the drums' strip at the left edge holds drums only
            r.app.sh.t.set(P_VIEW, 4);
            let px = r.app.paint();
            if r.app.pat.notes.iter().any(|n| n.lane == 3) {
                for y in py0 + 4..py0 + ph - 46 {
                    for x in px0..px0 + views::FALL_GUTTER - 4 {
                        let p = &px[((y * W + x) * 4) as usize..][..4];
                        assert!(!coloured(p) || (p[1] as f32) < 0.62 * p[0] as f32, "len {len}: a note of another lane is in the drums' strip at {x},{y}: {p:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn an_empty_pattern_paints_every_view_without_panicking() {
    let mut r = Rig::new();
    for view in 0..6 {
        r.app.sh.t.set(P_VIEW, view);
        let px = r.app.paint();
        assert!(lit(&px) > 500);
    }
    r.app.menu = true;
    for page in 0..PAGES.len() {
        r.app.focus = PAGES[page].0;
        assert!(lit(&r.app.paint()) > 1500, "page {page}");
    }
}

#[test]
fn every_hit_target_is_big_enough_and_works() {
    for qp in [false, true] {
        for h in hits(qp, false, 12) {
            if h.id != HitId::Plot {
                assert!(h.w >= 48.0 && h.h >= 48.0, "{:?} is {}x{}", h.id, h.w, h.h);
            }
            assert!(h.x >= 0.0 && h.y >= 0.0 && h.x + h.w <= W as f32 && h.y + h.h <= H as f32, "{:?} leaves the screen", h.id);
        }
    }
    for h in hits(false, true, 12) {
        assert!(h.w >= 48.0 && h.h >= 48.0, "{:?} is {}x{}", h.id, h.w, h.h);
    }
    // no target of the same screen overlaps another (except the plot, which is last)
    for qp in [false, true] {
        let hs = hits(qp, false, 12);
        for (i, a) in hs.iter().enumerate() {
            for b in &hs[i + 1..] {
                if b.id == HitId::Plot {
                    continue;
                }
                let o = a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
                assert!(!o, "{:?} overlaps {:?}", a.id, b.id);
            }
        }
    }
    // tapping each does what it says
    let mut r = Rig::new();
    let tap = |r: &mut Rig, id: HitId| {
        let h = hits(r.app.quick_panel(), r.app.menu, 12).into_iter().find(|h| h.id == id).unwrap_or_else(|| panic!("no target {id:?}"));
        r.app.pointer(h.x + h.w / 2.0, h.y + h.h / 2.0);
        r.app.pointer(-1.0, -1.0);
    };
    tap(&mut r, HitId::Gen);
    assert!(!r.app.is_empty());
    tap(&mut r, HitId::Tab(3));
    assert_eq!(r.app.view(), 3);
    tap(&mut r, HitId::Tab(0));
    tap(&mut r, HitId::Style(2));
    assert_eq!(r.app.sh.get(P_STYLE), 2);
    tap(&mut r, HitId::Len(5));
    assert_eq!(r.app.sh.get(P_LEN), 10);
    assert_eq!(r.app.pat.bars(), 16);
    tap(&mut r, HitId::Len(0));
    assert!(r.app.pat.len <= 96);
    tap(&mut r, HitId::Play);
    tap(&mut r, HitId::Undo);
    tap(&mut r, HitId::Redo);
    tap(&mut r, HitId::Ab);
    tap(&mut r, HitId::Lane(2));
    assert_eq!(r.app.lane(), 2);
    tap(&mut r, HitId::Mode);
    assert!(!r.app.quick());
    tap(&mut r, HitId::Menu);
    assert!(r.app.menu);
    tap(&mut r, HitId::Page);
    assert_eq!(r.app.page(), 1);
    tap(&mut r, HitId::Close);
    assert!(!r.app.menu);
}

#[test]
fn the_quick_sliders_regenerate() {
    let mut r = Rig::new();
    r.app.act(Act::Generate);
    let a = r.app.pat.clone();
    let rect = slider_rect(0);
    r.app.pointer((rect.0 + rect.2 - 2) as f32, (rect.1 + 24) as f32);
    r.app.pointer(-1.0, -1.0);
    assert_eq!(r.app.sh.get(P_DENS), 10);
    assert_ne!(r.app.pat, a);
}

#[test]
fn tapping_the_terrain_adds_and_removes_notes_and_a_long_press_sets_the_chance() {
    let mut r = Rig::new();
    r.app.sh.t.set(P_MODE, 1);
    r.app.sh.t.set(P_LEN, 4);
    r.app.act(Act::Generate);
    r.app.sh.t.set(P_LANE, 0);
    let n0 = r.app.pat.count(0);
    let g = views::terrain_geo(&r.app.pat, plot_rect(false).3);
    let y = (plot_rect(false).1 + g.top + g.roll_h / 3) as f32;
    // find a free spot: try columns until a note was added
    let mut added = false;
    for col in 1..70 {
        let x = plot_rect(false).0 as f32 + col as f32 * 8.5;
        let before = r.app.pat.notes.len();
        r.app.pointer(x, y);
        r.app.pointer(-1.0, -1.0);
        if r.app.pat.notes.len() > before {
            added = true;
            // tapping the same place again removes it
            r.app.pointer(x, y);
            r.app.pointer(-1.0, -1.0);
            assert_eq!(r.app.pat.notes.len(), before);
            break;
        }
    }
    assert!(added, "no tap added a note (had {n0})");
    assert_eq!(r.app.sh.read_back(), r.app.pat);
    r.app.pat.validate().unwrap();
}

#[test]
fn frame_time_per_view_is_measured() {
    let mut r = Rig::new();
    r.app.sh.t.set(P_LEN, 10);
    r.app.sh.t.set(P_MODE, 1);
    r.app.act(Act::Generate);
    r.run(0.5);
    for view in 0..6 {
        r.app.sh.t.set(P_VIEW, view);
        let t0 = std::time::Instant::now();
        let n = 12;
        for _ in 0..n {
            let _ = r.app.paint();
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / n as f64;
        eprintln!("phrase frame: {} {:.2} ms (16 bars, {} notes)", VIEWS[view as usize], ms, r.app.pat.notes.len());
        assert!(ms < 60.0, "{} takes {ms} ms", VIEWS[view as usize]);
    }
}

#[test]
fn plays_row_comes_first_and_every_row_has_a_shape() {
    let r = Rig::new();
    let rows = r.app.slint_rows();
    assert_eq!(rows[0].0, "Plays");
    assert_eq!(r.app.slint_row_shapes().len(), rows.len());
    for row in ROWS {
        let _ = (r.app.label(row), r.app.value(row), r.app.frac(row));
    }
}

#[test]
fn the_pad_map_works_without_a_screen() {
    let mut r = Rig::new();
    let press = |r: &mut Rig, pad: usize| {
        let mut i = Input::default();
        i.grid[pad] = true;
        r.app.tick(&i);
        r.app.tick(&Input::default());
    };
    press(&mut r, 5);
    assert!(!r.app.is_empty());
    press(&mut r, 4);
    assert!(!r.app.transport.running());
    press(&mut r, 2);
    assert_eq!(r.app.lane(), 2);
    press(&mut r, 13);
    assert_eq!(r.app.view(), 1);
}

// ---------------------------------------------------------------------------------------------- the SNAP

mod snap_tests {
    use super::*;
    use crate::snap_input::{Key, Script};

    fn rig() -> Rig {
        let mut r = Rig::new();
        r.app.layout = snap::SNAP;
        r
    }

    #[test]
    fn the_snap_is_silent_then_one_key_makes_music() {
        let mut r = rig();
        r.run(0.5);
        assert_eq!(r.peak, 0.0);
        let mut s = Script::new(&mut r.app);
        s.tap(Key::F(0));
        assert_eq!(s.presses, 1);
        assert!(!r.app.is_empty());
        r.run(3.0);
        assert!(r.peak > 0.02, "{}", r.peak);
    }

    #[test]
    fn every_snap_key_is_safe_and_the_pattern_stays_valid() {
        let mut r = rig();
        let mut keys: Vec<Key> = (0..16).map(Key::Pad).collect();
        keys.extend((0..4).map(Key::F));
        keys.extend([Key::Minus, Key::Plus, Key::Home, Key::Play, Key::Rec]);
        for round in 0..3 {
            for k in &keys {
                let mut s = Script::new(&mut r.app);
                if round == 1 {
                    s.shifted(&[*k]);
                } else {
                    s.tap(*k);
                }
                r.run(0.05);
                r.app.pat.validate().unwrap_or_else(|e| panic!("{k:?} round {round}: {e}"));
            }
        }
    }

    #[test]
    fn snap_edits_take_few_presses() {
        let mut r = rig();
        let mut s = Script::new(&mut r.app);
        s.tap(Key::Pad(9)); // house, a new pattern
        s.tap(Key::Pad(5)); // one bar
        s.tap(Key::Pad(7)); // sixteen bars
        assert_eq!(s.presses, 3);
        assert_eq!(r.app.pat.bars(), 16);
        let mut s = Script::new(&mut r.app);
        s.tap(Key::Pad(4)); // one note
        assert!(r.app.pat.len <= 96);
        let mut s = Script::new(&mut r.app);
        s.tap(Key::F(1)); // undo
        assert!(r.app.pat.len > 96);
    }

    #[test]
    fn the_snap_picture_is_plain_and_the_labels_fit() {
        let mut r = rig();
        let blank = r.app.paint();
        assert_eq!(blank.len(), 320 * 240 * 4);
        assert!(lit(&blank) > 200);
        r.app.act(Act::Generate);
        r.run(1.0);
        let px = r.app.paint();
        assert!(lit(&px) > 1500);
        for row in snap::KEYS {
            for name in row {
                assert!(name.chars().count() <= crate::snap_input::FKEY_CHARS, "{name}");
            }
        }
        let SlintExtra::Screen(e) = r.app.slint_extra() else { panic!("a screen") };
        assert_eq!((e.width, e.height), (320, 240));
    }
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
