//! The hardware pads while the DJ screen shows. In perform the grid splits
//! down the middle: the left two columns are deck A's eight pads, the right
//! two deck B's, each deck in its own pad mode, so both hands play at once.
//! A deck in chop takes the whole grid: sixteen pads, sixteen one-beat
//! slices, read like a page (top-left is slice 1).
//!
//! Pads light in the deck's colour only where they will do something, at
//! full strength while held or while their thing is live (the loop that is
//! running, the slice under the head), so the grid says what it will play.
use crate::{
    messages::{DeckView, DjPads},
    pads::{Pad, DARK, PADS},
};
use rove_runtime::dj_app::dj;

pub const CUES: u8 = 0;
pub const LOOP: u8 = 1;
pub const CHOP: u8 = 2;
pub const ROLL: u8 = 3;
pub const MODES: [&str; 4] = ["CUES", "LOOP", "CHOP", "ROLL"];

/// Beat loop and roll lengths, pad 1..8: short at the top, long at the bottom
/// reads wrong on a grid you look down at, so they climb in reading order.
pub const LOOP_BEATS: [f32; 8] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0];
pub const ROLL_BEATS: [f32; 8] = [1.0 / 32.0, 1.0 / 16.0, 0.125, 0.25, 0.5, 1.0, 2.0, 4.0];

/// Acid for deck A, ultraviolet for B: the Signal colours on screen.
pub const DECK_RGB: [[u8; 3]; 2] = [[198, 255, 26], [147, 116, 255]];

/// What one pad does: on which deck, which command, the value on press, and
/// the value on release when letting go undoes it (slices and rolls).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Action {
    pub deck: usize,
    pub what: u32,
    pub press: f32,
    pub release: Option<f32>,
}

/// The deck in chop, which then owns all sixteen pads.
pub fn chop_deck(pads: DjPads) -> Option<usize> {
    pads.modes.iter().position(|&m| m == CHOP)
}

/// Pad (grid order, top-left first) to its deck and its number on that deck:
/// 1..16 in chop, else 1..8 within the deck's half.
pub fn slot(pads: DjPads, index: usize) -> (usize, usize) {
    if let Some(deck) = chop_deck(pads) {
        return (deck, index + 1);
    }
    let (row, col) = (index / 4, index % 4);
    (col / 2, row * 2 + col % 2 + 1)
}

pub fn action(pads: DjPads, index: usize) -> Option<Action> {
    if index >= PADS {
        return None;
    }
    let (deck, n) = slot(pads, index);
    let (what, press, release) = match pads.modes[deck] {
        CUES => (dj::HOT_CUE, n as f32, None),
        LOOP => (dj::BEAT_LOOP, LOOP_BEATS[n - 1], None),
        CHOP => (dj::SLICE, n as f32, Some(0.0)),
        ROLL => (dj::ROLL, ROLL_BEATS[n - 1], Some(0.0)),
        _ => return None,
    };
    Some(Action {
        deck,
        what,
        press,
        release,
    })
}

/// The pad (grid order) under a MIDI note, the inverse of `pads::note`.
pub fn index(key: u8, base: i32) -> Option<usize> {
    let offset = i32::from(key) - base;
    if !(0..PADS as i32).contains(&offset) {
        return None;
    }
    let (row_from_bottom, col) = (offset / 4, offset % 4);
    Some(((3 - row_from_bottom) * 4 + col) as usize)
}

fn scale(rgb: [u8; 3], k: f32) -> [u8; 3] {
    rgb.map(|c| (f32::from(c) * k.clamp(0.0, 1.0)).round() as u8)
}

fn toward_white(rgb: [u8; 3], k: f32) -> [u8; 3] {
    rgb.map(|c| (f32::from(c) + (255.0 - f32::from(c)) * k).round() as u8)
}

