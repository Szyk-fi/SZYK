//! One DX7 voice as numbers you can edit: the 155 parameters of the DX7's single-voice layout (the engine's own
//! layout, so a voice goes to the audio thread as it is), SysEx in and out, and the five macros.
//!
//! Layout (`d[..]`, operators in the order the DX7 sends them, operator 6 first): per operator 21 bytes, rates 1-4,
//! levels 1-4, break point, left and right depth, left and right curve, rate scaling, amp mod sensitivity, velocity
//! sensitivity, output level, mode, coarse, fine, detune; then at 126 the pitch EG (4 rates, 4 levels), algorithm,
//! feedback, oscillator key sync, LFO speed, delay, pitch depth, amp depth, key sync, wave, pitch sensitivity,
//! transpose, and the ten-letter name at 145.

use super::algo;

pub const VCED: usize = 155;
pub const PACKED: usize = 128;

/// A field of one operator.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum OpF {
    Rate(u8),
    Level(u8),
    Break,
    LDepth,
    RDepth,
    LCurve,
    RCurve,
    RateScale,
    AmpMod,
    Velocity,
    Out,
    Mode,
    Coarse,
    Fine,
    Detune,
}

/// A field of the whole voice.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum GlobF {
    PegRate(u8),
    PegLevel(u8),
    Algorithm,
    Feedback,
    OscSync,
    LfoSpeed,
    LfoDelay,
    LfoPitch,
    LfoAmp,
    LfoSync,
    LfoWave,
    PitchSens,
    Transpose,
}

/// Any one parameter. `Op(0, ..)` is the DX7's operator 1.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Field {
    Op(u8, OpF),
    G(GlobF),
}

pub const CURVES: [&str; 4] = ["-LIN", "-EXP", "+EXP", "+LIN"];
pub const WAVES: [&str; 6] = ["TRIANGLE", "SAW DOWN", "SAW UP", "SQUARE", "SINE", "S AND H"];
const NOTES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

/// A note number the way the DX7 names it (middle C is C3).
pub fn dx_note(n: i32) -> String {
    let n = n.clamp(0, 127);
    format!("{}{}", NOTES[(n % 12) as usize], n / 12 - 2)
}

impl OpF {
    fn off(self) -> usize {
        match self {
            OpF::Rate(i) => i as usize & 3,
            OpF::Level(i) => 4 + (i as usize & 3),
            OpF::Break => 8,
            OpF::LDepth => 9,
            OpF::RDepth => 10,
            OpF::LCurve => 11,
            OpF::RCurve => 12,
            OpF::RateScale => 13,
            OpF::AmpMod => 14,
            OpF::Velocity => 15,
            OpF::Out => 16,
            OpF::Mode => 17,
            OpF::Coarse => 18,
            OpF::Fine => 19,
            OpF::Detune => 20,
        }
    }
    pub fn max(self) -> u8 {
        match self {
            OpF::LCurve | OpF::RCurve | OpF::AmpMod => 3,
            OpF::RateScale | OpF::Velocity => 7,
            OpF::Mode => 1,
            OpF::Coarse => 31,
            OpF::Detune => 14,
            _ => 99,
        }
    }
    pub fn label(self) -> &'static str {
        const R: [&str; 4] = ["RATE 1", "RATE 2", "RATE 3", "RATE 4"];
        const L: [&str; 4] = ["LEVEL 1", "LEVEL 2", "LEVEL 3", "LEVEL 4"];
        match self {
            OpF::Rate(i) => R[i as usize & 3],
            OpF::Level(i) => L[i as usize & 3],
            OpF::Break => "BREAK POINT",
            OpF::LDepth => "LEFT DEPTH",
            OpF::RDepth => "RIGHT DEPTH",
            OpF::LCurve => "LEFT CURVE",
            OpF::RCurve => "RIGHT CURVE",
            OpF::RateScale => "RATE SCALING",
            OpF::AmpMod => "AMP MOD SENS",
            OpF::Velocity => "VELOCITY",
            OpF::Out => "OUT LEVEL",
            OpF::Mode => "MODE",
            OpF::Coarse => "COARSE",
            OpF::Fine => "FINE",
            OpF::Detune => "DETUNE",
        }
    }
}

