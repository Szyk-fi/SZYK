//! Optional control-plane MIDI translation, not a platform MIDI dispatcher.
//! Caller must apply actions, handle channels, edges, transport and persistence.
use rove_audio::afterimage::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Message {
    Parameter { id: u32, value: f32 },
    PhraseCommand(u8),
    CopyPreset,
    SavePreset,
    Tap,
    Scene { scene: u8, variant: u8 },
    UserSlot(u8),
}

fn parameter(id: usize, value: f32) -> Message {
    Message::Parameter {
        id: id as u32,
        value,
    }
}

fn linear(id: usize, value: u8) -> Message {
    let (min, max, _) = BOUNDS[id];
    parameter(id, min + (max - min) * f32::from(value) / 127.0)
}

fn toggle(id: usize, value: u8) -> Message {
    parameter(id, if value >= 64 { 1.0 } else { 0.0 })
}

/// Translate the documented external-controller mapping. The pedal's 8x
/// stepped loop code is saturated to the documented 4x playback ceiling.
pub fn cc(number: u8, value: u8) -> Option<Message> {
    if value > 127 {
        return None;
    }
    Some(match number {
        5 if value <= 5 => parameter(DIVISION, f32::from(value)),
        6 => linear(ACTIVITY, value),
        7 => parameter(SHAPE, f32::from(value / 32) / 3.0),
        8 => linear(FILTER, value),
        9 => linear(MIX, value),
        10 => linear(BPM, value),
        11 => linear(REPEATS, value),
        12 => linear(SPACE, value),
        13 => linear(LOOP_LEVEL, value),
        14 => linear(MOD_RATE, value),
        15 => linear(RESONANCE, value),
        16 => linear(EFFECT_LEVEL, value),
        17 => linear(LOOP_SPEED, value),
        18 if value <= 5 => parameter(STEPPED_SPEED, f32::from(value.min(4))),
        19 => linear(MOD_DEPTH, value),
        20 => parameter(ROOM, f32::from(value / 32)),
        21 => linear(LOOP_FADE, value),
        22 => toggle(LOOP_ENABLE, value),
        23 => toggle(LOOP_REVERSE, value),
        24 => toggle(LOOP_PRE, value),
        25 => toggle(LOOP_ONLY, value),
        26 => toggle(LOOP_BURST, value),
        27 => toggle(QUANTIZE, value),
        28 => Message::PhraseCommand(1),
        29 => Message::PhraseCommand(2),
        30 => Message::PhraseCommand(3),
        31 => Message::PhraseCommand(4),
        34 => Message::PhraseCommand(6),
        35 => Message::PhraseCommand(5),
        45 => Message::CopyPreset,
        46 => Message::SavePreset,
        47 => toggle(REVERSE, value),
        48 => toggle(HOLD, value),
        93 => Message::Tap,
        102 => parameter(BYPASS, if value >= 64 { 0.0 } else { 1.0 }),
        _ => return None,
    })
}

/// Program numbers as printed in the reference manual (one-based).
/// A physical MIDI wire uses zero-based data bytes; the host converts once.
pub fn program(number: u8) -> Option<Message> {
    if (1..=44).contains(&number) {
        let n = number - 1;
        let scene = [8, 7, 6, 2, 1, 0, 3, 4, 5, 9, 10][usize::from(n / 4)];
        return Some(Message::Scene {
            scene,
            variant: n % 4,
        });
    }
    (45..=60)
        .contains(&number)
        .then(|| Message::UserSlot(number - 45))
}
