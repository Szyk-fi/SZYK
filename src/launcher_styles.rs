//! Launcher styles: five ways to choose an app (DECK, ORBIT, WALL, MARQUEE, SHELF) next to today's list (CLASSIC).
//!
//! Everything here is plain Rust with no Slint in it, so every rule can be tested without a window:
//!
//! * `Browser` is the state of one launcher: which apps are listed (a section, a search, favourites), which one is
//!   focused, how far a drag or an animation has moved, and the open request the shell takes (`take_open`).
//! * `Browser::frame` turns that state into a *display list* (`Frame`): flat rectangles, discs, pictures and text, drawn
//!   in order, plus the touch targets (`Hot`). The Slint side (`style_launcher.slint`) only paints the list. The
//!   software renderer ignores corner radius on gradients and draws no drop shadows, so glows are a few layered
//!   translucent shapes and nothing is a gradient.
//! * Opening goes through the same shell path as the list: the shell takes `take_open()` and does what a press on the
//!   list does (`on_enter`, make it active, remember it as recent). Nothing here constructs an app or touches audio.
//!
//! The geometry is in pixels of the panel (ROVE: 764 x 364, the body of the 800 x 480 screen; SNAP: 320 x 240 with a strip
//! of four soft-key labels along the bottom, `compact`). Touch targets are at least `MIN_TOUCH` (48 px) and no text is
//! smaller than `TEXT_MIN` (14 px); both are asserted by the tests on every frame they build.

use std::sync::atomic::{AtomicU8, Ordering};

/// The smallest touch target, and the smallest text, in pixels.
pub const MIN_TOUCH: f32 = 48.0;
pub const TEXT_MIN: f32 = 14.0;
/// The most primitives a frame may have (the Slint side keeps a pool of this many).
pub const POOL: usize = 260;
/// How many apps a shelf, orbit or deck draws either side of the focus.
const REACH: f32 = 5.6;
/// Longest search text (same as the list's FIND).
pub const QUERY_MAX: usize = 18;

// ---------------------------------------------------------------------------------------------------------------------
// The setting
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LauncherStyle {
    Classic,
    Deck,
    Orbit,
    Wall,
    Marquee,
    Shelf,
}

impl LauncherStyle {
    /// What a fresh install shows.
    pub const DEFAULT: LauncherStyle = LauncherStyle::Deck;
    pub const ALL: [LauncherStyle; 6] = [Self::Classic, Self::Deck, Self::Orbit, Self::Wall, Self::Marquee, Self::Shelf];
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "CLASSIC",
            Self::Deck => "DECK",
            Self::Orbit => "ORBIT",
            Self::Wall => "WALL",
            Self::Marquee => "MARQUEE",
            Self::Shelf => "SHELF",
        }
    }
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or(Self::Classic)
    }
    pub fn from_label(s: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|v| v.label().eq_ignore_ascii_case(s.trim()))
    }
    /// One step through the six, stopping at the ends (the Settings row uses left / right).
    pub fn stepped(self, delta: i32) -> Self {
        Self::from_index((self.index() as i32 + delta.signum()).clamp(0, Self::ALL.len() as i32 - 1) as usize)
    }
    /// A short line for the Settings screen.
    pub fn blurb(self) -> &'static str {
        match self {
            Self::Classic => "The list: sections on the left, the picture and text on the right.",
            Self::Deck => "A row of big cards; the middle one is large. Swipe or step left / right.",
            Self::Orbit => "A dial of apps around a glowing hub; the one at the top opens in the hub.",
            Self::Wall => "A dense grid of pictures with section tabs, search and a favourites row.",
            Self::Marquee => "A full-screen picture of the app, with a side rail of recent, favourites and sections.",
            Self::Shelf => "Cartridges on a shelf; the chosen one lifts and slides into the console.",
        }
    }
}

/// The running setting starts here: LauncherStyle::DEFAULT (DECK). A test keeps the two in step.
const INITIAL_STYLE: u8 = 1;
static CURRENT: AtomicU8 = AtomicU8::new(INITIAL_STYLE);

pub fn current() -> LauncherStyle {
    LauncherStyle::from_index(CURRENT.load(Ordering::Relaxed) as usize)
}

/// Sets the style for this run and, outside tests, keeps it in the saves folder so it survives a restart.
pub fn set(style: LauncherStyle) {
    CURRENT.store(style.index() as u8, Ordering::Relaxed);
    if !cfg!(test) {
        save_to(&default_path(), style);
    }
}

pub fn default_path() -> std::path::PathBuf {
    crate::util::saves_dir().join("launcher_style.json")
}

pub fn save_to(path: &std::path::Path, style: LauncherStyle) {
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(path, format!("{{\"style\": \"{}\"}}\n", style.label()));
}

/// The saved style; DECK (the default) when there is no file or it says something else.
pub fn load_from(path: &std::path::Path) -> LauncherStyle {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("style").and_then(|s| s.as_str()).and_then(LauncherStyle::from_label))
        .unwrap_or(LauncherStyle::DEFAULT)
}

/// Reads the saved style into the running setting (call once at start-up).
pub fn load() {
    CURRENT.store(load_from(&default_path()).index() as u8, Ordering::Relaxed);
}

// ---------------------------------------------------------------------------------------------------------------------
// What is listed
// ---------------------------------------------------------------------------------------------------------------------

/// Sections: the list's eight (All apps ... Recent) and Favourites.
pub const CATS_FULL: [&str; 9] = ["ALL APPS", "INSTRUMENTS", "EFFECTS", "SEQUENCING", "LIBRARY", "UTILITIES", "CV TOOLS", "RECENT", "FAVOURITES"];
pub const CATS_SHORT: [&str; 9] = ["ALL", "SOUND", "FX", "SEQ", "LIB", "TOOLS", "CV", "RECENT", "FAVS"];
pub const RECENT: usize = 7;
pub const FAVS: usize = 8;

/// The section a manifest's `category` word files an app under (the same table as the list; an app whose manifest says
/// nothing is filed by the shell with its own fallback).
pub fn category_index(word: &str) -> usize {
    match word {
        "instrument" | "ai" | "kids" => 1,
        "effect" => 2,
        "sequencer" => 3,
        "library" => 4,
        "cv" => 6,
        _ => 5,
    }
}

/// One installed app as the launcher sees it. The shell builds one per app, in app order, so an index here is the
/// app's index everywhere else.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub category: usize,
    pub description: String,
    /// 0xRRGGBB, the app's own colour.
    pub accent: u32,
    pub has_preview: bool,
    pub running: bool,
}

impl Entry {
    fn listed(&self) -> bool {
        !self.name.is_empty() && !crate::util::instance::is_copy(&self.name)
    }
}

/// Favourites: app names, kept in the saves folder.
#[derive(Clone, Debug, Default)]
pub struct Favs {
    pub names: Vec<String>,
    path: Option<std::path::PathBuf>,
}

impl Favs {
    pub fn memory() -> Favs {
        Favs::default()
    }
    pub fn load(path: std::path::PathBuf) -> Favs {
        let names = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v.get("favourites").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|n| n.as_str().map(String::from)).collect()))
            .unwrap_or_default();
        Favs { names, path: Some(path) }
    }
    pub fn contains(&self, name: &str) -> bool {
        self.names.iter().any(|n| n == name)
    }
    /// Adds or removes; returns whether it is a favourite now.
    pub fn toggle(&mut self, name: &str) -> bool {
        let now = if let Some(i) = self.names.iter().position(|n| n == name) {
            self.names.remove(i);
            false
        } else {
            self.names.push(name.to_string());
            true
        };
        self.save();
        now
    }
    fn save(&self) {
        if let Some(p) = &self.path {
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(p, serde_json::json!({ "favourites": self.names }).to_string());
        }
    }
}

/// How well `query` matches an app (0 best): the name starts with it, a word of the name does, the name contains it,
/// or the description or section does. None when some word matches nowhere. Same ranking as the list's FIND.
pub fn rank(e: &Entry, query: &str) -> Option<u8> {
    let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
    if words.is_empty() {
        return Some(0);
    }
    let n = e.name.to_lowercase();
    let d = e.description.to_lowercase();
    let c = CATS_FULL[e.category.min(CATS_FULL.len() - 1)].to_lowercase();
    let mut worst = 0;
    for w in &words {
        let r = if n.starts_with(w.as_str()) {
            0
        } else if n.split(|ch: char| !ch.is_alphanumeric()).any(|t| t.starts_with(w.as_str())) {
            1
        } else if n.contains(w.as_str()) {
            2
        } else if d.contains(w.as_str()) || c.contains(w.as_str()) {
            3
        } else {
            return None;
        };
        worst = worst.max(r);
    }
    Some(worst)
}

/// The apps a section or a search lists, as indices into `entries`. A search spans every section, best match first;
/// otherwise a section lists its own apps in app order (Recent: most recent first; Favourites: app order).
pub fn filter(entries: &[Entry], category: usize, query: &str, recent: &[usize], favs: &Favs) -> Vec<usize> {
    if !query.trim().is_empty() {
        let mut hits: Vec<(u8, usize)> = entries.iter().enumerate().filter(|(_, e)| e.listed()).filter_map(|(i, e)| rank(e, query).map(|r| (r, i))).collect();
        hits.sort();
        return hits.into_iter().map(|(_, i)| i).collect();
    }
    match category {
        RECENT => recent.iter().copied().filter(|i| entries.get(*i).is_some_and(|e| e.listed())).collect(),
        FAVS => entries.iter().enumerate().filter(|(_, e)| e.listed() && favs.contains(&e.name)).map(|(i, _)| i).collect(),
        c => entries.iter().enumerate().filter(|(_, e)| e.listed() && (c == 0 || e.category == c)).map(|(i, _)| i).collect(),
    }
}

