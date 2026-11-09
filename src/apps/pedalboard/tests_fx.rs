//! Tests for the looper / time / tone / utility pedals added in the big catalogue growth: each one sounds, differs from the
//! dry signal and from its siblings, rings out where it should, every control moves the sound, and the loopers loop.

use super::defs::*;
use super::tests_dsp::pluck_signal;

const SR: f32 = 48000.0;

const MINE: &[(&str, Cat)] = &[
    ("loop_station", Cat::Looper), ("stutter_box", Cat::Looper), ("phrase_catch", Cat::Looper), ("hold_pad", Cat::Looper),
    ("slap_back", Cat::Delay), ("pong_delay", Cat::Delay), ("tap_four", Cat::Delay), ("twin_delay", Cat::Delay), ("wobble_tape", Cat::Delay),
    ("duck_delay", Cat::Delay), ("swirl_delay", Cat::Delay), ("dot_cascade", Cat::Delay), ("pixel_delay", Cat::Delay), ("voice_double", Cat::Modulation),
    ("room_tone", Cat::Reverb), ("great_hall", Cat::Reverb), ("cathedral", Cat::Reverb), ("glass_room", Cat::Reverb), ("gate_verb", Cat::Reverb),
    ("reverse_verb", Cat::Reverb), ("bloom_verb", Cat::Reverb),
    ("dimension_wide", Cat::Modulation), ("ensemble_strings", Cat::Modulation), ("phase_twelve", Cat::Modulation), ("harmonic_trem", Cat::Modulation),
    ("auto_pan", Cat::Modulation), ("pure_vibrato", Cat::Modulation), ("freq_shifter", Cat::Modulation), ("opto_trem", Cat::Modulation),
    ("octave_pair", Cat::Pitch), ("micro_detune", Cat::Pitch), ("key_harmony", Cat::Pitch), ("zap_shift", Cat::Pitch),
    ("step_filter", Cat::Filter), ("random_filter", Cat::Filter), ("vowel_talker", Cat::Filter), ("growl_synth", Cat::Filter),
    ("wide_mood", Cat::Utility), ("clean_buffer", Cat::Utility), ("swell_volume", Cat::Utility), ("trance_gate", Cat::Utility),
];
/// These hold the dry signal until the second footswitch is pressed.
const AUX_FIRST: &[&str] = &["loop_station", "stutter_box", "phrase_catch", "hold_pad"];

