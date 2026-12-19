//! Wiring between the Slint shell and the render worker.
use crate::ui::{
    ActionItem, ArpItem, CableItem, CardItem, ChainItem, ClipItem, ControlItem, DeckItem, FootItem,
    LoopItem, ModuleItem, PadItem, PedalItem, RigItem, RingItem, RowItem, ScopeItem, ShellWindow,
    StripItem, StudioItem, TargetItem, TileItem,
};
use rove_device::busker::LoopAction;
use rove_device::messages::{CableView, LaunchPads, ModuleView};
use rove_device::worker::{Command, ControlSlot, Snapshot, Tile, WorkerHandle};
use rove_device::{control::DeviceControl, footswitch, settings::Settings};
use rove_runtime::app_host::Id;
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::{cell::RefCell, path::PathBuf, rc::Rc, time::Duration};

/// Computer-keyboard piano for development on the Mac, one octave from C.
const KEYS: [&str; 13] = [
    "a", "w", "s", "e", "d", "f", "t", "g", "y", "h", "u", "j", "k",
];

/// Module card size on the patch space; matches `space::MODULE_W/H` and
/// the `Module` component in ui.rs, so cables meet the ports.
const MODULE_W: f32 = rove_device::space::MODULE_W;
const PORT_Y: f32 = rove_device::space::MODULE_H / 2.0;

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

/// Rows that hold models of their own keep them, updated in place, so the
/// widgets those draw are not rebuilt either.
trait Merge {
    fn merge(&mut self, _old: &Self) {}
}

impl Merge for TileItem {}
impl Merge for SharedString {}
impl Merge for PadItem {}
impl Merge for LoopItem {}
impl Merge for CableItem {}
impl Merge for ControlItem {}
impl Merge for ActionItem {}
impl Merge for TargetItem {}
impl Merge for ScopeItem {}
impl Merge for RingItem {}
impl Merge for DeckItem {}
impl Merge for CardItem {}
impl Merge for RigItem {}
impl Merge for ClipItem {}
impl Merge for StripItem {}
impl Merge for StudioItem {
    fn merge(&mut self, old: &Self) {
        self.clips = keep(&old.clips, &self.clips);
    }
}
impl Merge for RowItem {
    fn merge(&mut self, old: &Self) {
        self.cards = keep(&old.cards, &self.cards);
    }
}
impl Merge for FootItem {}
impl Merge for crate::ui::DeviceItem {}
impl Merge for crate::ui::LaneItem {}
impl Merge for i32 {}
impl Merge for ModuleItem {
    fn merge(&mut self, old: &Self) {
        self.macros = keep(&old.macros, &self.macros);
        self.scopes = keep(&old.scopes, &self.scopes);
        self.rings = keep(&old.rings, &self.rings);
    }
}
impl Merge for PedalItem {
    fn merge(&mut self, old: &Self) {
        self.macros = keep(&old.macros, &self.macros);
    }
}
impl Merge for ChainItem {
    fn merge(&mut self, old: &Self) {
        self.cards = keep(&old.cards, &self.cards);
    }
}

fn keep<T: Clone + PartialEq + Merge + 'static>(old: &ModelRc<T>, new: &ModelRc<T>) -> ModelRc<T> {
    let items: Vec<T> = new.iter().collect();
    update(old.clone(), items).unwrap_or_else(|| old.clone())
}

/// Bring a shown list up to date without replacing it. The screen refreshes
/// 30 times a second while anything moves (a meter, a loop's position), and
/// a replaced model rebuilds every row: a button rebuilt between press and
/// release never sees the click. Changed rows are set in place instead, and
/// only a change of length rebuilds. Returns a model only when the shown
/// one is not a VecModel and has to be replaced.
fn update<T: Clone + PartialEq + Merge + 'static>(
    current: ModelRc<T>,
    items: Vec<T>,
) -> Option<ModelRc<T>> {
    let Some(rows) = current.as_any().downcast_ref::<VecModel<T>>() else {
        return Some(model(items));
    };
    if rows.row_count() != items.len() {
        rows.set_vec(items);
        return None;
    }
    for (i, mut item) in items.into_iter().enumerate() {
        if let Some(old) = rows.row_data(i) {
            item.merge(&old);
            if old != item {
                rows.set_row_data(i, item);
            }
        }
    }
    None
}

macro_rules! sync {
    ($window:expr, $get:ident, $set:ident, $items:expr $(,)?) => {{
        let items = $items;
        if let Some(fresh) = update($window.$get(), items) {
            $window.$set(fresh);
        }
    }};
}

mod big;
pub use big::Output;

fn int(id: Id) -> i32 {
    i32::try_from(id).unwrap_or(i32::MAX)
}

fn id(i: i32) -> Id {
    Id::try_from(i).unwrap_or(Id::MAX)
}

/// Two letters that stand in for an icon on a tile: the initials of the
/// first two words, or the first two letters of a one-word name.
fn mark(title: &str) -> String {
    let words: Vec<&str> = title.split_whitespace().collect();
    let mark: String = if words.len() >= 2 {
        words
            .iter()
            .take(2)
            .filter_map(|w| w.chars().next())
            .collect()
    } else {
        title.chars().take(2).collect()
    };
    mark.to_uppercase()
}

fn tile(t: &Tile) -> TileItem {
    TileItem {
        id: t.id.as_str().into(),
        release: i32::try_from(t.release).unwrap_or(i32::MAX),
        title: t.title.as_str().into(),
        icon: mark(&t.title).into(),
        kind: t.kind.as_str().into(),
        category: t.category.as_str().into(),
        about: t.about.as_str().into(),
    }
}

/// The All apps shelf: every installed app of the chosen kind whose name,
/// group or description holds the search text.
fn refresh_shelf(window: &ShellWindow, catalog: &[Tile]) {
    let kind = match window.get_shelf_kind() {
        1 => Some("synth"),
        2 => Some("effect"),
        3 => Some("modulator"),
        _ => None,
    };
    let search = window.get_search().to_lowercase();
    // Sounds first: they are what a set is built around; then the effects
    // and modulators that shape them. The catalog's own order holds within.
    let rank = |t: &&Tile| match t.kind.as_str() {
        "synth" => 0,
        "effect" => 1,
        _ => 2,
    };
    let mut shown: Vec<&Tile> = catalog
        .iter()
        .filter(|t| kind.is_none_or(|k| t.kind == k))
        .collect();
    shown.sort_by_key(rank);
    let apps: Vec<TileItem> = shown
        .into_iter()
        .filter(|t| {
            search.is_empty()
                || t.title.to_lowercase().contains(&search)
                || t.category.to_lowercase().contains(&search)
                || t.about.to_lowercase().contains(&search)
        })
        .map(tile)
        .collect();
    window.set_app_count(i32::try_from(apps.len()).unwrap_or(i32::MAX));
    sync!(window, get_apps, set_apps, apps);
}

