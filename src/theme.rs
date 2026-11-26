//! The device's shared theme colors -- accent (the list highlight,
//! every bespoke panel's active-state color, the bottom bar, ...) and
//! screen background -- read everywhere the live UI currently reads
//! a hardcoded green/near-black, so picking a new color in Settings
//! recolors the whole UI at once instead of just one screen. Stored
//! as HSV, not RGB -- that's what Settings' color wheel (hue +
//! saturation) and brightness control actually edit, so storing it
//! any other way would mean round-tripping through an RGB<->HSV
//! conversion on every knob tick for no reason.

use std::sync::atomic::{AtomicU32, Ordering};

/// The default Rove orange (`#FFDA8A`) accent (originally green `#5CF07A`;
/// the Rove UI redesign moved the default to orange), expressed as the HSV triple Settings' wheel edits
/// (converts back to `#FFDA8A` to within +/-2 per channel from float
/// rounding).
pub const ACCENT_DEFAULT_HUE: u32 = 41;
pub const ACCENT_DEFAULT_SAT: u32 = 46;
pub const ACCENT_DEFAULT_VAL: u32 = 100;

/// The default screen background: pure black, so white and the accent are
/// the only things on a default screen.
pub const BG_DEFAULT_HUE: u32 = 0;
pub const BG_DEFAULT_SAT: u32 = 0;
pub const BG_DEFAULT_VAL: u32 = 0;

pub struct ThemeColor {
    hue: AtomicU32,
    sat: AtomicU32,
    val: AtomicU32,
}

#[allow(dead_code)] // not used by the main binary
impl ThemeColor {
    pub fn new(default_hue: u32, default_sat: u32, default_val: u32) -> Self {
        Self {
            hue: AtomicU32::new(default_hue),
            sat: AtomicU32::new(default_sat),
            val: AtomicU32::new(default_val),
        }
    }

    /// `(hue 0..360, saturation 0..100, value/brightness 0..100)`.
    pub fn hsv(&self) -> (u32, u32, u32) {
        (self.hue.load(Ordering::Relaxed), self.sat.load(Ordering::Relaxed), self.val.load(Ordering::Relaxed))
    }

    pub fn set_hue(&self, h: u32) {
        self.hue.store(h % 360, Ordering::Relaxed);
    }
    pub fn set_sat(&self, s: u32) {
        self.sat.store(s.min(100), Ordering::Relaxed);
    }
    pub fn set_val(&self, v: u32) {
        self.val.store(v.min(100), Ordering::Relaxed);
    }

    /// Sets hue/saturation together from a point on the wheel --
    /// `dx`/`dy` are pixel offsets from the wheel's center, `radius`
    /// the wheel's real on-screen radius in the same units, so a
    /// click anywhere outside the ring still clamps to full
    /// saturation instead of doing nothing.
    pub fn set_from_wheel(&self, dx: f32, dy: f32, radius: f32) {
        if radius <= 0.0 {
            return;
        }
        // Matches `@conic-gradient`'s own convention (0deg at the
        // top, increasing clockwise) so the marker this same state
        // drives lands exactly where you clicked -- see
        // `wheel_marker` for the inverse of this.
        let mut hue_deg = dx.atan2(-dy).to_degrees();
        if hue_deg < 0.0 {
            hue_deg += 360.0;
        }
        let sat = ((dx * dx + dy * dy).sqrt() / radius * 100.0).clamp(0.0, 100.0);
        self.set_hue(hue_deg.round() as u32);
        self.set_sat(sat.round() as u32);
    }

    /// The wheel marker's pixel offset from center for the current
    /// hue/saturation -- the exact inverse of `set_from_wheel`, so
    /// the dot always lands back where a click would reproduce it.
    pub fn wheel_marker(&self, radius: f32) -> (f32, f32) {
        let (h, s, _) = self.hsv();
        let theta = (h as f32).to_radians();
        let r = (s as f32 / 100.0) * radius;
        (r * theta.sin(), -r * theta.cos())
    }

