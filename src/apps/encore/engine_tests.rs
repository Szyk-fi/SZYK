//! Encore's catch and engine, measured: bar cutting, the timing pull, key snapping, the join, control capture and
//! replay, undo, mute, the duck, the limiter, silence, and no allocation on the audio path.

use super::catch::{self, Spec};
use super::engine::*;
use super::fx::{Flux, Limiter};
use super::model::*;
use super::shared::*;
use crate::apps::studio::tests::alloc_guard;
use crate::clock::{Clock, Transport};
use crate::note_bus::NoteOut;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

pub const SR: f32 = 48_000.0;
/// Frames per engine call in these tests.
pub const BLOCK: usize = 200;

/// An engine on its own link and transport, at 120 BPM (a tick is 250 frames, a beat 24 000, a bar 96 000).
pub(crate) struct Bench {
    pub sh: Arc<Shared>,
    pub eng: Box<Engine>,
    pub tr: Transport,
    pub outs: [NoteOut; LANES],
    pub l: Vec<f32>,
    pub r: Vec<f32>,
    /// Everything rendered, mono.
    pub tape: Vec<f32>,
    pub peak: f32,
}

impl Bench {
    pub(crate) fn new() -> Bench {
        let tr = Transport::new(Arc::new(Clock::new()));
        tr.set_bpm(120.0);
        let sh = Arc::new(Shared::new());
        sh.t.set(P_TEMPO, 120);
        Bench { sh, eng: Engine::new(SR), tr, outs: std::array::from_fn(|_| NoteOut::detached()), l: vec![0.0; BLOCK], r: vec![0.0; BLOCK], tape: Vec::new(), peak: 0.0 }
    }
    pub(crate) fn block_with(&mut self, ext: [&[f32]; LANES]) {
        let snap = self.tr.snap();
        self.eng.run(&self.sh, &snap, &mut self.outs, None, ext, &mut self.l, &mut self.r);
        for i in 0..BLOCK {
            self.peak = self.peak.max(self.l[i].abs()).max(self.r[i].abs());
            self.tape.push((self.l[i] + self.r[i]) * 0.5);
        }
        self.tr.end_block(BLOCK, SR);
    }
    pub(crate) fn block(&mut self) {
        self.block_with([&[]; LANES]);
    }
    /// Renders until the engine's count reaches `tick`.
    pub(crate) fn until(&mut self, tick: i64) {
        while self.eng.now() < tick {
            self.block();
        }
    }
    pub(crate) fn ticks(&mut self, n: i64) {
        let to = self.eng.now() + n;
        self.until(to);
    }
    /// Plays `note` on `lane` at the next block and holds it for `len` ticks.
    pub(crate) fn note(&mut self, lane: usize, note: u8, len: i64) {
        self.sh.keys[lane][note as usize].store(100, Relaxed);
        // the note goes down in this block (and may move the count to a bar line); its length is counted from there
        self.block();
        self.ticks(len);
        self.sh.keys[lane][note as usize].store(0, Relaxed);
        self.block();
    }
    pub(crate) fn keep(&mut self, lane: usize, bars: u8) -> u32 {
        let seq = self.sh.ask_keep(lane, bars);
        self.block();
        seq
    }
    pub(crate) fn kept(&self) -> (bool, u32) {
        let r = self.sh.out.keep_result.load(Relaxed);
        (r & 0x8000 != 0, r & 0x7FFF)
    }
    pub(crate) fn rms(&self, from: usize, to: usize) -> f32 {
        let s = &self.tape[from.min(self.tape.len())..to.min(self.tape.len())];
        (s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32).sqrt()
    }
}

fn hist_with(notes: &[(i64, i64, u8, u8)]) -> History {
    let h = History::new();
    for (on, len, note, lane) in notes {
        let slot = h.push(*on, *note, 100, *lane);
        h.close(slot, *on, *note, on + len);
    }
    h
}

fn spec(lane: u8, bars: u8, end: i64, pull: f32) -> Spec {
    Spec { lane, bars, end, now: end, pull, grid: 24, key: None }
}

#[test]
fn a_catch_is_cut_on_bar_lines_and_takes_only_its_lane() {
    // three bars of quarter notes on lane 1, one note of lane 2 in the middle
    let mut notes: Vec<(i64, i64, u8, u8)> = (0..12).map(|k| (k * 96, 40, 60 + k as u8, 1)).collect();
    notes.push((500, 40, 99, 2));
    let h = hist_with(&notes);
    let mut lp = Loop::EMPTY;
    let res = catch::catch(&h, &spec(1, 1, 768, 0.0), &mut lp);
    assert_eq!(res.notes, 4, "one bar holds the four quarter notes of the second bar");
    assert_eq!(lp.bars, 1);
    assert_eq!(lp.notes().iter().map(|n| (n.at, n.note)).collect::<Vec<_>>(), vec![(0, 64), (96, 65), (192, 66), (288, 67)]);
    let res = catch::catch(&h, &spec(1, 2, 1152, 0.0), &mut lp);
    assert_eq!((res.notes, lp.bars), (8, 2));
    assert_eq!(lp.notes()[0], Note { at: 0, len: 40, note: 64, vel: 100 });
    assert!(lp.notes().iter().all(|n| n.note != 99), "lane 2's note is not in lane 1's loop");
    // nothing was played on lane 3
    assert_eq!(catch::catch(&h, &spec(3, 4, 1152, 0.0), &mut lp), catch::Caught::default());
    assert!(lp.is_empty());
}