impl GlobF {
    fn off(self) -> usize {
        match self {
            GlobF::PegRate(i) => 126 + (i as usize & 3),
            GlobF::PegLevel(i) => 130 + (i as usize & 3),
            GlobF::Algorithm => 134,
            GlobF::Feedback => 135,
            GlobF::OscSync => 136,
            GlobF::LfoSpeed => 137,
            GlobF::LfoDelay => 138,
            GlobF::LfoPitch => 139,
            GlobF::LfoAmp => 140,
            GlobF::LfoSync => 141,
            GlobF::LfoWave => 142,
            GlobF::PitchSens => 143,
            GlobF::Transpose => 144,
        }
    }
    pub fn max(self) -> u8 {
        match self {
            GlobF::Algorithm => 31,
            GlobF::Feedback | GlobF::PitchSens => 7,
            GlobF::OscSync | GlobF::LfoSync => 1,
            GlobF::LfoWave => 5,
            GlobF::Transpose => 48,
            _ => 99,
        }
    }
    pub fn label(self) -> &'static str {
        const R: [&str; 4] = ["PITCH RATE 1", "PITCH RATE 2", "PITCH RATE 3", "PITCH RATE 4"];
        const L: [&str; 4] = ["PITCH LEVEL 1", "PITCH LEVEL 2", "PITCH LEVEL 3", "PITCH LEVEL 4"];
        match self {
            GlobF::PegRate(i) => R[i as usize & 3],
            GlobF::PegLevel(i) => L[i as usize & 3],
            GlobF::Algorithm => "ALGORITHM",
            GlobF::Feedback => "FEEDBACK",
            GlobF::OscSync => "KEY SYNC",
            GlobF::LfoSpeed => "LFO SPEED",
            GlobF::LfoDelay => "LFO DELAY",
            GlobF::LfoPitch => "PITCH DEPTH",
            GlobF::LfoAmp => "AMP DEPTH",
            GlobF::LfoSync => "LFO SYNC",
            GlobF::LfoWave => "LFO WAVE",
            GlobF::PitchSens => "PITCH SENS",
            GlobF::Transpose => "TRANSPOSE",
        }
    }
}

impl Field {
    pub fn off(self) -> usize {
        match self {
            Field::Op(op, f) => (5 - (op as usize).min(5)) * 21 + f.off(),
            Field::G(g) => g.off(),
        }
    }
    pub fn max(self) -> u8 {
        match self {
            Field::Op(_, f) => f.max(),
            Field::G(g) => g.max(),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Field::Op(_, f) => f.label(),
            Field::G(g) => g.label(),
        }
    }
    /// What the DX7 holds in it after INIT VOICE.
    pub fn default_value(self) -> u8 {
        Dx7Voice::init().get(self)
    }
    /// Every parameter there is, in the order of the layout (the name is not a parameter).
    pub fn all() -> Vec<Field> {
        let mut v = Vec::new();
        for op in 0..6u8 {
            for i in 0..4 {
                v.push(Field::Op(op, OpF::Rate(i)));
            }
            for i in 0..4 {
                v.push(Field::Op(op, OpF::Level(i)));
            }
            for f in [OpF::Break, OpF::LDepth, OpF::RDepth, OpF::LCurve, OpF::RCurve, OpF::RateScale, OpF::AmpMod, OpF::Velocity, OpF::Out, OpF::Mode, OpF::Coarse, OpF::Fine, OpF::Detune] {
                v.push(Field::Op(op, f));
            }
        }
        for i in 0..4 {
            v.push(Field::G(GlobF::PegRate(i)));
        }
        for i in 0..4 {
            v.push(Field::G(GlobF::PegLevel(i)));
        }
        for g in [GlobF::Algorithm, GlobF::Feedback, GlobF::OscSync, GlobF::LfoSpeed, GlobF::LfoDelay, GlobF::LfoPitch, GlobF::LfoAmp, GlobF::LfoSync, GlobF::LfoWave, GlobF::PitchSens, GlobF::Transpose] {
            v.push(Field::G(g));
        }
        v
    }
}

