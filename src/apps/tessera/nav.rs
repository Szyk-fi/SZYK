//! Tessera's play screen navigation (docs/TESSERA.md, "The panel"): one strip of eight sections that is always on
//! screen, one row of chips for the section's units, and one page of twelve dials. Everything is two taps from the
//! play screen: a section, then a chip (and, where a chip has more than twelve controls or several units, a pager
//! that steps through them). The patch bar above it names the program and steps or opens the preset sheet.
//!
//! The panel (`examples/slint_common/flavour_glass_tessera.slint`) only draws; every zone below is the app's own, in
//! the panel's canvas of `CANVAS_W` x `CANVAS_H` units, so a test can press exactly what a finger presses.
//! The stored controls, the page / unit / bank / layer state and every control index are the ones the knob-driven menu
//! and the saves already use: the strip is another way to set them, not another set.
use super::*;
use crate::app::{TesseraDial, TesseraExtra};

pub const CANVAS_W: f32 = 768.0;
#[cfg(test)]
pub const CANVAS_H: f32 = 392.0;

pub const PATCH_H: f32 = 40.0;
pub const PREV: (f32, f32) = (0.0, 44.0);
pub const NAME: (f32, f32) = (48.0, 436.0);
pub const NEXT: (f32, f32) = (488.0, 44.0);
pub const FAV: (f32, f32) = (536.0, 44.0);
pub const STRIP_Y: f32 = 42.0;
pub const STRIP_H: f32 = 36.0;
pub const TAB_PITCH: f32 = 84.0;
pub const TAB_W: f32 = 80.0;
pub const LAYER_X: f32 = 676.0;
pub const LAYER_W: f32 = 92.0;
pub const CHIP_Y: f32 = 80.0;
pub const CHIP_H: f32 = 36.0;
pub const PAGER_X: f32 = 616.0;
pub const PAGER_ARROW: f32 = 36.0;
pub const PAGER_W: f32 = 152.0;
pub const DIAL_Y: f32 = 120.0;
pub const DIAL_PITCH_X: f32 = 192.0;
pub const DIAL_PITCH_Y: f32 = 76.0;
pub const DIAL_W: f32 = 186.0;
pub const DIAL_H: f32 = 72.0;
pub const FOOT_Y: f32 = 350.0;
pub const FOOT_H: f32 = 36.0;
pub const PADS: (f32, f32) = (0.0, 150.0);
pub const MENU: (f32, f32) = (156.0, 90.0);
/// A drag under this many canvas units is a tap.
const SLOP: f32 = 5.0;

/// One chip: a page, and the run of units on it the chip covers.
#[derive(Clone, Copy)]
pub struct Chip {
    pub label: &'static str,
    pub page: usize,
    pub u0: usize,
    pub n: usize,
}
pub struct Section {
    pub name: &'static str,
    pub chips: &'static [Chip],
}

const fn c(label: &'static str, page: usize, u0: usize, n: usize) -> Chip {
    Chip { label, page, u0, n }
}

pub const SECTIONS: [Section; 8] = [
    Section { name: "OSC", chips: &[c("OSC 1", PG_OSC, 0, 1), c("OSC 2", PG_OSC, 1, 1), c("OSC 3", PG_OSC, 2, 1), c("MIX", PG_MIX, 0, 1)] },
    Section { name: "KERNEL", chips: &[c("OSC 1", PG_KERN, 0, NK), c("OSC 2", PG_KERN, NK, NK), c("OSC 3", PG_KERN, 2 * NK, NK)] },
    Section { name: "FILTER", chips: &[c("FILTER 1", PG_FILT, 0, 1), c("FILTER 2", PG_FILT, 1, 1), c("FORMER", PG_FILT, 2, 1)] },
    Section { name: "ENV", chips: &[c("ENV 1", PG_ENV, 0, 1), c("ENV 2", PG_ENV, 1, 1), c("ENV 3", PG_ENV, 2, 1), c("ENV 4", PG_ENV, 3, 1), c("ENV 5", PG_ENV, 4, 1), c("ENV 6", PG_ENV, 5, 1)] },
    Section {
        name: "MOD",
        chips: &[c("LFO 1", PG_LFO, 0, 1), c("LFO 2", PG_LFO, 1, 1), c("LFO 3", PG_LFO, 2, 1), c("LFO 4", PG_LFO, 3, 1), c("LFO 5", PG_LFO, 4, 1), c("LFO 6", PG_LFO, 5, 1), c("KOMPLEX", PG_KOM, 0, 1), c("MATRIX", PG_MATRIX, 0, (NSLOT + 2) / 3)],
    },
    Section { name: "FX", chips: &[c("FX 1", PG_FX, 0, 1), c("FX 2", PG_FX, 1, 1), c("FX 3", PG_FX, 2, 1), c("FX 4", PG_FX, 3, 1), c("FX 5", PG_FX, 4, 1)] },
    Section { name: "ARP", chips: &[c("ARP", PG_ARP, 0, 1), c("STEPS", PG_STEPS, 0, arp::STEPS)] },
    Section { name: "MASTER", chips: &[c("MACROS", PG_MACRO, 0, 1), c("VOICE", PG_VOICE, 0, 1)] },
];