/// Fill the picker from the catalog: "Add app" offers every kind, sounds
/// first; "+ Effect" on a chain offers effects only.
fn refresh_picker(window: &ShellWindow, catalog: &[Tile]) {
    let kinds: &[&str] = match window.get_picker_mode() {
        2 | 4 => &["effect"],
        3 => &["synth"],
        _ => &["synth", "effect", "modulator"],
    };
    let groups: Vec<&str> = kinds
        .iter()
        .flat_map(|k| {
            let k = *k;
            rove_device::category::groups(k)
                .into_iter()
                .filter(move |g| catalog.iter().any(|t| t.kind == k && t.category == *g))
        })
        .fold(Vec::new(), |mut v, g| {
            if !v.contains(&g) {
                v.push(g);
            }
            v
        });
    let chosen = usize::try_from(window.get_picker_category())
        .ok()
        .and_then(|n| n.checked_sub(1))
        .and_then(|n| groups.get(n).copied());
    sync!(
        window,
        get_categories,
        set_categories,
        std::iter::once("All")
            .chain(groups.iter().copied())
            .map(SharedString::from)
            .collect(),
    );
    let mut choices: Vec<&Tile> = catalog
        .iter()
        .filter(|t| kinds.contains(&t.kind.as_str()) && chosen.is_none_or(|g| t.category == g))
        .collect();
    choices.sort_by_key(|t| kinds.iter().position(|k| *k == t.kind));
    sync!(
        window,
        get_choices,
        set_choices,
        choices.into_iter().map(tile).collect()
    );
}

fn controls(items: &[ControlSlot]) -> ModelRc<ControlItem> {
    model(
        items
            .iter()
            .map(|c| ControlItem {
                key: c.key.as_str().into(),
                label: c.label.as_str().into(),
                value: c.value.as_str().into(),
                normalized: c.normalized,
                live: c.live.unwrap_or(c.normalized),
                modulated: c.live.is_some(),
                lo: c.range.map_or(c.normalized, |r| r.0),
                hi: c.range.map_or(c.normalized, |r| r.1),
            })
            .collect(),
    )
}

/// Each modulator output's trace as a path in a 120 x 100 box: x is the
/// point's age (oldest at 0), y runs -1 (bottom) to 1 (top) with a little
/// headroom. The newest point sits on the right edge however many there
/// are yet, so a trace grows in from the right.
fn scopes(m: &ModuleView) -> ModelRc<ScopeItem> {
    let items = m
        .scopes
        .iter()
        .zip(&m.outputs)
        .map(|(points, output)| {
            let start = rove_device::scope::POINTS.saturating_sub(points.len());
            let mut path = String::with_capacity(points.len() * 14);
            for (i, v) in points.iter().enumerate() {
                let x = (start + i) as f32 * 120.0 / (rove_device::scope::POINTS - 1) as f32;
                let y = 50.0 - v.clamp(-1.0, 1.0) * 44.0;
                let op = if i == 0 { 'M' } else { 'L' };
                path.push_str(&format!("{op}{x:.1} {y:.1} "));
            }
            ScopeItem {
                label: rove_device::view::port_label(output).into(),
                path: path.into(),
                now: points.last().copied().unwrap_or(0.0),
            }
        })
        .collect();
    model(items)
}

/// A polyline in a `width` x 100 box with room for `slots` points; the
/// newest point sits on the right edge, so a history fills in from the
/// right.
fn line(values: &[f32], slots: usize, width: f32, y: impl Fn(f32) -> f32) -> String {
    let last = slots.saturating_sub(1).max(1) as f32;
    let start = slots.saturating_sub(values.len());
    let mut path = String::with_capacity(values.len() * 14);
    for (i, v) in values.iter().enumerate() {
        let x = (start + i) as f32 * width / last;
        let op = if i == 0 { 'M' } else { 'L' };
        path.push_str(&format!("{op}{x:.1} {:.1} ", y(*v)));
    }
    path
}

/// The same line closed down to the floor (y = 100), to fill.
fn fill(values: &[f32], slots: usize, width: f32, y: impl Fn(f32) -> f32) -> String {
    let line = line(values, slots, width, y);
    if line.is_empty() {
        return line;
    }
    let last = slots.saturating_sub(1).max(1) as f32;
    let x0 = slots.saturating_sub(values.len()) as f32 * width / last;
    format!("M{x0:.1} 100 L{} L{width} 100 Z", &line[1..])
}

/// Spectrum bands as an area, each band's value at its centre.
fn bars(values: &[f32], width: f32, y: impl Fn(f32) -> f32) -> String {
    if values.is_empty() {
        return String::new();
    }
    let step = width / values.len() as f32;
    let mut path = String::from("M0 100 ");
    for (i, v) in values.iter().enumerate() {
        path.push_str(&format!("L{:.1} {:.1} ", (i as f32 + 0.5) * step, y(*v)));
    }
    path.push_str(&format!("L{width} 100 Z"));
    path
}

/// Level on a square-root scale: quiet tails stay visible without a dB
/// axis, and full scale reaches the top.
fn level_y(v: f32) -> f32 {
    100.0 - v.clamp(0.0, 1.0).sqrt() * 96.0
}

fn format_hz(hz: f32) -> String {
    if hz >= 1000.0 {
        format!("{:.1} kHz", hz / 1000.0)
    } else {
        format!("{hz:.0} Hz")
    }
}

/// A looper ring: an arc clockwise from 12 o'clock to the loop position.
fn ring(position: f32) -> String {
    let p = position.clamp(0.0, 0.999);
    if p <= 0.0 {
        return String::new();
    }
    let a = p * std::f32::consts::TAU;
    let (x, y) = (50.0 + 44.0 * a.sin(), 50.0 - 44.0 * a.cos());
    let large = u8::from(p > 0.5);
    format!("M50 6 A44 44 0 {large} 1 {x:.1} {y:.1}")
}

/// Identity colours for lanes, in order; modulation is always amber.
const LANE_HUES: [(u8, u8, u8); 6] = [
    (255, 106, 26),
    (44, 229, 255),
    (255, 61, 168),
    (198, 255, 26),
    (147, 116, 255),
    (242, 242, 242),
];
const AMBER: (u8, u8, u8) = (255, 178, 26);

fn rgb((r, g, b): (u8, u8, u8)) -> Color {
    Color::from_rgb_u8(r, g, b)
}

/// Every app has its own colour, the same wherever it shows, picked from
/// its cartridge id so a Drums is always the same red on every device; a
/// modulator is amber, the one colour that always means "moves something".
/// Red is never an app colour: it means recording, clipping or a kill.
const APP_HUES: [(u8, u8, u8); 10] = [
    (255, 106, 26),
    (44, 229, 255),
    (255, 61, 168),
    (198, 255, 26),
    (147, 116, 255),
    (255, 214, 10),
    (0, 255, 163),
    (200, 160, 255),
    (77, 148, 255),
    (255, 140, 210),
];

fn app_hue(m: &ModuleView) -> Color {
    if m.kind == "modulator" {
        return rgb(AMBER);
    }
    // FNV-1a: stable across runs and platforms, unlike the std hasher.
    let h = m.app.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    rgb(APP_HUES[h as usize % APP_HUES.len()])
}

fn rig_hue(index: usize) -> Color {
    rgb(LANE_HUES[index % LANE_HUES.len()])
}