/// One voice, in the engine's layout.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Dx7Voice(pub [u8; VCED]);

impl Dx7Voice {
    /// The DX7's power-on voice: operator 1 a plain sine, the rest silent, algorithm 1.
    pub fn init() -> Dx7Voice {
        let mut d = [0u8; VCED];
        for blk in 0..6 {
            let o = &mut d[blk * 21..blk * 21 + 21];
            o[..4].copy_from_slice(&[99, 99, 99, 99]);
            o[4..7].copy_from_slice(&[99, 99, 99]);
            o[8] = 39;
            o[16] = if blk == 5 { 99 } else { 0 };
            o[18] = 1;
            o[20] = 7;
        }
        d[126..130].copy_from_slice(&[99, 99, 99, 99]);
        d[130..134].copy_from_slice(&[50, 50, 50, 50]);
        d[137] = 35;
        d[144] = 24;
        d[145..155].copy_from_slice(b"INIT VOICE");
        Dx7Voice(d)
    }

    /// Brings every field into its range and the name into printable ASCII, so any file is safe to play.
    pub fn sanitized(mut self) -> Dx7Voice {
        for f in Field::all() {
            let i = f.off();
            self.0[i] = self.0[i].min(f.max());
        }
        for b in &mut self.0[145..155] {
            *b &= 0x7f;
            if !(0x20..0x7f).contains(b) {
                *b = b' ';
            }
        }
        self
    }

    pub fn from_unpacked(b: &[u8; 155]) -> Dx7Voice {
        Dx7Voice(*b).sanitized()
    }

    /// A voice from a 32-voice bank's packed layout.
    pub fn from_packed(b: &[u8; PACKED]) -> Dx7Voice {
        let mut d = [0u8; VCED];
        for op in 0..6 {
            let s = &b[op * 17..op * 17 + 17];
            let o = &mut d[op * 21..op * 21 + 21];
            o[..11].copy_from_slice(&s[..11]);
            o[11] = s[11] & 3;
            o[12] = s[11] >> 2 & 3;
            o[13] = s[12] & 7;
            o[20] = s[12] >> 3 & 15;
            o[14] = s[13] & 3;
            o[15] = s[13] >> 2 & 7;
            o[16] = s[14];
            o[17] = s[15] & 1;
            o[18] = s[15] >> 1 & 31;
            o[19] = s[16];
        }
        d[126..134].copy_from_slice(&b[102..110]);
        d[134] = b[110] & 31;
        d[135] = b[111] & 7;
        d[136] = b[111] >> 3 & 1;
        d[137..141].copy_from_slice(&b[112..116]);
        d[141] = b[116] & 1;
        d[142] = b[116] >> 1 & 7;
        d[143] = b[116] >> 4 & 7;
        d[144] = b[117];
        d[145..155].copy_from_slice(&b[118..128]);
        Dx7Voice(d).sanitized()
    }

    pub fn to_packed(&self) -> [u8; PACKED] {
        let d = &self.0;
        let mut b = [0u8; PACKED];
        for op in 0..6 {
            let o = &d[op * 21..op * 21 + 21];
            let s = &mut b[op * 17..op * 17 + 17];
            s[..11].copy_from_slice(&o[..11]);
            s[11] = (o[12] & 3) << 2 | (o[11] & 3);
            s[12] = (o[20] & 15) << 3 | (o[13] & 7);
            s[13] = (o[15] & 7) << 2 | (o[14] & 3);
            s[14] = o[16];
            s[15] = (o[18] & 31) << 1 | (o[17] & 1);
            s[16] = o[19];
        }
        b[102..110].copy_from_slice(&d[126..134]);
        b[110] = d[134] & 31;
        b[111] = (d[136] & 1) << 3 | (d[135] & 7);
        b[112..116].copy_from_slice(&d[137..141]);
        b[116] = (d[143] & 7) << 4 | (d[142] & 7) << 1 | (d[141] & 1);
        b[117] = d[144];
        b[118..128].copy_from_slice(&d[145..155]);
        b
    }

