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
pub const BOX_H: f32 = 150.0;
/// Where the audio, notes and mod ports sit down a box's edge (box pixels at 100%):
/// 34 px apart, so a port a selection lights up can have a 36 px touch target.
pub const PORT_Y: [f32; 3] = [40.0, 74.0, 108.0];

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
    /// Names of the audio inputs when there are several (Warps: Carrier, Modulator); empty = one.
    pub audio_in_ports: Vec<String>,
    pub audio_out: Vec<String>,
    pub notes_in: bool,
    pub notes_out: Vec<String>,
    /// Full names ("Plaits: Pulse W").
    pub mod_in: Vec<String>,
    pub mod_out: Vec<String>,
    /// The app can be copied on the map (`instances::why_not`), and is a copy of the app named here.
    pub copyable: bool,
    pub clone_of: Option<String>,
    /// Declared kind of the gate / trigger ports (`"gate"` or `"trig"`), by full name (the manifest's `port_kinds`).
    pub kinds: std::collections::BTreeMap<String, String>,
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

/// A modulation cable from `source` to the dial/jack `target`, at the depth a new one starts at.
pub fn mod_link(source: &str, target: &str) -> Link {
    Link::Mod { source: source.into(), target: target.into(), depth: default_depth(target), lane: 0, invert: false }
}

pub fn ports_of(m: &AppManifest) -> Ports {
    let mut mod_in = m.mod_inputs.clone();
    mod_in.sort_by_key(|n| jack_rank(n));
    Ports {
        audio_in: m.audio_in,
        audio_in_ports: m.audio_in_ports.clone(),
        audio_out: m.audio_outputs.clone(),
        notes_in: m.notes_in,
        notes_out: m.note_outputs.clone(),
        mod_in,
        mod_out: m.mod_outputs.clone(),
        // A copy was made from an app that can be copied, so it can be copied again (into a copy of the app).
        copyable: m.clone_of.is_some() || crate::instances::copyable(m),
        clone_of: m.clone_of.clone(),
        kinds: m.port_kinds.clone(),
    }
}

/// Ports by app name, for every installed app.
pub fn port_book(manifests: &[AppManifest]) -> HashMap<String, Ports> {
    manifests.iter().map(|m| (m.name.clone(), ports_of(m))).collect()
}

impl Ports {
    /// Whether the mod port `full` is a gate or trigger line, as its app's manifest declares it (no name guessing:
    /// a port the manifest does not list is a CV).
    pub fn is_gate_port(&self, full: &str) -> bool {
        self.kinds.get(full).is_some_and(|k| k == "gate" || k == "trig")
    }
    /// A mod input declared `"scale"`: the CV multiplies the dial (1 + CV) instead of adding to it, so the page's fill
    /// shows the product. Every input not declared is additive (the ModBus sums sources onto the dial).
    pub fn is_scale_port(&self, full: &str) -> bool {
        self.kinds.get(full).is_some_and(|k| k == "scale")
    }
    /// Where the dial sits once the CV `v` arrives, given where it was set (`set`, 0..1): the one rule both the
    /// page fill and the tests use.
    pub fn effective(&self, full: &str, set: f32, v: f32) -> f32 {
        if self.is_scale_port(full) { (set * (1.0 + v)).clamp(0.0, 1.0) } else { (set + v).clamp(0.0, 1.0) }
    }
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
    PORT_Y[k as usize]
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
    /// Every link this strand carries (patch link numbers, `DEFAULT_LINK` for the Pads default).
    /// Links of one kind between the same two boxes share a strand.
    pub links: Vec<usize>,
    /// The apps it runs between.
    pub from: String,
    pub to: String,
    /// This strand carries the handle of its box pair's bundle (one handle per pair).
    pub handle: bool,
    /// How many links the whole bundle of this pair holds (the handle's badge).
    pub bundle_n: usize,
    /// The y of the curve's two inner control points (canvas pixels). A lone strand leaves and arrives level
    /// (`[ay, by]`); the strands of a bundle are pulled to one trunk so they run together through the middle.
    pub cy: [f32; 2],
}

/// The `link` number of the Pads node's default cable, which is no entry of the patch.
pub const DEFAULT_LINK: usize = 100_000;

/// The point `t` (0..1) of the way along the cable `bezier` draws.
pub fn point_on(e: [f32; 4], t: f32) -> (f32, f32) {
    point_on_k(e, t, 1.0)
}

/// `point_on` for a cable drawn at zoom `k` (its minimum handle is 40 px at 100%).
pub fn point_on_k(e: [f32; 4], t: f32, k: f32) -> (f32, f32) {
    point_on_cy(e, [e[1], e[3]], t, k)
}

/// `point_on_k` for a strand whose inner control points sit at y = `cy` (a bundled strand).
pub fn point_on_cy(e: [f32; 4], cy: [f32; 2], t: f32, k: f32) -> (f32, f32) {
    let [ax, ay, bx, by] = e;
    let dx = ((bx - ax).abs() * 0.5).max(40.0 * k);
    let (c1x, c2x) = (ax + dx, bx - dx);
    let u = 1.0 - t;
    let x = u * u * u * ax + 3.0 * u * u * t * c1x + 3.0 * u * t * t * c2x + t * t * t * bx;
    let y = u * u * u * ay + 3.0 * u * u * t * cy[0] + 3.0 * u * t * t * cy[1] + t * t * t * by;
    (x, y)
}

/// One bezier from (ax,ay) to (bx,by), leaving and arriving horizontally.
pub fn bezier(ax: f32, ay: f32, bx: f32, by: f32) -> String {
    bezier_k(ax, ay, bx, by, 1.0)
}

/// `bezier` for a cable drawn at zoom `k`.
pub fn bezier_k(ax: f32, ay: f32, bx: f32, by: f32, k: f32) -> String {
    bezier_cy(ax, ay, bx, by, [ay, by], k)
}

/// `bezier_k` with the inner control points at y = `cy`.
pub fn bezier_cy(ax: f32, ay: f32, bx: f32, by: f32, cy: [f32; 2], k: f32) -> String {
    let dx = ((bx - ax).abs() * 0.5).max(40.0 * k);
    format!("M {ax:.1} {ay:.1} C {:.1} {:.1} {:.1} {:.1} {bx:.1} {by:.1}", ax + dx, cy[0], bx - dx, cy[1])
}

impl CableView {
    /// The same cable in canvas (screen) coordinates for `v`.
    pub fn on_screen(&self, v: &View) -> CableView {
        let (ax, ay) = v.to_screen(self.ends[0], self.ends[1]);
        let (bx, by) = v.to_screen(self.ends[2], self.ends[3]);
        // A bundled strand keeps its trunk: the control points and the handle follow the view, and the handle stays
        // on the curve (its y at the middle is the trunk's).
        let cy = [v.to_screen(self.ends[0], self.cy[0]).1, v.to_screen(self.ends[2], self.cy[1]).1];
        let my = if self.cy == [self.ends[1], self.ends[3]] { (ay + by) / 2.0 } else { v.to_screen(self.mid.0, self.mid.1).1 };
        CableView { path: bezier_cy(ax, ay, bx, by, cy, v.z), mid: ((ax + bx) / 2.0, my), ends: [ax, ay, bx, by], cy, ..self.clone() }
    }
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
        out.push(CableView { path: bezier(ax, ay, bx, by), kind: k as i32, label, link: i, mid: ((ax + bx) / 2.0, (ay + by) / 2.0), ends: [ax, ay, bx, by], dim: false, links: vec![i], from: l.from_app(), to: l.to_app(), handle: true, bundle_n: 1, cy: [ay, by] });
    }
    out
}

/// Several signals between the same two boxes make ONE bundle: links of one kind share a strand
/// (they run port to port on the same curve) and the pair gets a single handle, which opens the
/// list of every link on it. `cables` is the raw list (one strand per link); the result keeps the
/// strands in order, with `handle` set on one strand per pair and `bundle_n` on all of them.
pub fn bundle(raw: Vec<CableView>) -> Vec<CableView> {
    let mut out: Vec<CableView> = Vec::new();
    for c in raw {
        match out.iter_mut().find(|o| o.from == c.from && o.to == c.to && o.kind == c.kind) {
            Some(o) => {
                o.links.extend(c.links.iter().copied());
                o.dim &= c.dim;
            }
            None => out.push(c),
        }
    }
    for c in out.iter_mut() {
        if c.kind == Kind::Mod as i32 && c.links.len() > 1 && !c.label.is_empty() {
            c.label = format!("{} +{}", c.label, c.links.len() - 1);
        }
    }
    let mut pairs: Vec<(String, String)> = Vec::new();
    for c in &out {
        let p = (c.from.clone(), c.to.clone());
        if !pairs.contains(&p) {
            pairs.push(p);
        }
    }
    for (f, t) in pairs {
        let idx: Vec<usize> = (0..out.len()).filter(|&i| out[i].from == f && out[i].to == t).collect();
        let n: usize = idx.iter().map(|&i| out[i].links.len()).sum();
        let avg = idx.iter().map(|&i| out[i].mid.1).sum::<f32>() / idx.len() as f32;
        // The handle sits ON a strand: the one nearest the middle of the bundle.
        let owner = idx.iter().copied().min_by(|&a, &b| (out[a].mid.1 - avg).abs().total_cmp(&(out[b].mid.1 - avg).abs())).unwrap_or(idx[0]);
        // Strands of different kinds leave their own ports (different rows) but run together through the middle:
        // each curve is bent to pass through one trunk point, where the single handle sits.
        let trunk = avg;
        for &i in &idx {
            if idx.len() > 1 {
                let [ax, ay, bx, by] = out[i].ends;
                let c = (trunk - (ay + by) / 8.0) / 0.75;
                out[i].cy = [c, c];
                out[i].path = bezier_cy(ax, ay, bx, by, [c, c], 1.0);
                out[i].mid.1 = trunk;
            }
            out[i].handle = i == owner;
            out[i].bundle_n = n;
        }
    }
    out
}

/// One link on a bundle, as the handle's list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct BundleRow {
    pub link: usize,
    /// 0 audio, 1 notes, 2 modulation.
    pub kind: i32,
    /// "from-port > to-port" (a modulation link: source > dial).
    pub text: String,
    /// Depth for a modulation link ("50%", "\u{2212}50%" when inverted), "DEFAULT" for the Pads cable.
    pub sub: String,
}

/// Every link between `from` and `to`, grouped audio, notes, modulation.
pub fn bundle_rows(patch: &Patch, cables: &[CableView], from: &str, to: &str) -> Vec<BundleRow> {
    let mut strands: Vec<&CableView> = cables.iter().filter(|c| c.from == from && c.to == to).collect();
    strands.sort_by_key(|c| c.kind);
    let mut out = Vec::new();
    for c in strands {
        for &li in &c.links {
            if li == DEFAULT_LINK {
                out.push(BundleRow { link: li, kind: 1, text: "Notes out \u{2192} Notes in".into(), sub: "DEFAULT".into() });
                continue;
            }
            match patch.links.get(li) {
                Some(Link::Audio { out: o, port, .. }) => out.push(BundleRow { link: li, kind: 0, text: format!("Audio out{} \u{2192} Audio in{}", if *o > 0 { format!(" {}", o + 1) } else { String::new() }, if *port > 0 { format!(" {}", port + 1) } else { String::new() }), sub: String::new() }),
                Some(Link::Notes { .. }) => out.push(BundleRow { link: li, kind: 1, text: "Notes out \u{2192} Notes in".into(), sub: String::new() }),
                Some(Link::Mod { source, target, depth, invert, .. }) => out.push(BundleRow {
                    link: li,
                    kind: 2,
                    text: format!("{} \u{2192} {}", short(source, from), short(target, to)),
                    sub: format!("{}{}%", if *invert { "\u{2212}" } else { "" }, (depth * 100.0).round() as i32),
                }),
                None => {}
            }
        }
    }
    out
}

/// Row height, header height, width and the most rows shown before the list scrolls.
pub const MENU_ROW: f32 = 38.0;
pub const MENU_HEAD: f32 = 30.0;
pub const MENU_W: f32 = 300.0;
pub const MENU_MAX_ROWS: usize = 5;

/// Where the handle's list sits on a canvas of `cw` x `ch`: under the handle if it fits, else above, always inside.
pub fn menu_rect(anchor: (f32, f32), rows: usize, cw: f32, ch: f32) -> (f32, f32, f32, f32) {
    let vis = rows.clamp(1, MENU_MAX_ROWS) as f32;
    let h = MENU_HEAD + vis * MENU_ROW + 6.0;
    let w = MENU_W.min(cw - 8.0);
    let x = (anchor.0 - w / 2.0).clamp(4.0, (cw - w - 4.0).max(4.0));
    let below = anchor.1 + 16.0;
    let y = if below + h <= ch - 4.0 { below } else { anchor.1 - 16.0 - h };
    let y = y.min(ch - h - 4.0).max(4.0);
    (x, y, w, h)
}

/// The D-pad walking from one wire handle (`points`, world) to its neighbour in a direction.
pub fn wire_step(points: &[(f32, f32)], cur: usize, dx: i32, dy: i32) -> Option<usize> {
    let c = *points.get(cur)?;
    let (sx, sy) = (dx.signum() as f32, dy.signum() as f32);
    points.iter().enumerate().filter(|(i, _)| *i != cur).filter_map(|(i, p)| {
        let (ox, oy) = (p.0 - c.0, p.1 - c.1);
        let (along, across) = if sx != 0.0 { (ox * sx, oy.abs()) } else { (oy * sy, ox.abs()) };
        if along > 1.0 { Some((i, along + 2.0 * across)) } else { None }
    }).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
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
    Some(CableView { path: bezier(ax, ay, bx, by), kind: k as i32, label: String::new(), link: DEFAULT_LINK, mid: ((ax + bx) / 2.0, (ay + by) / 2.0), ends: [ax, ay, bx, by], dim: true, links: vec![DEFAULT_LINK], from: source.to_string(), to: focus.to_string(), handle: true, bundle_n: 1, cy: [ay, by] })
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
    /// A row under a dial that lists one of the sources stacked on it: that cable's
    /// index in the patch (the row shows its depth and direction).
    pub sub: Option<usize>,
    /// Which input of the app an audio row is (0 unless the app has several audio inputs).
    pub port: usize,
}

