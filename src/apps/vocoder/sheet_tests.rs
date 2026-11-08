//! The Vocoder's 13 built-in presets on the shell's preset sheet: same values, plus the sheet's categories.
use super::*;
use crate::presets::export::{self, Row};

fn app() -> VocoderApp {
    VocoderApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()))
}
const CATS: [&str; 5] = ["Starting Point", "Speech", "Character", "Pads & Texture", "Rhythm"];
/// Category and one-word character for Default and the 12 factory presets, in order.
const TAGS: [(&str, &str); 13] = [
    ("Starting Point", "neutral"),
    ("Character", "retro"),
    ("Speech", "clear"),
    ("Pads & Texture", "wide"),
    ("Speech", "breathy"),
    ("Character", "dark"),
    ("Character", "bright"),
    ("Character", "hollow"),
    ("Pads & Texture", "smooth"),
    ("Speech", "crisp"),
    ("Rhythm", "tight"),
    ("Pads & Texture", "airy"),
    ("Speech", "subtle"),
];
fn skip(l: &str) -> bool {
    l == "Preset"
}

#[test]
#[ignore]
fn export_the_bank() {
    let n = TAGS.len();
    let rows: Vec<Row> = (0..n).map(|i| {
        let p = presets::factory(i).unwrap();
        Row { name: p.name.into(), category: TAGS[i].0, character: TAGS[i].1, purpose: p.note.into() }
    }).collect();
    let vals: Vec<_> = (0..n).map(|i| { let mut a = app(); a.apply_preset(i); export::values(&a, &skip) }).collect();
    export::write_bank("vocoder", &CATS, &rows, &vals);
}

#[test]
fn the_sheet_loads_exactly_what_the_built_in_preset_row_loads() {
    for i in 0..TAGS.len() {
        let mut native = app();
        native.apply_preset(i);
        let mut sheet = app();
        export::load_from_bank("vocoder", &mut sheet, i);
        export::same_sound(&native, &sheet, &skip).unwrap_or_else(|e| panic!("preset {i} ({}): {e}", presets::factory(i).unwrap().name));
    }
}

#[test]
fn a_patch_saved_before_the_sheet_existed_still_loads() {
    let mut a = app();
    a.apply_preset(3);
    let saved = a.instance_params();
    let json = serde_json::to_string(&saved.iter().map(|p| (p.label.clone(), p.value.clone(), p.norm)).collect::<Vec<_>>()).unwrap();
    let back: Vec<(String, String, Option<f32>)> = serde_json::from_str(&json).unwrap();
    let params: Vec<crate::app::Param> = back.into_iter().map(|(label, value, norm)| crate::app::Param { label, value, norm }).collect();
    let mut b = app();
    b.restore_params(&params);
    export::same_sound(&a, &b, &|_| false).unwrap();
}
