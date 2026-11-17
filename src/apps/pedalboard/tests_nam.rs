//! The NAM capture pedals: catalogue, bypass on every kind of bad file, no NaN with the factory models, persistence by
//! file name + size + hash, the crossfade swap, the cost limits, the sample-rate bridge, the picker on the face, and
//! the audio thread's allocation count. Nothing here is a stand-in: the factory models are real `.nam` files run through
//! the real inference core.

use super::capture::*;
use super::defs::*;
use super::engine::*;
use super::model::*;
use super::*;
use crate::app::PresetSource;
use serde_json::{json, Value};
use std::f32::consts::TAU;
use std::path::Path;
use std::sync::atomic::AtomicUsize;
use std::time::Duration;

static N: AtomicUsize = AtomicUsize::new(0);
const WAVE: &str = "example_wavenet_standard.nam";
const LSTM: &str = "ref_softclip_lstm16.nam";
const LONG: Duration = Duration::from_secs(30);

fn tmp() -> PathBuf {
    let d = std::env::temp_dir().join(format!("nam-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn factory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("amp").join("models")
}
fn card_with(files: &[&str]) -> PathBuf {
    let d = tmp();
    for f in files {
        std::fs::copy(factory().join(f), d.join(f)).unwrap();
    }
    d
}
fn read_json(file: &str) -> Value {
    serde_json::from_slice(&std::fs::read(factory().join(file)).unwrap()).unwrap()
}
fn write_json(dir: &Path, file: &str, v: &Value) {
    std::fs::write(dir.join(file), serde_json::to_vec(v).unwrap()).unwrap();
}
fn slot_on(dirs: Vec<PathBuf>) -> Arc<NamSlot> {
    let s = Arc::new(NamSlot::new(0, Arc::new(NamLib::with_dirs(dirs)), Arc::new(NamBudget::new())));
    // a test run on a busy machine must not have its capture dropped for being slow (the guard has its own test)
    s.set_guard(false);
    s
}
/// The pair of instances a slot has: built (and attached) before the capture is requested, as `Shared::load` does.
fn pair(slot: &Arc<NamSlot>) -> (NamPedal, NamPedal) {
    let o = slot.begin_owner();
    let (mut l, mut r) = (NamPedal::new(48_000.0), NamPedal::new(48_000.0));
    l.attach_capture(slot.clone(), 0, o);
    r.attach_capture(slot.clone(), 1, o);
    (l, r)
}
fn ctx(sr: f32) -> Ctx {
    Ctx { sr, bpm: 100.0, tapped: false, aux: false, beat: 0.0, n: 32, mode: 1 }
}
/// Real control values: input trim dB, output level dB, MATCH.
fn vals(trim: f32, level: f32, matched: bool) -> [f32; MAXP] {
    let mut v = [0.0; MAXP];
    v[0] = trim;
    v[1] = level;
    v[2] = if matched { 1.0 } else { 0.0 };
    v
}
/// In place, in blocks of 32, with no allocation of its own.
fn process_only(p: &mut NamPedal, buf: &mut [f32], v: &[f32; MAXP], sr: f32) {
    for ch in buf.chunks_mut(32) {
        p.process(ch, v, &ctx(sr));
    }
}
fn run_at(p: &mut NamPedal, x: &[f32], v: &[f32; MAXP], sr: f32) -> Vec<f32> {
    let mut out = x.to_vec();
    process_only(p, &mut out, v, sr);
    out
}
fn run(p: &mut NamPedal, x: &[f32], v: &[f32; MAXP]) -> Vec<f32> {
    run_at(p, x, v, 48_000.0)
}
fn guitar(n: usize, amp: f32) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let t = i as f32 / 48_000.0;
            amp * (0.6 * (TAU * 110.0 * t).sin() + 0.3 * (TAU * 220.0 * t).sin() + 0.1 * (TAU * 330.0 * t).sin()) * (0.55 + 0.45 * (TAU * 2.0 * t).sin())
        })
        .collect()
}
fn sine(n: usize, hz: f32, amp: f32) -> Vec<f32> {
    (0..n).map(|i| amp * (TAU * hz * i as f32 / 48_000.0).sin()).collect()
}
fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}
fn max_step(x: &[f32]) -> f32 {
    x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}
/// Waits for the load, then runs silence until every pedal has taken its voice and the fade-in is over.
fn adopt(slot: &Arc<NamSlot>, ps: &mut [&mut NamPedal]) {
    assert!(slot.wait_idle(LONG), "the loader did not finish");
    let want = slot.taken() + ps.len() as u32;
    for _ in 0..400 {
        for p in ps.iter_mut() {
            run(p, &[0.0; 32], &vals(0.0, 0.0, true));
        }
        if slot.taken() >= want {
            break;
        }
    }
    assert!(slot.taken() >= want, "the pedals never took the capture ({:?})", slot.status());
    for p in ps.iter_mut() {
        run(p, &vec![0.0; 4800], &vals(0.0, 0.0, true));
    }
}
fn lstm_json(hidden: usize, fill: f32, head: f32, rate: Option<u32>, loud: Option<f64>) -> Value {
    let n = 4 * hidden * (1 + hidden) + 4 * hidden + 3 * hidden + 1;
    let mut w = vec![fill; n];
    for v in w[n - hidden - 1..].iter_mut() {
        *v = head;
    }
    w[n - 1] = 0.0;
    let mut j = json!({ "version": "0.5.4", "architecture": "LSTM", "config": { "input_size": 1, "hidden_size": hidden, "num_layers": 1 }, "weights": w });
    if let Some(r) = rate {
        j["sample_rate"] = json!(r);
    }
    if let Some(l) = loud {
        j["metadata"] = json!({ "name": "synthetic", "loudness": l });
    }
    j
}
fn shared() -> Shared {
    Shared::new(std::array::from_fn(|_| Arc::new(crate::util::AtomicF32::new(0.0))))
}

// ------------------------------------------------------------------------------------------------ catalogue

