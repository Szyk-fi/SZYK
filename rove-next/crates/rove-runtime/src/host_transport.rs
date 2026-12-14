//! Control-plane transport for the trusted shell and device adapters.
//! The wire encoder is deliberately outside the audio callback.
use crate::app_host::{Error, Host};
use rove_sdk::TARGET;
use std::fmt::Write as _;

pub const PCM_SAMPLES: usize = TARGET.max_frames * 2;
pub const PCM_HEX_BYTES: usize = PCM_SAMPLES * 8;

/// Render one block, encode interleaved stereo IEEE754 little-endian bytes.
/// The line protocol has an explicit version, sample rate and frame count.
pub fn pcm(host: &mut Host) -> Result<String, Error> {
    let mut left = [0.0; TARGET.max_frames];
    let mut right = [0.0; TARGET.max_frames];
    host.render(&mut left, &mut right)?;
    let mut result = format!("pcm1 {} {} ", TARGET.sample_rate, TARGET.max_frames);
    result.reserve(PCM_HEX_BYTES);
    for (l, r) in left.into_iter().zip(right) {
        for value in [l, r] {
            for byte in value.to_le_bytes() {
                let _ = write!(result, "{byte:02x}");
            }
        }
    }
    Ok(result)
}
