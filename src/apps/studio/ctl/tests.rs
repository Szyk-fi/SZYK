//! Controller tests: the real `Studio` driving the real `Engine`, with a UI
//! pump every few audio blocks the way the app loop does it.

use super::*;
use crate::note_bus::NoteView;
use std::sync::Mutex;

const SR: f32 = 48_000.0;
const FR: usize = 256;

pub struct Sim {
    pub st: Studio,
    pub eng: Engine,
    pub input: Arc<Mutex<Vec<f32>>>,
    pub out: Vec<f32>,
}

impl Sim {
    pub fn new() -> Sim {
        let notes = Arc::new(NoteBus::new());
        let bus = Arc::new(AudioBus::new());
        let input = bus.register("Plaits");
        *input.lock().unwrap() = vec![0.25; FR];
        let link = Link::new();
        let clock = Arc::new(Clock::new());
        let (st, outs) = Studio::new(Arc::clone(&link), clock, notes, bus, None);
        let eng = Engine::new(link, outs);
        Sim { st, eng, input, out: Vec::new() }
    }
    pub fn run(&mut self, blocks: usize) {
        for i in 0..blocks {
            let snap = self.st.clock.snap();
            self.eng.block(&snap, SR, FR);
            self.out.extend_from_slice(&self.eng.out_l[..FR]);
            self.st.clock.end_block(FR, SR);
            if i % 3 == 2 {
                self.st.pump();
            }
        }
        self.st.pump();
    }
    pub fn run_to(&mut self, beat: f64) {
        while self.st.clock.snap().beat < beat {
            self.run(1);
        }
    }
    pub fn beat(&self) -> f64 {
        self.st.clock.snap().beat
    }
    /// Largest sample of the output between two beats (120 BPM = 24 000 samples a beat).
    pub fn peak_between(&self, a: f64, b: f64) -> f32 {
        let (a, b) = ((a * 24_000.0) as usize, ((b * 24_000.0) as usize).min(self.out.len()));
        if a >= b { 0.0 } else { self.out[a..b].iter().fold(0.0, |m, v| m.max(v.abs())) }
    }
}

fn audio_ready(sim: &mut Sim, t: usize) {
    sim.st.set_kind(t, TrackKind::Audio);
    sim.st.step_input(t, 1);
    assert_eq!(sim.st.p.tracks[t].input.as_deref(), Some("Plaits"));
    sim.st.set_arm(t, true);
}

#[test]
fn tapping_an_empty_slot_of_an_armed_audio_track_records_a_clip_that_then_loops() {
    let mut sim = Sim::new();
    audio_ready(&mut sim, 4);
    sim.st.p.rec_bars = 1;
    sim.run(2);
    sim.st.tap_slot(4, 0);
    sim.run(1);
    assert_eq!(sim.st.state(4, 0), REC_QUEUED);
    sim.run_to(9.0);
    let clip = sim.st.p.clip(4, 0).expect("the take became a clip");
    let a = clip.as_audio().unwrap();
    assert!((a.len_beats() - 4.0).abs() < 1e-9, "one bar: {}", a.len_beats());
    assert!((a.src_bpm - 120.0).abs() < 1.0, "recorded at {}", a.src_bpm);
    assert!(a.data.as_ref().unwrap().samples.iter().all(|s| *s == 0.25));
    assert_eq!(sim.st.state(4, 0), PLAYING, "it plays as soon as the recording ends");
    assert!(sim.peak_between(9.0, 10.0) > 0.1, "and is heard");
    assert!(sim.st.dirty);
    assert!(sim.st.undo());
    sim.run(5);
    assert!(sim.st.p.clip(4, 0).is_none());
    assert_eq!(sim.st.state(4, 0), EMPTY);
}

