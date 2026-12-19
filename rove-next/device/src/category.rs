//! How the instrument and effect lists are grouped and named on screen.
//!
//! Cartridges carry no category field, and the package format is core
//! territory, so the device groups them by the engine they run. An engine
//! nobody listed here lands in a catch-all group rather than vanishing.

/// Sound groups in the order the picker shows them.
pub const SOUNDS: [&str; 8] = [
    "Analog",
    "FM",
    "Wavetable & Chords",
    "Drums",
    "Strings & Bodies",
    "Noise & Texture",
    "Block patches",
    "Players",
];
pub const EFFECTS: [&str; 2] = ["Delay & Space", "Granular & Spectral"];
pub const MODULATORS: [&str; 2] = ["Envelopes", "Motion"];
const OTHER: &str = "Other";

pub fn of(engine: &str, kind: &str) -> &'static str {
    let group = match engine {
        "plaits_va" | "plaits_vcf" | "daisy_ladder" | "braids_fold" | "plaits_ws" | "plaits_pd"
        | "reference_poly" | "phase_instrument" => "Analog",
        "fm_six" | "plaits_fm" | "plaits_six_bass" | "plaits_six_keys" | "plaits_six_texture" => {
            "FM"
        }
        "plaits_wavetable" | "plaits_terrain" | "plaits_additive" | "plaits_chord" => {
            "Wavetable & Chords"
        }
        "plaits_bass_drum" | "plaits_snare_drum" | "plaits_hi_hat" | "sndkit_noise_percussion" => {
            "Drums"
        }
        "plaits_string"
        | "plaits_modal"
        | "plaits_string_machine"
        | "string_instrument"
        | "modal_instrument"
        | "rings_body"
        | "elements_body" => "Strings & Bodies",
        "plaits_noise" | "plaits_particle" | "plaits_grain" | "plaits_swarm" | "plaits_speech"
        | "plaits_chiptune" | "daisy_texture" | "warps_cross" => "Noise & Texture",
        "voice_patch" => "Block patches",
        "dj" => "Players",
        "stereo_delay" | "stereo_reverb" | "program_stereo" | "looper" => "Delay & Space",
        "cloud_grains" | "bead_grains" | "spectral_effect" | "texture_effect" | "morph_effect" => {
            "Granular & Spectral"
        }
        "adsr" => "Envelopes",
        _ if kind == "modulator" => "Motion",
        _ => OTHER,
    };
    // A group that does not belong to the cartridge's kind (an effect icon on
    // a synth engine, say) would hide it in the wrong list.
    if groups(kind).contains(&group) {
        group
    } else {
        OTHER
    }
}

/// Groups for one kind, in display order, ending with the catch-all.
pub fn groups(kind: &str) -> Vec<&'static str> {
    let named: &[&'static str] = match kind {
        "synth" => &SOUNDS,
        "effect" => &EFFECTS,
        _ => &MODULATORS,
    };
    named.iter().copied().chain([OTHER]).collect()
}

/// The function, not the brand: "ROVE FM Keys" shows as "FM Keys".
pub fn display_title(title: &str) -> String {
    let trimmed = title.trim();
    trimmed
        .strip_prefix("ROVE ")
        .or_else(|| trimmed.strip_prefix("Rove "))
        .map_or(trimmed, str::trim_start)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_brand_is_dropped_but_the_function_stays() {
        assert_eq!(display_title("ROVE FM Keys"), "FM Keys");
        assert_eq!(display_title("Stereo Delay"), "Stereo Delay");
        assert_eq!(display_title("ROVER"), "ROVER");
    }

    #[test]
    fn an_unknown_engine_is_grouped_not_lost() {
        assert_eq!(of("brand_new_engine", "synth"), "Other");
        assert_eq!(of("plaits_va", "synth"), "Analog");
        assert_eq!(of("plaits_va", "effect"), "Other");
    }
}
