//! Offline height-map editor. PGM P5 provides a portable grayscale import.
use crate::wave_asset::Kind;

pub const SIZE: usize = 64;
const PIXELS: usize = SIZE * SIZE;
const MAX_INPUT: usize = 2048 * 2048;

pub struct Editor {
    pcm: [u8; PIXELS],
}

impl Default for Editor {
    fn default() -> Self {
        Self { pcm: [0; PIXELS] }
    }
}

fn quantize(value: f32) -> u8 {
    (value.clamp(-1.0, 127.0 / 128.0) * 128.0).round() as i8 as u8
}

fn token<'a>(bytes: &mut &'a [u8]) -> Option<&'a [u8]> {
    loop {
        while bytes.first().is_some_and(u8::is_ascii_whitespace) {
            *bytes = bytes.get(1..)?;
        }
        if bytes.first() != Some(&b'#') {
            break;
        }
        let end = bytes.iter().position(|&b| b == b'\n')?;
        *bytes = bytes.get(end + 1..)?;
    }
    let end = bytes.iter().position(|b| b.is_ascii_whitespace())?;
    if end == 0 || end > 16 {
        return None;
    }
    let result = bytes.get(..end)?;
    *bytes = bytes.get(end..)?;
    Some(result)
}

impl Editor {
    pub fn from_asset(text: &str) -> Option<Self> {
        Some(Self {
            pcm: Kind::Terrain.decode(text)?.try_into().ok()?,
        })
    }

    pub fn asset(&self) -> Option<String> {
        Kind::Terrain.encode(&self.pcm)
    }

    pub fn height(&self, x: usize, y: usize) -> Option<f32> {
        let row = self.pcm.as_chunks::<SIZE>().0.get(y)?;
        Some(f32::from(*row.get(x)? as i8) / 128.0)
    }

    pub fn set_height(&mut self, x: usize, y: usize, height: f32) -> Option<()> {
        if !(-1.0..=1.0).contains(&height) {
            return None;
        }
        let row = self.pcm.as_chunks_mut::<SIZE>().0.get_mut(y)?;
        *row.get_mut(x)? = quantize(height);
        Some(())
    }

    /// Map an 8-bit grayscale image onto the entire terrain using bilinear
    /// interpolation; black is -1, white is +127/128.
    pub fn from_grayscale(width: usize, height: usize, pixels: &[u8]) -> Option<Self> {
        if width == 0
            || height == 0
            || width > 2048
            || height > 2048
            || width.checked_mul(height)? != pixels.len()
        {
            return None;
        }
        let mut editor = Self::default();
        for (index, dst) in editor.pcm.iter_mut().enumerate() {
            let x = (index % SIZE) * (width - 1);
            let y = (index / SIZE) * (height - 1);
            let (a, b) = (x / (SIZE - 1), y / (SIZE - 1));
            let (c, d) = ((a + 1).min(width - 1), (b + 1).min(height - 1));
            let (fx, fy) = (
                (x % (SIZE - 1)) as f32 / (SIZE - 1) as f32,
                (y % (SIZE - 1)) as f32 / (SIZE - 1) as f32,
            );
            let sample = |x, y| f32::from(pixels[y * width + x]);
            let top = sample(a, b) + (sample(c, b) - sample(a, b)) * fx;
            let bottom = sample(a, d) + (sample(c, d) - sample(a, d)) * fx;
            *dst = (top + (bottom - top) * fy - 128.0).round() as i8 as u8;
        }
        Some(editor)
    }

    /// Strict single binary PGM image, maxval 255. No arbitrary image decoder.
    pub fn from_pgm(mut bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_INPUT + 4096 || token(&mut bytes)? != b"P5" {
            return None;
        }
        let parse = |s: &[u8]| std::str::from_utf8(s).ok()?.parse::<usize>().ok();
        let width = parse(token(&mut bytes)?)?;
        let height = parse(token(&mut bytes)?)?;
        if parse(token(&mut bytes)?)? != 255 {
            return None;
        }
        let pixels = if bytes.starts_with(b"\r\n") {
            bytes.get(2..)?
        } else {
            bytes.get(1..)?
        };
        Self::from_grayscale(width, height, pixels)
    }

    pub fn to_pgm(&self) -> Vec<u8> {
        let mut data = b"P5\n64 64\n255\n".to_vec();
        data.extend(self.pcm.iter().map(|&v| (i16::from(v as i8) + 128) as u8));
        data
    }

    /// Radial brush with a linear falloff and bounded strength.
    pub fn brush(&mut self, x: usize, y: usize, radius: usize, delta: f32) -> Option<()> {
        if x >= SIZE || y >= SIZE || !(1..=SIZE).contains(&radius) || !(-1.0..=1.0).contains(&delta)
        {
            return None;
        }
        for (i, dst) in self.pcm.iter_mut().enumerate() {
            let dx = (i % SIZE).abs_diff(x) as f32;
            let dy = (i / SIZE).abs_diff(y) as f32;
            let distance = (dx * dx + dy * dy).sqrt();
            let weight = (1.0 - distance / radius as f32).max(0.0);
            *dst = quantize(f32::from(*dst as i8) / 128.0 + weight * delta);
        }
        Some(())
    }

    /// One simultaneous 3x3 box-filter pass, with clamped edges.
    pub fn smooth(&mut self) {
        let old = self.pcm;
        for (i, dst) in self.pcm.iter_mut().enumerate() {
            let (x, y) = (i % SIZE, i / SIZE);
            let mut sum = 0.0;
            for dy in [y.saturating_sub(1), y, (y + 1).min(SIZE - 1)] {
                for dx in [x.saturating_sub(1), x, (x + 1).min(SIZE - 1)] {
                    sum += f32::from(old[dy * SIZE + dx] as i8);
                }
            }
            *dst = quantize(sum / (9.0 * 128.0));
        }
    }
}
