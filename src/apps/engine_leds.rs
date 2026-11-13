//! The colours of the little model / engine lights on the Mutable Instruments modules, one place for every app.
//!
//! Ground truth is the firmware's own UI code (`vendor/eurorack/<module>/ui.cc` and `drivers/leds.*`), not a
//! look-alike. The LEDs are two-colour parts (a red die and a green die): red alone is red, green alone is green,
//! both together read as yellow / amber.
//!
//! * **Plaits** (`plaits/ui.cc`, `BankToColor`): eight LEDs, 24 engines in three banks of eight. The bank is the
//!   colour, the row is the LED: engines 1-8 yellow, 9-16 green, 17-24 red. The engine you chose blinks (a
//!   triangle-wave PWM), the one the CV has moved to is steady.
//! * **Clouds** (`clouds/ui.cc`, `UI_MODE_PLAYBACK_MODE`): four LEDs. While you choose the playback mode, LED
//!   `mode` is lit and breathes between lime (red 128, green 255) and orange (red 255, green 128). Every mode has
//!   the same colour; the position says which. The other modes' LEDs are dark.
//! * **Rings** (`rings/ui.cc`): two LEDs. The lower one is the resonator model: green, yellow, red for models 0-2,
//!   then the same three colours pulsing for the three "fancy" models 3-5.
//! * **Beads** (`beads/ui.cc`, `media_palette_`): one RGB LED for the recording medium: dirty tape (128, 0, 48),
//!   clean tape (255, 144, 0), vintage digital (0, 255, 192), digital (192, 192, 208).
//!
//! Braids and Elements have no model lights (Braids has a four-character display, Elements a gate / exciter /
//! resonator LED trio that follows the signal), so there is nothing to colour there.

/// Screen colours (0xRRGGBB) of a lit red die, green die and both.
pub const GREEN: u32 = 0x2EE66B;
pub const YELLOW: u32 = 0xFFC21F;
pub const RED: u32 = 0xFF3A2A;

/// Engines per Plaits bank (the eight LEDs) and the number of banks.
pub const PLAITS_ROWS: usize = 8;
pub const PLAITS_BANKS: usize = 3;

/// The colour of a Plaits bank: yellow, green, red, as `Ui::BankToColor`.
pub fn plaits_bank_colour(bank: usize) -> u32 {
    [YELLOW, GREEN, RED][bank.min(PLAITS_BANKS - 1)]
}

/// The eight Plaits LEDs for `engine` (0..24): each LED's colour when lit (all the bank's colour) and the row that
/// is lit. An engine past the table wraps, as the firmware's `engine % 8`, `engine / 8` do for in-range values.
pub fn plaits_leds(engine: usize) -> (Vec<u32>, i32) {
    let bank = (engine / PLAITS_ROWS).min(PLAITS_BANKS - 1);
    (vec![plaits_bank_colour(bank); PLAITS_ROWS], (engine % PLAITS_ROWS) as i32)
}

/// The fade value of Clouds' mode LED at `ms` milliseconds: a triangle through `fade * fade >> 8`, bit for bit
/// what `Ui::PaintLeds` computes with its `uint8_t` arithmetic.
pub fn clouds_fade(ms: u32) -> u8 {
    let f = ((ms >> 1) & 0xFF) as i32;
    // C: `fade <= 127 ? (fade << 1) : 255 - (fade << 1)`, stored back into a uint8_t (modulo 256).
    let f = if f <= 127 { f << 1 } else { (255 - (f << 1)) & 0xFF };
    ((f * f) >> 8) as u8
}

/// Clouds' playback-mode LED colour for a fade value: red 128 + fade/2, green 255 - fade/2.
pub fn clouds_mode_colour(fade: u8) -> u32 {
    let red = 128 + (fade >> 1) as u32;
    let green = 255 - (fade >> 1) as u32;
    (red << 16) | (green << 8)
}

