//! Deterministic randomness for the part model: a SplitMix64-style hash of (serial, part path, salt). There is no
//! global generator and no state, so a saved patch sounds the same tomorrow and a different SERIAL is a different
//! physical unit of the same design.

/// FNV-1a over a part's path ("osc/conv/q1"), usable in `const` context.
#[allow(dead_code)]
pub const fn path_id(s: &str) -> u32 {
    let b = s.as_bytes();
    let mut h: u32 = 0x811c_9dc5;
    let mut i = 0;
    while i < b.len() {
        h ^= b[i] as u32;
        h = h.wrapping_mul(0x0100_0193);
        i += 1;
    }
    h
}

/// The SplitMix64 finaliser.
#[inline]
pub fn mix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// One 64-bit hash for a (serial, part, salt) triple.
#[inline]
pub fn hash(serial: u32, path: u32, salt: u32) -> u64 {
    mix64(mix64(((serial as u64) << 32) | path as u64) ^ (salt as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93))
}

/// Uniform in [0, 1).
#[inline]
pub fn unit01(h: u64) -> f32 {
    ((h >> 40) as f32) / (1u64 << 24) as f32
}

/// Standard normal from two derived hashes (Box-Muller), never beyond 6 sigma.
pub fn gauss(h: u64) -> f32 {
    let u1 = unit01(mix64(h ^ 0x1)).max(1e-7);
    let u2 = unit01(mix64(h ^ 0x2));
    ((-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()).clamp(-6.0, 6.0)
}

/// A tolerance draw in -1..1 the way a binned part really is: Gaussian, clipped at the bin edge so nothing is outside
/// the tolerance. The pre-clip sigma (0.5211) is chosen so the clipped sample's standard deviation is about half
/// the bin width (measured 0.496 of the bin, 1 % under tol / 2).
pub fn binned(h: u64) -> f32 {
    (gauss(h) * 0.5211).clamp(-1.0, 1.0)
}
