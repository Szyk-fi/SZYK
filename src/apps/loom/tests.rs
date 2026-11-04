//! Loom's tests: exact timing out of the engine, every input and output the
//! app declares, the effect chain, saving, the cross-app path to Analog Drums,
//! the real-time rule (no allocation in the audio path) and the touch UI.

use super::*;
use crate::apps::studio::tests::alloc_guard;
use crate::clock::Snap;
use ui::{Id, B};

const SR: f32 = 48_000.0;
const BAR: i64 = 4 * PPQN;

struct Rig {
    app: LoomApp,
    eng: Engine,
    clock: Arc<Clock>,
    modbus: Arc<ModBus>,
    notes: Arc<NoteBus>,
    audio: Arc<AudioBus>,
    beat: f64,
    bpm: f32,
    running: bool,
}

impl Rig {
    fn new() -> Rig {
        let clock = Arc::new(Clock::new());
        let modbus = Arc::new(ModBus::new());
        let notes = Arc::new(NoteBus::new());
        let audio = Arc::new(AudioBus::new());
        let mut app = LoomApp::new(Arc::clone(&clock), Some(Arc::clone(&notes)), Arc::clone(&modbus), Arc::clone(&audio), Arc::new(MixerBus::new()));
        app.ctl.load_project(Project::default());
        let mut eng = Engine::new(app.wiring.take().unwrap());
        eng.enable_log(1 << 16);
        clock.start();
        Rig { app, eng, clock, modbus, notes, audio, beat: 0.0, bpm: 120.0, running: true }
    }

    fn ctl(&mut self) -> &mut Ctl {
        &mut self.app.ctl
    }

    fn add(&mut self, t: usize, p: usize, tick: u32, len: u32, key: u8, vel: u8) -> usize {
        self.app.ctl.add_note(t, p, Note::new(tick, len, key, vel)).expect("room for a note")
    }

    fn block(&mut self, frames: usize) {
        let snap = Snap { beat: self.beat, bpm: self.bpm, running: self.running, epoch: 1 };
        self.eng.block(&snap, SR, frames);
        if self.running {
            self.beat += frames as f64 * self.bpm as f64 / 60.0 / SR as f64;
        }
    }

    /// Runs `beats` of music in 256-frame blocks, calling `each` after every block.
    fn run_with(&mut self, beats: f64, mut each: impl FnMut(&mut Rig)) {
        let frames = (beats * 60.0 / self.bpm as f64 * SR as f64) as usize;
        let mut done = 0;
        while done < frames {
            let n = 256.min(frames - done);
            self.block(n);
            each(self);
            done += n;
        }
    }

    fn run(&mut self, beats: f64) {
        self.run_with(beats, |_| {});
    }

    fn ons(&self, t: usize) -> Vec<(i64, u8)> {
        self.eng.log.iter().filter(|e| e.on && e.track == t).map(|e| (e.tick, e.key)).collect()
    }

    fn offs(&self, t: usize) -> Vec<(i64, u8)> {
        self.eng.log.iter().filter(|e| !e.on && e.track == t).map(|e| (e.tick, e.key)).collect()
    }

    fn source(&self, name: &str) -> f32 {
        let i = self.modbus.source_index(name).unwrap_or_else(|| panic!("no mod output {name}"));
        self.modbus.peek_source(i)
    }
}

fn ticks(v: &[(i64, u8)]) -> Vec<i64> {
    v.iter().map(|e| e.0).collect()
}

fn keys(v: &[(i64, u8)]) -> Vec<u8> {
    v.iter().map(|e| e.1).collect()
}

// ------------------------------------------------------------------ timing

#[test]
fn notes_sound_at_their_exact_ticks_and_the_pattern_loops() {
    let mut r = Rig::new();
    r.add(0, 0, 0, 48, 60, 100);
    r.add(0, 0, 192, 96, 64, 90);
    r.run(9.2);
    assert_eq!(r.ons(0), vec![(0, 60), (192, 64), (768, 60), (960, 64), (1536, 60), (1728, 64)]);
    assert_eq!(r.offs(0)[..2], [(48, 60), (288, 64)], "a note ends after its own length");
}

#[test]
fn a_ratchet_splits_a_note_into_evenly_spaced_hits() {
    let mut r = Rig::new();
    let i = r.add(0, 0, 0, 48, 60, 100);
    r.ctl().update_note(0, 0, i, |n| n.ratchet = 4);
    r.run(0.9);
    assert_eq!(ticks(&r.ons(0)), vec![0, 12, 24, 36]);
}

#[test]
fn micro_timing_moves_a_note_by_ticks_not_steps() {
    let mut r = Rig::new();
    let a = r.add(0, 0, 48, 24, 60, 100);
    let b = r.add(0, 0, 192, 24, 62, 100);
    r.ctl().update_note(0, 0, a, |n| n.utime = 12);
    r.ctl().update_note(0, 0, b, |n| n.utime = -12);
    r.run(1.9);
    assert_eq!(r.ons(0), vec![(60, 60), (180, 62)]);
}

#[test]
fn chance_is_a_probability_per_pass() {
    let mut r = Rig::new();
    r.ctl().set_len(0, 0, 1);
    r.ctl().set_len(1, 0, 1);
    r.add(0, 0, 0, 24, 60, 100);
    let i = r.add(1, 0, 0, 24, 60, 100);
    r.ctl().update_note(1, 0, i, |n| n.chance = 50);
    r.run(100.0);
    let (always, half) = (r.ons(0).len(), r.ons(1).len());
    assert!(always >= 399, "100% plays every pass, got {always}");
    assert!(half > 140 && half < 260, "50% plays about half of {always} passes, got {half}");
}

#[test]
fn conditions_pick_the_loop_a_note_plays_on() {
    let mut r = Rig::new();
    for t in 0..4 {
        r.ctl().set_len(t, 0, 1);
    }
    let c1 = r.add(0, 0, 0, 24, 60, 100);
    let c2 = r.add(1, 0, 0, 24, 60, 100);
    let first = r.add(2, 0, 0, 24, 60, 100);
    let not_first = r.add(3, 0, 0, 24, 60, 100);
    r.ctl().update_note(0, 0, c1, |n| n.cond = cond_index(Cond::Ratio(1, 2)));
    r.ctl().update_note(1, 0, c2, |n| n.cond = cond_index(Cond::Ratio(2, 2)));
    r.ctl().update_note(2, 0, first, |n| n.cond = cond_index(Cond::First));
    r.ctl().update_note(3, 0, not_first, |n| n.cond = cond_index(Cond::NotFirst));
    r.run(1.8);
    assert_eq!(ticks(&r.ons(0)), vec![0, 96, 192, 288], "1:2 plays on the first of every two loops");
    assert_eq!(ticks(&r.ons(1)), vec![48, 144, 240, 336], "2:2 on the second");
    assert_eq!(ticks(&r.ons(2)), vec![0], "1ST plays once");
    assert_eq!(ticks(&r.ons(3))[0], 48, "!1ST skips the first loop only");
}

