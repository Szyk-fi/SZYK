//! Device output. The callback only copies finished frames out of the ring.
use crate::{worker::DeviceCounters, SAMPLE_RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{atomic::Ordering, Arc};

pub struct Output {
    _stream: cpal::Stream,
    pub device: String,
    pub channels: u16,
}

/// Open the default output at the fixed 48 kHz engine rate. There is no
/// resampler: a device that cannot run at 48 kHz is reported, not silently
/// pitch-shifted.
pub fn open(
    mut ring: rtrb::Consumer<f32>,
    counters: Arc<DeviceCounters>,
) -> Result<Output, String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or("no default audio output device")?;
    let name = device.name().unwrap_or_else(|_| "unknown".into());
    let config = device
        .supported_output_configs()
        .map_err(|e| format!("{name}: {e}"))?
        .filter(|c| c.sample_format() == cpal::SampleFormat::F32 && c.channels() >= 2)
        .find(|c| c.min_sample_rate().0 <= SAMPLE_RATE && SAMPLE_RATE <= c.max_sample_rate().0)
        .ok_or_else(|| format!("{name} has no 32-bit float output at {SAMPLE_RATE} Hz"))?
        .with_sample_rate(cpal::SampleRate(SAMPLE_RATE));
    let channels = config.channels();
    let width = usize::from(channels);
    // Ask for one engine block per callback when the device allows it.
    let block = crate::BLOCK as u32;
    let fixed = matches!(config.buffer_size(),
        cpal::SupportedBufferSize::Range { min, max } if *min <= block && block <= *max);
    let mut stream_config: cpal::StreamConfig = config.into();
    if fixed {
        stream_config.buffer_size = cpal::BufferSize::Fixed(block);
    }
    let callback_counters = Arc::clone(&counters);
    let callback = move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
        let mut starved = false;
        for frame in out.chunks_mut(width) {
            let (l, r) = if ring.slots() >= 2 {
                match (ring.pop(), ring.pop()) {
                    (Ok(l), Ok(r)) => (l, r),
                    _ => (0.0, 0.0),
                }
            } else {
                starved = true;
                (0.0, 0.0)
            };
            // Stereo engine onto the first two device channels; the rest
            // (e.g. outputs 3-6 on an interface) stay silent for now.
            for (i, sample) in frame.iter_mut().enumerate() {
                *sample = match i {
                    0 => l,
                    1 => r,
                    _ => 0.0,
                };
            }
        }
        if starved {
            callback_counters.underruns.fetch_add(1, Ordering::Relaxed);
        }
    };
    let error_counters = Arc::clone(&counters);
    let on_error = move |_: cpal::StreamError| {
        error_counters.running.store(false, Ordering::Relaxed);
    };
    let stream = device
        .build_output_stream(&stream_config, callback, on_error, None)
        .map_err(|e| format!("{name}: {e}"))?;
    stream.play().map_err(|e| format!("{name}: {e}"))?;
    counters.running.store(true, Ordering::Relaxed);
    Ok(Output {
        _stream: stream,
        device: name,
        channels,
    })
}
