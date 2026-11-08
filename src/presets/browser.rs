//! The preset sheet's list model: category chips, a letter filter, favourites, paging. Pure data, no UI.
use super::{store, Entry};

pub const PER_PAGE: usize = 7;
/// Category chips visible at once between the two arrows.
/// Chips on screen at once: with the three fixed ones (ALL, FAV, RECENT) a 23-category app shows its first five categories
/// without touching the arrows, and the arrows page by `CHIPS - 1`.
pub const CHIPS: usize = 8;
pub const ALL: usize = 0;
pub const FAVS: usize = 1;
pub const RECENT: usize = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub idx: usize,
    pub name: String,
    pub category: String,
    pub fav: bool,
    pub current: bool,
    pub user: bool,
    pub selected: bool,
}

pub struct Browser {
    entries: Vec<Entry>,
    favs: Vec<bool>,
    current: Option<usize>,
    recents: Vec<String>,
    chips: Vec<String>,
    pub chip: usize,
    pub letter: Option<char>,
    filtered: Vec<usize>,
    pub sel: usize,
}

fn first_letter(name: &str) -> Option<char> {
    name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_ascii_uppercase())
}

impl Browser {
    pub fn new(entries: Vec<Entry>, categories: Vec<String>, favs: Vec<bool>, current: Option<usize>, recents: Vec<String>) -> Self {
        let mut chips = vec!["ALL".to_string(), "FAV".to_string(), "RECENT".to_string()];
        for c in categories {
            if entries.iter().any(|e| e.category == c) && !chips.contains(&c) {
                chips.push(c);
            }
        }
        let mut b = Self { entries, favs, current, recents, chips, chip: ALL, letter: None, filtered: Vec::new(), sel: 0 };
        b.rebuild();
        b
    }

    fn matches_chip(&self, i: usize) -> bool {
        match self.chip {
            ALL => true,
            FAVS => self.favs.get(i).copied().unwrap_or(false),
            RECENT => self.recents.contains(&store::key(&self.entries[i].category, &self.entries[i].name)),
            c => self.entries[i].category == self.chips[c],
        }
    }

    /// Indices after the chip and letter filters, in list order (RECENT in recency order).
    fn rebuild(&mut self) {
        let keep = self.filtered.get(self.sel).copied().or(self.current);
        let mut v: Vec<usize> = (0..self.entries.len()).filter(|&i| self.matches_chip(i)).collect();
        if self.chip == RECENT {
            v.sort_by_key(|&i| self.recents.iter().position(|k| *k == store::key(&self.entries[i].category, &self.entries[i].name)).unwrap_or(usize::MAX));
        }
        if let Some(l) = self.letter {
            v.retain(|&i| first_letter(&self.entries[i].name) == Some(l));
        }
        self.filtered = v;
        self.sel = keep.and_then(|k| self.filtered.iter().position(|&i| i == k)).unwrap_or(0);
    }

    pub fn len(&self) -> usize {
        self.filtered.len()
    }
    pub fn chips(&self) -> &[String] {
        &self.chips
    }
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
    pub fn selected_entry(&self) -> Option<usize> {
        self.filtered.get(self.sel).copied()
    }
    pub fn set_current(&mut self, c: Option<usize>) {
        self.current = c;
    }
    pub fn current(&self) -> Option<usize> {
        self.current
    }

    /// The chips shown now: a window of `CHIPS` around the chosen one, its first index, and the chosen one's place in it.
    pub fn chip_window(&self) -> (Vec<String>, usize, usize) {
        let n = self.chips.len();
        let w = CHIPS.min(n);
        let first = self.chip.saturating_sub(w / 2).min(n - w);
        (self.chips[first..first + w].to_vec(), first, self.chip - first)
    }
    pub fn set_chip(&mut self, c: usize) {
        if c < self.chips.len() && c != self.chip {
            self.chip = c;
            self.letter = None;
            self.sel = 0;
            self.filtered.clear();
            self.rebuild();
        }
    }
    /// The arrow buttons: the next (or previous) `CHIPS` chips, so any of 26 categories is a couple of taps away. The
    /// chosen chip lands on the first of the new window, and a window never runs past either end.
    pub fn page_chip(&mut self, d: i32) {
        let n = self.chips.len() as i32;
        if n <= CHIPS as i32 {
            return self.step_chip(d);
        }
        let jump = CHIPS as i32;
        let next = self.chip as i32 + d.signum() * jump;
        let target = if next >= n { if self.chip as i32 == n - 1 { 0 } else { n - 1 } } else if next < 0 { if self.chip == 0 { n - 1 } else { 0 } } else { next };
        self.set_chip(target as usize);
    }
    pub fn step_chip(&mut self, d: i32) {
        let n = self.chips.len() as i32;
        self.set_chip((self.chip as i32 + d.signum()).rem_euclid(n) as usize);
    }

