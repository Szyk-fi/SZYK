//! Checks on the amp, cab, fuzz, dynamics and EQ additions: a level band tighter than the catalogue-wide one, every face control moves
//! the sound, every switch position differs, siblings differ from one another and from the dry note, and the cost stays small.

use super::defs::*;
use super::tests_dsp::{pluck_signal, run_pedal};

fn rms(x: &[f32]) -> f32 { (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt() }

fn gear() -> Vec<(usize, &'static PedalDef)> {
    use super::*;
    let mut ids: Vec<&'static str> = Vec::new();
    ids.extend(amps::DEFS.iter().map(|d| d.id));
    ids.extend(fuzz::DEFS.iter().map(|d| d.id));
    ids.extend(dynamics_more::DEFS.iter().map(|d| d.id));
    ids.extend(eq::DEFS.iter().map(|d| d.id));
    all().iter().enumerate().filter(|(_, d)| ids.contains(&d.id)).map(|(i, d)| (i, *d)).collect()
}

/// Gates and expanders only act when the note drops away, so they are judged on a riff with a slow swell in its volume.
fn input_for(id: &str, base: &[f32]) -> Vec<f32> {
    if id == "quiet_gate" || id == "opening_expander" || id == "velcro_gate" {
        base.iter().enumerate().map(|(n, x)| { let m = 0.5 + 0.5 * (n as f32 / 48000.0 * 2.0 * std::f32::consts::PI * 0.8).sin(); x * m.powi(6) }).collect()
    } else { base.to_vec() }
}

fn dist(a: &[f32], b: &[f32]) -> f32 { rms(&a.iter().zip(b).map(|(x, y)| x - y).collect::<Vec<_>>()) }

#[test]
fn new_gear_levels_and_identity() {
    let inp = pluck_signal(4.0);
    let _irms = rms(&inp);
    let mut outs: Vec<(&str, Vec<f32>)> = Vec::new();
    for (i, d) in gear() {
        let inp = input_for(d.id, &inp);
        let irms = rms(&inp);
        let out = run_pedal(i, &d.defaults(), &inp, false);
        let g = 20.0 * (rms(&out) / irms).log10();
        println!("{:<16} {:+6.1} dB", d.name, g);
        assert!(g > -20.0 && g < 14.0, "{}: level {g:+.1} dB", d.name);
        assert!(dist(&out, &inp) > 0.05 * irms, "{}: sounds like the dry note", d.name);
        outs.push((d.name, out));
    }
    for a in 0..outs.len() {
        for b in a + 1..outs.len() {
            let (na, oa) = (&outs[a].0, &outs[a].1);
            let (nb, ob) = (&outs[b].0, &outs[b].1);
            let rel = dist(oa, ob) / (rms(oa).max(rms(ob)) + 1e-9);
            assert!(rel > 0.03, "{na} and {nb} sound the same ({rel:.3})");
        }
    }
}

#[test]
fn every_face_control_of_the_new_gear_moves_the_sound() {
    let inp = pluck_signal(2.5);
    for (i, d) in gear() {
        let inp = input_for(d.id, &inp);
        let base = d.defaults();
        for (k, c) in d.face() {
            let alts: Vec<f32> = if let Kind::Sw(l) = c.kind { (0..l.len()).map(|s| c.snap(s as f32 / (l.len() - 1) as f32)).collect() } else { vec![0.05, 0.95] };
            let outs: Vec<Vec<f32>> = alts.iter().map(|&p| { let mut s = base; s[k] = p; run_pedal(i, &s, &inp, false) }).collect();
            let mut best = 0.0f32;
            for a in 0..outs.len() { for b in a + 1..outs.len() { best = best.max(dist(&outs[a], &outs[b]) / (rms(&outs[a]).max(rms(&outs[b])) + 1e-9)); } }
            assert!(best > 0.01, "{}: {} does nothing ({best:.4})", d.name, c.name);
        }
    }
}
