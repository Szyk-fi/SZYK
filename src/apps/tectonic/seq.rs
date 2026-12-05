//! The bass sequencer: sixteen steps made from a pattern number, with gates, scale degrees, slides and accents.
//!
//! Each step draws five fixed random numbers from (pattern, step). Density, Slides and Accents are thresholds on
//! those numbers, so turning Density up only ever adds steps to the ones already there (and down takes the newest
//! away), the way a pattern grows on Grids, rather than making a new pattern at every turn.

pub const STEPS: usize = 16;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Step {
    pub gate: bool,
    /// Scale degree above the root (may pass the octave).
    pub degree: i32,
    pub slide: bool,
    pub accent: bool,
}

fn rnd(pattern: u32, step: usize, salt: u32) -> f32 {
    let mut x = (pattern as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ ((step as u64 + 1) << 20) ^ ((salt as u64) << 44);
    x ^= x >> 31;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 29;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 32;
    (x >> 40) as f32 / (1u64 << 24) as f32
}

/// Step `i` of pattern `pattern` (0..15) at these densities (0..1). Step 1 always plays while Density is above 0.
pub fn step(pattern: u32, i: usize, density: f32, slides: f32, accents: f32, scale_len: usize) -> Step {
    let i = i % STEPS;
    let gate = density > 0.0 && (i == 0 || rnd(pattern, i, 1) < density * if i % 4 == 0 { 1.4 } else { 0.9 });
    // the root most of the time, a fifth-ish or octave the rest: degrees counted in the scale
    let r = rnd(pattern, i, 2);
    let len = scale_len.max(1) as i32;
    let degree = if r < 0.45 {
        0
    } else if r < 0.6 {
        len
    } else if r < 0.72 {
        (len / 2).max(1)
    } else if r < 0.84 {
        1.min(len - 1)
    } else if r < 0.93 {
        (len - 1).max(0)
    } else {
        -len
    };
    let next_gate = density > 0.0 && rnd(pattern, (i + 1) % STEPS, 1) < density;
    Step { gate, degree, slide: gate && next_gate && rnd(pattern, i, 3) < slides, accent: gate && rnd(pattern, i, 4) < accents }
}

/// Step lengths in beats for the Step setting: 1/8, 1/16, 1/32, 1/8 triplet, 1/16 triplet.
pub const DIVS: [f32; 5] = [0.5, 0.25, 0.125, 1.0 / 3.0, 1.0 / 6.0];
pub const DIV_NAMES: [&str; 5] = ["1/8", "1/16", "1/32", "1/8T", "1/16T"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_density_only_adds_steps() {
        for p in 0..16 {
            for i in 0..STEPS {
                let a = step(p, i, 0.3, 0.5, 0.5, 5).gate;
                let b = step(p, i, 0.8, 0.5, 0.5, 5).gate;
                assert!(!a || b);
            }
            assert!(step(p, 0, 0.1, 0.0, 0.0, 5).gate);
            assert!(!step(p, 0, 0.0, 0.0, 0.0, 5).gate);
        }
    }
}
