//! Pinned stmlib pitch conversion with a bounded safe range.
//! Copyright 2014 Emilie Gillet, MIT; full notice in stmlib.rs.
//! Source: stmlib dsp/units.h and dsp/units.cc at e3bd7c9.

mod high;
mod low;

use high::HIGH;
use low::LOW;

/// Frequency ratio using the original 1/256-semitone quantization.
/// Accepts +/- 960 semitones, with at most seven octave-group reductions.
/// Rejects invalid values before any table access.
pub fn semitones_to_ratio(mut semitones: f32) -> Option<f32> {
    if !(-960.0..=960.0).contains(&semitones) {
        return None;
    }
    let mut scale = 1.0;
    while semitones > 120.0 {
        semitones -= 120.0;
        scale *= 1024.0;
    }
    while semitones < -120.0 {
        semitones += 120.0;
        scale *= 1.0 / 1024.0;
    }
    let pitch = semitones + 128.0;
    let whole = pitch as usize;
    let fraction = ((pitch - whole as f32) * 256.0) as usize;
    let coarse = f32::from_bits(*HIGH.get(whole)?);
    let fine = f32::from_bits(*LOW.get(fraction)?);
    Some(scale * (coarse * fine))
}

/// Base-two exponent with the same bounded range and quantization.
pub fn exp2(value: f32) -> Option<f32> {
    semitones_to_ratio(value * 12.0)
}