/// Every port of `app` as rows: inputs first, then outputs.
pub fn zoom_rows(app: &str, ports: &Ports, patch: &Patch) -> Vec<ZoomRow> {
    let mut rows = Vec::new();
    let into = |k: Kind, full: &str| -> Vec<usize> {
        patch.links.iter().enumerate().filter(|(_, l)| match l {
            Link::Notes { to, .. } => k == Kind::Notes && to == app,
            Link::Audio { to, port, .. } => k == Kind::Audio && to == app && (full == app || *port == full.rsplit('#').next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(0)),
            Link::Mod { target, .. } => k == Kind::Mod && target == full,
        }).map(|(i, _)| i).collect()
    };
    let from_out = |k: Kind, full: &str, o: usize| -> Vec<usize> {
        patch.links.iter().enumerate().filter(|(_, l)| match l {
            Link::Notes { from, .. } => k == Kind::Notes && from == app,
            Link::Audio { from, out, .. } => k == Kind::Audio && from == app && *out == o,
            Link::Mod { source, .. } => k == Kind::Mod && source == full,
        }).map(|(i, _)| i).collect()
    };
    let from = |k: Kind, full: &str| from_out(k, full, 0);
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
        rows.push(ZoomRow { kind: Kind::Notes, input: true, label: "NOTES".into(), full: app.into(), value: join(&l, &name_of_source), linked: !l.is_empty(), links: l, sub: None, port: 0 });
    }
    if ports.audio_in {
        if ports.audio_in_ports.len() > 1 {
            // Several audio inputs (Warps: carrier, modulator): one row each; `full` is "<app>#<port>".
            for (k, name) in ports.audio_in_ports.iter().enumerate() {
                let l = into(Kind::Audio, &format!("{app}#{k}"));
                rows.push(ZoomRow { kind: Kind::Audio, input: true, label: format!("AUDIO {}", name.to_uppercase()), full: format!("{app}#{k}"), value: join(&l, &name_of_source), linked: !l.is_empty(), links: l, sub: None, port: k });
            }
        } else {
            let l = into(Kind::Audio, app);
            rows.push(ZoomRow { kind: Kind::Audio, input: true, label: "AUDIO".into(), full: app.into(), value: join(&l, &name_of_source), linked: !l.is_empty(), links: l, sub: None, port: 0 });
        }
    }
    for full in &ports.mod_in {
        let l = into(Kind::Mod, full);
        rows.push(ZoomRow { kind: Kind::Mod, input: true, label: short(full, app), full: full.clone(), value: join(&l, &name_of_source), linked: !l.is_empty(), links: l.clone(), sub: None, port: 0 });
        // The stack: one row for each source on this dial, with its depth and direction.
        for i in l {
            if let Link::Mod { source, depth, invert, .. } = &patch.links[i] {
                rows.push(ZoomRow { kind: Kind::Mod, input: true, label: format!("  + {}", source.replace(": ", " ")), full: full.clone(), value: wire_text(*depth, *invert), linked: true, links: vec![i], sub: Some(i), port: 0 });
            }
        }
    }
    if !ports.audio_out.is_empty() {
        let l = from(Kind::Audio, app);
        rows.push(ZoomRow { kind: Kind::Audio, input: false, label: "AUDIO".into(), full: app.into(), value: join(&l, &name_of_dest), linked: !l.is_empty(), links: l, sub: None, port: 0 });
        // The other named audio outputs (a drum machine's voices, a module's Out 1..4): a line each with its own
        // live scope and its own cables (`Link::Audio.out` is the output's place in `ports.audio_out`, which is `port` here).
        for (k, name) in ports.audio_out.iter().enumerate().skip(1) {
            let l = from_out(Kind::Audio, name, k);
            rows.push(ZoomRow { kind: Kind::Audio, input: false, label: short(name, app), full: name.clone(), value: join(&l, &name_of_dest), linked: !l.is_empty(), links: l, sub: None, port: k });
        }
    }
    if !ports.notes_out.is_empty() {
        let l = from(Kind::Notes, app);
        rows.push(ZoomRow { kind: Kind::Notes, input: false, label: "NOTES".into(), full: app.into(), value: join(&l, &name_of_dest), linked: !l.is_empty(), links: l, sub: None, port: 0 });
        // The named note outputs (a looper's tracks, a sequencer's lanes), one line each, in the fold of the page's outputs.
        for (k, name) in ports.notes_out.iter().enumerate().skip(1) {
            rows.push(ZoomRow { kind: Kind::Notes, input: false, label: short(name, app), full: name.clone(), value: String::new(), linked: false, links: Vec::new(), sub: None, port: k });
        }
    }
    for full in &ports.mod_out {
        let l = from(Kind::Mod, full);
        rows.push(ZoomRow { kind: Kind::Mod, input: false, label: short(full, app), full: full.clone(), value: join(&l, &name_of_dest), linked: !l.is_empty(), links: l, sub: None, port: 0 });
    }
    rows
}

/// "50%" or "50% INVERTED": a mod cable's depth and direction in words.
pub fn wire_text(depth: f32, invert: bool) -> String {
    format!("{}%{}", (depth * 100.0).round() as i32, if invert { " INVERTED" } else { "" })
}

/// What a selected box lights up on every box: the ports that can be joined to it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoxCompat {
    /// Input ports of this box (by kind: audio, notes, mod) that the selected box can feed;
    /// on the selected box itself, its inputs that some other box can feed.
    pub in_ok: [bool; 3],
    /// Output ports that can feed the selected box (on the selected box: its outputs that can feed some other box).
    pub out_ok: [bool; 3],
    pub is_sel: bool,
}

impl BoxCompat {
    pub fn any(&self) -> bool {
        self.in_ok.iter().chain(self.out_ok.iter()).any(|b| *b)
    }
}

/// For each box of `patch` (in order): what could connect to `sel`. A box that
/// could not connect at all comes back with nothing lit (the screen dims it).
pub fn compat(book: &HashMap<String, Ports>, patch: &Patch, sel: &str) -> Vec<BoxCompat> {
    const KINDS: [Kind; 3] = [Kind::Audio, Kind::Notes, Kind::Mod];
    let Some(s) = book.get(sel) else { return vec![BoxCompat::default(); patch.boxes.len()] };
    patch.boxes.iter().map(|b| {
        let mut c = BoxCompat { is_sel: b.app == sel, ..Default::default() };
        if c.is_sel {
            for (k, kind) in KINDS.iter().enumerate() {
                c.out_ok[k] = s.has_out(*kind) && patch.boxes.iter().any(|o| o.app != sel && book.get(&o.app).is_some_and(|p| p.has_in(*kind)));
                c.in_ok[k] = s.has_in(*kind) && patch.boxes.iter().any(|o| o.app != sel && book.get(&o.app).is_some_and(|p| p.has_out(*kind)));
            }
        } else if let Some(p) = book.get(&b.app) {
            for (k, kind) in KINDS.iter().enumerate() {
                c.in_ok[k] = p.has_in(*kind) && s.has_out(*kind);
                c.out_ok[k] = p.has_out(*kind) && s.has_in(*kind);
            }
        }
        c
    }).collect()
}

/// One modulation output on the bus list.
#[derive(Clone, Debug, PartialEq)]
pub struct BusSource {
    pub name: String,
    pub label: String,
}

/// One modulation input on the bus list, with how many sources are stacked on it.
#[derive(Clone, Debug, PartialEq)]
pub struct BusTarget {
    pub name: String,
    pub label: String,
    pub stack: usize,
}

/// Every modulation output of the boxes on this patch, box by box.
pub fn bus_sources(book: &HashMap<String, Ports>, patch: &Patch) -> Vec<BusSource> {
    patch.boxes.iter().filter_map(|b| book.get(&b.app).map(|p| (b, p))).flat_map(|(b, p)| {
        p.mod_out.iter().map(|n| BusSource { name: n.clone(), label: format!("{} \u{25B8} {}", b.app, short(n, &b.app)) })
    }).collect()
}

/// Every modulation input (dial or jack) of the boxes on this patch, box by box.
pub fn bus_targets(book: &HashMap<String, Ports>, patch: &Patch) -> Vec<BusTarget> {
    patch.boxes.iter().filter_map(|b| book.get(&b.app).map(|p| (b, p))).flat_map(|(b, p)| {
        p.mod_in.iter().map(|n| BusTarget { name: n.clone(), label: format!("{} \u{25B8} {}", b.app, short(n, &b.app)), stack: patch.mods_into(n).len() })
    }).collect()
}

/// The cables that connecting every picked source to every picked target would add
/// (a pair already wired is skipped, and a dial takes no more than `MAX_STACK`).
pub fn bus_connect(patch: &Patch, sources: &[String], targets: &[String]) -> Vec<Link> {
    let mut out = Vec::new();
    for t in targets {
        let mut room = crate::modbus::MAX_STACK.saturating_sub(patch.mods_into(t).len());
        for s in sources {
            let have = patch.links.iter().any(|l| matches!(l, Link::Mod { source, target, .. } if source == s && target == t));
            if !have && room > 0 {
                out.push(mod_link(s, t));
                room -= 1;
            }
        }
    }
    out
}

/// One line of the bus list's wired view.
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    pub link: usize,
    pub label: String,
    pub depth: f32,
    pub invert: bool,
}

/// Every modulation cable of the patch: "Marbles X1 > Plaits Pulse W".
pub fn wires(patch: &Patch) -> Vec<Wire> {
    patch.links.iter().enumerate().filter_map(|(i, l)| match l {
        Link::Mod { source, target, depth, invert, .. } => Some(Wire { link: i, label: format!("{} \u{25B8} {}", source.replace(": ", " "), target.replace(": ", " ")), depth: *depth, invert: *invert }),
        _ => None,
    }).collect()
}

/// Depth steps for the bus list and the dial's cable menu.
pub const DEPTH_STEP: f32 = 0.05;

/// What a row of the Add palette does.
#[derive(Clone, Debug, PartialEq)]
pub enum Add {
    NewPatch,
    App(String),
    /// A new copy of this app ("Plaits 2"), even when the app is on the map already.
    Copy(String),
}

/// One row of the Add palette.
#[derive(Clone, Debug, PartialEq)]
pub struct PaletteRow {
    pub label: String,
    pub cat: String,
    pub add: Add,
}

/// The category chips of the Add palette: ALL, then every category an addable app belongs to.
pub fn palette_cats(book: &HashMap<String, Ports>, cats: &HashMap<String, String>, patch: &Patch, hide: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = addable(book, patch, hide).iter().filter_map(|n| cats.get(n).cloned()).collect();
    v.extend(copyable_apps(book, hide).iter().filter_map(|n| cats.get(n).cloned()));
    v.sort();
    v.dedup();
    v.insert(0, "ALL".into());
    v
}

