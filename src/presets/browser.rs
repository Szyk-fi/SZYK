//! The preset sheet's list model: category chips, a letter filter, favourites, the player's own entries, paging. Pure
//! data, no UI.
//!
//! The chip row is `ALL  MINE  FAV  RECENT` (always on screen) followed by a window of `CAT_SLOTS` category chips that the
//! arrows page through. MINE is the player's own entries from any category, newest saved first, so they are one tap away
//! however many categories an app has.
use super::{store, Entry};

/// Rows on a page. The sheet's rows are 48 px high (the touch minimum), so five fit above the buttons.
pub const PER_PAGE: usize = 5;
pub const ALL: usize = 0;
pub const MINE: usize = 1;
pub const FAVS: usize = 2;
pub const RECENT: usize = 3;
/// Chips that never scroll away: ALL, MINE, FAV, RECENT.
pub const FIXED: usize = 4;
/// Category chips on screen at once; the two arrows move to the next (or previous) four.
pub const CAT_SLOTS: usize = 4;
/// Chips on screen at once, fixed and category.
pub const CHIPS: usize = FIXED + CAT_SLOTS;

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub idx: usize,
    pub name: String,
    pub category: String,
    pub fav: bool,
    pub current: bool,
    pub user: bool,
    pub selected: bool,
    /// Why this entry cannot be loaded; it is drawn greyed with this text.
    pub broken: Option<String>,
}

pub struct Browser {
    entries: Vec<Entry>,
    favs: Vec<bool>,
    problems: Vec<Option<String>>,
    current: Option<usize>,
    recents: Vec<String>,
    chips: Vec<String>,
    pub chip: usize,
    /// First category chip on screen (an index into `chips`, at least `FIXED`).
    cat_first: usize,
    pub letter: Option<char>,
    filtered: Vec<usize>,
    pub sel: usize,
    noun: String,
}

fn first_letter(name: &str) -> Option<char> {
    name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_ascii_uppercase())
}

impl Browser {
    /// The sheet opens on MINE when the loaded entry is one of the player's own (they come back to what they were
    /// working on), else on ALL.
    pub fn new(entries: Vec<Entry>, categories: Vec<String>, favs: Vec<bool>, current: Option<usize>, recents: Vec<String>) -> Self {
        let mut chips = vec!["ALL".to_string(), "MINE".to_string(), "FAV".to_string(), "RECENT".to_string()];
        for c in categories {
            if entries.iter().any(|e| e.category == c) && !chips.contains(&c) {
                chips.push(c);
            }
        }
        let problems = vec![None; entries.len()];
        let mut b = Self { entries, favs, problems, current, recents, chips, chip: ALL, cat_first: FIXED, letter: None, filtered: Vec::new(), sel: 0, noun: "presets".into() };
        if current.and_then(|c| b.entries.get(c)).is_some_and(|e| e.user) {
            b.chip = MINE;
        }
        b.rebuild();
        b
    }

    fn matches_chip(&self, i: usize) -> bool {
        match self.chip {
            ALL => true,
            MINE => self.entries[i].user,
            FAVS => self.favs.get(i).copied().unwrap_or(false),
            RECENT => self.recents.contains(&store::key(&self.entries[i].category, &self.entries[i].name)),
            c => self.entries[i].category == self.chips[c],
        }
    }