/// Home's rig blocks: name, the first few apps, mute/solo and level.
fn rigs(s: &Snapshot) -> Vec<RigItem> {
    s.rigs
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let names: Vec<&str> = r
                .apps
                .iter()
                .filter_map(|id| s.modules.iter().find(|m| m.id == *id))
                .map(|m| m.title.as_str())
                .collect();
            let mut titles = names.iter().take(3).copied().collect::<Vec<_>>().join("\n");
            if names.len() > 3 {
                titles.push_str(&format!("\n+{} MORE", names.len() - 3));
            }
            RigItem {
                id: i32::try_from(r.id).unwrap_or(-1),
                name: r.name.to_uppercase().into(),
                patch: r.patch,
                single: r.single,
                count: i32::try_from(r.apps.len()).unwrap_or(0),
                titles: titles.into(),
                mute: r.mute,
                solo: r.solo,
                peak: r.peak,
                hue: rig_hue(i),
                first: r.apps.first().map_or(-1, |id| int(*id)),
            }
        })
        .collect()
}

fn rig_name(s: &Snapshot, rig: u32) -> String {
    s.rigs
        .iter()
        .find(|r| r.id == rig)
        .map_or(String::new(), |r| r.name.to_uppercase())
}

/// The studio's rows: every instrument with its eight clips.
fn studio(s: &Snapshot) -> Vec<StudioItem> {
    s.studio
        .rows
        .iter()
        .filter_map(|row| {
            let m = s.modules.iter().find(|m| m.id == row.source)?;
            Some(StudioItem {
                source: int(m.id),
                pads: m.pads,
                title: m.title.as_str().into(),
                rig: rig_name(s, m.rig).into(),
                hue: app_hue(m),
                recorder: row.recorder.is_some(),
                clips: model(
                    row.clips
                        .iter()
                        .map(|c| ClipItem {
                            status: c.status.round() as i32,
                            position: c.position,
                            queued: c.queued,
                        })
                        .collect(),
                ),
                writing: row.writing,
                lanes: i32::try_from(row.lanes).unwrap_or(0),
                level: m.level,
                mute: m.mute,
                solo: m.solo,
                peak: m.peak,
            })
        })
        .collect()
}

/// The Mix page: every app that makes or passes audio, rig by rig.
fn strips(s: &Snapshot) -> Vec<StripItem> {
    let mut out = Vec::new();
    for rig in &s.rigs {
        let mut first = true;
        for m in s
            .modules
            .iter()
            .filter(|m| m.rig == rig.id && m.kind != "modulator")
        {
            out.push(StripItem {
                id: int(m.id),
                title: m.title.as_str().into(),
                rig: if first {
                    rig.name.to_uppercase().into()
                } else {
                    "".into()
                },
                hue: app_hue(m),
                level: (m.level / 1.5).clamp(0.0, 1.0),
                mute: m.mute,
                solo: m.solo,
                peak: m.peak,
                first,
            });
            first = false;
        }
    }
    out
}

/// The open rig's chain view: one row per chain (sound first, then what it
/// goes through), then a row of its modulators.
fn rows(s: &Snapshot, rig: u32, tinted: &dyn Fn(&ModuleView) -> ModuleItem) -> Vec<RowItem> {
    let find = |id: &Id| s.modules.iter().find(|m| m.id == *id && m.rig == rig);
    let mut out: Vec<RowItem> = s
        .chains
        .iter()
        .filter(|c| c.first().and_then(find).is_some())
        .map(|chain| RowItem {
            cards: model(chain.iter().filter_map(find).map(tinted).collect()),
            mods: false,
        })
        .collect();
    let mods: Vec<ModuleItem> = s
        .modules
        .iter()
        .filter(|m| m.rig == rig && m.kind == "modulator")
        .map(tinted)
        .collect();
    if !mods.is_empty() {
        out.push(RowItem {
            cards: model(mods),
            mods: true,
        });
    }
    out
}

fn card(m: &ModuleView) -> CardItem {
    CardItem {
        id: int(m.id),
        title: m.title.as_str().into(),
        kind: m.kind.as_str().into(),
        selected: m.selected,
        shape: if m.shape.is_empty() {
            m.kind.as_str()
        } else {
            m.shape.as_str()
        }
        .into(),
        peak: m.peak,
    }
}

fn module(m: &ModuleView) -> ModuleItem {
    use rove_device::scope::POINTS;
    let levels: (Vec<f32>, Vec<f32>) = m.levels.iter().copied().unzip();
    ModuleItem {
        id: int(m.id),
        app: m.app.as_str().into(),
        shape: if m.shape.is_empty() {
            m.kind.as_str()
        } else {
            m.shape.as_str()
        }
        .into(),
        hue: app_hue(m),
        solo: m.solo,
        rig: i32::try_from(m.rig).unwrap_or(-1),
        title: m.title.as_str().into(),
        kind: m.kind.as_str().into(),
        about: m.about.as_str().into(),
        x: m.x,
        y: m.y,
        pads: m.pads,
        level: m.level,
        mute: m.mute,
        selected: m.selected,
        peak: m.peak,
        macros: controls(&m.macros),
        scopes: scopes(m),
        visual: m.visual.as_str().into(),
        // Only the drawing the box shows is built: with a hundred apps the
        // unused paths were most of the shell's frame time.
        wave: if m.visual == "wave" {
            line(&m.wave, m.wave.len(), 96.0, |v| {
                50.0 - v.clamp(-1.0, 1.0) * 46.0
            })
            .into()
        } else {
            SharedString::new()
        },
        spectrum: if m.visual == "filter" {
            bars(&m.spectrum, 48.0, |v| 100.0 - v * 96.0).into()
        } else {
            SharedString::new()
        },
        cutoff: m.cutoff.map_or(0.0, |c| c.0),
        cutoff_label: m.cutoff.map_or(String::new(), |c| format_hz(c.1)).into(),
        level_in: if m.visual == "levels" {
            line(&levels.0, POINTS, 120.0, level_y).into()
        } else {
            SharedString::new()
        },
        level_out: if m.visual == "levels" {
            fill(&levels.1, POINTS, 120.0, level_y).into()
        } else {
            SharedString::new()
        },
        rings: model(
            m.loops
                .iter()
                .map(|(status, position)| RingItem {
                    status: status.as_str().into(),
                    arc: ring(*position).into(),
                })
                .collect(),
        ),
        audio_in: m.audio_in,
        live_input: m.live_input,
        bypass: m.bypass,
    }
}

/// A cable as an SVG path: out of the source's right port, into the
/// target's left port, as a soft S so cables that cross stay readable.
/// Drawn in its own box (x, y, width, height on the patch space) rather
/// than across the whole space: a path is rasterised over its element's
/// area, and the space is 6000x4000.
fn cable_path(from: &ModuleView, to: &ModuleView) -> (String, [f32; 4]) {
    let (x0, y0) = (from.x + MODULE_W, from.y + PORT_Y);
    let (x1, y1) = (to.x, to.y + PORT_Y);
    let bend = ((x1 - x0).abs() * 0.5).max(80.0);
    let (c0, c1) = (x0 + bend, x1 - bend);
    // The curve stays inside its control points; pad for the stroke.
    let pad = 4.0;
    let left = x0.min(x1).min(c0).min(c1) - pad;
    let top = y0.min(y1) - pad;
    let right = x0.max(x1).max(c0).max(c1) + pad;
    let bottom = y0.max(y1) + pad;
    let path = format!(
        "M {} {} C {} {} {} {} {} {}",
        x0 - left,
        y0 - top,
        c0 - left,
        y0 - top,
        c1 - left,
        y1 - top,
        x1 - left,
        y1 - top
    );
    (path, [left, top, right - left, bottom - top])
}

