//! M4 acceptance: the supply (ripple, sag), measured on the graph. Each number is a measurement of the model.
use super::collections;
use super::graph::*;

use super::model::expconv::Rises;
use super::model::{Env, Wear};
use super::blocks::RISE_CAL_K;

const SR: f32 = 48_000.0;
const WARM: Rises = Rises { q1: RISE_CAL_K, q2: RISE_CAL_K, res: RISE_CAL_K };

fn env(age: f32) -> Env {
    Env { t_amb: 25.0, age, chaos: 1.0, serial: 1 }
}
fn run(g: &mut Graph, e: &Env, secs: f32) -> Vec<f32> {
    let p = Render { env: e, th: &WARM, sr: SR, level: 1.0, voct: 0.0, rail: 1.0, ctrl_hz: 400.0, quality: 2 };
    let n = (secs * SR) as usize;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
        g.render(&p, cl, cr);
    }
    l
}
/// Amplitude of the component at `hz` over the whole of `x` (a Hann-windowed Goertzel sum, so tones a few hertz away
/// do not leak into it).
fn tone(x: &[f32], hz: f32) -> f32 {
    let w = std::f64::consts::TAU * hz as f64 / SR as f64;
    let (mut re, mut im, mut ws) = (0.0f64, 0.0f64, 0.0f64);
    let n = x.len() as f64;
    for (i, v) in x.iter().enumerate() {
        let h = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
        let a = w * i as f64;
        re += *v as f64 * h * a.cos();
        im += *v as f64 * h * a.sin();
        ws += h;
    }
    (2.0 * (re * re + im * im).sqrt() / ws) as f32
}
/// The strongest component within half a hertz of `hz` (the pitch of a worn unit is not exact).
fn tone_near(x: &[f32], hz: f32) -> f32 {
    (-10..=10).map(|k| tone(x, hz + k as f32 * 0.05)).fold(0.0, f32::max)
}
fn db(a: f32, b: f32) -> f32 {
    20.0 * (a / b).log10()
}
const CHORD: [u8; 8] = [36, 43, 50, 57, 64, 71, 78, 85];
/// Eight octaves of C: nothing near 100 Hz.
const CS: [u8; 8] = [24, 36, 48, 60, 72, 84, 96, 108];
const BASS_HZ: f32 = 65.406;

fn bass_level(age: f32, notes: &[u8]) -> f32 {
    // a quiet VCA keeps the eight voices well inside the output stage's soft clip, so only the supply moves the level
    let mut p = collections::build(0);
    p.nodes[3].knob[0] = 0.08;
    let mut g = compile(&p, 1, VOICE_BUDGET).unwrap();
    assert!(g.nv >= notes.len(), "{} voices", g.nv);
    for n in notes {
        g.note_on(*n, 1.0);
    }
    let e = env(age);
    let _ = run(&mut g, &e, 1.0);
    let x = run(&mut g, &e, 2.0);
    tone_near(&x, BASS_HZ)
}

#[test]
fn eight_notes_sag_a_worn_supply_by_half_to_two_db_and_a_new_one_by_under_a_fifth() {
    for (age, lo, hi) in [(0.0, -0.2, 0.05), (1.0, -2.0, -0.5)] {
        let alone = bass_level(age, &CHORD[..1]);
        let chord = bass_level(age, &CHORD);
        let d = db(chord, alone);
        assert!((lo..=hi).contains(&d), "AGE {age}: the bass note moves by {d:.2} dB with eight notes down (alone {alone}, chord {chord})");
    }
}

#[test]
fn the_ripple_spur_is_at_the_mains_harmonic_at_the_modelled_level_and_a_new_reservoir_cuts_it_by_20_db() {
    let e = env(1.0);
    let mut g = compile(&collections::build(0), 1, VOICE_BUDGET).unwrap();
    for n in CS {
        g.note_on(n, 1.0);
    }
    let _ = run(&mut g, &e, 1.0);
    let x = run(&mut g, &e, 4.0);
    let (rail, load) = (g.rail, g.load_a);
    let spur = tone(&x, rail.ripple_hz);
    assert!((rail.ripple_hz - 100.0).abs() < 0.01, "full-wave ripple on 50 Hz mains is 100 Hz");
    let model = 0.5 * rail.ripple_pp / OUT_VOLTS;
    assert!((db(spur, model)).abs() < 3.0, "spur {spur} against the model {model} ({:.1} dB, {load} A)", db(spur, model));
    assert!(spur > 10.0 * tone(&x, 87.0) && spur > 10.0 * tone(&x, 113.0), "a line, not a smear");
    // REPLACE the reservoir: the same unit with a new capacitor
    g.supply.reservoir.wear = Wear::Local(0.0);
    let _ = run(&mut g, &e, 1.0);
    let y = run(&mut g, &e, 4.0);
    let after = tone(&y, 100.0);
    assert!(db(spur, after) >= 20.0, "a recap cuts the hum by {:.1} dB", db(spur, after));
    // a new unit is quiet to begin with
    let mut n = compile(&collections::build(0), 1, VOICE_BUDGET).unwrap();
    for k in CS {
        n.note_on(k, 1.0);
    }
    let _ = run(&mut n, &env(0.0), 1.0);
    let z = run(&mut n, &env(0.0), 4.0);
    assert!(tone(&z, 100.0) < 3e-4, "a new unit hums at {} of full scale", tone(&z, 100.0));
}