/// Cuts text into at most `max_lines` lines of about `max_chars` characters at word breaks; a cut ends in "...".
pub fn wrap(text: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    let max_chars = max_chars.max(4);
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut cut = false;
    for word in text.split_whitespace() {
        let word: String = if word.chars().count() > max_chars { word.chars().take(max_chars).collect() } else { word.to_string() };
        let need = if cur.is_empty() { 0 } else { 1 } + word.chars().count();
        if cur.chars().count() + need > max_chars {
            lines.push(std::mem::take(&mut cur));
            if lines.len() == max_lines {
                cut = true;
                break;
            }
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(&word);
    }
    if !cut && !cur.is_empty() {
        lines.push(cur);
    }
    lines.truncate(max_lines);
    if cut {
        if let Some(last) = lines.last_mut() {
            while last.chars().count() + 3 > max_chars {
                last.pop();
            }
            last.push_str("...");
        }
    }
    lines
}

/// `text` shortened with "..." to about `max_chars`.
pub fn clip(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let keep = max_chars.saturating_sub(3).max(1);
        text.chars().take(keep).collect::<String>() + "..."
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The display list
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    None,
    Rect,
    Ellipse,
    Image,
    Text,
}

/// One thing to draw. Colour is 0xRRGGBBAA. Text: `align` 0 left, 1 centre, 2 right. Image: the preview of `app`,
/// `cover` crops it to fill, `radius` rounds (or, equal to half the size, circles) it.
#[derive(Clone, Debug, PartialEq)]
pub struct Prim {
    pub kind: Kind,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: u32,
    pub radius: f32,
    pub text: String,
    pub size: f32,
    pub align: u8,
    pub bold: bool,
    pub app: Option<usize>,
    pub cover: bool,
}

impl Prim {
    pub const NONE: Prim = Prim { kind: Kind::None, x: 0.0, y: 0.0, w: 0.0, h: 0.0, color: 0, radius: 0.0, text: String::new(), size: 0.0, align: 0, bold: false, app: None, cover: false };
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// The item at this position in the list: a tap focuses it, a tap on the focused one opens it.
    Item(usize),
    /// An app by its index in the whole list (a favourite on the Wall's row): opens it.
    App(usize),
    Open,
    /// A panel that swallows taps.
    Block,
    Cat(usize),
    CatStep(i32),
    Find,
    Fav,
    Key(usize),
    /// Marquee rail: 0 recent, 1 favourites, 2 sections.
    Rail(u8),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hot {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub target: Target,
}

pub struct Frame {
    pub w: f32,
    pub h: f32,
    pub compact: bool,
    pub prims: Vec<Prim>,
    pub hots: Vec<Hot>,
}

pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> u32 {
    ((r as u32) << 24) | ((g as u32) << 16) | ((b as u32) << 8) | a as u32
}
const WHITE: u32 = 0xFFFFFFFF;
const BLACK: u32 = 0x000000FF;
const GREY: u32 = 0xB4B4BCFF;
const CHIP: u32 = 0xFFFFFF18;

fn ac(accent: u32, alpha: u8) -> u32 {
    (accent << 8) | alpha as u32
}
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| ((a >> s) & 255) as f32 * (1.0 - t) + ((b >> s) & 255) as f32 * t;
    ((ch(16) as u32) << 16) | ((ch(8) as u32) << 8) | ch(0) as u32
}
fn a8(f: f32) -> u8 {
    (f.clamp(0.0, 1.0) * 255.0) as u8
}

impl Frame {
    fn new(w: f32, h: f32, compact: bool) -> Frame {
        Frame { w, h, compact, prims: Vec::with_capacity(120), hots: Vec::with_capacity(40) }
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: u32, radius: f32) {
        if w <= 0.0 || h <= 0.0 || color & 255 == 0 {
            return;
        }
        self.prims.push(Prim { kind: Kind::Rect, x, y, w, h, color, radius, ..Prim::NONE });
    }
    fn disc(&mut self, cx: f32, cy: f32, r: f32, color: u32) {
        if r <= 0.0 || color & 255 == 0 {
            return;
        }
        self.prims.push(Prim { kind: Kind::Ellipse, x: cx - r, y: cy - r, w: 2.0 * r, h: 2.0 * r, color, ..Prim::NONE });
    }
    fn image(&mut self, app: usize, x: f32, y: f32, w: f32, h: f32, radius: f32, cover: bool) {
        self.prims.push(Prim { kind: Kind::Image, x, y, w, h, color: WHITE, radius, app: Some(app), cover, ..Prim::NONE });
    }
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, x: f32, y: f32, w: f32, h: f32, s: &str, size: f32, color: u32, align: u8, bold: bool) {
        if s.is_empty() || color & 255 == 0 {
            return;
        }
        self.prims.push(Prim { kind: Kind::Text, x, y, w, h, color, text: s.to_string(), size: size.max(TEXT_MIN), align, bold, ..Prim::NONE });
    }
    /// A touch target, cut to the panel. A target the panel cuts below 48 px (a card half off the edge) is dropped:
    /// it cannot be tapped reliably, and a swipe or the keys reach that app. On SNAP there is no touch to size for.
    fn hot(&mut self, x: f32, y: f32, w: f32, h: f32, target: Target) {
        let (x0, y0, x1, y1) = (x.max(0.0), y.max(0.0), (x + w).min(self.w), (y + h).min(self.h));
        let (cw, ch) = (x1 - x0, y1 - y0);
        if cw <= 0.0 || ch <= 0.0 {
            return;
        }
        if !self.compact && (cw < MIN_TOUCH - 0.01 || ch < MIN_TOUCH - 0.01) {
            return;
        }
        self.hots.push(Hot { x: x0, y: y0, w: cw, h: ch, target });
    }
    /// The topmost target under a point (the last one added).
    pub fn hit(&self, x: f32, y: f32) -> Option<&Hot> {
        self.hots.iter().rev().find(|h| x >= h.x && x < h.x + h.w && y >= h.y && y < h.y + h.h)
    }
    pub fn painted(&self) -> usize {
        self.prims.iter().filter(|p| p.kind != Kind::None).count()
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    Left,
    Right,
    Up,
    Down,
    Ok,
    CatPrev,
    CatNext,
    Find,
    Fav,
}

/// The letters of FIND: ten to a row.
pub const FIND_KEYS: [&str; 40] = [
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "SPACE", "DEL", "CLEAR", "DONE",
];
pub const FIND_COLS: usize = 10;

#[derive(Clone, Copy)]
struct Press {
    x0: f32,
    y0: f32,
    pos0: f32,
    dragging: bool,
    vel: f32,
    last_pos: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Launch {
    pub app: usize,
    /// Position in the list of the cartridge that is going in.
    pub at: usize,
    /// 0 to 1.
    pub t: f32,
}
/// How long the cartridge takes to go into the console, seconds.
pub const LAUNCH_SECONDS: f32 = 0.55;
/// How long a Marquee picture takes to change, seconds.
const FADE_SECONDS: f32 = 0.30;

pub struct Browser {
    pub style: LauncherStyle,
    pub w: f32,
    pub h: f32,
    pub compact: bool,
    pub entries: Vec<Entry>,
    pub recent: Vec<usize>,
    pub favs: Favs,
    pub category: usize,
    pub query: String,
    /// The apps listed now (indices into `entries`).
    pub items: Vec<usize>,
    /// The focused position in `items`.
    pub focus: usize,
    /// Where the picture currently is (a float position that eases to `focus`; the Wall's is `scroll`, in rows).
    pub pos: f32,
    pub scroll: f32,
    /// Where the Wall's scroll is heading (a whole row).
    scroll_to: f32,
    /// The FIND letters: the cursor key, while open.
    pub find: Option<usize>,
    /// Marquee: the rail shows the sections instead of the apps.
    pub rail_cats: bool,
    pub launching: Option<Launch>,
    opened: Option<usize>,
    press: Option<Press>,
    fade: Option<(usize, f32)>,
    shown: Option<usize>,
    dirty: bool,
}

impl Browser {
    pub fn new(entries: Vec<Entry>, favs: Favs, w: f32, h: f32, compact: bool) -> Browser {
        let mut b = Browser {
            style: LauncherStyle::Deck,
            w,
            h,
            compact,
            entries,
            recent: Vec::new(),
            favs,
            category: 0,
            query: String::new(),
            items: Vec::new(),
            focus: 0,
            pos: 0.0,
            scroll: 0.0,
            scroll_to: 0.0,
            find: None,
            rail_cats: false,
            launching: None,
            opened: None,
            press: None,
            fade: None,
            shown: None,
            dirty: true,
        };
        b.refilter();
        b
    }

    pub fn set_style(&mut self, s: LauncherStyle) {
        if self.style != s {
            self.style = s;
            self.launching = None;
            self.press = None;
            self.find = None;
            self.pos = self.focus as f32;
            self.ensure_visible();
            self.scroll = self.scroll_to;
            self.dirty = true;
        }
    }
    pub fn set_size(&mut self, w: f32, h: f32, compact: bool) {
        if (self.w, self.h, self.compact) != (w, h, compact) {
            self.w = w;
            self.h = h;
            self.compact = compact;
            self.ensure_visible();
            self.scroll = self.scroll_to;
            self.dirty = true;
        }
    }
    pub fn set_recent(&mut self, recent: &[usize]) {
        if self.recent != recent {
            self.recent = recent.to_vec();
            if self.category == RECENT {
                self.refilter();
            }
        }
    }
    pub fn set_running(&mut self, running: &[bool]) {
        for (e, r) in self.entries.iter_mut().zip(running) {
            if e.running != *r {
                e.running = *r;
                self.dirty = true;
            }
        }
    }
    /// Puts the focus on a position at once, no animation (a jump: the shell after a search, the pictures, the tests).
    pub fn focus_item(&mut self, i: usize) {
        self.focus = i.min(self.items.len().saturating_sub(1));
        self.pos = self.focus as f32;
        self.scroll_to = 0.0;
        self.ensure_visible();
        self.scroll = self.scroll_to;
        self.dirty = true;
    }
    /// The focused app (index into `entries`).
    pub fn focused(&self) -> Option<usize> {
        self.items.get(self.focus).copied()
    }
    /// Whether an app is about to be opened: taken once by the shell, which then opens it exactly as a press on the list does.
    pub fn take_open(&mut self) -> Option<usize> {
        self.opened.take()
    }
    pub fn busy(&self) -> bool {
        self.launching.is_some()
    }

    fn refilter(&mut self) {
        let keep = self.focused();
        self.items = filter(&self.entries, self.category, &self.query, &self.recent, &self.favs);
        self.focus = keep.and_then(|a| self.items.iter().position(|i| *i == a)).unwrap_or(0).min(self.items.len().saturating_sub(1));
        self.pos = self.focus as f32;
        self.scroll_to = 0.0;
        self.ensure_visible();
        self.scroll = self.scroll_to;
        self.dirty = true;
    }
    pub fn set_category(&mut self, c: usize) {
        let c = c.min(FAVS);
        if c != self.category || !self.query.is_empty() {
            self.category = c;
            self.query.clear();
            self.focus = 0;
            self.refilter();
        }
    }
    pub fn cycle_category(&mut self, d: i32) {
        let c = (self.category as i32 + d.signum()).rem_euclid(CATS_FULL.len() as i32) as usize;
        self.query.clear();
        self.category = c;
        self.focus = 0;
        self.refilter();
    }
    pub fn toggle_fav(&mut self) {
        if let Some(a) = self.focused() {
            let name = self.entries[a].name.clone();
            self.favs.toggle(&name);
            if self.category == FAVS {
                self.refilter();
            }
            self.dirty = true;
        }
    }
    /// A key of FIND: a letter, SPACE, DEL, CLEAR. Returns whether the search text changed.
    pub fn edit_query(&mut self, key: &str) -> bool {
        let before = self.query.clone();
        match key {
            "CLEAR" => self.query.clear(),
            "DEL" => {
                self.query.pop();
            }
            "SPACE" => {
                if !self.query.is_empty() && !self.query.ends_with(' ') && self.query.chars().count() < QUERY_MAX {
                    self.query.push(' ');
                }
            }
            k if k.chars().count() == 1 && k.chars().all(|c| c.is_ascii_alphanumeric()) => {
                if self.query.chars().count() < QUERY_MAX {
                    self.query.push_str(&k.to_lowercase());
                }
            }
            _ => {}
        }
        let changed = self.query != before;
        if changed {
            self.focus = 0;
            self.refilter();
        }
        changed
    }

    // ----- moving ---------------------------------------------------------------------------------------------------

    fn cols(&self) -> usize {
        if self.compact { 4 } else { 6 }
    }
    fn set_focus(&mut self, f: usize) {
        let f = f.min(self.items.len().saturating_sub(1));
        if f != self.focus {
            self.focus = f;
            self.dirty = true;
        }
        if self.style == LauncherStyle::Wall {
            self.ensure_visible();
        }
    }
    fn step(&mut self, d: i32) {
        let n = self.items.len();
        if n == 0 {
            return;
        }
        self.set_focus((self.focus as i32 + d).clamp(0, n as i32 - 1) as usize);
    }
    /// One command from the keys, the D-pad or a tap.
    pub fn command(&mut self, c: Cmd) {
        if self.launching.is_some() {
            return;
        }
        self.dirty = true;
        if let Some(k) = self.find {
            match c {
                Cmd::Left => self.find = Some((k + FIND_KEYS.len() - 1) % FIND_KEYS.len()),
                Cmd::Right => self.find = Some((k + 1) % FIND_KEYS.len()),
                Cmd::Up => self.find = Some((k + FIND_KEYS.len() - FIND_COLS) % FIND_KEYS.len()),
                Cmd::Down => self.find = Some((k + FIND_COLS) % FIND_KEYS.len()),
                Cmd::Ok => self.press_key(k),
                Cmd::Find => self.find = None,
                Cmd::CatPrev | Cmd::CatNext | Cmd::Fav => {}
            }
            return;
        }
        let vertical = self.style == LauncherStyle::Marquee;
        let wall = self.style == LauncherStyle::Wall;
        match c {
            Cmd::Left if vertical => self.cycle_category(-1),
            Cmd::Right if vertical => self.cycle_category(1),
            Cmd::Up if vertical => self.step(-1),
            Cmd::Down if vertical => self.step(1),
            Cmd::Left => self.step(-1),
            Cmd::Right => self.step(1),
            Cmd::Up if wall => {
                if self.focus >= self.cols() {
                    self.step(-(self.cols() as i32));
                }
            }
            Cmd::Down if wall => {
                let n = self.items.len();
                if self.focus + self.cols() < n {
                    self.step(self.cols() as i32);
                } else if self.focus / self.cols() < (n.saturating_sub(1)) / self.cols() {
                    self.set_focus(n - 1);
                }
            }
            Cmd::Up => self.cycle_category(-1),
            Cmd::Down => self.cycle_category(1),
            Cmd::CatPrev => self.cycle_category(-1),
            Cmd::CatNext => self.cycle_category(1),
            Cmd::Find => self.find = Some(0),
            Cmd::Fav => self.toggle_fav(),
            Cmd::Ok => self.open_focused(),
        }
        if wall {
            self.scroll_to_focus();
        }
    }
    fn press_key(&mut self, k: usize) {
        match FIND_KEYS[k] {
            "DONE" => self.find = None,
            other => {
                self.edit_query(other);
            }
        }
    }
    fn open_focused(&mut self) {
        let Some(app) = self.focused() else { return };
        if self.style == LauncherStyle::Shelf {
            self.launching = Some(Launch { app, at: self.focus, t: 0.0 });
        } else {
            self.opened = Some(app);
        }
    }
    /// A key of the SNAP (`-` / `+` step, SHIFT with them changes the section, F1 section, F2 FIND, F3 FAV, F4 OPEN; while
    /// FIND is open: `-` / `+` move over the letters, F1 types one, F2 deletes, F3 clears, F4 is done).
    pub fn snap(&mut self, a: crate::snap_input::Action) {
        use crate::snap_input::Action;
        match (a, self.find.is_some()) {
            // The Marquee's list runs up and down, so there `-` / `+` step with Up / Down and SHIFT changes the section.
            (Action::Value { d, shift }, false) if self.style == LauncherStyle::Marquee => {
                let vertical = !shift;
                self.command(match (vertical, d < 0) {
                    (true, true) => Cmd::Up,
                    (true, false) => Cmd::Down,
                    (false, true) => Cmd::Left,
                    (false, false) => Cmd::Right,
                })
            }
            (Action::Value { d, shift: false }, _) => self.command(if d < 0 { Cmd::Left } else { Cmd::Right }),
            (Action::Value { d, shift: true }, false) => self.command(if d < 0 { Cmd::Up } else { Cmd::Down }),
            (Action::Value { d, shift: true }, true) => self.command(if d < 0 { Cmd::Up } else { Cmd::Down }),
            (Action::Soft { key: 0, .. }, false) => self.command(Cmd::CatNext),
            (Action::Soft { key: 1, .. }, false) => self.command(Cmd::Find),
            (Action::Soft { key: 2, .. }, false) => self.command(Cmd::Fav),
            (Action::Soft { key: 3, .. }, false) => self.command(Cmd::Ok),
            (Action::Soft { key: 0, .. }, true) => self.command(Cmd::Ok),
            (Action::Soft { key: 1, .. }, true) => {
                self.edit_query("DEL");
            }
            (Action::Soft { key: 2, .. }, true) => {
                self.edit_query("CLEAR");
            }
            (Action::Soft { key: 3, .. }, true) => self.find = None,
            _ => {}
        }
    }

    // ----- pointer --------------------------------------------------------------------------------------------------

    /// Items per pixel of drag along the style's axis.
    fn drag_pitch(&self) -> f32 {
        let (w, h) = (self.w, self.h);
        match self.style {
            LauncherStyle::Deck => (w * 0.42 * 0.62).max(40.0),
            LauncherStyle::Orbit => 60.0,
            LauncherStyle::Shelf => if self.compact { 76.0 } else { 104.0 },
            LauncherStyle::Marquee => 48.0,
            LauncherStyle::Wall => self.wall_pitch(),
            LauncherStyle::Classic => h,
        }
    }
    fn drag_axis_x(&self) -> bool {
        !matches!(self.style, LauncherStyle::Marquee | LauncherStyle::Wall)
    }
    pub fn pointer_down(&mut self, x: f32, y: f32) {
        if self.launching.is_some() {
            return;
        }
        let base = if self.style == LauncherStyle::Wall { self.scroll } else { self.pos };
        self.press = Some(Press { x0: x, y0: y, pos0: base, dragging: false, vel: 0.0, last_pos: base });
    }
    pub fn pointer_move(&mut self, x: f32, y: f32) {
        let (ax, pitch, n) = (self.drag_axis_x(), self.drag_pitch(), self.items.len());
        let wall = self.style == LauncherStyle::Wall;
        let find_open = self.find.is_some();
        let max_rows = self.wall_rows_total().saturating_sub(1) as f32;
        let Some(p) = self.press.as_mut() else { return };
        if find_open || n == 0 {
            return;
        }
        let d = if ax { x - p.x0 } else { y - p.y0 };
        if !p.dragging && d.abs() > 8.0 {
            p.dragging = true;
        }
        if p.dragging {
            let moved = -d / pitch;
            if wall {
                self.scroll = (p.pos0 + moved).clamp(0.0, max_rows);
            } else {
                // The Marquee rail and the Wall move down the screen with the finger; the others move opposite it.
                self.pos = (p.pos0 + moved).clamp(0.0, (n - 1) as f32);
                let f = self.pos.round() as usize;
                if f != self.focus {
                    self.focus = f;
                }
            }
            self.dirty = true;
        }
    }
    pub fn pointer_up(&mut self, x: f32, y: f32) {
        let Some(p) = self.press.take() else { return };
        if p.dragging {
            // Throw: land where the speed carries it, always on a whole position.
            let n = self.items.len();
            if self.style == LauncherStyle::Wall {
                let vis = self.wall_rows_visible();
                let max = (self.wall_rows_total() as f32 - vis as f32).max(0.0);
                let target = (self.scroll + p.vel * 0.18).round().clamp(0.0, max);
                self.scroll_to = target;
                let lo = target as usize;
                let row = (self.focus / self.cols()).clamp(lo, lo + vis.saturating_sub(1));
                if n > 0 {
                    self.focus = (row * self.cols() + self.focus % self.cols()).min(n - 1);
                }
            } else if n > 0 {
                let t = (self.pos + p.vel * 0.18).round().clamp(0.0, (n - 1) as f32);
                self.focus = t as usize;
            }
            self.dirty = true;
            return;
        }
        // A tap.
        let f = self.frame();
        let Some(hot) = f.hit(x, y).cloned() else { return };
        self.tap(hot.target);
    }
    pub fn tap(&mut self, t: Target) {
        self.dirty = true;
        match t {
            Target::Item(i) => {
                if self.find.is_some() {
                    return;
                }
                if i == self.focus {
                    self.open_focused();
                } else {
                    self.set_focus(i);
                    if self.style == LauncherStyle::Wall {
                        self.scroll_to_focus();
                    }
                }
            }
            Target::App(a) => {
                if self.entries.get(a).is_some_and(|e| e.listed()) {
                    self.opened = Some(a);
                }
            }
            Target::Open => self.open_focused(),
            Target::Block => {}
            Target::Cat(c) => {
                self.find = None;
                self.set_category(c);
            }
            Target::CatStep(d) => self.cycle_category(d),
            Target::Find => self.find = if self.find.is_some() { None } else { Some(0) },
            Target::Fav => self.toggle_fav(),
            Target::Key(k) => {
                self.find = Some(k);
                self.press_key(k);
            }
            Target::Rail(0) => {
                self.rail_cats = false;
                self.set_category(RECENT);
            }
            Target::Rail(1) => {
                self.rail_cats = false;
                self.set_category(FAVS);
            }
            Target::Rail(_) => self.rail_cats = !self.rail_cats,
        }
    }
    /// A wheel or two-finger scroll: `dy` > 0 moves forward, in notches.
    pub fn wheel(&mut self, dx: f32, dy: f32) {
        if self.launching.is_some() || self.find.is_some() {
            return;
        }
        let d = if dy.abs() >= dx.abs() { dy } else { dx };
        if d.abs() < 0.5 {
            return;
        }
        let step = if self.style == LauncherStyle::Wall { self.cols() as i32 } else { 1 };
        self.step(-(d.signum() as i32) * step);
        if self.style == LauncherStyle::Wall {
            self.scroll_to_focus();
        }
        self.dirty = true;
    }

    // ----- animation ------------------------------------------------------------------------------------------------

    /// Advances the animations by `dt` seconds. Returns whether the picture changed (the shell redraws only then).
    pub fn tick(&mut self, dt: f32) -> bool {
        let dt = dt.clamp(0.0, 0.1);
        let mut moving = std::mem::take(&mut self.dirty);
        let dragging = self.press.is_some_and(|p| p.dragging);
        if let Some(p) = self.press.as_mut() {
            if p.dragging && dt > 0.0 {
                let cur = if self.style == LauncherStyle::Wall { self.scroll } else { self.pos };
                // Speed in positions a second, smoothed; the Wall's and the rail's axis is the screen's, the others' is the finger's.
                p.vel = 0.5 * p.vel + 0.5 * (cur - p.last_pos) / dt;
                p.last_pos = cur;
            }
        }
        if !dragging {
            let k = 1.0 - (-dt * 16.0).exp();
            let target = self.focus as f32;
            if (self.pos - target).abs() > 0.0005 {
                self.pos += (target - self.pos) * k;
                moving = true;
            } else if self.pos != target {
                self.pos = target;
                moving = true;
            }
            let st = self.wall_target();
            if self.style == LauncherStyle::Wall {
                if (self.scroll - st).abs() > 0.0005 {
                    self.scroll += (st - self.scroll) * k;
                    moving = true;
                } else if self.scroll != st {
                    self.scroll = st;
                    moving = true;
                }
            }
        }
        // Marquee: the picture dips to black and comes back as the focused app changes.
        let now = self.focused();
        if self.style == LauncherStyle::Marquee {
            if now != self.shown {
                if let Some(prev) = self.shown {
                    if now.is_some() {
                        self.fade = Some((prev, 0.0));
                    }
                }
                self.shown = now;
            }
            if let Some((from, t)) = self.fade {
                let t = t + dt / FADE_SECONDS;
                self.fade = if t >= 1.0 { None } else { Some((from, t)) };
                moving = true;
            }
        } else {
            self.shown = now;
            self.fade = None;
        }
        if let Some(l) = self.launching.as_mut() {
            l.t += dt / LAUNCH_SECONDS;
            moving = true;
            if l.t >= 1.0 {
                let app = l.app;
                self.launching = None;
                self.opened = Some(app);
            }
        }
        moving
    }
    /// True while something is animating (a picture is not at rest).
    pub fn animating(&self) -> bool {
        self.launching.is_some() || self.fade.is_some() || (self.pos - self.focus as f32).abs() > 0.0005 || (self.style == LauncherStyle::Wall && (self.scroll - self.wall_target()).abs() > 0.0005)
    }

    // ----- wall geometry --------------------------------------------------------------------------------------------

    fn wall_has_favs(&self) -> bool {
        !self.compact && self.category != FAVS && self.query.is_empty() && self.entries.iter().any(|e| e.listed() && self.favs.contains(&e.name))
    }
    fn wall_top(&self) -> f32 {
        if self.compact {
            24.0
        } else if self.wall_has_favs() {
            56.0 + 58.0
        } else {
            56.0
        }
    }
    fn wall_tile_w(&self) -> f32 {
        let gap = if self.compact { 4.0 } else { 8.0 };
        let m = if self.compact { 4.0 } else { 8.0 };
        (self.w - 2.0 * m - (self.cols() as f32 - 1.0) * gap) / self.cols() as f32
    }
    fn wall_tile_h(&self) -> f32 {
        self.wall_tile_w() * 0.6 + if self.compact { 16.0 } else { 22.0 }
    }
    fn wall_pitch(&self) -> f32 {
        self.wall_tile_h() + if self.compact { 4.0 } else { 8.0 }
    }
    fn wall_rows_visible(&self) -> usize {
        let bottom = if self.compact { self.h - 20.0 } else { self.h };
        (((bottom - self.wall_top() - WALL_PAD) / self.wall_pitch()).floor() as usize).max(1)
    }
    fn wall_rows_total(&self) -> usize {
        self.items.len().div_ceil(self.cols())
    }
    fn wall_target(&self) -> f32 {
        self.scroll_to
    }
    /// Moves the scroll target the least that brings the focused row into view.
    fn ensure_visible(&mut self) {
        let row = (self.focus / self.cols()) as f32;
        let vis = self.wall_rows_visible() as f32;
        let max = (self.wall_rows_total() as f32 - vis).max(0.0);
        let mut t = self.scroll_to;
        if row < t {
            t = row;
        } else if row > t + vis - 1.0 {
            t = row - vis + 1.0;
        }
        self.scroll_to = t.clamp(0.0, max);
    }
    fn scroll_to_focus(&mut self) {
        self.ensure_visible();
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------------------------------------------------

const DEFAULT_ACCENT: u32 = 0xFFDA8A;
/// Room above the first Wall row so the focused (enlarged) tile's ring is not cut by the top bar.
const WALL_PAD: f32 = 8.0;

fn initials(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).take(2).collect::<String>().to_uppercase()
}

impl Browser {
    fn acc(&self) -> u32 {
        self.focused().map(|a| self.entries[a].accent).unwrap_or(DEFAULT_ACCENT)
    }

    /// The display list of the launcher as it is now.
    pub fn frame(&self) -> Frame {
        let mut f = Frame::new(self.w, self.h, self.compact);
        if self.items.is_empty() {
            self.empty(&mut f);
        } else {
            match self.style {
                LauncherStyle::Deck | LauncherStyle::Classic => self.deck(&mut f),
                LauncherStyle::Orbit => self.orbit(&mut f),
                LauncherStyle::Wall => self.wall(&mut f),
                LauncherStyle::Marquee => self.marquee(&mut f),
                LauncherStyle::Shelf => self.shelf(&mut f),
            }
        }
        if let Some(k) = self.find {
            self.find_overlay(&mut f, k);
        }
        if self.compact {
            self.strip(&mut f);
        }
        f.prims.truncate(POOL);
        f
    }

    /// A picture of an app in a box: its preview, or (with no file) a flat tile with its initials.
    fn art(&self, f: &mut Frame, app: usize, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let e = &self.entries[app];
        if e.has_preview {
            f.image(app, x, y, w, h, r, true);
        } else {
            f.rect(x, y, w, h, (mix(e.accent, 0, 0.78) << 8) | 255, r);
            f.text(x, y, w, h, &initials(&e.name), (h * 0.42).clamp(TEXT_MIN, 44.0), ac(e.accent, 255), 1, true);
        }
    }

    fn empty(&self, f: &mut Frame) {
        if !f.compact {
            self.header(f, 0.0);
        } else {
            self.compact_label(f);
        }
        let msg = if !self.query.is_empty() {
            "No app matches.\nDelete a letter or CLEAR."
        } else if self.category == FAVS {
            "No favourites yet.\nChoose an app and press FAV."
        } else if self.category == RECENT {
            "No recent apps yet.\nChoose ALL to begin."
        } else {
            "Nothing here."
        };
        let (a, b) = msg.split_once('\n').unwrap_or((msg, ""));
        let cy = f.h * 0.45;
        f.text(0.0, cy - 24.0, f.w, 26.0, a, 20.0, WHITE, 1, true);
        f.text(0.0, cy + 6.0, f.w, 22.0, b, 15.0, GREY, 1, false);
    }

    /// Section chips along the top, then FIND and FAV (ROVE size).
    fn header(&self, f: &mut Frame, y: f32) {
        let acc = self.acc();
        let mut x = 8.0;
        for (c, label) in CATS_SHORT.iter().enumerate() {
            let w = (label.len() as f32 * 9.0 + 18.0).max(48.0);
            let on = self.category == c && self.query.is_empty();
            f.rect(x, y + 7.0, w, 34.0, if on { ac(acc, 255) } else { CHIP }, 6.0);
            f.text(x, y + 7.0, w, 34.0, label, 14.0, if on { BLACK } else { WHITE }, 1, true);
            f.hot(x, y, w, 48.0, Target::Cat(c));
            x += w + 6.0;
        }
        self.find_fav_buttons(f, y + 7.0, 34.0, f.w - 8.0, 48.0, y);
    }
    /// FAV then FIND, right-aligned to `right`.
    fn find_fav_buttons(&self, f: &mut Frame, y: f32, h: f32, right: f32, hot_h: f32, hot_y: f32) {
        let acc = self.acc();
        let is_fav = self.focused().is_some_and(|a| self.favs.contains(&self.entries[a].name));
        let fw = 78.0;
        f.rect(right - fw, y, fw, h, if is_fav { ac(acc, 255) } else { CHIP }, 6.0);
        f.text(right - fw, y, fw, h, if is_fav { "- FAV" } else { "+ FAV" }, 14.0, if is_fav { BLACK } else { WHITE }, 1, true);
        f.hot(right - fw, hot_y, fw, hot_h, Target::Fav);
        let sw = 100.0;
        let x = right - fw - 6.0 - sw;
        let on = self.find.is_some() || !self.query.is_empty();
        f.rect(x, y, sw, h, if on { ac(acc, 255) } else { CHIP }, 6.0);
        let label = if self.query.is_empty() { "FIND".to_string() } else { format!("\"{}\"", clip(&self.query, 8)) };
        f.text(x, y, sw, h, &label, 14.0, if on { BLACK } else { WHITE }, 1, true);
        f.hot(x, hot_y, sw, hot_h, Target::Find);
    }

    /// SNAP: the section and the position along the top.
    fn compact_label(&self, f: &mut Frame) {
        let acc = self.acc();
        let n = self.items.len();
        let left = if self.query.is_empty() { CATS_FULL[self.category].to_string() } else { format!("FIND \"{}\"", clip(&self.query, 9)) };
        f.text(6.0, 2.0, 220.0, 20.0, &left, 14.0, ac(acc, 255), 0, true);
        f.text(220.0, 2.0, 94.0, 20.0, &if n == 0 { "0".to_string() } else { format!("{}/{}", self.focus + 1, n) }, 14.0, GREY, 2, false);
    }
    /// SNAP: the four soft-key labels along the bottom.
    fn strip(&self, f: &mut Frame) {
        let y = f.h - 20.0;
        f.rect(0.0, y, f.w, 20.0, 0x15151aFF, 0.0);
        let labels = if self.find.is_some() { ["TYPE", "DEL", "CLEAR", "DONE"] } else { ["SECTION", "FIND", "FAV", "OPEN"] };
        for (i, l) in labels.iter().enumerate() {
            f.text(i as f32 * f.w / 4.0, y, f.w / 4.0, 20.0, l, 14.0, WHITE, 1, true);
        }
    }

    /// The name, section and description of the focused app as lines of text.
    #[allow(clippy::too_many_arguments)]
    fn info(&self, f: &mut Frame, x: f32, y: f32, w: f32, name_size: f32, desc_size: f32, desc_lines: usize, align: u8, tag: bool) -> f32 {
        let Some(app) = self.focused() else { return y };
        let e = &self.entries[app];
        let mut y = y;
        let cw = |s: f32| (w / (s * 0.56)) as usize;
        f.text(x, y, w, name_size + 8.0, &clip(&e.name, cw(name_size)), name_size, WHITE, align, true);
        y += name_size + 8.0;
        if tag {
            let t = format!("{}{}   {} / {}", CATS_FULL[e.category.min(7)], if e.running { "   RUNNING" } else { "" }, self.focus + 1, self.items.len());
            f.text(x, y, w, 20.0, &clip(&t, cw(14.0)), 14.0, ac(e.accent, 255), align, false);
            y += 24.0;
        }
        for line in wrap(&e.description, cw(desc_size), desc_lines) {
            f.text(x, y, w, desc_size + 5.0, &line, desc_size, GREY, align, false);
            y += desc_size + 5.0;
        }
        y
    }

    fn play_button(&self, f: &mut Frame, x: f32, y: f32, w: f32, h: f32) {
        f.rect(x, y, w, h, ac(self.acc(), 255), 8.0);
        f.text(x, y, w, h, "PLAY", 20.0, BLACK, 1, true);
        f.hot(x, y, w, h, Target::Open);
    }

    // ----- DECK -----------------------------------------------------------------------------------------------------

    fn deck(&self, f: &mut Frame) {
        let (w, h) = (f.w, f.h);
        let n = self.items.len();
        let (band_top, band_bot) = if self.compact { (24.0, 136.0) } else { self.header(f, 0.0); (56.0, h - 122.0) };
        if self.compact {
            self.compact_label(f);
        }
        let ch = if self.compact { 92.0 } else { ((band_bot - band_top) * 0.90).min(w * 0.42 * 0.6) };
        let cw = ch / 0.6;
        let cy = band_top + (band_bot - band_top) / 2.0;
        let cx = w / 2.0;
        let mut order: Vec<(usize, f32)> = (0..n).map(|i| (i, i as f32 - self.pos)).filter(|(_, d)| d.abs() <= 3.4).collect();
        order.sort_by(|a, b| b.1.abs().partial_cmp(&a.1.abs()).unwrap_or(std::cmp::Ordering::Equal));
        for (i, d) in order {
            let ad = d.abs();
            let s = if ad <= 1.0 { 1.0 - 0.30 * ad } else { 0.70 - 0.12 * (ad - 1.0).min(2.0) };
            let off = if ad <= 1.0 { ad * (0.85 * cw + 10.0) } else { 0.85 * cw + 10.0 + (ad - 1.0) * (0.70 * cw * 0.62) };
            let (wc, hc) = (cw * s, ch * s);
            let x = cx + d.signum() * off - wc / 2.0;
            let y = cy - hc / 2.0;
            let app = self.items[i];
            let e = &self.entries[app];
            let fa = (1.0 - ad).clamp(0.0, 1.0);
            if fa > 0.05 {
                for (g, a) in [(18.0, 10.0), (12.0, 18.0), (6.0, 30.0)] {
                    f.rect(x - g, y - g, wc + 2.0 * g, hc + 2.0 * g, ac(e.accent, a8(a / 255.0 * fa)), 14.0 + g);
                }
            }
            f.rect(x, y, wc, hc, (mix(e.accent, 0x2c2c32, ad.min(1.0)) << 8) | 255, 12.0);
            self.art(f, app, x + 2.0, y + 2.0, wc - 4.0, hc - 4.0, 10.0);
            if e.running {
                f.disc(x + wc - 12.0, y + 12.0, 5.0, WHITE);
            }
            f.rect(x, y, wc, hc, rgba(0, 0, 0, a8(0.62 * ad.min(1.0))), 12.0);
            f.hot(x, y, wc, hc, Target::Item(i));
        }
        if self.compact {
            self.info(f, 8.0, 138.0, w - 16.0, 22.0, 14.0, 2, 1, false);
        } else {
            let y = h - 112.0;
            self.info(f, 24.0, y, w - 24.0 - 190.0, 28.0, 15.0, 2, 0, true);
            self.play_button(f, w - 24.0 - 150.0, y + 8.0, 150.0, 56.0);
        }
    }

    // ----- ORBIT ----------------------------------------------------------------------------------------------------

    fn orbit(&self, f: &mut Frame) {
        let (w, h) = (f.w, f.h);
        let n = self.items.len();
        let uh = if self.compact { h - 20.0 } else { h };
        let (cx, cy) = if self.compact { (100.0, uh * 0.5) } else { (w * 0.36, h * 0.5) };
        let (ring, r_small, r_big, step) = if self.compact { (70.0, 22.0, 30.0, 30.0_f32) } else { ((h * 0.5 - 52.0).min(cx - 64.0), 26.0, 44.0, 27.0) };
        let hub = ring * 0.58;
        let acc = self.acc();
        f.disc(cx, cy, ring + 2.0, ac(acc, 60));
        f.disc(cx, cy, ring - 1.0, BLACK);
        for (g, a) in [(30.0, 8), (22.0, 12), (14.0, 18), (7.0, 26)] {
            f.disc(cx, cy, hub + g * if self.compact { 0.6 } else { 1.0 }, ac(acc, a));
        }
        f.disc(cx, cy, hub, ac(acc, 150));
        f.disc(cx, cy, hub - 2.0, 0x08080AFF);
        if let Some(app) = self.focused() {
            let e = &self.entries[app];
            let hw = hub * 1.3;
            self.art(f, app, cx - hw / 2.0, cy - hub * 0.70, hw, hw * 0.6, 6.0);
            if !self.compact {
                f.text(cx - hub * 0.8, cy + 14.0, hub * 1.6, 22.0, &clip(&e.name, 16), 16.0, WHITE, 1, true);
                f.text(cx - hub * 0.9, cy + 38.0, hub * 1.8, 20.0, CATS_FULL[e.category.min(7)], 14.0, ac(e.accent, 255), 1, false);
            }
        }
        let mut order: Vec<(usize, f32)> = (0..n).map(|i| (i, i as f32 - self.pos)).filter(|(_, d)| d.abs() <= REACH).collect();
        order.sort_by(|a, b| b.1.abs().partial_cmp(&a.1.abs()).unwrap_or(std::cmp::Ordering::Equal));
        for (i, d) in order {
            let ad = d.abs();
            let th = (-90.0 + d * step).to_radians();
            let (x, y) = (cx + ring * th.cos(), cy + ring * th.sin());
            let fa = (1.0 - ad).clamp(0.0, 1.0);
            let r = r_small + (r_big - r_small) * fa;
            let app = self.items[i];
            let e = &self.entries[app];
            // Square pictures on rounded frames: the software renderer cannot clip a picture to a circle.
            if fa > 0.05 {
                for (g, a) in [(12.0, 14.0), (7.0, 24.0), (3.0, 44.0)] {
                    f.rect(x - r - g, y - r - g, 2.0 * (r + g), 2.0 * (r + g), ac(e.accent, a8(a / 255.0 * fa)), 10.0 + g);
                }
            }
            f.rect(x - r - 2.0, y - r - 2.0, 2.0 * r + 4.0, 2.0 * r + 4.0, ac(e.accent, 110 + (fa * 145.0) as u8), 9.0);
            f.rect(x - r, y - r, 2.0 * r, 2.0 * r, BLACK, 7.0);
            self.art(f, app, x - r + 1.5, y - r + 1.5, 2.0 * r - 3.0, 2.0 * r - 3.0, 6.0);
            f.rect(x - r, y - r, 2.0 * r, 2.0 * r, rgba(0, 0, 0, a8(0.55 * (ad / 2.5).min(1.0))), 7.0);
            f.hot(x - r, y - r, 2.0 * r, 2.0 * r, Target::Item(i));
        }
        if self.compact {
            let x0 = 208.0;
            let pw = w - x0 - 4.0;
            let cw = |s: f32| (pw / (s * 0.56)) as usize;
            f.text(x0, 2.0, pw, 20.0, &clip(CATS_FULL[self.category], cw(14.0)), 14.0, ac(acc, 255), 0, true);
            f.text(x0, 22.0, pw, 18.0, &format!("{}/{}", self.focus + 1, n), 14.0, GREY, 0, false);
            if let Some(app) = self.focused() {
                let e = &self.entries[app];
                let mut y = 44.0;
                for l in wrap(&e.name, cw(16.0), 2) {
                    f.text(x0, y, pw, 20.0, &l, 16.0, WHITE, 0, true);
                    y += 20.0;
                }
                y += 4.0;
                for l in wrap(&e.description, cw(14.0), 4) {
                    f.text(x0, y, pw, 18.0, &l, 14.0, GREY, 0, false);
                    y += 17.0;
                }
            }
            return;
        }
        let x0 = cx + ring + r_big + 14.0;
        let pw = w - x0 - 8.0;
        f.rect(x0, 8.0, 48.0, 48.0, CHIP, 8.0);
        f.text(x0, 8.0, 48.0, 48.0, "<", 22.0, WHITE, 1, true);
        f.hot(x0, 8.0, 48.0, 48.0, Target::CatStep(-1));
        f.rect(x0 + pw - 48.0, 8.0, 48.0, 48.0, CHIP, 8.0);
        f.text(x0 + pw - 48.0, 8.0, 48.0, 48.0, ">", 22.0, WHITE, 1, true);
        f.hot(x0 + pw - 48.0, 8.0, 48.0, 48.0, Target::CatStep(1));
        let label = if self.query.is_empty() { CATS_FULL[self.category].to_string() } else { format!("FIND \"{}\"", clip(&self.query, 8)) };
        f.text(x0 + 48.0, 8.0, pw - 96.0, 48.0, &label, 14.0, ac(acc, 255), 1, true);
        let y = self.info(f, x0, 66.0, pw, 22.0, 14.0, 5, 0, true);
        let _ = y;
        self.play_button(f, x0, h - 132.0, pw, 52.0);
        let bw = (pw - 8.0) / 2.0;
        let on = self.find.is_some() || !self.query.is_empty();
        f.rect(x0, h - 72.0, bw, 48.0, if on { ac(acc, 255) } else { CHIP }, 8.0);
        f.text(x0, h - 72.0, bw, 48.0, "FIND", 14.0, if on { BLACK } else { WHITE }, 1, true);
        f.hot(x0, h - 72.0, bw, 48.0, Target::Find);
        let is_fav = self.focused().is_some_and(|a| self.favs.contains(&self.entries[a].name));
        f.rect(x0 + bw + 8.0, h - 72.0, bw, 48.0, if is_fav { ac(acc, 255) } else { CHIP }, 8.0);
        f.text(x0 + bw + 8.0, h - 72.0, bw, 48.0, if is_fav { "- FAV" } else { "+ FAV" }, 14.0, if is_fav { BLACK } else { WHITE }, 1, true);
        f.hot(x0 + bw + 8.0, h - 72.0, bw, 48.0, Target::Fav);
    }

    // ----- WALL -----------------------------------------------------------------------------------------------------

    fn wall(&self, f: &mut Frame) {
        let (w, h) = (f.w, f.h);
        let n = self.items.len();
        let cols = self.cols();
        let (tw, th, pitch) = (self.wall_tile_w(), self.wall_tile_h(), self.wall_pitch());
        let (m, gap) = if self.compact { (4.0, 4.0) } else { (8.0, 8.0) };
        let top = self.wall_top();
        let mut focused_tile: Option<(usize, f32, f32)> = None;
        for i in 0..n {
            let (r, c) = (i / cols, i % cols);
            let y = top + WALL_PAD + (r as f32 - self.scroll) * pitch;
            if y > h || y + th < top - 2.0 {
                continue;
            }
            let x = m + c as f32 * (tw + gap);
            if i == self.focus {
                focused_tile = Some((i, x, y));
                continue;
            }
            self.wall_tile(f, i, x, y, tw, th, 1.0, false);
        }
        if let Some((i, x, y)) = focused_tile {
            let k = 1.12;
            let (w2, h2) = (tw * k, th * k);
            self.wall_tile(f, i, x - (w2 - tw) / 2.0, y - (h2 - th) / 2.0, w2, h2, k, true);
        }
        // What scrolls under the top bar is hidden by a flat black bar, then the bar is drawn.
        f.rect(0.0, 0.0, w, if self.compact { top } else { top + 5.0 }, BLACK, 0.0);
        if self.compact {
            f.rect(0.0, h - 20.0, w, 20.0, BLACK, 0.0);
            self.compact_label(f);
        } else {
            self.header(f, 0.0);
            if top > 60.0 {
                let acc = self.acc();
                f.text(8.0, 60.0, 56.0, 44.0, "FAVS", 14.0, ac(acc, 255), 0, true);
                let mut x = 64.0;
                for e in self.entries.iter().enumerate().filter(|(_, e)| e.listed() && self.favs.contains(&e.name)).take(12) {
                    let (a, en) = e;
                    f.rect(x, 62.0, 48.0, 40.0, ac(en.accent, 255), 7.0);
                    self.art(f, a, x + 2.0, 64.0, 44.0, 36.0, 5.0);
                    f.hot(x, 58.0, 48.0, 48.0, Target::App(a));
                    x += 54.0;
                }
            }
        }
        // A thin position bar at the right edge.
        let vis = self.wall_rows_visible() as f32;
        let total = self.wall_rows_total() as f32;
        if total > vis {
            let area = (if self.compact { h - 20.0 } else { h }) - top - WALL_PAD;
            let bar = (area * vis / total).max(20.0);
            let y = top + WALL_PAD + (area - bar) * (self.scroll / (total - vis)).clamp(0.0, 1.0);
            f.rect(w - 4.0, y, 3.0, bar, ac(self.acc(), 150), 1.0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn wall_tile(&self, f: &mut Frame, i: usize, x: f32, y: f32, tw: f32, th: f32, k: f32, focused: bool) {
        let app = self.items[i];
        let e = &self.entries[app];
        let c = e.accent;
        let (g1, g2) = if focused { (10.0, 5.0) } else { (3.0, 1.5) };
        f.rect(x - g1, y - g1, tw + 2.0 * g1, th + 2.0 * g1, ac(c, if focused { 30 } else { 12 }), 10.0);
        f.rect(x - g2, y - g2, tw + 2.0 * g2, th + 2.0 * g2, ac(c, if focused { 255 } else { 40 }), 8.0);
        f.rect(x, y, tw, th, 0x131317FF, 6.0);
        let ih = (tw - 4.0) * 0.6;
        self.art(f, app, x + 2.0, y + 2.0, tw - 4.0, ih, 4.0);
        let size = 14.0;
        f.text(x + 4.0, y + ih + 3.0, tw - 8.0, th - ih - 4.0, &clip(&e.name, ((tw - 8.0) / (size * 0.58)) as usize), size, if focused { ac(c, 255) } else { WHITE }, if self.compact { 1 } else { 0 }, focused);
        if e.running {
            f.disc(x + tw - 10.0, y + 10.0, 4.0, WHITE);
        }
        let _ = k;
        f.hot(x, y, tw, th, Target::Item(i));
    }

    // ----- MARQUEE --------------------------------------------------------------------------------------------------

    fn marquee(&self, f: &mut Frame) {
        let (w, h) = (f.w, f.h);
        let uh = if self.compact { h - 20.0 } else { h };
        let rail_w = if self.compact { 0.0 } else { 208.0 };
        let hero_w = w - rail_w;
        let Some(cur) = self.focused() else { return };
        let acc = self.entries[cur].accent;
        let (img, dark) = match self.fade {
            Some((from, t)) => if t < 0.5 { (from, t * 2.0) } else { (cur, (1.0 - t) * 2.0) },
            None => (cur, 0.0),
        };
        // The picture fills the area left of the rail; the bands darken its left and bottom so text reads on any picture.
        if self.entries[img].has_preview {
            f.image(img, 0.0, 0.0, hero_w, uh, 0.0, true);
        } else {
            f.rect(0.0, 0.0, hero_w, uh, (mix(self.entries[img].accent, 0, 0.75) << 8) | 255, 0.0);
            f.text(0.0, 0.0, hero_w, uh, &initials(&self.entries[img].name), 120.0, ac(self.entries[img].accent, 90), 1, true);
        }
        // One flat dimming layer over the picture and, behind the text, a flat translucent panel: no gradient, no banding.
        f.rect(0.0, 0.0, hero_w, uh, rgba(0, 0, 0, if self.compact { 110 } else { 60 }), 0.0);
        f.rect(0.0, 0.0, hero_w, uh, rgba(0, 0, 0, a8(dark)), 0.0);
        let e = &self.entries[cur];
        if self.compact {
            self.compact_label(f);
            f.text(8.0, uh - 88.0, w - 16.0, 30.0, &clip(&e.name, 24), 24.0, WHITE, 0, true);
            for (j, l) in wrap(&e.description, 36, 2).iter().enumerate() {
                f.text(8.0, uh - 54.0 + j as f32 * 18.0, w - 16.0, 18.0, l, 14.0, GREY, 0, false);
            }
            return;
        }
        let play_y = h - 88.0;
        let desc_y = play_y - 74.0;
        let name_y = desc_y - 58.0;
        let chip_y = name_y - 34.0;
        f.rect(14.0, chip_y - 12.0, hero_w - 28.0, h - 10.0 - (chip_y - 12.0), rgba(0, 0, 0, 165), 14.0);
        let tag = if self.query.is_empty() { CATS_FULL[e.category.min(7)].to_string() } else { format!("FIND \"{}\"", clip(&self.query, 10)) };
        let tw = tag.len() as f32 * 9.0 + 20.0;
        f.rect(28.0, chip_y, tw, 26.0, ac(acc, 255), 5.0);
        f.text(28.0, chip_y, tw, 26.0, &tag, 14.0, BLACK, 1, true);
        if e.running {
            f.text(28.0 + tw + 10.0, chip_y, 100.0, 26.0, "RUNNING", 14.0, WHITE, 0, true);
        }
        f.text(28.0, name_y, hero_w - 56.0, 52.0, &clip(&e.name, ((hero_w - 56.0) / (40.0 * 0.56)) as usize), 40.0, WHITE, 0, true);
        for (j, l) in wrap(&e.description, ((hero_w - 56.0) / (16.0 * 0.56)) as usize, 3).iter().enumerate() {
            f.text(28.0, desc_y + j as f32 * 22.0, hero_w - 56.0, 22.0, l, 16.0, rgba(225, 225, 232, 255), 0, false);
        }
        self.play_button(f, 28.0, play_y, 160.0, 56.0);
        let is_fav = self.favs.contains(&e.name);
        f.rect(196.0, play_y + 4.0, 96.0, 48.0, if is_fav { ac(acc, 255) } else { rgba(255, 255, 255, 40) }, 8.0);
        f.text(196.0, play_y + 4.0, 96.0, 48.0, if is_fav { "- FAV" } else { "+ FAV" }, 14.0, if is_fav { BLACK } else { WHITE }, 1, true);
        f.hot(196.0, play_y + 4.0, 96.0, 48.0, Target::Fav);
        let on = self.find.is_some() || !self.query.is_empty();
        f.rect(300.0, play_y + 4.0, 96.0, 48.0, if on { ac(acc, 255) } else { rgba(255, 255, 255, 40) }, 8.0);
        f.text(300.0, play_y + 4.0, 96.0, 48.0, "FIND", 14.0, if on { BLACK } else { WHITE }, 1, true);
        f.hot(300.0, play_y + 4.0, 96.0, 48.0, Target::Find);
        // The rail: a black column; recent / favourites / sections tabs on top, then the list under them.
        let rx = hero_w;
        f.rect(rx, 0.0, rail_w, h, BLACK, 0.0);
        f.rect(rx, 0.0, 2.0, h, ac(acc, 90), 0.0);
        let y0 = 52.0;
        let pitch = 48.0;
        let vis = ((h - y0) / pitch).floor();
        let rows = if self.rail_cats { CATS_FULL.len() } else { self.items.len() };
        let cur_row = if self.rail_cats { self.category as f32 } else { self.pos };
        let start = (cur_row - (vis - 1.0) / 2.0).clamp(0.0, (rows as f32 - vis).max(0.0));
        for i in 0..rows {
            let y = y0 + (i as f32 - start) * pitch;
            if y < y0 - pitch || y > h {
                continue;
            }
            let (label, on, target, run) = if self.rail_cats {
                (CATS_FULL[i].to_string(), i == self.category, Target::Cat(i), false)
            } else {
                let en = &self.entries[self.items[i]];
                (en.name.clone(), i == self.focus, Target::Item(i), en.running)
            };
            if on {
                f.rect(rx + 6.0, y + 2.0, rail_w - 12.0, pitch - 4.0, ac(acc, 255), 6.0);
            }
            f.text(rx + 16.0, y, rail_w - 40.0, pitch, &clip(&label, 19), 14.0, if on { BLACK } else { WHITE }, 0, on);
            if run {
                f.disc(rx + rail_w - 14.0, y + pitch / 2.0, 3.5, if on { BLACK } else { WHITE });
            }
            f.hot(rx, y, rail_w, pitch, target);
        }
        f.rect(rx + 2.0, 0.0, rail_w - 2.0, y0, BLACK, 0.0);
        let tabs = [("RECENT", !self.rail_cats && self.category == RECENT, Target::Rail(0)), ("FAVS", !self.rail_cats && self.category == FAVS, Target::Rail(1)), ("CATS", self.rail_cats, Target::Rail(2))];
        let widths = [86.0, 58.0, 58.0];
        let mut x = rx + 6.0;
        for (k, (l, on, t)) in tabs.into_iter().enumerate() {
            let tw = widths[k];
            f.rect(x, 6.0, tw - 4.0, 40.0, if on { ac(acc, 255) } else { CHIP }, 6.0);
            f.text(x, 6.0, tw - 4.0, 40.0, l, 14.0, if on { BLACK } else { WHITE }, 1, true);
            f.hot(x - 2.0, 0.0, tw, 52.0, t);
            x += tw;
        }
    }

    // ----- SHELF ----------------------------------------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn cart(&self, f: &mut Frame, app: usize, x: f32, y: f32, cw: f32, chh: f32, dim: f32) {
        let e = &self.entries[app];
        let body = (mix(0x232329, e.accent, 0.30) << 8) | 255;
        f.rect(x, y, cw, chh, body, 7.0);
        f.rect(x, y, 10.0, 10.0, BLACK, 0.0);
        f.rect(x + cw - 10.0, y, 10.0, 10.0, BLACK, 0.0);
        if !self.compact {
            for k in 0..3 {
                f.rect(x + 14.0, y + 12.0 + k as f32 * 4.0, cw - 28.0, 2.0, rgba(255, 255, 255, 30), 1.0);
            }
        }
        let (lx, ly, lw) = (x + 6.0, y + if self.compact { 14.0 } else { 22.0 }, cw - 12.0);
        let lh = lw * 0.6;
        f.rect(lx, ly, lw, lh + 4.0, 0xE9E5D8FF, 4.0);
        self.art(f, app, lx + 2.0, ly + 2.0, lw - 4.0, lh, 3.0);
        let ty = ly + lh + 6.0;
        f.text(x + 2.0, ty, cw - 4.0, 18.0, &clip(&e.name, ((cw - 4.0) / 8.2) as usize), 14.0, WHITE, 1, true);
        f.rect(x + cw * 0.16, y + chh - if self.compact { 8.0 } else { 10.0 }, cw * 0.68, 6.0, 0x0B0B0DFF, 2.0);
        if e.running {
            f.disc(x + cw - 12.0, y + 14.0, 4.0, WHITE);
        }
        f.rect(x, y, cw, chh, rgba(0, 0, 0, a8(dim)), 7.0);
    }

    fn shelf(&self, f: &mut Frame) {
        let (w, h) = (f.w, f.h);
        let n = self.items.len();
        let (cw, chh, pitch) = if self.compact { (64.0, 84.0, 72.0) } else { (96.0, 124.0, 104.0) };
        let lift = if self.compact { 14.0 } else { 28.0 };
        let console_y = if self.compact { 150.0 } else { h - 6.0 - 104.0 };
        let sy = if self.compact { 118.0 } else { console_y - 46.0 };
        if self.compact {
            self.compact_label(f);
        } else {
            self.header(f, 0.0);
        }
        let acc = self.acc();
        f.rect(0.0, sy, w, 12.0, 0x24242AFF, 0.0);
        f.rect(0.0, sy, w, 2.0, 0x40404AFF, 0.0);
        f.rect(0.0, sy + 12.0, w, 4.0, 0x151519FF, 0.0);
        let cx = w / 2.0;
        let mut order: Vec<(usize, f32)> = (0..n).map(|i| (i, i as f32 - self.pos)).filter(|(_, d)| d.abs() <= if self.compact { 2.9 } else { 4.2 }).collect();
        order.sort_by(|a, b| b.1.abs().partial_cmp(&a.1.abs()).unwrap_or(std::cmp::Ordering::Equal));
        for (i, d) in &order {
            if self.launching.is_some_and(|l| l.at == *i) {
                continue;
            }
            let ad = d.abs();
            let fa = (1.0 - ad).clamp(0.0, 1.0);
            let x = cx + d * pitch - cw / 2.0;
            let y = sy - chh - lift * fa;
            if fa > 0.05 {
                for (g, a) in [(16.0, 10.0), (10.0, 18.0), (5.0, 32.0)] {
                    f.rect(x - g, y - g, cw + 2.0 * g, chh + 2.0 * g, ac(self.entries[self.items[*i]].accent, a8(a / 255.0 * fa)), 10.0 + g);
                }
            }
            self.cart(f, self.items[*i], x, y, cw, chh, 0.42 * (1.0 - fa));
            f.hot(x, y, cw, chh, Target::Item(*i));
        }
        if let Some(l) = self.launching {
            // Up off the shelf, across over the slot, then down into it.
            let t = l.t.clamp(0.0, 1.0);
            let ease = |u: f32| u * u * (3.0 - 2.0 * u);
            let d0 = l.at as f32 - self.pos;
            let (x0, y0) = (cx + d0 * pitch - cw / 2.0, sy - chh - lift);
            let (x1, y1) = (cx - cw / 2.0, console_y + 2.0);
            let up = if self.compact { 4.0 } else { 6.0 };
            let (x, y) = if t < 0.25 {
                (x0, y0 - up * ease(t / 0.25))
            } else if t < 0.45 {
                (x0 + (x1 - x0) * ease((t - 0.25) / 0.2), y0 - up)
            } else {
                let u = ease((t - 0.45) / 0.55);
                (x1, (y0 - up) + (y1 - (y0 - up)) * u * u)
            };
            self.cart(f, l.app, x, y, cw, chh, 0.0);
        }
        // The console: its front plate hides whatever has gone down into it; a dark lip marks the slot.
        let (px, pw) = if self.compact { (8.0, w - 16.0) } else { (24.0, w - 48.0) };
        let ph = (if self.compact { h - 20.0 } else { h }) - 6.0 - console_y;
        f.rect(px, console_y, pw, ph, 0x1B1B21FF, 10.0);
        f.rect(px + 8.0, console_y, pw - 16.0, 3.0, 0x35353DFF, 1.0);
        f.rect(cx - cw / 2.0 - 6.0, console_y - 3.0, cw + 12.0, 9.0, 0x050506FF, 3.0);
        f.rect(px + 14.0, console_y + ph - 8.0, pw - 28.0, 3.0, ac(acc, 150), 1.0);
        if self.compact {
            if let Some(app) = self.focused() {
                let e = &self.entries[app];
                f.text(px + 8.0, console_y + 8.0, pw - 16.0, 24.0, &clip(&e.name, 24), 18.0, WHITE, 0, true);
                for (j, l) in wrap(&e.description, 34, 2).iter().enumerate() {
                    f.text(px + 8.0, console_y + 32.0 + j as f32 * 17.0, pw - 16.0, 17.0, l, 14.0, GREY, 0, false);
                }
            }
        } else {
            self.info(f, px + 18.0, console_y + 12.0, pw - 18.0 - 190.0, 22.0, 14.0, 2, 0, true);
            self.play_button(f, px + pw - 16.0 - 150.0, console_y + 12.0, 150.0, 56.0);
        }
    }

    // ----- FIND -----------------------------------------------------------------------------------------------------

    fn find_overlay(&self, f: &mut Frame, cursor: usize) {
        let (w, h) = (f.w, f.h);
        let acc = self.acc();
        let compact = f.compact;
        // ROVE: the keys on the left, what the search found on the right; SNAP: the query on top and the keys under it.
        let (py, ph) = if compact { (24.0, h - 44.0) } else { (h - 218.0, 218.0) };
        f.rect(0.0, py, w, ph, BLACK, 0.0);
        f.rect(0.0, py, w, 2.0, ac(acc, 160), 0.0);
        // A tap on the panel itself (not a key) does nothing, but it must not fall through to what is underneath.
        f.hots.push(Hot { x: 0.0, y: py, w, h: ph, target: Target::Block });
        let (kw, kh, pitch_x, pitch_y) = if compact { (30.0, 34.0, 32.0, 36.0) } else { (48.0, 48.0, 52.0, 52.0) };
        let x0 = if compact { (w - (FIND_COLS as f32 * pitch_x - (pitch_x - kw))) / 2.0 } else { 8.0 };
        let y0 = py + if compact { 34.0 } else { 8.0 };
        if compact {
            f.text(6.0, py + 4.0, w * 0.7, 28.0, &format!("FIND  {}_", self.query.to_uppercase()), 18.0, ac(acc, 255), 0, true);
            f.text(w - 140.0, py + 4.0, 130.0, 28.0, &format!("{} APPS", self.items.len()), 14.0, GREY, 2, false);
        } else {
            let rx = x0 + FIND_COLS as f32 * pitch_x + 12.0;
            let rw = w - rx - 8.0;
            f.text(rx, py + 6.0, rw, 28.0, &format!("FIND  {}_", clip(&self.query.to_uppercase(), 12)), 18.0, ac(acc, 255), 0, true);
            f.text(rx, py + 34.0, rw, 22.0, &format!("{} APPS", self.items.len()), 14.0, GREY, 0, false);
            for (j, i) in self.items.iter().take(6).enumerate() {
                let e = &self.entries[*i];
                f.text(rx, py + 62.0 + j as f32 * 24.0, rw, 22.0, &clip(&e.name, (rw / 8.0) as usize), 14.0, if j == self.focus.min(0) { ac(e.accent, 255) } else { WHITE }, 0, j == 0);
            }
        }
        for (k, label) in FIND_KEYS.iter().enumerate() {
            let (r, c) = (k / FIND_COLS, k % FIND_COLS);
            let (x, y) = (x0 + c as f32 * pitch_x, y0 + r as f32 * pitch_y);
            let on = k == cursor;
            f.rect(x, y, kw, kh, if on { ac(acc, 255) } else { rgba(255, 255, 255, 22) }, 6.0);
            let shown = if compact {
                match *label { "SPACE" => "_", "DEL" => "<", "CLEAR" => "CL", "DONE" => "OK", l => l }
            } else {
                label
            };
            f.text(x, y, kw, kh, shown, if label.len() == 1 { 18.0 } else { 14.0 }, if on { BLACK } else { WHITE }, 1, true);
            f.hot(x, y, kw, kh, Target::Key(k));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLES: [LauncherStyle; 5] = [LauncherStyle::Deck, LauncherStyle::Orbit, LauncherStyle::Wall, LauncherStyle::Marquee, LauncherStyle::Shelf];
    const ROVE: (f32, f32) = (764.0, 364.0);
    const SNAP: (f32, f32) = (320.0, 240.0);

    /// The real installed apps, filed the way the manifests say.
    fn real_entries() -> Vec<Entry> {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        crate::manifest::discover(dir)
            .iter()
            .map(|m| Entry {
                name: m.name.clone(),
                category: category_index(&m.category),
                description: m.launcher_description(),
                accent: 0x40C0A0 ^ (m.name.len() as u32 * 0x0A0B0C & 0xFFFFFF),
                has_preview: m.preview_file().is_some(),
                running: false,
            })
            .collect()
    }
    fn browser(style: LauncherStyle, (w, h): (f32, f32), compact: bool) -> Browser {
        let mut b = Browser::new(real_entries(), Favs::memory(), w, h, compact);
        b.set_style(style);
        b
    }
    /// Steps the way the style's own keys do, to the next app.
    fn forward(style: LauncherStyle) -> Cmd {
        if style == LauncherStyle::Marquee { Cmd::Down } else { Cmd::Right }
    }
    fn settle(b: &mut Browser) {
        for _ in 0..200 {
            b.tick(0.033);
        }
    }

    #[test]
    fn the_style_names_round_trip_and_the_choice_is_kept_in_a_file() {
        for (i, s) in LauncherStyle::ALL.iter().enumerate() {
            assert_eq!(s.index(), i);
            assert_eq!(LauncherStyle::from_label(s.label()), Some(*s));
            assert!(!s.blurb().is_empty());
        }
        assert_eq!(LauncherStyle::DEFAULT, LauncherStyle::Deck, "DECK is the default");
        assert_eq!(LauncherStyle::Classic.stepped(-1), LauncherStyle::Classic);
        assert_eq!(LauncherStyle::Shelf.stepped(1), LauncherStyle::Shelf);
        assert_eq!(LauncherStyle::Classic.stepped(1), LauncherStyle::Deck);
        let dir = std::env::temp_dir().join(format!("lstyle_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("launcher_style.json");
        assert_eq!(load_from(&path), LauncherStyle::DEFAULT, "no file: the default");
        for s in LauncherStyle::ALL {
            save_to(&path, s);
            assert_eq!(load_from(&path), s);
        }
        std::fs::write(&path, "{\"style\": \"NOPE\"}").unwrap();
        assert_eq!(load_from(&path), LauncherStyle::DEFAULT, "something else: the default");
        let _ = std::fs::remove_dir_all(&dir);
        // Other tests may set the shared running setting while this one runs, so check its starting value, not the live one.
        assert_eq!(INITIAL_STYLE as usize, LauncherStyle::DEFAULT.index(), "the running setting starts as the default");
    }

    #[test]
    fn stepping_reaches_every_app_once_in_order_in_every_style_and_stops_at_the_ends() {
        for style in STYLES {
            let mut b = browser(style, ROVE, false);
            let n = b.items.len();
            assert!(n >= 100, "the real apps are listed ({n})");
            let back = if style == LauncherStyle::Marquee { Cmd::Up } else { Cmd::Left };
            b.command(back);
            assert_eq!(b.focus, 0, "{style:?}: nothing before the first");
            let mut seen = vec![b.focused().unwrap()];
            for _ in 1..n {
                b.command(forward(style));
                seen.push(b.focused().unwrap());
            }
            assert_eq!(seen, b.items, "{style:?}: every app, once, in list order");
            b.command(forward(style));
            assert_eq!(b.focus, n - 1, "{style:?}: nothing after the last");
        }
    }

    #[test]
    fn the_wall_moves_by_rows_with_up_and_down_and_always_keeps_the_focus_on_screen() {
        let mut b = browser(LauncherStyle::Wall, ROVE, false);
        let cols = b.cols();
        assert_eq!(cols, 6);
        b.command(Cmd::Down);
        assert_eq!(b.focus, cols);
        b.command(Cmd::Up);
        assert_eq!(b.focus, 0);
        b.command(Cmd::Up);
        assert_eq!(b.focus, 0, "up on the first row stays");
        let n = b.items.len();
        let mut guard = 0;
        // Down moves by rows, so it ends on the last ROW (on the last app only when that row holds one app, which
        // depends on how many apps are installed)
        let last_row = (n - 1) / cols;
        while b.focus / cols < last_row && guard < 1000 {
            b.command(Cmd::Down);
            guard += 1;
            settle(&mut b);
            let f = b.frame();
            let hot = f.hots.iter().find(|h| h.target == Target::Item(b.focus)).unwrap_or_else(|| panic!("the focused tile has a target at {}", b.focus));
            assert!(hot.y >= b.wall_top() - 0.5 && hot.y + hot.h <= b.h + 0.5, "focused tile on screen: {hot:?}");
        }
        assert_eq!(b.focus / cols, last_row, "down reaches the last row");
    }

    #[test]
    fn a_section_lists_only_its_own_apps_and_all_lists_every_listed_app() {
        let mut b = browser(LauncherStyle::Deck, ROVE, false);
        let all = b.items.len();
        let mut sum = 0;
        for c in 1..=6 {
            b.set_category(c);
            assert!(!b.items.is_empty() || c == 4, "section {c} has apps");
            assert!(b.items.iter().all(|i| b.entries[*i].category == c), "section {c} holds only its own");
            sum += b.items.len();
        }
        assert!(sum <= all && sum > all / 2, "the sections add up to the apps (sum {sum}, all {all})");
        b.set_category(0);
        assert_eq!(b.items.len(), all);
        b.set_recent(&[5, 3, 5, 9999]);
        b.set_category(RECENT);
        assert_eq!(b.items, vec![5, 3, 5], "recent: most recent first; an index that is not an app is dropped");
        b.cycle_category(1);
        assert_eq!(b.category, FAVS);
        assert!(b.items.is_empty(), "no favourites yet");
        b.cycle_category(1);
        assert_eq!(b.category, 0, "the sections wrap round");
    }

    #[test]
    fn favourites_are_real_and_kept() {
        let dir = std::env::temp_dir().join(format!("lfav_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("launcher_favourites.json");
        let mut b = Browser::new(real_entries(), Favs::load(path.clone()), ROVE.0, ROVE.1, false);
        b.set_style(LauncherStyle::Wall);
        let first = b.focused().unwrap();
        let name = b.entries[first].name.clone();
        b.command(Cmd::Fav);
        assert!(b.favs.contains(&name));
        assert!(Favs::load(path.clone()).contains(&name), "kept in the file");
        b.set_category(FAVS);
        assert_eq!(b.items, vec![first]);
        b.command(Cmd::Fav);
        assert!(b.items.is_empty() && !Favs::load(path).contains(&name), "taken off again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn find_filters_across_sections_and_the_letter_keys_edit_it() {
        for style in STYLES {
            let mut b = browser(style, ROVE, false);
            b.set_category(3);
            b.command(Cmd::Find);
            assert_eq!(b.find, Some(0));
            // Move the cursor to P and press OK on it, then L, A.
            for letter in ["P", "L", "A"] {
                let target = FIND_KEYS.iter().position(|k| *k == letter).unwrap();
                b.find = Some(target);
                b.command(Cmd::Ok);
            }
            assert_eq!(b.query, "pla");
            assert!(b.items.iter().any(|i| b.entries[*i].name == "Plaits"), "{style:?}: a search spans every section");
            assert_eq!(b.entries[b.items[0]].name.to_lowercase().chars().take(3).collect::<String>(), "pla", "best match first");
            assert!(b.items.iter().all(|i| rank(&b.entries[*i], "pla").is_some()));
            b.find = Some(FIND_KEYS.iter().position(|k| *k == "DEL").unwrap());
            b.command(Cmd::Ok);
            assert_eq!(b.query, "pl");
            b.find = Some(FIND_KEYS.iter().position(|k| *k == "CLEAR").unwrap());
            b.command(Cmd::Ok);
            assert!(b.query.is_empty() && b.category == 3, "{style:?}: CLEAR gives back the section");
            b.find = Some(FIND_KEYS.iter().position(|k| *k == "DONE").unwrap());
            b.command(Cmd::Ok);
            assert_eq!(b.find, None);
            for _ in 0..40 {
                b.edit_query("X");
            }
            assert_eq!(b.query.chars().count(), QUERY_MAX);
            b.edit_query("CLEAR");
            b.query = "qqqqq".into();
            b.refilter();
            assert!(b.items.is_empty(), "{style:?}: no match, no apps");
            let f = b.frame();
            assert!(f.painted() > 3, "an empty result still paints its message and the header");
        }
    }

    #[test]
    fn find_cursor_walks_all_forty_keys_with_the_arrows() {
        let mut b = browser(LauncherStyle::Deck, ROVE, false);
        b.command(Cmd::Find);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..FIND_KEYS.len() {
            seen.insert(b.find.unwrap());
            b.command(Cmd::Right);
        }
        assert_eq!(seen.len(), FIND_KEYS.len());
        b.command(Cmd::Down);
        assert_eq!(b.find, Some(FIND_COLS));
        b.command(Cmd::Up);
        assert_eq!(b.find, Some(0));
        b.command(Cmd::Find);
        assert_eq!(b.find, None, "the key that opened it closes it");
    }

    #[test]
    fn opening_takes_the_focused_app_once_and_the_shelf_does_it_after_its_animation() {
        for style in STYLES {
            let mut b = browser(style, ROVE, false);
            for _ in 0..7 {
                b.command(forward(style));
            }
            let want = b.focused().unwrap();
            assert_eq!(b.take_open(), None, "nothing opens by itself");
            b.command(Cmd::Ok);
            if style == LauncherStyle::Shelf {
                assert_eq!(b.take_open(), None, "the cartridge has not gone in yet");
                assert!(b.busy());
                b.command(forward(style));
                assert_eq!(b.focused(), Some(want), "keys do nothing while it slides");
                let mut t = 0.0;
                let mut midpoint = false;
                while b.take_open().map(|a| assert_eq!(a, want)).is_none() && t < 2.0 {
                    b.tick(0.033);
                    t += 0.033;
                    midpoint |= b.launching.is_some_and(|l| (0.4..0.6).contains(&l.t));
                }
                assert!(midpoint && t >= LAUNCH_SECONDS - 0.04 && t < LAUNCH_SECONDS + 0.1, "about {LAUNCH_SECONDS} s ({t})");
                assert!(!b.busy());
            } else {
                assert_eq!(b.take_open(), Some(want), "{style:?}: opens the focused app");
            }
            assert_eq!(b.take_open(), None, "once");
        }
    }

    #[test]
    fn a_tap_on_a_neighbour_focuses_it_and_a_tap_on_the_focused_one_or_on_play_opens_it() {
        for style in STYLES {
            let mut b = browser(style, ROVE, false);
            b.command(forward(style));
            b.command(forward(style));
            settle(&mut b);
            let f = b.frame();
            let other = f.hots.iter().filter(|h| matches!(h.target, Target::Item(i) if i != b.focus)).min_by_key(|h| match h.target { Target::Item(i) => (i as i64 - b.focus as i64).abs(), _ => 0 }).unwrap_or_else(|| panic!("{style:?}: a neighbour to tap"));
            let Target::Item(i) = other.target else { unreachable!() };
            b.pointer_down(other.x + other.w / 2.0, other.y + other.h / 2.0);
            b.pointer_up(other.x + other.w / 2.0, other.y + other.h / 2.0);
            assert_eq!(b.focus, i, "{style:?}: a tap focuses it");
            assert_eq!(b.take_open(), None);
            settle(&mut b);
            let f = b.frame();
            let me = f.hots.iter().find(|h| h.target == Target::Item(b.focus)).expect("the focused one has a target");
            let want = b.focused().unwrap();
            b.pointer_down(me.x + me.w / 2.0, me.y + me.h / 2.0);
            b.pointer_up(me.x + me.w / 2.0, me.y + me.h / 2.0);
            for _ in 0..40 {
                b.tick(0.033);
            }
            assert_eq!(b.take_open(), Some(want), "{style:?}: a second tap opens");
            if style != LauncherStyle::Wall && style != LauncherStyle::Orbit || style == LauncherStyle::Orbit {
                let f = b.frame();
                if let Some(play) = f.hots.iter().find(|h| h.target == Target::Open) {
                    b.pointer_down(play.x + 5.0, play.y + 5.0);
                    b.pointer_up(play.x + 5.0, play.y + 5.0);
                    for _ in 0..40 {
                        b.tick(0.033);
                    }
                    assert_eq!(b.take_open(), Some(want), "{style:?}: PLAY opens the focused app");
                }
            }
        }
    }

    #[test]
    fn a_drag_moves_through_the_apps_and_a_throw_carries_on() {
        for (style, horizontal) in [(LauncherStyle::Deck, true), (LauncherStyle::Orbit, true), (LauncherStyle::Shelf, true), (LauncherStyle::Marquee, false), (LauncherStyle::Wall, false)] {
            let mut b = browser(style, ROVE, false);
            let (x, y) = (380.0, 200.0);
            b.pointer_down(x, y);
            for k in 1..=10 {
                let d = -12.0 * k as f32;
                if horizontal { b.pointer_move(x + d, y) } else { b.pointer_move(x, y + d) }
                b.tick(0.016);
            }
            let during = if style == LauncherStyle::Wall { b.scroll } else { b.pos };
            assert!(during > 0.2, "{style:?}: the picture followed the finger ({during})");
            if horizontal { b.pointer_up(x - 120.0, y) } else { b.pointer_up(x, y - 120.0) }
            settle(&mut b);
            assert_eq!(b.take_open(), None, "a drag is not a tap");
            assert!(b.focus > 0 || style == LauncherStyle::Wall, "{style:?}: it moved on");
            assert!(!b.animating() && (b.pos - b.focus as f32).abs() < 0.01, "{style:?}: and came to rest on an app");
        }
    }

    #[test]
    fn the_wheel_steps_and_the_keys_in_the_sections_work() {
        let mut b = browser(LauncherStyle::Deck, ROVE, false);
        b.wheel(0.0, -30.0);
        assert_eq!(b.focus, 1);
        b.wheel(0.0, 30.0);
        assert_eq!(b.focus, 0);
        b.command(Cmd::Down);
        assert_eq!(b.category, 1, "up and down change the section on the deck");
        b.command(Cmd::CatPrev);
        assert_eq!(b.category, 0);
        let mut m = browser(LauncherStyle::Marquee, ROVE, false);
        m.command(Cmd::Right);
        assert_eq!(m.category, 1, "left and right change the section on the marquee, whose rail runs up and down");
    }

    #[test]
    fn every_touch_target_is_48_px_or_more_and_no_text_is_smaller_than_14() {
        let favs = {
            let mut f = Favs::memory();
            for n in ["Plaits", "Clouds", "Braids", "Rings"] {
                f.names.push(n.to_string());
            }
            f
        };
        for style in STYLES {
            let mut b = Browser::new(real_entries(), favs.clone(), ROVE.0, ROVE.1, false);
            b.set_style(style);
            let n = b.items.len();
            for state in 0..8 {
                match state {
                    1 => b.focus_item(n / 2),
                    2 => b.focus_item(n - 1),
                    3 => b.set_category(2),
                    4 => b.set_category(FAVS),
                    5 => b.set_category(0),
                    6 => b.find = Some(5),
                    7 => {
                        b.find = None;
                        b.query = "pla".into();
                        b.refilter();
                    }
                    _ => {}
                }
                let keep = b.focus;
                b.focus_item(keep);
                let f = b.frame();
                assert!(!f.hots.is_empty() || b.items.is_empty());
                for h in &f.hots {
                    assert!(h.w >= MIN_TOUCH - 0.01 && h.h >= MIN_TOUCH - 0.01, "{style:?} state {state}: {:?} is {} x {}", h.target, h.w, h.h);
                }
                for p in &f.prims {
                    if p.kind == Kind::Text {
                        assert!(p.size >= TEXT_MIN, "{style:?} state {state}: text {:?} is {} px", p.text, p.size);
                    }
                }
                assert!(f.prims.len() <= POOL, "{style:?}: {} primitives", f.prims.len());
            }
        }
    }

    #[test]
    fn every_style_paints_something_for_every_state_at_both_sizes() {
        for compact in [false, true] {
            let size = if compact { SNAP } else { ROVE };
            for style in STYLES {
                let mut b = browser(style, size, compact);
                for step in [0usize, 1, 40, 200] {
                    b.focus_item(step);
                    let f = b.frame();
                    let images = f.prims.iter().filter(|p| p.kind == Kind::Image).count();
                    let text = f.prims.iter().filter(|p| p.kind == Kind::Text).count();
                    let e = &b.entries[b.focused().unwrap()];
                    assert!(f.painted() >= 12 && text >= 2, "{style:?} compact {compact}: {} primitives, {text} texts", f.painted());
                    assert!(images >= 1 || !e.has_preview || b.entries.iter().all(|e| !e.has_preview) || style == LauncherStyle::Wall, "{style:?}: a picture");
                    assert!(f.prims.iter().all(|p| p.w.is_finite() && p.h.is_finite() && p.x.is_finite() && p.y.is_finite()));
                }
            }
        }
    }

    #[test]
    fn the_focused_apps_name_and_section_are_on_screen_in_every_style() {
        for compact in [false, true] {
            let size = if compact { SNAP } else { ROVE };
            for style in STYLES {
                let mut b = browser(style, size, compact);
                b.focus_item(12);
                let f = b.frame();
                let e = &b.entries[b.focused().unwrap()];
                let has = |s: &str| f.prims.iter().any(|p| p.kind == Kind::Text && p.text.contains(s));
                let short: String = e.name.chars().take(10).collect();
                assert!(has(&short), "{style:?} compact {compact}: the name {short:?} is shown");
            }
        }
    }

    #[test]
    fn nothing_is_listed_that_is_not_an_installed_app_or_that_is_a_copy() {
        let entries = real_entries();
        let names: std::collections::HashSet<_> = entries.iter().map(|e| e.name.clone()).collect();
        assert!(names.len() == entries.len(), "the names are unique");
        let mut with_copy = entries.clone();
        with_copy.push(Entry { name: "Plaits (launcher test copy)".into(), category: 1, description: "x".into(), accent: 0xFFFFFF, has_preview: false, running: false });
        crate::util::instance::mark_copy("Plaits (launcher test copy)", true);
        for style in STYLES {
            let mut b = Browser::new(with_copy.clone(), Favs::memory(), ROVE.0, ROVE.1, false);
            b.set_style(style);
            assert!(b.items.iter().all(|i| *i < entries.len()), "{style:?}: a copy is never listed");
            b.query = "launcher test".into();
            b.refilter();
            assert!(b.items.is_empty(), "{style:?}: nor found");
            b.query.clear();
            b.refilter();
            let f = b.frame();
            for p in &f.prims {
                if let Some(a) = p.app {
                    assert!(a < entries.len(), "{style:?}: a picture of an app that is not installed");
                }
            }
            for h in &f.hots {
                if let Target::Item(i) = h.target {
                    assert!(i < b.items.len());
                }
            }
        }
        crate::util::instance::mark_copy("Plaits (launcher test copy)", false);
    }

    #[test]
    fn the_animation_comes_to_rest_and_an_idle_launcher_costs_nothing() {
        for style in STYLES {
            let mut b = browser(style, ROVE, false);
            b.tick(0.033);
            assert!(!b.tick(0.033), "{style:?}: nothing moves, nothing to redraw");
            b.command(forward(style));
            assert!(b.tick(0.033), "{style:?}: a step redraws");
            let mut frames = 0;
            while b.tick(0.033) && frames < 100 {
                frames += 1;
            }
            assert!(frames < 40, "{style:?}: at rest within about a second ({frames} frames)");
            assert!(!b.animating());
            assert_eq!(b.pos, b.focus as f32);
        }
    }

    #[test]
    fn the_marquee_dips_to_black_between_two_apps_and_the_shelf_cartridge_goes_into_the_slot() {
        let mut b = browser(LauncherStyle::Marquee, ROVE, false);
        b.tick(0.033);
        b.command(Cmd::Down);
        b.tick(0.033);
        assert!(b.fade.is_some());
        let mut darkest = 0u32;
        for _ in 0..12 {
            b.tick(0.033);
            let f = b.frame();
            for p in f.prims.iter().filter(|p| p.kind == Kind::Rect && p.w >= 400.0 && p.h >= 300.0 && p.color & 0xFFFFFF00 == 0) {
                darkest = darkest.max(p.color & 255);
            }
        }
        assert!(darkest > 200, "the picture goes nearly black at the change ({darkest})");
        let mut s = browser(LauncherStyle::Shelf, ROVE, false);
        s.command(Cmd::Right);
        settle(&mut s);
        s.command(Cmd::Ok);
        let mut lowest = 0.0f32;
        let mut highest = 1000.0f32;
        let start_y = s.frame().prims.iter().filter(|p| p.kind == Kind::Image).map(|p| p.y).fold(1000.0, f32::min);
        for _ in 0..30 {
            s.tick(0.02);
            for p in s.frame().prims.iter().filter(|p| p.kind == Kind::Image && p.w < 100.0) {
                lowest = lowest.max(p.y);
                highest = highest.min(p.y);
            }
        }
        assert!(highest < start_y - 4.0, "it lifts first ({highest} vs {start_y})");
        assert!(lowest > 270.0, "and goes down to the console ({lowest})");
    }

    #[test]
    fn the_snap_keys_drive_every_style_without_touch() {
        use crate::snap_input::Action;
        for style in STYLES {
            let mut b = browser(style, SNAP, true);
            b.snap(Action::Value { d: 1, shift: false });
            assert_eq!(b.focus, 1, "{style:?}: + steps on");
            b.snap(Action::Value { d: -1, shift: false });
            assert_eq!(b.focus, 0);
            b.snap(Action::Soft { key: 0, shift: false, repeat: false });
            assert_eq!(b.category, 1, "{style:?}: F1 is the next section");
            b.snap(Action::Soft { key: 2, shift: false, repeat: false });
            assert_eq!(b.favs.names.len(), 1, "F3 is FAV");
            b.snap(Action::Soft { key: 1, shift: false, repeat: false });
            assert!(b.find.is_some(), "F2 is FIND");
            b.snap(Action::Value { d: 1, shift: false });
            b.snap(Action::Soft { key: 0, shift: false, repeat: false });
            assert_eq!(b.query, "b", "{style:?}: + moves over the letters and F1 types one");
            b.snap(Action::Soft { key: 1, shift: false, repeat: false });
            assert!(b.query.is_empty(), "F2 deletes");
            b.snap(Action::Soft { key: 3, shift: false, repeat: false });
            assert!(b.find.is_none(), "F4 is done");
            let want = b.focused().unwrap();
            b.snap(Action::Soft { key: 3, shift: false, repeat: false });
            for _ in 0..40 {
                b.tick(0.033);
            }
            assert_eq!(b.take_open(), Some(want), "{style:?}: F4 opens");
            let f = b.frame();
            let labels: Vec<_> = f.prims.iter().filter(|p| p.kind == Kind::Text && p.y >= SNAP.1 - 20.0).map(|p| p.text.as_str()).collect();
            assert_eq!(&labels[labels.len() - 4..], ["SECTION", "FIND", "FAV", "OPEN"], "the soft keys are named along the bottom");
        }
    }

    #[test]
    fn building_a_frame_is_cheap() {
        for style in STYLES {
            let mut b = browser(style, ROVE, false);
            b.focus_item(30);
            let t = std::time::Instant::now();
            let runs = 200;
            for _ in 0..runs {
                std::hint::black_box(b.frame());
            }
            let ms = t.elapsed().as_secs_f64() * 1000.0 / runs as f64;
            eprintln!("LAUNCHER frame build {style:?}: {ms:.3} ms");
            assert!(ms < 3.0, "{style:?}: {ms} ms to build one frame");
        }
    }

    #[test]
    fn wrap_and_clip_never_exceed_their_limits() {
        let t = "A long description that goes on and on about what a very capable instrument can do for you in a session";
        for chars in [8usize, 14, 28, 60] {
            for lines in [1usize, 2, 4] {
                let w = wrap(t, chars, lines);
                assert!(w.len() <= lines && w.iter().all(|l| l.chars().count() <= chars), "{chars}x{lines}: {w:?}");
            }
        }
        assert_eq!(wrap("short", 20, 2), vec!["short"]);
        assert!(wrap(t, 20, 1)[0].ends_with("..."));
        assert_eq!(clip("abcdef", 4), "a...");
        assert_eq!(clip("abc", 4), "abc");
    }
}
