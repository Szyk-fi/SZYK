//! The capture library: every `.nam` capture (and AIDA-X / RTNeural `.json` model) the app can find, checked,
//! described, searchable, with favourites and recents.
//!
//! Where captures live: `sd/nam/` and its sub-folders (up to `MAX_DEPTH` deep; `sd/nam/ir/` is for cabinet impulse
//! responses and is not scanned for captures), the older `sd/amp/models/`, and the two small models that ship in
//! `assets/amp/models` (the FACTORY group). Nothing else is bundled: captures are third-party recordings with their own
//! licences (see `assets/amp/README-sd-nam.txt`, which is also written to `sd/nam/README.txt` on first run).
//!
//! The scan is plain blocking code meant to run on a background thread (`AmpApp::rescan` does that); it never touches
//! the audio thread. Each file is read, its JSON header is checked (version, architecture, sample rate, metadata)
//! and the model is parsed by the real core (`nam::parse`, which checks the weight count exactly) and dropped again, so
//! "OK" means "the core can build this". A file that cannot be used is kept in the list with a reason:
//!
//! * `Unsupported`: well formed, but the core does not run it (ConvNet / Linear, the newer A2 WaveNet features, a
//!   condition network, a multi-channel model, a file over `MAX_BYTES`).
//! * `Corrupt`: not JSON, truncated, no weights, a weight count that does not match the architecture, NaN weights.

use super::{nam, rtn};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Most capture files looked at in one scan (a scan is cut off, and says so, beyond this).
pub const MAX_FILES: usize = 600;
pub const MAX_DEPTH: usize = 6;
/// Largest file read (a standard WaveNet is 0.4 MB).
pub const MAX_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_RECENT: usize = 12;

/// The model of the device's processor used for the cost estimate: Cortex-M55 class at 800 MHz with Helium sustaining
/// about 2 f32 multiply-adds a cycle in a loop like this one.
pub const MCU_MHZ: f32 = 800.0;
pub const MACS_PER_CYCLE: f32 = 2.0;
/// Share of one core a capture alone may use before the library warns, and before it refuses to load it. The cab, the
/// effects and the rest of the system need the remainder.
pub const WARN_AT: f32 = 0.50;
pub const REFUSE_AT: f32 = 0.80;
/// The level, in dBu, taken to be 0 dBFS at the device's guitar input. NAM files record the level their capture was
/// made at (`input_level_dbu`); the difference is the gain that makes the capture see the level it was trained on.
/// This is an assumption (a typical instrument/line input), not a measurement of the Rove's input.
pub const DEVICE_FS_DBU: f32 = 12.0;

/// The text written to `sd/nam/README.txt` and shown in the docs.
pub const README: &str = include_str!("../../../assets/amp/README-sd-nam.txt");