#[test]
fn a_note_a_little_early_is_the_downbeat_and_one_just_before_the_end_belongs_to_the_next_bar() {
    // bar 2 is ticks 384..768. A note 5 ticks before 384, and one 5 ticks before 768.
    let h = hist_with(&[(379, 30, 60, 0), (500, 30, 62, 0), (763, 30, 64, 0)]);
    let mut lp = Loop::EMPTY;
    catch::catch(&h, &spec(0, 1, 768, 1.0), &mut lp);
    assert_eq!(lp.notes().iter().map(|n| (n.at, n.note)).collect::<Vec<_>>(), vec![(0, 60), (120, 62)], "pulled onto the grid: the early note is the downbeat");
    catch::catch(&h, &spec(0, 1, 768, 0.0), &mut lp);
    assert_eq!(lp.notes().iter().map(|n| (n.at, n.note)).collect::<Vec<_>>(), vec![(116, 62), (379, 60)], "as played: it stays 5 ticks before the join");
}

#[test]
fn the_timing_pull_moves_a_start_toward_the_grid_by_its_amount() {
    assert_eq!(catch::pulled(30, 24, 0.0), 30);
    assert_eq!(catch::pulled(30, 24, 1.0), 24);
    assert_eq!(catch::pulled(30, 24, 0.5), 27);
    assert_eq!(catch::pulled(40, 24, 1.0), 48);
    assert_eq!(catch::pulled(-5, 24, 1.0), 0);
    // more pull never leaves a note further from the grid
    for p in 0..96i64 {
        let mut last = i64::MAX;
        for k in 0..=10 {
            let q = catch::pulled(p, 24, k as f32 / 10.0);
            let d = (q - ((p + 12).div_euclid(24) * 24)).abs();
            assert!(d <= last, "start {p}, pull {k}/10: {d} ticks off after {last}");
            last = d;
        }
    }
}

#[test]
fn kept_notes_move_into_the_key_and_drum_hits_do_not() {
    // C major: C# goes down to C, F# down to F (the lower of two equally near), B stays
    assert_eq!(snap_to_scale(61, 0, 1), 60);
    assert_eq!(snap_to_scale(66, 0, 1), 65);
    assert_eq!(snap_to_scale(71, 0, 1), 71);
    for scale in 0..16 {
        for root in 0..12 {
            for n in 0..128 {
                let s = snap_to_scale(n, root, scale);
                assert!(in_scale(s, root, scale) || s == 0 || s == 127, "scale {scale} root {root}: {n} -> {s}");
                assert!((s - n).abs() <= 6);
            }
        }
    }
    let h = hist_with(&[(384, 30, 61, 0), (480, 30, 66, 0), (576, 30, 37, 0)]);
    let mut lp = Loop::EMPTY;
    catch::catch(&h, &Spec { key: Some((0, 1)), ..spec(0, 1, 768, 0.0) }, &mut lp);
    assert_eq!(lp.notes().iter().map(|n| n.note).collect::<Vec<_>>(), vec![60, 65, 36]);
    catch::catch(&h, &spec(0, 1, 768, 0.0), &mut lp);
    assert_eq!(lp.notes().iter().map(|n| n.note).collect::<Vec<_>>(), vec![61, 66, 37], "a HITS lane is left as played");
}

#[test]
fn a_held_note_is_kept_up_to_now_and_no_note_outlasts_the_loop() {
    let h = History::new();
    h.push(400, 60, 90, 0); // still held
    let slot = h.push(420, 62, 90, 0);
    h.close(slot, 420, 62, 420 + 5000); // far longer than a bar
    let mut lp = Loop::EMPTY;
    catch::catch(&h, &Spec { now: 800, ..spec(0, 1, 768, 0.0) }, &mut lp);
    assert_eq!(lp.notes()[0], Note { at: 16, len: 381, note: 60, vel: 90 }, "held from 400 to now, capped at the loop less 3 ticks");
    assert_eq!(lp.notes()[1].len, 381);
}

#[test]
fn the_hands_are_kept_with_their_lane_and_the_line_meets_itself_at_the_join() {
    let h = History::new();
    // a rising ramp of the left hand over bar 2 while lane 1 was held; the right hand away; lane 2 held in bar 3
    for i in 0..CTL_PER_BAR as i64 {
        h.write_ctl(CTL_PER_BAR as i64 + i, 1, [(i * 5) as u8, CTL_NONE]);
        h.write_ctl(2 * CTL_PER_BAR as i64 + i, 2, [200, 100]);
    }
    let mut lp = Loop::EMPTY;
    let res = catch::catch(&h, &spec(1, 1, 768, 0.0), &mut lp);
    assert_eq!((res.notes, res.points), (0, CTL_PER_BAR), "a take of hand movement alone is still a take");
    assert_eq!(lp.ctl[0][0], 0);
    assert_eq!(lp.ctl[0][20], 100);
    assert!(lp.ctl[1][..CTL_PER_BAR].iter().all(|v| *v == CTL_NONE));
    // the last eighth of a bar comes back toward the first point: the step at the join is small
    let last = lp.ctl[0][CTL_PER_BAR - 1] as i32;
    assert!(last < 60, "the ramp ended at 235; after the blend the last point is {last}");
    for i in 1..CTL_PER_BAR {
        let step = (lp.ctl[0][i] as i32 - lp.ctl[0][i - 1] as i32).abs();
        assert!(step <= 40, "step of {step} at point {i}");
    }
    // lane 2's bar is its own
    catch::catch(&h, &spec(2, 1, 1152, 0.0), &mut lp);
    assert!(lp.ctl[0][..CTL_PER_BAR - 6].iter().all(|v| *v == 200) && lp.ctl[1][..CTL_PER_BAR].iter().all(|v| *v == 100));
    // and lane 1 has nothing there
    assert_eq!(catch::catch(&h, &spec(1, 1, 1152, 0.0), &mut lp).points, 0);
}

