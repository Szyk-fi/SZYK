//! Projects: the project manager for the SD card's `projects/` folder.
//!
//! A list of what is really on the card (newest first), each with its name, the app it belongs to, when it was last
//! written and what is in it. A Studio project is a folder `name.studio` with a `project.json` (see
//! `studio/persist.rs`); any other folder or file in `projects/` is listed too, as FOLDER or FILE.
//!
//! Actions, on big touch buttons (examples/slint_common/flavour_tape_projects.slint) and on the hardware:
//!   OPEN       a Studio project opens in Studio (the request waits in `studio::request_project` until Studio is entered)
//!   NEW        an empty Studio project, "Untitled" (or the first free "Untitled 2", ...); F3 does the same
//!   DUPLICATE  copies the folder to "<name> copy" and names the Studio project the same
//!   RENAME     the on-screen keyboard (src/keyboard.rs); a Studio project's file is renamed too
//!   DELETE     asks again before removing the folder from the card
//!   SAVE SESSION  keeps the Studio's autosave (`saves/studio/autosave.studio`) as a project of its own
//! Nothing is invented: every row, date and count is read from the card.
//!
//! Hardware: up/down picks a project, right (or the encoder press) opens it, the second encoder turns the cursor over
//! OPEN / DUPLICATE / RENAME / DELETE and SELECT runs it, F3 makes a new one.
use crate::app::{App, Input, ProjectKeyExtra, ProjectRowExtra, ProjectsExtra, SlintExtra};
use crate::apps::sd_browser::{ensure_layout, human_size, sd_root};
use crate::apps::studio::persist as spersist;
use crate::keyboard::{Keyboard, Outcome, NAME_MAX};
use crate::paramlist::ParamList;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// Rows the panel lists at once.
pub const VISIBLE: usize = 5;
/// How long a note stays on screen, in ticks.
const NOTE_TICKS: u32 = 240;
/// Hardware actions the second encoder cycles through.
const ACTIONS: i32 = 4;

/// What a touch on the panel means: `(code, argument)` pairs sent through `slint_pointer_pick`.
pub mod touch {
    pub const ROW: i32 = 5001;
    pub const SCROLL: i32 = 5002;
    pub const OPEN: i32 = 5010;
    pub const NEW: i32 = 5011;
    pub const DUPLICATE: i32 = 5012;
    pub const RENAME: i32 = 5013;
    pub const DELETE: i32 = 5014;
    pub const CONFIRM_DELETE: i32 = 5015;
    pub const CANCEL: i32 = 5016;
    pub const SESSION: i32 = 5017;
    pub const KEY: i32 = 5030;
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Studio,
    Folder,
    File,
}