fn cable(c: &CableView, modules: &[ModuleView], selected: Option<Id>) -> CableItem {
    let find = |id: Id| modules.iter().find(|m| m.id == id);
    let (path, [bx, by, bw, bh]) = match (find(c.from), find(c.to)) {
        (Some(a), Some(b)) => cable_path(a, b),
        _ => (String::new(), [0.0, 0.0, 1.0, 1.0]),
    };
    let outgoing = selected == Some(c.from);
    // Name the output only when the modulator has more than one.
    let output = match find(c.from) {
        Some(m) if m.outputs.len() > 1 => format!("{} ", rove_device::view::port_label(&c.output)),
        _ => String::new(),
    };
    let other = find(if outgoing { c.to } else { c.from }).map_or("", |m| m.title.as_str());
    CableItem {
        from: int(c.from),
        to: int(c.to),
        kind: c.kind.as_str().into(),
        control: c.control.as_str().into(),
        label: c.label.as_str().into(),
        depth: c.depth,
        signal: c.signal,
        output: output.into(),
        path: path.into(),
        bx,
        by,
        bw,
        bh,
        other: other.into(),
        outgoing,
    }
}

const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// MIDI 48 is C3, the convention most hardware prints on its pads.
fn note_name(note: u8) -> String {
    let octave = i32::from(note / 12) - 1;
    format!("{}{octave}", NOTE_NAMES[usize::from(note % 12)])
}

/// Light the on-screen pads from the snapshot at the window's octave.
fn refresh_pads(window: &ShellWindow, s: &Snapshot) {
    let base = window.get_base_note() + window.get_octave() * 12;
    let pads = rove_device::pads::grid(s, base);
    sync!(
        window,
        get_pad_lights,
        set_pad_lights,
        pads.iter()
            .map(|p| PadItem {
                note: p.note.map_or(-1, i32::from),
                label: p.note.map(note_name).unwrap_or_default().into(),
                color: slint::Color::from_rgb_u8(p.rgb[0], p.rgb[1], p.rgb[2]),
                held: p.held,
            })
            .collect(),
    );
    let playing: Vec<&str> = s
        .modules
        .iter()
        .filter(|m| m.pads && m.kind != "effect")
        .map(|m| m.title.as_str())
        .collect();
    window.set_pads_play(if playing.is_empty() {
        "NOTHING".into()
    } else {
        playing.join(" + ").into()
    });
}

/// Pedals show their first three controls: the knobs on a stompbox.
const PEDAL_KNOBS: usize = 3;

fn clock(seconds: f32) -> String {
    let s = seconds.max(0.0);
    format!("{}:{:04.1}", (s / 60.0) as u32, s % 60.0)
}

/// A waveform mirrored about the middle of a `width` x 100 box.
use rove_device::wave_raster as raster;

/// Pixel sizes of the deck waveforms: about the panel's own pixels at
/// scale 2, so nothing is resampled much.
const ZOOM_PX: (usize, usize) = (960, 132);
const OVERVIEW_PX: (usize, usize) = (720, 56);
/// Bar-line colours: deck A green, deck B blue (Theme.play, Theme.cool).
const BAR: [[u8; 4]; 2] = [[76, 195, 138, 230], [111, 143, 176, 230]];

type Overview = ([Vec<f32>; 3], slint::Image);
thread_local! {
    /// The overview changes only when a track loads; draw it once.
    static OVERVIEWS: RefCell<Vec<Overview>> = const { RefCell::new(Vec::new()) };
}

fn wave_image(
    bands: &[Vec<f32>; 3],
    (w, h): (usize, usize),
    lines: &[raster::Line],
) -> slint::Image {
    let px = raster::draw(bands, w, h, lines);
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(w as u32, h as u32);
    for (dst, src) in buffer.make_mut_slice().iter_mut().zip(px) {
        *dst = slint::Rgba8Pixel {
            r: src[0],
            g: src[1],
            b: src[2],
            a: src[3],
        };
    }
    slint::Image::from_rgba8(buffer)
}

