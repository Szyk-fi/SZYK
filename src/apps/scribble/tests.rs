//! Scribble's tests: the app with its own stand-in platter and a real engine on its link, a tick of the screen and
//! the audio of that tick, turn about. Nothing is heard here: the tests count cycles, measure levels and places.

use super::engine::{Engine, CHUNK};
use super::modes::{polar, CX, CY, DOT_R};
use super::*;
use crate::apps::studio::tests::alloc_guard;

/// Audio frames to one tick of the screen.
pub const TICK_FRAMES: usize = 1600;

pub struct Rig {
    pub app: ScribbleApp,
    pub eng: Box<Engine>,
    /// Everything played since the last `take`.
    pub out: Vec<f32>,
    pub input: Input,
    /// What the app hears from another app: nothing, a tone of this many hertz, or noise.
    pub src: Src,
    src_at: u64,
    pub note_out: NoteOut,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Src {
    None,
    Tone(f32),
    Noise,
    /// A tone that rises from 200 Hz by 300 Hz a second, starting again every four seconds.
    Sweep,
}

impl Rig {
    pub fn new() -> Rig {
        let mut app = ScribbleApp::bare(Arc::new(Clock::new()));
        let note_out = app.note_out.take().expect("a bare app keeps its note output for the test");
        Rig { app, eng: Engine::new(48_000.0), out: Vec::new(), input: Input::default(), src: Src::None, src_at: 0, note_out }
    }
    /// A rig with sound `name` on the platter.
    pub fn with(name: &str) -> Rig {
        let mut r = Rig::new();
        assert!(r.app.lib.pick_by_name(name, &r.app.sh), "{name} is a built-in sound");
        r.run(2);
        r.out.clear();
        r
    }
    pub fn audio(&mut self, frames: usize) {
        let sh = Arc::clone(&self.app.sh);
        self.eng.begin(&sh, self.app.own.reading());
        let (mut l, mut r) = ([0.0f32; CHUNK], [0.0f32; CHUNK]);
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(CHUNK);
            let snap = self.app.transport.snap();
            let mut src = [0.0f32; CHUNK];
            for v in src[..n].iter_mut() {
                *v = match self.src {
                    Src::None => 0.0,
                    Src::Tone(hz) => (std::f64::consts::TAU * hz as f64 * self.src_at as f64 / 48_000.0).sin() as f32 * 0.5,
                    Src::Sweep => {
                        let t = (self.src_at % 192_000) as f64 / 48_000.0;
                        (std::f64::consts::TAU * (200.0 * t + 150.0 * t * t)).sin() as f32 * 0.5
                    }
                    Src::Noise => {
                        let mut h = self.src_at.wrapping_mul(0x9E37_79B9_7F4A_7C15);
                        h ^= h >> 29;
                        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
                        ((h >> 40) as f32 / (1u64 << 24) as f32) - 0.5
                    }
                };
                self.src_at += 1;
            }
            let src_n = if self.src == Src::None { 0 } else { n };
            self.eng.run(&sh, &snap, &src[..src_n], &mut self.note_out, &mut l[..n], &mut r[..n]);
            self.app.transport.end_block(n, 48_000.0);
            self.out.extend_from_slice(&l[..n]);
            done += n;
        }
    }
    pub fn run(&mut self, ticks: usize) {
        for _ in 0..ticks {
            let i = self.input;
            self.app.tick(&i);
            self.audio(TICK_FRAMES);
        }
    }
    pub fn seconds(&mut self, s: f32) {
        self.run((s * 30.0).round() as usize);
    }
    pub fn take(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.out)
    }
    /// A press and release of pad `pad` (0..16).
    pub fn tap(&mut self, pad: usize) {
        self.input.grid[pad] = true;
        self.run(1);
        self.input.grid[pad] = false;
        self.run(1);
    }
    /// A finger down at (x, y), held one tick and lifted.
    pub fn touch(&mut self, x: f32, y: f32) {
        self.app.pointer(x, y);
        self.run(1);
        self.app.pointer(-1.0, -1.0);
        self.run(1);
    }
    pub fn touch_hit(&mut self, id: HitId) {
        let segs = self.app.panel().seg.len();
        let rows = self.app.sheet().len().min(12);
        let h = hits(self.app.menu, rows, MODES, segs).into_iter().find(|h| h.id == id).unwrap_or_else(|| panic!("{id:?} is on the screen"));
        self.touch(h.x as f32 + h.w as f32 / 2.0, h.y as f32 + h.h as f32 / 2.0);
    }
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}
pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}
/// Upward zero crossings: the cycles of a tone.
pub fn cycles(x: &[f32]) -> usize {
    x.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count()
}
pub fn max_step(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()))
}

// ---------------------------------------------------------------------------------------------- the app's frame

#[test]
fn it_is_silent_when_it_opens_and_the_motor_is_off() {
    let mut r = Rig::new();
    r.seconds(1.0);
    assert_eq!(peak(&r.out), 0.0, "nothing sounds until the platter turns or a pad is pressed");
    assert!(!r.app.transport.running());
    let m = r.app.platter().expect("the app uses the platter");
    assert_eq!(m.rpm, 0.0, "the motor holds no speed");
    assert_eq!(r.app.reading.velocity, 0.0);
}

#[test]
fn every_setting_has_a_default_inside_its_range_and_a_row() {
    let app = ScribbleApp::bare(Arc::new(Clock::new()));
    for (i, d) in DEFS.iter().enumerate() {
        assert!(d.min <= d.default && d.default <= d.max && d.step >= 1, "{}", d.label);
        assert!(!app.show(i).is_empty());
        if let Some(m) = mode_of(i) {
            assert!(d.label.starts_with(&MODE_NAMES[m as usize][..1]), "{} is named after its mode", d.label);
        }
    }
    let rows = app.slint_rows();
    assert_eq!(rows.len(), NP + 3);
    assert_eq!(rows[0].0, "Plays", "a note source lists Plays first");
    assert_eq!(rows.len(), app.slint_row_shapes().len());
    assert_eq!(MODE_NAMES.len(), app.modes.len(), "every mode in the list is built");
    // the sheet of each mode holds the shared rows and its own, and no other mode's
    for m in 0..MODES {
        let mut a = ScribbleApp::bare(Arc::new(Clock::new()));
        a.set_mode(m);
        for r in a.sheet() {
            if let Row::P(i) = r {
                assert!(mode_of(i).is_none() || mode_of(i) == Some(m as i32));
            }
        }
    }
}

#[test]
fn every_target_is_48_px_or_more_inside_the_picture_and_none_overlap() {
    for menu in [false, true] {
        for modes in 1..=12 {
            for segs in 2..=4 {
                let hs = hits(menu, 12, modes, segs);
                for (i, a) in hs.iter().enumerate() {
                    assert!(a.w >= 48 && a.h >= 48, "{:?} is {} x {}", a.id, a.w, a.h);
                    assert!(a.x >= 0 && a.y >= 0 && a.x + a.w <= W && a.y + a.h <= H, "{:?} is inside the picture", a.id);
                    for b in &hs[i + 1..] {
                        assert!(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y, "{:?} overlaps {:?}", a.id, b.id);
                    }
                }
            }
        }
    }
}

#[test]
fn a_rail_of_any_number_of_modes_reaches_every_mode() {
    for modes in 1..=12 {
        let pages = rail_pages(modes);
        let mut seen = vec![false; modes];
        for p in 0..pages {
            for s in 0..RAIL_SLOTS {
                if let Some(m) = rail_mode(modes, p, s) {
                    assert!(!seen[m], "mode {m} is on the rail once");
                    seen[m] = true;
                    assert_eq!(rail_page_of(modes, m), p);
                }
            }
        }
        assert!(seen.iter().all(|s| *s), "{modes} modes: all on the rail");
        assert_eq!(pages > 1, modes > RAIL_SLOTS, "MORE appears only when it is needed");
        if pages > 1 {
            assert_eq!(rail_mode(modes, 0, RAIL_SLOTS - 1), None, "the seventh place is MORE");
        }
    }
    assert_eq!(rail_pages(12), 2, "twelve modes are two pages of six");
}

#[test]
fn the_picture_is_the_whole_screen_and_the_dot_turns_with_the_platter() {
    let mut r = Rig::new();
    r.run(2);
    let px = r.app.paint();
    assert_eq!(px.len(), (W * H * 4) as usize);
    let at = |px: &[u8], x: f32, y: f32| {
        let i = ((y as i32 * W + x as i32) * 4) as usize;
        (px[i] as u32) << 16 | (px[i + 1] as u32) << 8 | px[i + 2] as u32
    };
    let (x, y) = polar(DOT_R, 0.0);
    assert_eq!(at(&px, x, y), accent(), "the dot is at the top while the platter is at 0");
    // a quarter turn by hand
    r.app.sim.grab();
    r.app.sim.turn(std::f64::consts::FRAC_PI_2, 0.3);
    r.seconds(0.6);
    let px = r.app.paint();
    let (x1, y1) = polar(DOT_R, std::f32::consts::FRAC_PI_2);
    assert_eq!(at(&px, x1, y1), accent(), "a quarter turn of the platter is a quarter turn of the dot");
    assert_ne!(at(&px, x, y), accent());
    assert_eq!(at(&px, 2.0, 2.0), 0, "the ground is black");
    assert!((x1 - CX - DOT_R).abs() < 0.01 && (y1 - CY).abs() < 0.01);
    // the sheet paints too
    r.app.menu = true;
    assert_eq!(r.app.paint().len(), px.len());
}

#[test]
fn touch_alone_works_every_control_of_the_frame() {
    let mut r = Rig::new();
    r.run(1);
    r.touch_hit(HitId::Play);
    assert!(r.app.transport.running(), "the ring starts the motor");
    r.touch_hit(HitId::Play);
    assert!(!r.app.transport.running());
    r.touch_hit(HitId::Seg(1));
    assert_eq!(r.app.sh.get(S_SPEED), 1, "a touch on a segment chooses it");
    let before = r.app.lib.index;
    r.touch_hit(HitId::FootNext);
    assert_eq!(r.app.lib.index, before + 1, "the right chevron is the next sound");
    r.touch_hit(HitId::FootPrev);
    assert_eq!(r.app.lib.index, before);
    r.touch_hit(HitId::Word(0));
    assert!(r.app.panel().words_on[0], "a touch on a word turns it on");
    r.touch_hit(HitId::Word(0));
    assert!(!r.app.panel().words_on[0]);
    r.touch_hit(HitId::Menu);
    assert!(r.app.menu);
    // the sheet: a touch on a row takes the focus, a second touch on its right half raises it
    let row = r.app.sheet().iter().position(|x| *x == Row::P(P_LEVEL)).unwrap();
    let (x, y, w, h) = row_rect(row);
    r.touch(x as f32 + w as f32 * 0.75, y as f32 + h as f32 / 2.0);
    assert_eq!(r.app.row(), Row::P(P_LEVEL));
    r.touch(x as f32 + w as f32 * 0.75, y as f32 + h as f32 / 2.0);
    assert_eq!(r.app.sh.get(P_LEVEL), 85);
    r.touch(x as f32 + w as f32 * 0.25, y as f32 + h as f32 / 2.0);
    assert_eq!(r.app.sh.get(P_LEVEL), 80);
    r.touch_hit(HitId::SheetPresets);
    assert!(r.app.take_preset_request());
    r.touch_hit(HitId::Close);
    assert!(!r.app.menu);
}

#[test]
fn a_finger_on_the_discs_picture_turns_the_real_platter() {
    let mut r = Rig::with("TONE");
    // down at three o'clock, round to six o'clock: a quarter turn clockwise
    r.app.pointer(CX + 100.0, CY);
    r.run(1);
    for k in 1..=15 {
        let a = std::f32::consts::FRAC_PI_2 * (1.0 + k as f32 / 15.0);
        let (x, y) = polar(100.0, a);
        r.app.pointer(x, y);
        r.run(1);
    }
    assert!(r.app.sh.touched.load(Relaxed), "a finger on the disc counts as a hand on the platter");
    assert!(r.app.platter().unwrap().hold.is_some(), "the motor is asked to take the platter there");
    r.run(6);
    assert!((r.app.reading.angle - std::f64::consts::FRAC_PI_2).abs() < 0.05, "the platter went a quarter turn: {}", r.app.reading.angle);
    assert!(peak(&r.out) > 0.2, "and the sound was scratched by it");
    r.app.pointer(-1.0, -1.0);
    r.run(2);
    assert!(!r.app.sh.touched.load(Relaxed) && r.app.platter().unwrap().hold.is_none());
    // a touch in the very middle does not spin it
    let a0 = r.app.reading.angle;
    r.touch(CX + 2.0, CY + 1.0);
    r.run(10);
    assert!((r.app.reading.angle - a0).abs() < 0.01);
}

#[test]
fn midi_off_means_the_pads_hands_and_the_disc_do_nothing() {
    let mut r = Rig::with("TONE");
    r.input.performance_off = true;
    r.input.grid[4] = true;
    r.input.hands = [0.9, 0.9];
    r.seconds(0.3);
    r.app.pointer(CX + 100.0, CY);
    r.seconds(0.3);
    assert_eq!(peak(&r.out), 0.0, "no one-shot, no scratch");
    assert_eq!(r.app.sh.hands[0].get(), 0.0);
    assert!(r.app.platter().unwrap().hold.is_none());
}

#[test]
fn the_state_comes_back_from_what_a_patch_keeps() {
    let mut r = Rig::with("BREAK 03");
    r.app.sh.t.set(S_SPEED, 1);
    r.app.sh.t.set(S_PITCH, -35);
    r.app.sh.t.set(P_LEVEL, 55);
    r.app.sh.t.set(P_TORQUE, 12);
    r.app.sh.cues[2].set(0.625);
    r.touch_hit(HitId::Word(1));
    r.touch_hit(HitId::Word(3));
    let saved = r.app.instance_params();
    let mut b = Rig::new();
    b.app.restore_params(&saved);
    b.run(1);
    assert_eq!(b.app.instance_params(), saved);
    assert_eq!(b.app.lib.current.name, "BREAK 03");
    assert_eq!((b.app.sh.get(S_SPEED), b.app.sh.get(S_PITCH), b.app.sh.cues[2].get()), (1, -35, 0.625));
    let p = b.app.panel();
    assert_eq!(p.words_on, [false, true, false, true], "REV and SLIP came back");
    // a sound that is not here says so and keeps what is there
    let mut odd = saved.clone();
    odd.iter_mut().find(|s| s.label == "Sound").unwrap().value = "NOT A SOUND".into();
    let mut c = Rig::new();
    c.app.restore_params(&odd);
    assert_eq!(c.app.lib.current.name, "BREAK 01");
    assert!(c.app.status.contains("IS NOT HERE"));
}

#[test]
fn the_keys_work_the_frame_and_stop_lets_go_of_everything() {
    let mut r = Rig::new();
    r.input.nav_select = true;
    r.run(1);
    r.input.nav_select = false;
    assert!(r.app.transport.running(), "SELECT is play");
    assert_eq!(r.app.running(), Some(true));
    assert_eq!(r.app.transport_action(), Some("STOP"));
    r.input.knob2 = 1;
    r.run(1);
    r.input.knob2 = 0;
    assert_eq!(r.app.lib.index, 1, "right is the next sound");
    r.input.shoulder_press[1] = true;
    r.run(1);
    r.input.shoulder_press[1] = false;
    assert!(r.app.menu, "R1 opens the sheet");
    r.input.navigation_steps = 1;
    r.run(1);
    r.input.navigation_steps = 0;
    assert_eq!(r.app.focus, 1, "down moves the sheet down");
    r.app.on_exit();
    assert!(!r.app.menu);
    r.input.grid[4] = true;
    r.run(2);
    r.app.silence();
    assert!(!r.app.transport.running());
    assert!(!r.app.sh.pads[4].load(Relaxed));
    r.input.grid[4] = false;
    r.seconds(1.5);
    r.take();
    r.seconds(0.5);
    assert_eq!(peak(&r.out), 0.0, "stopped: silent once the platter has come to rest");
}

// ---------------------------------------------------------------------------------------------- SCRATCH

#[test]
fn scratch_the_motor_at_33_plays_the_sound_at_its_own_pitch_and_45_a_third_higher() {
    let mut r = Rig::with("TONE");
    r.app.toggle_play();
    r.seconds(2.0);
    assert!((r.app.reading.rpm() - RPM_33).abs() < 0.1, "{} rpm", r.app.reading.rpm());
    r.take();
    r.seconds(1.0);
    let c = cycles(&r.take());
    assert!((439..=441).contains(&c), "440 Hz in, {c} cycles a second out");
    r.touch_hit(HitId::Seg(1));
    r.seconds(2.0);
    r.take();
    r.seconds(1.0);
    let c = cycles(&r.take());
    assert!((592..=596).contains(&c), "a 33 at 45 is 594 Hz: {c}");
    // the pitch slider: +8 %
    r.touch_hit(HitId::Seg(0));
    r.app.sh.t.set(S_PITCH, 80);
    r.seconds(2.0);
    r.take();
    r.seconds(1.0);
    let c = cycles(&r.take());
    assert!((474..=477).contains(&c), "+8 % is 475 Hz: {c}");
    assert!(r.app.panel().left.contains("PITCH +8.0"), "{}", r.app.panel().left);
    // REV: the same pitch, backwards
    r.app.sh.t.set(S_PITCH, 0);
    r.touch_hit(HitId::Word(1));
    r.seconds(3.0);
    assert!((r.app.reading.rpm() + RPM_33).abs() < 0.1, "REV runs the motor backwards: {}", r.app.reading.rpm());
    assert!(r.app.sh.out.rate.get() < -0.99);
    r.take();
    r.seconds(1.0);
    let c = cycles(&r.take());
    assert!((439..=441).contains(&c), "{c}");
}