/// Drops the unit prefix a chip already says ("F1 Cutoff" under FILTER 1 reads "Cutoff"); a matrix slot keeps its number.
fn short(page: usize, name: &str) -> String {
    if page == PG_MATRIX {
        return name.to_string();
    }
    let rest = if let Some(r) = name.strip_prefix("Former ") {
        r
    } else if let Some((tok, r)) = name.split_once('.').filter(|(t, _)| t.len() <= 3 && t.starts_with('K')) {
        let _ = tok;
        r
    } else if let Some((tok, r)) = name.split_once(' ').filter(|(t, r)| !r.is_empty() && t.len() <= 4 && (t.chars().any(|c| c.is_ascii_digit()) || *t == "Kom")) {
        let _ = tok;
        r
    } else {
        name
    };
    let mut s = rest.to_string();
    if let Some(f) = s.get(0..1) {
        s.replace_range(0..1, &f.to_uppercase());
    }
    s
}

#[derive(Default)]
pub struct Touch {
    down: bool,
    consumed: bool,
    drag: Option<Drag>,
    taps: crate::defaults::DoubleTap,
    /// The chip each section was last on, so a tab returns to where you were.
    pub last_chip: [usize; 8],
}

struct Drag {
    slot: usize,
    id: usize,
    v0: f32,
    x0: f32,
    y0: f32,
    moved: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zone {
    Prev,
    Next,
    Fav,
    Name,
    Tab(usize),
    Layer,
    Chip(usize),
    PagerPrev,
    PagerNext,
    Dial(usize),
    Pads,
    Menu,
    None,
}

fn inside(x: f32, y: f32, x0: f32, y0: f32, w: f32, h: f32) -> bool {
    x >= x0 && x < x0 + w && y >= y0 && y < y0 + h
}

/// Where each chip of `n` sits: pitch and width (the pager takes the right end of the row when `pager`).
pub fn chip_pitch(n: usize, pager: bool) -> f32 {
    let room = if pager { PAGER_X - 4.0 } else { CANVAS_W };
    (room / n.max(1) as f32).min(120.0)
}

/// The canvas position (x, y, w, h) of dial `slot`.
pub fn dial_rect(slot: usize) -> (f32, f32, f32, f32) {
    ((slot % 4) as f32 * DIAL_PITCH_X, DIAL_Y + (slot / 4) as f32 * DIAL_PITCH_Y, DIAL_W, DIAL_H)
}

impl TesseraApp {
    pub fn section_of(&self) -> usize {
        SECTIONS.iter().position(|s| s.chips.iter().any(|c| c.page == self.page)).unwrap_or(0)
    }

    pub fn chip_of(&self) -> usize {
        SECTIONS[self.section_of()].chips.iter().position(|c| c.page == self.page && self.unit >= c.u0 && self.unit < c.u0 + c.n).unwrap_or(0)
    }