#[test]
fn the_catalogue_has_the_two_capture_pedals_and_nothing_was_lost() {
    let ids: Vec<&str> = all().iter().map(|d| d.id).collect();
    let mut u = ids.clone();
    u.sort();
    u.dedup();
    assert_eq!(u.len(), ids.len(), "pedal ids are unique");
    assert_eq!(all().len(), 123, "121 DSP pedals + 2 capture pedals");
    assert_eq!(all().iter().filter(|d| !is_capture(d)).count(), 121, "no DSP pedal was removed");
    let cap = &all()[by_id("nam_capture").expect("NAM Capture")];
    let amp = &all()[by_id("nam_amp").expect("NAM Amp")];
    assert_eq!((cap.name, cap.cat), ("NAM Capture", Cat::Drive));
    assert_eq!((amp.name, amp.cat), ("NAM Amp", Cat::Amp));
    for d in [cap, amp] {
        assert!(is_capture(d) && !d.blurb.is_empty() && !d.trails && d.aux.is_none());
        assert_eq!(d.ctls.iter().map(|c| c.name).collect::<Vec<_>>(), ["TRIM", "LEVEL", "MATCH"]);
        let real = d.real_all(&d.defaults());
        assert!(real[0].abs() < 1e-4 && real[1].abs() < 1e-4 && real[2] == 1.0, "defaults are unity gain with MATCH on: {:?}", &real[..3]);
        assert!(Ui::defs_in(Cat::ALL.iter().position(|c| *c == d.cat).unwrap()).contains(&by_id(d.id).unwrap()), "{} is in its picker family", d.name);
    }
    assert!(!is_capture(all()[by_id("amber_drive").unwrap()]));
    assert_ne!(cap.look.body, amp.look.body);
    let shared_body = all().iter().filter(|d| d.look.body == cap.look.body || d.look.body == amp.look.body).count();
    assert_eq!(shared_body, 2, "the two bodies are not shared with another pedal");
}

#[test]
fn the_catalogue_dump_in_tools_lists_every_pedal_including_the_captures() {
    let txt = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tools/pedal_catalogue.txt")).expect("tools/pedal_catalogue.txt");
    let heads = txt.lines().filter(|l| !l.starts_with(' ') && l.contains('[')).count();
    assert_eq!(heads, all().len(), "regenerate: CAT_DUMP=tools/pedal_catalogue.txt cargo test --release pedal_catalogue -- --ignored");
    assert!(txt.contains("nam_capture [NAM Capture] (DRIVE)") && txt.contains("nam_amp [NAM Amp] (AMP & CAB)"));
}

// ------------------------------------------------------------------------------------------------ bypass

#[test]
fn with_no_capture_the_pedal_is_a_bit_exact_bypass_whatever_the_knobs_say() {
    let x = guitar(9600, 0.5);
    let mut bare = NamPedal::new(48_000.0);
    assert_eq!(run(&mut bare, &x, &vals(12.0, 18.0, true)), x, "unattached");
    let slot = slot_on(vec![tmp()]);
    let (mut l, _r) = pair(&slot);
    slot.started(true);
    assert_eq!((slot.state(), slot.reason()), (ST_NONE, Reason::NoCapture));
    assert_eq!(run(&mut l, &x, &vals(-12.0, -18.0, false)), x, "attached, nothing chosen");
}

#[test]
fn an_empty_card_says_so_and_the_picker_has_nothing_to_step_to() {
    let slot = slot_on(vec![tmp()]);
    let (mut l, _r) = pair(&slot);
    slot.started(true);
    let st = slot.status();
    assert_eq!(st.text, EMPTY_MSG);
    assert_eq!((st.name.as_str(), st.count, st.index), ("EMPTY", 0, None));
    assert!(slot.step(1).is_none() && slot.step(-1).is_none());
    assert_eq!(slot.state(), ST_NONE);
    let x = guitar(4800, 0.4);
    assert_eq!(run(&mut l, &x, &vals(0.0, 0.0, true)), x);
}

#[test]
fn a_missing_file_is_a_clean_bypass_with_a_reason_and_the_reference_is_kept() {
    let slot = slot_on(vec![tmp()]);
    let (mut l, _r) = pair(&slot);
    let want = CapRef { file: "gone.nam".into(), size: 1234, hash: 0xABCD };
    slot.request(Some(want.clone()));
    assert!(slot.wait_idle(LONG));
    assert_eq!((slot.state(), slot.reason()), (ST_FAULT, Reason::Missing));
    let st = slot.status();
    assert!(st.text.contains("FILE MISSING: gone.nam"), "{}", st.text);
    assert_eq!(slot.wanted(), Some(want), "saving the board again keeps the reference");
    let x = guitar(9600, 0.7);
    let y = run(&mut l, &x, &vals(6.0, 6.0, true));
    assert_eq!(y, x, "unity, untouched");
}

#[test]
fn corrupt_unsupported_and_truncated_files_bypass_and_never_crash() {
    let d = tmp();
    std::fs::write(d.join("garbage.nam"), b"this is not json at all \x00\x01").unwrap();
    std::fs::write(d.join("empty.nam"), b"").unwrap();
    let mut half = std::fs::read(factory().join(LSTM)).unwrap();
    half.truncate(half.len() / 2);
    std::fs::write(d.join("truncated.nam"), half).unwrap();
    let mut short = read_json(WAVE);
    short["weights"].as_array_mut().unwrap().truncate(5000);
    write_json(&d, "short_weights.nam", &short);
    let mut long = read_json(LSTM);
    long["weights"].as_array_mut().unwrap().push(json!(0.5));
    write_json(&d, "extra_weights.nam", &long);
    write_json(&d, "convnet.nam", &json!({ "architecture": "ConvNet", "config": {}, "weights": [0.0] }));
    write_json(&d, "text_weight.nam", &json!({ "architecture": "LSTM", "config": { "input_size": 1, "hidden_size": 2, "num_layers": 1 }, "weights": ["a"] }));
    write_json(&d, "huge_dims.nam", &json!({ "architecture": "LSTM", "config": { "input_size": 1, "hidden_size": 100000, "num_layers": 1 }, "weights": [0.0] }));
    let slot = slot_on(vec![d.clone()]);
    let (mut l, _r) = pair(&slot);
    let x = guitar(4800, 0.6);
    for f in ["garbage.nam", "empty.nam", "truncated.nam", "short_weights.nam", "extra_weights.nam", "convnet.nam", "text_weight.nam", "huge_dims.nam"] {
        slot.request(Some(CapRef::named(f)));
        assert!(slot.wait_idle(LONG), "{f}");
        assert_eq!((slot.state(), slot.reason()), (ST_FAULT, Reason::Unreadable), "{f}: {}", slot.status().text);
        let st = slot.status();
        assert!(st.text.starts_with("BYPASSED - CANNOT LOAD"), "{f}: {}", st.text);
        let y = run(&mut l, &x, &vals(3.0, 3.0, true));
        assert_eq!(y, x, "{f}: passes the input through");
    }
}