#[test]
fn layer_keeps_the_old_loop_under_the_new_take() {
    let mut old = Loop::EMPTY;
    old.bars = 1;
    old.push(Note { at: 0, len: 20, note: 36, vel: 100 });
    old.push(Note { at: 192, len: 20, note: 38, vel: 100 });
    let mut new = Loop::EMPTY;
    new.bars = 2;
    new.push(Note { at: 96, len: 20, note: 42, vel: 80 });
    new.push(Note { at: 0, len: 20, note: 36, vel: 90 });
    assert!(!catch::layer(&mut new, &old));
    let got: Vec<(u16, u8)> = new.notes().iter().map(|n| (n.at, n.note)).collect();
    assert_eq!(got, vec![(0, 36), (96, 42), (192, 38), (384, 36), (576, 38)], "the one-bar loop is repeated under the two-bar take, without doubling the note they share");
}

#[test]
fn a_loop_survives_its_text_form_and_bad_text_is_refused() {
    let mut lp = Loop::EMPTY;
    lp.bars = 2;
    lp.push(Note { at: 10, len: 40, note: 61, vel: 99 });
    lp.push(Note { at: 700, len: 67, note: 30, vel: 1 });
    for i in 0..96 {
        lp.ctl[0][i] = if i < 30 { (i * 3) as u8 } else { CTL_NONE };
        lp.ctl[1][i] = 77;
    }
    assert_eq!(Loop::from_text(&lp.to_text()), Some(lp));
    assert_eq!(Loop::from_text("0"), Some(Loop::EMPTY));
    for bad in ["", "3|", "2|900,10,60,100", "1|0,10,200,100", "1|0,10,60,0", "x", "1|0,10,60,100|zzx4"] {
        assert_eq!(Loop::from_text(bad), None, "{bad:?}");
    }
}

#[test]
fn a_new_engine_with_a_band_loaded_is_silent_until_something_is_played() {
    let mut b = Bench::new();
    let mut lp = Loop::EMPTY;
    lp.bars = 1;
    lp.push(Note { at: 0, len: 40, note: 36, vel: 110 });
    b.sh.put_loop(0, &lp);
    b.ticks(4 * BAR_TICKS);
    assert_eq!(b.peak, 0.0, "stopped: the loaded loop does not play");
    b.tr.start();
    b.ticks(2 * BAR_TICKS);
    assert!(b.peak > 0.05, "PLAY: the kick is heard (peak {})", b.peak);
    b.tr.stop();
    b.ticks(4 * BAR_TICKS);
    b.peak = 0.0;
    b.ticks(BAR_TICKS);
    assert!(b.peak < 1e-4, "stopped again: silence after the tails ({})", b.peak);
}

#[test]
fn what_was_just_played_becomes_the_loop_and_plays_again_in_time() {
    let mut b = Bench::new();
    b.sh.t.set(P_PULL, 100);
    // lane 2 (bass): four notes a beat apart; the first, out of silence, becomes a downbeat
    b.ticks(100);
    b.note(1, 45, 40);
    let first = b.sh.hist.get(0).unwrap();
    assert_eq!(first.on.rem_euclid(BAR_TICKS), 0, "the first note is a downbeat (tick {})", first.on);
    for (k, p) in [48u8, 52, 55].iter().enumerate() {
        b.until(first.on + (k as i64 + 1) * 96 - 1);
        b.note(1, *p, 40);
    }
    b.until(first.on + BAR_TICKS + 20);
    b.keep(1, 1);
    let (ok, n) = b.kept();
    assert!(ok && n == 4, "kept {n} notes");
    let lp = *b.eng.lane_loop(1);
    assert_eq!(lp.notes().iter().map(|n| (n.at, n.note)).collect::<Vec<_>>(), vec![(0, 45), (96, 48), (192, 52), (288, 55)]);
    assert_eq!(b.sh.loops[1].load(), lp, "the screen sees the same loop");
    // the app starts the transport when a keep succeeds; the loop carries on from where the player is
    b.sh.keep_start.store(true, Relaxed);
    b.tr.start();
    b.block();
    let end = first.on + BAR_TICKS;
    b.until(end + BAR_TICKS);
    let t0 = b.tape.len();
    // one bar later the loop plays by itself: four notes, each loud at its beat and quieter before the next
    b.until(end + 2 * BAR_TICKS);
    let bar = &b.tape[t0..];
    assert!(bar.len() >= 95_000);
    for k in 0..4 {
        let at = k * 24_000;
        let hit = (bar[at + 600..at + 6000].iter().map(|x| x * x).sum::<f32>() / 5400.0).sqrt();
        let gap = (bar[at + 20_000..at + 23_500].iter().map(|x| x * x).sum::<f32>() / 3500.0).sqrt();
        assert!(hit > 0.02 && hit > gap * 3.0, "beat {k}: note {hit:.4}, gap {gap:.4}");
    }
}

#[test]
fn a_keep_asked_in_the_last_beat_waits_for_the_bar_line() {
    let mut b = Bench::new();
    b.until(BAR_TICKS + 10);
    b.note(3, 72, 30);
    let on = b.sh.hist.get(0).unwrap().on;
    // 40 ticks before the next bar line
    b.until(on + BAR_TICKS - 40);
    let seq = b.keep(3, 1);
    assert_eq!(b.sh.out.waiting.load(Relaxed), 1, "it waits");
    assert_ne!(b.sh.out.keep_result.load(Relaxed) >> 16, seq);
    b.until(on + BAR_TICKS + 2);
    assert_eq!(b.sh.out.waiting.load(Relaxed), 0);
    let (ok, n) = b.kept();
    assert!(ok && n == 1);
    assert_eq!(b.sh.out.keep_end.load(Relaxed), on + BAR_TICKS);
    assert_eq!(b.eng.lane_loop(3).bars, 1);
    // nothing played: the answer says so and the lane is left alone
    b.until(on + 5 * BAR_TICKS + 50);
    b.keep(2, 1);
    assert_eq!(b.kept(), (false, 0));
    assert!(b.eng.lane_loop(2).is_empty());
}