    /// Indices after the chip and letter filters, in list order (RECENT in recency order, MINE newest saved first).
    fn rebuild(&mut self) {
        let keep = self.filtered.get(self.sel).copied().or(self.current);
        let mut v: Vec<usize> = (0..self.entries.len()).filter(|&i| self.matches_chip(i)).collect();
        if self.chip == RECENT {
            v.sort_by_key(|&i| self.recents.iter().position(|k| *k == store::key(&self.entries[i].category, &self.entries[i].name)).unwrap_or(usize::MAX));
        } else if self.chip == MINE {
            v.reverse();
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
    /// What the entries are called in the plural ("boards"); used by the count line.
    pub fn set_noun(&mut self, noun: &str) {
        self.noun = noun.to_string();
    }
    /// Why each entry cannot be loaded (parallel to `entries`).
    pub fn set_problems(&mut self, p: Vec<Option<String>>) {
        self.problems = p;
        self.problems.resize(self.entries.len(), None);
    }
    pub fn problem(&self, idx: usize) -> Option<&str> {
        self.problems.get(idx).and_then(|p| p.as_deref())
    }
    /// How many of the entries are the player's own.
    pub fn mine_count(&self) -> usize {
        self.entries.iter().filter(|e| e.user).count()
    }
    /// "3 boards", "1 board", "no boards": the count of what the chosen chip lists.
    pub fn count_text(&self) -> String {
        let n = self.filtered.len();
        let noun = if n == 1 { self.noun.strip_suffix('s').unwrap_or(&self.noun).to_string() } else { self.noun.clone() };
        if n == 0 { format!("no {noun}") } else { format!("{n} {noun}") }
    }
    /// The line shown when the chosen chip lists nothing.
    pub fn empty_text(&self) -> String {
        match self.chip {
            MINE => "Nothing saved yet \u{2014} press SAVE".into(),
            FAVS => "No favourites yet. Tap the + beside an entry".into(),
            RECENT => "Nothing loaded yet in this sheet".into(),
            _ => "Nothing here. Pick another category, or press SAVE".into(),
        }
    }
    /// The category being browsed, when the chosen chip is a real category (not ALL, MINE, FAV or RECENT).
    pub fn category_chip(&self) -> Option<&str> {
        (self.chip >= FIXED).then(|| self.chips[self.chip].as_str())
    }
    pub fn selected_is_user(&self) -> bool {
        self.selected_entry().and_then(|i| self.entries.get(i)).is_some_and(|e| e.user)
    }

    /// First category chip on screen for a chosen chip: whole windows of `CAT_SLOTS`, the last one never running off the end.
    fn window_for(&self, chip: usize) -> usize {
        let n = self.chips.len();
        if n <= CHIPS {
            return FIXED;
        }
        let first = FIXED + (chip.saturating_sub(FIXED) / CAT_SLOTS) * CAT_SLOTS;
        first.min(n - CAT_SLOTS).max(FIXED)
    }
    /// The chips on screen, in order: (label, chip index). Slot `i` of this list is what a tap or a pad on slot `i` chooses.
    pub fn chip_view(&self) -> Vec<(String, usize)> {
        let n = self.chips.len();
        let mut v: Vec<(String, usize)> = (0..FIXED.min(n)).map(|i| (self.chips[i].clone(), i)).collect();
        if n > FIXED {
            let first = self.cat_first.clamp(FIXED, n - 1);
            v.extend((first..(first + CAT_SLOTS).min(n)).map(|i| (self.chips[i].clone(), i)));
        }
        v
    }
    /// The chosen chip's place in `chip_view`, if it is on screen.
    pub fn chip_slot_of_chosen(&self) -> Option<usize> {
        self.chip_view().iter().position(|(_, i)| *i == self.chip)
    }
    /// A tap on slot `slot` of `chip_view`.
    pub fn tap_chip_slot(&mut self, slot: usize) -> bool {
        match self.chip_view().get(slot) {
            Some(&(_, i)) => {
                self.set_chip(i);
                true
            }
            None => false,
        }
    }
    pub fn set_chip(&mut self, c: usize) {
        if c < self.chips.len() {
            if c >= FIXED {
                self.cat_first = self.window_for(c);
            }
            if c != self.chip {
                self.chip = c;
                self.letter = None;
                self.sel = 0;
                self.filtered.clear();
                self.rebuild();
            }
        }
    }
    /// The two arrows of the chip row. With few chips they step through all of them; with many they move the category
    /// window by `CAT_SLOTS` and choose its first chip, so any category is at most `ceil(categories / CAT_SLOTS)` taps
    /// away (the four fixed chips are on screen already and need no arrow). Past the last window comes ALL again.
    pub fn page_chip(&mut self, d: i32) {
        let n = self.chips.len();
        if n <= CHIPS {
            return self.step_chip(d);
        }
        let pages = (n - FIXED).div_ceil(CAT_SLOTS) as i32;
        let d = d.signum();
        let to = if self.chip < FIXED { if d > 0 { 0 } else { pages - 1 } } else { ((self.chip - FIXED) / CAT_SLOTS) as i32 + d };
        if to < 0 || to >= pages {
            self.set_chip(ALL);
        } else {
            self.set_chip(FIXED + to as usize * CAT_SLOTS);
        }
    }
    /// L1 + D-pad left / right: one chip at a time through ALL, MINE, FAV and RECENT (a D-pad cannot tap them), then window
    /// by window through the categories, and round again.
    pub fn walk_chip(&mut self, d: i32) {
        let n = self.chips.len();
        if n <= CHIPS {
            return self.step_chip(d);
        }
        let pages = (n - FIXED).div_ceil(CAT_SLOTS) as i32;
        let d = d.signum();
        if self.chip < FIXED {
            let to = self.chip as i32 + d;
            return match to {
                t if t < 0 => self.set_chip(FIXED + (pages as usize - 1) * CAT_SLOTS),
                t if t >= FIXED as i32 => self.set_chip(FIXED),
                t => self.set_chip(t as usize),
            };
        }
        let to = ((self.chip - FIXED) / CAT_SLOTS) as i32 + d;
        if to < 0 {
            self.set_chip(FIXED - 1);
        } else if to >= pages {
            self.set_chip(ALL);
        } else {
            self.set_chip(FIXED + to as usize * CAT_SLOTS);
        }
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
                broken: self.problem(i).map(str::to_string),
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
    /// After a save, a rename or a delete: the entries changed; keep the chip and letter, go to the loaded entry.
    pub fn replace(&mut self, entries: Vec<Entry>, categories: Vec<String>, favs: Vec<bool>, current: Option<usize>) {
        let chip_name = self.chips.get(self.chip).cloned();
        let (letter, noun, problems) = (self.letter, self.noun.clone(), std::mem::take(&mut self.problems));
        *self = Self::new(entries, categories, favs, current, std::mem::take(&mut self.recents));
        self.noun = noun;
        self.chip = chip_name.and_then(|n| self.chips.iter().position(|x| *x == n)).unwrap_or(ALL);
        if self.chip >= FIXED {
            self.cat_first = self.window_for(self.chip);
        }
        self.letter = letter;
        self.problems = problems;
        self.problems.resize(self.entries.len(), None);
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
    fn mine(n: &str, c: &str) -> Entry {
        Entry { user: true, ..e(n, c) }
    }
    fn demo() -> Browser {
        let entries: Vec<Entry> = (0..30).map(|i| e(&format!("{}{i}", if i % 2 == 0 { "Alpha" } else { "Bravo" }), if i < 20 { "Bass" } else { "Pad" })).collect();
        Browser::new(entries, vec!["Bass".into(), "Pad".into(), "Empty".into()], vec![false; 30], Some(3), vec![])
    }
    fn many(n_cats: usize) -> Browser {
        let entries: Vec<Entry> = (0..n_cats * 2).map(|i| e(&format!("P{i}"), &format!("C{}", i / 2))).collect();
        let cats: Vec<String> = (0..n_cats).map(|i| format!("C{i}")).collect();
        let n = entries.len();
        Browser::new(entries, cats, vec![false; n], None, vec![])
    }
    #[test]
    fn empty_categories_get_no_chip_and_chips_start_with_all_mine_fav_recent() {
        let b = demo();
        assert_eq!(b.chips(), &["ALL", "MINE", "FAV", "RECENT", "Bass", "Pad"]);
        assert_eq!(b.len(), 30);
        assert_eq!(b.selected_entry(), Some(3), "the loaded preset is selected when the sheet opens");
    }
    #[test]
    fn pages_hold_five_and_wrap() {
        let mut b = demo();
        assert_eq!(b.pages(), 6);
        assert_eq!(b.rows().len(), PER_PAGE);
        b.step_page(1);
        assert_eq!(b.page(), 1);
        for _ in 0..5 {
            b.step_page(1);
        }
        assert_eq!(b.page(), 0, "after the last page comes the first");
        b.step_page(-1);
        assert_eq!(b.page(), 5, "back from the first page is the last");
        b.sel = 0;
        b.step(-1);
        assert_eq!(b.selected_entry(), Some(29));
        assert_eq!(b.rows().len(), PER_PAGE, "the last page of 30 is full");
    }
    #[test]
    fn category_chip_and_letter_filter_combine() {
        let mut b = demo();
        b.set_chip(FIXED);
        assert_eq!(b.len(), 20);
        b.step_letter(1);
        assert_eq!(b.letter_text(), "A");
        assert_eq!(b.len(), 10);
        b.step_letter(1);
        assert_eq!(b.letter_text(), "B");
        b.step_letter(1);
        assert_eq!(b.letter_text(), "ANY");
        b.set_chip(FIXED + 1);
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
    fn the_fixed_chips_never_scroll_and_the_chosen_category_is_always_on_screen() {
        for cats in [3usize, 4, 5, 9, 12, 13, 26] {
            let mut b = many(cats);
            for c in 0..b.chips().len() {
                b.set_chip(c);
                let v = b.chip_view();
                assert!(v.len() <= CHIPS, "{cats} categories: {} chips on screen", v.len());
                for (i, name) in ["ALL", "MINE", "FAV", "RECENT"].iter().enumerate() {
                    assert_eq!(v[i], (name.to_string(), i), "{cats} categories, chip {c}: fixed chip {i} moved");
                }
                assert_eq!(b.chip_slot_of_chosen().map(|s| v[s].1), Some(c), "{cats} categories: chip {c} is not on screen");
            }
        }
    }
    #[test]
    fn the_arrows_reach_every_category_in_a_few_taps_and_wrap() {
        let mut b = many(26);
        let n = b.chips().len();
        let pages = 26usize.div_ceil(CAT_SLOTS);
        let mut seen = vec![false; n];
        let mut taps = 0;
        loop {
            for (_, i) in b.chip_view() {
                seen[i] = true;
            }
            if seen.iter().all(|&x| x) || taps >= 20 {
                break;
            }
            b.page_chip(1);
            taps += 1;
        }
        assert!(seen.iter().all(|&x| x), "every chip comes into view");
        assert!(taps <= pages, "{taps} arrow taps to see {n} chips (the window pages: {pages})");
        // from ALL the first tap is the first window; all the way round comes back to ALL; nothing is ever off screen
        b.set_chip(ALL);
        b.page_chip(1);
        assert_eq!(b.chip, FIXED, "the first window's first chip");
        for _ in 0..pages - 1 {
            b.page_chip(1);
            assert!(b.chip_slot_of_chosen().is_some());
        }
        b.page_chip(1);
        assert_eq!(b.chip, ALL, "past the last window comes ALL again");
        b.page_chip(-1);
        assert!(b.chip >= FIXED && b.chip + CAT_SLOTS >= n, "back from ALL is the last window, on {}", b.chip);
        for _ in 0..40 {
            b.page_chip(-1);
            assert!(b.chip_slot_of_chosen().is_some());
        }
    }
    #[test]
    fn walking_the_chips_with_a_d_pad_visits_the_fixed_chips_one_by_one_then_the_windows() {
        let mut b = many(26);
        let pages = 26usize.div_ceil(CAT_SLOTS);
        let mut visited = vec![b.chip];
        for _ in 0..FIXED + pages {
            b.walk_chip(1);
            assert!(b.chip_slot_of_chosen().is_some());
            visited.push(b.chip);
        }
        assert_eq!(&visited[..5], &[ALL, MINE, FAVS, RECENT, FIXED], "from ALL the first step is MINE");
        assert_eq!(b.chip, ALL, "round again");
        b.walk_chip(-1);
        assert!(b.chip >= FIXED, "back from ALL is the last window");
        b.walk_chip(1);
        b.walk_chip(1);
        assert_eq!(b.chip, MINE);
        b.walk_chip(-1);
        assert_eq!(b.chip, ALL);
    }
    #[test]
    fn a_few_categories_are_stepped_one_at_a_time() {
        let mut b = demo();
        b.page_chip(1);
        assert_eq!(b.chip, MINE);
        b.page_chip(-1);
        b.page_chip(-1);
        assert_eq!(b.chip, b.chips().len() - 1, "back from ALL wraps to the last chip");
    }
    #[test]
    fn tapping_a_chip_slot_chooses_the_chip_it_shows() {
        let mut b = many(12);
        b.page_chip(1);
        b.page_chip(1);
        let v = b.chip_view();
        for (slot, (name, idx)) in v.iter().enumerate() {
            assert!(b.tap_chip_slot(slot));
            assert_eq!(b.chip, *idx);
            assert_eq!(&b.chips()[b.chip], name);
            assert_eq!(b.chip_view(), v, "choosing a chip on screen does not move the window");
        }
        assert!(!b.tap_chip_slot(20));
    }
    #[test]
    fn tapping_a_row_selects_it() {
        let mut b = demo();
        b.step_page(1);
        assert_eq!(b.select_row(2), Some(7));
        assert_eq!(b.select_row(20), None);
    }
    #[test]
    fn mine_lists_the_players_own_entries_from_every_category_newest_first() {
        let mut entries: Vec<Entry> = (0..40).map(|i| e(&format!("F{i}"), if i < 20 { "Bass" } else { "Pad" })).collect();
        entries.push(mine("Old", "User"));
        entries.push(mine("Middle", "Pad"));
        entries.push(mine("Newest", "Bass"));
        let cats = vec!["Bass".into(), "Pad".into(), "User".into()];
        let mut b = Browser::new(entries, cats, vec![false; 43], None, vec![]);
        b.set_noun("boards");
        assert_eq!(b.mine_count(), 3);
        b.set_chip(MINE);
        assert_eq!(b.len(), 3);
        let names: Vec<String> = b.rows().iter().map(|r| r.name.clone()).collect();
        assert_eq!(names, ["Newest", "Middle", "Old"], "the newest saved is first");
        assert!(b.rows().iter().all(|r| r.user));
        assert_eq!(b.count_text(), "3 boards");
        b.set_chip(FIXED);
        assert_eq!(b.len(), 21, "a category chip still shows the player's own entry filed there");
    }
    #[test]
    fn mine_counts_one_zero_and_says_what_to_do_when_empty() {
        let mut b = demo();
        b.set_noun("boards");
        b.set_chip(MINE);
        assert_eq!((b.len(), b.count_text()), (0, "no boards".to_string()));
        assert_eq!(b.empty_text(), "Nothing saved yet \u{2014} press SAVE");
        assert_eq!(b.page_text(), "0/0");
        assert!(b.rows().is_empty() && b.selected_entry().is_none());
        let entries = vec![e("F", "Bass"), mine("Only", "User")];
        let mut b = Browser::new(entries, vec!["Bass".into(), "User".into()], vec![false; 2], None, vec![]);
        b.set_noun("boards");
        b.set_chip(MINE);
        assert_eq!(b.count_text(), "1 board");
    }
    #[test]
    fn the_sheet_opens_on_mine_when_the_loaded_entry_is_the_players_own() {
        let entries = vec![e("F", "Bass"), mine("Mine", "User"), mine("Other", "User")];
        let cats: Vec<String> = vec!["Bass".into(), "User".into()];
        let b = Browser::new(entries.clone(), cats.clone(), vec![false; 3], Some(1), vec![]);
        assert_eq!((b.chip, b.selected_entry()), (MINE, Some(1)));
        let b = Browser::new(entries.clone(), cats.clone(), vec![false; 3], Some(0), vec![]);
        assert_eq!(b.chip, ALL, "a factory entry opens on ALL");
        let b = Browser::new(entries, cats, vec![false; 3], None, vec![]);
        assert_eq!(b.chip, ALL);
    }
    #[test]
    fn a_broken_entry_stays_in_the_list_with_its_reason() {
        let entries = vec![e("F", "Bass"), mine("Fine", "User"), mine("Gone Wrong", "User")];
        let mut b = Browser::new(entries, vec!["Bass".into(), "User".into()], vec![false; 3], None, vec![]);
        b.set_problems(vec![None, None, Some("the file has no scene".into())]);
        b.set_chip(MINE);
        let rows = b.rows();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].broken.as_deref(), Some("the file has no scene"));
        assert_eq!(rows[1].broken, None);
    }
    #[test]
    fn replace_keeps_the_chip_the_noun_and_the_problems() {
        let entries = vec![e("F", "Bass"), mine("A", "User")];
        let mut b = Browser::new(entries.clone(), vec!["Bass".into(), "User".into()], vec![false; 2], None, vec![]);
        b.set_noun("boards");
        b.set_problems(vec![None, Some("bad".into())]);
        b.set_chip(MINE);
        let mut more = entries;
        more.push(mine("B", "User"));
        b.replace(more, vec!["Bass".into(), "User".into()], vec![false; 3], Some(2));
        assert_eq!(b.chip, MINE);
        assert_eq!(b.count_text(), "2 boards");
        assert_eq!(b.selected_entry(), Some(2));
        assert_eq!(b.problem(1), Some("bad"));
    }
}