#[test]
fn a_model_whose_output_leaves_the_safe_range_is_refused_before_it_is_heard() {
    let d = tmp();
    write_json(&d, "blowup.nam", &lstm_json(8, 0.05, 3.0e38, Some(48000), None));
    let slot = slot_on(vec![d]);
    let (mut l, _r) = pair(&slot);
    slot.request(Some(CapRef::named("blowup.nam")));
    assert!(slot.wait_idle(LONG));
    assert_eq!((slot.state(), slot.reason()), (ST_FAULT, Reason::Numeric), "{}", slot.status().text);
    let x = guitar(4800, 0.9);
    assert_eq!(run(&mut l, &x, &vals(0.0, 0.0, true)), x);
}

// ------------------------------------------------------------------------------------------------ the factory models

#[test]
fn the_factory_models_make_finite_bounded_sound_in_both_instances_and_all_control_corners() {
    let slot = slot_on(vec![factory()]);
    let (mut l, mut r) = pair(&slot);
    for file in [WAVE, LSTM] {
        slot.request(Some(CapRef::named(file)));
        adopt(&slot, &mut [&mut l, &mut r]);
        assert_eq!(slot.state(), ST_READY, "{file}: {}", slot.status().text);
        let mut x = guitar(48_000 * 2, 0.8);
        // a hard hit: full-scale square bursts and a click, past what the board's input stage would allow
        for i in 20_000..22_000 {
            x[i] = if (i / 40) % 2 == 0 { 3.9 } else { -3.9 };
        }
        x[60_000] = 4.0;
        for (trim, level, matched) in [(0.0, 0.0, true), (12.0, 18.0, true), (-12.0, -18.0, false), (12.0, -18.0, false), (-12.0, 18.0, true)] {
            let v = vals(trim, level, matched);
            let (a, b) = (run(&mut l, &x, &v), run(&mut r, &x, &v));
            for (k, y) in [&a, &b].into_iter().enumerate() {
                assert!(y.iter().all(|s| s.is_finite()), "{file} ch{k} {trim}/{level}: NaN or inf");
                let pk = y.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                assert!(pk < 400.0, "{file} ch{k} {trim}/{level}: peak {pk}");
            }
            if trim == 0.0 && level == 0.0 {
                assert!(rms(&a[10_000..40_000]) > 1e-3, "{file}: the capture is audible");
                let diff: Vec<f32> = a.iter().zip(&x).map(|(p, q)| p - q).collect();
                assert!(rms(&diff) > 0.02 * rms(&x), "{file}: the capture changes the sound (diff {} vs {})", rms(&diff), rms(&x));
            }
            assert_eq!(a, b, "{file}: both instances run the same model the same way");
        }
    }
}

#[test]
fn match_uses_the_files_loudness_when_it_has_one_and_is_neutral_when_it_has_none() {
    let d = tmp();
    write_json(&d, "quiet.nam", &lstm_json(16, 0.02, 0.5, Some(48000), Some(-30.0)));
    write_json(&d, "loud.nam", &lstm_json(16, 0.02, 0.5, Some(48000), Some(-6.0)));
    write_json(&d, "unknown.nam", &lstm_json(16, 0.02, 0.5, Some(48000), None));
    let slot = slot_on(vec![d]);
    let (mut l, _r) = pair(&slot);
    let x = sine(24_000, 220.0, 0.3);
    let mut ratio = |file: &str| -> f32 {
        slot.request(Some(CapRef::named(file)));
        adopt(&slot, &mut [&mut l]);
        run(&mut l, &vec![0.0; 9600], &vals(0.0, 0.0, false));
        let off = run(&mut l, &x, &vals(0.0, 0.0, false));
        run(&mut l, &vec![0.0; 9600], &vals(0.0, 0.0, true));
        let on = run(&mut l, &x, &vals(0.0, 0.0, true));
        rms(&on[8000..]) / rms(&off[8000..])
    };
    let (q, lo, un) = (ratio("quiet.nam"), ratio("loud.nam"), ratio("unknown.nam"));
    let want_q = 10f32.powf(12.0 / 20.0);
    let want_l = 10f32.powf(-12.0 / 20.0);
    assert!((q / want_q - 1.0).abs() < 0.08, "a -30 dB capture is raised {q} (want {want_q})");
    assert!((lo / want_l - 1.0).abs() < 0.08, "a -6 dB capture is lowered {lo} (want {want_l})");
    assert!((un - 1.0).abs() < 0.02, "no metadata: unchanged ({un})");
}

#[test]
fn trim_and_level_act_before_and_after_the_capture() {
    let slot = slot_on(vec![factory()]);
    let (mut l, _r) = pair(&slot);
    slot.request(Some(CapRef::named(LSTM)));
    adopt(&slot, &mut [&mut l]);
    let x = sine(24_000, 220.0, 0.1);
    let settle = |p: &mut NamPedal, v: &[f32; MAXP]| run(p, &vec![0.0; 9600], v);
    settle(&mut l, &vals(0.0, 0.0, false));
    let base = run(&mut l, &x, &vals(0.0, 0.0, false));
    settle(&mut l, &vals(0.0, -12.0, false));
    let quieter = run(&mut l, &x, &vals(0.0, -12.0, false));
    let r = rms(&quieter[8000..]) / rms(&base[8000..]);
    assert!((r - 10f32.powf(-12.0 / 20.0)).abs() < 0.01, "LEVEL -12 dB scales the output by {r}");
    settle(&mut l, &vals(12.0, 0.0, false));
    let driven = run(&mut l, &x, &vals(12.0, 0.0, false));
    assert!(rms(&driven[8000..]) > 1.5 * rms(&base[8000..]), "TRIM +12 dB pushes the capture harder");
}

