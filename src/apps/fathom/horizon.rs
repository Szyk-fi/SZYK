//! The repeat horizon: how long until the loops line up exactly again, and the seeded drift that makes them never do.
//!
//! The horizon is the least common multiple of the loop lengths (exact integers, `model::lcm_all`) divided by the tape
//! speed. It is the time until the alignment of the loops repeats, with the drift off and every phrase frozen. It
//! does not say how different the music sounds, and any speed change scales it.

use super::model::*;

const YEAR_S: f64 = 365.25 * 86_400.0;

/// What the horizon says.
#[derive(Clone, Debug, PartialEq)]
pub struct Horizon {
    /// Wall-clock seconds (None: the integer did not fit, or the drift means it never repeats).
    pub seconds: Option<f64>,
    pub never: bool,
    pub text: String,
    pub note: String,
}

/// The wall-clock horizon of `lens` (units) at tape speed `speed_pct` percent, with the length drift `drift` (0.01 %
/// steps). A drift above zero means the loops never line up exactly.
pub fn horizon(lens: &[i32], speed_pct: i32, drift: i32) -> Horizon {
    let n = lens.len();
    if drift > 0 {
        return Horizon { seconds: None, never: true, text: "never".into(), note: format!("{n} loops, drift on") };
    }
    let speed = speed_pct.max(1) as f64 / 100.0;
    match lcm_all(lens) {
        None => Horizon { seconds: None, never: false, text: "beyond 10^30 yr".into(), note: format!("{n} loops") },
        Some(l) => {
            let secs = l as f64 / UNIT_HZ / speed;
            let (text, note) = words(secs);
            Horizon { seconds: Some(secs), never: false, text, note: if note.is_empty() { format!("{n} loops, tape x{speed:.2}") } else { note } }
        }
    }
}

/// Seconds as the largest sensible unit (s, min, h, d, yr) with thousands separators on the years.
pub fn words(secs: f64) -> (String, String) {
    if !secs.is_finite() {
        return ("never".into(), String::new());
    }
    if secs < 60.0 {
        return (format!("{} s", trim(secs)), String::new());
    }
    if secs < 3600.0 {
        return (format!("{} min", trim(secs / 60.0)), String::new());
    }
    if secs < 86_400.0 {
        return (format!("{} h", trim(secs / 3600.0)), String::new());
    }
    if secs < YEAR_S {
        return (format!("{} d", trim(secs / 86_400.0)), String::new());
    }
    let years = secs / YEAR_S;
    let note = if years > 5000.0 { "longer than recorded history".to_string() } else { String::new() };
    if years >= 1e15 {
        return (format!("10^{} yr", years.log10().floor() as i32), note);
    }
    (format!("{} yr", grouped(years.round() as u64)), note)
}

fn trim(v: f64) -> String {
    let t = if v >= 100.0 { format!("{v:.0}") } else if v >= 10.0 { format!("{v:.1}") } else { format!("{v:.2}") };
    if t.contains('.') {
        t.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        t
    }
}