    /// Every (unit, bank) the chip steps through, in order.
    pub fn views(&self, chip: &Chip) -> Vec<(usize, usize)> {
        let mut v = Vec::new();
        for u in chip.u0..chip.u0 + chip.n {
            let banks = self.plist_at(chip.page, u, self.layer).len().div_ceil(WINDOW).max(1);
            for b in 0..banks {
                v.push((u, b));
            }
        }
        v
    }

    fn pager_text(&self, chip: &Chip, views: &[(usize, usize)]) -> String {
        let at = views.iter().position(|&(u, b)| u == self.unit && b == self.bank).unwrap_or(0);
        let (u, b) = views[at];
        let banks = views.iter().filter(|&&(x, _)| x == u).count();
        let unit = match chip.page {
            PG_KERN => format!("K{}", u % NK + 1),
            PG_MATRIX => format!("M{}-{}", u * 3 + 1, ((u + 1) * 3).min(NSLOT)),
            PG_STEPS => format!("STEP {}", u + 1),
            _ => "PAGE".to_string(),
        };
        if banks > 1 && chip.n > 1 {
            format!("{unit} {}/{banks}", b + 1)
        } else if banks > 1 {
            format!("{}/{banks}", b + 1)
        } else {
            unit
        }
    }

    /// Opens a chip of a section (its first view).
    pub fn go_chip(&mut self, sec: usize, ci: usize) {
        let s = &SECTIONS[sec.min(SECTIONS.len() - 1)];
        let ci = ci.min(s.chips.len() - 1);
        let ch = s.chips[ci];
        let same_chip = self.section_of() == sec && self.chip_of() == ci;
        self.page = ch.page;
        if !same_chip {
            self.unit = ch.u0;
            self.bank = 0;
        }
        self.touch.last_chip[sec.min(7)] = ci;
        self.clamp_nav();
    }

    pub fn go_section(&mut self, sec: usize) {
        let ci = self.touch.last_chip[sec.min(7)].min(SECTIONS[sec.min(7)].chips.len() - 1);
        self.go_chip(sec, ci);
    }

    pub fn step_view(&mut self, d: i32) {
        let ch = SECTIONS[self.section_of()].chips[self.chip_of()];
        let views = self.views(&ch);
        if views.len() < 2 {
            return;
        }
        let at = views.iter().position(|&(u, b)| u == self.unit && b == self.bank).unwrap_or(0) as i32;
        let (u, b) = views[(at + d.signum()).rem_euclid(views.len() as i32) as usize];
        self.unit = u;
        self.bank = b;
    }

    pub fn zone_at(&self, x: f32, y: f32) -> Zone {
        let ch = SECTIONS[self.section_of()].chips[self.chip_of()];
        let sec = &SECTIONS[self.section_of()];
        let views = self.views(&ch);
        let pager = views.len() > 1;
        if inside(x, y, PREV.0, 0.0, PREV.1, PATCH_H) {
            return Zone::Prev;
        }
        if inside(x, y, NAME.0, 0.0, NAME.1, PATCH_H) {
            return Zone::Name;
        }
        if inside(x, y, NEXT.0, 0.0, NEXT.1, PATCH_H) {
            return Zone::Next;
        }
        if inside(x, y, FAV.0, 0.0, FAV.1, PATCH_H) {
            return Zone::Fav;
        }
        if inside(x, y, 0.0, STRIP_Y, LAYER_X - 4.0, STRIP_H) {
            let t = (x / TAB_PITCH) as usize;
            if t < SECTIONS.len() && x - t as f32 * TAB_PITCH < TAB_W {
                return Zone::Tab(t);
            }
        }
        if inside(x, y, LAYER_X, STRIP_Y, LAYER_W, STRIP_H) {
            return Zone::Layer;
        }
        if inside(x, y, 0.0, CHIP_Y, CANVAS_W, CHIP_H) {
            if pager && x >= PAGER_X {
                if x < PAGER_X + PAGER_ARROW {
                    return Zone::PagerPrev;
                }
                if x >= PAGER_X + PAGER_W - PAGER_ARROW {
                    return Zone::PagerNext;
                }
                return Zone::None;
            }
            let pitch = chip_pitch(sec.chips.len(), pager);
            let i = (x / pitch) as usize;
            if i < sec.chips.len() && x - i as f32 * pitch < pitch - 4.0 {
                return Zone::Chip(i);
            }
            return Zone::None;
        }
        for slot in 0..WINDOW {
            let (dx, dy, dw, dh) = dial_rect(slot);
            if inside(x, y, dx, dy, dw, dh) {
                return Zone::Dial(slot);
            }
        }
        if inside(x, y, PADS.0, FOOT_Y, PADS.1, FOOT_H) {
            return Zone::Pads;
        }
        if inside(x, y, MENU.0, FOOT_Y, MENU.1, FOOT_H) {
            return Zone::Menu;
        }
        Zone::None
    }