// ------------------------------------------------------------------------------------------------ sample rate

#[test]
fn a_model_trained_at_another_rate_is_bridged_without_nan_and_at_the_same_level() {
    let d = tmp();
    write_json(&d, "m441.nam", &lstm_json(16, 0.03, 0.4, Some(44_100), None));
    let slot = slot_on(vec![d]);
    let tone = |sr: f32, n: usize| -> Vec<f32> { (0..n).map(|i| 0.3 * (TAU * 440.0 * i as f32 / sr).sin()).collect() };
    let mut levels = Vec::new();
    for sr in [44_100.0, 48_000.0, 96_000.0, 32_000.0, 22_050.0] {
        let (mut a, _b) = pair(&slot);
        slot.request(Some(CapRef::named("m441.nam")));
        adopt(&slot, &mut [&mut a]);
        let x = tone(sr, (sr * 0.6) as usize);
        let y = run_at(&mut a, &x, &vals(0.0, 0.0, true), sr);
        assert!(y.iter().all(|v| v.is_finite()), "{sr}: finite");
        let tail = &y[y.len() / 2..];
        levels.push((sr, rms(tail)));
        assert!(rms(tail) > 1e-3, "{sr}: audible");
    }
    let base = levels[0].1;
    for (sr, lv) in &levels {
        assert!((lv / base - 1.0).abs() < 0.2, "{sr}: level {lv} vs {base} at the model's own rate");
    }
}

// ------------------------------------------------------------------------------------------------ the swap

#[test]
fn swapping_captures_crossfades_without_a_click() {
    let slot = slot_on(vec![factory()]);
    let (mut l, _r) = pair(&slot);
    let tone = sine(96_000, 196.0, 0.3);
    let v = vals(0.0, 0.0, true);
    // the steadiest each capture is on this tone
    let steady = |file: &str| -> (Vec<f32>, f32) {
        let s = slot_on(vec![factory()]);
        let (mut p, _q) = pair(&s);
        s.request(Some(CapRef::named(file)));
        adopt(&s, &mut [&mut p]);
        let y = run(&mut p, &tone, &v);
        let step = max_step(&y[24_000..]);
        (y, step)
    };
    let (_ya, sa) = steady(WAVE);
    let (yb, sb) = steady(LSTM);
    let (ya, _) = steady(WAVE);
    let diff = ya[30_000..40_000].iter().zip(&yb[30_000..40_000]).map(|(a, b)| (a - b).abs()).sum::<f32>() / 10_000.0;
    assert!(diff > 0.02, "the two captures sound different ({diff}), so a hard switch would click");
    slot.request(Some(CapRef::named(WAVE)));
    adopt(&slot, &mut [&mut l]);
    let mut rec = run(&mut l, &tone[..24_000], &v);
    // choose the other capture mid-signal; the old one keeps playing until the new one is ready
    slot.request(Some(CapRef::named(LSTM)));
    assert!(slot.wait_idle(LONG));
    rec.extend(run(&mut l, &tone[..48_000], &v));
    assert_eq!(slot.taken(), 2, "each capture was taken once");
    let worst = max_step(&rec[1000..]);
    let allowed = sa.max(sb) * 1.5 + 1e-3;
    assert!(worst <= allowed, "largest sample-to-sample step {worst} during the swap, steady captures reach {sa} / {sb} (allowed {allowed})");
    let end = &rec[rec.len() - 8000..];
    let want = &yb[yb.len() - 8000..];
    assert!((rms(end) / rms(want) - 1.0).abs() < 0.05, "it ends up as the new capture");
}

#[test]
fn clearing_the_capture_fades_to_the_dry_signal_and_hands_the_voice_back_to_the_ui() {
    let slot = slot_on(vec![factory()]);
    let (mut l, mut r) = pair(&slot);
    slot.request(Some(CapRef::named(LSTM)));
    adopt(&slot, &mut [&mut l, &mut r]);
    slot.reap();
    assert_eq!(slot.pending_retired(), 0);
    let x = sine(48_000, 220.0, 0.3);
    let v = vals(0.0, 0.0, true);
    let wet = run(&mut l, &x[..4800], &v);
    assert!(max_step(&wet) < 0.2);
    slot.request(None);
    let faded = run(&mut l, &x, &v);
    assert_eq!(faded[faded.len() - 2000..], x[x.len() - 2000..], "after the fade it is the input, exactly");
    let _ = run(&mut r, &x, &v);
    assert!(max_step(&faded) < 0.2, "no click on the way out ({})", max_step(&faded));
    assert_eq!(slot.pending_retired(), 2, "both instances gave their voice back instead of dropping it");
    slot.reap();
    assert_eq!(slot.pending_retired(), 0);
    assert!(!l.has_capture() && !r.has_capture());
}

// ------------------------------------------------------------------------------------------------ cost