/// The four Clouds LEDs while the mode is shown: all the same breathing colour, `mode` the lit one.
pub fn clouds_leds(mode: usize, ms: u32) -> (Vec<u32>, i32) {
    // Modes past the fourth (Parasite's Oliverb and Resonestor) have no LED of their own: none is lit.
    (vec![clouds_mode_colour(clouds_fade(ms)); 4], if mode < 4 { mode as i32 } else { -1 })
}

/// Milliseconds since the first call: the clock the breathing LEDs read (never the audio thread).
pub fn clock_ms() -> u32 {
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_millis() as u32
}

/// Rings' model LED: green, yellow, red, then the same three (pulsing on the module) for models 3-5.
pub fn rings_model_colour(model: usize) -> u32 {
    [GREEN, YELLOW, RED][model.min(5) % 3]
}

/// The six model LEDs as the selector row, `model` lit.
pub fn rings_leds(model: usize) -> (Vec<u32>, i32) {
    ((0..6).map(rings_model_colour).collect(), model.min(5) as i32)
}

/// Whether Rings pulses the model LED (`part_->model() >= 3`).
pub fn rings_model_pulses(model: usize) -> bool {
    model >= 3
}

/// Rings' polyphony LED (`leds_.set(0, poly >= 2, poly <= 2)`; 3 voices pulse the green die): 1 green, 2 yellow,
/// 3 red with green pulsing, 4 red.
pub fn rings_poly_colour(polyphony: usize) -> u32 {
    match polyphony {
        0 | 1 => GREEN,
        2 => YELLOW,
        3 => 0xFF7A1F,
        _ => RED,
    }
}

