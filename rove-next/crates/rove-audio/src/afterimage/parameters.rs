//! Stable local parameter IDs for the Afterimage processor.
pub const SCENE: usize = 0;
pub const COLOR: usize = 1;
pub const ACTIVITY: usize = 2;
pub const REPEATS: usize = 3;
pub const BPM: usize = 4;
pub const DIVISION: usize = 5;
pub const SHAPE: usize = 6;
pub const REVERSE: usize = 7;
pub const HOLD: usize = 8;
pub const SPREAD: usize = 9;
pub const MOD_DEPTH: usize = 10;
pub const MOD_RATE: usize = 11;
pub const FILTER: usize = 12;
pub const RESONANCE: usize = 13;
pub const SPACE: usize = 14;
pub const ROOM: usize = 15;
pub const MIX: usize = 16;
pub const LOOP_COMMAND: usize = 17;
pub const LOOP_LEVEL: usize = 18;
pub const LOOP_SPEED: usize = 19;
pub const LOOP_REVERSE: usize = 20;
pub const LOOP_PRE: usize = 21;
pub const QUANTIZE: usize = 22;
pub const LOOP_ONLY: usize = 23;
pub const BYPASS: usize = 24;
pub const TRAILS: usize = 25;

pub const EFFECT_LEVEL: usize = 26;
pub const LOOP_ENABLE: usize = 27;
pub const LOOP_FADE: usize = 28;
pub const LOOP_SHAPE: usize = 29;
pub const LOOP_BURST: usize = 30;
pub const LOOP_ORDER: usize = 31;
pub const SPEED_MODE: usize = 32;
pub const STEPPED_SPEED: usize = 33;

pub const BOUNDS: [(f32, f32, f32); 34] = [
    (0.0, 10.0, 0.0),
    (0.0, 3.0, 0.0),
    (0.0, 1.0, 0.55),
    (0.0, 1.0, 0.35),
    (40.0, 240.0, 120.0),
    (0.0, 5.0, 2.0),
    (0.0, 1.0, 0.5),
    (0.0, 1.0, 0.0),
    (0.0, 1.0, 0.0),
    (0.0, 1.0, 0.7),
    (0.0, 1.0, 0.12),
    (0.05, 8.0, 0.3),
    (0.0, 1.0, 0.85),
    (0.0, 1.0, 0.15),
    (0.0, 1.0, 0.25),
    (0.0, 3.0, 2.0),
    (0.0, 1.0, 0.5),
    (0.0, 6.0, 0.0),
    (0.0, 1.0, 0.8),
    (0.25, 4.0, 1.0),
    (0.0, 1.0, 0.0),
    (0.0, 1.0, 0.0),
    (0.0, 1.0, 0.0),
    (0.0, 1.0, 0.0),
    (0.0, 1.0, 0.0),
    (0.0, 1.0, 1.0),
    (0.0, 2.0, 1.0),
    (0.0, 1.0, 0.0),
    (0.005, 1.0, 0.01),
    (0.0, 2.0, 0.0),
    (0.0, 1.0, 0.0),
    (0.0, 1.0, 0.0),
    (0.0, 1.0, 0.0),
    (0.0, 4.0, 2.0),
];

pub type Values = [f32; BOUNDS.len()];

pub fn defaults() -> Values {
    BOUNDS.map(|(_, _, default)| default)
}

pub const fn smoothing_ms(id: usize) -> f32 {
    if matches!(
        id,
        MIX | LOOP_LEVEL | FILTER | RESONANCE | REPEATS | SPACE | EFFECT_LEVEL
    ) {
        10.0
    } else {
        0.0
    }
}

pub fn beat_frames(v: &Values, rate: u32) -> f32 {
    rate as f32 * 60.0 / v[BPM]
}

pub fn division(v: &Values) -> f32 {
    [4.0, 2.0, 1.0, 0.5, 0.25, 0.125][v[DIVISION].round() as usize]
}

pub fn loop_speed(v: &Values) -> f32 {
    if v[SPEED_MODE] >= 0.5 {
        [0.25, 0.5, 1.0, 2.0, 4.0][v[STEPPED_SPEED].round() as usize]
    } else {
        v[LOOP_SPEED]
    }
}