#[test]
fn a_capture_too_heavy_for_the_real_time_budget_is_refused() {
    let d = tmp();
    // 256 hidden units = 263k multiply-adds a sample: more than ten times the budget
    write_json(&d, "heavy.nam", &lstm_json(256, 0.001, 0.01, Some(48_000), None));
    let slot = slot_on(vec![d]);
    let (mut l, _r) = pair(&slot);
    slot.request(Some(CapRef::named("heavy.nam")));
    assert!(slot.wait_idle(Duration::from_secs(60)));
    assert_eq!((slot.state(), slot.reason()), (ST_FAULT, Reason::Heavy), "{}", slot.status().text);
    assert!(slot.status().text.starts_with("BYPASSED - TOO HEAVY"), "{}", slot.status().text);
    let x = guitar(4800, 0.5);
    assert_eq!(run(&mut l, &x, &vals(0.0, 0.0, true)), x);
    assert!(load_of(263_000, 48_000.0) > MAX_LOAD && load_of(13_802, 48_000.0) < MAX_LOAD);
    // a model that passes the cheap weight-count test but not the exact one: 160 hidden, 103k MACs = 4.1x the budget
    let d = tmp();
    write_json(&d, "mid.nam", &lstm_json(160, 0.001, 0.01, Some(48_000), None));
    let slot = slot_on(vec![d]);
    slot.request(Some(CapRef::named("mid.nam")));
    assert!(slot.wait_idle(Duration::from_secs(60)));
    assert_eq!((slot.state(), slot.reason()), (ST_FAULT, Reason::Heavy), "{}", slot.status().text);
}

#[test]
fn two_captures_that_fit_alone_do_not_both_fit_on_one_board() {
    let card = card_with(&[WAVE, LSTM]);
    let sh = shared();
    sh.nam_lib.set_dirs(vec![card]);
    sh.load(1, by_id("nam_amp").unwrap(), true);
    assert!(sh.slots[1].nam.wait_idle(LONG));
    assert_eq!(sh.slots[1].nam.state(), ST_READY);
    assert_eq!(sh.slots[1].nam.status().name, "example_wavenet_standard", "a fresh pedal takes the first capture on the card");
    // the second pedal also starts on the first file, which would take the board past 85 % of the budget
    sh.load(4, by_id("nam_capture").unwrap(), true);
    assert!(sh.slots[4].nam.wait_idle(LONG));
    assert_eq!((sh.slots[4].nam.state(), sh.slots[4].nam.reason()), (ST_FAULT, Reason::Heavy));
    assert!(sh.slots[4].nam.status().text.contains("other captures already use"), "{}", sh.slots[4].nam.status().text);
    assert!(sh.nam_budget.total() > 0.5 && sh.nam_budget.total() < MAX_LOAD, "{}", sh.nam_budget.total());
    // a small one still fits beside it
    sh.slots[4].nam.request(Some(CapRef::named(LSTM)));
    assert!(sh.slots[4].nam.wait_idle(LONG));
    assert_eq!(sh.slots[4].nam.state(), ST_READY);
    // and clearing the big one frees the room for the second
    sh.slots[4].nam.request(Some(CapRef::named(WAVE)));
    assert!(sh.slots[4].nam.wait_idle(LONG));
    assert_eq!(sh.slots[4].nam.state(), ST_FAULT);
    sh.load(1, EMPTY, false);
    sh.slots[4].nam.request(Some(CapRef::named(WAVE)));
    assert!(sh.slots[4].nam.wait_idle(LONG));
    assert_eq!(sh.slots[4].nam.state(), ST_READY, "room again once the other pedal is gone");
}

#[test]
fn the_run_time_guard_drops_a_capture_that_keeps_the_block_full_and_only_that() {
    let mut g = Guard::new();
    assert!((0..10_000).all(|_| !g.feed(0.6)), "60 % busy is fine forever");
    for _ in 0..30 {
        assert!(!(0..30).any(|_| g.feed(3.0)) && !(0..300).any(|_| g.feed(0.3)), "a burst of slow blocks (a busy moment on the machine) is forgiven");
    }
    let mut n = 0;
    while !g.feed(1.5) {
        n += 1;
        assert!(n < 1000, "never tripped");
    }
    assert!(n >= Guard::BLOCKS as usize - 1, "needs {} blocks, tripped after {n}", Guard::BLOCKS);
    let mut g = Guard::new();
    for _ in 0..150 {
        g.feed(2.0);
    }
    for _ in 0..50 {
        g.feed(0.2);
    }
    assert!((0..100).all(|_| !g.feed(0.2)), "recovering resets the count");
}

// ------------------------------------------------------------------------------------------------ persistence

#[test]
fn a_board_remembers_the_capture_by_name_size_and_hash_through_json_and_the_saved_board() {
    let card = card_with(&[WAVE, LSTM]);
    let sh = shared();
    sh.nam_lib.set_dirs(vec![card.clone()]);
    sh.load(2, by_id("nam_amp").unwrap(), true);
    sh.load(3, by_id("amber_drive").unwrap(), true);
    sh.slots[2].nam.request(Some(CapRef::named(LSTM)));
    assert!(sh.slots[2].nam.wait_idle(LONG));
    let bytes = std::fs::read(card.join(LSTM)).unwrap();
    let want = CapRef { file: LSTM.into(), size: bytes.len() as u64, hash: fnv1a(&bytes) };
    assert_eq!(sh.slots[2].nam.wanted(), Some(want.clone()), "the reference carries the real size and hash once it is loaded");
    let sc = Scene::capture(&sh, "with a capture");
    assert_eq!(sc.slots[2].as_ref().unwrap().cap, Some(want.clone()));
    assert_eq!(sc.slots[3].as_ref().unwrap().cap, None, "other pedals carry none");
    let back = Scene::from_json(&sc.to_json()).expect("parses");
    assert_eq!(back, sc);
    let text = serde_json::to_string(&sc.to_json()).unwrap();
    assert!(text.contains(LSTM) && text.contains(&format!("{:016x}", want.hash)));
    // the saved board file
    let dir = tmp();
    save_board(&dir, &sc).unwrap();
    assert_eq!(load_board(&dir), Some(sc.clone()));
    // another device with the same file: the capture comes back by itself
    let other = shared();
    other.nam_lib.set_dirs(vec![card.clone()]);
    sc.apply(&other);
    assert!(other.slots[2].nam.wait_idle(LONG));
    assert_eq!((other.slots[2].nam.state(), other.slots[2].nam.wanted()), (ST_READY, Some(want.clone())));
    assert_eq!(Scene::capture(&other, "x").slots[2], sc.slots[2]);
    // applying it again changes nothing (no reload, so no glitch)
    let g = other.slots[2].nam.generation();
    sc.apply(&other);
    assert_eq!(other.slots[2].nam.generation(), g);
}

