//! The Patch map, as data: where the boxes and cables are, what a zoomed
//! box shows, what can be plugged into what. Pure functions over a `Patch`
//! and the apps' manifests, so the screen only draws what it is handed.
//!
//! Nothing here names an app. Every port comes from the manifest's own
//! declarations (audio_outputs, audio_in, notes_in, note_outputs,
//! mod_inputs, mod_outputs), which the registry's contract tests keep true
//! to the code -- so a new app dropped into `apps/` has ports, can be
//! added to a patch and linked without touching this file.

use crate::manifest::AppManifest;
use crate::patch::{Link, Patch};
use std::collections::HashMap;

pub const BOX_W: f32 = 150.0;
pub const BOX_H: f32 = 96.0;
/// Canvas the boxes live on, in map pixels.
pub const CANVAS_W: f32 = 764.0;
pub const CANVAS_H: f32 = 330.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Audio = 0,
    Notes = 1,
    Mod = 2,
}

/// What an app offers other apps, read from its manifest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ports {
    pub audio_in: bool,
    pub audio_out: Vec<String>,
    pub notes_in: bool,
    pub notes_out: Vec<String>,
    /// Full names ("Plaits: Pulse W").
    pub mod_in: Vec<String>,
    pub mod_out: Vec<String>,
}

/// The standard module jacks (see `modbus::ModuleJacks`) sort ahead of an
/// app's other dials, in panel order: pitch, trigger, level.
fn jack_rank(name: &str) -> u8 {
    match crate::modbus::split_name(name).1 {
        "V/Oct" => 0,
        "Trig" | "Trig A" | "Trig B" | "Gate" => 1,
        "Level" => 2,
        _ => 3,
    }
}

/// How hard a new cable drives `target` by default: the jacks take the
/// source as it is (an envelope's full swing is full level, 1.0 is 5 V of
/// pitch or a trigger), a dial starts at half so it can swing both ways.
pub fn default_depth(target: &str) -> f32 {
    if jack_rank(target) < 3 { 1.0 } else { 0.5 }
}

pub fn ports_of(m: &AppManifest) -> Ports {
    let mut mod_in = m.mod_inputs.clone();
    mod_in.sort_by_key(|n| jack_rank(n));
    Ports {
        audio_in: m.audio_in,
        audio_out: m.audio_outputs.clone(),
        notes_in: m.notes_in,
        notes_out: m.note_outputs.clone(),
        mod_in,
        mod_out: m.mod_outputs.clone(),
    }
}

/// Ports by app name, for every installed app.
pub fn port_book(manifests: &[AppManifest]) -> HashMap<String, Ports> {
    manifests.iter().map(|m| (m.name.clone(), ports_of(m))).collect()
}

impl Ports {
    pub fn has_in(&self, k: Kind) -> bool {
        match k {
            Kind::Audio => self.audio_in,
            Kind::Notes => self.notes_in,
            Kind::Mod => !self.mod_in.is_empty(),
        }
    }
    pub fn has_out(&self, k: Kind) -> bool {
        match k {
            Kind::Audio => !self.audio_out.is_empty(),
            Kind::Notes => !self.notes_out.is_empty(),
            Kind::Mod => !self.mod_out.is_empty(),
        }
    }
}

fn kind_y(k: Kind) -> f32 {
    match k {
        Kind::Audio => 38.0,
        Kind::Notes => 58.0,
        Kind::Mod => 78.0,
    }
}

fn kind_of(l: &Link) -> Kind {
    match l {
        Link::Audio { .. } => Kind::Audio,
        Link::Notes { .. } => Kind::Notes,
        Link::Mod { .. } => Kind::Mod,
    }
}