/// Share of one core of the device's processor a capture needs at `rate`.
pub fn mcu_share(macs: u64, rate: f32) -> f32 {
    macs as f32 * rate / (MCU_MHZ * 1e6 * MACS_PER_CYCLE)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Budget {
    Fine,
    Heavy,
    TooHeavy,
}

pub fn budget(share: f32) -> Budget {
    if share > REFUSE_AT {
        Budget::TooHeavy
    } else if share > WARN_AT {
        Budget::Heavy
    } else {
        Budget::Fine
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Ok,
    Unsupported(String),
    Corrupt(String),
}

impl Status {
    pub fn is_ok(&self) -> bool {
        matches!(self, Status::Ok)
    }
    pub fn reason(&self) -> &str {
        match self {
            Status::Ok => "",
            Status::Unsupported(r) | Status::Corrupt(r) => r,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gear {
    Amp,
    Pedal,
    Preamp,
    Di,
    Other,
}

impl Gear {
    #[cfg(test)]
    pub const ALL: [Gear; 5] = [Gear::Amp, Gear::Pedal, Gear::Preamp, Gear::Di, Gear::Other];

    pub fn label(self) -> &'static str {
        match self {
            Gear::Amp => "AMP",
            Gear::Pedal => "PEDAL",
            Gear::Preamp => "PREAMP",
            Gear::Di => "DI",
            Gear::Other => "OTHER",
        }
    }

    /// From the `gear_type` of a NAM file (`amp`, `amp_cab`, `amp_pedal_cab`, `pedal`, `pedal_amp`, `preamp`,
    /// `studio`; anything else, or nothing, is `Other`).
    pub fn from_meta(s: &str) -> Gear {
        match s.trim().to_lowercase().as_str() {
            "amp" | "amp_cab" | "amp_pedal_cab" | "head" | "combo" => Gear::Amp,
            "pedal" | "pedal_amp" | "stompbox" => Gear::Pedal,
            "preamp" | "pre" => Gear::Preamp,
            "di" | "di_box" | "direct" => Gear::Di,
            _ => Gear::Other,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    /// Stable key: the file name for a factory model, the path from the card's root otherwise (`nam/Fender/x.nam`).
    pub id: String,
    pub path: PathBuf,
    pub file: String,
    /// "Factory", or the sub-folder the file sits in ("SD card" for the top of a capture folder).
    pub group: String,
    pub factory: bool,
    pub name: String,
    pub make: String,
    pub model: String,
    pub gear_type: String,
    pub tone: String,
    pub gear: Gear,
    pub arch: String,
    pub version: String,
    pub rate: Option<f32>,
    pub loudness: Option<f32>,
    pub input_dbu: Option<f32>,
    pub output_dbu: Option<f32>,
    pub weights: usize,
    pub macs: u64,
    pub bytes: u64,
    pub status: Status,
    /// Lower-case text the search looks in.
    haystack: String,
}

impl Entry {
    fn blank(path: &Path) -> Entry {
        let file = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
        Entry {
            id: file.clone(),
            path: path.to_path_buf(),
            file,
            group: String::new(),
            factory: false,
            name: String::new(),
            make: String::new(),
            model: String::new(),
            gear_type: String::new(),
            tone: String::new(),
            gear: Gear::Other,
            arch: String::new(),
            version: String::new(),
            rate: None,
            loudness: None,
            input_dbu: None,
            output_dbu: None,
            weights: 0,
            macs: 0,
            bytes: 0,
            status: Status::Ok,
            haystack: String::new(),
        }
    }

    fn finish(&mut self) {
        if self.name.is_empty() {
            self.name = [self.make.as_str(), self.model.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ");
        }
        if self.name.is_empty() {
            self.name = Path::new(&self.file).file_stem().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
        }
        self.gear = Gear::from_meta(&self.gear_type);
        self.haystack = [&self.name, &self.make, &self.model, &self.file, &self.group, &self.tone, &self.gear_type, self.gear.label()].iter().map(|s| s.to_lowercase()).collect::<Vec<_>>().join(" ");
    }

    /// The rate the capture runs at (what the file says, else the device's usual 48 kHz).
    pub fn model_rate(&self) -> f32 {
        self.rate.filter(|r| r.is_finite() && *r > 4000.0).unwrap_or(48_000.0)
    }

    /// Share of one core of the device's processor the capture needs (0 for a file that cannot run).
    pub fn cost(&self) -> f32 {
        if self.status.is_ok() { mcu_share(self.macs, self.model_rate()) } else { 0.0 }
    }

    pub fn budget(&self) -> Budget {
        budget(self.cost())
    }

    /// One line saying why the budget matters, empty when it does not.
    pub fn budget_note(&self) -> String {
        match self.budget() {
            Budget::Fine => String::new(),
            Budget::Heavy => format!("Heavy: needs {:.0}% of the real-time budget (warning above {:.0}%)", self.cost() * 100.0, WARN_AT * 100.0),
            Budget::TooHeavy => format!("Too heavy: needs {:.0}% of the real-time budget, the limit is {:.0}%", self.cost() * 100.0, REFUSE_AT * 100.0),
        }
    }

    /// Why this entry cannot be loaded, or `None` when it can.
    pub fn refusal(&self) -> Option<String> {
        match &self.status {
            Status::Ok if self.budget() == Budget::TooHeavy => Some(self.budget_note()),
            Status::Ok => None,
            Status::Unsupported(r) => Some(format!("Unsupported: {r}")),
            Status::Corrupt(r) => Some(format!("Corrupt: {r}")),
        }
    }

    /// Gain in dB that makes the capture see the input level it was made at (0 when the file does not say).
    pub fn input_gain_db(&self) -> f32 {
        match self.input_dbu {
            Some(l) if l.is_finite() => (l - DEVICE_FS_DBU).clamp(-12.0, 12.0),
            _ => 0.0,
        }
    }

    /// Output gain that brings the capture to the common loudness (-18 dB), 1 when the file does not say.
    pub fn output_gain(&self) -> f32 {
        match self.loudness {
            Some(l) if l.is_finite() => 10f32.powf(((-18.0 - l) / 20.0).clamp(-0.9, 0.9)),
            _ => 1.0,
        }
    }

    /// "Make Model" as far as the file says.
    pub fn gear_line(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        for s in [self.make.as_str(), self.model.as_str()] {
            if !s.is_empty() {
                parts.push(s);
            }
        }
        parts.join(" ")
    }
}

fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(60).collect()
}

fn meta_str(meta: Option<&Value>, key: &str) -> String {
    meta.and_then(|m| m.get(key)).and_then(|v| v.as_str()).map(clean).unwrap_or_default()
}

fn meta_num(meta: Option<&Value>, key: &str) -> Option<f32> {
    meta.and_then(|m| m.get(key)).and_then(|v| v.as_f64()).filter(|v| v.is_finite()).map(|v| v as f32)
}

/// Does a parse error mean "valid file, not something this core runs" rather than "damaged file"?
fn is_unsupported(err: &str) -> bool {
    ["not supported", "out of range", "too large", "does not match the previous", "must take one input", "must have a head size"].iter().any(|k| err.contains(k))
}

/// Check one file. `None` for a `.json` that is not a model at all (a stray settings file is not a problem).
pub fn inspect(path: &Path) -> Option<Entry> {
    let mut e = Entry::blank(path);
    let is_json = path.extension().map(|x| x.eq_ignore_ascii_case("json")).unwrap_or(false);
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(err) => {
            e.status = Status::Corrupt(format!("cannot read: {err}"));
            e.finish();
            return Some(e);
        }
    };
    e.bytes = meta.len();
    if meta.len() == 0 {
        e.status = Status::Corrupt("the file is empty".into());
        e.finish();
        return Some(e);
    }
    if meta.len() > MAX_BYTES {
        e.status = Status::Unsupported(format!("the file is {} MB, the limit is {} MB", meta.len() / (1024 * 1024), MAX_BYTES / (1024 * 1024)));
        e.finish();
        return Some(e);
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(err) => {
            e.status = Status::Corrupt(format!("cannot read: {err}"));
            e.finish();
            return Some(e);
        }
    };
    let v: Value = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(err) => {
            if is_json {
                return None;
            }
            e.status = Status::Corrupt(format!("not valid JSON ({err})"));
            e.finish();
            return Some(e);
        }
    };
    if v.get("architecture").is_some() {
        inspect_nam(&mut e, &v);
    } else if v.get("layers").is_some() && v.get("in_shape").is_some() {
        inspect_rtn(&mut e, &v);
    } else if is_json {
        return None;
    } else {
        e.status = Status::Corrupt("not a Neural Amp Modeler file (no architecture field)".into());
    }
    e.finish();
    Some(e)
}

fn inspect_nam(e: &mut Entry, v: &Value) {
    let m = v.get("metadata").filter(|m| m.is_object());
    e.name = meta_str(m, "name");
    e.make = meta_str(m, "gear_make");
    e.model = meta_str(m, "gear_model");
    e.gear_type = meta_str(m, "gear_type").to_lowercase();
    e.tone = meta_str(m, "tone_type").to_lowercase();
    e.loudness = meta_num(m, "loudness");
    e.input_dbu = meta_num(m, "input_level_dbu");
    e.output_dbu = meta_num(m, "output_level_dbu");
    e.version = v.get("version").and_then(|x| x.as_str()).map(clean).unwrap_or_default();
    e.rate = v.get("sample_rate").and_then(|x| x.as_f64()).map(|x| x as f32);
    let arch = v.get("architecture").and_then(|a| a.as_str()).unwrap_or("").to_string();
    e.arch = if e.version.is_empty() { format!("NAM {arch}") } else { format!("NAM {arch} v{}", e.version) };
    if let Some(r) = e.rate {
        if !r.is_finite() || !(8_000.0..=384_000.0).contains(&r) {
            e.status = Status::Corrupt(format!("sample rate {r} is not plausible"));
            return;
        }
    }
    if arch.is_empty() {
        e.status = Status::Corrupt("the architecture is not a name".into());
        return;
    }
    if arch != "WaveNet" && arch != "LSTM" {
        e.status = Status::Unsupported(format!("architecture {arch} is not supported (WaveNet and LSTM are)"));
        return;
    }
    if !v.get("weights").map(|w| w.is_array()).unwrap_or(false) {
        e.status = Status::Corrupt("the file has no weights list".into());
        return;
    }
    if !v.get("config").map(|c| c.is_object()).unwrap_or(false) {
        e.status = Status::Corrupt("the file has no config".into());
        return;
    }
    match nam::parse(v) {
        Ok((_core, info)) => {
            e.weights = info.weights;
            e.macs = info.macs;
        }
        Err(err) => {
            e.status = if is_unsupported(&err) { Status::Unsupported(err) } else { Status::Corrupt(err) };
        }
    }
}

fn inspect_rtn(e: &mut Entry, v: &Value) {
    let m = v.get("model_data").filter(|m| m.is_object());
    e.name = meta_str(m, "name");
    match rtn::parse(v) {
        Ok(r) => {
            e.arch = r.kind.clone();
            e.weights = r.weights;
            e.macs = r.macs;
            e.rate = r.sample_rate;
        }
        Err(err) => {
            e.arch = "AIDA-X / RTNeural".into();
            e.status = if is_unsupported(&err) { Status::Unsupported(err) } else { Status::Corrupt(err) };
        }
    }
}

/// One place to look for captures.
#[derive(Clone, Debug)]
pub struct Source {
    pub dir: PathBuf,
    /// Ids are paths relative to this folder (for a factory source, just the file name).
    pub base: PathBuf,
    pub factory: bool,
    /// Sub-folder names (lower-case) not to enter.
    pub skip: Vec<String>,
}

#[derive(Default, Debug)]
pub struct Scan {
    pub entries: Vec<Entry>,
    /// The scan stopped at `MAX_FILES`.
    pub truncated: bool,
}

pub fn scan(sources: &[Source]) -> Scan {
    let mut out = Scan::default();
    let mut seen = 0usize;
    for s in sources {
        walk(s, &s.dir, 0, &mut seen, &mut out);
    }
    out
}

fn walk(s: &Source, dir: &Path, depth: usize, seen: &mut usize, out: &mut Scan) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut items: Vec<(String, PathBuf, bool)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                return None;
            }
            // `file_type` does not follow links, so a link to a folder cannot make a loop.
            let ft = e.file_type().ok()?;
            Some((name, e.path(), ft.is_dir()))
        })
        .collect();
    // files first, then folders
    items.sort_by_key(|(n, _, d)| (*d, n.to_lowercase()));
    for (name, path, is_dir) in items {
        if out.truncated {
            return;
        }
        if is_dir {
            if depth < MAX_DEPTH && !s.skip.iter().any(|k| *k == name.to_lowercase()) {
                walk(s, &path, depth + 1, seen, out);
            }
            continue;
        }
        let ext_ok = path.extension().map(|x| x.eq_ignore_ascii_case("nam") || x.eq_ignore_ascii_case("json")).unwrap_or(false);
        if !ext_ok {
            continue;
        }
        if *seen >= MAX_FILES {
            out.truncated = true;
            return;
        }
        *seen += 1;
        let Some(mut e) = inspect(&path) else { continue };
        let rel = path.strip_prefix(&s.base).unwrap_or(&path);
        let rel_s = rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/");
        let parent = rel.parent().map(|p| p.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/")).unwrap_or_default();
        e.factory = s.factory;
        if s.factory {
            e.id = e.file.clone();
            e.group = "Factory".into();
        } else {
            e.id = rel_s;
            e.group = match parent.as_str() {
                "" | "nam" => "SD card".into(),
                p => p.strip_prefix("nam/").unwrap_or(p).to_string(),
            };
        }
        e.finish();
        out.entries.push(e);
    }
}

// ------------------------------------------------------------------------------------------ browsing

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chip {
    All,
    Amp,
    Pedal,
    Preamp,
    Di,
    Other,
    Fav,
    Recent,
    Issues,
}

impl Chip {
    /// The order the chips are drawn, and the hardware knob steps, in.
    pub const ORDER: [Chip; 9] = [Chip::All, Chip::Amp, Chip::Pedal, Chip::Preamp, Chip::Di, Chip::Other, Chip::Fav, Chip::Recent, Chip::Issues];

    pub fn label(self) -> &'static str {
        match self {
            Chip::All => "ALL",
            Chip::Amp => "AMP",
            Chip::Pedal => "PEDAL",
            Chip::Preamp => "PREAMP",
            Chip::Di => "DI",
            Chip::Other => "OTHER",
            Chip::Fav => "FAVS",
            Chip::Recent => "RECENT",
            Chip::Issues => "ISSUES",
        }
    }

    pub fn step(self, d: i32) -> Chip {
        let at = Chip::ORDER.iter().position(|c| *c == self).unwrap_or(0) as i32;
        Chip::ORDER[(at + d.signum()).rem_euclid(Chip::ORDER.len() as i32) as usize]
    }

    fn name(self) -> &'static str {
        self.label()
    }

    fn from_name(s: &str) -> Chip {
        Chip::ORDER.iter().copied().find(|c| c.name() == s).unwrap_or(Chip::All)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Name,
    Gear,
    Cost,
    Recent,
}