#[test]
fn a_board_opened_where_the_file_is_missing_warns_bypasses_and_stays_valid_when_saved_again() {
    let card = card_with(&[LSTM]);
    let sh = shared();
    sh.nam_lib.set_dirs(vec![card]);
    sh.load(0, by_id("nam_capture").unwrap(), true);
    sh.slots[0].nam.request(Some(CapRef::named(LSTM)));
    assert!(sh.slots[0].nam.wait_idle(LONG));
    let sc = Scene::capture(&sh, "shared");
    // a device with an empty card
    let bare = shared();
    bare.nam_lib.set_dirs(vec![tmp()]);
    sc.apply(&bare);
    assert!(bare.slots[0].nam.wait_idle(LONG));
    assert_eq!((bare.slots[0].nam.state(), bare.slots[0].nam.reason()), (ST_FAULT, Reason::Missing));
    assert!(bare.slots[0].nam.status().text.contains(LSTM));
    assert_eq!(Scene::capture(&bare, "shared").slots[0], sc.slots[0], "re-saving there keeps the capture the board was made with");
    // a different file under the same name is not the same capture
    let other_card = tmp();
    let mut j = read_json(LSTM);
    j["weights"].as_array_mut().unwrap()[0] = json!(0.123);
    write_json(&other_card, LSTM, &j);
    let swapped = shared();
    swapped.nam_lib.set_dirs(vec![other_card.clone()]);
    sc.apply(&swapped);
    assert!(swapped.slots[0].nam.wait_idle(LONG));
    assert_eq!((swapped.slots[0].nam.state(), swapped.slots[0].nam.reason()), (ST_FAULT, Reason::Changed));
    assert!(swapped.slots[0].nam.status().text.contains("FILE CHANGED"));
    assert_eq!(Scene::capture(&swapped, "x").slots[0], sc.slots[0]);
    // and putting the right file back repairs it on the next apply
    std::fs::copy(factory().join(LSTM), other_card.join(LSTM)).unwrap();
    swapped.nam_lib.rescan();
    sc.apply(&swapped);
    assert!(swapped.slots[0].nam.wait_idle(LONG));
    assert_eq!(swapped.slots[0].nam.state(), ST_READY);
}

#[test]
fn a_shared_board_cannot_name_a_file_outside_the_capture_folder() {
    for bad in ["../secret.nam", "..\\x.nam", "/etc/passwd.nam", "a/b.nam", ".hidden.nam", "x.wav", "", "C:x.nam", "a\u{0}b.nam"] {
        assert!(CapRef::from_json(&json!({ "file": bad })).is_none(), "{bad:?}");
    }
    let sc = Scene::from_json(&json!({ "name": "x", "slots": [{ "id": "nam_amp", "cap": { "file": "../../x.nam", "size": 1, "hash": "00" } }, { "id": "amber_drive", "cap": { "file": "ok.nam" } }] })).unwrap();
    assert_eq!(sc.slots[0].as_ref().unwrap().cap, None);
    assert_eq!(sc.slots[1].as_ref().unwrap().cap, None, "only capture pedals carry one");
    assert_eq!(CapRef::from_json(&json!({ "file": "Fine Tone (v2).NAM", "size": 12, "hash": "ff" })).map(|c| (c.size, c.hash)), Some((12, 255)));
    // an old scene with no capture field still loads
    assert!(Scene::from_json(&json!({ "name": "old", "slots": [{ "id": "nam_amp" }] })).is_some());
}

#[test]
fn user_boards_in_the_preset_sheet_keep_their_capture_and_load_it() {
    let card = card_with(&[WAVE, LSTM]);
    let saves = tmp();
    let mk = |caps: Vec<PathBuf>| PedalboardApp::new_with_captures(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), saves.clone(), Some(caps));
    let mut a = mk(vec![card.clone()]);
    a.sh.load(5, by_id("nam_amp").unwrap(), true);
    a.sh.slots[5].nam.request(Some(CapRef::named(LSTM)));
    assert!(a.sh.slots[5].nam.wait_idle(LONG));
    let idx = a.pre.save_user("Plexi capture", "User").expect("saved");
    let want = a.sh.slots[5].nam.wanted().unwrap();
    // a fresh app on the same saves folder
    let mut b = mk(vec![card.clone()]);
    assert!(b.pre.entries().iter().any(|e| e.name == "Plexi capture"));
    assert!(b.pre.load(idx));
    assert!(b.sh.slots[5].nam.wait_idle(LONG));
    assert_eq!((b.sh.slots[5].nam.state(), b.sh.slots[5].nam.wanted()), (ST_READY, Some(want.clone())));
    // on a card without the file the sheet still loads the board, in bypass, and the toast says why
    let mut c = mk(vec![tmp()]);
    assert!(c.pre.load(idx));
    assert!(c.sh.slots[5].nam.wait_idle(LONG));
    assert_eq!(c.sh.slots[5].nam.reason(), Reason::Missing);
    c.tick(&Input::default());
    assert!(c.toast.0.contains("FILE MISSING") && c.toast.1 > 0, "{:?}", c.toast);
    assert_eq!(Scene::capture(&c.sh, "x").slots[5].as_ref().unwrap().cap, Some(want));
}

// ------------------------------------------------------------------------------------------------ the face

