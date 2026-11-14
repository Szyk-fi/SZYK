use super::*;
use crate::audio_bus::AudioBus;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;

fn app() -> CairnApp {
    crate::test_rng::isolate();
    let mb = Arc::new(ModBus::new());
    let mut a = CairnApp::new(Clock::shared(), Arc::clone(&mb), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
    a.dir = std::env::temp_dir().join(format!("cairn-test-{:?}", std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&a.dir);
    a
}

#[test]
fn fresh_project_makes_sound_in_one_tap() {
    let a = app();
    let wav = engine::render_offline(&a.sh, a.p.bpm, 32, 0.5, 48_000.0);
    let peak = wav.iter().fold(0.0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()));
    assert!(peak > 0.05, "fresh project silent: {peak}");
}

#[test]
fn quantise_snaps_to_sixteenth() {
    assert_eq!(CairnApp::quantise(1.0), 4);
    assert_eq!(CairnApp::quantise(1.11), 4);
    assert_eq!(CairnApp::quantise(1.2), 5);
    assert_eq!(CairnApp::quantise(-3.0), 0);
}

#[test]
fn undo_redo_roundtrip() {
    let mut a = app();
    let before = a.p.clone();
    a.new_idea();
    assert_ne!(serde_json::to_string(&a.p).unwrap(), serde_json::to_string(&before).unwrap());
    assert!(a.undo());
    assert_eq!(serde_json::to_string(&a.p).unwrap(), serde_json::to_string(&before).unwrap());
    assert!(a.redo());
    assert!(!a.redo());
}

#[test]
fn record_overdubs_without_erasing() {
    let mut a = app();
    a.select_track(4);
    a.edit(|p| *p.clip_mut(0, 4) = Clip::default());
    a.record_at(4, 2, 0, 5);
    a.record_at(4, 4, 0, 5);
    let c = a.p.clip(0, 4).cells[5];
    assert!(c.has_degree(2) && c.has_degree(4));
}

#[test]
fn save_load_per_copy() {
    let mut a = app();
    a.p.name = "Mine".into();
    a.slot = 2;
    a.save_slot();
    a.p.name = "Other".into();
    a.load_slot();
    assert_eq!(a.p.name, "Mine");
}

#[test]
fn export_is_valid() {
    let a = app();
    let dir = std::env::temp_dir().join(format!("cairn-exp-{:?}", std::thread::current().id()));
    let x = files::export_wav(&a.p, &dir).expect("export");
    assert!(x.seconds > 2.0);
    assert!(x.peak > 0.05 && x.peak <= 1.0, "peak {}", x.peak);
    assert!(x.path.exists());
}

#[test]
fn build_song_then_arrangement_roundtrip() {
    let mut a = app();
    a.press(Id::Build);
    assert!(a.p.song_mode && a.p.blocks.len() >= 5);
    let s = serde_json::to_string(&a.p).unwrap();
    let q: Project = serde_json::from_str(&s).unwrap();
    assert_eq!(serde_json::to_string(&q).unwrap(), s);
}

#[test]
fn every_view_walks_without_panic() {
    let mut a = app();
    for v in VIEWS {
        a.set_view(v);
        a.extra();
        let ws: Vec<Wid> = a.widgets.clone();
        for w in ws {
            a.pointer(w.r.0 + w.r.2 / 2.0, w.r.1 + w.r.3 / 2.0);
            a.pointer(-1.0, -1.0);
            a.extra();
        }
        a.set_view(v);
    }
}

#[test]
fn stopped_engine_is_silent() {
    let a = app();
    let mut e = Engine::new(48_000.0);
    let snap = Snap { beat: 0.0, bpm: 120.0, running: false, epoch: 0 };
    let (mut l, mut r) = ([0.0f32; 256], [0.0f32; 256]);
    let mut peak = 0.0f32;
    for _ in 0..200 {
        e.render(&a.sh, &snap, 48_000.0, &mut l, &mut r);
        peak = l.iter().chain(r.iter()).fold(peak, |m, x| m.max(x.abs()));
    }
    assert!(peak < 0.001, "stopped engine makes sound: {peak}");
}

fn tap(a: &mut CairnApp, id: Id) {
    a.extra();
    let w = a.widgets.iter().find(|w| w.id == id).unwrap_or_else(|| panic!("no widget {id:?}")).r;
    let (x, y) = (w.0 + w.2 / 2.0, w.1 + w.3 / 2.0);
    a.pointer(x, y);
    a.pointer(-1.0, -1.0);
}

#[test]
fn touch_paint_drag_then_undo_then_redo() {
    let mut a = app();
    tap(&mut a, Id::Track(0));
    tap(&mut a, Id::Track(0)); // second tap mutes: still undoable
    a.extra();
    let find = |a: &CairnApp, id: Id| a.widgets.iter().find(|w| w.id == id).unwrap().r;
    let r = find(&a, Id::Cell(2, 8));
    a.pointer(r.0 + 5.0, r.1 + 5.0);
    for c in 9..=12u8 {
        let r = find(&a, Id::Cell(2, c));
        a.pointer(r.0 + 5.0, r.1 + 5.0);
    }
    a.pointer(-1.0, -1.0);
    let n = a.undo.len();
    tap(&mut a, Id::Undo);
    assert_eq!(a.undo.len(), n - 1, "UNDO took one step back");
    a.extra();
    assert!(a.widgets.iter().any(|w| w.id == Id::Redo), "REDO is a button after an undo");
    tap(&mut a, Id::Redo);
    assert_eq!(a.undo.len(), n);
}
