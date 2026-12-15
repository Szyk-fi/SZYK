//! Immutable source-pinned integrated wavetable data.
mod bank_0;
mod bank_1;
mod bank_10;
mod bank_11;
mod bank_2;
mod bank_3;
mod bank_4;
mod bank_5;
mod bank_6;
mod bank_7;
mod bank_8;
mod bank_9;

pub const FACTORY_WAVES: usize = 192;
pub const WAVE_SIZE: usize = 132;
static BANKS: [&[i16; 2112]; 12] = [
    &bank_0::DATA,
    &bank_1::DATA,
    &bank_2::DATA,
    &bank_3::DATA,
    &bank_4::DATA,
    &bank_5::DATA,
    &bank_6::DATA,
    &bank_7::DATA,
    &bank_8::DATA,
    &bank_9::DATA,
    &bank_10::DATA,
    &bank_11::DATA,
];

pub fn wave(index: usize) -> Option<&'static [i16]> {
    if index >= FACTORY_WAVES {
        return None;
    }
    let start = (index % 16) * WAVE_SIZE;
    BANKS.get(index / 16)?.get(start..start + WAVE_SIZE)
}

pub(super) fn read(index: usize, phase: f32) -> Option<f32> {
    if !(0.0..1.0).contains(&phase) {
        return None;
    }
    let p = phase * 128.0;
    let i = p as usize;
    let table = wave(index)?;
    let samples = [
        f32::from(*table.get(i)?),
        f32::from(*table.get(i + 1)?),
        f32::from(*table.get(i + 2)?),
        f32::from(*table.get(i + 3)?),
    ];
    crate::stmlib::hermite(samples, p - i as f32)
}
