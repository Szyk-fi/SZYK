//! Engine tests: the real `Engine` against a real `Clock`, the way the audio
//! callback drives it (block after block, the clock moved on after each).

use super::*;
use crate::apps::studio::model::{AudioData, Note};
use crate::clock::Clock;
use crate::note_bus::{NoteBus, NoteView, NONE};
use std::sync::atomic::Ordering;

pub const SR: f32 = 48_000.0;
pub const FR: usize = 256;
/// Output gain of a default track at the centre through the default master.
const G: f32 = 0.85 * 0.9;

pub struct Rig {
    pub eng: Engine,
    pub link: Arc<Link>,
    pub clock: Arc<Clock>,
    pub bus: Arc<NoteBus>,
}

impl Rig {
    pub fn new() -> Rig {
        let bus = Arc::new(NoteBus::new());
        let outs = (0..TRACKS).map(|i| bus.register_source_routed(&format!("Studio T{}", i + 1), NONE)).collect();
        let link = Link::new();
        let eng = Engine::with_inboxes(Arc::clone(&link), outs, bus.inboxes());
        let clock = Arc::new(Clock::new());
        clock.set_bpm(120.0);
        Rig { eng, link, clock, bus }
    }
    /// Starts the transport and renders the block that applies it.
    pub fn start(&mut self) {
        self.clock.start();
        self.run(1);
    }
    /// Renders `blocks` blocks; returns the left channel and each block's first beat.
    pub fn run(&mut self, blocks: usize) -> (Vec<f32>, Vec<f64>) {
        let mut out = Vec::new();
        let mut beats = Vec::new();
        for _ in 0..blocks {
            let snap = self.clock.snap();
            beats.push(snap.beat);
            self.eng.block(&snap, SR, FR);
            out.extend_from_slice(&self.eng.out_l[..FR]);
            self.clock.end_block(FR, SR);
        }
        (out, beats)
    }
    pub fn beat(&self) -> f64 {
        self.clock.snap().beat
    }
    /// Renders until the clock reaches `beat`.
    pub fn run_to(&mut self, beat: f64) -> (Vec<f32>, Vec<f64>) {
        let mut out = (Vec::new(), Vec::new());
        while self.beat() < beat {
            let (o, b) = self.run(1);
            out.0.extend(o);
            out.1.extend(b);
        }
        out
    }
    pub fn events(&self) -> Vec<Evt> {
        let mut v = Vec::new();
        while let Some(e) = self.link.evt.pop() {
            v.push(e);
        }
        v
    }
    pub fn send(&self, c: Cmd) {
        assert!(self.link.send(c));
    }
}

/// A sound of `beats` beats at 120 BPM, every sample `f(i / n)`.
pub fn audio_clip(beats: f64, f: impl Fn(f32) -> f32, looping: bool) -> Arc<ClipRt> {
    let n = (beats * 0.5 * SR as f64) as usize;
    let samples: Vec<f32> = (0..n).map(|i| f(i as f32 / n as f32)).collect();
    Arc::new(ClipRt::plain(Body::Audio { data: Arc::new(AudioData { samples, rate: 48_000 }), start_f: 0.0, end_f: n as f64, gain: 1.0, reverse: false, warp: true }, beats, looping))
}

pub fn midi_clip(len: f64, notes: &[(f64, f64, u8)]) -> Arc<ClipRt> {
    let notes: Vec<Note> = notes.iter().map(|(s, l, k)| Note { start: *s, len: *l, key: *k, vel: 100 }).collect();
    Arc::new(ClipRt::plain(Body::Midi { notes: notes.into_boxed_slice(), loop_start: 0.0 }, len, true))
}

fn first_nonzero(x: &[f32]) -> Option<usize> {
    x.iter().position(|v| v.abs() > 1e-6)
}

