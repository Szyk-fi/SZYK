//! The COLOUR sheet: the highlight colour of one app, chosen by touch, D-pad or dials.
//!
//! A shell-level sheet (like ASSIGN and the preset sheet): it opens over whatever app is on screen, so every app
//! has it with no work of its own. Four rows: FOLLOW (the app uses the shared highlight; switch it off to give
//! the app a colour of its own), SWATCH (twelve curated colours), HUE and BRIGHTNESS (fine adjustment). Every
//! change is applied at once, so the app behind the sheet is the live preview. The choices live in
//! `theme` (per-app colours, saved with the other theme settings); this file is only the picker's state and
//! rules, so the tests drive exactly what the screen does. See docs/THEME.md.

use crate::theme::{self, Hsv, PRESETS};

/// FOLLOW, SWATCH, HUE, BRIGHTNESS.
pub const ROWS: usize = 4;
pub const FOLLOW: usize = 0;
pub const SWATCH: usize = 1;
pub const HUE: usize = 2;
pub const BRIGHT: usize = 3;

/// Degrees a hue step moves and percent a brightness step moves.
pub const HUE_STEP: i32 = 4;
pub const BRIGHT_STEP: i32 = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ev {
    /// The FOLLOW switch (tap).
    Follow,
    /// A swatch (tap), 0..12.
    Swatch(usize),
    /// The hue track, 0..1 along its length.
    Hue(f32),
    /// The brightness track, 0..1 along its length.
    Bright(f32),
    /// D-pad up/down: the row, -1 or +1.
    Row(i32),
    /// D-pad left/right or a dial: a step on the focused row.
    Step(i32),
    /// Select / dial press: toggles FOLLOW on its row, closes anywhere else.
    Press,
    Close,
}

#[derive(Clone)]
pub struct ColourSheet {
    pub app: String,
    pub focus: usize,
    pub closed: bool,
    /// What the app shows right now (own colour, shared accent or its design), the start of a new colour of its own.
    effective: u32,
    /// The screen colour the highlight sits on; a colour that would not stand out from it is adjusted.
    bg: u32,
    /// The last change had to be adjusted for contrast.
    pub adjusted: bool,
}

/// What the screen draws.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub title: String,
    pub following: bool,
    pub hex: String,
    pub hue: f32,
    pub bright: f32,
    /// The swatch that is the colour exactly, or -1.
    pub swatch: i32,
    pub focus: usize,
    pub note: String,
    /// The shown colour, and the text colour that reads on it.
    pub colour: u32,
    pub on_colour: u32,
}

impl ColourSheet {
    /// `effective` is the colour the app has on screen now, `bg` the screen it sits on (both 0xRRGGBB).
    pub fn open(app: &str, effective: u32, bg: u32) -> Self {
        ColourSheet { app: app.to_string(), focus: SWATCH, closed: false, effective, bg, adjusted: false }
    }

    fn custom(&self) -> Option<Hsv> {
        theme::app_override(&self.app)
    }

    fn current(&self) -> Hsv {
        self.custom().unwrap_or_else(|| Hsv::from_rgb(self.effective))
    }

    /// Stores a colour for the app, nudged to stand out from the screen.
    fn put(&mut self, c: Hsv) {
        let fixed = theme::legible_on(c, self.bg);
        self.adjusted = fixed != c;
        theme::set_app_override(&self.app, Some(fixed));
    }

    pub fn handle(&mut self, ev: Ev) {
        match ev {
            Ev::Close => self.closed = true,
            Ev::Follow => self.toggle_follow(),
            Ev::Swatch(i) => {
                if let Some((_, rgb)) = PRESETS.get(i) {
                    self.put(Hsv::from_rgb(*rgb));
                }
            }
            Ev::Hue(f) => {
                let c = self.current();
                self.put(Hsv::new((f.clamp(0.0, 1.0) * 359.0).round() as u32, c.s as u32, c.v as u32));
            }
            Ev::Bright(f) => {
                let c = self.current();
                self.put(Hsv::new(c.h as u32, c.s as u32, (f.clamp(0.0, 1.0) * 100.0).round() as u32));
            }
            Ev::Row(d) => self.focus = (self.focus as i32 + d.signum()).clamp(0, ROWS as i32 - 1) as usize,
            Ev::Step(d) => self.step(d.signum()),
            Ev::Press => {
                if self.focus == FOLLOW { self.toggle_follow() } else { self.closed = true }
            }
        }
    }

