//! Read a long audio file into a deck track, on a loader thread (never the
//! audio path). WAV now: RIFF PCM 16/24/32-bit and float32, mono or stereo,
//! any rate the deck resamples from; unknown chunks skipped.
use rove_sdk::media::{self, to_i16, Track, MAX_TRACK_FRAMES};
use std::{fs, io, path::Path};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Format,
    Unsupported,
    Capacity,
}

/// 20 minutes of 32-bit stereo at 192 kHz, plus headers: the largest file
/// worth reading.
const MAX_FILE_BYTES: u64 = MAX_TRACK_FRAMES as u64 * 4 * 8 * 2 + 65_536;

pub fn read(path: &Path) -> Result<Track, Error> {
    let meta = fs::metadata(path).map_err(Error::Io)?;
    if !meta.is_file() {
        return Err(Error::Format);
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(Error::Capacity);
    }
    decode(&fs::read(path).map_err(Error::Io)?)
}

fn u16_at(data: &[u8], at: usize) -> Result<u16, Error> {
    let b = data.get(at..at + 2).ok_or(Error::Format)?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(data: &[u8], at: usize) -> Result<u32, Error> {
    let b = data.get(at..at + 4).ok_or(Error::Format)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn sample(bytes: &[u8], format: u16) -> f32 {
    match (format, bytes) {
        (1, [a, b]) => f32::from(i16::from_le_bytes([*a, *b])) / 32768.0,
        (1, [a, b, c]) => (i32::from_le_bytes([0, *a, *b, *c]) >> 8) as f32 / 8_388_608.0,
        (1, [a, b, c, d]) => i32::from_le_bytes([*a, *b, *c, *d]) as f32 / 2_147_483_648.0,
        (3, [a, b, c, d]) => f32::from_le_bytes([*a, *b, *c, *d]),
        _ => 0.0,
    }
}

pub fn decode(bytes: &[u8]) -> Result<Track, Error> {
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err(Error::Format);
    }
    let mut rest = &bytes[12..];
    let (mut fmt, mut data) = (None, None);
    while rest.len() >= 8 {
        let size = u32_at(rest, 4)? as usize;
        let payload = &rest[8..];
        // A truncated last chunk (a file cut short while copying) is read as
        // far as it goes, as players do, rather than refused.
        let chunk = &payload[..size.min(payload.len())];
        match &rest[..4] {
            b"fmt " if fmt.is_none() => fmt = Some(chunk),
            b"data" if data.is_none() => data = Some(chunk),
            _ => {}
        }
        rest = payload.get(size.saturating_add(size % 2)..).unwrap_or(&[]);
    }
    let (fmt, data) = (fmt.ok_or(Error::Format)?, data.ok_or(Error::Format)?);
    let mut format = u16_at(fmt, 0)?;
    // WAVE_FORMAT_EXTENSIBLE: the real format is the sub-format GUID's
    // first two bytes.
    if format == 0xFFFE {
        format = u16_at(fmt, 24)?;
    }
    let channels = usize::from(u16_at(fmt, 2)?);
    let rate = u32_at(fmt, 4)?;
    let bits = u16_at(fmt, 14)?;
    if !matches!((format, bits), (1, 16 | 24 | 32) | (3, 32)) || channels == 0 || channels > 8 {
        return Err(Error::Unsupported);
    }
    let width = usize::from(bits / 8);
    let stride = width * channels;
    let frames = data.len() / stride;
    if frames == 0 {
        return Err(Error::Format);
    }
    if frames > MAX_TRACK_FRAMES {
        return Err(Error::Capacity);
    }
    let out: Box<[[i16; 2]]> = data
        .chunks_exact(stride)
        .map(|f| {
            let l = sample(&f[..width], format);
            // Mono plays on both sides; more than two channels keep the
            // first pair (front left/right).
            let r = if channels == 1 {
                l
            } else {
                sample(&f[width..2 * width], format)
            };
            [to_i16(l), to_i16(r)]
        })
        .collect();
    Track::new(rate, out).map_err(|e| match e {
        media::Error::Capacity => Error::Capacity,
        media::Error::Format => Error::Format,
    })
}
