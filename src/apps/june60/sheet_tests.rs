//! June-60's 12 built-in patches on the shell's preset sheet: same values, plus the sheet's categories.
use super::*;
use crate::presets::export::{self, Row};

fn app() -> June60App {
    June60App::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()))
}
const CATS: [&str; 8] = ["Starting Point", "Bass", "Lead", "Pad", "Keys", "Pluck", "Brass & Organ", "Texture & FX"];
/// Category, character and purpose for each patch, in `PATCHES` order.
const TAGS: [(&str, &str, &str); 12] = [
    ("Starting Point", "plain", "The plain starting patch: every control at its default, to build a sound from."),
    ("Brass & Organ", "bold", "A bright saw-and-pulse brass whose filter swells, for stabs and held chords."),
    ("Pad", "lush", "Slow strings with moving pulse width and chorus II, for sustained chords."),
    ("Pad", "warm", "A warm, slow pad with a sub oscillator and chorus II, for ambient beds."),
    ("Bass", "deep", "A pulse and sub bass at 16' with a short filter envelope, for lines under a kick."),
    ("Pluck", "snappy", "A short plucked pulse with a fast decay and chorus I, for melodies."),
    ("Lead", "thick", "A hard saw lead with sub, portamento and delayed vibrato, for solos."),
    ("Bass", "moving", "A saw and sub with the filter wobbled by the LFO, for dub and bass-music lines."),
    ("Brass & Organ", "steady", "A full pulse-and-sub organ with the VCA on gate, for chords and drones."),
    ("Texture & FX", "rising", "A resonant filter sweep over a saw and pulse, for build-ups."),
    ("Texture & FX", "airy", "Resonant noise with slow LFO motion, for wind and breath effects."),
    ("Keys", "mellow", "A soft pulse electric piano with a high-pass and chorus I, for chords."),
];
/// The controls a patch change leaves alone, by label.
fn skip(l: &str) -> bool {
    (0..N).any(|i| patch_keeps(i) && CTLS[i].name == l)
}

#[test]
#[ignore]
fn export_the_bank() {
    let rows: Vec<Row> = (0..PATCHES.len()).map(|i| Row { name: PATCHES[i].0.into(), category: TAGS[i].0, character: TAGS[i].1, purpose: TAGS[i].2.into() }).collect();
    let vals: Vec<_> = (0..PATCHES.len()).map(|i| { let mut a = app(); a.load_patch(i); export::values(&a, &skip) }).collect();
    export::write_bank("june_60", &CATS, &rows, &vals);
}

#[test]
fn the_sheet_loads_exactly_what_the_patch_row_loads() {
    for i in 0..PATCHES.len() {
        let mut native = app();
        native.load_patch(i);
        let mut sheet = app();
        export::load_from_bank("june_60", &mut sheet, i);
        let n = export::values(&native, &skip).len();
        assert!(n >= 25, "{n} controls reach the sheet");
        export::same_sound(&native, &sheet, &skip).unwrap_or_else(|e| panic!("patch {i} ({}): {e}", PATCHES[i].0));
    }
}

#[test]
fn a_patch_saved_before_the_sheet_existed_still_loads() {
    let mut a = app();
    a.load_patch(5);
    let saved = a.instance_params();
    let mut b = app();
    b.restore_params(&saved);
    export::same_sound(&a, &b, &|_| false).unwrap();
}