#[test]
fn a_clip_waits_for_the_bar_line_and_starts_on_its_first_sample() {
    let mut r = Rig::new();
    r.start();
    r.send(Cmd::Slot(0, 0, Some(audio_clip(4.0, |_| 0.5, true))));
    r.run(10);
    r.send(Cmd::Launch { t: 0, s: 0, q: 4.0, at: None });
    let (out, _) = r.run(3);
    assert_eq!(r.link.state_of(0, 0), QUEUED, "queued, not playing");
    assert!(first_nonzero(&out).is_none());
    let origin = r.beat();
    let (out, _) = r.run_to(4.5);
    let first = first_nonzero(&out).expect("the clip starts");
    // 4 beats at 120 BPM and 48 kHz is exactly 96 000 samples from the transport start.
    let at = (origin * 24_000.0).round() as usize + first;
    assert!((96_000..=96_001).contains(&at), "starts on the bar line, sample {at}");
    assert_eq!(r.link.state_of(0, 0), PLAYING);
    assert!((out[first + 100] - 0.5 * G).abs() < 1e-3, "{}", out[first + 100]);
    let evs = r.events();
    assert!(evs.iter().any(|e| matches!(e, Evt::Started { t: 0, s: 0, beat } if (*beat - 4.0).abs() < 1e-6)));
}

#[test]
fn quantize_none_launches_at_once_and_a_beat_grid_waits_for_the_beat() {
    let mut r = Rig::new();
    r.start();
    r.send(Cmd::Slot(0, 0, Some(audio_clip(4.0, |_| 0.5, true))));
    r.send(Cmd::Slot(1, 0, Some(audio_clip(4.0, |_| 0.5, true))));
    r.run(3);
    r.send(Cmd::Launch { t: 0, s: 0, q: 0.0, at: None });
    let (a, _) = r.run(1);
    assert!(first_nonzero(&a).is_some_and(|i| i == 0), "immediate");
    r.send(Cmd::Launch { t: 1, s: 0, q: 1.0, at: None });
    let before = r.beat();
    let (_, beats) = r.run_to(before + 0.6);
    assert_eq!(r.link.state_of(1, 0), QUEUED, "still waiting for the beat ({:?})", beats.last());
    r.run_to(1.2);
    assert_eq!(r.link.state_of(1, 0), PLAYING);
}

#[test]
fn a_looping_clip_keeps_its_place_on_the_grid_through_a_tempo_change() {
    let mut r = Rig::new();
    r.start();
    r.send(Cmd::Slot(0, 0, Some(audio_clip(4.0, |p| p * 0.8, true))));
    r.send(Cmd::Launch { t: 0, s: 0, q: 0.0, at: None });
    r.run(1);
    let start = 0.0;
    let mut checked = 0;
    for step in 0..500 {
        if step == 150 {
            r.clock.set_bpm(90.0);
        }
        let (out, beats) = r.run(1);
        let phase = (beats[0] - start).rem_euclid(4.0) / 4.0;
        let want = phase as f32 * 0.8 * G;
        // The block's first sample sits at the block's beat.
        assert!((out[0] - want).abs() < 0.01, "step {step} beat {} wanted {want} got {}", beats[0], out[0]);
        checked += 1;
    }
    assert!(r.beat() > 4.0, "ran past a loop wrap");
    assert_eq!(checked, 500);
}

#[test]
fn a_one_shot_plays_once_then_stops_and_says_so() {
    let mut r = Rig::new();
    r.start();
    r.send(Cmd::Slot(0, 0, Some(audio_clip(1.0, |_| 0.5, false))));
    r.send(Cmd::Launch { t: 0, s: 0, q: 0.0, at: None });
    let (out, _) = r.run_to(2.0);
    let n = out.iter().filter(|v| v.abs() > 1e-6).count();
    assert!((23_900..=24_100).contains(&n), "one beat of sound, got {n} samples");
    assert_eq!(r.link.state_of(0, 0), STOPPED);
    assert!(r.events().iter().any(|e| matches!(e, Evt::Stopped { t: 0, s: 0, .. })));
}