fn app_with(caps: Vec<PathBuf>) -> (PedalboardApp, Box<dyn AudioProcessor>) {
    let mut app = PedalboardApp::new_with_captures(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), tmp(), Some(caps));
    app.sh.demo.store(true, Ordering::Relaxed);
    let p = app.audio_processor().expect("the processor");
    (app, p)
}
fn render(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> Vec<f32> {
    let mut all = Vec::new();
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..blocks {
        buf.fill(0.0);
        p.process(&mut buf, 2, 48_000.0);
        all.extend(buf.iter().step_by(2).copied());
    }
    all
}
fn click_act(app: &mut PedalboardApp, f: impl Fn(&Act) -> bool) {
    app.paint();
    let z = *app.ui.zones.iter().rev().find(|z| f(&z.act)).expect("a zone");
    assert!(z.w >= 36 && z.h >= 36, "touch target {}x{}", z.w, z.h);
    app.slint_pointer_pick((z.x + z.w / 2) as f32, (z.y + z.h / 2) as f32);
    app.slint_pointer_pick(-1.0, -1.0);
}

#[test]
fn the_picker_on_the_face_steps_through_the_cards_files_and_the_name_changes() {
    let card = card_with(&[WAVE, LSTM]);
    let (mut app, mut p) = app_with(vec![card]);
    app.sh.load(0, by_id("nam_capture").unwrap(), true);
    app.sh.slots[0].bypass.store(false, Ordering::Relaxed);
    app.ui.slot = 0;
    app.ui.view = View::Face;
    let nam = app.sh.slots[0].nam.clone();
    assert!(nam.wait_idle(LONG));
    let first = nam.status();
    assert_eq!((first.name.as_str(), first.index, first.count, first.state), ("example_wavenet_standard", Some(0), 2, ST_READY), "a fresh pedal takes the first capture");
    click_act(&mut app, |a| *a == Act::Cap(1));
    assert!(nam.wait_idle(LONG));
    assert_eq!(nam.status().name, "ref_softclip_lstm16");
    click_act(&mut app, |a| *a == Act::Cap(1));
    assert!(nam.wait_idle(LONG));
    assert_eq!(nam.status().name, "example_wavenet_standard", "wraps round");
    click_act(&mut app, |a| *a == Act::Cap(-1));
    assert!(nam.wait_idle(LONG));
    assert_eq!(nam.status().name, "ref_softclip_lstm16");
    assert!(app.toast.0.contains("ref_softclip_lstm16"), "{:?}", app.toast);
    // the board plays it
    let out = render(&mut p, 40);
    assert!(out.iter().all(|v| v.is_finite()) && out.iter().fold(0.0f32, |m, v| m.max(v.abs())) > 0.01);
    // every zone on this face is a real touch target
    app.paint();
    assert!(app.ui.zones.iter().all(|z| z.w >= 36 && z.h >= 36));
    assert!(app.ui.zones.iter().filter(|z| matches!(z.act, Act::Cap(_))).count() >= 3, "previous, next and the name display");
    assert!(app.hint().contains("PREV/NEXT FOR CAPTURES"));
}

#[test]
fn the_face_of_an_empty_card_says_what_to_do_and_the_pedal_passes_sound() {
    let (mut app, mut p) = app_with(vec![tmp()]);
    app.sh.load(0, by_id("nam_amp").unwrap(), true);
    app.sh.slots[0].bypass.store(false, Ordering::Relaxed);
    app.ui.slot = 0;
    app.ui.view = View::Face;
    let st = app.sh.slots[0].nam.status();
    assert_eq!(st.text, "EMPTY - add .nam files to sd/nam/");
    click_act(&mut app, |a| *a == Act::Cap(1));
    assert!(app.toast.0.contains("EMPTY - add .nam files"), "{:?}", app.toast);
    let out = render(&mut p, 20);
    assert!(out.iter().all(|v| v.is_finite()) && out.iter().fold(0.0f32, |m, v| m.max(v.abs())) > 0.01, "the demo guitar still gets through");
}

#[test]
fn the_capture_pedals_draw_in_every_state_and_the_picker_lists_them_with_their_tag() {
    let card = card_with(&[LSTM]);
    let (mut app, _p) = app_with(vec![card]);
    for id in ["nam_capture", "nam_amp"] {
        app.sh.load(0, by_id(id).unwrap(), true);
        app.ui.slot = 0;
        let nam = app.sh.slots[0].nam.clone();
        for step in 0..4 {
            match step {
                0 => assert!(nam.wait_idle(LONG)),
                1 => {
                    nam.request(Some(CapRef::named("nowhere.nam")));
                    assert!(nam.wait_idle(LONG));
                }
                2 => nam.request(None),
                _ => nam.request(Some(CapRef::named(LSTM))),
            }
            for v in [View::Board, View::Face, View::Edit] {
                app.ui.view = v;
                app.ui.cursor = 0;
                app.paint();
            }
        }
    }
    app.ui.view = View::Browse;
    app.ui.cat = Cat::ALL.iter().position(|c| *c == Cat::Amp).unwrap();
    app.paint();
    assert!(app.ui.list().iter().any(|&k| all()[k].id == "nam_amp"));
}

/// `PEDAL_SHOTS=/Users/max/Developer/Modulade/progress-shots PEDAL_PREFIX=nam2 cargo test --release render_nam_pictures -- --ignored`
#[test]
#[ignore]
fn render_nam_pictures() {
    let dir = PathBuf::from(std::env::var("PEDAL_SHOTS").unwrap_or_else(|_| "/tmp/pedal-shots".into()));
    let prefix = std::env::var("PEDAL_PREFIX").unwrap_or_else(|_| "nam2".into());
    let card = card_with(&[WAVE, LSTM]);
    let (mut app, mut p) = app_with(vec![card.clone()]);
    let save = |app: &mut PedalboardApp, name: &str| {
        let pic = app.picture();
        let _ = std::fs::create_dir_all(&dir);
        let img = image::RgbaImage::from_raw(pic.w as u32, pic.h as u32, pic.px.clone()).expect("canvas size");
        img.save(dir.join(format!("{prefix}-{name}-800x480.png"))).expect("png");
    };
    // a small board: drive capture, amp capture, and two ordinary pedals
    for k in 0..SLOTS {
        app.sh.load(k, EMPTY, false);
    }
    app.sh.load(0, by_id("gilded_boost").unwrap(), true);
    app.sh.load(1, by_id("nam_capture").unwrap(), true);
    app.sh.load(2, by_id("nam_amp").unwrap(), true);
    app.sh.load(3, by_id("spring_tank").unwrap(), true);
    for s in 0..4 {
        app.sh.slots[s].bypass.store(false, Ordering::Relaxed);
    }
    // the factory WaveNet takes 65 % of the budget, so the second pedal holds the small LSTM
    app.sh.slots[1].nam.request(Some(CapRef::named(LSTM)));
    app.sh.slots[2].nam.request(Some(CapRef::named(WAVE)));
    assert!(app.sh.slots[1].nam.wait_idle(LONG) && app.sh.slots[2].nam.wait_idle(LONG));
    app.sh.restart_demo.store(true, Ordering::Relaxed);
    let _ = render(&mut p, 60);
    app.ui.view = View::Board;
    app.ui.cursor = 1;
    save(&mut app, "board");
    for (slot, tag) in [(1usize, "capture"), (2, "amp")] {
        app.ui.slot = slot;
        app.ui.view = View::Face;
        app.ui.ctl = 0;
        save(&mut app, &format!("face-{tag}"));
    }
    // the same face with the file gone, with nothing chosen, and on an empty card
    app.ui.slot = 2;
    app.sh.slots[2].nam.request(Some(CapRef { file: "Fender Deluxe 65.nam".into(), size: 4, hash: 5 }));
    assert!(app.sh.slots[2].nam.wait_idle(LONG));
    save(&mut app, "face-missing");
    app.ui.view = View::Board;
    save(&mut app, "board-missing");
    app.sh.slots[2].nam.request(None);
    app.ui.view = View::Face;
    save(&mut app, "face-none");
    app.sh.nam_lib.set_dirs(vec![tmp()]);
    app.sh.slots[1].nam.request(None);
    app.ui.slot = 1;
    app.ui.view = View::Face;
    save(&mut app, "face-empty-card");
    // the picker
    app.ui.view = View::Browse;
    app.ui.cat = Cat::ALL.iter().position(|c| *c == Cat::Amp).unwrap();
    app.ui.pick = app.ui.list().iter().position(|&k| all()[k].id == "nam_amp").unwrap_or(0);
    save(&mut app, "picker-amp");
    app.ui.cat = Cat::ALL.iter().position(|c| *c == Cat::Drive).unwrap();
    app.ui.pick = app.ui.list().iter().position(|&k| all()[k].id == "nam_capture").unwrap_or(0);
    save(&mut app, "picker-drive");
}

// ------------------------------------------------------------------------------------------------ the audio thread

#[test]
fn the_audio_thread_allocates_nothing_while_playing_swapping_and_dropping_a_capture() {
    use crate::apps::studio::tests::alloc_guard;
    let slot = slot_on(vec![factory()]);
    let (mut l, mut r) = pair(&slot);
    slot.request(Some(CapRef::named(WAVE)));
    adopt(&slot, &mut [&mut l, &mut r]);
    let v = vals(0.0, 0.0, true);
    let mut a = guitar(9600, 0.5);
    let (_, steady) = alloc_guard::count(|| process_only(&mut l, &mut a, &v, 48_000.0));
    assert_eq!(steady, 0, "playing");
    // build the next capture first (the loader thread allocates, the audio thread must not)
    slot.request(Some(CapRef::named(LSTM)));
    assert!(slot.wait_idle(LONG));
    let mut a = guitar(48_000, 0.5);
    let mut b = a.clone();
    let (_, swap) = alloc_guard::count(|| {
        process_only(&mut l, &mut a, &v, 48_000.0);
        process_only(&mut r, &mut b, &v, 48_000.0);
    });
    assert_eq!(swap, 0, "taking the new voice, crossfading and handing the old one back");
    assert!(slot.taken() >= 4);
    // a 48 kHz model on 44.1 and 96 kHz devices: the bridge allocates nothing either
    for sr in [44_100.0f32, 96_000.0] {
        let (mut p, _q) = pair(&slot);
        slot.request(Some(CapRef::named(LSTM)));
        adopt(&slot, &mut [&mut p]);
        let mut x = guitar(9600, 0.5);
        let (_, n) = alloc_guard::count(|| process_only(&mut p, &mut x, &v, sr));
        assert_eq!(n, 0, "bridge at {sr}");
    }
    slot.request(None);
    let mut a = guitar(9600, 0.5);
    let (_, clear) = alloc_guard::count(|| process_only(&mut l, &mut a, &v, 48_000.0));
    assert_eq!(clear, 0, "fading out");
    slot.reap();
}

#[test]
fn the_whole_board_stays_finite_with_captures_in_series_switching_and_rebuilding() {
    let card = card_with(&[LSTM]);
    let (app, mut p) = app_with(vec![card]);
    for k in 0..SLOTS {
        app.sh.load(k, EMPTY, false);
    }
    app.sh.load(0, by_id("nam_capture").unwrap(), true);
    app.sh.load(1, by_id("chorale").unwrap(), true);
    app.sh.load(2, by_id("nam_amp").unwrap(), true);
    for s in 0..3 {
        app.sh.slots[s].bypass.store(false, Ordering::Relaxed);
        app.sh.slots[s].nam.set_guard(false);
    }
    for s in [0usize, 2] {
        app.sh.slots[s].nam.request(Some(CapRef::named(LSTM)));
        assert!(app.sh.slots[s].nam.wait_idle(LONG));
    }
    app.sh.restart_demo.store(true, Ordering::Relaxed);
    let out = render(&mut p, 80);
    assert!(out.iter().all(|v| v.is_finite()) && out.iter().fold(0.0f32, |m, v| m.max(v.abs())) > 0.02);
    // switching a capture while the board runs, and rebuilding every pedal (a device-rate change), keeps it finite
    app.sh.slots[0].nam.request(None);
    let a = render(&mut p, 20);
    app.sh.rebuild_all();
    let b = render(&mut p, 40);
    for y in [a, b] {
        assert!(y.iter().all(|v| v.is_finite()));
    }
    assert!(app.sh.slots[2].nam.wait_idle(LONG));
    let c = render(&mut p, 40);
    assert!(c.iter().all(|v| v.is_finite()) && c.iter().fold(0.0f32, |m, v| m.max(v.abs())) > 0.02, "the rebuilt pedal got its capture back");
}