    pub fn get(&self, f: Field) -> u8 {
        self.0[f.off()]
    }

    /// Sets a field, clamped to its range. Returns whether the voice changed.
    pub fn set(&mut self, f: Field, v: i32) -> bool {
        let v = v.clamp(0, f.max() as i32) as u8;
        let i = f.off();
        let changed = self.0[i] != v;
        self.0[i] = v;
        changed
    }

    pub fn name(&self) -> String {
        let s: String = self.0[145..155].iter().map(|&b| b as char).collect();
        let t = s.trim().to_string();
        if t.is_empty() {
            "Untitled".into()
        } else {
            t
        }
    }

    pub fn set_name(&mut self, name: &str) {
        let mut n = [b' '; 10];
        for (i, c) in name.chars().filter(|c| c.is_ascii() && !c.is_ascii_control()).take(10).enumerate() {
            n[i] = c as u8;
        }
        self.0[145..155].copy_from_slice(&n);
    }

    pub fn algorithm(&self) -> usize {
        (self.0[134] & 31) as usize
    }

    /// The text for a field's value, the way the DX7's display would put it.
    pub fn show(&self, f: Field) -> String {
        let v = self.get(f);
        match f {
            Field::Op(_, OpF::LCurve) | Field::Op(_, OpF::RCurve) => CURVES[v as usize & 3].to_string(),
            Field::Op(_, OpF::Break) => dx_note(v as i32 + 21),
            Field::Op(_, OpF::Mode) => if v == 0 { "RATIO" } else { "FIXED" }.to_string(),
            Field::Op(_, OpF::Detune) => format!("{:+}", v as i32 - 7),
            Field::Op(op, OpF::Coarse) => if self.get(Field::Op(op, OpF::Mode)) == 0 { format!("x{}", if v == 0 { "0.5".to_string() } else { v.to_string() }) } else { format!("10^{}", v & 3) },
            Field::Op(op, OpF::Fine) => self.freq_text(op as usize),
            Field::G(GlobF::Algorithm) => format!("{}", v + 1),
            Field::G(GlobF::LfoWave) => WAVES[v as usize % 6].to_string(),
            Field::G(GlobF::OscSync) | Field::G(GlobF::LfoSync) => if v == 0 { "OFF" } else { "ON" }.to_string(),
            Field::G(GlobF::Transpose) => dx_note(v as i32 + 36),
            Field::G(GlobF::PegLevel(_)) => format!("{:+}", v as i32 - 50),
            _ => v.to_string(),
        }
    }

    /// An operator's frequency as the DX7 shows it: a ratio of the note, or a fixed frequency.
    pub fn freq_text(&self, op: usize) -> String {
        let (c, f) = (self.get(Field::Op(op as u8, OpF::Coarse)), self.get(Field::Op(op as u8, OpF::Fine)));
        if self.get(Field::Op(op as u8, OpF::Mode)) == 0 {
            format!("x{:.2}", if c == 0 { 0.5 } else { c as f32 } * (1.0 + f as f32 / 100.0))
        } else {
            let hz = 10f32.powi((c & 3) as i32) * (1.0 + f as f32 * 8.772 / 99.0);
            format!("{hz:.0} Hz")
        }
    }

    /// Whether the operator makes a difference to what is heard: it is on and not turned all the way down.
    pub fn audible(&self, op: usize) -> bool {
        self.get(Field::Op(op as u8, OpF::Out)) > 0
    }
}

// ---------------------------------------------------------------------------------------------------- SysEx

fn checksum(data: &[u8]) -> u8 {
    ((!data.iter().fold(0u32, |a, &b| a + b as u32) + 1) & 0x7f) as u8
}

/// A 32-voice bulk dump (format 9): header, 4096 bytes, checksum, end. Fewer than 32 voices are filled up with INIT
/// VOICE, as the DX7 itself does with empty memories.
pub fn bulk_dump(voices: &[Dx7Voice]) -> Vec<u8> {
    let mut out = vec![0xF0, 0x43, 0x00, 0x09, 0x20, 0x00];
    let start = out.len();
    for i in 0..32 {
        out.extend_from_slice(&voices.get(i).copied().unwrap_or_else(Dx7Voice::init).to_packed());
    }
    let sum = checksum(&out[start..]);
    out.push(sum);
    out.push(0xF7);
    out
}