#[test]
fn fill_conditions_follow_the_fill_flag_and_the_fill_input() {
    let mut r = Rig::new();
    r.ctl().set_len(0, 0, 1);
    r.ctl().set_len(1, 0, 1);
    let a = r.add(0, 0, 0, 24, 60, 100);
    let b = r.add(1, 0, 0, 24, 60, 100);
    r.ctl().update_note(0, 0, a, |n| n.cond = cond_index(Cond::Fill));
    r.ctl().update_note(1, 0, b, |n| n.cond = cond_index(Cond::NotFill));
    r.run(0.9);
    assert!(r.ons(0).is_empty() && !r.ons(1).is_empty());
    r.modbus.cv_write("Loom: Fill", 1.0);
    r.run(0.9);
    let filled = r.ons(0).len();
    assert!(filled > 0, "the Fill input makes FILL notes play");
    let after = r.ons(1).len();
    r.run(0.9);
    assert_eq!(r.ons(1).len(), after, "and silences NOT FILL notes");
}

#[test]
fn patterns_of_different_lengths_drift_and_realign_on_the_common_multiple() {
    let mut r = Rig::new();
    r.ctl().set_len(0, 0, 16);
    r.ctl().set_len(1, 0, 12);
    r.add(0, 0, 0, 24, 60, 100);
    r.add(1, 0, 0, 24, 67, 100);
    r.run(12.1);
    assert_eq!(ticks(&r.ons(0)), vec![0, 768, 1536, 2304]);
    assert_eq!(ticks(&r.ons(1)), vec![0, 576, 1152, 1728, 2304], "three bars of 16 meet four of 12");
}

#[test]
fn a_pattern_can_be_a_sixteenth_or_thirty_two_bars_long() {
    let mut r = Rig::new();
    r.ctl().set_len(0, 0, 1);
    r.ctl().set_len(1, 0, 512);
    r.add(0, 0, 0, 12, 60, 100);
    r.add(1, 0, 0, 12, 60, 100);
    r.run(2.0);
    assert_eq!(ticks(&r.ons(0)), vec![0, 48, 96, 144, 192, 240, 288, 336]);
    assert_eq!(r.ons(1).len(), 1);
    assert_eq!(r.app.ctl.pd(1, 0).len_ticks(), 512 * STEP);
}

fn four_step_line(r: &mut Rig, t: usize) {
    r.ctl().set_len(t, 0, 4);
    for s in 0..4u32 {
        r.add(t, 0, s * 48, 24, 60 + s as u8, 100);
    }
}

#[test]
fn run_modes_walk_the_pattern_in_four_ways() {
    let mut r = Rig::new();
    for t in 0..4 {
        four_step_line(&mut r, t);
    }
    r.ctl().set_mode(1, RunMode::Reverse);
    r.ctl().set_mode(2, RunMode::PingPong);
    r.ctl().set_mode(3, RunMode::Random);
    r.run(8.1);
    assert_eq!(keys(&r.ons(0))[..8], [60, 61, 62, 63, 60, 61, 62, 63]);
    assert_eq!(keys(&r.ons(1))[..8], [63, 62, 61, 60, 63, 62, 61, 60]);
    assert_eq!(keys(&r.ons(2))[..6], [60, 61, 62, 63, 63, 62]);
    let rnd = keys(&r.ons(3));
    assert_eq!(rnd.len(), 33, "a step every 48 ticks over 8.1 beats");
    assert!(rnd.iter().all(|k| (60..64).contains(k)));
    assert_ne!(rnd[..8], [60, 61, 62, 63, 60, 61, 62, 63], "random is not forward");
}

#[test]
fn loop_points_confine_a_track_to_part_of_its_pattern() {
    let mut r = Rig::new();
    r.ctl().set_len(0, 0, 8);
    for s in 0..8u32 {
        r.add(0, 0, s * 48, 24, 60 + s as u8, 100);
    }
    r.ctl().set_loop(0, 2, 5);
    r.run(6.0);
    let k = keys(&r.ons(0));
    assert!(!k.is_empty());
    assert!(k.iter().all(|k| (62..=66).contains(k)), "only the looped steps sound: {k:?}");
    assert!(k.contains(&62) && k.contains(&63) && k.contains(&64), "{k:?}");
}

#[test]
fn a_muted_track_is_silent_and_the_mute_input_silences_it_too() {
    let mut r = Rig::new();
    r.ctl().set_len(0, 0, 1);
    r.ctl().set_len(1, 0, 1);
    r.add(0, 0, 0, 12, 60, 100);
    r.add(1, 0, 0, 12, 62, 100);
    r.ctl().toggle_mute(0);
    r.modbus.cv_write("Loom T2: Mute", 1.0);
    r.run(1.0);
    assert!(r.ons(0).is_empty(), "the mute switch");
    assert!(r.ons(1).is_empty(), "the mute input");
    r.ctl().toggle_mute(0);
    r.modbus.cv_write("Loom T2: Mute", 0.0);
    r.run(1.0);
    assert!(!r.ons(0).is_empty() && !r.ons(1).is_empty());
}

// ---------------------------------------------------------------- launching

fn two_patterns(r: &mut Rig) {
    for s in [0u32, 4, 8, 12] {
        r.add(0, 0, s * 48, 24, 60, 100);
        r.add(0, 1, s * 48, 24, 70, 100);
    }
}

#[test]
fn a_pattern_launch_waits_for_its_quantise_boundary() {
    let mut r = Rig::new();
    two_patterns(&mut r);
    r.ctl().set_launch_q(2);
    r.run(0.5);
    r.ctl().launch_pattern(0, 1);
    r.run(6.0);
    let on = r.ons(0);
    assert_eq!(on.iter().filter(|e| e.1 == 60).map(|e| e.0).collect::<Vec<_>>(), vec![0, 192, 384, 576]);
    assert_eq!(on.iter().find(|e| e.1 == 70).map(|e| e.0), Some(BAR), "the new pattern starts on the bar");
}

