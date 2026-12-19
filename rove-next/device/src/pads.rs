//! The 4x4 pad grid's lights. The hardware pads are RGB; they take the colour
//! of the app they play, mark the root notes, flash white-hot under a held
//! key, and glow with the app's output, so the grid always says what the
//! pads will play before you touch them.
use crate::messages::Snapshot;

pub const PADS: usize = 16;

/// One pad as shown: grid order, top-left first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pad {
    /// MIDI note the pad plays, `None` when the octave pushes it off the end.
    pub note: Option<u8>,
    pub rgb: [u8; 3],
    pub held: bool,
}

/// The note under a pad: chromatic from the bottom-left pad, four semitones
/// per row, as on most 4x4 grids (MPC layout), so a row is a major third.
pub fn note(index: usize, base: i32) -> Option<u8> {
    let row_from_bottom = 3 - (index / 4) as i32;
    let col = (index % 4) as i32;
    u8::try_from(base + row_from_bottom * 4 + col)
        .ok()
        .filter(|n| *n < 128)
}

/// Each instrument group has its own colour so the pads read at a glance.
fn group_rgb(group: &str) -> [u8; 3] {
    match group {
        "Analog" => [255, 122, 47],
        "FM" => [80, 156, 255],
        "Wavetable & Chords" => [168, 108, 255],
        "Strings & Bodies" => [232, 190, 112],
        "Noise & Texture" => [96, 206, 170],
        "Block patches" => [255, 84, 140],
        "Envelopes" | "Motion" => [255, 200, 64],
        _ => [210, 214, 222],
    }
}

/// Drum kits light every pad in its own hue: one pad, one sound.
fn drum_rgb(index: usize) -> [u8; 3] {
    hsv(index as f32 / PADS as f32, 0.75, 1.0)
}

fn hsv(h: f32, s: f32, v: f32) -> [u8; 3] {
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - f * s), v * (1.0 - (1.0 - f) * s));
    let (r, g, b) = match (i as i32).rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [r, g, b].map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8)
}

fn scale(rgb: [u8; 3], k: f32) -> [u8; 3] {
    rgb.map(|c| (f32::from(c) * k).round().clamp(0.0, 255.0) as u8)
}

fn toward_white(rgb: [u8; 3], k: f32) -> [u8; 3] {
    rgb.map(|c| (f32::from(c) + (255.0 - f32::from(c)) * k).round() as u8)
}

/// Unlit pads with nothing to play: just visible against the panel.
pub const DARK: [u8; 3] = [30, 33, 39];

pub fn grid(snap: &Snapshot, base: i32) -> [Pad; PADS] {
    if let Some(pads) = snap.dj_pads.filter(|_| snap.dj.is_some()) {
        let pads = crate::messages::DjPads { base, ..pads };
        return crate::dj_pads::grid(pads, &snap.decks, &snap.held);
    }
    if let Some(pads) = snap.launch_pads {
        let pads = crate::messages::LaunchPads { base, ..pads };
        let lights = crate::studio::launch_lights(&snap.studio.rows, pads);
        return std::array::from_fn(|i| {
            let note = note(i, base);
            let held = note.is_some_and(|n| snap.held.contains(&n));
            Pad {
                note,
                rgb: if held {
                    toward_white(lights[i], 0.5)
                } else {
                    lights[i]
                },
                held,
            }
        });
    }
    let player = snap.modules.iter().find(|m| m.pads && m.kind != "effect");
    let group = player.and_then(|m| {
        snap.catalog
            .iter()
            .find(|t| t.id == m.app)
            .map(|t| t.category.as_str())
    });
    let glow = player.map_or(0.0, |m| m.peak.clamp(0.0, 1.0));
    std::array::from_fn(|i| {
        let note = note(i, base);
        let held = note.is_some_and(|n| snap.held.contains(&n));
        let colour = match group {
            _ if note.is_none() => None,
            Some("Drums") => Some(drum_rgb(i)),
            Some(g) => Some(group_rgb(g)),
            None if player.is_some() => Some(group_rgb("")),
            None => None,
        };
        let rgb = match (colour, held) {
            (Some(c), true) => toward_white(c, 0.6),
            (None, true) => [235, 238, 242],
            (None, false) => DARK,
            (Some(c), false) => {
                let root = note.is_some_and(|n| n % 12 == 0);
                scale(c, if root { 0.55 } else { 0.26 } + 0.3 * glow)
            }
        };
        Pad { note, rgb, held }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bottom_left_pad_is_the_base_note_and_rows_climb_by_four() {
        assert_eq!(note(12, 48), Some(48));
        assert_eq!(note(15, 48), Some(51));
        assert_eq!(note(8, 48), Some(52));
        assert_eq!(note(3, 48), Some(63));
        assert_eq!(note(0, 120), None);
        assert_eq!(note(12, -1), None);
    }

    #[test]
    fn hues_cover_the_wheel() {
        assert_eq!(hsv(0.0, 1.0, 1.0), [255, 0, 0]);
        assert_eq!(hsv(1.0 / 3.0, 1.0, 1.0), [0, 255, 0]);
        assert_eq!(hsv(2.0 / 3.0, 1.0, 1.0), [0, 0, 255]);
    }
}
