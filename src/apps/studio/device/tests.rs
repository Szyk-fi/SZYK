//! The clip's device: choosing it, its dials, and the closed loop that steers an instrument's own dial.
//! The instrument here is a stand-in runtime that does exactly what a real one does with the note bus: it
//! publishes its rows and shapes and applies "step dial i by n clicks" (one click = 0.01 of the range).

use super::super::ctl::tests::Sim;
use super::*;
use crate::app::Setting;
use std::sync::Arc;

struct Fake {
    slot: usize,
    val: f32,
}

impl Fake {
    fn new(sim: &Sim) -> Fake {
        let slot = sim.st.notes.declare_instrument("fake", "Fake").expect("a slot");
        let f = Fake { slot, val: 0.2 };
        f.publish(sim);
        f
    }
    fn publish(&self, sim: &Sim) {
        sim.st.notes.publish_settings(self.slot, vec![Setting { label: "Cutoff".into(), value: format!("{:.0}%", self.val * 100.0) }, Setting { label: "Name".into(), value: "x".into() }]);
        sim.st.notes.publish_setting_shapes(self.slot, vec![RowShape::Slider(self.val), RowShape::Plain]);
    }
    fn serve(&mut self, sim: &Sim) {
        for (i, d) in sim.st.notes.take_setting_edits(self.slot) {
            if i == 0 {
                self.val = (self.val + d as f32 * 0.01).clamp(0.0, 1.0);
            }
        }
        self.publish(sim);
    }
}

fn clip_with_device(sim: &mut Sim) {
    sim.st.p.quant = Quant::None;
    sim.st.new_clip(0, 0);
    sim.st.sel = (0, 0);
    assert!(sim.st.set_clip_device(0, 0, Some("Fake".into())));
}

#[test]
fn a_dial_lane_steers_the_instruments_own_dial_closed_loop() {
    let mut sim = Sim::new();
    let mut f = Fake::new(&sim);
    clip_with_device(&mut sim);
    let len = sim.st.p.clip(0, 0).unwrap().len_beats();
    sim.st.edit_clip(0, 0, |c| {
        let l = c.lane_id_mut(&LaneId::device("Cutoff"));
        l.insert(0.0, 0.2, len);
        l.insert(len, 0.9, len);
        true
    });
    assert!(sim.st.lane_targets(0, 0).contains(&LaneId::device("Cutoff")), "the dial is offered as a lane");
    assert!(!sim.st.lane_targets(0, 0).contains(&LaneId::device("Name")), "a text row is not");
    sim.st.launch(0, 0);
    let (mut worst, mut top) = (0.0f32, 0.0f32);
    for _ in 0..4000 {
        sim.run(1);
        f.serve(&sim);
        let b = sim.beat();
        if b > len * 0.95 {
            break;
        }
        if b > 1.0 {
            worst = worst.max((f.val - sim.st.link.dev_val[0][0].get()).abs());
        }
        top = top.max(f.val);
    }
    assert!(top > 0.6, "the dial rose with the lane: {top}");
    assert!(worst < 0.08, "it stays close to where the lane says: {worst}");
    assert!(sim.st.dev.clicks_sent > 5);
    assert!(sim.st.dev.learned_step(f.slot, 0).is_some_and(|s| (s - 0.01).abs() < 0.004), "learned {:?}", sim.st.dev.learned_step(f.slot, 0));
}

#[test]
fn a_dial_moved_by_hand_goes_there_and_is_recorded_into_a_lane_that_survives_save_and_load() {
    let mut sim = Sim::new();
    let mut f = Fake::new(&sim);
    clip_with_device(&mut sim);
    sim.st.launch(0, 0);
    sim.run(4);
    sim.st.auto_id = LaneId::device("Cutoff");
    sim.st.toggle_auto_rec();
    for i in 0..60 {
        assert!(sim.st.set_dial(0, 0, "Cutoff", 0.1 + i as f32 * 0.012));
        sim.run(2);
        f.serve(&sim);
    }
    sim.st.toggle_auto_rec();
    assert!(f.val > 0.6, "the instrument followed the hand: {}", f.val);
    let lane = sim.st.p.clip(0, 0).unwrap().lane_id(&LaneId::device("Cutoff")).cloned().expect("a lane was recorded");
    assert!(lane.points.len() >= 2 && lane.points.len() < 40, "{} points", lane.points.len());
    assert!(lane.points.iter().all(|p| (0.0..=1.0).contains(&p.1)));
    assert!(sim.st.hist.can_undo());
    // Save and load keep the device and the lane.
    let back = Project::from_json(&sim.st.p.to_json()).unwrap();
    let c = back.clip(0, 0).unwrap();
    assert_eq!(c.device.as_deref(), Some("Fake"));
    let l2 = c.lane_id(&LaneId::device("Cutoff")).unwrap();
    assert_eq!(l2.points.len(), lane.points.len());
    assert_eq!(l2.curves.len(), lane.points.len());
}

#[test]
fn choosing_a_clips_device_is_undoable_stepped_and_only_for_note_clips() {
    let mut sim = Sim::new();
    let _f = Fake::new(&sim);
    sim.st.new_clip(0, 0);
    sim.st.sel = (0, 0);
    assert_eq!(sim.st.clip_device_label(0, 0).contains("(track)") || sim.st.clip_device_label(0, 0) == "no instrument", true);
    assert!(sim.st.step_clip_device(0, 0, 1));
    assert_eq!(sim.st.p.clip(0, 0).unwrap().device.as_deref(), Some("Fake"));
    assert_eq!(sim.st.clip_device_label(0, 0), "Fake");
    assert!(sim.st.undo());
    assert_eq!(sim.st.p.clip(0, 0).unwrap().device, None);
    assert!(!sim.st.set_clip_device(0, 5, Some("Fake".into())), "nothing in that slot");
    // A name that is not an instrument is ignored (the clip follows its track).
    assert!(!sim.st.set_clip_device(0, 0, Some("Nope".into())));
    // An audio clip has no instrument.
    let c = Clip::audio("a", AudioClip::from_take(Arc::new(AudioData { samples: vec![0.0; 48_000], rate: 48_000 }), 1, 120.0));
    sim.st.p.put(4, 0, Some(c));
    assert!(!sim.st.set_clip_device(4, 0, Some("Fake".into())));
    assert!(sim.st.dev_rows(4, 0).is_empty());
}

#[test]
fn a_fast_sweep_does_not_lag_far_behind_because_it_does_not_wait_for_every_answer() {
    let mut sim = Sim::new();
    let mut f = Fake::new(&sim);
    clip_with_device(&mut sim);
    let len = sim.st.p.clip(0, 0).unwrap().len_beats();
    sim.st.edit_clip(0, 0, |c| {
        let l = c.lane_id_mut(&LaneId::device("Cutoff"));
        l.insert(0.0, 0.1, len);
        l.insert(1.0, 0.9, len);
        l.insert(2.0, 0.1, len);
        true
    });
    sim.st.launch(0, 0);
    let mut worst = 0.0f32;
    let mut seen = 0;
    for _ in 0..4000 {
        sim.run(1);
        f.serve(&sim);
        let b = sim.beat();
        if b > 3.0 {
            break;
        }
        // Once the click size is known (after the first beat), the dial keeps up with a half-second sweep.
        if b > 1.2 {
            seen += 1;
            worst = worst.max((f.val - sim.st.link.dev_val[0][0].get()).abs());
        }
    }
    assert!(seen > 10);
    assert!(worst < 0.12, "worst lag {worst}");
}
