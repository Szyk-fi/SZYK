//! Offline execution of a bounded DSP draft; no installed store is touched.
use rove_audio::{
    output::OutputProtection,
    program::{Program, MAX_BYTES},
    reference_render::StereoRender,
};
use rove_sdk::{Processor, TARGET};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

pub const USAGE: &str = "dsp <check SOURCE.rovedsp | audition SOURCE.rovedsp OUTPUT.wav>";

pub fn run(args: &[String]) -> Result<(), String> {
    let (source, output) = match args {
        [cmd, source] if cmd == "check" => (source, None),
        [cmd, source, output] if cmd == "audition" => (source, Some(output)),
        _ => return Err(USAGE.to_owned()),
    };
    if !fs::symlink_metadata(source)
        .map_err(|e| e.to_string())?
        .file_type()
        .is_file()
    {
        return Err("not a regular DSP source".into());
    }
    let mut bytes = Vec::new();
    File::open(source)
        .map_err(|e| e.to_string())?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > MAX_BYTES {
        return Err("DSP source too large".into());
    }
    let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
    let program = Program::decode(text).map_err(|e| format!("{e:?}"))?;
    let mut machine = program.instantiate();
    machine.prepare(TARGET).map_err(|e| format!("{e:?}"))?;
    let mut protection = OutputProtection::new(0.95).ok_or("protection")?;
    protection.prepare(TARGET).map_err(|e| format!("{e:?}"))?;
    let mut left = vec![0.0; TARGET.sample_rate as usize];
    let mut right = left.clone();
    for (i, (l, r)) in left.iter_mut().zip(&mut right).enumerate() {
        let phase = std::f64::consts::TAU * 440.0 * i as f64 / f64::from(TARGET.sample_rate);
        *l = (phase.sin() * 0.25) as f32;
        *r = (phase.cos() * 0.25) as f32;
    }
    for (l, r) in left
        .chunks_mut(TARGET.max_frames)
        .zip(right.chunks_mut(TARGET.max_frames))
    {
        machine.process(l, r);
        protection.process(l, r);
    }
    let rendered = StereoRender::from_channels(TARGET.sample_rate, left, right)
        .map_err(|e| format!("{e:?}"))?;
    if let Some(output) = output {
        if Path::new(output).extension().and_then(|s| s.to_str()) != Some("wav") {
            return Err("expected .wav destination".into());
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(output)
            .map_err(|e| e.to_string())?;
        rendered
            .write_wav(&mut file)
            .and_then(|()| file.flush())
            .map_err(|e| e.to_string())?;
    }
    let metrics = rendered.metrics();
    println!(
        "tested {} instructions {} frames peak {} rms {}",
        program.instruction_count(),
        rendered.channels().0.len(),
        metrics.peak,
        metrics.rms
    );
    Ok(())
}