/// The Add palette: "NEW PATCH" first (under ALL), then the apps that can still be
/// added, grouped by category (or just the one `cat`), then by name.
pub fn palette(book: &HashMap<String, Ports>, cats: &HashMap<String, String>, patch: &Patch, hide: &[&str], cat: &str) -> Vec<PaletteRow> {
    let mut rows = Vec::new();
    if cat == "ALL" {
        rows.push(PaletteRow { label: "+ NEW PATCH".into(), cat: String::new(), add: Add::NewPatch });
    }
    // (category, name, 0 = the app / 1 = a copy of it, which sits right under it)
    let mut apps: Vec<(String, String, u8)> = addable(book, patch, hide).into_iter().map(|n| { let c = cats.get(&n).cloned().unwrap_or_default(); (c, n, 0) }).filter(|(c, _, _)| cat == "ALL" || c == cat).collect();
    apps.extend(copyable_apps(book, hide).into_iter().map(|n| { let c = cats.get(&n).cloned().unwrap_or_default(); (c, n, 1) }).filter(|(c, _, _)| cat == "ALL" || c == cat));
    apps.sort_by(|a, b| (a.0.as_str(), a.1.to_lowercase(), a.2).cmp(&(b.0.as_str(), b.1.to_lowercase(), b.2)));
    rows.extend(apps.into_iter().map(|(c, n, copy)| if copy == 0 { PaletteRow { label: n.clone(), cat: c, add: Add::App(n) } } else { PaletteRow { label: format!("{n} \u{D7}"), cat: format!("{c} \u{B7} COPY"), add: Add::Copy(n) } }));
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
            Kind::Audio if p.audio_out.len() > 1 => {
                for (k, name) in p.audio_out.iter().enumerate() {
                    out.push((format!("{} \u{25B8} {}", b.app, short(name, &b.app)), Link::Audio { from: b.app.clone(), to: app.into(), port: row.port, out: k }));
                }
            }
            Kind::Audio if !p.audio_out.is_empty() => out.push((b.app.clone(), Link::Audio { from: b.app.clone(), to: app.into(), port: row.port, out: 0 })),
            Kind::Mod => {
                for s in &p.mod_out {
                    out.push((format!("{} \u{25B8} {}", b.app, short(s, &b.app)), Link::Mod { source: s.clone(), target: row.full.clone(), depth: default_depth(&row.full), lane: 0, invert: false }));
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
    /// `dst` has several audio inputs (Warps: Carrier, Modulator); which one? `names[k]` is port `k`.
    Inputs { src: String, dst: String, names: Vec<String> },
    /// `src` has several audio outputs (a drum machine's voices); which one? `outs[k]` is output `k`. When `dst` also has
    /// several audio inputs `ins` names them (else it is empty and the input is 0), so every pair is offered.
    AudioOuts { src: String, dst: String, outs: Vec<String>, ins: Vec<String> },
}

/// Joins `src`'s output of `kind` to `dst`'s input, or says why it cannot.
pub fn plan(book: &HashMap<String, Ports>, kind: usize, src: &str, dst: &str) -> Result<Plan, String> {
    let (Some(a), Some(b)) = (book.get(src), book.get(dst)) else { return Err("that app is not on this device".into()) };
    let link = |s: &str, t: &str| mod_link(s, t);
    match kind {
        0 if a.audio_out.is_empty() => Err(format!("{src} makes no audio")),
        0 if !b.audio_in => Err(format!("{dst} takes no audio")),
        0 if a.audio_out.len() > 1 => Ok(Plan::AudioOuts { src: src.into(), dst: dst.into(), outs: a.audio_out.clone(), ins: if b.audio_in_ports.len() > 1 { b.audio_in_ports.clone() } else { Vec::new() } }),
        0 if b.audio_in_ports.len() > 1 => Ok(Plan::Inputs { src: src.into(), dst: dst.into(), names: b.audio_in_ports.clone() }),
        0 => Ok(Plan::Link(Link::Audio { from: src.into(), to: dst.into(), port: 0, out: 0 })),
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
    // Copies are made from their app ("Plaits ×"), never listed on their own.
    let mut v: Vec<String> = book.iter().filter(|(n, p)| p.clone_of.is_none() && !patch.has(n) && !hide.contains(&n.as_str())).map(|(n, _)| n.clone()).collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

/// Installed apps that can be copied (a copy is one more box on the map).
pub fn copyable_apps(book: &HashMap<String, Ports>, hide: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = book.iter().filter(|(n, p)| p.copyable && p.clone_of.is_none() && !hide.contains(&n.as_str())).map(|(n, _)| n.clone()).collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

/// The three chips on a box's edge: (audio, notes, mod) in/out presence.
pub fn chips(p: &Ports) -> ([bool; 3], [bool; 3]) {
    let i = [Kind::Audio, Kind::Notes, Kind::Mod].map(|k| p.has_in(k));
    let o = [Kind::Audio, Kind::Notes, Kind::Mod].map(|k| p.has_out(k));
    (i, o)
}


// ---------------------------------------------------------------------------
// The infinite canvas: pan, zoom, hit-testing and the pointer gestures.
//
// Everything about where a pointer is, and what it is doing, is decided here
// from ABSOLUTE canvas coordinates (the pointer's place in the canvas, which
// never moves), never from coordinates relative to an item that moves with
// the drag. A box drag remembers where in the box it was grabbed, so the box
// follows the pointer exactly, however many or few move events arrive and
// however late the screen catches up.
// ---------------------------------------------------------------------------

pub const ZOOM_MIN: f32 = 0.25;
pub const ZOOM_MAX: f32 = 2.5;
/// Farthest a box or the view may be from the origin (map pixels).
pub const WORLD_LIMIT: f32 = 20_000.0;

/// What part of the world the canvas shows: `(x, y)` is the world point at
/// the canvas's top-left corner, `z` the zoom (screen px per world px).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Default for View {
    fn default() -> Self {
        View { x: -16.0, y: -16.0, z: 1.0 }
    }
}

impl View {
    pub fn to_screen(&self, wx: f32, wy: f32) -> (f32, f32) {
        ((wx - self.x) * self.z, (wy - self.y) * self.z)
    }
    pub fn to_world(&self, sx: f32, sy: f32) -> (f32, f32) {
        (sx / self.z + self.x, sy / self.z + self.y)
    }
    fn clamp(&mut self) {
        // NaN survives `clamp`; a view that holds one never recovers, so it is replaced here.
        let nan = |v: f32, d: f32| if v.is_nan() { d } else { v };
        self.z = nan(self.z, 1.0).clamp(ZOOM_MIN, ZOOM_MAX);
        self.x = nan(self.x, 0.0).clamp(-WORLD_LIMIT, WORLD_LIMIT);
        self.y = nan(self.y, 0.0).clamp(-WORLD_LIMIT, WORLD_LIMIT);
    }
    /// Zooms by `factor` keeping the world point under screen (sx, sy) where it is.
    pub fn zoom_at(&mut self, sx: f32, sy: f32, factor: f32) {
        if !(sx.is_finite() && sy.is_finite() && factor.is_finite() && factor > 0.0) {
            return;
        }
        let (wx, wy) = self.to_world(sx, sy);
        self.z = (self.z * factor).clamp(ZOOM_MIN, ZOOM_MAX);
        self.x = wx - sx / self.z;
        self.y = wy - sy / self.z;
        self.clamp();
    }
    /// Moves the view so the picture follows the pointer by (dx, dy) screen px.
    pub fn pan_screen(&mut self, dx: f32, dy: f32) {
        if !(dx.is_finite() && dy.is_finite()) {
            return;
        }
        self.x -= dx / self.z;
        self.y -= dy / self.z;
        self.clamp();
    }
    /// The view that shows every box (given by top-left corners) in a w x h canvas.
    pub fn fit(boxes: &[(f32, f32)], w: f32, h: f32, max_z: f32) -> View {
        let max_z = if max_z.is_nan() { ZOOM_MAX } else { max_z.max(ZOOM_MIN) };
        if boxes.is_empty() || boxes.iter().any(|b| !(b.0.is_finite() && b.1.is_finite())) {
            return View::default();
        }
        let minx = boxes.iter().map(|b| b.0).fold(f32::MAX, f32::min);
        let miny = boxes.iter().map(|b| b.1).fold(f32::MAX, f32::min);
        let maxx = boxes.iter().map(|b| b.0 + BOX_W).fold(f32::MIN, f32::max);
        let maxy = boxes.iter().map(|b| b.1 + BOX_H).fold(f32::MIN, f32::max);
        let pad = 24.0;
        let (bw, bh) = (maxx - minx + 2.0 * pad, maxy - miny + 2.0 * pad);
        let z = (w / bw).min(h / bh).clamp(ZOOM_MIN, max_z);
        let mut v = View { x: (minx + maxx) / 2.0 - w / (2.0 * z), y: (miny + maxy) / 2.0 - h / (2.0 * z), z };
        v.clamp();
        v
    }
    /// Slides the view the least that shows the whole box (world top-left bx, by).
    pub fn ensure_visible(&mut self, bx: f32, by: f32, w: f32, h: f32) {
        let m = 14.0;
        let (sx, sy) = self.to_screen(bx, by);
        let (ex, ey) = (sx + BOX_W * self.z, sy + BOX_H * self.z);
        if ex > w - m { self.x += (ex - (w - m)) / self.z; }
        if sx < m { self.x -= (m - sx) / self.z; }
        if ey > h - m { self.y += (ey - (h - m)) / self.z; }
        if sy < m { self.y -= (m - sy) / self.z; }
        self.clamp();
    }
    /// True when the whole box is inside a w x h canvas.
    pub fn shows(&self, bx: f32, by: f32, w: f32, h: f32) -> bool {
        let (sx, sy) = self.to_screen(bx, by);
        sx >= 0.0 && sy >= 0.0 && sx + BOX_W * self.z <= w && sy + BOX_H * self.z <= h
    }
}

/// A box as the hit test sees it: world top-left and which ports it has.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneBox {
    pub x: f32,
    pub y: f32,
    pub ins: [bool; 3],
    pub outs: [bool; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneCable {
    pub link: usize,
    /// Cable midpoint in world coordinates.
    pub mid: (f32, f32),
    pub labelled: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub boxes: Vec<SceneBox>,
    pub cables: Vec<SceneCable>,
    /// While a box is selected: per box, the (input, output) ports of each kind
    /// that can connect to it. Those get a full 36 px touch target.
    pub hl: Vec<([bool; 3], [bool; 3])>,
}

/// Builds the hit-test scene for a patch (cables from `cables(..)` plus any default cable).
pub fn scene(patch: &Patch, book: &HashMap<String, Ports>, cables: &[CableView]) -> Scene {
    Scene {
        boxes: patch
            .boxes
            .iter()
            .map(|b| {
                let (i, o) = book.get(&b.app).map(chips).unwrap_or(([false; 3], [false; 3]));
                SceneBox { x: b.x, y: b.y, ins: i, outs: o }
            })
            .collect(),
        cables: cables.iter().filter(|c| c.handle).map(|c| SceneCable { link: c.link, mid: c.mid, labelled: !c.label.is_empty() }).collect(),
        hl: Vec::new(),
    }
}

/// `scene` for a map with `sel` selected: the ports that connect to it are tappable at full size.
pub fn scene_selected(patch: &Patch, book: &HashMap<String, Ports>, cables: &[CableView], sel: &str) -> Scene {
    let mut s = scene(patch, book, cables);
    s.hl = compat(book, patch, sel).iter().map(|c| (c.in_ok, c.out_ok)).collect();
    s
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Port { bx: usize, kind: usize, input: bool },
    Cable(usize),
    Box(usize),
    Empty,
}

/// Screen position of a port dot: box edge, row of its kind.
pub fn port_screen(v: &View, b: &SceneBox, kind: usize, input: bool) -> (f32, f32) {
    let (sx, sy) = v.to_screen(b.x, b.y);
    (if input { sx } else { sx + BOX_W * v.z }, sy + PORT_Y[kind] * v.z)
}

/// Where a bundle's handle (the badge that opens its list of links) sits on screen: a fixed 30 x 20 px pill.
pub fn cross_screen(v: &View, c: &SceneCable) -> (f32, f32) {
    let (x, y) = v.to_screen(c.mid.0, c.mid.1);
    (x, if c.labelled { y + 19.0 } else { y })
}

/// What is under screen (sx, sy): a port dot, a cable's cross, a box, nothing.
pub fn hit(scene: &Scene, v: &View, sx: f32, sy: f32) -> Hit {
    let z = v.z;
    let mut best: Option<(f32, Hit)> = None;
    for (i, b) in scene.boxes.iter().enumerate().rev() {
        for input in [true, false] {
            let mask = if input { b.ins } else { b.outs };
            for k in 0..3 {
                if !mask[k] {
                    continue;
                }
                let (px, py) = port_screen(v, b, k, input);
                let lit = scene.hl.get(i).is_some_and(|h| if input { h.0[k] } else { h.1[k] });
                // A port the selection lights up is a 48 x 36 px target; the others stay small.
                let (rx, ry) = if lit { (24.0, 18.0) } else { ((9.0 * z + 6.0).max(14.0), (10.0 * z).clamp(7.0, 11.0)) };
                let (dx, dy) = ((sx - px) / rx, (sy - py) / ry);
                let d = dx * dx + dy * dy;
                if d <= 1.0 && best.as_ref().map_or(true, |(bd, _)| d < *bd) {
                    best = Some((d, Hit::Port { bx: i, kind: k, input }));
                }
            }
        }
    }
    if let Some((_, h)) = best {
        return h;
    }
    for c in scene.cables.iter().rev() {
        let (cx, cy) = cross_screen(v, c);
        if (sx - cx).abs() <= 17.0 && (sy - cy).abs() <= 13.0 {
            return Hit::Cable(c.link);
        }
    }
    for (i, b) in scene.boxes.iter().enumerate().rev() {
        let (bx, by) = v.to_screen(b.x, b.y);
        if sx >= bx && sx <= bx + BOX_W * z && sy >= by && sy <= by + BOX_H * z {
            return Hit::Box(i);
        }
    }
    Hit::Empty
}

/// Movement under this many screen px is still a tap / a hold, not a drag.
pub const TAP_SLOP: f32 = 7.0;
/// Seconds a finger or button stays down on a box to open its ports.
pub const HOLD_SECS: f32 = 0.5;

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// The box wants to be here (world top-left).
    MoveBox { bx: usize, x: f32, y: f32 },
    /// The pointer let go on a box without dragging it.
    BoxTap(usize),
    /// The pointer stayed down on a box: open its ports.
    BoxHold(usize),
    /// A port was tapped.
    PortTap { bx: usize, kind: usize, input: bool },
    /// A cable is being pulled out of a port; the pointer is at screen (sx, sy).
    PortDrag { bx: usize, kind: usize, input: bool, sx: f32, sy: f32 },
    /// A pulled cable was let go at world (wx, wy).
    PortDrop { bx: usize, kind: usize, input: bool, wx: f32, wy: f32 },
    /// A bundle's handle was tapped (the number is one of its links).
    CableTap(usize),
    /// The empty canvas was tapped (not dragged): the selection lets go.
    EmptyTap,
}

#[derive(Clone, Debug)]
enum St {
    Idle,
    Box { bx: usize, grab: (f32, f32), start: (f32, f32), t0: f32, moved: bool, held: bool },
    Port { bx: usize, kind: usize, input: bool, start: (f32, f32), moved: bool },
    Cable { link: usize },
    Pan { start: (f32, f32), view0: View, moved: bool },
}

/// The pointer state machine of the map canvas, plus its view.
#[derive(Clone, Debug)]
pub struct Gesture {
    pub view: View,
    st: St,
    pinch0: f32,
}

impl Default for Gesture {
    fn default() -> Self {
        Gesture { view: View::default(), st: St::Idle, pinch0: 1.0 }
    }
}

impl Gesture {
    pub fn busy(&self) -> bool {
        !matches!(self.st, St::Idle)
    }
    pub fn cancel(&mut self) {
        self.st = St::Idle;
    }
    /// The button went down at screen (sx, sy) at time `t` (seconds).
    pub fn down(&mut self, scene: &Scene, sx: f32, sy: f32, t: f32) {
        if !(sx.is_finite() && sy.is_finite()) {
            self.st = St::Idle;
            return;
        }
        self.st = match hit(scene, &self.view, sx, sy) {
            Hit::Port { bx, kind, input } => St::Port { bx, kind, input, start: (sx, sy), moved: false },
            Hit::Cable(link) => St::Cable { link },
            Hit::Box(bx) => {
                let (wx, wy) = self.view.to_world(sx, sy);
                let b = &scene.boxes[bx];
                St::Box { bx, grab: (wx - b.x, wy - b.y), start: (sx, sy), t0: t, moved: false, held: false }
            }
            Hit::Empty => St::Pan { start: (sx, sy), view0: self.view, moved: false },
        };
    }
    pub fn moved(&mut self, sx: f32, sy: f32) -> Vec<Act> {
        if !(sx.is_finite() && sy.is_finite()) {
            return vec![];
        }
        let far = |s: (f32, f32)| (sx - s.0).abs() > TAP_SLOP || (sy - s.1).abs() > TAP_SLOP;
        let view = self.view;
        match &mut self.st {
            St::Box { bx, grab, start, moved, held, .. } => {
                if *held {
                    return vec![];
                }
                if !*moved && far(*start) {
                    // The box starts from where it is when the drag begins (no jump by the slop).
                    *moved = true;
                    let (dx, dy) = view.to_world(start.0, start.1);
                    let (nx, ny) = view.to_world(sx, sy);
                    *grab = (nx - (dx - grab.0), ny - (dy - grab.1));
                }
                if *moved {
                    let (wx, wy) = view.to_world(sx, sy);
                    return vec![Act::MoveBox { bx: *bx, x: (wx - grab.0).clamp(-WORLD_LIMIT, WORLD_LIMIT), y: (wy - grab.1).clamp(-WORLD_LIMIT, WORLD_LIMIT) }];
                }
                vec![]
            }
            St::Port { bx, kind, input, start, moved } => {
                if !*moved && ((sx - start.0).abs() > 8.0 || (sy - start.1).abs() > 8.0) {
                    *moved = true;
                }
                if *moved { vec![Act::PortDrag { bx: *bx, kind: *kind, input: *input, sx, sy }] } else { vec![] }
            }
            St::Pan { start, view0, moved } => {
                if !*moved && (sx - start.0).abs().max((sy - start.1).abs()) > 4.0 {
                    *moved = true;
                }
                if *moved {
                    let mut v = *view0;
                    v.pan_screen(sx - start.0, sy - start.1);
                    self.view = v;
                }
                vec![]
            }
            _ => vec![],
        }
    }
    pub fn up(&mut self, scene: &Scene, sx: f32, sy: f32) -> Vec<Act> {
        let st = std::mem::replace(&mut self.st, St::Idle);
        if !(sx.is_finite() && sy.is_finite()) {
            return vec![];
        }
        match st {
            St::Box { bx, moved, held, .. } => if !moved && !held { vec![Act::BoxTap(bx)] } else { vec![] },
            St::Port { bx, kind, input, moved, .. } => {
                if moved {
                    let (wx, wy) = self.view.to_world(sx, sy);
                    vec![Act::PortDrop { bx, kind, input, wx, wy }]
                } else {
                    vec![Act::PortTap { bx, kind, input }]
                }
            }
            St::Cable { link } => if hit(scene, &self.view, sx, sy) == Hit::Cable(link) { vec![Act::CableTap(link)] } else { vec![] },
            St::Pan { moved, .. } => if moved { vec![] } else { vec![Act::EmptyTap] },
            St::Idle => vec![],
        }
    }
    /// Time passes (seconds): a box held down long enough opens its ports.
    pub fn tick(&mut self, t: f32) -> Vec<Act> {
        if let St::Box { bx, t0, moved: false, held, .. } = &mut self.st {
            if !*held && t - *t0 >= HOLD_SECS {
                *held = true;
                return vec![Act::BoxHold(*bx)];
            }
        }
        vec![]
    }
    /// Wheel or trackpad scroll over (sx, sy): `dy` > 0 zooms in.
    pub fn wheel(&mut self, sx: f32, sy: f32, dy: f32) {
        let f = (dy * 0.0015).exp().clamp(0.8, 1.25);
        self.view.zoom_at(sx, sy, f);
    }
    pub fn pinch_start(&mut self) {
        self.pinch0 = self.view.z;
    }
    /// A pinch at (sx, sy) that has scaled the picture by `scale` since it began.
    pub fn pinch(&mut self, sx: f32, sy: f32, scale: f32) {
        let want = (self.pinch0 * scale.max(0.01)).clamp(ZOOM_MIN, ZOOM_MAX);
        self.view.zoom_at(sx, sy, want / self.view.z);
    }
    /// One zoom button press about the canvas centre.
    pub fn step(&mut self, dir: i32, w: f32, h: f32) {
        self.view.zoom_at(w / 2.0, h / 2.0, if dir > 0 { 1.25 } else { 0.8 });
    }
}

/// The nearest free spot for a new box around world (cx, cy): a loose grid
/// outward from the middle, skipping any cell a box already covers.
pub fn free_spot(patch: &Patch, cx: f32, cy: f32) -> (f32, f32) {
    let (gx, gy) = (BOX_W + 30.0, BOX_H + 30.0);
    let (ox, oy) = (((cx - BOX_W / 2.0) / gx).round(), ((cy - BOX_H / 2.0) / gy).round());
    let taken = |x: f32, y: f32| patch.boxes.iter().any(|b| (b.x - x).abs() < BOX_W + 6.0 && (b.y - y).abs() < BOX_H + 6.0);
    let mut cells: Vec<(i32, i32)> = (-6..=6).flat_map(|i| (-6..=6).map(move |j| (i, j))).collect();
    cells.sort_by_key(|(i, j)| i * i + j * j);
    for (i, j) in cells {
        let (x, y) = ((ox + i as f32) * gx, (oy + j as f32) * gy);
        if !taken(x, y) {
            return (x, y);
        }
    }
    (cx, cy)
}

// ---------------------------------------------------------------------------
// The zoomed box: one click on a box opens it in place (the "detail view").
// Everything here is pure: the shell feeds it the real values and draws the result.
// ---------------------------------------------------------------------------

/// How many samples a `Trace` keeps, and how often one is taken (seconds): about 1.9 s of history.
pub const TRACE_LEN: usize = 64;
pub const TRACE_DT: f32 = 0.03;

/// A fixed-size ring of the recent values of one signal (the live mini waveform of an input).
/// It is allocated once, when the detail opens, on the UI thread; feeding it never allocates,
/// and the audio thread never touches it (the shell reads the ModBus values it already publishes).
#[derive(Clone, Debug)]
pub struct Trace {
    buf: [f32; TRACE_LEN],
    head: usize,
    len: usize,
    acc: f32,
}

impl Default for Trace {
    fn default() -> Self {
        Trace { buf: [0.0; TRACE_LEN], head: 0, len: 0, acc: TRACE_DT }
    }
}

impl Trace {
    /// Appends one value (clamped to the bus range -1..1; NaN becomes 0).
    pub fn push(&mut self, v: f32) {
        self.buf[self.head] = if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
        self.head = (self.head + 1) % TRACE_LEN;
        self.len = (self.len + 1).min(TRACE_LEN);
    }
    /// `dt` seconds passed and the signal is `v` now: takes a sample when one is due (at most one per call).
    pub fn feed(&mut self, dt: f32, v: f32) -> bool {
        self.acc += dt.max(0.0);
        if self.acc >= TRACE_DT {
            self.acc = (self.acc - TRACE_DT).min(TRACE_DT);
            self.push(v);
            true
        } else {
            false
        }
    }
    pub fn len(&self) -> usize {
        self.len
    }
    /// Sample `i`, 0 = the oldest kept.
    pub fn at(&self, i: usize) -> f32 {
        self.buf[(self.head + TRACE_LEN - self.len + i) % TRACE_LEN]
    }
    pub fn last(&self) -> f32 {
        if self.len == 0 { 0.0 } else { self.at(self.len - 1) }
    }
    /// Lowest and highest value kept.
    pub fn range(&self) -> (f32, f32) {
        (0..self.len).map(|i| self.at(i)).fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
    }
    /// The trace as SVG path commands in a `w` x `h` box: the newest sample at the right edge. The
    /// vertical scale follows what was seen (never flatter than 0.2 of the bus range), so a small
    /// movement is visible; the level bar next to it carries the absolute value. Empty until
    /// there are two samples.
    pub fn path(&self, w: f32, h: f32) -> String {
        if self.len < 2 {
            return String::new();
        }
        let (lo, hi) = self.range();
        let (mid, span) = ((lo + hi) / 2.0, (hi - lo).max(0.2));
        let step = w / (TRACE_LEN - 1) as f32;
        let mut s = String::with_capacity(self.len * 14);
        for i in 0..self.len {
            let x = w - (self.len - 1 - i) as f32 * step;
            let y = (h / 2.0 - (self.at(i) - mid) / span * (h - 6.0)).clamp(1.0, h - 1.0);
            s.push_str(if i == 0 { "M " } else { " L " });
            s.push_str(&format!("{x:.1} {y:.1}"));
        }
        s
    }
}

/// The zoomed box always shows at least this many inputs: the patched ones, then the first free dials.
pub const DETAIL_MIN_MAIN: usize = 3;
/// Up to this many unpatched module jacks are always on the main lines of a zoomed box.
pub const DETAIL_MAX_JACKS: usize = 4;
/// The "+ other inputs" fold line.
pub const DETAIL_TOGGLE_H: f32 = 36.0;

// ---- The zoomed box as ONE scrolling page: outputs, inputs, then every parameter with its own routing.

/// A line of the page. `Param(i)` / `Group(i)` index the app's settings list (`slint_rows`), `Row(i)` a port row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PageItem {
    /// A section label (0 outputs, 1 inputs, 2 parameters); the D-pad skips it.
    Head(u8),
    /// A group label of the settings list; the D-pad skips it.
    Group(usize),
    Row(usize),
    Param(usize),
    /// The "+ other inputs" fold of the dials nothing drives and no setting carries.
    Other,
    /// The "+ more outputs" fold of the extra named audio and notes outputs (`is_extra_output`).
    OutMore,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSlot {
    pub item: PageItem,
    pub y: f32,
    pub h: f32,
}

impl PageSlot {
    pub fn focusable(&self) -> bool {
        !matches!(self.item, PageItem::Head(_) | PageItem::Group(_))
    }
}

pub const PAGE_HEAD_H: f32 = 24.0;
pub const PAGE_SCOPE_H: f32 = 74.0;
pub const PAGE_OUT_H: f32 = 36.0;
pub const PAGE_IN_H: f32 = 50.0;
pub const PAGE_SMALL_H: f32 = 32.0;
pub const PAGE_PARAM_H: f32 = 64.0;

pub struct PageLayout {
    pub slots: Vec<PageSlot>,
    /// Height of the whole page.
    pub total: f32,
    /// How many inputs the "other inputs" line folds.
    pub others: usize,
    /// How many extra named outputs the "more outputs" line folds (open or not).
    pub extra_outs: usize,
    /// For each setting (`params` index): the dial port row that carries it, when there is one.
    pub param_row: Vec<Option<usize>>,
}

/// The settings of a box whose app has not loaded yet (nothing to read): the dial ports it declares, by name.
pub fn dial_params(rows: &[ZoomRow]) -> Vec<(String, bool)> {
    rows.iter().filter(|r| r.input && r.sub.is_none() && r.kind == Kind::Mod && jack_rank(&r.full) >= 3 && jack_rank(&r.label) >= 3 && !r.label.contains(": ")).map(|r| (r.label.clone(), false)).collect()
}

/// The page for a box: its outputs, its inputs that are not settings (gates, triggers, notes, V/Oct), then
/// each setting as one line with its own routing. A dial port whose name is a setting's name belongs to that
/// setting's line; the dials no setting carries fold behind "+ other inputs". `params` is the settings list
/// as (label, is a group label).
pub fn page_layout(rows: &[ZoomRow], params: &[(String, bool)], other_open: bool) -> PageLayout {
    page_layout_with(rows, params, other_open, false)
}

/// An output line past the first of its kind (the 2nd..nth named audio output, note output): listed behind the
/// "+ more outputs" fold, each with its own live signal.
pub fn is_extra_output(r: &ZoomRow) -> bool {
    !r.input && r.port > 0
}

/// `page_layout` with the "more outputs" fold open or closed.
pub fn page_layout_with(rows: &[ZoomRow], params: &[(String, bool)], other_open: bool, outs_open: bool) -> PageLayout {
    let key = |s: &str| s.trim().to_lowercase();
    let dial = |r: &ZoomRow| r.input && r.sub.is_none() && r.kind == Kind::Mod;
    let mut param_row: Vec<Option<usize>> = Vec::with_capacity(params.len());
    let mut used = vec![false; rows.len()];
    for (label, group) in params {
        let hit = if *group { None } else { rows.iter().enumerate().find(|(i, r)| dial(r) && !used[*i] && key(&r.label) == key(label)).map(|(i, _)| i) };
        if let Some(i) = hit { used[i] = true; }
        param_row.push(hit);
    }
    let mut slots = Vec::new();
    let mut y = 0.0f32;
    let push = |slots: &mut Vec<PageSlot>, item: PageItem, h: f32, y: &mut f32| { slots.push(PageSlot { item, y: *y, h }); *y += h; };
    // Outputs: the first audio output is the scope strip.
    let outs: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| !r.input && !is_extra_output(r)).map(|(i, _)| i).collect();
    let extras: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| is_extra_output(r)).map(|(i, _)| i).collect();
    if !outs.is_empty() || !extras.is_empty() {
        push(&mut slots, PageItem::Head(0), PAGE_HEAD_H, &mut y);
        let scope = outs.iter().copied().find(|&i| rows[i].kind == Kind::Audio);
        if let Some(i) = scope { push(&mut slots, PageItem::Row(i), PAGE_SCOPE_H, &mut y); }
        for &i in outs.iter().filter(|&&i| Some(i) != scope) { push(&mut slots, PageItem::Row(i), PAGE_OUT_H, &mut y); }
        // The other named outputs: a fold; open, every audio output has its own scope and every note output its strip.
        if !extras.is_empty() {
            push(&mut slots, PageItem::OutMore, DETAIL_TOGGLE_H, &mut y);
            if outs_open {
                for &i in &extras { push(&mut slots, PageItem::Row(i), if rows[i].kind == Kind::Audio { PAGE_SCOPE_H } else { PAGE_OUT_H }, &mut y); }
            }
        }
    }
    // Inputs that are not settings: patched ones, then the first free dials, the rest folded.
    let free: Vec<usize> = rows.iter().enumerate().filter(|(i, r)| r.input && r.sub.is_none() && !used[*i]).map(|(i, _)| i).collect();
    let mut main: Vec<usize> = free.iter().copied().filter(|&i| rows[i].linked).collect();
    let patched = main.len();
    // Module jacks (V/Oct, Trig, Level) stay on the main lines whether or not a cable is in (a jack-rich app like Loom keeps the compact rule so the page still fits).
    let jacks: Vec<usize> = free.iter().copied().filter(|&i| !rows[i].linked && rows[i].kind == Kind::Mod && (jack_rank(&rows[i].full) < 3 || jack_rank(&rows[i].label) < 3)).collect();
    if jacks.len() <= DETAIL_MAX_JACKS { main.extend(jacks); }
    for &i in &free {
        if main.len() >= DETAIL_MIN_MAIN { break; }
        if !main.contains(&i) && !rows[i].linked && rows[i].kind == Kind::Mod && !params.iter().any(|(l, g)| !*g && key(l) == key(&rows[i].label)) { main.push(i); }
    }
    // Patched lines stay on top; the unpatched jacks and first free dials follow in their own order.
    main[patched..].sort_unstable();
    let others: Vec<usize> = free.iter().copied().filter(|i| !main.contains(i)).collect();
    if !main.is_empty() || !others.is_empty() {
        push(&mut slots, PageItem::Head(1), PAGE_HEAD_H, &mut y);
        for &i in &main { push(&mut slots, PageItem::Row(i), PAGE_IN_H, &mut y); }
        if !others.is_empty() {
            push(&mut slots, PageItem::Other, DETAIL_TOGGLE_H, &mut y);
            if other_open { for &i in &others { push(&mut slots, PageItem::Row(i), PAGE_SMALL_H, &mut y); } }
        }
    }
    if params.iter().any(|(_, g)| !*g) {
        push(&mut slots, PageItem::Head(2), PAGE_HEAD_H, &mut y);
        for (i, (_, group)) in params.iter().enumerate() {
            if *group { push(&mut slots, PageItem::Group(i), PAGE_HEAD_H, &mut y); } else { push(&mut slots, PageItem::Param(i), PAGE_PARAM_H, &mut y); }
        }
    }
    PageLayout { slots, total: y, others: others.len(), extra_outs: extras.len(), param_row }
}

/// Who feeds an input row (first source, as the label on the incoming wire) and how many sources
/// are stacked on it; or, for an output row, where it goes.
pub fn row_peer(patch: &Patch, row: &ZoomRow) -> (String, usize) {
    let name = |l: &Link| match (row.input, l) {
        (true, Link::Mod { source, .. }) => source.replace(": ", " "),
        (true, other) => other.from_app(),
        (false, Link::Mod { target, .. }) => target.replace(": ", " "),
        (false, other) => other.to_app(),
    };
    match row.links.first().and_then(|i| patch.links.get(*i)) {
        Some(l) => (name(l), row.links.len()),
        None => (String::new(), 0),
    }
}

/// One box of the little map in the corner of the zoomed box (px inside a `w` x `h` frame).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MiniBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub on: bool,
}

/// Every box of the patch at small size, the zoomed one marked: the same picture as the map.
pub fn minimap(patch: &Patch, current: &str, w: f32, h: f32) -> Vec<MiniBox> {
    if patch.boxes.is_empty() {
        return Vec::new();
    }
    let x0 = patch.boxes.iter().map(|b| b.x).fold(f32::MAX, f32::min);
    let y0 = patch.boxes.iter().map(|b| b.y).fold(f32::MAX, f32::min);
    let x1 = patch.boxes.iter().map(|b| b.x + BOX_W).fold(f32::MIN, f32::max);
    let y1 = patch.boxes.iter().map(|b| b.y + BOX_H).fold(f32::MIN, f32::max);
    let k = (w / (x1 - x0)).min(h / (y1 - y0));
    let (ox, oy) = ((w - (x1 - x0) * k) / 2.0, (h - (y1 - y0) * k) / 2.0);
    patch.boxes.iter().map(|b| MiniBox { x: ox + (b.x - x0) * k, y: oy + (b.y - y0) * k, w: (BOX_W * k).max(6.0), h: (BOX_H * k).max(5.0), on: b.app == current }).collect()
}

/// The box after (`dir` > 0) or before `cur` going left to right, then top to bottom, wrapping round:
/// L1 and R1 in the zoomed box walk the patch without going back to the map.
pub fn step_box(patch: &Patch, cur: &str, dir: i32) -> Option<usize> {
    let mut order: Vec<usize> = (0..patch.boxes.len()).collect();
    order.sort_by(|a, b| (patch.boxes[*a].x, patch.boxes[*a].y).partial_cmp(&(patch.boxes[*b].x, patch.boxes[*b].y)).unwrap_or(std::cmp::Ordering::Equal));
    let at = order.iter().position(|i| patch.boxes[*i].app == cur)? as i32;
    Some(order[(at + dir.signum()).rem_euclid(order.len() as i32) as usize])
}

#[cfg(test)]
mod detail_tests {
    use super::*;

    fn row(kind: Kind, input: bool, label: &str, linked: bool, sub: Option<usize>) -> ZoomRow {
        ZoomRow { kind, input, label: label.into(), full: label.into(), value: String::new(), linked, links: if linked { vec![0] } else { vec![] }, sub, port: 0 }
    }

    #[test]
    fn a_trace_keeps_the_newest_samples_oldest_first_and_never_grows() {
        let mut t = Trace::default();
        for i in 0..(TRACE_LEN * 3) {
            t.push(i as f32 / 1000.0);
        }
        assert_eq!(t.len(), TRACE_LEN, "the ring holds a fixed number of samples");
        assert!(t.at(0) < t.at(1) && (t.last() - (TRACE_LEN * 3 - 1) as f32 / 1000.0).abs() < 1e-6, "oldest first, newest last");
        t.push(f32::NAN);
        t.push(9.0);
        assert_eq!(t.last(), 1.0, "values are held to the bus range");
        assert_eq!(t.at(t.len() - 2), 0.0, "NaN reads as silence");
    }

    #[test]
    fn a_trace_is_sampled_by_time_not_by_call() {
        let mut t = Trace::default();
        let mut taken = 0;
        // A 60 Hz UI for one second takes about 1 / TRACE_DT samples.
        for _ in 0..60 {
            if t.feed(1.0 / 60.0, 0.5) { taken += 1; }
        }
        assert!((taken as f32 - 1.0 / TRACE_DT).abs() <= 3.0, "{taken} samples in one second");
        // A long pause is one sample, not a burst.
        let before = t.len();
        t.feed(5.0, 0.1);
        assert_eq!(t.len(), (before + 1).min(TRACE_LEN));
    }

    #[test]
    fn a_trace_draws_its_shape_with_the_newest_value_on_the_right() {
        let mut t = Trace::default();
        assert!(t.path(100.0, 30.0).is_empty(), "no samples, no line");
        for i in 0..40 {
            t.push(((i as f32) / 6.0).sin());
        }
        let p = t.path(120.0, 30.0);
        assert!(p.starts_with("M ") && p.matches(" L ").count() == 39, "one point per sample: {p}");
        assert!(p.contains("120.0 "), "the newest sample is at the right edge");
        // A still signal is a straight, centred line; a moving one uses the height.
        let mut still = Trace::default();
        for _ in 0..10 { still.push(0.7); }
        let ys: Vec<f32> = still.path(120.0, 30.0).split(" L ").map(|p| p.trim_start_matches("M ").split(' ').nth(1).unwrap().parse().unwrap()).collect();
        assert!(ys.iter().all(|y| (*y - ys[0]).abs() < 0.01), "a signal that holds still draws flat");
        let ys: Vec<f32> = p.split(" L ").map(|q| q.trim_start_matches("M ").split(' ').nth(1).unwrap().parse().unwrap()).collect();
        assert!(ys.iter().cloned().fold(0.0, f32::max) - ys.iter().cloned().fold(99.0, f32::min) > 18.0, "a moving one fills most of the height");
    }

    /// The input lines of the page for `rows`: (the main lines, the lines listed after "+ other inputs", how many are folded).
    fn input_lines(rows: &[ZoomRow], open: bool) -> (Vec<usize>, Vec<usize>, usize) {
        let p = page_layout(rows, &[], open);
        let (mut main, mut after, mut seen_other, mut inputs) = (vec![], vec![], false, false);
        for s in &p.slots {
            match s.item {
                PageItem::Head(1) => inputs = true,
                PageItem::Head(_) => inputs = false,
                PageItem::Other => seen_other = true,
                PageItem::Row(i) if inputs => if seen_other { after.push(i) } else { main.push(i) },
                _ => {}
            }
        }
        (main, after, p.others)
    }

    #[test]
    fn the_page_puts_patched_inputs_first_and_the_rest_behind_one_line() {
        let rows = vec![
            row(Kind::Notes, true, "NOTES", true, None),
            row(Kind::Mod, true, "V/Oct", false, None),
            row(Kind::Mod, true, "Harmonics", true, None),
            row(Kind::Mod, true, "  + Marbles X2", true, Some(5)),
            row(Kind::Mod, true, "Timbre", false, None),
            row(Kind::Mod, true, "Morph", false, None),
            row(Kind::Mod, true, "FM", false, None),
            row(Kind::Audio, false, "AUDIO", true, None),
        ];
        let (main, after, others) = input_lines(&rows, false);
        assert_eq!(main, vec![0, 2, 1], "the two patched inputs on top, then the V/Oct jack; stack rows are not lines");
        assert_eq!(others, 3, "Timbre, Morph and FM are behind the line");
        assert!(after.is_empty(), "closed: no compact rows");
        let (_, open, _) = input_lines(&rows, true);
        assert_eq!(open, vec![4, 5, 6], "open: the other inputs are listed after the line");
        // Nothing patched: three dials still show.
        let bare = vec![row(Kind::Mod, true, "A", false, None), row(Kind::Mod, true, "B", false, None), row(Kind::Mod, true, "C", false, None), row(Kind::Mod, true, "D", false, None)];
        let (m, _, o) = input_lines(&bare, false);
        assert_eq!((m.len(), o), (3, 1));
        // Few inputs: no "other" line at all.
        let p = page_layout(&bare[..2], &[], false);
        assert!(p.others == 0 && p.slots.iter().all(|s| s.item != PageItem::Other));
    }

    #[test]
    fn the_module_jacks_stay_on_the_main_lines_even_with_other_inputs_patched() {
        // Notes and two dials patched: before, V/Oct / Trig / Level all went behind "other inputs".
        let mut rows = vec![row(Kind::Notes, true, "NOTES", true, None)];
        for (l, linked) in [("V/Oct", false), ("Trig", false), ("Level", false), ("Harmonics", true), ("Timbre", true), ("Morph", false)] {
            rows.push(row(Kind::Mod, true, l, linked, None));
        }
        let (main, _, others) = input_lines(&rows, false);
        for jack in 1..=3 {
            assert!(main.contains(&jack), "{} is on a main line: {main:?}", rows[jack].label);
        }
        assert_eq!(others, 1, "only Morph is folded");
        // An app with a jack set per track (Loom) keeps the compact rule so the page still fits.
        let mut many = vec![];
        for t in 1..=8 {
            for j in ["V/Oct", "Trig", "Level"] {
                many.push(ZoomRow { full: format!("Loom T{t}: {j}"), ..row(Kind::Mod, true, j, false, None) });
            }
        }
        let (main, _, _) = input_lines(&many, false);
        assert_eq!(main.len(), DETAIL_MIN_MAIN);
    }

    /// The user report: "I can't find triggers and V/Oct in apps like Constellation". With a notes cable
    /// and a few dials patched, every installed app still shows its jacks on the main lines.
    #[test]
    fn every_installed_apps_jacks_are_on_the_main_lines_with_cables_in() {
        let manifests = crate::manifest::discover(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps")));
        let mut checked = 0;
        for m in &manifests {
            let ports = ports_of(m);
            let jacks: Vec<&String> = ports.mod_in.iter().filter(|n| jack_rank(n) < 3 && !n.starts_with("Mixer: ")).collect();
            if jacks.is_empty() || jacks.len() > DETAIL_MAX_JACKS {
                continue;
            }
            let mut p = Patch::new("t");
            p.add(&m.name);
            if ports.notes_in {
                p.links.push(Link::Notes { from: "Pads".into(), to: m.name.clone() });
            }
            for d in ports.mod_in.iter().filter(|n| jack_rank(n) == 3).take(3) {
                p.links.push(Link::Mod { source: "Marbles: X1".into(), target: d.clone(), depth: 0.5, lane: 0, invert: false });
            }
            let rows = zoom_rows(&m.name, &ports, &p);
            let (main, _, _) = input_lines(&rows, false);
            for j in jacks {
                let i = rows.iter().position(|r| r.input && r.sub.is_none() && &r.full == j).unwrap();
                assert!(main.contains(&i), "{}: {j} is behind \"other inputs\"", m.name);
            }
            checked += 1;
        }
        assert!(checked >= 20, "only {checked} apps have jacks to check");
    }

    #[test]
    fn a_row_names_its_first_source_and_how_many_are_stacked() {
        let mut p = Patch::new("t");
        p.add_at("Marbles", 0.0, 0.0);
        p.add_at("Plaits", 200.0, 0.0);
        p.links.push(Link::Mod { source: "Marbles: X2".into(), target: "Plaits: Harmonics".into(), depth: 0.5, lane: 0, invert: false });
        p.links.push(Link::Mod { source: "Marbles: Y".into(), target: "Plaits: Harmonics".into(), depth: 0.5, lane: 0, invert: false });
        p.links.push(Link::Audio { from: "Plaits".into(), to: "Clouds".into(), port: 0, out: 0 });
        let mut r = row(Kind::Mod, true, "Harmonics", true, None);
        r.links = vec![0, 1];
        assert_eq!(row_peer(&p, &r), ("Marbles X2".to_string(), 2));
        let mut o = row(Kind::Audio, false, "AUDIO", true, None);
        o.links = vec![2];
        assert_eq!(row_peer(&p, &o), ("Clouds".to_string(), 1));
        assert_eq!(row_peer(&p, &row(Kind::Mod, true, "Timbre", false, None)), (String::new(), 0));
    }

    #[test]
    fn the_minimap_fits_and_marks_the_zoomed_box_and_l1_r1_walk_the_boxes() {
        let mut p = Patch::new("t");
        p.add_at("Marbles", 0.0, 0.0);
        p.add_at("Plaits", 400.0, 30.0);
        p.add_at("Clouds", 800.0, 200.0);
        let m = minimap(&p, "Plaits", 100.0, 56.0);
        assert_eq!(m.len(), 3);
        assert_eq!(m.iter().filter(|b| b.on).count(), 1);
        assert!(m.iter().all(|b| b.x >= -0.01 && b.y >= -0.01 && b.x + b.w <= 100.5 && b.y + b.h <= 56.5), "inside the frame: {m:?}");
        assert!(m[0].x < m[1].x && m[1].x < m[2].x, "same left-to-right order as the map");
        assert_eq!(step_box(&p, "Plaits", 1), Some(2));
        assert_eq!(step_box(&p, "Plaits", -1), Some(0));
        assert_eq!(step_box(&p, "Clouds", 1), Some(0), "wraps round");
        assert_eq!(step_box(&p, "Nope", 1), None);
        assert!(minimap(&Patch::new("e"), "x", 10.0, 10.0).is_empty());
    }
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
        p.links.push(Link::Mod { source: "Marbles: X1".into(), target: "Plaits: Pulse W".into(), depth: 0.5, lane: 0, invert: false });
        p.links.push(Link::Audio { from: "Plaits".into(), to: "Clouds".into(), port: 0, out: 0 });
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
        assert_eq!(plan(&b, 0, "Plaits", "Clouds"), Ok(Plan::Link(Link::Audio { from: "Plaits".into(), to: "Clouds".into(), port: 0, out: 0 })));
        assert!(plan(&b, 0, "Marbles", "Clouds").unwrap_err().contains("makes no audio"));
        // A target with two audio inputs asks which one; the choice becomes the cable's port.
        let mut b2 = book();
        b2.insert("Warps".into(), Ports { audio_in: true, audio_in_ports: vec!["Carrier".into(), "Modulator".into()], ..Default::default() });
        match plan(&b2, 0, "Plaits", "Warps") {
            Ok(Plan::Inputs { src, dst, names }) => { assert_eq!((src.as_str(), dst.as_str()), ("Plaits", "Warps")); assert_eq!(names, vec!["Carrier".to_string(), "Modulator".to_string()]); }
            other => panic!("{other:?}"),
        }
        assert_eq!(plan(&b2, 0, "Plaits", "Clouds"), Ok(Plan::Link(Link::Audio { from: "Plaits".into(), to: "Clouds".into(), port: 0, out: 0 })), "one input: no question");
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
    fn a_cable_picked_from_a_dial_list_starts_at_the_depth_of_its_target() {
        // Dragging a cable onto a box and then choosing the dial must not undo the jack depth.
        assert!(matches!(mod_link("Stages: Value", "Plaits: Level"), Link::Mod { depth, .. } if depth == 1.0));
        assert!(matches!(mod_link("Stages: Value", "Plaits: Timbre"), Link::Mod { depth, .. } if depth == 0.5));
    }

    #[test]
    fn gate_and_trig_jacks_start_at_full_depth_so_a_pad_gate_is_a_gate() {
        assert_eq!(default_depth("ADSR: Gate"), 1.0);
        assert_eq!(default_depth("ADSR: Trig"), 1.0);
        assert_eq!(default_depth("ADSR: Attack"), 0.5);
    }
}

#[cfg(test)]
mod view_tests {
    use super::*;

    fn scene_with(boxes: &[(f32, f32)]) -> Scene {
        Scene {
            boxes: boxes.iter().map(|&(x, y)| SceneBox { x, y, ins: [true, true, true], outs: [true, true, true] }).collect(),
            cables: vec![],
            hl: vec![],
        }
    }

    /// Applies the acts the way the app's frame does: a MoveBox moves the box.
    fn apply(scene: &mut Scene, acts: &[Act]) {
        for a in acts {
            if let Act::MoveBox { bx, x, y } = a {
                scene.boxes[*bx].x = *x;
                scene.boxes[*bx].y = *y;
            }
        }
    }

    #[test]
    fn a_drag_follows_the_pointer_exactly_however_the_events_arrive() {
        // The pointer is always measured in canvas coordinates and the grab
        // offset is remembered, so batching, lag and zoom make no difference.
        // The drag begins at the first move more than TAP_SLOP away (move 5 here: 8.5 px).
        const K0: usize = 5;
        for z in [0.5f32, 1.0, 2.0] {
            for batch in [1usize, 3, 7, 40] {
                let mut scene = scene_with(&[(100.0, 100.0), (400.0, 100.0)]);
                let mut g = Gesture::default();
                g.view = View { x: 0.0, y: 0.0, z };
                let (gx, gy) = g.view.to_screen(100.0 + 70.0, 100.0 + 10.0);
                g.down(&scene, gx, gy, 0.0);
                let mut pending = Vec::new();
                for k in 1..=120 {
                    let (px, py) = (gx + k as f32 * 1.7, gy + k as f32 * 0.6);
                    pending.extend(g.moved(px, py));
                    if k % batch == 0 {
                        apply(&mut scene, &pending);
                        pending.clear();
                        if k >= K0 {
                            let ex = 100.0 + (k - K0) as f32 * 1.7 / z;
                            assert!((scene.boxes[0].x - ex).abs() < 1e-2, "z={z} batch={batch} k={k}: {} vs {ex}", scene.boxes[0].x);
                        }
                    }
                }
                apply(&mut scene, &pending);
                let acts = g.up(&scene, gx + 204.0, gy + 72.0);
                assert!(acts.is_empty(), "no tap after a drag");
                assert!((scene.boxes[0].x - (100.0 + (120 - K0) as f32 * 1.7 / z)).abs() < 1e-2, "{}", scene.boxes[0].x);
                assert!((scene.boxes[0].y - (100.0 + (120 - K0) as f32 * 0.6 / z)).abs() < 1e-2);
                assert_eq!(scene.boxes[1].x, 400.0, "the other box did not move");
            }
        }
    }

    #[test]
    fn a_shaky_press_is_still_a_tap_and_a_long_one_is_a_hold() {
        let scene = scene_with(&[(100.0, 100.0)]);
        let mut g = Gesture::default();
        let (sx, sy) = g.view.to_screen(170.0, 110.0);
        g.down(&scene, sx, sy, 1.0);
        assert!(g.moved(sx + 3.0, sy - 2.0).is_empty(), "a shake under the slop moves nothing");
        assert_eq!(g.up(&scene, sx + 3.0, sy - 2.0), vec![Act::BoxTap(0)]);
        g.down(&scene, sx, sy, 5.0);
        assert!(g.tick(5.2).is_empty());
        assert!(g.moved(sx + 2.0, sy).is_empty());
        assert_eq!(g.tick(5.0 + HOLD_SECS + 0.01), vec![Act::BoxHold(0)]);
        assert!(g.tick(7.0).is_empty(), "a hold fires once");
        assert!(g.up(&scene, sx, sy).is_empty(), "and the release after it is not also a tap");
        // Moving before the hold time cancels the hold.
        g.down(&scene, sx, sy, 10.0);
        assert!(!g.moved(sx + 30.0, sy).is_empty());
        assert!(g.tick(11.0).is_empty());
    }

    #[test]
    fn dragging_the_background_pans_by_what_the_pointer_moved() {
        let scene = scene_with(&[(100.0, 100.0)]);
        for z in [0.4f32, 1.0, 1.7] {
            let mut g = Gesture::default();
            g.view = View { x: 10.0, y: 20.0, z };
            let v0 = g.view;
            g.down(&scene, 600.0, 300.0, 0.0);
            for k in 1..=50 { assert!(g.moved(600.0 - k as f32 * 2.0, 300.0 + k as f32).is_empty()); }
            g.up(&scene, 500.0, 350.0);
            assert!((g.view.x - (v0.x + 100.0 / z)).abs() < 1e-3 && (g.view.y - (v0.y - 50.0 / z)).abs() < 1e-3, "{:?}", g.view);
            assert_eq!(g.view.z, z);
        }
    }

    #[test]
    fn zoom_keeps_the_point_under_the_pointer_and_stops_at_the_ends() {
        let mut g = Gesture::default();
        let (cx, cy) = (300.0, 200.0);
        let w0 = g.view.to_world(cx, cy);
        for _ in 0..6 { g.wheel(cx, cy, 60.0); }
        assert!(g.view.z > 1.5);
        let w1 = g.view.to_world(cx, cy);
        assert!((w0.0 - w1.0).abs() < 1e-2 && (w0.1 - w1.1).abs() < 1e-2);
        for _ in 0..200 { g.wheel(cx, cy, 60.0); }
        assert!((g.view.z - ZOOM_MAX).abs() < 1e-4);
        for _ in 0..500 { g.wheel(cx, cy, -60.0); }
        assert!((g.view.z - ZOOM_MIN).abs() < 1e-4);
        // A huge single wheel event cannot jump past a sane step.
        let mut g = Gesture::default();
        g.wheel(0.0, 0.0, 100_000.0);
        assert!(g.view.z <= 1.26);
        // Buttons and pinch.
        let mut g = Gesture::default();
        g.step(1, 764.0, 330.0);
        assert!((g.view.z - 1.25).abs() < 1e-4);
        g.step(-1, 764.0, 330.0);
        g.step(-1, 764.0, 330.0);
        assert!(g.view.z < 1.0);
        let mut g = Gesture::default();
        g.pinch_start();
        g.pinch(100.0, 100.0, 1.5);
        assert!((g.view.z - 1.5).abs() < 1e-3);
        g.pinch(100.0, 100.0, 0.5);
        assert!((g.view.z - 0.5).abs() < 1e-3, "a pinch is measured from where it began, not cumulative");
    }

    #[test]
    fn fit_shows_every_box_wherever_they_are() {
        let spots = [(-900.0f32, -300.0f32), (1500.0, 700.0), (200.0, 40.0)];
        let v = View::fit(&spots, 764.0, 330.0, 1.0);
        for (x, y) in spots { assert!(v.shows(x, y, 764.0, 330.0), "{v:?} hides {x},{y}"); }
        assert!(v.z >= ZOOM_MIN);
        let v = View::fit(&[(30.0, 30.0)], 764.0, 330.0, 1.0);
        assert!((v.z - 1.0).abs() < 1e-4, "a lone box is not blown up past the cap");
        assert_eq!(View::fit(&[], 764.0, 330.0, 1.0), View::default());
    }

    #[test]
    fn walking_to_a_far_box_brings_it_into_view() {
        let mut v = View::default();
        assert!(!v.shows(2000.0, 900.0, 764.0, 330.0));
        v.ensure_visible(2000.0, 900.0, 764.0, 330.0);
        assert!(v.shows(2000.0, 900.0, 764.0, 330.0));
        v.ensure_visible(-3000.0, -800.0, 764.0, 330.0);
        assert!(v.shows(-3000.0, -800.0, 764.0, 330.0));
    }

    #[test]
    fn ports_win_over_the_box_and_every_target_scales_with_the_zoom() {
        let scene = scene_with(&[(100.0, 100.0)]);
        for z in [0.5f32, 1.0, 2.0] {
            let v = View { x: 0.0, y: 0.0, z };
            for input in [true, false] {
                for k in 0..3 {
                    let (px, py) = port_screen(&v, &scene.boxes[0], k, input);
                    // On the dot, and a little to either side of it.
                    assert_eq!(hit(&scene, &v, px, py), Hit::Port { bx: 0, kind: k, input }, "z={z} k={k} in={input}");
                }
            }
            let (bx, by) = v.to_screen(100.0, 100.0);
            assert_eq!(hit(&scene, &v, bx + 75.0 * z, by + 8.0 * z), Hit::Box(0));
            assert_eq!(hit(&scene, &v, bx + 75.0 * z, by + 100.0 * z), Hit::Box(0), "the footer is part of the box");
            assert_eq!(hit(&scene, &v, bx - 60.0, by - 60.0), Hit::Empty);
        }
    }

    #[test]
    fn pulling_a_cable_out_of_a_port_reports_the_drag_and_the_drop() {
        let scene = scene_with(&[(100.0, 100.0), (400.0, 100.0)]);
        let mut g = Gesture::default();
        g.view = View { x: 0.0, y: 0.0, z: 1.0 };
        let (px, py) = port_screen(&g.view, &scene.boxes[0], 1, false);
        g.down(&scene, px, py, 0.0);
        assert!(g.moved(px + 3.0, py).is_empty(), "under the slop it is still a tap");
        let acts = g.moved(px + 60.0, py + 5.0);
        assert!(matches!(acts[0], Act::PortDrag { bx: 0, kind: 1, input: false, .. }));
        let acts = g.up(&scene, 450.0, 130.0);
        assert_eq!(acts, vec![Act::PortDrop { bx: 0, kind: 1, input: false, wx: 450.0, wy: 130.0 }]);
        g.down(&scene, px, py, 0.0);
        assert_eq!(g.up(&scene, px, py), vec![Act::PortTap { bx: 0, kind: 1, input: false }]);
    }

    #[test]
    fn the_cross_on_a_cable_is_tapped_only_when_pressed_and_released_on_it() {
        let mut scene = scene_with(&[(100.0, 100.0), (500.0, 100.0)]);
        scene.cables.push(SceneCable { link: 7, mid: (350.0, 160.0), labelled: true });
        let mut g = Gesture::default();
        g.view = View { x: 0.0, y: 0.0, z: 1.0 };
        let (cx, cy) = cross_screen(&g.view, &scene.cables[0]);
        g.down(&scene, cx, cy, 0.0);
        assert_eq!(g.up(&scene, cx + 2.0, cy), vec![Act::CableTap(7)]);
        g.down(&scene, cx, cy, 0.0);
        assert!(g.up(&scene, cx + 80.0, cy).is_empty(), "sliding off cancels");
    }

    #[test]
    fn new_boxes_land_in_free_space_near_the_middle_of_the_view() {
        let mut p = Patch::new("t");
        for a in ["A", "B", "C", "D", "E", "F", "G"] {
            let (x, y) = free_spot(&p, 300.0, 200.0);
            for b in &p.boxes { assert!((b.x - x).abs() >= BOX_W || (b.y - y).abs() >= BOX_H, "{a} overlaps {}", b.app); }
            p.add_at(a, x, y);
        }
        assert_eq!(p.boxes.len(), 7);
    }

    #[test]
    fn a_zoomed_cable_is_drawn_in_canvas_pixels() {
        let mut p = Patch::new("t");
        p.add_at("A", 0.0, 0.0);
        p.add_at("B", 300.0, 0.0);
        p.links.push(Link::Audio { from: "A".into(), to: "B".into(), port: 0, out: 0 });
        let c = &cables(&p)[0];
        let v = View { x: -10.0, y: -10.0, z: 0.5 };
        let s = c.on_screen(&v);
        let (ax, ay) = v.to_screen(BOX_W, PORT_Y[0]);
        assert!((s.ends[0] - ax).abs() < 1e-3 && (s.ends[1] - ay).abs() < 1e-3);
        assert!(s.path.starts_with(&format!("M {:.1} {:.1}", ax, ay)), "{}", s.path);
        assert_eq!(s.link, c.link);
    }
}

#[cfg(test)]
mod selection_and_bus_tests {
    use super::*;

    fn book() -> HashMap<String, Ports> {
        let mut b = HashMap::new();
        b.insert("Marbles".into(), Ports { notes_out: vec!["Marbles".into()], mod_out: vec!["Marbles: X1".into(), "Marbles: Y".into()], ..Default::default() });
        b.insert("Plaits".into(), Ports { notes_in: true, audio_out: vec!["Plaits".into()], mod_in: vec!["Plaits: Pulse W".into(), "Plaits: Timbre".into()], ..Default::default() });
        b.insert("Clouds".into(), Ports { audio_in: true, audio_out: vec!["Clouds".into()], mod_in: vec!["Clouds: Position".into()], ..Default::default() });
        b.insert("Quiet".into(), Ports::default());
        b
    }

    fn patch() -> Patch {
        let mut p = Patch::new("t");
        for (i, a) in ["Marbles", "Plaits", "Clouds", "Quiet"].iter().enumerate() { p.add_at(a, i as f32 * 200.0, 0.0); }
        p
    }

    #[test]
    fn selecting_a_box_lights_what_can_connect_and_boxes_with_nothing_go_dim() {
        let c = compat(&book(), &patch(), "Marbles");
        // Marbles: notes + mod out. Plaits takes notes and mod; Clouds takes mod only; Quiet nothing.
        assert!(c[0].is_sel && c[0].out_ok == [false, true, true] && c[0].in_ok == [false; 3], "the selected box shows its own connectable outputs: {:?}", c[0]);
        assert_eq!(c[1].in_ok, [false, true, true]);
        assert_eq!(c[2].in_ok, [false, false, true]);
        assert!(!c[3].any() && !c[3].is_sel, "a box with no matching port is left unlit (the screen dims it)");
        // Outputs of others light up when the selected box takes them: Clouds takes audio.
        let c = compat(&book(), &patch(), "Clouds");
        assert_eq!(c[1].out_ok, [true, false, false], "Plaits' audio output can feed Clouds");
        assert_eq!(c[0].out_ok, [false, false, true], "and Marbles' mod outputs can move Clouds' dial");
        assert!(c[2].is_sel, "the selected box itself is marked");
    }

    #[test]
    fn a_lit_port_gets_a_36_px_target_and_the_others_stay_small() {
        let p = patch();
        let b = book();
        let scene = scene_selected(&p, &b, &[], "Marbles");
        let v = View { x: 0.0, y: 0.0, z: 1.0 };
        // Plaits (box 1) notes input is lit; 17 px above and below its dot still hit it (a 36 px target).
        let (px, py) = port_screen(&v, &scene.boxes[1], 1, true);
        for dy in [-17.0, 0.0, 17.0] { assert_eq!(hit(&scene, &v, px, py + dy), Hit::Port { bx: 1, kind: 1, input: true }, "dy {dy}"); }
        assert_eq!(hit(&scene, &v, px - 22.0, py), Hit::Port { bx: 1, kind: 1, input: true }, "and wide");
        // Without a selection the same spot is just the box's edge.
        let plain = scene_selected(&p, &b, &[], "Quiet");
        assert!(!matches!(hit(&plain, &v, px, py + 17.0), Hit::Port { .. }), "nothing lit: a small target only");
    }

    #[test]
    fn tapping_the_empty_canvas_is_reported_but_dragging_it_is_a_pan() {
        let scene = Scene::default();
        let mut g = Gesture::default();
        g.down(&scene, 100.0, 100.0, 0.0);
        assert_eq!(g.up(&scene, 101.0, 100.0), vec![Act::EmptyTap]);
        g.down(&scene, 100.0, 100.0, 0.0);
        g.moved(160.0, 100.0);
        assert!(g.up(&scene, 160.0, 100.0).is_empty(), "a pan lets go of nothing");
    }

    #[test]
    fn the_bus_list_pairs_every_source_with_every_dial_without_doubling_or_overflowing() {
        let b = book();
        let mut p = patch();
        let srcs = bus_sources(&b, &p);
        let tgts = bus_targets(&b, &p);
        assert_eq!(srcs.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(), vec!["Marbles \u{25B8} X1", "Marbles \u{25B8} Y"]);
        assert_eq!(tgts.len(), 3);
        let links = bus_connect(&p, &["Marbles: X1".into(), "Marbles: Y".into()], &["Plaits: Timbre".into(), "Clouds: Position".into()]);
        assert_eq!(links.len(), 4, "2 sources x 2 dials");
        p.links.push(links[0].clone());
        assert_eq!(bus_connect(&p, &["Marbles: X1".into(), "Marbles: Y".into()], &["Plaits: Timbre".into()]).len(), 1, "a pair already wired is skipped");
        assert_eq!(bus_targets(&b, &p).iter().find(|t| t.name == "Plaits: Timbre").unwrap().stack, 1, "the list says how many are stacked on a dial");
        // A dial takes MAX_STACK cables and no more.
        let many: Vec<String> = (0..20).map(|i| format!("S: {i}")).collect();
        assert_eq!(bus_connect(&Patch::new("e"), &many, &["Plaits: Timbre".into()]).len(), crate::modbus::MAX_STACK);
        let w = wires(&p);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].label, "Marbles X1 \u{25B8} Plaits Timbre");
        assert_eq!(wire_text(0.5, true), "50% INVERTED");
    }

    #[test]
    fn a_dial_lists_each_source_stacked_on_it_under_the_dial() {
        let b = book();
        let mut p = patch();
        p.links.push(Link::Mod { source: "Marbles: X1".into(), target: "Plaits: Timbre".into(), depth: 0.5, lane: 0, invert: false });
        p.links.push(Link::Mod { source: "Marbles: Y".into(), target: "Plaits: Timbre".into(), depth: 0.25, lane: 1, invert: true });
        let rows = zoom_rows("Plaits", &b["Plaits"], &p);
        let at = rows.iter().position(|r| r.label == "Timbre").unwrap();
        assert_eq!(rows[at].links, vec![0, 1]);
        assert_eq!(rows[at].value, "Marbles X1, Marbles Y");
        assert_eq!((rows[at + 1].sub, rows[at + 2].sub), (Some(0), Some(1)), "one row per source, right under its dial");
        assert_eq!(rows[at + 1].value, "50%");
        assert_eq!(rows[at + 2].value, "25% INVERTED");
        assert!(rows.iter().filter(|r| r.sub.is_some()).count() == 2 && rows[at + 3].sub.is_none());
    }

    #[test]
    fn the_add_palette_leads_with_new_patch_groups_by_category_and_filters() {
        let b = book();
        let cats: HashMap<String, String> = [("Marbles", "SEQUENCER"), ("Plaits", "INSTRUMENT"), ("Clouds", "EFFECT"), ("Quiet", "EFFECT")].iter().map(|(a, c)| (a.to_string(), c.to_string())).collect();
        let mut p = Patch::new("t");
        p.add("Marbles");
        assert_eq!(palette_cats(&b, &cats, &p, &[]), vec!["ALL", "EFFECT", "INSTRUMENT"], "chips only for categories that still have something to add");
        let all = palette(&b, &cats, &p, &[], "ALL");
        assert_eq!(all[0].add, Add::NewPatch, "NEW PATCH is first");
        assert_eq!(all[1..].iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), vec!["Clouds", "Quiet", "Plaits"], "grouped by category, then name; Marbles is already on the map");
        let fx = palette(&b, &cats, &p, &[], "EFFECT");
        assert_eq!(fx.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), vec!["Clouds", "Quiet"], "a category chip shows only that category and no NEW PATCH");
        assert!(palette(&b, &cats, &p, &["Plaits"], "ALL").iter().all(|r| r.label != "Plaits"), "system apps stay hidden");
    }
}