/// How bright a pad sits, 0..1, before it is pressed.
fn level(mode: u8, n: usize, deck: &DeckView) -> f32 {
    if !deck.loaded {
        return 0.0;
    }
    match mode {
        CUES => match deck.hot.get(n - 1).copied().flatten() {
            Some(_) => 0.5,
            None => 0.08,
        },
        LOOP if deck.looping && (deck.loop_beats - LOOP_BEATS[n - 1]).abs() < 1e-3 => 1.0,
        LOOP => 0.22,
        ROLL => 0.22,
        CHOP if deck.slice_now as usize == n && deck.chop.is_some() => 1.0,
        CHOP => {
            // Each slice glows with its own beat's punch, so the kicks and
            // snares show on the grid before you hit them.
            let energy = deck
                .chop_bands
                .iter()
                .filter_map(|b| b.get(n - 1))
                .copied()
                .fold(0.0, f32::max);
            0.12 + 0.45 * energy.clamp(0.0, 1.0)
        }
        _ => 0.0,
    }
}

pub fn grid(pads: DjPads, decks: &[DeckView], held: &[u8]) -> [Pad; PADS] {
    std::array::from_fn(|i| {
        let note = crate::pads::note(i, pads.base);
        let is_held = note.is_some_and(|n| held.contains(&n));
        let (d, n) = slot(pads, i);
        let rgb = match decks.get(d) {
            Some(deck) if deck.loaded => {
                let colour = DECK_RGB[d.min(1)];
                if is_held {
                    toward_white(colour, 0.45)
                } else {
                    scale(colour, level(pads.modes[d], n, deck))
                }
            }
            _ => DARK,
        };
        Pad {
            note,
            rgb,
            held: is_held,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PERFORM: DjPads = DjPads {
        base: 36,
        modes: [CUES, ROLL],
    };

    #[test]
    fn perform_splits_the_grid_down_the_middle() {
        assert_eq!(slot(PERFORM, 0), (0, 1));
        assert_eq!(slot(PERFORM, 1), (0, 2));
        assert_eq!(slot(PERFORM, 2), (1, 1));
        assert_eq!(slot(PERFORM, 15), (1, 8));
        assert_eq!(slot(PERFORM, 12), (0, 7));
    }

    #[test]
    fn chop_takes_every_pad_in_reading_order() {
        let chop = DjPads {
            base: 36,
            modes: [CUES, CHOP],
        };
        assert_eq!(chop_deck(chop), Some(1));
        for i in 0..PADS {
            assert_eq!(slot(chop, i), (1, i + 1));
        }
        let a = action(chop, 5).expect("pad");
        assert_eq!(
            (a.deck, a.what, a.press, a.release),
            (1, dj::SLICE, 6.0, Some(0.0))
        );
    }

    #[test]
    fn pads_send_the_engine_commands_of_their_mode() {
        let cue = action(PERFORM, 3).expect("pad");
        assert_eq!(
            (cue.deck, cue.what, cue.press, cue.release),
            (1, dj::ROLL, 0.0625, Some(0.0))
        );
        let hot = action(PERFORM, 4).expect("pad");
        assert_eq!(
            (hot.deck, hot.what, hot.press, hot.release),
            (0, dj::HOT_CUE, 3.0, None)
        );
        let looped = DjPads {
            base: 36,
            modes: [LOOP, LOOP],
        };
        assert_eq!(action(looped, 13).expect("pad").press, 32.0);
    }

    #[test]
    fn notes_map_back_to_their_pads() {
        for i in 0..PADS {
            let key = crate::pads::note(i, 36).expect("note");
            assert_eq!(index(key, 36), Some(i));
        }
        assert_eq!(index(35, 36), None);
        assert_eq!(index(52, 36), None);
    }

    #[test]
    fn only_loaded_decks_light_and_set_cues_outshine_empty_ones() {
        let mut deck = DeckView {
            loaded: true,
            ..Default::default()
        };
        deck.hot[0] = Some(1.0);
        let grid = grid(PERFORM, &[deck, DeckView::default()], &[]);
        assert!(grid[0].rgb[1] > grid[1].rgb[1]);
        assert_eq!(grid[2].rgb, DARK);
    }
}
