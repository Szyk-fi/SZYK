//! Control-plane transport for the trusted shell and device adapters.
//! The wire encoder is deliberately outside the audio callback.
use crate::{
    app_host::{Error, Host},
    audio_timing::RenderTiming,
};
use rove_audio::spectrum::{Spectrum, Window};
use rove_sdk::TARGET;
use std::{fmt::Write as _, time::Instant};

pub const PCM_SAMPLES: usize = TARGET.max_frames * 2;
pub const PCM_HEX_BYTES: usize = PCM_SAMPLES * 8;

/// Render one block, encode interleaved stereo IEEE754 little-endian bytes.
/// The line protocol has an explicit version, sample rate and frame count.
pub fn pcm(host: &mut Host) -> Result<String, Error> {
    render_pcm(host, None)
}

pub fn pcm_with_meter(host: &mut Host, meter: &mut VisualMeter) -> Result<String, Error> {
    render_pcm(host, Some(meter))
}

fn render_pcm(host: &mut Host, meter: Option<&mut VisualMeter>) -> Result<String, Error> {
    let mut left = [0.0; TARGET.max_frames];
    let mut right = [0.0; TARGET.max_frames];
    let start = Instant::now();
    host.render(&mut left, &mut right)?;
    if let Some(meter) = meter {
        meter
            .timing
            .record(start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
        meter.push(&left, &right);
    }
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

const WINDOW: usize = 1024;

/// Preview control-plane analysis of the protected master mix. Never executes
/// in a device callback. Clock counts generated PCM frames, not played frames.
pub struct VisualMeter {
    fft: Spectrum,
    left: [f32; WINDOW],
    right: [f32; WINDOW],
    next: usize,
    frames: u64,
    timing: RenderTiming,
}

impl VisualMeter {
    pub fn new() -> Option<Self> {
        Some(Self {
            fft: Spectrum::new(WINDOW, Window::Hann)?,
            left: [0.0; WINDOW],
            right: [0.0; WINDOW],
            next: 0,
            frames: 0,
            timing: RenderTiming::default(),
        })
    }

    pub fn reset(&mut self) {
        self.left.fill(0.0);
        self.right.fill(0.0);
        self.next = 0;
        self.frames = 0;
        self.timing = RenderTiming::default();
    }

    pub fn timing_reply(&self) -> String {
        self.timing.reply()
    }

    fn push(&mut self, left: &[f32], right: &[f32]) {
        for (&l, &r) in left.iter().zip(right) {
            self.left[self.next] = l;
            self.right[self.next] = r;
            self.next = (self.next + 1) % WINDOW;
            self.frames = self.frames.saturating_add(1);
        }
    }

    pub fn reply(&mut self) -> Option<String> {
        let mut ordered = [0.0; WINDOW];
        ordered[..WINDOW - self.next].copy_from_slice(&self.left[self.next..]);
        ordered[WINDOW - self.next..].copy_from_slice(&self.left[..self.next]);
        let peak = self
            .left
            .iter()
            .chain(&self.right)
            .fold(0.0_f32, |p, v| p.max(v.abs()));
        let energy: f64 = self
            .left
            .iter()
            .chain(&self.right)
            .map(|&v| f64::from(v).powi(2))
            .sum();
        let rms = (energy / (2 * WINDOW) as f64).sqrt();
        let mut result = format!("telemetry {} {peak} {rms} ", self.frames);
        for &bin in self.fft.analyze(&ordered)? {
            for byte in (bin as f32).to_le_bytes() {
                let _ = write!(result, "{byte:02x}");
            }
        }
        Some(result)
    }
}