#[test]
fn undo_takes_back_the_last_keep_and_then_the_one_before() {
    let mut b = Bench::new();
    b.until(BAR_TICKS + 5);
    b.note(3, 72, 30);
    let on = b.sh.hist.get(0).unwrap().on;
    b.until(on + BAR_TICKS + 5);
    b.keep(3, 1);
    let first = *b.eng.lane_loop(3);
    assert_eq!(first.n, 1);
    // the app starts the band when a keep succeeds
    b.sh.keep_start.store(true, Relaxed);
    b.tr.start();
    b.block();
    b.note(3, 76, 30);
    b.note(3, 79, 30);
    b.until(on + 2 * BAR_TICKS + 5);
    b.keep(3, 1);
    assert_eq!(b.eng.lane_loop(3).n, 2);
    assert_eq!(b.sh.out.undo_depth.load(Relaxed), 2);
    b.sh.undo.fetch_add(1, Relaxed);
    b.block();
    assert_eq!(*b.eng.lane_loop(3), first, "back to the first keep");
    assert_eq!(b.sh.loops[3].load(), first);
    b.sh.undo.fetch_add(1, Relaxed);
    b.block();
    assert!(b.eng.lane_loop(3).is_empty(), "and then to the empty lane");
    b.sh.undo.fetch_add(1, Relaxed);
    b.block();
    assert!(b.eng.lane_loop(3).is_empty(), "nothing left to undo: nothing happens");
    // a clear can be undone too
    b.sh.put_loop(3, &first);
    b.block();
    b.sh.ask_clear(3);
    b.block();
    assert!(b.eng.lane_loop(3).is_empty());
    b.sh.undo.fetch_add(1, Relaxed);
    b.block();
    assert_eq!(*b.eng.lane_loop(3), first);
}

fn kick_loop() -> Loop {
    let mut lp = Loop::EMPTY;
    lp.bars = 1;
    for k in 0..4 {
        lp.push(Note { at: k * 96, len: 20, note: KICK_NOTE, vel: 120 });
    }
    lp
}

#[test]
fn a_muted_lane_stops_sounding_and_can_still_be_played_and_unmuting_brings_it_back() {
    let mut b = Bench::new();
    b.sh.put_loop(0, &kick_loop());
    b.tr.start();
    b.ticks(2 * BAR_TICKS);
    assert!(b.peak > 0.05);
    b.sh.mute[0].store(true, Relaxed);
    b.ticks(2 * BAR_TICKS);
    let t0 = b.tape.len();
    b.ticks(BAR_TICKS);
    assert!(b.rms(t0, b.tape.len()) < 1e-4, "muted: silent after the tails");
    // played live, the muted lane still sounds
    b.peak = 0.0;
    b.note(0, HIT_NOTES[1], 20);
    assert!(b.peak > 0.02, "a live hit on a muted lane is heard ({})", b.peak);
    b.sh.mute[0].store(false, Relaxed);
    b.ticks(BAR_TICKS);
    let t1 = b.tape.len();
    b.ticks(BAR_TICKS);
    assert!(b.rms(t1, b.tape.len()) > 0.01, "unmuted: the loop is back");
}

#[test]
fn the_kept_hand_movement_plays_again_on_the_control_it_was_set_to() {
    let mut b = Bench::new();
    // lane 3 in the player's hands, the left hand rising over one bar (it is set to TONE)
    b.until(BAR_TICKS);
    b.sh.hand_lane.store(2, Relaxed);
    b.sh.hand_on[0].store(true, Relaxed);
    while b.eng.now() < 2 * BAR_TICKS {
        let x = (b.eng.now() - BAR_TICKS) as f32 / BAR_TICKS as f32;
        b.sh.hand[0].set(0.2 + 0.6 * x);
        b.block();
    }
    b.sh.hand_on[0].store(false, Relaxed);
    b.sh.hand_lane.store(-1, Relaxed);
    b.keep(2, 1);
    let (ok, n) = b.kept();
    assert!(ok && n == 0, "hand movement alone is kept");
    assert!(b.eng.lane_loop(2).has_ctl(0) && !b.eng.lane_loop(2).has_ctl(1));
    assert_eq!(b.sh.out.ctl[2][0].get(), -1.0, "stopped and no hand: the control is at rest");
    b.sh.keep_start.store(true, Relaxed);
    b.tr.start();
    b.until(3 * BAR_TICKS + 2);
    // a quarter and three quarters of the way round, the control is where the hand was
    b.until(3 * BAR_TICKS + 96);
    let q1 = b.sh.out.ctl[2][0].get();
    b.until(3 * BAR_TICKS + 288);
    let q3 = b.sh.out.ctl[2][0].get();
    assert!((q1 - 0.35).abs() < 0.04, "a quarter round: {q1}");
    assert!((q3 - 0.65).abs() < 0.04, "three quarters round: {q3}");
    assert_eq!(b.sh.out.ctl[2][1].get(), -1.0, "the right hand was away, so its control stays at rest");
    // a hand over the sensor takes over from the kept line while it is there
    b.sh.hand_lane.store(2, Relaxed);
    b.sh.hand_on[0].store(true, Relaxed);
    b.sh.hand[0].set(0.9);
    b.block();
    b.block();
    assert!((b.sh.out.ctl[2][0].get() - 0.9).abs() < 1e-3);
}

/// The largest sample-to-sample step in `s`.
fn max_step(s: &[f32]) -> f32 {
    s.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}