#[test]
fn scratch_the_sound_follows_the_hand_both_ways_and_is_silent_at_rest() {
    let mut r = Rig::with("TONE");
    // the motor is off; a hand turns the platter one radian forward in half a second: 1 rad is 13751 samples of the
    // sound, 126 cycles of 440 Hz
    r.app.sim.grab();
    r.app.sim.turn(1.0, 0.5);
    r.seconds(0.8);
    let fwd = r.take();
    let c = cycles(&fwd);
    let pos = r.app.sh.out.pos.get();
    assert!((pos - 13_751.0 / 48_000.0).abs() < 0.002, "the sound is one radian in: {pos} (platter at {} rad, {c} cycles)", r.app.reading.angle);
    assert!((124..=128).contains(&c), "one radian forward is 126 cycles: {c}");
    assert!(peak(&fwd) > 0.4);
    r.seconds(0.5);
    r.take();
    r.seconds(0.3);
    assert!(peak(&r.out) < 1e-4, "held still it is silent: {}", peak(&r.out));
    r.take();
    r.app.sim.turn(-1.0, 0.25);
    r.seconds(0.6);
    let back = r.take();
    let c = cycles(&back);
    assert!((124..=128).contains(&c), "and one radian back is the same 126, twice as fast: {c}");
    let pos = r.app.sh.out.pos.get();
    assert!(pos < 0.002 || pos > 0.998, "back where it began: {pos}");
    assert!(r.app.sh.out.rate.get().abs() < 0.01);
}

#[test]
fn scratch_a_change_of_direction_makes_no_click() {
    let mut r = Rig::with("TONE");
    r.app.toggle_play();
    r.seconds(1.5);
    r.take();
    r.app.sim.grab();
    for k in 0..12 {
        r.app.sim.turn(if k % 2 == 0 { -0.6 } else { 0.6 }, 0.12);
        r.seconds(0.15);
    }
    r.app.sim.release();
    r.seconds(1.0);
    let x = r.take();
    assert!(peak(&x) > 0.3, "it was scratched");
    // a 440 Hz tone of 0.5 at the platter's fastest here (about 2 x) steps 0.06 a sample; a click is 0.3 or more
    assert!(max_step(&x) < 0.15, "largest step between two samples: {}", max_step(&x));
    assert!(peak(&x) <= 0.55, "and nothing is louder than the sound itself: {}", peak(&x));
}

#[test]
fn scratch_cue_points_are_set_jumped_to_set_anew_and_emptied() {
    let mut r = Rig::with("TONE");
    r.app.toggle_play();
    r.seconds(0.9);
    assert!(r.app.panel().tiles[0].dot.is_some() && r.app.panel().tiles[1].dot.is_none(), "cue 1 is the start; the others are not set");
    let here = r.app.sh.out.pos.get();
    r.tap(1);
    let cue = r.app.sh.cues[1].get();
    assert!((cue - here).abs() < 0.07 && r.app.panel().tiles[1].dot == Some(CUE_RGB[1]), "a pad with no cue sets it where the sound is");
    assert!(r.app.status.contains("CUE 2 SET"));
    r.seconds(0.3);
    r.take();
    r.tap(1);
    let now = r.app.sh.out.pos.get();
    let ahead = (now - cue).rem_euclid(1.0);
    assert!(ahead < 0.08, "the pad jumps back to its cue: cue {cue}, now {now}");
    let x = r.take();
    assert!(max_step(&x) < 0.08, "the jump is a crossfade, not a click: {}", max_step(&x));
    assert!(rms(&x) > 0.25, "and the sound does not drop out");
    // the first pad goes to the start
    r.tap(0);
    assert!(r.app.sh.out.pos.get() < 0.08);
    // L1 + pad sets it anew
    r.seconds(1.2);
    r.input.shoulders[0] = true;
    r.tap(1);
    r.input.shoulders[0] = false;
    assert!((r.app.sh.cues[1].get() - cue).abs() > 0.05, "moved");
    // holding the pad empties it
    r.input.grid[1] = true;
    r.seconds(0.8);
    r.input.grid[1] = false;
    r.run(1);
    assert!(r.app.sh.cues[1].get() < 0.0 && r.app.panel().tiles[1].dot.is_none());
    // by touch alone: a touch sets, a touch jumps
    r.touch_hit(HitId::Tile(2));
    assert!(r.app.sh.cues[2].get() >= 0.0);
    // a new sound has no cues but its start
    r.touch_hit(HitId::FootNext);
    assert!(r.app.sh.cues[2].get() < 0.0 && r.app.sh.cues[0].get() == 0.0);
}

#[test]
fn scratch_the_one_shots_play_straight_and_die_away() {
    let mut r = Rig::new();
    r.run(2);
    for pad in 4..8 {
        r.input.grid[pad] = true;
        r.run(1);
        r.input.grid[pad] = false;
        r.seconds(0.2);
        assert!(peak(&r.take()) > 0.1, "pad {pad} plays with the platter at rest");
    }
    r.seconds(2.5);
    r.take();
    r.seconds(0.2);
    assert_eq!(peak(&r.out), 0.0, "and it ends");
    let names: Vec<String> = r.app.panel().tiles[4..].iter().map(|t| t.text.clone()).collect();
    assert_eq!(names, ["KICK", "SNARE", "STAB", "AH"]);
    // their level is a setting
    r.app.sh.t.set(S_SHOTS, 0);
    r.tap(4);
    r.seconds(0.2);
    assert_eq!(peak(&r.out), 0.0);
}

#[test]
fn scratch_cut_and_the_left_hand_close_the_platters_sound_and_not_the_one_shots() {
    let mut r = Rig::with("TONE");
    r.app.toggle_play();
    r.seconds(1.5);
    r.take();
    r.seconds(0.3);
    let open = rms(&r.take());
    assert!(open > 0.3);
    r.tap(8);
    assert!(r.app.sh.cut.load(Relaxed), "the first pad of the third row is CUT");
    r.seconds(0.2);
    r.take();
    r.seconds(0.2);
    assert!(rms(&r.take()) < 1e-4, "CUT is silence");
    r.tap(4);
    r.seconds(0.1);
    assert!(peak(&r.take()) > 0.1, "a one-shot is still heard");
    r.tap(8);
    r.seconds(1.5);
    r.take();
    // the hand: half way is open on SHARP, three quarters is shut
    for (hand, want) in [(0.0, 1.0), (0.45, 1.0), (0.625, 0.5), (0.8, 0.0)] {
        r.input.hands[0] = hand;
        r.seconds(0.2);
        r.take();
        r.seconds(0.2);
        let got = rms(&r.take()) / open;
        assert!((got - want).abs() < 0.05, "hand at {hand}: {got} of the sound, wanted {want}");
    }
    assert_eq!((fader(0, 0.0), fader(0, 1.0), fader(2, 0.49), fader(2, 0.5)), (1.0, fader(0, 1.0), 1.0, 0.0));
    assert!(fader(0, 1.0) < 1e-6 && (fader(0, 0.5) - 0.7071).abs() < 1e-3, "SMOOTH is an equal-power fade");
}

#[test]
fn scratch_slip_goes_to_where_the_sound_would_have_been() {
    let run = |slip: bool, hold: bool| {
        let mut r = Rig::with("BREAK 01");
        // a strong motor, so the platter is back at speed almost at once and what is measured is SLIP
        r.app.sh.t.set(P_TORQUE, 50);
        if slip {
            r.touch_hit(HitId::Word(3));
        }
        r.app.toggle_play();
        r.seconds(1.5);
        if hold {
            r.app.sim.grab();
            r.app.sim.turn(-0.8, 0.2);
        }
        r.seconds(0.5);
        r.app.sim.release();
        r.take();
        r.seconds(1.5);
        (r.app.sh.out.pos.get(), max_step(&r.out))
    };
    let (free, _) = run(false, false);
    let (slipped, step) = run(true, true);
    let (held, _) = run(false, true);
    let d = |a: f32, b: f32| ((a - b + 0.5).rem_euclid(1.0) - 0.5).abs();
    // while the platter picks its speed up again it loses a little more; the place is the one it would have had
    assert!(d(free, slipped) < 0.012, "with SLIP the sound is where it would have been: {free} against {slipped}");
    assert!(d(free, held) > 0.08, "without it the sound is behind by what the hand held back: {free} against {held}");
    assert!(step.is_finite());
}

#[test]
fn scratch_brake_lets_it_run_down_slowly_and_stop_brings_it_to_rest_quickly() {
    let mut r = Rig::with("TONE");
    r.app.toggle_play();
    r.seconds(1.5);
    r.touch_hit(HitId::Word(2));
    r.seconds(0.5);
    let v = r.app.reading.rpm();
    assert!(v > 12.0 && v < 30.0, "half a second into BRAKE it is still falling: {v} rpm");
    r.seconds(8.0);
    assert!(r.app.reading.rpm().abs() < 0.5);
    r.touch_hit(HitId::Word(2));
    r.seconds(1.0);
    assert!((r.app.reading.rpm() - RPM_33).abs() < 0.5, "BRAKE off: back to speed");
    r.app.toggle_play();
    r.seconds(1.2);
    assert!(r.app.reading.rpm().abs() < 1.0, "STOP is quick, the SL-1200's second: {}", r.app.reading.rpm());
    // FREE: no motor at all, a flick coasts (a light real disc stops in a tenth of a second, so on the old model)
    r.touch_hit(HitId::Seg(2));
    old_feel(&mut r);
    r.app.toggle_play();
    r.app.sim.flick(6.0);
    r.seconds(1.0);
    assert!(r.app.reading.velocity > 3.0 && r.app.platter().unwrap().rpm == 0.0, "FREE: it coasts with the motor off");
}

#[test]
fn scratch_the_torque_row_is_how_hard_the_motor_pulls() {
    let spin_up = |percent: i32| {
        let mut r = Rig::with("TONE");
        r.app.sh.t.set(P_TORQUE, percent);
        r.app.toggle_play();
        let mut ticks = 0;
        while r.app.reading.rpm() < 30.0 && ticks < 200 {
            r.run(1);
            ticks += 1;
        }
        (ticks, r.app.platter().unwrap().torque)
    };
    let (slow, t3) = spin_up(3);
    let (fast, t50) = spin_up(50);
    assert!((t3 - 0.24).abs() < 0.001 && (t50 - 4.0).abs() < 0.001);
    // the start is the SL-1200's 0.7 s whatever the torque: the torque row is how hard the motor can push the disc
    // (against a hand, and for the clutch), not how fast the platter is allowed to start
    assert!((19..=24).contains(&slow), "3 % starts it in the Technics' 0.7 s: {slow} ticks");
    assert!((19..=24).contains(&fast), "and so does 50 %: {fast} ticks");
}

#[test]
fn scratch_a_new_sound_arrives_without_the_audio_thread_freeing_the_old_one() {
    let mut r = Rig::with("BREAK 01");
    // a sound of this test's own on the platter (the built-in ones are shared with every other app there is)
    let mine = Arc::new(Sound::new("mine", (0..48_000).map(|i| (i as f32 * 0.05).sin() * 0.4).collect(), 0.0, 0.0));
    r.app.lib.current = Arc::clone(&mine);
    r.app.sh.put_sound(&mine);
    r.app.toggle_play();
    r.seconds(0.5);
    assert!(Arc::strong_count(&mine) >= 3, "the app and the audio thread both hold it");
    // the next sound is asked for; no audio has run yet
    r.app.step_sound(1);
    assert_eq!(r.app.lib.current.name, "BREAK 02");
    assert_eq!(Arc::strong_count(&mine), 3, "the screen thread keeps the old one while the audio thread is still reading it");
    r.seconds(0.2);
    assert_eq!(r.app.sh.sound_ack.load(Relaxed), r.app.sh.sound_gen.load(Relaxed), "the audio thread took the new one");
    assert_eq!(Arc::strong_count(&mine), 1, "and now only this test holds the old one: the screen thread let it go last");
    assert!(r.app.panel().sub.contains("100 BPM"));
    assert!(rms(&r.out) > 0.02);
}

#[test]
fn the_engine_never_allocates() {
    let mut r = Rig::with("BREAK 01");
    r.app.toggle_play();
    r.seconds(0.5);
    let sh = Arc::clone(&r.app.sh);
    let own = Arc::clone(&r.app.own);
    let snap = r.app.transport.snap();
    let mut sim = r.app.sim;
    let (mut l, mut rr) = ([0.0f32; CHUNK], [0.0f32; CHUNK]);
    let src: Vec<f32> = (0..256).map(|i| (i as f32 * 0.1).sin() * 0.4).collect();
    let eng = &mut r.eng;
    let note_out = &mut r.note_out;
    let ((), n) = alloc_guard::count(|| {
        for block in 0..2500 {
            // the platter turns, is held, is thrown back; pads, cues, cut, the hand, a mode change asked for
            match block {
                100 => sim.grab(),
                150 => sim.turn(-3.0, 0.2),
                300 => sim.release(),
                320 => sh.jump_to_cue(0),
                340 => sh.press(4, true),
                360 => sh.cut.store(true, Relaxed),
                380 => sh.cut.store(false, Relaxed),
                400 => sh.hands[0].set(0.7),
                420 => sh.slip.store(true, Relaxed),
                440 => {
                    sh.panic.fetch_add(1, Relaxed);
                }
                // REEL: the same platter on the tape, a stutter, a step back, LIVE
                460 => sh.t.set(P_MODE, M_REEL),
                480 => sim.grab(),
                500 => sim.release(),
                520 => sh.press(1, true),
                540 => sh.press(1, false),
                550 => sh.press(6, true),
                570 => {
                    sh.reel_live.fetch_add(1, Relaxed);
                }
                // CRANK and BOW: the platter turned by hand, pads, a note under the bow
                600 => sh.t.set(P_MODE, M_CRANK),
                620 => sim.turn(9.0, 1.0),
                640 => sh.press(2, true),
                800 => sh.t.set(P_MODE, M_BOW),
                820 => sh.bow_note.store(45, Relaxed),
                830 => sim.turn(9.0, 1.0),
                900 => sh.t.set(B_BODY, 1),
                960 => sh.t.set(B_BODY, 2),
                1000 => sh.bow_note.store(-1, Relaxed),
                // GRAIN: a cloud under the hand, a spot, the words
                1010 => sh.t.set(P_MODE, M_GRAIN),
                1020 => sim.turn(2.0, 0.5),
                1040 => sh.spots[2].set(0.4),
                1050 => sh.grain_spot.store(2, Relaxed),
                1070 => sh.grain_oct.store(true, Relaxed),
                1080 => sh.grain_wide.store(true, Relaxed),
                // STEP: notes on steps, turned by hand, a pad
                1300 => sh.t.set(P_MODE, M_STEP),
                1310 => sh.step_cells[1].store(0b101, Relaxed),
                1320 => sim.turn(3.0, 1.0),
                1400 => sh.press(3, true),
                // JUGGLE: the held deck turned, a switch, a cue, both decks back to the start
                1500 => sh.t.set(P_MODE, M_JUGGLE),
                1520 => sim.turn(-2.0, 0.5),
                1540 => {
                    sh.jug_switch.fetch_add(1, Relaxed);
                }
                1560 => sh.jug_jump.store(1 << 8, Relaxed),
                // FLIP: the dig, two chops played, one tuned, CHOKE
                1700 => sh.t.set(P_MODE, M_FLIP),
                1710 => sim.turn(2.0, 0.5),
                1720 => {
                    sh.flip_pins[0].set(0.1);
                    sh.flip_pins[1].set(0.4);
                }
                1730 => {
                    sh.flip_fire[0].fetch_add(1, Relaxed);
                }
                1740 => sh.flip_pitch[0].store(5, Relaxed),
                1760 => {
                    sh.flip_fire[1].fetch_add(1, Relaxed);
                }
                1780 => sh.flip_choke.store(true, Relaxed),
                // ROLL: two pads rolling while the platter is turned through the rates, the hand, a faster rate
                1900 => {
                    sh.t.set(P_MODE, M_ROLL);
                    sh.press(0, false);
                    sh.press(2, false);
                    sh.press(3, false);
                    sh.press(4, false);
                }
                1910 => sh.press(2, true),
                1920 => sh.press(0, true),
                1930 => sim.turn(3.0, 0.5),
                1950 => sh.t.set(RO_RATE, 6),
                1990 => sh.hands[0].set(0.5),
                2050 => sh.press(2, false),
                // RISER: wound by hand with everything in, a drop, an impact, wound again
                2100 => {
                    sh.press(0, false);
                    sh.riser_zero.store(sim.reading().angle.to_bits(), Relaxed);
                    sh.t.set(P_MODE, M_RISER);
                }
                2110 => sim.turn(12.0, 0.5),
                2200 => sh.riser_arm.store(true, Relaxed),
                // PHASE: both copies running, the second moved by hand, DOUBLE, a pad
                2300 => {
                    sh.phase_zero.store(sim.reading().angle.to_bits(), Relaxed);
                    sh.t.set(P_MODE, M_PHASE);
                }
                2320 => sim.turn(2.0, 0.5),
                2380 => sh.t.set(PH_SPEED, 2),
                2420 => sh.press(1, true),
                2450 => sh.t.set(PH_SRC, 1),
                2230 => {
                    sh.riser_hit.fetch_add(1, Relaxed);
                }
                2250 => {
                    sh.riser_rewind.fetch_add(1, Relaxed);
                }
                1800 => {
                    sh.flip_fire[0].fetch_add(1, Relaxed);
                }
                1580 => {
                    sh.jug_reset.fetch_add(1, Relaxed);
                }
                _ => {}
            }
            sim.advance(256.0 / 48_000.0);
            own.publish(sim.reading());
            eng.begin(&sh, own.reading());
            eng.run(&sh, &snap, &src[..256], note_out, &mut l[..256], &mut rr[..256]);
        }
    });
    assert_eq!(n, 0, "the engine made {n} allocator calls");
}