    pub fn rgb(&self) -> (u8, u8, u8) {
        let (h, s, v) = self.hsv();
        hsv_to_rgb(h as f32, s as f32 / 100.0, v as f32 / 100.0)
    }

    pub fn hex(&self) -> String {
        let (r, g, b) = self.rgb();
        format!("#{r:02X}{g:02X}{b:02X}")
    }
}

/// Standard HSV -> RGB (`h` 0..360, `s`/`v` 0..1).
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let c = v * s;
    let h_prime = h / 60.0;
    let x = c * (1.0 - (h_prime.rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h_prime as u32 % 6 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (((r + m) * 255.0).round() as u8, ((g + m) * 255.0).round() as u8, ((b + m) * 255.0).round() as u8)
}

// ---------------------------------------------------------------------------------------------------------------
// Highlight colours. One global accent (the `ThemeColor` above, edited in Settings) and an optional colour of
// each app's own. Resolution, most specific first: the app's own colour, then the global accent when the owner
// let the apps follow it, then what the app was drawn with. Out of the box nothing is set, so no app changes.
// docs/THEME.md has the rules; `colour_sheet.rs` is the picker.
// ---------------------------------------------------------------------------------------------------------------

use std::collections::BTreeMap;
use std::sync::Mutex;

/// The curated swatches (0xRRGGBB). The first is the device's own default accent.
pub const PRESETS: [(&str, u32); 12] = [
    ("ROVE GOLD", 0xFFDA8A),
    ("ORANGE", 0xFF5A1F),
    ("SZYK RED", 0xCC2C00),
    ("PINK", 0xFF5D8F),
    ("AMBER", 0xFFB000),
    ("LIME", 0xB6E04A),
    ("MINT", 0x35E0B0),
    ("CYAN", 0x3DD8FF),
    ("BLUE", 0x5B8CFF),
    ("VIOLET", 0xA07BFF),
    ("MAGENTA", 0xFF6BE0),
    ("WHITE", 0xF2F2F2),
];

/// Hue 0..360, saturation and value 0..100.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hsv {
    pub h: u16,
    pub s: u8,
    pub v: u8,
}

impl Hsv {
    pub fn new(h: u32, s: u32, v: u32) -> Hsv {
        Hsv { h: (h % 360) as u16, s: s.min(100) as u8, v: v.min(100) as u8 }
    }
    pub fn rgb(self) -> u32 {
        let (r, g, b) = hsv_to_rgb(self.h as f32, self.s as f32 / 100.0, self.v as f32 / 100.0);
        (r as u32) << 16 | (g as u32) << 8 | b as u32
    }
    pub fn from_rgb(rgb: u32) -> Hsv {
        let (r, g, b) = (((rgb >> 16) & 255) as f32 / 255.0, ((rgb >> 8) & 255) as f32 / 255.0, (rgb & 255) as f32 / 255.0);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let h = if d == 0.0 {
            0.0
        } else if max == r {
            60.0 * ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            60.0 * ((b - r) / d + 2.0)
        } else {
            60.0 * ((r - g) / d + 4.0)
        };
        let s = if max == 0.0 { 0.0 } else { d / max };
        Hsv::new(h.round() as u32, (s * 100.0).round() as u32, (max * 100.0).round() as u32)
    }
}

#[allow(dead_code)]
impl ThemeColor {
    pub fn set_hsv(&self, h: u32, s: u32, v: u32) {
        self.set_hue(h);
        self.set_sat(s);
        self.set_val(v);
    }
    pub fn as_hsv(&self) -> Hsv {
        let (h, s, v) = self.hsv();
        Hsv::new(h, s, v)
    }
}

/// What the owner has chosen for the apps (the global accent itself lives in a `ThemeColor`).
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct AppColours {
    /// False (the default): an app keeps the highlight it was drawn with unless it has its own colour.
    /// True: every app without its own colour wears the global accent.
    pub apps_follow_global: bool,
    pub per_app: BTreeMap<String, Hsv>,
}

static COLOURS: Mutex<AppColours> = Mutex::new(AppColours { apps_follow_global: false, per_app: BTreeMap::new() });
static VERSION: AtomicU32 = AtomicU32::new(0);

