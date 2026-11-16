//! Seeds: the whole pattern as a short text code, and the two things that make patterns from a number.
//!
//! A code is base32 (Crockford's alphabet, no I, L, O or U, so it can be read out and typed with pads) of the bytes
//! `[version][bits...][crc16 high][crc16 low]`. The version is 1. The CRC-16/CCITT covers every byte before it. A
//! decoder rejects an unknown version, a bad character and a wrong checksum, and never panics on any text.
//!
//! The bits after the version byte: a 2-bit kind, then
//! * kind 1, GENERATED: a 32-bit number. The pattern is `generate(number)`: about 12 characters in all.
//! * kind 0, FULL: key (4), scale (3), tempo - 40 (8), swing (6), kit (3), LFO rate (3); for each track its length - 1
//!   (5), sound (2), level (7), pan + 8 (5), mute, solo, then for each step up to the length: on, "has a character", and
//!   if it has one: degree + 8 (5), ratchet - 1 (2), chance (7), condition (4), nudge + 50 (7); then the rule count (3)
//!   and for each rule kind (3), A + 16 (6), B (8), active (1); at the end the wire count (3) and for each wire source
//!   (4), destination (5), amount + 100 (8). Steps past a track's length are not kept.

use super::model::*;
use crate::apps::cairn::ideas::Rng;

pub const VERSION: u8 = 1;
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SeedError {
    /// A character that is not in the alphabet.
    Character,
    /// Too short, or ends in the middle of a pattern.
    Short,
    Checksum,
    Version(u8),
    /// The bits do not make a pattern (a value out of range, or something left over).
    Shape,
}

impl SeedError {
    pub fn say(self) -> String {
        match self {
            SeedError::Character => "A CHARACTER IS NOT IN THE ALPHABET".into(),
            SeedError::Short => "THE CODE IS TOO SHORT".into(),
            SeedError::Checksum => "THE CHECKSUM IS WRONG: A TYPO?".into(),
            SeedError::Version(v) => format!("A NEWER CODE: VERSION {v}"),
            SeedError::Shape => "THAT IS NOT A WEAVE CODE".into(),
        }
    }
}