/// `PORTAMAX_WRITE_SCRIBBLE_BANK=1 cargo test --release --lib apps::scribble::tests::the_factory_bank` writes the file.
#[test]
fn the_factory_bank_is_the_table_in_bank_rs_and_every_preset_loads() {
    let norm = |p: usize, v: i32| ((v - DEFS[p].min) as f64 / (DEFS[p].max - DEFS[p].min).max(1) as f64 * 1e6).round() / 1e6;
    let init: serde_json::Map<String, serde_json::Value> = (0..NP).map(|p| (DEFS[p].label.to_string(), serde_json::json!(norm(p, DEFS[p].default)))).collect();
    let presets: Vec<serde_json::Value> = bank::PRESETS
        .iter()
        .map(|(name, cat, ch, purpose, values)| {
            let vals: serde_json::Map<String, serde_json::Value> = values.iter().map(|(p, v)| (DEFS[*p].label.to_string(), serde_json::json!(norm(*p, *v)))).collect();
            serde_json::json!({"name": name, "category": cat, "character": ch, "purpose": purpose, "values": vals})
        })
        .collect();
    let file_bank = serde_json::json!({"app": ID, "categories": bank::CATEGORIES, "init": init, "presets": presets});
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/presets/scribble.json");
    if std::env::var("PORTAMAX_WRITE_SCRIBBLE_BANK").is_ok() {
        std::fs::write(path, serde_json::to_string_pretty(&file_bank).unwrap() + "\n").unwrap();
    }
    let file: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).expect("assets/presets/scribble.json")).unwrap();
    assert_eq!(file, file_bank, "assets/presets/scribble.json is out of date: write it again (see this test's comment)");
    let mut names = std::collections::HashSet::new();
    for (name, cat, _, purpose, values) in bank::PRESETS {
        assert!(names.insert(*name) && bank::CATEGORIES.contains(cat) && purpose.len() > 20, "{name}");
        let mut r = Rig::new();
        let saved: Vec<Param> = values.iter().map(|(p, v)| Param { label: DEFS[*p].label.into(), value: String::new(), norm: Some(norm(*p, *v) as f32) }).collect();
        r.app.restore_params(&saved);
        for (p, v) in values.iter() {
            assert!((DEFS[*p].min..=DEFS[*p].max).contains(v) && r.app.sh.get(*p) == *v, "{name}: {} = {v}", DEFS[*p].label);
        }
        r.seconds(0.5);
        assert_eq!(peak(&r.out), 0.0, "{name} is silent until it is played");
    }
}

// ---------------------------------------------------------------------------------------------- REEL

fn reel(src: Src) -> Rig {
    let mut r = Rig::new();
    r.app.set_mode(M_REEL as usize);
    r.src = src;
    r.run(3);
    r.out.clear();
    r
}
/// A test of what a mode does with a platter that keeps its momentum (a flick, a throw) runs on the old light model:
/// the Technics feel (the default) brings a thrown disc back to speed in a tick or two, which is the point of it.
fn old_feel(r: &mut Rig) {
    r.app.sim.set_params(crate::platter::ModelParams::sim_estimate());
}
fn behind(r: &Rig) -> f32 {
    r.app.sh.out.reel_behind.get()
}

#[test]
fn reel_with_the_motor_off_the_sound_passes_through_untouched() {
    let mut r = reel(Src::Tone(440.0));
    r.seconds(0.5);
    let x = r.take();
    let worst = x.iter().enumerate().fold(0.0f32, |m, (j, v)| m.max((v - (std::f64::consts::TAU * 440.0 * (4800 + j) as f64 / 48_000.0).sin() as f32 * 0.5).abs()));
    assert!(worst < 1e-3, "sample for sample what came in: off by {worst}");
    assert!(r.app.panel().left.contains("PASSES THROUGH"));
    r.tap(0);
    assert!(r.app.status.contains("START THE MOTOR"), "a pad with the motor off says why nothing happens");
}

#[test]
fn reel_left_alone_at_33_it_is_the_sound_as_it_arrives() {
    let mut r = reel(Src::Tone(440.0));
    r.app.toggle_play();
    // while the platter picks up speed the tape is slow; GLIDE then catches up
    r.seconds(6.0);
    assert!(behind(&r) < 0.02, "caught up: {} beats behind", behind(&r));
    r.take();
    r.seconds(1.0);
    let x = r.take();
    assert!((439..=441).contains(&cycles(&x)), "{} cycles a second", cycles(&x));
    assert!((rms(&x) - 0.3535).abs() < 0.01, "at its own level: {}", rms(&x));
    assert!(r.app.panel().words_on[0], "LIVE is lit");
    assert_eq!(r.app.panel().left, "AT THE PRESENT");
}

#[test]
fn reel_a_held_platter_stops_the_sound_with_a_falling_pitch_and_glide_catches_up() {
    let mut r = reel(Src::Tone(440.0));
    r.app.toggle_play();
    r.seconds(6.0);
    r.app.sim.grab();
    r.run(3);
    let rate = r.app.sh.out.rate.get();
    assert!(rate > 0.5 && rate < 0.9, "a tenth of a second into the hold the pitch is falling: {rate}");
    r.seconds(2.5);
    r.take();
    r.seconds(0.3);
    assert!(peak(&r.out) < 0.01, "then it is stopped and silent: {}", peak(&r.out));
    let b = behind(&r);
    assert!(b > 3.5, "and the sound is {b} beats behind");
    r.app.sim.release();
    r.seconds(1.5);
    let rate = r.app.sh.out.rate.get();
    assert!((rate - 1.25).abs() < 0.03, "let go, it plays a quarter faster to catch up: {rate}");
    r.take();
    r.seconds(1.0);
    let c = cycles(&r.take());
    assert!((545..=555).contains(&c), "which is 550 Hz: {c}");
    r.seconds(14.0);
    assert!(behind(&r) < 0.02, "and it catches up: {}", behind(&r));
    r.take();
    r.seconds(1.0);
    let x = r.take();
    assert!((439..=441).contains(&cycles(&x)) && max_step(&x) < 0.04, "back at pitch, with no bump on landing");
    // a faster catch is a setting
    r.app.sh.t.set(R_RATE, 100);
    r.app.sim.grab();
    r.seconds(1.0);
    r.app.sim.release();
    r.seconds(0.3);
    assert!((r.app.sh.out.rate.get() - 2.0).abs() < 0.05, "{}", r.app.sh.out.rate.get());
}

#[test]
fn reel_jump_crosses_to_the_present_and_stay_stays_behind() {
    let mut r = reel(Src::Tone(440.0));
    r.touch_hit(HitId::Seg(1));
    assert_eq!(r.app.sh.get(R_CATCH), 1);
    r.app.toggle_play();
    r.seconds(3.0);
    r.app.sim.grab();
    r.seconds(1.0);
    assert!(behind(&r) > 0.9);
    r.app.sim.release();
    r.take();
    r.seconds(1.0);
    assert!(behind(&r) < 0.02, "JUMP: at the present as soon as the platter is back at speed ({})", behind(&r));
    assert!(max_step(&r.out) < 0.1, "by a crossfade: {}", max_step(&r.out));
    r.touch_hit(HitId::Seg(2));
    r.app.sim.grab();
    r.seconds(1.0);
    r.app.sim.release();
    r.seconds(1.5);
    let b1 = behind(&r);
    r.take();
    r.seconds(3.0);
    let b2 = behind(&r);
    assert!(b1 > 0.95 && (b1 - b2).abs() < 0.05, "STAY: {b1} beats behind, and still {b2}");
    assert!((rms(&r.out) - 0.3535).abs() < 0.02, "what is heard is what was played then");
    // LIVE (the first pad of the third row) goes to the present from anywhere
    r.tap(8);
    r.run(3);
    assert!(behind(&r) < 0.02);
}

#[test]
fn reel_a_throw_backwards_plays_backwards_and_spin_does_it_for_one_beat() {
    let mut r = reel(Src::Tone(440.0));
    old_feel(&mut r);
    r.app.toggle_play();
    r.seconds(6.0);
    r.app.sim.flick(-25.0);
    r.run(2);
    assert!(r.app.sh.out.rate.get() < -1.0, "thrown back, the tape runs backwards: {}", r.app.sh.out.rate.get());
    r.seconds(3.0);
    assert!(r.app.sh.out.rate.get() > 0.9, "and the motor takes it up again");
    assert!(behind(&r) > 4.0, "a long way behind: {}", behind(&r));
    r.tap(8);
    r.run(3);
    assert!(behind(&r) < 0.02, "LIVE brings it back");
    // SPIN: the motor itself throws the platter back for one beat (20 ticks at 92)
    r.tap(10);
    assert_eq!(r.app.platter().unwrap().rpm, -150.0);
    assert!(r.app.panel().words_on[2]);
    r.run(8);
    assert!(r.app.reading.velocity < -5.0 && r.app.sh.out.rate.get() < -1.0, "the platter is going backwards: {}", r.app.reading.velocity);
    r.run(14);
    assert_eq!(r.app.platter().unwrap().rpm, RPM_33, "after a beat the motor runs forwards again");
    r.seconds(2.0);
    assert!(r.app.sh.out.rate.get() > 0.9);
    r.take();
    r.seconds(1.0);
    assert!(peak(&r.out) <= 0.55, "nothing was louder than the sound: {}", peak(&r.out));
}

#[test]
fn reel_a_held_pad_goes_round_a_slice_and_the_second_row_steps_back() {
    let mut r = reel(Src::Sweep);
    r.app.sh.t.set(R_CATCH, 2);
    r.app.toggle_play();
    r.seconds(6.0);
    r.tap(8);
    r.seconds(0.5);
    r.take();
    // half a beat at 92 is 15652 samples
    let lap = (60.0f32 / 92.0 * 48_000.0 * 0.5).round() as usize;
    // the tape's speed is the platter's, which is 33 1/3 to a part in a thousand: the lap is looked for a little
    // either side of half a beat
    let differ = |x: &[f32], from: usize| (lap - 60..=lap + 60).map(|lag| (from..from + 12_000).fold(0.0f32, |m, t| m.max((x[t] - x[t + lag]).abs()))).fold(f32::MAX, f32::min);
    r.seconds(1.0);
    let live = r.take();
    assert!(differ(&live, 2000) > 0.3, "a rising tone is never the same half a beat later");
    r.input.grid[1] = true;
    r.seconds(1.2);
    let held = r.take();
    assert!(differ(&held, 4000) < 0.06, "held, the same half beat goes round: {}", differ(&held, 4000));
    assert!(r.app.panel().tiles[1].on);
    r.input.grid[1] = false;
    r.seconds(0.5);
    let b0 = behind(&r);
    assert!(b0 > 1.5, "it has fallen behind by the time it was held: {b0}");
    r.tap(5);
    r.run(2);
    assert!((behind(&r) - b0 - 1.0).abs() < 0.05, "-1 is one beat further back: {} from {b0}", behind(&r));
    r.tap(4);
    r.run(2);
    assert!((behind(&r) - b0 - 1.5).abs() < 0.05, "-1/2 another half");
    // the tape has an end: twelve seconds
    for _ in 0..8 {
        r.tap(7);
    }
    let most = 12.0 * 92.0 / 60.0;
    assert!(behind(&r) < most + 0.01 && behind(&r) > most - 0.5, "no further back than the tape is long: {}", behind(&r));
    assert!(r.out.iter().all(|v| v.is_finite()));
}

#[test]
fn reel_mute_and_no_source_are_silence() {
    let mut r = reel(Src::Tone(440.0));
    r.app.toggle_play();
    r.seconds(3.0);
    r.tap(11);
    r.seconds(0.3);
    r.take();
    r.seconds(0.3);
    assert!(peak(&r.take()) < 1e-4 && r.app.panel().words_on[3], "MUTE");
    r.tap(11);
    r.seconds(0.3);
    assert!(peak(&r.take()) > 0.3);
    let mut n = reel(Src::None);
    n.app.toggle_play();
    n.seconds(1.0);
    n.app.sim.flick(-20.0);
    n.tap(1);
    n.tap(6);
    n.seconds(2.0);
    assert_eq!(peak(&n.out), 0.0, "nothing in, nothing out");
    assert!(n.app.panel().sub.contains("NO SOURCE"));
}