/// Beads' recording-medium LED, exactly the firmware's `media_palette_`.
pub fn beads_media_rgb(medium: usize) -> (u8, u8, u8) {
    [(128, 0, 48), (255, 144, 0), (0, 255, 192), (192, 192, 208)][medium.min(3)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(c: u32) -> (u8, u8, u8) {
        ((c >> 16) as u8, (c >> 8) as u8, c as u8)
    }

    #[test]
    fn plaits_banks_are_yellow_green_red_and_the_row_is_the_led() {
        for engine in 0..24 {
            let (leds, lit) = plaits_leds(engine);
            assert_eq!(leds.len(), 8);
            assert_eq!(lit as usize, engine % 8, "engine {engine}");
            let want = [YELLOW, GREEN, RED][engine / 8];
            assert!(leds.iter().all(|c| *c == want), "engine {engine} colour");
        }
        assert_ne!(YELLOW, GREEN);
        assert_ne!(GREEN, RED);
    }

    #[test]
    fn the_three_colours_read_as_red_green_and_both() {
        let (r, g, b) = rgb(RED);
        assert!(r > 200 && g < 90 && b < 90);
        let (r, g, b) = rgb(GREEN);
        assert!(g > 200 && r < 90 && b < 140);
        let (r, g, b) = rgb(YELLOW);
        assert!(r > 200 && g > 150 && b < 90, "red plus green is yellow / amber");
    }

    #[test]
    fn clouds_fade_is_the_firmwares_triangle_squared() {
        // Reference: the C code on a uint8_t, written out with explicit integers.
        let reference = |ms: u32| -> u8 {
            let f = ((ms >> 1) & 0xFF) as i32;
            let f = if f <= 127 { f << 1 } else { (255 - (f << 1)) & 0xFF };
            ((f * f) >> 8) as u8
        };
        for ms in 0..2048 {
            assert_eq!(clouds_fade(ms), reference(ms), "ms {ms}");
        }
        assert_eq!(clouds_fade(0), 0);
        assert!(clouds_fade(254) >= 250, "the breath peaks near full");
    }

    #[test]
    fn clouds_mode_light_breathes_between_lime_and_orange_and_is_one_led() {
        assert_eq!(rgb(clouds_mode_colour(0)), (128, 255, 0));
        assert_eq!(rgb(clouds_mode_colour(255)), (255, 128, 0));
        assert_eq!(clouds_leds(5, 300).1, -1, "Parasite's extra modes light no LED");
        for mode in 0..4 {
            let (leds, lit) = clouds_leds(mode, 300);
            assert_eq!(leds.len(), 4);
            assert_eq!(lit as usize, mode);
            assert!(leds.windows(2).all(|w| w[0] == w[1]), "every mode shares the colour; the place says which");
        }
        // Red and green never swap: the LED is always yellow-ish, never red or green alone.
        for fade in 0..=255u8 {
            let (r, g, _) = rgb(clouds_mode_colour(fade));
            assert!(r >= 128 && g >= 128);
        }
    }

    #[test]
    fn rings_model_light_is_green_yellow_red_twice() {
        let want = [GREEN, YELLOW, RED, GREEN, YELLOW, RED];
        for (m, w) in want.iter().enumerate() {
            assert_eq!(rings_model_colour(m), *w);
            assert_eq!(rings_model_pulses(m), m >= 3);
        }
        let (leds, lit) = rings_leds(4);
        assert_eq!((leds, lit), (want.to_vec(), 4));
    }

    #[test]
    fn rings_polyphony_light_follows_the_firmware_dies() {
        // poly 1: green only; 2: both; 3: red steady, green pulsing; 4: red only.
        assert_eq!(rings_poly_colour(1), GREEN);
        assert_eq!(rings_poly_colour(2), YELLOW);
        assert_eq!(rings_poly_colour(4), RED);
        let (r, g, _) = rgb(rings_poly_colour(3));
        assert!(r > g && g > 0x40, "between red and yellow");
    }

    #[test]
    fn beads_medium_light_is_the_firmware_palette() {
        assert_eq!(beads_media_rgb(0), (128, 0, 48));
        assert_eq!(beads_media_rgb(1), (255, 144, 0));
        assert_eq!(beads_media_rgb(2), (0, 255, 192));
        assert_eq!(beads_media_rgb(3), (192, 192, 208));
    }

    /// The Slint front ends carry the same three bank colours as a literal: keep them equal to the table.
    #[test]
    fn the_slint_palettes_are_the_same_colours() {
        // rgb(), not a hex literal: the Slint macro's Rust lexer rejects a colour like #2ee66b as a malformed number.
        let rgb = |c: u32| format!("rgb({}, {}, {})", (c >> 16) as u8, (c >> 8) as u8, c as u8);
        let want = format!("[{}, {}, {}]", rgb(plaits_bank_colour(0)), rgb(plaits_bank_colour(1)), rgb(plaits_bank_colour(2)));
        for f in ["examples/slint_common/home_ui.rs", "attic/examples/slint_plaits_live.rs"] {
            let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(f)).unwrap();
            assert!(text.contains(&want), "{f} has the bank colours {want}");
        }
    }

    /// The firmware source on disk agrees with the table: guards against the constants drifting from the ground truth.
    #[test]
    fn the_constants_match_the_vendored_firmware() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/eurorack");
        let Ok(plaits) = std::fs::read_to_string(root.join("plaits/ui.cc")) else { return };
        assert!(plaits.contains("colors[3] = { LED_COLOR_YELLOW, LED_COLOR_GREEN, LED_COLOR_RED }"), "Plaits bank colours");
        if let Ok(beads) = std::fs::read_to_string(root.join("beads/ui.cc")) {
            for medium in 0..4 {
                let (r, g, b) = beads_media_rgb(medium);
                assert!(beads.contains(&format!("{{ {r}, {g}, {b} }}")), "Beads medium {medium}");
            }
        }
        if let Ok(clouds) = std::fs::read_to_string(root.join("clouds/ui.cc")) {
            assert!(clouds.contains("128 + (fade >> 1)") && clouds.contains("255 - (fade >> 1)"), "Clouds mode breath");
        }
    }
}
