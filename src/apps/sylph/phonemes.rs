//! SYLPH's phonemes and the syllable parser.
//!
//! A phoneme is a set of vocal-tract targets (three formants, a voicing level, a noise band, a nasal coupling)
//! after the classic source-filter tables for a male reference voice; the voice engine scales them by the
//! gender and voice-type settings. A syllable is up to three onset consonants, a nucleus of one or two vowels
//! (a diphthong glides from the first to the second) and up to two coda consonants. `parse` turns text such as
//! "la", "shi", "ran", "stra" or "ay" into one. English-style and Japanese-style spellings differ only in the
//! vowel table (the Japanese vowels are the five clean ones) and in the r (a quick flap).

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Vowel,
    Nasal,
    Liquid,
    Glide,
    /// Unvoiced or voiced noise consonant (s, sh, f, v, z, zh, th, dh).
    Fric,
    /// Closure, burst and (for the unvoiced ones) a breath of aspiration.
    Stop,
    /// A stop followed by a fricative (ch, j).
    Affr,
    /// h: breath through the next vowel's formants.
    Aspirate,
}

#[derive(Clone, Copy, Debug)]
pub struct Ph {
    pub sym: &'static str,
    pub kind: Kind,
    /// F1..F3 for the reference (male) tract.
    pub f: [f32; 3],
    pub voiced: bool,
    /// The noise band: centre, width (Hz) and level.
    pub noise_hz: f32,
    pub noise_bw: f32,
    pub noise_amp: f32,
    /// Typical length in ms for a consonant (a vowel lasts as long as the note).
    pub ms: f32,
    /// How much the voice goes through the nose (0..1).
    pub nasal: f32,
}

const fn vw(sym: &'static str, f1: f32, f2: f32, f3: f32) -> Ph {
    Ph { sym, kind: Kind::Vowel, f: [f1, f2, f3], voiced: true, noise_hz: 0.0, noise_bw: 0.0, noise_amp: 0.0, ms: 0.0, nasal: 0.0 }
}
const fn co(sym: &'static str, kind: Kind, f: [f32; 3], voiced: bool, noise: [f32; 3], ms: f32, nasal: f32) -> Ph {
    Ph { sym, kind, f, voiced, noise_hz: noise[0], noise_bw: noise[1], noise_amp: noise[2], ms, nasal }
}

// Vowel ids.
pub const A: u8 = 0;
pub const E: u8 = 1;
pub const I: u8 = 2;
pub const O: u8 = 3;
pub const U: u8 = 4;
pub const AE: u8 = 5;
pub const IH: u8 = 6;
pub const UH: u8 = 7;
pub const OO: u8 = 8;
pub const ER: u8 = 9;
pub const AX: u8 = 10;
// The five Japanese-style vowels.
pub const JA: u8 = 11; // a e i o u = JA..JA+4
// Consonant ids.
pub const M: u8 = 16;
pub const N: u8 = 17;
pub const NG: u8 = 18;
pub const L: u8 = 19;
pub const R: u8 = 20;
pub const W: u8 = 21;
pub const Y: u8 = 22;
pub const H: u8 = 23;
pub const F: u8 = 24;
pub const V: u8 = 25;
pub const S: u8 = 26;
pub const Z: u8 = 27;
pub const SH: u8 = 28;
pub const ZH: u8 = 29;
pub const TH: u8 = 30;
pub const DH: u8 = 31;
pub const P: u8 = 32;
pub const B: u8 = 33;
pub const T: u8 = 34;
pub const D: u8 = 35;
pub const K: u8 = 36;
pub const G: u8 = 37;
pub const CH: u8 = 38;
pub const J: u8 = 39;
pub const RR: u8 = 40; // the Japanese flap
pub const NONE: u8 = 0xFF;

