//! The ACID LAB factory bank (`assets/presets/acidlab.json`, written by `tools/gen_acidlab.py`) through the shared
//! acceptance harness: every session is played through the real audio processor from the top, held for eight seconds,
//! stopped, and its tail measured. Also the offline render helper `render_preset`.
//! `ACID_DUMP=file cargo test --release acidlab::preset_tests` writes the measurements.
use super::presets::*;
use super::tests::{rig, Rig, FR, SR};
use super::*;
use crate::app::PresetSource;
use crate::presets::features::{self, Limits, Sample};

const HELD: f32 = 8.0;
const TAIL: f32 = 5.0;

/// Renders factory preset `idx` offline: interleaved stereo, `seconds` long, started from the top of the session
/// (the song at its start section in song mode). Nothing is stopped at the end.
pub(super) fn render_preset(idx: usize, seconds: f32) -> Vec<f32> {
    let mut r = rig();
    assert!(r.a.pre.load(idx), "preset {idx} loads");
    r.start();
    r.secs(seconds).audio
}

fn play(idx: usize) -> (Vec<f32>, usize) {
    let mut r: Rig = rig();
    assert!(r.a.pre.load(idx));
    r.start();
    let mono = |audio: Vec<f32>| -> Vec<f32> { audio.chunks(2).map(|f| (f[0] + f[1]) * 0.5).collect() };
    let mut out = mono(r.secs(HELD).audio);
    let held = out.len();
    r.a.sh.clock.stop();
    r.a.sh.clock.end_block(0, SR);
    out.extend(mono(r.secs(TAIL).audio));
    (out, held)
}

/// Every knob, the tempo and a few numbers describing the patterns, so two sessions that only differ in their notes
/// are not mistaken for twins.
fn params_of(it: &Item) -> Vec<(String, f32)> {
    let mut v: Vec<(String, f32)> = defs().iter().map(|d| (d.label.clone(), d.def)).collect();
    for (i, n) in &it.values {
        v[*i].1 = *n;
    }
    v.push(("Tempo".into(), (it.tempo - 40.0) / 260.0));
    let (p, s) = (PatStore::new(), SongStore::new());
    parse_into(&it.text, &p, &s).unwrap();
    for part in 0..2 {
        let pat = it.cur[part];
        let n = p.len(part, pat);
        let notes: Vec<_> = (0..n).map(|i| p.bass(part, pat, i)).filter(|s| s.kind == Kind::Note).collect();
        v.push((format!("density {part}"), notes.len() as f32 / n as f32));
        v.push((format!("accents {part}"), notes.iter().filter(|s| s.accent).count() as f32 / n as f32 * 2.0));
        v.push((format!("slides {part}"), notes.iter().filter(|s| s.slide).count() as f32 / n as f32 * 2.0));
        v.push((format!("pitch {part}"), notes.iter().map(|s| s.note as f32).sum::<f32>() / notes.len().max(1) as f32 / 84.0));
        v.push((format!("length {part}"), n as f32 / 32.0));
    }
    let n = p.len(2, it.cur[2]);
    for voice in [0usize, 1, 3, 4, 5] {
        let hits = (0..n).filter(|i| p.hit(it.cur[2], *i, voice).on).count();
        v.push((format!("drum {voice}"), hits as f32 / n as f32));
    }
    v
}

fn rule(cat: &str, f: &features::Features, _tail: &features::Features) -> Option<String> {
    if f.onsets < 1.0 {
        return Some(format!("a groovebox pattern has onsets ({:.1}/s)", f.onsets));
    }
    if f.activity < 0.5 {
        return Some(format!("silent for much of the held part (activity {:.2})", f.activity));
    }
    match cat {
        "Minimal" if f.onsets > 40.0 => Some(format!("minimal is not busy ({:.0} onsets/s)", f.onsets)),
        _ => None,
    }
}