#[test]
fn a_quantized_stop_lets_the_clip_play_to_the_bar_line() {
    let mut r = Rig::new();
    r.start();
    r.send(Cmd::Slot(0, 0, Some(audio_clip(8.0, |_| 0.5, true))));
    r.send(Cmd::Launch { t: 0, s: 0, q: 0.0, at: None });
    r.run_to(1.0);
    r.send(Cmd::Stop { t: 0, q: 4.0 });
    r.run(1);
    assert_eq!(r.link.state_of(0, 0), STOP_QUEUED);
    let b0 = r.beat();
    let (out, _) = r.run_to(4.5);
    let silent_from = out.iter().rposition(|v| v.abs() > 1e-6).unwrap();
    let at = (b0 * 24_000.0).round() as usize + silent_from;
    assert!((95_990..=96_000).contains(&at), "stopped at the bar line, last sound at {at}");
    assert_eq!(r.link.state_of(0, 0), STOPPED);
}

#[test]
fn restarting_the_transport_restarts_playing_clips_from_their_beginning() {
    let mut r = Rig::new();
    r.start();
    r.send(Cmd::Slot(0, 0, Some(audio_clip(4.0, |p| p * 0.8, true))));
    r.send(Cmd::Launch { t: 0, s: 0, q: 0.0, at: None });
    r.run_to(2.0);
    r.clock.start();
    r.run(2);
    let (out, beats) = r.run(1);
    assert!(beats[0] < 0.1, "the beat restarted");
    assert!(out[0] < 0.05, "and the clip with it: {}", out[0]);
}

#[test]
fn a_launch_asked_for_while_stopped_waits_for_the_transport() {
    let mut r = Rig::new();
    r.send(Cmd::Slot(0, 0, Some(audio_clip(4.0, |_| 0.5, true))));
    r.send(Cmd::Launch { t: 0, s: 0, q: 4.0, at: None });
    let (out, _) = r.run(5);
    assert!(out.iter().all(|v| *v == 0.0), "a stopped transport is silent");
    assert_eq!(r.link.state_of(0, 0), QUEUED);
    r.clock.start();
    let (out, _) = r.run(3);
    assert!(first_nonzero(&out[FR..]).is_some_and(|i| i < 4), "it starts with the transport");
}

#[test]
fn recording_a_bar_keeps_exactly_what_arrived_from_the_bar_line_on() {
    let mut r = Rig::new();
    let input = Arc::new(Mutex::new(vec![0.25f32; FR]));
    r.send(Cmd::AudioIn(1, Some(Arc::clone(&input))));
    r.send(Cmd::Track(1, TrackRt { arm: true, ..TrackRt::default() }));
    r.start();
    r.run(10);
    r.send(Cmd::RecAudio { t: 1, s: 0, buf: vec![0.0; 200_000].into_boxed_slice(), bars: 1, q: 4.0 });
    r.run(2);
    assert_eq!(r.link.state_of(1, 0), REC_QUEUED);
    r.run_to(4.2);
    assert_eq!(r.link.state_of(1, 0), RECORDING);
    r.run_to(8.5);
    let take = r.events().into_iter().find_map(|e| match e {
        Evt::AudioTake { t: 1, s: 0, buf, frames, start, beats } => Some((buf, frames, start, beats)),
        _ => None,
    });
    let (buf, frames, start, beats) = take.expect("the take comes back");
    assert_eq!((start, beats), (4.0, 4.0));
    assert!((95_700..=96_300).contains(&frames), "a bar is 96 000 frames, got {frames}");
    assert!(buf[..frames].iter().all(|v| *v == 0.25), "every kept sample is the input");
    assert!(buf[frames..].iter().all(|v| *v == 0.0), "and nothing past the end");
    assert_eq!(r.link.state_of(1, 0), EMPTY, "nothing is placed until the UI makes a clip of it");
}

