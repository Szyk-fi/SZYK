//! Offline FM patch inspection, single-voice export and WAV audition.
//! Includes create-only tested cartridge export from a validated voice.
use rove_audio::{
    fm_instrument::{sysex, FmInstrument, FmPatch, BANK_BYTES},
    output::OutputProtection,
    reference_render::StereoRender,
};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

mod library;
pub const USAGE: &str = "fm <list INPUT.syx | extract INPUT.syx INDEX OUTPUT.syx | audition INPUT.syx INDEX NOTE OUTPUT.wav | cartridge INPUT.syx INDEX ID OUTPUT.roveapp | library ... | factory ... | edit ...>";

fn load(path: &str) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path).map_err(error)?;
    if !meta.file_type().is_file() || meta.len() > BANK_BYTES as u64 {
        return Err("invalid or oversized SysEx file".into());
    }
    let mut data = Vec::new();
    File::open(path)
        .map_err(error)?
        .take(BANK_BYTES as u64 + 1)
        .read_to_end(&mut data)
        .map_err(error)?;
    Ok(data)
}

fn error(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}

fn patch(input: &str, index: &str) -> Result<FmPatch, String> {
    let data = load(input)?;
    let library = sysex::Library::parse(&data).map_err(error)?;
    let index = index.parse::<usize>().map_err(error)?;
    library
        .voice(index)
        .ok_or("voice index out of range".into())
}

fn output(path: &str, extension: &str) -> Result<File, String> {
    if Path::new(path).extension().and_then(|s| s.to_str()) != Some(extension) {
        return Err(format!("expected .{extension} destination"));
    }
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(error)
}

fn audition(patch: FmPatch, note: u8, path: &str) -> Result<(), String> {
    let mut synth = FmInstrument::new(patch, 0.8).ok_or("invalid gain")?;
    synth.prepare(TARGET).map_err(error)?;
    if !synth.note(NoteEvent::On {
        channel: 0,
        key: note,
        velocity: 100,
    }) {
        return Err("invalid note".into());
    }
    let mut guard = OutputProtection::new(0.95).ok_or("output protection")?;
    guard.prepare(TARGET).map_err(error)?;
    let mut left = vec![0.0; TARGET.sample_rate as usize * 3];
    let mut right = left.clone();
    for (index, (l, r)) in left
        .chunks_mut(TARGET.max_frames)
        .zip(right.chunks_mut(TARGET.max_frames))
        .enumerate()
    {
        if index == 375 {
            synth.note(NoteEvent::Off {
                channel: 0,
                key: note,
            });
        }
        synth.process(l, r);
        guard.process(l, r);
    }
    let render = StereoRender::from_channels(TARGET.sample_rate, left, right).map_err(error)?;
    let mut file = output(path, "wav")?;
    render
        .write_wav(&mut file)
        .and_then(|()| file.flush())
        .map_err(error)?;
    println!(
        "audition {} frames peak {}",
        render.channels().0.len(),
        render.metrics().peak
    );
    Ok(())
}

fn export_cartridge(voice: &FmPatch, id: &str, path: &str) -> Result<(), String> {
    let source = rove_runtime::fm_app::source_for_patch(id, voice)
        .ok_or("invalid cartridge identity or patch")?;
    let registry = rove_runtime::builtins::registry().map_err(error)?;
    let report =
        rove_runtime::author::export(&registry, &source, Path::new(path)).map_err(error)?;
    println!("tested {} frames peak {}", report.frames, report.peak);
    Ok(())
}

pub fn run(args: &[String]) -> Result<(), String> {
    match args {
        [cmd, input] if cmd == "list" => {
            let data = load(input)?;
            let library = sysex::Library::parse(&data).map_err(error)?;
            for index in 0..library.count() {
                let voice = library.voice(index).ok_or("invalid voice")?;
                let name: String = voice
                    .name()
                    .ok_or("invalid name")?
                    .iter()
                    .map(|&b| {
                        if (32..=126).contains(&b) {
                            char::from(b)
                        } else {
                            '?'
                        }
                    })
                    .collect();
                println!("voice\t{index}\t{}", name.trim_end());
            }
        }
        [cmd, input, index, path] if cmd == "extract" => {
            let voice = patch(input, index)?;
            let bytes = sysex::encode_single(&voice, 0).map_err(error)?;
            let mut file = output(path, "syx")?;
            file.write_all(&bytes)
                .and_then(|()| file.flush())
                .map_err(error)?;
        }
        [cmd, input, index, note, path] if cmd == "audition" => {
            audition(patch(input, index)?, note.parse().map_err(error)?, path)?;
        }
        [cmd, input, index, id, path] if cmd == "cartridge" => {
            let voice = patch(input, index)?;
            export_cartridge(&voice, id, path)?;
        }
        [cmd, rest @ ..] if matches!(cmd.as_str(), "library" | "factory" | "edit") => {
            library::run(cmd, rest)?;
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
