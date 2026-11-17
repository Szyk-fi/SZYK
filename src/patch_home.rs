//! ALL PATCHES: the overview of every patch, as pure logic (no drawing, no I/O except through `PatchBook`).
//!
//! The Patch map keeps one tab per patch; with a dozen patches the tab row scrolls sideways and nobody can see them all.
//! This module is the model of the screen that shows them as cards: what a card says (`Card`), how the cards are
//! filtered and sorted (`Home`), how a new patch, a copy or a factory patch is made (`create`, `duplicate`), and the
//! SNAP's version of the same screens (`HomeSnap`, no touch: pads and keys only). The Rove's Slint panel
//! (`examples/slint_common/map_panel.slint`) and the SNAP's cells draw what is built here; nothing is decided there.
//!
//! What "every patch" means here, from the code and not from a wish: every patch file in `saves/patches` is loaded as a
//! tab (`PatchBook::load`), so a patch on the card is a patch in the tab row. The five factory patches are written to the
//! card once (`patch::seed_factory`); one you deleted stays deleted, and this screen offers it again as a FACTORY card
//! that is not on the card yet (`Card::shelf`): opening it writes a fresh copy to the card.
//!
//! Saving: every edit is written at once and a move 600 ms after it stops (`examples/slint_home_live/map.rs`); the
//! functions here that change the list of patches write the file themselves, so nothing waits in memory.
//! Nothing here has run on hardware.

use crate::app::{DawCell, DawExtra, Paint};
use crate::manifest::AppManifest;
use crate::patch::{Link, Patch, PatchBook, FACTORY, NAME_MAX};
use crate::patch_map::{BOX_H, BOX_W};
use crate::snap_input::{fit, fkey_cell, Action, Keys, Mapper, SnapApp, FKEY_CHARS};
use std::collections::HashMap;

// ---------------------------------------------------------------------------------------------------------------------
// What an app looks like on a card: a colour and a friendly little glyph per category.
// ---------------------------------------------------------------------------------------------------------------------

/// The colour (0xRRGGBB) and the glyph (an SVG path in a 24 x 24 box) of an app category. The colours are warm and a little
/// pastel on purpose: they sit on a plum and amber backdrop.
pub fn category_style(category: &str) -> (u32, &'static str) {
    match category.to_ascii_uppercase().as_str() {
        // a wave
        "INSTRUMENT" => (0xFFB45A, "M2 12 C5 3 9 3 12 12 S19 21 22 12"),
        // a ring that opens
        "EFFECT" => (0xE98BD6, "M12 3 A9 9 0 1 1 5.6 5.6 M5.6 5.6 L5.6 10.5 M5.6 5.6 L10.5 5.6"),
        // steps
        "SEQUENCER" => (0x7FE3B8, "M3 18 L8 18 L8 11 L13 11 L13 15 L18 15 L18 6 L21 6"),
        // a curve with an arrow
        "CV" => (0x9DB4FF, "M2 16 C7 16 7 6 12 6 S17 16 22 16 M19 13 L22 16 L19 19"),
        // two sliders
        "UTILITY" => (0xE8D2A0, "M4 8 L20 8 M4 16 L20 16 M9 5 L9 11 M15 13 L15 19"),
        // a waveform of bars
        "LIBRARY" => (0xF29B9B, "M4 10 L4 14 M8 6 L8 18 M12 3 L12 21 M16 7 L16 17 M20 10 L20 14"),
        // a plug
        "DEVICE" => (0xB9B2D8, "M9 3 L9 9 M15 3 L15 9 M6 9 L18 9 L18 13 A6 6 0 0 1 6 13 Z M12 19 L12 22"),
        // a dot in a ring
        _ => (0xC9BEE8, "M12 3 A9 9 0 1 1 11.9 3 M12 10 A2 2 0 1 1 11.9 10"),
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The little picture of a patch: its boxes and its cables, from the real data.
// ---------------------------------------------------------------------------------------------------------------------

/// The thumbnail of a patch: one rectangle per box (coloured by the app's category) and one path per kind of cable.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thumb {
    pub boxes: Vec<ThumbBox>,
    /// SVG path commands in the thumbnail's own box, one entry per cable kind that is used (0 audio, 1 notes, 2 modulation).
    pub cables: Vec<(u8, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThumbBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub rgb: u32,
}

/// Draws `patch` into a `w` x `h` box: the boxes at their real relative places, scaled to fit with a margin, and every
/// cable from the right side of its source to the left side of its target (cables of one kind between the same two boxes
/// are one curve). An empty patch has an empty thumbnail.
pub fn thumb(patch: &Patch, cats: &HashMap<String, String>, w: f32, h: f32) -> Thumb {
    let mut out = Thumb::default();
    if patch.boxes.is_empty() {
        return out;
    }
    let margin = 6.0;
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for b in &patch.boxes {
        x0 = x0.min(b.x);
        y0 = y0.min(b.y);
        x1 = x1.max(b.x + BOX_W);
        y1 = y1.max(b.y + BOX_H);
    }
    let (sw, sh) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
    let s = ((w - 2.0 * margin) / sw).min((h - 2.0 * margin) / sh);
    // Centred in the box.
    let (ox, oy) = ((w - sw * s) / 2.0, (h - sh * s) / 2.0);
    let place = |b: &crate::patch::PBox| (ox + (b.x - x0) * s, oy + (b.y - y0) * s);
    let size = (BOX_W * s).max(5.0);
    let mut at: HashMap<&str, (f32, f32)> = HashMap::new();
    for b in &patch.boxes {
        let (x, y) = place(b);
        let base = b.copy_of.as_deref().unwrap_or(&b.app);
        let cat = cats.get(&b.app).or_else(|| cats.get(base)).map(|c| c.as_str()).unwrap_or("");
        out.boxes.push(ThumbBox { x, y, w: size, h: (BOX_H * s).max(5.0), rgb: category_style(cat).0 });
        at.insert(&b.app, (x, y + (BOX_H * s).max(5.0) / 2.0));
    }
    let mut seen: std::collections::HashSet<(String, String, u8)> = Default::default();
    let mut paths: [String; 3] = Default::default();
    for l in &patch.links {
        let kind = match l {
            Link::Audio { .. } => 0u8,
            Link::Notes { .. } => 1,
            Link::Mod { .. } => 2,
        };
        let (f, t) = (l.from_app(), l.to_app());
        if !seen.insert((f.clone(), t.clone(), kind)) {
            continue;
        }
        let (Some(&(ax, ay)), Some(&(bx, by))) = (at.get(f.as_str()), at.get(t.as_str())) else { continue };
        let (ax, bx) = (ax + size, bx);
        let d = ((bx - ax).abs() * 0.5).max(8.0);
        paths[kind as usize].push_str(&format!("M {ax:.1} {ay:.1} C {:.1} {ay:.1} {:.1} {by:.1} {bx:.1} {by:.1} ", ax + d, bx - d));
    }
    for (k, p) in paths.into_iter().enumerate() {
        if !p.is_empty() {
            out.cables.push((k as u8, p));
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------------
// The factory patches.
// ---------------------------------------------------------------------------------------------------------------------

/// A factory patch: its id (the file name it ships under) and the name it carries.
#[derive(Clone, Debug, PartialEq)]
pub struct FactoryInfo {
    pub id: &'static str,
    pub name: String,
}

/// The five factory patches, read from the files that ship with the device.
pub fn factory() -> &'static [FactoryInfo] {
    static LIST: std::sync::OnceLock<Vec<FactoryInfo>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        FACTORY
            .iter()
            .filter_map(|(id, text)| serde_json::from_str::<Patch>(text).ok().map(|mut p| {
                p.sanitize();
                FactoryInfo { id, name: p.name }
            }))
            .collect()
    })
}

/// A fresh copy of the factory patch `id` (not yet on the card).
pub fn factory_patch(id: &str) -> Option<Patch> {
    let (_, text) = FACTORY.iter().find(|(i, _)| *i == id)?;
    let mut p = serde_json::from_str::<Patch>(text).ok()?;
    p.sanitize();
    Some(p)
}

/// The factory id a patch on the card still is: its name is a factory name, and it still holds the same apps.
pub fn factory_id_of(p: &Patch) -> Option<&'static str> {
    let info = factory().iter().find(|f| f.name == p.name)?;
    let shipped = factory_patch(info.id)?;
    let apps = |q: &Patch| {
        let mut v: Vec<String> = q.boxes.iter().map(|b| b.app.clone()).collect();
        v.sort();
        v
    };
    (apps(&shipped) == apps(p)).then_some(info.id)
}

// ---------------------------------------------------------------------------------------------------------------------
// Cards.
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Mine,
    Factory,
}

/// One patch as the overview shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// What names this card in the screen's own state (it survives a re-sort): `p<uid>` for a patch on the card, `f:<id>`
    /// for a factory patch that is not.
    pub key: String,
    pub name: String,
    pub origin: Origin,
    /// A factory patch that is not on the card (never written, or deleted): opening it writes it.
    pub shelf: bool,
    /// Its place in the tab row, for a patch on the card.
    pub tab: Option<usize>,
    pub factory_id: Option<&'static str>,
    pub boxes: usize,
    pub links: usize,
    /// The patch on the map now.
    pub open: bool,
    /// At least one of its apps is running (a sequencer playing, a clock going) right now.
    pub running: bool,
    /// Seconds since 1970 of the last write of its file; None for a patch never written, and for a shelf card.
    pub modified: Option<u64>,
    /// One entry per distinct category inside: (category, colour, glyph, how many boxes).
    pub kinds: Vec<(String, u32, &'static str, usize)>,
    /// The first app names, for the line under the name.
    pub apps: Vec<String>,
    pub thumb: Thumb,
}

impl Card {
    /// "9 APPS 14 CABLES".
    pub fn counts(&self) -> String {
        format!("{} APP{} \u{B7} {} CABLE{}", self.boxes, if self.boxes == 1 { "" } else { "S" }, self.links, if self.links == 1 { "" } else { "S" })
    }

    /// The badge: RUNNING beats OPEN beats FACTORY; a shelf card says it is not on the card.
    pub fn badge(&self) -> &'static str {
        if self.shelf {
            "NOT ON THE CARD"
        } else if self.running {
            "RUNNING"
        } else if self.open {
            "OPEN"
        } else if self.origin == Origin::Factory {
            "FACTORY"
        } else {
            ""
        }
    }
}