#[test]
fn recording_stops_with_a_full_buffer_rather_than_overrunning() {
    let mut r = Rig::new();
    let input = Arc::new(Mutex::new(vec![0.5f32; FR]));
    r.send(Cmd::AudioIn(0, Some(input)));
    r.send(Cmd::Track(0, TrackRt { arm: true, ..TrackRt::default() }));
    r.start();
    r.send(Cmd::RecAudio { t: 0, s: 3, buf: vec![0.0; 1000].into_boxed_slice(), bars: 0, q: 0.0 });
    r.run(20);
    let take = r.events().into_iter().find_map(|e| match e {
        Evt::AudioTake { frames, .. } => Some(frames),
        _ => None,
    });
    assert_eq!(take, Some(1000));
}

#[test]
fn a_note_played_on_a_source_is_recorded_at_its_place_in_the_bar() {
    let mut r = Rig::new();
    let mut keys = r.bus.register_source("Keys");
    r.send(Cmd::MidiIn(0, Some(r.bus.tap("Keys"))));
    r.send(Cmd::Track(0, TrackRt { midi: true, arm: true, ..TrackRt::default() }));
    r.start();
    r.run(2);
    r.send(Cmd::RecMidi { t: 0, s: 0, notes: Vec::with_capacity(MAX_NOTES), bars: 1, len: 4.0, q: 4.0, overdub: false });
    let mut on = false;
    let mut off = false;
    while r.beat() < 9.0 {
        let b = r.beat();
        if !on && b >= 5.0 {
            keys.note_on(60, 100);
            on = true;
        }
        if !off && b >= 5.5 {
            keys.note_off(60);
            off = true;
        }
        r.run(1);
    }
    let take = r.events().into_iter().find_map(|e| match e {
        Evt::MidiTake { notes, start, beats, overdub, .. } => Some((notes, start, beats, overdub)),
        _ => None,
    });
    let (notes, start, beats, overdub) = take.expect("a MIDI take comes back");
    assert_eq!((start, beats, overdub), (4.0, 4.0, false));
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].key, 60);
    assert_eq!(notes[0].vel, 100);
    assert!((notes[0].start - 1.0).abs() < 0.03, "start {}", notes[0].start);
    assert!((notes[0].len - 0.5).abs() < 0.05, "len {}", notes[0].len);
}

/// Routes track `t`'s note output at a declared instrument and returns its inbox slot.
fn instrument_for(r: &Rig, t: usize) -> usize {
    let slot = r.bus.declare_instrument("inst", &format!("Inst {t}")).unwrap();
    let src = r.bus.sources().into_iter().find(|(n, _, _)| *n == format!("Studio T{}", t + 1)).unwrap();
    src.2.store(slot, Ordering::Relaxed);
    slot
}

#[test]
fn a_note_clip_plays_its_notes_into_the_chosen_instrument_on_the_beat_and_loops() {
    let mut r = Rig::new();
    let slot = instrument_for(&r, 0);
    r.send(Cmd::Track(0, TrackRt { midi: true, ..TrackRt::default() }));
    r.send(Cmd::Slot(0, 0, Some(midi_clip(4.0, &[(0.0, 1.0, 60), (2.0, 0.5, 64)]))));
    r.start();
    r.run(2);
    r.send(Cmd::Launch { t: 0, s: 0, q: 4.0, at: None });
    let mut view = NoteView::default();
    let mut struck: Vec<(u8, f64)> = Vec::new();
    let mut released: Vec<(u8, f64)> = Vec::new();
    let mut last = [0u8; 128];
    let mut held = [false; 128];
    while r.beat() < 12.5 {
        let b = r.beat();
        r.run(1);
        r.bus.inbox(slot).unwrap().poll(&mut view);
        for k in 0..128 {
            if view.strikes[k] != last[k] {
                struck.push((k as u8, b));
                last[k] = view.strikes[k];
            }
            let h = view.keys[k] != 0;
            if held[k] && !h {
                released.push((k as u8, b));
            }
            held[k] = h;
        }
    }
    // The clip was launched on the bar at beat 4: strikes at 4, 6, 8, 10, 12.
    let at = |k: u8| struck.iter().filter(|(kk, _)| *kk == k).map(|(_, b)| *b).collect::<Vec<_>>();
    let c = at(60);
    let e = at(64);
    assert_eq!(c.len(), 3, "C three times: {c:?} E {e:?} released {released:?}");
    assert_eq!(e.len(), 2, "E twice: {e:?}");
    for (got, want) in c.iter().zip([4.0, 8.0, 12.0]).chain(e.iter().zip([6.0, 10.0])) {
        assert!((got - want).abs() < 0.03, "wanted a strike at {want}, got {got}");
    }
    let off60 = released.iter().find(|(k, _)| *k == 60).unwrap().1;
    assert!((off60 - 5.0).abs() < 0.03, "the one-beat note ends at beat 5, got {off60}");
}