#[test]
fn the_loop_comes_round_without_a_click() {
    // A pad chord held across the join, and a bass note that restarts exactly on it: the worst cases for a click.
    for (lane, voice, notes) in [(2usize, 4, vec![(0u16, 381u16, 57u8), (0, 381, 60), (0, 381, 64)]), (1, 1, vec![(0, 381, 33)]), (0, 0, vec![(0, 60, 36), (360, 20, 36), (372, 10, 38)])] {
        let mut b = Bench::new();
        b.sh.t.set(lp(lane, L_VOICE), voice);
        b.sh.t.set(lp(lane, L_SPACE), 0);
        b.sh.t.set(lp(lane, L_ECHO), 0);
        let mut lp = Loop::EMPTY;
        lp.bars = 1;
        for (at, len, note) in notes {
            lp.push(Note { at, len, note, vel: 110 });
        }
        // a control line that would step at the join if it were not blended and slewed
        for i in 0..CTL_PER_BAR {
            lp.ctl[0][i] = (60 + i * 4) as u8;
        }
        catch::smooth_join(&mut lp.ctl[0][..CTL_PER_BAR]);
        b.sh.put_loop(lane, &lp);
        b.tr.start();
        b.ticks(4 * BAR_TICKS + 40);
        // the transport started at a bar line of the tape: joins are every 96 000 frames from the first sound
        let first = b.tape.iter().position(|x| x.abs() > 1e-6).expect("it sounds");
        let mut at_joins = 0.0f32;
        let mut elsewhere = 0.0f32;
        for bar in 1..4 {
            let j = first + bar * 96_000;
            at_joins = at_joins.max(max_step(&b.tape[j - 480..j + 480]));
            elsewhere = elsewhere.max(max_step(&b.tape[j - 60_000..j - 30_000]));
        }
        let loudest = b.tape.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        if lane == 0 {
            // drums are transients everywhere; the join must not hold a bigger step than a hit's own attack
            let attack = max_step(&b.tape[first..first + 2000]);
            assert!(at_joins <= attack * 1.5 + 0.01, "kit: step {at_joins} at the join, a hit's own attack {attack}");
        } else {
            assert!(at_joins <= elsewhere * 2.0 + 0.004, "lane {lane}: step {at_joins} at the join, {elsewhere} elsewhere (loudest sample {loudest})");
        }
        assert!(loudest > 0.02);
    }
}

#[test]
fn the_ducked_lanes_dip_under_the_kick_and_come_back() {
    let run = |duck: i32| {
        let mut b = Bench::new();
        b.sh.put_loop(0, &kick_loop());
        b.sh.t.set(lp(0, L_LEVEL), 0); // the kick itself is silent here, so only lane 2 is measured
        b.sh.t.set(lp(1, L_DUCK), duck);
        b.sh.t.set(lp(1, L_TONE), 100);
        b.sh.t.set(P_DUCKREL, 160);
        let tone: Vec<f32> = (0..BLOCK).map(|i| (i as f32 * 0.2).sin() * 0.3).collect();
        b.tr.start();
        let mut duck_peak = 0.0f32;
        while b.eng.now() < 3 * BAR_TICKS {
            b.block_with([&[], &tone, &[], &[]]);
            duck_peak = duck_peak.max(b.sh.out.duck.get());
        }
        // the last kick before the end; right after it and just before the next
        let k = b.tape.len() - 24_000 - (b.tape.len() - b.tape.iter().position(|x| x.abs() > 1e-6).unwrap_or(0)) % 24_000;
        let k = k.min(b.tape.len() - 24_000);
        (b.rms(k + 600, k + 2400), b.rms(k + 20_000, k + 23_000), duck_peak)
    };
    let (near0, far0, _) = run(0);
    let (near, far, env) = run(100);
    assert!(env > 0.8, "the envelope rises with the kick ({env})");
    assert!((near0 / far0 - 1.0).abs() < 0.05, "no duck: level steady ({near0} / {far0})");
    assert!(near < near0 * 0.35, "full duck: {near} right after the kick against {near0} without");
    assert!(far > far0 * 0.9, "and back before the next kick: {far} against {far0}");
    let (half, _, _) = run(50);
    assert!(half > near && half < near0, "half the depth dips less ({near} < {half} < {near0})");
}

#[test]
fn the_limiter_never_lets_a_sample_past_the_ceiling() {
    // the limiter alone, against steps, spikes and noise far over full scale
    let mut lim = Limiter::new();
    lim.prepare(SR);
    let mut seed = 12345u32;
    for i in 0..200_000 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let x = ((seed >> 8) as f32 / 8_388_608.0 - 1.0) * if i % 5000 < 50 { 40.0 } else { 3.0 };
        let (mut a, mut b) = (x, -x * 0.7);
        lim.run(&mut a, &mut b, 0.891);
        assert!(a.abs() <= 0.891 + 1e-6 && b.abs() <= 0.891 + 1e-6, "sample {i}: {a} {b}");
    }
    let (mut a, mut b) = (f32::NAN, f32::INFINITY);
    lim.run(&mut a, &mut b, 0.891);
    assert!(a == 0.0 && b == 0.0, "a bad sample is silence");
    // the whole engine, everything turned up, four lanes fed a signal five times full scale
    for ceil in [-12, -1, 0] {
        let mut b = Bench::new();
        b.sh.t.set(P_CEIL, ceil);
        b.sh.t.set(P_MASTER, 100);
        for l in 0..LANES {
            b.sh.t.set(lp(l, L_LEVEL), 100);
            b.sh.t.set(lp(l, L_SPACE), 100);
            b.sh.t.set(lp(l, L_ECHO), 100);
            b.sh.put_loop(l, &kick_loop());
        }
        b.sh.t.set(P_ECHOFB, 90);
        let hot: Vec<f32> = (0..BLOCK).map(|i| if i % 7 < 3 { 5.0 } else { -5.0 }).collect();
        b.tr.start();
        for _ in 0..600 {
            b.block_with([&hot, &hot, &hot, &hot]);
        }
        let limit = 10f32.powf(ceil as f32 / 20.0);
        assert!(b.peak <= limit + 1e-6 && b.peak <= 1.0, "ceiling {ceil} dB: peak {}", b.peak);
        assert!(b.peak > limit * 0.9, "and it is reached ({})", b.peak);
        assert!(b.sh.out.limit.get() < 0.5, "the limiter reports its work");
    }
}