/// A single-voice dump (format 0): header, 155 bytes, checksum, end.
pub fn single_dump(v: &Dx7Voice) -> Vec<u8> {
    let mut out = vec![0xF0, 0x43, 0x00, 0x00, 0x01, 0x1B];
    out.extend_from_slice(&v.0);
    let sum = checksum(&v.0);
    out.push(sum);
    out.push(0xF7);
    out
}

/// Every voice in a file's bytes: bulk dumps (32 voices) and single-voice dumps, in order. Other messages and
/// truncated ones are skipped. The checksum is not enforced (plenty of real files have a wrong one); every field is
/// brought into range.
pub fn parse_syx(data: &[u8]) -> Vec<Dx7Voice> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() {
        if data[i] != 0xF0 {
            i += 1;
            continue;
        }
        let Some(end) = data[i..].iter().position(|&b| b == 0xF7) else { break };
        let m = &data[i..i + end + 1];
        i += end + 1;
        if m.len() < 6 || m[1] != 0x43 {
            continue;
        }
        let count = (m[4] as usize) << 7 | m[5] as usize;
        let body = &m[6..];
        if body.len() < count + 1 {
            continue;
        }
        match (m[3], count) {
            (9, 4096) => {
                for v in 0..32 {
                    let mut p = [0u8; PACKED];
                    p.copy_from_slice(&body[v * PACKED..(v + 1) * PACKED]);
                    out.push(Dx7Voice::from_packed(&p));
                }
            }
            (0, 155) => {
                let mut s = [0u8; VCED];
                s.copy_from_slice(&body[..VCED]);
                out.push(Dx7Voice::from_unpacked(&s));
            }
            _ => {}
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------- macros

pub const N_MACROS: usize = 5;
pub const MACRO_NAMES: [&str; N_MACROS] = ["Bright", "Bite", "Attack", "Tail", "Motion"];

/// Five macros that move many parameters at once, on top of the voice and without changing it: 0.5 is the voice as
/// stored. Bright moves the output of every modulator, Bite the feedback, Attack the first rate of every operator,
/// Tail the release rate, Motion adds LFO vibrato and tremolo.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Macros(pub [f32; N_MACROS]);

impl Default for Macros {
    fn default() -> Self {
        Macros([0.5; N_MACROS])
    }
}

impl Macros {
    pub fn is_neutral(&self) -> bool {
        self.0.iter().all(|&m| (m - 0.5).abs() < 1e-4)
    }

    /// The voice with the macros applied.
    pub fn apply(&self, v: &Dx7Voice) -> Dx7Voice {
        if self.is_neutral() {
            return *v;
        }
        let mut o = *v;
        let a = &algo::all()[v.algorithm()];
        let s = |m: f32| (m.clamp(0.0, 1.0) - 0.5) * 2.0;
        let (bright, bite, attack, tail, motion) = (s(self.0[0]), s(self.0[1]), s(self.0[2]), s(self.0[3]), s(self.0[4]));
        for op in 0..6u8 {
            let out = Field::Op(op, OpF::Out);
            if !a.is_carrier(op as usize) && v.get(out) > 0 {
                o.set(out, (v.get(out) as f32 + bright * 40.0).round().max(1.0) as i32);
            }
            let r1 = Field::Op(op, OpF::Rate(0));
            o.set(r1, (v.get(r1) as f32 + attack * 45.0).round().max(1.0) as i32);
            let r4 = Field::Op(op, OpF::Rate(3));
            o.set(r4, (v.get(r4) as f32 - tail * 45.0).round().max(1.0) as i32);
        }
        let fb = Field::G(GlobF::Feedback);
        o.set(fb, (v.get(fb) as f32 + bite * 4.0).round() as i32);
        if motion > 0.0 {
            let (p, am, sens) = (Field::G(GlobF::LfoPitch), Field::G(GlobF::LfoAmp), Field::G(GlobF::PitchSens));
            o.set(p, (v.get(p) as f32 + motion * 55.0).round() as i32);
            o.set(am, (v.get(am) as f32 + motion * 30.0).round() as i32);
            if v.get(sens) < 3 {
                o.set(sens, 3);
            }
        } else if motion < 0.0 {
            let (p, am) = (Field::G(GlobF::LfoPitch), Field::G(GlobF::LfoAmp));
            o.set(p, (v.get(p) as f32 * (1.0 + motion)).round() as i32);
            o.set(am, (v.get(am) as f32 * (1.0 + motion)).round() as i32);
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn busy() -> Dx7Voice {
        // every field a different in-range value, so a packing error shows
        let mut v = Dx7Voice::init();
        for (n, f) in Field::all().into_iter().enumerate() {
            v.set(f, (n as i32 * 7 + 3) % (f.max() as i32 + 1));
        }
        v.set_name("BUSY ONE");
        v
    }

    #[test]
    fn init_voice_matches_the_engines_power_on_voice() {
        let v = Dx7Voice::init();
        assert_eq!(v.name(), "INIT VOICE");
        assert_eq!(v.get(Field::Op(0, OpF::Out)), 99);
        for op in 1..6 {
            assert_eq!(v.get(Field::Op(op, OpF::Out)), 0);
        }
        assert_eq!(v.get(Field::G(GlobF::Transpose)), 24);
        assert_eq!(v.algorithm(), 0);
    }

    #[test]
    fn every_field_has_its_own_byte_and_a_range() {
        let all = Field::all();
        assert_eq!(all.len(), 6 * 21 + 8 + 11);
        let mut offs: Vec<usize> = all.iter().map(|f| f.off()).collect();
        offs.sort();
        offs.dedup();
        assert_eq!(offs.len(), all.len(), "no two fields share a byte");
        assert!(offs.iter().all(|&o| o < 145));
        for f in all {
            let mut v = Dx7Voice::init();
            v.set(f, 9999);
            assert_eq!(v.get(f), f.max(), "{:?} clamps high", f);
            v.set(f, -5);
            assert_eq!(v.get(f), 0, "{:?} clamps low", f);
            assert_eq!(f.default_value(), Dx7Voice::init().get(f));
            assert!(!v.show(f).is_empty());
        }
    }

    #[test]
    fn packing_and_unpacking_is_lossless_for_every_field() {
        let v = busy();
        assert_eq!(Dx7Voice::from_packed(&v.to_packed()), v);
        // and a full bank through the SysEx writer and reader
        let voices: Vec<Dx7Voice> = (0..32).map(|i| { let mut x = busy(); x.set(Field::G(GlobF::Algorithm), i); x.set_name(&format!("V{i}")); x }).collect();
        let back = parse_syx(&bulk_dump(&voices));
        assert_eq!(back, voices);
    }

    #[test]
    fn the_sysex_files_have_the_dx7s_framing_and_checksum() {
        let d = bulk_dump(&[busy()]);
        assert_eq!(d.len(), 4104);
        assert_eq!(&d[..6], &[0xF0, 0x43, 0x00, 0x09, 0x20, 0x00]);
        assert_eq!(d[4103], 0xF7);
        let sum: u32 = d[6..6 + 4096].iter().map(|&b| b as u32).sum::<u32>() + d[6 + 4096] as u32;
        assert_eq!(sum & 0x7f, 0, "data plus checksum is zero mod 128");
        assert!(d[6..4103].iter().all(|&b| b < 0x80), "a SysEx message holds 7-bit bytes only");
        let s = single_dump(&busy());
        assert_eq!(s.len(), 163);
        assert_eq!(&s[..6], &[0xF0, 0x43, 0x00, 0x00, 0x01, 0x1B]);
        assert_eq!(parse_syx(&s), vec![busy()]);
        assert!(s[6..6 + 155].iter().all(|&b| b < 0x80));
    }

    #[test]
    fn a_damaged_file_gives_voices_that_are_safe_to_play() {
        let mut junk = vec![0xF0, 0x43, 0x00, 0x00, 0x01, 0x1B];
        junk.extend(std::iter::repeat(0xFF).take(155));
        junk.extend_from_slice(&[0, 0xF7]);
        let v = parse_syx(&junk);
        assert_eq!(v.len(), 1);
        for f in Field::all() {
            assert!(v[0].get(f) <= f.max());
        }
        assert!(v[0].name().chars().all(|c| c.is_ascii_graphic() || c == ' '));
        assert!(parse_syx(&[0xF0, 0x43, 0x00, 0x09]).is_empty(), "truncated");
        assert!(parse_syx(&[1, 2, 3]).is_empty());
    }

    #[test]
    fn names_are_ten_printable_letters() {
        let mut v = Dx7Voice::init();
        v.set_name("A VERY LONG NAME INDEED \u{e9}");
        assert_eq!(v.name(), "A VERY LON");
        v.set_name("   ");
        assert_eq!(v.name(), "Untitled");
    }

    #[test]
    fn the_dx7s_displays_read_the_way_the_hardware_reads() {
        let mut v = Dx7Voice::init();
        assert_eq!(v.show(Field::Op(0, OpF::Break)), "C3");
        assert_eq!(v.show(Field::G(GlobF::Transpose)), "C3");
        assert_eq!(v.show(Field::Op(0, OpF::Detune)), "+0");
        assert_eq!(v.show(Field::Op(0, OpF::Coarse)), "x1");
        v.set(Field::Op(0, OpF::Coarse), 0);
        assert_eq!(v.freq_text(0), "x0.50");
        v.set(Field::Op(0, OpF::Mode), 1);
        v.set(Field::Op(0, OpF::Coarse), 2);
        assert_eq!(v.freq_text(0), "100 Hz");
        assert_eq!(dx_note(21), "A-1");
    }

    #[test]
    fn neutral_macros_leave_the_voice_alone_and_each_one_moves_its_own_things() {
        let v = busy();
        let n = Macros::default();
        assert_eq!(n.apply(&v), v);
        let mut base = Dx7Voice::init();
        base.set(Field::G(GlobF::Algorithm), 4); // 5: three pairs
        for op in 0..6u8 {
            base.set(Field::Op(op, OpF::Out), 70);
            base.set(Field::Op(op, OpF::Rate(0)), 60);
            base.set(Field::Op(op, OpF::Rate(3)), 50);
        }
        let a = &algo::all()[4];
        let mut m = Macros::default();
        m.0[0] = 1.0;
        let up = m.apply(&base);
        for op in 0..6 {
            let was = base.get(Field::Op(op as u8, OpF::Out));
            let now = up.get(Field::Op(op as u8, OpF::Out));
            if a.is_carrier(op) {
                assert_eq!(now, was, "bright leaves a carrier");
            } else {
                assert!(now > was, "bright opens a modulator");
            }
        }
        assert_eq!(up.get(Field::G(GlobF::Feedback)), base.get(Field::G(GlobF::Feedback)));
        let mut m = Macros::default();
        m.0[1] = 1.0;
        assert!(m.apply(&base).get(Field::G(GlobF::Feedback)) > base.get(Field::G(GlobF::Feedback)));
        let mut m = Macros::default();
        m.0[2] = 1.0;
        assert!(m.apply(&base).get(Field::Op(0, OpF::Rate(0))) > 60);
        m.0[2] = 0.0;
        assert!(m.apply(&base).get(Field::Op(0, OpF::Rate(0))) < 60);
        let mut m = Macros::default();
        m.0[3] = 1.0;
        assert!(m.apply(&base).get(Field::Op(0, OpF::Rate(3))) < 50, "a longer tail is a slower release");
        let mut m = Macros::default();
        m.0[4] = 1.0;
        let mv = m.apply(&base);
        assert!(mv.get(Field::G(GlobF::LfoPitch)) > 0 && mv.get(Field::G(GlobF::PitchSens)) >= 3);
        // the stored voice is untouched, and every result is in range
        for i in 0..N_MACROS {
            for x in [0.0, 1.0] {
                let mut m = Macros::default();
                m.0[i] = x;
                let r = m.apply(&busy());
                assert_eq!(r.sanitized(), r);
            }
        }
    }
}