#[test]
fn reel_hears_one_source_of_the_audio_bus_and_never_itself() {
    let (modbus, mixer, bus) = (Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
    let mut app = ScribbleApp::new(modbus, mixer, Arc::clone(&bus), None, Arc::new(Clock::new()));
    let synth = bus.register("Synth");
    let idx = bus.index_of("Synth").unwrap();
    let mut proc = app.audio_processor().unwrap();
    app.set_mode(M_REEL as usize);
    app.tick(&Input::default());
    assert_eq!(app.source_name(), "");
    let h = hits(false, 0, MODES, 3).into_iter().find(|h| h.id == HitId::FootNext).unwrap();
    let mut seen = Vec::new();
    for _ in 0..(bus.len() + 2) {
        app.pointer(h.x as f32 + 5.0, h.y as f32 + 5.0);
        app.pointer(-1.0, -1.0);
        seen.push(app.source_name());
    }
    assert!(seen.contains(&"Synth".to_string()) && !seen.contains(&NAME.to_string()), "the chevrons step through the sources, not Scribble's own: {seen:?}");
    app.set_mode(M_SCRATCH as usize);
    assert!(app.set_audio_input(0, Some(idx)) && app.audio_input_source(0) == Some(Some(idx)));
    assert_eq!(app.mode(), M_REEL as usize, "a cable into Reel In brings REEL on screen");
    assert!(!app.set_audio_input(1, Some(idx)), "there is one input");
    assert!(app.set_audio_input(0, bus.index_of(NAME)) && app.audio_input_source(0) == Some(None), "its own output is refused");
    app.set_audio_input(0, Some(idx));
    assert!(app.panel().sub.contains("HEARS SYNTH"));
    let mut play = |app: &mut ScribbleApp, blocks: usize| {
        let mut top = 0.0f32;
        for b in 0..blocks {
            if b % 6 == 0 {
                app.tick(&Input::default());
            }
            {
                let mut s = synth.lock().unwrap();
                s.clear();
                s.extend((0..256).map(|i| ((b * 256 + i) as f32 * 0.05).sin() * 0.5));
            }
            let mut buf = vec![0.0f32; 512];
            proc.process(&mut buf, 2, 48_000.0);
            top = buf.iter().fold(top, |m, v| m.max(v.abs()));
        }
        top
    };
    assert!(play(&mut app, 60) > 0.3, "the source is heard through REEL");
    // saved by name and found again
    let saved = app.instance_params();
    assert!(saved.iter().any(|p| p.label == "Reel hears" && p.value == "Synth"));
    app.set_audio_input(0, None);
    app.restore_params(&saved);
    assert_eq!(app.source_name(), "Synth");
    // in another mode the source is not taken
    app.set_mode(M_SCRATCH as usize);
    play(&mut app, 30);
    assert_eq!(play(&mut app, 30), 0.0, "SCRATCH does not hear it");
}

// ---------------------------------------------------------------------------------------------- CRANK

fn crank(tune: i32) -> Rig {
    let mut r = Rig::new();
    r.app.set_mode(M_CRANK as usize);
    r.app.sh.t.set(C_TUNE, tune);
    r.run(3);
    r.out.clear();
    r
}
fn plucks(r: &Rig) -> u32 {
    r.app.sh.out.crank_plucks.load(Relaxed)
}
fn pins(r: &Rig) -> [u32; 8] {
    std::array::from_fn(|k| r.app.sh.crank_pins[k].load(Relaxed))
}
/// The pitch of `x` in hertz between `lo` and `hi`, from where it best matches itself moved along.
pub fn pitch(x: &[f32], lo: f32, hi: f32) -> f32 {
    let (a, b) = ((48_000.0 / hi) as usize, (48_000.0 / lo) as usize);
    let n = x.len() - b - 1;
    let score = |lag: usize| (0..n).map(|i| x[i] * x[i + lag]).sum::<f32>();
    let scores: Vec<f32> = (a..=b).map(score).collect();
    let k = (1..scores.len() - 1).max_by(|i, j| scores[*i].total_cmp(&scores[*j])).unwrap();
    let (y0, y1, y2) = (scores[k - 1], scores[k], scores[k + 1]);
    let fine = 0.5 * (y0 - y2) / (y0 - 2.0 * y1 + y2).min(-1e-12);
    48_000.0 / ((a + k) as f32 + fine)
}

#[test]
fn crank_it_plays_only_as_the_platter_turns_one_pin_at_a_time_forwards_or_back() {
    let mut r = crank(0);
    r.seconds(1.0);
    assert_eq!((peak(&r.out), plucks(&r)), (0.0, 0), "at rest a music box is silent");
    assert_eq!(pins(&r).iter().map(|p| p.count_ones()).sum::<u32>(), 12, "LULLABY has twelve pins");
    r.app.sim.grab();
    // half a turn in two seconds: the pins of steps 1 to 16
    r.app.sim.turn(std::f64::consts::PI + 0.05, 2.0);
    r.seconds(2.5);
    assert_eq!(plucks(&r), 6, "half the drum: the pins of steps 4, 8, 12, 14 and 16 (two at 16), none twice");
    assert!(peak(&r.out) > 0.05);
    r.app.sim.turn(std::f64::consts::PI, 2.0);
    r.seconds(2.5);
    assert_eq!(plucks(&r), 12, "the whole drum: every pin once (the two of step 0 as the turn closes)");
    // held still: nothing more
    r.seconds(1.0);
    assert_eq!(plucks(&r), 12);
    // backwards it plays backwards: the same pins at the same places
    r.app.sim.turn(-std::f64::consts::TAU, 3.0);
    r.seconds(3.5);
    assert_eq!(plucks(&r), 24);
    r.seconds(10.0);
    r.take();
    r.seconds(0.5);
    assert!(peak(&r.out) < 1e-3, "and the tines ring out");
}

#[test]
fn crank_the_speed_of_the_turn_is_the_tempo_and_the_strength_of_the_pluck() {
    let run = |seconds: f64| {
        let mut r = crank(1);
        r.app.sim.grab();
        r.app.sim.turn(std::f64::consts::TAU + 0.05, seconds);
        let mut times = Vec::new();
        let mut seen = 0;
        for tick in 0..((seconds * 30.0) as usize + 20) {
            r.run(1);
            if plucks(&r) != seen {
                seen = plucks(&r);
                times.push(tick);
            }
        }
        (seen, times, peak(&r.out))
    };
    let (n_slow, t_slow, p_slow) = run(8.0);
    let (n_fast, _, p_fast) = run(1.5);
    assert_eq!((n_slow, n_fast), (16, 16), "CLOCKWORK: sixteen pins a turn at any speed");
    // at 8 s a turn the pins are half a second apart: 15 ticks
    let gaps: Vec<usize> = t_slow.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(gaps.iter().all(|g| (14..=16).contains(g)), "an even turn is an even tempo: {gaps:?}");
    assert!(p_fast > p_slow * 1.3, "turned faster it is plucked harder: {p_fast} against {p_slow}");
}

#[test]
fn crank_a_pad_sets_a_pin_where_the_comb_is_and_plays_its_note() {
    let mut r = crank(4);
    assert_eq!(pins(&r), [0; 8], "EMPTY has no pins");
    // step 5 is under the comb
    r.app.sim.grab();
    r.app.sim.turn(5.0 * std::f64::consts::TAU / 32.0, 0.3);
    r.seconds(0.6);
    assert_eq!(r.app.panel().right, "STEP 6");
    r.take();
    r.tap(2);
    assert_eq!(pins(&r)[2], 1 << 5, "the third pad's ring has a pin at this step");
    r.seconds(0.4);
    let x = r.take();
    // the third pad of A minor pentatonic from A3 is D4, 293.7 Hz
    let hz = pitch(&x[4000..16_000], 200.0, 400.0);
    assert!((hz - 293.66).abs() < 1.5, "the pad sounds its note: {hz} Hz");
    let names: Vec<String> = r.app.panel().tiles.iter().map(|t| t.text.clone()).collect();
    assert_eq!(names, ["A3", "C4", "D4", "E4", "G4", "A4", "C5", "D5"]);
    r.touch_hit(HitId::Tile(6));
    assert_eq!(pins(&r)[6], 1 << 5, "by touch too");
    r.tap(2);
    assert_eq!(pins(&r)[2], 0, "a pad on its own pin takes it out");
    // PIN off: the pads only play
    r.tap(8);
    assert!(!r.app.panel().words_on[0] && r.app.panel().hint.contains("PLAY A NOTE"));
    let before = plucks(&r);
    r.tap(3);
    assert_eq!((pins(&r)[3], plucks(&r)), (0, before + 1));
    // CLEAR and UNDO (the second and third pads of the third row)
    r.tap(9);
    assert_eq!(pins(&r), [0; 8]);
    r.tap(10);
    assert_eq!(pins(&r)[6], 1 << 5, "UNDO puts the pins back");
    // the pin plays when the drum is turned past it again
    let before = plucks(&r);
    r.app.sim.turn(-0.4, 0.3);
    r.seconds(0.5);
    assert_eq!(plucks(&r), before, "turned away from it, the pin is not plucked");
    r.app.sim.turn(0.8, 0.3);
    r.seconds(0.5);
    assert_eq!(plucks(&r), before + 1, "it is plucked as its step comes to the comb");
    r.app.sim.turn(-0.8, 0.3);
    r.seconds(0.5);
    assert_eq!(plucks(&r), before + 2, "and again coming back the other way");
    // resting on the step it does not chatter
    r.app.sim.turn(0.4, 0.3);
    r.seconds(2.0);
    assert_eq!(plucks(&r), before + 3);
}

#[test]
fn crank_the_motor_helps_at_your_pace_or_turns_with_the_tempo() {
    // AUTO: one turn every two bars while the transport runs
    let mut r = crank(0);
    r.touch_hit(HitId::Seg(2));
    r.seconds(1.0);
    assert_eq!(r.app.platter().unwrap().rpm, 0.0, "AUTO waits for the transport");
    r.app.toggle_play();
    r.seconds(3.0);
    assert!((r.app.reading.rpm() - 11.5).abs() < 0.1, "92 BPM is 11.5 rpm: {}", r.app.reading.rpm());
    let before = plucks(&r);
    r.seconds(60.0 / 11.5);
    assert_eq!(plucks(&r) - before, 12, "one turn, the twelve pins, in two bars");
    assert!(r.app.panel().left.contains("TWO BARS A TURN"));
    r.app.toggle_play();
    r.seconds(1.5);
    assert!(r.app.reading.rpm().abs() < 0.5, "it stops with the transport");
    // HELP: it keeps the pace the hand had
    r.touch_hit(HitId::Seg(1));
    r.app.sim.grab();
    r.app.sim.turn(2.094 * 1.5, 1.5);
    // (let go while the hand is still turning: the light real disc follows the hand so closely that it has stopped
    // a moment before the 1.5 s are up, and the pace follows the hand down to nothing while it holds a stopped disc)
    r.seconds(1.2);
    r.app.sim.release();
    r.seconds(3.0);
    let rpm = r.app.reading.rpm();
    assert!((rpm - 20.0).abs() < 2.5, "turned at 20 rpm and let go, the motor keeps about that: {rpm}");
    assert!(r.app.panel().left.contains("THE MOTOR KEEPS"));
    // OFF: it runs down
    r.touch_hit(HitId::Seg(0));
    r.seconds(6.0);
    assert!(r.app.reading.rpm().abs() < 0.5);
}

#[test]
fn crank_a_tune_is_pins_that_can_be_changed_undone_and_saved() {
    let mut r = crank(0);
    let lullaby = pins(&r);
    r.touch_hit(HitId::FootNext);
    r.run(1);
    assert_eq!(r.app.panel().foot, "CLOCKWORK");
    assert_ne!(pins(&r), lullaby);
    r.tap(10);
    assert_eq!(pins(&r), lullaby, "UNDO after a change of tune brings the old pins back");
    r.tap(0);
    let mine = pins(&r);
    assert_ne!(mine, lullaby);
    r.tap(11);
    let saved = r.app.instance_params();
    let mut b = Rig::new();
    b.app.restore_params(&saved);
    b.run(2);
    assert_eq!(pins(&b), mine, "a patch keeps the pins as they are, not the tune's name");
    assert_eq!(b.app.instance_params(), saved);
    assert!(b.app.panel().words_on[3], "and HOLD");
    // every built-in tune but EMPTY has pins
    for t in 0..5 {
        let p = modes::crank::tune_pins(t);
        assert_eq!(t == 4, p.iter().all(|r| *r == 0), "{}", modes::crank::TUNE_NAMES[t]);
    }
    // HOLD lets the tines ring three times as long
    let ring = |hold: bool| {
        let mut r = crank(4);
        if hold {
            r.tap(11);
        }
        r.tap(8);
        r.tap(0);
        r.seconds(1.5);
        r.take();
        r.seconds(0.2);
        rms(&r.out)
    };
    assert!(ring(true) > ring(false) * 2.0);
}

// ---------------------------------------------------------------------------------------------- BOW

fn bow(body: i32) -> Rig {
    let mut r = Rig::new();
    r.app.set_mode(M_BOW as usize);
    r.app.sh.t.set(B_BODY, body);
    r.app.sh.t.set(B_SPACE, 0);
    r.run(3);
    r.out.clear();
    r
}

#[test]
fn bow_nothing_sounds_without_a_note_under_the_bow_or_without_the_platter_turning() {
    for body in 0..3 {
        let mut r = bow(body);
        r.input.grid[0] = true;
        r.seconds(1.0);
        assert_eq!(peak(&r.out), 0.0, "{}: a held pad with the platter at rest is silent", modes::bow::BODIES[body as usize]);
        r.input.grid[0] = false;
        r.seconds(0.5);
        r.app.sim.grab();
        r.app.sim.turn(7.0, 2.0);
        r.seconds(2.0);
        assert_eq!(peak(&r.out), 0.0, "and a turning platter with no pad held");
    }
}

#[test]
fn bow_each_body_sings_at_the_pads_pitch_with_the_platter_as_the_bow() {
    let mut found = Vec::new();
    for body in 0..3 {
        let mut r = bow(body);
        r.input.grid[0] = true;
        r.app.sim.grab();
        // about 33 rpm by hand for four seconds
        r.app.sim.turn(3.49 * 4.0, 4.0);
        r.seconds(3.0);
        r.take();
        r.seconds(1.0);
        let x = r.take();
        let name = modes::bow::BODIES[body as usize];
        assert!(rms(&x) > 0.02, "{name} sounds: rms {}", rms(&x));
        assert!(peak(&x) <= 1.0, "{name} stays inside full scale: {}", peak(&x));
        // the note is the lowest mode: the higher ones (they are not harmonics in the glass and the bowl) are
        // filtered off before the pitch is measured
        let mut low = x.clone();
        for _ in 0..3 {
            let mut z = 0.0f32;
            for v in low.iter_mut() {
                z += 0.02 * (*v - z);
                *v = z;
            }
        }
        found.push(pitch(&low[4000..28_000], 80.0, 150.0));
        assert_eq!(r.app.panel().tiles[0].text, "A2");
        // the other way it sounds too (a bow has two directions)
        r.app.sim.turn(-3.49 * 2.0, 2.0);
        r.seconds(1.0);
        r.take();
        r.seconds(1.0);
        assert!(rms(&r.take()) > 0.02, "{name} bowed the other way");
        // the bow stops on the string and stays there: the sound dies
        r.seconds(4.5);
        r.take();
        r.seconds(0.3);
        assert!(peak(&r.take()) < 0.02, "{name}: the bow at rest, the sound dies");
        assert!(r.out.iter().all(|v| v.is_finite()));
    }
    // the first pad is A2, 110 Hz; the bow's friction pulls the pitch a little, as it does on the real things
    assert!(found.iter().all(|hz| (hz - 110.0).abs() < 1.2), "STRING, GLASS, BOWL at 33 rpm: {found:?} Hz");
}

#[test]
fn bow_the_fastest_spin_and_the_roughest_grip_stay_bounded() {
    for body in 0..3 {
        let mut r = bow(body);
        old_feel(&mut r);
        r.app.sh.t.set(B_GRIP, 2);
        r.app.sh.t.set(B_SPACE, 100);
        r.input.grid[7] = true;
        r.input.hands[1] = 1.0;
        r.run(2);
        r.app.sim.flick(31.0);
        r.seconds(2.0);
        r.app.sim.flick(-60.0);
        r.seconds(2.0);
        let x = r.take();
        assert!(x.iter().all(|v| v.is_finite()) && peak(&x) <= 1.0, "{}: peak {}", modes::bow::BODIES[body as usize], peak(&x));
        assert!(rms(&x) > 0.01);
    }
}

#[test]
fn bow_the_pads_choose_the_note_hold_keeps_it_and_oct_moves_it() {
    let mut r = bow(0);
    r.input.grid[0] = true;
    r.run(2);
    assert_eq!(r.app.sh.bow_note.load(Relaxed), 45, "A2");
    r.input.grid[3] = true;
    r.run(2);
    assert_eq!(r.app.sh.bow_note.load(Relaxed), 52, "the last pad down is the note: E3");
    assert!(r.app.panel().tiles[3].on && !r.app.panel().tiles[0].on);
    r.input.grid[3] = false;
    r.run(2);
    assert_eq!(r.app.sh.bow_note.load(Relaxed), 45, "let go, the one still held comes back");
    r.input.grid[0] = false;
    r.run(2);
    assert_eq!(r.app.sh.bow_note.load(Relaxed), -1, "no pad: the bow is off the string");
    r.tap(8);
    r.tap(2);
    assert_eq!(r.app.sh.bow_note.load(Relaxed), 50, "HOLD keeps the last note: D3");
    r.tap(10);
    r.run(1);
    assert_eq!(r.app.sh.bow_note.load(Relaxed), 62, "OCT: an octave up");
    assert_eq!(r.app.panel().tiles[2].text, "D4");
    r.tap(8);
    r.run(1);
    assert_eq!(r.app.sh.bow_note.load(Relaxed), -1, "HOLD off with no pad held lifts the bow");
    // the pitch follows: E3 is 164.8 Hz
    r.app.sh.t.set(B_OCT, 0);
    r.input.grid[3] = true;
    r.app.sim.grab();
    r.app.sim.turn(3.49 * 3.0, 3.0);
    r.seconds(2.0);
    r.take();
    r.seconds(0.8);
    let hz = pitch(&r.take()[..24_000], 120.0, 220.0);
    assert!((hz - 164.81).abs() < 2.5, "E3: {hz}");
}

#[test]
fn bow_the_platter_pushes_back_as_the_note_sings_and_drone_keeps_it_turning() {
    let mut r = bow(0);
    let rest = r.app.platter().unwrap().drag;
    r.input.grid[0] = true;
    r.app.sim.grab();
    r.app.sim.turn(3.49 * 3.0, 3.0);
    r.seconds(2.5);
    let singing = r.app.platter().unwrap().drag;
    assert!(singing > rest * 4.0, "the drag rises with the sound: {rest} at rest, {singing} singing");
    assert_eq!(r.app.panel().left, "THE PLATTER PUSHES BACK");
    assert_eq!(r.app.platter().unwrap().rpm, 0.0, "and the motor holds no speed of its own");
    r.app.sh.t.set(B_DRAG, 0);
    r.run(2);
    assert!((r.app.platter().unwrap().drag - rest).abs() < 1e-6, "Drag at 0 is no push at all");
    // without DRONE the platter runs down when the hand lets go
    r.app.sh.t.set(B_DRAG, 50);
    r.seconds(0.5);
    r.app.sim.release();
    r.seconds(4.0);
    assert!(r.app.reading.rpm().abs() < 1.0);
    // with it the motor keeps the bow moving at the hand's speed
    r.tap(9);
    r.app.sim.grab();
    r.app.sim.turn(3.49 * 2.0, 2.0);
    r.seconds(2.0);
    r.app.sim.release();
    r.seconds(3.0);
    assert!((r.app.reading.rpm() - RPM_33).abs() < 5.0, "DRONE: still turning at about the hand's 33 rpm: {}", r.app.reading.rpm());
    r.take();
    r.seconds(1.0);
    assert!(rms(&r.out) > 0.02, "and still sounding");
}

#[test]
fn bow_the_right_hand_adds_space_and_mute_is_silence() {
    let tail = |hand: f32| {
        let mut r = bow(0);
        r.input.hands[1] = hand;
        r.input.grid[0] = true;
        r.app.sim.grab();
        r.app.sim.turn(3.49 * 2.0, 2.0);
        r.seconds(2.0);
        // the platter has stopped with the bow on the string: what is left is the room
        r.seconds(0.6);
        r.take();
        r.seconds(0.4);
        rms(&r.out)
    };
    let (dry, wet) = (tail(0.0), tail(1.0));
    assert!(wet > dry * 1.5 && wet > 1e-4, "the room is still sounding: {wet} against {dry}");
    let mut r = bow(1);
    r.input.grid[0] = true;
    r.app.sim.grab();
    r.app.sim.turn(3.49 * 4.0, 4.0);
    r.seconds(2.0);
    r.tap(11);
    r.seconds(0.3);
    r.take();
    r.seconds(0.5);
    assert!(peak(&r.out) < 1e-3 && r.app.panel().words_on[3], "MUTE");
}

// ---------------------------------------------------------------------------------------------- GRAIN

fn grain(sound: &str) -> Rig {
    let mut r = Rig::with(sound);
    r.app.set_mode(M_GRAIN as usize);
    r.run(3);
    r.out.clear();
    r
}
fn grains_on(r: &Rig) -> Vec<f32> {
    r.app.sh.grain_at.iter().map(|g| g.get()).filter(|g| *g >= 0.0).collect()
}

#[test]
fn grain_it_is_silent_until_touched_and_a_still_platter_goes_on_sounding() {
    let mut r = grain("TONE");
    r.seconds(1.0);
    assert_eq!(peak(&r.out), 0.0, "untouched, nothing sounds");
    r.app.sim.grab();
    r.seconds(1.0);
    r.take();
    r.seconds(1.0);
    let x = r.take();
    assert_eq!(r.app.reading.velocity, 0.0, "the platter is held still");
    assert!(rms(&x) > 0.1, "and the cloud sounds: a frozen moment ({})", rms(&x));
    // the grains play the sound at its own pitch whatever the platter does: 440 Hz
    let hz = pitch(&x[..24_000], 300.0, 600.0);
    assert!((hz - 440.0).abs() < 3.0, "{hz} Hz");
    assert!(peak(&x) <= 1.0);
    assert_eq!(r.app.cx_disc().0, "FROZEN");
    // let go: it fades and is silent
    r.app.sim.release();
    r.seconds(1.5);
    r.take();
    r.seconds(0.3);
    assert_eq!(peak(&r.out), 0.0);
    // Grain pitch moves it: an octave up
    r.app.sh.t.set(G_PITCH, 12);
    r.app.sim.grab();
    r.seconds(1.0);
    r.take();
    r.seconds(0.6);
    let hz = pitch(&r.take()[..24_000], 600.0, 1200.0);
    assert!((hz - 880.0).abs() < 6.0, "{hz} Hz");
}

#[test]
fn grain_the_platters_angle_is_the_place_in_the_sound() {
    let mut r = grain("BREAK 01");
    r.app.sh.t.set(G_SPREAD, 0);
    r.app.sim.grab();
    r.app.sim.turn(std::f64::consts::PI / 2.0, 0.5);
    r.seconds(1.0);
    assert!((r.app.sh.out.pos.get() - 0.25).abs() < 0.005, "a quarter turn is a quarter of the way in: {}", r.app.sh.out.pos.get());
    // with no spread every grain starts at that place and reads on from it for its size (120 ms of 5.2 s)
    let g = grains_on(&r);
    assert!(!g.is_empty() && g.iter().all(|at| *at >= 0.249 && *at < 0.25 + 0.03), "{g:?}");
    // spread scatters them
    r.app.sh.t.set(G_SPREAD, 100);
    r.seconds(1.0);
    let g = grains_on(&r);
    let (lo, hi) = (g.iter().cloned().fold(1.0f32, f32::min), g.iter().cloned().fold(0.0f32, f32::max));
    assert!(hi - lo > 0.1, "spread: the grains are from {lo} to {hi}");
    // more density and longer grains are more grains at once; the level stays about the same
    let count = |size: i32, dens: i32| {
        let mut r = grain("TONE");
        r.app.sh.t.set(G_SIZE, size);
        r.app.sh.t.set(G_DENS, dens);
        r.app.sim.grab();
        r.seconds(1.5);
        r.take();
        r.seconds(1.0);
        (grains_on(&r).len(), rms(&r.out))
    };
    let (few, quiet) = count(50, 10);
    let (many, loud) = count(400, 40);
    assert!(few <= 2 && (12..=20).contains(&many), "{few} and {many} grains at once");
    assert!(loud / quiet > 0.4 && loud / quiet < 2.5, "the level: {quiet} and {loud}");
}

#[test]
fn grain_pads_remember_spots_and_play_them_and_hold_keeps_the_cloud_going() {
    let mut r = grain("BREAK 02");
    r.app.sim.grab();
    r.app.sim.turn(2.0, 0.4);
    r.seconds(0.8);
    r.app.sim.release();
    r.seconds(1.5);
    let here = r.app.sh.out.pos.get();
    r.tap(3);
    assert!((r.app.sh.spots[3].get() - here).abs() < 0.002 && r.app.status.contains("SPOT 4 REMEMBERED"));
    assert!(r.app.panel().tiles[3].dot.is_some());
    // somewhere else, the pad plays its spot while it is held, with no hand on the platter
    r.app.sim.grab();
    r.app.sim.turn(2.0, 0.4);
    r.seconds(0.8);
    r.app.sim.release();
    r.seconds(1.5);
    r.take();
    r.input.grid[3] = true;
    r.seconds(0.4);
    assert!((r.app.sh.out.pos.get() - here).abs() < 0.002 && peak(&r.out) > 0.02, "the cloud is at the spot and sounding");
    assert!(r.app.panel().tiles[3].on);
    // held on, the spot moves to where the platter is
    r.seconds(0.5);
    assert!((r.app.sh.spots[3].get() - here).abs() > 0.1 && r.app.status.contains("MOVED"));
    r.input.grid[3] = false;
    r.seconds(1.5);
    r.take();
    r.seconds(0.3);
    assert_eq!(peak(&r.out), 0.0, "let go, it stops");
    // by touch: a touch on an empty tile remembers
    r.touch_hit(HitId::Tile(6));
    assert!(r.app.sh.spots[6].get() >= 0.0);
    // HOLD: sounding with nothing touched
    r.tap(8);
    r.seconds(1.0);
    r.take();
    r.seconds(0.5);
    assert!(rms(&r.out) > 0.01 && r.app.panel().words_on[0], "HOLD");
    r.tap(8);
    // a patch keeps the spots and the words; a new sound has none
    r.tap(9);
    let saved = r.app.instance_params();
    let mut b = Rig::new();
    b.app.restore_params(&saved);
    assert_eq!(b.app.instance_params(), saved);
    assert!(b.app.sh.grain_rev.load(Relaxed) && b.app.sh.spots[6].get() >= 0.0);
    r.touch_hit(HitId::FootNext);
    assert!(r.app.sh.spots[6].get() < 0.0);
}

#[test]
fn grain_the_motor_drifts_at_one_rpm_or_turns_and_the_cloud_moves_with_it() {
    let mut r = grain("BREAK 01");
    r.touch_hit(HitId::Seg(1));
    r.seconds(0.5);
    assert_eq!(r.app.platter().unwrap().rpm, 0.0, "DRIFT waits for the ring");
    assert!(r.app.panel().left.contains("START THE MOTOR"));
    r.app.toggle_play();
    r.tap(8);
    r.seconds(4.0);
    assert!((r.app.reading.rpm() - 1.0).abs() < 0.05, "DRIFT is 1 rpm, the slowest the motor goes: {}", r.app.reading.rpm());
    let a = r.app.sh.out.pos.get();
    r.take();
    r.seconds(6.0);
    let moved = (r.app.sh.out.pos.get() - a).rem_euclid(1.0);
    assert!((moved - 0.1).abs() < 0.01, "six seconds at 1 rpm is a tenth of the sound: {moved}");
    assert!(rms(&r.out) > 0.01, "sounding all the way (HOLD)");
    r.touch_hit(HitId::Seg(2));
    r.seconds(3.0);
    assert!((r.app.reading.rpm() - 8.0).abs() < 0.1);
    // REV, OCT and WIDE stay bounded
    for w in [9, 10, 11] {
        r.tap(w);
    }
    r.take();
    r.seconds(2.0);
    assert!(peak(&r.out) <= 1.0 && rms(&r.out) > 0.01 && r.out.iter().all(|v| v.is_finite()));
}

// ---------------------------------------------------------------------------------------------- STEP

fn step() -> Rig {
    let mut r = Rig::new();
    r.app.set_mode(M_STEP as usize);
    r.run(3);
    r.out.clear();
    r
}
fn step_notes(r: &Rig) -> u32 {
    r.app.sh.out.step_notes.load(Relaxed)
}
fn cell(r: &Rig, s: usize) -> u8 {
    r.app.sh.step_cells[s].load(Relaxed)
}

#[test]
fn step_stopped_the_platter_clicks_from_step_to_step_and_pads_place_notes() {
    use crate::platter::Haptic;
    let mut r = step();
    r.seconds(0.5);
    assert_eq!((peak(&r.out), step_notes(&r)), (0.0, 0), "an empty sequence at rest is silent");
    assert!(matches!(r.app.platter().unwrap().haptic, Haptic::Detents { count: 16, .. }), "sixteen detents a turn");
    r.tap(2);
    assert_eq!((cell(&r, 0), step_notes(&r)), (0b100, 1), "the third pad's note is on step 1, and was heard");
    assert!(r.app.panel().tiles[2].dot.is_some());
    let hz = {
        r.seconds(0.4);
        let x = r.take();
        pitch(&x[x.len() - 14_000..], 200.0, 400.0)
    };
    assert!((hz - 293.66).abs() < 1.5, "D4 on the own voice: {hz}");
    // three steps on by hand: steps 2 and 3 are empty, nothing sounds; the pad puts a note on step 4
    r.app.sim.grab();
    r.app.sim.turn(3.0 * std::f64::consts::TAU / 16.0, 0.4);
    r.seconds(0.8);
    assert_eq!((step_notes(&r), r.app.panel().right.as_str()), (1, "STEP 4 OF 16"));
    r.tap(5);
    assert_eq!(cell(&r, 3), 1 << 5);
    // back to step 1: its note sounds as the platter arrives
    r.app.sim.turn(-3.0 * std::f64::consts::TAU / 16.0, 0.4);
    r.seconds(0.8);
    assert_eq!(step_notes(&r), 3, "the pad, then step 1 on arriving");
    // let go between two steps: the detent takes it to one
    r.app.sim.turn(0.4 * std::f64::consts::TAU / 16.0, 0.2);
    r.seconds(0.4);
    r.app.sim.release();
    r.seconds(1.5);
    let at = r.app.reading.angle / (std::f64::consts::TAU / 16.0);
    assert!((at - at.round()).abs() < 0.03, "it rests in a detent: {at} steps");
    // a pad on its own note takes it off; ERASE empties the step; CLEAR everything
    r.tap(2);
    assert_eq!(cell(&r, 0), 0);
    r.tap(1);
    r.tap(9);
    assert_eq!(cell(&r, 0), 0, "ERASE");
    r.tap(8);
    assert!((0..32).all(|s| cell(&r, s) == 0) && r.app.status.contains("EMPTIED"));
}

#[test]
fn step_running_the_clock_times_the_notes_and_the_motor_keeps_the_platter_in_step() {
    let mut r = step();
    for s in [0usize, 4, 8, 12] {
        r.app.sh.step_cells[s].store(1, Relaxed);
    }
    r.app.toggle_play();
    let mut times = Vec::new();
    let mut seen = 0;
    for tick in 0..240 {
        r.run(1);
        if step_notes(&r) != seen {
            seen = step_notes(&r);
            times.push(tick);
        }
    }
    // a note every beat at 92 BPM: 19.57 ticks
    let gaps: Vec<i32> = times.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(times.len() >= 12 && gaps.iter().all(|g| (19..=20).contains(g)), "{times:?}");
    assert_eq!(times[0], 0, "the first step plays as the transport starts");
    assert!(rms(&r.out) > 0.01, "on the own voice");
    // one turn a bar: 23 rpm, and the platter is where the clock is
    let want = (r.app.transport.snap().beat / 4.0).rem_euclid(1.0);
    let have = (r.app.reading.angle / std::f64::consts::TAU).rem_euclid(1.0);
    assert!((r.app.reading.rpm() - 23.0).abs() < 1.0, "{} rpm (clock at {want} of a turn, platter at {have}, beat {}, asked {:?})", r.app.reading.rpm(), r.app.transport.snap().beat, r.app.platter());
    let off = ((want - have + 0.5).rem_euclid(1.0) - 0.5).abs();
    assert!(off < 0.03, "the platter is {off} of a turn from the clock");
    // a hand on the platter does not move the timing
    r.app.sim.grab();
    let before = step_notes(&r);
    r.seconds(60.0 / 92.0 * 4.0);
    assert_eq!(step_notes(&r) - before, 4, "held, a bar is still four notes");
    r.app.sim.release();
    r.seconds(3.0);
    let want = (r.app.transport.snap().beat / 4.0).rem_euclid(1.0);
    let have = (r.app.reading.angle / std::f64::consts::TAU).rem_euclid(1.0);
    assert!(((want - have + 0.5).rem_euclid(1.0) - 0.5).abs() < 0.03, "let go, it catches the clock up");
    // a pad while it runs goes on the step that is playing
    r.tap(6);
    assert_eq!((0..16).filter(|s| cell(&r, *s) & 0x40 != 0).count(), 1);
    // 32 steps: one turn every two bars; MUTE: nothing
    r.touch_hit(HitId::Seg(1));
    // the platter may be up to half a turn from where the longer sequence is, and closes a third of its speed at most
    r.seconds(9.0);
    assert!((r.app.reading.rpm() - 11.5).abs() < 0.6, "{} rpm", r.app.reading.rpm());
    r.tap(11);
    let before = step_notes(&r);
    r.seconds(3.0);
    assert_eq!(step_notes(&r), before, "MUTE");
}

#[test]
fn step_plays_any_instrument_on_the_note_bus_and_the_state_comes_back() {
    let (modbus, mixer, bus, notes) = (Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), Arc::new(crate::note_bus::NoteBus::new()));
    let synth = notes.declare_instrument("synth", "Synth").expect("an instrument");
    let mut app = ScribbleApp::new(modbus, mixer, bus, Some(Arc::clone(&notes)), Arc::new(Clock::new()));
    let mut proc = app.audio_processor().unwrap();
    app.set_mode(M_STEP as usize);
    app.tick(&Input::default());
    assert_eq!(app.slint_rows()[0].0, "Plays", "a note source lists Plays first");
    assert_eq!(app.panel().foot, app.slint_rows()[0].1);
    let h = hits(false, 0, MODES, 2).into_iter().find(|h| h.id == HitId::FootNext).unwrap();
    for _ in 0..8 {
        if app.panel().foot == "Synth" {
            break;
        }
        app.pointer(h.x as f32 + 5.0, h.y as f32 + 5.0);
        app.pointer(-1.0, -1.0);
    }
    assert_eq!(app.panel().foot, "Synth", "the chevrons step through the instruments");
    for s in [0usize, 2, 4, 6] {
        app.sh.step_cells[s].store(0b11, Relaxed);
    }
    app.toggle_play();
    let mut top = 0.0f32;
    for b in 0..600 {
        if b % 6 == 0 {
            app.tick(&Input::default());
        }
        let mut buf = vec![0.0f32; 512];
        proc.process(&mut buf, 2, 48_000.0);
        top = buf.iter().fold(top, |m, v| m.max(v.abs()));
    }
    let struck = notes.inbox(synth).unwrap().strike_total();
    assert!(struck >= 8, "the instrument was sent the notes: {struck}");
    assert_eq!(top, 0.0, "and Scribble's own voice is silent");
    app.toggle_play();
    for _ in 0..40 {
        let mut buf = vec![0.0f32; 512];
        proc.process(&mut buf, 2, 48_000.0);
    }
    assert!(!notes.inbox(synth).unwrap().any_held(), "stopped, no note is left held");
    let saved = app.instance_params();
    assert!(saved.iter().any(|p| p.label == "Step plays" && p.value == "Synth"));
    let mut b = Rig::new();
    b.app.restore_params(&saved);
    assert_eq!(b.app.sh.step_cells[4].load(Relaxed), 0b11);
    // OCT moves the notes
    let mut r = step();
    r.tap(10);
    assert_eq!(r.app.panel().tiles[0].text, "A4");
    r.tap(10);
    assert_eq!(r.app.panel().tiles[0].text, "A2");
}