#[test]
fn every_acid_lab_preset_sounds_stays_in_the_level_band_releases_and_differs() {
    let items = factory_items();
    let (mut samples, mut params) = (Vec::new(), Vec::new());
    let mut dump = String::new();
    for (i, it) in items.iter().enumerate() {
        let (mono, held) = play(i);
        let f = features::analyse(&mono[..held], SR);
        dump += &format!("{:24} {:12} bpm {:3.0} peak {:.3} rms {:.3} cen {:6.0} att {:5.0} dec {:5.0} ons {:4.1} act {:.2} low {:.2}\n", it.entry.name, it.entry.category, it.tempo, f.peak, f.rms, f.centroid, f.attack_ms, f.decay_ms, f.onsets, f.activity, f.low_ratio);
        samples.push(Sample { name: it.entry.name.clone(), category: it.entry.category.clone(), mono, held });
        params.push(params_of(it));
    }
    if let Ok(p) = std::env::var("ACID_DUMP") {
        std::fs::write(p, &dump).unwrap();
    }
    let lim = Limits { peak_lo: 0.25, peak_hi: 0.9, release_ratio: 0.12, min_param: 0.02, min_audio: 0.03 };
    let v = features::violations(&samples, &params, SR, &lim, &rule);
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}

#[test]
fn the_bank_is_big_every_label_is_real_and_every_session_loads_exactly() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/presets/acidlab.json")).unwrap();
    let raw: serde_json::Value = serde_json::from_str(&text).unwrap();
    let n_raw = raw["presets"].as_array().unwrap().len();
    let items = factory_items();
    assert_eq!(items.len(), n_raw, "an entry with an unknown control name is dropped by the loader");
    assert!(items.len() >= 100, "{} presets", items.len());
    let cats = bank_categories();
    assert!(cats.len() >= 9 && cats.len() <= 14, "{} categories", cats.len());
    let mut names = std::collections::BTreeSet::new();
    for c in &cats {
        assert!(items.iter().filter(|i| &i.entry.category == c).count() >= 5, "category {c} is thin");
    }
    for it in &items {
        assert!(names.insert(it.entry.name.clone()), "duplicate name {}", it.entry.name);
        assert!(cats.contains(&it.entry.category), "{}: category {}", it.entry.name, it.entry.category);
        assert!(it.entry.purpose.ends_with('.') && it.entry.purpose.chars().count() >= 24, "{}: purpose", it.entry.name);
        assert!((40.0..=300.0).contains(&it.tempo), "{}: tempo", it.entry.name);
        let (p, s) = (PatStore::new(), SongStore::new());
        parse_into(&it.text, &p, &s).unwrap_or_else(|e| panic!("{}: {e}", it.entry.name));
        assert!(s.len() >= 3, "{}: a song", it.entry.name);
        // text -> stores -> text is the identity (the bank is canonical)
        let again = to_text(&p, &s);
        let (p2, s2) = (PatStore::new(), SongStore::new());
        parse_into(&again, &p2, &s2).unwrap();
        assert_eq!(to_text(&p2, &s2), again, "{}", it.entry.name);
        for (i, n) in &it.values {
            assert!(n.is_finite() && (0.0..=1.0).contains(n), "{}: {} = {n}", it.entry.name, defs()[*i].label);
        }
    }
}

#[test]
fn loading_a_preset_is_exact_complete_and_repeatable() {
    let mut r = rig();
    let n = r.a.pre.factory_len();
    for i in [0, 1, 17, n / 2, n - 1] {
        assert!(r.a.pre.load(i));
        let it = r.a.pre.item(i).unwrap().clone();
        assert_eq!(r.a.sh.tempo(), it.tempo.clamp(40.0, 300.0));
        assert_eq!(r.a.sh.is_song(), it.song_mode);
        assert_eq!(to_text(&r.a.sh.pats, &r.a.sh.song), {
            let (p, s) = (PatStore::new(), SongStore::new());
            parse_into(&it.text, &p, &s).unwrap();
            to_text(&p, &s)
        });
        assert_eq!(r.a.pre.current(), Some(i), "the loaded preset is recognised as current");
    }
    // defaults first: a preset never inherits the last one's knobs
    assert!(r.a.pre.load(0));
    let a = (0..N_PARAMS).map(|i| r.a.sh.n(i)).collect::<Vec<_>>();
    r.a.sh.set(F_DLY_FB, 0.9);
    r.a.sh.set(voice_p(5, V_DECAY), 0.9);
    assert!(r.a.pre.load(0));
    assert_eq!((0..N_PARAMS).map(|i| r.a.sh.n(i)).collect::<Vec<_>>(), a);
    assert!(!r.a.pre.load(9999));
}