/// The colours are one process-wide table, so the tests that change it take turns.
#[cfg(test)]
pub(crate) static TEST_TABLE: Mutex<()> = Mutex::new(());

fn with<R>(f: impl FnOnce(&mut AppColours) -> R) -> R {
    let mut g = COLOURS.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut g)
}

/// Bumped on every change, so a caller can tell cheaply that something moved.
pub fn version() -> u32 {
    VERSION.load(Ordering::Relaxed)
}

pub fn colours() -> AppColours {
    with(|c| c.clone())
}

/// Replaces everything (loading a saved file; tests).
pub fn set_colours(next: AppColours) {
    with(|c| *c = next);
    VERSION.fetch_add(1, Ordering::Relaxed);
}

pub fn apps_follow_global() -> bool {
    with(|c| c.apps_follow_global)
}

pub fn set_apps_follow_global(on: bool) {
    with(|c| c.apps_follow_global = on);
    VERSION.fetch_add(1, Ordering::Relaxed);
}

/// The app a name belongs to: "Peaks 2" is a copy of "Peaks", and a colour belongs to the app, so a copy and its
/// original share it (a hand-painted app cannot tell which of its copies it is drawing).
fn key(name: &str) -> &str {
    name.rsplit_once(' ').and_then(|(base, n)| n.parse::<usize>().ok().filter(|n| *n >= 2).map(|_| base)).unwrap_or(name)
}

/// The app's own colour, if it has one.
pub fn app_override(name: &str) -> Option<Hsv> {
    with(|c| c.per_app.get(key(name)).copied())
}

/// Gives the app its own colour (`Some`) or makes it follow the rest again (`None`).
pub fn set_app_override(name: &str, colour: Option<Hsv>) {
    with(|c| match colour {
        Some(h) => {
            c.per_app.insert(key(name).to_string(), h);
        }
        None => {
            c.per_app.remove(key(name));
        }
    });
    VERSION.fetch_add(1, Ordering::Relaxed);
}

/// The highlight an app is drawn with right now: `native` is what its own design uses, `global` the accent
/// edited in Settings. Both and the result are 0xRRGGBB.
pub fn resolve(name: &str, native: u32, global: u32) -> u32 {
    with(|c| {
        if let Some(h) = c.per_app.get(key(name)).copied() {
            h.rgb()
        } else if c.apps_follow_global {
            global
        } else {
            native
        }
    })
}

/// The shared accent as the shell last published it (0xRRGGBB), for painters that have no handle on the wheel.
static GLOBAL: AtomicU32 = AtomicU32::new(0xFFDA8A);

/// The shell calls this every frame with the accent the wheel holds.
pub fn publish_global(rgb: u32) {
    GLOBAL.store(rgb, Ordering::Relaxed);
}

pub fn global_rgb() -> u32 {
    GLOBAL.load(Ordering::Relaxed)
}

/// `resolve` against the published shared accent: what a painter calls with the colour its app was drawn with.
pub fn accent_for(name: &str, native: u32) -> u32 {
    resolve(name, native, global_rgb())
}

// --- Legibility ---------------------------------------------------------------------------------------------------

fn lin(c: u32) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// WCAG relative luminance of 0xRRGGBB.
pub fn luminance(rgb: u32) -> f32 {
    0.2126 * lin((rgb >> 16) & 255) + 0.7152 * lin((rgb >> 8) & 255) + 0.0722 * lin(rgb & 255)
}