pub fn crc16(bytes: &[u8]) -> u16 {
    let mut crc = 0xFFFFu16;
    for b in bytes {
        crc ^= (*b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

struct BitWriter {
    bytes: Vec<u8>,
    used: u32,
}
impl BitWriter {
    fn new() -> BitWriter {
        BitWriter { bytes: Vec::new(), used: 0 }
    }
    fn put(&mut self, v: u32, n: u32) {
        for i in (0..n).rev() {
            if self.used % 8 == 0 {
                self.bytes.push(0);
            }
            let bit = (v >> i & 1) as u8;
            let last = self.bytes.len() - 1;
            self.bytes[last] |= bit << (7 - self.used % 8);
            self.used += 1;
        }
    }
}

struct BitReader<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl<'a> BitReader<'a> {
    fn get(&mut self, n: u32) -> Result<u32, SeedError> {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = *self.bytes.get(self.at / 8).ok_or(SeedError::Short)?;
            v = v << 1 | (byte >> (7 - self.at % 8) & 1) as u32;
            self.at += 1;
        }
        Ok(v)
    }
    /// The rest of the bits are padding: all zero and less than a byte.
    fn finished(&self) -> bool {
        let rest = self.bytes.len() * 8 - self.at;
        if rest >= 8 {
            return false;
        }
        (self.at..self.bytes.len() * 8).all(|i| self.bytes[i / 8] >> (7 - i % 8) & 1 == 0)
    }
}

/// Bytes to Crockford base32.
fn to_base32(bytes: &[u8]) -> String {
    let mut out = String::new();
    let (mut acc, mut n) = (0u32, 0u32);
    for b in bytes {
        acc = acc << 8 | *b as u32;
        n += 8;
        while n >= 5 {
            out.push(ALPHABET[(acc >> (n - 5) & 31) as usize] as char);
            n -= 5;
        }
        acc &= (1 << n) - 1;
    }
    if n > 0 {
        out.push(ALPHABET[(acc << (5 - n) & 31) as usize] as char);
    }
    out
}

/// One typed character to its value: case does not matter, O reads as 0 and I and L as 1.
pub fn symbol_value(c: char) -> Option<u8> {
    let c = match c.to_ascii_uppercase() {
        'O' => '0',
        'I' | 'L' => '1',
        c => c,
    };
    ALPHABET.iter().position(|a| *a as char == c).map(|i| i as u8)
}

pub fn symbol(v: u8) -> char {
    ALPHABET[(v & 31) as usize] as char
}

fn from_base32(text: &str) -> Result<Vec<u8>, SeedError> {
    let (mut acc, mut n) = (0u32, 0u32);
    let mut out = Vec::new();
    for c in text.chars().filter(|c| !matches!(c, '-' | ' ' | '_' | '\n' | '\t')) {
        let v = symbol_value(c).ok_or(SeedError::Character)? as u32;
        acc = acc << 5 | v;
        n += 5;
        if n >= 8 {
            out.push((acc >> (n - 8) & 0xFF) as u8);
            n -= 8;
        }
        acc &= (1 << n) - 1;
    }
    // what is left over is padding (less than a character) and must be zero
    if acc != 0 || n >= 5 {
        return Err(SeedError::Shape);
    }
    Ok(out)
}

/// The code in groups of four: `AB12-CD34-...`.
pub fn grouped(code: &str) -> String {
    let mut out = String::new();
    for (i, c) in code.chars().filter(|c| *c != '-').enumerate() {
        if i > 0 && i % 4 == 0 {
            out.push('-');
        }
        out.push(c);
    }
    out
}

fn seal(version: u8, body: &BitWriter) -> String {
    let mut bytes = vec![version];
    bytes.extend_from_slice(&body.bytes);
    let crc = crc16(&bytes);
    bytes.push((crc >> 8) as u8);
    bytes.push(crc as u8);
    to_base32(&bytes)
}

/// Builds a code from raw body bytes under any version (for tests of the checks).
#[cfg(test)]
pub(crate) fn seal_bytes(version: u8, body: &[u8]) -> String {
    let w = BitWriter { bytes: body.to_vec(), used: body.len() as u32 * 8 };
    seal(version, &w)
}

/// The code of a pattern that `generate(seed)` makes: short.
pub fn encode_generated(seed: u32) -> String {
    let mut w = BitWriter::new();
    w.put(1, 2);
    w.put(seed, 32);
    seal(VERSION, &w)
}

/// The code of any pattern.
pub fn encode(p: &Project) -> String {
    let p = p.canonical();
    let mut w = BitWriter::new();
    w.put(0, 2);
    w.put(p.root as u32, 4);
    w.put(p.scale as u32, 3);
    w.put(p.bpm as u32 - 40, 8);
    w.put(p.swing as u32, 6);
    w.put(p.kit as u32, 3);
    w.put(p.lfo as u32, 3);
    for t in &p.tracks {
        w.put(t.len as u32 - 1, 5);
        w.put(t.sound as u32, 2);
        w.put(t.level as u32, 7);
        w.put((t.pan as i32 + 8) as u32, 5);
        w.put(t.mute as u32, 1);
        w.put(t.solo as u32, 1);
        for s in t.steps.iter().take(t.len as usize) {
            w.put(s.on as u32, 1);
            let shaped = s.has_shape();
            w.put(shaped as u32, 1);
            if shaped {
                w.put((s.deg as i32 + 8) as u32, 5);
                w.put(s.ratchet as u32 - 1, 2);
                w.put(s.chance as u32, 7);
                w.put(s.cond.code() as u32, 4);
                w.put((s.nudge as i32 + 50) as u32, 7);
            }
        }
        w.put(t.rules.len() as u32, 3);
        for r in &t.rules {
            w.put(r.kind.code() as u32, 3);
            w.put((r.a as i32 + 16) as u32, 6);
            w.put(r.b as u32, 8);
            w.put(r.active as u32, 1);
        }
    }
    w.put(p.wires.len() as u32, 3);
    for x in &p.wires {
        w.put(x.src as u32, 4);
        w.put(x.dst as u32, 5);
        w.put((x.amt as i32 + 100) as u32, 8);
    }
    seal(VERSION, &w)
}

/// The pattern in a code (the canonical one: nothing past a track's length), or why it is not one.
pub fn decode(code: &str) -> Result<Project, SeedError> {
    decode_with_origin(code).map(|(p, _)| p)
}

/// Like `decode`, and the number a short code was made from (`generate(seed)`), if it was one.
pub fn decode_with_origin(code: &str) -> Result<(Project, Option<u32>), SeedError> {
    let bytes = from_base32(code)?;
    if bytes.len() < 4 {
        return Err(SeedError::Short);
    }
    let (body, tail) = bytes.split_at(bytes.len() - 2);
    if crc16(body) != (tail[0] as u16) << 8 | tail[1] as u16 {
        return Err(SeedError::Checksum);
    }
    if body[0] != VERSION {
        return Err(SeedError::Version(body[0]));
    }
    let mut r = BitReader { bytes: &body[1..], at: 0 };
    let kind = r.get(2)?;
    let (p, origin) = match kind {
        1 => {
            let seed = r.get(32)?;
            (generate(seed), Some(seed))
        }
        0 => (read_full(&mut r)?, None),
        _ => return Err(SeedError::Shape),
    };
    if !r.finished() {
        return Err(SeedError::Shape);
    }
    Ok((p.canonical(), origin))
}

fn read_full(r: &mut BitReader) -> Result<Project, SeedError> {
    let mut p = Project { root: r.get(4)? as u8, scale: r.get(3)? as u8, bpm: (r.get(8)? + 40).min(255) as u8, swing: r.get(6)? as u8, kit: r.get(3)? as u8, lfo: r.get(3)? as u8, tracks: Vec::new(), wires: Vec::new() };
    if p.root > 11 || p.scale as usize >= SCALES.len() || p.bpm > 220 || p.swing > 50 || p.kit > 5 || p.lfo as usize >= LFO_RATES.len() {
        return Err(SeedError::Shape);
    }
    for _ in 0..TRACKS {
        let mut t = Track { len: r.get(5)? as u8 + 1, sound: r.get(2)? as u8, level: r.get(7)? as u8, pan: r.get(5)? as i8 - 8, mute: r.get(1)? == 1, solo: r.get(1)? == 1, ..Track::default() };
        if t.level > 100 || t.pan > 8 {
            return Err(SeedError::Shape);
        }
        for i in 0..t.len as usize {
            let on = r.get(1)? == 1;
            let mut s = Step { on, ..Step::default() };
            if r.get(1)? == 1 {
                s.deg = (r.get(5)? as i32 - 8) as i8;
                s.ratchet = r.get(2)? as u8 + 1;
                s.chance = r.get(7)? as u8;
                let c = r.get(4)? as u8;
                if c as usize >= COND_COUNT {
                    return Err(SeedError::Shape);
                }
                s.cond = Cond::from_code(c);
                s.nudge = (r.get(7)? as i32 - 50) as i8;
                if s.deg.abs() as i32 > DEG_LIMIT || s.chance > 100 || s.nudge.abs() > 50 {
                    return Err(SeedError::Shape);
                }
            }
            t.steps[i] = s;
        }
        let n = r.get(3)? as usize;
        if n > MAX_RULES {
            return Err(SeedError::Shape);
        }
        for _ in 0..n {
            let kc = r.get(3)? as u8;
            if kc as usize >= RULE_KINDS.len() {
                return Err(SeedError::Shape);
            }
            let rule = Rule { kind: RuleKind::from_code(kc), a: (r.get(6)? as i32 - 16) as i8, b: r.get(8)? as u8, active: r.get(1)? == 1 };
            t.rules.push(rule);
        }
        p.tracks.push(t);
    }
    let n = r.get(3)? as usize;
    if n > MAX_WIRES {
        return Err(SeedError::Shape);
    }
    for _ in 0..n {
        let w = Wire { src: r.get(4)? as u8, dst: r.get(5)? as u8, amt: (r.get(8)? as i32 - 100) as i8 };
        if w.src as usize >= SRC_COUNT || w.dst as usize >= DST_COUNT || w.amt.abs() > 100 {
            return Err(SeedError::Shape);
        }
        p.wires.push(w);
    }
    Ok(p)
}

// ---------------------------------------------------------------- SURPRISE ME and MUTATE

/// A pattern from a number: the same number always makes the same music. Every track has something to play, the lengths
/// are chosen to drift against each other, and the notes are degrees of the chosen scale.
pub fn generate(seed: u32) -> Project {
    let mut r = Rng::new(seed ^ 0x57EA_0001);
    let mut p = Project { root: r.range(0, 11) as u8, scale: r.range(0, SCALES.len() as i32 - 1) as u8, bpm: r.pick(&[84u8, 92, 100, 108, 116, 124, 132]), swing: r.pick(&[0u8, 0, 10, 20, 30]), kit: r.range(0, 5) as u8, lfo: r.range(0, 5) as u8, tracks: vec![Track::default(); TRACKS], wires: Vec::new() };
    let levels = [88u8, 76, 48, 86, 56, 62];
    let pans = [0i8, 1, 3, -2, 2, 3];
    for t in 0..TRACKS {
        let tr = &mut p.tracks[t];
        tr.level = levels[t];
        tr.pan = pans[t];
        tr.sound = if is_drum(t) { if r.chance(0.25) { r.range(1, 3) as u8 } else { 0 } } else { r.range(0, 3) as u8 };
    }
    // KICK
    {
        let t = &mut p.tracks[0];
        t.len = r.pick(&[16u8, 16, 16, 12, 24]);
        let floor = r.chance(0.4);
        for i in 0..t.len as usize {
            t.steps[i].on = i == 0 || if floor { i % 4 == 0 } else { (i % 4 == 0 && r.chance(0.5)) || (i % 2 == 0 && r.chance(0.12)) };
        }
    }
    // SNARE
    {
        let t = &mut p.tracks[1];
        t.len = r.pick(&[16u8, 16, 16, 8]);
        for i in 0..t.len as usize {
            let back = i % 8 == 4;
            let ghost = i % 4 == 3 && r.chance(0.2);
            t.steps[i].on = back || ghost;
            if ghost {
                t.steps[i].chance = 60;
                t.steps[i].ratchet = r.pick(&[1u8, 2]);
            }
        }
    }
    // HAT
    {
        let t = &mut p.tracks[2];
        t.len = r.pick(&[16u8, 16, 12, 8, 16]);
        for i in 0..t.len as usize {
            let s = &mut t.steps[i];
            s.on = i % 2 == 0 || r.chance(0.2);
            if s.on && i % 4 == 3 && r.chance(0.35) {
                s.ratchet = r.range(2, 3) as u8;
            }
            if s.on && i % 2 == 1 {
                s.chance = r.pick(&[60u8, 75, 90]);
            }
        }
        if r.chance(0.4) {
            t.rules.push(Rule { kind: RuleKind::Density, a: r.range(-3, 2) as i8, b: 0, active: true });
        }
    }
    // BASS
    {
        let t = &mut p.tracks[3];
        t.len = r.pick(&[16u8, 16, 12, 8]);
        for i in 0..t.len as usize {
            let s = &mut t.steps[i];
            s.on = i == 0 || (i % 2 == 0 && r.chance(0.35)) || (i % 2 == 1 && r.chance(0.12));
            if s.on {
                s.deg = r.pick(&[0i8, 0, 0, -2, -3, 2, 4, -4]);
            }
        }
        t.steps[0].deg = 0;
    }
    // CHORD
    {
        let t = &mut p.tracks[4];
        t.len = r.pick(&[16u8, 16, 8, 32]);
        let n = t.len as usize;
        for i in [0, n / 2, n / 4 * 3] {
            if i == 0 || r.chance(0.7) {
                t.steps[i].on = true;
                t.steps[i].deg = r.pick(&[0i8, 3, 4, -2, 2]);
            }
        }
    }
    // LEAD
    {
        let t = &mut p.tracks[5];
        t.len = r.pick(&[13u8, 11, 16, 15, 14, 10, 9]);
        let mut deg = r.range(1, 4);
        for i in 0..t.len as usize {
            if r.chance(0.42) {
                let s = &mut t.steps[i];
                s.on = true;
                deg = (deg + r.range(-2, 2)).clamp(-1, 7);
                s.deg = deg as i8;
                if r.chance(0.15) {
                    s.cond = r.pick(&[Cond::Every(2), Cond::NotFirst, Cond::Every(4)]);
                }
                if r.chance(0.12) {
                    s.ratchet = 2;
                }
            }
        }
        t.steps[0].on = true;
        if r.chance(0.5) {
            t.rules.push(Rule { kind: RuleKind::Mutate, a: r.range(2, 5) as i8, b: r.range(0, 255) as u8, active: true });
        }
    }
    p.sanitise();
    p
}

/// A small, key-safe change to a pattern, the same for the same (pattern, counter): a couple of steps on some tracks
/// switch, a note moves a degree. Never empties a track, never touches the key, the tempo, the rules or the wires.
pub fn mutate(p: &Project, counter: u32) -> Project {
    let mut q = p.canonical();
    let mut r = Rng::new(counter.wrapping_mul(0x9E37_79B1) ^ 0x0057_0AD1 ^ (q.hits() as u32) << 16);
    for t in 0..TRACKS {
        if !r.chance(0.55) {
            continue;
        }
        let tr = &mut q.tracks[t];
        let len = tr.len as usize;
        for _ in 0..r.range(1, 2) {
            let i = r.range(0, len as i32 - 1) as usize;
            if r.chance(0.5) || is_drum(t) {
                if tr.steps[i].on && tr.hits() <= 1 {
                    continue;
                }
                tr.steps[i].on = !tr.steps[i].on;
                if tr.steps[i].on && tr.steps[i].deg == 0 {
                    tr.steps[i].deg = motif_degree(t, i);
                }
            } else if tr.steps[i].on {
                tr.steps[i].deg = (tr.steps[i].deg as i32 + if r.chance(0.5) { 1 } else { -1 }).clamp(-DEG_LIMIT, DEG_LIMIT) as i8;
            }
        }
    }
    q.sanitise();
    q
}

#[cfg(test)]
pub(crate) fn random_project_for_tests(seed: u32) -> Project {
    tests::random_project(seed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Any project at all that `sanitise` accepts, from a number: every field in range, shapes, rules and wires included.
    pub(crate) fn random_project(seed: u32) -> Project {
        let mut r = Rng::new(seed.wrapping_add(0x5EED));
        let mut p = Project { root: r.range(0, 11) as u8, scale: r.range(0, 5) as u8, bpm: r.range(40, 220) as u8, swing: r.range(0, 50) as u8, kit: r.range(0, 5) as u8, lfo: r.range(0, 5) as u8, tracks: Vec::new(), wires: Vec::new() };
        for _ in 0..TRACKS {
            let mut t = Track { len: r.range(1, 32) as u8, sound: r.range(0, 3) as u8, level: r.range(0, 100) as u8, pan: r.range(-8, 8) as i8, mute: r.chance(0.2), solo: r.chance(0.2), ..Track::default() };
            for i in 0..MAXLEN {
                let s = &mut t.steps[i];
                s.on = r.chance(0.4);
                if r.chance(0.4) {
                    s.deg = r.range(-DEG_LIMIT, DEG_LIMIT) as i8;
                    s.ratchet = r.range(1, 4) as u8;
                    s.chance = r.range(0, 100) as u8;
                    s.cond = Cond::from_code(r.range(0, COND_COUNT as i32 - 1) as u8);
                    s.nudge = r.range(-50, 50) as i8;
                }
            }
            for _ in 0..r.range(0, MAX_RULES as i32) {
                let kind = RuleKind::from_code(r.range(0, RULE_KINDS.len() as i32 - 1) as u8);
                let (lo, hi, _) = kind.a_range();
                let (blo, bhi) = kind.b_range();
                t.rules.push(Rule { kind, a: r.range(lo, hi) as i8, b: r.range(blo, bhi) as u8, active: r.chance(0.7) });
            }
            p.tracks.push(t);
        }
        for _ in 0..r.range(0, MAX_WIRES as i32) {
            p.wires.push(Wire { src: r.range(0, SRC_COUNT as i32 - 1) as u8, dst: r.range(0, DST_COUNT as i32 - 1) as u8, amt: r.range(-100, 100) as i8 });
        }
        p.sanitise();
        p
    }

    #[test]
    fn five_hundred_random_patterns_round_trip_through_their_code() {
        let mut longest = 0;
        for seed in 0..500u32 {
            let p = random_project(seed);
            let code = encode(&p);
            longest = longest.max(code.len());
            let back = decode(&code).unwrap_or_else(|e| panic!("seed {seed}: {e:?} for {code}"));
            assert_eq!(back, p.canonical(), "seed {seed}");
            // grouped, lower case and with the look-alike letters, it is the same code
            let sloppy = grouped(&code).to_lowercase().replace('0', "o").replace('1', "l");
            assert_eq!(decode(&sloppy).unwrap(), back, "seed {seed}: typed loosely");
        }
        assert!(longest > 100, "random patterns are long codes ({longest})");
    }

    #[test]
    fn five_hundred_generated_patterns_round_trip_and_the_short_code_is_short() {
        for seed in 0..500u32 {
            let p = generate(seed);
            let full = decode(&encode(&p)).unwrap();
            assert_eq!(full, p.canonical(), "seed {seed}: full code");
            let short = encode_generated(seed * 7919 + 3);
            assert!(short.len() <= 14, "{short}");
            assert_eq!(decode(&short).unwrap(), generate(seed * 7919 + 3).canonical(), "seed {seed}: short code");
        }
    }

    #[test]
    fn the_default_pattern_and_a_pattern_with_everything_round_trip() {
        let d = Project::default();
        assert_eq!(decode(&encode(&d)).unwrap(), d.canonical());
        let mut all = random_project(1);
        for t in all.tracks.iter_mut() {
            t.rules = (0..MAX_RULES).map(|i| Rule::new(RULE_KINDS[i])).collect();
        }
        all.wires = vec![Wire::new(); MAX_WIRES];
        assert_eq!(decode(&encode(&all)).unwrap(), all.canonical());
    }

    #[test]
    fn steps_past_a_tracks_length_are_not_kept_and_come_back_in_the_app_not_the_code() {
        let mut p = Project::default();
        p.tracks[0].len = 4;
        p.tracks[0].steps[20].on = true;
        let back = decode(&encode(&p)).unwrap();
        assert!(!back.tracks[0].steps[20].on);
        assert_eq!(back, p.canonical());
    }

    #[test]
    fn a_wrong_checksum_an_unknown_version_and_bad_text_are_refused() {
        let code = encode(&Project::default());
        // every single-character change is caught (by the checksum, or the alphabet)
        let mut caught = 0;
        for i in 0..code.len() {
            let mut chars: Vec<char> = code.chars().collect();
            chars[i] = if chars[i] == '7' { '8' } else { '7' };
            let bad: String = chars.into_iter().collect();
            if decode(&bad).is_err() {
                caught += 1;
            }
        }
        assert_eq!(caught, code.len(), "a changed character is never accepted");
        assert!(decode(&code[..code.len() - 4]).is_err(), "a cut code is refused");
        assert!(decode(&format!("{code}0")).is_err(), "so is one with a character too many");
        assert_eq!(decode(""), Err(SeedError::Short));
        assert!(decode("ABC").is_err());
        assert_eq!(decode("U!U!U!"), Err(SeedError::Character));
        let mut flipped: Vec<char> = code.chars().collect();
        let last = flipped.len() - 1;
        flipped[last] = if flipped[last] == '0' { '1' } else { '0' };
        assert!(decode(&flipped.into_iter().collect::<String>()).is_err());
        // a good checksum on a version we do not know
        let future = seal_bytes(2, &[0x40, 0, 0, 0, 0, 0]);
        assert_eq!(decode(&future), Err(SeedError::Version(2)));
        // a good checksum and version on nonsense bits
        let junk = seal_bytes(VERSION, &[0xFF, 0xFF, 0xFF]);
        assert!(matches!(decode(&junk), Err(SeedError::Shape) | Err(SeedError::Short)));
        // never a panic, whatever is typed
        let mut r = Rng::new(99);
        for _ in 0..2000 {
            let n = r.range(0, 60) as usize;
            let s: String = (0..n).map(|_| symbol(r.range(0, 31) as u8)).collect();
            let _ = decode(&s);
        }
    }

    #[test]
    fn symbols_map_both_ways() {
        for v in 0..32u8 {
            assert_eq!(symbol_value(symbol(v)), Some(v));
        }
        assert_eq!(symbol_value('o'), Some(0));
        assert_eq!(symbol_value('I'), Some(1));
        assert_eq!(symbol_value('U'), None);
        assert_eq!(grouped("ABCDEFGHJ"), "ABCD-EFGH-J");
    }

    #[test]
    fn surprise_me_is_deterministic_musical_and_in_key() {
        assert_eq!(generate(42), generate(42));
        assert_ne!(generate(42), generate(43));
        for seed in 0..200u32 {
            let p = generate(seed);
            let mut q = p.clone();
            q.sanitise();
            assert_eq!(p, q, "seed {seed} makes a valid project");
            assert!(p.tracks.iter().all(|t| t.hits() >= 1), "seed {seed}: every track plays something");
            assert!(p.hits() >= 8 && p.hits() <= 140, "seed {seed}: {} hits", p.hits());
            for t in 3..TRACKS {
                for s in p.tracks[t].steps.iter().take(p.tracks[t].len as usize).filter(|s| s.on) {
                    let mut ds = [0; 3];
                    let n = degrees_of(t, s.deg as i32, &mut ds);
                    assert!(ds[..n].iter().all(|d| in_key(p.root, p.scale, midi_of(t, p.root, p.scale, *d))));
                }
            }
        }
        // different seeds really differ, and the tracks drift: some seed has two lengths that are not equal
        let distinct: std::collections::HashSet<String> = (0..100u32).map(|s| encode(&generate(s))).collect();
        assert!(distinct.len() >= 99);
        assert!((0..100u32).any(|s| generate(s).cycle_steps() > 32));
    }

    #[test]
    fn mutate_changes_a_little_and_the_same_way_every_time_and_keeps_the_key() {
        let p = generate(5);
        let m = mutate(&p, 1);
        assert_eq!(m, mutate(&p, 1), "deterministic");
        assert_ne!(mutate(&p, 1), mutate(&p, 2));
        assert_ne!(m, p.canonical());
        assert_eq!((m.root, m.scale, m.bpm, m.swing), (p.root, p.scale, p.bpm, p.swing));
        for t in 0..TRACKS {
            assert_eq!(m.tracks[t].rules, p.tracks[t].rules);
            assert!(m.tracks[t].hits() >= 1, "never empties a track");
            let changed = (0..m.tracks[t].len as usize).filter(|i| m.tracks[t].steps[*i] != p.tracks[t].steps[*i]).count();
            assert!(changed <= 2, "track {t}: {changed} steps changed");
        }
        // it does not run away: 50 mutations in a row keep every track alive and every offset in range
        let mut q = p.clone();
        for n in 0..50 {
            q = mutate(&q, n);
        }
        assert!(q.tracks.iter().all(|t| t.hits() >= 1));
        assert_eq!(q, { let mut c = q.clone(); c.sanitise(); c });
    }
}
