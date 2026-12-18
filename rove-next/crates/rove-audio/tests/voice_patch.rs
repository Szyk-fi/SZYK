//! A voice patch built from shared blocks must render exactly what the
//! compiled engine using the same blocks renders.
use rove_audio::{
    plaits_va::{Instrument, Model},
    voice_patch::{Error, Spec, VoicePatch},
};
use rove_sdk::{midi::NoteEvent, AudioConfig, Processor};

const ANALOG: &str = include_str!("../../../patches/rove_analog.patch");
const CONFIG: AudioConfig = AudioConfig {
    sample_rate: 48_000,
    max_frames: 128,
};

fn on(key: u8, velocity: u8) -> NoteEvent {
    NoteEvent::On {
        channel: 0,
        key,
        velocity,
    }
}

fn off(key: u8) -> NoteEvent {
    NoteEvent::Off { channel: 0, key }
}

fn render(p: &mut dyn Processor, blocks: usize) -> Vec<f32> {
    let mut out = Vec::new();
    for _ in 0..blocks {
        let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
        p.process(&mut l, &mut r);
        out.extend(l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]));
    }
    out
}

#[test]
fn the_rove_analog_patch_renders_the_same_samples_as_the_compiled_engine() {
    let mut compiled = Instrument::with_model(Model::Analog);
    let mut patch = VoicePatch::new(Spec::decode(ANALOG).expect("patch"));
    let defaults = [0.6, 0.5, 0.4, 0.5];
    for (id, value) in defaults.iter().enumerate() {
        assert!(compiled.set_parameter(id as u32, *value));
        assert!(patch.set_parameter(id as u32, *value));
    }
    compiled.prepare(CONFIG).expect("prepare");
    patch.prepare(CONFIG).expect("prepare");

    // A chord, a retrigger, more notes than voices, a control move,
    // modulation and releases.
    type Step = fn(&mut dyn Processor);
    let script: [(usize, Step); 9] = [
        (4, |p| assert!(p.note(on(48, 100)))),
        (6, |p| {
            p.note(on(55, 80));
            p.note(on(60, 127));
        }),
        (5, |p| assert!(p.set_parameter(2, 0.9))),
        (3, |p| assert!(p.note(on(48, 60)))),
        (4, |p| {
            p.note(on(64, 90));
            p.note(on(67, 90));
        }),
        (6, |p| assert!(p.set_modulation(1, -0.3))),
        (8, |p| {
            p.note(off(48));
            p.note(off(55));
        }),
        (
            5,
            |p| assert!(p.note(NoteEvent::AllNotesOff { channel: 0 })),
        ),
        (200, |_| {}),
    ];
    let mut a = Vec::new();
    let mut b = Vec::new();
    for (blocks, step) in script {
        step(&mut compiled);
        step(&mut patch);
        a.extend(render(&mut compiled, blocks));
        b.extend(render(&mut patch, blocks));
    }
    assert!(a.iter().any(|s| s.abs() > 0.01), "the script makes sound");
    let first = a
        .iter()
        .zip(&b)
        .position(|(x, y)| x.to_bits() != y.to_bits());
    assert_eq!(first, None, "first differing sample");
    assert_eq!(patch.active_voices(), 0, "every voice ended");
    assert_eq!(compiled.active_voices(), 0);
}

#[test]
fn patches_with_mistakes_are_refused_before_they_reach_audio() {
    let bad = |edit: &dyn Fn(&str) -> String| Spec::decode(&edit(ANALOG));
    assert_eq!(
        bad(&|t| t.replace("plaits.va", "plaits.vb")),
        Err(Error::UnknownKind(9))
    );
    assert!(matches!(
        bad(&|t| t.replace("wire 0.25 share.b", "wire left.out share.b")),
        Err(Error::Cycle)
    ));
    assert!(matches!(
        bad(&|t| t.replace("end env", "end amp")),
        Err(Error::MissingEnd)
    ));
    assert!(matches!(
        bad(&|t| t.replace("osc.timbre", "osc.colour")),
        Err(Error::UnknownPort(_))
    ));
    assert!(matches!(
        bad(&|t| t.replace("sustain=0.8", "sustain=2")),
        Err(Error::UnknownSetting(_))
    ));
    assert!(matches!(
        bad(&|t| t.replace("voices 4", "voices 64")),
        Err(Error::Format(_))
    ));
}

#[test]
fn notes_and_rendering_do_not_allocate() {
    let mut patch = VoicePatch::new(Spec::decode(ANALOG).expect("patch"));
    patch.prepare(CONFIG).expect("prepare");
    let (mut l, mut r) = ([0.0f32; 128], [0.0f32; 128]);
    let measured = allocation_counter::measure(|| {
        for key in 40..50 {
            patch.note(on(key, 100));
            patch.process(&mut l, &mut r);
            patch.note(off(key));
        }
        patch.set_parameter(1, 0.2);
        patch.process(&mut l, &mut r);
    });
    assert_eq!(measured.count_total, 0);
}