/// WCAG contrast ratio, 1..21.
pub fn contrast(a: u32, b: u32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// The text colour to put on a block of `accent`: black or white, whichever reads better.
pub fn on_accent(accent: u32) -> u32 {
    if contrast(accent, 0x000000) >= contrast(accent, 0xFFFFFF) { 0x000000 } else { 0xFFFFFF }
}

/// The least a highlight has to stand out from the screen it sits on (WCAG's figure for graphics and controls).
pub const MIN_CONTRAST: f32 = 3.0;

/// Nudges a colour's brightness (never its hue) until it stands out from `bg` by `MIN_CONTRAST`: lighter on a dark
/// screen, darker on a light one. A colour that already does is returned as it is.
pub fn legible_on(accent: Hsv, bg: u32) -> Hsv {
    let light_bg = luminance(bg) > 0.5;
    let mut c = accent;
    for _ in 0..200 {
        if contrast(c.rgb(), bg) >= MIN_CONTRAST {
            return c;
        }
        if light_bg {
            if c.v == 0 { break; }
            c.v -= 1;
        } else if c.v < 100 {
            c.v += 1;
        } else {
            if c.s == 0 { break; }
            c.s -= 1; // full brightness and still dim: wash it out toward white
        }
    }
    c
}

/// A quieter relative of a highlight (an unselected state, a track): the colour at `t` of the way to the screen.
pub fn toward(rgb: u32, bg: u32, t: f32) -> u32 {
    let ch = |s: u32| -> u32 {
        let a = ((rgb >> s) & 255) as f32;
        let b = ((bg >> s) & 255) as f32;
        (a + (b - a) * t.clamp(0.0, 1.0)).round() as u32
    };
    ch(16) << 16 | ch(8) << 8 | ch(0)
}

// --- Saving -------------------------------------------------------------------------------------------------------

pub fn path() -> std::path::PathBuf {
    crate::util::saves_dir().join("theme.txt")
}

/// The text of the saved file: global accent and background as `H,S,V`, the follow switch, one line per app colour.
pub fn serialise(accent: Hsv, background: Hsv, c: &AppColours) -> String {
    let mut s = format!("accent={},{},{}\nbackground={},{},{}\napps_follow_global={}\n", accent.h, accent.s, accent.v, background.h, background.s, background.v, c.apps_follow_global as u8);
    for (name, h) in &c.per_app {
        s.push_str(&format!("app\t{}\t{},{},{}\n", name.replace(['\t', '\n'], " "), h.h, h.s, h.v));
    }
    s
}

pub struct Saved {
    pub accent: Option<Hsv>,
    pub background: Option<Hsv>,
    pub colours: AppColours,
}

fn parse_hsv(s: &str) -> Option<Hsv> {
    let mut it = s.split(',').map(|p| p.trim().parse::<u32>());
    let (h, s, v) = (it.next()?.ok()?, it.next()?.ok()?, it.next()?.ok()?);
    if it.next().is_some() || h > 359 || s > 100 || v > 100 {
        return None;
    }
    Some(Hsv::new(h, s, v))
}

/// Reads the file back. A damaged line is skipped, never an error: the rest still counts.
pub fn parse(text: &str) -> Saved {
    let mut out = Saved { accent: None, background: None, colours: AppColours::default() };
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("app\t") {
            if let Some((name, hsv)) = rest.rsplit_once('\t') {
                if let (false, Some(h)) = (name.is_empty(), parse_hsv(hsv)) {
                    out.colours.per_app.insert(name.to_string(), h);
                }
            }
        } else if let Some((k, v)) = line.split_once('=') {
            match k {
                "accent" => out.accent = parse_hsv(v),
                "background" => out.background = parse_hsv(v),
                "apps_follow_global" => out.colours.apps_follow_global = v.trim() == "1",
                _ => {}
            }
        }
    }
    out
}

/// Startup: puts the saved choices into the two wheels and the app colours. Nothing saved: nothing changes.
pub fn load_from(path: &std::path::Path, accent: &ThemeColor, background: &ThemeColor) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    let saved = parse(&text);
    if let Some(a) = saved.accent {
        accent.set_hsv(a.h as u32, a.s as u32, a.v as u32);
    }
    if let Some(b) = saved.background {
        background.set_hsv(b.h as u32, b.s as u32, b.v as u32);
    }
    set_colours(saved.colours);
}

/// Writes the choices to the saves folder once they have stopped moving (a wheel drag changes them many times a
/// second; one write a second at most). Call once a frame.
pub struct Persist {
    last: String,
    dirty_since: Option<std::time::Instant>,
}

