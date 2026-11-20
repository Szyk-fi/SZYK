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
        "membrane" => include_str!("../../assets/presets/membrane.json"),
        "murmur" => include_str!("../../assets/presets/murmur.json"),
        "bent" => include_str!("../../assets/presets/bent.json"),
        "graft" => include_str!("../../assets/presets/graft.json"),
        "plate" => include_str!("../../assets/presets/plate.json"),
        "throat" => include_str!("../../assets/presets/throat.json"),
        "flock" => include_str!("../../assets/presets/flock.json"),
        "kepler" => include_str!("../../assets/presets/kepler.json"),
        "strange" => include_str!("../../assets/presets/strange.json"),
        "monsoon" => include_str!("../../assets/presets/monsoon.json"),
        "biome" => include_str!("../../assets/presets/biome.json"),
        "tank" => include_str!("../../assets/presets/tank.json"),
        "gearbox" => include_str!("../../assets/presets/gearbox.json"),
        "terrain" => include_str!("../../assets/presets/terrain.json"),
        "conductor" => include_str!("../../assets/presets/conductor.json"),
        "duet" => include_str!("../../assets/presets/duet.json"),
        "gesture" => include_str!("../../assets/presets/gesture.json"),
        "contour" => include_str!("../../assets/presets/contour.json"),
        "compare" => include_str!("../../assets/presets/compare.json"),
        "skyveil" => include_str!("../../assets/presets/skyveil.json"),
        "constellation" => include_str!("../../assets/presets/constellation.json"),
        "orrery" => include_str!("../../assets/presets/orrery.json"),
        "vantage" => include_str!("../../assets/presets/vantage.json"),
        "chisel" => include_str!("../../assets/presets/chisel.json"),
        "nibble" => include_str!("../../assets/presets/nibble.json"),
        "fabula" => include_str!("../../assets/presets/fabula.json"),
        _ => return None,
    })
}

/// Every id that has a bank.
pub const IDS: &[&str] = &["vocoder", "colossus", "june_60", "wisp", "braids", "plaits", "elements", "rings", "trellis", "analog_drums", "clouds", "beads", "sylph", "emcee", "dread", "pomplemouse", "circuits", "membrane", "murmur", "bent", "graft", "plate", "throat", "flock", "kepler", "strange", "monsoon", "biome", "tank", "gearbox", "terrain", "conductor", "duet", "gesture", "contour", "compare", "skyveil", "constellation", "orrery", "vantage", "chisel", "nibble", "fabula"];