    /// Letters that start at least one name in the chip's set, in order.
    pub fn letters(&self) -> Vec<char> {
        let mut v: Vec<char> = (0..self.entries.len()).filter(|&i| self.matches_chip(i)).filter_map(|i| first_letter(&self.entries[i].name)).collect();
        v.sort();
        v.dedup();
        v
    }
    /// ANY, then each available letter; wraps.
    pub fn step_letter(&mut self, d: i32) {
        let letters = self.letters();
        let at = self.letter.and_then(|l| letters.iter().position(|&x| x == l)).map(|p| p as i32 + 1).unwrap_or(0);
        let n = letters.len() as i32 + 1;
        let next = (at + d.signum()).rem_euclid(n);
        self.letter = if next == 0 { None } else { Some(letters[next as usize - 1]) };
        self.filtered.clear();
        self.sel = 0;
        self.rebuild();
    }
    pub fn letter_text(&self) -> String {
        self.letter.map_or("ANY".into(), |c| c.to_string())
    }

    pub fn step(&mut self, d: i32) {
        let n = self.filtered.len() as i32;
        if n > 0 {
            self.sel = (self.sel as i32 + d).rem_euclid(n) as usize;
        }
    }
    pub fn step_page(&mut self, d: i32) {
        let pages = self.pages() as i32;
        if pages > 0 {
            let p = (self.page() as i32 + d.signum()).rem_euclid(pages) as usize;
            self.sel = (p * PER_PAGE).min(self.filtered.len().saturating_sub(1));
        }
    }
    pub fn pages(&self) -> usize {
        (self.filtered.len() + PER_PAGE - 1) / PER_PAGE
    }
    /// 0-based page of the selection.
    pub fn page(&self) -> usize {
        self.sel / PER_PAGE
    }
    pub fn page_text(&self) -> String {
        if self.filtered.is_empty() {
            "0/0".into()
        } else {
            format!("{}/{}", self.page() + 1, self.pages())
        }
    }

