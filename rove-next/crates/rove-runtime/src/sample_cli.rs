//! Explicit offline sample inspection and audition. No live store writes.
use rove_audio::{
    output::OutputProtection,
    reference_render::StereoRender,
    sample::{self, Sample, MAX_WAV_BYTES},
    sample_player::{SamplePlayer, Zone},
};
use rove_sdk::{midi::NoteEvent, Processor, TARGET};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

pub const USAGE: &str = "sample <inspect INPUT.wav | audition INPUT.wav ROOT NOTE OUTPUT.wav>";

fn load(path: &str) -> Result<Sample, String> {
    let metadata = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !metadata.file_type().is_file() || metadata.len() > MAX_WAV_BYTES as u64 {
        return Err("invalid or oversized sample file".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|e| e.to_string())?
        .take(MAX_WAV_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    sample::decode(&bytes).map_err(|e| format!("{e:?}"))
}

pub fn run(args: &[String]) -> Result<(), String> {
    match args {
        [cmd, input] if cmd == "inspect" => {
            let sample = load(input)?;
            println!("sample {} {} stereo", sample.rate(), sample.frames().len());
        }
        [cmd, input, root, note, output] if cmd == "audition" => {
            let root: u8 = root.parse().map_err(|_| "invalid root")?;
            let key: u8 = note.parse().map_err(|_| "invalid note")?;
            if root > 127
                || key > 127
                || Path::new(output).extension().and_then(|s| s.to_str()) != Some("wav")
            {
                return Err("invalid root, note or destination".into());
            }
            let sample = load(input)?;
            let mut player =
                SamplePlayer::new(vec![sample], vec![Zone::full(0, root)]).ok_or("invalid bank")?;
            player.prepare(TARGET).map_err(|e| format!("{e:?}"))?;
            if !player.note(NoteEvent::On {
                channel: 0,
                key,
                velocity: 127,
            }) {
                return Err("note rejected".into());
            }
            let mut protection = OutputProtection::new(0.95).ok_or("protection")?;
            protection.prepare(TARGET).map_err(|e| format!("{e:?}"))?;
            let mut left = vec![0.0; TARGET.sample_rate as usize * 2];
            let mut right = left.clone();
            for (index, (l, r)) in left
                .chunks_mut(TARGET.max_frames)
                .zip(right.chunks_mut(TARGET.max_frames))
                .enumerate()
            {
                if index == 375 {
                    player.note(NoteEvent::Off { channel: 0, key });
                }
                player.process(l, r);
                protection.process(l, r);
            }
            let render = StereoRender::from_channels(TARGET.sample_rate, left, right)
                .map_err(|e| format!("{e:?}"))?;
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(output)
                .map_err(|e| e.to_string())?;
            render
                .write_wav(&mut file)
                .and_then(|()| file.flush())
                .map_err(|e| e.to_string())?;
            println!(
                "audition {} frames peak {}",
                render.channels().0.len(),
                render.metrics().peak
            );
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