fn deck(index: usize, d: &rove_device::messages::DeckView) -> DeckItem {
    let index = index.min(BAR.len() - 1);
    let at = |t: f32| {
        if d.duration > 0.0 {
            (t / d.duration).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    DeckItem {
        title: d.title.as_str().into(),
        loaded: d.loaded,
        loading: d.loading,
        playing: d.playing,
        time: if d.loaded {
            clock(d.position)
        } else {
            String::new()
        }
        .into(),
        remain: if d.loaded {
            format!("-{}", clock(d.duration - d.position))
        } else {
            String::new()
        }
        .into(),
        at: at(d.position),
        cue_at: at(d.cue),
        cue_zoom: 0.5 + (d.cue - d.position) / rove_device::dj::ZOOM_SECONDS,
        looping: d.looping,
        peak: d.peak,
        tempo: d.tempo,
        tempo_label: format!("Tempo {:+.1}%", d.tempo).into(),
        high: d.eq[0],
        mid: d.eq[1],
        low: d.eq[2],
        filter: d.filter,
        fader: d.fader,
        bpm: if d.bpm > 0.0 {
            format!("{:.1}", d.bpm)
        } else if d.loaded {
            "--".into()
        } else {
            String::new()
        }
        .into(),
        key: d.key.as_str().into(),
        grid: d.bpm > 0.0,
        synced: d.synced,
        loop_beats: d.loop_beats,
        counter: d
            .beat
            .map(|b| {
                let b = b.floor() as i64;
                format!("{}.{}", b.div_euclid(4) + 1, b.rem_euclid(4) + 1)
            })
            .unwrap_or_default()
            .into(),
        beat_in_bar: d
            .beat
            .map_or(-1, |b| (b.floor() as i64).rem_euclid(4) as i32),
        zoom: wave_image(
            &d.zoom,
            ZOOM_PX,
            &raster::beat_lines(&d.beat_lines, BAR[index]),
        ),
        overview: OVERVIEWS.with(|cache| {
            let mut cache = cache.borrow_mut();
            match cache.get(index) {
                Some((key, image)) if *key == d.overview => image.clone(),
                _ => {
                    let image = wave_image(&d.overview, OVERVIEW_PX, &[]);
                    if cache.len() <= index {
                        cache.resize(index + 1, Default::default());
                    }
                    cache[index] = (d.overview.clone(), image.clone());
                    image
                }
            }
        }),
    }
}

fn apply(window: &ShellWindow, s: &Snapshot, device: &str) {
    refresh_pads(window, s);
    sync!(
        window,
        get_decks,
        set_decks,
        s.decks
            .iter()
            .enumerate()
            .map(|(i, d)| deck(i, d))
            .collect()
    );
    window.set_crossfader(s.crossfader);
    window.set_music_dir(s.music_dir.as_str().into());
    if window.get_library().row_count() != s.library.len() {
        sync!(
            window,
            get_library,
            set_library,
            s.library
                .iter()
                .enumerate()
                .map(|(i, (title, _))| TargetItem {
                    key: i.to_string().into(),
                    label: title.as_str().into(),
                })
                .collect(),
        );
    }
    sync!(
        window,
        get_pedal_items,
        set_pedal_items,
        s.pedals
            .iter()
            .filter_map(|id| s.modules.iter().find(|m| m.id == *id))
            .map(|m| PedalItem {
                id: int(m.id),
                title: m.title.as_str().into(),
                bypass: m.bypass,
                macros: controls(&m.macros[..m.macros.len().min(PEDAL_KNOBS)]),
            })
            .collect(),
    );
    sync!(
        window,
        get_loops,
        set_loops,
        s.loops
            .iter()
            .map(|l| LoopItem {
                status: l.status.as_str().into(),
                position: l.position,
                length: if l.status == "empty" {
                    "".into()
                } else {
                    format!("{:.1} s", l.seconds).into()
                },
                can_undo: l.can_undo,
                level: l.level,
            })
            .collect(),
    );
    window.set_loop_base(if s.loop_base > 0.0 {
        format!("Loop {:.1} s. New loops line up with it.", s.loop_base).into()
    } else if s.looper.is_some() {
        "Press REC on any loop to start".into()
    } else {
        "".into()
    });
    window.set_input_device(s.input_device.as_str().into());
    window.set_input_peak(s.input_peak);
    window.set_sound_count(
        i32::try_from(s.catalog.iter().filter(|t| t.kind == "synth").count()).unwrap_or(0),
    );
    refresh_shelf(window, &s.catalog);
    if window.get_picker_mode() != 0 {
        refresh_picker(window, &s.catalog);
    }
    sync!(
        window,
        get_sets,
        set_sets,
        s.sets
            .iter()
            .map(|x| SharedString::from(x.as_str()))
            .collect(),
    );
    window.set_set_name(s.set_name.as_str().into());
    let tinted = |m: &ModuleView| module(m);
    // Inside a rig the patch space and every list show that rig alone.
    let here = |m: &ModuleView| s.current_rig.is_none_or(|r| m.rig == r);
    sync!(
        window,
        get_modules,
        set_modules,
        s.modules.iter().filter(|m| here(m)).map(tinted).collect()
    );
    sync!(window, get_rigs, set_rigs, rigs(s));
    window.set_studio_bpm(s.studio.bpm as f32);
    window.set_studio_bar(i32::try_from(s.studio.bar).unwrap_or(0));
    window.set_studio_beat(i32::try_from(s.studio.beat).unwrap_or(0));
    window.set_studio_bars(i32::try_from(s.studio.bars).unwrap_or(1));
    window.set_studio_click(s.studio.click);
    window.set_tempo_locked(s.studio.tempo_locked);
    window.set_studio_launch(i32::from(s.studio.launch));
    let screen = window.get_screen();
    if screen == 11 || screen == 12 {
        let sounds: Vec<&ModuleView> = s.modules.iter().filter(|m| m.kind == "sound").collect();
        sync!(
            window,
            get_play_rows,
            set_play_rows,
            sounds.iter().map(|m| module(m)).collect()
        );
        // The panel shows the instrument the pads play (the first, if two).
        let cur = sounds.iter().find(|m| m.pads);
        window.set_play_has_cur(cur.is_some());
        if let Some(m) = cur {
            let mut item = module(m);
            item.merge(&window.get_play_cur());
            window.set_play_cur(item);
            let a = s
                .arps
                .iter()
                .find(|a| a.0 == m.id)
                .map_or_else(rove_device::arp::Settings::default, |a| a.1);
            window.set_arp(ArpItem {
                on: a.on,
                rate: i32::from(a.rate),
                mode: i32::from(a.mode),
                octaves: i32::from(a.octaves),
                gate: a.gate,
                hold: a.hold,
            });
        }
    }
    if screen == 9 || screen == 11 {
        sync!(window, get_studio_rows, set_studio_rows, studio(s));
    }
    if screen == 10 {
        sync!(window, get_mix_strips, set_mix_strips, strips(s));
    }
    window.set_in_rig(s.current_rig.is_some());
    if let Some(r) = s.current_rig {
        let at = s.rigs.iter().position(|x| x.id == r);
        if let Some(item) = at.and_then(|i| rigs(s).into_iter().nth(i)) {
            window.set_cur_rig(item);
        }
        sync!(window, get_rows, set_rows, rows(s, r, &tinted));
    } else {
        sync!(window, get_rows, set_rows, Vec::new());
    }
    window.set_master_level(s.master);
    let selected = s.modules.iter().find(|m| m.selected);
    let sel_id = selected.map(|m| m.id);
    sync!(
        window,
        get_cables,
        set_cables,
        s.cables
            .iter()
            .filter(|c| {
                let inside = |id: Id| s.modules.iter().any(|m| m.id == id && here(m));
                inside(c.from) && inside(c.to)
            })
            .map(|c| cable(c, &s.modules, sel_id))
            .collect(),
    );
    window.set_has_sel(selected.is_some());
    if let Some(m) = selected {
        let mut sel = tinted(m);
        sel.merge(&window.get_sel());
        window.set_sel(sel);
        sync!(
            window,
            get_sel_cables,
            set_sel_cables,
            s.cables
                .iter()
                .filter(|c| c.from == m.id || c.to == m.id)
                .map(|c| cable(c, &s.modules, sel_id))
                .collect(),
        );
    } else {
        sync!(window, get_sel_cables, set_sel_cables, Vec::new());
    }
    sync!(
        window,
        get_modulators,
        set_modulators,
        s.modules
            .iter()
            .filter(|m| m.kind == "modulator")
            .map(module)
            .collect(),
    );
    sync!(
        window,
        get_chains,
        set_chains,
        s.chains
            .iter()
            .map(|chain| ChainItem {
                cards: model(
                    chain
                        .iter()
                        .filter_map(|id| s.modules.iter().find(|m| m.id == *id))
                        .map(card)
                        .collect(),
                ),
                tail: chain.last().map_or(-1, |id| int(*id)),
            })
            .collect(),
    );
    match &s.app {
        Some(app) => {
            window.set_app_open(true);
            window.set_app_title(app.title.as_str().into());
            sync!(
                window,
                get_pages,
                set_pages,
                app.pages
                    .iter()
                    .map(|p| SharedString::from(p.as_str()))
                    .collect(),
            );
            window.set_page(i32::try_from(app.page).unwrap_or(0));
            window.set_bank(i32::try_from(app.bank).unwrap_or(0));
            window.set_banks(i32::try_from(app.banks).unwrap_or(1));
            sync!(
                window,
                get_controls,
                set_controls,
                controls(&app.controls).iter().collect::<Vec<_>>()
            );
            sync!(
                window,
                get_actions,
                set_actions,
                app.actions
                    .iter()
                    .map(|(id, title)| ActionItem {
                        id: id.as_str().into(),
                        title: title.as_str().into(),
                    })
                    .collect(),
            );
        }
        None => {
            window.set_app_open(false);
            if window.get_screen() == 2 {
                window.set_screen(1);
            }
        }
    }
    let mut status = format!(
        "{device} · underruns {} · late {} · worst {} us",
        s.underruns, s.late_blocks, s.worst_render_us
    );
    if let Some(e) = &s.error {
        status.push_str(" · ");
        status.push_str(e);
    }
    window.set_status(status.into());
}

/// Everything the shell needs from `main`.
pub struct Setup {
    pub worker: WorkerHandle,
    /// The output device, for the status line.
    pub device: String,
    pub show_pads: bool,
    pub devices: Box<dyn DeviceControl>,
    pub switches: footswitch::Shared,
    pub settings: Settings,
    pub store: PathBuf,
    /// The studio on a monitor, at 1080p or 4K.
    pub studio: Option<Output>,
    /// Show only the studio window, not the 7 inch screen.
    pub studio_only: bool,
}

const DEFAULT_DEVICE: &str = "System default";

/// The Settings screen's lists, read fresh from the machine.
fn refresh_settings(window: &ShellWindow, prefs: &Prefs) {
    let p = prefs.borrow();
    let with_default = |names: Vec<String>| {
        std::iter::once(SharedString::from(DEFAULT_DEVICE))
            .chain(names.into_iter().map(SharedString::from))
            .collect::<Vec<_>>()
    };
    sync!(
        window,
        get_out_devices,
        set_out_devices,
        with_default(p.devices.outputs())
    );
    sync!(
        window,
        get_in_devices,
        set_in_devices,
        with_default(p.devices.inputs())
    );
    let shown = |name: &str| {
        SharedString::from(if name.is_empty() {
            DEFAULT_DEVICE
        } else {
            name
        })
    };
    window.set_cur_output(shown(&p.settings.output));
    window.set_cur_input(shown(&p.settings.input));
    window.set_cur_channels(p.settings.channels.as_str().into());
}

/// Ports and footswitches change on their own (a pedal pairs, a switch is
/// learned on the MIDI thread), so the open Settings screen follows them.
fn refresh_switches(window: &ShellWindow, prefs: &Prefs) {
    let mut p = prefs.borrow_mut();
    sync!(
        window,
        get_midi_ports,
        set_midi_ports,
        p.devices
            .midi_ports()
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>()
    );
    let now = p.switches.lock().map(|f| f.clone()).unwrap_or_default();
    sync!(
        window,
        get_foot_items,
        set_foot_items,
        footswitch::ACTIONS
            .iter()
            .map(|a| FootItem {
                label: a.label().into(),
                bound: now
                    .trigger(*a)
                    .map(|t| t.describe())
                    .unwrap_or_default()
                    .into(),
                learning: now.learning == Some(*a),
            })
            .collect::<Vec<_>>()
    );
    if now.bindings != p.settings.switches.bindings {
        p.settings.switches.bindings = now.bindings;
        p.save();
    }
}

struct PrefsInner {
    devices: Box<dyn DeviceControl>,
    switches: footswitch::Shared,
    settings: Settings,
    store: PathBuf,
}

impl PrefsInner {
    fn save(&self) {
        let mut s = self.settings.clone();
        s.switches.learning = None;
        if let Err(e) = s.save(&self.store) {
            eprintln!("rove-device: {e}");
        }
    }
}

type Prefs = Rc<RefCell<PrefsInner>>;

pub fn run(setup: Setup) -> Result<(), String> {
    let Setup {
        worker,
        device,
        show_pads,
        devices,
        switches,
        settings,
        store,
        studio,
        studio_only,
    } = setup;
    let window = ShellWindow::new().map_err(|e| e.to_string())?;
    window.set_show_pads(show_pads);
    let worker = Rc::new(worker);
    let device = Rc::new(RefCell::new(device));
    let prefs: Prefs = Rc::new(RefCell::new(PrefsInner {
        devices,
        switches,
        settings,
        store,
    }));
    {
        let (weak, prefs) = (window.as_weak(), Rc::clone(&prefs));
        window.on_open_settings(move || {
            if let Some(win) = weak.upgrade() {
                win.set_settings_note("".into());
                refresh_settings(&win, &prefs);
                refresh_switches(&win, &prefs);
            }
        });
    }
    {
        let (weak, prefs, device) = (window.as_weak(), Rc::clone(&prefs), Rc::clone(&device));
        window.on_pick_output(move |name| {
            let Some(win) = weak.upgrade() else { return };
            let name = if name == DEFAULT_DEVICE {
                ""
            } else {
                name.as_str()
            };
            let mut p = prefs.borrow_mut();
            let result = p.devices.set_output(name);
            match result {
                Ok(label) => {
                    *device.borrow_mut() = label.clone();
                    p.settings.output = name.to_string();
                    p.save();
                    win.set_settings_note(format!("Playing through {label}").into());
                }
                Err(e) => win.set_settings_note(e.into()),
            }
            drop(p);
            refresh_settings(&win, &prefs);
        });
    }
    {
        let (weak, prefs) = (window.as_weak(), Rc::clone(&prefs));
        let set_input = move |name: Option<String>, channels: Option<String>| {
            let Some(win) = weak.upgrade() else { return };
            let mut p = prefs.borrow_mut();
            let name = name.unwrap_or_else(|| p.settings.input.clone());
            let channels = channels.unwrap_or_else(|| p.settings.channels.clone());
            // Picking a device while the input is off turns it on.
            let channels = if channels == "off" && name != p.settings.input {
                "1".to_string()
            } else {
                channels
            };
            let result = p.devices.set_input(&name, &channels);
            match result {
                Ok(label) => {
                    p.settings.input = name;
                    p.settings.channels = channels;
                    p.save();
                    win.set_settings_note(label.into());
                }
                Err(e) => win.set_settings_note(e.into()),
            }
            drop(p);
            refresh_settings(&win, &prefs);
        };
        let set_input = Rc::new(set_input);
        let by_name = Rc::clone(&set_input);
        window.on_pick_input(move |name| {
            let name = if name == DEFAULT_DEVICE {
                ""
            } else {
                name.as_str()
            };
            by_name(Some(name.to_string()), None);
        });
        window.on_pick_channels(move |channels| set_input(None, Some(channels.to_string())));
    }
    {
        let (weak, prefs) = (window.as_weak(), Rc::clone(&prefs));
        window.on_learn(move |n| {
            if let Ok(mut f) = prefs.borrow().switches.lock() {
                f.learning = usize::try_from(n)
                    .ok()
                    .and_then(|n| footswitch::ACTIONS.get(n).copied());
            }
            if let Some(win) = weak.upgrade() {
                refresh_switches(&win, &prefs);
            }
        });
    }
    {
        let (weak, prefs) = (window.as_weak(), Rc::clone(&prefs));
        window.on_unlearn(move |n| {
            if let (Ok(mut f), Some(action)) = (
                prefs.borrow().switches.lock(),
                usize::try_from(n)
                    .ok()
                    .and_then(|n| footswitch::ACTIONS.get(n).copied()),
            ) {
                f.clear(action);
                if f.learning == Some(action) {
                    f.learning = None;
                }
            }
            if let Some(win) = weak.upgrade() {
                refresh_switches(&win, &prefs);
            }
        });
    }

    macro_rules! send {
        ($name:ident, |$($arg:ident: $ty:ty),*| $cmd:expr) => {{
            let w = Rc::clone(&worker);
            window.$name(move |$($arg: $ty),*| w.send($cmd));
        }};
    }
    fn release(r: i32) -> u32 {
        u32::try_from(r).unwrap_or(1)
    }
    fn index(i: i32) -> usize {
        usize::try_from(i).unwrap_or(usize::MAX)
    }
    send!(on_add, |app: SharedString, r: i32| Command::Add {
        id: app.to_string(),
        release: release(r),
    });
    send!(on_add_after, |app: SharedString, r: i32, after: i32| {
        Command::AddAfter {
            id: app.to_string(),
            release: release(r),
            after: id(after),
        }
    });
    send!(on_select, |i: i32| Command::Select(id(i)));
    send!(on_add_pedal, |app: SharedString, r: i32| {
        Command::AddPedal {
            id: app.to_string(),
            release: release(r),
        }
    });
    send!(on_remove_pedal, |i: i32| Command::RemovePedal(id(i)));
    {
        let w = Rc::clone(&worker);
        window.on_open_busker(move || w.send(Command::OpenBusker));
    }
    {
        let w = Rc::clone(&worker);
        window.on_open_dj(move || w.send(Command::OpenDj));
    }
    {
        let w = Rc::clone(&worker);
        window.on_dj_rescan(move || w.send(Command::DjRescan));
    }
    send!(on_dj_cmd, |deck: i32, what: i32, value: f32| {
        Command::DjCommand {
            deck: index(deck),
            what: u32::try_from(what).unwrap_or(u32::MAX),
            value,
        }
    });
    send!(on_dj_set, |key: SharedString, value: f32| {
        Command::DjControl {
            key: key.to_string(),
            value,
        }
    });
    {
        let w = Rc::clone(&worker);
        window.on_dj_load(move |deck, item| {
            let library = w.snapshot().library;
            if let Some((_, path)) = library.get(index(item)) {
                w.send(Command::DjLoad {
                    deck: index(deck),
                    path: path.clone(),
                });
            }
        });
    }
    send!(on_loop_press, |t: i32| Command::Loop {
        track: index(t),
        action: LoopAction::Press,
    });
    send!(on_loop_act, |t: i32, what: SharedString| Command::Loop {
        track: index(t),
        action: match what.as_str() {
            "undo" => LoopAction::Undo,
            "clear" => LoopAction::Clear,
            _ => LoopAction::Stop,
        },
    });
    send!(on_loop_level, |t: i32, level: f32| Command::LoopLevel {
        track: index(t),
        level,
    });
    send!(on_bypass, |i: i32, on: bool| Command::Bypass {
        id: id(i),
        on
    });
    send!(on_remove, |i: i32| Command::Remove(id(i)));
    send!(on_move, |i: i32, x: f32, y: f32| Command::Move {
        id: id(i),
        x,
        y
    });
    send!(on_link, |from: i32,
                    to: i32,
                    control: SharedString,
                    output: SharedString| {
        Command::Link {
            from: id(from),
            to: id(to),
            control: (!control.is_empty()).then(|| control.to_string()),
            output: (!output.is_empty()).then(|| output.to_string()),
        }
    });
    send!(on_unlink_audio, |from: i32, to: i32| Command::UnlinkAudio {
        from: id(from),
        to: id(to),
    });
    send!(on_unlink_mod, |to: i32, control: SharedString| {
        Command::UnlinkMod {
            to: id(to),
            control: control.to_string(),
        }
    });
    send!(on_depth, |to: i32, control: SharedString, depth: f32| {
        Command::Depth {
            to: id(to),
            control: control.to_string(),
            depth,
        }
    });
    send!(on_pads, |i: i32, on: bool| Command::Pads { id: id(i), on });
    send!(on_set_master, |v: f32| Command::Master(v));
    send!(on_mix, |i: i32, level: f32, mute: bool, solo: bool| {
        Command::Mix {
            id: id(i),
            level,
            mute,
            solo,
        }
    });
    fn rig(r: i32) -> u32 {
        u32::try_from(r).unwrap_or(u32::MAX)
    }
    send!(on_new_rig, |name: SharedString, patch: bool| {
        Command::NewRig {
            name: name.to_string(),
            patch,
        }
    });
    send!(on_enter_rig, |r: i32| Command::EnterRig(
        u32::try_from(r).ok()
    ));
    send!(on_edit_rig, |r: i32, name: SharedString, patch: i32| {
        Command::EditRig {
            rig: rig(r),
            name: (!name.is_empty()).then(|| name.to_string()),
            patch: (patch >= 0).then_some(patch == 1),
        }
    });
    send!(on_remove_rig, |r: i32| Command::RemoveRig(rig(r)));
    send!(on_mix_rig, |r: i32, mute: bool, solo: bool| {
        Command::MixRig {
            rig: rig(r),
            mute,
            solo,
        }
    });
    send!(on_play_pads, |app: i32| Command::PlayPads(id(app)));
    send!(on_launch, |when: i32| Command::Launch(
        u8::try_from(when).unwrap_or(u8::MAX)
    ));
    send!(on_arp_set, |app: i32, a: ArpItem| Command::Arp {
        app: id(app),
        settings: rove_device::arp::Settings {
            on: a.on,
            rate: u8::try_from(a.rate).unwrap_or(u8::MAX),
            mode: u8::try_from(a.mode).unwrap_or(u8::MAX),
            octaves: u8::try_from(a.octaves).unwrap_or(0),
            gate: a.gate,
            hold: a.hold,
        },
    });
    {
        let (w, weak) = (Rc::clone(&worker), window.as_weak());
        window.on_studio_pads(move |on, row, clip| {
            let Some(win) = weak.upgrade() else { return };
            let base = win.get_base_note() + win.get_octave() * 12;
            w.send(Command::LaunchPads(on.then(|| LaunchPads {
                base,
                row: usize::try_from(row).unwrap_or(0),
                clip: usize::try_from(clip).unwrap_or(0),
            })));
        });
    }
    send!(on_tempo, |bpm: f32| Command::Tempo(f64::from(bpm.round())));
    send!(on_bars, |b: i32| Command::Bars(
        u32::try_from(b).unwrap_or(0)
    ));
    send!(on_click, |on: bool| Command::Click(on));
    send!(on_clip_pressed, |src: i32, clip: i32, mode: i32| {
        Command::Clip {
            source: id(src),
            clip: index(clip),
            action: match mode {
                1 => rove_device::studio::ClipAction::Undo,
                2 => rove_device::studio::ClipAction::Clear,
                _ => rove_device::studio::ClipAction::Press,
            },
        }
    });
    send!(on_scene, |n: i32| Command::Scene(usize::try_from(n).ok()));
    send!(on_write, |app: i32, on: bool| Command::Write {
        app: id(app),
        on
    });
    send!(on_clear_write, |app: i32| Command::ClearWrite(id(app)));
    send!(on_add_alone, |app: SharedString, r: i32| {
        Command::AddAlone {
            id: app.to_string(),
            release: release(r),
        }
    });
    send!(on_macro, |i: i32, n: i32, value: f32| Command::Macro {
        id: id(i),
        index: index(n),
        value,
    });
    send!(on_save_set, |name: SharedString| Command::SaveSet(
        name.to_string()
    ));
    send!(on_load_set, |name: SharedString| Command::LoadSet(
        name.to_string()
    ));
    {
        let w = Rc::clone(&worker);
        window.on_new_set(move || w.send(Command::NewSet));
    }
    send!(on_control, |slot: i32, value: f32| Command::Control {
        slot: index(slot),
        value,
    });
    send!(on_page_selected, |i: i32| Command::Page(
        usize::try_from(i).unwrap_or(0)
    ));
    send!(on_bank_selected, |i: i32| Command::Bank(
        usize::try_from(i).unwrap_or(0)
    ));
    send!(on_action, |a: SharedString| Command::Action(a.to_string()));
    {
        let w = Rc::clone(&worker);
        window.on_all_off(move || w.send(Command::AllNotesOff));
    }
    {
        let w = Rc::clone(&worker);
        window.on_pad_down(move |note| {
            if let Ok(key) = u8::try_from(note) {
                w.send(Command::NoteOn { key, velocity: 100 });
            }
        });
    }
    {
        let w = Rc::clone(&worker);
        window.on_pad_up(move |note| {
            if let Ok(key) = u8::try_from(note) {
                w.send(Command::NoteOff { key });
            }
        });
    }
    {
        let (w, weak) = (Rc::clone(&worker), window.as_weak());
        window.on_octave_changed(move || {
            if let Some(win) = weak.upgrade() {
                refresh_pads(&win, &w.snapshot());
            }
        });
    }
    {
        let (w, weak) = (Rc::clone(&worker), window.as_weak());
        window.on_filter(move || {
            if let Some(win) = weak.upgrade() {
                refresh_shelf(&win, &w.snapshot().catalog);
            }
        });
    }
    {
        let (w, weak) = (Rc::clone(&worker), window.as_weak());
        window.on_refresh_picker(move || {
            if let Some(win) = weak.upgrade() {
                refresh_picker(&win, &w.snapshot().catalog);
            }
        });
    }
    {
        let (w, weak) = (Rc::clone(&worker), window.as_weak());
        window.on_load_targets(move |from, to| {
            let Some(win) = weak.upgrade() else { return };
            let snap = w.snapshot();
            let outputs: Vec<TargetItem> = snap
                .modules
                .iter()
                .find(|m| m.id == id(from))
                .map(|m| {
                    m.outputs
                        .iter()
                        .map(|o| TargetItem {
                            key: o.as_str().into(),
                            label: rove_device::view::port_label(o).into(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            win.set_link_output(outputs.first().map(|o| o.key.clone()).unwrap_or_default());
            sync!(win, get_link_outputs, set_link_outputs, outputs);
            let targets = snap
                .modules
                .iter()
                .find(|m| m.id == id(to))
                .map(|m| {
                    m.targets
                        .iter()
                        .map(|(key, label)| TargetItem {
                            key: key.as_str().into(),
                            label: label.as_str().into(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            sync!(win, get_targets, set_targets, targets);
        });
    }
    let held_keys = Rc::new(RefCell::new([None::<u8>; 13]));
    {
        let (w, weak, held) = (Rc::clone(&worker), window.as_weak(), Rc::clone(&held_keys));
        window.on_key_down(move |text| {
            let text = text.to_lowercase();
            let Some(win) = weak.upgrade() else { return };
            // Z and X (octave) are handled by the shell before this.
            if let Some(i) = KEYS.iter().position(|k| *k == text) {
                let note =
                    win.get_base_note() + win.get_octave() * 12 + i32::try_from(i).unwrap_or(0);
                if let Ok(key) = u8::try_from(note) {
                    if let Some(cell) = held.borrow_mut().get_mut(i) {
                        *cell = Some(key);
                    }
                    w.send(Command::NoteOn { key, velocity: 100 });
                }
            }
        });
    }
    {
        let (w, held) = (Rc::clone(&worker), Rc::clone(&held_keys));
        window.on_key_up(move |text| {
            let text = text.to_lowercase();
            if let Some(i) = KEYS.iter().position(|k| *k == text) {
                if let Some(key) = held.borrow_mut().get_mut(i).and_then(Option::take) {
                    w.send(Command::NoteOff { key });
                }
            }
        });
    }

    let big = match studio {
        Some(output) => Some(big::open(&worker, output)?),
        None => None,
    };
    let timer = slint::Timer::default();
    {
        let big = big.as_ref().map(|b| b.as_weak());
        let (w, weak, prefs) = (Rc::clone(&worker), window.as_weak(), Rc::clone(&prefs));
        let last = RefCell::new(Snapshot::default());
        timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(33),
            move || {
                let snap = w.snapshot();
                let Some(win) = weak.upgrade() else { return };
                if *last.borrow() != snap {
                    if let (Some(b), Some(output)) =
                        (big.as_ref().and_then(|b| b.upgrade()), studio)
                    {
                        big::hold_scale(&b, output);
                        big::apply(&b, &snap);
                    }
                    apply(&win, &snap, &device.borrow());
                    *last.borrow_mut() = snap;
                }
                if win.get_screen() == 5 {
                    refresh_switches(&win, &prefs);
                }
            },
        );
    }
    if studio_only && big.is_some() {
        slint::run_event_loop().map_err(|e| e.to_string())?;
    } else {
        window.run().map_err(|e| e.to_string())?;
    }
    drop(timer);
    drop(big);
    worker.send(Command::AllNotesOff);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(status: &str) -> LoopItem {
        LoopItem {
            status: status.into(),
            ..LoopItem::default()
        }
    }

    #[test]
    fn a_refresh_changes_rows_in_place_instead_of_replacing_the_list() {
        let shown = model(vec![row("empty"), row("empty")]);
        assert!(update(shown.clone(), vec![row("recording"), row("empty")]).is_none());
        assert_eq!(
            shown.row_data(0).map(|r| r.status),
            Some("recording".into())
        );
        // A new length still updates the same model.
        assert!(update(shown.clone(), vec![row("empty")]).is_none());
        assert_eq!(shown.row_count(), 1);
    }

    #[test]
    fn rows_keep_their_own_lists() {
        let macros = model(vec![ControlItem::default()]);
        let shown = model(vec![PedalItem {
            macros: macros.clone(),
            ..PedalItem::default()
        }]);
        let fresh = PedalItem {
            bypass: true,
            macros: model(vec![ControlItem {
                normalized: 0.5,
                ..ControlItem::default()
            }]),
            ..PedalItem::default()
        };
        assert!(update(shown.clone(), vec![fresh]).is_none());
        let row = shown.row_data(0).expect("row");
        assert!(row.bypass);
        assert!(row.macros == macros, "the knob list is the same model");
        assert_eq!(macros.row_data(0).map(|c| c.normalized), Some(0.5));
    }
}
