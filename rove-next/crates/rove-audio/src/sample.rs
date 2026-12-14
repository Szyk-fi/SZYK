//! Validated, immutable, in-memory stereo sample data. Decode off the audio thread.
pub const MAX_SAMPLE_FRAMES: usize = 1_048_576;
pub const MAX_WAV_BYTES: usize = MAX_SAMPLE_FRAMES * 8 + 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Format,
    Unsupported,
    Capacity,
    InvalidSample,
}

pub struct Sample {
    rate: u32,
    frames: Vec<[f32; 2]>,
}

impl Sample {
    pub fn new(rate: u32, frames: Vec<[f32; 2]>) -> Result<Self, Error> {
        if !(8000..=192000).contains(&rate) || frames.is_empty() {
            return Err(Error::Format);
        }
        if frames.len() > MAX_SAMPLE_FRAMES {
            return Err(Error::Capacity);
        }
        if frames.iter().flatten().any(|v| !(-1.0..=1.0).contains(v)) {
            return Err(Error::InvalidSample);
        }
        Ok(Self { rate, frames })
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn frames(&self) -> &[[f32; 2]] {
        &self.frames
    }
}

fn u16_at(data: &[u8], offset: usize) -> Result<u16, Error> {
    Ok(u16::from_le_bytes(
        data.get(offset..offset + 2)
            .ok_or(Error::Format)?
            .try_into()
            .map_err(|_| Error::Format)?,
    ))
}

fn u32_at(data: &[u8], offset: usize) -> Result<u32, Error> {
    Ok(u32::from_le_bytes(
        data.get(offset..offset + 4)
            .ok_or(Error::Format)?
            .try_into()
            .map_err(|_| Error::Format)?,
    ))
}

fn value(bytes: &[u8], format: u16, bits: u16) -> f32 {
    match (format, bits, bytes) {
        (1, 16, [a, b]) => f32::from(i16::from_le_bytes([*a, *b])) / 32768.0,
        (1, 24, [a, b, c]) => {
            (i32::from_le_bytes([0, *a, *b, *c]) >> 8) as f32 / 8388608.0
        }
        (1, 32, [a, b, c, d]) => {
            i32::from_le_bytes([*a, *b, *c, *d]) as f32 / 2147483648.0
        }
        (3, 32, [a, b, c, d]) => f32::from_le_bytes([*a, *b, *c, *d]),
        _ => f32::NAN,
    }
}

/// RIFF little-endian PCM16/24/32 and IEEE float32, mono or stereo.
/// Unknown chunks are skipped with word padding; duplicate fmt/data rejected.
pub fn decode(bytes: &[u8]) -> Result<Sample, Error> {
    if bytes.len() > MAX_WAV_BYTES {
        return Err(Error::Capacity);
    }
    if bytes.get(..4) != Some(b"RIFF")
        || bytes.get(8..12) != Some(b"WAVE")
        || u64::from(u32_at(bytes, 4)?) + 8 != bytes.len() as u64
    {
        return Err(Error::Format);
    }
    let mut rest = bytes.get(12..).ok_or(Error::Format)?;
    let (mut fmt, mut data) = (None, None);
    while !rest.is_empty() {
        let size = u32_at(rest, 4)? as usize;
        let payload = rest.get(8..).ok_or(Error::Format)?;
        let chunk = payload.get(..size).ok_or(Error::Format)?;
        match rest.get(..4) {
            Some(b"fmt ") if fmt.is_none() => fmt = Some(chunk),
            Some(b"data") if data.is_none() => data = Some(chunk),
            Some(b"fmt " | b"data") => return Err(Error::Format),
            _ => {}
        }
        rest = payload
            .get(size.checked_add(size % 2).ok_or(Error::Format)?..)
            .ok_or(Error::Format)?;
    }
    let fmt = fmt.ok_or(Error::Format)?;
    let data = data.ok_or(Error::Format)?;
    let format = u16_at(fmt, 0)?;
    let channels = u16_at(fmt, 2)?;
    let rate = u32_at(fmt, 4)?;
    let bits = u16_at(fmt, 14)?;
    if !matches!((format, bits), (1, 16 | 24 | 32) | (3, 32))
        || !matches!(channels, 1 | 2)
        || !(8000..=192000).contains(&rate)
    {
        return Err(Error::Unsupported);
    }
    let width = usize::from(bits / 8);
    let stride = width * usize::from(channels);
    if usize::from(u16_at(fmt, 12)?) != stride
        || u32_at(fmt, 8)? != rate * stride as u32
        || data.is_empty()
        || data.len() % stride != 0
    {
        return Err(Error::Format);
    }
    if data.len() / stride > MAX_SAMPLE_FRAMES {
        return Err(Error::Capacity);
    }
    let frames = data
        .chunks_exact(stride)
        .map(|frame| {
            let l = value(&frame[..width], format, bits);
            let r = if channels == 1 {
                l
            } else {
                value(&frame[width..], format, bits)
            };
            [l, r]
        })
        .collect();
    Sample::new(rate, frames)
}