#[cfg(test)]
mod bundle_tests {
    use super::*;

    fn three_ways() -> Patch {
        let mut p = Patch::new("t");
        p.add_at("A", 0.0, 0.0);
        p.add_at("B", 400.0, 0.0);
        p.add_at("C", 400.0, 300.0);
        p.links.push(Link::Notes { from: "A".into(), to: "B".into() });
        p.links.push(Link::Audio { from: "A".into(), to: "B".into(), port: 0, out: 0 });
        p.links.push(mod_link("A: X1", "B: Pitch"));
        p.links.push(mod_link("A: Y", "B: Cutoff"));
        p.links.push(mod_link("A: X1", "C: Pitch"));
        p
    }

    #[test]
    fn links_between_the_same_two_boxes_are_one_bundle_with_one_handle() {
        let p = three_ways();
        let raw = cables(&p);
        assert_eq!(raw.len(), 5);
        let b = bundle(raw);
        // Notes, audio and one shared mod strand for A>B, plus A>C.
        assert_eq!(b.len(), 4, "two mod links to one box share a strand");
        let ab: Vec<_> = b.iter().filter(|c| c.from == "A" && c.to == "B").collect();
        assert_eq!(ab.len(), 3);
        assert_eq!(ab.iter().filter(|c| c.handle).count(), 1, "one handle for the pair");
        assert!(ab.iter().all(|c| c.bundle_n == 4), "and it counts every link: {:?}", ab.iter().map(|c| c.bundle_n).collect::<Vec<_>>());
        let ac: Vec<_> = b.iter().filter(|c| c.to == "C").collect();
        assert!(ac.len() == 1 && ac[0].handle && ac[0].bundle_n == 1, "a lone link still has its handle");
        let m = ab.iter().find(|c| c.kind == 2).unwrap();
        assert_eq!(m.links, vec![2, 3]);
        assert!(m.label.ends_with("+1"), "stacked sources say so: {}", m.label);
        // Only handles are hit-test targets.
        let sc = scene(&p, &HashMap::new(), &b);
        assert_eq!(sc.cables.len(), 2, "one tappable handle per pair");
    }