// ---------------------------------------------------------------------------------------------- DIAL

fn dial() -> Rig {
    let mut r = Rig::new();
    r.app.set_mode(M_DIAL as usize);
    r.run(3);
    r.out.clear();
    r
}
fn wheel(r: &Rig, w: usize) -> f32 {
    r.app.sh.dials[w].get()
}

#[test]
fn dial_the_platter_turns_the_chosen_wheel_and_the_others_keep_their_values() {
    use std::f64::consts::TAU;
    let mut r = dial();
    assert!((0..8).all(|w| wheel(&r, w) == 0.5), "every wheel starts in the middle");
    r.app.sim.grab();
    // the whole range is half a turn: an eighth of a turn is a quarter of the range
    r.app.sim.turn(TAU / 8.0, 0.3);
    r.seconds(0.6);
    assert!((wheel(&r, 0) - 0.75).abs() < 0.01, "{}", wheel(&r, 0));
    r.app.sim.turn(-TAU / 4.0, 0.4);
    r.seconds(0.8);
    assert!((wheel(&r, 0) - 0.25).abs() < 0.01);
    // past the end it stays at the end, and turning back answers at once
    r.app.sim.turn(TAU, 0.8);
    r.seconds(1.2);
    assert_eq!(wheel(&r, 0), 1.0);
    r.app.sim.turn(-TAU / 8.0, 0.3);
    r.seconds(0.6);
    assert!((wheel(&r, 0) - 0.75).abs() < 0.01, "back from the end at once: {}", wheel(&r, 0));
    // another wheel
    r.tap(2);
    r.app.sim.turn(-TAU / 8.0, 0.3);
    r.seconds(0.6);
    assert!((wheel(&r, 2) - 0.25).abs() < 0.01 && (wheel(&r, 0) - 0.75).abs() < 0.01, "the third moves, the first keeps its value");
    assert!(r.app.panel().tiles[2].on && r.app.panel().tiles[0].text == "75");
    // the words
    r.tap(10);
    assert_eq!(wheel(&r, 2), 1.0, "FULL");
    r.tap(9);
    assert_eq!(wheel(&r, 2), 0.0, "ZERO");
    r.tap(8);
    assert_eq!(wheel(&r, 2), 0.5, "CENTRE");
    // a longer turn for the range is a setting
    r.app.sh.t.set(D_TURN, 3);
    r.run(1);
    r.app.sim.turn(TAU / 2.0, 0.5);
    r.seconds(1.0);
    assert!((wheel(&r, 2) - 0.75).abs() < 0.01, "two turns for the range: half a turn is a quarter");
    assert_eq!(peak(&r.out), 0.0, "DIAL makes no sound");
    let saved = r.app.instance_params();
    let mut b = Rig::new();
    b.app.restore_params(&saved);
    assert_eq!(b.app.instance_params(), saved);
    assert!((wheel(&b, 0) - 0.75).abs() < 0.01);
}

#[test]
fn dial_the_motor_gives_the_wheel_its_feel() {
    use crate::platter::Haptic;
    use std::f64::consts::TAU;
    // DETENT: clicks, and the value in steps
    let mut r = dial();
    r.touch_hit(HitId::Seg(1));
    r.run(2);
    assert!(matches!(r.app.platter().unwrap().haptic, Haptic::Detents { count: 24, .. }));
    r.app.sim.grab();
    r.app.sim.turn(3.0 * TAU / 24.0, 0.4);
    r.seconds(0.8);
    r.app.sim.release();
    r.seconds(1.0);
    // twelve steps: the middle is step 6 of 0..11 (5.5 rounds up), three clicks on is step 9
    assert!((wheel(&r, 0) - 9.0 / 11.0).abs() < 1e-4, "{}", wheel(&r, 0));
    let at = r.app.reading.angle / (TAU / 24.0);
    assert!((at - at.round()).abs() < 0.05, "it rests in a click");
    // SPRING: let go and it is back in the middle
    let mut r = dial();
    r.touch_hit(HitId::Seg(2));
    r.run(2);
    r.app.sim.grab();
    r.app.sim.turn(0.6, 0.3);
    r.seconds(0.6);
    assert!(wheel(&r, 0) > 0.65, "bent: {}", wheel(&r, 0));
    assert!(matches!(r.app.platter().unwrap().haptic, Haptic::Spring { .. }));
    r.app.sim.release();
    r.seconds(2.0);
    assert!((wheel(&r, 0) - 0.5).abs() < 0.02, "let go, it springs back to the middle: {}", wheel(&r, 0));
    // STOPS: a wall at each end
    let mut r = dial();
    old_feel(&mut r);
    r.touch_hit(HitId::Seg(3));
    r.run(2);
    r.app.sim.flick(25.0);
    r.seconds(2.5);
    assert!(matches!(r.app.platter().unwrap().haptic, Haptic::Stops { .. }));
    assert!(wheel(&r, 0) > 0.97 && r.app.reading.angle < TAU / 4.0 + 0.1, "thrown at the wall it ends at the wall: value {}, {} rad", wheel(&r, 0), r.app.reading.angle);
    // (a wall is 6 mN m: a throw this hard goes a way into it and is brought back)
    r.app.sim.flick(-30.0);
    r.seconds(5.0);
    assert!(wheel(&r, 0) < 0.03 && r.app.reading.angle > -TAU / 4.0 - 0.1, "value {}, {} rad", wheel(&r, 0), r.app.reading.angle);
}