#[test]
fn an_immediate_launch_switches_at_once() {
    let mut r = Rig::new();
    two_patterns(&mut r);
    r.ctl().set_launch_q(0);
    r.run(0.5);
    r.ctl().launch_pattern(0, 1);
    r.run(1.0);
    let first70 = r.ons(0).iter().find(|e| e.1 == 70).map(|e| e.0).unwrap();
    assert!(first70 < 288, "NOW does not wait for a bar: {first70}");
}

#[test]
fn the_end_quantise_waits_for_each_tracks_own_pattern_to_finish() {
    let mut r = Rig::new();
    r.ctl().set_len(0, 0, 12);
    r.add(0, 0, 0, 24, 60, 100);
    r.add(0, 1, 0, 24, 70, 100);
    r.ctl().set_launch_q(Q_END);
    r.run(0.5);
    r.ctl().launch_pattern(0, 1);
    r.run(4.0);
    assert_eq!(r.ons(0).iter().find(|e| e.1 == 70).map(|e| e.0), Some(576));
}

#[test]
fn a_section_launch_moves_every_track_and_a_song_chains_sections() {
    let mut r = Rig::new();
    two_patterns(&mut r);
    r.ctl().set_section_entry(0, 0, 0);
    r.ctl().set_section_entry(1, 0, 1);
    r.ctl().set_launch_q(0);
    r.ctl().launch_section(1);
    r.run(1.0);
    assert!(keys(&r.ons(0)).iter().all(|k| *k == 70), "section 1 plays pattern 2");

    let mut r = Rig::new();
    two_patterns(&mut r);
    r.ctl().set_section_entry(0, 0, 0);
    r.ctl().set_section_entry(1, 0, 1);
    r.ctl().song_add(0, 1);
    r.ctl().song_add(1, 1);
    r.ctl().song_play(true);
    r.run(8.2);
    let on = r.ons(0);
    assert_eq!(on.iter().find(|e| e.1 == 70).map(|e| e.0), Some(BAR), "the song steps on to its second section after a bar");
    assert!(on.iter().any(|e| e.1 == 60 && e.0 < BAR));
}

#[test]
fn the_next_section_input_and_the_pattern_trig_input_launch() {
    let mut r = Rig::new();
    two_patterns(&mut r);
    r.ctl().set_section_entry(0, 0, 0);
    r.ctl().set_section_entry(1, 0, 1);
    r.ctl().set_launch_q(0);
    r.run(0.3);
    for _ in 0..2 {
        r.modbus.cv_write("Loom: Next Section", 1.0);
        r.run(0.3);
        r.modbus.cv_write("Loom: Next Section", 0.0);
        r.run(0.3);
    }
    r.run(1.5);
    assert!(keys(&r.ons(0)).contains(&70), "Next Section moved the track");

    let mut r = Rig::new();
    two_patterns(&mut r);
    r.ctl().set_launch_q(0);
    r.run(0.3);
    r.modbus.cv_write("Loom T1: Trig", 1.0);
    r.run(0.3);
    r.modbus.cv_write("Loom T1: Trig", 0.0);
    r.run(1.5);
    assert!(keys(&r.ons(0)).contains(&70), "a trig on a track's Trig jack picks its next pattern");
}

// ----------------------------------------------------------------- inputs

#[test]
fn transpose_level_and_reset_inputs_change_what_plays() {
    let mut r = Rig::new();
    r.add(0, 0, 0, 24, 60, 100);
    r.modbus.cv_write("Loom T1: V/Oct", 0.2);
    r.modbus.cv_write("Loom T1: Level", 0.5);
    r.run(0.3);
    let e = r.eng.log.iter().find(|e| e.on && e.track == 0).copied().unwrap();
    assert_eq!(e.key, 72, "1.0 on the bus is five octaves, so 0.2 is one");
    assert!(e.vel <= 52 && e.vel >= 48, "Level scales velocity: {}", e.vel);

    let mut r = Rig::new();
    r.add(0, 0, 0, 24, 60, 100);
    r.run(1.0);
    r.modbus.cv_write("Loom: Reset", 1.0);
    r.run(0.5);
    r.modbus.cv_write("Loom: Reset", 0.0);
    r.run(0.5);
    assert!(r.ons(0).len() >= 2, "Reset sends every track back to its first step: {:?}", r.ons(0));
}

#[test]
fn the_clock_input_drives_the_steps_when_the_transport_is_stopped() {
    let mut r = Rig::new();
    r.running = false;
    for s in 0..16u32 {
        r.add(0, 0, s * 48, 12, 60, 100);
    }
    r.run(1.0);
    assert!(r.ons(0).is_empty(), "no transport and no clock: silence");
    for _ in 0..8 {
        r.modbus.cv_write("Loom: Clock", 1.0);
        r.block(256);
        r.modbus.cv_write("Loom: Clock", 0.0);
        for _ in 0..9 {
            r.block(256);
        }
    }
    let n = r.ons(0).len();
    assert!((7..=9).contains(&n), "one step per clock pulse, got {n}");
}

#[test]
fn the_run_input_starts_and_stops_the_shared_transport() {
    let mut r = Rig::new();
    r.clock.stop();
    let input = Input::default();
    r.modbus.cv_write("Loom: Run", 1.0);
    r.app.tick(&input);
    assert!(r.clock.running());
    r.modbus.cv_write("Loom: Run", 0.0);
    r.app.tick(&input);
    assert!(!r.clock.running());
}

// -------------------------------------------------------------- the outputs

#[test]
fn every_track_drives_vct_gate_trig_velocity_and_mod_outputs() {
    let mut r = Rig::new();
    let i = r.add(0, 0, 0, 96, 72, 127);
    r.ctl().update_note(0, 0, i, |n| {
        n.lock = 1;
        n.lockv = 64;
    });
    let mut peak = [0.0f32; 4];
    let mut mod_a = 0.0f32;
    let mut gate_after = 1.0;
    r.run_with(0.9, |r| {
        peak[0] = peak[0].max(r.source("Loom T1: V/Oct Out"));
        peak[1] = peak[1].max(r.source("Loom T1: Gate"));
        peak[2] = peak[2].max(r.source("Loom T1: Trig Out"));
        peak[3] = peak[3].max(r.source("Loom T1: Vel"));
        gate_after = r.source("Loom T1: Gate");
        mod_a = mod_a.max(r.source("Loom T1: Mod A"));
    });
    assert!((peak[0] - 0.2).abs() < 0.001, "key 72 is one octave over 60: {}", peak[0]);
    assert_eq!(peak[1], 1.0);
    assert_eq!(peak[2], 1.0);
    assert!(peak[3] > 0.99);
    assert_eq!(gate_after, 0.0, "the gate falls when the note ends");
    assert!(mod_a > 0.4, "a parameter lock sets Mod A while the note sounds: {mod_a}");
    assert_eq!(r.source("Loom T2: Gate"), 0.0, "other tracks stay quiet");
}