#[test]
fn stopping_a_note_clip_releases_its_notes() {
    let mut r = Rig::new();
    let slot = instrument_for(&r, 0);
    r.send(Cmd::Track(0, TrackRt { midi: true, ..TrackRt::default() }));
    r.send(Cmd::Slot(0, 0, Some(midi_clip(4.0, &[(0.0, 8.0, 60)]))));
    r.start();
    r.send(Cmd::Launch { t: 0, s: 0, q: 0.0, at: None });
    r.run(4);
    assert!(r.bus.inbox(slot).unwrap().any_held());
    r.send(Cmd::StopAll);
    r.run(2);
    assert!(!r.bus.inbox(slot).unwrap().any_held(), "nothing is left hanging on the instrument");
}

#[test]
fn overdubbing_a_playing_note_clip_adds_to_it_on_the_loop() {
    let mut r = Rig::new();
    let mut keys = r.bus.register_source("Keys");
    r.send(Cmd::MidiIn(0, Some(r.bus.tap("Keys"))));
    r.send(Cmd::Track(0, TrackRt { midi: true, arm: true, ..TrackRt::default() }));
    r.send(Cmd::Slot(0, 0, Some(midi_clip(4.0, &[(0.0, 0.5, 60)]))));
    r.start();
    r.send(Cmd::Launch { t: 0, s: 0, q: 0.0, at: None });
    r.run(2);
    r.send(Cmd::RecMidi { t: 0, s: 0, notes: Vec::with_capacity(MAX_NOTES), bars: 1, len: 4.0, q: 0.0, overdub: true });
    let mut played = false;
    while r.beat() < 7.0 {
        if !played && r.beat() >= 5.5 {
            keys.note_on(67, 90);
            played = true;
        }
        if played && r.beat() >= 5.75 {
            keys.note_off(67);
        }
        r.run(1);
    }
    r.send(Cmd::StopRec { t: 0 });
    r.run_to(9.0);
    let take = r.events().into_iter().find_map(|e| match e {
        Evt::MidiTake { notes, overdub, .. } => Some((notes, overdub)),
        _ => None,
    });
    let (notes, overdub) = take.expect("take");
    assert!(overdub);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].key, 67);
    assert!((notes[0].start - 1.5).abs() < 0.03, "5.5 is beat 1.5 of the loop, got {}", notes[0].start);
    assert_eq!(r.link.state_of(0, 0), PLAYING, "the clip kept playing under the overdub");
}