    pub fn rows(&self) -> Vec<Row> {
        let start = self.page() * PER_PAGE;
        self.filtered
            .iter()
            .enumerate()
            .skip(start)
            .take(PER_PAGE)
            .map(|(pos, &i)| Row {
                idx: i,
                name: self.entries[i].name.clone(),
                category: self.entries[i].category.clone(),
                fav: self.favs.get(i).copied().unwrap_or(false),
                current: self.current == Some(i),
                user: self.entries[i].user,
                selected: pos == self.sel,
            })
            .collect()
    }
    /// A tap on visible row `r`: selects it and returns the entry.
    pub fn select_row(&mut self, r: usize) -> Option<usize> {
        let pos = self.page() * PER_PAGE + r;
        if r < PER_PAGE && pos < self.filtered.len() {
            self.sel = pos;
            return self.selected_entry();
        }
        None
    }
    pub fn set_fav(&mut self, idx: usize, on: bool) {
        if let Some(f) = self.favs.get_mut(idx) {
            *f = on;
        }
        if self.chip == FAVS {
            self.rebuild();
        }
    }
    /// After a save: the list has one more entry; go to it.
    pub fn replace(&mut self, entries: Vec<Entry>, categories: Vec<String>, favs: Vec<bool>, current: Option<usize>) {
        let chip_name = self.chips.get(self.chip).cloned();
        let letter = self.letter;
        *self = Self::new(entries, categories, favs, current, std::mem::take(&mut self.recents));
        if let Some(c) = chip_name.and_then(|n| self.chips.iter().position(|x| *x == n)) {
            self.chip = c;
        }
        self.letter = letter;
        self.filtered.clear();
        self.sel = 0;
        self.rebuild();
        if let Some(c) = current {
            if let Some(p) = self.filtered.iter().position(|&i| i == c) {
                self.sel = p;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn e(n: &str, c: &str) -> Entry {
        Entry { name: n.into(), category: c.into(), character: "x".into(), purpose: "a purpose line".into(), user: false }
    }
    fn demo() -> Browser {
        let entries: Vec<Entry> = (0..30).map(|i| e(&format!("{}{i}", if i % 2 == 0 { "Alpha" } else { "Bravo" }), if i < 20 { "Bass" } else { "Pad" })).collect();
        Browser::new(entries, vec!["Bass".into(), "Pad".into(), "Empty".into()], vec![false; 30], Some(3), vec![])
    }
    #[test]
    fn empty_categories_get_no_chip_and_chips_start_with_all_fav_recent() {
        let b = demo();
        assert_eq!(b.chips(), &["ALL", "FAV", "RECENT", "Bass", "Pad"]);
        assert_eq!(b.len(), 30);
        assert_eq!(b.selected_entry(), Some(3), "the loaded preset is selected when the sheet opens");
    }
    #[test]
    fn pages_hold_seven_and_wrap() {
        let mut b = demo();
        assert_eq!(b.pages(), 5);
        assert_eq!(b.rows().len(), PER_PAGE);
        b.step_page(1);
        assert_eq!(b.page(), 1);
        for _ in 0..4 {
            b.step_page(1);
        }
        assert_eq!(b.page(), 0, "after the last page comes the first");
        b.step(-1);
        assert_eq!(b.selected_entry(), Some(29));
        assert_eq!(b.rows().len(), 2, "the last page holds the remainder");
    }
    #[test]
    fn category_chip_and_letter_filter_combine() {
        let mut b = demo();
        b.set_chip(3);
        assert_eq!(b.len(), 20);
        b.step_letter(1);
        assert_eq!(b.letter_text(), "A");
        assert_eq!(b.len(), 10);
        b.step_letter(1);
        assert_eq!(b.letter_text(), "B");
        b.step_letter(1);
        assert_eq!(b.letter_text(), "ANY");
        b.set_chip(4);
        assert_eq!(b.letter, None, "a new category clears the letter");
    }
    #[test]
    fn favourites_chip_follows_the_stars() {
        let mut b = demo();
        b.set_chip(FAVS);
        assert_eq!(b.len(), 0);
        b.set_chip(ALL);
        b.set_fav(5, true);
        b.set_chip(FAVS);
        assert_eq!(b.len(), 1);
        assert_eq!(b.selected_entry(), Some(5));
    }
    #[test]
    fn chip_window_keeps_the_chosen_chip_visible() {
        let entries: Vec<Entry> = (0..12).map(|i| e(&format!("P{i}"), &format!("C{i}"))).collect();
        let cats: Vec<String> = (0..12).map(|i| format!("C{i}")).collect();
        let mut b = Browser::new(entries, cats, vec![false; 12], None, vec![]);
        for c in 0..b.chips().len() {
            b.set_chip(c);
            let (w, first, at) = b.chip_window();
            assert_eq!(w.len(), CHIPS);
            assert_eq!(w[at], b.chips()[c]);
            assert_eq!(first + at, c);
        }
    }
    #[test]
    fn the_chip_arrows_page_a_window_at_a_time_and_wrap() {
        let entries: Vec<Entry> = (0..30).map(|i| e(&format!("P{i}"), &format!("C{i}"))).collect();
        let cats: Vec<String> = (0..30).map(|i| format!("C{i}")).collect();
        let mut b = Browser::new(entries, cats, vec![false; 30], None, vec![]);
        let n = b.chips().len();
        let mut seen = vec![false; n];
        let mut taps = 0;
        while !seen.iter().all(|&x| x) && taps < 20 {
            let (w, first, _) = b.chip_window();
            for k in 0..w.len() { seen[first + k] = true; }
            b.page_chip(1);
            taps += 1;
        }
        assert!(seen.iter().all(|&x| x), "every chip comes into view");
        assert!(taps <= n / (CHIPS - 1) + 2, "{taps} arrow taps to see {n} chips");
        b.set_chip(0);
        b.page_chip(-1);
        assert_eq!(b.chip, n - 1, "back from the first chip wraps to the last");
    }
    #[test]
    fn tapping_a_row_selects_it() {
        let mut b = demo();
        b.step_page(1);
        assert_eq!(b.select_row(2), Some(9));
        assert_eq!(b.select_row(20), None);
    }
}
