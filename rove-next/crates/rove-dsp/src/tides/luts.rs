//! Checked table access to pinned Tides 2 resources. All samples retain
//! their original integer or IEEE754 representation.
mod bipolar;
mod unipolar;
mod wave0;
mod wave1;
mod wave2;
mod wave3;

fn wave(row: usize, index: usize) -> Option<f32> {
    if row >= 12 || index > 1024 {
        return None;
    }
    let bytes = match row / 3 {
        0 => wave0::DATA,
        1 => wave1::DATA,
        2 => wave2::DATA,
        3 => wave3::DATA,
        _ => return None,
    };
    let offset = ((row % 3) * 1025 + index) * 2;
    let [a, b]: [u8; 2] = bytes.get(offset..offset + 2)?.try_into().ok()?;
    Some(f32::from(i16::from_le_bytes([a, b])) / 32768.0)
}

pub fn shape(phase: f32, row: f32) -> Option<f32> {
    if !(0.0..=1.0).contains(&phase) || !(0.0..11.0).contains(&row) {
        return None;
    }
    let position = phase * 1024.0;
    let index = position as usize & 1023;
    let t = position - (position as u32) as f32;
    let a = row as usize;
    let blend = row - a as f32;
    let x = wave(a, index)?;
    let y = wave(a, index + 1)?;
    let z = wave(a + 1, index)?;
    let w = wave(a + 1, index + 1)?;
    let first = x + (y - x) * t;
    let second = z + (w - z) * t;
    Some(first + (second - first) * blend)
}

fn interpolate(bytes: &[u8], position: f32) -> Option<f32> {
    if !(0.0..=1.0).contains(&position) {
        return None;
    }
    let position = position * 1024.0;
    let index = position as usize;
    let sample = |i: usize| {
        let start = i * 4;
        let bytes: [u8; 4] = bytes.get(start..start + 4)?.try_into().ok()?;
        Some(f32::from_le_bytes(bytes))
    };
    let a = sample(index)?;
    let b = sample(index + 1)?;
    Some(a + (b - a) * (position - index as f32))
}

pub fn fold(value: f32, amount: f32, looping: bool) -> Option<f32> {
    if !(0.0..=1.0).contains(&value) || !(0.0..=1.0).contains(&amount) {
        return None;
    }
    if looping {
        let bipolar = 2.0 * value - 1.0;
        let folded = interpolate(bipolar::DATA, 0.5 + bipolar * (0.03 + 0.46 * amount))?;
        Some(bipolar + (folded - bipolar) * amount)
    } else {
        let folded = interpolate(unipolar::DATA, value * amount)?;
        Some(value + (folded - value) * amount)
    }
}