#[test]
fn the_arrangement_plays_its_clips_where_they_sit_and_loops_a_region() {
    let mut r = Rig::new();
    r.send(Cmd::Arr(0, vec![ArrRt { start: 4.0, len: 4.0, offset: 0.0, clip: audio_clip(4.0, |_| 0.5, true) }].into()));
    r.send(Cmd::ArrMode(0, true));
    r.start();
    let (out, beats) = r.run_to(10.0);
    let level = |lo: f64, hi: f64| {
        let idx: Vec<usize> = (0..out.len()).filter(|i| {
            let b = beats[i / FR] + (i % FR) as f64 / 24_000.0;
            b >= lo && b < hi
        }).collect();
        idx.iter().map(|i| out[*i].abs()).fold(0.0, f32::max)
    };
    assert!(level(0.0, 3.9) < 1e-6, "silent before the clip");
    assert!((level(4.1, 7.9) - 0.5 * G).abs() < 1e-3, "sounds where the clip sits");
    assert!(level(8.1, 9.9) < 1e-6, "and stops where it ends");
    // Loop bars 4..8: the clip carries on past beat 8.
    r.send(Cmd::Globals(Globals { loop_on: true, loop_a: 4.0, loop_b: 8.0, ..Globals::default() }));
    r.clock.start();
    r.run(2);
    let (out, _) = r.run_to(13.0);
    let late = &out[(10.5 * 24_000.0) as usize..];
    assert!(late.iter().filter(|v| v.abs() > 0.1).count() > 20_000, "the loop keeps sounding after the region end");
}

#[test]
fn track_automation_overrides_the_fader_while_the_clip_plays() {
    let mut r = Rig::new();
    let mut c = audio_clip(4.0, |_| 1.0, true);
    Arc::get_mut(&mut c).unwrap().auto = vec![LaneRt { param: AutoParam::Vol, pts: vec![(0.0, 0.0), (4.0, 1.0)].into_boxed_slice(), curves: Box::new([]) }].into_boxed_slice();
    r.send(Cmd::Slot(0, 0, Some(c)));
    r.start();
    r.send(Cmd::Launch { t: 0, s: 0, q: 0.0, at: None });
    let (out, _) = r.run_to(4.0);
    let q1 = out[(0.5 * 24_000.0) as usize].abs();
    let q3 = out[(3.5 * 24_000.0) as usize].abs();
    assert!(q1 < 0.2 * 0.9 && q3 > 0.75 * 0.9 * 0.7, "volume rises over the clip: {q1} -> {q3}");
}

#[test]
fn a_send_feeds_the_reverb_which_rings_after_the_clip_ends() {
    let mut r = Rig::new();
    r.send(Cmd::Track(0, TrackRt { sa: 1.0, ..TrackRt::default() }));
    r.send(Cmd::Slot(0, 0, Some(audio_clip(0.25, |_| 0.8, false))));
    r.start();
    r.send(Cmd::Launch { t: 0, s: 0, q: 0.0, at: None });
    let (out, _) = r.run_to(2.5);
    let tail = &out[(1.0 * 24_000.0) as usize..(1.5 * 24_000.0) as usize];
    assert!(tail.iter().any(|v| v.abs() > 1e-4), "the reverb return still rings a beat after the dry sound");
    let mut dry = Rig::new();
    dry.send(Cmd::Slot(0, 0, Some(audio_clip(0.25, |_| 0.8, false))));
    dry.start();
    dry.send(Cmd::Launch { t: 0, s: 0, q: 0.0, at: None });
    let (out, _) = dry.run_to(2.5);
    assert!(out[(1.0 * 24_000.0) as usize..].iter().all(|v| v.abs() < 1e-7), "no send, no tail");
}

#[test]
fn muting_fades_the_track_out_and_solo_logic_is_the_uis_audible_flag() {
    let mut r = Rig::new();
    r.send(Cmd::Track(0, TrackRt::default()));
    r.send(Cmd::Slot(0, 0, Some(audio_clip(4.0, |_| 0.5, true))));
    r.start();
    r.send(Cmd::Launch { t: 0, s: 0, q: 0.0, at: None });
    r.run(20);
    r.send(Cmd::Track(0, TrackRt { audible: false, ..TrackRt::default() }));
    let (out, _) = r.run(40);
    assert!(out[out.len() - 1].abs() < 1e-3, "muted");
    assert!(out[0].abs() > 0.1, "but not with a click: the change is ramped");
}

fn lane(param: AutoParam, pts: &[(f64, f32)], curves: &[Curve]) -> LaneRt {
    LaneRt { param, pts: pts.to_vec().into_boxed_slice(), curves: curves.to_vec().into_boxed_slice() }
}

