use rove_audio::afterimage::{self, BOUNDS};
use rove_runtime::{afterimage_midi, author, builtins, cartridge::Cartridge, resources};
use rove_sdk::TARGET;

#[test]
fn effect_registration_package_roundtrip_and_memory_contract() {
    let registry = builtins::registry().expect("registry");
    let source = include_str!("../../../cartridges/rove_afterimage-1.roveapp");
    let package = Cartridge::decode(&registry, source).expect("package");
    let canonical = package.encode();
    assert_eq!(
        Cartridge::decode(&registry, &canonical)
            .expect("roundtrip")
            .encode(),
        canonical
    );
    let caps = resources::capabilities(&package).expect("capability");
    assert!(caps.audio_input && caps.audio_output);
    assert!(!caps.note_input && !caps.interpreted);
    assert_eq!(caps.controls, BOUNDS.len());
    let state = package.launch();
    assert_eq!(
        resources::native_buffer_bytes(&state),
        afterimage::buffer_bytes(TARGET.sample_rate)
    );
    assert!(resources::native_buffer_bytes(&state) > 69_000_000);
    let report = author::test(&registry, &package).expect("audition");
    assert_eq!(report.frames, 96_000);
}

#[test]
fn full_manual_controller_table_is_mapped() {
    use afterimage_midi::{cc, program, Message};
    for number in (5..=31).chain([34, 35, 45, 46, 47, 48, 93, 102]) {
        assert!(cc(number, 0).is_some(), "CC {number}");
    }
    assert_eq!(
        cc(102, 127),
        Some(Message::Parameter {
            id: afterimage::BYPASS as u32,
            value: 0.0
        })
    );
    assert_eq!(
        cc(18, 5),
        Some(Message::Parameter {
            id: afterimage::STEPPED_SPEED as u32,
            value: 4.0
        })
    );
    for number in 1..=44 {
        assert!(matches!(program(number), Some(Message::Scene { .. })));
    }
    for number in 45..=60 {
        assert_eq!(program(number), Some(Message::UserSlot(number - 45)));
    }
    assert_eq!(program(0), None);
    assert_eq!(program(61), None);
    assert_eq!(cc(0, 0), None);
}