#[test]
fn a_first_note_out_of_silence_is_a_downbeat_only_while_stopped() {
    let mut b = Bench::new();
    b.until(BAR_TICKS + 150);
    b.note(3, 72, 10);
    assert_eq!(b.sh.hist.get(0).unwrap().on, 2 * BAR_TICKS, "the count jumped to the next bar line");
    // a second note soon after is where it is played
    b.ticks(50);
    let at = b.eng.now();
    b.note(3, 74, 10);
    assert!((b.sh.hist.get(1).unwrap().on - at).abs() <= 1);
    // while the band plays, nothing jumps
    b.tr.start();
    b.ticks(3 * BAR_TICKS + 77);
    let at = b.eng.now();
    b.note(3, 76, 10);
    assert!((b.sh.hist.get(2).unwrap().on - at).abs() <= 1, "playing: the note is where it was played");
}

#[test]
fn play_starts_every_loop_from_its_top_on_a_bar_line() {
    let mut b = Bench::new();
    b.sh.put_loop(0, &kick_loop());
    b.until(BAR_TICKS + 133);
    b.tr.start();
    b.block();
    b.block();
    b.block();
    assert_eq!(b.eng.now().div_euclid(BAR_TICKS), 2, "the count moved to the bar line at 768");
    let pos = b.sh.out.pos[0].get();
    assert!((0.0..0.02).contains(&pos), "the loop is at its top ({pos})");
    assert!(b.peak > 0.0, "and the kick on its first tick sounds");
}

#[test]
fn the_engine_never_allocates_playing_keeping_or_undoing() {
    let mut b = Bench::new();
    for l in 0..LANES {
        b.sh.put_loop(l, &kick_loop());
    }
    b.tr.start();
    b.block();
    let hot: Vec<f32> = vec![0.1; BLOCK];
    let ((), n) = alloc_guard::count(|| {
        for k in 0..3000usize {
            if k % 100 == 3 {
                b.sh.keys[k / 100 % LANES][60 + k / 100 % 12].store(100, Relaxed);
            }
            if k % 100 == 40 {
                b.sh.lift_all();
            }
            if k % 500 == 200 {
                b.sh.ask_keep(k / 500 % LANES, KEEP_BARS[k / 500 % 4]);
            }
            if k % 700 == 650 {
                b.sh.undo.fetch_add(1, Relaxed);
            }
            if k % 900 == 800 {
                b.sh.ask_clear(1);
                b.sh.panic.fetch_add(1, Relaxed);
            }
            b.sh.hand_lane.store((k / 300 % 5) as i32 - 1, Relaxed);
            b.sh.hand_on[0].store(k % 3 == 0, Relaxed);
            b.sh.hand[0].set((k % 100) as f32 / 100.0);
            b.sh.t.set(lp(k / 400 % LANES, L_MODE), (k / 150 % crate::apps::encore::modes::MODE_NAMES.len()) as i32);
            // the loop-position gestures of CHOP and REEL, on every lane in turn
            use crate::apps::encore::modes::Head;
            let head = [Head::Free, Head::Repeat { from: 96, len: 12 }, Head::Stop, Head::Scrub { to: (k * 7 % 384) as u16 }, Head::Reverse][k / 60 % 5];
            b.sh.head[k / 240 % LANES].store(head.pack((k / 60) as u32), Relaxed);
            b.sh.lane_bend[k / 90 % LANES].set((k % 7) as f32 * 0.1);
            b.sh.band_flux.store(k % 1000 > 800, Relaxed);
            b.sh.t.set(P_FLUX, (k / 250 % 4) as i32);
            let snap = b.tr.snap();
            b.eng.run(&b.sh, &snap, &mut b.outs, None, [&hot, &[], &hot, &[]], &mut b.l, &mut b.r);
            b.tr.end_block(BLOCK, SR);
        }
    });
    assert_eq!(n, 0, "the engine made {n} allocator calls");
}

#[test]
fn every_flux_pair_changes_the_sound_while_it_is_in_and_gives_it_back_unchanged() {
    for pair in 0..4 {
        let mut f = Flux::new();
        let sig = |i: usize| (i as f32 * 0.05).sin() * 0.5 + (i as f32 * 0.31).sin() * 0.2;
        // out: bit-exact
        f.prepare(false, pair, 0.3, 0.6, SR, 24_000.0);
        for i in 0..30_000 {
            assert_eq!(f.run(sig(i)), sig(i), "pair {pair}: out of circuit it passes the sound untouched");
        }
        f.prepare(true, pair, 0.3, 0.6, SR, 24_000.0);
        let mut diff = 0.0f32;
        let mut peak = 0.0f32;
        let mut step = 0.0f32;
        let mut last = sig(29_999);
        for i in 30_000..60_000 {
            let y = f.run(sig(i));
            assert!(y.is_finite());
            diff += (y - sig(i)).abs();
            peak = peak.max(y.abs());
            // CRUSH is made of steps; what must not step is the switch itself (its first samples)
            if i < if pair == 2 { 30_008 } else { 30_100 } {
                step = step.max((y - last).abs());
            }
            last = y;
        }
        assert!(diff / 30_000.0 > 0.01, "pair {pair}: in, it changes the sound (mean difference {})", diff / 30_000.0);
        assert!(peak < 4.0, "pair {pair}: bounded ({peak})");
        assert!(step < 0.12, "pair {pair}: it comes in without a step ({step})");
        f.prepare(false, pair, 0.3, 0.6, SR, 24_000.0);
        for i in 60_000..64_000 {
            f.run(sig(i));
        }
        assert_eq!(f.run(sig(64_000)), sig(64_000), "pair {pair}: and it is out again within 80 ms");
    }
}