impl Sort {
    pub const ORDER: [Sort; 4] = [Sort::Name, Sort::Gear, Sort::Cost, Sort::Recent];

    pub fn label(self) -> &'static str {
        match self {
            Sort::Name => "NAME",
            Sort::Gear => "GEAR",
            Sort::Cost => "COST",
            Sort::Recent => "RECENT",
        }
    }

    pub fn step(self, d: i32) -> Sort {
        let at = Sort::ORDER.iter().position(|c| *c == self).unwrap_or(0) as i32;
        Sort::ORDER[(at + d.signum()).rem_euclid(Sort::ORDER.len() as i32) as usize]
    }

    fn from_name(s: &str) -> Sort {
        Sort::ORDER.iter().copied().find(|c| c.label() == s).unwrap_or(Sort::Name)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    pub text: String,
    pub chip: Chip,
    pub sort: Sort,
}

impl Default for Query {
    fn default() -> Query {
        Query { text: String::new(), chip: Chip::All, sort: Sort::Name }
    }
}

#[derive(Default, Debug)]
pub struct Library {
    pub entries: Vec<Entry>,
    pub favs: Vec<String>,
    pub recent: Vec<String>,
    pub truncated: bool,
}

impl Library {
    pub fn find(&self, id: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.id == id)
    }

    /// Entry for a name stored in a rig: the id, else the first entry with that file name.
    pub fn find_stored(&self, name: &str) -> Option<usize> {
        self.find(name).or_else(|| {
            let file = name.rsplit('/').next().unwrap_or(name);
            self.entries.iter().position(|e| e.file == file)
        })
    }

    pub fn is_fav(&self, id: &str) -> bool {
        self.favs.iter().any(|f| f == id)
    }

    /// Flip the favourite flag; returns the new state.
    pub fn toggle_fav(&mut self, id: &str) -> bool {
        if let Some(p) = self.favs.iter().position(|f| f == id) {
            self.favs.remove(p);
            false
        } else {
            self.favs.push(id.to_string());
            true
        }
    }

    pub fn touch_recent(&mut self, id: &str) {
        self.recent.retain(|r| r != id);
        self.recent.insert(0, id.to_string());
        self.recent.truncate(MAX_RECENT);
    }

    pub fn issues(&self) -> usize {
        self.entries.iter().filter(|e| !e.status.is_ok()).count()
    }

    /// Indices into `entries` for a query, in display order. Entries with problems stay in the list (so the reason
    /// can be read) but sort after the usable ones.
    pub fn view(&self, q: &Query) -> Vec<usize> {
        let terms: Vec<String> = q.text.split_whitespace().map(|t| t.to_lowercase()).collect();
        let mut idx: Vec<usize> = (0..self.entries.len())
            .filter(|&i| {
                let e = &self.entries[i];
                let chip_ok = match q.chip {
                    Chip::All => true,
                    Chip::Amp => e.status.is_ok() && e.gear == Gear::Amp,
                    Chip::Pedal => e.status.is_ok() && e.gear == Gear::Pedal,
                    Chip::Preamp => e.status.is_ok() && e.gear == Gear::Preamp,
                    Chip::Di => e.status.is_ok() && e.gear == Gear::Di,
                    Chip::Other => e.status.is_ok() && e.gear == Gear::Other,
                    Chip::Fav => self.is_fav(&e.id),
                    Chip::Recent => self.recent.contains(&e.id),
                    Chip::Issues => !e.status.is_ok(),
                };
                chip_ok && terms.iter().all(|t| e.haystack.contains(t.as_str()))
            })
            .collect();
        let rank = |id: &str| self.recent.iter().position(|r| r == id).unwrap_or(usize::MAX);
        idx.sort_by(|&a, &b| {
            let (x, y) = (&self.entries[a], &self.entries[b]);
            let bad = (!x.status.is_ok()).cmp(&(!y.status.is_ok()));
            let name = || x.name.to_lowercase().cmp(&y.name.to_lowercase()).then_with(|| x.id.cmp(&y.id));
            bad.then_with(|| match q.sort {
                Sort::Name => name(),
                Sort::Gear => (x.gear as usize).cmp(&(y.gear as usize)).then_with(name),
                Sort::Cost => x.macs.cmp(&y.macs).then_with(name),
                Sort::Recent => rank(&x.id).cmp(&rank(&y.id)).then_with(name),
            })
        });
        idx
    }

    // -------------------------------------------------------------------------------------- persistence
    /// Favourites, recents and the last sort / chip, from `library.json` in the capture folder.
    pub fn load_state(&mut self, dir: &Path) -> Query {
        let mut q = Query::default();
        let Some(v) = std::fs::read_to_string(dir.join("library.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return q };
        let list = |k: &str| -> Vec<String> { v.get(k).and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|s| s.as_str().map(|s| s.chars().take(200).collect())).collect()).unwrap_or_default() };
        self.favs = list("favourites");
        self.favs.truncate(500);
        self.recent = list("recent");
        self.recent.truncate(MAX_RECENT);
        q.sort = Sort::from_name(v.get("sort").and_then(|s| s.as_str()).unwrap_or(""));
        q.chip = Chip::from_name(v.get("filter").and_then(|s| s.as_str()).unwrap_or(""));
        q
    }

    pub fn save_state(&self, dir: &Path, q: &Query) {
        let text = match serde_json::to_string_pretty(&json!({ "format": "rove-nam-library", "version": 1, "favourites": self.favs, "recent": self.recent, "sort": q.sort.label(), "filter": q.chip.label() })) {
            Ok(t) => t,
            Err(_) => return,
        };
        if std::fs::create_dir_all(dir).is_err() {
            return;
        }
        let tmp = dir.join("library.json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, dir.join("library.json"));
        }
    }
}