    /// A finger on the panel (canvas units), or (-1, -1) for let go. The first point of a touch acts once; a touch that
    /// started on a dial then follows it (120 px sweeps the whole range, up or right raises it, as every dial does).
    pub fn pointer(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.release();
            return;
        }
        if !self.touch.down {
            self.touch.down = true;
            self.touch.consumed = false;
            self.press(x, y);
            return;
        }
        if let Some(d) = self.touch.drag.as_mut() {
            let dx = x - d.x0;
            let dy = d.y0 - y;
            if !d.moved && dx.abs().max(dy.abs()) < SLOP {
                return;
            }
            d.moved = true;
            let v = crate::touch_range::knob(d.v0, dx + dy);
            let (id, slot) = (d.id, d.slot);
            let _ = slot;
            self.set_id_norm(id, v);
        }
    }

    fn release(&mut self) {
        if let Some(d) = self.touch.drag.take() {
            if !d.moved {
                let now = std::time::Instant::now();
                let hit = self.touch.taps.tap(1000 + d.id as u64, d.x0, d.y0, now);
                if hit {
                    self.kit_reset(C_W + d.slot);
                }
            } else {
                self.touch.taps.clear();
            }
        }
        self.touch.down = false;
    }

    fn press(&mut self, x: f32, y: f32) {
        match self.zone_at(x, y) {
            Zone::Prev => self.step_preset(-1),
            Zone::Next => self.step_preset(1),
            Zone::Fav => self.toggle_fav(),
            Zone::Tab(t) => self.go_section(t),
            Zone::Layer => self.layer = 1 - self.layer,
            Zone::Chip(i) => {
                let s = self.section_of();
                self.go_chip(s, i);
            }
            Zone::PagerPrev => self.step_view(-1),
            Zone::PagerNext => self.step_view(1),
            Zone::Dial(slot) => {
                if let Some((id, _)) = self.window(slot) {
                    self.touch.drag = Some(Drag { slot, id, v0: self.p.get(id), x0: x, y0: y, moved: false });
                }
            }
            Zone::Pads => self.kit.next_layer(),
            Zone::Name | Zone::Menu | Zone::None => {}
        }
        self.clamp_nav();
    }

