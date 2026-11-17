//! How the Rove's own controls drive the preset sheet while it is open: the D-pad, SELECT, L1, R1 and the sixteen pads.
//! Pure, so a test can press every control and see what the sheet would do (the shell, `examples/slint_home_live`, only
//! turns a `Cmd` into the sheet's event of the same name).
//!
//! | Control | Does |
//! |---|---|
//! | D-pad up / down | one row (hold: faster) |
//! | D-pad left / right | the previous / next page |
//! | L1 held + D-pad left / right | the previous / next chip: ALL, MINE, FAV, RECENT one by one, then the categories a window at a time |
//! | SELECT | loads the highlighted entry, the sheet stays open so another can be tried |
//! | L1 + SELECT, R1 | close |
//! | pad row 1 (pads 1 to 4) | ALL, MINE, FAV, RECENT |
//! | pad row 2 (pads 5 to 8) | the four category chips on screen |
//! | pads 9 to 13 | the five rows of the page: highlight and load |
//! | pad 14 / 15 | previous / next page |
//! | pad 16 | SAVE |
//!
//! A connected encoder or MIDI controller keeps its old jobs: encoder 1 the category arrows, encoder 2 the letter.
use crate::app::Input;

pub const CLOSE: i32 = 0;
pub const SAVE: i32 = 1;
pub const INIT: i32 = 2;
pub const RANDOM: i32 = 3;
pub const MUTATE: i32 = 4;
pub const FAV: i32 = 5;
pub const PAGE_PREV: i32 = 6;
pub const PAGE_NEXT: i32 = 7;
pub const LETTER_PREV: i32 = 8;
pub const LETTER_NEXT: i32 = 9;
pub const CHIP_PREV: i32 = 10;
pub const CHIP_NEXT: i32 = 11;
pub const DELETE: i32 = 12;
pub const RENAME: i32 = 13;
pub const CHIP_WALK_PREV: i32 = 14;
pub const CHIP_WALK_NEXT: i32 = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    /// Up (-1) or down (+1) one row.
    Step(i32),
    /// One of the sheet's buttons, by the numbers above.
    Btn(i32),
    /// Load the highlighted entry.
    Load,
    /// The chip in slot `n` of the chip row on screen.
    Chip(usize),
    /// Highlight row `n` of the page and load it.
    Row(usize),
}

/// The command a pad (0 to 15, row-major from the top left) stands for.
pub fn pad_cmd(pad: usize) -> Option<Cmd> {
    match pad {
        0..=7 => Some(Cmd::Chip(pad)),
        8..=12 => Some(Cmd::Row(pad - 8)),
        13 => Some(Cmd::Btn(PAGE_PREV)),
        14 => Some(Cmd::Btn(PAGE_NEXT)),
        15 => Some(Cmd::Btn(SAVE)),
        _ => None,
    }
}

/// What this frame's controls do to an open sheet. `l1` is the raw L1 (the shell blanks it for a play app's menu, which
/// the sheet is not). `prev` is the pads as they were last frame: only a new press counts.
pub fn sheet_cmds(input: &Input, l1: bool, prev: &mut [bool; 16]) -> Vec<Cmd> {
    let mut v = Vec::new();
    if input.navigation_steps != 0 {
        v.push(Cmd::Step(input.navigation_steps.signum()));
    }
    let side = if input.nav_x != 0 { input.nav_x.signum() } else { input.knob2.signum() };
    if l1 {
        if side != 0 {
            v.push(Cmd::Btn(if side > 0 { CHIP_WALK_NEXT } else { CHIP_WALK_PREV }));
        }
    } else if input.nav_x != 0 {
        v.push(Cmd::Btn(if input.nav_x > 0 { PAGE_NEXT } else { PAGE_PREV }));
    } else if input.knob2 != 0 {
        v.push(Cmd::Btn(if input.knob2 > 0 { LETTER_NEXT } else { LETTER_PREV }));
    }
    if input.knob1 != 0 {
        v.push(Cmd::Btn(if input.knob1 > 0 { CHIP_NEXT } else { CHIP_PREV }));
    }
    if input.knob1_press {
        v.push(Cmd::Load);
    }
    if input.knob2_press || input.shoulder_press[1] {
        v.push(Cmd::Btn(CLOSE));
    }
    for (i, &down) in input.grid.iter().enumerate() {
        if down && !prev[i] {
            v.extend(pad_cmd(i));
        }
    }
    *prev = input.grid;
    v
}

