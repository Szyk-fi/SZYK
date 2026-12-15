//! Deterministic two-second offline audition for installed cartridges.
//! Not a device callback: allocations and control-side operations are permitted.
use crate::{
    cartridge::Cartridge,
    cartridge_store::Store,
    launcher::{self, Launcher},
    registry::Registry,
};
use rove_audio::reference_render::{RenderError, StereoRender};
use rove_sdk::{midi::NoteEvent, TARGET};

pub const POINTS: usize = 250;

#[derive(Debug)]
pub enum Error {
    Launcher(launcher::Error),
    InvalidControl,
    InvalidNote,
    Render(RenderError),
}

pub struct Audition {
    pub audio: StereoRender,
    pub waveform: Vec<(f32, f32)>,
    pub signal_only: bool,
}

pub fn render(
    registry: &Registry,
    store: &Store,
    id: &str,
    release: u32,
    note: u8,
    controls: &[(&str, f32)],
) -> Result<Audition, Error> {
    let package = store
        .get(registry, id, release)
        .map_err(|error| Error::Launcher(launcher::Error::Store(error)))?;
    render_package(registry, &package, note, controls)
}

/// A fresh, in-memory audition of a candidate package. No store is accessed.
pub fn render_package(
    registry: &Registry,
    package: &Cartridge,
    note: u8,
    controls: &[(&str, f32)],
) -> Result<Audition, Error> {
    if note >= 128 {
        return Err(Error::InvalidNote);
    }
    let mut host = Launcher::new(TARGET);
    let instance = host
        .launch_package(registry, package.clone())
        .map_err(Error::Launcher)?;
    let state = host.state(instance).ok_or(Error::InvalidControl)?;
    let descriptor = state.descriptor();
    let ports = state.signal_ports();
    let signal_only = ports.is_some();
    let gate = ports
        .and_then(|p| {
            p.inputs
                .iter()
                .find(|p| p.kind == rove_sdk::signal::Kind::Gate)
        })
        .map(|p| p.id);
    let output = ports.and_then(|p| p.outputs.first()).map(|p| p.id);
    let mut seen = std::collections::BTreeSet::new();
    for &(key, normalized) in controls {
        if !seen.insert(key) || !(0.0..=1.0).contains(&normalized) {
            return Err(Error::InvalidControl);
        }
        let p = descriptor
            .control(key)
            .ok_or(Error::InvalidControl)?
            .parameter;
        let value = p
            .from_normalized(normalized)
            .map_err(|_| Error::InvalidControl)?;
        host.set_control(registry, instance, key, value)
            .map_err(Error::Launcher)?;
    }
    // Settle live parameter ramps before starting the deterministic fixture.
    let (mut warm_l, mut warm_r) = ([0.0; TARGET.max_frames], [0.0; TARGET.max_frames]);
    for _ in 0..4 {
        host.process(&mut warm_l, &mut warm_r)
            .map_err(Error::Launcher)?;
    }
    let rate = TARGET.sample_rate as usize;
    let frames = rate * 2;
    let held = rate / 2;
    let mut left = vec![0.0; frames];
    let mut right = left.clone();
    let mut signal = if signal_only {
        vec![0.0; frames]
    } else {
        Vec::new()
    };
    if descriptor.note_input {
        host.note(NoteEvent::On {
            channel: 0,
            key: note,
            velocity: 110,
        })
        .map_err(Error::Launcher)?;
    } else if let Some(gate) = gate {
        host.signal_input(gate, 1.0).map_err(Error::Launcher)?;
    }
    let hz = 440.0 * 2.0_f64.powf((f64::from(note) - 69.0) / 12.0);
    let mut start = 0;
    while start < frames {
        if start == held {
            if descriptor.note_input {
                host.note(NoteEvent::Off {
                    channel: 0,
                    key: note,
                })
                .map_err(Error::Launcher)?;
            } else if let Some(gate) = gate {
                host.signal_input(gate, 0.0).map_err(Error::Launcher)?;
            }
        }
        let boundary = if start < held { held } else { frames };
        // Observe signal output every sample; audio-only previews use block processing.
        let block = if signal_only { 1 } else { TARGET.max_frames };
        let end = (start + block).min(boundary);
        if descriptor.audio_input {
            for (i, (l, r)) in left[start..end]
                .iter_mut()
                .zip(&mut right[start..end])
                .enumerate()
            {
                let t = (start + i) as f64 / rate as f64;
                let duration = 0.125;
                if t < duration {
                    let envelope = (t / 0.005).min(1.0) * ((duration - t) / 0.005).min(1.0);
                    *l = (0.25 * envelope * (core::f64::consts::TAU * hz * t).sin()) as f32;
                    *r = *l;
                }
            }
        }
        host.process(&mut left[start..end], &mut right[start..end])
            .map_err(Error::Launcher)?;
        if let Some(output) = output {
            signal[start] = host.signal_output(output).map_err(Error::Launcher)?;
        }
        start = end;
    }
    let waveform = summarize(if signal_only { &signal } else { &left });
    let audio =
        StereoRender::from_channels(TARGET.sample_rate, left, right).map_err(Error::Render)?;
    Ok(Audition {
        audio,
        waveform,
        signal_only,
    })
}

fn summarize(samples: &[f32]) -> Vec<(f32, f32)> {
    samples
        .chunks(samples.len().div_ceil(POINTS).max(1))
        .map(|chunk| {
            let min = chunk.iter().copied().fold(f32::INFINITY, f32::min);
            let max = chunk.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            (min, max)
        })
        .collect()
}