pub const PHS: &[Ph] = &[
    vw("a", 730.0, 1090.0, 2440.0),
    vw("e", 530.0, 1840.0, 2480.0),
    vw("i", 280.0, 2250.0, 2980.0),
    vw("o", 570.0, 840.0, 2410.0),
    vw("u", 310.0, 870.0, 2250.0),
    vw("ae", 660.0, 1720.0, 2410.0),
    vw("ih", 400.0, 1990.0, 2550.0),
    vw("uh", 640.0, 1190.0, 2390.0),
    vw("oo", 440.0, 1020.0, 2240.0),
    vw("er", 490.0, 1350.0, 1690.0),
    vw("ax", 500.0, 1500.0, 2500.0),
    vw("ja", 800.0, 1250.0, 2550.0),
    vw("je", 450.0, 1950.0, 2650.0),
    vw("ji", 270.0, 2300.0, 3000.0),
    vw("jo", 450.0, 800.0, 2550.0),
    vw("ju", 310.0, 1300.0, 2350.0),
    co("m", Kind::Nasal, [250.0, 1200.0, 2200.0], true, [0.0, 0.0, 0.0], 70.0, 1.0),
    co("n", Kind::Nasal, [250.0, 1600.0, 2500.0], true, [0.0, 0.0, 0.0], 65.0, 1.0),
    co("ng", Kind::Nasal, [250.0, 2000.0, 2700.0], true, [0.0, 0.0, 0.0], 80.0, 1.0),
    co("l", Kind::Liquid, [360.0, 1100.0, 2700.0], true, [0.0, 0.0, 0.0], 60.0, 0.0),
    co("r", Kind::Liquid, [310.0, 1060.0, 1380.0], true, [0.0, 0.0, 0.0], 60.0, 0.0),
    co("w", Kind::Glide, [290.0, 610.0, 2150.0], true, [0.0, 0.0, 0.0], 50.0, 0.0),
    co("y", Kind::Glide, [260.0, 2070.0, 3020.0], true, [0.0, 0.0, 0.0], 50.0, 0.0),
    co("h", Kind::Aspirate, [500.0, 1500.0, 2500.0], false, [0.0, 0.0, 0.0], 70.0, 0.0),
    co("f", Kind::Fric, [400.0, 1500.0, 2500.0], false, [4800.0, 5000.0, 0.22], 80.0, 0.0),
    co("v", Kind::Fric, [300.0, 1400.0, 2400.0], true, [4800.0, 5000.0, 0.14], 60.0, 0.0),
    co("s", Kind::Fric, [400.0, 1500.0, 2500.0], false, [7200.0, 3000.0, 0.55], 100.0, 0.0),
    co("z", Kind::Fric, [300.0, 1400.0, 2400.0], true, [7200.0, 3000.0, 0.32], 75.0, 0.0),
    co("sh", Kind::Fric, [400.0, 1600.0, 2400.0], false, [3200.0, 1800.0, 0.55], 105.0, 0.0),
    co("zh", Kind::Fric, [300.0, 1500.0, 2400.0], true, [3200.0, 1800.0, 0.3], 80.0, 0.0),
    co("th", Kind::Fric, [400.0, 1500.0, 2500.0], false, [5600.0, 4000.0, 0.12], 80.0, 0.0),
    co("dh", Kind::Fric, [300.0, 1400.0, 2400.0], true, [5600.0, 4000.0, 0.08], 50.0, 0.0),
    co("p", Kind::Stop, [400.0, 1100.0, 2200.0], false, [1200.0, 2400.0, 0.3], 70.0, 0.0),
    co("b", Kind::Stop, [300.0, 1100.0, 2200.0], true, [1200.0, 2400.0, 0.22], 55.0, 0.0),
    co("t", Kind::Stop, [400.0, 1700.0, 2600.0], false, [4600.0, 3500.0, 0.42], 70.0, 0.0),
    co("d", Kind::Stop, [300.0, 1700.0, 2600.0], true, [4600.0, 3500.0, 0.3], 55.0, 0.0),
    co("k", Kind::Stop, [400.0, 1800.0, 2400.0], false, [2200.0, 1600.0, 0.4], 75.0, 0.0),
    co("g", Kind::Stop, [300.0, 1800.0, 2400.0], true, [2200.0, 1600.0, 0.28], 60.0, 0.0),
    co("ch", Kind::Affr, [400.0, 1700.0, 2500.0], false, [3400.0, 2000.0, 0.5], 110.0, 0.0),
    co("j", Kind::Affr, [300.0, 1600.0, 2500.0], true, [3400.0, 2000.0, 0.32], 90.0, 0.0),
    co("rr", Kind::Liquid, [400.0, 1500.0, 2500.0], true, [0.0, 0.0, 0.0], 28.0, 0.0),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    English,
    Japanese,
}

/// One parsed syllable: onset consonants, one or two vowels, coda consonants (NONE where unused).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Syl {
    pub onset: [u8; 3],
    pub nuc: [u8; 2],
    pub coda: [u8; 2],
}

impl Syl {
    pub const EMPTY: Syl = Syl { onset: [NONE; 3], nuc: [A, NONE], coda: [NONE; 2] };