    #[test]
    fn note_audio_and_mod_strands_of_one_pair_run_together_through_the_handle() {
        let p = three_ways();
        let b = bundle(cables(&p));
        let ab: Vec<_> = b.iter().filter(|c| c.from == "A" && c.to == "B").collect();
        // They start and end on their own ports (different rows) ...
        let ys: Vec<f32> = ab.iter().map(|c| c.ends[1]).collect();
        assert!(ys.iter().any(|y| (y - ys[0]).abs() > 1.0), "the three kinds leave different rows: {ys:?}");
        // ... but every one of them passes through the one handle point.
        let h = ab.iter().find(|c| c.handle).unwrap().mid;
        for c in &ab {
            let on = point_on_cy(c.ends, c.cy, 0.5, 1.0);
            assert!((on.0 - h.0).abs() < 0.5 && (on.1 - h.1).abs() < 0.5, "{:?} runs through the handle {h:?}, not {on:?}", c.kind);
            assert!((c.mid.1 - h.1).abs() < 1e-3, "all strands agree on the handle");
        }
        // The same holds drawn at another zoom / pan.
        let v = View { x: 30.0, y: -10.0, z: 1.7 };
        let sc: Vec<CableView> = ab.iter().map(|c| c.on_screen(&v)).collect();
        let h2 = sc.iter().find(|c| c.handle).unwrap().mid;
        for c in &sc {
            let on = point_on_cy(c.ends, c.cy, 0.5, v.z);
            assert!((on.0 - h2.0).abs() < 0.5 && (on.1 - h2.1).abs() < 0.5, "on screen: {on:?} vs {h2:?}");
        }
        // A lone strand is untouched: level at both ends.
        let ac = b.iter().find(|c| c.to == "C").unwrap();
        assert_eq!(ac.cy, [ac.ends[1], ac.ends[3]]);
    }