#[test]
fn the_supply_is_deterministic_per_serial_and_a_new_unit_is_drawn_again_in_place() {
    let a = compile(&collections::build(0), 1, VOICE_BUDGET).unwrap();
    let b = compile(&collections::build(0), 1, VOICE_BUDGET).unwrap();
    assert_eq!(a.supply.reservoir.draw, b.supply.reservoir.draw);
    let mut c = compile(&collections::build(0), 1, VOICE_BUDGET).unwrap();
    c.reseed(9);
    let d = compile(&collections::build(0), 9, VOICE_BUDGET).unwrap();
    assert_eq!(c.supply.reservoir.draw, d.supply.reservoir.draw);
    assert_ne!(a.supply.reservoir.draw, d.supply.reservoir.draw);
}

fn crosstalk_db(age: f32, note: u8) -> f32 {
    use super::blocks::Kind;
    let mut p = Patch::default();
    p.add(Kind::Keys);
    let s = p.add(Kind::Sine);
    let o = p.add(Kind::Out);
    p.nodes[o].knob[0] = 0.25;
    p.wire(s, 0, o, 0);
    // the right channel carries the same tone through a VCA with nothing opening it: silent
    let q = p.add(Kind::VcaLin);
    p.nodes[q].knob[0] = 0.0;
    p.wire(s, 0, q, 0);
    p.wire(q, 0, o, 1);
    let mut g = compile(&p, 1, VOICE_BUDGET).unwrap();
    g.note_on(note, 1.0);
    let e = Env { t_amb: 25.0, age, chaos: 0.0, serial: 1 };
    let (mut l, mut r) = (vec![0.0; 96_000], vec![0.0; 96_000]);
    let pr = Render { env: &e, th: &WARM, sr: SR, level: 1.0, voct: 0.0, rail: 1.0, ctrl_hz: 400.0, quality: 2 };
    for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
        g.render(&pr, cl, cr);
    }
    let hz = 440.0 * 2f32.powf((note as f32 - 69.0) / 12.0);
    db(tone_near(&r[24_000..], hz), tone_near(&l[24_000..], hz))
}

#[test]
fn crosstalk_between_the_channels_is_minus_80_db_when_new_grows_with_wear_and_rises_with_frequency() {
    let new = [crosstalk_db(0.0, 72), crosstalk_db(0.0, 108)];
    let worn = [crosstalk_db(1.0, 72), crosstalk_db(1.0, 108)];
    assert!(new[1] < -75.0 && new[1] > -90.0, "new, 4 kHz: {} dB", new[1]);
    assert!(worn[1] > new[1] + 10.0 && worn[1] < -45.0, "worn, 4 kHz: {} dB against new {}", worn[1], new[1]);
    // a first-order high-pass with its corner at 2 kHz: 523 Hz against 4186 Hz is about 11 dB
    for (name, x) in [("new", new), ("worn", worn)] {
        let tilt = x[1] - x[0];
        assert!((tilt - 11.3).abs() < 1.5, "{name}: crosstalk rises {tilt} dB from C5 to C8, a first-order high-pass gives 11.3");
    }
}

#[test]
fn every_block_kind_lists_as_many_parts_as_it_has() {
    for k in super::blocks::KINDS {
        let u = super::blocks::make(k, 1, 0);
        assert_eq!(super::blocks::spec(k).parts.len(), u.part_count(), "{:?}", k);
        assert!(u.part_count() <= PART_SLOTS, "{:?}", k);
    }
}

#[test]
fn one_part_can_wear_alone_be_replaced_and_be_drawn_again() {
    let mut g = compile(&collections::build(0), 1, VOICE_BUDGET).unwrap();
    let (mut wear, mut redraw) = ([-1.0f32; WEAR_SLOTS], [0u32; WEAR_SLOTS]);
    // the supply reservoir worn on its own: the other parts stay as AGE gives them
    let s = MAX_BLOCKS * PART_SLOTS;
    wear[s] = 1.0;
    g.apply_parts(&wear, &redraw);
    assert_eq!(g.supply.reservoir.wear, Wear::Local(1.0));
    // NEW: the same part at wear 0; REDRAW: another tolerance, same wear
    wear[s] = 0.0;
    let before = g.supply.reservoir.draw;
    g.apply_parts(&wear, &redraw);
    assert_eq!(g.supply.reservoir.wear, Wear::Local(0.0));
    assert_eq!(g.supply.reservoir.draw, before, "NEW keeps the part");
    redraw[s] = 1;
    g.apply_parts(&wear, &redraw);
    assert_ne!(g.supply.reservoir.draw, before, "REDRAW draws another part");
    // back to AGE
    wear[s] = -1.0;
    g.apply_parts(&wear, &redraw);
    assert_eq!(g.supply.reservoir.wear, Wear::Inherit);
}