    /// The syllable written out as phoneme symbols joined by dashes ("l-a", "sh-i-n").
    pub fn spelled(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        for &p in self.onset.iter().chain(self.nuc.iter()).chain(self.coda.iter()) {
            if p != NONE {
                parts.push(PHS[p as usize].sym);
            }
        }
        parts.join("-")
    }
}

const VOWEL_PAIRS: &[(&str, [u8; 2])] = &[
    ("ai", [A, IH]),
    ("ay", [E, I]),
    ("ei", [E, I]),
    ("ee", [I, NONE]),
    ("ea", [I, NONE]),
    ("oo", [U, NONE]),
    ("ou", [A, OO]),
    ("ow", [A, OO]),
    ("oy", [O, IH]),
    ("ie", [A, IH]),
    ("aw", [O, NONE]),
    ("au", [O, NONE]),
    ("ue", [U, NONE]),
    ("eu", [E, U]),
    ("ae", [AE, NONE]),
    ("uh", [UH, NONE]),
    ("ih", [IH, NONE]),
    ("er", [ER, NONE]),
    ("ax", [AX, NONE]),
];

const CONS2: &[(&str, u8)] = &[("ch", CH), ("sh", SH), ("zh", ZH), ("th", TH), ("dh", DH), ("ng", NG), ("ts", T)];
const CONS1: &[(char, u8)] = &[
    ('m', M), ('n', N), ('l', L), ('r', R), ('w', W), ('y', Y), ('h', H), ('f', F), ('v', V), ('s', S), ('z', Z),
    ('p', P), ('b', B), ('t', T), ('d', D), ('k', K), ('g', G), ('j', J), ('c', K), ('q', K), ('x', S),
];

fn single_vowel(c: char, lang: Lang) -> Option<u8> {
    let i = match c {
        'a' => 0,
        'e' => 1,
        'i' => 2,
        'o' => 3,
        'u' => 4,
        _ => return None,
    };
    Some(if lang == Lang::Japanese { JA + i } else { i })
}

/// Text to syllable. Letters that are not sounds are skipped; text with no vowel gets a neutral one.
pub fn parse(text: &str, lang: Lang) -> Syl {
    let s: Vec<char> = text.to_ascii_lowercase().chars().filter(|c| c.is_ascii_alphabetic()).collect();
    let mut syl = Syl { onset: [NONE; 3], nuc: [NONE; 2], coda: [NONE; 2] };
    let mut i = 0;
    let at = |i: usize, n: usize| -> String { s[i..(i + n).min(s.len())].iter().collect() };
    // Onset: consonants until a vowel starts.
    let mut n_on = 0;
    while i < s.len() {
        if single_vowel(s[i], lang).is_some() {
            break;
        }
        if let Some(&(_, id)) = CONS2.iter().find(|(k, _)| at(i, 2) == *k) {
            if n_on < 3 {
                syl.onset[n_on] = id;
                n_on += 1;
            }
            i += 2;
            continue;
        }
        if let Some(&(_, id)) = CONS1.iter().find(|(k, _)| *k == s[i]) {
            let id = if lang == Lang::Japanese && id == R { RR } else { id };
            if n_on < 3 {
                syl.onset[n_on] = id;
                n_on += 1;
            }
        }
        i += 1;
    }
    // Nucleus.
    if i < s.len() {
        let two = at(i, 2);
        let pair = if lang == Lang::English { VOWEL_PAIRS.iter().find(|(k, _)| two == *k) } else { None };
        if let Some(&(_, v)) = pair {
            syl.nuc = v;
            i += 2;
        } else if let Some(v) = single_vowel(s[i], lang) {
            syl.nuc[0] = v;
            i += 1;
            // A second, different vowel letter glides toward its own target (as in "ia").
            if i < s.len() {
                if let Some(v2) = single_vowel(s[i], lang) {
                    if v2 != v {
                        syl.nuc[1] = v2;
                        i += 1;
                    }
                }
            }
        }
    }
    if syl.nuc[0] == NONE {
        syl.nuc[0] = if lang == Lang::Japanese { JA } else { AX };
    }
    // Coda.
    let mut n_co = 0;
    while i < s.len() && n_co < 2 {
        if let Some(&(_, id)) = CONS2.iter().find(|(k, _)| at(i, 2) == *k) {
            syl.coda[n_co] = id;
            n_co += 1;
            i += 2;
            continue;
        }
        if let Some(&(_, id)) = CONS1.iter().find(|(k, _)| *k == s[i]) {
            syl.coda[n_co] = id;
            n_co += 1;
        }
        i += 1;
    }
    syl
}