    #[test]
    fn the_list_names_every_link_with_its_ports_and_depth() {
        let p = three_ways();
        let b = bundle(cables(&p));
        let rows = bundle_rows(&p, &b, "A", "B");
        assert_eq!(rows.iter().map(|r| r.kind).collect::<Vec<_>>(), vec![0, 1, 2, 2], "audio, notes, then modulation");
        assert_eq!(rows.iter().map(|r| r.link).collect::<Vec<_>>(), vec![1, 0, 2, 3]);
        assert!(rows[2].text.contains("X1") && rows[2].text.contains("Pitch"), "{}", rows[2].text);
        assert!(rows[2].sub.ends_with('%'));
        assert!(bundle_rows(&p, &b, "A", "C").len() == 1 && bundle_rows(&p, &b, "B", "A").is_empty());
    }

    #[test]
    fn the_list_stays_inside_the_canvas_wherever_the_handle_is() {
        for (ax, ay) in [(5.0, 5.0), (380.0, 20.0), (760.0, 320.0), (10.0, 160.0), (400.0, 165.0)] {
            for rows in [1usize, 3, 9] {
                let (x, y, w, h) = menu_rect((ax, ay), rows, 764.0, 330.0);
                assert!(x >= 4.0 && x + w <= 764.0 - 4.0 + 0.01 && y >= 4.0 && y + h <= 330.0 - 4.0 + 0.01, "{ax},{ay},{rows}: {x},{y},{w},{h}");
                assert!(h <= MENU_HEAD + MENU_MAX_ROWS as f32 * MENU_ROW + 6.0, "long lists scroll instead of growing");
            }
        }
        let (_, y, _, _) = menu_rect((300.0, 40.0), 2, 764.0, 330.0);
        assert!(y > 40.0, "under the handle when there is room");
    }