/// "Plaits: Pulse W" shown inside Plaits's own box as "Pulse W".
pub fn short(name: &str, app: &str) -> String {
    match crate::modbus::split_name(name) {
        (a, rest) if a == app && !rest.is_empty() => rest.to_string(),
        _ => name.to_string(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CableView {
    /// SVG path in canvas pixels.
    pub path: String,
    pub kind: i32,
    pub label: String,
    pub link: usize,
    pub mid: (f32, f32),
    /// Start and end of the curve: ax, ay, bx, by.
    pub ends: [f32; 4],
    /// A default cable nobody made (drawn faint): it only becomes a real one
    /// when the user edits it.
    pub dim: bool,
}

/// The `link` number of the Pads node's default cable, which is no entry of the patch.
pub const DEFAULT_LINK: usize = 100_000;

/// The point `t` (0..1) of the way along the cable `bezier` draws.
pub fn point_on(e: [f32; 4], t: f32) -> (f32, f32) {
    let [ax, ay, bx, by] = e;
    let dx = ((bx - ax).abs() * 0.5).max(40.0);
    let (c1x, c2x) = (ax + dx, bx - dx);
    let u = 1.0 - t;
    let x = u * u * u * ax + 3.0 * u * u * t * c1x + 3.0 * u * t * t * c2x + t * t * t * bx;
    let y = u * u * u * ay + 3.0 * u * u * t * ay + 3.0 * u * t * t * by + t * t * t * by;
    (x, y)
}

/// One bezier from (ax,ay) to (bx,by), leaving and arriving horizontally.
pub fn bezier(ax: f32, ay: f32, bx: f32, by: f32) -> String {
    let dx = ((bx - ax).abs() * 0.5).max(40.0);
    format!("M {ax:.1} {ay:.1} C {:.1} {ay:.1} {:.1} {by:.1} {bx:.1} {by:.1}", ax + dx, bx - dx)
}

pub fn cables(patch: &Patch) -> Vec<CableView> {
    let place = |app: &str| patch.boxes.iter().find(|b| b.app == app);
    let mut out = Vec::new();
    for (i, l) in patch.links.iter().enumerate() {
        let (Some(a), Some(b)) = (place(&l.from_app()), place(&l.to_app())) else { continue };
        let k = kind_of(l);
        let (ax, ay) = (a.x + BOX_W, a.y + kind_y(k));
        let (bx, by) = (b.x, b.y + kind_y(k));
        let label = match l {
            Link::Mod { source, .. } => short(source, &l.from_app()),
            _ => String::new(),
        };
        out.push(CableView { path: bezier(ax, ay, bx, by), kind: k as i32, label, link: i, mid: ((ax + bx) / 2.0, (ay + by) / 2.0), ends: [ax, ay, bx, by], dim: false });
    }
    out
}

/// The one default cable the map draws without it being in the patch: a
/// source that follows the screen (the Pads node), shown running to the
/// instrument in focus. Only when both boxes are on the map and the source
/// has no Notes cable of its own.
pub fn follow_cable(patch: &Patch, source: &str, focus: Option<&str>) -> Option<CableView> {
    let focus = focus.filter(|f| *f != source)?;
    let place = |app: &str| patch.boxes.iter().find(|b| b.app == app);
    let (a, b) = (place(source)?, place(focus)?);
    if patch.links.iter().any(|l| matches!(l, Link::Notes { from, .. } if from == source)) {
        return None;
    }
    let k = Kind::Notes;
    let (ax, ay) = (a.x + BOX_W, a.y + kind_y(k));
    let (bx, by) = (b.x, b.y + kind_y(k));
    Some(CableView { path: bezier(ax, ay, bx, by), kind: k as i32, label: String::new(), link: DEFAULT_LINK, mid: ((ax + bx) / 2.0, (ay + by) / 2.0), ends: [ax, ay, bx, by], dim: true })
}

/// One line of a zoomed box.
#[derive(Clone, Debug, PartialEq)]
pub struct ZoomRow {
    pub kind: Kind,
    pub input: bool,
    pub label: String,
    /// Full bus name for a mod port (the dial or the output), else the app.
    pub full: String,
    /// Where it comes from / goes to, or "—".
    pub value: String,
    pub linked: bool,
    /// The patch's links that touch this row.
    pub links: Vec<usize>,
}

/// Every port of `app` as rows: inputs first, then outputs.
pub fn zoom_rows(app: &str, ports: &Ports, patch: &Patch) -> Vec<ZoomRow> {
    let mut rows = Vec::new();
    let into = |k: Kind, full: &str| -> Vec<usize> {
        patch.links.iter().enumerate().filter(|(_, l)| match l {
            Link::Notes { to, .. } => k == Kind::Notes && to == app,
            Link::Audio { to, .. } => k == Kind::Audio && to == app,
            Link::Mod { target, .. } => k == Kind::Mod && target == full,
        }).map(|(i, _)| i).collect()
    };
    let from = |k: Kind, full: &str| -> Vec<usize> {
        patch.links.iter().enumerate().filter(|(_, l)| match l {
            Link::Notes { from, .. } => k == Kind::Notes && from == app,
            Link::Audio { from, .. } => k == Kind::Audio && from == app,
            Link::Mod { source, .. } => k == Kind::Mod && source == full,
        }).map(|(i, _)| i).collect()
    };
    let name_of_source = |l: &Link| match l {
        Link::Mod { source, .. } => source.replace(": ", " "),
        other => other.from_app(),
    };
    let name_of_dest = |l: &Link| match l {
        Link::Mod { target, .. } => target.replace(": ", " "),
        other => other.to_app(),
    };
    let join = |links: &[usize], f: &dyn Fn(&Link) -> String| -> String {
        if links.is_empty() { "\u{2014}".into() } else { links.iter().map(|i| f(&patch.links[*i])).collect::<Vec<_>>().join(", ") }
    };
    if ports.notes_in {
        let l = into(Kind::Notes, app);
        rows.push(ZoomRow { kind: Kind::Notes, input: true, label: "NOTES".into(), full: app.into(), value: join(&l, &name_of_source), linked: !l.is_empty(), links: l });
    }
    if ports.audio_in {
        let l = into(Kind::Audio, app);
        rows.push(ZoomRow { kind: Kind::Audio, input: true, label: "AUDIO".into(), full: app.into(), value: join(&l, &name_of_source), linked: !l.is_empty(), links: l });
    }
    for full in &ports.mod_in {
        let l = into(Kind::Mod, full);
        rows.push(ZoomRow { kind: Kind::Mod, input: true, label: short(full, app), full: full.clone(), value: join(&l, &name_of_source), linked: !l.is_empty(), links: l });
    }
    if !ports.audio_out.is_empty() {
        let l = from(Kind::Audio, app);
        rows.push(ZoomRow { kind: Kind::Audio, input: false, label: "AUDIO".into(), full: app.into(), value: join(&l, &name_of_dest), linked: !l.is_empty(), links: l });
    }
    if !ports.notes_out.is_empty() {
        let l = from(Kind::Notes, app);
        rows.push(ZoomRow { kind: Kind::Notes, input: false, label: "NOTES".into(), full: app.into(), value: join(&l, &name_of_dest), linked: !l.is_empty(), links: l });
    }
    for full in &ports.mod_out {
        let l = from(Kind::Mod, full);
        rows.push(ZoomRow { kind: Kind::Mod, input: false, label: short(full, app), full: full.clone(), value: join(&l, &name_of_dest), linked: !l.is_empty(), links: l });
    }
    rows
}

/// What can feed input row `row` of `app`: one entry per output of the
/// other apps in the patch that fits, as (label, the link it would make).
pub fn candidates(app: &str, row: &ZoomRow, patch: &Patch, book: &HashMap<String, Ports>) -> Vec<(String, Link)> {
    let mut out = Vec::new();
    if !row.input {
        return out;
    }
    for b in &patch.boxes {
        if b.app == app {
            continue;
        }
        let Some(p) = book.get(&b.app) else { continue };
        match row.kind {
            Kind::Notes if !p.notes_out.is_empty() => out.push((b.app.clone(), Link::Notes { from: b.app.clone(), to: app.into() })),
            Kind::Audio if !p.audio_out.is_empty() => out.push((b.app.clone(), Link::Audio { from: b.app.clone(), to: app.into() })),
            Kind::Mod => {
                for s in &p.mod_out {
                    out.push((format!("{} \u{25B8} {}", b.app, short(s, &b.app)), Link::Mod { source: s.clone(), target: row.full.clone(), depth: default_depth(&row.full), lane: 0 }));
                }
            }
            _ => {}
        }
    }
    out
}


/// What dropping a cable of `kind` from `src` onto `dst` comes to.
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    /// One port each side: connect at once.
    Link(Link),
    /// `src` has one modulation output; which dial of `dst`?
    Dials { source: String, targets: Vec<String> },
    /// `src` has several modulation outputs; which one?
    Outputs { sources: Vec<String> },
}

/// Joins `src`'s output of `kind` to `dst`'s input, or says why it cannot.
pub fn plan(book: &HashMap<String, Ports>, kind: usize, src: &str, dst: &str) -> Result<Plan, String> {
    let (Some(a), Some(b)) = (book.get(src), book.get(dst)) else { return Err("that app is not on this device".into()) };
    let link = |s: &str, t: &str| Link::Mod { source: s.into(), target: t.into(), depth: default_depth(t), lane: 0 };
    match kind {
        0 if a.audio_out.is_empty() => Err(format!("{src} makes no audio")),
        0 if !b.audio_in => Err(format!("{dst} takes no audio")),
        0 => Ok(Plan::Link(Link::Audio { from: src.into(), to: dst.into() })),
        1 if a.notes_out.is_empty() => Err(format!("{src} sends no notes")),
        1 if !b.notes_in => Err(format!("{dst} takes no notes")),
        1 => Ok(Plan::Link(Link::Notes { from: src.into(), to: dst.into() })),
        _ if a.mod_out.is_empty() => Err(format!("{src} has no modulation outputs")),
        _ if b.mod_in.is_empty() => Err(format!("{dst} has no dials to modulate")),
        _ if a.mod_out.len() == 1 && b.mod_in.len() == 1 => Ok(Plan::Link(link(&a.mod_out[0], &b.mod_in[0]))),
        _ if a.mod_out.len() == 1 => Ok(Plan::Dials { source: a.mod_out[0].clone(), targets: b.mod_in.clone() }),
        _ => Ok(Plan::Outputs { sources: a.mod_out.clone() }),
    }
}

/// Apps that can still be added: installed, not already on the map, sorted.
pub fn addable(book: &HashMap<String, Ports>, patch: &Patch, hide: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = book.keys().filter(|n| !patch.has(n) && !hide.contains(&n.as_str())).cloned().collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

/// The three chips on a box's edge: (audio, notes, mod) in/out presence.
pub fn chips(p: &Ports) -> ([bool; 3], [bool; 3]) {
    let i = [Kind::Audio, Kind::Notes, Kind::Mod].map(|k| p.has_in(k));
    let o = [Kind::Audio, Kind::Notes, Kind::Mod].map(|k| p.has_out(k));
    (i, o)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> HashMap<String, Ports> {
        let mut b = HashMap::new();
        b.insert("Marbles".into(), Ports { notes_out: vec!["Marbles".into()], mod_out: vec!["Marbles: X1".into(), "Marbles: Y".into()], mod_in: vec!["Marbles: Rate".into()], ..Default::default() });
        b.insert("Plaits".into(), Ports { notes_in: true, audio_out: vec!["Plaits".into()], mod_in: vec!["Plaits: Pulse W".into(), "Plaits: Timbre".into()], ..Default::default() });
        b.insert("Clouds".into(), Ports { audio_in: true, audio_out: vec!["Clouds".into()], mod_in: vec!["Clouds: Position".into()], ..Default::default() });
        b
    }

    fn patch() -> Patch {
        let mut p = Patch::new("Drift");
        for a in ["Marbles", "Plaits", "Clouds"] { p.add(a); }
        p.links.push(Link::Mod { source: "Marbles: X1".into(), target: "Plaits: Pulse W".into(), depth: 0.5, lane: 0 });
        p.links.push(Link::Audio { from: "Plaits".into(), to: "Clouds".into() });
        p
    }

    #[test]
    fn every_cable_runs_from_an_output_edge_to_an_input_edge() {
        let p = patch();
        let c = cables(&p);
        assert_eq!(c.len(), 2);
        let mar = &p.boxes[0];
        assert!(c[0].path.starts_with(&format!("M {:.1} ", mar.x + BOX_W)), "{}", c[0].path);
        assert_eq!(c[0].label, "X1");
        assert_eq!(c[1].kind, Kind::Audio as i32);
    }

    #[test]
    fn a_cable_to_an_app_that_left_the_map_is_not_drawn() {
        let mut p = patch();
        p.boxes.retain(|b| b.app != "Clouds");
        assert_eq!(cables(&p).len(), 1);
    }

    #[test]
    fn a_zoomed_box_lists_each_port_and_what_is_on_it() {
        let rows = zoom_rows("Plaits", &book()["Plaits"], &patch());
        let pw = rows.iter().find(|r| r.label == "Pulse W").unwrap();
        assert!(pw.linked && pw.value == "Marbles X1");
        let timbre = rows.iter().find(|r| r.label == "Timbre").unwrap();
        assert!(!timbre.linked && timbre.value == "\u{2014}");
        let audio_out = rows.iter().find(|r| !r.input && r.kind == Kind::Audio).unwrap();
        assert_eq!(audio_out.value, "Clouds");
        // Inputs come before outputs.
        assert!(rows.iter().position(|r| !r.input).unwrap() > rows.iter().rposition(|r| r.input).unwrap());
    }

    #[test]
    fn an_input_offers_only_what_fits_it() {
        let b = book();
        let p = patch();
        let rows = zoom_rows("Plaits", &b["Plaits"], &p);
        let notes = rows.iter().find(|r| r.input && r.kind == Kind::Notes).unwrap();
        let c = candidates("Plaits", notes, &p, &b);
        assert_eq!(c.len(), 1, "only Marbles has note outputs");
        let timbre = rows.iter().find(|r| r.label == "Timbre").unwrap();
        let c = candidates("Plaits", timbre, &p, &b);
        assert_eq!(c.len(), 2, "Marbles X1 and Y");
        assert!(matches!(&c[0].1, Link::Mod { target, .. } if target == "Plaits: Timbre"));
        // Outputs take nothing.
        let out = rows.iter().find(|r| !r.input).unwrap();
        assert!(candidates("Plaits", out, &p, &b).is_empty());
    }

    #[test]
    fn module_jacks_lead_the_dial_list_and_cables_to_them_start_at_full_depth() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let book = port_book(&manifests);
        let plaits = &book["Plaits"].mod_in;
        assert_eq!(&plaits[..3], ["Plaits: V/Oct", "Plaits: Trig", "Plaits: Level"], "{plaits:?}");
        assert!(plaits.contains(&"Plaits: Model".to_string()) && plaits.contains(&"Plaits: FM".to_string()));
        assert_eq!(default_depth("Plaits: Level"), 1.0);
        assert_eq!(default_depth("Plaits: V/Oct"), 1.0);
        assert_eq!(default_depth("Plaits: Timbre"), 0.5);
        // An envelope source into a voice offers the jacks, at full depth.
        let stages = &book["Stages"];
        assert!(stages.mod_out.iter().any(|o| o == "Stages: Value"));
        let p = {
            let mut p = Patch::new("t");
            p.add("Stages");
            p.add("Plaits");
            p
        };
        let rows = zoom_rows("Plaits", &book["Plaits"], &p);
        let level = rows.iter().find(|r| r.input && r.full == "Plaits: Level").expect("a Level row");
        let c = candidates("Plaits", level, &p, &book);
        let value = c.iter().find(|(_, l)| matches!(l, Link::Mod { source, .. } if source == "Stages: Value")).expect("Stages: Value can feed Level");
        assert!(matches!(&value.1, Link::Mod { depth, .. } if *depth == 1.0));
    }

    #[test]
    fn only_apps_not_yet_on_the_map_can_be_added() {
        let b = book();
        let mut p = Patch::new("x");
        p.add("Plaits");
        assert_eq!(addable(&b, &p, &[]), vec!["Clouds".to_string(), "Marbles".to_string()]);
        assert_eq!(addable(&b, &p, &["Clouds"]), vec!["Marbles".to_string()]);
    }

    /// The cartridge promise: every installed app can sit on a map, and a
    /// declared port is a port -- no app is named anywhere in this module.
    #[test]
    fn every_installed_app_has_ports_read_from_its_manifest() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let book = port_book(&manifests);
        assert_eq!(book.len(), manifests.len());
        let mut p = Patch::new("all");
        for m in &manifests { p.add(&m.name); }
        assert_eq!(p.boxes.len(), manifests.len());
        let plaits = manifests.iter().find(|m| m.id == "plaits").expect("plaits");
        assert!(book[&plaits.name].notes_in);
        let clouds = manifests.iter().find(|m| m.id == "clouds").expect("clouds");
        assert!(book[&clouds.name].audio_in, "an effect takes audio");
        let marbles = manifests.iter().find(|m| m.id == "marbles").expect("marbles");
        assert!(book[&marbles.name].has_out(Kind::Mod) && book[&marbles.name].has_out(Kind::Notes));
    }
}

#[cfg(test)]
mod pulse_tests {
    use super::*;
    #[test]
    fn a_pulse_runs_from_the_output_to_the_input() {
        let e = [10.0, 20.0, 300.0, 120.0];
        assert_eq!(point_on(e, 0.0), (10.0, 20.0));
        let (x, y) = point_on(e, 1.0);
        assert!((x - 300.0).abs() < 1e-3 && (y - 120.0).abs() < 1e-3);
        let (mx, my) = point_on(e, 0.5);
        assert!((mx - 155.0).abs() < 1.0 && (my - 70.0).abs() < 1.0);
    }
}

#[cfg(test)]
mod plan_tests {
    use super::*;
    fn book() -> HashMap<String, Ports> {
        let mut b = HashMap::new();
        b.insert("Marbles".into(), Ports { notes_out: vec!["Marbles".into()], mod_out: vec!["Marbles: X1".into(), "Marbles: Y".into()], ..Default::default() });
        b.insert("Plaits".into(), Ports { notes_in: true, audio_out: vec!["Plaits".into()], mod_in: vec!["Plaits: Pulse W".into(), "Plaits: Timbre".into()], ..Default::default() });
        b.insert("Clouds".into(), Ports { audio_in: true, mod_in: vec!["Clouds: Size".into()], ..Default::default() });
        b.insert("Peaks".into(), Ports { mod_out: vec!["Peaks: A".into()], ..Default::default() });
        b
    }
    #[test]
    fn audio_and_notes_connect_at_once_and_say_why_not() {
        let b = book();
        assert_eq!(plan(&b, 1, "Marbles", "Plaits"), Ok(Plan::Link(Link::Notes { from: "Marbles".into(), to: "Plaits".into() })));
        assert_eq!(plan(&b, 0, "Plaits", "Clouds"), Ok(Plan::Link(Link::Audio { from: "Plaits".into(), to: "Clouds".into() })));
        assert!(plan(&b, 0, "Marbles", "Clouds").unwrap_err().contains("makes no audio"));
        assert!(plan(&b, 1, "Marbles", "Clouds").unwrap_err().contains("takes no notes"));
    }
    #[test]
    fn a_mod_cable_asks_only_what_is_ambiguous() {
        let b = book();
        assert!(matches!(plan(&b, 2, "Marbles", "Plaits"), Ok(Plan::Outputs { sources }) if sources.len() == 2));
        assert!(matches!(plan(&b, 2, "Peaks", "Plaits"), Ok(Plan::Dials { targets, .. }) if targets.len() == 2));
        assert!(matches!(plan(&b, 2, "Peaks", "Clouds"), Ok(Plan::Link(Link::Mod { .. }))));
        assert!(plan(&b, 2, "Plaits", "Clouds").unwrap_err().contains("no modulation outputs"));
    }

    #[test]
    fn the_pads_default_cable_is_drawn_dim_to_the_focused_instrument_until_a_real_one_replaces_it() {
        let mut p = Patch::new("t");
        for a in ["Pads", "Plaits"] { p.add(a); }
        let c = follow_cable(&p, "Pads", Some("Plaits")).expect("both boxes are on the map");
        assert!(c.dim && c.link == DEFAULT_LINK && c.kind == Kind::Notes as i32);
        assert!(c.path.starts_with(&format!("M {:.1} ", p.boxes[0].x + BOX_W)));
        assert!(cables(&p).is_empty(), "it is not one of the patch's own cables");
        assert!(follow_cable(&p, "Pads", None).is_none(), "nothing in focus");
        assert!(follow_cable(&p, "Pads", Some("Clouds")).is_none(), "focus is not on this map");
        assert!(follow_cable(&p, "Pads", Some("Pads")).is_none());
        p.links.push(Link::Notes { from: "Pads".into(), to: "Plaits".into() });
        assert!(follow_cable(&p, "Pads", Some("Plaits")).is_none(), "a real cable replaces it");
        assert!(cables(&p).iter().all(|c| !c.dim));
    }

    #[test]
    fn gate_and_trig_jacks_start_at_full_depth_so_a_pad_gate_is_a_gate() {
        assert_eq!(default_depth("ADSR: Gate"), 1.0);
        assert_eq!(default_depth("ADSR: Trig"), 1.0);
        assert_eq!(default_depth("ADSR: Attack"), 0.5);
    }
}