#[test]
fn song_presets_start_at_their_start_section_and_pattern_presets_play_their_loop() {
    let items = factory_items();
    let some_song = items.iter().position(|i| i.song_mode).expect("song presets exist");
    let some_loop = items.iter().position(|i| !i.song_mode).expect("pattern presets exist");
    let mut r = rig();
    r.a.pre.load(some_song);
    r.start();
    r.secs(0.2);
    assert_eq!(r.a.sh.sec.load(Relaxed) as usize, items[some_song].start);
    let mut q = rig();
    q.a.pre.load(some_loop);
    q.start();
    q.secs(0.2);
    assert_eq!(q.a.sh.sec.load(Relaxed), NONE);
}

#[test]
fn the_offline_render_helper_is_deterministic() {
    let a = render_preset(3, 1.0);
    let b = render_preset(3, 1.0);
    assert_eq!(a.len(), (1.0 * SR / FR as f32).ceil() as usize * FR * 2);
    assert!(a == b, "the same preset renders the same samples twice");
    assert!(a.iter().all(|x| x.is_finite()));
}

#[test]
fn user_presets_save_reload_and_survive_a_damaged_file() {
    let dir = std::env::temp_dir().join(format!("acidlab-user-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let modbus = Arc::new(ModBus::new());
    let clock = Arc::new(Clock::new());
    let mut a = AcidLabApp::with_dir(Arc::clone(&modbus), None, Arc::clone(&clock), dir.clone());
    a.sh.pats.randomise_bass(0, 0, 99, 38);
    a.sh.set(bass_p(0, B_CUT), 0.123);
    let before = a.pre.entries().len();
    let idx = a.pre.save_user("My Jam", "").unwrap();
    assert_eq!(a.pre.entries().len(), before + 1);
    assert!(a.pre.save_user("   ", "").is_err(), "a name is required");
    let text = to_text(&a.sh.pats, &a.sh.song);
    let b = AcidLabApp::with_dir(Arc::new(ModBus::new()), None, Arc::new(Clock::new()), dir.clone());
    let mut b = b;
    assert_eq!(b.pre.entries().len(), before + 1, "reloaded from disk");
    assert!(b.pre.load(idx));
    assert_eq!(to_text(&b.sh.pats, &b.sh.song), text);
    assert!((b.sh.n(bass_p(0, B_CUT)) - 0.123).abs() < 1e-4);
    std::fs::write(dir.join("presets_user.json"), "{{ not json").unwrap();
    let c = AcidLabApp::with_dir(Arc::new(ModBus::new()), None, Arc::new(Clock::new()), dir.clone());
    assert_eq!(c.pre.entries().len(), before, "a damaged user file is ignored");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn randomize_and_mutate_make_playable_different_sessions() {
    let mut r = rig();
    r.a.pre.randomize(1);
    let t1 = to_text(&r.a.sh.pats, &r.a.sh.song);
    r.a.pre.randomize(2);
    let t2 = to_text(&r.a.sh.pats, &r.a.sh.song);
    assert_ne!(t1, t2);
    let before = (0..N_PARAMS).map(|i| r.a.sh.n(i)).collect::<Vec<_>>();
    r.a.pre.mutate(5);
    assert_ne!(to_text(&r.a.sh.pats, &r.a.sh.song), t2);
    assert_ne!((0..N_PARAMS).map(|i| r.a.sh.n(i)).collect::<Vec<_>>(), before);
    r.start();
    let a = r.secs(3.0).audio;
    assert!(a.iter().all(|x| x.is_finite()) && a.iter().fold(0.0f32, |m, x| m.max(x.abs())) > 0.1);
    r.a.pre.init();
    assert_eq!(r.a.sh.tempo(), 120.0);
}