// ---------------------------------------------------------------------------------------------------------------
// the loop's position moved by a play mode (CHOP, REEL)
// ---------------------------------------------------------------------------------------------------------------

use super::modes::{Head, M_PADS, M_REEL};

/// What the history remembers of `lane`, in time order: (tick, note, length if it has ended).
fn remembered(b: &Bench, lane: u8) -> Vec<(i64, u8, Option<i64>)> {
    let mut v: Vec<(i64, u8, Option<i64>)> = (0..HN).filter_map(|s| b.sh.hist.get(s)).filter(|h| h.lane == lane).map(|h| (h.on, h.note, h.len)).collect();
    v.sort();
    v
}

/// Sign changes in a stretch of the tape: a rough measure of pitch.
fn crossings(b: &Bench, from: usize, to: usize) -> usize {
    b.tape[from..to].windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count()
}

#[test]
fn a_loop_playing_by_itself_is_remembered_only_on_a_lane_in_chop_or_reel() {
    let mut b = Bench::new();
    b.sh.put_loop(1, &kick_loop());
    b.sh.put_loop(2, &kick_loop());
    b.sh.t.set(lp(1, L_MODE), M_PADS);
    b.sh.t.set(lp(2, L_MODE), M_REEL);
    b.tr.start();
    b.block();
    // (PLAY starts the loops on the next bar line of the count)
    let top = remembered_wait(&mut b, 2);
    b.until(top + 2 * BAR_TICKS - 2);
    assert!(remembered(&b, 1).is_empty(), "the catch is what was played, not what the loop plays");
    let r = remembered(&b, 2);
    let n = kick_loop().n as usize * 2 / kick_loop().bars as usize;
    assert!(r.len() >= n && r.len() <= n + 2, "a lane in REEL: what its loop plays is remembered ({} notes, {n} in two bars): {r:?} at {}", r.len(), b.eng.now());
    assert!(r.iter().take(r.len() - 1).all(|h| h.2.is_some()), "and each note's end");
    // on a device with no touch (the SNAP) the two modes cannot be worked, and the loop is not remembered
    b.sh.touchless.store(true, Relaxed);
    b.ticks(BAR_TICKS);
    assert_eq!(remembered(&b, 2).len(), r.len());
}

#[test]
fn a_stopped_reel_lets_the_pitch_of_the_lanes_own_voice_fall_and_then_lets_go_of_its_notes() {
    let mut b = Bench::new();
    let mut lp1 = Loop::EMPTY;
    lp1.bars = 1;
    lp1.push(Note { at: 0, len: 380, note: 69, vel: 110 });
    b.sh.t.set(lp(2, L_VOICE), 4);
    b.sh.t.set(lp(2, L_MODE), M_REEL);
    b.sh.t.set(lp(2, L_SPACE), 0);
    b.sh.t.set(lp(2, L_ECHO), 0);
    b.sh.t.set(P_FALL, 400);
    b.sh.put_loop(2, &lp1);
    b.tr.start();
    b.block();
    let top = remembered_wait(&mut b, 2);
    b.until(top + 150);
    // the pitch before the stop
    let n0 = b.tape.len();
    let before = crossings(&b, n0 - 4800, n0);
    b.sh.head[2].store(Head::Stop.pack(1), Relaxed);
    b.block();
    let stopped = b.eng.now();
    let s0 = b.tape.len();
    assert!(b.eng.own_bend(2) <= 0.0 && b.eng.own_bend(2) > -0.1, "the fall starts from the note's own pitch");
    // the bend of the lane's own voice: down all the way, never back up, two octaves when the 400 ms are over
    let mut last = 0.0f32;
    let mut half = 0.0f32;
    while b.tape.len() < s0 + 19_400 {
        b.block();
        let bend = b.eng.own_bend(2);
        assert!(bend <= last + 1e-6, "the pitch only falls ({bend} after {last})");
        last = bend;
        if b.tape.len() <= s0 + 9_600 {
            half = bend;
        }
    }
    assert!((half + FALL_SEMIS / 4.0).abs() < 0.6, "half way through, a quarter of the way down ({half})");
    assert!((last + FALL_SEMIS).abs() < 0.01, "two octaves down at the end ({last})");
    b.until(stopped + 180);
    assert!((b.eng.own_bend(2) + FALL_SEMIS).abs() < 0.01, "and it stays there while the reel stands");
    // and it is heard: fewer crossings in the fall's last quarter than before it (the voice's filter does not
    // follow the bend, so this is not a measure of the pitch, only that the sound went down)
    let late = crossings(&b, s0 + 14_400, s0 + 19_200);
    assert!(before > 40, "the note sounds before the stop ({before} crossings in 100 ms)");
    assert!((late as f32) < before as f32 * 0.85, "the sound has gone down: {late} crossings against {before}");
    assert!(late > 0, "and it still sounds while it falls");
    // nothing new was played while it stood, and the note it held was let go when the fall was over (0.4 s = 77 ticks)
    let r = remembered(&b, 2);
    assert_eq!(r.len(), 1, "{r:?}");
    let ended = r[0].0 + r[0].2.expect("the held note was let go");
    assert!((ended - stopped - 77).abs() <= 4, "let go {} ticks after the stop", ended - stopped);
    assert!((b.sh.out.pos[2].get() - 150.0 / 384.0).abs() < 0.02, "the playhead stands ({})", b.sh.out.pos[2].get());
    // let go: the loop is back in its own time, at its own pitch
    b.sh.head[2].store(Head::Free.pack(2), Relaxed);
    b.ticks(6);
    assert_eq!(b.eng.own_bend(2), 0.0, "the pitch is back within 6 ticks (31 ms)");
    b.until(top + 2 * BAR_TICKS + 150);
    let r = remembered(&b, 2);
    assert!(r.iter().skip(1).all(|h| (h.0 - top).rem_euclid(BAR_TICKS) == 0) && r.len() >= 2, "{r:?}");
    let n1 = b.tape.len();
    let again = crossings(&b, n1 - 4800, n1);
    assert!((again as f32 - before as f32).abs() < before as f32 * 0.25, "the pitch is back: {again} against {before}");
    // the kit has no pitch to fall and no notes to hold: a stop on a KIT lane just plays nothing more
    let mut b = Bench::new();
    b.sh.t.set(lp(0, L_MODE), M_REEL);
    b.sh.put_loop(0, &kick_loop());
    b.tr.start();
    b.block();
    b.ticks(100);
    b.sh.head[0].store(Head::Stop.pack(1), Relaxed);
    b.block();
    let n = remembered(&b, 0).len();
    b.ticks(BAR_TICKS);
    assert_eq!(remembered(&b, 0).len(), n);
}

