//! What the preset sheet does with a tap, a button or a key, as one piece of logic the shell draws and the tests drive. The
//! shell (`examples/slint_home_live/presets_ui.rs`) only forwards events here and puts `Sheet`'s state on the screen.
use super::browser::{self, Browser};
use super::keys::{self, Cmd};
use super::{Entry, Session};
use crate::app::App;
use crate::keyboard::{Keyboard, Outcome};

/// Longest name a board or preset can be given on the sheet's keyboard.
pub const NAME_MAX: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ev {
    Row(usize),
    Star(usize),
    Chip(usize),
    Btn(i32),
    Step(i32),
    Load,
    /// A tap on key `n` of the on-screen keyboard (RENAME).
    KbTap(usize),
    /// The controls while the keyboard is up: (dx, dy, press, cancel).
    KbKeys(i32, i32, bool, bool),
}

impl From<Cmd> for Ev {
    fn from(c: Cmd) -> Ev {
        match c {
            Cmd::Step(d) => Ev::Step(d),
            Cmd::Btn(n) => Ev::Btn(n),
            Cmd::Load => Ev::Load,
            Cmd::Chip(s) => Ev::Chip(s),
            Cmd::Row(r) => Ev::Row(r),
        }
    }
}

pub struct Sheet {
    pub name: String,
    pub session: Session,
    pub browser: Browser,
    pub note: String,
    pub seed: u64,
    /// DELETE was pressed once for this entry: pressing it again deletes it, anything else keeps it.
    pub confirm: Option<usize>,
    /// The name being typed for RENAME, and the entry it is for.
    pub kb: Option<(Keyboard, usize)>,
    /// CLOSE was pressed.
    pub closed: bool,
}

impl Sheet {
    /// The sheet over an app, or `None` when the app has no presets.
    pub fn open(shell_name: &str, app: &mut dyn App) -> Option<Sheet> {
        let mut session = Session::open(shell_name, app)?;
        let browser = session.open_browser(app);
        Some(Sheet { name: shell_name.to_string(), session, browser, note: String::new(), seed: 1, confirm: None, kb: None, closed: false })
    }
    /// As `open`, over a session the caller made (a test with its own folder).
    pub fn with_session(shell_name: &str, mut session: Session, app: &mut dyn App) -> Sheet {
        let browser = session.open_browser(app);
        Sheet { name: shell_name.to_string(), session, browser, note: String::new(), seed: 1, confirm: None, kb: None, closed: false }
    }

    pub fn title(&self) -> String {
        let chip = self.browser.chips().get(self.browser.chip).map(String::as_str).unwrap_or("ALL");
        format!("PRESETS \u{B7} {} \u{B7} {} \u{B7} {}", self.name.to_uppercase(), chip.to_uppercase(), self.browser.count_text())
    }
    /// The line under the list: what just happened, else what the highlighted entry is, else what to do on an empty list.
    pub fn note_text(&self) -> String {
        if !self.note.is_empty() {
            return self.note.clone();
        }
        let b = &self.browser;
        match b.selected_entry() {
            Some(i) => match b.problem(i) {
                Some(why) => format!("CANNOT LOAD: {why}"),
                None => match b.entries().get(i) {
                    Some(e) if e.purpose.is_empty() => format!("{} \u{B7} {}", e.category, e.character),
                    Some(e) => format!("{} \u{B7} {}", e.character, e.purpose),
                    None => b.empty_text(),
                },
            },
            None => b.empty_text(),
        }
    }
    /// Whether RENAME and DELETE show: the app lets the player manage their own entries and one of them is highlighted.
    pub fn can_manage(&mut self, app: &mut dyn App) -> bool {
        self.browser.selected_is_user() && self.session.manages_user(app)
    }
    pub fn entry(&self, idx: usize) -> Option<&Entry> {
        self.browser.entries().get(idx)
    }

    fn refresh(&mut self, app: &mut dyn App) {
        self.session.refresh(app, &mut self.browser);
    }
    fn load_idx(&mut self, app: &mut dyn App, idx: usize) {
        if let Some(why) = self.browser.problem(idx) {
            self.note = format!("CANNOT LOAD: {why}");
            return;
        }
        if self.session.load(app, idx) {
            let cur = self.session.current(app);
            self.browser.set_current(cur);
            self.note.clear();
        } else {
            self.note = "COULD NOT LOAD THIS ONE".into();
        }
    }