    /// The panel's data: the patch bar, the strip, the chips and the twelve dials.
    pub fn panel(&self) -> TesseraExtra {
        let peak = self.p.peak.get().clamp(0.0, 1.0);
        let db = if peak > 0.0001 { 20.0 * peak.log10() } else { -60.0 };
        let sec = self.section_of();
        let section = &SECTIONS[sec];
        let ci = self.chip_of();
        let ch = section.chips[ci];
        let views = self.views(&ch);
        let (p, n) = self.pos();
        let (cat, character) = match self.cur {
            Item::Factory(i) => (CATEGORIES[presets()[i].cat].to_string(), describe::of(i).0),
            Item::User(_) => ("User".to_string(), "yours".to_string()),
        };
        let lay = layout();
        let dials = (0..WINDOW)
            .map(|k| match self.window(k) {
                Some((id, name)) => TesseraDial {
                    label: short(self.page, &name),
                    value: self.id_text(id),
                    norm: self.p.get(id).clamp(0.0, 1.0),
                    default_norm: self.base.get(id).copied().unwrap_or(lay.specs[id].def).clamp(0.0, 1.0),
                    on: true,
                    stepped: self.steps_of(id) > 0,
                },
                None => TesseraDial::default(),
            })
            .collect();
        TesseraExtra {
            patch: self.item_name(self.cur),
            patch_sub: format!("{cat}  \u{b7}  {character}  \u{b7}  {}/{}", p + 1, n.max(1)),
            edited: self.edited(),
            fav: self.is_fav(),
            can_fav: matches!(self.cur, Item::Factory(_)),
            level: ((db + 48.0) / 48.0).clamp(0.0, 1.0),
            level_text: format!("{db:.1} dB"),
            tabs: SECTIONS.iter().map(|s| s.name.to_string()).collect(),
            tab: sec as i32,
            layer: self.layer as i32,
            layer_text: format!("LAYER {}", ["A", "B"][self.layer]),
            chips: section.chips.iter().map(|c| c.label.to_string()).collect(),
            chip: ci as i32,
            pager: if views.len() > 1 { self.pager_text(&ch, &views) } else { String::new() },
            dials,
            pads: format!("PADS: {}", self.kit.layer_label()),
            hint: if self.status.is_empty() { format!("{} \u{b7} {}  \u{2014}  drag a dial 120 px for its whole range, tap twice to reset", section.name, ch.label) } else { self.status.clone() },
            voices: format!("{} VOICES", self.p.voices.load(Ordering::Relaxed)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> TesseraApp {
        TesseraApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()))
    }

    /// A tap at the middle of a zone, the way the panel reports it: down, then up.
    fn tap(a: &mut TesseraApp, x: f32, y: f32) {
        a.pointer(x, y);
        a.pointer(-1.0, -1.0);
    }
    fn tab_xy(t: usize) -> (f32, f32) {
        (t as f32 * TAB_PITCH + TAB_W / 2.0, STRIP_Y + STRIP_H / 2.0)
    }
    fn chip_xy(a: &TesseraApp, i: usize) -> (f32, f32) {
        let ch = SECTIONS[a.section_of()].chips[a.chip_of()];
        let pager = a.views(&ch).len() > 1;
        let pitch = chip_pitch(SECTIONS[a.section_of()].chips.len(), pager);
        (i as f32 * pitch + (pitch - 4.0) / 2.0, CHIP_Y + CHIP_H / 2.0)
    }

    /// Every control the old Page / Unit / Bank dials could reach, as a set of stored ids, for both layers.
    fn old_reach(a: &mut TesseraApp) -> std::collections::BTreeSet<usize> {
        let mut out = std::collections::BTreeSet::new();
        for l in 0..2 {
            for page in 0..PAGES {
                for u in 0..units_of(page) {
                    for (id, _) in a.plist_at(page, u, l) {
                        out.insert(id);
                    }
                }
            }
        }
        out
    }

    #[test]
    fn every_control_the_old_menu_reached_is_on_a_chip_and_nothing_else_moved() {
        let mut a = app();
        let old = old_reach(&mut a);
        let mut new = std::collections::BTreeSet::new();
        for l in 0..2 {
            for s in SECTIONS.iter() {
                for ch in s.chips {
                    a.layer = l;
                    for (u, b) in a.views(ch) {
                        for (id, _) in a.plist_at(ch.page, u, l).into_iter().skip(b * WINDOW).take(WINDOW) {
                            new.insert(id);
                        }
                    }
                }
            }
        }
        assert_eq!(old, new, "the strip reaches exactly the controls the Page / Unit / Bank dials did");
        assert!(old.len() > 1000, "{} controls", old.len());
        // every page belongs to exactly one section
        for page in 0..PAGES {
            let n = SECTIONS.iter().filter(|s| s.chips.iter().any(|c| c.page == page)).count();
            assert_eq!(n, 1, "page {page}");
        }
        // every unit of every page is on a chip
        for page in 0..PAGES {
            for u in 0..units_of(page) {
                assert!(SECTIONS.iter().flat_map(|s| s.chips.iter()).any(|c| c.page == page && u >= c.u0 && u < c.u0 + c.n), "page {page} unit {u}");
            }
        }
    }

    #[test]
    fn a_section_then_a_chip_is_all_it_takes_to_put_any_unit_on_the_screen() {
        let mut a = app();
        for (t, s) in SECTIONS.iter().enumerate() {
            for (i, ch) in s.chips.iter().enumerate() {
                // from anywhere: start on a different section so the taps have to do the work
                a.go_section((t + 3) % SECTIONS.len());
                let (x, y) = tab_xy(t);
                tap(&mut a, x, y);
                assert_eq!(a.section_of(), t, "tab {t}");
                let (x, y) = chip_xy(&a, i);
                tap(&mut a, x, y);
                assert_eq!((a.page, a.unit, a.bank), (ch.page, ch.u0, 0), "{} / {}", s.name, ch.label);
                assert_eq!(a.panel().dials.len(), WINDOW);
            }
        }
    }

    #[test]
    fn the_pager_steps_through_every_view_of_a_chip_and_wraps() {
        let mut a = app();
        a.go_chip(1, 0); // KERNEL, OSC 1: six kernels of sixteen controls, two views each
        let ch = SECTIONS[1].chips[0];
        let views = a.views(&ch);
        assert_eq!(views.len(), NK * 2);
        let mut seen = Vec::new();
        for _ in 0..views.len() {
            seen.push((a.unit, a.bank));
            tap(&mut a, PAGER_X + PAGER_W - PAGER_ARROW / 2.0, CHIP_Y + CHIP_H / 2.0);
        }
        assert_eq!(seen, views, "the next arrow walks the views in order");
        assert_eq!((a.unit, a.bank), views[0], "and wraps");
        tap(&mut a, PAGER_X + PAGER_ARROW / 2.0, CHIP_Y + CHIP_H / 2.0);
        assert_eq!((a.unit, a.bank), *views.last().unwrap(), "the previous arrow wraps the other way");
    }

    #[test]
    fn the_twelve_dials_keep_their_places_on_every_view() {
        let mut a = app();
        for (t, s) in SECTIONS.iter().enumerate() {
            for (i, ch) in s.chips.iter().enumerate() {
                a.go_chip(t, i);
                for (u, b) in a.views(ch) {
                    a.unit = u;
                    a.bank = b;
                    let p = a.panel();
                    assert_eq!(p.dials.len(), WINDOW);
                    assert_eq!(p.tabs.len(), SECTIONS.len());
                    assert_eq!(p.chips.len(), s.chips.len());
                    assert_eq!(p.tab, t as i32);
                    assert_eq!(p.chip, i as i32);
                    // a dial that is on has a label and a value; the empty ones are the trailing slots only
                    let on: Vec<bool> = p.dials.iter().map(|d| d.on).collect();
                    assert!(on.windows(2).all(|w| w[0] || !w[1]), "{} / {}: empty slots come last", s.name, ch.label);
                    assert!(p.dials.iter().filter(|d| d.on).all(|d| !d.label.is_empty() && !d.value.is_empty()));
                }
            }
        }
    }

    #[test]
    fn a_zone_is_at_least_36_units_in_both_directions() {
        for (name, w, h) in [("prev", PREV.1, PATCH_H), ("name", NAME.1, PATCH_H), ("next", NEXT.1, PATCH_H), ("fav", FAV.1, PATCH_H), ("tab", TAB_W, STRIP_H), ("layer", LAYER_W, STRIP_H), ("chip", chip_pitch(8, true) - 4.0, CHIP_H), ("pager arrow", PAGER_ARROW, CHIP_H), ("dial", DIAL_W, DIAL_H), ("pads", PADS.1, FOOT_H), ("menu", MENU.1, FOOT_H)] {
            assert!(w >= 36.0 && h >= 36.0, "{name}: {w} x {h}");
        }
        let mut a = app();
        a.go_chip(4, 7); // MOD / MATRIX: eight chips and a pager
        for slot in 0..WINDOW {
            let (x, y, w, h) = dial_rect(slot);
            assert_eq!(a.zone_at(x + w / 2.0, y + h / 2.0), Zone::Dial(slot));
        }
        assert!(DIAL_Y + 2.0 * DIAL_PITCH_Y + DIAL_H <= FOOT_Y && FOOT_Y + FOOT_H <= CANVAS_H);
    }

    #[test]
    fn dragging_a_dial_120_units_sweeps_its_whole_range_and_two_taps_reset_it() {
        let mut a = app();
        a.go_chip(0, 0); // OSC 1: slot 1 is Level, a plain continuous control
        let (id, name) = a.window(1).unwrap();
        assert_eq!(name, "Level");
        a.set_id_norm(id, 0.2);
        let base = a.base.clone();
        let (x, y, w, h) = dial_rect(1);
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        a.pointer(cx, cy);
        a.pointer(cx, cy - 60.0);
        assert!((a.p.get(id) - 0.7).abs() < 0.02, "60 up is half the range: {}", a.p.get(id));
        a.pointer(cx + 60.0, cy - 60.0);
        assert!((a.p.get(id) - 1.0).abs() < 0.02, "right counts the same as up: {}", a.p.get(id));
        a.pointer(cx, cy + 200.0);
        assert!(a.p.get(id) < 0.01, "and it stops at the ends: {}", a.p.get(id));
        a.pointer(-1.0, -1.0);
        // two quick taps put it back to the program's value
        tap(&mut a, cx, cy);
        assert!(a.p.get(id) < 0.01, "one tap changes nothing");
        tap(&mut a, cx, cy);
        assert!((a.p.get(id) - base[id]).abs() < 1e-6, "two taps reset it: {} vs {}", a.p.get(id), base[id]);
    }

    #[test]
    fn a_stepped_dial_sweeps_all_its_choices_over_one_drag() {
        let mut a = app();
        a.go_chip(0, 0);
        let (id, name) = a.window(0).unwrap();
        assert_eq!(name, "Model");
        let steps = a.steps_of(id);
        assert!(steps >= 4);
        let (x, y, w, h) = dial_rect(0);
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        a.set_id_norm(id, 0.0);
        a.pointer(cx, cy);
        a.pointer(cx, cy - 130.0);
        a.pointer(-1.0, -1.0);
        assert_eq!(a.p.get(id), 1.0, "the last choice");
    }

    #[test]
    fn the_patch_bar_steps_programs_and_the_star_keeps_a_favourite() {
        let mut a = app();
        a.load_item(Item::Factory(10));
        tap(&mut a, PREV.0 + 20.0, 20.0);
        assert_eq!(a.cur, Item::Factory(9));
        tap(&mut a, NEXT.0 + 20.0, 20.0);
        tap(&mut a, NEXT.0 + 20.0, 20.0);
        assert_eq!(a.cur, Item::Factory(11));
        assert!(!a.is_fav());
        tap(&mut a, FAV.0 + 20.0, 20.0);
        assert!(a.is_fav() && a.panel().fav);
        tap(&mut a, FAV.0 + 20.0, 20.0);
        assert!(!a.is_fav());
        let p = a.panel();
        assert!(p.patch_sub.contains(&a.item_name(a.cur)) || p.patch == a.item_name(a.cur));
        assert!(!p.patch_sub.is_empty());
    }

    #[test]
    fn the_layer_chip_flips_the_layer_the_pages_edit_and_each_tab_remembers_its_chip() {
        let mut a = app();
        a.go_chip(3, 4); // ENV 5
        a.go_section(0);
        a.go_section(3);
        assert_eq!(a.chip_of(), 4, "the tab returns to where it was");
        assert_eq!(a.layer, 0);
        tap(&mut a, LAYER_X + 20.0, STRIP_Y + 10.0);
        assert_eq!(a.layer, 1);
        assert!(a.window(0).map(|(id, _)| a.layer_of(id)) == Some(1));
        assert_eq!(a.panel().layer, 1);
    }

    #[test]
    fn the_panel_and_the_knob_menu_are_one_state() {
        let mut a = app();
        // the Page / Unit / Bank dials move the strip, and the strip moves them
        a.do_edit(C_PAGE, 1);
        assert_eq!(a.section_of(), SECTIONS.iter().position(|s| s.chips.iter().any(|c| c.page == a.page)).unwrap());
        a.go_chip(5, 2); // FX 3
        assert_eq!((a.page, a.unit), (PG_FX, 2));
        assert_eq!(a.value(C_PAGE), "Effects");
        assert_eq!(a.value(C_UNIT), "3/5");
    }
}