#[test]
fn a_hold_lane_steps_and_a_smooth_lane_eases_in_the_engine_too() {
    let mut r = Rig::new();
    let mut c = audio_clip(4.0, |_| 1.0, true);
    // Volume: 0 until beat 2, then 1 (a step).
    Arc::get_mut(&mut c).unwrap().auto = vec![lane(AutoParam::Vol, &[(0.0, 0.0), (2.0, 1.0)], &[Curve::Hold, Curve::Linear])].into_boxed_slice();
    r.send(Cmd::Slot(0, 0, Some(c)));
    r.start();
    r.send(Cmd::Launch { t: 0, s: 0, q: 0.0, at: None });
    let (out, _) = r.run_to(4.0);
    assert!(out[(1.9 * 24_000.0) as usize].abs() < 0.02, "held at 0 until the next point");
    assert!(out[(3.0 * 24_000.0) as usize].abs() > 0.5, "and at 1 after it");
}

#[test]
fn dial_lanes_are_published_with_the_clip_that_owns_them_and_stop_when_it_stops() {
    let mut r = Rig::new();
    let mut c = midi_clip(4.0, &[(0.0, 1.0, 60)]);
    let serial = c.serial;
    Arc::get_mut(&mut c).unwrap().auto = vec![lane(AutoParam::Dev, &[(0.0, 0.0), (4.0, 1.0)], &[]), lane(AutoParam::Dev, &[(0.0, 0.5)], &[])].into_boxed_slice();
    r.send(Cmd::Track(0, TrackRt { midi: true, ..TrackRt::default() }));
    r.send(Cmd::Slot(0, 0, Some(c)));
    r.start();
    assert_eq!(r.link.dev_serial[0].load(Ordering::Relaxed), 0, "nothing plays yet");
    r.send(Cmd::Launch { t: 0, s: 0, q: 0.0, at: None });
    r.run_to(2.0);
    assert_eq!(r.link.dev_serial[0].load(Ordering::Relaxed), serial);
    let v = r.link.dev_val[0][0].get();
    assert!((v - 0.5).abs() < 0.08, "halfway through the clip the first dial lane reads about 0.5: {v}");
    assert_eq!(r.link.dev_val[0][1].get(), 0.5, "the second lane is a constant");
    r.send(Cmd::Stop { t: 0, q: 0.0 });
    r.run(3);
    assert_eq!(r.link.dev_serial[0].load(Ordering::Relaxed), 0, "a stopped clip publishes nothing");
}

#[test]
fn a_clip_with_an_instrument_of_its_own_plays_there_and_not_on_the_tracks_instrument() {
    let mut r = Rig::new();
    let track_inst = instrument_for(&r, 0);
    let own = r.bus.declare_instrument("other", "Other").unwrap();
    let mut c = midi_clip(4.0, &[(0.0, 1.0, 60), (2.0, 1.0, 64)]);
    c.route.store(own, Ordering::Relaxed);
    let plain = midi_clip(4.0, &[(0.0, 1.0, 67)]);
    r.send(Cmd::Track(0, TrackRt { midi: true, ..TrackRt::default() }));
    r.send(Cmd::Slot(0, 0, Some(c)));
    r.send(Cmd::Slot(0, 1, Some(plain)));
    r.start();
    r.send(Cmd::Launch { t: 0, s: 0, q: 0.0, at: None });
    let (mut a, mut b) = (NoteView::default(), NoteView::default());
    let (mut own_strikes, mut track_strikes) = (0u32, 0u32);
    let mut last = [[0u8; 128]; 2];
    while r.beat() < 3.0 {
        r.run(1);
        r.bus.inbox(own).unwrap().poll(&mut a);
        r.bus.inbox(track_inst).unwrap().poll(&mut b);
        for k in 0..128 {
            if a.strikes[k] != last[0][k] {
                own_strikes += 1;
                last[0][k] = a.strikes[k];
            }
            if b.strikes[k] != last[1][k] {
                track_strikes += 1;
                last[1][k] = b.strikes[k];
            }
        }
    }
    assert!(own_strikes >= 2 && track_strikes == 0, "the clip's own instrument got {own_strikes}, the track's {track_strikes}");
    // Another clip on the same track without one goes to the track's instrument, and nothing hangs on the first.
    r.send(Cmd::Launch { t: 0, s: 1, q: 0.0, at: None });
    for _ in 0..30 {
        r.run(1);
    }
    r.bus.inbox(own).unwrap().poll(&mut a);
    r.bus.inbox(track_inst).unwrap().poll(&mut b);
    assert!(!a.any(), "no note is left holding on the clip's instrument after the track moved on");
    assert!(b.strikes[67] != 0, "the plain clip plays the track's instrument");
}