#[test]
fn live_actions_and_persisted_stereo_phrase_survive_scene_changes() {
    use rove_runtime::{afterimage_bank::Bank, app_host::Host, cartridge_store::Store};
    use rove_sdk::PhraseState;
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/rove_afterimage-1.roveapp"),
    )
    .expect("package");
    let root = std::env::temp_dir().join(format!("rove-afterimage-bank-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let store = Store::open(&root.join("cartridges")).expect("store");
    let bank = Bank::open(&root.join("user")).expect("bank");
    store.install(&registry, &package).expect("install");
    let mut host = Host::new().expect("host");
    let id = host
        .launch(&registry, &store, "rove_afterimage", 1)
        .expect("launch");
    host.action(&registry, id, "loop_1").expect("record");
    let (mut l, mut r) = ([0.0; TARGET.max_frames], [0.0; TARGET.max_frames]);
    host.render(&mut l, &mut r).expect("render");
    host.action(&registry, id, "scene_4").expect("scene");
    host.render(&mut l, &mut r).expect("render");
    host.action(&registry, id, "loop_2").expect("play");
    assert_eq!(
        host.afterimage_status(id),
        Some((PhraseState::Playing, TARGET.max_frames * 2))
    );
    let mut saved = host.afterimage_capture(id).expect("capture");
    saved.audio.frames[0] = [0.25, -0.5];
    bank.save(15, &saved).expect("save");
    assert!(bank.save(16, &saved).is_err());
    assert!(bank.load(0).expect("empty").is_none());
    host.action(&registry, id, "loop_6").expect("erase");
    host.afterimage_scene(id, 1, 2).expect("change");
    let persisted = Bank::open(&root.join("user"))
        .expect("reopen")
        .load(15)
        .expect("read")
        .expect("preset");
    assert_eq!(saved, persisted);
    host.afterimage_recall(&registry, id, &persisted)
        .expect("recall");
    assert_eq!(host.state(id).expect("state").get("scene"), Some(3.0));
    assert_eq!(
        host.afterimage_status(id),
        Some((PhraseState::Stopped, TARGET.max_frames * 2))
    );
    assert_eq!(
        host.afterimage_capture(id).expect("capture").audio,
        saved.audio
    );
    host.action(&registry, id, "loop_1").expect("record");
    host.render(&mut l, &mut r).expect("render");
    host.action(&registry, id, "loop_1").expect("retrigger");
    assert_eq!(
        host.afterimage_status(id),
        Some((PhraseState::Recording, 0))
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn timestamped_clock_tap_and_expression() {
    use afterimage_midi::{expression, Message, Tempo};
    let mut tempo = Tempo::default();
    assert_eq!(tempo.tap(100), None);
    assert_eq!(tempo.tap(500_100), Some(120.0));
    assert_eq!(tempo.pulse(0), None);
    for tick in 1..24 {
        assert_eq!(tempo.pulse(500_000 * tick / 24), None);
    }
    assert_eq!(tempo.pulse(500_000), Some(120.0));
    tempo.reset_clock();
    assert_eq!(tempo.pulse(1_000_000), None);
    assert_eq!(
        expression(3, 127),
        Some(Message::Parameter {
            id: afterimage::MIX as u32,
            value: 1.0,
        })
    );
    assert_eq!(expression(7, 127), None);
}

#[test]
fn shared_performance_controls_route_audio_and_recall_user_banks() {
    use rove_runtime::{
        afterimage_control::{AfterimageCommand, Session},
        app_host::Host,
        cartridge_store::Store,
    };
    use rove_sdk::{midi::NoteEvent, PhraseState};
    let registry = builtins::registry().expect("registry");
    let root = std::env::temp_dir().join(format!("rove-afterimage-control-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let store = Store::open(&root.join("cartridges")).expect("store");
    for source in [
        include_str!("../../../cartridges/rove_afterimage-1.roveapp"),
        include_str!("../../../cartridges/rove_analog-1.roveapp"),
    ] {
        store
            .install(
                &registry,
                &Cartridge::decode(&registry, source).expect("package"),
            )
            .expect("install");
    }
    let mut host = Host::new().expect("host");
    let synth = host
        .launch(&registry, &store, "rove_analog", 1)
        .expect("synth");
    let fx = host
        .launch(&registry, &store, "rove_afterimage", 1)
        .expect("effect");
    let mut session = Session::new(&root.join("bank")).expect("session");
    session
        .command(&mut host, &registry, AfterimageCommand::NextInput)
        .expect("send");
    assert_eq!(session.note_target(&host), Some(synth));
    host.note(
        synth,
        NoteEvent::On {
            channel: 0,
            key: 60,
            velocity: 127,
        },
    )
    .expect("note");
    session.cc(&mut host, &registry, (0, 9, 0, 0)).expect("mix");
    session.pad(&mut host, 12, true).expect("record");
    let (mut l, mut r) = ([0.0; TARGET.max_frames], [0.0; TARGET.max_frames]);
    for _ in 0..30 {
        host.render(&mut l, &mut r).expect("render");
    }
    session.pad(&mut host, 6, true).expect("scene");
    session.pad(&mut host, 13, true).expect("play");
    let saved = host.afterimage_capture(fx).expect("completed");
    assert!(saved.audio.frames.iter().flatten().any(|v| v.abs() > 0.001));
    session
        .command(&mut host, &registry, AfterimageCommand::Select(15))
        .expect("select");
    session
        .command(&mut host, &registry, AfterimageCommand::Save)
        .expect("save");
    session
        .cc(&mut host, &registry, (0, 34, 127, 0))
        .expect("erase");
    assert_eq!(host.afterimage_status(fx), Some((PhraseState::Empty, 0)));
    session
        .program(&mut host, &registry, 0, 59)
        .expect("recall");
    assert_eq!(
        host.afterimage_capture(fx).expect("recalled").audio,
        saved.audio
    );
    session
        .command(&mut host, &registry, AfterimageCommand::Channel(2))
        .expect("channel");
    session
        .cc(&mut host, &registry, (0, 9, 127, 0))
        .expect("ignore");
    assert_eq!(host.state(fx).expect("state").get("mix"), Some(0.0));
    session
        .cc(&mut host, &registry, (2, 9, 127, 0))
        .expect("apply");
    assert_eq!(host.state(fx).expect("state").get("mix"), Some(1.0));
    session
        .command(&mut host, &registry, AfterimageCommand::Clock(true))
        .expect("clock");
    for tick in 0..=24 {
        session
            .realtime(&mut host, 0xF8, 400_000 * tick / 24)
            .expect("pulse");
    }
    assert_eq!(host.state(fx).expect("state").get("bpm"), Some(150.0));
    let _ = std::fs::remove_dir_all(root);
}