#[test]
fn step_and_bar_clocks_pulse_once_per_step_and_per_bar() {
    let mut r = Rig::new();
    r.add(0, 0, 0, 12, 60, 100);
    let (mut steps, mut bars) = (0, 0);
    let (mut s_high, mut b_high) = (false, false);
    r.run_with(4.0, |r| {
        let (s, b) = (r.source("Loom: Step Clock") > 0.5, r.source("Loom: Bar Clock") > 0.5);
        steps += (s && !s_high) as i32;
        bars += (b && !b_high) as i32;
        s_high = s;
        b_high = b;
    });
    assert!((15..=17).contains(&steps), "sixteen steps in a bar, got {steps}");
    assert!((1..=2).contains(&bars), "got {bars}");
}

#[test]
fn drum_voice_outputs_pulse_when_their_drum_is_struck() {
    let mut r = Rig::new();
    r.ctl().set_kind(0, Kind::Drum);
    r.add(0, 0, 0, 12, DRUM_KEYS[0], 100);
    let mut seen = false;
    r.run_with(0.5, |r| seen |= r.source("Loom: Drum BD Trig") > 0.5);
    assert!(seen);
    assert!(r.source("Loom: Drum SD Trig") < 0.5);
}

#[test]
fn the_lfos_publish_real_values() {
    let mut r = Rig::new();
    r.ctl().set_lfo(0, Lfo { shape: 0, rate: 4, depth: 100 });
    let (mut lo, mut hi) = (1.0f32, -1.0f32);
    r.run_with(8.0, |r| {
        let v = r.source("Loom: LFO 1");
        lo = lo.min(v);
        hi = hi.max(v);
    });
    assert!(hi - lo > 0.5, "an LFO swings, got {lo}..{hi}");
}

// ---------------------------------------------------------- effect chain

fn chain(r: &mut Rig, kind: u8, p: [u8; 3]) {
    r.ctl().set_fx(0, 0, kind);
    for (i, v) in p.iter().enumerate() {
        r.ctl().set_fx_param_raw(0, 0, i, *v as i32);
    }
}

#[test]
fn shift_transposes_and_toggling_a_slot_restores_the_pattern_exactly() {
    let mut r = Rig::new();
    r.add(0, 0, 0, 24, 60, 100);
    chain(&mut r, 10, [127, 64, 0]);
    r.run(0.9);
    assert_eq!(keys(&r.ons(0)), vec![84]);
    assert_eq!(r.app.ctl.pd(0, 0).notes[0].key, 60, "effects never edit the notes");
    r.ctl().toggle_fx(0, 0);
    r.run(4.0);
    assert_eq!(*keys(&r.ons(0)).last().unwrap(), 60);
}

#[test]
fn repeat_adds_decaying_echoes_and_stack_adds_scale_notes() {
    let mut r = Rig::new();
    r.add(0, 0, 0, 96, 60, 100);
    chain(&mut r, 2, [32, 56, 100]);
    r.run(1.0);
    let on = r.ons(0);
    assert_eq!(on.len(), 4, "the note and three echoes: {on:?}");
    assert!(on.windows(2).all(|w| w[1].0 > w[0].0));
    let vels: Vec<u8> = r.eng.log.iter().filter(|e| e.on).map(|e| e.vel).collect();
    assert!(vels.windows(2).all(|w| w[1] < w[0]), "echoes fade: {vels:?}");

    let mut r = Rig::new();
    r.add(0, 0, 0, 96, 60, 100);
    chain(&mut r, 5, [127, 64, 64]);
    r.run(0.5);
    let on = r.ons(0);
    assert_eq!(on.len(), 2);
    assert_eq!(on[0].0, on[1].0, "a stack sounds together");
    assert!(on[1].1 > on[0].1);
}

#[test]
fn solo_keeps_one_note_of_a_chord_and_gaps_removes_steps_in_a_euclid_pattern() {
    let mut r = Rig::new();
    for k in [60, 64, 67] {
        r.add(0, 0, 0, 24, k, 100);
    }
    chain(&mut r, 6, [0, 0, 0]);
    r.run(0.5);
    assert_eq!(r.ons(0).len(), 1);

    let mut r = Rig::new();
    for s in 0..16u32 {
        r.add(0, 0, s * 48, 12, 60, 100);
    }
    chain(&mut r, 3, [60, 70, 0]);
    r.run(4.0);
    let n = r.ons(0).len();
    assert!(n > 2 && n < 16, "some steps are masked: {n}");
}

#[test]
fn arpeggio_spreads_a_chord_over_the_time_it_holds() {
    let mut r = Rig::new();
    for k in [60, 64, 67] {
        r.add(0, 0, 0, 192, k, 100);
    }
    chain(&mut r, 1, [0, 40, 0]);
    r.run(1.0);
    let t = ticks(&r.ons(0));
    assert!(t.len() > 3, "more notes than the chord had: {t:?}");
    let mut d = t.clone();
    d.dedup();
    assert!(d.len() > 3, "at different times");
}

#[test]
fn drum_tracks_ignore_transposition_and_pass_their_keys_through() {
    let mut r = Rig::new();
    r.ctl().set_kind(0, Kind::Drum);
    r.ctl().set_transpose(0, 7);
    r.add(0, 0, 0, 12, 38, 100);
    r.run(0.3);
    assert_eq!(keys(&r.ons(0)), vec![38]);
}

// ---------------------------------------------------------------- recording

#[test]
fn live_notes_are_heard_and_recorded_where_they_were_played() {
    let mut r = Rig::new();
    r.ctl().record(true, 0);
    assert!(r.app.ctl.recording());
    r.run(1.0);
    r.app.sh.live.note_on(64, 100);
    r.run(0.5);
    r.app.sh.live.note_off(64);
    r.run(0.5);
    r.app.ctl.pump_rec();
    let notes = &r.app.ctl.pd(0, 0).notes;
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].key, 64);
    assert!((notes[0].tick as i64 - 192).abs() <= 12, "recorded at tick {}", notes[0].tick);
    assert!(notes[0].len >= 60 && notes[0].len <= 120, "and held {} ticks", notes[0].len);
    assert!(r.ons(0).iter().any(|e| e.1 == 64), "what you play is heard through the track");
}

