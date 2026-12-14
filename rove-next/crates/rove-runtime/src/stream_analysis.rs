//! Preview protocol v2: append the existing DSP FFT to a PCM packet.
//! Analysis is on the preview worker, not a hardware callback.
use crate::stream::{FRAMES, PACKET_BYTES};
use rove_audio::spectrum::{Spectrum, Window};

pub const BINS: usize = FRAMES / 2 + 1;
pub const ANALYSIS_BYTES: usize = BINS * 4;

pub struct Analysis {
    fft: Spectrum,
    samples: [f32; FRAMES],
}

impl Analysis {
    pub fn new() -> Option<Self> {
        Some(Self {
            fft: Spectrum::new(FRAMES, Window::Hann)?,
            samples: [0.0; FRAMES],
        })
    }

    /// Left-channel audio amplitude, no DC removal or loudness weighting.
    /// CV-only cartridges have silent stereo channels and thus zero spectrum.
    pub fn encode(
        &mut self,
        pcm: &[u8; PACKET_BYTES],
        output: &mut [u8; ANALYSIS_BYTES],
    ) -> Option<()> {
        for (sample, frame) in self.samples.iter_mut().zip(pcm[4..].as_chunks::<12>().0) {
            *sample = f32::from_le_bytes(frame[..4].try_into().ok()?);
        }
        let bins = self.fft.analyze(&self.samples)?;
        for (bytes, &value) in output.as_chunks_mut::<4>().0.iter_mut().zip(bins) {
            *bytes = (value as f32).to_le_bytes();
        }
        Some(())
    }
}