impl Persist {
    /// Call after loading, so a start that changes nothing writes nothing.
    pub fn new(accent: &ThemeColor, background: &ThemeColor) -> Persist {
        Persist { last: serialise(accent.as_hsv(), background.as_hsv(), &colours()), dirty_since: None }
    }

    /// True when it wrote the file this call.
    pub fn tick(&mut self, accent: &ThemeColor, background: &ThemeColor, now: std::time::Instant, path: &std::path::Path) -> bool {
        let text = serialise(accent.as_hsv(), background.as_hsv(), &colours());
        if text == self.last {
            self.dirty_since = None;
            return false;
        }
        let since = *self.dirty_since.get_or_insert(now);
        if now.duration_since(since) < std::time::Duration::from_millis(800) {
            return false;
        }
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let ok = std::fs::write(path, &text).is_ok();
        if ok {
            self.last = text;
            self.dirty_since = None;
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pure_red_green_blue_convert_exactly() {
        assert_eq!(hsv_to_rgb(0.0, 1.0, 1.0), (255, 0, 0));
        assert_eq!(hsv_to_rgb(120.0, 1.0, 1.0), (0, 255, 0));
        assert_eq!(hsv_to_rgb(240.0, 1.0, 1.0), (0, 0, 255));
    }

    #[test]
    fn zero_saturation_is_gray_regardless_of_hue() {
        assert_eq!(hsv_to_rgb(200.0, 0.0, 0.5), hsv_to_rgb(10.0, 0.0, 0.5));
    }

    #[test]
    fn the_default_accent_hsv_reproduces_the_rove_orange_within_rounding() {
        let (r, g, b) = hsv_to_rgb(ACCENT_DEFAULT_HUE as f32, ACCENT_DEFAULT_SAT as f32 / 100.0, ACCENT_DEFAULT_VAL as f32 / 100.0);
        assert!(r.abs_diff(0xFF) <= 2 && g.abs_diff(0xDA) <= 2 && b.abs_diff(0x8A) <= 2, "got #{r:02X}{g:02X}{b:02X}, expected close to #FFDA8A");
    }

    #[test]
    fn the_default_background_is_pure_black() {
        let (r, g, b) = hsv_to_rgb(BG_DEFAULT_HUE as f32, BG_DEFAULT_SAT as f32 / 100.0, BG_DEFAULT_VAL as f32 / 100.0);
        assert_eq!((r, g, b), (0, 0, 0));
    }

    #[test]
    fn set_hue_wraps_instead_of_going_out_of_range() {
        let c = ThemeColor::new(ACCENT_DEFAULT_HUE, ACCENT_DEFAULT_SAT, ACCENT_DEFAULT_VAL);
        c.set_hue(370);
        assert_eq!(c.hsv().0, 10);
    }

    #[test]
    fn wheel_round_trips_through_a_click_and_back_to_the_same_marker_position() {
        let c = ThemeColor::new(ACCENT_DEFAULT_HUE, ACCENT_DEFAULT_SAT, ACCENT_DEFAULT_VAL);
        let radius = 70.0;
        let (dx, dy) = (35.0, -20.0);
        c.set_from_wheel(dx, dy, radius);
        let (mx, my) = c.wheel_marker(radius);
        assert!((mx - dx).abs() < 0.5 && (my - dy).abs() < 0.5, "expected marker near ({dx}, {dy}), got ({mx}, {my})");
    }

    #[test]
    fn clicking_dead_center_zeroes_saturation() {
        let c = ThemeColor::new(ACCENT_DEFAULT_HUE, ACCENT_DEFAULT_SAT, ACCENT_DEFAULT_VAL);
        c.set_from_wheel(0.0, 0.0, 70.0);
        assert_eq!(c.hsv().1, 0);
    }

    // --- highlight colours ---------------------------------------------------------------------------------------

    use super::TEST_TABLE as TABLE;

    fn clean() {
        set_colours(AppColours::default());
    }

    #[test]
    fn the_first_swatch_is_the_device_default_and_every_swatch_has_a_name() {
        assert_eq!(PRESETS[0].1, 0xFFDA8A);
        assert_eq!(PRESETS.len(), 12);
        for (name, _) in PRESETS {
            assert!(!name.is_empty());
        }
    }

    #[test]
    fn rgb_and_hsv_convert_both_ways_for_every_swatch() {
        for (name, rgb) in PRESETS {
            let back = Hsv::from_rgb(rgb).rgb();
            for s in [16, 8, 0] {
                let (a, b) = ((rgb >> s) & 255, (back >> s) & 255);
                assert!(a.abs_diff(b) <= 4, "{name}: #{rgb:06X} came back as #{back:06X}");
            }
        }
    }

    #[test]
    fn nothing_set_means_every_app_keeps_what_it_was_drawn_with() {
        let _g = TABLE.lock().unwrap_or_else(|e| e.into_inner());
        clean();
        assert_eq!(resolve("Theme Test A", 0x112233, 0xFFDA8A), 0x112233);
        assert!(!apps_follow_global());
        assert!(colours().per_app.is_empty());
    }

    #[test]
    fn an_apps_own_colour_beats_the_global_one_which_beats_the_design() {
        let _g = TABLE.lock().unwrap_or_else(|e| e.into_inner());
        clean();
        set_apps_follow_global(true);
        assert_eq!(resolve("Theme Test A", 0x112233, 0xABCDEF), 0xABCDEF, "following the global accent");
        set_app_override("Theme Test A", Some(Hsv::new(120, 100, 100)));
        assert_eq!(resolve("Theme Test A", 0x112233, 0xABCDEF), 0x00FF00, "its own colour wins");
        assert_eq!(resolve("Theme Test B", 0x112233, 0xABCDEF), 0xABCDEF, "another app is untouched");
        set_app_override("Theme Test A", None);
        assert_eq!(resolve("Theme Test A", 0x112233, 0xABCDEF), 0xABCDEF, "FOLLOW GLOBAL puts it back");
        set_apps_follow_global(false);
        assert_eq!(resolve("Theme Test A", 0x112233, 0xABCDEF), 0x112233);
        clean();
    }

    #[test]
    fn a_copy_of_an_app_wears_its_originals_colour() {
        let _g = TABLE.lock().unwrap_or_else(|e| e.into_inner());
        clean();
        set_app_override("Theme Test C", Some(Hsv::new(200, 80, 90)));
        assert_eq!(app_override("Theme Test C 2"), app_override("Theme Test C"));
        assert_eq!(resolve("Theme Test C 3", 0x112233, 0xABCDEF), Hsv::new(200, 80, 90).rgb());
        set_app_override("Theme Test C 2", Some(Hsv::new(300, 50, 50)));
        assert_eq!(app_override("Theme Test C"), Some(Hsv::new(300, 50, 50)), "a colour belongs to the app, so a copy and its original change together");
        assert_eq!(colours().per_app.len(), 1);
        assert_eq!(app_override("Theme Test Cx"), None, "a name that merely starts alike is another app");
        assert_eq!(app_override("Theme Test 7"), None, "and a number is a copy only from 2 up, of an app that has a colour");
        clean();
    }

    #[test]
    fn text_on_any_highlight_is_readable() {
        for h in (0..360).step_by(5) {
            for (s, v) in [(100, 100), (100, 50), (60, 90), (30, 100), (100, 20), (0, 60)] {
                let c = Hsv::new(h, s, v).rgb();
                let t = on_accent(c);
                assert!(contrast(c, t) >= 4.5, "#{c:06X} with #{t:06X} is {:.2}", contrast(c, t));
            }
        }
    }

    #[test]
    fn a_highlight_is_nudged_until_it_stands_out_from_its_screen() {
        for bg in [0x000000u32, 0x14191F, 0xFFFFFF, 0xECE4D0] {
            for h in (0..360).step_by(10) {
                let fixed = legible_on(Hsv::new(h, 100, 100), bg);
                assert!(contrast(fixed.rgb(), bg) >= MIN_CONTRAST - 0.05, "hue {h} on #{bg:06X}: {:.2}", contrast(fixed.rgb(), bg));
            }
        }
        let fine = Hsv::new(40, 60, 100);
        assert_eq!(legible_on(fine, 0x000000), fine, "a colour that already stands out is left alone");
    }

    #[test]
    fn what_was_chosen_survives_a_restart() {
        let _g = TABLE.lock().unwrap_or_else(|e| e.into_inner());
        clean();
        let dir = std::env::temp_dir().join(format!("portamax-theme-{}", std::process::id()));
        let file = dir.join("theme.txt");
        let (accent, bg) = (ThemeColor::new(10, 20, 30), ThemeColor::new(0, 0, 5));
        set_apps_follow_global(true);
        set_app_override("Theme Test E", Some(Hsv::new(250, 70, 80)));
        set_app_override("Name\twith tab", Some(Hsv::new(1, 2, 3)));
        let mut p = Persist { last: String::new(), dirty_since: None };
        let t0 = std::time::Instant::now();
        assert!(!p.tick(&accent, &bg, t0, &file), "not yet: a change has to settle first");
        assert!(!file.exists());
        assert!(p.tick(&accent, &bg, t0 + std::time::Duration::from_millis(900), &file), "written once it has settled");
        assert!(!p.tick(&accent, &bg, t0 + std::time::Duration::from_secs(5), &file), "and not again while nothing changes");
        // A new start.
        clean();
        let (a2, b2) = (ThemeColor::new(1, 1, 1), ThemeColor::new(2, 2, 2));
        load_from(&file, &a2, &b2);
        assert_eq!(a2.hsv(), (10, 20, 30));
        assert_eq!(b2.hsv(), (0, 0, 5));
        assert!(apps_follow_global());
        assert_eq!(app_override("Theme Test E"), Some(Hsv::new(250, 70, 80)));
        assert_eq!(app_override("Name with tab"), Some(Hsv::new(1, 2, 3)), "a tab in a name cannot break the file");
        let mut fresh = Persist::new(&a2, &b2);
        assert!(!fresh.tick(&a2, &b2, t0 + std::time::Duration::from_secs(9), &file), "a start that changes nothing writes nothing");
        std::fs::remove_dir_all(&dir).ok();
        clean();
    }

    #[test]
    fn a_damaged_file_loses_the_bad_lines_and_nothing_else() {
        let saved = parse("accent=999,1,1\nbackground=0,0,5\napps_follow_global=1\napp\tGood\t10,20,30\napp\tBad\tnope\napp\t\t1,1,1\nrubbish\napp\tToo big\t10,200,30\n");
        assert_eq!(saved.accent, None);
        assert_eq!(saved.background, Some(Hsv::new(0, 0, 5)));
        assert!(saved.colours.apps_follow_global);
        assert_eq!(saved.colours.per_app.len(), 1);
        assert_eq!(saved.colours.per_app["Good"], Hsv::new(10, 20, 30));
        assert!(parse("").colours.per_app.is_empty());
    }

    #[test]
    fn a_quieter_relative_sits_between_the_highlight_and_the_screen() {
        assert_eq!(toward(0xFF0000, 0x000000, 0.0), 0xFF0000);
        assert_eq!(toward(0xFF0000, 0x000000, 1.0), 0x000000);
        assert_eq!(toward(0xFF0000, 0x000000, 0.5), 0x800000);
    }
}

// --- The design colour of the wide-canvas apps ------------------------------------------------------------------------

static NATIVE: Mutex<BTreeMap<String, u32>> = Mutex::new(BTreeMap::new());

/// The shell tells the theme what colour a hand-painted app was drawn with (it has no flavour to ask).
pub fn set_native(name: &str, rgb: u32) {
    if let Ok(mut m) = NATIVE.lock() {
        if m.get(name) != Some(&rgb) { m.insert(name.to_string(), rgb); }
    }
}

pub fn native_of(name: &str) -> Option<u32> {
    NATIVE.lock().ok().and_then(|m| m.get(name).copied())
}