#[test]
fn recording_can_quantise_and_count_in_and_the_metronome_clicks() {
    let mut r = Rig::new();
    r.ctl().rec_quant = 2;
    r.clock.stop();
    r.ctl().record(true, 1);
    let mut clicks = 0;
    r.run_with(0.5, |r| clicks += r.eng.nclicks);
    r.app.sh.live.note_on(61, 100);
    r.run(0.1);
    r.app.sh.live.note_off(61);
    r.run(0.5);
    r.app.ctl.pump_rec();
    assert!(clicks >= 1, "the count-in clicks");
    let n = r.app.ctl.pd(0, 0).notes.clone();
    assert!(n.iter().all(|n| n.tick % 48 == 0), "quantised to sixteenths: {n:?}");

    let mut r = Rig::new();
    r.app.sh.metro.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut clicks = Vec::new();
    r.run_with(4.0, |r| clicks.extend(r.eng.clicks[..r.eng.nclicks].iter().map(|c| c.1)));
    assert!((4..=5).contains(&clicks.len()), "one click a beat: {clicks:?}");
    assert!(clicks[0], "the first beat of the bar is accented");
    assert!(!clicks[1]);
}

// -------------------------------------------------------------- real time

#[test]
fn the_audio_path_never_allocates_while_playing_recording_launching_and_modulating() {
    let clock = Arc::new(Clock::new());
    let modbus = Arc::new(ModBus::new());
    let mut app = LoomApp::new(Arc::clone(&clock), Some(Arc::new(NoteBus::new())), Arc::clone(&modbus), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
    for t in 0..TRACKS {
        for s in 0..16u32 {
            app.ctl.add_note(t, 0, Note::new(s * 48, 24, 48 + t as u8 + s as u8 % 5, 100));
        }
        app.ctl.set_fx(t, 0, 1 + (t % 11) as u8);
        app.ctl.set_fx(t, 1, 2);
        app.ctl.set_mode(t, [RunMode::Forward, RunMode::Reverse, RunMode::PingPong, RunMode::Random][t % 4]);
    }
    app.ctl.set_lfo(0, Lfo { shape: 1, rate: 3, depth: 80 });
    app.ctl.record(true, 0);
    let mut p = app.audio_processor().unwrap();
    clock.start();
    let mut buf = vec![0.0f32; 512 * 2];
    for _ in 0..8 {
        p.process(&mut buf, 2, SR);
        clock.end_block(512, SR);
    }
    app.sh.live.note_on(60, 100);
    let ((), calls) = alloc_guard::count(|| {
        for b in 0..400 {
            if b == 100 {
                app.sh.section_req.store(1, std::sync::atomic::Ordering::Relaxed);
            }
            if b == 150 {
                app.sh.tr[3].req.store(1, std::sync::atomic::Ordering::Relaxed);
            }
            p.process(&mut buf, 2, SR);
            clock.end_block(512, SR);
        }
    });
    assert_eq!(calls, 0, "the audio thread allocated or freed {calls} times");
}

// ------------------------------------------------------------- end to end

#[test]
fn a_loom_drum_track_plays_analog_drums_through_the_note_bus() {
    use crate::apps::analog_drums::{DrumApp, NAME as DRUMS};
    let clock = Arc::new(Clock::new());
    let modbus = Arc::new(ModBus::new());
    let notes = Arc::new(NoteBus::new());
    let audio = Arc::new(AudioBus::new());
    let mixer = Arc::new(MixerBus::new());
    let mut loom = LoomApp::new(Arc::clone(&clock), Some(Arc::clone(&notes)), Arc::clone(&modbus), Arc::clone(&audio), Arc::clone(&mixer));
    let mut drums = DrumApp::new(Arc::clone(&clock), Arc::clone(&modbus), Arc::clone(&audio), Arc::clone(&mixer), Some(Arc::clone(&notes)));
    for p in 0..crate::apps::analog_drums::engine::PATTERNS {
        drums.sh.clear_pattern(p);
    }
    loom.ctl.load_project(Project::default());
    loom.ctl.select_track(1);
    loom.ctl.set_kind(1, Kind::Drum);
    loom.ctl.set_len(1, 0, 4);
    for s in 0..4u32 {
        loom.ctl.add_note(1, 0, Note::new(s * 48, 24, DRUM_KEYS[0], 120));
    }
    let route = notes.sources().into_iter().find(|s| s.0 == "Loom T2").unwrap().2;
    let drum_route = notes.instrument_index(DRUMS).expect("Analog Drums registered an instrument");
    let mut lp = loom.audio_processor().unwrap();
    let mut dp = drums.audio_processor().unwrap();
    let bd = audio.index_of(&format!("{DRUMS}: BD")).unwrap();
    let render = |lp: &mut Box<dyn AudioProcessor>, dp: &mut Box<dyn AudioProcessor>, n: usize| -> f32 {
        let mut energy = 0.0;
        for _ in 0..n {
            let mut buf = vec![0.0f32; 512 * 2];
            lp.process(&mut buf, 2, SR);
            dp.process(&mut buf, 2, SR);
            clock.end_block(512, SR);
            energy += audio.get(bd).unwrap().lock().unwrap().iter().map(|x| x * x).sum::<f32>();
        }
        energy
    };
    clock.start();
    assert_eq!(route.load(std::sync::atomic::Ordering::Relaxed), crate::note_bus::NONE, "a Loom track starts unrouted");
    assert!(render(&mut lp, &mut dp, 100) < 1e-6, "unrouted tracks make no sound");
    route.store(drum_route, std::sync::atomic::Ordering::Relaxed);
    let routed = render(&mut lp, &mut dp, 100);
    assert!(routed > 0.01, "routed to Analog Drums the kick sounds: {routed}");
    route.store(crate::note_bus::NONE, std::sync::atomic::Ordering::Relaxed);
    render(&mut lp, &mut dp, 200);
    assert!(render(&mut lp, &mut dp, 60) < routed * 0.01, "and stops when unrouted");
}

#[test]
fn a_track_sends_polyphonic_notes_with_velocity_to_whatever_it_is_routed_to() {
    let mut r = Rig::new();
    let drum_inst = r.notes.declare_instrument("test", "Sink").unwrap();
    let route = r.notes.sources().into_iter().find(|s| s.0 == "Loom T3").unwrap().2;
    route.store(drum_inst, std::sync::atomic::Ordering::Relaxed);
    let bus = Arc::clone(&r.notes);
    let inbox = bus.inbox(drum_inst).unwrap();
    for k in [60, 64, 67] {
        r.add(2, 0, 0, 192, k, 90);
    }
    r.run(0.4);
    let mut view = crate::note_bus::NoteView::default();
    inbox.poll(&mut view);
    assert_eq!([view.keys[60], view.keys[64], view.keys[67]], [90, 90, 90], "a chord with its velocities");
    r.run(1.0);
    inbox.poll(&mut view);
    assert_eq!(view.keys[60], 0, "released when the notes end");
}

// ------------------------------------------------------------- persistence

#[test]
fn a_saved_project_loads_and_plays_exactly_the_same() {
    let mut a = Rig::new();
    a.ctl().set_len(0, 0, 12);
    for (s, k) in [(0u32, 60u8), (3, 63), (7, 67)] {
        let i = a.add(0, 0, s * 48, 30, k, 100 - s as u8);
        a.ctl().update_note(0, 0, i, |n| {
            n.ratchet = 2;
            n.utime = 5;
            n.chance = 100;
            n.cond = cond_index(Cond::Ratio(1, 2));
        });
    }
    a.ctl().set_mode(0, RunMode::PingPong);
    a.ctl().set_fx(0, 0, 10);
    a.ctl().set_fx_param_raw(0, 0, 0, 100);
    a.ctl().song_add(0, 2);
    a.run(12.0);
    let dir = std::env::temp_dir().join(format!("loom-e2e-{}", std::process::id()));
    persist::save_to(&dir, "x.json", &a.app.ctl.p).unwrap();
    let loaded = persist::load_from(&dir, "x.json").unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(loaded, a.app.ctl.p);
    let mut b = Rig::new();
    b.ctl().load_project(loaded);
    b.run(12.0);
    assert_eq!(a.ons(0), b.ons(0), "the loaded project plays the same notes at the same ticks");
    assert!(!b.ons(0).is_empty());
}

// ------------------------------------------------------------------- UI

fn tap(app: &mut LoomApp, id: Id) {
    app.frame();
    let r = app.rect_of(id).unwrap_or_else(|| panic!("no widget {id:?} on screen"));
    app.pointer(r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
    app.pointer(-1.0, -1.0);
}

fn app() -> LoomApp {
    let mut a = LoomApp::new(Arc::new(Clock::new()), None, Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
    a.ctl.load_project(Project::default());
    a
}

#[test]
fn every_view_is_reachable_by_touch_and_its_widgets_fit_the_screen() {
    let mut a = app();
    for v in ui::VIEWS {
        tap(&mut a, Id::Tab(v));
        assert_eq!(a.ui.view, v);
        a.frame();
        for w in &a.ui.wids {
            assert!(w.r.0 >= -0.5 && w.r.1 >= -0.5 && w.r.0 + w.r.2 <= W + 0.5 && w.r.1 + w.r.3 <= H + 0.5, "{v:?}: {:?} sits off the panel at {:?}", w.id, w.r);
        }
    }
}

#[test]
fn buttons_and_steppers_are_big_enough_to_hit_with_a_finger() {
    let mut a = app();
    for v in ui::VIEWS {
        tap(&mut a, Id::Tab(v));
        a.frame();
        for w in &a.ui.wids {
            let controls = matches!(w.id, Id::Btn(_) | Id::Stp(..) | Id::Tab(_) | Id::Cell(..) | Id::Sec(_) | Id::Snap(_) | Id::Fx(_));
            if controls {
                assert!(w.r.2 >= 36.0 && w.r.3 >= 34.0, "{v:?}: {:?} is only {} x {}", w.id, w.r.2, w.r.3);
            }
        }
    }
}

#[test]
fn the_piano_roll_takes_touch_notes_move_and_resize_by_dragging() {
    let mut a = app();
    tap(&mut a, Id::Tab(View::Roll));
    a.frame();
    let r = a.rect_of(Id::Roll).unwrap();
    let (x, y) = (r.0 + 60.0, r.1 + 30.0);
    a.pointer(x, y);
    a.pointer(x + 30.0, y);
    a.pointer(-1.0, -1.0);
    let n = a.ctl.pd(0, 0).notes.clone();
    assert_eq!(n.len(), 1, "a tap-drag draws a note: {n:?}");
    assert!(n[0].len > 48, "dragging right made it longer: {}", n[0].len);
    let (t0, k0) = (n[0].tick, n[0].key);
    a.frame();
    a.pointer(x + 2.0, y);
    a.pointer(x + 2.0 + 96.0, y + 28.0);
    a.pointer(-1.0, -1.0);
    let m = a.ctl.pd(0, 0).notes[0];
    assert!(m.tick > t0, "dragging the note moves it later ({} -> {})", t0, m.tick);
    assert_ne!(m.key, k0, "and to another pitch");
    assert_eq!(a.ctl.pd(0, 0).notes.len(), 1);
    assert!(a.ctl.can_undo());
    a.ctl.undo();
    a.ctl.undo();
    assert!(a.ctl.pd(0, 0).notes.is_empty() || a.ctl.pd(0, 0).notes[0].tick == t0, "undo steps back through the edits");
}

#[test]
fn the_track_grid_launches_patterns_and_selects_tracks_by_touch() {
    let mut a = app();
    tap(&mut a, Id::Cell(2, 5));
    assert_eq!(a.ctl.sel, 2);
    assert_eq!(a.ctl.ed[2], 5, "the tapped pattern is the one being edited");
    tap(&mut a, Id::Btn(B::Play));
    assert!(a.clock.running());
    tap(&mut a, Id::Btn(B::Play));
    assert!(!a.clock.running());
}

#[test]
fn sliders_and_steppers_change_their_value_from_touch() {
    let mut a = app();
    tap(&mut a, Id::Tab(View::Roll));
    let g = a.ui.grid;
    tap(&mut a, Id::Stp(P::Grid, 1));
    assert_ne!(a.ui.grid, g);
    tap(&mut a, Id::Btn(B::BpmUp));
    assert!(a.clock.bpm() > 120.0);
}

// ------------------------------------------------------- pads, D-pad, hints

fn pads(on: &[usize]) -> Input {
    let mut i = Input::default();
    for p in on {
        i.grid[*p] = true;
    }
    i
}

#[test]
fn pads_play_notes_and_chords_live_and_step_pads_toggle_steps() {
    let mut a = app();
    a.ui.layer = 1;
    a.tick(&pads(&[12]));
    let k = a.play_key(12);
    assert!(a.sh.live.any_held(), "a pad sounds a note");
    a.tick(&Input::default());
    assert!(!a.sh.live.any_held(), "and releases it");
    assert_eq!(k, a.ui.base_key, "the bottom left pad is the base note");
    a.ui.layer = 2;
    a.tick(&pads(&[0]));
    let ch = a.chord_keys(0);
    assert!(ch[1] > ch[0] && ch[2] > ch[1], "a scale chord: {ch:?}");
    a.tick(&Input::default());
    a.ui.layer = 0;
    tap(&mut a, Id::Tab(View::Roll));
    a.ui.cur_key = 60;
    a.tick(&pads(&[3]));
    a.tick(&Input::default());
    assert_eq!(a.ctl.pd(0, 0).notes.len(), 1, "a step pad writes a step");
    assert_eq!(a.ctl.pd(0, 0).notes[0].tick, 3 * 48 as u32);
    a.tick(&pads(&[3]));
    a.tick(&Input::default());
    assert!(a.ctl.pd(0, 0).notes.is_empty(), "and pressing it again clears it");
}

#[test]
fn the_dpad_moves_the_roll_cursor_and_select_makes_notes() {
    let mut a = app();
    tap(&mut a, Id::Tab(View::Roll));
    a.frame();
    a.ui.focus = Id::Roll;
    let mut right = Input::default();
    right.nav_x = 1;
    a.tick(&right);
    a.tick(&right);
    assert_eq!(a.ui.cur_tick, 2 * a.ui.grid_ticks());
    let mut up = Input::default();
    up.navigation_steps = -1;
    let k = a.ui.cur_key;
    a.tick(&up);
    assert!(a.ui.cur_key > k, "up is higher");
    let mut sel = Input::default();
    sel.nav_select = true;
    a.tick(&sel);
    assert_eq!(a.ctl.pd(0, 0).notes.len(), 1);
    let mut erase = Input::default();
    erase.nav_select = true;
    erase.shoulders[0] = true;
    a.tick(&erase);
    assert!(a.ctl.pd(0, 0).notes.is_empty(), "L1 + SELECT erases under the cursor");
}

#[test]
fn r1_steps_through_the_views_and_l1_r1_goes_back() {
    let mut a = app();
    let mut r1 = Input::default();
    r1.shoulder_press[1] = true;
    a.tick(&r1);
    assert_eq!(a.ui.view, View::Roll);
    r1.shoulders[0] = true;
    a.tick(&r1);
    assert_eq!(a.ui.view, View::Tracks);
}

#[test]
fn every_hint_obeys_the_control_contract() {
    let mut a = app();
    for v in ui::VIEWS {
        a.ui.set_view(v);
        for f in [Id::Roll, Id::Cell(0, 0), Id::Tab(v)] {
            a.ui.focus = f;
            let h = a.hint();
            assert!(crate::contract::hint_problems(&h).is_empty(), "{v:?}/{f:?}: {h:?} {:?}", crate::contract::hint_problems(&h));
        }
    }
}

#[test]
fn the_pad_lights_follow_the_track_and_the_layer() {
    let mut a = app();
    a.ui.layer = 3;
    a.ctl.toggle_mute(4);
    let l = a.lights();
    assert_eq!(l[4], PadColor::Red, "muted tracks glow red");
    assert_eq!(l[0], PadColor::Yellow, "the selected track is lit");
    a.ui.layer = 0;
    a.ui.set_view(View::Tracks);
    a.ctl.add_note(0, 3, Note::new(0, 12, 60, 100));
    assert_eq!(a.lights()[3], PadColor::Blue, "a pattern with notes is blue");
}

#[test]
fn the_controller_settings_adjust_the_selected_track() {
    let mut a = app();
    a.controller_adjust(3, 1);
    assert_eq!(a.ctl.cfg(0).transpose, 1);
    a.controller_adjust(2, 4);
    assert!(a.clock.bpm() > 120.0);
    let s = a.controller_settings().unwrap();
    assert_eq!(s.len(), 7);
}

// ------------------------------------------- pattern CV, punch, looper, routing, roll

#[test]
fn the_pattern_cv_input_picks_a_pattern_and_unpatched_does_nothing() {
    let mut r = Rig::new();
    two_patterns(&mut r);
    r.ctl().set_launch_q(0);
    r.run(2.0);
    assert!(!keys(&r.ons(0)).contains(&70), "nothing patched: the track stays on pattern 1");
    // range mapping: 0..1 spread over the sixteen patterns; 0.07 is pattern 2
    r.modbus.cv_write("Loom T1: Pattern", 0.0);
    r.run(0.3);
    r.modbus.cv_write("Loom T1: Pattern", 0.07);
    r.run(1.5);
    assert!(keys(&r.ons(0)).contains(&70), "a CV in pattern 2's slice of the range launches pattern 2");
    assert_eq!(r.app.sh.tr[0].cur.load(std::sync::atomic::Ordering::Relaxed), 1);

    // V/Oct mapping: one semitone is one pattern; 2 semitones is pattern 3 (empty), back to 0 is pattern 1
    let mut r = Rig::new();
    two_patterns(&mut r);
    r.ctl().set_launch_q(0);
    r.app.sh.tr[0].patmap.store(1, std::sync::atomic::Ordering::Relaxed);
    r.modbus.cv_write("Loom T1: Pattern", 0.0);
    r.run(0.3);
    r.modbus.cv_write("Loom T1: Pattern", 1.0 / 60.0);
    r.run(1.5);
    assert!(keys(&r.ons(0)).contains(&70), "V/Oct: one semitone up is pattern 2");
    r.modbus.cv_write("Loom T1: Pattern", 2.0 / 60.0);
    r.run(0.5);
    assert_eq!(r.app.sh.tr[0].cur.load(std::sync::atomic::Ordering::Relaxed), 2);
    r.modbus.cv_write("Loom T1: Pattern", 0.0);
    r.run(0.5);
    assert_eq!(r.app.sh.tr[0].cur.load(std::sync::atomic::Ordering::Relaxed), 0, "and a CV back at 0 returns to pattern 1");
}

#[test]
fn punch_in_and_out_keep_a_recording_inside_the_region() {
    use std::sync::atomic::Ordering::Relaxed;
    let mut r = Rig::new();
    // steps 1 to 4 (ticks 0..192) only
    r.app.sh.punch_in.store(0, Relaxed);
    r.app.sh.punch_out.store(4, Relaxed);
    r.ctl().record(true, 0);
    r.run(0.25);
    r.app.sh.live.note_on(64, 100);
    r.run(0.25);
    r.app.sh.live.note_off(64);
    r.run(1.5);
    r.app.sh.live.note_on(66, 100);
    r.run(0.25);
    r.app.sh.live.note_off(66);
    r.run(0.5);
    r.app.ctl.pump_rec();
    let n = r.app.ctl.pd(0, 0).notes.clone();
    assert_eq!(n.iter().map(|x| x.key).collect::<Vec<_>>(), vec![64], "only the note inside the punch region is kept: {n:?}");

    // the controls set and show it
    let mut a = app();
    let ui = &mut a.ui;
    assert_eq!(ui.p_text(&a.ctl, ui::P::PunchIn).0, "OFF");
    ui.p_adjust(&mut a.ctl, ui::P::PunchIn, 1);
    let (i, o) = (a.ctl.sh.punch_in.load(Relaxed), a.ctl.sh.punch_out.load(Relaxed));
    assert!(o > i, "turning IN switches punch on: {i}..{o}");
    ui.p_adjust(&mut a.ctl, ui::P::PunchOut, -1);
    assert_eq!(a.ctl.sh.punch_out.load(Relaxed), o - 1);
    for _ in 0..40 {
        ui.p_adjust(&mut a.ctl, ui::P::PunchIn, 1);
    }
    assert!(a.ctl.sh.punch_in.load(Relaxed) < a.ctl.sh.punch_out.load(Relaxed), "IN never passes OUT");
}

#[test]
fn the_looper_keeps_each_pass_as_a_layer_that_can_be_taken_off() {
    use std::sync::atomic::Ordering::Relaxed;
    let mut r = Rig::new();
    r.app.sh.rec_mode.store(2, Relaxed);
    r.ctl().record(true, 0);
    // pass 1 (the pattern is one bar): a note on beat 0.5
    r.run(0.5);
    r.app.sh.live.note_on(60, 100);
    r.run(0.25);
    r.app.sh.live.note_off(60);
    r.run(0.5);
    r.app.ctl.pump_rec();
    // pass 2: another note, and a note on the same tick and key as pass 1's
    r.run(3.0);
    r.app.sh.live.note_on(64, 100);
    r.run(0.25);
    r.app.sh.live.note_off(64);
    r.run(0.5);
    r.app.ctl.pump_rec();
    let keys_now = |r: &Rig| {
        let mut k: Vec<u8> = r.app.ctl.pd(0, 0).notes.iter().map(|n| n.key).collect();
        k.sort();
        k
    };
    assert_eq!(keys_now(&r), vec![60, 64], "overdubbing: both passes are kept");
    assert_eq!(r.app.ctl.layers.len(), 2, "one layer a pass");
    assert!(r.app.ctl.undo_layer());
    assert_eq!(keys_now(&r), vec![60], "UNDO LAYER takes the newest pass off");
    assert!(r.app.ctl.undo_layer());
    assert!(keys_now(&r).is_empty());
    assert!(!r.app.ctl.undo_layer(), "nothing left to take off");
}

#[test]
fn each_track_has_a_plays_into_row_that_sets_the_same_route_as_a_cable() {
    let mut r = Rig::new();
    let _ = r.notes.register_instrument("synthapp", "Test Synth");
    assert_eq!(r.app.ctl.plays_into(0), "None (signal only)");
    r.app.ctl.step_plays_into(0, 1);
    assert_eq!(r.app.ctl.plays_into(0), "Test Synth");
    assert_eq!(r.app.ctl.plays_into(1), "None (signal only)", "other tracks are not touched");
    let route = r.notes.sources().into_iter().find(|s| s.0 == "Loom T1").map(|s| s.2.load(std::sync::atomic::Ordering::Relaxed));
    assert_eq!(route, r.notes.instrument_index("Test Synth"), "it is the patch map's own route");
    r.app.ctl.step_plays_into(0, -1);
    assert_eq!(r.app.ctl.plays_into(0), "None (signal only)");
    let (txt, ok) = r.app.ui.p_text(&r.app.ctl, ui::P::PlaysInto);
    assert!(ok && txt == "None (signal only)");
}

#[test]
fn the_roll_can_show_the_other_tracks_behind_the_selected_one() {
    let mut a = app();
    a.ctl.add_note(0, 0, Note::new(0, 48, 60, 100));
    a.ctl.add_note(3, 0, Note::new(48, 48, 62, 100));
    a.ctl.add_note(5, 0, Note::new(96, 48, 64, 100));
    tap(&mut a, Id::Tab(View::Roll));
    a.frame();
    let ghosts = |a: &mut LoomApp| a.frame().items.iter().filter(|i| i.kind == ui::K_CELL && i.tone == 0 && i.rgb != 0 && !i.sel).count();
    let before = ghosts(&mut a);
    tap(&mut a, Id::Btn(B::Ghost));
    let after = ghosts(&mut a);
    assert!(after >= before + 2, "two other tracks' notes appear dimmed: {before} -> {after}");
    tap(&mut a, Id::Btn(B::Ghost));
    assert_eq!(ghosts(&mut a), before, "and go again");
    assert_eq!(a.ctl.pd(0, 0).notes.len(), 1, "ghosts are never edited");
}

#[test]
fn the_rec_page_of_the_roll_has_the_new_controls_and_they_are_touch_sized() {
    let mut a = app();
    tap(&mut a, Id::Tab(View::Roll));
    for _ in 0..3 {
        tap(&mut a, Id::Btn(B::Page));
    }
    a.frame();
    for p in [ui::P::RecMode, ui::P::PunchIn, ui::P::PunchOut, ui::P::PlaysInto, ui::P::PatMap] {
        let w = a.ui.wids.iter().find(|w| w.id == Id::Stp(p, 1)).unwrap_or_else(|| panic!("no stepper for {p:?}"));
        assert!(w.r.2 >= 36.0 && w.r.3 >= 34.0, "{p:?}");
    }
    assert!(a.rect_of(Id::Btn(B::UndoLayer)).is_some());
    // the REC MODE stepper now has a third mode
    for _ in 0..2 {
        tap(&mut a, Id::Stp(ui::P::RecMode, 1));
    }
    assert_eq!(a.ui.p_text(&a.ctl, ui::P::RecMode).0, "LOOPER");
}