/// Japanese-style rows (consonant onset, then a i u e o in gojuon order) and the English extras: the syllable
/// list the pads and the Syllable control choose from.
pub const JA_ROWS: &[&str] = &["", "k", "s", "t", "n", "h", "m", "y", "r", "w", "g", "z", "d", "b", "p", "j"];
const JA_VOWELS: [&str; 5] = ["a", "i", "u", "e", "o"];

pub fn syllable_names() -> Vec<(String, Lang)> {
    let mut v: Vec<(String, Lang)> = Vec::new();
    for row in JA_ROWS {
        for vow in JA_VOWELS {
            let name = match (*row, vow) {
                ("s", "i") => "shi".to_string(),
                ("t", "i") => "chi".to_string(),
                ("t", "u") => "tsu".to_string(),
                ("h", "u") => "fu".to_string(),
                ("z", "i") => "ji".to_string(),
                ("d", "i") => "di".to_string(),
                ("d", "u") => "du".to_string(),
                ("y", "i") | ("y", "e") | ("w", "i") | ("w", "u") | ("w", "e") => continue,
                (r, v2) => format!("{r}{v2}"),
            };
            if !v.iter().any(|(n, _)| *n == name) {
                v.push((name, Lang::Japanese));
            }
        }
    }
    v.push(("n".to_string(), Lang::Japanese));
    for e in [
        "la", "lo", "li", "le", "lu", "ya", "yo", "doo", "dum", "da", "ba", "ma", "mo", "no", "ray", "may", "say", "day", "hey", "oh", "ah", "ooh", "eh", "ay", "ow", "you", "I", "we", "me", "love", "stay",
        "mind", "one", "come", "home", "star", "night", "light", "high", "sky", "fly", "free", "dream", "heart", "sing", "bring", "sun", "run", "go", "so", "slow", "glow", "show", "thing", "ring", "yeah", "ha",
        "tra", "pra", "stra", "tik", "tok", "pop", "beep", "zap", "zoom", "vox", "shine", "cheer", "jam",
    ] {
        let lang = Lang::English;
        if !v.iter().any(|(n, l)| n == e && *l == lang) {
            v.push((e.to_string(), lang));
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syllables_parse_into_their_phonemes() {
        let la = parse("la", Lang::English);
        assert_eq!((la.onset[0], la.nuc[0], la.coda[0]), (L, A, NONE));
        let shin = parse("shin", Lang::English);
        assert_eq!((shin.onset[0], shin.nuc[0], shin.coda[0]), (SH, I, N));
        let stra = parse("stra", Lang::English);
        assert_eq!(&stra.onset, &[S, T, R]);
        let ay = parse("ay", Lang::English);
        assert_eq!(ay.nuc, [E, I]);
        let ra = parse("ra", Lang::Japanese);
        assert_eq!((ra.onset[0], ra.nuc[0]), (RR, JA));
        let star = parse("star", Lang::English);
        assert_eq!((star.onset[0], star.onset[1], star.nuc[0], star.coda[0]), (S, T, A, R));
        assert_eq!(parse("", Lang::English).nuc[0], AX, "no letters still gives a vowel");
        assert_eq!(parse("ng", Lang::English).nuc[0], AX);
    }

    #[test]
    fn every_listed_syllable_parses_to_a_real_syllable() {
        let names = syllable_names();
        assert!(names.len() >= 100, "{} syllables", names.len());
        for (n, lang) in names {
            let s = parse(&n, lang);
            assert!((s.nuc[0] as usize) < PHS.len() && PHS[s.nuc[0] as usize].kind == Kind::Vowel, "{n}");
            for p in s.onset.iter().chain(s.coda.iter()) {
                assert!(*p == NONE || (*p as usize) < PHS.len(), "{n}");
            }
        }
    }

    #[test]
    fn the_phoneme_table_is_laid_out_the_way_the_ids_say() {
        assert_eq!(PHS[RR as usize].sym, "rr");
        assert_eq!(PHS[SH as usize].sym, "sh");
        assert_eq!(PHS[JA as usize + 4].sym, "ju");
        assert_eq!(PHS[NG as usize].kind, Kind::Nasal);
        assert_eq!(PHS[CH as usize].kind, Kind::Affr);
    }
}