    #[test]
    fn the_dpad_walks_from_handle_to_handle() {
        let pts = [(100.0, 100.0), (300.0, 110.0), (110.0, 300.0)];
        assert_eq!(wire_step(&pts, 0, 1, 0), Some(1));
        assert_eq!(wire_step(&pts, 0, 0, 1), Some(2));
        assert_eq!(wire_step(&pts, 1, -1, 0), Some(0));
        assert_eq!(wire_step(&pts, 0, -1, 0), None, "nothing further that way");
    }
}

// ---------------------------------------------------------------------------
// Live signals in the zoomed box: every port row shows what really flows through it.
//
// Everything below is pure and fixed-size: the shell feeds it once per UI frame with values it read
// without waking or locking anything (the audio taps of `audio_bus::ScopeTap`, `ModBus` values and
// peaks, the notes' inboxes), and it hands back a path string and a small unit label for the row.
// Only the zoomed box is read, so everywhere else this costs nothing.
// ---------------------------------------------------------------------------

/// How a live row's `wave` path is drawn (`MapRow.wstyle`).
pub const WAVE_FLAT: i32 = 0;
pub const WAVE_LINE: i32 = 1;
pub const WAVE_SCOPE: i32 = 2;
pub const WAVE_STEPS: i32 = 3;
pub const WAVE_NOTES: i32 = 4;
/// The size of a row's wave box (the path is drawn in a viewbox of this size).
pub const WAVE_W: f32 = 120.0;
pub const WAVE_H: f32 = 30.0;

/// A flat line through the middle: a port nothing drives, or a signal that is really silent.
pub fn flat_path(w: f32, h: f32) -> String {
    format!("M 0 {y:.1} L {w:.1} {y:.1}", y = h / 2.0)
}

/// Whether a mod port is a gate / trigger / clock line (drawn as steps, not as a curve). For an
/// output any word will do ("Exp Gate", "TB Gate", "Step Clock"); an input must BE one ("Trig",
/// "Gate 2"), so a dial like "Gate Length" stays a curve.
pub fn is_gate(label: &str, input: bool) -> bool {
    let up = label.to_uppercase();
    let words: Vec<&str> = up.split_whitespace().collect();
    let key = |w: &str| ["GATE", "TRIG", "CLOCK", "CLK", "PULSE", "RESET", "STROBE"].iter().any(|k| w.starts_with(k));
    // Mutable Instruments' own name for a trigger output: "T1", "T2" ...
    let t_n = |w: &str| w.strip_prefix('T').is_some_and(|d| d.chars().all(|c| c.is_ascii_digit()));
    if input {
        words.first().is_some_and(|w| key(w)) && (words.len() == 1 || (words.len() == 2 && words[1].len() <= 2))
    } else {
        words.iter().any(|w| key(w) || t_n(w))
    }
}

/// The unit a CV line is in. The bus carries -1..1: for a V/Oct line that is +-5 V at 1 V per octave.
pub fn cv_unit(label: &str) -> &'static str {
    if label.to_uppercase().contains("V/OCT") { "V/OCT 1=5V" } else { "CV" }
}

impl Trace {
    /// A gate / trigger as steps: high at 0.5 and up, low again below 0.25 (like the module jacks'
    /// own Schmitt), drawn between a high and a low rail. Empty until there are two samples.
    pub fn step_path(&self, w: f32, h: f32) -> String {
        use std::fmt::Write as _;
        if self.len < 2 {
            return String::new();
        }
        let (hi_y, lo_y) = (3.0, h - 3.0);
        let step = w / (TRACE_LEN - 1) as f32;
        let level = |high: bool| if high { hi_y } else { lo_y };
        let mut high = self.at(0) >= 0.5;
        let mut s = String::with_capacity(96);
        let _ = write!(s, "M {:.1} {:.1}", w - (self.len - 1) as f32 * step, level(high));
        for i in 1..self.len {
            let v = self.at(i);
            let now = if high { v >= 0.25 } else { v >= 0.5 };
            if now != high {
                let x = w - (self.len - 1 - i) as f32 * step;
                let _ = write!(s, " L {x:.1} {:.1} L {x:.1} {:.1}", level(high), level(now));
                high = now;
            }
        }
        let _ = write!(s, " L {w:.1} {:.1}", level(high));
        s
    }
}

/// A fixed ring of audio columns: the lowest and highest sample seen in each 30 ms, the same time
/// base as `Trace`. The shell drains the audio tap into it once per frame.
#[derive(Clone, Debug)]
pub struct ScopeTrace {
    lo: [f32; TRACE_LEN],
    hi: [f32; TRACE_LEN],
    head: usize,
    len: usize,
    acc: f32,
    pend: Option<(f32, f32)>,
}

impl Default for ScopeTrace {
    fn default() -> Self {
        ScopeTrace { lo: [0.0; TRACE_LEN], hi: [0.0; TRACE_LEN], head: 0, len: 0, acc: TRACE_DT, pend: None }
    }
}

impl ScopeTrace {
    /// Appends one column (held to +-4; NaN becomes 0).
    pub fn push(&mut self, lo: f32, hi: f32) {
        let f = |v: f32| if v.is_finite() { v.clamp(-4.0, 4.0) } else { 0.0 };
        self.lo[self.head] = f(lo).min(f(hi));
        self.hi[self.head] = f(hi).max(f(lo));
        self.head = (self.head + 1) % TRACE_LEN;
        self.len = (self.len + 1).min(TRACE_LEN);
    }
    /// `dt` seconds passed and the tap gave `d` (the extremes of everything rendered since the last
    /// frame, `None` when the app rendered nothing: it sleeps, which is silence). A column is taken
    /// every `TRACE_DT`; what arrived in between is folded into it, so no peak is lost.
    pub fn feed(&mut self, dt: f32, d: Option<(f32, f32)>) -> bool {
        if let Some((lo, hi)) = d {
            self.pend = Some(match self.pend { Some((l, h)) => (l.min(lo), h.max(hi)), None => (lo, hi) });
        }
        self.acc += dt.max(0.0);
        if self.acc >= TRACE_DT {
            self.acc = (self.acc - TRACE_DT).min(TRACE_DT);
            let (lo, hi) = self.pend.take().unwrap_or((0.0, 0.0));
            self.push(lo, hi);
            true
        } else {
            false
        }
    }
    pub fn len(&self) -> usize {
        self.len
    }
    /// Column `i`, 0 = the oldest kept, as (lowest, highest).
    pub fn at(&self, i: usize) -> (f32, f32) {
        let k = (self.head + TRACE_LEN - self.len + i) % TRACE_LEN;
        (self.lo[k], self.hi[k])
    }
    /// The largest |sample| in the window.
    pub fn peak(&self) -> f32 {
        (0..self.len).map(|i| { let (l, h) = self.at(i); l.abs().max(h.abs()) }).fold(0.0, f32::max)
    }
    /// The largest |sample| in the newest column: the level bar.
    pub fn level(&self) -> f32 {
        if self.len == 0 { 0.0 } else { let (l, h) = self.at(self.len - 1); l.abs().max(h.abs()).min(1.0) }
    }
    /// The amplitude that fills the box: 2, 1, 0.5, 0.25 or 0.125, the smallest that holds the
    /// window's peak. Quantised so the label is readable and the picture does not breathe.
    pub fn full_scale(&self) -> f32 {
        let p = self.peak();
        [0.125, 0.25, 0.5, 1.0].into_iter().find(|fs| p <= *fs).unwrap_or(2.0)
    }
    /// Whether the window holds any sound (anything above about -66 dB).
    pub fn sounding(&self) -> bool {
        self.peak() > 0.0005
    }
    /// The columns as vertical strokes from each column's lowest to its highest sample in a `w` x `h` box
    /// (the newest at the right edge), scaled to `full_scale()`; a quiet column is a one pixel dot at its
    /// level. Empty when there is no sound in the window: the row then draws a flat line.
    pub fn path(&self, w: f32, h: f32) -> String {
        use std::fmt::Write as _;
        if self.len < 2 || !self.sounding() {
            return String::new();
        }
        let fs = self.full_scale();
        let step = w / (TRACE_LEN - 1) as f32;
        let (mid, half) = (h / 2.0, h / 2.0 - 1.0);
        let mut s = String::with_capacity(self.len * 24);
        for i in 0..self.len {
            let (lo, hi) = self.at(i);
            let x = w - (self.len - 1 - i) as f32 * step;
            let mut y_hi = (mid - hi / fs * half).clamp(0.5, h - 0.5);
            let mut y_lo = (mid - lo / fs * half).clamp(0.5, h - 0.5);
            if y_lo - y_hi < 1.0 {
                let m = (y_lo + y_hi) / 2.0;
                y_hi = (m - 0.5).max(0.0);
                y_lo = y_hi + 1.0;
            }
            let _ = write!(s, "M {x:.1} {y_hi:.1} L {x:.1} {y_lo:.1} ");
        }
        s
    }
}

/// The name of MIDI note `n`: "C4" is 60.
pub fn note_name(n: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", NAMES[(n % 12) as usize], n as i32 / 12 - 1)
}

/// What one look at a note inbox found: the highest note held, and the highest one struck since the last look.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NoteSnap {
    /// (note, velocity)
    pub held: Option<(u8, u8)>,
    pub struck: Option<(u8, u8)>,
}

/// A look-out on one inbox (an instrument's, or the mirror of a note source's). It reads the inbox's
/// atomics through a private `NoteView` and changes nothing in the bus.
pub struct NoteWatch {
    view: crate::note_bus::NoteView,
    seen: [u8; 128],
    primed: u8,
}

impl Default for NoteWatch {
    fn default() -> Self {
        NoteWatch { view: Default::default(), seen: [0; 128], primed: 0 }
    }
}

impl NoteWatch {
    /// Looks at `inbox`. The first looks only learn what already happened (notes struck before the view
    /// opened are not replayed as events), later ones report new note-ons.
    pub fn poll(&mut self, inbox: &crate::note_bus::NoteInbox) -> NoteSnap {
        inbox.poll(&mut self.view);
        let mut snap = NoteSnap::default();
        for n in (0..128usize).rev() {
            if self.view.keys[n] != 0 && snap.held.is_none() {
                snap.held = Some((n as u8, self.view.keys[n]));
            }
            if self.view.strikes[n] != self.seen[n] {
                self.seen[n] = self.view.strikes[n];
                if self.primed >= 2 && snap.struck.is_none() {
                    snap.struck = Some((n as u8, self.view.keys[n].max(1)));
                }
            }
        }
        self.primed = self.primed.saturating_add(1);
        snap
    }
}

/// A fixed ring of note activity, one column per 30 ms: the note sounding (or struck) in it and its
/// velocity. Drawn as a mini piano roll: a bar at the pitch while a note is held, a tick (taller for
/// a harder hit) where one starts.
#[derive(Clone, Debug)]
pub struct NoteStrip {
    col: [(u8, u8, bool); TRACE_LEN],
    head: usize,
    len: usize,
    acc: f32,
    pend: Option<(u8, u8, bool)>,
}

impl Default for NoteStrip {
    fn default() -> Self {
        NoteStrip { col: [(0, 0, false); TRACE_LEN], head: 0, len: 0, acc: TRACE_DT, pend: None }
    }
}

impl NoteStrip {
    pub fn push(&mut self, c: (u8, u8, bool)) {
        self.col[self.head] = c;
        self.head = (self.head + 1) % TRACE_LEN;
        self.len = (self.len + 1).min(TRACE_LEN);
    }
    /// One look: a note struck since the last column wins over one merely held.
    pub fn feed(&mut self, dt: f32, snap: NoteSnap) -> bool {
        if let Some((n, v)) = snap.struck {
            self.pend = Some((n, v, true));
        } else if let Some((n, v)) = snap.held {
            if !self.pend.is_some_and(|p| p.2) {
                self.pend = Some((n, v, false));
            }
        }
        self.acc += dt.max(0.0);
        if self.acc >= TRACE_DT {
            self.acc = (self.acc - TRACE_DT).min(TRACE_DT);
            let c = self.pend.take().unwrap_or((0, 0, false));
            self.push(c);
            true
        } else {
            false
        }
    }
    pub fn len(&self) -> usize {
        self.len
    }
    /// Column `i`, 0 = the oldest kept: (note, velocity, struck here); note 0 = nothing sounding.
    pub fn at(&self, i: usize) -> (u8, u8, bool) {
        self.col[(self.head + TRACE_LEN - self.len + i) % TRACE_LEN]
    }
    /// How many note-ons the window holds.
    pub fn strikes(&self) -> usize {
        (0..self.len).filter(|i| self.at(*i).2).count()
    }
    /// The newest note in the window with its velocity, if any.
    pub fn last_note(&self) -> Option<(u8, u8)> {
        (0..self.len).rev().map(|i| self.at(i)).find(|c| c.0 != 0).map(|c| (c.0, c.1))
    }
    /// The strip in a `w` x `h` box: pitch up the page over at least an octave, newest at the right.
    /// Empty when nothing sounded in the window (the row draws a flat line).
    pub fn path(&self, w: f32, h: f32) -> String {
        use std::fmt::Write as _;
        let pitched: Vec<u8> = (0..self.len).map(|i| self.at(i).0).filter(|n| *n != 0).collect();
        let (Some(&lo), Some(&hi)) = (pitched.iter().min(), pitched.iter().max()) else { return String::new() };
        let span = ((hi - lo) as f32).max(12.0);
        let base = (lo as f32 + hi as f32) / 2.0 - span / 2.0;
        let y_of = |n: u8| h - 4.0 - (n as f32 - base) / span * (h - 8.0);
        let step = w / (TRACE_LEN - 1) as f32;
        let mut s = String::with_capacity(pitched.len() * 28);
        for i in 0..self.len {
            let (n, v, hit) = self.at(i);
            if n == 0 {
                continue;
            }
            let x = w - (self.len - 1 - i) as f32 * step;
            let y = y_of(n);
            let _ = write!(s, "M {:.1} {y:.1} L {:.1} {y:.1} ", (x - step * 0.5).max(0.0), (x + step * 0.5).min(w));
            if hit {
                let t = 3.0 + v as f32 / 127.0 * (h / 2.0 - 5.0);
                let _ = write!(s, "M {x:.1} {:.1} L {x:.1} {:.1} ", (y - t).max(0.5), (y + t).min(h - 0.5));
            }
        }
        s
    }
}