    fn toggle_follow(&mut self) {
        self.adjusted = false;
        if self.custom().is_some() {
            theme::set_app_override(&self.app, None);
        } else {
            // Taking a colour of its own starts from what is on screen, so nothing jumps.
            self.put(Hsv::from_rgb(self.effective));
        }
    }

    fn step(&mut self, d: i32) {
        if d == 0 {
            return;
        }
        match self.focus {
            FOLLOW => self.toggle_follow(),
            SWATCH => {
                let n = PRESETS.len() as i32;
                let at = self.swatch_index();
                let next = if at < 0 { if d > 0 { 0 } else { n - 1 } } else { (at + d).rem_euclid(n) };
                self.handle(Ev::Swatch(next as usize));
            }
            HUE => {
                let c = self.current();
                self.put(Hsv::new((c.h as i32 + d * HUE_STEP).rem_euclid(360) as u32, c.s as u32, c.v as u32));
            }
            _ => {
                let c = self.current();
                self.put(Hsv::new(c.h as u32, c.s as u32, (c.v as i32 + d * BRIGHT_STEP).clamp(0, 100) as u32));
            }
        }
    }

    /// The swatch that is exactly the app's own colour, or -1.
    pub fn swatch_index(&self) -> i32 {
        let Some(c) = self.custom() else { return -1 };
        PRESETS.iter().position(|(_, rgb)| Hsv::from_rgb(*rgb) == c).map_or(-1, |i| i as i32)
    }

    pub fn view(&self) -> View {
        let custom = self.custom();
        let c = self.current();
        let rgb = c.rgb();
        let note = if custom.is_none() {
            if theme::apps_follow_global() { "FOLLOWING THE SHARED HIGHLIGHT".to_string() } else { "THE APP'S OWN HIGHLIGHT".to_string() }
        } else if self.adjusted {
            "BRIGHTENED SO IT STANDS OUT FROM THE SCREEN".to_string()
        } else {
            match self.swatch_index() {
                i if i >= 0 => PRESETS[i as usize].0.to_string(),
                _ => "CUSTOM".to_string(),
            }
        };
        View {
            title: format!("COLOUR \u{b7} {}", self.app.to_uppercase()),
            following: custom.is_none(),
            hex: format!("#{rgb:06X}"),
            hue: c.h as f32 / 359.0,
            bright: c.v as f32 / 100.0,
            swatch: self.swatch_index(),
            focus: self.focus,
            note,
            colour: rgb,
            on_colour: theme::on_accent(rgb),
        }
    }
}

/// The twelve swatches as colours, for the screen.
pub fn swatches() -> [u32; 12] {
    let mut out = [0; 12];
    for (o, (_, rgb)) in out.iter_mut().zip(PRESETS) {
        *o = rgb;
    }
    out
}

