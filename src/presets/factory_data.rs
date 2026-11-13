//! The factory banks compiled in. A new app's bank adds one line to the match and one to `IDS`.
//! The id is `base_id` of the shell name: "Wisp" -> wisp, "June-60" -> june_60, "Vocoder" -> vocoder.
//! (The Prophet, Hydra and Tessera keep their own stores and answer through `App::presets`.)
pub fn json(id: &str) -> Option<&'static str> {
    Some(match id {
        "vocoder" => include_str!("../../assets/presets/vocoder.json"),
        "colossus" => include_str!("../../assets/presets/colossus.json"),
        "june_60" => include_str!("../../assets/presets/june_60.json"),
        "wisp" => include_str!("../../assets/presets/wisp.json"),
        "braids" => include_str!("../../assets/presets/braids.json"),
        "plaits" => include_str!("../../assets/presets/plaits.json"),
        "elements" => include_str!("../../assets/presets/elements.json"),
        "rings" => include_str!("../../assets/presets/rings.json"),
        "trellis" => include_str!("../../assets/presets/trellis.json"),
        "analog_drums" => include_str!("../../assets/presets/analog_drums.json"),
        "clouds" => include_str!("../../assets/presets/clouds.json"),
        "emcee" => include_str!("../../assets/presets/emcee.json"),
        "beads" => include_str!("../../assets/presets/beads.json"),
        "dread" => include_str!("../../assets/presets/dread.json"),
        "sylph" => include_str!("../../assets/presets/sylph.json"),
        "pomplemouse" => include_str!("../../assets/presets/pomplemouse.json"),
        "circuits" => include_str!("../../assets/presets/circuits.json"),
        _ => return None,
    })
}

/// Every id that has a bank.
pub const IDS: &[&str] = &["vocoder", "colossus", "june_60", "wisp", "braids", "plaits", "elements", "rings", "trellis", "analog_drums", "clouds", "beads", "sylph", "emcee", "dread", "pomplemouse", "circuits"];