#[test]
fn dial_each_wheel_is_a_source_on_the_mod_bus_and_can_move_one_input_of_another_app() {
    let (modbus, mixer, bus) = (Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
    let cutoff = modbus.register("Synth: Cutoff");
    let input = modbus.index_of("Synth: Cutoff").unwrap();
    let mut app = ScribbleApp::new(Arc::clone(&modbus), mixer, bus, None, Arc::new(Clock::new()));
    let src: Vec<usize> = (0..8).map(|w| modbus.source_index(&modes::dial::source_name(w)).expect("each wheel is a source")).collect();
    app.set_mode(M_DIAL as usize);
    app.tick(&Input::default());
    assert!((modbus.peek_source(src[0]) - 0.5).abs() < 1e-6);
    let rest = (cutoff.get(), modbus.peek(input));
    // the chevrons choose where the chosen wheel goes
    let h = hits(false, 0, MODES, 4).into_iter().find(|h| h.id == HitId::FootNext).unwrap();
    for _ in 0..40 {
        if app.panel().foot == "Synth: Cutoff" {
            break;
        }
        app.pointer(h.x as f32 + 5.0, h.y as f32 + 5.0);
        app.pointer(-1.0, -1.0);
    }
    assert_eq!(app.panel().foot, "Synth: Cutoff");
    assert!(!modes::dial::Dial::choices(&modbus).iter().any(|n| n.starts_with("Mixer: ") || n.starts_with("Scribble")));
    app.sim.grab();
    app.sim.turn(std::f64::consts::TAU / 4.0, 0.3);
    for _ in 0..20 {
        app.tick(&Input::default());
    }
    assert!((modbus.peek_source(src[0]) - 1.0).abs() < 0.01, "the source is the wheel's value");
    let moved = (cutoff.get(), modbus.peek(input));
    assert!(moved != rest, "and the input it is sent to has moved: {rest:?} to {moved:?}");
    // INVERT turns it over; the other wheels are untouched
    let w = hits(false, 0, MODES, 4).into_iter().find(|h| h.id == HitId::Word(3)).unwrap();
    app.pointer(w.x as f32 + 5.0, w.y as f32 + 5.0);
    app.pointer(-1.0, -1.0);
    app.tick(&Input::default());
    assert!(modbus.peek_source(src[0]) < 0.01 && (modbus.peek_source(src[5]) - 0.5).abs() < 1e-6);
    // in another mode the wheels keep what they were left at
    app.set_mode(M_SCRATCH as usize);
    for _ in 0..5 {
        app.tick(&Input::default());
    }
    assert!(modbus.peek_source(src[0]) < 0.01);
    let saved = app.instance_params();
    assert!(saved.iter().any(|p| p.label == "Dial 1 to" && p.value == "Synth: Cutoff"));
}

// ------------------------------------------------------------------ JUGGLE

fn juggle(sound: &str) -> Rig {
    let mut r = Rig::with(sound);
    r.app.set_mode(M_JUGGLE as usize);
    r.run(2);
    r.take();
    r
}
fn deck(r: &Rig, d: usize) -> f32 {
    r.app.sh.out.jug_pos[d].get()
}
fn sounding(r: &Rig) -> u32 {
    r.app.sh.out.jug_sounding.load(Relaxed)
}
/// How far `a` is from `b` round a loop of length 1.
fn round_gap(a: f32, b: f32) -> f32 {
    ((a - b + 0.5).rem_euclid(1.0) - 0.5).abs()
}

#[test]
fn juggle_one_deck_sounds_in_time_and_the_platter_holds_the_other() {
    let mut r = juggle("TONE");
    r.seconds(0.5);
    assert_eq!(peak(&r.take()), 0.0, "stopped, nothing sounds");
    r.app.toggle_play();
    r.seconds(0.5);
    r.take();
    r.seconds(1.0);
    let c = cycles(&r.take());
    assert!((439..=441).contains(&c), "deck A plays the sound at its own speed: {c}");
    assert_eq!(sounding(&r), 0);
    assert!(r.app.reading.rpm().abs() < 0.1, "the motor does not turn the held deck");
    let (b0, a0) = (deck(&r, 1), r.app.reading.angle);
    // a quarter turn back by hand is a quarter of a bar of deck B: one beat
    let beat = 60.0 / r.app.transport.bpm();
    r.app.sim.grab();
    r.app.sim.turn(-std::f64::consts::TAU / 4.0, 0.4);
    r.seconds(0.6);
    let want = (b0 - beat).rem_euclid(1.0);
    assert!(round_gap(deck(&r, 1), want) < 0.01, "deck B went back a beat: {} for {want}", deck(&r, 1));
    let c = cycles(&r.take());
    assert!((263..=265).contains(&c), "and deck A played on untouched: {c} cycles in 0.6 s");
    // let go a little short of the bar line: the notch pulls the platter onto it
    r.app.sim.turn(std::f64::consts::TAU / 4.0 - 0.2, 0.3);
    r.seconds(0.4);
    r.app.sim.release();
    r.seconds(1.5);
    assert!((r.app.reading.angle - a0).abs() < 0.03, "the platter rests in the notch: {} for {a0}", r.app.reading.angle);
    assert!(round_gap(deck(&r, 1), b0) < 0.005, "and deck B is on its bar line: {}", deck(&r, 1));
    // outside the notch it stays where it is put
    r.app.sim.grab();
    r.app.sim.turn(1.0, 0.3);
    r.seconds(0.4);
    r.app.sim.release();
    r.seconds(1.0);
    assert!((r.app.reading.angle - a0 - 1.0).abs() < 0.05, "no pull away from a bar line: {}", r.app.reading.angle - a0);
    // switched at once, B sounds from where the platter put it and the platter holds A where it stopped
    r.app.sh.t.set(J_QUANT, 0);
    let (b, a) = (deck(&r, 1), deck(&r, 0));
    r.tap(3);
    assert_eq!(sounding(&r), 1);
    let ran = 2.0 * TICK_FRAMES as f32 / 48_000.0;
    assert!(round_gap(deck(&r, 1), b + ran) < 0.02, "B came in where it was held: {} from {b}", deck(&r, 1));
    assert!(round_gap(deck(&r, 0), a) < 0.04, "A stopped where it was: {} from {a}", deck(&r, 0));
    let a = deck(&r, 0);
    r.app.sim.grab();
    r.app.sim.turn(std::f64::consts::TAU / 8.0, 0.3);
    r.seconds(0.5);
    assert!(round_gap(deck(&r, 0), a + beat / 2.0) < 0.01, "and the platter now moves A: {}", deck(&r, 0));
    assert_eq!(r.app.panel().left.split_whitespace().next(), Some("B"));
}

#[test]
fn juggle_a_switch_waits_for_the_beat_and_is_a_crossfade() {
    let mut r = juggle("TONE");
    r.app.toggle_play();
    r.seconds(0.2);
    r.take();
    let tick_beats = r.app.transport.bpm() as f64 / 60.0 / 30.0;
    r.input.grid[3] = true;
    r.run(1);
    r.input.grid[3] = false;
    assert!(r.app.sh.out.jug_pending.load(Relaxed) && sounding(&r) == 0, "asked for mid beat, it waits");
    let mut ticks = 0;
    while sounding(&r) == 0 && ticks < 60 {
        r.run(1);
        ticks += 1;
    }
    let beat = r.app.transport.snap().beat;
    assert!(sounding(&r) == 1 && beat >= 1.0 && beat < 1.0 + tick_beats + 0.01, "the switch came on beat 1: {beat}");
    r.run(2);
    let x = r.take();
    assert!(max_step(&x) < 0.05, "a crossfade, not a click: {}", max_step(&x));
    assert!(rms(&x) > 0.25, "and no gap");
    // BAR: the next bar line
    r.app.sh.t.set(J_QUANT, 2);
    r.tap(7);
    ticks = 0;
    while sounding(&r) == 1 && ticks < 120 {
        r.run(1);
        ticks += 1;
    }
    let beat = r.app.transport.snap().beat;
    assert!(sounding(&r) == 0 && beat >= 4.0 && beat < 4.0 + tick_beats + 0.01, "the switch came on the bar: {beat}");
    // the left hand over its sensor is a switch; holding it there is not another
    r.app.sh.t.set(J_QUANT, 0);
    r.input.hands = [0.9, 0.0];
    r.run(2);
    assert_eq!(sounding(&r), 1);
    r.run(8);
    assert_eq!(sounding(&r), 1);
    r.input.hands = [0.0, 0.0];
    r.run(2);
    r.input.hands = [0.9, 0.0];
    r.run(2);
    assert_eq!(sounding(&r), 0);
    // CUT is silence
    r.input.hands = [0.0, 0.0];
    r.touch_hit(HitId::Word(0));
    r.seconds(0.2);
    r.take();
    r.seconds(0.3);
    assert_eq!(peak(&r.take()), 0.0);
}

#[test]
fn juggle_cues_the_loop_reset_and_what_a_patch_keeps() {
    let mut r = juggle("BREAK 01");
    let beats = r.app.lib.current.beats;
    r.app.sh.t.set(J_LOOP, 0);
    r.app.sh.t.set(J_QUANT, 0);
    r.app.toggle_play();
    r.seconds(1.0);
    let here = deck(&r, 0);
    r.tap(1);
    let cue = r.app.sh.jug_cues[1].get();
    assert!((cue - here).abs() < 0.02 && r.app.status.contains("A CUE 2 SET"), "a pad with no cue sets it where its deck is");
    assert!(r.app.panel().tiles[1].dot.is_some() && r.app.panel().tiles[2].dot.is_none());
    r.seconds(0.5);
    r.tap(1);
    assert!((deck(&r, 0) - cue).rem_euclid(1.0) < 0.03, "and then sends its deck there: {} for {cue}", deck(&r, 0));
    // the held deck's cue: set where the platter has put it, and come back to
    r.app.sim.grab();
    r.app.sim.turn(1.0, 0.2);
    r.seconds(0.4);
    r.tap(5);
    let cue_b = r.app.sh.jug_cues[4].get();
    assert!(cue_b > 0.01 && round_gap(cue_b, deck(&r, 1)) < 0.002, "B 2 is where deck B is held: {cue_b}");
    r.app.sim.turn(1.5, 0.2);
    r.seconds(0.4);
    assert!(round_gap(deck(&r, 1), cue_b) > 0.02);
    r.tap(5);
    assert!(round_gap(deck(&r, 1), cue_b) < 0.002, "the held deck is back on its cue without the platter moving");
    r.app.sim.release();
    // LOOP 1/2 BAR: the deck that comes in goes round two beats from where it came in
    r.touch_hit(HitId::Seg(1));
    assert_eq!(r.app.sh.get(J_LOOP), 1);
    let from = deck(&r, 1);
    r.tap(3);
    let half = 2.0 / beats;
    let mut far = 0.0f32;
    for _ in 0..150 {
        r.run(1);
        far = far.max((deck(&r, 1) - from).rem_euclid(1.0));
    }
    assert!(far <= half + 0.002 && far > half * 0.9, "five seconds on it has stayed inside half a bar: {far} of {half}");
    // RESET: both decks on their first cue, A sounding
    r.touch_hit(HitId::Word(3));
    assert!(sounding(&r) == 0 && deck(&r, 0) < 0.03 && deck(&r, 1) < 0.001, "A {} B {}", deck(&r, 0), deck(&r, 1));
    // a patch keeps the cues and the words
    r.touch_hit(HitId::Word(1));
    let saved = r.app.instance_params();
    let mut b = Rig::new();
    b.app.restore_params(&saved);
    b.run(1);
    assert_eq!(b.app.instance_params(), saved);
    for k in [1, 4] {
        assert!((b.app.sh.jug_cues[k].get() - r.app.sh.jug_cues[k].get()).abs() < 1e-4, "cue {k} came back");
    }
    assert_eq!(b.app.panel().words_on, [false, true, true, false], "SNAP came back, and NOW is the Juggle switch row");
}

// ------------------------------------------------------------------ FLIP

fn flip(sound: &str) -> Rig {
    let mut r = Rig::with(sound);
    r.app.set_mode(M_FLIP as usize);
    r.run(2);
    r.take();
    r
}
fn dig(r: &Rig) -> f32 {
    r.app.sh.out.flip_pos.get()
}
fn chops(r: &Rig) -> [f32; 8] {
    std::array::from_fn(|k| r.app.sh.flip_pins[k].get())
}
/// Platter radians for `samples` of the sound at two seconds a turn.
fn dig_rads(samples: f64) -> f64 {
    samples / (48_000.0 * 2.0 / std::f64::consts::TAU)
}

#[test]
fn flip_the_platter_digs_slowly_and_is_silent_at_rest() {
    let mut r = flip("TONE");
    r.seconds(0.5);
    assert_eq!(peak(&r.take()), 0.0, "nothing sounds until the platter turns");
    assert_eq!(r.app.platter().unwrap().rpm, 0.0, "the motor is off");
    // one radian at two seconds a turn is 15279 samples: 140 cycles of the 440 Hz tone
    r.app.sim.grab();
    r.app.sim.turn(1.0, 0.5);
    r.seconds(1.0);
    let c = cycles(&r.take());
    assert!((137..=143).contains(&c), "{c} cycles");
    assert!((dig(&r) - 15_279.0 / 48_000.0).abs() < 0.003, "{}", dig(&r));
    r.seconds(0.3);
    r.take();
    r.seconds(0.3);
    assert_eq!(peak(&r.take()), 0.0, "at rest it is silent");
    // four seconds a turn: the place does not move when the row changes, and the same hand covers twice the sound
    let before = dig(&r);
    r.touch_hit(HitId::Seg(2));
    r.run(2);
    assert!((dig(&r) - before).abs() < 1e-4);
    r.take();
    r.app.sim.turn(0.5, 0.5);
    r.seconds(1.0);
    let c = cycles(&r.take());
    assert!((137..=143).contains(&c), "half a radian at four seconds a turn is the same 140 cycles: {c}");
}

#[test]
fn flip_finds_the_hits_and_the_platter_clicks_into_them() {
    let mut r = flip("BREAK 02");
    let s = Arc::clone(&r.app.lib.current);
    let hits = modes::flip::find_hits(&s);
    assert!(hits.len() >= 12 && hits.len() <= modes::flip::MAX_HITS, "{} hits", hits.len());
    // Break 02 is straight sixteenths at 100: every hit starts on one, give or take 12 ms
    for h in hits.iter() {
        let t = h.0 * s.seconds();
        let off = (t / 0.15 - (t / 0.15).round()).abs() * 0.15;
        assert!(off < 0.012, "a hit at {t} s is {off} s off the grid");
    }
    assert!(hits[0].0 * s.seconds() < 0.006, "the first is the kick at the start: {}", hits[0].0);
    assert!(hits.windows(2).all(|w| w[0].0 < w[1].0), "in the order they come");
    assert_eq!(r.app.panel().sub, format!("{} HITS FOUND", hits.len()));
    assert!(modes::flip::find_hits(&sounds::builtins()[6]).is_empty(), "a steady tone has none");
    // let go a little short of the third hit: its notch pulls the platter onto it
    let target = dig_rads(hits[2].0 as f64 * s.len() as f64);
    r.app.sim.grab();
    r.app.sim.turn(target - 0.06, 0.4);
    r.seconds(0.6);
    r.app.sim.release();
    r.seconds(1.5);
    let off = (dig(&r) - hits[2].0).abs() * s.seconds();
    assert!(off < 0.004, "the platter rests on the hit: {off} s off");
    // with the notches off it stays where it is let go
    r.app.sh.t.set(F_DETENT, 0);
    r.app.sim.grab();
    r.app.sim.turn(-0.06, 0.2);
    r.seconds(0.4);
    r.app.sim.release();
    r.seconds(1.0);
    let off = (dig(&r) - hits[2].0) * s.seconds();
    assert!(off < -0.012, "no pull with Flip notch at 0: {off}");
}

#[test]
fn flip_pads_take_places_and_play_them_tuned_held_and_choked() {
    let mut r = flip("TONE");
    r.app.sim.grab();
    r.app.sim.turn(dig_rads(12_000.0), 0.3);
    r.seconds(0.6);
    r.tap(0);
    assert!((chops(&r)[0] - 0.25).abs() < 0.002 && r.app.status.contains("CHOP 1 PINNED"), "{:?}", chops(&r));
    assert_eq!(r.app.sh.out.flip_plays.load(Relaxed), 0, "taking a place does not play it");
    r.app.sim.turn(dig_rads(12_000.0), 0.3);
    r.seconds(0.6);
    r.tap(1);
    assert!((chops(&r)[1] - 0.5).abs() < 0.002);
    r.app.sim.release();
    r.seconds(0.4);
    r.take();
    // pad 1 plays from its place to pad 2's: a quarter of a second of the tone, then nothing
    r.tap(0);
    r.seconds(0.5);
    let x = r.take();
    assert_eq!(r.app.sh.out.flip_plays.load(Relaxed), 1);
    let c = cycles(&x[..9600]);
    assert!((87..=89).contains(&c), "440 Hz for the first fifth of a second: {c}");
    assert!(rms(&x[..9600]) > 0.3 && peak(&x[19_200..]) == 0.0, "it ends at the next pad's place");
    assert!(max_step(&x) < 0.05, "it starts and ends without a click: {}", max_step(&x));
    // held, the platter tunes the pad: seven notches up is a fifth, and the dig stays where it was
    let at = dig(&r);
    r.input.grid[0] = true;
    r.run(2);
    r.app.sim.grab();
    r.app.sim.turn(7.0 * std::f64::consts::TAU / 12.0, 0.4);
    r.seconds(0.6);
    assert_eq!(r.app.sh.flip_pitch[0].load(Relaxed), 7);
    assert_eq!(r.app.panel().tiles[0].text, "1 +7");
    r.input.grid[0] = false;
    r.run(2);
    r.app.sim.release();
    r.seconds(0.5);
    assert!((dig(&r) - at).abs() < 0.002, "the dig did not move while the pad was tuned: {} from {at}", dig(&r));
    r.take();
    r.tap(0);
    r.seconds(0.1);
    let c = cycles(&r.take()[..4800]);
    assert!((64..=68).contains(&c), "a fifth up is 659 Hz: {c} cycles in a tenth of a second");
    r.seconds(0.4);
    // without CHOKE two chops sound together; with it the new one silences the other
    r.tap(1);
    r.tap(0);
    assert_eq!(r.app.sh.out.flip_on.load(Relaxed), 0b11);
    r.seconds(0.6);
    r.touch_hit(HitId::Word(2));
    r.tap(1);
    r.tap(0);
    assert_eq!(r.app.sh.out.flip_on.load(Relaxed), 0b01);
    r.seconds(0.6);
    // HOLD: a chop sounds only while its pad is down
    r.touch_hit(HitId::Word(1));
    r.take();
    r.input.grid[1] = true;
    r.run(3);
    assert!(rms(&r.take()) > 0.2);
    r.input.grid[1] = false;
    r.run(4);
    r.take();
    r.seconds(0.2);
    assert_eq!(peak(&r.take()), 0.0, "let go, pad 2's half second is cut short");
    // CLEAR empties the pads
    r.touch_hit(HitId::Word(3));
    assert!(chops(&r).iter().all(|p| *p < 0.0) && r.app.sh.flip_pitch[0].load(Relaxed) == 0);
    r.touch_hit(HitId::Word(0));
    assert!(r.app.status.contains("NO HITS FOUND"), "AUTO on a steady tone says so: {}", r.app.status);
}

#[test]
fn flip_auto_fills_the_pads_and_a_patch_keeps_them() {
    let mut r = flip("BREAK 02");
    let hits = modes::flip::find_hits(&r.app.lib.current);
    r.touch_hit(HitId::Word(0));
    let c = chops(&r);
    assert!(r.app.status.contains("8 PADS FILLED"), "{}", r.app.status);
    assert!(c.windows(2).all(|w| w[0] >= 0.0 && w[0] < w[1]), "eight places in the order they come: {c:?}");
    assert!(c.iter().all(|p| hits.iter().any(|h| h.0 == *p)), "each on a hit that was found");
    // they are the eight strongest
    let weakest = c.iter().map(|p| hits.iter().find(|h| h.0 == *p).unwrap().1).fold(f32::MAX, f32::min);
    assert!(hits.iter().filter(|h| h.1 > weakest).count() < 8);
    r.take();
    r.tap(2);
    assert!(r.app.sh.out.flip_plays.load(Relaxed) == 1 && rms(&r.take()) > 0.01);
    r.app.sh.flip_pitch[3].store(-5, Relaxed);
    r.touch_hit(HitId::Word(2));
    let saved = r.app.instance_params();
    let mut b = Rig::new();
    b.app.restore_params(&saved);
    b.run(3);
    assert_eq!(b.app.instance_params(), saved);
    assert!(chops(&b).iter().zip(c.iter()).all(|(p, q)| (p - q).abs() < 1e-6), "the places came back with their sound: {:?}", chops(&b));
    assert_eq!(b.app.sh.flip_pitch[3].load(Relaxed), -5);
    assert_eq!(b.app.panel().words_on, [false, false, true, false]);
    // another sound on the platter empties the pads: their places were in the old one
    r.touch_hit(HitId::FootNext);
    r.run(2);
    assert!(chops(&r).iter().all(|p| *p < 0.0), "{:?}", chops(&r));
}

// ------------------------------------------------------------------ ROLL

fn roll() -> Rig {
    let mut r = Rig::new();
    r.app.set_mode(M_ROLL as usize);
    r.run(2);
    r.take();
    r
}
fn roll_hits(r: &Rig) -> u32 {
    r.app.sh.out.roll_hits.load(Relaxed)
}
/// The lines of `rate_beats` the transport crosses from beat `a` to beat `b`.
fn lines(a: f64, b: f64, rate_beats: f64) -> i64 {
    (b / rate_beats).floor() as i64 - (a / rate_beats).floor() as i64
}

#[test]
fn roll_a_held_pad_repeats_on_the_transports_grid_and_is_silent_otherwise() {
    use modes::roll::RATE_BEATS;
    let mut r = roll();
    r.app.toggle_play();
    r.seconds(1.0);
    assert!(peak(&r.take()) == 0.0 && roll_hits(&r) == 0, "no pad, no hit");
    assert_eq!(r.app.sh.get(RO_RATE), 3, "it opens on sixteenths");
    // the hat held for two seconds: a hit on every sixteenth the transport crosses, the first on a line
    let a = r.app.transport.snap().beat;
    r.input.grid[2] = true;
    r.seconds(2.0);
    let b = r.app.transport.snap().beat;
    r.input.grid[2] = false;
    let x = r.take();
    assert_eq!(roll_hits(&r) as i64, lines(a, b, RATE_BEATS[3]), "from beat {a} to {b}");
    let first = x.iter().position(|v| *v != 0.0).expect("it sounds");
    let bps = r.app.transport.bpm() as f64 / 60.0 / 48_000.0;
    let at = (a + first as f64 * bps) / RATE_BEATS[3];
    assert!((at - at.round()).abs() < 0.002, "the first hit is on a sixteenth, not as the pad goes down: {at}");
    r.seconds(1.0);
    let before = roll_hits(&r);
    r.take();
    r.seconds(0.5);
    assert!(roll_hits(&r) == before && peak(&r.take()) == 0.0, "let go, it stops and the last hit dies away");
    // every rate
    for (i, rb) in RATE_BEATS.iter().enumerate() {
        r.app.sh.t.set(RO_RATE, i as i32);
        r.run(2);
        let (a, n0) = (r.app.transport.snap().beat, roll_hits(&r));
        r.input.grid[0] = true;
        r.seconds(1.5);
        let b = r.app.transport.snap().beat;
        r.input.grid[0] = false;
        r.run(2);
        let got = (roll_hits(&r) - n0) as i64;
        assert!((got - lines(a, b, *rb)).abs() <= 1, "{}: {got} hits for {} lines", modes::roll::RATES[i], lines(a, b, *rb));
    }
    // two pads roll together; MUTE is silence
    r.app.sh.t.set(RO_RATE, 3);
    r.run(2);
    let n0 = roll_hits(&r);
    let a = r.app.transport.snap().beat;
    r.input.grid[0] = true;
    r.input.grid[1] = true;
    r.seconds(1.0);
    let b = r.app.transport.snap().beat;
    assert_eq!((roll_hits(&r) - n0) as i64, 2 * lines(a, b, 0.25));
    r.touch_hit(HitId::Word(0));
    let n0 = roll_hits(&r);
    r.seconds(0.6);
    r.take();
    r.seconds(0.5);
    assert!(roll_hits(&r) == n0 && peak(&r.take()) == 0.0);
}

#[test]
fn roll_the_platter_clicks_from_rate_to_rate_with_a_wall_at_each_end() {
    use modes::roll::NOTCH;
    let mut r = roll();
    let a0 = r.app.reading.angle;
    // two notches on: 1/32
    r.app.sim.grab();
    r.app.sim.turn(2.0 * NOTCH, 0.3);
    r.seconds(0.5);
    assert_eq!(r.app.sh.get(RO_RATE), 5);
    assert_eq!(r.app.panel().left.split_whitespace().nth(1), Some("1/32"));
    // let go a third of a notch short of 1/64: it falls back into 1/32
    r.app.sim.turn(0.3 * NOTCH, 0.2);
    r.seconds(0.3);
    r.app.sim.release();
    r.seconds(1.5);
    assert!((r.app.reading.angle - a0 - 2.0 * NOTCH).abs() < 0.02, "it rests in the notch: {}", (r.app.reading.angle - a0) / NOTCH);
    assert_eq!(r.app.sh.get(RO_RATE), 5);
    // past the last rate there is a wall: let go far beyond it, the platter comes back to 1/64
    r.app.sim.grab();
    r.app.sim.turn(2.5 * NOTCH, 0.3);
    r.seconds(0.5);
    assert_eq!(r.app.sh.get(RO_RATE), 6);
    r.app.sim.release();
    r.seconds(2.0);
    assert!((r.app.reading.angle - a0 - 3.0 * NOTCH).abs() < 0.03, "back on 1/64: {}", (r.app.reading.angle - a0) / NOTCH);
    // all the way back: 1/4, and no further
    r.app.sim.grab();
    r.app.sim.turn(-8.0 * NOTCH, 0.6);
    r.seconds(0.8);
    assert_eq!(r.app.sh.get(RO_RATE), 0);
    r.app.sim.release();
    r.seconds(2.0);
    assert!((r.app.reading.angle - a0 + 3.0 * NOTCH).abs() < 0.03);
    // the row changed in the menu: the notch the platter is in is now that rate
    r.app.sh.t.set(RO_RATE, 4);
    r.run(3);
    assert_eq!(r.app.sh.get(RO_RATE), 4, "the platter does not take the row back");
    r.app.sim.grab();
    r.app.sim.turn(NOTCH, 0.2);
    r.seconds(0.4);
    assert_eq!(r.app.sh.get(RO_RATE), 5);
    // turning while a pad is held runs the roll through the rates
    r.app.toggle_play();
    r.input.grid[2] = true;
    r.app.sim.turn(-5.0 * NOTCH, 1.5);
    let mut seen = Vec::new();
    for _ in 0..50 {
        r.run(1);
        let v = r.app.sh.get(RO_RATE);
        if seen.last() != Some(&v) {
            seen.push(v);
        }
    }
    assert_eq!(seen, vec![5, 4, 3, 2, 1, 0], "every rate on the way down");
}

#[test]
fn roll_the_spin_is_the_loudness_and_the_left_hand_the_pitch() {
    let mut r = roll();
    // stopped: the first hit comes as the pad goes down, the rest at the project's tempo
    r.input.grid[5] = true;
    r.run(1);
    assert_eq!(roll_hits(&r), 1, "the first hit comes at once");
    r.input.grid[5] = false;
    r.seconds(0.5);
    let x = r.take();
    assert!(x[0] != 0.0 || x[1] != 0.0, "from the first sample");
    // the platter at rest: half loudness with Roll accent at 50
    assert!((r.app.sh.out.roll_gain.get() - 0.5).abs() < 0.01, "{}", r.app.sh.out.roll_gain.get());
    let quiet = peak(&x);
    let long = x.iter().rposition(|v| v.abs() > 1e-3).unwrap();
    // FULL: every hit as loud as it gets
    r.touch_hit(HitId::Word(1));
    r.input.grid[5] = true;
    r.run(1);
    r.input.grid[5] = false;
    r.seconds(0.5);
    let loud = peak(&r.take());
    assert!((loud / quiet - 2.0).abs() < 0.05, "twice the level: {quiet} then {loud}");
    r.touch_hit(HitId::Word(1));
    // spun by hand at 60 rpm or more, a hit is full
    r.app.sh.t.set(RO_DETENT, 0);
    r.app.sim.grab();
    r.app.sim.turn(8.0, 0.8);
    r.run(6);
    r.input.grid[5] = true;
    r.run(1);
    r.input.grid[5] = false;
    assert!(r.app.sh.out.roll_gain.get() > 0.99, "{}", r.app.sh.out.roll_gain.get());
    r.app.sh.t.set(RO_DETENT, 60);
    r.app.sim.release();
    r.seconds(3.0);
    assert!(r.app.reading.velocity.abs() < 0.01, "at rest again");
    r.take();
    // the left hand right over its sensor: an octave up with Roll hand pitch at 12, so the rim shot is half as long
    r.input.hands = [1.0, 0.0];
    r.run(1);
    r.input.grid[5] = true;
    r.run(1);
    r.input.grid[5] = false;
    r.seconds(0.5);
    assert_eq!(r.app.sh.out.roll_semis.get(), 12.0);
    let x = r.take();
    let short = x.iter().rposition(|v| v.abs() > 1e-3).unwrap() - x.iter().position(|v| *v != 0.0).unwrap();
    assert!((short as f32 / long as f32 - 0.5).abs() < 0.1, "{short} samples for {long}");
    // DOWN turns the hand over
    r.touch_hit(HitId::Word(2));
    r.input.grid[5] = true;
    r.run(1);
    r.input.grid[5] = false;
    r.run(1);
    assert_eq!(r.app.sh.out.roll_semis.get(), -12.0);
}

#[test]
fn roll_latch_and_any_instrument_on_the_note_bus() {
    let mut r = roll();
    r.app.toggle_play();
    r.touch_hit(HitId::Seg(1));
    assert_eq!(r.app.sh.get(RO_LATCH), 1);
    r.tap(3);
    let n0 = roll_hits(&r);
    r.seconds(1.0);
    assert!(roll_hits(&r) >= n0 + 5 && r.app.panel().tiles[3].on, "a press starts the roll and it goes on");
    r.tap(3);
    let n0 = roll_hits(&r);
    r.seconds(0.5);
    assert_eq!(roll_hits(&r), n0, "another press ends it");
    r.tap(1);
    r.touch_hit(HitId::Word(3));
    let n0 = roll_hits(&r);
    r.seconds(0.5);
    assert_eq!(roll_hits(&r), n0, "STOP ends every roll");
    // to another instrument: the notes of the scale, their loudness the spin, and none left held
    let (modbus, mixer, bus, notes) = (Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), Arc::new(crate::note_bus::NoteBus::new()));
    let synth = notes.declare_instrument("synth", "Synth").expect("an instrument");
    let mut app = ScribbleApp::new(modbus, mixer, bus, Some(Arc::clone(&notes)), Arc::new(Clock::new()));
    let mut proc = app.audio_processor().unwrap();
    app.set_mode(M_ROLL as usize);
    app.tick(&Input::default());
    assert!(app.sheet().contains(&Row::Plays), "ROLL has the Plays row");
    let h = hits(false, 0, MODES, 2).into_iter().find(|h| h.id == HitId::FootNext).unwrap();
    for _ in 0..8 {
        if app.panel().foot == "Synth" {
            break;
        }
        app.pointer(h.x as f32 + 5.0, h.y as f32 + 5.0);
        app.pointer(-1.0, -1.0);
    }
    assert_eq!(app.panel().foot, "Synth");
    app.toggle_play();
    let mut held = Input::default();
    held.grid[0] = true;
    let mut top = 0.0f32;
    for b in 0..300 {
        if b % 6 == 0 {
            app.tick(&held);
        }
        let mut buf = vec![0.0f32; 512];
        proc.process(&mut buf, 2, 48_000.0);
        top = buf.iter().fold(top, |m, v| m.max(v.abs()));
    }
    let struck = notes.inbox(synth).unwrap().strike_total();
    let want = app.sh.out.roll_hits.load(Relaxed);
    assert!(struck >= 8 && struck == want, "the instrument was sent every hit: {struck} of {want}");
    assert_eq!(top, 0.0, "and Scribble's own drums are silent");
    for b in 0..60 {
        if b % 6 == 0 {
            app.tick(&Input::default());
        }
        let mut buf = vec![0.0f32; 512];
        proc.process(&mut buf, 2, 48_000.0);
    }
    assert!(!notes.inbox(synth).unwrap().any_held(), "let go, no note is left held");
}