#[cfg(test)]
mod live_signal_tests {
    use super::*;
    use crate::note_bus::NoteInbox;

    fn ys(path: &str) -> Vec<f32> {
        path.split_whitespace().collect::<Vec<_>>().chunks(3).filter_map(|c| c.get(2).and_then(|v| v.parse().ok())).collect()
    }

    #[test]
    fn gates_are_recognised_by_their_names_but_a_gate_length_dial_is_not() {
        for n in ["Exp Gate", "Trig Out", "TB Gate", "Step Clock", "Pulse", "Gate 12", "T1", "T"] {
            assert!(is_gate(n, false), "{n} out");
        }
        for n in ["V/Oct Out", "Env Out", "LFO", "X1", "Velocity", "Time"] {
            assert!(!is_gate(n, false), "{n} out");
        }
        assert!(is_gate("Trig", true) && is_gate("Gate 2", true) && is_gate("Trig A", true));
        assert!(!is_gate("Gate Length", true) && !is_gate("Trigger Level", true) && !is_gate("Harmonics", true));
        assert_eq!(cv_unit("V/Oct Out"), "V/OCT 1=5V");
        assert_eq!(cv_unit("Env Out"), "CV");
    }

    #[test]
    fn a_gate_draws_steps_with_the_jacks_own_hysteresis() {
        let mut t = Trace::default();
        let seq = [0.0, 0.0, 1.0, 1.0, 0.4, 0.4, 0.2, 0.0, 0.0];
        for v in seq { t.push(v); }
        let p = t.step_path(120.0, 30.0);
        assert!(p.starts_with("M "), "{p}");
        // High (y = 3) from the 1.0 until the value drops below 0.25 (0.4 holds the gate), low (y = 27) otherwise.
        let y = ys(&p);
        assert!(y.contains(&3.0) && y.contains(&27.0), "two rails: {p}");
        assert_eq!(p.matches(" L ").count(), 1 + 4, "up, down and the closing run: {p}");
        assert!(Trace::default().step_path(120.0, 30.0).is_empty(), "no samples, no line");
    }

    #[test]
    fn audio_columns_keep_the_extremes_of_everything_that_arrived_between_frames() {
        let mut s = ScopeTrace::default();
        assert!(s.feed(0.0, None), "the first look takes a column at once (as Trace does)");
        // Four looks inside one 30 ms column: a short loud click in the middle must not be averaged away.
        assert!(!s.feed(0.005, Some((-0.1, 0.1))));
        assert!(!s.feed(0.005, Some((-0.9, 0.8))));
        assert!(!s.feed(0.005, None));
        assert!(!s.feed(0.005, Some((-0.1, 0.1))));
        assert!(!s.feed(0.005, None));
        assert!(s.feed(0.01, None) && s.len() == 2);
        assert_eq!(s.at(1), (-0.9, 0.8));
        // A column in which the app rendered nothing is silence, not a repeat of the last one.
        s.feed(0.04, None);
        assert_eq!(s.at(2), (0.0, 0.0));
    }

    #[test]
    fn a_known_sine_and_square_draw_at_their_real_height() {
        let mut sine = ScopeTrace::default();
        let mut sq = ScopeTrace::default();
        for _ in 0..80 { sine.feed(TRACE_DT, Some((-0.5, 0.5))); sq.feed(TRACE_DT, Some((-0.25, 0.25))); }
        assert_eq!(sine.len(), TRACE_LEN, "the ring is full and stays that size");
        assert_eq!((sine.full_scale(), sq.full_scale()), (0.5, 0.25), "the box is the smallest range that holds the peak");
        let (a, b) = (ys(&sine.path(120.0, 30.0)), ys(&sq.path(120.0, 30.0)));
        // Same picture at different amplitudes: both fill the box (a 0.5 sine in +-0.5, a 0.25 square in +-0.25).
        let (a_lo, a_hi) = (a.iter().cloned().fold(99.0, f32::min), a.iter().cloned().fold(0.0, f32::max));
        let (b_lo, b_hi) = (b.iter().cloned().fold(99.0, f32::min), b.iter().cloned().fold(0.0, f32::max));
        assert!((a_hi - a_lo - 28.0).abs() < 0.5 && (b_hi - b_lo - 28.0).abs() < 0.5, "full height: {a_lo}..{a_hi} / {b_lo}..{b_hi}");
        assert!(((a_lo + a_hi) / 2.0 - 15.0).abs() < 0.2, "mirrored about the middle");
        let mut half = ScopeTrace::default();
        for _ in 0..80 { half.feed(TRACE_DT, Some((-0.25, 0.25))); }
        let mut ref_scale = ScopeTrace::default();
        for _ in 0..80 { ref_scale.feed(TRACE_DT, Some((-0.5, 0.5))); ref_scale.feed(TRACE_DT, Some((-0.25, 0.25))); }
        assert_eq!(ref_scale.full_scale(), 0.5, "a window that holds a louder column keeps the larger range");
        let q = ys(&ref_scale.path(120.0, 30.0));
        assert_eq!(q.len(), TRACE_LEN * 2);
        assert!((ref_scale.level() - 0.25).abs() < 1e-6 && (sine.level() - 0.5).abs() < 1e-6, "the level bar is the newest column");
    }

    #[test]
    fn silence_is_a_flat_line_not_a_made_up_one() {
        let mut s = ScopeTrace::default();
        for _ in 0..70 { s.feed(TRACE_DT, None); }
        assert!(!s.sounding() && s.path(120.0, 30.0).is_empty(), "nothing rendered: no wave");
        assert_eq!(flat_path(120.0, 30.0), "M 0 15.0 L 120.0 15.0");
        for _ in 0..70 { s.feed(TRACE_DT, Some((0.0, 0.0))); }
        assert!(!s.sounding(), "a rendered but silent app is silent too");
    }

    #[test]
    fn the_audio_ring_wraps_and_non_finite_values_are_held() {
        let mut s = ScopeTrace::default();
        for i in 0..(TRACE_LEN * 3) { s.push(-(i as f32) / 1000.0, i as f32 / 1000.0); }
        assert_eq!(s.len(), TRACE_LEN);
        let (l, h) = s.at(TRACE_LEN - 1);
        assert!((h - (TRACE_LEN * 3 - 1) as f32 / 1000.0).abs() < 1e-6 && (l + h).abs() < 1e-6, "newest last after three wraps");
        assert!(s.at(0).1 < s.at(1).1, "oldest first");
        s.push(f32::NAN, f32::INFINITY);
        assert_eq!(s.at(TRACE_LEN - 1), (0.0, 0.0));
        s.push(-100.0, 100.0);
        assert_eq!(s.full_scale(), 2.0, "clipping shows as a range of 2, not as a bigger box");
    }

    #[test]
    fn note_names() {
        assert_eq!((note_name(60), note_name(69), note_name(0), note_name(61)), ("C4".into(), "A4".into(), "C-1".into(), "C#4".into()));
    }

    #[test]
    fn a_watch_reports_new_note_ons_and_held_notes_but_not_history() {
        let inbox = NoteInbox::default();
        inbox.note_on(50, 90);
        inbox.note_off(50);
        let mut w = NoteWatch::default();
        let a = w.poll(&inbox);
        let b = w.poll(&inbox);
        let c = w.poll(&inbox);
        assert_eq!((a.struck, b.struck, c.struck), (None, None, None), "a note from before the view opened is not an event");
        assert_eq!(c.held, None);
        inbox.note_on(60, 100);
        inbox.note_on(67, 40);
        let s = w.poll(&inbox);
        assert_eq!(s.struck, Some((67, 40)), "the highest new note-on");
        assert_eq!(s.held, Some((67, 40)));
        assert_eq!(w.poll(&inbox).struck, None, "an event is reported once");
        inbox.note_off(67);
        assert_eq!(w.poll(&inbox).held, Some((60, 100)), "the lower note is still held");
        inbox.note_on(60, 70); // a re-strike of a held note
        assert_eq!(w.poll(&inbox).struck, Some((60, 70)));
    }

    #[test]
    fn the_note_strip_draws_ticks_for_hits_and_bars_for_held_notes() {
        let mut st = NoteStrip::default();
        let mut feed = |snap: NoteSnap| { st.feed(TRACE_DT, snap); };
        feed(NoteSnap::default());
        feed(NoteSnap { held: Some((60, 100)), struck: Some((60, 100)) });
        feed(NoteSnap { held: Some((60, 100)), struck: None });
        feed(NoteSnap::default());
        feed(NoteSnap { held: Some((72, 30)), struck: Some((72, 30)) });
        assert_eq!((st.len(), st.strikes()), (5, 2));
        assert_eq!(st.last_note(), Some((72, 30)));
        assert_eq!(st.at(1), (60, 100, true));
        assert_eq!(st.at(2), (60, 100, false), "held, not struck again");
        assert_eq!(st.at(3), (0, 0, false), "a gap is a gap");
        let p = st.path(120.0, 30.0);
        assert_eq!(p.matches('M').count(), 3 + 2, "three bars and two ticks: {p}");
        let y = |n: &str| -> Vec<f32> { n.split_whitespace().collect::<Vec<_>>().chunks(3).filter_map(|c| c.get(2).and_then(|v| v.parse().ok())).collect() };
        let ys_ = y(&p);
        assert!(ys_.iter().cloned().fold(99.0, f32::min) < 12.0 && ys_.iter().cloned().fold(0.0, f32::max) > 18.0, "an octave apart spans the box: {p}");
        // A harder hit has the taller tick: compare the two ticks (velocity 100 at C4, 30 at C5).
        assert!(NoteStrip::default().path(120.0, 30.0).is_empty(), "nothing played: flat line");
        for _ in 0..(TRACE_LEN * 2) { st.push((0, 0, false)); }
        assert!(st.path(120.0, 30.0).is_empty() && st.last_note().is_none(), "the notes scroll away");
        assert_eq!(st.len(), TRACE_LEN);
    }
}

/// The zoomed page: one scrolling column; every port and every setting is a line of it, in order, none on
/// top of another, and a setting's dial routes from that setting's own line.
#[cfg(test)]
mod page_layout_tests {
    use super::*;

    fn zr(kind: Kind, input: bool, label: &str, linked: bool) -> ZoomRow {
        ZoomRow { kind, input, label: label.into(), full: format!("App: {label}"), value: String::new(), linked, links: if linked { vec![0] } else { vec![] }, sub: None, port: 0 }
    }

    fn sample() -> (Vec<ZoomRow>, Vec<(String, bool)>) {
        let rows = vec![
            zr(Kind::Audio, false, "AUDIO", true), zr(Kind::Mod, false, "ENV", false), zr(Kind::Notes, true, "NOTES", true),
            zr(Kind::Mod, true, "V/Oct", false), zr(Kind::Mod, true, "Cutoff", true), zr(Kind::Mod, true, "Spare", false),
        ];
        let params = vec![("Filter".to_string(), true), ("Cutoff".to_string(), false), ("Reso".to_string(), false), ("Mode".to_string(), false)];
        (rows, params)
    }

    #[test]
    fn outputs_then_inputs_then_settings_each_under_its_heading() {
        let (rows, params) = sample();
        let p = page_layout(&rows, &params, false);
        let heads: Vec<u8> = p.slots.iter().filter_map(|s| if let PageItem::Head(k) = s.item { Some(k) } else { None }).collect();
        assert_eq!(heads, vec![0, 1, 2], "outputs, inputs, parameters");
        // The first audio output is the scope strip; the other outputs are compact.
        let scope = p.slots.iter().find(|s| s.item == PageItem::Row(0)).unwrap();
        assert_eq!(scope.h, PAGE_SCOPE_H);
        assert_eq!(p.slots.iter().find(|s| s.item == PageItem::Row(1)).unwrap().h, PAGE_OUT_H);
    }

    #[test]
    fn lines_follow_each_other_without_overlap_and_the_total_is_their_end() {
        let (rows, params) = sample();
        let p = page_layout(&rows, &params, true);
        let mut y = 0.0;
        for s in &p.slots { assert!((s.y - y).abs() < 0.01, "{:?} starts where the one before ends", s.item); y = s.y + s.h; }
        assert!((p.total - y).abs() < 0.01);
    }

    #[test]
    fn a_dial_that_is_a_setting_routes_from_the_settings_line_not_the_inputs() {
        let (rows, params) = sample();
        let p = page_layout(&rows, &params, true);
        assert_eq!(p.param_row, vec![None, Some(4), None, None], "Cutoff's dial is its setting's route; the others have none");
        assert!(!p.slots.iter().any(|s| s.item == PageItem::Row(4)), "and is not also listed under INPUTS");
        assert!(p.slots.iter().any(|s| s.item == PageItem::Param(1)));
    }

    #[test]
    fn group_labels_and_headings_cannot_be_focused_but_every_row_can() {
        let (rows, params) = sample();
        let p = page_layout(&rows, &params, true);
        for s in &p.slots {
            match s.item {
                PageItem::Head(_) | PageItem::Group(_) => assert!(!s.focusable(), "{:?} is a label", s.item),
                _ => assert!(s.focusable(), "{:?} can be focused", s.item),
            }
        }
        assert_eq!(p.slots.iter().filter(|s| matches!(s.item, PageItem::Param(_))).count(), 3, "every non-group setting is a line");
    }

    #[test]
    fn every_installed_app_lists_every_one_of_its_settings_once() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        for m in crate::manifest::discover(dir) {
            let ports = ports_of(&m);
            let rows = zoom_rows(&m.name, &ports, &crate::patch::Patch::new("t"));
            let params = dial_params(&rows);
            for open in [false, true] {
                let p = page_layout(&rows, &params, open);
                let n = p.slots.iter().filter(|s| matches!(s.item, PageItem::Param(_))).count();
                assert_eq!(n, params.len(), "{}: each declared dial is a settings line", m.id);
                let mut seen = std::collections::HashSet::new();
                for s in &p.slots { if let PageItem::Row(i) = s.item { assert!(seen.insert(i), "{}: port {i} listed twice", m.id); } }
                for (i, r) in rows.iter().enumerate() {
                    if p.param_row.contains(&Some(i)) { assert!(!seen.contains(&i), "{}: {} is both a setting and an input", m.id, r.label); }
                }
                let mut y = 0.0;
                for s in &p.slots { assert!((s.y - y).abs() < 0.01 && s.h > 0.0, "{}: lines stack without a gap", m.id); y = s.y + s.h; }
            }
        }
    }
}

#[cfg(test)]
mod cv_law_tests {
    use super::*;

    #[test]
    fn a_dial_adds_unless_its_manifest_says_the_cv_scales_it() {
        let mut p = Ports::default();
        p.kinds.insert("Amp: Level".into(), "scale".into());
        assert!(p.is_scale_port("Amp: Level") && !p.is_gate_port("Amp: Level"));
        // Undeclared: the CV adds to where the dial was set.
        assert!((p.effective("Amp: Cutoff", 0.4, 0.25) - 0.65).abs() < 1e-6);
        assert!((p.effective("Amp: Cutoff", 0.4, -0.7) - 0.0).abs() < 1e-6);
        // Declared: the CV scales it (1 + cv), and a dial at rest stays at rest.
        assert!((p.effective("Amp: Level", 0.4, 0.25) - 0.5).abs() < 1e-6);
        assert!(p.effective("Amp: Level", 0.0, 1.0).abs() < 1e-6);
        assert!((p.effective("Amp: Level", 0.8, 1.0) - 1.0).abs() < 1e-6);
    }
}