/// The folders and the README a card gets on first use. Existing files are never overwritten. Returns whether the
/// README was written now.
pub fn ensure_layout(nam_dir: &Path) -> bool {
    let _ = std::fs::create_dir_all(nam_dir.join("ir"));
    let readme = nam_dir.join("README.txt");
    if readme.exists() {
        return false;
    }
    std::fs::write(&readme, README).is_ok()
}

/// The places captures are looked for, for a card at `sd` and the bundled folder `bundle` (`assets/amp`).
pub fn sources(sd: &Path, bundle: &Path) -> Vec<Source> {
    let models = bundle.join("models");
    vec![
        Source { dir: models.clone(), base: models, factory: true, skip: Vec::new() },
        Source { dir: sd.join("nam"), base: sd.to_path_buf(), factory: false, skip: vec!["ir".into()] },
        Source { dir: sd.join("amp").join("models"), base: sd.to_path_buf(), factory: false, skip: Vec::new() },
    ]
}

#[cfg(test)]
pub mod tests {
    use super::super::nam::tests::{data, read_json};
    use super::*;

    pub fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rove-nam-lib-{tag}-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    pub fn put(path: &Path, v: &Value) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, serde_json::to_vec(v).unwrap()).unwrap();
    }

    pub fn with_meta(mut v: Value, meta: Value) -> Value {
        v["metadata"] = meta;
        v
    }

    /// A card with good, corrupt and unsupported captures in nested folders. Returns the card root.
    pub fn card(tag: &str) -> PathBuf {
        let sd = temp(tag);
        fill_card(&sd);
        sd
    }

    pub fn fill_card(sd: &Path) {
        let nam = sd.join("nam");
        let lstm = read_json("ref_softclip_lstm16.nam");
        let wave = read_json("wavenet_a1_standard.nam");
        put(&nam.join("Crunchy Amp.nam"), &with_meta(wave.clone(), json!({"name": "Crunchy Amp", "gear_make": "Acme", "gear_model": "Plexi 50", "gear_type": "amp", "tone_type": "crunch", "loudness": -14.0, "input_level_dbu": 9.0})));
        put(&nam.join("Fender").join("clean").join("Twin Clean.nam"), &with_meta(lstm.clone(), json!({"name": "Twin Clean", "gear_make": "Fender", "gear_model": "Twin", "gear_type": "amp_cab", "tone_type": "clean"})));
        put(&nam.join("pedals").join("Green Drive.nam"), &with_meta(lstm.clone(), json!({"name": "Green Drive", "gear_type": "pedal", "tone_type": "overdrive", "loudness": -20.0})));
        put(&nam.join("pedals").join("Pre One.nam"), &with_meta(lstm.clone(), json!({"name": "Pre One", "gear_type": "preamp"})));
        put(&nam.join("pedals").join("Plain Box.nam"), &with_meta(lstm.clone(), json!({"name": "Plain Box", "gear_type": "di"})));
        let mut bare = lstm.clone();
        bare.as_object_mut().unwrap().remove("metadata");
        put(&nam.join("Mystery.nam"), &bare);
        // unsupported: a ConvNet, and a WaveNet that uses the newer per-layer kernel sizes
        let mut convnet = lstm.clone();
        convnet["architecture"] = json!("ConvNet");
        put(&nam.join("bad").join("Conv Thing.nam"), &convnet);
        let mut a2 = wave.clone();
        a2["config"]["layers"][0]["kernel_sizes"] = json!([3, 3, 3]);
        put(&nam.join("bad").join("Newer A2.nam"), &a2);
        // corrupt: truncated JSON, a wrong weight count, NaN-ish (null) weights, an empty file, not JSON at all
        let text = std::fs::read(data("wavenet_a1_standard.nam")).unwrap();
        std::fs::create_dir_all(nam.join("bad")).unwrap();
        std::fs::write(nam.join("bad").join("Truncated.nam"), &text[..text.len() / 2]).unwrap();
        let mut short = wave.clone();
        short["weights"].as_array_mut().unwrap().pop();
        put(&nam.join("bad").join("Short Weights.nam"), &short);
        std::fs::write(nam.join("bad").join("Empty.nam"), b"").unwrap();
        std::fs::write(nam.join("bad").join("Notes.nam"), b"this is not a capture").unwrap();
        // not captures at all: a stray settings file, an IR folder, a hidden file
        put(&nam.join("settings.json"), &json!({"volume": 3}));
        std::fs::create_dir_all(nam.join("ir")).unwrap();
        put(&nam.join("ir").join("Not A Capture.nam"), &lstm);
        put(&nam.join(".hidden.nam"), &lstm);
        // the older folder
        put(&sd.join("amp").join("models").join("Legacy Fuzz.nam"), &with_meta(lstm, json!({"name": "Legacy Fuzz", "gear_type": "pedal"})));
    }

    pub fn scan_card(sd: &Path) -> Scan {
        scan(&sources(sd, &Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("amp")))
    }

    fn by_file<'a>(s: &'a Scan, file: &str) -> &'a Entry {
        s.entries.iter().find(|e| e.file == file).unwrap_or_else(|| panic!("{file} not in {:?}", s.entries.iter().map(|e| &e.file).collect::<Vec<_>>()))
    }

    #[test]
    fn a_scan_finds_good_files_and_flags_corrupt_and_unsupported_ones_with_a_reason() {
        let sd = card("scan");
        let s = scan_card(&sd);
        for f in ["Crunchy Amp.nam", "Twin Clean.nam", "Green Drive.nam", "Pre One.nam", "Plain Box.nam", "Mystery.nam", "Legacy Fuzz.nam"] {
            assert_eq!(by_file(&s, f).status, Status::Ok, "{f}");
        }
        for f in ["Conv Thing.nam", "Newer A2.nam"] {
            let e = by_file(&s, f);
            assert!(matches!(e.status, Status::Unsupported(_)), "{f}: {:?}", e.status);
            assert!(e.status.reason().contains("not supported"), "{f}: {}", e.status.reason());
        }
        assert!(by_file(&s, "Newer A2.nam").status.reason().contains("kernel_sizes"));
        for f in ["Truncated.nam", "Short Weights.nam", "Empty.nam", "Notes.nam"] {
            let e = by_file(&s, f);
            assert!(matches!(e.status, Status::Corrupt(_)), "{f}: {:?}", e.status);
            assert!(!e.status.reason().is_empty());
        }
        assert!(by_file(&s, "Empty.nam").status.reason().contains("empty"));
        assert!(by_file(&s, "Short Weights.nam").status.reason().contains("weights"));
        // the factory models are in, and the things that are not captures are not
        assert!(s.entries.iter().filter(|e| e.factory).count() >= 2);
        assert!(s.entries.iter().all(|e| e.file != "settings.json" && e.file != "Not A Capture.nam" && e.file != ".hidden.nam"));
        assert!(!s.truncated);
        // every flagged entry refuses to load; every good light one does not
        assert!(by_file(&s, "Notes.nam").refusal().unwrap().starts_with("Corrupt"));
        assert!(by_file(&s, "Conv Thing.nam").refusal().unwrap().starts_with("Unsupported"));
        assert!(by_file(&s, "Twin Clean.nam").refusal().is_none());
        let _ = std::fs::remove_dir_all(sd);
    }

    #[test]
    fn the_header_is_read_into_the_entry_and_sub_folders_become_groups() {
        let sd = card("meta");
        let s = scan_card(&sd);
        let c = by_file(&s, "Crunchy Amp.nam");
        assert_eq!((c.name.as_str(), c.make.as_str(), c.model.as_str(), c.gear, c.tone.as_str()), ("Crunchy Amp", "Acme", "Plexi 50", Gear::Amp, "crunch"));
        assert_eq!((c.loudness, c.input_dbu), (Some(-14.0), Some(9.0)));
        assert!(c.arch.starts_with("NAM WaveNet v"), "{}", c.arch);
        assert!(c.weights > 10_000 && c.macs > 10_000 && c.bytes > 0);
        assert_eq!(c.id, "nam/Crunchy Amp.nam");
        assert_eq!(c.group, "SD card");
        let t = by_file(&s, "Twin Clean.nam");
        assert_eq!((t.id.as_str(), t.group.as_str(), t.gear), ("nam/Fender/clean/Twin Clean.nam", "Fender/clean", Gear::Amp));
        assert_eq!(by_file(&s, "Green Drive.nam").gear, Gear::Pedal);
        assert_eq!(by_file(&s, "Pre One.nam").gear, Gear::Preamp);
        assert_eq!(by_file(&s, "Plain Box.nam").gear, Gear::Di);
        let m = by_file(&s, "Mystery.nam");
        assert_eq!((m.gear, m.name.as_str()), (Gear::Other, "Mystery"), "no metadata: the name falls back to the file name");
        assert_eq!(by_file(&s, "Legacy Fuzz.nam").id, "amp/models/Legacy Fuzz.nam");
        let f = s.entries.iter().find(|e| e.factory).unwrap();
        assert_eq!((f.group.as_str(), f.id.as_str()), ("Factory", f.file.as_str()));
        let _ = std::fs::remove_dir_all(sd);
    }

    #[test]
    fn search_filter_and_sort_work_on_the_scanned_card() {
        let sd = card("query");
        let s = scan_card(&sd);
        assert!(s.entries.iter().any(|e| e.factory));
        let mut lib = Library { entries: s.entries.into_iter().filter(|e| !e.factory).collect(), ..Default::default() };
        let names = |lib: &Library, q: &Query| -> Vec<String> { lib.view(q).into_iter().map(|i| lib.entries[i].file.clone()).collect() };
        let all = names(&lib, &Query::default());
        assert_eq!(all.len(), lib.entries.len());
        // usable entries come first; problems sink to the end
        let first_bad = lib.view(&Query::default()).iter().position(|&i| !lib.entries[i].status.is_ok()).unwrap();
        assert!(lib.view(&Query::default())[first_bad..].iter().all(|&i| !lib.entries[i].status.is_ok()));
        // search: by name, by make, by model, case-insensitive, all terms must match
        let q = |t: &str| Query { text: t.into(), ..Default::default() };
        assert_eq!(names(&lib, &q("crunchy")), ["Crunchy Amp.nam"]);
        assert_eq!(names(&lib, &q("FENDER")), ["Twin Clean.nam"]);
        assert_eq!(names(&lib, &q("plexi acme")), ["Crunchy Amp.nam"]);
        assert_eq!(names(&lib, &q("overdrive")), ["Green Drive.nam"], "tone type is searched");
        assert!(names(&lib, &q("zzzz")).is_empty());
        assert!(names(&lib, &q("crunchy fender")).is_empty());
        // gear chips only show usable captures of that kind
        let chip = |c: Chip| Query { chip: c, ..Default::default() };
        let amps = names(&lib, &chip(Chip::Amp));
        assert_eq!(amps, ["Crunchy Amp.nam", "Twin Clean.nam"]);
        assert_eq!(names(&lib, &chip(Chip::Pedal)), ["Green Drive.nam", "Legacy Fuzz.nam"]);
        assert_eq!(names(&lib, &chip(Chip::Preamp)), ["Pre One.nam"]);
        assert_eq!(names(&lib, &chip(Chip::Di)), ["Plain Box.nam"]);
        let other = names(&lib, &chip(Chip::Other));
        assert!(other.contains(&"Mystery.nam".to_string()) && other.iter().all(|f| lib.entries.iter().find(|e| &e.file == f).unwrap().status.is_ok()));
        let issues = names(&lib, &chip(Chip::Issues));
        assert_eq!(issues.len(), 6, "{issues:?}");
        // search and chip together
        assert_eq!(names(&lib, &Query { text: "clean".into(), chip: Chip::Amp, ..Default::default() }), ["Twin Clean.nam"]);
        // sorts
        let sorted = |s: Sort| names(&lib, &Query { sort: s, ..Default::default() });
        let by_name = sorted(Sort::Name);
        let good: Vec<&String> = by_name.iter().take(by_name.len() - 6).collect();
        let lower: Vec<String> = good.iter().map(|f| lib.entries.iter().find(|e| &e.file == *f).unwrap().name.to_lowercase()).collect();
        let mut want = lower.clone();
        want.sort();
        assert_eq!(lower, want, "name order");
        let by_cost = sorted(Sort::Cost);
        let macs: Vec<u64> = by_cost.iter().take(by_cost.len() - 6).map(|f| lib.entries.iter().find(|e| &e.file == f).unwrap().macs).collect();
        assert!(macs.windows(2).all(|w| w[0] <= w[1]), "cost order {macs:?}");
        assert!(macs[0] < *macs.last().unwrap(), "the LSTM is cheaper than the WaveNet");
        let by_gear = sorted(Sort::Gear);
        let gears: Vec<usize> = by_gear.iter().take(by_gear.len() - 6).map(|f| lib.entries.iter().find(|e| &e.file == f).unwrap().gear as usize).collect();
        assert!(gears.windows(2).all(|w| w[0] <= w[1]), "gear order {gears:?}");
        lib.touch_recent("nam/Fender/clean/Twin Clean.nam");
        lib.touch_recent("nam/Crunchy Amp.nam");
        assert_eq!(names(&lib, &Query { sort: Sort::Recent, ..Default::default() })[..2], ["Crunchy Amp.nam", "Twin Clean.nam"]);
        assert_eq!(names(&lib, &chip(Chip::Recent)), ["Crunchy Amp.nam", "Twin Clean.nam"]);
        let _ = std::fs::remove_dir_all(sd);
    }

    /// A WaveNet with `layers` dilated layers of `ch` channels (kernel 3), deterministic small weights, built to the
    /// exact weight count the format needs. Its cost is about `layers * (3 ch^2 + ch^2 + 3 ch)` multiply-adds a sample.
    pub fn synth_wavenet(ch: usize, layers: usize, meta: Value) -> Value {
        let k = 3;
        let dils: Vec<usize> = (0..layers).map(|i| 1usize << (i % 9)).collect();
        let mut n = ch + 1;
        n += layers * (ch * ch * k + ch + ch + ch * ch + ch);
        n += ch;
        let mut seed = 12345u32;
        let mut w: Vec<f64> = (0..n)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                ((seed >> 8) as f64 / 16_777_216.0 - 0.5) * 0.5
            })
            .collect();
        let last = w.len() - 1;
        w[last] = 0.05;
        json!({
            "version": "0.5.4",
            "architecture": "WaveNet",
            "config": {"layers": [{"input_size": 1, "condition_size": 1, "head_size": 1, "channels": ch, "kernel_size": k, "dilations": dils, "activation": "Tanh", "gated": false, "head_bias": false}], "head": null, "head_scale": 1.0},
            "weights": w,
            "sample_rate": 48000,
            "metadata": meta,
        })
    }

    #[test]
    fn captures_that_exceed_the_real_time_budget_are_flagged_and_refused() {
        let sd = temp("budget");
        let nam = sd.join("nam");
        put(&nam.join("light.nam"), &synth_wavenet(8, 8, json!({"name": "Light"})));
        put(&nam.join("medium.nam"), &synth_wavenet(21, 10, json!({"name": "Medium"})));
        put(&nam.join("huge.nam"), &synth_wavenet(32, 12, json!({"name": "Huge"})));
        let s = scan(&sources(&sd, &Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("amp")));
        let get = |n: &str| s.entries.iter().find(|e| e.file == n).unwrap();
        let (l, m, h) = (get("light.nam"), get("medium.nam"), get("huge.nam"));
        for e in [l, m, h] {
            assert_eq!(e.status, Status::Ok, "{}: {:?}", e.file, e.status);
        }
        assert!(l.cost() < WARN_AT && l.budget() == Budget::Fine && l.refusal().is_none() && l.budget_note().is_empty());
        assert!(m.cost() > WARN_AT && m.cost() < REFUSE_AT && m.budget() == Budget::Heavy, "{}", m.cost());
        assert!(m.refusal().is_none(), "a heavy capture still loads, with a warning");
        assert!(m.budget_note().starts_with("Heavy"), "{}", m.budget_note());
        assert!(h.cost() > REFUSE_AT && h.budget() == Budget::TooHeavy, "{}", h.cost());
        let why = h.refusal().unwrap();
        assert!(why.starts_with("Too heavy") && why.contains("real-time budget"), "{why}");
        // the estimate is the documented formula: MACs a sample x rate / (800 MHz x 2 per cycle)
        assert!((h.cost() - h.macs as f32 * 48_000.0 / 1.6e9).abs() < 1e-4);
        // a capture trained at a higher rate costs proportionally more
        assert!((mcu_share(1000, 96_000.0) / mcu_share(1000, 48_000.0) - 2.0).abs() < 1e-5);
        assert_eq!((budget(0.5), budget(0.5001), budget(0.8), budget(0.8001)), (Budget::Fine, Budget::Heavy, Budget::Heavy, Budget::TooHeavy));
        let _ = std::fs::remove_dir_all(sd);
    }

    #[test]
    fn favourites_recents_sort_and_filter_persist_and_a_damaged_state_file_is_ignored() {
        let dir = temp("state");
        let mut lib = Library::default();
        assert!(lib.toggle_fav("nam/a.nam"));
        assert!(lib.toggle_fav("nam/b.nam"));
        assert!(!lib.toggle_fav("nam/a.nam"));
        for i in 0..20 {
            lib.touch_recent(&format!("nam/r{i}.nam"));
        }
        lib.touch_recent("nam/r3.nam");
        assert_eq!((lib.recent.len(), lib.recent[0].as_str()), (MAX_RECENT, "nam/r3.nam"));
        let q = Query { text: "ignored".into(), chip: Chip::Fav, sort: Sort::Cost };
        lib.save_state(&dir, &q);
        assert!(!dir.join("library.json.tmp").exists(), "written atomically");
        let mut back = Library::default();
        let bq = back.load_state(&dir);
        assert_eq!((back.favs.clone(), back.recent.clone()), (lib.favs.clone(), lib.recent.clone()));
        assert_eq!((bq.chip, bq.sort, bq.text.as_str()), (Chip::Fav, Sort::Cost, ""), "the search text is not kept");
        std::fs::write(dir.join("library.json"), b"{ not json").unwrap();
        let mut bad = Library::default();
        let q = bad.load_state(&dir);
        assert!(bad.favs.is_empty() && bad.recent.is_empty() && q == Query::default());
        std::fs::write(dir.join("library.json"), br#"{"favourites": 3, "recent": [1, "x"], "sort": "nonsense", "filter": 7}"#).unwrap();
        let q = bad.load_state(&dir);
        assert_eq!((bad.recent.clone(), q), (vec!["x".to_string()], Query::default()));
        // favourites show in the FAVS chip even when the file has since gone flagged
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_card_gets_its_folders_and_a_readme_once_and_the_readme_says_what_it_must() {
        let sd = temp("readme");
        let nam = sd.join("nam");
        assert!(ensure_layout(&nam));
        assert!(nam.join("ir").is_dir());
        let text = std::fs::read_to_string(nam.join("README.txt")).unwrap();
        assert_eq!(text, README);
        for must in ["nam/", "nam/ir/", ".nam", "NOT supplied", "licence", "TONE3000", "UNSUPPORTED", "CORRUPT"] {
            assert!(README.contains(must), "the README does not mention {must:?}");
        }
        assert!(README.lines().all(|l| l.chars().count() <= 100));
        // a README the user has edited is never overwritten
        std::fs::write(nam.join("README.txt"), "mine").unwrap();
        assert!(!ensure_layout(&nam));
        assert_eq!(std::fs::read_to_string(nam.join("README.txt")).unwrap(), "mine");
        let _ = std::fs::remove_dir_all(sd);
    }

    #[test]
    fn the_scan_is_bounded_in_depth_and_count_and_ignores_links_and_odd_files() {
        let sd = temp("bounds");
        let nam = sd.join("nam");
        let lstm = read_json("ref_softclip_lstm16.nam");
        let mut deep = nam.clone();
        for d in 0..(MAX_DEPTH + 2) {
            deep = deep.join(format!("d{d}"));
        }
        put(&deep.join("too deep.nam"), &lstm);
        put(&nam.join("d0").join("d1").join("fine.nam"), &lstm);
        std::fs::write(nam.join("notes.txt"), b"x").unwrap();
        std::fs::write(nam.join("UPPER.NAM"), serde_json::to_vec(&lstm).unwrap()).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&nam, nam.join("loop")).unwrap();
        let bundle = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("amp");
        let s = scan(&sources(&sd, &bundle));
        let files: Vec<&str> = s.entries.iter().filter(|e| !e.factory).map(|e| e.file.as_str()).collect();
        assert_eq!(files, ["UPPER.NAM", "fine.nam"], "upper-case extension counts, text files, links and the too-deep file do not");
        // a scan stops at MAX_FILES and says so
        for i in 0..(MAX_FILES + 5) {
            std::fs::write(nam.join(format!("junk{i:04}.nam")), b"x").unwrap();
        }
        let s = scan(&sources(&sd, &bundle));
        assert!(s.truncated && s.entries.len() <= MAX_FILES, "{} entries", s.entries.len());
        let _ = std::fs::remove_dir_all(sd);
    }
}