/// The hue track, drawn as 24 flat segments (the software renderer has no gradients).
pub fn hue_strip() -> [u32; 24] {
    let mut out = [0; 24];
    for (i, o) in out.iter_mut().enumerate() {
        *o = Hsv::new(i as u32 * 15, 100, 100).rgb();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::TEST_TABLE as TABLE;

    const BG: u32 = 0x000000;
    const NAME: &str = "Colour Test App";

    fn fresh() -> (std::sync::MutexGuard<'static, ()>, ColourSheet) {
        let g = TABLE.lock().unwrap_or_else(|e| e.into_inner());
        theme::set_colours(theme::AppColours::default());
        (g, ColourSheet::open(NAME, 0x35E0B0, BG))
    }

    #[test]
    fn an_app_follows_until_it_is_given_a_colour() {
        let (_g, s) = fresh();
        let v = s.view();
        assert!(v.following);
        assert_eq!(v.swatch, -1);
        assert_eq!(v.hex, format!("#{:06X}", Hsv::from_rgb(0x35E0B0).rgb()));
        assert!(theme::app_override(NAME).is_none(), "opening the sheet changes nothing");
    }

    #[test]
    fn a_swatch_tap_gives_the_app_exactly_that_colour() {
        let (_g, mut s) = fresh();
        s.handle(Ev::Swatch(8));
        assert_eq!(theme::app_override(NAME), Some(Hsv::from_rgb(PRESETS[8].1)));
        let v = s.view();
        assert!(!v.following);
        assert_eq!(v.swatch, 8);
        assert_eq!(v.note, PRESETS[8].0);
        theme::set_colours(theme::AppColours::default());
    }

    #[test]
    fn follow_off_keeps_the_colour_on_screen_and_follow_on_gives_it_back() {
        let (_g, mut s) = fresh();
        s.handle(Ev::Follow);
        assert_eq!(theme::app_override(NAME), Some(Hsv::from_rgb(0x35E0B0)), "nothing jumps when an app takes a colour of its own");
        assert!(!s.view().following);
        s.handle(Ev::Follow);
        assert!(theme::app_override(NAME).is_none());
        assert!(s.view().following);
    }

    #[test]
    fn hue_and_brightness_tracks_set_the_colour_and_keep_the_other() {
        let (_g, mut s) = fresh();
        s.handle(Ev::Swatch(7)); // cyan
        let before = theme::app_override(NAME).unwrap();
        s.handle(Ev::Hue(0.5));
        let after = theme::app_override(NAME).unwrap();
        assert_eq!(after.h, 180);
        assert_eq!((after.s, after.v), (before.s, before.v));
        s.handle(Ev::Bright(1.0));
        assert_eq!(theme::app_override(NAME).unwrap().v, 100);
        theme::set_colours(theme::AppColours::default());
    }

    #[test]
    fn a_colour_that_would_vanish_into_the_screen_is_brightened_and_says_so() {
        let (_g, mut s) = fresh();
        s.handle(Ev::Swatch(8));
        s.handle(Ev::Bright(0.05));
        let c = theme::app_override(NAME).unwrap();
        assert!(theme::contrast(c.rgb(), BG) >= theme::MIN_CONTRAST - 0.05, "{c:?}");
        assert!(s.view().note.contains("BRIGHTENED"));
        assert_eq!(c.h, Hsv::from_rgb(PRESETS[8].1).h, "the hue is never changed");
        theme::set_colours(theme::AppColours::default());
    }

    #[test]
    fn every_swatch_stands_out_on_the_default_screen_untouched() {
        let (_g, mut s) = fresh();
        for i in 0..PRESETS.len() {
            s.handle(Ev::Swatch(i));
            assert!(!s.adjusted, "{} should need no help on black", PRESETS[i].0);
            assert!(theme::contrast(theme::app_override(NAME).unwrap().rgb(), BG) >= theme::MIN_CONTRAST);
        }
        theme::set_colours(theme::AppColours::default());
    }

    #[test]
    fn the_dpad_moves_between_rows_and_steps_the_focused_one() {
        let (_g, mut s) = fresh();
        assert_eq!(s.focus, SWATCH);
        s.handle(Ev::Row(-1));
        assert_eq!(s.focus, FOLLOW);
        s.handle(Ev::Row(-1));
        assert_eq!(s.focus, FOLLOW, "stops at the top");
        for _ in 0..9 { s.handle(Ev::Row(1)); }
        assert_eq!(s.focus, BRIGHT, "stops at the bottom");
        s.handle(Ev::Row(-1)); // HUE
        s.handle(Ev::Swatch(7));
        let h = theme::app_override(NAME).unwrap().h as i32;
        s.handle(Ev::Step(1));
        assert_eq!(theme::app_override(NAME).unwrap().h as i32, (h + HUE_STEP).rem_euclid(360));
        s.handle(Ev::Step(-1));
        s.handle(Ev::Step(-1));
        assert_eq!(theme::app_override(NAME).unwrap().h as i32, (h - HUE_STEP).rem_euclid(360));
        theme::set_colours(theme::AppColours::default());
    }

    #[test]
    fn stepping_swatches_wraps_round_and_starts_from_the_ends() {
        let (_g, mut s) = fresh();
        s.focus = SWATCH;
        s.handle(Ev::Step(-1));
        assert_eq!(s.swatch_index(), 11, "from nothing, left lands on the last swatch");
        s.handle(Ev::Step(1));
        assert_eq!(s.swatch_index(), 0, "and right of the last wraps to the first");
        theme::set_colours(theme::AppColours::default());
    }

    #[test]
    fn select_toggles_follow_on_its_row_and_closes_anywhere_else() {
        let (_g, mut s) = fresh();
        s.focus = FOLLOW;
        s.handle(Ev::Press);
        assert!(!s.closed);
        assert!(!s.view().following);
        s.focus = HUE;
        s.handle(Ev::Press);
        assert!(s.closed);
        theme::set_colours(theme::AppColours::default());
    }

    #[test]
    fn the_screens_models_are_the_right_size() {
        assert_eq!(swatches().len(), 12);
        assert_eq!(swatches()[0], 0xFFDA8A);
        let strip = hue_strip();
        assert_eq!(strip[0], 0xFF0000);
        assert_eq!(Hsv::from_rgb(strip[8]).h, 120);
    }
}