#[test]
fn eight_playing_tracks_with_both_returns_stay_far_inside_the_block_budget() {
    let mut r = Rig::new();
    for t in 0..TRACKS {
        r.send(Cmd::Track(t as u8, TrackRt { sa: 0.5, sb: 0.5, midi: false, ..TrackRt::default() }));
        r.send(Cmd::Slot(t as u8, 0, Some(audio_clip(8.0, |p| (p * 440.0).sin() * 0.1, true))));
    }
    r.start();
    for t in 0..TRACKS {
        r.send(Cmd::Launch { t: t as u8, s: 0, q: 0.0, at: None });
    }
    r.run(50);
    let frames = 512;
    let blocks = 2000;
    let t0 = std::time::Instant::now();
    for _ in 0..blocks {
        let snap = r.clock.snap();
        r.eng.block(&snap, SR, frames);
        r.clock.end_block(frames, SR);
    }
    let used = t0.elapsed().as_secs_f64();
    let budget = blocks as f64 * frames as f64 / SR as f64;
    eprintln!("studio engine: 8 audio tracks + reverb + delay used {:.2}% of real time", used / budget * 100.0);
    assert!(used / budget < 0.15, "uses {:.1}% of the callback budget", used / budget * 100.0);
}

#[test]
fn swing_delays_only_the_off_beat_sixteenths_and_straight_stays_straight() {
    for (swing, want) in [(0.0, 4.5), (0.125, 4.625)] {
        let mut r = Rig::new();
        let slot = instrument_for(&r, 0);
        r.send(Cmd::Track(0, TrackRt { midi: true, ..TrackRt::default() }));
        r.send(Cmd::Globals(Globals { swing, ..Globals::default() }));
        // A note on the beat (never moved) and one on the off-beat 16th, half a beat later... at 0.25 and 0.5.
        r.send(Cmd::Slot(0, 0, Some(midi_clip(4.0, &[(0.0, 0.1, 60), (0.5, 0.1, 62), (0.25, 0.1, 64)]))));
        r.start();
        r.run(2);
        r.send(Cmd::Launch { t: 0, s: 0, q: 4.0, at: None });
        let mut view = NoteView::default();
        let mut last = [0u8; 128];
        let mut struck: Vec<(u8, f64)> = Vec::new();
        while r.beat() < 6.0 {
            let b = r.beat();
            r.run(1);
            r.bus.inbox(slot).unwrap().poll(&mut view);
            for k in 0..128 {
                if view.strikes[k] != last[k] {
                    struck.push((k as u8, b));
                    last[k] = view.strikes[k];
                }
            }
        }
        let at = |k: u8| struck.iter().find(|(kk, _)| *kk == k).map(|(_, b)| *b).unwrap();
        assert!((at(60) - 4.0).abs() < 0.03, "the downbeat never moves: {struck:?}");
        assert!((at(62) - 4.5).abs() < 0.03, "an 8th stays put: {struck:?}");
        let late = 4.25 + swing;
        assert!((at(64) - late).abs() < 0.03, "the off-beat 16th lands at {late} (want {want} for the 8th pair): {struck:?}");
    }
}
