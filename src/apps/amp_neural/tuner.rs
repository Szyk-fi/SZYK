//! The rig's chromatic tuner: pitch detection by the YIN algorithm (de Cheveigne and Kawahara, 2002) on the raw
//! guitar signal, read from a ring the audio thread fills. It runs on the UI thread, so the audio path pays only for
//! the ring writes.

pub const WINDOW: usize = 1024;
pub const NEEDED: usize = 3072;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pitch {
    pub hz: f32,
    pub clarity: f32,
    pub note: i32,
    /// Cents from the nearest note of the equal-tempered scale at the reference.
    pub cents: f32,
}

/// `x` must hold at least `NEEDED` samples (newest last). Returns None for silence or an unclear pitch.
pub fn detect(x: &[f32], sr: f32, reference: f32) -> Option<Pitch> {
    if x.len() < NEEDED {
        return None;
    }
    let x = &x[x.len() - NEEDED..];
    let rms = (x[..WINDOW].iter().map(|v| v * v).sum::<f32>() / WINDOW as f32).sqrt();
    if rms < 0.002 {
        return None;
    }
    let tau_max = ((sr / 40.0) as usize).min(NEEDED - WINDOW - 1);
    let tau_min = (sr / 1400.0) as usize;
    let mut d = vec![0.0f32; tau_max + 1];
    for (tau, dv) in d.iter_mut().enumerate().skip(1) {
        let mut s = 0.0;
        for j in 0..WINDOW {
            let e = x[j] - x[j + tau];
            s += e * e;
        }
        *dv = s;
    }
    // cumulative mean normalised difference
    let mut cm = vec![1.0f32; tau_max + 1];
    let mut run = 0.0;
    for tau in 1..=tau_max {
        run += d[tau];
        cm[tau] = if run > 0.0 { d[tau] * tau as f32 / run } else { 1.0 };
    }
    let thr = 0.15;
    let mut tau = 0;
    let mut t = tau_min.max(2);
    while t < tau_max {
        if cm[t] < thr {
            while t + 1 < tau_max && cm[t + 1] < cm[t] {
                t += 1;
            }
            tau = t;
            break;
        }
        t += 1;
    }
    if tau == 0 {
        return None;
    }
    // parabolic interpolation around the minimum
    let (a, b, c) = (cm[tau - 1], cm[tau], cm[(tau + 1).min(tau_max)]);
    let den = a - 2.0 * b + c;
    let shift = if den.abs() > 1e-9 { 0.5 * (a - c) / den } else { 0.0 };
    let hz = sr / (tau as f32 + shift.clamp(-1.0, 1.0));
    let midi = 69.0 + 12.0 * (hz / reference).log2();
    let note = midi.round() as i32;
    Some(Pitch { hz, clarity: 1.0 - cm[tau], note, cents: (midi - note as f32) * 100.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, sr: f32, n: usize, harm: bool) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let p = std::f32::consts::TAU * hz * i as f32 / sr;
                0.3 * p.sin() + if harm { 0.2 * (2.0 * p).sin() + 0.1 * (3.0 * p).sin() } else { 0.0 }
            })
            .collect()
    }

    #[test]
    fn it_finds_guitar_pitches_to_a_few_cents() {
        for (hz, note) in [(82.41f32, 40), (110.0, 45), (196.0, 55), (329.63, 64), (659.26, 76), (987.77, 83)] {
            let p = detect(&tone(hz, 48_000.0, 4096, true), 48_000.0, 440.0).unwrap_or_else(|| panic!("{hz} not detected"));
            assert_eq!(p.note, note, "{hz} Hz read as note {}", p.note);
            assert!(p.cents.abs() < 4.0, "{hz} Hz is {} cents off", p.cents);
            assert!(p.clarity > 0.85);
        }
    }

    #[test]
    fn a_sharp_string_reads_sharp_and_the_reference_moves_the_scale() {
        let p = detect(&tone(110.0 * 2f32.powf(20.0 / 1200.0), 48_000.0, 4096, true), 48_000.0, 440.0).unwrap();
        assert!((p.cents - 20.0).abs() < 3.0, "{}", p.cents);
        let q = detect(&tone(110.0, 48_000.0, 4096, true), 48_000.0, 432.0).unwrap();
        assert!(q.cents > 25.0 && q.cents < 35.0, "432 reference should read 110 Hz about 31 cents sharp, got {}", q.cents);
    }

    #[test]
    fn silence_noise_and_short_buffers_give_no_pitch() {
        assert!(detect(&vec![0.0; 4096], 48_000.0, 440.0).is_none());
        assert!(detect(&tone(220.0, 48_000.0, 100, false), 48_000.0, 440.0).is_none());
        let mut s = 7u32;
        let noise: Vec<f32> = (0..4096).map(|_| { s = s.wrapping_mul(1664525).wrapping_add(1013904223); ((s >> 8) as f32 / 8_388_608.0 - 1.0) * 0.3 }).collect();
        assert!(detect(&noise, 48_000.0, 440.0).map(|p| p.clarity < 0.9).unwrap_or(true));
    }
}
