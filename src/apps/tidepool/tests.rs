//! The app around the pool: rows, defaults, saved progress, silence at open, what a pad press does, the picture.

use super::*;
use crate::app::{App, Input};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tidepool-test-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// An app and an engine on the same link, the way the audio thread and the screen thread see each other.
pub(crate) struct Rig {
    pub app: TidepoolApp,
    pub eng: Box<Engine>,
    l: Vec<f32>,
    r: Vec<f32>,
    pub peak: f32,
    pub presses: u32,
}

impl Rig {
    pub(crate) fn new(name: &str) -> Rig {
        let app = TidepoolApp::bare(tmp(name));
        let eng = Engine::new(48_000.0, 99);
        Rig { app, eng, l: vec![0.0; 128], r: vec![0.0; 128], peak: 0.0, presses: 0 }
    }
    pub(crate) fn at(dir: PathBuf) -> Rig {
        Rig { app: TidepoolApp::bare(dir), eng: Engine::new(48_000.0, 99), l: vec![0.0; 128], r: vec![0.0; 128], peak: 0.0, presses: 0 }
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
    pub(crate) fn pad(&mut self, p: usize) {
        let mut i = Input::default();
        i.grid[p] = true;
        self.frame(&i);
        self.frame(&Input::default());
    }
}

#[test]
fn silent_at_open_and_a_pad_press_sounds() {
    let mut r = Rig::new("open");
    r.idle(180);
    assert_eq!(r.peak, 0.0, "the pool is silent until a pad is pressed");
    assert_eq!(r.app.view.awake, 0);
    r.pad(5);
    r.idle(180);
    assert!(r.app.view.awake >= 1, "a pad wakes a creature");
    assert!(r.peak > 0.01, "and it sounds: {}", r.peak);
    assert!(r.peak <= 1.0);
}

#[test]
fn the_pool_keeps_playing_when_left_and_silence_ends_it() {
    let mut r = Rig::new("stop");
    r.pad(2);
    r.pad(9);
    r.idle(120);
    assert!(r.app.needs_background_audio());
    r.app.on_exit();
    r.peak = 0.0;
    r.idle(240);
    assert!(r.peak > 0.005, "creatures keep playing after the app is left");
    assert!(r.app.needs_background_audio());
    r.app.silence();
    r.idle(60);
    r.peak = 0.0;
    r.idle(120);
    assert_eq!(r.peak, 0.0, "silence() ends it");
    assert!(!r.app.needs_background_audio());
}

#[test]
fn rows_change_reset_and_stay_in_range() {
    let mut a = TidepoolApp::bare(tmp("rows"));
    assert_eq!(ROWS.len(), 8);
    for &row in ROWS.iter() {
        let before = a.value(row);
        for _ in 0..40 {
            a.adjust(row, 1, false);
            a.adjust(row, 1, true);
        }
        for _ in 0..3 {
            a.adjust(row, -1, true);
        }
        assert!(a.frac(row) >= 0.0 && a.frac(row) <= 1.0, "{}", a.label(row));
        a.reset(row);
        assert_eq!(a.value(row), before, "{} resets to its default", a.label(row));
    }
    // the tempo and mood stop at their ends
    for _ in 0..200 {
        a.adjust(Row::Tempo, 1, true);
    }
    assert_eq!(a.sh.bpm.load(Relaxed), 220);
    for _ in 0..200 {
        a.adjust(Row::Mood, -1, true);
    }
    assert_eq!(Shared::get_f(&a.sh.mood), 0.0);
}

#[test]
fn select_resets_and_a_double_select_resets_everything() {
    let mut r = Rig::new("sel");
    r.app.adjust(Row::Key, 3, false);
    r.app.adjust(Row::Tempo, 5, true);
    let mut i = Input::default();
    i.nav_select = true;
    r.frame(&i);
    assert_eq!(r.app.value(Row::Key), "C", "SELECT resets the focused row");
    assert_ne!(r.app.sh.bpm.load(Relaxed), DEFAULT_BPM);
    r.frame(&i);
    assert_eq!(r.app.sh.bpm.load(Relaxed), DEFAULT_BPM, "a second SELECT puts every row back");
}

#[test]
fn up_down_pick_a_row_and_left_right_change_it() {
    let mut r = Rig::new("nav");
    let mut i = Input::default();
    i.navigation_steps = 1; // down
    r.frame(&i);
    assert_eq!(r.app.focus, 1);
    let mut i = Input::default();
    i.knob2 = 1;
    r.frame(&i);
    assert_eq!(r.app.value(Row::Scale), "MINOR");
    let mut i = Input::default();
    i.knob2 = 1;
    i.shoulders[0] = true; // L1 + right: the second dial
    r.frame(&i);
    assert_eq!(r.app.view.awake, 0);
}

#[test]
fn the_level_row_never_goes_above_what_is_unlocked() {
    let mut a = TidepoolApp::bare(tmp("lvlrow"));
    for _ in 0..10 {
        a.adjust(Row::Level, 1, false);
    }
    assert_eq!(a.sh.level_row.load(Relaxed), 1, "only SHALLOWS is open on a new copy");
    a.adjust(Row::Mode, 1, false);
    assert!(a.free());
    assert_eq!(a.level_now(), 6, "free play has every level");
}

#[test]
fn progress_is_saved_and_comes_back() {
    let dir = tmp("save");
    let mut p = Progress::new();
    p.unlocked = 4;
    p.merges = 5;
    files::save_to(&dir, &p).unwrap();
    let mut r = Rig::at(dir.clone());
    r.idle(10);
    assert_eq!(r.app.unlocked(), 4);
    assert_eq!(r.app.level_now(), 4);
    assert_eq!(r.app.view.progress.merges, 5);
    // a damaged file is a new game, not a crash
    std::fs::write(files::path_in(&dir), "{ nonsense").unwrap();
    let a = TidepoolApp::bare(dir.clone());
    assert_eq!(a.unlocked(), 1);
    // a hand-edited level above the top is clamped
    std::fs::write(files::path_in(&dir), r#"{"unlocked":99,"merges":3}"#).ok();
    let b = TidepoolApp::bare(dir);
    assert!(b.unlocked() <= MAX_LEVEL);
}

#[test]
fn free_play_does_not_change_the_saved_level() {
    let dir = tmp("free");
    let mut r = Rig::at(dir.clone());
    r.app.adjust(Row::Mode, 1, false);
    for p in [0, 1, 4, 5, 8, 9] {
        r.pad(p);
    }
    r.idle(900);
    r.app.on_exit();
    let saved = files::load_from(&dir).unwrap_or_else(Progress::new);
    assert_eq!(saved.unlocked, 1, "free play counts nothing and unlocks nothing");
}

#[test]
fn a_new_level_shows_a_banner_and_is_saved_at_once() {
    let dir = tmp("banner");
    let mut r = Rig::at(dir.clone());
    let mut p = Progress::new();
    p.unlocked = 2;
    r.app.sh.store_progress(&p);
    r.eng.pool.progress = p;
    r.idle(5);
    assert!(r.app.banner.is_some(), "the new level is announced");
    assert!(r.app.banner.as_ref().unwrap().0.contains("REEF"));
    assert_eq!(files::load_from(&dir).unwrap().unlocked, 2, "and kept");
}

#[test]
fn the_picture_is_full_size_and_alive() {
    let mut r = Rig::new("pic");
    r.pad(5);
    r.pad(6);
    r.idle(60);
    let a = r.app.paint();
    assert_eq!(a.len(), 720 * 432 * 4);
    assert!(a.chunks(4).all(|p| p[3] == 255));
    r.idle(10);
    let b = r.app.paint();
    assert_ne!(a, b, "the water moves");
    // a creature is a soft light: no pixel next to another jumps by more than a hard edge would
    let (hx, hy) = pad_home(5);
    let (cx, cy) = (POOL.0 as f32 + hx * POOL.2 as f32, POOL.1 as f32 + hy * POOL.2 as f32);
    let at = |x: i32, y: i32| b[((y * 720 + x) * 4) as usize + 1] as i32;
    let mut worst = 0;
    for dx in -40..40 {
        let x = cx as i32 + dx;
        worst = worst.max((at(x + 1, cy as i32) - at(x, cy as i32)).abs());
    }
    assert!(worst < 40, "no hard edge across a creature: {worst}");
}

#[test]
fn touch_targets_are_big_enough_and_a_tap_does_something() {
    for h in hits() {
        assert!(h.w >= 48.0 && h.h >= 48.0, "{:?}", h);
    }
    let mut r = Rig::new("touch");
    let (hx, hy) = pad_home(10);
    r.app.pointer(POOL.0 as f32 + hx * POOL.2 as f32, POOL.1 as f32 + hy * POOL.2 as f32);
    r.idle(10);
    assert_eq!(r.app.view.awake, 1);
    assert!(r.app.view.c[10].alive, "a tap on the pool wakes the pad's creature");
    r.app.pointer(ROW_X as f32 + 20.0, ROW_Y as f32 + 3.0 * ROW_H as f32 + 10.0);
    assert_eq!(r.app.focus, 3);
    let m = r.app.value(Row::Mood);
    r.app.pointer(ROW_X as f32 + ROW_W as f32 - 20.0, ROW_Y as f32 + 3.0 * ROW_H as f32 + 10.0);
    assert_ne!(r.app.value(Row::Mood), m);
}

#[test]
fn the_words_on_the_screen_are_not_knob_words() {
    let a = TidepoolApp::bare(tmp("words"));
    let mut all = a.hint();
    for r in ROWS {
        all.push_str(a.label(r));
        all.push_str(&a.value(r));
    }
    for h in 0..4 {
        let mut b = TidepoolApp::bare(tmp(&format!("words{h}")));
        b.view.awake = h;
        all.push_str(&b.hint_line());
    }
    let low = all.to_lowercase();
    assert!(!low.contains("knob") && !low.contains("k1") && !low.contains("k2"), "{all}");
    assert!(a.slint_rows().len() <= 8);
}

#[test]
fn the_hint_line_says_what_to_do_next() {
    let mut r = Rig::new("hint");
    assert_eq!(r.app.hint_line(), "PRESS A PAD TO WAKE A CREATURE");
    r.pad(0);
    r.idle(20);
    assert!(r.app.hint_line().contains("ANOTHER PAD"));
    r.pad(15);
    r.idle(20);
    assert!(r.app.hint_line().contains("STICK") || r.app.hint_line().contains("KEEP"));
}

#[test]
fn the_stick_moves_creatures_and_a_click_calms_the_pool() {
    let mut r = Rig::new("stick");
    r.pad(5);
    r.idle(30);
    let x0 = r.app.view.c[5].x;
    let mut i = Input::default();
    i.stick = [1.0, 0.0];
    for _ in 0..120 {
        r.frame(&i);
    }
    assert!(r.app.view.c[5].x > x0 + 0.05, "the current pushes right: {} -> {}", x0, r.app.view.c[5].x);
    let mut c = Input::default();
    c.stick_click = true;
    r.frame(&c);
    r.idle(10);
    assert_eq!(r.app.view.awake, 0);
}

#[test]
fn the_audio_processor_adds_to_the_buffer_and_stays_finite() {
    use crate::audio::AudioProcessor;
    let mut app = TidepoolApp::bare(tmp("proc"));
    let sh = Arc::clone(&app.sh);
    let w = Wiring {
        sh: Arc::clone(&sh),
        mix_level: Arc::new(crate::util::AtomicF32::new(1.0)),
        ext_mix_level: Arc::new(crate::util::AtomicF32::new(0.0)),
        bus_mix: Arc::new(Mutex::new(Vec::new())),
        jack: [Arc::new(crate::util::AtomicF32::new(0.0)), Arc::new(crate::util::AtomicF32::new(0.0))],
    };
    let mut p = TidepoolProcessor::new(w);
    let mut buf = vec![0.0f32; 1024 * 2];
    p.process(&mut buf, 2, 48_000.0);
    assert!(buf.iter().all(|v| *v == 0.0), "silent at open");
    app.press_pad(3);
    app.press_pad(7);
    let mut peak = 0.0f32;
    for _ in 0..200 {
        buf.iter_mut().for_each(|v| *v = 0.0);
        p.process(&mut buf, 2, 48_000.0);
        assert!(buf.iter().all(|v| v.is_finite()));
        peak = peak.max(buf.iter().fold(0.0, |m, v| m.max(v.abs())));
    }
    assert!(peak > 0.01 && peak <= 1.0, "{peak}");
    // an odd sample rate and a mono buffer are fine too
    let mut mono = vec![0.0f32; 480];
    p.process(&mut mono, 1, 44_100.0);
    assert!(mono.iter().all(|v| v.is_finite()));
}

#[test]
fn play_and_stop_are_the_shells_transport_and_a_play_starts_the_pool() {
    let mut r = Rig::new("transport");
    assert_eq!(r.app.running(), Some(false));
    assert_eq!(r.app.transport_action(), Some("PLAY"));
    assert!(!r.app.self_running(), "an empty pool does not play by itself");
    r.app.toggle_running();
    assert!(r.app.self_running(), "PLAY has started it, even before the first frame");
    r.idle(120);
    assert_eq!(r.app.running(), Some(true));
    assert_eq!(r.app.transport_action(), Some("STOP"));
    assert!(r.app.view.awake >= 2 && r.peak > 0.01, "a pair of creatures and sound");
    r.app.on_exit();
    r.peak = 0.0;
    r.idle(120);
    assert!(r.peak > 0.005, "and it plays on after it is left");
    r.app.toggle_running();
    r.idle(60);
    r.peak = 0.0;
    r.idle(120);
    assert_eq!(r.peak, 0.0, "STOP ends it for good");
    assert_eq!(r.app.running(), Some(false));
}

#[test]
fn up_moves_the_focus_up_a_row() {
    let mut r = Rig::new("nav-up");
    let mut down = Input::default();
    down.navigation_steps = 1;
    r.frame(&down);
    r.frame(&down);
    assert_eq!(r.app.focus, 2);
    let mut up = Input::default();
    up.navigation_steps = -1;
    r.frame(&up);
    assert_eq!(r.app.focus, 1, "Up is the row before");
}