#[test]
fn recording_without_an_input_or_into_a_full_slot_explains_itself() {
    let mut sim = Sim::new();
    sim.st.set_kind(4, TrackKind::Audio);
    sim.st.set_arm(4, true);
    assert!(!sim.st.start_record(4, 0));
    assert!(sim.st.status.contains("input"), "{}", sim.st.status);
    assert!(!sim.st.start_record(5, 0), "an unarmed track does not record");
    sim.st.step_input(4, 1);
    let clip = Clip::audio("x", AudioClip::from_take(Arc::new(AudioData { samples: vec![0.1; 1000], rate: 48_000 }), 1, 120.0));
    sim.st.p.put(4, 2, Some(clip));
    assert!(!sim.st.start_record(4, 2));
    assert!(sim.st.status.contains("overdub"), "{}", sim.st.status);
}

#[test]
fn a_blank_note_clip_is_made_by_tapping_an_empty_slot_and_step_entry_sounds_in_the_instrument() {
    let mut sim = Sim::new();
    let slot = sim.st.notes.declare_instrument("inst", "Inst").unwrap();
    sim.st.step_instrument(0, 1);
    assert_eq!(sim.st.p.tracks[0].instrument.as_deref(), Some("Inst"), "the project follows the routing");
    sim.st.tap_slot(0, 0);
    assert!(sim.st.p.clip(0, 0).unwrap().is_midi());
    assert!(sim.st.edit_clip(0, 0, |c| {
        let m = c.as_midi_mut().unwrap();
        m.toggle(0.0, 60, 0.25, 100);
        m.toggle(1.0, 64, 0.25, 100);
        true
    }));
    sim.run(2);
    sim.st.tap_slot(0, 0);
    let mut view = NoteView::default();
    let mut keys = Vec::new();
    for _ in 0..700 {
        sim.run(1);
        sim.st.notes.inbox(slot).unwrap().poll(&mut view);
        for k in [60usize, 64] {
            if view.keys[k] != 0 && !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    assert_eq!(keys, vec![60, 64], "both steps reached the instrument in order");
}

#[test]
fn notes_played_live_on_an_armed_note_track_are_recorded_then_played_back() {
    let mut sim = Sim::new();
    let slot = sim.st.notes.declare_instrument("inst", "Inst").unwrap();
    sim.st.step_instrument(0, 1);
    sim.st.p.tracks[0].rec_from = Some(LIVE.into());
    sim.st.sync_inputs(0);
    sim.st.set_arm(0, true);
    sim.st.p.rec_bars = 1;
    sim.run(2);
    sim.st.tap_slot(0, 0);
    sim.run(1);
    assert_eq!(sim.st.state(0, 0), REC_QUEUED);
    let mut on = false;
    let mut off = false;
    while sim.beat() < 5.0 {
        if !on && sim.beat() >= 1.0 {
            sim.st.live_note(62, 99);
            on = true;
        }
        if !off && sim.beat() >= 1.5 {
            sim.st.live_note(62, 0);
            off = true;
        }
        sim.run(1);
    }
    let clip = sim.st.p.clip(0, 0).expect("a clip was made");
    let m = clip.as_midi().unwrap();
    assert_eq!(m.len, 4.0);
    assert_eq!(m.notes.len(), 1, "{:?}", m.notes);
    assert_eq!(m.notes[0].key, 62);
    assert!((m.notes[0].start - 1.0).abs() < 0.03);
    let mut view = NoteView::default();
    let mut strikes = 0;
    let mut last = 0u8;
    for _ in 0..450 {
        sim.run(1);
        sim.st.notes.inbox(slot).unwrap().poll(&mut view);
        if view.strikes[62] != last {
            strikes += 1;
            last = view.strikes[62];
        }
    }
    assert!(strikes >= 2, "the clip loops its note into the instrument: {strikes}");
}

#[test]
fn scenes_launch_whole_rows_and_stop_all_stops_everything() {
    let mut sim = Sim::new();
    for t in 0..3 {
        sim.st.new_clip(t, 2);
    }
    sim.st.p.quant = Quant::None;
    sim.st.launch_scene(2);
    sim.run(8);
    assert!((0..3).all(|t| matches!(sim.st.state(t, 2), PLAYING | QUEUED)));
    sim.run(400);
    assert!((0..3).all(|t| sim.st.state(t, 2) == PLAYING));
    sim.st.launch_scene(5);
    assert!(sim.st.status.contains("empty"), "{}", sim.st.status);
    sim.st.stop_all();
    sim.run(4);
    assert!((0..3).all(|t| sim.st.state(t, 2) == STOPPED));
}

#[test]
fn tapping_a_playing_clip_stops_it_and_tapping_a_queued_one_cancels() {
    let mut sim = Sim::new();
    sim.st.new_clip(0, 0);
    sim.st.new_clip(1, 1);
    sim.run(2);
    sim.st.tap_slot(0, 0);
    sim.run(600);
    assert_eq!(sim.st.state(0, 0), PLAYING);
    sim.st.tap_slot(1, 1);
    sim.run(3);
    assert_eq!(sim.st.state(1, 1), QUEUED);
    sim.st.tap_slot(1, 1);
    sim.run(3);
    assert_eq!(sim.st.state(1, 1), STOPPED, "a second tap cancels the pending launch");
    assert_eq!(sim.st.state(0, 0), PLAYING, "and the playing clip carries on");
    sim.st.tap_slot(0, 0);
    sim.run(3);
    assert_eq!(sim.st.state(0, 0), STOP_QUEUED);
}

#[test]
fn performing_in_the_session_records_an_arrangement_that_plays_back_the_same() {
    let mut sim = Sim::new();
    for s in 0..2 {
        let clip = Clip::audio("c", AudioClip::from_take(Arc::new(AudioData { samples: vec![0.5; 96_000], rate: 48_000 }), s as u32 + 1, 120.0));
        sim.st.p.put(4, s, Some(clip));
        sim.st.sync_slot(4, s);
    }
    sim.st.p.tracks[4].kind = TrackKind::Audio;
    sim.st.p.quant = Quant::Bar;
    sim.run(2);
    sim.st.set_arr_record(true);
    sim.st.launch(4, 0);
    sim.run_to(8.2);
    sim.st.launch(4, 1);
    sim.run_to(16.2);
    sim.st.stop_track(4);
    sim.run_to(20.2);
    sim.st.set_arr_record(false);
    let lane = &sim.st.p.tracks[4].arr;
    assert_eq!(lane.len(), 2, "{:?}", lane.iter().map(|c| (c.start, c.len)).collect::<Vec<_>>());
    assert!(lane[0].start.abs() < 0.01 && (lane[0].len - 12.0).abs() < 0.02, "first launch on the bar line, until the second lands");
    assert!((lane[1].start - 12.0).abs() < 0.02, "the second launch waited for its bar");
    let end = lane.iter().map(|c| c.start + c.len).fold(0.0, f64::max);
    assert!((end - 20.0).abs() < 0.02, "ends where the quantized stop landed: {end}");
    sim.st.stop();
    sim.run(4);
    sim.out.clear();
    sim.st.arr_play();
    sim.run_to(22.0);
    assert!(sim.peak_between(5.0, 7.0) > 0.2, "sounds where the performance sounded");
    assert!(sim.peak_between(13.0, 15.0) > 0.2, "and its second clip");
    assert!(sim.peak_between(20.5, 21.5) < 1e-6, "silent after the stop");
}

#[test]
fn the_shared_tempo_is_followed_in_both_directions() {
    let mut sim = Sim::new();
    sim.st.set_bpm(100.0);
    assert_eq!(sim.st.clock.bpm(), 100.0, "the Studio sets the device tempo");
    sim.st.clock.set_bpm(133.0);
    sim.st.pump();
    assert_eq!(sim.st.p.bpm, 133.0, "and follows the Tempo app");
    sim.st.set_beats_per_bar(3);
    assert_eq!(sim.st.clock.bar_beats(), 3.0);
    sim.st.clock.beats_per_bar.store(6, Ordering::Relaxed);
    sim.st.pump();
    assert_eq!(sim.st.p.beats_per_bar, 6);
}

#[test]
fn tap_tempo_needs_two_taps_and_follows_their_spacing() {
    let mut sim = Sim::new();
    sim.st.tap_tempo();
    assert!(sim.st.status.contains("again"));
    std::thread::sleep(Duration::from_millis(500));
    sim.st.tap_tempo();
    assert!((sim.st.p.bpm - 120.0).abs() < 15.0, "{}", sim.st.p.bpm);
}

#[test]
fn recording_a_control_move_makes_an_automation_lane_that_plays_back() {
    let mut sim = Sim::new();
    let c = Clip::audio("c", AudioClip::from_take(Arc::new(AudioData { samples: vec![1.0; 192_000], rate: 48_000 }), 1, 120.0));
    sim.st.p.put(4, 0, Some(c));
    sim.st.sync_slot(4, 0);
    sim.st.p.quant = Quant::None;
    sim.st.launch(4, 0);
    sim.run(4);
    sim.st.toggle_auto_rec();
    for i in 0..40 {
        sim.st.set_vol(4, 1.0 - i as f32 * 0.025);
        sim.run(8);
    }
    sim.st.toggle_auto_rec();
    sim.run(3);
    let pts = sim.st.p.clip(4, 0).unwrap().lane(AutoParam::Vol).expect("a lane was recorded").points.len();
    assert!((2..=24).contains(&pts), "a smooth ramp is thinned to a few points, not kept sample by sample: {pts} points");
    sim.run(3);
    sim.out.clear();
    sim.st.set_vol(4, 1.0);
    sim.run_to(sim.beat() + 8.0);
    let mut lo = f32::MAX;
    let mut hi = 0.0f32;
    for w in sim.out.chunks(2400) {
        let m = w.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        lo = lo.min(m);
        hi = hi.max(m);
    }
    assert!(hi > lo * 1.5 + 0.01, "the level moves with the recorded lane: {lo}..{hi}");
}

#[test]
fn track_kind_and_solo_follow_the_rules_and_reach_the_engine() {
    let mut sim = Sim::new();
    sim.st.new_clip(0, 0);
    assert!(!sim.st.set_kind(0, TrackKind::Audio));
    assert!(sim.st.status.contains("keeps its kind"), "{}", sim.st.status);
    sim.st.toggle_solo(5);
    assert!(!sim.st.track_rt(0).audible && sim.st.track_rt(5).audible);
    sim.st.toggle_mute(5);
    assert!(!sim.st.track_rt(5).audible, "mute beats solo");
}

#[test]
fn the_mixers_arm_button_and_the_studio_stay_in_step() {
    let mut sim = Sim::new();
    let link = Arc::new(crate::studio_link::StudioLink::new());
    sim.st.link_armed = Some(Arc::clone(&link));
    audio_ready(&mut sim, 4);
    assert!(link.is_armed("Plaits"), "arming the track arms the app for the Mixer's light");
    sim.st.set_arm(4, false);
    assert!(!link.is_armed("Plaits"));
}

#[test]
fn the_instrument_picker_skips_this_app_and_cycles_back_to_none() {
    let mut sim = Sim::new();
    sim.st.notes.declare_instrument("studio", "Studio Self");
    sim.st.notes.declare_instrument("a", "Alpha");
    sim.st.step_instrument(1, 1);
    assert_eq!(sim.st.instrument_label(1), "Alpha");
    sim.st.step_instrument(1, 1);
    assert_eq!(sim.st.instrument_label(1), "no instrument");
}

#[test]
fn undo_restores_a_deleted_clip_in_the_engine_too() {
    let mut sim = Sim::new();
    sim.st.new_clip(0, 0);
    sim.run(3);
    assert_eq!(sim.st.state(0, 0), STOPPED);
    sim.st.delete_clip(0, 0);
    sim.run(3);
    assert_eq!(sim.st.state(0, 0), EMPTY);
    sim.st.undo();
    sim.run(3);
    assert_eq!(sim.st.state(0, 0), STOPPED);
    assert!(sim.st.redo());
    sim.run(3);
    assert_eq!(sim.st.state(0, 0), EMPTY);
    assert!(!sim.st.redo());
}

#[test]
fn overdubbing_a_playing_audio_clip_layers_a_new_take_on_it_and_undo_takes_it_off() {
    let mut sim = Sim::new();
    audio_ready(&mut sim, 4);
    sim.st.p.rec_bars = 1;
    sim.run(2);
    sim.st.tap_slot(4, 0);
    sim.run_to(9.5);
    assert_eq!(sim.st.state(4, 0), PLAYING);
    let id0 = sim.st.p.clip(4, 0).unwrap().as_audio().unwrap().data_id;
    // A second pass with a different level on the input, laid over the playing clip.
    *sim.input.lock().unwrap() = vec![0.5; FR];
    assert!(sim.st.start_record(4, 0), "{}", sim.st.status);
    sim.run_to(20.0);
    let a = sim.st.p.clip(4, 0).unwrap().as_audio().unwrap().clone();
    assert_ne!(a.data_id, id0, "the sum is a new sound");
    let s = &a.data.as_ref().unwrap().samples;
    let mid = &s[s.len() / 10..s.len() * 9 / 10];
    let good = mid.iter().filter(|v| (**v - 0.75).abs() < 0.02).count();
    assert!(good * 100 > mid.len() * 98, "0.25 + 0.5 layered: {good} of {}", mid.len());
    assert_eq!(sim.st.state(4, 0), PLAYING, "it kept playing under the overdub");
    assert!(sim.st.undo());
    let back = sim.st.p.clip(4, 0).unwrap().as_audio().unwrap();
    assert!(back.data.as_ref().unwrap().samples.iter().all(|v| *v == 0.25), "undo restores the first take");
}

#[test]
fn the_overdub_mix_follows_trim_gain_and_reverse() {
    let mut a = AudioClip::from_take(Arc::new(AudioData { samples: vec![0.0; 96_000], rate: 48_000 }), 1, 120.0);
    a.gain = 2.0;
    a.start_b = 1.0;
    a.end_b = 3.0;
    let take: Vec<f32> = (0..48_000).map(|i| i as f32 / 48_000.0).collect();
    let out = overdub_mix(&a, &take, 48_000).unwrap();
    assert!(out.samples[..48_000 / 2].iter().all(|v| *v == 0.0), "before the trim is untouched");
    let j = 24_000 + 12_000; // a quarter of the way into the region
    assert!((out.samples[j] - 0.25 / 2.0).abs() < 0.01, "level is divided by the gain: {}", out.samples[j]);
    a.reverse = true;
    let out = overdub_mix(&a, &take, 48_000).unwrap();
    assert!((out.samples[j] - 0.75 / 2.0).abs() < 0.01, "reversed clips take it backwards: {}", out.samples[j]);
}

#[test]
fn bouncing_a_note_clip_records_its_instrument_into_an_audio_clip_that_loops() {
    let mut sim = Sim::new();
    // The instrument is called like the audio source it makes ("Plaits" is on the bus).
    sim.st.notes.declare_instrument("plaits", "Plaits").unwrap();
    sim.st.step_instrument(0, 1);
    assert_eq!(sim.st.instrument_label(0), "Plaits");
    sim.st.p.rec_bars = 1;
    sim.st.new_clip(0, 2);
    sim.st.edit_clip(0, 2, |c| c.as_midi_mut().map(|m| m.toggle(0.0, 60, 1.0, 100)).is_some());
    sim.run(2);
    assert!(sim.st.bounce_note_clip(0, 2), "{}", sim.st.status);
    sim.run(2);
    // Same slot on the first audio track that listens to it.
    assert!(matches!(sim.st.state(4, 2), REC_QUEUED | RECORDING), "{}", sim.st.state(4, 2));
    assert!(sim.st.p.tracks[4].arm && sim.st.p.tracks[4].input.as_deref() == Some("Plaits"));
    sim.run_to(12.0);
    let a = sim.st.p.clip(4, 2).expect("the take became an audio clip").as_audio().unwrap();
    assert!((a.len_beats() - 4.0).abs() < 1e-9, "one bar: {}", a.len_beats());
    assert_eq!(sim.st.state(4, 2), PLAYING, "and loops");
    assert!(sim.st.p.clip(0, 2).unwrap().is_midi(), "the note clip is untouched");
    // Without an instrument, or with the count-in on, it says why.
    sim.st.step_instrument(1, 0);
    assert!(!sim.st.bounce_note_clip(1, 0));
    sim.st.p.count_in = true;
    assert!(!sim.st.bounce_note_clip(0, 2) && sim.st.status.contains("CNT-IN"), "{}", sim.st.status);
}

#[test]
fn a_punch_window_keeps_only_its_part_of_an_overdub_and_ramps_the_edges() {
    // 4 beats at 120 BPM = 2 s of silence; the take is a constant 1.0; the window is beat 1 to beat 2.
    let a = AudioClip::from_take(Arc::new(AudioData { samples: vec![0.0; 96_000], rate: 48_000 }), 4, 120.0);
    let take = vec![1.0f32; 96_000];
    let out = overdub_mix_window(&a, &take, 48_000, Some((1.0, 2.0))).unwrap();
    let at = |beat: f64| out.samples[(beat * 24_000.0) as usize];
    assert_eq!(at(0.5), 0.0, "before the window");
    assert_eq!(at(2.5), 0.0, "after the window");
    assert!((at(1.5) - 1.0).abs() < 1e-4, "inside it");
    assert!(at(1.0) < 0.1 && at(1.0) >= 0.0, "the edge ramps up instead of clicking: {}", at(1.0));
    let all = overdub_mix_window(&a, &take, 48_000, None).unwrap();
    assert!((all.samples[1000] - 1.0).abs() < 1e-4, "no window keeps everything");
}

#[test]
fn punch_filters_a_note_overdub_and_steps_stay_inside_sane_bounds() {
    let mut sim = Sim::new();
    sim.st.new_clip(0, 0);
    sim.st.toggle_punch();
    assert!(sim.st.p.punch_on);
    sim.st.step_punch(0, 1);
    sim.st.step_punch(1, 1);
    assert_eq!((sim.st.p.punch_in, sim.st.p.punch_out), (1.0, 5.0));
    for _ in 0..30 {
        sim.st.step_punch(0, 1);
    }
    assert!(sim.st.p.punch_in < sim.st.p.punch_out, "in never passes out");
    for _ in 0..60 {
        sim.st.step_punch(1, -1);
    }
    assert!(sim.st.p.punch_out > sim.st.p.punch_in);
    sim.st.p.punch_in = 1.0;
    sim.st.p.punch_out = 2.0;
    let notes = vec![Note { start: 0.5, len: 0.25, key: 60, vel: 100 }, Note { start: 1.5, len: 0.25, key: 62, vel: 100 }, Note { start: 2.5, len: 0.25, key: 64, vel: 100 }];
    sim.st.midi_take(0, 0, notes, 0.0, 4.0, true);
    let m = sim.st.p.clip(0, 0).unwrap().as_midi().unwrap();
    assert_eq!(m.notes.len(), 1);
    assert_eq!(m.notes[0].key, 62);
    // Saved with the project, and an old file has punch off.
    let mut v: serde_json::Value = serde_json::from_str(&sim.st.p.to_json()).unwrap();
    assert_eq!(v["punch_on"], true);
    for k in ["punch_on", "punch_in", "punch_out"] {
        v.as_object_mut().unwrap().remove(k);
    }
    let old = Project::from_json(&v.to_string()).unwrap();
    assert!(!old.punch_on && old.punch_window().is_none());
}