/// Renders until `lane`'s loop has played its first note; returns that note's tick (the loop's top).
fn remembered_wait(b: &mut Bench, lane: u8) -> i64 {
    for _ in 0..4000 {
        if let Some(h) = remembered(b, lane).first() {
            return h.0;
        }
        b.block();
    }
    panic!("the loop never played");
}

#[test]
fn a_scrubbed_loop_moves_to_where_the_hand_puts_it_no_faster_than_24_ticks_a_tick_and_plays_what_it_passes() {
    let mut b = Bench::new();
    let mut lp1 = Loop::EMPTY;
    lp1.bars = 1;
    for (k, note) in [60u8, 62, 64, 65].into_iter().enumerate() {
        lp1.push(Note { at: (k as i64 * TPB) as u16, len: 60, note, vel: 100 });
    }
    b.sh.t.set(lp(3, L_MODE), M_REEL);
    b.sh.put_loop(3, &lp1);
    b.tr.start();
    b.block();
    let top = remembered_wait(&mut b, 3);
    b.until(top + 10);
    // the hand puts the loop at tick 150: it gets there in 6 ticks (140 / 24), not at once
    b.sh.head[3].store(Head::Scrub { to: 150 }.pack(1), Relaxed);
    b.ticks(4);
    let p = b.sh.out.pos[3].get() * 384.0;
    assert!(p > 60.0 && p < 150.0, "after four ticks it is at {p}");
    b.ticks(6);
    assert!((b.sh.out.pos[3].get() * 384.0 - 150.0).abs() < 1.0, "it has arrived ({})", b.sh.out.pos[3].get() * 384.0);
    assert_eq!(remembered(&b, 3).into_iter().skip(1).map(|h| h.1).collect::<Vec<_>>(), vec![62], "the beat it passed");
    // and on to 300 (the same gesture, a new place)
    b.sh.head[3].store(Head::Scrub { to: 300 }.pack(1), Relaxed);
    b.ticks(10);
    assert!((b.sh.out.pos[3].get() * 384.0 - 300.0).abs() < 1.0, "it has arrived ({})", b.sh.out.pos[3].get() * 384.0);
    let r: Vec<(u8, Option<i64>)> = remembered(&b, 3).into_iter().skip(1).map(|h| (h.1, h.2)).collect();
    assert_eq!(r.iter().map(|h| h.0).collect::<Vec<_>>(), vec![62, 64, 65], "the three beats it passed");
    b.ticks(SCRUB_LEN + 2);
    assert!(remembered(&b, 3).iter().skip(1).all(|h| h.2 == Some(SCRUB_LEN)), "each for a scrubbed note's length");
    // the shorter way round: from 300 to 20 is forward over the loop's end
    b.sh.head[3].store(Head::Scrub { to: 20 }.pack(1), Relaxed);
    b.ticks(10);
    assert!((b.sh.out.pos[3].get() * 384.0 - 20.0).abs() < 1.0);
    assert_eq!(remembered(&b, 3).last().unwrap().1, 60, "it passed the loop's top");
    // a repeat: 12 ticks from 96, again and again, each time the note that starts there
    let from = b.eng.now();
    b.sh.head[3].store(Head::Repeat { from: 96, len: 12 }.pack(2), Relaxed);
    b.ticks(60);
    let rep: Vec<(i64, u8, Option<i64>)> = remembered(&b, 3).into_iter().filter(|h| h.0 > from).collect();
    assert!(rep.len() >= 4 && rep.iter().all(|h| h.1 == 62) && rep.windows(2).all(|w| w[1].0 - w[0].0 == 12), "{rep:?}");
    assert!(rep.iter().take(rep.len() - 1).all(|h| h.2 == Some(12)), "a repeated note is cut where the repeat comes round: {rep:?}");
    // reverse: the notes in reverse order, each starting where it would have ended
    let from = b.eng.now();
    b.sh.head[3].store(Head::Reverse.pack(3), Relaxed);
    b.ticks(BAR_TICKS);
    let rev: Vec<u8> = remembered(&b, 3).into_iter().filter(|h| h.0 > from).map(|h| h.1).collect();
    assert_eq!(rev.len(), 4);
    assert!(rev.windows(2).all(|w| w[1] < w[0] || (w[0], w[1]) == (60, 65)), "{rev:?}");
    // an empty lane and a muted one take no gesture
    b.sh.mute[3].store(true, Relaxed);
    b.sh.head[3].store(Head::Repeat { from: 0, len: 12 }.pack(4), Relaxed);
    let n = remembered(&b, 3).len();
    b.ticks(100);
    assert_eq!(remembered(&b, 3).len(), n);
}
