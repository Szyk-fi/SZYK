//! SYLPH's phrase library: short lyric + melody lines the voice sings by itself, locked to the project clock.
//!
//! A phrase is written as notes `name:beats:syllable` separated by spaces (`c4:1:twin`, `f#3:0.5:la`), with rests
//! `r:beats`. A `^` in front of the syllable scoops up into the note and a `_` after it lets the pitch fall away at
//! the end. Every phrase is in C and is moved by the Key control. The traditional tunes are public domain; the rest
//! are SYLPH's own.
use super::phonemes::{parse, Lang, Syl};

pub struct Song {
    pub name: &'static str,
    pub cat: &'static str,
    pub tag: &'static str,
    pub purpose: &'static str,
    pub lang: Lang,
    pub notes: &'static str,
}

const EN: Lang = Lang::English;
const JA: Lang = Lang::Japanese;

pub const SONGS: &[Song] = &[
    Song { name: "Little Star", cat: "Tunes", tag: "classic", purpose: "The nursery tune, to hear the words come out clearly", lang: EN,
        notes: "c4:1:twin c4:1:kul g4:1:twin g4:1:kul a4:1:lit a4:1:tul g4:2:star f4:1:how f4:1:I e4:1:won e4:1:der d4:1:what d4:1:you c4:2:are" },
    Song { name: "Ode Ahh", cat: "Tunes", tag: "choral", purpose: "A famous choral line sung on one open vowel", lang: EN,
        notes: "e4:1:ah e4:1:ah f4:1:ah g4:1:ah g4:1:ah f4:1:ah e4:1:ah d4:1:ah c4:1:ah c4:1:ah d4:1:ah e4:1:ah e4:1.5:ah d4:0.5:ah d4:2:ah" },
    Song { name: "Row Along", cat: "Tunes", tag: "round", purpose: "A rowing round: good for the choir stack", lang: EN,
        notes: "c4:1:row c4:1:row c4:0.75:row d4:0.25:your e4:1:boat e4:0.75:gen d4:0.25:tly e4:0.75:down f4:0.25:the g4:2:stream" },
    Song { name: "Brother Round", cat: "Tunes", tag: "round", purpose: "A French round in four short lines", lang: EN,
        notes: "c4:1:fray d4:1:ray e4:1:zha c4:1:kay c4:1:fray d4:1:ray e4:1:zha c4:1:kay e4:1:dor f4:1:may g4:2:voo e4:1:dor f4:1:may g4:2:voo" },
    Song { name: "Grace Line", cat: "Tunes", tag: "hymn", purpose: "A slow hymn tune for the soft voice", lang: EN,
        notes: "g3:1:a c4:2:ma e4:0.5:zing c4:0.5:grace e4:2:how d4:1:sweet c4:2:the a3:1:sound g3:3:that" },
    Song { name: "Old Friends", cat: "Tunes", tag: "folk", purpose: "A New Year parting song", lang: EN,
        notes: "g3:1:should c4:1.5:old c4:0.5:ac c4:1:quain e4:1:tance d4:1.5:be d4:0.5:for d4:1:got e4:0.5:and d4:0.5:ne c4:1:ver c4:0.5:brought e4:0.5:to g4:2:mind" },
    Song { name: "Sakura Sky", cat: "Japanese", tag: "folk", purpose: "A spring song in the Japanese syllable set", lang: JA,
        notes: "a4:1:sa a4:1:ku b4:2:ra a4:1:sa a4:1:ku b4:2:ra a4:1:ya b4:1:yo c5:1:i b4:1:no a4:1:so b4:1:ra a4:2:wa" },
    Song { name: "Kawaii Run", cat: "Japanese", tag: "bright", purpose: "A fast bouncing line of open syllables", lang: JA,
        notes: "e5:0.5:ka d5:0.5:wa c5:0.5:i a4:0.5:ta g4:0.5:ki a4:0.5:ra c5:0.5:me e5:0.5:ku g5:0.5:su e5:0.5:ra c5:0.5:ma a4:0.5:ta g4:1:te e4:1:ne" },
    Song { name: "Moon Gate", cat: "Japanese", tag: "calm", purpose: "A slow pentatonic phrase, long vowels", lang: JA,
        notes: "d4:2:tsu e4:1:ki g4:1:no a4:2:mo g4:1:ri e4:1:o d4:2:mi r:1 a3:1:na" },
    Song { name: "Neon Rise", cat: "Pop", tag: "hook", purpose: "A rising pop hook on short words", lang: EN,
        notes: "e4:0.5:stay a4:1:with c5:1:me a4:0.5:in g4:1:the e4:1:night e4:0.5:keep a4:1:the c5:1:light d5:0.5:on e5:3:high" },
    Song { name: "Glass Heart", cat: "Pop", tag: "tender", purpose: "A breathy chorus line for the glass voice", lang: EN,
        notes: "a4:1.5:you g4:0.5:are e4:1:my d4:1:glass e4:1.5:heart g4:0.5:and a4:1:I c5:1:sing a4:4:free_" },
    Song { name: "Skyline", cat: "Pop", tag: "anthem", purpose: "An anthem phrase with a scoop into the top note", lang: EN,
        notes: "c4:1:we e4:1:fly g4:1:through g4:1:the ^c5:3:sky r:1 d5:1:oh c5:1:oh g4:2:oh" },
    Song { name: "Dream Loop", cat: "Pop", tag: "dreamy", purpose: "A looping, floating line for pad-like singing", lang: EN,
        notes: "e4:2:dream g4:2:slow b4:2:glow g4:2:go d4:2:dream f4:2:slow a4:2:glow f4:2:go" },
    Song { name: "Ooh Pad", cat: "Choir", tag: "pad", purpose: "Long chords-of-one-note oohs to sit under a mix", lang: EN,
        notes: "c4:4:ooh e4:4:ooh g4:4:ooh e4:4:ooh" },
    Song { name: "Choir Rise", cat: "Choir", tag: "swell", purpose: "A slow rising ahh with the choir on", lang: EN,
        notes: "c4:2:ah d4:2:ah e4:2:ah g4:2:ah a4:2:ah c5:4:ah" },
    Song { name: "Amen Fall", cat: "Choir", tag: "sacred", purpose: "A falling amen cadence", lang: EN,
        notes: "g4:2:ah f4:1:may e4:1:nay d4:2:ee c4:4:men_" },
    Song { name: "Night Vocalise", cat: "Vocalise", tag: "wordless", purpose: "A wordless la-la line to hear vibrato and glide", lang: EN,
        notes: "a3:2:la c4:1:la e4:1:la a4:3:la g4:1:la e4:2:la d4:2:la c4:4:la" },
    Song { name: "Scoop Waltz", cat: "Vocalise", tag: "slides", purpose: "A waltz feel with a scoop on every phrase start", lang: EN,
        notes: "^c4:1:doo e4:1:doo g4:1:doo ^c5:2:doo g4:1:doo ^a4:1:doo f4:1:doo d4:2:doo" },
    Song { name: "Scat Run", cat: "Vocalise", tag: "quick", purpose: "Fast syllable hopping across the scale", lang: EN,
        notes: "c4:0.5:da e4:0.5:ba g4:0.5:da e4:0.5:ba c5:0.5:da g4:0.5:ba e4:0.5:da c4:0.5:ba d4:0.5:ta f4:0.5:ka a4:0.5:ta f4:0.5:ka d5:1:tik" },
    Song { name: "Low Chant", cat: "Chant", tag: "deep", purpose: "A low repeating call for the deep voice", lang: EN,
        notes: "c3:1:hey c3:1:oh g2:1:hey g2:1:oh a2:1:hey a2:1:oh f2:2:go" },
    Song { name: "March Words", cat: "Chant", tag: "rhythmic", purpose: "Four punchy words on the beat", lang: EN,
        notes: "c4:0.5:tik r:0.5 c4:0.5:tok r:0.5 e4:0.5:pop r:0.5 g4:0.5:zap r:0.5 c5:1:zoom c5:1:zoom" },
    Song { name: "Robot Hello", cat: "Robot", tag: "vocoder", purpose: "A flat, stepped robot greeting", lang: EN,
        notes: "c4:1:hey e4:1:you g4:1:we c5:1:are a4:2:one g4:1:ha f4:1:ha e4:2:ha" },
    Song { name: "Beep Code", cat: "Robot", tag: "arp", purpose: "An arpeggio of beeps, tight and mechanical", lang: EN,
        notes: "c4:0.5:beep e4:0.5:beep g4:0.5:beep c5:0.5:beep g4:0.5:beep e4:0.5:beep c4:0.5:beep g3:0.5:beep" },
    Song { name: "Cheer Jam", cat: "Chant", tag: "party", purpose: "A short crowd-cheer shout, up and down", lang: EN,
        notes: "g4:0.5:yeah g4:0.5:yeah c5:1:cheer r:0.5 e5:0.5:jam c5:1:jam g4:2:yeah_" },
    Song { name: "Slow Home", cat: "Pop", tag: "ballad", purpose: "A soft ballad line with breathy low notes", lang: EN,
        notes: "g3:1.5:take c4:0.5:me d4:2:home e4:1.5:where g4:0.5:I f4:2:be d4:1:love c4:3:you_" },
];