fn rms(x: &[f32]) -> f32 { (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt() }
fn rms_diff(a: &[f32], b: &[f32]) -> f32 { (a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f32>() / a.len().max(1) as f32).sqrt() }

/// Run a pedal over `input` in 32-sample blocks; `real` may be edited per block and the aux switch turns on at `aux_from`.
fn run(id: &str, mut real: [f32; MAXP], input: &[f32], aux_from: Option<usize>, mut edit: impl FnMut(usize, &mut [f32; MAXP])) -> Vec<f32> {
    let def = all()[by_id(id).unwrap()];
    let mut p = (def.make)(SR);
    let mut out = input.to_vec();
    let mut pos = 0;
    for ch in out.chunks_mut(32) {
        edit(pos, &mut real);
        let aux = aux_from.map_or(false, |a| pos >= a);
        let c = Ctx { sr: SR, bpm: 110.0, tapped: false, aux, beat: 0.0, n: ch.len(), mode: 0 };
        p.process(ch, &real, &c);
        pos += ch.len();
    }
    out
}
fn defaults(id: &str) -> [f32; MAXP] { let d = all()[by_id(id).unwrap()]; d.real_all(&d.defaults()) }
fn with_pos(id: &str, i: usize, p: f32) -> [f32; MAXP] { let d = all()[by_id(id).unwrap()]; let mut pos = d.defaults(); pos[i] = p; d.real_all(&pos) }

#[test]
fn the_new_pedals_are_registered_in_their_families() {
    assert!(MINE.len() >= 40, "only {} new pedals", MINE.len());
    for (id, cat) in MINE {
        let d = all()[by_id(id).unwrap_or_else(|| panic!("{id} is not registered"))];
        assert_eq!(d.cat, *cat, "{id}");
    }
    for cat in Cat::ALL { assert!(all().iter().any(|d| d.cat == cat), "{} is empty", cat.name()); }
}

#[test]
fn each_new_pedal_sounds_and_differs_from_the_dry_signal() {
    let inp = pluck_signal(3.0);
    for (id, _) in MINE {
        if *id == "loop_station" { continue; } // it is stopped (dry) until played; the looper test covers it
        let aux_from = if AUX_FIRST.contains(id) { Some(SR as usize) } else { None };
        let out = run(id, defaults(id), &inp, aux_from, |_, _| {});
        assert!(out.iter().all(|x| x.is_finite()), "{id}: not finite");
        let (ro, ri) = (rms(&out), rms(&inp));
        let db = 20.0 * (ro / ri).log10();
        assert!((-30.0..=24.0).contains(&db), "{id}: level {db:.1} dB against the input");
        let rel = rms_diff(&out, &inp) / ri;
        let need = if *id == "clean_buffer" { 0.01 } else { 0.03 };
        assert!(rel > need, "{id}: too close to the dry signal ({rel:.4})");
    }
}

#[test]
fn siblings_in_a_family_do_not_sound_alike() {
    let inp = pluck_signal(3.0);
    let outs: Vec<(&str, Cat, Vec<f32>)> = MINE.iter().filter(|(id, _)| *id != "loop_station").map(|(id, c)| (*id, *c, run(id, defaults(id), &inp, if AUX_FIRST.contains(id) { Some(SR as usize) } else { None }, |_, _| {}))).collect();
    for i in 0..outs.len() {
        for j in i + 1..outs.len() {
            if outs[i].1 != outs[j].1 { continue; }
            let d = rms_diff(&outs[i].2, &outs[j].2) / rms(&outs[i].2).max(1e-6);
            assert!(d > 0.02, "{} and {} sound alike ({d:.4})", outs[i].0, outs[j].0);
        }
    }
}

#[test]
fn every_control_of_every_new_pedal_moves_the_sound() {
    let inp = pluck_signal(3.0);
    // controls that only act in a stereo / ping-pong render, or that only act in a state this test does not set up
    let skip = |id: &str, i: usize| matches!((id, i), ("pong_delay", 5) | ("pong_delay", 6) | ("loop_station", _) | ("hold_pad", 5) | ("pong_delay", 4) | ("gate_verb", 1) | ("gate_verb", 4));
    let mut dead: Vec<String> = Vec::new();
    for (id, _) in MINE {
        let d = all()[by_id(id).unwrap()];
        let aux_from = if AUX_FIRST.contains(id) { Some((SR * 0.8) as usize) } else { None };
        for i in 0..d.ctls.len() {
            if skip(id, i) { continue; }
            let a = run(id, with_pos(id, i, 0.05), &inp, aux_from, |_, _| {});
            let b = run(id, with_pos(id, i, 0.95), &inp, aux_from, |_, _| {});
            let delta = rms_diff(&a, &b) / rms(&a).max(rms(&b)).max(1e-6);
            if delta <= 0.003 { dead.push(format!("{id}: {} ({i}) = {delta:.5}", d.ctls[i].name)); }
        }
    }
    assert!(dead.is_empty(), "controls that do nothing: {dead:#?}");
}

#[test]
fn delays_and_reverbs_ring_out_after_the_note_stops() {
    let note = pluck_signal(0.8);
    let mut inp = note.clone();
    inp.extend(std::iter::repeat(0.0).take((SR * 3.0) as usize));
    let start = note.len();
    for (id, cat) in MINE {
        if !matches!(cat, Cat::Delay | Cat::Reverb) || *id == "voice_double" { continue; }
        let out = run(id, defaults(id), &inp, None, |_, _| {});
        let tail = rms(&out[start + (SR * 0.1) as usize..start + (SR * 0.8) as usize]);
        assert!(tail > 2e-4, "{id}: no tail after the note ({tail:e})");
        let end = rms(&out[out.len() - (SR * 0.2) as usize..]);
        assert!(end.is_finite() && end < 0.2, "{id}: still loud at the end ({end})");
    }
}

#[test]
fn modulation_and_filter_effects_keep_their_motion() {
    // a steady tone through a moving effect must not be steady
    let tone: Vec<f32> = (0..(SR * 2.0) as usize).map(|n| 0.3 * (std::f32::consts::TAU * 220.0 * n as f32 / SR).sin()).collect();
    for id in ["auto_pan", "harmonic_trem", "opto_trem", "step_filter", "random_filter", "vowel_talker", "trance_gate", "phase_twelve"] {
        let out = run(id, defaults(id), &tone, None, |_, _| {});
        let w = (SR * 0.05) as usize;
        let levels: Vec<f32> = out[SR as usize / 2..].chunks(w).map(rms).collect();
        let (lo, hi) = levels.iter().fold((f32::MAX, 0.0f32), |(l, h), v| (l.min(*v), h.max(*v)));
        assert!(hi > lo * 1.15, "{id}: the level never moves ({lo:.4}..{hi:.4})");
    }
}

#[test]
fn the_loop_station_records_plays_overdubs_and_undoes() {
    let id = "loop_station";
    let n = (SR * 6.0) as usize;
    let tone = |f: f32, n0: usize| -> f32 { 0.3 * (std::f32::consts::TAU * f * n0 as f32 / SR).sin() };
    // 0-1 s: record a 220 Hz tone; 1-3 s: play (input silent); 3-4 s: dub 330 Hz; 4-5 s: play; aux (undo) at 5 s; 5-6 s: play
    let inp: Vec<f32> = (0..n).map(|i| if i < SR as usize { tone(220.0, i) } else if (3.0 * SR) as usize <= i && i < (4.0 * SR) as usize { tone(330.0, i) } else { 0.0 }).collect();
    let mode_at = |pos: usize| -> f32 { let t = pos as f32 / SR; if t < 0.0 { 0.0 } else if t < 1.0 { 1.0 } else if t < 3.0 { 2.0 } else if t < 4.0 { 3.0 } else { 2.0 } };
    let out = run(id, defaults(id), &inp, Some((5.0 * SR) as usize), |pos, real| { real[2] = mode_at(pos); real[6] = 0.0; });
    assert!(out.iter().all(|x| x.is_finite()));
    let seg = |a: f32, b: f32| &out[(a * SR) as usize..(b * SR) as usize];
    let first = rms(seg(1.1, 2.0));
    assert!(first > 0.05, "nothing plays back ({first})");
    // the loop repeats: the second pass equals the first
    let p1 = seg(1.1, 1.9).to_vec();
    let p2 = seg(2.1, 2.9);
    let n_ = rms_diff(&p1, p2) / rms(&p1);
    assert!(n_ < 0.15, "the loop does not repeat cleanly ({n_})");
    // after dubbing, the loop is louder or different; after undo it is back to the first layer
    let dubbed = seg(4.1, 4.9).to_vec();
    let undone = seg(5.1, 5.9);
    assert!(rms_diff(&dubbed, &p1) / rms(&p1) > 0.2, "the overdub left no trace");
    assert!(rms_diff(undone, &p1) / rms(&p1) < 0.2, "undo did not bring the first layer back ({})", rms_diff(undone, &p1) / rms(&p1));
}

#[test]
fn the_catchers_and_the_hold_keep_sounding_after_the_input_stops() {
    let note = pluck_signal(0.6);
    let mut inp = note.clone();
    inp.extend(std::iter::repeat(0.0).take((SR * 2.0) as usize));
    for id in ["stutter_box", "phrase_catch", "hold_pad"] {
        let out = run(id, defaults(id), &inp, Some((SR * 0.45) as usize), |_, _| {});
        let held = rms(&out[(SR * 1.2) as usize..(SR * 2.0) as usize]);
        assert!(held > 0.005, "{id}: silent while held ({held})");
        assert!(out.iter().all(|x| x.is_finite() && x.abs() < 4.0), "{id}: out of range");
    }
    // and with the switch up again they let go
    let out = run("stutter_box", defaults("stutter_box"), &inp, None, |_, _| {});
    assert!(rms(&out[(SR * 1.5) as usize..(SR * 2.5) as usize]) < 1e-3, "the stutter box rings without its switch");
}

#[test]
fn the_pitch_pedals_move_the_pitch() {
    // a 220 Hz tone through octave pair (down only) should have its energy near 110 Hz
    let tone: Vec<f32> = (0..(SR * 2.0) as usize).map(|n| 0.3 * (std::f32::consts::TAU * 220.0 * n as f32 / SR).sin()).collect();
    let id = "octave_pair";
    let d = all()[by_id(id).unwrap()];
    let mut pos = d.defaults();
    pos[0] = 1.0; pos[1] = 0.0; pos[2] = 0.0;
    let out = run(id, d.real_all(&pos), &tone, None, |_, _| {});
    let zc = |x: &[f32]| x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32 / (x.len() as f32 / SR);
    let f = zc(&out[SR as usize / 2..]);
    assert!((90.0..135.0).contains(&f), "octave down came out at {f} Hz");
}

#[test]
fn the_gated_reverb_closes_after_its_hold_time() {
    let id = "gate_verb";
    let mut inp = pluck_signal(0.25);
    inp.extend(std::iter::repeat(0.0).take((SR * 2.0) as usize));
    let tail = |p: f32| { let o = run(id, with_pos(id, 1, p), &inp, None, |_, _| {}); rms(&o[(SR * 0.9) as usize..(SR * 1.6) as usize]) };
    let (short, long) = (tail(0.0), tail(1.0));
    assert!(long > short * 3.0 + 1e-6, "a longer hold keeps the tail open ({short:e} vs {long:e})");
}

#[test]
fn the_new_pedals_blurbs_fit_the_picker_card() {
    for (id, _) in MINE {
        let d = all()[by_id(id).unwrap()];
        let n = super::ui::wrap(d.blurb, 44).len();
        assert!(n <= 3, "{id}: blurb needs {n} lines");
    }
}