fn grouped(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

// ---------------------------------------------------------------------------------------------- drift

fn mix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A uniform number 0..1 from a seed and two indices (deterministic).
pub fn unit(seed: u64, a: u64, b: u64) -> f32 {
    (mix64(mix64(seed ^ a.wrapping_mul(0xD6E8_FEB8_6659_FD93)) ^ b) >> 40) as f32 / (1u64 << 24) as f32
}

/// The periods of the slow components, seconds: incommensurable on purpose.
pub const DRIFT_PERIODS: [f64; 3] = [97.0, 131.0, 211.0];

/// A seeded slow random walk, -1..1: three sine components with the periods above and phases from the seed. `ch` picks
/// an independent walk (length, pitch, level, pan, filter of each voice), `t` is wall-clock seconds.
pub fn walk(seed: u64, ch: u32, t: f64) -> f32 {
    let mut s = 0.0f64;
    for (k, p) in DRIFT_PERIODS.iter().enumerate() {
        let ph = unit(seed, ch as u64 * 8 + k as u64, 77) as f64;
        // each channel has its own slightly different periods so no two walks lock together
        let per = p * (1.0 + 0.07 * unit(seed, ch as u64 * 8 + k as u64, 99) as f64);
        s += (std::f64::consts::TAU * (t / per + ph)).sin();
    }
    (s / 2.2).clamp(-1.0, 1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn airports_on_the_grid_is_about_27_days() {
        let h = horizon(&[47_000, 51_750, 59_875], 100, 0);
        assert_eq!(h.seconds, Some(2_330_095.5));
        assert_eq!(h.text, "27 d");
    }

    #[test]
    fn the_brief_s_example_is_six_and_a_half_days() {
        // 23.5, 25.5 and 29.1875 s on the 1/16 s grid: 559,699.5 s
        let h = horizon(&[47_000, 51_000, 58_375], 100, 0);
        assert_eq!(h.seconds, Some(559_699.5), "{h:?}");
        assert_eq!(h.text, "6.48 d");
        // at 1 ms steps with 29.2 s the same three loops line up after 349,962 s, about four days
        let fine = horizon(&[47_000, 51_000, 58_400], 100, 0);
        assert_eq!(fine.seconds, Some(349_962.0), "{fine:?}");
    }

    #[test]
    fn speed_scales_the_horizon_and_drift_makes_it_never() {
        let a = horizon(&[47_000, 51_750, 59_875], 100, 0).seconds.unwrap();
        let half = horizon(&[47_000, 51_750, 59_875], 50, 0).seconds.unwrap();
        assert!((half / a - 2.0).abs() < 1e-9);
        let n = horizon(&[47_000, 51_750, 59_875], 100, 10);
        assert!(n.never && n.seconds.is_none() && n.text == "never");
    }

    #[test]
    fn the_five_default_loops_line_up_after_tens_of_thousands_of_years() {
        let lens = [47_000, 51_750, 59_875, 62_875, 74_125];
        let h = horizon(&lens, 100, 0);
        let years = h.seconds.unwrap() / YEAR_S;
        assert!(years > 10_000.0 && years < 100_000.0, "{years}");
        assert!(h.note.contains("recorded history"));
        let slow = horizon(&lens, 50, 0).seconds.unwrap() / YEAR_S;
        assert!((slow / years - 2.0).abs() < 1e-9);
    }

    #[test]
    fn units_read_in_the_right_words() {
        assert_eq!(words(12.0).0, "12 s");
        assert_eq!(words(90.0).0, "1.5 min");
        assert_eq!(words(7200.0).0, "2 h");
        assert_eq!(words(3.0 * 86_400.0).0, "3 d");
        assert_eq!(words(1234.0 * YEAR_S).0, "1,234 yr");
        assert!(words(1e30).0.starts_with("10^"));
    }

    #[test]
    fn the_walk_is_seeded_smooth_and_bounded() {
        let a: Vec<f32> = (0..2000).map(|k| walk(5, 1, k as f64 * 0.5)).collect();
        let b: Vec<f32> = (0..2000).map(|k| walk(5, 1, k as f64 * 0.5)).collect();
        assert_eq!(a, b, "the same seed walks the same way");
        let c: Vec<f32> = (0..2000).map(|k| walk(6, 1, k as f64 * 0.5)).collect();
        assert_ne!(a, c);
        let d: Vec<f32> = (0..2000).map(|k| walk(5, 2, k as f64 * 0.5)).collect();
        assert_ne!(a, d, "channels are independent");
        assert!(a.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
        let step = a.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(step < 0.1, "half a second never moves it far: {step}");
        assert!(a.iter().cloned().fold(0.0f32, |m, v| m.max(v.abs())) > 0.3, "it does move");
    }
}