#[derive(Clone)]
pub struct PNote {
    pub start: f32,
    pub len: f32,
    pub midi: i32,
    pub syl: Syl,
    pub flags: u8,
    pub text: String,
}

#[derive(Clone)]
pub struct Phrase {
    pub name: &'static str,
    pub notes: Vec<PNote>,
    /// Loop length in beats.
    pub beats: f32,
}

fn note_midi(s: &str) -> Option<i32> {
    let b = s.as_bytes();
    let base = match *b.first()? {
        b'c' => 0,
        b'd' => 2,
        b'e' => 4,
        b'f' => 5,
        b'g' => 7,
        b'a' => 9,
        b'b' => 11,
        _ => return None,
    };
    let mut i = 1;
    let mut acc = 0;
    if i < b.len() && b[i] == b'#' {
        acc = 1;
        i += 1;
    } else if i < b.len() && b[i] == b'b' {
        acc = -1;
        i += 1;
    }
    let oct: i32 = s[i..].parse().ok()?;
    Some(12 * (oct + 1) + base + acc)
}

pub fn compile(song: &'static Song) -> Phrase {
    let mut notes = Vec::new();
    let mut t = 0.0f32;
    for tok in song.notes.split_whitespace() {
        let mut it = tok.split(':');
        let n = it.next().unwrap_or("");
        let beats: f32 = it.next().and_then(|x| x.parse().ok()).unwrap_or(1.0);
        if n == "r" {
            t += beats;
            continue;
        }
        let Some(midi) = note_midi(n) else { continue };
        let mut text = it.next().unwrap_or("la").to_string();
        let mut flags = 0u8;
        if text.starts_with('^') {
            flags |= super::engine::FLAG_SCOOP;
            text.remove(0);
        }
        if text.ends_with('_') {
            flags |= super::engine::FLAG_FALL;
            text.pop();
        }
        notes.push(PNote { start: t, len: beats, midi, syl: parse(&text, song.lang), flags, text });
        t += beats;
    }
    Phrase { name: song.name, notes, beats: t.max(1.0) }
}

pub fn library() -> Vec<Phrase> {
    SONGS.iter().map(compile).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_phrase_compiles_to_singable_notes() {
        for s in SONGS {
            let p = compile(s);
            assert!(p.notes.len() >= 4, "{} has too few notes", s.name);
            assert!(p.beats >= 4.0 && p.beats <= 32.0, "{} is {} beats", s.name, p.beats);
            for n in &p.notes {
                assert!((36 - 12..=96).contains(&n.midi), "{} has note {}", s.name, n.midi);
                assert!(n.len > 0.0);
            }
            assert!(!s.purpose.is_empty() && !s.cat.is_empty() && !s.tag.is_empty());
        }
        assert!(SONGS.len() >= 24);
    }
}
