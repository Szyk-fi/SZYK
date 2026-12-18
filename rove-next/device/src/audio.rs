//! Device output. The callback only copies finished frames out of the ring.
use crate::{worker::DeviceCounters, SAMPLE_RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{atomic::Ordering, Arc};

pub struct Output {
    _stream: cpal::Stream,
    pub device: String,
    pub channels: u16,
}

/// Names of the audio devices that can play (`output`) or record.
pub fn device_names(output: bool) -> Vec<String> {
    let host = cpal::default_host();
    let devices = if output {
        host.output_devices()
    } else {
        host.input_devices()
    };
    let mut names: Vec<String> = devices
        .map(|d| d.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default();
    names.dedup();
    names
}

/// The device called `name`, or the system default when `name` is empty.
fn find(output: bool, name: &str) -> Result<cpal::Device, String> {
    let host = cpal::default_host();
    if name.is_empty() {
        let device = if output {
            host.default_output_device()
        } else {
            host.default_input_device()
        };
        return device.ok_or_else(|| {
            format!(
                "no default audio {} device",
                if output { "output" } else { "input" }
            )
        });
    }
    let mut devices = if output {
        host.output_devices()
    } else {
        host.input_devices()
    }
    .map_err(|e| e.to_string())?;
    devices
        .find(|d| d.name().is_ok_and(|n| n == name))
        .ok_or_else(|| format!("{name} is not connected"))
}

/// Open an output (`name`, or the default when empty) at the fixed 48 kHz
/// engine rate. There is no resampler: a device that cannot run at 48 kHz
/// is reported, not silently pitch-shifted.
pub fn open(
    name: &str,
    mut ring: rtrb::Consumer<f32>,
    counters: Arc<DeviceCounters>,
) -> Result<Output, String> {
    let device = find(true, name)?;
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

/// Which input channels feed the apps, counted from 1 as printed on an
/// interface: one channel (a guitar or mic, sent to both sides) or a pair.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InputChannels {
    Mono(u16),
    Pair(u16),
}

impl InputChannels {
    /// "1" or "1-2" (or "3-4"...).
    pub fn parse(text: &str) -> Option<Self> {
        match text.split_once('-') {
            Some((a, b)) => {
                let (a, b): (u16, u16) = (a.parse().ok()?, b.parse().ok()?);
                (a >= 1 && b == a + 1).then_some(Self::Pair(a))
            }
            None => text.parse().ok().filter(|c| *c >= 1).map(Self::Mono),
        }
    }

    fn highest(self) -> u16 {
        match self {
            Self::Mono(c) => c,
            Self::Pair(c) => c + 1,
        }
    }
}

pub struct Input {
    _stream: cpal::Stream,
    pub device: String,
}

/// Open an input (`name`, or the default when empty) at 48 kHz and push
/// stereo frames into `ring`. The callback never blocks: when the ring is
/// full the frame is dropped and counted.
pub fn open_input(
    name: &str,
    mut ring: rtrb::Producer<f32>,
    channels: InputChannels,
    counters: Arc<DeviceCounters>,
) -> Result<Input, String> {
    let device = find(false, name)?;
    let name = device.name().unwrap_or_else(|_| "unknown".into());
    let config = device
        .supported_input_configs()
        .map_err(|e| format!("{name}: {e}"))?
        .filter(|c| {
            c.sample_format() == cpal::SampleFormat::F32 && c.channels() >= channels.highest()
        })
        .find(|c| c.min_sample_rate().0 <= SAMPLE_RATE && SAMPLE_RATE <= c.max_sample_rate().0)
        .ok_or_else(|| {
            format!(
                "{name} has no 32-bit float input at {SAMPLE_RATE} Hz with {} channels",
                channels.highest()
            )
        })?
        .with_sample_rate(cpal::SampleRate(SAMPLE_RATE));
    let width = usize::from(config.channels());
    let block = crate::BLOCK as u32;
    let fixed = matches!(config.buffer_size(),
        cpal::SupportedBufferSize::Range { min, max } if *min <= block && block <= *max);
    let mut stream_config: cpal::StreamConfig = config.into();
    if fixed {
        stream_config.buffer_size = cpal::BufferSize::Fixed(block);
    }
    let callback_counters = Arc::clone(&counters);
    let callback = move |data: &[f32], _: &cpal::InputCallbackInfo| {
        for frame in data.chunks(width) {
            let at = |c: u16| frame.get(usize::from(c) - 1).copied().unwrap_or(0.0);
            let (l, r) = match channels {
                InputChannels::Mono(c) => (at(c), at(c)),
                InputChannels::Pair(c) => (at(c), at(c + 1)),
            };
            if ring.slots() >= 2 {
                let _ = ring.push(l);
                let _ = ring.push(r);
            } else {
                callback_counters
                    .input_overruns
                    .fetch_add(1, Ordering::Relaxed);
            }
        }
    };
    let on_error = |_: cpal::StreamError| {};
    let stream = device
        .build_input_stream(&stream_config, callback, on_error, None)
        .map_err(|e| format!("{name}: {e}"))?;
    stream.play().map_err(|e| format!("{name}: {e}"))?;
    Ok(Input {
        _stream: stream,
        device: name,
    })
}

#[cfg(test)]
mod tests {
    use super::InputChannels;

    #[test]
    fn input_channels_read_as_printed_on_the_interface() {
        assert_eq!(InputChannels::parse("1"), Some(InputChannels::Mono(1)));
        assert_eq!(InputChannels::parse("3-4"), Some(InputChannels::Pair(3)));
        assert_eq!(InputChannels::parse("0"), None);
        assert_eq!(InputChannels::parse("1-3"), None);
        assert_eq!(InputChannels::parse("x"), None);
    }
}