/// What the controls do to the on-screen keyboard the sheet opens for RENAME: (dx, dy, press, cancel).
pub fn keyboard_keys(input: &Input) -> (i32, i32, bool, bool) {
    let dx = if input.nav_x != 0 { input.nav_x.signum() } else { input.knob2.signum() };
    (dx, input.navigation_steps.signum(), input.knob1_press, input.knob2_press || input.shoulder_press[1])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn with(f: impl FnOnce(&mut Input)) -> Input {
        let mut i = Input::default();
        f(&mut i);
        i
    }
    fn cmds(i: &Input, l1: bool) -> Vec<Cmd> {
        sheet_cmds(i, l1, &mut [false; 16])
    }
    #[test]
    fn the_d_pad_alone_moves_rows_pages_and_chips() {
        assert_eq!(cmds(&with(|i| i.navigation_steps = 1), false), [Cmd::Step(1)]);
        assert_eq!(cmds(&with(|i| i.navigation_steps = -4), false), [Cmd::Step(-1)]);
        // the shell puts a D-pad left / right into both nav_x and knob2: it must be one page turn, not a page and a letter
        let right = with(|i| { i.nav_x = 1; i.knob2 = 1; });
        assert_eq!(cmds(&right, false), [Cmd::Btn(PAGE_NEXT)]);
        let left = with(|i| { i.nav_x = -1; i.knob2 = -1; });
        assert_eq!(cmds(&left, false), [Cmd::Btn(PAGE_PREV)]);
        assert_eq!(cmds(&right, true), [Cmd::Btn(CHIP_WALK_NEXT)], "L1 held walks the chips");
        assert_eq!(cmds(&left, true), [Cmd::Btn(CHIP_WALK_PREV)]);
    }
    #[test]
    fn select_loads_and_l1_select_or_r1_closes() {
        assert_eq!(cmds(&with(|i| i.knob1_press = true), false), [Cmd::Load]);
        assert_eq!(cmds(&with(|i| i.knob2_press = true), true), [Cmd::Btn(CLOSE)]);
        assert_eq!(cmds(&with(|i| i.shoulder_press[1] = true), false), [Cmd::Btn(CLOSE)]);
    }
    #[test]
    fn an_encoder_keeps_its_old_jobs() {
        assert_eq!(cmds(&with(|i| i.knob1 = 1), false), [Cmd::Btn(CHIP_NEXT)]);
        assert_eq!(cmds(&with(|i| i.knob1 = -1), false), [Cmd::Btn(CHIP_PREV)]);
        assert_eq!(cmds(&with(|i| i.knob2 = 1), false), [Cmd::Btn(LETTER_NEXT)]);
    }
    #[test]
    fn every_pad_does_one_thing_and_only_a_new_press_counts() {
        let mut prev = [false; 16];
        let mut seen = Vec::new();
        for p in 0..16 {
            let i = with(|i| i.grid[p] = true);
            let c = sheet_cmds(&i, false, &mut prev);
            assert_eq!(c.len(), 1, "pad {p}");
            seen.push(c[0]);
            // held for a second frame: nothing new
            assert!(sheet_cmds(&i, false, &mut prev).is_empty(), "pad {p} repeats while held");
            sheet_cmds(&Input::default(), false, &mut prev);
        }
        assert_eq!(&seen[0..4], &[Cmd::Chip(0), Cmd::Chip(1), Cmd::Chip(2), Cmd::Chip(3)], "row one: ALL MINE FAV RECENT");
        assert_eq!(&seen[8..13], &[Cmd::Row(0), Cmd::Row(1), Cmd::Row(2), Cmd::Row(3), Cmd::Row(4)]);
        assert_eq!(seen[15], Cmd::Btn(SAVE));
        let mut d = seen.clone();
        d.dedup();
        assert_eq!(d.len(), 16);
    }
    #[test]
    fn the_keyboard_takes_the_same_controls() {
        assert_eq!(keyboard_keys(&with(|i| { i.nav_x = 1; i.knob2 = 1; })), (1, 0, false, false));
        assert_eq!(keyboard_keys(&with(|i| i.navigation_steps = -2)), (0, -1, false, false));
        assert_eq!(keyboard_keys(&with(|i| i.knob1_press = true)), (0, 0, true, false));
        assert_eq!(keyboard_keys(&with(|i| i.shoulder_press[1] = true)), (0, 0, false, true));
    }
}
