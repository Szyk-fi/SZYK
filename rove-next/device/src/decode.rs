//! Read any music file a DJ might have into a deck track, on the loader
//! thread. WAV goes through the core reader (rove-runtime track_file, which
//! the tests pin bit for bit); everything else, or a WAV that reader
//! refuses, goes through Symphonia.
use rove_runtime::track_file;
use rove_sdk::media::{self, to_i16, Track, MAX_TRACK_FRAMES};
use std::{fs::File, path::Path};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{DecoderOptions, CODEC_TYPE_NULL},
    errors::Error as Fail,
    formats::FormatOptions,
    io::MediaSourceStream,
    meta::MetadataOptions,
    probe::Hint,
};

/// File types the library lists.
pub const EXTENSIONS: [&str; 10] = [
    "wav", "wave", "mp3", "m4a", "aac", "mp4", "flac", "aif", "aiff", "ogg",
];

pub fn playable(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn read(path: &Path) -> Result<Track, String> {
    let wav = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("wav") || e.eq_ignore_ascii_case("wave"));
    if wav {
        if let Ok(track) = track_file::read(path) {
            return Ok(track);
        }
    }
    symphonia_read(path)
}

fn symphonia_read(path: &Path) -> Result<Track, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("not a known audio file ({e})"))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("no audio in the file")?;
    let id = track.id;
    let mut rate = track.codec_params.sample_rate.unwrap_or(0);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("codec not supported ({e})"))?;
    let mut frames: Vec<[i16; 2]> = Vec::new();
    let mut scratch: Option<SampleBuffer<f32>> = None;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Fail::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(Fail::ResetRequired) => break,
            Err(e) => return Err(e.to_string()),
        };
        if packet.track_id() != id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            // A damaged frame is skipped, as players do; the rest still plays.
            Err(Fail::DecodeError(_)) => continue,
            Err(e) => return Err(e.to_string()),
        };
        let spec = *decoded.spec();
        rate = spec.rate;
        let channels = spec.channels.count().max(1);
        let need = decoded.capacity() as u64;
        let buf = match &mut scratch {
            Some(b) if b.capacity() as u64 >= need * channels as u64 => b,
            _ => scratch.insert(SampleBuffer::new(need, spec)),
        };
        buf.copy_interleaved_ref(decoded);
        // Mono plays on both sides; more channels keep the front pair.
        frames.extend(buf.samples().chunks_exact(channels).map(|f| {
            let l = f[0];
            let r = if channels == 1 { l } else { f[1] };
            [to_i16(l), to_i16(r)]
        }));
        if frames.len() > MAX_TRACK_FRAMES {
            return Err("longer than 20 minutes".into());
        }
    }
    if frames.is_empty() {
        return Err("no audio decoded".into());
    }
    Track::new(rate, frames.into_boxed_slice()).map_err(|e| match e {
        media::Error::Capacity => "longer than 20 minutes".to_string(),
        media::Error::Format => "unsupported sample rate".to_string(),
    })
}