    pub fn handle(&mut self, app: &mut dyn App, ev: Ev) {
        // The keyboard has the controls while it is up.
        if let Some((kb, idx)) = self.kb.as_mut() {
            let idx = *idx;
            let out = match ev {
                Ev::KbTap(i) => Some(kb.tap(i)),
                Ev::KbKeys(dx, dy, press, cancel) => {
                    if cancel {
                        Some(Outcome::Cancel)
                    } else {
                        if dx != 0 || dy != 0 {
                            kb.nav(dx, dy);
                        }
                        press.then(|| kb.press_focused())
                    }
                }
                Ev::Btn(keys::CLOSE) => Some(Outcome::Cancel),
                _ => None,
            };
            match out {
                Some(Outcome::Submit(name)) => {
                    self.kb = None;
                    match self.session.rename_user(app, idx, &name) {
                        Ok(_) => {
                            self.refresh(app);
                            self.note = format!("RENAMED TO {}", name.trim());
                        }
                        Err(e) => self.note = format!("NOT RENAMED: {e}"),
                    }
                }
                Some(Outcome::Cancel) => self.kb = None,
                _ => {}
            }
            return;
        }
        if !matches!(ev, Ev::Btn(keys::DELETE)) {
            self.confirm = None;
        }
        match ev {
            Ev::KbTap(_) | Ev::KbKeys(..) => {}
            Ev::Row(r) => {
                if let Some(idx) = self.browser.select_row(r) {
                    self.load_idx(app, idx);
                }
            }
            Ev::Load => {
                if let Some(idx) = self.browser.selected_entry() {
                    self.load_idx(app, idx);
                }
            }
            Ev::Star(r) => {
                if let Some(idx) = self.browser.rows().get(r).map(|x| x.idx) {
                    let now = self.session.toggle_favourite(app, idx);
                    self.browser.set_fav(idx, now);
                }
            }
            Ev::Chip(slot) => {
                self.browser.tap_chip_slot(slot);
                self.note.clear();
            }
            Ev::Step(d) => {
                self.browser.step(d);
                self.note.clear();
            }
            Ev::Btn(n) => self.button(app, n),
        }
    }

    fn button(&mut self, app: &mut dyn App, n: i32) {
        match n {
            keys::CLOSE => self.closed = true,
            keys::SAVE => match self.session.save_from_sheet(app, &self.browser) {
                Ok((_, name, cat)) => {
                    self.refresh(app);
                    // A new entry is the player's own: show it where it is first, unless a category is being browsed.
                    if self.browser.category_chip().is_none() {
                        self.browser.set_chip(browser::MINE);
                    }
                    self.note = format!("SAVED {name} TO {}", cat.to_uppercase());
                }
                Err(e) => self.note = format!("COULD NOT SAVE: {e}"),
            },
            keys::INIT => {
                self.session.init(app);
                let cur = self.session.current(app);
                self.browser.set_current(cur);
                self.note = "INIT: the app's starting sound".into();
            }
            keys::RANDOM | keys::MUTATE => {
                self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                if n == keys::RANDOM {
                    self.session.randomize(app, self.seed);
                    self.note = "RANDOM: a new sound. SAVE keeps it".into();
                } else {
                    self.session.mutate(app, self.seed);
                    self.note = "MUTATE: a small change. SAVE keeps it".into();
                }
                let cur = self.session.current(app);
                self.browser.set_current(cur);
            }
            keys::FAV => {
                if let Some(idx) = self.browser.selected_entry() {
                    let now = self.session.toggle_favourite(app, idx);
                    self.browser.set_fav(idx, now);
                }
            }
            keys::PAGE_PREV => self.browser.step_page(-1),
            keys::PAGE_NEXT => self.browser.step_page(1),
            keys::LETTER_PREV => self.browser.step_letter(-1),
            keys::LETTER_NEXT => self.browser.step_letter(1),
            keys::CHIP_PREV => self.browser.page_chip(-1),
            keys::CHIP_NEXT => self.browser.page_chip(1),
            keys::CHIP_WALK_PREV => self.browser.walk_chip(-1),
            keys::CHIP_WALK_NEXT => self.browser.walk_chip(1),
            keys::DELETE => self.delete(app),
            keys::RENAME => self.rename(app),
            _ => {}
        }
    }

    fn selected_own(&mut self, app: &mut dyn App) -> Option<(usize, String)> {
        let idx = self.browser.selected_entry()?;
        let (user, name) = { let e = self.entry(idx)?; (e.user, e.name.clone()) };
        if !user || !self.session.manages_user(app) {
            self.note = "Only boards you saved can be changed".into();
            return None;
        }
        Some((idx, name))
    }
    fn rename(&mut self, app: &mut dyn App) {
        if let Some((idx, name)) = self.selected_own(app) {
            self.kb = Some((Keyboard::new(&format!("NAME {}", name.to_uppercase()), &name, NAME_MAX), idx));
        }
    }
    /// DELETE asks first: the second press on the same entry deletes it.
    fn delete(&mut self, app: &mut dyn App) {
        let Some((idx, name)) = self.selected_own(app) else { return };
        if self.confirm != Some(idx) {
            self.confirm = Some(idx);
            self.note = format!("DELETE {}? PRESS DELETE AGAIN. ANYTHING ELSE KEEPS IT", name.to_uppercase());
            return;
        }
        self.confirm = None;
        match self.session.delete_user(app, idx) {
            Ok(()) => {
                self.refresh(app);
                self.note = format!("DELETED {}", name.to_uppercase());
            }
            Err(e) => self.note = format!("NOT DELETED: {e}"),
        }
    }
}
