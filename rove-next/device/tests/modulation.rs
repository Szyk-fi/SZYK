//! Modulation you can choose and see: modulator outputs, live control values.
use rove_device::{
    catalog,
    worker::{Command, Options, Snapshot, Worker},
    BLOCK,
};
use std::path::PathBuf;

fn worker(name: &str) -> Worker {
    let store: PathBuf =
        std::env::temp_dir().join(format!("rove-mod-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&store);
    let _ = std::fs::remove_dir_all(rove_device::sets::dir(&store));
    Worker::new(&Options {
        store,
        seed_from: Some(catalog::bundled_dir()),
        start_apps: vec![("rove_analog".into(), 1)],
    })
    .expect("worker")
}

fn peak(worker: &mut Worker, blocks: usize) -> f32 {
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let mut peak = 0.0f32;
    for _ in 0..blocks {
        worker.render(&mut l, &mut r);
        for s in l.iter().chain(&r) {
            assert!(s.is_finite());
            peak = peak.max(s.abs());
        }
    }
    peak
}

fn ok(worker: &mut Worker, command: Command) -> Snapshot {
    worker.apply(command);
    let snap = worker.snapshot();
    assert!(snap.error.is_none(), "{:?}", snap.error);
    snap
}

fn add(worker: &mut Worker, id: &str) -> u64 {
    let snap = ok(
        worker,
        Command::Add {
            id: id.into(),
            release: 1,
        },
    );
    snap.modules
        .iter()
        .find(|m| m.selected)
        .expect("selected")
        .id
}

fn id_of(snap: &Snapshot, title: &str) -> u64 {
    snap.modules
        .iter()
        .find(|m| m.title == title)
        .unwrap_or_else(|| panic!("no {title}"))
        .id
}

fn link_quad_slope(w: &mut Worker, output: Option<&str>) -> (u64, u64, String, String) {
    let analog = id_of(&w.snapshot(), "Analog");
    let slope = add(w, "rove_quad_slope");
    let snap = w.snapshot();
    let analog_view = snap
        .modules
        .iter()
        .find(|m| m.id == analog)
        .expect("analog");
    // A control that is also one of the quick controls, so the module shows it.
    let (key, label) = analog_view
        .targets
        .iter()
        .find(|(_, label)| analog_view.macros.iter().any(|m| &m.label == label))
        .cloned()
        .expect("Analog has a quick control a modulator can move");
    ok(
        w,
        Command::Link {
            from: slope,
            to: analog,
            control: Some(key.clone()),
            output: output.map(String::from),
        },
    );
    (slope, analog, key, label)
}

#[test]
fn a_quad_slope_offers_four_outputs_and_the_chosen_one_carries_the_cable() {
    let mut w = worker("outputs");
    let slope = add(&mut w, "rove_quad_slope");
    let snap = w.snapshot();
    let module = snap.modules.iter().find(|m| m.id == slope).expect("slope");
    assert_eq!(module.outputs.len(), 4, "{:?}", module.outputs);
    let third = module.outputs[2].clone();
    ok(&mut w, Command::Remove(slope));

    let (slope, analog, _, _) = link_quad_slope(&mut w, Some(&third));
    let snap = w.snapshot();
    let cable = snap.cables.iter().find(|c| c.kind == "mod").expect("cable");
    assert_eq!((cable.from, cable.to), (slope, analog));
    assert_eq!(cable.output, third);

    w.apply(Command::Link {
        from: slope,
        to: analog,
        control: Some("not_a_control".into()),
        output: Some("no_such_output".into()),
    });
    assert!(w.snapshot().error.is_some(), "an unknown output is refused");
}

#[test]
fn a_modulated_control_shows_where_the_modulation_moves_it() {
    let mut w = worker("live");
    let (_, analog, _, label) = link_quad_slope(&mut w, None);
    let live = |w: &mut Worker| {
        w.snapshot()
            .modules
            .iter()
            .find(|m| m.id == analog)
            .and_then(|m| m.macros.iter().find(|c| c.label == label).cloned())
            .expect("quick control")
            .live
    };
    let mut seen = Vec::new();
    for _ in 0..60 {
        peak(&mut w, 20);
        let value = live(&mut w).expect("a modulated control has a live value");
        assert!((0.0..=1.0).contains(&value));
        seen.push(value);
    }
    let (lo, hi) = seen
        .iter()
        .fold((1.0f32, 0.0f32), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    assert!(
        hi - lo > 0.05,
        "the live value moves with the slope: {lo}..{hi}"
    );
    let snap = w.snapshot();
    let others = snap
        .modules
        .iter()
        .find(|m| m.id == analog)
        .expect("analog");
    assert!(
        others
            .macros
            .iter()
            .filter(|c| c.label != label)
            .all(|c| c.live.is_none()),
        "controls nothing modulates have no live value"
    );
}

#[test]
fn port_names_read_as_words() {
    use rove_device::view::port_label;
    assert_eq!(port_label("out3"), "Out 3");
    assert_eq!(port_label("out_1"), "Out 1");
    assert_eq!(port_label("cv"), "Cv");
    assert_eq!(port_label("ramp"), "Ramp");
}

#[test]
fn a_saved_set_keeps_which_modulator_output_a_cable_uses() {
    let mut w = worker("saved");
    let slope = add(&mut w, "rove_quad_slope");
    let fourth = w
        .snapshot()
        .modules
        .iter()
        .find(|m| m.id == slope)
        .map(|m| m.outputs[3].clone())
        .expect("slope");
    ok(&mut w, Command::Remove(slope));
    link_quad_slope(&mut w, Some(&fourth));
    ok(&mut w, Command::SaveSet("outputs".into()));
    let snap = ok(&mut w, Command::LoadSet("outputs".into()));
    let cable = snap.cables.iter().find(|c| c.kind == "mod").expect("cable");
    assert_eq!(cable.output, fourth);
}

#[test]
fn a_modulator_shows_the_shape_of_each_output() {
    let mut w = worker("scope");
    let slope = add(&mut w, "rove_quad_slope");
    peak(&mut w, 8 * rove_device::scope::POINTS + 8);
    let snap = w.snapshot();
    let m = snap.modules.iter().find(|m| m.id == slope).expect("slope");
    assert_eq!(m.scopes.len(), m.outputs.len());
    for trace in &m.scopes {
        assert_eq!(trace.len(), rove_device::scope::POINTS, "a full window");
        let lo = trace.iter().copied().fold(1.0f32, f32::min);
        let hi = trace.iter().copied().fold(-1.0f32, f32::max);
        assert!(hi - lo > 0.2, "the trace shows movement: {lo}..{hi}");
    }
    let analog = id_of(&snap, "Analog");
    let a = snap
        .modules
        .iter()
        .find(|m| m.id == analog)
        .expect("analog");
    assert!(a.scopes.is_empty(), "a sound has no modulator scope");
}
