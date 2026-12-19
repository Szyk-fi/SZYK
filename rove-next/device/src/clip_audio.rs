//! Clip audio saved with a set: every clip a recorder holds, as a 16-bit
//! stereo WAV in a folder beside the set file (`<set>.clips/`), named
//! `<module index>-<clip>.wav` by the module's place in the set file. Plain
//! WAV so clips can be taken out and used anywhere.
use crate::space::Space;
use rove_runtime::app_host::{Host, Id};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The folder a set's clips live in.
pub fn folder(store_dir: &Path, name: &str) -> PathBuf {
    crate::sets::path(store_dir, name).with_extension("clips")
}

/// Write every recorder's clips; clips saved before and gone now are
/// removed. How many clips were written.
pub fn save(host: &Host, space: &Space, folder: &Path) -> Result<usize, String> {
    if folder.exists() {
        std::fs::remove_dir_all(folder).map_err(|e| format!("old clips: {e}"))?;
    }
    let mut written = 0;
    for (i, m) in space.modules().iter().enumerate() {
        if m.app != crate::studio::RECORDER {
            continue;
        }
        for clip in 0..crate::studio::CLIPS {
            let Some(track) = host.export(m.id, clip as u32) else {
                continue;
            };
            if written == 0 {
                std::fs::create_dir_all(folder).map_err(|e| format!("clips folder: {e}"))?;
            }
            let path = folder.join(format!("{i}-{clip}.wav"));
            std::fs::write(&path, wav(&track)).map_err(|e| format!("save clip: {e}"))?;
            written += 1;
        }
    }
    Ok(written)
}

/// Give each recorder its saved clips back. `id` maps a module's index in
/// the set file to the app it became. Clips that cannot be read or do not
/// fit are skipped and named in the returned list.
pub fn load(host: &mut Host, folder: &Path, id: impl Fn(usize) -> Option<Id>) -> Vec<String> {
    let mut skipped = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder) else {
        return skipped;
    };
    for path in entries.filter_map(Result::ok).map(|e| e.path()) {
        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let Some((module, clip)) = name
            .split_once('-')
            .and_then(|(m, c)| Some((m.parse::<usize>().ok()?, c.parse::<u32>().ok()?)))
        else {
            continue;
        };
        let loaded = id(module).ok_or(()).and_then(|app| {
            let track = rove_runtime::track_file::read(&path).map_err(|_| ())?;
            host.load(app, clip, Arc::new(track)).map_err(|_| ())
        });
        if loaded.is_err() {
            skipped.push(name.to_string());
        }
    }
    skipped
}

/// A 16-bit stereo PCM WAV file.
pub fn wav(track: &rove_sdk::media::Track) -> Vec<u8> {
    let frames = track.len() as u32;
    let data = frames * 4;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&2u16.to_le_bytes()); // stereo
    out.extend_from_slice(&track.rate().to_le_bytes());
    out.extend_from_slice(&(track.rate() * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for i in 0..track.len() {
        let [l, r] = track.frame(i as isize);
        out.extend_from_slice(&to_i16(l).to_le_bytes());
        out.extend_from_slice(&to_i16(r).to_le_bytes());
    }
    out
}

/// Back to the 16-bit value the track holds (`frame` gives v / 32768).
fn to_i16(v: f32) -> i16 {
    (v * 32768.0).round().clamp(-32768.0, 32767.0) as i16
}