// ------------------------------------------------------------------ RISER

fn riser() -> Rig {
    let mut r = Rig::new();
    r.app.set_mode(M_RISER as usize);
    r.run(3);
    r.take();
    r
}
fn wound(r: &Rig) -> f32 {
    r.app.sh.out.riser_wind.get()
}
fn drops(r: &Rig) -> u32 {
    r.app.sh.out.riser_drops.load(Relaxed)
}
const TURN: f64 = std::f64::consts::TAU;

#[test]
fn riser_winding_the_platter_winds_the_build_and_unwound_it_is_silent() {
    let mut r = riser();
    r.app.toggle_play();
    r.seconds(1.0);
    assert!(peak(&r.take()) == 0.0 && wound(&r) == 0.0, "not wound, nothing is added");
    // a little over half way: 1.65 turns of the three
    r.app.sim.grab();
    r.app.sim.turn(1.65 * TURN, 1.0);
    r.seconds(1.5);
    assert!((wound(&r) - 0.55).abs() < 0.01, "{}", wound(&r));
    let x = r.take();
    assert!(rms(&x[x.len() - 24_000..]) > 0.02, "the build sounds: {}", rms(&x[x.len() - 24_000..]));
    let p = r.app.panel();
    assert!(p.left.contains("WOUND 55 %") && p.left.contains("ROLL 1/16"), "{}", p.left);
    assert_eq!(r.app.sh.out.riser_rate.load(Relaxed), 2);
    // the motor pushes back toward where it started, harder the further it is wound
    let a0 = r.app.reading.angle - 1.65 * TURN;
    match r.app.platter().unwrap().haptic {
        crate::platter::Haptic::Spring { centre, strength } => {
            assert!((centre - a0).abs() < 0.01 && (strength * 3.0 * TURN as f32 - 2.5).abs() < 0.01, "2.5 mN m at full with Riser pull at 50: {strength}")
        }
        other => panic!("{other:?}"),
    }
    // with every part out there is nothing (no sound is heard from another app here)
    for k in 0..4 {
        r.touch_hit(HitId::Word(k));
    }
    r.seconds(0.8);
    r.take();
    r.seconds(0.5);
    assert_eq!(peak(&r.take()), 0.0);
    // NOISE, ROLL and PITCH each sound alone
    for k in 1..4 {
        r.touch_hit(HitId::Word(k));
        r.seconds(0.8);
        r.take();
        r.seconds(0.7);
        let level = rms(&r.take());
        assert!(level > 0.003, "{} alone: {level}", r.app.panel().words[k]);
        r.touch_hit(HitId::Word(k));
        r.seconds(0.8);
    }
    // past full there is a wall, and the build is full
    r.app.sim.turn(2.0 * TURN, 1.0);
    r.seconds(1.5);
    assert!(wound(&r) > 0.999, "{}", wound(&r));
    assert!(matches!(r.app.platter().unwrap().haptic, crate::platter::Haptic::Stops { hi, .. } if (hi - a0 - 3.0 * TURN).abs() < 0.01));
    // Riser turns: one turn is now the whole way
    r.app.sh.t.set(RI_TURNS, 1);
    r.app.sim.turn(-3.0 * TURN, 1.0);
    r.seconds(1.5);
    assert!((wound(&r) - 0.65).abs() < 0.01, "0.65 of a turn of one: {}", wound(&r));
}