/// How long ago, in words that fit a card: JUST NOW, 5 MIN AGO, 3 H AGO, 2 DAYS AGO, then the date as "12 OCT".
pub fn ago(now: u64, then: u64) -> String {
    let d = now.saturating_sub(then);
    match d {
        0..=59 => "JUST NOW".into(),
        60..=3599 => format!("{} MIN AGO", d / 60),
        3600..=86_399 => format!("{} H AGO", d / 3600),
        86_400..=2_591_999 => {
            let n = d / 86_400;
            format!("{n} DAY{} AGO", if n == 1 { "" } else { "S" })
        }
        _ => {
            // A civil date from the day number (days since 1970-01-01), no calendar crate needed.
            let z = (then / 86_400) as i64 + 719_468;
            let doe = z.rem_euclid(146_097);
            let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let day = doy - (153 * mp + 2) / 5 + 1;
            let month = if mp < 10 { mp + 3 } else { mp - 9 };
            const M: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
            format!("{day} {}", M[(month - 1) as usize])
        }
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Every patch as a card: the patches on the card (in tab order), then the factory patches that are not on it.
/// `cats` is app name to category; `running` says whether an app is running right now.
pub fn cards(book: &PatchBook, current: usize, cats: &HashMap<String, String>, running: &dyn Fn(&str) -> bool) -> Vec<Card> {
    let mut out = Vec::new();
    let mut on_card: Vec<&'static str> = Vec::new();
    for (i, p) in book.patches.iter().enumerate() {
        let fid = factory_id_of(p);
        if let Some(id) = fid {
            on_card.push(id);
        }
        let modified = p.path.as_ref().and_then(|f| std::fs::metadata(f).ok()).and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs());
        out.push(card_of(p, format!("p{}", p.uid), if fid.is_some() { Origin::Factory } else { Origin::Mine }, false, Some(i), fid, i == current, modified, cats, running));
    }
    for f in factory() {
        if on_card.contains(&f.id) {
            continue;
        }
        if let Some(p) = factory_patch(f.id) {
            out.push(card_of(&p, format!("f:{}", f.id), Origin::Factory, true, None, Some(f.id), false, None, cats, &|_| false));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn card_of(p: &Patch, key: String, origin: Origin, shelf: bool, tab: Option<usize>, factory_id: Option<&'static str>, open: bool, modified: Option<u64>, cats: &HashMap<String, String>, running: &dyn Fn(&str) -> bool) -> Card {
    let cat_of = |app: &str, copy_of: &Option<String>| -> String {
        cats.get(app).or_else(|| copy_of.as_ref().and_then(|b| cats.get(b))).cloned().unwrap_or_default()
    };
    let mut kinds: Vec<(String, u32, &'static str, usize)> = Vec::new();
    for b in &p.boxes {
        let c = cat_of(&b.app, &b.copy_of);
        match kinds.iter_mut().find(|k| k.0 == c) {
            Some(k) => k.3 += 1,
            None => {
                let (rgb, glyph) = category_style(&c);
                kinds.push((c, rgb, glyph, 1));
            }
        }
    }
    kinds.sort_by(|a, b| b.3.cmp(&a.3).then(a.0.cmp(&b.0)));
    let cat_map: HashMap<String, String> = p.boxes.iter().map(|b| (b.app.clone(), cat_of(&b.app, &b.copy_of))).collect();
    Card {
        key,
        name: p.name.clone(),
        origin,
        shelf,
        tab,
        factory_id,
        boxes: p.boxes.len(),
        links: p.links.len(),
        open,
        running: !shelf && p.boxes.iter().any(|b| running(&b.app)),
        modified,
        kinds,
        apps: p.boxes.iter().take(6).map(|b| b.app.clone()).collect(),
        thumb: thumb(p, &cat_map, THUMB_W, THUMB_H),
    }
}

/// The thumbnail box on a Rove card.
pub const THUMB_W: f32 = 216.0;
pub const THUMB_H: f32 = 76.0;

// ---------------------------------------------------------------------------------------------------------------------
// Filter, sort and the cursor.
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    /// In the tab row (on the card). A factory patch that is not on the card is not open.
    Open,
    /// Not a factory patch.
    Mine,
    /// A factory patch, on the card or not.
    Factory,
}

pub const FILTERS: [Filter; 4] = [Filter::All, Filter::Open, Filter::Mine, Filter::Factory];

impl Filter {
    pub fn name(self) -> &'static str {
        match self {
            Filter::All => "ALL",
            Filter::Open => "OPEN",
            Filter::Mine => "MINE",
            Filter::Factory => "FACTORY",
        }
    }
    pub fn keeps(self, c: &Card) -> bool {
        match self {
            Filter::All => true,
            Filter::Open => !c.shelf,
            Filter::Mine => c.origin == Origin::Mine,
            Filter::Factory => c.origin == Origin::Factory,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Recent,
    Name,
    OpenFirst,
}

pub const SORTS: [Sort; 3] = [Sort::Recent, Sort::Name, Sort::OpenFirst];

impl Sort {
    pub fn name(self) -> &'static str {
        match self {
            Sort::Recent => "RECENT",
            Sort::Name => "NAME",
            Sort::OpenFirst => "OPEN FIRST",
        }
    }
    pub fn next(self) -> Sort {
        SORTS[(SORTS.iter().position(|s| *s == self).unwrap_or(0) + 1) % SORTS.len()]
    }
}

/// What the overview remembers: which filter and sort are on and which card is selected (by key, so a re-sort or a
/// deleted neighbour does not move the selection to another patch).
#[derive(Clone, Debug, PartialEq)]
pub struct Home {
    pub filter: Filter,
    pub sort: Sort,
    pub selected: Option<String>,
}

impl Default for Home {
    fn default() -> Self {
        Home { filter: Filter::All, sort: Sort::Recent, selected: None }
    }
}

impl Home {
    /// The cards that pass the filter, in the sort's order, as indices into `cards`.
    pub fn view(&self, cards: &[Card]) -> Vec<usize> {
        let mut ix: Vec<usize> = (0..cards.len()).filter(|&i| self.filter.keeps(&cards[i])).collect();
        match self.sort {
            // Newest write first; a patch never written is as new as it gets, a shelf card (never on the card) is last.
            Sort::Recent => ix.sort_by_key(|&i| (cards[i].shelf, std::cmp::Reverse(cards[i].modified.unwrap_or(u64::MAX)), cards[i].tab.unwrap_or(usize::MAX))),
            Sort::Name => ix.sort_by(|&a, &b| cards[a].name.to_lowercase().cmp(&cards[b].name.to_lowercase()).then(cards[a].tab.cmp(&cards[b].tab))),
            Sort::OpenFirst => ix.sort_by_key(|&i| (!cards[i].open, !cards[i].running, cards[i].shelf, std::cmp::Reverse(cards[i].modified.unwrap_or(u64::MAX)), cards[i].tab.unwrap_or(usize::MAX))),
        }
        ix
    }

    /// The selected card (an index into `cards`): the remembered one if it is shown, else the first shown, else None.
    pub fn selected_index(&self, cards: &[Card]) -> Option<usize> {
        let v = self.view(cards);
        self.selected.as_ref().and_then(|k| v.iter().copied().find(|&i| cards[i].key == *k)).or_else(|| v.first().copied())
    }

    pub fn select(&mut self, cards: &[Card], i: usize) {
        self.selected = cards.get(i).map(|c| c.key.clone());
    }

    /// Moves the selection `dx` cards sideways and `dy` rows up or down in a grid `cols` wide. Left and right wrap
    /// through the rows; up and down stop at the first and last row.
    pub fn step(&mut self, cards: &[Card], cols: usize, dx: i32, dy: i32) {
        let v = self.view(cards);
        if v.is_empty() {
            self.selected = None;
            return;
        }
        let cur = self.selected_index(cards).and_then(|i| v.iter().position(|&x| x == i)).unwrap_or(0) as i32;
        let n = v.len() as i32;
        let mut next = cur;
        if dx != 0 {
            next = (cur + dx.signum()).rem_euclid(n);
        }
        if dy != 0 {
            let t = cur + dy.signum() * cols as i32;
            next = if t < 0 || t >= n { cur } else { t };
        }
        self.selected = Some(cards[v[next as usize]].key.clone());
    }

    pub fn set_filter(&mut self, f: Filter) {
        self.filter = f;
    }

    pub fn next_filter(&mut self) {
        self.filter = FILTERS[(FILTERS.iter().position(|f| *f == self.filter).unwrap_or(0) + 1) % FILTERS.len()];
    }

    /// A one-line count for the header: "7 OF 12" while a filter hides some, else "12".
    pub fn count_text(&self, cards: &[Card]) -> String {
        let shown = self.view(cards).len();
        if shown == cards.len() { format!("{shown}") } else { format!("{shown} OF {}", cards.len()) }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Making and changing patches.
// ---------------------------------------------------------------------------------------------------------------------

/// Where a new patch starts from.
#[derive(Clone, Debug, PartialEq)]
pub enum NewKind {
    Empty,
    /// A copy of the patch on the card at this tab.
    Duplicate(usize),
    Factory(&'static str),
}

/// "Patch 1", "Patch 2", ...: the first one no patch has.
pub fn next_name(book: &PatchBook) -> String {
    (1..).map(|n| format!("Patch {n}")).find(|name| !book.patches.iter().any(|p| &p.name == name)).unwrap()
}

/// `base` with " N" on the end (N from 2), cut so the whole fits the keyboard's name length, the first that no patch has.
pub fn numbered_name(book: &PatchBook, base: &str) -> String {
    if !book.patches.iter().any(|p| p.name == base) && base.chars().count() <= NAME_MAX {
        return base.to_string();
    }
    (2..)
        .map(|n| {
            let suffix = format!(" {n}");
            let keep = NAME_MAX.saturating_sub(suffix.chars().count());
            format!("{}{suffix}", base.chars().take(keep).collect::<String>().trim_end())
        })
        .find(|name| !book.patches.iter().any(|p| &p.name == name))
        .unwrap()
}

/// The ways to start a new patch, as menu rows: an empty one, a copy of the one on the map, and each factory patch.
pub fn new_kinds(book: &PatchBook, current: usize) -> Vec<(String, NewKind)> {
    let mut v = vec![("EMPTY PATCH".to_string(), NewKind::Empty)];
    if let Some(p) = book.patches.get(current) {
        v.push((format!("COPY OF {}", p.name.to_uppercase()), NewKind::Duplicate(current)));
    }
    for f in factory() {
        v.push((format!("FROM FACTORY: {}", f.name.to_uppercase()), NewKind::Factory(f.id)));
    }
    v
}

/// Renames every name in `p` that belongs to the copy `old` ("Plaits 2") to `new`: the box, the cables that name it,
/// the modulation names it declares and its Mixer strip. `m` is the manifest of the app it copies.
fn rename_copy(p: &mut Patch, m: &AppManifest, old: &str, new: &str) {
    let (Some(a), Some(b)) = (crate::instances::number_of(&m.name, old), crate::instances::number_of(&m.name, new)) else { return };
    // The pairs "Tides 2" -> "Tides 4" for every prefix the copy renames (its app name and each modulation prefix).
    let pairs: Vec<(String, String)> = crate::instances::bases_of(m, a).into_iter().zip(crate::instances::bases_of(m, b)).map(|((_, from), (_, to))| (from, to)).collect();
    let r = |s: &str| -> String {
        for (from, to) in &pairs {
            if s == from {
                return to.clone();
            }
            if let Some(rest) = s.strip_prefix(from.as_str()) {
                if rest.starts_with(':') || rest.starts_with(' ') {
                    return format!("{to}{rest}");
                }
            }
            if let Some(rest) = s.strip_prefix("Mixer: ").and_then(|x| x.strip_prefix(from.as_str())) {
                if rest.is_empty() || rest.starts_with(' ') || rest.starts_with(':') {
                    return format!("Mixer: {to}{rest}");
                }
            }
        }
        s.to_string()
    };
    for b in &mut p.boxes {
        b.app = r(&b.app);
    }
    for l in &mut p.links {
        match l {
            Link::Notes { from, to } | Link::Audio { from, to, .. } => {
                *from = r(from);
                *to = r(to);
            }
            Link::Mod { source, target, .. } => {
                *source = r(source);
                *target = r(target);
            }
        }
    }
    for n in &mut p.mixer_cut {
        *n = r(n);
    }
}

/// A copy of `from` as a patch of `book` that is not in it yet: its own uid and no file, its name made free, and every copy
/// of an app ("Plaits 2") whose name some patch of `book` (or an installed app) already has given a number nobody uses (a
/// copy's name is its identity). Every cable is kept, with its CV lane: the cables of the new patch are the same as the
/// original's, which are live on the buses, so nothing is made twice (the two patches share those live cables, as any two
/// patches that name the same cable already do; `remove` leaves a shared cable alone).
pub fn copy_patch(book: &PatchBook, from: &Patch, manifests: &[AppManifest]) -> Patch {
    let mut p = from.clone();
    p.path = None;
    p.uid = crate::patch::next_uid();
    p.name = numbered_name(book, &from.name);
    let installed: Vec<&AppManifest> = manifests.iter().filter(|m| m.clone_of.is_none()).collect();
    let taken = |name: &str, p: &Patch| book.patches.iter().any(|q| q.has(name)) || p.has(name) || manifests.iter().any(|m| m.name == name);
    for (old, base) in p.instances() {
        // A copy name no other patch has stays as it is (a factory patch brings its own numbers).
        if !book.patches.iter().any(|q| q.has(&old)) {
            continue;
        }
        let Some(m) = installed.iter().find(|m| m.name == base) else { continue };
        // The smallest number nobody has, as `instances::next_name` picks it.
        let Some(n) = (2..).find(|&n| !taken(&crate::instances::clone_name(&base, n), &p)) else { continue };
        rename_copy(&mut p, m, &old, &crate::instances::clone_name(&base, n));
    }
    p.sanitize();
    p
}

/// A copy of the patch on the card at `src` (see `copy_patch`).
pub fn duplicate(book: &PatchBook, src: usize, manifests: &[AppManifest]) -> Result<Patch, String> {
    let from = book.patches.get(src).ok_or("there is no such patch")?;
    Ok(copy_patch(book, from, manifests))
}

/// Starts a new patch of the given kind: it is pushed on the book, written to `dir`, and its tab is returned.
pub fn create(book: &mut PatchBook, kind: NewKind, manifests: &[AppManifest], dir: &std::path::Path) -> Result<usize, String> {
    let p = match kind {
        NewKind::Empty => Patch::new(&next_name(book)),
        NewKind::Duplicate(i) => duplicate(book, i, manifests)?,
        NewKind::Factory(id) => {
            let shipped = factory_patch(id).ok_or("that factory patch is not in this build")?;
            copy_patch(book, &shipped, manifests)
        }
    };
    book.patches.push(p);
    let i = book.patches.len() - 1;
    book.save_in(i, dir).map_err(|e| format!("could not write the patch: {e}"))?;
    Ok(i)
}

/// Gives patch `i` a new name (kept to the keyboard's length, never empty) and writes it to `dir`. Returns the name it got.
pub fn rename(book: &mut PatchBook, i: usize, name: &str, dir: &std::path::Path) -> Result<String, String> {
    let clean: String = name.chars().filter(|c| !c.is_control()).take(NAME_MAX).collect::<String>().trim().to_string();
    if clean.is_empty() {
        return Err("A patch needs a name.".into());
    }
    let p = book.patches.get_mut(i).ok_or("there is no such patch")?;
    p.name = clean.clone();
    book.save_in(i, dir).map_err(|e| format!("could not write the patch: {e}"))?;
    Ok(clean)
}

/// Deletes patch `i`: lets go of every cable only it holds on the buses, removes its file, and leaves a fresh empty patch if it
/// was the last. The file is gone for good (a factory patch can be brought back from the overview).
pub fn remove(book: &mut PatchBook, i: usize, apps: &mut [(String, Box<dyn crate::app::App>)], w: &crate::rig::Wiring) -> Result<(), String> {
    let p = book.patches.get(i).ok_or("there is no such patch")?;
    let others: Vec<Link> = book.patches.iter().enumerate().filter(|(j, _)| *j != i).flat_map(|(_, q)| q.links.iter().cloned()).collect();
    let cuts: Vec<String> = book.patches.iter().enumerate().filter(|(j, _)| *j != i).flat_map(|(_, q)| q.mixer_cut.iter().cloned()).collect();
    p.release_unshared(&others, &cuts, apps, w);
    book.delete(i);
    if book.patches.is_empty() {
        let name = next_name(book);
        book.patches.push(Patch::new(&name));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------------
// What the screens ask the shell to do.
// ---------------------------------------------------------------------------------------------------------------------

/// A request from the overview (Rove or SNAP) to the shell, which owns the apps, the buses and the book.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// Show this card's patch: switch to its tab, or write a shelf card to the card and switch to it.
    Open(String),
    New(NewKind),
    /// A menu of the ways to start a patch.
    NewMenu,
    Duplicate(String),
    /// Ask first, then delete.
    Delete(String),
    Rename(String),
}

// ---------------------------------------------------------------------------------------------------------------------
// The SNAP: 320 x 240, no touch, sixteen pads, -/+, F1 to F4, HOME, SHIFT, PLAY, REC.
// ---------------------------------------------------------------------------------------------------------------------

/// The SNAP's screens of this module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapView {
    /// The patch on the map: its picture, what is in it, and the keys to start another.
    Map,
    /// The cards, six to a page.
    All,
    /// The ways to start a new patch.
    Chooser,
    /// "DELETE X?" with a yes and a no.
    Confirm,
}

/// Cards per page on the SNAP (two across, three down).
pub const SNAP_COLS: usize = 2;
pub const SNAP_ROWS: usize = 3;
pub const SNAP_PAGE: usize = SNAP_COLS * SNAP_ROWS;

/// The soft keys of each view, and with SHIFT held. At most nine characters each.
pub const MAP_KEYS: [[&str; 4]; 2] = [["NEW", "ALL", "COPY", "DELETE"], ["NEW FROM", "ALL", "COPY", "DELETE"]];
pub const ALL_KEYS: [[&str; 4]; 2] = [["OPEN", "NEW", "FILTER", "SORT"], ["COPY", "DELETE", "NEW FROM", "MAP"]];
pub const CHOOSER_KEYS: [[&str; 4]; 2] = [["START", "", "", "BACK"], ["START", "", "", "BACK"]];
pub const CONFIRM_KEYS: [[&str; 4]; 2] = [["DELETE", "", "", "KEEP IT"], ["DELETE", "", "", "KEEP IT"]];

/// The SNAP's side of the overview. The shell hands it the cards each tick (`set_cards`), feeds it the keys
/// (`snap_tick`), and drains `todo`: what the keys asked for. The data stays the shell's.
pub struct HomeSnap {
    pub view: SnapView,
    pub home: Home,
    pub cards: Vec<Card>,
    /// The rows of the chooser and the one the cursor is on.
    pub chooser: Vec<(String, NewKind)>,
    pub chooser_at: usize,
    /// The card a DELETE is waiting on.
    pub confirm: Option<String>,
    pub todo: Vec<Do>,
    pub status: String,
    pub shift: bool,
    map: Mapper,
}

impl Default for HomeSnap {
    fn default() -> Self {
        HomeSnap { view: SnapView::Map, home: Home::default(), cards: Vec::new(), chooser: Vec::new(), chooser_at: 0, confirm: None, todo: Vec::new(), status: String::new(), shift: false, map: Mapper::new() }
    }
}

impl HomeSnap {
    pub fn set_cards(&mut self, cards: Vec<Card>) {
        self.cards = cards;
    }

    /// The card of the patch on the map.
    pub fn current(&self) -> Option<&Card> {
        self.cards.iter().find(|c| c.open)
    }

    fn selected(&self) -> Option<&Card> {
        self.home.selected_index(&self.cards).map(|i| &self.cards[i])
    }

    /// Opens the chooser with the rows the shell gives.
    pub fn open_chooser(&mut self, rows: Vec<(String, NewKind)>) {
        self.chooser = rows;
        self.chooser_at = 0;
        self.view = SnapView::Chooser;
    }

    fn page_start(&self) -> usize {
        let v = self.home.view(&self.cards);
        let at = self.home.selected_index(&self.cards).and_then(|i| v.iter().position(|&x| x == i)).unwrap_or(0);
        at / SNAP_PAGE * SNAP_PAGE
    }

    fn select_in_page(&mut self, k: usize) {
        let v = self.home.view(&self.cards);
        let start = self.page_start();
        if let Some(&i) = v.get(start + k) {
            self.home.select(&self.cards, i);
        }
    }

    /// The pad `k` of the page: the sixth card, or the card the pad sits under in the 2 x 3 layout.
    fn pad_to_card(pad: u8) -> Option<usize> {
        // The pads are 4 x 4; the top three rows' two left pads pick the cards across: pad = row * 4 + col.
        let (row, col) = (pad as usize / 4, pad as usize % 4);
        (row < SNAP_ROWS && col < SNAP_COLS).then_some(row * SNAP_COLS + col)
    }

    pub fn snap_action(&mut self, a: Action) {
        match self.view {
            SnapView::Map => self.map_action(a),
            SnapView::All => self.all_action(a),
            SnapView::Chooser => self.chooser_action(a),
            SnapView::Confirm => self.confirm_action(a),
        }
    }

    fn map_action(&mut self, a: Action) {
        match a {
            Action::Soft { key: 0, shift: false, repeat: false } => self.todo.push(Do::New(NewKind::Empty)),
            Action::Soft { key: 0, shift: true, repeat: false } => self.todo.push(Do::NewMenu),
            Action::Soft { key: 1, repeat: false, .. } | Action::NextView => self.view = SnapView::All,
            Action::Soft { key: 2, repeat: false, .. } => {
                if let Some(c) = self.current() {
                    self.todo.push(Do::Duplicate(c.key.clone()));
                }
            }
            Action::Soft { key: 3, repeat: false, .. } => self.ask_delete(self.current().map(|c| c.key.clone())),
            // The tab before and after.
            Action::Value { d, .. } => {
                let v: Vec<&Card> = self.cards.iter().filter(|c| c.tab.is_some()).collect();
                if let Some(at) = v.iter().position(|c| c.open) {
                    let next = (at as i32 + d.signum()).rem_euclid(v.len() as i32) as usize;
                    self.todo.push(Do::Open(v[next].key.clone()));
                }
            }
            _ => {}
        }
    }

    fn ask_delete(&mut self, key: Option<String>) {
        match key.and_then(|k| self.cards.iter().find(|c| c.key == k).cloned()) {
            Some(c) if c.shelf => self.status = "NOT ON THE CARD, NOTHING TO DELETE".into(),
            Some(c) => {
                self.confirm = Some(c.key);
                self.view = SnapView::Confirm;
            }
            None => {}
        }
    }

    fn all_action(&mut self, a: Action) {
        match a {
            Action::Pad { pad, shift: false } => {
                if let Some(k) = Self::pad_to_card(pad) {
                    self.select_in_page(k);
                }
            }
            // SHIFT + pad opens the card the pad is on.
            Action::Pad { pad, shift: true } => {
                if let Some(k) = Self::pad_to_card(pad) {
                    self.select_in_page(k);
                    if let Some(c) = self.selected() {
                        self.todo.push(Do::Open(c.key.clone()));
                    }
                }
            }
            Action::Value { d, shift } => {
                // `-` and `+` go to the card before and after (the page turns by itself); with SHIFT a whole row.
                if shift { self.home.step(&self.cards, SNAP_COLS, 0, d.signum()) } else { self.home.step(&self.cards, SNAP_COLS, d.signum(), 0) }
            }
            Action::Soft { key: 0, shift: false, repeat: false } | Action::Play => {
                if let Some(c) = self.selected() {
                    self.todo.push(Do::Open(c.key.clone()));
                }
            }
            Action::Soft { key: 1, shift: false, repeat: false } => self.todo.push(Do::New(NewKind::Empty)),
            Action::Soft { key: 2, shift: false, repeat: false } => {
                self.home.next_filter();
                self.status.clear();
            }
            Action::Soft { key: 3, shift: false, repeat: false } => {
                self.home.sort = self.home.sort.next();
                self.status.clear();
            }
            Action::Soft { key: 0, shift: true, repeat: false } => {
                if let Some(c) = self.selected() {
                    if c.shelf {
                        self.status = "NOT ON THE CARD, OPEN IT FIRST".into();
                    } else {
                        self.todo.push(Do::Duplicate(c.key.clone()));
                    }
                }
            }
            Action::Soft { key: 1, shift: true, repeat: false } => self.ask_delete(self.selected().map(|c| c.key.clone())),
            Action::Soft { key: 2, shift: true, repeat: false } => self.todo.push(Do::NewMenu),
            Action::Soft { key: 3, shift: true, repeat: false } | Action::NextView | Action::PrevView => self.view = SnapView::Map,
            _ => {}
        }
    }

    fn chooser_action(&mut self, a: Action) {
        match a {
            Action::Value { d, .. } if !self.chooser.is_empty() => self.chooser_at = (self.chooser_at as i32 + d.signum()).rem_euclid(self.chooser.len() as i32) as usize,
            Action::Pad { pad, .. } => {
                if let Some(k) = Self::pad_to_card(pad).filter(|k| *k < self.chooser.len()) {
                    self.chooser_at = k;
                }
            }
            Action::Soft { key: 0, repeat: false, .. } | Action::Play => {
                if let Some((_, kind)) = self.chooser.get(self.chooser_at).cloned() {
                    self.todo.push(Do::New(kind));
                    self.view = SnapView::Map;
                }
            }
            Action::Soft { key: 3, repeat: false, .. } | Action::NextView | Action::PrevView => self.view = SnapView::Map,
            _ => {}
        }
    }

    fn confirm_action(&mut self, a: Action) {
        match a {
            Action::Soft { key: 0, repeat: false, .. } => {
                if let Some(k) = self.confirm.take() {
                    self.todo.push(Do::Delete(k));
                }
                self.view = SnapView::Map;
            }
            Action::Soft { key: 3, repeat: false, .. } | Action::NextView | Action::PrevView => {
                self.confirm = None;
                self.view = SnapView::All;
            }
            _ => {}
        }
    }

    /// The four soft-key names of the screen now, for the shift state.
    pub fn soft_keys(&self) -> [&'static str; 4] {
        let t = match self.view {
            SnapView::Map => MAP_KEYS,
            SnapView::All => ALL_KEYS,
            SnapView::Chooser => CHOOSER_KEYS,
            SnapView::Confirm => CONFIRM_KEYS,
        };
        t[self.shift as usize]
    }

    /// The whole 320 x 240 screen.
    pub fn frame(&self) -> DawExtra {
        let mut f = Cells::default();
        f.rect((0.0, 0.0, 320.0, 240.0), paper(1.0), NOPAINT, 0.0);
        match self.view {
            SnapView::Map => self.draw_map(&mut f),
            SnapView::All => self.draw_all(&mut f),
            SnapView::Chooser => self.draw_chooser(&mut f),
            SnapView::Confirm => self.draw_confirm(&mut f),
        }
        let keys = self.soft_keys();
        for (i, label) in keys.iter().enumerate() {
            let r = fkey_cell(i);
            if label.is_empty() {
                f.rect(r, ink(0.03), ink(0.12), 4.0);
            } else {
                f.rect(r, ink(0.1), ink(0.45), 4.0);
                f.text(r, &fit(label, FKEY_CHARS), 14.0, ink(0.95), 1);
            }
        }
        DawExtra { cells: f.0, w: 320.0, h: 240.0 }
    }

    fn head(&self, f: &mut Cells, text: &str) {
        f.text((4.0, 0.0, 312.0, 22.0), &fit(text, 36), 14.0, ink(1.0), 0);
    }

    fn draw_map(&self, f: &mut Cells) {
        let Some(c) = self.current() else {
            self.head(f, "NO PATCH");
            return;
        };
        self.head(f, &format!("PATCH {}", c.name.to_uppercase()));
        // The picture, 200 x 100, with the boxes and the cables of the real patch.
        f.rect((4.0, 26.0, 204.0, 104.0), ink(0.06), ink(0.3), 6.0);
        draw_thumb(f, &c.thumb, 4.0 + 2.0, 26.0 + 2.0, 200.0 / THUMB_W, 100.0 / THUMB_H, 1.0);
        // What is in it.
        let x = 214.0;
        f.text((x, 24.0, 104.0, 18.0), &format!("{} APPS", c.boxes), 14.0, ink(0.95), 0);
        f.text((x, 42.0, 104.0, 18.0), &format!("{} CABLES", c.links), 14.0, ink(0.95), 0);
        let badge = c.badge();
        if !badge.is_empty() {
            f.chip((x, 62.0, 100.0, 20.0), &fit(badge, 11), c.running || c.open, None);
        }
        for (i, (cat, rgb, _, n)) in c.kinds.iter().take(3).enumerate() {
            let y = 86.0 + i as f32 * 14.0;
            f.rect((x, y + 3.0, 8.0, 8.0), rgbp(*rgb, 0.95), NOPAINT, 4.0);
            f.text((x + 12.0, y - 2.0, 92.0, 18.0), &format!("{} {}", fit(&cat.to_lowercase(), 7), n), 14.0, ink(0.8), 0);
        }
        let names = c.apps.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
        f.text((4.0, 134.0, 312.0, 18.0), &fit(&names, 36), 14.0, ink(0.8), 0);
        let tabs = self.cards.iter().filter(|c| c.tab.is_some()).count();
        let at = self.cards.iter().filter(|c| c.tab.is_some()).position(|c| c.open).map(|i| i + 1).unwrap_or(1);
        f.text((4.0, 154.0, 312.0, 18.0), &format!("PATCH {at} OF {tabs}   -/+ SWITCH"), 14.0, ink(0.7), 0);
        let (l1, l2) = crate::snap_input::wrap2(if self.status.is_empty() { "NEW MAKES AN EMPTY PATCH. SHIFT+NEW CHOOSES A START." } else { &self.status });
        f.text((0.0, 174.0, 320.0, 18.0), &l1, 14.0, accent(1.0), 0);
        f.text((0.0, 192.0, 320.0, 18.0), &l2, 14.0, accent(1.0), 0);
    }

    fn draw_all(&self, f: &mut Cells) {
        let v = self.home.view(&self.cards);
        let at = self.home.selected_index(&self.cards).and_then(|i| v.iter().position(|&x| x == i));
        self.head(f, &format!("ALL {} {} {}", self.home.count_text(&self.cards), self.home.filter.name(), self.home.sort.name()));
        let start = self.page_start();
        for k in 0..SNAP_PAGE {
            let (row, col) = (k / SNAP_COLS, k % SNAP_COLS);
            let r = (4.0 + col as f32 * 158.0, 24.0 + row as f32 * 59.0, 154.0, 57.0);
            let Some(&i) = v.get(start + k) else { continue };
            let c = &self.cards[i];
            let on = at == Some(start + k);
            f.rect(r, if on { accent(0.2) } else { ink(0.06) }, if on { accent(1.0) } else { ink(0.22) }, 6.0);
            f.text((r.0 + 4.0, r.1 + 1.0, r.2 - 8.0, 18.0), &fit(&c.name, 17), 14.0, ink(1.0), 0);
            draw_thumb(f, &c.thumb, r.0 + 4.0, r.1 + 21.0, 72.0 / THUMB_W, 32.0 / THUMB_H, if c.shelf { 0.5 } else { 1.0 });
            f.text((r.0 + 80.0, r.1 + 19.0, 72.0, 18.0), &format!("{} APPS", c.boxes), 14.0, ink(0.8), 0);
            let b = match c.badge() {
                "NOT ON THE CARD" => "SHELF",
                other => other,
            };
            f.text((r.0 + 80.0, r.1 + 36.0, 72.0, 18.0), &fit(b, 8), 14.0, if c.running || c.open { accent(1.0) } else { ink(0.6) }, 0);
        }
        if v.is_empty() {
            f.text((4.0, 100.0, 312.0, 18.0), "NOTHING MATCHES THIS FILTER", 14.0, ink(0.7), 1);
        }
        if !self.status.is_empty() {
            f.text((4.0, 202.0, 312.0, 18.0), &fit(&self.status, 36), 14.0, accent(1.0), 0);
        } else if v.len() > SNAP_PAGE {
            f.text((4.0, 202.0, 312.0, 18.0), &format!("PAGE {} OF {}  (MORE BELOW)", start / SNAP_PAGE + 1, v.len().div_ceil(SNAP_PAGE)), 14.0, ink(0.6), 2);
        }
    }

    fn draw_chooser(&self, f: &mut Cells) {
        self.head(f, "START A NEW PATCH FROM");
        for (k, (label, _)) in self.chooser.iter().take(8).enumerate() {
            let r = (4.0, 24.0 + k as f32 * 24.0, 312.0, 22.0);
            let on = k == self.chooser_at;
            f.rect(r, if on { accent(0.25) } else { ink(0.06) }, if on { accent(1.0) } else { ink(0.2) }, 4.0);
            f.text((r.0 + 6.0, r.1 + 1.0, r.2 - 12.0, 20.0), &fit(label, 35), 14.0, ink(1.0), 0);
        }
    }

    fn draw_confirm(&self, f: &mut Cells) {
        let name = self.confirm.as_ref().and_then(|k| self.cards.iter().find(|c| c.key == *k)).map(|c| c.name.to_uppercase()).unwrap_or_default();
        self.head(f, "DELETE THIS PATCH?");
        f.text((4.0, 60.0, 312.0, 20.0), &fit(&name, 36), 14.0, accent(1.0), 1);
        f.text((4.0, 92.0, 312.0, 20.0), "ITS FILE IS REMOVED FROM THE CARD.", 14.0, ink(0.9), 1);
        f.text((4.0, 112.0, 312.0, 20.0), "THIS CANNOT BE UNDONE.", 14.0, ink(0.9), 1);
    }
}

impl SnapApp for HomeSnap {
    fn snap_tick(&mut self, keys: &Keys) {
        self.shift = keys.shift;
        let out = self.map.feed(keys);
        for a in out.as_slice() {
            self.snap_action(*a);
        }
    }
}

// ---- cells ------------------------------------------------------------------------------------------------------------

type R = (f32, f32, f32, f32);
const NOPAINT: Paint = Paint { k: 0, rgb: 0, a: 0.0 };
fn ink(a: f32) -> Paint {
    Paint { k: 1, rgb: 0, a }
}
fn accent(a: f32) -> Paint {
    Paint { k: 2, rgb: 0, a }
}
fn paper(a: f32) -> Paint {
    Paint { k: 3, rgb: 0, a }
}
fn rgbp(c: u32, a: f32) -> Paint {
    Paint { k: 4, rgb: c, a }
}

#[derive(Default)]
struct Cells(Vec<DawCell>);

impl Cells {
    fn rect(&mut self, r: R, fill: Paint, line: Paint, radius: f32) {
        self.0.push(DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill, line, text: String::new(), ink: NOPAINT, size: 0.0, align: 0, radius });
    }
    /// Text, never under 14 px. `align` 0 left, 1 centre, 2 right.
    fn text(&mut self, r: R, s: &str, size: f32, ink: Paint, align: u8) {
        self.0.push(DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill: NOPAINT, line: NOPAINT, text: s.to_string(), ink, size: size.max(crate::snap_input::TEXT), align, radius: 0.0 });
    }
    fn chip(&mut self, r: R, label: &str, on: bool, color: Option<u32>) {
        let (fill, line, text) = match (on, color) {
            (true, Some(c)) => (rgbp(c, 0.92), rgbp(c, 1.0), paper(1.0)),
            (true, None) => (accent(1.0), accent(1.0), paper(1.0)),
            (false, Some(c)) => (rgbp(c, 0.16), rgbp(c, 0.7), ink(0.95)),
            (false, None) => (ink(0.08), ink(0.4), ink(0.95)),
        };
        self.0.push(DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill, line, text: label.to_string(), ink: text, size: 14.0, align: 1, radius: 3.0 });
    }
}

/// A thumbnail on the cell surface at (`ox`, `oy`): boxes as small rounded rectangles, cables as one-pixel lines (the
/// cells have no curves: a cable is two right-angled strokes).
fn draw_thumb(f: &mut Cells, t: &Thumb, ox: f32, oy: f32, sx: f32, sy: f32, alpha: f32) {
    // Cables are read back from the boxes' places the thumbnail kept: first and last point of every curve.
    for (kind, path) in &t.cables {
        let rgb = match kind {
            0 => 0xFFB45A,
            1 => 0x7FE3B8,
            _ => 0x9DB4FF,
        };
        let nums: Vec<f32> = path.split_whitespace().filter_map(|s| s.parse::<f32>().ok()).collect();
        // "M ax ay C c1x c1y c2x c2y bx by" repeated: 2 + 6 numbers per curve.
        for seg in nums.chunks(8) {
            if seg.len() < 8 {
                continue;
            }
            let (ax, ay, bx, by) = (ox + seg[0] * sx, oy + seg[1] * sy, ox + seg[6] * sx, oy + seg[7] * sy);
            let mx = (ax + bx) / 2.0;
            f.rect((ax.min(mx), ay, (mx - ax).abs().max(1.0), 1.0), rgbp(rgb, 0.8 * alpha), NOPAINT, 0.0);
            f.rect((mx, ay.min(by), 1.0, (by - ay).abs().max(1.0)), rgbp(rgb, 0.8 * alpha), NOPAINT, 0.0);
            f.rect((mx.min(bx), by, (bx - mx).abs().max(1.0), 1.0), rgbp(rgb, 0.8 * alpha), NOPAINT, 0.0);
        }
    }
    for b in &t.boxes {
        f.rect((ox + b.x * sx, oy + b.y * sy, (b.w * sx).max(3.0), (b.h * sy).max(3.0)), rgbp(b.rgb, 0.9 * alpha), NOPAINT, 2.0);
    }
}


// ---------------------------------------------------------------------------------------------------------------------
// AUTO ROUTE
// ---------------------------------------------------------------------------------------------------------------------

/// The map's own settings. Today there is one: AUTO ROUTE (off until the player turns it on). Kept in
/// `map_settings.json` next to the patches, so it survives a restart like the patches do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MapSettings {
    pub auto_route: bool,
}

impl MapSettings {
    const FILE: &'static str = "map_settings.json";

    /// Reads the settings from a folder; a missing or unreadable file means the defaults.
    pub fn load_from(dir: &std::path::Path) -> Self {
        let Ok(text) = std::fs::read_to_string(dir.join(Self::FILE)) else { return Self::default() };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return Self::default() };
        Self { auto_route: v.get("auto_route").and_then(|x| x.as_bool()).unwrap_or(false) }
    }

    pub fn save_in(&self, dir: &std::path::Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let text = serde_json::json!({ "auto_route": self.auto_route }).to_string();
        std::fs::write(dir.join(Self::FILE), text)
    }

    pub fn load() -> Self {
        Self::load_from(&crate::util::saves_dir())
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_in(&crate::util::saves_dir())
    }
}

/// AUTO ROUTE: the cables an app that was just added to `patch` should get, using the same plans as a tap on two ports
/// (`patch_map::plan`). Only plans with one obvious answer count; anything that needs a choice (several outputs, several
/// inputs, dials) is left to the player. At most one notes cable and one audio cable come in, and one of each goes out
/// to a neighbour that has nothing feeding it yet. Moving a box never changes a cable (a cable follows its apps), so
/// there is nothing to re-route on a move.
pub fn auto_route_links(ports: &HashMap<String, crate::patch_map::Ports>, patch: &Patch, new_app: &str) -> Vec<Link> {
    use crate::patch_map::{plan, Plan};
    let Some(me) = ports.get(new_app) else { return Vec::new() };
    let others: Vec<&str> = patch.boxes.iter().map(|b| b.app.as_str()).filter(|a| *a != new_app).collect();
    let has_notes_in = |a: &str| patch.links.iter().any(|l| matches!(l, Link::Notes { to, .. } if to == a));
    let has_audio_in = |a: &str| patch.links.iter().any(|l| matches!(l, Link::Audio { to, .. } if to == a));
    let one = |kind: usize, src: &str, dst: &str| match plan(ports, kind, src, dst) { Ok(Plan::Link(l)) => Some(l), _ => None };
    let mut out = Vec::new();
    // Notes into the new app: from the newest neighbour that sends notes.
    if me.notes_in {
        if let Some(l) = others.iter().rev().filter(|a| ports.get(**a).is_some_and(|p| !p.notes_out.is_empty())).find_map(|a| one(1, a, new_app)) { out.push(l); }
    }
    // Notes out of the new app: into the first neighbour that takes notes and has none yet.
    if !me.notes_out.is_empty() {
        if let Some(l) = others.iter().filter(|a| !has_notes_in(a)).find_map(|a| one(1, new_app, a)) { out.push(l); }
    }
    // An effect (audio in and out) takes the newest neighbour's sound; a sound source feeds the first effect with nothing in.
    if me.audio_in && !me.audio_out.is_empty() {
        if let Some(l) = others.iter().rev().filter(|a| ports.get(**a).is_some_and(|p| !p.audio_out.is_empty())).find_map(|a| one(0, a, new_app)) { out.push(l); }
    } else if !me.audio_out.is_empty() {
        if let Some(l) = others.iter().filter(|a| !has_audio_in(a) && ports.get(**a).is_some_and(|p| p.audio_in && !p.audio_out.is_empty())).find_map(|a| one(0, new_app, a)) { out.push(l); }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::{seed_factory, PBox};
    use crate::snap_input::{Key, Script};
    use std::path::{Path, PathBuf};

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("portamax-home-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn manifests() -> Vec<AppManifest> {
        let m = crate::manifest::discover(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps")));
        crate::patch::register_owners(&m);
        m
    }

    fn cats(m: &[AppManifest]) -> HashMap<String, String> {
        m.iter().map(|x| (x.name.clone(), x.category.to_uppercase())).collect()
    }

    /// A book of the five factory patches as the device writes them on the first start.
    fn factory_book(dir: &Path) -> PatchBook {
        assert_eq!(seed_factory(dir), 5);
        PatchBook::load_from(dir)
    }

    fn all_cards(book: &PatchBook, current: usize) -> Vec<Card> {
        cards(book, current, &cats(&manifests()), &|_| false)
    }

    /// A card with nothing but what the sort and the filter look at.
    fn plain(key: &str, name: &str, origin: Origin, shelf: bool, tab: Option<usize>, open: bool, running: bool, modified: Option<u64>) -> Card {
        Card { key: key.into(), name: name.into(), origin, shelf, tab, factory_id: None, boxes: 3, links: 2, open, running, modified, kinds: Vec::new(), apps: Vec::new(), thumb: Thumb::default() }
    }

    #[test]
    fn the_factory_list_is_the_five_shipped_patches() {
        let names: Vec<&str> = factory().iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Garden", "Acid Line", "Beat Factory", "Drift Cathedral", "Orch Shredder"]);
        assert!(factory().iter().all(|f| factory_patch(f.id).is_some()));
    }

    #[test]
    fn the_overview_lists_what_is_on_the_card_and_the_factory_patches_that_are_not() {
        let dir = tmp("cards");
        let mut book = factory_book(&dir);
        // One of mine, written like any new patch.
        let m = manifests();
        let mine = create(&mut book, NewKind::Empty, &m, &dir).unwrap();
        assert_eq!(book.patches[mine].name, "Patch 1");
        let cs = all_cards(&book, mine);
        assert_eq!(cs.len(), 6, "five factory patches and mine");
        assert_eq!(cs.iter().filter(|c| c.origin == Origin::Factory).count(), 5);
        assert_eq!(cs.iter().filter(|c| c.origin == Origin::Mine).count(), 1);
        assert!(cs.iter().all(|c| !c.shelf), "everything is on the card");
        assert_eq!(cs.iter().filter(|c| c.open).count(), 1, "one patch is on the map");
        assert!(cs[mine].open && cs[mine].name == "Patch 1");
        // The numbers on the cards are the files' numbers.
        for c in cs.iter().filter(|c| c.origin == Origin::Factory) {
            let shipped = factory_patch(c.factory_id.unwrap()).unwrap();
            assert_eq!((c.boxes, c.links), (shipped.boxes.len(), shipped.links.len()), "{}", c.name);
            assert_eq!(c.thumb.boxes.len(), c.boxes, "a rectangle for every box of {}", c.name);
        }
        // Delete the Garden from the card: it is still a factory card, now not on the card.
        let g = book.patches.iter().position(|p| p.name == "Garden").unwrap();
        book.delete(g);
        let cs = all_cards(&book, 0);
        assert_eq!(cs.len(), 6);
        let shelf: Vec<&Card> = cs.iter().filter(|c| c.shelf).collect();
        assert_eq!(shelf.len(), 1);
        assert_eq!((shelf[0].name.as_str(), shelf[0].key.as_str(), shelf[0].tab, shelf[0].badge()), ("Garden", "f:garden", None, "NOT ON THE CARD"));
        assert_eq!((shelf[0].boxes, shelf[0].links), (9, 14));
        let home = |f| Home { filter: f, ..Home::default() };
        let n = |f| home(f).view(&cs).len();
        assert_eq!((n(Filter::All), n(Filter::Open), n(Filter::Mine), n(Filter::Factory)), (6, 5, 1, 5));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_renamed_factory_patch_is_mine_and_the_original_comes_back_as_a_factory_card() {
        let dir = tmp("renamed");
        let mut book = factory_book(&dir);
        let g = book.patches.iter().position(|p| p.name == "Garden").unwrap();
        rename(&mut book, g, "Rain Garden", &dir).unwrap();
        let cs = all_cards(&book, 0);
        assert!(cs.iter().any(|c| c.name == "Rain Garden" && c.origin == Origin::Mine && !c.shelf));
        assert!(cs.iter().any(|c| c.name == "Garden" && c.shelf), "the shipped Garden is on offer again");
        // And it can be written to the card: a second Garden next to mine.
        let at = create(&mut book, NewKind::Factory("garden"), &manifests(), &dir).unwrap();
        assert_eq!(book.patches[at].name, "Garden");
        assert!(book.patches[at].path.as_ref().is_some_and(|p| p.exists()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sort_recent_name_and_open_first() {
        let cs = vec![
            plain("a", "Zebra", Origin::Mine, false, Some(0), false, false, Some(100)),
            plain("b", "apple", Origin::Mine, false, Some(1), true, false, Some(300)),
            plain("c", "Mango", Origin::Factory, false, Some(2), false, true, Some(200)),
            plain("d", "Fig", Origin::Factory, true, None, false, false, None),
            plain("e", "Kiwi", Origin::Mine, false, Some(3), false, false, None),
        ];
        let names = |h: &Home| h.view(&cs).into_iter().map(|i| cs[i].name.clone()).collect::<Vec<_>>();
        let mut h = Home::default();
        // A patch never written is the newest; the shelf is last.
        assert_eq!(names(&h), ["Kiwi", "apple", "Mango", "Zebra", "Fig"]);
        h.sort = Sort::Name;
        assert_eq!(names(&h), ["apple", "Fig", "Kiwi", "Mango", "Zebra"], "by name, upper and lower case alike");
        h.sort = Sort::OpenFirst;
        assert_eq!(names(&h), ["apple", "Mango", "Kiwi", "Zebra", "Fig"], "the open one, then the running one, then the newest");
        assert_eq!(Sort::Recent.next(), Sort::Name);
        assert_eq!(Sort::OpenFirst.next(), Sort::Recent);
    }

    #[test]
    fn filters_keep_what_they_say() {
        let cs = vec![
            plain("a", "A", Origin::Mine, false, Some(0), true, false, Some(1)),
            plain("b", "B", Origin::Factory, false, Some(1), false, false, Some(2)),
            plain("c", "C", Origin::Factory, true, None, false, false, None),
        ];
        let count = |f: Filter| cs.iter().filter(|c| f.keeps(c)).count();
        assert_eq!((count(Filter::All), count(Filter::Open), count(Filter::Mine), count(Filter::Factory)), (3, 2, 1, 2));
        let mut h = Home::default();
        for want in [Filter::Open, Filter::Mine, Filter::Factory, Filter::All] {
            h.next_filter();
            assert_eq!(h.filter, want);
        }
        h.filter = Filter::Mine;
        assert_eq!(h.count_text(&cs), "1 OF 3");
        h.filter = Filter::All;
        assert_eq!(h.count_text(&cs), "3");
    }

    #[test]
    fn the_selection_follows_the_patch_not_the_place() {
        let cs = vec![
            plain("a", "Cc", Origin::Mine, false, Some(0), false, false, Some(30)),
            plain("b", "Aa", Origin::Mine, false, Some(1), false, false, Some(20)),
            plain("c", "Bb", Origin::Factory, false, Some(2), false, false, Some(10)),
        ];
        let mut h = Home::default();
        assert_eq!(h.selected_index(&cs), Some(0), "the first shown when nothing was picked");
        h.step(&cs, 3, 1, 0);
        assert_eq!(h.selected.as_deref(), Some("b"));
        h.sort = Sort::Name;
        assert_eq!(h.selected_index(&cs), Some(1), "re-sorting keeps the same patch selected");
        h.filter = Filter::Factory;
        assert_eq!(h.selected_index(&cs), Some(2), "a filter that hides it moves to the first shown");
        // Rows: three wide, a fourth card is on the next row; up and down stop at the ends.
        let many: Vec<Card> = (0..7).map(|i| plain(&format!("k{i}"), &format!("N{i}"), Origin::Mine, false, Some(i), false, false, Some(100 - i as u64))).collect();
        let mut h = Home::default();
        h.step(&many, 3, 0, 1);
        assert_eq!(h.selected.as_deref(), Some("k3"));
        h.step(&many, 3, 0, 1);
        assert_eq!(h.selected.as_deref(), Some("k6"));
        h.step(&many, 3, 0, 1);
        assert_eq!(h.selected.as_deref(), Some("k6"), "the last row stays");
        h.step(&many, 3, 1, 0);
        assert_eq!(h.selected.as_deref(), Some("k0"), "right wraps to the first");
        h.step(&many, 3, 0, -1);
        assert_eq!(h.selected.as_deref(), Some("k0"), "the first row stays");
    }

    #[test]
    fn names_are_numbered_and_fit_the_keyboard() {
        let mut book = PatchBook { patches: vec![Patch::new("Patch 1"), Patch::new("Patch 3"), Patch::new("Drift Cathedral")] };
        assert_eq!(next_name(&book), "Patch 2");
        assert_eq!(numbered_name(&book, "Fresh"), "Fresh");
        assert_eq!(numbered_name(&book, "Patch 1"), "Patch 1 2");
        let long = numbered_name(&book, "Drift Cathedral");
        assert_eq!(long, "Drift Cathedra 2");
        assert_eq!(long.chars().count(), NAME_MAX);
        book.patches.push(Patch::new(&long));
        assert_eq!(numbered_name(&book, "Drift Cathedral"), "Drift Cathedra 3");
    }

    #[test]
    fn a_new_patch_is_written_and_comes_back_with_its_name_from_the_card() {
        let dir = tmp("new");
        let m = manifests();
        let mut book = PatchBook { patches: Vec::new() };
        let a = create(&mut book, NewKind::Empty, &m, &dir).unwrap();
        let b = create(&mut book, NewKind::Empty, &m, &dir).unwrap();
        assert_eq!((a, b), (0, 1), "each new patch is the last tab");
        assert_eq!((book.patches[0].name.as_str(), book.patches[1].name.as_str()), ("Patch 1", "Patch 2"));
        assert!(book.patches.iter().all(|p| p.boxes.is_empty() && p.links.is_empty()));
        let got = rename(&mut book, 1, "  Night Bus  ", &dir).unwrap();
        assert_eq!(got, "Night Bus");
        assert!(rename(&mut book, 1, "   ", &dir).is_err(), "a patch needs a name");
        assert_eq!(rename(&mut book, 0, "A very long patch name indeed", &dir).unwrap().chars().count(), NAME_MAX);
        let back = PatchBook::load_from(&dir);
        let mut names: Vec<String> = back.patches.iter().map(|p| p.name.clone()).collect();
        names.sort();
        assert_eq!(names, ["A very long patc", "Night Bus"], "the names on the card are the names given");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_old_save_without_any_of_the_new_things_still_loads_and_shows_as_a_card() {
        let dir = tmp("old");
        // The oldest shape: a name, one box with no params, no links, no flags.
        std::fs::write(dir.join("old-song.json"), r#"{"name":"Old Song","boxes":[{"app":"Marbles","x":10.0,"y":20.0}]}"#).unwrap();
        let book = PatchBook::load_from(&dir);
        assert_eq!(book.patches.len(), 1);
        let cs = all_cards(&book, 0);
        assert_eq!((cs[0].name.as_str(), cs[0].boxes, cs[0].links, cs[0].origin), ("Old Song", 1, 0, Origin::Mine));
        assert!(cs[0].modified.is_some(), "its file's date is read from the card");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_duplicate_has_its_own_name_its_own_copy_names_and_every_cable() {
        let dir = tmp("dup");
        let m = manifests();
        let mut book = factory_book(&dir);
        let g = book.patches.iter().position(|p| p.name == "Garden").unwrap();
        let at = create(&mut book, NewKind::Duplicate(g), &m, &dir).unwrap();
        let (orig, dup) = (&book.patches[g], &book.patches[at]);
        assert_eq!(dup.name, "Garden 2");
        assert_ne!(dup.uid, orig.uid);
        assert_eq!((dup.boxes.len(), dup.links.len()), (orig.boxes.len(), orig.links.len()), "nothing was dropped by the clean-up");
        let copies = |p: &Patch| -> Vec<String> { p.instances().into_iter().map(|(n, _)| n).collect() };
        assert!(!copies(orig).is_empty());
        for n in copies(dup) {
            assert!(!orig.has(&n), "{n} is a copy of the original too: names are the identity of a copy");
        }
        // Every cable ends on a box of the new patch (a cable that kept an old copy name would have been dropped).
        for l in &dup.links {
            for a in [l.from_app(), l.to_app()] {
                assert!(dup.has(&a), "{a} is not on the duplicate");
            }
        }
        // The same wiring under new names: the kinds of cable are the same in the same order.
        let kinds = |p: &Patch| p.links.iter().map(|l| l.kind_name()).collect::<Vec<_>>();
        assert_eq!(kinds(dup), kinds(orig));
        // The Mixer cuts followed their copies.
        assert_eq!(dup.mixer_cut.len(), orig.mixer_cut.len());
        for a in &dup.mixer_cut {
            assert!(dup.has(a), "the Mixer cut names {a}, which is not on the duplicate");
        }
        // A second duplicate takes yet other numbers.
        let at2 = create(&mut book, NewKind::Duplicate(g), &m, &dir).unwrap();
        assert_eq!(book.patches[at2].name, "Garden 3");
        for n in copies(&book.patches[at2]) {
            assert!(!book.patches[at].has(&n) && !book.patches[g].has(&n));
        }
        // It is on the card and loads back the same.
        let back = PatchBook::load_from(&dir);
        let l = back.patches.iter().find(|p| p.name == "Garden 2").unwrap();
        assert_eq!((l.boxes.len(), l.links.len()), (orig_counts(&book, g).0, orig_counts(&book, g).1));
        let _ = std::fs::remove_dir_all(dir);
    }

    fn orig_counts(book: &PatchBook, i: usize) -> (usize, usize) {
        (book.patches[i].boxes.len(), book.patches[i].links.len())
    }

    #[test]
    fn a_factory_patch_brings_its_own_copy_numbers_when_they_are_free() {
        let m = manifests();
        let dir = tmp("fac");
        let mut book = PatchBook { patches: Vec::new() };
        let at = create(&mut book, NewKind::Factory("garden"), &m, &dir).unwrap();
        let shipped = factory_patch("garden").unwrap();
        let names = |p: &Patch| p.boxes.iter().map(|b| b.app.clone()).collect::<Vec<_>>();
        assert_eq!(names(&book.patches[at]), names(&shipped), "nothing to renumber on an empty card");
        // With the Garden already there, the second one is renumbered like a duplicate.
        let at2 = create(&mut book, NewKind::Factory("garden"), &m, &dir).unwrap();
        assert_eq!(book.patches[at2].name, "Garden 2");
        assert_eq!(book.patches[at2].links.len(), shipped.links.len());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_picture_of_a_patch_keeps_its_boxes_inside_and_draws_the_cables_that_exist() {
        let m = manifests();
        let c = cats(&m);
        let g = factory_patch("garden").unwrap();
        let t = thumb(&g, &c, THUMB_W, THUMB_H);
        assert_eq!(t.boxes.len(), 9);
        for b in &t.boxes {
            assert!(b.x >= 0.0 && b.y >= 0.0 && b.x + b.w <= THUMB_W + 0.5 && b.y + b.h <= THUMB_H + 0.5, "{b:?} is outside the picture");
        }
        let kinds: Vec<u8> = t.cables.iter().map(|(k, _)| *k).collect();
        assert_eq!(kinds, [0, 1, 2], "Garden has audio, notes and modulation");
        // One curve per pair of boxes and kind: Garden has 14 links between fewer pairs.
        let curves: usize = t.cables.iter().map(|(_, p)| p.matches('M').count()).sum();
        assert!(curves > 0 && curves <= g.links.len());
        // Boxes carry the colour of their app's category.
        let marbles = g.boxes.iter().position(|b| b.app == "Marbles").unwrap();
        assert_eq!(t.boxes[marbles].rgb, category_style(c.get("Marbles").map(|s| s.as_str()).unwrap_or("")).0);
        assert!(thumb(&Patch::new("Empty"), &c, THUMB_W, THUMB_H).boxes.is_empty());
        // A patch with a missing app and a cable to nowhere still draws.
        let mut odd = Patch::new("Odd");
        odd.boxes.push(PBox::plain("Nonexistent", 5000.0, -300.0));
        odd.boxes.push(PBox::plain("Marbles", 0.0, 0.0));
        odd.links.push(Link::Notes { from: "Marbles".into(), to: "Ghost".into() });
        let t = thumb(&odd, &c, THUMB_W, THUMB_H);
        assert_eq!(t.boxes.len(), 2);
        assert!(t.cables.is_empty());
    }

    #[test]
    fn how_long_ago_reads_in_a_card_sized_phrase() {
        let now = 1_794_873_600u64 + 12 * 3600; // 2026-11-17 12:00 UTC
        assert_eq!(ago(now, now), "JUST NOW");
        assert_eq!(ago(now, now - 5 * 60), "5 MIN AGO");
        assert_eq!(ago(now, now - 3 * 3600), "3 H AGO");
        assert_eq!(ago(now, now - 86_400), "1 DAY AGO");
        assert_eq!(ago(now, now - 2 * 86_400), "2 DAYS AGO");
        // Old: the date of the write, not an interval.
        assert_eq!(ago(now, 1_794_873_600 - 40 * 86_400), "8 OCT");
        assert_eq!(ago(now, 1_794_873_600 - 150 * 86_400), "20 JUN");
        assert_eq!(ago(now, now + 500), "JUST NOW", "a clock that went backwards is not an error");
    }

    #[test]
    fn every_category_has_its_own_colour_and_glyph() {
        let cats = ["INSTRUMENT", "EFFECT", "SEQUENCER", "CV", "UTILITY", "LIBRARY", "DEVICE"];
        let styles: Vec<(u32, &str)> = cats.iter().map(|c| category_style(c)).collect();
        for (i, a) in styles.iter().enumerate() {
            assert!(a.1.starts_with('M'), "a path");
            for b in &styles[i + 1..] {
                assert_ne!(a.0, b.0);
                assert_ne!(a.1, b.1);
            }
        }
        assert_eq!(category_style("instrument"), category_style("INSTRUMENT"), "case does not matter");
        assert_eq!(category_style("something new").1, category_style("").1, "an unknown category gets the plain glyph");
    }

    // ---- the SNAP ---------------------------------------------------------------------------------------------------

    fn snap_with(n: usize) -> HomeSnap {
        let mut s = HomeSnap::default();
        let mut cs: Vec<Card> = (0..n).map(|i| plain(&format!("p{i}"), &format!("Patch {}", i + 1), Origin::Mine, false, Some(i), i == 0, false, Some(1000 - i as u64))).collect();
        cs.push(plain("f:garden", "Garden", Origin::Factory, true, None, false, false, None));
        s.set_cards(cs);
        s
    }

    #[test]
    fn on_the_snap_one_key_starts_a_patch_and_shift_asks_from_what() {
        let mut s = snap_with(3);
        let mut k = Script::new(&mut s);
        k.tap(Key::F(0));
        assert_eq!(k.presses, 1, "NEW is one press");
        k.chord(Key::F(0));
        assert_eq!(k.presses, 3, "NEW FROM is SHIFT and the key");
        assert_eq!(s.todo, vec![Do::New(NewKind::Empty), Do::NewMenu]);
        // The chooser: -/+ walk, F1 starts, F4 goes back; a pad picks the row it is on.
        s.todo.clear();
        s.open_chooser(vec![("EMPTY PATCH".into(), NewKind::Empty), ("COPY OF PATCH 1".into(), NewKind::Duplicate(0)), ("FROM FACTORY: GARDEN".into(), NewKind::Factory("garden"))]);
        let mut k = Script::new(&mut s);
        k.tap(Key::Plus);
        k.tap(Key::Plus);
        k.tap(Key::F(0));
        assert_eq!(s.todo, vec![Do::New(NewKind::Factory("garden"))]);
        assert_eq!(s.view, SnapView::Map);
        s.todo.clear();
        s.open_chooser(vec![("A".into(), NewKind::Empty), ("B".into(), NewKind::Duplicate(0))]);
        let mut k = Script::new(&mut s);
        k.tap(Key::Pad(1));
        k.tap(Key::F(0));
        assert_eq!(s.todo, vec![Do::New(NewKind::Duplicate(0))], "pad 2 is the second row");
        s.todo.clear();
        s.open_chooser(vec![("A".into(), NewKind::Empty)]);
        Script::new(&mut s).tap(Key::F(3));
        assert_eq!(s.view, SnapView::Map);
        assert!(s.todo.is_empty(), "BACK starts nothing");
    }

    #[test]
    fn on_the_snap_minus_and_plus_walk_the_tabs_and_copy_and_all_are_one_key() {
        let mut s = snap_with(3);
        Script::new(&mut s).tap(Key::Plus);
        assert_eq!(s.todo, vec![Do::Open("p1".into())]);
        s.todo.clear();
        Script::new(&mut s).tap(Key::Minus);
        assert_eq!(s.todo, vec![Do::Open("p2".into())], "the first tab's left is the last tab (the shelf is not a tab)");
        s.todo.clear();
        Script::new(&mut s).tap(Key::F(2));
        assert_eq!(s.todo, vec![Do::Duplicate("p0".into())]);
        Script::new(&mut s).tap(Key::F(1));
        assert_eq!(s.view, SnapView::All);
        Script::new(&mut s).tap(Key::Home);
        assert_eq!(s.view, SnapView::Map, "HOME goes back and forth");
    }

    #[test]
    fn on_the_snap_the_grid_is_walked_with_pads_and_keys_and_pages_turn_by_themselves() {
        let mut s = snap_with(9);
        s.view = SnapView::All;
        assert_eq!(s.home.selected_index(&s.cards), Some(0));
        // Pads: row 0 and 1 and 2, columns 0 and 1, pick the six cards of the page.
        let mut k = Script::new(&mut s);
        k.tap(Key::Pad(5));
        assert_eq!(s.home.selected.as_deref(), Some("p3"), "pad 6 is the fourth card");
        // `+` goes on one card; past the sixth the page turns.
        let mut k = Script::new(&mut s);
        k.times(Key::Plus, 2);
        assert_eq!(s.home.selected.as_deref(), Some("p5"));
        assert_eq!(s.page_start(), 0);
        Script::new(&mut s).tap(Key::Plus);
        assert_eq!(s.home.selected.as_deref(), Some("p6"));
        assert_eq!(s.page_start(), SNAP_PAGE, "the second page");
        // Pad 0 is now the first card of the second page.
        Script::new(&mut s).tap(Key::Pad(0));
        assert_eq!(s.home.selected.as_deref(), Some("p6"));
        Script::new(&mut s).tap(Key::Pad(1));
        assert_eq!(s.home.selected.as_deref(), Some("p7"));
        // SHIFT + `-` / `+` goes a row.
        Script::new(&mut s).chord(Key::Minus);
        assert_eq!(s.home.selected.as_deref(), Some("p5"));
        // F1 opens the selected one; SHIFT + pad picks and opens in one go.
        Script::new(&mut s).tap(Key::F(0));
        assert_eq!(s.todo, vec![Do::Open("p5".into())]);
        s.todo.clear();
        let mut k = Script::new(&mut s);
        k.shifted(&[Key::Pad(4)]);
        assert_eq!(k.presses, 2);
        assert_eq!(s.todo, vec![Do::Open("p2".into())]);
    }

    #[test]
    fn on_the_snap_filter_and_sort_are_keys_and_the_shelf_cannot_be_deleted() {
        let mut s = snap_with(3);
        s.view = SnapView::All;
        Script::new(&mut s).tap(Key::F(2));
        assert_eq!(s.home.filter, Filter::Open);
        assert_eq!(s.home.view(&s.cards).len(), 3, "the shelf card is not open");
        Script::new(&mut s).tap(Key::F(2));
        Script::new(&mut s).tap(Key::F(2));
        assert_eq!(s.home.filter, Filter::Factory);
        assert_eq!(s.home.view(&s.cards).len(), 1);
        Script::new(&mut s).tap(Key::F(3));
        assert_eq!(s.home.sort, Sort::Name);
        // The only card shown is the shelf one: DELETE has nothing to delete, and says so.
        Script::new(&mut s).chord(Key::F(1));
        assert_eq!(s.view, SnapView::All);
        assert!(s.status.contains("NOT ON THE CARD"), "{}", s.status);
        // COPY has nothing to copy either.
        Script::new(&mut s).chord(Key::F(0));
        assert!(s.todo.is_empty());
        // Opening it asks the shell to write it.
        Script::new(&mut s).tap(Key::F(0));
        assert_eq!(s.todo, vec![Do::Open("f:garden".into())]);
    }

    #[test]
    fn on_the_snap_delete_asks_first_and_keep_it_keeps_it() {
        let mut s = snap_with(3);
        s.view = SnapView::All;
        let mut k = Script::new(&mut s);
        k.chord(Key::F(1));
        assert_eq!(s.view, SnapView::Confirm);
        assert!(s.todo.is_empty(), "nothing is deleted by the first press");
        assert_eq!(s.confirm.as_deref(), Some("p0"));
        Script::new(&mut s).tap(Key::F(3));
        assert!(s.todo.is_empty() && s.confirm.is_none() && s.view == SnapView::All);
        // Again, and this time yes.
        Script::new(&mut s).chord(Key::F(1));
        Script::new(&mut s).tap(Key::F(0));
        assert_eq!(s.todo, vec![Do::Delete("p0".into())]);
        assert_eq!(s.view, SnapView::Map);
        // From the map the same: DELETE then ask.
        let mut s = snap_with(2);
        Script::new(&mut s).tap(Key::F(3));
        assert_eq!(s.view, SnapView::Confirm);
        assert_eq!(s.confirm.as_deref(), Some("p0"));
        // HOME in the question is the same as KEEP IT.
        Script::new(&mut s).tap(Key::Home);
        assert!(s.todo.is_empty() && s.view == SnapView::All);
    }

    #[test]
    fn every_snap_screen_is_inside_320_by_240_and_its_text_is_at_least_14_px() {
        for view in [SnapView::Map, SnapView::All, SnapView::Chooser, SnapView::Confirm] {
            for shift in [false, true] {
                for n in [0usize, 1, 3, 9] {
                    let mut s = snap_with(n);
                    s.view = view;
                    s.shift = shift;
                    s.chooser = vec![("EMPTY PATCH".into(), NewKind::Empty), ("COPY OF PATCH 1".into(), NewKind::Duplicate(0))];
                    s.confirm = s.cards.first().map(|c| c.key.clone());
                    let f = s.frame();
                    assert_eq!((f.w, f.h), (320.0, 240.0));
                    for c in &f.cells {
                        assert!(c.x >= -0.01 && c.y >= -0.01 && c.x + c.w <= 320.01 && c.y + c.h <= 240.01, "{view:?} n={n}: a cell is outside the screen: {c:?}");
                        if !c.text.is_empty() {
                            assert!(c.size >= 14.0, "{view:?}: text under 14 px: {c:?}");
                            // 14 px mono: 8.4 px a character must fit the cell.
                            assert!(c.text.chars().count() as f32 * 8.4 <= c.w + 0.5, "{view:?} n={n}: {:?} is wider than its cell ({})", c.text, c.w);
                        }
                    }
                }
            }
        }
        for t in [MAP_KEYS, ALL_KEYS, CHOOSER_KEYS, CONFIRM_KEYS] {
            for row in t {
                assert!(row.iter().all(|l| l.chars().count() <= FKEY_CHARS), "{row:?}");
            }
        }
    }

    // ---- delete on the device ---------------------------------------------------------------------------------------

    #[test]
    fn deleting_a_patch_lets_go_of_its_own_cables_and_keeps_the_ones_another_patch_shares() {
        use crate::instances::tests::{fx, TURN};
        let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut f = fx(&["plaits", "clouds"]);
        let gate = |f: &crate::instances::tests::Fx| f.w.audio.gate(f.w.audio.index_of("Plaits").expect("Plaits has an audio source")).expect("a gate");
        let mut a = Patch::new("A");
        a.add("Plaits");
        a.add("Clouds");
        a.link(Link::Audio { from: "Plaits".into(), to: "Clouds".into(), port: 0, out: 0 }, &mut f.apps, &f.roles, &f.w).unwrap();
        assert_eq!(gate(&f).feeds(), 1);
        assert_eq!(gate(&f).dry(), 0.0, "an effect on the source closes its dry send");
        let dir = tmp("remove");
        let mut book = PatchBook { patches: vec![a] };
        let dup = create(&mut book, NewKind::Duplicate(0), &manifests(), &dir).unwrap();
        assert_eq!(book.patches[dup].links.len(), 1);
        // Deleting the copy leaves the cable: the original uses it.
        remove(&mut book, dup, &mut f.apps, &f.w).unwrap();
        assert_eq!(book.patches.len(), 1);
        assert!(PatchBook::load_from(&dir).patches.is_empty(), "the file of the deleted copy is gone from the card");
        assert_eq!(gate(&f).feeds(), 1, "the original's cable is still made");
        assert_eq!(gate(&f).dry(), 0.0);
        // Deleting the last patch that has it lets go: the dry sound is back, and an empty patch takes its place.
        remove(&mut book, 0, &mut f.apps, &f.w).unwrap();
        assert_eq!(gate(&f).feeds(), 0);
        assert_eq!(gate(&f).dry(), 1.0);
        assert_eq!(book.patches.len(), 1);
        assert_eq!(book.patches[0].name, "Patch 1");
        assert!(book.patches[0].boxes.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    fn mk_ports(audio_in: bool, audio_out: usize, notes_in: bool, notes_out: usize) -> crate::patch_map::Ports {
        crate::patch_map::Ports {
            audio_in,
            audio_out: (0..audio_out).map(|k| format!("Out {k}")).collect(),
            notes_in,
            notes_out: (0..notes_out).map(|k| format!("Notes {k}")).collect(),
            ..Default::default()
        }
    }

    /// seq (notes out), synth (notes in, one audio out), verb (audio in and out), drums (two audio outs).
    fn rig() -> HashMap<String, crate::patch_map::Ports> {
        let mut m = HashMap::new();
        m.insert("Seq".to_string(), mk_ports(false, 0, false, 1));
        m.insert("Synth".to_string(), mk_ports(false, 1, true, 0));
        m.insert("Verb".to_string(), mk_ports(true, 1, false, 0));
        m.insert("Drums".to_string(), mk_ports(false, 2, true, 0));
        m.insert("Seq2".to_string(), mk_ports(false, 0, false, 1));
        m
    }

    fn patch_with(apps: &[&str]) -> Patch {
        let mut p = Patch::new("T");
        for a in apps { p.add(a); }
        p
    }

    #[test]
    fn auto_route_is_off_until_it_is_turned_on_and_remembers_the_choice() {
        let d = tmp("auto-settings");
        assert!(!MapSettings::load_from(&d).auto_route, "a fresh card: off");
        MapSettings { auto_route: true }.save_in(&d).unwrap();
        assert!(MapSettings::load_from(&d).auto_route, "on is remembered");
        MapSettings { auto_route: false }.save_in(&d).unwrap();
        assert!(!MapSettings::load_from(&d).auto_route, "and off again");
        std::fs::write(d.join("map_settings.json"), "not json").unwrap();
        assert!(!MapSettings::load_from(&d).auto_route, "a broken file means the default");
    }

    #[test]
    fn auto_route_cables_a_new_app_to_its_obvious_neighbours() {
        let ports = rig();
        // A synth added after a sequencer gets the sequencer's notes.
        let p = patch_with(&["Seq", "Synth"]);
        assert_eq!(auto_route_links(&ports, &p, "Synth"), vec![Link::Notes { from: "Seq".into(), to: "Synth".into() }]);
        // A sequencer added after a synth plays it.
        let p = patch_with(&["Synth", "Seq"]);
        assert_eq!(auto_route_links(&ports, &p, "Seq"), vec![Link::Notes { from: "Seq".into(), to: "Synth".into() }]);
        // An effect added after a synth takes its sound.
        let p = patch_with(&["Synth", "Verb"]);
        assert_eq!(auto_route_links(&ports, &p, "Verb"), vec![Link::Audio { from: "Synth".into(), to: "Verb".into(), port: 0, out: 0 }]);
        // A synth added after an effect feeds it.
        let p = patch_with(&["Verb", "Synth"]);
        assert_eq!(auto_route_links(&ports, &p, "Synth"), vec![Link::Audio { from: "Synth".into(), to: "Verb".into(), port: 0, out: 0 }]);
    }

    #[test]
    fn auto_route_leaves_a_choice_to_the_player_and_never_steals_a_feed() {
        let ports = rig();
        // Drums have two outputs: which one goes to the effect is the player's call.
        let p = patch_with(&["Drums", "Verb"]);
        assert!(auto_route_links(&ports, &p, "Verb").is_empty(), "several outputs: no guess");
        // The first synth already has notes: a second sequencer does not take them over.
        let mut p = patch_with(&["Seq", "Synth", "Seq2"]);
        p.links.push(Link::Notes { from: "Seq".into(), to: "Synth".into() });
        assert!(auto_route_links(&ports, &p, "Seq2").is_empty(), "a fed input is left alone");
        // Alone on the map, or not installed: nothing to join.
        assert!(auto_route_links(&ports, &patch_with(&["Synth"]), "Synth").is_empty());
        assert!(auto_route_links(&ports, &patch_with(&["Seq", "Ghost"]), "Ghost").is_empty());
    }

    #[test]
    fn auto_route_uses_only_cables_the_plan_allows() {
        let ports = rig();
        for apps in [["Seq", "Synth"], ["Synth", "Seq"], ["Synth", "Verb"], ["Verb", "Synth"]] {
            let p = patch_with(&apps);
            for new in apps {
                for l in auto_route_links(&ports, &p, new) {
                    let (kind, from, to) = match &l { Link::Notes { from, to } => (1, from, to), Link::Audio { from, to, .. } => (0, from, to), _ => panic!("only notes and audio") };
                    assert!(matches!(crate::patch_map::plan(&ports, kind, from, to), Ok(crate::patch_map::Plan::Link(ref x)) if *x == l), "{l:?} is the plan's own cable");
                }
            }
        }
    }

}