impl Kind {
    fn id(self) -> i32 {
        match self {
            Kind::Studio => 0,
            Kind::Folder => 1,
            Kind::File => 2,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Kind::Studio => "STUDIO",
            Kind::Folder => "FOLDER",
            Kind::File => "FILE",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    /// The name on the card (`Song.studio`).
    pub file: String,
    /// The name shown (`Song`).
    pub title: String,
    pub kind: Kind,
    pub modified: Option<SystemTime>,
    pub bytes: u64,
    /// One line about what is inside.
    pub info: String,
    /// Detail-card rows beyond date and size: (label, value).
    pub facts: Vec<(String, String)>,
    /// A Studio project whose file reads: it can be opened.
    pub loadable: bool,
}

enum Mode {
    Browse,
    /// Asking before a delete; the flag is the cursor (true = DELETE).
    Delete(bool),
    Rename(Keyboard),
}

pub struct ProjectsApp {
    root: PathBuf,
    autosave: Option<PathBuf>,
    entries: Vec<Entry>,
    cache: HashMap<String, (Option<SystemTime>, Entry)>,
    session: Option<spersist::Summary>,
    list: ParamList,
    mode: Mode,
    focus: i32,
    note: String,
    note_ticks: u32,
    jump: Option<String>,
    frame: u32,
    nav_speed: Arc<crate::util::AtomicF32>,
}

// ------------------------------------------------------------------ dates

/// (year, month 1..12, day 1..31) of a day count since 1970-01-01 (proleptic Gregorian).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (y + i64::from(m <= 2), m, d)
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// "7 Nov 2026" (UTC; the card has no time zone).
pub fn date_text(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let (y, m, d) = civil(secs.div_euclid(86_400));
    format!("{d} {} {y}", MONTHS[(m - 1) as usize])
}

/// "7 Nov 2026 13:20 UTC".
pub fn date_time_text(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let rem = secs.rem_euclid(86_400);
    format!("{} {:02}:{:02} UTC", date_text(t), rem / 3600, rem % 3600 / 60)
}

fn plural(n: usize, word: &str) -> String {
    if n == 1 { format!("1 {word}") } else { format!("{n} {word}s") }
}

// ------------------------------------------------------------------ the card

/// (top-level items, total bytes) of a folder; stops counting past 20000 files.
fn dir_stats(path: &Path) -> (usize, u64) {
    fn walk(p: &Path, bytes: &mut u64, budget: &mut usize) {
        let Ok(rd) = std::fs::read_dir(p) else { return };
        for e in rd.flatten() {
            if *budget == 0 {
                return;
            }
            *budget -= 1;
            let Ok(meta) = std::fs::metadata(e.path()) else { continue };
            if meta.is_dir() {
                walk(&e.path(), bytes, budget);
            } else {
                *bytes += meta.len();
            }
        }
    }
    let items = std::fs::read_dir(path).map_or(0, |rd| rd.flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.')).count());
    let (mut bytes, mut budget) = (0, 20_000);
    walk(path, &mut bytes, &mut budget);
    (items, bytes)
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            copy_tree(&e.path(), &to.join(e.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(from, to).map(|_| ())
    }
}

/// A name from the card is one path component, never "..".
fn is_plain(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains('/') && !name.contains('\\')
}

fn describe(file: &str, path: &Path, meta: &std::fs::Metadata) -> Entry {
    let modified = meta.modified().ok();
    if meta.is_dir() {
        if let Some(stem) = file.strip_suffix(".studio") {
            if let Ok(pm) = std::fs::metadata(path.join("project.json")) {
                let (_, bytes) = dir_stats(path);
                let modified = modified.max(pm.modified().ok());
                return match spersist::summary(path) {
                    Some(s) => {
                        let bpm = format!("{:.1}", s.bpm);
                        let bpm = bpm.strip_suffix(".0").unwrap_or(&bpm).to_string();
                        let contents = format!("{} \u{B7} {}", plural(s.tracks, "track"), plural(s.clips, "clip"));
                        Entry {
                            file: file.into(),
                            title: stem.into(),
                            kind: Kind::Studio,
                            modified,
                            bytes,
                            info: format!("{bpm} BPM \u{B7} {contents}"),
                            facts: vec![("TEMPO".into(), format!("{bpm} BPM")), ("CONTENTS".into(), contents)],
                            loadable: true,
                        }
                    }
                    None => Entry {
                        file: file.into(),
                        title: stem.into(),
                        kind: Kind::Studio,
                        modified,
                        bytes,
                        info: "project.json cannot be read".into(),
                        facts: vec![("STATE".into(), "unreadable".into())],
                        loadable: false,
                    },
                };
            }
        }
        let (items, bytes) = dir_stats(path);
        let info = if items == 0 { "Empty folder".to_string() } else { format!("{} \u{B7} {}", plural(items, "item"), human_size(bytes)) };
        return Entry { file: file.into(), title: file.into(), kind: Kind::Folder, modified, bytes, info, facts: vec![("ITEMS".into(), items.to_string())], loadable: false };
    }
    Entry { file: file.into(), title: file.into(), kind: Kind::File, modified, bytes: meta.len(), info: human_size(meta.len()), facts: Vec::new(), loadable: false }
}

impl ProjectsApp {
    pub fn new(nav_speed: Arc<crate::util::AtomicF32>) -> Self {
        let base = sd_root();
        ensure_layout(&base);
        Self::with_paths(base.join("projects"), Some(spersist::autosave_dir()), nav_speed)
    }

    /// A manager over `root` (and the Studio autosave folder `autosave`): what the tests and renders use.
    pub fn with_paths(root: PathBuf, autosave: Option<PathBuf>, nav_speed: Arc<crate::util::AtomicF32>) -> Self {
        let _ = std::fs::create_dir_all(&root);
        let mut app = ProjectsApp {
            root,
            autosave,
            entries: Vec::new(),
            cache: HashMap::new(),
            session: None,
            list: ParamList::new(),
            mode: Mode::Browse,
            focus: 0,
            note: String::new(),
            note_ticks: 0,
            jump: None,
            frame: 0,
            nav_speed,
        };
        app.scan();
        app
    }

    /// Reads the card again. Only what changed (by modified time) is looked into; the chosen project stays chosen.
    pub fn scan(&mut self) {
        let keep = self.selected().map(|e| e.file.clone());
        let mut v = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&self.root) {
            for e in rd.flatten() {
                let file = e.file_name().to_string_lossy().into_owned();
                if file.starts_with('.') {
                    continue;
                }
                let Ok(meta) = std::fs::metadata(e.path()) else { continue };
                let stamp = meta.modified().ok();
                if let Some((m, cached)) = self.cache.get(&file) {
                    if *m == stamp {
                        v.push(cached.clone());
                        continue;
                    }
                }
                let entry = describe(&file, &e.path(), &meta);
                self.cache.insert(file, (stamp, entry.clone()));
                v.push(entry);
            }
        }
        v.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
        self.cache.retain(|k, _| v.iter().any(|e| &e.file == k));
        self.entries = v;
        if let Some(k) = keep {
            if let Some(i) = self.entries.iter().position(|e| e.file == k) {
                self.list.selected = i;
            }
        }
        self.list.selected = self.list.selected.min(self.entries.len().saturating_sub(1));
        self.session = self.autosave.as_deref().and_then(spersist::summary);
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn selected(&self) -> Option<&Entry> {
        self.entries.get(self.list.selected)
    }

    fn say(&mut self, text: impl Into<String>) {
        self.note = text.into();
        self.note_ticks = NOTE_TICKS;
    }

    fn select_file(&mut self, file: &str) {
        if let Some(i) = self.entries.iter().position(|e| e.file == file) {
            self.list.selected = i;
        }
    }

    // ---- the actions ----

    fn open(&mut self) {
        let Some(e) = self.selected().cloned() else { return };
        if e.kind == Kind::Studio && e.loadable {
            crate::apps::studio::request_project(&e.title);
            self.jump = Some("Studio".into());
            self.say(format!("Opening {} in Studio", e.title));
        } else if e.kind == Kind::Studio {
            self.say("This project's file cannot be read");
        } else {
            self.say("Only Studio projects open from here. Browse it in Files.");
        }
    }

    pub fn new_project(&mut self) {
        match spersist::create_empty(&self.root, "Untitled") {
            Ok(name) => {
                self.scan();
                self.select_file(&format!("{}.studio", spersist::clean_name(&name)));
                self.say(format!("Created {name}"));
            }
            Err(e) => self.say(format!("Could not create a project: {e}")),
        }
    }

    pub fn duplicate(&mut self) {
        let Some(e) = self.selected().cloned() else { return };
        if !is_plain(&e.file) {
            return;
        }
        let (stem, ext) = match e.kind {
            Kind::Studio => (e.title.clone(), ".studio".to_string()),
            Kind::Folder => (e.file.clone(), String::new()),
            Kind::File => {
                let p = Path::new(&e.file);
                (p.file_stem().map_or(e.file.clone(), |s| s.to_string_lossy().into_owned()), p.extension().map_or(String::new(), |x| format!(".{}", x.to_string_lossy())))
            }
        };
        let name = (1..)
            .map(|n| if n == 1 { format!("{stem} copy") } else { format!("{stem} copy {n}") })
            .find(|c| !self.root.join(format!("{c}{ext}")).exists())
            .unwrap_or_else(|| format!("{stem} copy"));
        let target = self.root.join(format!("{name}{ext}"));
        match copy_tree(&self.root.join(&e.file), &target) {
            Ok(()) => {
                if e.kind == Kind::Studio {
                    let _ = spersist::set_name(&target, &name);
                }
                self.scan();
                self.select_file(&format!("{name}{ext}"));
                self.say(format!("Copied to {name}"));
            }
            Err(err) => {
                let _ = std::fs::remove_dir_all(&target);
                self.say(format!("Copy failed: {err}"));
            }
        }
    }

    /// Renames the chosen project (a Studio project's file inside is renamed too). The error is what the screen says.
    pub fn rename_to(&mut self, new: &str) -> Result<(), String> {
        let e = self.selected().cloned().ok_or("Nothing is chosen")?;
        if !is_plain(&e.file) {
            return Err("That name cannot be used".into());
        }
        let clean = spersist::clean_name(new);
        let target = match e.kind {
            Kind::Studio => format!("{clean}.studio"),
            Kind::Folder => clean.clone(),
            Kind::File => match Path::new(&e.file).extension() {
                Some(x) => format!("{clean}.{}", x.to_string_lossy()),
                None => clean.clone(),
            },
        };
        if target == e.file {
            return Ok(());
        }
        if !target.eq_ignore_ascii_case(&e.file) && self.root.join(&target).exists() {
            return Err(format!("{clean} already exists"));
        }
        std::fs::rename(self.root.join(&e.file), self.root.join(&target)).map_err(|err| format!("Rename failed: {err}"))?;
        if e.kind == Kind::Studio {
            let _ = spersist::set_name(&self.root.join(&target), new.trim());
        }
        self.scan();
        self.select_file(&target);
        Ok(())
    }

    fn start_rename(&mut self) {
        let Some(e) = self.selected() else { return };
        let title = e.title.clone();
        let max = NAME_MAX.max(title.chars().count()).min(48);
        self.mode = Mode::Rename(Keyboard::new("RENAME PROJECT", &title, max));
    }

    pub fn delete_selected(&mut self) {
        let Some(e) = self.selected().cloned() else { return };
        if !is_plain(&e.file) {
            return;
        }
        let path = self.root.join(&e.file);
        let res = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        match res {
            Ok(()) => {
                self.scan();
                self.say(format!("Deleted {}", e.title));
            }
            Err(err) => self.say(format!("Delete failed: {err}")),
        }
    }

    /// Keeps the Studio's autosave as a project of its own.
    pub fn save_session(&mut self) {
        let (Some(dir), Some(sum)) = (self.autosave.clone(), self.session.clone()) else {
            self.say("The Studio has no autosave to keep yet");
            return;
        };
        let name = spersist::unused_name(&self.root, &sum.name);
        let file = format!("{}.studio", spersist::clean_name(&name));
        let target = self.root.join(&file);
        match copy_tree(&dir, &target) {
            Ok(()) => {
                let _ = spersist::set_name(&target, &name);
                self.scan();
                self.select_file(&file);
                self.say(format!("Saved the session as {name}"));
            }
            Err(e) => {
                let _ = std::fs::remove_dir_all(&target);
                self.say(format!("Save failed: {e}"));
            }
        }
    }

    fn run_focus(&mut self) {
        match self.focus {
            0 => self.open(),
            1 => self.duplicate(),
            2 => self.start_rename(),
            _ => {
                if self.selected().is_some() {
                    self.mode = Mode::Delete(false);
                }
            }
        }
    }

    fn finish_rename(&mut self, out: Outcome) {
        match out {
            Outcome::Typing => {}
            Outcome::Cancel => self.mode = Mode::Browse,
            Outcome::Submit(name) => {
                self.mode = Mode::Browse;
                match self.rename_to(&name) {
                    Ok(()) => self.say(format!("Renamed to {name}")),
                    Err(e) => self.say(e),
                }
            }
        }
    }

    /// One touch on the panel.
    pub fn touch(&mut self, code: i32, arg: i32) {
        match &mut self.mode {
            Mode::Rename(kb) => {
                if code == touch::KEY {
                    let out = kb.tap(arg.max(0) as usize);
                    if out != Outcome::Typing {
                        self.finish_rename(out);
                    }
                }
                return;
            }
            Mode::Delete(_) => {
                match code {
                    touch::CONFIRM_DELETE => {
                        self.mode = Mode::Browse;
                        self.delete_selected();
                    }
                    touch::CANCEL => self.mode = Mode::Browse,
                    _ => {}
                }
                return;
            }
            Mode::Browse => {}
        }
        match code {
            touch::ROW => {
                let (start, _) = self.list.centered_scroll_window(VISIBLE, self.entries.len());
                let i = start + arg.max(0) as usize;
                if i < self.entries.len() {
                    self.list.selected = i;
                }
            }
            touch::SCROLL => {
                let last = self.entries.len().saturating_sub(1) as i64;
                self.list.selected = (self.list.selected as i64 + i64::from(arg.signum()) * VISIBLE as i64).clamp(0, last) as usize;
            }
            touch::OPEN => self.open(),
            touch::NEW => self.new_project(),
            touch::DUPLICATE => self.duplicate(),
            touch::RENAME => self.start_rename(),
            touch::DELETE => {
                if self.selected().is_some() {
                    self.mode = Mode::Delete(false);
                }
            }
            touch::SESSION => self.save_session(),
            _ => {}
        }
    }

    fn extra(&self) -> ProjectsExtra {
        let len = self.entries.len();
        let (start, end) = self.list.centered_scroll_window(VISIBLE, len);
        let rows = (start..end)
            .map(|i| {
                let e = &self.entries[i];
                ProjectRowExtra {
                    name: e.title.clone(),
                    kind: e.kind.label().into(),
                    kind_id: e.kind.id(),
                    date: e.modified.map(date_text).unwrap_or_default(),
                    info: e.info.clone(),
                    selected: i == self.list.selected,
                }
            })
            .collect();
        let mut x = ProjectsExtra {
            path: "SD/projects".into(),
            count: len as i32,
            first: start as i32,
            selected: self.list.selected as i32,
            visible: VISIBLE as i32,
            rows,
            note: self.note.clone(),
            session: self.session.as_ref().map(|s| format!("Autosave: {}", s.name)).unwrap_or_default(),
            can_session: self.session.is_some(),
            focus: -1,
            ..Default::default()
        };
        if let Some(e) = self.selected() {
            let mut labels = vec!["MODIFIED".to_string()];
            let mut values = vec![e.modified.map(|t| date_time_text(t).trim_end_matches(" UTC").to_string()).unwrap_or_else(|| "unknown".into())];
            for (l, v) in &e.facts {
                labels.push(l.clone());
                values.push(v.clone());
            }
            labels.push("SIZE".into());
            values.push(human_size(e.bytes));
            if e.kind != Kind::Studio && labels.len() < 4 {
                labels.push("OPENS IN".into());
                values.push("Files".into());
            }
            x.has_sel = true;
            x.can_open = e.kind == Kind::Studio && e.loadable;
            x.d_title = e.title.clone();
            x.d_kind = e.kind.label().into();
            x.d_kind_id = e.kind.id();
            x.d_labels = labels;
            x.d_values = values;
        }
        match &self.mode {
            Mode::Browse => x.focus = self.focus,
            Mode::Delete(on) => {
                x.mode = 1;
                x.focus = i32::from(*on);
            }
            Mode::Rename(kb) => {
                x.mode = 2;
                x.kb_title = kb.title.clone();
                x.kb_text = kb.text().to_string();
                x.kb_keys = kb.cells().into_iter().map(|c| ProjectKeyExtra { label: c.label, x: c.x, y: c.y, w: c.w, h: c.h, focus: c.focus, kind: c.kind, on: c.on }).collect();
            }
        }
        x
    }
}

impl App for ProjectsApp {
    fn take_jump(&mut self) -> Option<String> {
        self.jump.take()
    }

    fn running(&self) -> Option<bool> {
        Some(false)
    }

    fn transport_action(&self) -> Option<&'static str> {
        Some("NEW")
    }

    fn toggle_running(&mut self) {
        if matches!(self.mode, Mode::Browse) {
            self.new_project();
        }
    }

    fn hint(&self) -> String {
        match self.mode {
            Mode::Browse => "\u{2191}\u{2193} PICK \u{B7} \u{25B6} OPEN \u{B7} KNOB 2 ACTION \u{B7} SELECT RUN".into(),
            Mode::Delete(_) => "KNOB 2 CHOOSE \u{B7} SELECT CONFIRMS \u{B7} DELETE CANNOT BE UNDONE".into(),
            Mode::Rename(_) => "D-PAD KEY \u{B7} SELECT TYPES \u{B7} KNOB 1 PRESS CANCELS".into(),
        }
    }

    fn on_enter(&mut self) {
        self.scan();
    }

    fn tick(&mut self, input: &Input) {
        self.frame = self.frame.wrapping_add(1);
        if self.note_ticks > 0 {
            self.note_ticks -= 1;
            if self.note_ticks == 0 {
                self.note.clear();
            }
        }
        match &mut self.mode {
            Mode::Rename(kb) => {
                if input.nav_x != 0 || input.navigation_steps != 0 {
                    kb.nav(input.nav_x, input.navigation_steps);
                }
                let out = if input.knob1_press {
                    Some(Outcome::Cancel)
                } else if input.nav_select || input.knob2_press {
                    Some(kb.press_focused())
                } else {
                    None
                };
                if let Some(out) = out {
                    self.finish_rename(out);
                }
            }
            Mode::Delete(on) => {
                if input.knob2 != 0 || input.nav_x != 0 {
                    *on = !*on;
                }
                let go = *on;
                if input.knob1_press {
                    self.mode = Mode::Browse;
                } else if input.nav_select || input.knob2_press {
                    self.mode = Mode::Browse;
                    if go {
                        self.delete_selected();
                    }
                }
            }
            Mode::Browse => {
                if self.frame % 120 == 0 {
                    self.scan();
                }
                let len = self.entries.len();
                self.list.navigate_input(input, len, self.nav_speed.get() as i32);
                self.list.selected = self.list.selected.min(len.saturating_sub(1));
                if input.knob2 != 0 {
                    self.focus = (self.focus + input.knob2.signum()).rem_euclid(ACTIONS);
                }
                if input.nav_x > 0 || input.knob2_press {
                    self.open();
                } else if input.nav_select {
                    self.run_focus();
                }
            }
        }
    }

    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.touch(x.round() as i32, y.round() as i32);
    }

    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        if self.entries.is_empty() {
            return vec![("No projects yet".to_string(), "NEW MAKES ONE".to_string(), false)];
        }
        self.entries.iter().map(|e| (e.title.clone(), format!("{} \u{B7} {}", e.kind.label(), e.modified.map(date_text).unwrap_or_default()), false)).collect()
    }

    fn slint_selected(&self) -> usize {
        self.list.selected
    }

    fn slint_extra(&mut self) -> SlintExtra {
        SlintExtra::Projects(self.extra())
    }

    fn draw(&mut self, fb: &mut crate::display::FrameBuffer) {
        use crate::display::{HEIGHT, WIDTH};
        use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_8X16};
        use embedded_graphics::mono_font::MonoTextStyle;
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
        use embedded_graphics::text::Text;
        const BG: Rgb565 = Rgb565::new(3, 5, 3);
        const INK: Rgb565 = Rgb565::new(29, 58, 25);
        const DIM: Rgb565 = Rgb565::new(20, 38, 17);
        const ACCENT: Rgb565 = Rgb565::new(31, 30, 11);
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        Text::new("Projects", Point::new(20, 30), MonoTextStyle::new(&SPLEEN_16X32, INK)).draw(fb).ok();
        Text::new(&format!("SD/projects  {}", plural(self.entries.len(), "project")), Point::new(20, 54), MonoTextStyle::new(&SPLEEN_8X16, DIM)).draw(fb).ok();
        let (start, end) = self.list.centered_scroll_window(((HEIGHT as i32 - 80) / 20).max(1) as usize, self.entries.len());
        for (n, i) in (start..end).enumerate() {
            let e = &self.entries[i];
            let col = if i == self.list.selected { ACCENT } else { INK };
            let y = 80 + n as i32 * 20;
            Text::new(&e.title, Point::new(20, y), MonoTextStyle::new(&SPLEEN_8X16, col)).draw(fb).ok();
            let right = format!("{} {}", e.kind.label(), e.modified.map(date_text).unwrap_or_default());
            Text::new(&right, Point::new(WIDTH as i32 - 20 - right.chars().count() as i32 * 8, y), MonoTextStyle::new(&SPLEEN_8X16, DIM)).draw(fb).ok();
        }
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(ProjectsApp::new(ctx.named("nav_speed")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn scratch(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("portamax-projects-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn app_on(root: &Path, autosave: Option<PathBuf>) -> ProjectsApp {
        ProjectsApp::with_paths(root.join("projects"), autosave, Arc::new(crate::util::AtomicF32::new(1.0)))
    }

    fn studio_project(root: &Path, name: &str) {
        spersist::create_empty(&root.join("projects"), name).unwrap();
    }

    /// Dates a project (and the project file inside it) `secs_ago` seconds back.
    fn set_time(path: &Path, secs_ago: u64) {
        let t = SystemTime::now() - Duration::from_secs(secs_ago);
        for p in [path.to_path_buf(), path.join("project.json")] {
            if let Ok(f) = std::fs::File::open(&p) {
                f.set_modified(t).unwrap();
            }
        }
    }

    #[test]
    fn dates_come_out_right() {
        assert_eq!(date_text(UNIX_EPOCH), "1 Jan 1970");
        assert_eq!(date_text(UNIX_EPOCH + Duration::from_secs(1_794_054_538)), "7 Nov 2026");
        assert_eq!(date_time_text(UNIX_EPOCH + Duration::from_secs(951_782_400 + 3600 * 13 + 60 * 20)), "29 Feb 2000 13:20 UTC");
    }

    #[test]
    fn the_list_is_what_is_on_the_card_newest_first() {
        let root = scratch("list");
        studio_project(&root, "Old Song");
        studio_project(&root, "New Song");
        std::fs::create_dir_all(root.join("projects/Sketches")).unwrap();
        std::fs::write(root.join("projects/Sketches/a.wav"), vec![0u8; 2048]).unwrap();
        std::fs::write(root.join("projects/notes.txt"), b"hello").unwrap();
        std::fs::write(root.join("projects/.hidden"), b"x").unwrap();
        set_time(&root.join("projects/Old Song.studio"), 5000);
        set_time(&root.join("projects/New Song.studio"), 100);
        set_time(&root.join("projects/Sketches"), 3000);
        set_time(&root.join("projects/notes.txt"), 9000);
        let app = app_on(&root, None);
        let names: Vec<_> = app.entries().iter().map(|e| (e.title.as_str(), e.kind)).collect();
        assert_eq!(names, vec![("New Song", Kind::Studio), ("Sketches", Kind::Folder), ("Old Song", Kind::Studio), ("notes.txt", Kind::File)]);
        let song = &app.entries()[0];
        assert!(song.loadable && song.info.contains("BPM") && song.info.contains("0 tracks"), "{}", song.info);
        assert_eq!(app.entries()[1].info, "1 item \u{B7} 2 KB");
        assert_eq!(app.entries()[3].info, "5 B");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_studio_folder_without_its_project_file_is_just_a_folder() {
        let root = scratch("broken");
        std::fs::create_dir_all(root.join("projects/Ghost.studio")).unwrap();
        std::fs::create_dir_all(root.join("projects/Bad.studio")).unwrap();
        std::fs::write(root.join("projects/Bad.studio/project.json"), b"{nope").unwrap();
        let mut app = app_on(&root, None);
        let ghost = app.entries().iter().find(|e| e.file == "Ghost.studio").unwrap();
        assert_eq!(ghost.kind, Kind::Folder);
        let bad = app.entries().iter().find(|e| e.file == "Bad.studio").unwrap();
        assert!(bad.kind == Kind::Studio && !bad.loadable);
        app.select_file("Bad.studio");
        app.touch(touch::OPEN, 0);
        assert!(app.take_jump().is_none(), "an unreadable project does not open");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn new_makes_a_real_studio_project_and_never_overwrites() {
        let root = scratch("new");
        let mut app = app_on(&root, None);
        app.touch(touch::NEW, 0);
        app.touch(touch::NEW, 0);
        let titles: Vec<_> = app.entries().iter().map(|e| e.title.clone()).collect();
        assert!(titles.contains(&"Untitled".to_string()) && titles.contains(&"Untitled 2".to_string()), "{titles:?}");
        assert_eq!(app.selected().unwrap().title, "Untitled 2", "the new one is chosen");
        // The file is a project Studio can read.
        let (p, missing) = spersist::load(&root.join("projects/Untitled 2.studio")).unwrap();
        assert_eq!((p.name.as_str(), missing), ("Untitled 2", 0));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn duplicate_copies_everything_and_renames_the_project_inside() {
        let root = scratch("dup");
        studio_project(&root, "Song");
        std::fs::write(root.join("projects/Song.studio/audio/7.wav"), b"sound").unwrap();
        let mut app = app_on(&root, None);
        app.touch(touch::DUPLICATE, 0);
        app.select_file("Song.studio");
        app.touch(touch::DUPLICATE, 0);
        assert!(root.join("projects/Song copy.studio/audio/7.wav").exists());
        assert!(root.join("projects/Song copy 2.studio/project.json").exists());
        assert_eq!(spersist::summary(&root.join("projects/Song copy.studio")).unwrap().name, "Song copy");
        assert_eq!(spersist::summary(&root.join("projects/Song.studio")).unwrap().name, "Song", "the original is untouched");
        std::fs::write(root.join("projects/a.txt"), b"x").unwrap();
        app.scan();
        app.select_file("a.txt");
        app.touch(touch::DUPLICATE, 0);
        assert!(root.join("projects/a copy.txt").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn rename_goes_through_the_keyboard_and_keeps_the_extension() {
        let root = scratch("rename");
        studio_project(&root, "Song");
        std::fs::write(root.join("projects/a.txt"), b"x").unwrap();
        let mut app = app_on(&root, None);
        app.select_file("Song.studio");
        app.touch(touch::RENAME, 0);
        assert!(matches!(app.mode, Mode::Rename(_)));
        assert_eq!(app.extra().mode, 2);
        assert!(!app.extra().kb_keys.is_empty());
        // Back out the old name and type a new one, then tap the OK key.
        let Mode::Rename(kb) = &mut app.mode else { unreachable!() };
        for _ in 0..4 {
            kb.press(crate::keyboard::Key::Back);
        }
        for c in "tune".chars() {
            kb.press(crate::keyboard::Key::Char(c));
        }
        let ok = kb.cells().iter().position(|c| c.label == "OK").unwrap();
        app.touch(touch::KEY, ok as i32);
        assert!(matches!(app.mode, Mode::Browse));
        assert!(root.join("projects/Tune.studio/project.json").exists(), "{:?}", app.entries().iter().map(|e| &e.file).collect::<Vec<_>>());
        assert!(!root.join("projects/Song.studio").exists());
        assert_eq!(spersist::summary(&root.join("projects/Tune.studio")).unwrap().name, "Tune");
        // A plain file keeps its extension; a name that is taken is refused.
        app.select_file("a.txt");
        assert_eq!(app.rename_to("b"), Ok(()));
        assert!(root.join("projects/b.txt").exists());
        studio_project(&root, "Other");
        app.scan();
        app.select_file("Other.studio");
        assert!(app.rename_to("Tune").unwrap_err().contains("already exists"));
        assert!(root.join("projects/Other.studio").exists(), "a refused rename changes nothing");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn delete_asks_first_and_cancel_keeps_the_project() {
        let root = scratch("del");
        studio_project(&root, "Song");
        studio_project(&root, "Keep");
        set_time(&root.join("projects/Keep.studio"), 500);
        let mut app = app_on(&root, None);
        app.select_file("Song.studio");
        app.touch(touch::DELETE, 0);
        assert_eq!(app.extra().mode, 1, "asks again");
        assert!(root.join("projects/Song.studio").exists(), "nothing is gone yet");
        // Other buttons do nothing while asking.
        app.touch(touch::NEW, 0);
        assert_eq!(app.entries().len(), 2);
        app.touch(touch::CANCEL, 0);
        assert_eq!(app.extra().mode, 0);
        assert!(root.join("projects/Song.studio").exists());
        app.touch(touch::DELETE, 0);
        app.touch(touch::CONFIRM_DELETE, 0);
        assert!(!root.join("projects/Song.studio").exists());
        assert!(root.join("projects/Keep.studio").exists());
        assert_eq!(app.entries().len(), 1);
        assert!(app.extra().note.starts_with("Deleted"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_hardware_can_do_everything_the_touch_buttons_do() {
        let root = scratch("hw");
        studio_project(&root, "Song");
        let mut app = app_on(&root, None);
        // Knob 2 three notches on is DELETE; SELECT asks; SELECT again answers CANCEL (the cursor starts there).
        for _ in 0..3 {
            app.tick(&Input { knob2: 1, ..Default::default() });
        }
        assert_eq!(app.extra().focus, 3);
        app.tick(&Input { nav_select: true, ..Default::default() });
        assert_eq!(app.extra().mode, 1);
        app.tick(&Input { nav_select: true, ..Default::default() });
        assert_eq!(app.extra().mode, 0);
        assert!(root.join("projects/Song.studio").exists(), "cancelled");
        // Ask again, move the cursor to DELETE, confirm.
        app.tick(&Input { nav_select: true, ..Default::default() });
        app.tick(&Input { knob2: 1, ..Default::default() });
        assert_eq!(app.extra().focus, 1);
        app.tick(&Input { nav_select: true, ..Default::default() });
        assert!(!root.join("projects/Song.studio").exists());
        // F3 is NEW.
        app.toggle_running();
        assert_eq!(app.entries().len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn open_hands_the_project_to_studio() {
        let root = scratch("open");
        studio_project(&root, "Song For Studio");
        let mut app = app_on(&root, None);
        let _ = crate::apps::studio::take_requested_project();
        app.touch(touch::OPEN, 0);
        assert_eq!(app.take_jump().as_deref(), Some("Studio"));
        assert_eq!(crate::apps::studio::take_requested_project().as_deref(), Some("Song For Studio"));
        // A folder cannot be opened by Studio: the screen says so and nothing is requested.
        std::fs::create_dir_all(root.join("projects/Plain")).unwrap();
        app.scan();
        app.select_file("Plain");
        assert!(!app.extra().can_open);
        app.touch(touch::OPEN, 0);
        assert!(app.take_jump().is_none() && crate::apps::studio::take_requested_project().is_none());
        assert!(app.extra().note.contains("Files"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn save_session_keeps_the_autosave_as_a_project() {
        let root = scratch("session");
        let auto = root.join("saves/studio/autosave.studio");
        let mut p = crate::apps::studio::model::Project::default();
        p.name = "Late Night".into();
        spersist::save(&p, &auto).unwrap();
        let mut app = app_on(&root, Some(auto.clone()));
        assert!(app.extra().can_session);
        app.touch(touch::SESSION, 0);
        app.touch(touch::SESSION, 0);
        assert!(root.join("projects/Late Night.studio/project.json").exists());
        assert!(root.join("projects/Late Night 2.studio/project.json").exists(), "a second save does not overwrite the first");
        assert!(auto.join("project.json").exists(), "the autosave stays where it was");
        let other = scratch("nosession");
        assert!(!app_on(&other, None).extra().can_session);
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(other);
    }

    #[test]
    fn the_window_scrolls_and_the_panel_state_is_consistent() {
        let root = scratch("scroll");
        for i in 0..12 {
            std::fs::create_dir_all(root.join(format!("projects/P{i:02}"))).unwrap();
            set_time(&root.join(format!("projects/P{i:02}")), 100 + i as u64 * 10);
        }
        let mut app = app_on(&root, None);
        let x = app.extra();
        assert_eq!((x.count, x.rows.len() as i32, x.first, x.selected), (12, 5, 0, 0));
        app.touch(touch::SCROLL, 1);
        app.touch(touch::SCROLL, 1);
        app.touch(touch::SCROLL, 1);
        let x = app.extra();
        assert_eq!(x.selected, 11, "page down stops at the last project");
        assert_eq!(x.first, 7);
        assert!(x.rows.last().unwrap().selected);
        // A tap on a row chooses that project, whatever the window is.
        app.touch(touch::ROW, 1);
        assert_eq!(app.list.selected, 8);
        // The legacy list rows and the panel agree.
        assert_eq!(app.slint_rows().len(), 12);
        assert_eq!(app.slint_selected(), 8);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_panel_colours_read_on_the_flavour_surfaces() {
        // The colours flavour_tape_projects.slint adds beyond the flavour's own (tags and the delete outline) sit on
        // the flavour's background and well; text must reach 4.5:1 there.
        let f = crate::flavour::lookup("projects").expect("Projects has a flavour");
        for (name, c) in [("studio tag", 0xFF7A59u32), ("folder tag", 0x7FD0C4), ("file tag", 0xD8C9A6), ("delete", 0xFF8A78)] {
            for (sname, s) in [("bg", f.bg), ("well", f.well)] {
                assert!(crate::flavour::contrast(c, s) >= 4.5, "{name} on {sname}: {:.2}", crate::flavour::contrast(c, s));
            }
        }
        assert!(crate::flavour::contrast(f.ink, f.bg) >= 4.5 && crate::flavour::contrast(f.dim, f.well) >= 4.5);
        // The primary button is text in the well colour on the accent.
        assert!(crate::flavour::contrast(f.well, f.accent) >= 4.5, "{:.2}", crate::flavour::contrast(f.well, f.accent));
    }
}
