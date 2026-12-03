//! Small modulation helpers shared by the CV generators (CV Tools, Pam's Workout): a Euclidean rhythm, the four basic
//! cycle shapes and an in-key quantizer for a -1..1 value. Allocation-free, safe on the audio thread. They lived in
//! `pams.rs`; `pams` re-exports them so its own code is unchanged.

use crate::apps::plaits::SCALE_TYPES;

pub const MAX_EUCLID_STEPS: usize = 32;

/// Bresenham/staircase construction -- musically equivalent to Bjorklund's algorithm for standard Euclidean-rhythm
/// parameters, simpler to write allocation-free (writes into a fixed array instead of returning a `Vec`).
pub fn euclidean_pattern(steps: usize, pulses: usize, rotation: usize, out: &mut [bool; MAX_EUCLID_STEPS]) {
    for o in out.iter_mut() {
        *o = false;
    }
    let steps = steps.clamp(1, MAX_EUCLID_STEPS);
    let pulses = pulses.min(steps);
    if pulses == 0 {
        return;
    }
    let mut pattern = [false; MAX_EUCLID_STEPS];
    let mut bucket = 0.0f32;
    let step_size = pulses as f32 / steps as f32;
    for slot in pattern.iter_mut().take(steps) {
        bucket += step_size;
        if bucket >= 1.0 {
            bucket -= 1.0;
            *slot = true;
        }
    }
    let rot = rotation % steps;
    for i in 0..steps {
        out[i] = pattern[(i + rot) % steps];
    }
}

/// Ramp up (0), ramp down (1), hump peaking at `width` (2), square high for `width` of the cycle (3); anything else is
/// 0 (the caller computes it).
pub fn shape_value(shape: u32, phase: f32, width: f32) -> f32 {
    match shape {
        0 => phase * 2.0 - 1.0,
        1 => 1.0 - phase * 2.0,
        2 => {
            let w = width.clamp(0.05, 0.95);
            let v = if phase < w { phase / w } else { 1.0 - (phase - w) / (1.0 - w) };
            v * 2.0 - 1.0
        }
        3 => {
            if phase < width.clamp(0.01, 0.99) {
                1.0
            } else {
                -1.0
            }
        }
        _ => 0.0,
    }
}

/// Quantizes a -1..1 value to the nearest scale degree across 3 octaves of range, then re-normalizes back to -1..1.
/// Not literal pitch quantization -- it gives "steppy, in-key-feeling" modulation instead of smooth.
pub fn quantize(value: f32, scale_idx: usize, root: u32) -> f32 {
    let intervals = SCALE_TYPES[scale_idx % SCALE_TYPES.len()].1;
    let len = intervals.len().max(1);
    let total = len * 3;
    let idx = (((value * 0.5 + 0.5) * total as f32).round() as i32).clamp(0, total as i32 - 1) as usize;
    let octave = idx / len;
    let degree = idx % len;
    let semitone = intervals[degree] + root as i32 + (octave as i32) * 12;
    (semitone as f32 / 36.0).clamp(-1.0, 1.0)
}