#[test]
fn riser_let_go_it_drops_on_the_bar_line_with_an_impact_and_the_platter_spins_back() {
    let mut r = riser();
    old_feel(&mut r);
    let a0 = r.app.reading.angle;
    r.app.toggle_play();
    r.seconds(0.3);
    r.app.sim.grab();
    r.app.sim.turn(2.0 * TURN, 0.8);
    r.seconds(1.0);
    assert!(r.app.transport.snap().beat < 3.0);
    r.app.sim.release();
    r.run(12);
    assert_eq!(r.app.panel().right, "ON THE BAR");
    assert!(drops(&r) == 0 && (wound(&r) - 2.0 / 3.0).abs() < 0.02, "until the bar line the build stays: {}", wound(&r));
    assert!((r.app.reading.angle - a0 - 2.0 * TURN).abs() < 0.1, "the motor holds the platter where it was let go");
    let tick_beats = r.app.transport.bpm() as f64 / 60.0 / 30.0;
    let mut k = 0;
    while drops(&r) == 0 && k < 120 {
        r.run(1);
        k += 1;
    }
    let beat = r.app.transport.snap().beat;
    assert!(drops(&r) == 1 && beat >= 4.0 && beat < 4.0 + tick_beats + 0.01, "the drop came on the bar line: {beat}");
    r.take();
    r.run(3);
    assert!(wound(&r) < 0.01, "the build is gone at once: {}", wound(&r));
    r.seconds(0.3);
    assert!(rms(&r.take()) > 0.03, "and the impact plays");
    r.seconds(3.0);
    assert!((r.app.reading.angle - a0).abs() < 0.06, "the platter span back to where it started: {}", r.app.reading.angle - a0);
    assert_eq!(r.app.panel().right, "1 DROPS");
    r.take();
    r.seconds(0.5);
    assert_eq!(peak(&r.take()), 0.0, "and it is silent again");
    // wound again it is a new build
    r.app.sim.grab();
    r.app.sim.turn(TURN, 0.5);
    r.seconds(0.8);
    assert!((wound(&r) - 1.0 / 3.0).abs() < 0.02, "{}", wound(&r));
    // the transport stopped: DROP is at once
    r.app.toggle_play();
    r.tap(1);
    r.run(2);
    assert_eq!(drops(&r), 2);
    r.app.sim.release();
    // midi off: no impact is played
    r.seconds(3.0);
    r.take();
    r.input.performance_off = true;
    r.tap(3);
    r.seconds(0.3);
    assert_eq!(peak(&r.take()), 0.0);
}

#[test]
fn riser_build_winds_it_by_motor_and_stays_keeps_it_wound() {
    let mut r = riser();
    let a0 = r.app.reading.angle;
    r.tap(0);
    assert!(r.app.status.contains("PRESS PLAY"), "BUILD needs the transport: {}", r.app.status);
    r.app.sh.t.set(RI_BARS, 0);
    r.app.toggle_play();
    r.seconds(0.2);
    r.tap(0);
    assert!(r.app.panel().tiles[0].on && r.app.panel().right == "OVER 1 BAR");
    // it starts on the next bar line (beat 4) and is half wound at beat 6
    while r.app.transport.snap().beat < 4.0 {
        r.run(1);
    }
    assert!(wound(&r) < 0.03, "nothing before the bar line: {}", wound(&r));
    while r.app.transport.snap().beat < 6.0 {
        r.run(1);
    }
    assert!((wound(&r) - 0.5).abs() < 0.08, "the motor has wound it half way: {}", wound(&r));
    assert_eq!(drops(&r), 0);
    let tick_beats = r.app.transport.bpm() as f64 / 60.0 / 30.0;
    let mut k = 0;
    while drops(&r) == 0 && k < 200 {
        r.run(1);
        k += 1;
    }
    let beat = r.app.transport.snap().beat;
    assert!(beat >= 8.0 && beat < 8.0 + tick_beats + 0.01, "the drop ends the bar: {beat}");
    r.seconds(3.0);
    assert!((r.app.reading.angle - a0).abs() < 0.06);
    // LET GO STAYS: the motor keeps it wound until DROP, and CANCEL takes it back without a drop
    r.touch_hit(HitId::Seg(1));
    r.app.sim.grab();
    r.app.sim.turn(TURN, 0.5);
    r.seconds(0.8);
    r.app.sim.release();
    r.seconds(4.0);
    assert!(drops(&r) == 1 && (wound(&r) - 1.0 / 3.0).abs() < 0.03, "it stays wound: {}", wound(&r));
    r.take();
    r.tap(2);
    r.seconds(2.5);
    assert!(drops(&r) == 1 && wound(&r) == 0.0 && (r.app.reading.angle - a0).abs() < 0.06, "CANCEL: back, no drop");
    r.take();
    r.seconds(0.5);
    assert_eq!(peak(&r.take()), 0.0, "and no impact");
    let saved = r.app.instance_params();
    r.touch_hit(HitId::Word(1));
    let mut b = Rig::new();
    b.app.restore_params(&r.app.instance_params());
    b.run(1);
    assert_eq!(b.app.panel().words_on, [true, false, true, true], "the parts that are in come back");
    assert_ne!(saved, b.app.instance_params());
}

#[test]
fn riser_the_filter_takes_the_low_end_off_what_scribble_hears() {
    let mut r = riser();
    r.src = Src::Tone(100.0);
    for k in 1..4 {
        r.touch_hit(HitId::Word(k));
    }
    r.seconds(0.5);
    r.take();
    r.seconds(0.5);
    let dry = rms(&r.take());
    assert!((dry - 0.3536).abs() < 0.005, "unwound, what it hears passes untouched: {dry}");
    r.app.sim.grab();
    r.app.sim.turn(3.0 * TURN, 1.0);
    r.seconds(1.5);
    r.take();
    r.seconds(0.5);
    let thin = rms(&r.take());
    assert!(thin < 0.01, "full, a 100 Hz tone is gone (the high-pass is at 4 kHz): {thin}");
    r.app.sh.t.set(RI_FILTER, 0);
    r.seconds(0.3);
    r.take();
    r.seconds(0.5);
    let open = rms(&r.take());
    assert!(open > 0.34, "with Riser filter at 0 it passes: {open}");
    assert_eq!(r.app.panel().foot, "NOTHING", "the foot names what it hears (nothing is chosen in this rig)");
}

// ------------------------------------------------------------------ PHASE

fn phase() -> Rig {
    let mut r = Rig::new();
    r.app.set_mode(M_PHASE as usize);
    r.run(3);
    r.take();
    r
}
fn phase_notes(r: &Rig) -> [u32; 2] {
    std::array::from_fn(|c| r.app.sh.out.phase_notes[c].load(Relaxed))
}
fn phase_step(r: &Rig) -> [u32; 2] {
    std::array::from_fn(|c| r.app.sh.out.phase_step[c].load(Relaxed))
}
/// The offset as the screen says it: "SECOND IS +2.50 STEPS ON".
fn phase_off(r: &Rig) -> f32 {
    r.app.panel().left.split_whitespace().nth(2).unwrap().parse().unwrap()
}
const NOTCH16: f64 = std::f64::consts::TAU / 16.0;

#[test]
fn phase_two_copies_play_the_sequence_and_the_platter_moves_the_second() {
    let mut r = phase();
    r.seconds(0.5);
    assert!(peak(&r.take()) == 0.0 && phase_notes(&r) == [0, 0], "stopped and untouched, nothing sounds");
    assert_eq!(r.app.platter().unwrap().rpm, 0.0);
    // running with no offset: the opening sequence has a note on each of its eight steps, both copies play each
    r.app.toggle_play();
    let a = r.app.transport.snap().beat;
    r.seconds(2.0);
    let b = r.app.transport.snap().beat;
    let steps = ((b * 4.0).floor() - (a * 4.0).floor()) as u32 + 1;
    assert_eq!(phase_notes(&r), [steps, steps], "a note a sixteenth from each, from beat {a} to {b}");
    assert!(rms(&r.take()) > 0.02);
    assert_eq!(phase_step(&r)[0], phase_step(&r)[1], "on the same step");
    assert_eq!(phase_off(&r), 0.0);
    // two notches and a half on: the second copy is two or three steps ahead, between the first one's steps
    r.app.sim.grab();
    r.app.sim.turn(2.5 * NOTCH16, 0.4);
    r.seconds(0.6);
    assert!((phase_off(&r) - 2.5).abs() < 0.02, "{}", phase_off(&r));
    let s = phase_step(&r);
    let ahead = (s[1] + 8 - s[0]) % 8;
    assert!(ahead == 2 || ahead == 3, "{s:?}");
    // the offset does not change how many notes each plays
    let (n0, a) = (phase_notes(&r), r.app.transport.snap().beat);
    r.seconds(2.0);
    let b = r.app.transport.snap().beat;
    let n1 = phase_notes(&r);
    let steps = ((b * 4.0).floor() - (a * 4.0).floor()) as i64;
    assert_eq!((n1[0] - n0[0]) as i64, steps);
    assert!(((n1[1] - n0[1]) as i64 - steps).abs() <= 1);
    // stopped, the platter steps the second copy through the sequence by hand
    r.app.toggle_play();
    r.seconds(0.5);
    let n0 = phase_notes(&r);
    r.app.sim.turn(4.0 * NOTCH16, 0.5);
    r.seconds(0.8);
    let n1 = phase_notes(&r);
    assert_eq!((n1[0] - n0[0], n1[1] - n0[1]), (0, 4), "four steps of the second copy, none of the first");
}

#[test]
fn phase_notches_where_the_copies_lock_free_between_and_lock_reset() {
    let mut r = phase();
    let a0 = r.app.reading.angle;
    // let go 0.05 rad short of the third notch: it is pulled onto it
    r.app.sim.grab();
    r.app.sim.turn(3.0 * NOTCH16 - 0.05, 0.3);
    r.seconds(0.5);
    r.app.sim.release();
    r.seconds(1.5);
    assert!((r.app.reading.angle - a0 - 3.0 * NOTCH16).abs() < 0.006, "{}", (r.app.reading.angle - a0) / NOTCH16);
    assert!((phase_off(&r) - 3.0).abs() < 0.015, "{}", phase_off(&r));
    // half way between two notches it stays where it is put
    r.app.sim.grab();
    r.app.sim.turn(0.5 * NOTCH16, 0.3);
    r.seconds(0.5);
    r.app.sim.release();
    r.seconds(1.5);
    assert!((phase_off(&r) - 3.5).abs() < 0.03, "free between the notches: {}", phase_off(&r));
    // LOCK takes it to the nearest notch
    r.app.sim.grab();
    r.app.sim.turn(0.2 * NOTCH16, 0.2);
    r.seconds(0.4);
    // (pressed with the hand still on, it waits for the hand to let go)
    r.touch_hit(HitId::Word(0));
    assert!(r.app.panel().words_on[0] && (phase_off(&r) - 3.7).abs() < 0.02);
    r.app.sim.release();
    r.seconds(1.5);
    assert!((phase_off(&r) - 4.0).abs() < 0.015, "3.7 goes to 4: {}", phase_off(&r));
    assert_eq!(r.app.panel().words_on[0], false, "and LOCK is done");
    // RESET: where the platter is now is no offset; the platter does not move
    let here = r.app.reading.angle;
    r.touch_hit(HitId::Word(1));
    r.run(2);
    assert!(phase_off(&r) == 0.0 && (r.app.reading.angle - here).abs() < 0.002);
    // the offset goes round the sequence: nine steps on of eight is one step on
    r.app.sim.grab();
    r.app.sim.turn(9.0 * NOTCH16, 0.6);
    r.seconds(0.9);
    assert!((phase_off(&r) - 1.0).abs() < 0.02, "{}", phase_off(&r));
}

#[test]
fn phase_half_double_split_and_drift() {
    let mut r = phase();
    r.app.toggle_play();
    r.seconds(0.5);
    // DOUBLE: the second copy plays two notes to the first one's one; HALF: one to two
    r.touch_hit(HitId::Word(3));
    assert_eq!(r.app.sh.get(PH_SPEED), 2);
    r.run(2);
    let n0 = phase_notes(&r);
    r.seconds(3.0);
    let n1 = phase_notes(&r);
    let (one, two) = ((n1[0] - n0[0]) as i64, (n1[1] - n0[1]) as i64);
    assert!((two - 2 * one).abs() <= 2, "{one} and {two}");
    r.touch_hit(HitId::Word(2));
    assert_eq!(r.app.sh.get(PH_SPEED), 0);
    r.run(2);
    let n0 = phase_notes(&r);
    r.seconds(3.0);
    let n1 = phase_notes(&r);
    let (one, two) = ((n1[0] - n0[0]) as i64, (n1[1] - n0[1]) as i64);
    assert!((one - 2 * two).abs() <= 2, "{one} and {two}");
    r.touch_hit(HitId::Word(2));
    assert_eq!(r.app.sh.get(PH_SPEED), 1);
    // PAN SPLIT (the rig records the left side): the second copy leaves the left; MIDDLE has both
    r.app.sim.grab();
    r.app.sim.turn(0.5 * NOTCH16, 0.2);
    r.seconds(1.0);
    assert_eq!(r.app.sh.get(PH_PAN), 1, "it opens split");
    r.take();
    r.seconds(3.0);
    let split = rms(&r.take());
    r.touch_hit(HitId::Seg(0));
    r.seconds(1.0);
    r.take();
    r.seconds(3.0);
    let middle = rms(&r.take());
    let ratio = (split / middle).powi(2);
    assert!(ratio > 0.3 && ratio < 0.7, "one copy has about half the energy of two: {ratio}");
    r.app.sim.release();
    r.touch_hit(HitId::Word(1));
    // DRIFT: sixty steps a minute is a step a second, by motor, and a hand stops it
    r.app.sh.t.set(PH_DRIFT, 60);
    r.seconds(4.0);
    assert!((phase_off(&r) - 4.0).abs() < 0.3, "four seconds, four steps: {}", phase_off(&r));
    assert_eq!(r.app.panel().right, "DRIFT 60/MIN");
    r.app.sim.grab();
    r.seconds(0.2);
    let held = phase_off(&r);
    r.seconds(2.0);
    assert!((phase_off(&r) - held).abs() < 0.02, "a hand on the platter wins");
    r.app.sim.release();
    r.seconds(2.0);
    assert!((phase_off(&r) - held - 2.0).abs() < 0.3, "let go, it drifts on from there: {}", phase_off(&r));
    // stopped, it does not drift (it would play the second copy by itself)
    r.app.toggle_play();
    r.seconds(0.5);
    let (at, n0) = (phase_off(&r), phase_notes(&r));
    r.seconds(3.0);
    assert!((phase_off(&r) - at).abs() < 0.05 && phase_notes(&r) == n0);
}

#[test]
fn phase_pads_write_the_own_sequence_or_it_plays_steps_pattern() {
    let mut r = phase();
    let seq = |r: &Rig| -> Vec<u8> { (0..16).map(|k| r.app.sh.phase_seq[k].load(Relaxed)).collect() };
    assert_eq!(seq(&r)[..8], modes::phase::OPENING[..8]);
    // a pad writes its note on the next step and sounds it; L1 + pad writes a rest
    r.tap(6);
    r.tap(0);
    assert_eq!(seq(&r)[..3], [7, 1, 5]);
    assert!(rms(&r.take()) > 0.005, "the pad's note is heard as it is written");
    r.input.shoulders[0] = true;
    r.tap(3);
    r.input.shoulders[0] = false;
    assert_eq!(seq(&r)[..4], [7, 1, 0, 2]);
    assert!(r.app.panel().hint.contains("STEP 4"), "{}", r.app.panel().hint);
    // the rest is not played
    r.app.toggle_play();
    let a = r.app.transport.snap().beat;
    r.seconds(60.0 / r.app.transport.bpm() * 2.0 - 0.1);
    let b = r.app.transport.snap().beat;
    assert!(a < 0.2 && b > 1.76 && b < 2.0, "eight sixteenths: {a} to {b}");
    assert_eq!(phase_notes(&r), [7, 7], "seven notes and a rest in the eight steps");
    // Phase length: four steps
    r.app.sh.t.set(PH_LEN, 4);
    r.run(4);
    assert!(phase_step(&r)[0] < 4 && r.app.panel().sub.starts_with("4 STEPS"));
    // STEP's pattern: two notes in a bar of sixteen, and the pads leave it alone
    r.touch_hit(HitId::FootNext);
    assert_eq!((r.app.sh.get(PH_SRC), r.app.panel().foot.as_str()), (1, "STEP"));
    r.app.sh.step_cells[0].store(0b1, Relaxed);
    r.app.sh.step_cells[8].store(0b110, Relaxed);
    r.run(2);
    let (n0, a) = (phase_notes(&r), r.app.transport.snap().beat);
    while r.app.transport.snap().beat < (a / 4.0).floor() * 4.0 + 8.0 {
        r.run(1);
    }
    let n1 = phase_notes(&r);
    assert!((3..=6).contains(&(n1[0] - n0[0])) && n1[0] - n0[0] == n1[1] - n0[1], "three notes a bar from each: {n0:?} to {n1:?}");
    r.tap(2);
    assert!(r.app.status.contains("WRITTEN IN STEP") && r.app.sh.step_cells[0].load(Relaxed) == 0b1);
    // a patch keeps the sequence and the rows
    let saved = r.app.instance_params();
    let mut b = Rig::new();
    b.app.restore_params(&saved);
    b.run(2);
    assert_eq!(b.app.instance_params(), saved);
    assert_eq!(seq(&b)[..4], [7, 1, 0, 2]);
    assert_eq!((b.app.sh.get(PH_SRC), b.app.sh.get(PH_LEN)), (1, 4));
}

#[test]
fn down_moves_the_mode_rail_down_and_up_moves_it_up() {
    let mut r = Rig::new();
    let start = r.app.mode();
    r.input.navigation_steps = 1;
    r.run(1);
    r.input.navigation_steps = 0;
    assert_eq!(r.app.mode(), (start + 1) % MODES, "Down is the next mode on the rail");
    r.input.navigation_steps = -1;
    r.run(1);
    r.input.navigation_steps = 0;
    assert_eq!(r.app.mode(), start, "Up is the one before");
}
