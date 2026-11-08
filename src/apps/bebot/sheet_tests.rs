//! Wisp's (Bebot's) 8 built-in voices on the shell's preset sheet: same values, plus the sheet's categories.
use super::*;
use crate::presets::export::{self, Row};

const CATS: [&str; 4] = ["Voice", "Lead", "Bass", "Texture"];
/// Category, character and purpose for each voice, in `preset_name` order.
const TAGS: [(&str, &str, &str); 8] = [
    ("Voice", "default", "The starting voice: a saw wave with the default scale, effects and echo."),
    ("Lead", "thin", "A pulse wave at 23% width with some resonance: a thin, reedy lead."),
    ("Lead", "pure", "A sine wave with free tuning and a little echo, for whistling glides."),
    ("Voice", "wide", "A PWM wave with chorus and a 3.5 kHz cutoff: a soft, wide choir."),
    ("Lead", "squelchy", "A resonant saw with overdrive and some echo, for acid-style lines."),
    ("Bass", "low", "A low saw with a narrow span, no chorus or echo and a short release, for bass lines."),
    ("Texture", "drifting", "A slow attack and long release with chorus and echo: a soft, drifting voice."),
    ("Texture", "broken", "Free tuning over a wide span with heavy overdrive: chattering effects."),
];

fn app() -> BebotApp {
    BebotApp::new(Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), Arc::new(ModBus::new()))
}

#[test]
#[ignore]
fn export_the_bank() {
    let rows: Vec<Row> = (0..TAGS.len()).map(|i| {
        let mut a = app();
        a.load_factory(i);
        Row { name: a.preset_name().into(), category: TAGS[i].0, character: TAGS[i].1, purpose: TAGS[i].2.into() }
    }).collect();
    let vals: Vec<_> = (0..TAGS.len()).map(|i| { let mut a = app(); a.load_factory(i); export::values(&a, &|_| false) }).collect();
    export::write_bank("wisp", &CATS, &rows, &vals);
}

#[test]
fn the_sheet_loads_exactly_what_the_preset_row_loads() {
    for i in 0..TAGS.len() {
        let mut native = app();
        native.load_factory(i);
        let mut sheet = app();
        export::load_from_bank("wisp", &mut sheet, i);
        export::same_sound(&native, &sheet, &|_| false).unwrap_or_else(|e| panic!("voice {i} ({}): {e}", native.preset_name()));
    }
}

#[test]
fn a_patch_saved_before_the_sheet_existed_still_loads() {
    let mut a = app();
    a.load_factory(4);
    let saved = a.instance_params();
    let mut b = app();
    b.restore_params(&saved);
    export::same_sound(&a, &b, &|_| false).unwrap();
}
