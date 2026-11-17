//! The PATCH map screen: its events, state, helpers and `map_frame`.
use super::*;

#[derive(Clone, Debug)]
pub(crate) enum MapEvent {
    /// The pointer on the canvas: 0 down, 1 moved, 2 up, 3 cancelled, in canvas pixels.
    Ptr(i32, f32, f32), Wheel(f32, f32, f32), PinchStart, Pinch(f32, f32, f32), ZoomStep(i32), Fit,
    /// A cable pulled from a port: (box, kind, input, x, y) in canvas pixels.
    LinkMove(usize, usize, bool, f32, f32),
    /// A pulled cable let go, or a port tapped: (box, kind, input, world x, world y, pulled).
    LinkDrop(usize, usize, bool, f32, f32, bool),
    CableTap(usize), DeletePatch, Tab(usize), Rename, Kb(usize),
    /// The list behind a wire's handle: focus a row, delete a row (its link), close.
    WireRow(usize), WireDelete(usize), WireClose,
    /// F2 (0) and F3 (1) on the map: ADD and BUS, or what the open palette or bus list makes of them.
    F(usize),
    /// The empty canvas was tapped, or the D-pad's cancel: the selection lets go.
    Deselect,
    /// The D-pad's centre on a box: ports for the first press, connect to the pinned box after.
    Select(usize),
    PalCat(usize), PalPick(usize),
    BusSrc(usize), BusTgt(usize), BusWire(usize), BusDepth(usize, i32), BusInvert(usize), BusRemove(usize),
    /// Closes the palette or the bus list.
    Close,
    /// A box wants to be at this world place.
    MoveBox(usize, f32, f32),
    Tap(usize), Hold(usize), Back, Row(usize), RowHold(usize), Choice(usize), Cancel,
    /// The zoomed box: a line of it was tapped / held (its place in the box's own order, see `MapUi::detail`),
    /// the app's own screen (SETTINGS), or L1 / R1 on to the box before or after.
    DRow(usize), DHold(usize), OpenApp, ZoomTo(usize),
    /// The zoomed page: a setting's line was selected (touch), its slider set to a fraction of its range
    /// (a sideways drag), or the focused setting stepped by clicks (the D-pad's left / right).
    DSelect(usize), DSlide(usize, f32), DAdjust(i32),
    /// DUPLICATE on the zoomed box: a copy of the app on the open patch.
    Duplicate,
    /// NEW PATCH: a tap starts an empty patch (opened and focused), a long press asks where to start from.
    NewPatch, NewHeld,
    /// ALL PATCHES: show / close it, a card tapped (by its place in the shown list), a button of the action row
    /// (0 OPEN, 1 NEW, 2 COPY, 3 NAME, 4 DELETE), a filter chip, the next filter, the next sort.
    AllShow, AllClose, AllTap(usize), AllAct(usize), AllChip(usize), AllFilterNext, AllSort, AutoRoute,
}

pub(crate) enum MapPick { Nothing, Connect(usize, String, String), ModFrom(String, String), DeletePatch, Link(patch::Link), Unplug(Vec<usize>), Depth(usize, f32), Invert(usize), Mixer(String, bool), Edit(usize), Swap(usize), Replace(usize, patch::Link), MoreDup, MoreRemove, MoreOpen, NewFrom(patch_home::NewKind), DeleteCard(String) }

/// A setting of the zoomed page: how to change it in the app, and the dial port that routes into it.
#[derive(Clone, Debug)]
pub(crate) struct ParamEdit { pub(crate) label: String, /** the setting's place in `instrument_settings` (what `adjust_setting` takes) */ pub(crate) setting: Option<usize>, /** its row in `slint_rows` (or in `instrument_settings` when `own`) */ pub(crate) row: usize, /** the row is a setting of the instrument itself, not a menu row */ own: bool, pub(crate) dial: Option<usize>  }

/// A slider being dragged: the app's own step is nudged until the shape's fraction reads where the finger is.
/// `vi` is the page line the finger is on: a drag keeps its setting even when the page shifts under it.
pub(crate) struct DSlide { pub(crate) app: String, pub(crate) setting: usize, pub(crate) row: usize, pub(crate) own: bool, pub(crate) vi: usize, pub(crate) ctl: paramlist::SlideCtl  }

/// The list behind a wire's handle: which box pair's bundle and which row is focused.
#[derive(Clone)]
pub(crate) struct WireMenu { pub(crate) from: String, pub(crate) to: String, pub(crate) focus: usize  }

/// What really flows along one strand (the links of one kind between two boxes), frame to frame.
/// Idle strands keep their numbers, so nothing is sent to the panel for them.
#[derive(Clone, Default)]
pub(crate) struct Flow { pub(crate) phase: f32, pub(crate) glow: f32, pub(crate) speed: f32, pub(crate) dir: f32, pub(crate) dots: i32, pub(crate) strikes: Option<u32>, pub(crate) pulses: Vec<f32>  }

pub(crate) fn strand_key(c: &patch_map::CableView) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (&c.from, &c.to, c.kind).hash(&mut h);
    h.finish()
}

/// Length of a cable's curve in pixels (eight chords): particles move at pixels per second.
pub(crate) fn curve_len(e: [f32; 4], cy: [f32; 2], z: f32) -> f32 {
    let mut p = (e[0], e[1]);
    let mut s = 0.0;
    for i in 1..=8 {
        let q = patch_map::point_on_cy(e, cy, i as f32 / 8.0, z);
        s += ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt();
        p = q;
    }
    s.max(20.0)
}

/// The Add palette: which category chip is lit and which row the D-pad is on.
pub(crate) struct Pal { pub(crate) cat: usize, pub(crate) focus: usize  }

/// The bus list: WIRE (two columns of ticks) or WIRED (every cable, editable).
pub(crate) struct Bus { pub(crate) from_zoom: Option<String>, pub(crate) wired: bool, pub(crate) col: usize, pub(crate) sf: usize, pub(crate) tf: usize, pub(crate) wf: usize, pub(crate) src: Vec<String>, pub(crate) tgt: Vec<String>  }

/// What one port row of the zoomed box draws: a path in a 120 x 30 box, how (`patch_map::WAVE_*`), whether it is
/// dimmed (nothing drives it), its scale / unit label and the level bar.
pub(crate) struct Live { pub(crate) wave: String, pub(crate) style: i32, pub(crate) dim: bool, pub(crate) unit: String, pub(crate) level: f32  }

impl Live {
    /// A port with nothing to show: a flat line and the reason, quiet.
    pub(crate) fn flat(unit: &str, dim: bool) -> Live {
        Live { wave: patch_map::flat_path(patch_map::WAVE_W, patch_map::WAVE_H), style: patch_map::WAVE_FLAT, dim, unit: unit.to_string(), level: 0.0 }
    }
}

pub(crate) struct ScopeLane { pub(crate) tap: std::sync::Arc<audio_bus::ScopeTap>, pub(crate) reader: audio_bus::ScopeReader, pub(crate) trace: patch_map::ScopeTrace  }
#[derive(Default)]
pub(crate) struct OutLane { pub(crate) trace: patch_map::Trace, pub(crate) peak: f32  }
#[derive(Default)]
pub(crate) struct NoteLane { pub(crate) watches: Vec<patch_map::NoteWatch>, pub(crate) strip: patch_map::NoteStrip  }

/// The live signals of the zoomed box, one lane per port, all fixed-size rings fed once per UI frame. Nothing
/// is created for a box that is not zoomed, and the audio threads write only into the taps this arms.
#[derive(Default)]
pub(crate) struct LiveLanes {
    pub(crate) scopes: std::collections::HashMap<String, ScopeLane>,
    pub(crate) outs: std::collections::HashMap<String, OutLane>,
    pub(crate) notes: std::collections::HashMap<String, NoteLane>,
    /// One scope per named audio output (the extra outputs of an app): fed from that source's own buffer.
    pub(crate) named: std::collections::HashMap<String, patch_map::ScopeTrace>,
}

impl LiveLanes {
    /// A named audio output ("Rings: Odd"): the min / max of the block its own source last rendered.
    /// The audio thread owns the buffer: a held lock reads as "no new block" and never waits.
    pub(crate) fn audio_named(&mut self, w: &rig::Wiring, name: &str, dt: f32, dim: bool) -> Live {
        let block = w.audio.index_of(name).and_then(|i| w.audio.peek(i)).and_then(|b| {
            let g = b.try_lock().ok()?;
            if g.is_empty() { return None; }
            Some(g.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &s| (lo.min(s), hi.max(s))))
        });
        let t = self.named.entry(name.to_string()).or_default();
        t.feed(dt, block);
        if t.sounding() {
            Live { wave: t.path(patch_map::WAVE_W, patch_map::WAVE_H), style: patch_map::WAVE_SCOPE, dim, unit: format!("AUDIO \u{B1}{}", t.full_scale()), level: t.level() }
        } else {
            Live { level: t.level(), ..Live::flat("AUDIO  SILENT", dim) }
        }
    }
    /// A named notes output: the note-ons and held notes of that one source.
    pub(crate) fn notes_named(&mut self, w: &rig::Wiring, name: &str, dt: f32, dim: bool) -> Live {
        let lane = self.notes.entry(format!("named:{name}")).or_default();
        let tap = w.notes.tap(name);
        if lane.watches.is_empty() { lane.watches.push(Default::default()); }
        let snap = lane.watches[0].poll(&tap);
        lane.strip.feed(dt, snap);
        let unit = match lane.strip.last_note() {
            Some((n, v)) => format!("NOTES {} v{v}", patch_map::note_name(n)),
            None => "NOTES  QUIET".to_string(),
        };
        let path = lane.strip.path(patch_map::WAVE_W, patch_map::WAVE_H);
        if path.is_empty() { Live { unit, ..Live::flat("", dim) } } else { Live { wave: path, style: patch_map::WAVE_NOTES, dim, unit, level: 0.0 } }
    }
    pub(crate) fn clear(&mut self) {
        self.named.clear();
        self.scopes.clear();
        self.outs.clear();
        self.notes.clear();
    }
    /// The audio that app `name` renders: arms its tap (so the audio thread records it, lock-free), takes what
    /// arrived since the last frame into a column of the scope ring and draws the ring as a min / max scope.
    pub(crate) fn audio(&mut self, w: &rig::Wiring, name: &str, dt: f32, dim: bool) -> Live {
        let lane = self.scopes.entry(name.to_string()).or_insert_with(|| {
            let tap = w.audio.scope(name);
            ScopeLane { reader: audio_bus::ScopeReader::new(&tap), tap, trace: Default::default() }
        });
        lane.tap.arm();
        let d = lane.reader.drain(&lane.tap);
        lane.trace.feed(dt, d);
        let t = &lane.trace;
        if t.sounding() {
            Live { wave: t.path(patch_map::WAVE_W, patch_map::WAVE_H), style: patch_map::WAVE_SCOPE, dim, unit: format!("AUDIO \u{B1}{}", t.full_scale()), level: t.level() }
        } else {
            Live { level: t.level(), ..Live::flat("AUDIO  SILENT", dim) }
        }
    }
    /// A mod output ("Marbles: X1", "Loom T1: Gate"): its value now, with the peak since the last look for a gate
    /// so a short trigger still shows; a curve, or steps for a gate / trigger.
    pub(crate) fn cv_out(&mut self, w: &rig::Wiring, r: &patch_map::ZoomRow, gate: bool, dt: f32) -> Live {
        let dim = !r.linked;
        let Some(i) = w.modbus.source_index(&r.full) else { return Live::flat("NO SIGNAL", dim) };
        let lane = self.outs.entry(r.full.clone()).or_default();
        let (v, pk) = (w.modbus.peek_source(i), w.modbus.take_source_peak(i));
        lane.peak = lane.peak.max(pk);
        if lane.trace.feed(dt, if gate { v.max(lane.peak) } else { v }) {
            lane.peak = 0.0;
        }
        let t = &lane.trace;
        if t.len() < 2 {
            return Live::flat(if gate { "GATE" } else { patch_map::cv_unit(&r.label) }, dim);
        }
        let level = t.last().abs().min(1.0);
        if gate {
            Live { wave: t.step_path(patch_map::WAVE_W, patch_map::WAVE_H), style: patch_map::WAVE_STEPS, dim, unit: "GATE".into(), level }
        } else {
            let (lo, hi) = t.range();
            Live { wave: t.path(patch_map::WAVE_W, patch_map::WAVE_H), style: patch_map::WAVE_LINE, dim, unit: format!("{} {lo:.2}..{hi:.2}", patch_map::cv_unit(&r.label)), level }
        }
    }
    /// Notes arriving at (`input`) or sent by `app`: the note-ons and held notes its inbox / source mirror shows.
    pub(crate) fn notes(&mut self, w: &rig::Wiring, app: &str, ports: &patch_map::Ports, input: bool, dt: f32, dim: bool) -> Live {
        let lane = self.notes.entry(format!("{}:{app}", if input { "in" } else { "out" })).or_default();
        let mut snap = patch_map::NoteSnap::default();
        let mut merge = |s: patch_map::NoteSnap| {
            snap.struck = snap.struck.max(s.struck);
            snap.held = snap.held.max(s.held);
        };
        if input {
            if let Some(inbox) = w.notes.instrument_index(app).and_then(|i| w.notes.inbox(i)) {
                if lane.watches.is_empty() { lane.watches.push(Default::default()); }
                merge(lane.watches[0].poll(inbox));
            }
        } else {
            for (k, name) in ports.notes_out.iter().take(4).enumerate() {
                let tap = w.notes.tap(name);
                while lane.watches.len() <= k { lane.watches.push(Default::default()); }
                merge(lane.watches[k].poll(&tap));
            }
        }
        lane.strip.feed(dt, snap);
        let unit = match lane.strip.last_note() {
            Some((n, v)) => format!("NOTES {} v{v}", patch_map::note_name(n)),
            None => "NOTES  QUIET".to_string(),
        };
        let path = lane.strip.path(patch_map::WAVE_W, patch_map::WAVE_H);
        if path.is_empty() {
            Live { unit, ..Live::flat("", dim) }
        } else {
            Live { wave: path, style: patch_map::WAVE_NOTES, dim, unit, level: 0.0 }
        }
    }
}

/// Opens the zoomed box of `app` (one click on a box, a hold, SELECT, L1 / R1 inside it).
pub(crate) fn open_detail(m: &mut MapUi, app: &str) {
    if m.zoom.as_deref() != Some(app) {
        m.frow = 0;
        m.other_open = false;
        m.outs_open = false;
        m.load_tried = false;
        m.dslide = None;
        m.detail.clear();
        m.traces.clear();
        m.lanes.clear();
    }
    m.zoom = Some(app.to_string());
    if let Some(i) = m.book.patches[m.tab].boxes.iter().position(|b| b.app == app) { m.fbox = i; }
    m.status.clear();
}

/// The choices for ONE stacked source of a dial: its depth, its direction, or take it off.
pub(crate) fn edit_link_menu(m: &mut MapUi, tab: usize, li: usize) {
    let Some(patch::Link::Mod { source, target, depth, invert, .. }) = m.book.patches[tab].links.get(li).cloned() else { return };
    m.choices.clear();
    for d in [0.25f32, 0.5, 0.75, 1.0] { m.choices.push((format!("DEPTH {:.0}%{}", d * 100.0, if (d - depth).abs() < 0.01 { "  \u{25C0} NOW" } else { "" }), MapPick::Depth(li, d))); }
    m.choices.push((if invert { "NORMAL DIRECTION".into() } else { "INVERT IT".into() }, MapPick::Invert(li)));
    m.choices.push(("TAKE IT OFF".into(), MapPick::Unplug(vec![li])));
    m.choices_title = format!("{} \u{B7} {}", target.replace(": ", " ").to_uppercase(), source.replace(": ", " ").to_uppercase());
}

/// What a tap (or a hold) on line `v` of the zoomed page asks for, as the event that does it. A setting's
/// chip is the port of its dial: tap re-routes, hold unplugs.
pub(crate) fn detail_press(m: &mut MapUi, _tab: usize, v: usize, hold: bool) -> Option<MapEvent> {
    let slot = *m.detail.get(v)?;
    if !slot.focusable() { return None; }
    m.frow = v;
    match slot.item {
        patch_map::PageItem::Row(i) => Some(if hold { MapEvent::RowHold(i) } else { MapEvent::Row(i) }),
        patch_map::PageItem::Param(p) => match m.page_params.get(p).and_then(|e| e.dial) {
            Some(i) => Some(if hold { MapEvent::RowHold(i) } else { MapEvent::Row(i) }),
            None => { m.status = "This setting has no modulation input.".into(); None }
        },
        patch_map::PageItem::Other => { if !hold { m.other_open = !m.other_open; } None }
        patch_map::PageItem::OutMore => { if !hold { m.outs_open = !m.outs_open; } None }
        patch_map::PageItem::Head(_) | patch_map::PageItem::Group(_) => None,
    }
}

/// MORE on the zoomed page: what the app is, DUPLICATE, REMOVE and OPEN FULL APP, as a menu.
pub(crate) fn more_menu(m: &mut MapUi, manifests: &[manifest::AppManifest], app: &str) {
    m.choices.clear();
    m.choices_title = format!("{} \u{B7} MORE", app.to_uppercase());
    let tab = m.tab;
    let base = m.book.patches.get(tab).and_then(|p| p.boxes.iter().find(|b| b.app == app)).and_then(|b| b.copy_of.clone());
    let man = manifests.iter().find(|x| x.name == base.as_deref().unwrap_or(app));
    let cut = |t: &str| -> String { t.chars().take(60).collect() };
    // The actions first (the focus starts on OPEN FULL APP, never on REMOVE), then what the app is.
    m.choices.push(("OPEN FULL APP".into(), MapPick::MoreOpen));
    if m.ports.get(app).is_some_and(|p| p.copyable) { m.choices.push(("DUPLICATE (A COPY OF THIS APP)".into(), MapPick::MoreDup)); }
    m.choices.push(("REMOVE FROM THIS PATCH".into(), MapPick::MoreRemove));
    if let Some(x) = man { m.choices.push((format!("i  {}", cut(&x.description)), MapPick::Nothing)); }
    m.choices.push((match &base { Some(b) => format!("i  {app}: a copy of {b}"), None => format!("i  {app}: the installed app") }, MapPick::Nothing));
    if let Some(p) = m.ports.get(app) {
        m.choices.push((format!("i  PORTS: audio {}/{} \u{B7} notes {}/{} \u{B7} CV {}/{}", p.audio_in as usize, p.audio_out.len(), p.notes_in as usize, p.notes_out.len(), p.mod_in.len(), p.mod_out.len()), MapPick::Nothing));
    }
}

pub(crate) fn act_event(a: patch_map::Act) -> MapEvent {
    use patch_map::Act;
    match a {
        Act::MoveBox { bx, x, y } => MapEvent::MoveBox(bx, x, y),
        Act::BoxTap(i) => MapEvent::Tap(i),
        Act::BoxHold(i) => MapEvent::Hold(i),
        Act::PortTap { bx, kind, input } => MapEvent::LinkDrop(bx, kind, input, 0.0, 0.0, false),
        Act::PortDrag { bx, kind, input, sx, sy } => MapEvent::LinkMove(bx, kind, input, sx, sy),
        Act::PortDrop { bx, kind, input, wx, wy } => MapEvent::LinkDrop(bx, kind, input, wx, wy, true),
        Act::CableTap(l) => MapEvent::CableTap(l),
        Act::EmptyTap => MapEvent::Deselect,
    }
}

/// The cables the map shows for a patch (in world coordinates), the Pads default one included.
pub(crate) fn map_cables(patch: &patch::Patch, w: &rig::Wiring, focus: Option<&str>) -> Vec<patch_map::CableView> {
    let mut c = patch_map::cables(patch);
    if apps::pads::follows_screen(&w.notes) {
        c.extend(patch_map::follow_cable(patch, apps::pads::NAME, focus));
    }
    patch_map::bundle(c)
}

/// Takes one link off the map with the semantics the old cross had: the Pads default cable is
/// released (and `pads_cut` saved), any other link is unplugged (an effect hands its source back to the Mixer).
pub(crate) fn delete_link(m: &mut MapUi, tab: usize, li: usize, apps: &mut [(String, Box<dyn app::App>)], w: &rig::Wiring) {
    if li == patch_map::DEFAULT_LINK { m.book.patches[tab].cut_default_notes(w); } else { m.book.patches[tab].unlink(li, apps, w); }
    let _ = m.book.save(tab);
}

/// Where a box's audio goes, as the footer on the map says it: the Mixer, an effect, or nowhere.
pub(crate) fn route_of(app: &str, ports: &patch_map::Ports, patch: &patch::Patch, w: &rig::Wiring) -> (String, i32) {
    if ports.audio_out.is_empty() { return (String::new(), 0); }
    if let Some(to) = patch.links.iter().find_map(|l| match l { patch::Link::Audio { from, to, .. } if from == app => Some(to.clone()), _ => None }) {
        return (format!("\u{25B8} {}", to.to_uppercase()), 3);
    }
    if patch.mixer_cut.iter().any(|a| a == app) { return ("NOT IN MIXER".into(), 2); }
    match rig::mixer_index(&w.mixer, app).and_then(|i| w.mixer.level(i)) {
        Some(l) if l.get() > 0.001 => ("\u{25B8} MIXER".into(), 1),
        Some(_) => ("NOT IN MIXER".into(), 2),
        // Not built yet (never opened): its channel opens at full level when it is.
        None => ("\u{25B8} MIXER".into(), 1),
    }
}

/// "Patch 1", "Patch 2", ...: the first number no patch has taken. There are no shipped or canned patches.
pub(crate) fn next_patch_name(book: &patch::PatchBook) -> String {
    (1..).map(|n| format!("Patch {n}")).find(|name| !book.patches.iter().any(|p| &p.name == name)).unwrap()
}

/// What the hardware did this frame: the D-pad and its centre button.
#[derive(Clone, Copy)]
pub(crate) struct MapNav { pub(crate) dx: i32, pub(crate) dy: i32, pub(crate) press: bool, pub(crate) cancel: bool, pub(crate) l1: bool, pub(crate) r1: bool, pub(crate) fit: bool  }

/// Turns the pure plan into what the screen offers next.
pub(crate) enum Next { Link(patch::Link), Pick(String, Vec<(String, MapPick)>) }

pub(crate) fn connect_plan(book: &std::collections::HashMap<String, patch_map::Ports>, kind: usize, src: &str, dst: &str) -> Result<Next, String> {
    Ok(match patch_map::plan(book, kind, src, dst)? {
        patch_map::Plan::Link(l) => Next::Link(l),
        patch_map::Plan::Dials { source, targets } => Next::Pick(
            format!("{} \u{25B8} {}: WHICH DIAL?", src.to_uppercase(), dst.to_uppercase()),
            targets.iter().map(|t| (patch_map::short(t, dst), MapPick::Link(patch_map::mod_link(&source, t)))).collect()),
        patch_map::Plan::Inputs { src, dst, names } => Next::Pick(
            format!("{} \u{25B8} {}: WHICH INPUT?", src.to_uppercase(), dst.to_uppercase()),
            names.iter().enumerate().map(|(k, n)| (n.to_uppercase(), MapPick::Link(patch::Link::Audio { from: src.clone(), to: dst.clone(), port: k, out: 0 }))).collect()),
        patch_map::Plan::AudioOuts { src, dst, outs, ins } => Next::Pick(
            format!("{} \u{25B8} {}: WHICH OUTPUT?", src.to_uppercase(), dst.to_uppercase()),
            outs.iter().enumerate().flat_map(|(o, name)| {
                let (src, dst, name) = (src.clone(), dst.clone(), patch_map::short(name, &src).to_uppercase());
                let ins = if ins.is_empty() { vec![String::new()] } else { ins.clone() };
                ins.into_iter().enumerate().map(move |(k, i)| (if i.is_empty() { name.clone() } else { format!("{name} \u{25B8} {}", i.to_uppercase()) }, MapPick::Link(patch::Link::Audio { from: src.clone(), to: dst.clone(), port: k, out: o })))
            }).collect()),
        patch_map::Plan::Outputs { sources } => Next::Pick(
            format!("{} \u{25B8} {}: WHICH OUTPUT?", src.to_uppercase(), dst.to_uppercase()),
            sources.iter().map(|o| (patch_map::short(o, src), MapPick::ModFrom(o.clone(), dst.into()))).collect()),
    })
}

/// A new patch is empty: the apps you want come from the Add palette.
pub(crate) fn new_patch(name: &str) -> patch::Patch {
    patch::Patch::new(name)
}

/// Puts a finished cable on the patch. Notes and audio have one feeder: a new one replaces the old.
pub(crate) fn plug(m: &mut MapUi, tab: usize, link: patch::Link, roles: &rig::Roles, apps: &mut [(String, Box<dyn app::App>)], w: &rig::Wiring) {
    let p = &mut m.book.patches[tab];
    if !matches!(link, patch::Link::Mod { .. }) {
        let port = |l: &patch::Link| if let patch::Link::Audio { port, .. } = l { *port } else { 0 };
        let old: Vec<usize> = p.links.iter().enumerate().filter(|(_, l)| l.kind_name() == link.kind_name() && l.to_app() == link.to_app() && port(l) == port(&link)).map(|(i, _)| i).collect();
        for i in old.into_iter().rev() { p.unlink(i, apps, w); }
    }
    if let Err(e) = p.link(link, apps, roles, w) { m.status = e; }
}

pub(crate) fn take_plan(m: &mut MapUi, tab: usize, plan: Result<Next, String>, roles: &rig::Roles, apps: &mut [(String, Box<dyn app::App>)], w: &rig::Wiring) {
    match plan {
        Ok(Next::Link(l)) => { plug(m, tab, l, roles, apps, w); let _ = m.book.save(tab); }
        Ok(Next::Pick(title, choices)) => { m.choices_title = title; m.choices = choices; }
        Err(e) => m.status = e,
    }
}

/// The Patch map's state: every saved patch is a tab; links are made real on
/// the buses the first time the map opens.
pub(crate) struct MapUi {
    pub(crate) book: patch::PatchBook,
    pub(crate) tab: usize,
    pub(crate) ports: std::collections::HashMap<String, patch_map::Ports>,
    pub(crate) cats: std::collections::HashMap<String, String>,
    pub(crate) zoom: Option<String>,
    /// The zoomed box: the lines the D-pad walks (rebuilt every frame), whether "other inputs" is open, and
    /// the recent values of each patched input (a ring per input, fed once per frame).
    pub(crate) detail: Vec<patch_map::PageSlot>,
    /// The zoomed page's settings, by their place in the app's settings list.
    pub(crate) page_params: Vec<ParamEdit>,
    pub(crate) dslide: Option<DSlide>,
    pub(crate) other_open: bool,
    /// The "more outputs" fold of the zoomed page (the extra named audio / notes outputs) is open.
    pub(crate) outs_open: bool,
    /// A lazy app was already asked to load for the box now zoomed (once per opening; see `map_frame`).
    pub(crate) load_tried: bool,
    pub(crate) traces: std::collections::HashMap<String, patch_map::Trace>,
    /// The zoomed box's other live signals: audio scopes, CV / gate outputs, note strips.
    pub(crate) lanes: LiveLanes,
    pub(crate) choices: Vec<(String, MapPick)>,
    pub(crate) choices_title: String,
    /// The selected box (touch: tapped; D-pad: the focused one) and whether it stays selected
    /// while the D-pad moves on (a tap, or a SELECT, pins it).
    pub(crate) sel: Option<String>,
    pub(crate) pinned: bool,
    pub(crate) palette: Option<Pal>,
    pub(crate) bus: Option<Bus>,
    pub(crate) pending: Vec<MapEvent>,
    pub(crate) status: String,
    /// The Patch Guide's findings for the open patch, re-checked a couple of times a second (never per frame).
    pub(crate) guide: Vec<patch_guide::Finding>,
    pub(crate) guide_at: Option<(usize, std::time::Instant)>,
    pub(crate) ready: bool,
    pub(crate) dirty: Option<std::time::Instant>,
    pub(crate) boxes: Rc<slint::VecModel<MapBox>>,
    pub(crate) cables_key: String,
    pub(crate) rows_key: String,
    pub(crate) preview: Option<(String, i32)>,
    pub(crate) fbox: usize,
    pub(crate) frow: usize,
    pub(crate) fchoice: usize,
    pub(crate) had_choices: bool,
    pub(crate) cable_model: Rc<slint::VecModel<MapCable>>,
    /// Per strand (see `strand_key`): what flows along it. `mod_last` is each source's last value.
    pub(crate) flows: std::collections::HashMap<u64, Flow>,
    pub(crate) mod_last: std::collections::HashMap<String, f32>,
    pub(crate) pulse_at: std::time::Instant,
    /// Tests step the flow clock by hand (the shell uses the real one).
    pub(crate) step_dt: Option<f32>,
    /// The list behind a wire's handle, and the wire the D-pad is on (BACK toggles wire mode).
    pub(crate) wire_menu: Option<WireMenu>,
    pub(crate) wire_focus: Option<(String, String)>,
    /// The on-screen keyboard while a name is being typed.
    pub(crate) kb: Option<keyboard::Keyboard>,
    /// The instrument the pads follow while the Pads cable is the default (set by the timer).
    pub(crate) focus: Option<String>,
    /// The canvas's pointer state and view (pan, zoom) of the open patch; `views` remembers the others.
    pub(crate) gesture: patch_map::Gesture,
    pub(crate) views: Vec<Option<patch_map::View>>,
    pub(crate) view_tab: usize,
    pub(crate) view_init: bool,
    /// Canvas size in pixels (the panel tells us).
    pub(crate) canvas: (f32, f32),
    pub(crate) t0: std::time::Instant,
    pub(crate) l1_prev: bool,
    pub(crate) r1_prev: bool,
    /// The ALL PATCHES screen while it is open (None = the map itself).
    pub(crate) home: Option<HomeUi>,
    /// The tab whose name the keyboard is typing (None = the open one).
    pub(crate) rename_tab: Option<usize>,
    /// AUTO ROUTE: an app added to the map is cabled to its obvious neighbours (saved in `map_settings.json`).
    pub(crate) auto_route: bool,
}

impl MapUi {
    pub(crate) fn new() -> Self {
        Self {
            book: patch::PatchBook { patches: Vec::new() }, tab: 0, ports: Default::default(), cats: Default::default(), zoom: None, detail: Vec::new(), page_params: Vec::new(), dslide: None, other_open: false, outs_open: false, load_tried: false, traces: Default::default(), lanes: Default::default(), choices: Vec::new(),
            choices_title: String::new(), sel: None, pinned: false, palette: None, bus: None, pending: Vec::new(), status: String::new(), guide: Vec::new(), guide_at: None, ready: false, dirty: None,
            boxes: Rc::new(slint::VecModel::default()), cables_key: String::new(), rows_key: String::new(), preview: None, fbox: 0, frow: 0, fchoice: 0, had_choices: false,
            cable_model: Rc::new(slint::VecModel::default()), flows: Default::default(), mod_last: Default::default(), pulse_at: std::time::Instant::now(), step_dt: None, wire_menu: None, wire_focus: None, kb: None, focus: None,
            gesture: Default::default(), views: Vec::new(), view_tab: 0, view_init: false, canvas: (764.0, 330.0), t0: std::time::Instant::now(), l1_prev: true, r1_prev: true, home: None, auto_route: false, rename_tab: None,
        }
    }
}

/// NAME was pressed: type the patch's name on the on-screen keyboard.
pub(crate) fn start_rename(m: &mut MapUi, tab: usize) {
    if let Some(p) = m.book.patches.get(tab) {
        m.kb = Some(keyboard::Keyboard::new(&format!("NAME {}", p.name.to_uppercase()), &p.name, keyboard::NAME_MAX));
        m.rename_tab = Some(tab);
    }
}

/// A finished name goes on patch `tab` and is written at once (to that patch's own file, whichever tab is open).
pub(crate) fn rename_patch(m: &mut MapUi, tab: usize, name: &str) {
    match patch_home::rename(&mut m.book, tab, name, &patch::saves_dir()) {
        Ok(n) => m.status = format!("Named {n}."),
        Err(e) => m.status = e,
    }
    home_stale(m);
}

/// One frame of the keyboard: taps and the D-pad press keys, the screen shows the result.
/// Centre click types the highlighted key; `cancel` (L1 + click) or the CANCEL key leaves.
/// Returns the outcome when it ended (a submitted name is already on the patch).
pub(crate) fn kb_frame(ui: &LiveHomeScreen, m: &mut MapUi, nav: &MapNav) -> Option<keyboard::Outcome> {
    use keyboard::Outcome;
    let Some(kb) = m.kb.as_mut() else { ui.set_kb_open(false); return None };
    let mut out = None;
    for e in std::mem::take(&mut m.pending) {
        match e {
            MapEvent::Kb(i) if out.is_none() => { let o = kb.tap(i); if o != Outcome::Typing { out = Some(o); } }
            MapEvent::Back | MapEvent::Cancel => out = Some(Outcome::Cancel),
            _ => {}
        }
    }
    if out.is_none() {
        if nav.cancel { out = Some(Outcome::Cancel); }
        else {
            if nav.dx != 0 || nav.dy != 0 { kb.nav(nav.dx, nav.dy); }
            if nav.press { let o = kb.press_focused(); if o != Outcome::Typing { out = Some(o); } }
        }
    }
    if let Some(o) = out {
        m.kb = None;
        ui.set_kb_open(false);
        let tab = m.rename_tab.take().unwrap_or(m.tab);
        if let Outcome::Submit(name) = &o { rename_patch(m, tab, name); }
        return Some(o);
    }
    let kb = m.kb.as_ref().unwrap();
    ui.set_kb_title(kb.title.as_str().into());
    ui.set_kb_text(kb.text().into());
    let cells: Vec<KbCell> = kb.cells().into_iter().map(|c| KbCell { label: c.label.into(), x: c.x, y: c.y, w: c.w, h: c.h, focus: c.focus, kind: c.kind, on: c.on }).collect();
    set_model!(ui, get_kb_keys, set_kb_keys, cells);
    ui.set_kb_open(true);
    None
}

/// The Add palette's category chips and rows for the open patch.
pub(crate) fn pal_rows(m: &MapUi, tab: usize, hide: &[&str]) -> (Vec<String>, Vec<patch_map::PaletteRow>) {
    let patch = &m.book.patches[tab];
    let cats = patch_map::palette_cats(&m.ports, &m.cats, patch, hide);
    let cat = m.palette.as_ref().map_or(0, |p| p.cat).min(cats.len() - 1);
    let rows = patch_map::palette(&m.ports, &m.cats, patch, hide, &cats[cat]);
    (cats, rows)
}

/// Every way `a` and `b` could be cabled, either way round, as choices.
pub(crate) fn connect_options(m: &MapUi, a: &str, b: &str) -> Vec<(String, MapPick)> {
    let names = ["AUDIO", "NOTES", "MOD"];
    let mut v = Vec::new();
    for kind in 0..3 {
        for (s, d) in [(a, b), (b, a)] {
            if patch_map::plan(&m.ports, kind, s, d).is_ok() {
                v.push((format!("{} {} \u{25B8} {}", names[kind], s, d), MapPick::Connect(kind, s.into(), d.into())));
            }
        }
    }
    v
}

/// Devices on the note bus that are not apps ("MIDI Out: <port>", an I/O card's outputs) are boxes the Pads node and
/// any other note source can be cabled to: they take notes and make nothing else. They come and go with the hardware.
pub(crate) fn sync_devices(m: &mut MapUi, roles: &rig::Roles, w: &rig::Wiring) {
    let ids: std::collections::HashSet<&str> = roles.manifests.iter().map(|x| x.id.as_str()).collect();
    let live: Vec<String> = w.notes.instruments().into_iter().filter(|(_, n, o)| !ids.contains(o.as_str()) && !o.contains('~') && !o.is_empty() && !n.is_empty() && !roles.manifests.iter().any(|x| x.name == *n)).map(|(_, n, _)| n).collect();
    m.ports.retain(|n, _| m.cats.get(n).map_or(true, |c| c != "DEVICE") || live.contains(n));
    m.cats.retain(|n, c| c != "DEVICE" || live.contains(n));
    for n in live {
        if !m.ports.contains_key(&n) {
            m.ports.insert(n.clone(), patch_map::Ports { notes_in: true, ..Default::default() });
            m.cats.insert(n, "DEVICE".into());
        }
    }
}

/// Closes the bus list. When it was opened with LINK from a zoomed box, goes back to that box (not to the map).
pub(crate) fn leave_bus(m: &mut MapUi) {
    if let Some(b) = m.bus.take() {
        if let Some(app) = b.from_zoom.filter(|a| m.book.patches.get(m.tab).is_some_and(|p| p.has(a))) {
            open_detail(m, &app);
        }
    }
}

/// Puts `name` where the canvas is looking and opens its audio to the Mixer so it is heard.
/// Ports and category of every copy that a patch holds (a loaded patch names copies before they are built).
pub(crate) fn copy_ports(m: &mut MapUi, roles: &rig::Roles) {
    let boxes: Vec<(String, String)> = m.book.patches.iter().flat_map(|p| p.instances()).collect();
    // Nothing is kept for a copy that no patch has any more.
    m.ports.retain(|n, p| p.clone_of.is_none() || boxes.iter().any(|(b, _)| b == n));
    for (name, base) in boxes {
        if m.ports.contains_key(&name) { continue; }
        let Some(bm) = roles.manifests.iter().find(|x| x.name == base && x.clone_of.is_none()) else { continue };
        let Some(n) = instances::number_of(&base, &name) else { continue };
        let d = instances::derive(bm, n);
        m.ports.insert(name.clone(), patch_map::ports_of(&d));
        m.cats.insert(name, d.category.to_uppercase());
    }
}

/// DUPLICATE / "App x": puts a copy of `source` (an installed app, or a copy of one) on the open patch, next to
/// it, with the state `source` has now. The copy is built by `Host::sync` in the same frame. Says why when it cannot.
pub(crate) fn add_copy_to_map(m: &mut MapUi, tab: usize, source: &str, roles: &rig::Roles, apps: &[(String, Box<dyn app::App>)]) -> Result<String, String> {
    let patch = &m.book.patches[tab];
    let base = patch.boxes.iter().find(|b| b.app == source).and_then(|b| b.copy_of.clone()).unwrap_or_else(|| source.to_string());
    let installed: Vec<manifest::AppManifest> = roles.manifests.iter().filter(|x| x.clone_of.is_none()).cloned().collect();
    let name = instances::next_name(&m.book.patches, tab, &installed, &base)?;
    // What the app is set to now (an app that was never built has nothing to copy: the copy starts as it does).
    let params = apps.iter().find(|(n, _)| n == source).map(|(_, a)| a.instance_params()).unwrap_or_default();
    let (cw, ch) = m.canvas;
    let (cx, cy) = match patch.boxes.iter().find(|b| b.app == source) {
        Some(b) => (b.x + patch_map::BOX_W * 0.5, b.y + 30.0),
        None => m.gesture.view.to_world(cw / 2.0, ch / 2.0),
    };
    let (x, y) = patch_map::free_spot(patch, cx, cy);
    m.book.patches[tab].add_copy(&base, &name, x, y, params);
    copy_ports(m, roles);
    m.sel = Some(name.clone());
    m.pinned = true;
    if let Some(k) = m.book.patches[tab].boxes.iter().position(|b| b.app == name) { m.fbox = k; }
    let _ = m.book.save(tab);
    Ok(name)
}

pub(crate) fn add_app_to_map(m: &mut MapUi, tab: usize, name: &str, apps: &mut [(String, Box<dyn app::App>)], w: &rig::Wiring) {
    let (cw, ch) = m.canvas;
    let (cx, cy) = m.gesture.view.to_world(cw / 2.0, ch / 2.0);
    let (x, y) = patch_map::free_spot(&m.book.patches[tab], cx, cy);
    m.book.patches[tab].add_at(name, x, y);
    m.status = format!("{name} added. Tap a glowing port to connect it.");
    if let Some(p) = m.ports.get(name).cloned() {
        if !p.audio_out.is_empty() {
            let (_, rk) = route_of(name, &p, &m.book.patches[tab], w);
            if rk == 2 { m.book.patches[tab].set_in_mixer(name, true, apps, w); }
            m.status = format!("{name} added: its audio goes to the Mixer. Tap a glowing port to connect it.");
        }
    }
}

/// AUTO ROUTE: with the setting on, an app that was just added is cabled to its obvious neighbours (the same plans a
/// tap on two ports makes; anything that needs a choice is left to you). Returns how many cables it put on.
pub(crate) fn auto_route_added(m: &mut MapUi, tab: usize, name: &str, roles: &rig::Roles, apps: &mut [(String, Box<dyn app::App>)], w: &rig::Wiring) -> usize {
    if !m.auto_route { return 0; }
    let links = patch_home::auto_route_links(&m.ports, &m.book.patches[tab], name);
    let n = links.len();
    for l in links { plug(m, tab, l, roles, apps, w); }
    if n > 0 { m.status = format!("{name} added and routed: {n} cable{} put on. Tap a glowing port to change them.", if n == 1 { "" } else { "s" }); }
    n
}

/// One frame of the map: take the touches, change the patch, make it true on
/// the device, hand the screen what to draw.
pub(crate) fn map_frame(ui: &LiveHomeScreen, m: &mut MapUi, roles: &mut rig::Roles, apps: &mut Vec<(String, Box<dyn app::App>)>, mut host: Option<&mut instances::Host>, w: &rig::Wiring, open_app: &mut Option<String>, leave: &mut bool, nav: MapNav) {
    use slint::Model;
    if !m.ready {
        m.ports = patch_map::port_book(&roles.manifests);
        m.cats = roles.manifests.iter().map(|x| (x.name.clone(), x.category.to_uppercase())).collect();
        m.book = patch::PatchBook::load();
        if m.book.patches.is_empty() {
            // A fresh start is one empty patch; its file is written when you first change something.
            m.book.patches.push(new_patch("Patch 1"));
        }
        copy_ports(m, roles);
        sync_devices(m, roles, w);
        let mut problems = Vec::new();
        for p in m.book.patches.iter_mut() { problems.extend(p.apply(apps, roles, w)); }
        if !problems.is_empty() { m.status = problems.join(" \u{B7} "); }
        let t = m.tab.min(m.book.patches.len() - 1);
        m.book.patches[t].apply_params(apps);
        ui.set_map_boxes(m.boxes.clone().into());
        m.auto_route = patch_home::MapSettings::load().auto_route;
        m.ready = true;
    }
    sync_devices(m, roles, w);
    let n = m.book.patches.len();
    m.tab = m.tab.min(n - 1);
    // Each patch keeps its own view; a patch seen for the first time is fitted to the canvas.
    m.views.resize(n, None);
    if !m.view_init || m.view_tab != m.tab {
        if m.view_init && m.view_tab < n { m.views[m.view_tab] = Some(m.gesture.view); }
        let (cw, ch) = m.canvas;
        let t = m.tab;
        m.gesture.view = m.views[t].unwrap_or_else(|| {
            let pos: Vec<(f32, f32)> = m.book.patches[t].boxes.iter().map(|b| (b.x, b.y)).collect();
            if pos.is_empty() { patch_map::View::default() } else { patch_map::View::fit(&pos, cw, ch, 1.0) }
        });
        m.gesture.cancel();
        m.preview = None;
        if m.view_init { m.book.patches[t].apply_params(apps); }
        m.view_tab = t;
        m.view_init = true;
    }
    let (l1_edge, r1_edge) = (nav.l1 != m.l1_prev, nav.r1 && !m.r1_prev);
    m.l1_prev = nav.l1;
    m.r1_prev = nav.r1;
    let fit_click = nav.fit;
    // While a name is being typed the keyboard has the D-pad and every touch.
    let nav = if m.kb.is_some() { kb_frame(ui, m, &nav); MapNav { dx: 0, dy: 0, press: false, cancel: false, l1: false, r1: false, fit: false } } else { ui.set_kb_open(false); nav };
    let hide: Vec<String> = roles.manifests.iter().filter(|x| x.category == "system").map(|x| x.name.clone()).collect();
    // The hardware: the D-pad does what a finger does; L1/R1 zoom out/in, a stick click fits everything.
    if m.kb.is_none() && m.choices.is_empty() && m.choices_title.is_empty() && m.zoom.is_none() && m.palette.is_none() && m.bus.is_none() && m.wire_menu.is_none() && m.home.is_none() {
        if l1_edge { m.pending.push(MapEvent::ZoomStep(-1)); }
        if r1_edge { m.pending.push(MapEvent::ZoomStep(1)); }
        if fit_click { m.pending.push(MapEvent::Fit); }
    }
    {
        let tab = m.tab.min(n - 1);
        let choosing = !m.choices.is_empty() || !m.choices_title.is_empty();
        if m.wire_menu.is_some() {
            // The list behind a wire's handle: up/down move, SELECT (or left, the unplug key) deletes the row, BACK or L1 closes.
            let cables = map_cables(&m.book.patches[tab], w, m.focus.as_deref());
            let wm = m.wire_menu.clone().unwrap();
            let nrows = patch_map::bundle_rows(&m.book.patches[tab], &cables, &wm.from, &wm.to).len();
            let f = if nrows == 0 { 0 } else if nav.dy != 0 { (wm.focus.min(nrows - 1) as i32 + nav.dy.signum()).rem_euclid(nrows as i32) as usize } else { wm.focus.min(nrows - 1) };
            m.wire_menu.as_mut().unwrap().focus = f;
            if nav.cancel || l1_edge { m.pending.push(MapEvent::WireClose); }
            else if (nav.press || nav.dx < 0) && nrows > 0 { m.pending.push(MapEvent::WireDelete(f)); }
        } else if choosing {
            if !m.had_choices { m.fchoice = 0; }
            if nav.dy != 0 && !m.choices.is_empty() { m.fchoice = (m.fchoice as i32 + nav.dy.signum()).rem_euclid(m.choices.len() as i32) as usize; }
            if nav.press && !m.choices.is_empty() { let c = m.fchoice.min(m.choices.len() - 1); m.pending.push(MapEvent::Choice(c)); }
            else if nav.dx < 0 { m.pending.push(MapEvent::Cancel); }
        } else if let Some(h) = m.home.as_mut() {
            // ALL PATCHES: the arrows walk the cards (left / right through the rows, up / down by a row), SELECT opens the
            // chosen one, L1 + SELECT deletes it (after asking), BACK returns to the map.
            if nav.dx != 0 || nav.dy != 0 { h.home.step(&h.cards, HOME_COLS, nav.dx, nav.dy); }
            if nav.press && nav.l1 { m.pending.push(MapEvent::AllAct(4)); }
            else if nav.press { m.pending.push(MapEvent::AllAct(0)); }
            else if nav.cancel { m.pending.push(MapEvent::AllClose); }
        } else if m.palette.is_some() {
            let hide_refs: Vec<&str> = hide.iter().map(|x| x.as_str()).collect();
            let (cats, rows) = pal_rows(m, tab, &hide_refs);
            let p = m.palette.as_mut().unwrap();
            p.cat = p.cat.min(cats.len() - 1);
            if nav.dy != 0 && !rows.is_empty() { p.focus = (p.focus as i32 + nav.dy.signum()).rem_euclid(rows.len() as i32) as usize; }
            p.focus = p.focus.min(rows.len().saturating_sub(1));
            let (cat, focus) = (p.cat, p.focus);
            if nav.dx != 0 { m.pending.push(MapEvent::PalCat((cat as i32 + nav.dx.signum()).rem_euclid(cats.len() as i32) as usize)); }
            else if nav.press && !rows.is_empty() { m.pending.push(MapEvent::PalPick(focus)); }
            else if nav.cancel { m.pending.push(MapEvent::Close); }
        } else if m.bus.is_some() {
            let patch = &m.book.patches[tab];
            let (ns, nt, nw) = (patch_map::bus_sources(&m.ports, patch).len(), patch_map::bus_targets(&m.ports, patch).len(), patch_map::wires(patch).len());
            let wrap = |f: usize, n: usize, d: i32| if n == 0 { 0 } else { (f as i32 + d).rem_euclid(n as i32) as usize };
            let b = m.bus.as_mut().unwrap();
            b.sf = b.sf.min(ns.saturating_sub(1));
            b.tf = b.tf.min(nt.saturating_sub(1));
            b.wf = b.wf.min(nw.saturating_sub(1));
            if b.wired {
                if nav.dy != 0 { b.wf = wrap(b.wf, nw, nav.dy.signum()); }
                let wf = b.wf;
                if nw > 0 {
                    if nav.dx != 0 { m.pending.push(MapEvent::BusDepth(wf, nav.dx.signum())); }
                    else if nav.press { m.pending.push(MapEvent::BusInvert(wf)); }
                    else if nav.cancel { m.pending.push(MapEvent::BusRemove(wf)); }
                }
            } else {
                if nav.dx != 0 { b.col = 1 - b.col; }
                if nav.dy != 0 { if b.col == 0 { b.sf = wrap(b.sf, ns, nav.dy.signum()); } else { b.tf = wrap(b.tf, nt, nav.dy.signum()); } }
                let (col, sf, tf) = (b.col, b.sf, b.tf);
                if nav.cancel { b.src.clear(); b.tgt.clear(); }
                else if nav.press { m.pending.push(if col == 0 { MapEvent::BusSrc(sf) } else { MapEvent::BusTgt(tf) }); }
            }
        } else if let Some(app) = m.zoom.clone() {
            // The zoomed box: up/down walk its lines, SELECT is a tap on the port (re-route), left unplugs it
            // (the hold), right opens the app, L1 / R1 go to the box before / after, BACK returns to the map.
            let rows = m.detail.len().max(1);
            m.frow = m.frow.min(rows - 1);
            // Up / down walk the lines that can be focused (the section and group labels are skipped).
            if nav.dy != 0 {
                let step = nav.dy.signum();
                for _ in 0..rows {
                    m.frow = (m.frow as i32 + step).rem_euclid(rows as i32) as usize;
                    if m.detail.get(m.frow).map_or(true, |sl| sl.focusable()) { break; }
                }
            }
            let on_setting = matches!(m.detail.get(m.frow).map(|sl| sl.item), Some(patch_map::PageItem::Param(_)));
            let (prev, next) = (l1_edge && nav.l1, r1_edge);
            if prev || next {
                if let Some(i) = patch_map::step_box(&m.book.patches[tab], &app, if next { 1 } else { -1 }) { m.pending.push(MapEvent::ZoomTo(i)); }
            } else if nav.press && nav.l1 { let r = m.frow; m.pending.push(MapEvent::DHold(r)); }
            else if nav.press { let r = m.frow; m.pending.push(MapEvent::DRow(r)); }
            else if nav.dx != 0 && on_setting { m.pending.push(MapEvent::DAdjust(nav.dx.signum())); }
            else if nav.dx < 0 { let r = m.frow; m.pending.push(MapEvent::DHold(r)); }
            else if nav.cancel { m.pending.push(MapEvent::Back); }
        } else if m.wire_focus.is_some() {
            // Wire mode (BACK toggles it): the arrows walk from handle to handle, SELECT opens the list.
            let cables = map_cables(&m.book.patches[tab], w, m.focus.as_deref());
            let hs: Vec<&patch_map::CableView> = cables.iter().filter(|c| c.handle).collect();
            let pts: Vec<(f32, f32)> = hs.iter().map(|c| (c.mid.0, c.mid.1)).collect();
            let cur = m.wire_focus.as_ref().and_then(|p| hs.iter().position(|c| c.from == p.0 && c.to == p.1));
            match cur {
                None => m.wire_focus = None,
                Some(ci) => {
                    if nav.dx != 0 || nav.dy != 0 {
                        if let Some(j) = patch_map::wire_step(&pts, ci, nav.dx, nav.dy) {
                            m.wire_focus = Some((hs[j].from.clone(), hs[j].to.clone()));
                            let (cw, ch) = m.canvas;
                            m.gesture.view.ensure_visible(hs[j].mid.0 - 75.0, hs[j].mid.1 - 75.0, cw, ch);
                        }
                    }
                    if nav.press { m.pending.push(MapEvent::CableTap(hs[ci].links[0])); }
                    else if nav.cancel { m.wire_focus = None; }
                }
            }
        } else {
            let boxes = m.book.patches[tab].boxes.clone();
            if !boxes.is_empty() {
                m.fbox = m.fbox.min(boxes.len() - 1);
                // The first arrow press lights up what the focused box can connect to.
                if (nav.dx != 0 || nav.dy != 0) && !m.pinned && m.sel.is_none() { m.sel = Some(boxes[m.fbox].app.clone()); }
                if nav.dx != 0 || nav.dy != 0 {
                    let cur = &boxes[m.fbox];
                    let (sx, sy) = (nav.dx.signum() as f32, nav.dy.signum() as f32);
                    let best = boxes.iter().enumerate().filter(|(i, _)| *i != m.fbox).filter_map(|(i, b)| {
                        let (ox, oy) = (b.x - cur.x, b.y - cur.y);
                        let (along, across) = if sx != 0.0 { (ox * sx, oy.abs()) } else { (oy * sy, ox.abs()) };
                        if along > 1.0 { Some((i, along + 2.0 * across)) } else { None }
                    }).min_by(|a, b| a.1.total_cmp(&b.1));
                    let had = m.fbox;
                    match best {
                        Some((i, _)) => m.fbox = i,
                        // Nothing further up or down: the stick pans the canvas that way.
                        None if nav.dy != 0 && nav.dx == 0 => { m.gesture.view.pan_screen(0.0, -sy * 90.0); }
                        // Nothing further that way: left/right goes on to the next patch.
                        None if nav.dx != 0 && n > 1 => { m.pending.push(MapEvent::Tab((m.tab as i32 + nav.dx.signum()).rem_euclid(n as i32) as usize)); }
                        None => {}
                    }
                    // Walking to a box that is off screen brings it into view.
                    if m.fbox != had {
                        if let Some(b) = boxes.get(m.fbox) { let (cw, ch) = m.canvas; m.gesture.view.ensure_visible(b.x, b.y, cw, ch); }
                        // Until a box is pinned, the selection walks with the focus.
                        if !m.pinned { m.sel = boxes.get(m.fbox).map(|b| b.app.clone()); }
                    }
                }
                if nav.press { let f = m.fbox; m.pending.push(MapEvent::Select(f)); }
                else if nav.cancel && (m.sel.is_some() || m.pinned) { m.pending.push(MapEvent::Deselect); }
                // With nothing selected BACK walks the wires: the focus goes to a wire of the focused box, else the first one.
                else if nav.cancel {
                    let cables = map_cables(&m.book.patches[tab], w, m.focus.as_deref());
                    let fb = boxes[m.fbox].app.clone();
                    let pick = cables.iter().filter(|c| c.handle).find(|c| c.from == fb || c.to == fb).or_else(|| cables.iter().find(|c| c.handle));
                    if let Some(c) = pick { m.wire_focus = Some((c.from.clone(), c.to.clone())); }
                }
            } else if nav.dx != 0 && n > 1 {
                m.pending.push(MapEvent::Tab((m.tab as i32 + nav.dx.signum()).rem_euclid(n as i32) as usize));
            }
        }
        m.had_choices = choosing;
    }
    let events = std::mem::take(&mut m.pending);
    let mut queue: std::collections::VecDeque<MapEvent> = events.into();
    // A box held under the pointer long enough opens its ports.
    {
        let now = m.t0.elapsed().as_secs_f32();
        for a in m.gesture.tick(now).into_iter().rev() { queue.push_front(act_event(a)); }
    }
    while let Some(e) = queue.pop_front() {
        let tab = m.tab;
        match e {
            MapEvent::Ptr(k, x, y) => {
                let cables = map_cables(&m.book.patches[tab], w, m.focus.as_deref());
                let scene = match &m.sel {
                    Some(s) => patch_map::scene_selected(&m.book.patches[tab], &m.ports, &cables, s),
                    None => patch_map::scene(&m.book.patches[tab], &m.ports, &cables),
                };
                let now = m.t0.elapsed().as_secs_f32();
                let acts = match k {
                    0 => { m.gesture.down(&scene, x, y, now); Vec::new() }
                    1 => m.gesture.moved(x, y),
                    2 => m.gesture.up(&scene, x, y),
                    _ => { m.gesture.cancel(); m.preview = None; Vec::new() }
                };
                for a in acts.into_iter().rev() { queue.push_front(act_event(a)); }
            }
            MapEvent::Wheel(x, y, d) => m.gesture.wheel(x, y, d),
            MapEvent::PinchStart => m.gesture.pinch_start(),
            MapEvent::Pinch(x, y, sc) => m.gesture.pinch(x, y, sc),
            MapEvent::ZoomStep(d) => { let (cw, ch) = m.canvas; m.gesture.step(d, cw, ch); }
            MapEvent::Fit => {
                let pos: Vec<(f32, f32)> = m.book.patches[tab].boxes.iter().map(|b| (b.x, b.y)).collect();
                let (cw, ch) = m.canvas;
                m.gesture.view = if pos.is_empty() { patch_map::View::default() } else { patch_map::View::fit(&pos, cw, ch, 1.25) };
            }
            MapEvent::MoveBox(i, x, y) => {
                let p = &mut m.book.patches[tab];
                if let Some(b) = p.boxes.get(i).cloned() {
                    p.move_box(&b.app, x, y);
                    m.dirty = Some(std::time::Instant::now());
                }
            }
            MapEvent::Tab(i) => { if i < n { goto_tab(m, i); } }
            MapEvent::Deselect => { m.sel = None; m.pinned = false; }
            MapEvent::Close => { m.palette = None; leave_bus(m); }
            MapEvent::F(k) => {
                if m.kb.is_some() || !m.choices.is_empty() || !m.choices_title.is_empty() || m.palette.is_some() || m.wire_menu.is_some() {
                } else if m.home.is_some() {
                    // On the cards: F2 NEW (where to start from), F3 FILTER; with L1 held F3 is SORT.
                    queue.push_front(if k == 0 { MapEvent::AllAct(1) } else if nav.l1 { MapEvent::AllSort } else { MapEvent::AllFilterNext });
                } else if nav.l1 && m.zoom.is_none() && m.bus.is_none() {
                    // The hardware chords on the map: L1 + F2 starts a new patch, L1 + F3 shows them all.
                    queue.push_front(if k == 0 { MapEvent::NewPatch } else { MapEvent::AllShow });
                } else if m.zoom.is_some() && m.bus.is_none() {
                    // In the zoomed box F2 is MORE (app info, DUPLICATE, REMOVE, OPEN FULL APP) and F3 is LINK (the bus list, on this box's dials).
                    if k == 0 { if let Some(app) = m.zoom.clone() { more_menu(m, &roles.manifests, &app); } }
                    else if let Some(app) = m.zoom.take() {
                        let tf = patch_map::bus_targets(&m.ports, &m.book.patches[tab]).iter().position(|t| crate::patch::owner_of(&t.name) == app).unwrap_or(0);
                        m.status.clear();
                        m.bus = Some(Bus { from_zoom: Some(app), wired: false, col: 1, sf: 0, tf, wf: 0, src: Vec::new(), tgt: Vec::new() });
                    }
                } else if let Some(wired) = m.bus.as_ref().map(|b| b.wired) {
                    if k == 0 && wired { m.bus.as_mut().unwrap().wired = false; }
                    else if k == 0 {
                        let (src, tgt) = { let b = m.bus.as_ref().unwrap(); (b.src.clone(), b.tgt.clone()) };
                        if src.is_empty() || tgt.is_empty() { m.status = "Tick at least one source and one dial first.".into(); }
                        else {
                            let links = patch_map::bus_connect(&m.book.patches[tab], &src, &tgt);
                            if links.is_empty() { m.status = "Those are already wired (or the dial is full).".into(); }
                            else {
                                let (before, want) = (m.book.patches[tab].links.len(), links.len());
                                m.status.clear();
                                for l in links { plug(m, tab, l, roles, apps, w); }
                                let made = m.book.patches[tab].links.len() - before;
                                if made == want { m.status = format!("{made} cable{} made.", if made == 1 { "" } else { "s" }); }
                                let _ = m.book.save(tab);
                                let b = m.bus.as_mut().unwrap();
                                b.src.clear();
                                b.tgt.clear();
                            }
                        }
                    } else if !wired { m.bus.as_mut().unwrap().wired = true; }
                } else if k == 0 {
                    m.zoom = None; m.status.clear();
                    m.palette = Some(Pal { cat: 0, focus: 0 });
                } else {
                    m.zoom = None; m.status.clear();
                    m.bus = Some(Bus { from_zoom: None, wired: false, col: 0, sf: 0, tf: 0, wf: 0, src: Vec::new(), tgt: Vec::new() });
                }
            }
            MapEvent::PalCat(c) => { if let Some(p) = m.palette.as_mut() { p.cat = c; p.focus = 0; } }
            MapEvent::PalPick(i) => {
                let hide_refs: Vec<&str> = hide.iter().map(|x| x.as_str()).collect();
                let (_, rows) = pal_rows(m, tab, &hide_refs);
                match rows.get(i).map(|r| r.add.clone()) {
                    Some(patch_map::Add::NewPatch) => {
                        m.palette = None;
                        new_patch_of(m, patch_home::NewKind::Empty, roles, apps, w);
                    }
                    Some(patch_map::Add::Copy(base)) => {
                        match add_copy_to_map(m, tab, &base, roles, apps) {
                            Ok(name) => { m.palette = None; m.status = format!("{name} added: a copy of {base}. Tap a glowing port to connect it."); }
                            Err(e) => m.status = e,
                        }
                    }
                    Some(patch_map::Add::App(name)) => {
                        add_app_to_map(m, tab, &name, apps, w);
                        auto_route_added(m, tab, &name, roles, apps, w);
                        let _ = m.book.save(tab);
                        m.sel = Some(name.clone()); m.pinned = true; m.palette = None;
                        if let Some(k) = m.book.patches[tab].boxes.iter().position(|b| b.app == name) { m.fbox = k; }
                    }
                    None => {}
                }
            }
            MapEvent::BusSrc(i) => {
                let name = patch_map::bus_sources(&m.ports, &m.book.patches[tab]).get(i).map(|s| s.name.clone());
                if let (Some(b), Some(name)) = (m.bus.as_mut(), name) {
                    b.sf = i; b.col = 0;
                    if let Some(k) = b.src.iter().position(|x| *x == name) { b.src.remove(k); } else { b.src.push(name); }
                }
            }
            MapEvent::BusTgt(i) => {
                let name = patch_map::bus_targets(&m.ports, &m.book.patches[tab]).get(i).map(|s| s.name.clone());
                if let (Some(b), Some(name)) = (m.bus.as_mut(), name) {
                    b.tf = i; b.col = 1;
                    if let Some(k) = b.tgt.iter().position(|x| *x == name) { b.tgt.remove(k); } else { b.tgt.push(name); }
                }
            }
            MapEvent::BusWire(i) => { if let Some(b) = m.bus.as_mut() { b.wf = i; } }
            MapEvent::BusDepth(..) | MapEvent::BusInvert(_) | MapEvent::BusRemove(_) if m.bus.is_some() => {
                let i = match e { MapEvent::BusDepth(i, _) | MapEvent::BusInvert(i) | MapEvent::BusRemove(i) => i, _ => 0 };
                let ws = patch_map::wires(&m.book.patches[tab]);
                let Some(wr) = ws.get(i).cloned() else { continue };
                m.bus.as_mut().unwrap().wf = i;
                let r = match e {
                    MapEvent::BusDepth(_, d) => {
                        let nd = (((wr.depth / patch_map::DEPTH_STEP).round() + d as f32) * patch_map::DEPTH_STEP).clamp(0.0, 1.0);
                        m.book.patches[tab].set_mod(wr.link, nd, wr.invert, apps, w)
                    }
                    MapEvent::BusInvert(_) => m.book.patches[tab].set_mod(wr.link, wr.depth, !wr.invert, apps, w),
                    _ => { m.book.patches[tab].unlink(wr.link, apps, w); Ok(()) }
                };
                match r { Ok(()) => { m.status.clear(); let _ = m.book.save(tab); } Err(e) => m.status = e }
            }
            MapEvent::LinkMove(bi, kind, input, x, y) => {
                if let Some(b) = m.book.patches[tab].boxes.get(bi).filter(|_| x.is_finite() && y.is_finite() && kind < 3) {
                    let v = m.gesture.view;
                    let sb = patch_map::SceneBox { x: b.x, y: b.y, ins: [false; 3], outs: [false; 3] };
                    let (px, py) = patch_map::port_screen(&v, &sb, kind, input);
                    let path = if input { patch_map::bezier_k(x, y, px, py, v.z) } else { patch_map::bezier_k(px, py, x, y, v.z) };
                    m.preview = Some((path, kind as i32));
                }
            }
            MapEvent::LinkDrop(bi, kind, input, x, y, moved) => {
                m.preview = None;
                let Some(app) = m.book.patches[tab].boxes.get(bi).map(|b| b.app.clone()) else { continue };
                if moved {
                    let target = m.book.patches[tab].boxes.iter().enumerate()
                        .find(|(i, b)| { let g = 12.0 / m.gesture.view.z; *i != bi && x >= b.x - g && x <= b.x + patch_map::BOX_W + g && y >= b.y - g && y <= b.y + patch_map::BOX_H + g })
                        .map(|(_, b)| b.app.clone());
                    match target {
                        Some(t) => { let (s, d) = if input { (t, app) } else { (app, t) }; let plan = connect_plan(&m.ports, kind, &s, &d); take_plan(m, tab, plan, roles, apps, w); }
                        None => m.status = "Drop the cable on another box, or tap a port to pick from a list.".into(),
                    }
                } else if let Some(sel) = m.sel.clone().filter(|s| *s != app && m.book.patches[tab].has(s)).filter(|s| {
                    // A glowing port of another box: the tap connects it to the selected box.
                    patch_map::compat(&m.ports, &m.book.patches[tab], s).get(bi).is_some_and(|c| if input { c.in_ok[kind] } else { c.out_ok[kind] })
                }) {
                    let (s, d) = if input { (sel, app) } else { (app, sel) };
                    let plan = connect_plan(&m.ports, kind, &s, &d);
                    take_plan(m, tab, plan, roles, apps, w);
                } else {
                    // A tap: list the boxes this port can reach.
                    let names = ["AUDIO", "NOTES", "MOD"];
                    let kinds = [patch_map::Kind::Audio, patch_map::Kind::Notes, patch_map::Kind::Mod];
                    let list: Vec<(String, MapPick)> = m.book.patches[tab].boxes.iter().filter(|b| b.app != app).filter(|b| m.ports.get(&b.app).is_some_and(|p| if input { p.has_out(kinds[kind]) } else { p.has_in(kinds[kind]) }))
                        .map(|b| (b.app.clone(), if input { MapPick::Connect(kind, b.app.clone(), app.clone()) } else { MapPick::Connect(kind, app.clone(), b.app.clone()) })).collect();
                    let mut list = list;
                    // An audio output can always go to the Mixer, or be cut from it.
                    if kind == 0 && !input && m.ports.get(&app).is_some_and(|p| !p.audio_out.is_empty()) {
                        let (_, rk) = route_of(&app, &m.ports[&app], &m.book.patches[tab], w);
                        list.insert(0, (if rk == 1 { "CUT FROM THE MIXER".into() } else { "SEND TO THE MIXER".into() }, MapPick::Mixer(app.clone(), rk != 1)));
                    }
                    if list.is_empty() { m.status = format!("Nothing else on this map {} {}.", if input { "makes" } else { "takes" }, names[kind].to_lowercase()); }
                    else {
                        m.choices_title = format!("{} {} {}", app.to_uppercase(), names[kind], if input { "FROM" } else { "TO" });
                        m.choices = list;
                    }
                }
            }
            // The handle opens the list of every link on that wire.
            MapEvent::CableTap(li) => {
                let cables = map_cables(&m.book.patches[tab], w, m.focus.as_deref());
                if let Some(c) = cables.iter().find(|c| c.links.contains(&li)) {
                    m.wire_menu = Some(WireMenu { from: c.from.clone(), to: c.to.clone(), focus: 0 });
                    m.gesture.cancel();
                }
            }
            MapEvent::WireRow(i) => { if let Some(wm) = m.wire_menu.as_mut() { wm.focus = i; } }
            MapEvent::WireClose => { m.wire_menu = None; }
            MapEvent::WireDelete(i) => {
                if let Some(wm) = m.wire_menu.clone() {
                    let cables = map_cables(&m.book.patches[tab], w, m.focus.as_deref());
                    let rows = patch_map::bundle_rows(&m.book.patches[tab], &cables, &wm.from, &wm.to);
                    if let Some(r) = rows.get(i) {
                        delete_link(m, tab, r.link, apps, w);
                        m.status = format!("Unplugged {}.", r.text);
                        if let Some(wm) = m.wire_menu.as_mut() { wm.focus = i.min(rows.len().saturating_sub(2)); }
                    }
                }
            }
            MapEvent::DeletePatch => {
                let name = m.book.patches[tab].name.clone();
                m.choices_title = format!("DELETE {}?", name.to_uppercase());
                m.choices = vec![(format!("DELETE {}", name.to_uppercase()), MapPick::DeletePatch), ("KEEP IT".into(), MapPick::Nothing)];
            }
            MapEvent::Rename => start_rename(m, tab),
            MapEvent::BusDepth(..) | MapEvent::BusInvert(_) | MapEvent::BusRemove(_) => {}
            MapEvent::Kb(_) => {}
            // ONE click on a box (a press and release with no drag) zooms into it in place: every input with
            // what drives it, the outputs with where they go. A drag still moves the box, a drag from a port
            // still connects. A hold does the same as a click.
            MapEvent::Tap(i) | MapEvent::Hold(i) => {
                if let Some(app) = m.book.patches[tab].boxes.get(i).map(|b| b.app.clone()) { open_detail(m, &app); }
            }
            MapEvent::ZoomTo(i) => {
                if let Some(app) = m.book.patches[tab].boxes.get(i).map(|b| b.app.clone()) { open_detail(m, &app); }
            }
            // OPEN APP (the page's button, MORE > OPEN FULL APP): the app's own screen. The shell opens it, F1 (MAP) comes
            // back to this box (the map keeps the zoomed box). A box whose app is not installed says so.
            MapEvent::OpenApp => {
                if let Some(app) = m.zoom.clone() {
                    if apps.iter().any(|(n, _)| *n == app) { *open_app = Some(app); m.status.clear(); }
                    else { m.status = format!("{app} is not installed on this device: nothing to open."); }
                }
            }
            MapEvent::Duplicate => {
                let Some(app) = m.zoom.clone() else { continue };
                match add_copy_to_map(m, tab, &app, roles, apps) {
                    Ok(name) => { m.status = format!("{name} added: a copy of {app}. Tap a glowing port to connect it."); m.zoom = None; }
                    Err(e) => m.status = e,
                }
            }
            MapEvent::NewPatch => new_patch_of(m, patch_home::NewKind::Empty, roles, apps, w),
            MapEvent::NewHeld => new_menu(m, tab),
            MapEvent::AllShow => home_open(m, apps),
            MapEvent::AllClose => { m.home = None; m.status.clear(); }
            MapEvent::AllTap(i) => {
                let Some(h) = m.home.as_mut() else { continue };
                let view = h.home.view(&h.cards);
                let Some(&ci) = view.get(i) else { continue };
                if h.home.selected_index(&h.cards) == Some(ci) { queue.push_front(MapEvent::AllAct(0)); } else { h.home.select(&h.cards, ci); h.at = None; }
            }
            MapEvent::AllChip(i) => {
                let Some(h) = m.home.as_mut() else { continue };
                if let Some(f) = patch_home::FILTERS.get(i) { h.home.set_filter(*f); h.at = None; }
            }
            MapEvent::AllFilterNext => { if let Some(h) = m.home.as_mut() { h.home.next_filter(); h.at = None; } }
            MapEvent::AutoRoute => {
                m.auto_route = !m.auto_route;
                let st = patch_home::MapSettings { auto_route: m.auto_route };
                if let Err(e) = st.save() { m.status = format!("Could not save the setting: {e}"); }
                else { m.status = if m.auto_route { "AUTO ROUTE is on: an app you add is cabled to its obvious neighbours.".into() } else { "AUTO ROUTE is off: you place every cable yourself.".into() }; }
            }
            MapEvent::AllSort => { if let Some(h) = m.home.as_mut() { h.home.sort = h.home.sort.next(); h.at = None; } }
            MapEvent::AllAct(k) => {
                let Some(h) = m.home.as_ref() else { continue };
                let sel = h.home.selected_index(&h.cards).map(|i| h.cards[i].clone());
                match (k, sel) {
                    (1, sel) => { let at = sel.and_then(|c| c.tab).unwrap_or(m.tab); new_menu(m, at); }
                    (_, None) => {}
                    (0, Some(c)) => { open_card(m, &c.key, roles, apps, w); }
                    (2, Some(c)) => {
                        let kind = match (c.tab, c.factory_id) { (Some(t), _) => patch_home::NewKind::Duplicate(t), (None, Some(id)) => patch_home::NewKind::Factory(id), _ => continue };
                        new_patch_of(m, kind, roles, apps, w);
                    }
                    (3, Some(c)) => match c.tab {
                        Some(t) => start_rename(m, t),
                        None => m.status = format!("{} is on the factory shelf: open it first, then name it.", c.name),
                    },
                    (_, Some(c)) => delete_ask(m, &c),
                }
            }
            MapEvent::DRow(v) => { if let Some(ev) = detail_press(m, tab, v, false) { queue.push_front(ev); } }
            MapEvent::DHold(v) => { if let Some(ev) = detail_press(m, tab, v, true) { queue.push_front(ev); } }
            MapEvent::DSelect(v) => { if m.detail.get(v).is_some_and(|sl| sl.focusable()) { m.frow = v; } }
            MapEvent::DSlide(v, f) => {
                let Some(app) = m.zoom.clone() else { continue };
                // The finger that is already sliding line `v` keeps its setting, even if the page changed under it
                // (a line appeared above, the models refreshed): only a NEW slide looks the line up.
                if let Some(c) = m.dslide.as_mut().filter(|c| c.app == app && c.vi == v) { c.ctl.retarget(f); m.frow = v; continue; }
                let Some(slot) = m.detail.get(v).copied() else { continue };
                m.frow = v;
                let patch_map::PageItem::Param(p) = slot.item else { continue };
                let Some(e) = m.page_params.get(p).cloned() else { continue };
                let Some(setting) = e.setting else { m.status = "Read-only here: MORE > OPEN FULL APP to change it.".into(); continue };
                m.dslide = Some(DSlide { app, setting, row: e.row, own: e.own, vi: v, ctl: paramlist::SlideCtl::new(f) });
            }
            MapEvent::DAdjust(d) => {
                let Some(app) = m.zoom.clone() else { continue };
                let Some(patch_map::PageItem::Param(p)) = m.detail.get(m.frow).map(|sl| sl.item) else { continue };
                let Some(e) = m.page_params.get(p).cloned() else { continue };
                let Some(a) = apps.iter_mut().find(|(n, _)| *n == app) else { continue };
                let Some(setting) = e.setting else { m.status = "Read-only here: MORE > OPEN FULL APP to change it.".into(); continue };
                let read = |a: &dyn app::App| if e.own { a.instrument_settings().get(e.row).map(|r| r.value.clone()) } else { a.slint_rows().get(e.row).map(|r| r.1.clone()) };
                let before = read(a.1.as_ref());
                a.1.adjust_setting(setting, d);
                if read(a.1.as_ref()) == before { m.status = "That setting does not change from here: MORE > OPEN FULL APP.".into(); } else { m.status.clear(); }
            }
            // The D-pad's centre: the first press opens the box's ports and pins it; on another box it connects the two.
            MapEvent::Select(i) => {
                let Some(app) = m.book.patches[tab].boxes.get(i).map(|b| b.app.clone()) else { continue };
                match m.sel.clone().filter(|p| m.pinned && *p != app && m.book.patches[tab].has(p)) {
                    Some(pinned) => {
                        let mut opts = connect_options(m, &pinned, &app);
                        match opts.len() {
                            0 => m.status = format!("{pinned} and {app} have no ports that fit."),
                            1 => { if let (_, MapPick::Connect(kind, s, d)) = opts.remove(0) { let plan = connect_plan(&m.ports, kind, &s, &d); take_plan(m, tab, plan, roles, apps, w); } }
                            _ => { m.choices_title = format!("CONNECT {} AND {}", pinned.to_uppercase(), app.to_uppercase()); m.choices = opts; }
                        }
                    }
                    None => { m.sel = Some(app.clone()); m.pinned = true; open_detail(m, &app); }
                }
            }
            MapEvent::Back => {
                if m.palette.is_some() || m.bus.is_some() { m.palette = None; leave_bus(m); }
                else if !m.choices.is_empty() || !m.choices_title.is_empty() { m.choices.clear(); m.choices_title.clear(); }
                else if m.home.is_some() { m.home = None; m.status.clear(); }
                else if m.zoom.is_some() { m.zoom = None; m.status.clear(); }
                else { flush_dirty(m); *leave = true; }
            }
            MapEvent::Cancel => { m.choices.clear(); m.choices_title.clear(); }
            MapEvent::Row(i) => {
                let Some(app) = m.zoom.clone() else { continue };
                let Some(ports) = m.ports.get(&app).cloned() else { continue };
                let rows = patch_map::zoom_rows(&app, &ports, &m.book.patches[tab]);
                if i == rows.len() {
                    // Take the app off this map; its cables go with it.
                    let gone = m.book.patches[tab].remove(&app);
                    for l in &gone { patch::release_link(l, &m.book.patches[tab].links, apps, w); }
                    m.zoom = None;
                    let _ = m.book.save(tab);
                    continue;
                }
                let Some(row) = rows.get(i) else { continue };
                m.choices.clear();
                if let Some(li) = row.sub {
                    // One source stacked on a dial: its depth, its direction, or take it off.
                    edit_link_menu(m, tab, li);
                    continue;
                }
                if row.kind == patch_map::Kind::Mod && row.input {
                    // Each source already on the dial opens its own menu (depth, direction, take off), and a dial with
                    // one source can swap it for another one.
                    for &li in &row.links {
                        if let Some(patch::Link::Mod { source, depth, invert, .. }) = m.book.patches[tab].links.get(li) {
                            m.choices.push((format!("{} \u{25B8} {}", source.replace(": ", " "), patch_map::wire_text(*depth, *invert)), MapPick::Edit(li)));
                        }
                    }
                    if row.links.len() == 1 { m.choices.push(("SWAP THE SOURCE".into(), MapPick::Swap(row.links[0]))); }
                }
                if row.linked { m.choices.push((if row.links.len() > 1 { "UNPLUG ALL".into() } else { "UNPLUG".into() }, MapPick::Unplug(row.links.clone()))); }
                if row.input {
                    // Another source on a dial stacks on the ones already there.
                    let have = |l: &patch::Link| m.book.patches[tab].links.iter().any(|x| x == l || matches!((x, l), (patch::Link::Mod { source: a, target: b, .. }, patch::Link::Mod { source: c, target: d, .. }) if a == c && b == d));
                    for (label, link) in patch_map::candidates(&app, row, &m.book.patches[tab], &m.ports) {
                        if matches!(link, patch::Link::Mod { .. }) && have(&link) { continue; }
                        m.choices.push((if row.kind == patch_map::Kind::Mod && row.linked { format!("+ {label}") } else { label }, MapPick::Link(link)));
                    }
                    m.choices_title = format!("{} \u{B7} {}{}", app.to_uppercase(), row.label.to_uppercase(), if row.kind == patch_map::Kind::Mod && row.linked { " \u{B7} ADD A SOURCE" } else { "" });
                } else if row.kind == patch_map::Kind::Audio {
                    // An audio output: to the Mixer (or cut from it), or into an effect on this map.
                    let (_, rk) = route_of(&app, &ports, &m.book.patches[tab], w);
                    let this_out = row.port;
                    if rk != 3 { m.choices.push((if rk == 1 { "CUT FROM THE MIXER".into() } else { "SEND TO THE MIXER".into() }, MapPick::Mixer(app.clone(), rk != 1))); }
                    for b in &m.book.patches[tab].boxes {
                        if b.app != app {
                            if let Some(p) = m.ports.get(&b.app).filter(|p| p.audio_in) {
                                // An app with several audio inputs (Warps) offers each one.
                                if p.audio_in_ports.len() > 1 {
                                    for (k, name) in p.audio_in_ports.iter().enumerate() {
                                        m.choices.push((format!("INTO {} {}", b.app.to_uppercase(), name.to_uppercase()), MapPick::Link(patch::Link::Audio { from: app.clone(), to: b.app.clone(), port: k, out: this_out })));
                                    }
                                } else {
                                    m.choices.push((format!("INTO {}", b.app.to_uppercase()), MapPick::Link(patch::Link::Audio { from: app.clone(), to: b.app.clone(), port: 0, out: this_out })));
                                }
                            }
                        }
                    }
                    m.choices_title = if this_out > 0 { format!("{} \u{B7} {} OUT", app.to_uppercase(), row.label.to_uppercase()) } else { format!("{} \u{B7} AUDIO OUT", app.to_uppercase()) };
                } else {
                    // A mod or notes output: send it to any other box that can take it (UNPLUG, when it is patched, is above).
                    let mut others: Vec<String> = m.book.patches[tab].boxes.iter().filter(|b| b.app != app).map(|b| b.app.clone()).collect();
                    others.dedup();
                    for b in others {
                        if row.kind == patch_map::Kind::Mod {
                            if m.ports.get(&b).is_some_and(|p| !p.mod_in.is_empty()) {
                                m.choices.push((format!("TO {}", b.to_uppercase()), MapPick::ModFrom(row.full.clone(), b)));
                            }
                        } else if patch_map::plan(&m.ports, 1, &app, &b).is_ok() {
                            m.choices.push((format!("TO {}", b.to_uppercase()), MapPick::Connect(1, app.clone(), b)));
                        }
                    }
                    m.choices_title = format!("{} \u{B7} {}", app.to_uppercase(), row.label.to_uppercase());
                    if m.choices.is_empty() {
                        m.status = format!("{}: no other box on this map can take it yet. Add one from the + palette.", row.label.trim());
                    }
                }
            }
            MapEvent::RowHold(i) => {
                let Some(app) = m.zoom.clone() else { continue };
                let Some(ports) = m.ports.get(&app).cloned() else { continue };
                let rows = patch_map::zoom_rows(&app, &ports, &m.book.patches[tab]);
                if let Some(row) = rows.get(i) {
                    // Holding a line unlinks what feeds it (or, for an output, what it feeds): every cable on it.
                    if row.links.is_empty() { m.status = format!("{} has nothing plugged in.", row.label.trim()); continue; }
                    let (who, n) = patch_map::row_peer(&m.book.patches[tab], row);
                    let mut ix = row.links.clone();
                    ix.sort_unstable_by(|a, b| b.cmp(a));
                    for l in ix { m.book.patches[tab].unlink(l, apps, w); }
                    m.status = if n > 1 { format!("Unplugged {n} cables from {}.", row.label.trim()) } else { format!("Unplugged {who} from {}.", row.label.trim()) };
                    let _ = m.book.save(tab);
                }
            }
            MapEvent::Choice(c) => {
                if c >= m.choices.len() { continue; }
                let (_, pick) = m.choices.remove(c);
                m.choices.clear();
                m.choices_title.clear();
                m.status.clear();
                match pick {
                    MapPick::Nothing => {}
                    MapPick::MoreDup => queue.push_front(MapEvent::Duplicate),
                    MapPick::MoreRemove => {
                        if let Some(app) = m.zoom.clone() {
                            let n = m.ports.get(&app).map(|p| patch_map::zoom_rows(&app, p, &m.book.patches[tab]).len()).unwrap_or(0);
                            queue.push_front(MapEvent::Row(n));
                        }
                    }
                    MapPick::MoreOpen => queue.push_front(MapEvent::OpenApp),
                    MapPick::Connect(kind, src, dst) => { let plan = connect_plan(&m.ports, kind, &src, &dst); take_plan(m, tab, plan, roles, apps, w); }
                    MapPick::ModFrom(source, dst) => {
                        let targets = m.ports.get(&dst).map(|p| p.mod_in.clone()).unwrap_or_default();
                        m.choices_title = format!("{} \u{25B8} {}: WHICH DIAL?", patch_map::short(&source, "").to_uppercase(), dst.to_uppercase());
                        m.choices = targets.iter().map(|t| (patch_map::short(t, &dst), MapPick::Link(patch_map::mod_link(&source, t)))).collect();
                    }
                    MapPick::NewFrom(kind) => { new_patch_of(m, kind, roles, apps, w); continue; }
                    MapPick::DeleteCard(key) => { delete_card(m, &key, apps, w); continue; }
                    MapPick::DeletePatch => {
                        flush_dirty(m);
                        if let Err(e) = patch_home::remove(&mut m.book, tab, apps, w) { m.status = e; continue; }
                        m.sel = None; m.pinned = false;
                        home_stale(m);
                        if tab < m.views.len() { m.views.remove(tab); }
                        m.view_init = false;
                        m.tab = m.tab.saturating_sub(1).min(m.book.patches.len() - 1);
                        m.zoom = None;
                        continue;
                    }
                    MapPick::Mixer(app, on) => {
                        m.book.patches[tab].set_in_mixer(&app, on, apps, w);
                        m.status = if on { format!("{app} audio goes to the Mixer.") } else { format!("{app} is cut from the Mixer: no sound until it is cabled again.") };
                    }
                    MapPick::Unplug(mut ix) => {
                        ix.sort_unstable_by(|a, b| b.cmp(a));
                        for l in ix { m.book.patches[tab].unlink(l, apps, w); }
                    }
                    MapPick::Depth(li, d) => {
                        let inv = matches!(m.book.patches[tab].links.get(li), Some(patch::Link::Mod { invert: true, .. }));
                        if let Err(e) = m.book.patches[tab].set_mod(li, d, inv, apps, w) { m.status = e; }
                    }
                    MapPick::Invert(li) => {
                        if let Some(patch::Link::Mod { depth, invert, .. }) = m.book.patches[tab].links.get(li).cloned() {
                            if let Err(e) = m.book.patches[tab].set_mod(li, depth, !invert, apps, w) { m.status = e; }
                        }
                    }
                    MapPick::Link(link) => { plug(m, tab, link, roles, apps, w); }
                    MapPick::Edit(li) => { edit_link_menu(m, tab, li); continue; }
                    MapPick::Swap(li) => {
                        // Re-route: the same dial from another source. The new cable is made first, so a failure keeps the old one.
                        let Some(app) = m.zoom.clone() else { continue };
                        let Some(ports) = m.ports.get(&app).cloned() else { continue };
                        let rows = patch_map::zoom_rows(&app, &ports, &m.book.patches[tab]);
                        let Some(row) = rows.iter().find(|r| r.input && r.sub.is_none() && r.links.contains(&li)) else { continue };
                        let have = |l: &patch::Link| m.book.patches[tab].links.iter().any(|x| matches!((x, l), (patch::Link::Mod { source: a, target: b, .. }, patch::Link::Mod { source: c, target: d, .. }) if a == c && b == d));
                        let cands: Vec<(String, MapPick)> = patch_map::candidates(&app, row, &m.book.patches[tab], &m.ports).into_iter().filter(|(_, l)| !have(l)).map(|(label, l)| (label, MapPick::Replace(li, l))).collect();
                        m.choices_title = format!("{} \u{B7} {} \u{B7} SWAP THE SOURCE", app.to_uppercase(), row.label.to_uppercase());
                        m.choices = cands;
                        continue;
                    }
                    MapPick::Replace(old, link) => {
                        let before = m.book.patches[tab].links.len();
                        plug(m, tab, link, roles, apps, w);
                        if m.book.patches[tab].links.len() > before { m.book.patches[tab].unlink(old, apps, w); m.status.clear(); }
                        else if m.status.is_empty() { m.status = "That did not connect, so the old source stays.".into(); }
                    }
                }
                let _ = m.book.save(tab);
            }
        }
    }
    copy_ports(m, roles);
    // The copies of apps that the open patch holds are the ones that exist (built, freed, re-cabled).
    if let Some(h) = host.as_deref_mut() {
        let rep = h.sync(&mut m.book.patches, m.tab, apps, roles, w);
        if !rep.errors.is_empty() { m.status = rep.errors.join(" \u{B7} "); }
        if rep.params_changed { m.dirty = Some(std::time::Instant::now()); }
        if m.zoom.as_ref().is_some_and(|z| !m.book.patches[m.tab].has(z)) { m.zoom = None; }
    }
    if m.dirty.is_some_and(|t| t.elapsed() > std::time::Duration::from_millis(600)) {
        let _ = m.book.save(m.tab);
        m.dirty = None;
    }

    // The screen.
    let tab = m.tab;
    if m.sel.as_ref().is_some_and(|s| !m.book.patches[tab].has(s)) { m.sel = None; m.pinned = false; }
    let patch = &m.book.patches[tab];
    // What the selected box can connect to, on every box.
    let compat = m.sel.as_ref().map(|s| patch_map::compat(&m.ports, patch, s));
    let tabs: Vec<slint::SharedString> = m.book.patches.iter().map(|p| p.name.as_str().into()).collect();
    set_model!(ui, get_map_tabs, set_map_tabs, tabs);
    ui.set_map_tab_sel(tab as i32);
    ui.set_map_auto_route(m.auto_route);
    let view = m.gesture.view;
    // The Patch Guide: ~0.5 ms for a big patch, so twice a second and on a tab change, not every frame.
    if m.guide_at.map_or(true, |(t, at)| t != tab || at.elapsed() > std::time::Duration::from_millis(500)) {
        m.guide = patch_guide::check(&m.book.patches[tab], &roles.manifests);
        m.guide_at = Some((tab, std::time::Instant::now()));
    }
    let patch = &m.book.patches[tab];
    let want: Vec<MapBox> = patch.boxes.iter().enumerate().map(|(bi, b)| {
        let (i, o) = m.ports.get(&b.app).map(patch_map::chips).unwrap_or(([false; 3], [false; 3]));
        let mask = |v: [bool; 3]| (v[0] as i32) | ((v[1] as i32) << 1) | ((v[2] as i32) << 2);
        let (route, route_kind) = m.ports.get(&b.app).map(|p| route_of(&b.app, p, patch, w)).unwrap_or_default();
        let (sx, sy) = view.to_screen(b.x, b.y);
        let c = compat.as_ref().and_then(|c| c.get(bi)).copied().unwrap_or_default();
        let mods = patch.links.iter().filter(|l| matches!(l, patch::Link::Mod { target, .. } if crate::patch::owner_of(target) == b.app)).count() as i32;
        let missing = !m.ports.contains_key(&b.app);
        let (cat_rgb, cat_glyph) = patch_home::category_style(m.cats.get(&b.app).or_else(|| b.copy_of.as_ref().and_then(|c| m.cats.get(c))).map_or("", |c| c.as_str()));
        MapBox { name: b.app.as_str().into(), x: sx, y: sy, sel: m.zoom.as_deref() == Some(b.app.as_str()) || m.sel.as_deref() == Some(b.app.as_str()), hl_in: mask(c.in_ok), hl_out: mask(c.out_ok), dim: missing || (compat.is_some() && !c.is_sel && !c.any()), mods, focus: m.zoom.is_none() && patch.boxes.get(m.fbox).is_some_and(|f| f.app == b.app), ins: mask(i), outs: mask(o), sub: if missing { "MISSING APP".into() } else { m.cats.get(&b.app).cloned().unwrap_or_default().into() }, route: route.into(), route_kind, cat_c: slint::Color::from_rgb_u8((cat_rgb >> 16) as u8, (cat_rgb >> 8) as u8, cat_rgb as u8), glyph: cat_glyph.into(), guide: match patch_guide::worst_for_box(&m.guide, &b.app) { None => 0, Some(patch_guide::Severity::Tip) => 1, Some(patch_guide::Severity::Warn) => 2, Some(patch_guide::Severity::Error) => 3 } }
    }).collect();
    if m.boxes.row_count() != want.len() {
        m.boxes.set_vec(want);
    } else {
        for (i, v) in want.into_iter().enumerate() {
            if m.boxes.row_data(i).as_ref() != Some(&v) { m.boxes.set_row_data(i, v); }
        }
    }
    let cables: Vec<patch_map::CableView> = map_cables(patch, w, m.focus.as_deref()).iter().map(|c| c.on_screen(&view)).collect();
    // What flows along each strand is what really flows through it: audio at its mixer level (a
    // stream whose brightness follows the level), notes as one pulse per note-on that reaches the
    // target, modulation as a stream while its source moves (faster when it moves faster, backwards
    // when the value is negative or the link inverted, brighter with the value). Still signal: a
    // still, dim cable and nothing sent to the panel.
    let now = std::time::Instant::now();
    let dt = m.step_dt.unwrap_or_else(|| now.duration_since(m.pulse_at).as_secs_f32().min(0.2));
    m.pulse_at = now;
    // Each modulation source once per frame: its value and how fast it is moving.
    let mut srcs: std::collections::HashMap<&str, (f32, f32)> = std::collections::HashMap::new();
    for l in &patch.links {
        if let patch::Link::Mod { source, .. } = l {
            if srcs.contains_key(source.as_str()) { continue; }
            let v = w.modbus.source_index(source).map_or(0.0, |i| w.modbus.peek_source(i));
            let last = match m.mod_last.get_mut(source) { Some(x) => std::mem::replace(x, v), None => { m.mod_last.insert(source.clone(), v); v } };
            srcs.insert(source.as_str(), (v, if dt > 0.0 { (v - last).abs() / dt } else { 0.0 }));
        }
    }
    let zs = view.z.clamp(0.6, 1.5);
    let mut want: Vec<MapCable> = Vec::with_capacity(cables.len());
    for c in &cables {
        let len = curve_len(c.ends, c.cy, view.z);
        let fl = m.flows.entry(strand_key(c)).or_default();
        if c.kind == 1 {
            // Notes: one pulse per note-on that reached the target's inbox.
            let strikes = w.notes.instrument_index(&c.to).and_then(|i| w.notes.inbox(i)).map(|b| b.strike_total());
            if let Some(t) = strikes {
                if let Some(prev) = fl.strikes {
                    for _ in 0..t.wrapping_sub(prev).min(3) {
                        if fl.pulses.len() >= 3 { fl.pulses.remove(0); }
                        fl.pulses.push(0.0);
                    }
                }
                fl.strikes = Some(t);
            }
            let step = 260.0 * zs * dt / len;
            for p in fl.pulses.iter_mut() { *p += step; }
            fl.pulses.retain(|p| *p < 1.0);
            let target = if fl.pulses.is_empty() { 0.0 } else { 1.0 };
            fl.glow = if target >= fl.glow { target } else { (fl.glow - dt * 2.5).max(0.0) };
        } else {
            // Audio and modulation: the most active link of the strand sets the stream.
            let mut best: Option<(f32, f32, f32, i32)> = None;
            for &li in &c.links {
                let cand = match patch.links.get(li) {
                    Some(patch::Link::Audio { from, .. }) => {
                        let lvl = rig::mixer_index(&w.mixer, from).and_then(|i| w.mixer.level(i)).map_or(0.0, |a| a.get());
                        if lvl > 0.003 { let g = (lvl * 8.0).clamp(0.35, 1.0); Some((g, 70.0 + 50.0 * g, 1.0, 3 + (g * 2.0).round() as i32)) } else { None }
                    }
                    Some(patch::Link::Mod { source, invert, .. }) => {
                        let (v, rate) = srcs.get(source.as_str()).copied().unwrap_or((0.0, 0.0));
                        let r = (rate * 4.0).clamp(0.0, 3.0);
                        if r > 0.05 { Some((0.4 + 0.6 * v.abs().min(1.0), 40.0 + 40.0 * r, if (v < 0.0) != *invert { -1.0 } else { 1.0 }, 3 + (r > 1.5) as i32)) } else { None }
                    }
                    _ => None,
                };
                if let Some(cd) = cand { if best.map_or(true, |b| cd.0 > b.0) { best = Some(cd); } }
            }
            let target = best.map_or(0.0, |b| b.0);
            if let Some((_, sp, dir, dots)) = best { fl.speed = sp * zs; fl.dir = dir; fl.dots = dots; }
            fl.glow = if target >= fl.glow { target } else { (fl.glow - dt * 2.5).max(0.0) };
            if fl.glow > 0.02 { fl.phase = (fl.phase + fl.dir * fl.speed * dt / len).rem_euclid(1.0); }
        }
        let live = fl.glow > 0.02;
        let pl = |k: usize| fl.pulses.get(k).copied().unwrap_or(-1.0);
        // With a box selected, cables that do not touch it step back.
        let faded = m.sel.as_ref().is_some_and(|s| c.from != *s && c.to != *s);
        let hdx = ((c.ends[2] - c.ends[0]).abs() * 0.5).max(40.0 * view.z);
        want.push(MapCable { path: c.path.as_str().into(), kind: c.kind, label: c.label.as_str().into(), mx: c.mid.0, my: c.mid.1, link: c.link as i32,
            ax: c.ends[0], ay: c.ends[1], bx: c.ends[2], by: c.ends[3], hdx, len, cy1: c.cy[0], cy2: c.cy[1],
            mode: if !live { 0 } else if c.kind == 1 { 2 } else { 1 }, phase: fl.phase, dir: if fl.dir == 0.0 { 1.0 } else { fl.dir }, dots: fl.dots.max(0),
            e1: pl(0), e2: pl(1), e3: pl(2), glow: if live { fl.glow } else { 0.0 }, dim: c.dim, faded,
            handle: c.handle, n: c.bundle_n as i32, hfocus: c.handle && m.wire_focus.as_ref().is_some_and(|p| p.0 == c.from && p.1 == c.to) });
    }
    // Strands that left the map stop being tracked.
    if m.flows.len() > cables.len() + 8 {
        let keep: std::collections::HashSet<u64> = cables.iter().map(strand_key).collect();
        m.flows.retain(|k, _| keep.contains(k));
    }
    // The wire focus (D-pad) and the list stay only while their wire exists.
    if m.wire_focus.as_ref().is_some_and(|p| !cables.iter().any(|c| c.handle && c.from == p.0 && c.to == p.1)) { m.wire_focus = None; }
    match m.wire_menu.clone() {
        Some(wm) => {
            let rows = patch_map::bundle_rows(patch, &cables, &wm.from, &wm.to);
            let handle = cables.iter().find(|c| c.handle && c.from == wm.from && c.to == wm.to);
            match (rows.is_empty(), handle) {
                (false, Some(h)) => {
                    let anchor = (h.mid.0, h.mid.1 + if h.label.is_empty() { 0.0 } else { 19.0 });
                    let (cw, ch) = m.canvas;
                    let (x, y, mw, mh) = patch_map::menu_rect(anchor, rows.len(), cw, ch);
                    let focus = wm.focus.min(rows.len() - 1);
                    ui.set_map_wm_open(true);
                    ui.set_map_wm_title(format!("{} \u{2192} {} \u{B7} {} LINK{}", wm.from.to_uppercase(), wm.to.to_uppercase(), rows.len(), if rows.len() == 1 { "" } else { "S" }).into());
                    let pr: Vec<PickRow> = rows.iter().map(|r| PickRow { text: r.text.as_str().into(), sub: r.sub.as_str().into(), on: false, kind: r.kind }).collect();
                    set_model!(ui, get_map_wm_rows, set_map_wm_rows, pr);
                    ui.set_map_wm_focus(focus as i32);
                    ui.set_map_wm_x(x); ui.set_map_wm_y(y); ui.set_map_wm_w(mw); ui.set_map_wm_h(mh);
                    if let Some(w2) = m.wire_menu.as_mut() { w2.focus = focus; }
                }
                // The last link on the wire went: the wire, and its list, are gone.
                _ => { m.wire_menu = None; ui.set_map_wm_open(false); }
            }
        }
        None => ui.set_map_wm_open(false),
    }
    if m.cable_model.row_count() != want.len() {
        m.cable_model.set_vec(want);
    } else {
        for (i, v) in want.into_iter().enumerate() { if m.cable_model.row_data(i).as_ref() != Some(&v) { m.cable_model.set_row_data(i, v); } }
    }
    if m.cables_key.is_empty() { ui.set_map_cables(m.cable_model.clone().into()); m.cables_key = "set".into(); }
    match m.zoom.clone() {
        Some(app) => {
            let app = app.as_str();
            ui.set_map_zoom_title(app.to_uppercase().into());
            let mut rows = m.ports.get(app).map(|p| patch_map::zoom_rows(app, p, patch)).unwrap_or_default();
            // An audio output with no cable goes to the Mixer (if its channel is open): say so.
            if let Some(p) = m.ports.get(app) {
                let (_, rk) = route_of(app, p, patch, w);
                for r in rows.iter_mut() {
                    if !r.input && r.kind == patch_map::Kind::Audio && !r.linked {
                        match rk { 1 => r.value = "Mixer".into(), 2 => r.value = "not in the Mixer: tap to send it".into(), _ => {} }
                    }
                }
            }
            // An app nobody opened is not built: its page would only list the dials it declares, read-only. Opening
            // its page builds it (once per opening, on the UI thread, as a cable to it would), so its real settings,
            // ranges and sliders are there. (Built-and-empty apps are asked once too, and stay as they are.)
            if !m.load_tried {
                m.load_tried = true;
                if let Some((_, a)) = apps.iter_mut().find(|(n, _)| n == app) {
                    if a.instrument_settings().is_empty() { a.on_enter(); a.on_exit(); }
                }
            }
            // A slider being dragged: nudge the app's own step until its fraction reads where the finger is.
            if let Some(mut c) = m.dslide.take() {
                let mut done = true;
                if let Some((_, a)) = apps.iter_mut().find(|(n, _)| *n == c.app) {
                    if let Some((_, cur, _)) = (if c.own { a.setting_shapes() } else { a.slint_row_shapes() }).get(c.row).map(|sh| sh.parts()).filter(|p| p.0 != 0) {
                        if let Some(steps) = c.ctl.step(cur) {
                            a.adjust_setting(c.setting, steps);
                            done = false;
                        }
                    }
                }
                if !done { m.dslide = Some(c); }
            }
            // The app's settings, each with how to change it, how it is drawn, and the dial port that routes into it.
            let from_app: Option<(Vec<(String, bool)>, Vec<String>, Vec<app::RowShape>, Vec<ParamEdit>)> = apps.iter().find(|(n, _)| n == app).and_then(|(_, a)| {
                let inst = a.instrument_settings();
                if inst.is_empty() { return None; }
                let srows = a.slint_rows();
                let same = srows.iter().filter(|r| !r.2).map(|r| r.0.as_str()).eq(inst.iter().map(|x| x.label.as_str()));
                if same {
                    // The settings are the menu's own rows (groups stay as labels).
                    let mut shapes = a.slint_row_shapes();
                    shapes.resize(srows.len(), app::RowShape::Plain);
                    let mut seen: std::collections::HashMap<String, usize> = Default::default();
                    let mut edits = Vec::with_capacity(srows.len());
                    for (ri, (label, _, group)) in srows.iter().enumerate() {
                        let nth = { let c = seen.entry(label.clone()).or_insert(0); *c += 1; *c - 1 };
                        let setting = if *group { None } else { inst.iter().enumerate().filter(|(_, x)| x.label == *label).nth(nth).map(|(i, _)| i) };
                        edits.push(ParamEdit { label: label.clone(), setting, row: ri, own: false, dial: None });
                    }
                    Some((srows.iter().map(|(l, _, g)| (l.clone(), *g)).collect(), srows.iter().map(|(_, v, _)| v.clone()).collect(), shapes, edits))
                } else {
                    // The instrument's own controls (its menu is something else, e.g. collapsed groups).
                    let mut shapes = a.setting_shapes();
                    shapes.resize(inst.len(), app::RowShape::Plain);
                    let edits = inst.iter().enumerate().map(|(i, x)| ParamEdit { label: x.label.clone(), setting: Some(i), row: i, own: true, dial: None }).collect();
                    Some((inst.iter().map(|x| (x.label.clone(), false)).collect(), inst.iter().map(|x| x.value.clone()).collect(), shapes, edits))
                }
            });
            // An app that has not loaded (nothing to read yet) shows the dials it declares, by name.
            let (plist, pvals, pshapes, pedits) = from_app.unwrap_or_else(|| {
                let pl = patch_map::dial_params(&rows);
                let edits = pl.iter().enumerate().map(|(i, (l, _))| ParamEdit { label: l.clone(), setting: None, row: i, own: false, dial: None }).collect();
                let n = pl.len();
                (pl, vec![String::new(); n], vec![app::RowShape::Plain; n], edits)
            });
            let page = patch_map::page_layout_with(&rows, &plist, m.other_open, m.outs_open);
            let (slots, others) = (page.slots.clone(), page.others);
            m.page_params = pedits.into_iter().enumerate().map(|(i, mut e)| { e.dial = page.param_row.get(i).copied().flatten(); e }).collect();
            m.frow = m.frow.min(slots.len().saturating_sub(1));
            if m.detail.is_empty() || !slots.get(m.frow).is_some_and(|sl| sl.focusable()) {
                if let Some(first) = slots.iter().position(|sl| sl.focusable()) { if !m.detail.is_empty() || m.frow == 0 { m.frow = first; } }
            }
            // The real signal driving each patched dial, once per frame, into a fixed ring (the mini waveform);
            // the level bar is the value now arriving at the input (after depth and stacking).
            let mut live: Vec<(String, f32)> = Vec::new();
            for r in rows.iter().filter(|r| r.input && r.sub.is_none() && r.kind == patch_map::Kind::Mod) {
                let v = w.modbus.index_of(&r.full).and_then(|i| w.modbus.peek(i)).unwrap_or(0.0);
                if r.linked { m.traces.entry(r.full.clone()).or_default().feed(dt, v); }
                live.push((r.full.clone(), v));
            }
            m.traces.retain(|k, _| rows.iter().any(|r| r.linked && r.input && r.sub.is_none() && &r.full == k));
            let mut v: Vec<MapRow> = Vec::with_capacity(slots.len());
            for (vi, sl) in slots.iter().enumerate() {
                let col: i32 = match sl.item {
                    patch_map::PageItem::Head(_) | patch_map::PageItem::Group(_) => 6,
                    patch_map::PageItem::Param(_) => 5,
                    patch_map::PageItem::Other | patch_map::PageItem::OutMore => 3,
                    patch_map::PageItem::Row(i) => if !rows[i].input { 2 } else if sl.h == patch_map::PAGE_IN_H { 0 } else { 1 },
                };
                let mut row = MapRow { kind: 2, input: false, label: "".into(), value: "".into(), linked: false, focus: vi == m.frow, sub: false, col, y: sl.y, h: sl.h, source: "".into(), level: 0.0, wave: "".into(), wstyle: 0, wdim: false, unit: "".into(), shape: 0, frac: 0.0, eff: 0.0, count: 0, text: "".into() };
                match sl.item {
                    patch_map::PageItem::Row(i) => {
                        let r = &rows[i];
                        let (peer, n) = patch_map::row_peer(patch, r);
                        let more = if n > 1 { format!(" +{}", n - 1) } else { String::new() };
                        row.kind = r.kind as i32;
                        row.input = r.input;
                        row.label = r.label.to_uppercase().into();
                        row.linked = r.linked;
                        if r.input {
                            row.source = format!("{peer}{more}").into();
                            row.value = if n > 1 { format!("\u{D7}{n}").into() } else { "".into() };
                            row.level = if r.linked { live.iter().find(|(k, _)| *k == r.full).map_or(0.0, |(_, v)| v.abs().min(1.0)) } else { 0.0 };
                            // The live signal of the line (only the main inputs of the box have room for one).
                            let sig = if col != 0 {
                                None
                            } else if !r.linked {
                                Some(Live::flat("NOTHING PATCHED", true))
                            } else {
                                match r.kind {
                                    patch_map::Kind::Mod => m.traces.get(&r.full).map(|t| {
                                        if m.ports.get(app).is_some_and(|p| p.is_gate_port(&r.full)) {
                                            Live { wave: t.step_path(patch_map::WAVE_W, patch_map::WAVE_H), style: patch_map::WAVE_STEPS, dim: false, unit: "GATE".into(), level: 0.0 }
                                        } else {
                                            let (lo, hi) = t.range();
                                            let unit = if t.len() >= 2 { format!("{} {lo:.2}..{hi:.2}", patch_map::cv_unit(&r.label)) } else { String::new() };
                                            Live { wave: t.path(patch_map::WAVE_W, patch_map::WAVE_H), style: patch_map::WAVE_LINE, dim: false, unit, level: 0.0 }
                                        }
                                    }),
                                    // Audio in: what the app on the wire renders.
                                    patch_map::Kind::Audio => {
                                        // The scope of the very output the cable leaves (`Link::Audio.out`), not the app's main one.
                                        let named = r.links.first().and_then(|&li| match patch.links.get(li) {
                                            Some(patch::Link::Audio { from, out, .. }) if *out > 0 => m.ports.get(from).and_then(|p| p.audio_out.get(*out)).cloned(),
                                            _ => None,
                                        });
                                        Some(match named { Some(n) => m.lanes.audio_named(w, &n, dt, false), None => m.lanes.audio(w, &peer, dt, false) })
                                    }
                                    patch_map::Kind::Notes => Some(m.lanes.notes(w, app, m.ports.get(app).unwrap_or(&Default::default()), true, dt, false)),
                                }
                            };
                            if let Some(g) = sig {
                                if r.kind == patch_map::Kind::Audio { row.level = g.level; }
                                row.wave = g.wave.into(); row.wstyle = g.style; row.wdim = g.dim; row.unit = g.unit.into();
                            }
                        } else {
                            row.value = if r.linked { format!("{peer}{more}") } else { r.value.clone() }.into();
                            // The live signal this port sends: real whether or not a cable takes it (dimmer when none does).
                            let g = match r.kind {
                                patch_map::Kind::Audio if r.port > 0 => m.lanes.audio_named(w, &r.full, dt, false),
                                patch_map::Kind::Audio => m.lanes.audio(w, app, dt, !r.linked && r.value != "Mixer"),
                                patch_map::Kind::Notes if r.port > 0 => m.lanes.notes_named(w, &r.full, dt, false),
                                patch_map::Kind::Mod => { let gate = m.ports.get(app).is_some_and(|p| p.is_gate_port(&r.full)); m.lanes.cv_out(w, r, gate, dt) }
                                patch_map::Kind::Notes => m.lanes.notes(w, app, m.ports.get(app).unwrap_or(&Default::default()), false, dt, !r.linked),
                            };
                            row.level = g.level;
                            row.wave = g.wave.into(); row.wstyle = g.style; row.wdim = g.dim; row.unit = g.unit.into();
                        }
                    }
                    patch_map::PageItem::Other => {
                        row.label = format!("+ OTHER INPUTS ({others})").into();
                        row.value = if m.other_open { "CLOSE \u{25B4}" } else { "OPEN \u{25BE}" }.into();
                    }
                    patch_map::PageItem::OutMore => {
                        row.label = format!("+ MORE OUTPUTS ({})", page.extra_outs).into();
                        row.value = if m.outs_open { "CLOSE \u{25B4}" } else { "OPEN \u{25BE}" }.into();
                    }
                    patch_map::PageItem::Head(k) => { row.label = ["OUTPUTS", "INPUTS", "PARAMETERS"][k as usize % 3].into(); }
                    patch_map::PageItem::Group(g) => { row.label = plist[g].0.to_uppercase().into(); }
                    patch_map::PageItem::Param(pi) => {
                        row.label = plist[pi].0.trim().into();
                        row.text = pvals[pi].as_str().into();
                        let (kind, level, count) = pshapes.get(pi).map_or((0, -1.0, 0), |sh| sh.parts());
                        row.shape = kind; row.frac = level.max(0.0); row.count = count; row.eff = row.frac;
                        row.kind = patch_map::Kind::Mod as i32;
                        match page.param_row[pi] {
                            None => { row.unit = "-".into(); }
                            Some(ri) => {
                                let r = &rows[ri];
                                let (peer, n) = patch_map::row_peer(patch, r);
                                let more = if n > 1 { format!(" +{}", n - 1) } else { String::new() };
                                row.linked = r.linked;
                                if r.linked {
                                    row.source = format!("{peer}{more}").into();
                                    row.value = if n > 1 { format!("\u{D7}{n}").into() } else { "".into() };
                                    // The live value is what arrives at the dial now: the fill follows it, the tick stays where it was set.
                                    let v = live.iter().find(|(k, _)| *k == r.full).map_or(0.0, |(_, v)| *v);
                                    if kind == 1 { row.eff = m.ports.get(app).map_or((row.frac + v).clamp(0.0, 1.0), |p| p.effective(&r.full, row.frac, v)); }
                                    row.level = v.abs().min(1.0);
                                    if let Some(t) = m.traces.get(&r.full) { row.wave = t.path(patch_map::WAVE_W, patch_map::WAVE_H).into(); row.wstyle = patch_map::WAVE_LINE; }
                                }
                            }
                        }
                    }
                }
                v.push(row);
            }
            // How tall the page is (set before the focus, so the focused line can be brought into view).
            ui.set_map_zoom_content_l(page.total);
            if let Some(sl) = slots.get(m.frow) { ui.set_map_zoom_focus_y(sl.y); ui.set_map_zoom_focus_h(sl.h); ui.set_map_zoom_focus_col(0); }
            m.detail = slots;
            set_model!(ui, get_map_zoom_rows, set_map_zoom_rows, v);
            // The box's first setting (its engine, mode ...) in the header, read from the app itself.
            let head = apps.iter().find(|(n, _)| n == app).and_then(|(_, a)| a.instrument_settings().into_iter().next()).map(|s| format!("{} \u{B7} {}", s.label.to_uppercase(), s.value.to_uppercase())).unwrap_or_default();
            ui.set_map_zoom_sub(head.into());
            let mini: Vec<MapMini> = patch_map::minimap(patch, app, 100.0, 42.0).iter().map(|b| MapMini { x: b.x, y: b.y, w: b.w, h: b.h, on: b.on }).collect();
            set_model!(ui, get_map_zoom_mini, set_map_zoom_mini, mini);
        }
        None => { ui.set_map_zoom_title("".into()); m.detail.clear(); m.traces.clear(); m.lanes.clear(); }
    }
    m.rows_key.clear();
    ui.set_map_zoom_focus(m.frow as i32);
    ui.set_map_selecting(m.sel.is_some());
    // The Add palette.
    match &m.palette {
        Some(p) => {
            let hide_refs: Vec<&str> = hide.iter().map(|x| x.as_str()).collect();
            let (cats, rows) = pal_rows(m, tab, &hide_refs);
            ui.set_map_palette_open(true);
            let chips: Vec<slint::SharedString> = cats.iter().map(|c| c.as_str().into()).collect();
            set_model!(ui, get_map_palette_cats, set_map_palette_cats, chips);
            ui.set_map_palette_cat(p.cat.min(cats.len() - 1) as i32);
            let pr: Vec<PickRow> = rows.iter().map(|r| PickRow { text: r.label.as_str().into(), sub: r.cat.as_str().into(), on: matches!(r.add, patch_map::Add::NewPatch), kind: -1 }).collect();
            set_model!(ui, get_map_palette_rows, set_map_palette_rows, pr);
            ui.set_map_palette_focus(p.focus.min(rows.len().saturating_sub(1)) as i32);
        }
        None => ui.set_map_palette_open(false),
    }
    // The bus list.
    let (mut f2, mut f3) = ("ADD".to_string(), "BUS".to_string());
    match &m.bus {
        Some(b) => {
            ui.set_map_bus_open(true);
            ui.set_map_bus_wired(b.wired);
            let srcs = patch_map::bus_sources(&m.ports, patch);
            let tgts = patch_map::bus_targets(&m.ports, patch);
            let wires = patch_map::wires(patch);
            let sr: Vec<PickRow> = srcs.iter().map(|s| PickRow { text: s.label.as_str().into(), sub: "".into(), on: b.src.contains(&s.name), kind: 2 }).collect();
            let tr: Vec<PickRow> = tgts.iter().map(|t| PickRow { text: t.label.as_str().into(), sub: if t.stack > 0 { format!("\u{D7}{}", t.stack).into() } else { "".into() }, on: b.tgt.contains(&t.name), kind: 2 }).collect();
            let wr: Vec<PickRow> = wires.iter().map(|x| PickRow { text: x.label.as_str().into(), sub: patch_map::wire_text(x.depth, x.invert).into(), on: x.invert, kind: 2 }).collect();
            let (ns, nt) = (b.src.len(), b.tgt.len());
            ui.set_map_bus_title(if b.wired { format!("MOD BUS \u{B7} {} WIRED", wires.len()) } else { format!("MOD BUS \u{B7} TICK SOURCES AND DIALS \u{B7} {ns} \u{D7} {nt}") }.into());
            set_model!(ui, get_map_bus_src, set_map_bus_src, sr);
            set_model!(ui, get_map_bus_tgt, set_map_bus_tgt, tr);
            set_model!(ui, get_map_bus_wires, set_map_bus_wires, wr);
            ui.set_map_bus_col(b.col as i32);
            ui.set_map_bus_src_focus(b.sf as i32);
            ui.set_map_bus_tgt_focus(b.tf as i32);
            ui.set_map_bus_wire_focus(b.wf as i32);
            if b.wired { f2 = "WIRE".into(); f3 = "\u{2014}".into(); }
            else { f2 = if ns > 0 && nt > 0 { format!("CONNECT {ns}\u{D7}{nt}") } else { "CONNECT".into() }; f3 = "WIRED".into(); }
        }
        None => ui.set_map_bus_open(false),
    }
    if m.palette.is_some() { f2 = "\u{2014}".into(); f3 = "\u{2014}".into(); }
    else if m.zoom.is_some() && m.bus.is_none() { f2 = "MORE".into(); f3 = "LINK".into(); }
    if m.home.is_some() { f2 = "NEW".into(); f3 = "FILTER".into(); }
    ui.set_map_f1(if (m.zoom.is_some() && m.palette.is_none() && m.bus.is_none()) || m.home.is_some() { "MAP" } else { "BACK" }.into());
    ui.set_map_f2(f2.as_str().into());
    ui.set_map_f3(f3.as_str().into());
    publish_home(ui, m, apps);
    // A menu with a title and no rows is a dead end: say why in the status line instead of drawing an empty list.
    if m.choices.is_empty() && !m.choices_title.is_empty() {
        if m.status.is_empty() { m.status = format!("{}: nothing to choose here.", m.choices_title.to_lowercase()); }
        m.choices_title.clear();
    }
    ui.set_map_choices_title(m.choices_title.as_str().into());
    let labels: Vec<slint::SharedString> = m.choices.iter().map(|(l, _)| l.as_str().into()).collect();
    set_model!(ui, get_map_choices, set_map_choices, labels);
    ui.set_map_status(m.status.as_str().into());
    {
        let mut rows: Vec<GuideRow> = m.guide.iter().map(|f| GuideRow { text: f.message.as_str().into(), level: match f.severity { patch_guide::Severity::Tip => 1, patch_guide::Severity::Warn => 2, patch_guide::Severity::Error => 3 } }).collect();
        // The worst first, so the top of the list is what to fix first.
        rows.sort_by_key(|r| std::cmp::Reverse(r.level));
        set_model!(ui, get_map_guide_rows, set_map_guide_rows, rows);
    }
    ui.set_map_guide({
        let worst = m.guide.iter().max_by_key(|f| f.severity);
        match worst { None => String::new().into(), Some(f) => format!("{} \u{B7} {}", if m.guide.len() == 1 { "1 THING TO CHECK (TAP)".to_string() } else { format!("{} THINGS TO CHECK (TAP)", m.guide.len()) }, f.message).into() }
    });
    ui.set_map_guide_level(m.guide.iter().map(|f| match f.severity { patch_guide::Severity::Tip => 1, patch_guide::Severity::Warn => 2, patch_guide::Severity::Error => 3 }).max().unwrap_or(0));
    ui.set_map_zoom(view.z);
    ui.set_map_preview(m.preview.as_ref().map(|p| p.0.as_str()).unwrap_or("").into());
    ui.set_map_preview_kind(m.preview.as_ref().map(|p| p.1).unwrap_or(0));
    ui.set_map_choice_focus(if m.choices.is_empty() { -1 } else { m.fchoice.min(m.choices.len() - 1) as i32 });
    ui.set_hint_text(if m.home.is_some() && m.choices.is_empty() { "ARROWS CARD \u{B7} SELECT OPEN \u{B7} L1+SELECT DELETE \u{B7} BACK MAP" }
        else if m.wire_menu.is_some() { "\u{2191}\u{2193} LINK \u{B7} SELECT UNPLUG IT \u{B7} BACK CLOSE" }
        else if m.wire_focus.is_some() && m.choices.is_empty() { "ARROWS WIRE \u{B7} SELECT OPEN ITS LINKS \u{B7} BACK BOXES" }
        else if !m.choices.is_empty() { "\u{2191}\u{2193} CHOOSE \u{B7} SELECT PICK \u{B7} \u{25C0} CANCEL" }
        else if m.palette.is_some() { "\u{2191}\u{2193} APP \u{B7} \u{25C0}\u{25B6} CATEGORY \u{B7} SELECT ADD \u{B7} HOME BACK" }
        else if m.bus.as_ref().is_some_and(|b| b.wired) { "\u{2191}\u{2193} CABLE \u{B7} \u{25C0}\u{25B6} DEPTH \u{B7} SELECT INVERT \u{B7} L1+SELECT REMOVE \u{B7} HOME BACK" }
        else if m.bus.is_some() { "\u{2191}\u{2193} MOVE \u{B7} \u{25C0}\u{25B6} OTHER LIST \u{B7} SELECT TICK \u{B7} L1+SELECT CLEAR \u{B7} HOME BACK" }
        else if m.pinned && m.zoom.is_none() { "ARROWS MOVE \u{B7} SELECT CONNECT HERE \u{B7} L1+SELECT LET GO \u{B7} EDGE: NEXT PATCH" }
        else if m.zoom.is_some() { "\u{25B2}\u{25BC} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} SELECT ROUTE \u{B7} L1+SELECT UNPLUG \u{B7} BACK MAP" }
        else if !cables.is_empty() { "ARROWS MOVE \u{B7} SELECT PORTS \u{B7} BACK WIRES \u{B7} L1 R1 ZOOM \u{B7} EDGE: NEXT PATCH" }
        else { "ARROWS MOVE \u{B7} SELECT PORTS \u{B7} L1 R1 ZOOM \u{B7} STICK CLICK FIT \u{B7} EDGE: NEXT PATCH" }.into());
}

/// Connects the Patch map's panel to a `MapUi`: every touch, drag, wheel and button becomes an event.
pub(crate) fn wire_map(ui: &LiveHomeScreen, mapui: &Rc<RefCell<MapUi>>) {
    { let m = Rc::clone(mapui); ui.on_kb_tapped(move |i| m.borrow_mut().pending.push(MapEvent::Kb(i.max(0) as usize))); }
    let m = Rc::clone(mapui); ui.on_map_tab_picked(move |i| m.borrow_mut().pending.push(MapEvent::Tab(i.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_palette_cat_picked(move |i| m.borrow_mut().pending.push(MapEvent::PalCat(i.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_palette_picked(move |i| m.borrow_mut().pending.push(MapEvent::PalPick(i.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_palette_cancel(move || m.borrow_mut().pending.push(MapEvent::Close));
    let m = Rc::clone(mapui); ui.on_map_bus_src_tapped(move |i| m.borrow_mut().pending.push(MapEvent::BusSrc(i.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_bus_tgt_tapped(move |i| m.borrow_mut().pending.push(MapEvent::BusTgt(i.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_bus_wire_tapped(move |i| m.borrow_mut().pending.push(MapEvent::BusWire(i.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_bus_wire_depth(move |i, d| m.borrow_mut().pending.push(MapEvent::BusDepth(i.max(0) as usize, d.signum())));
    let m = Rc::clone(mapui); ui.on_map_bus_wire_invert(move |i| m.borrow_mut().pending.push(MapEvent::BusInvert(i.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_bus_wire_remove(move |i| m.borrow_mut().pending.push(MapEvent::BusRemove(i.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_bus_cancel(move || m.borrow_mut().pending.push(MapEvent::Close));
    let m = Rc::clone(mapui); ui.on_map_rename(move || m.borrow_mut().pending.push(MapEvent::Rename));
    let m = Rc::clone(mapui); ui.on_map_delete_patch(move || m.borrow_mut().pending.push(MapEvent::DeletePatch));
    let m = Rc::clone(mapui); ui.on_map_pointer(move |k, x, y| m.borrow_mut().pending.push(MapEvent::Ptr(k, x, y)));
    let m = Rc::clone(mapui); ui.on_map_wheel(move |x, y, d| m.borrow_mut().pending.push(MapEvent::Wheel(x, y, d)));
    let m = Rc::clone(mapui); ui.on_map_pinch_start(move || m.borrow_mut().pending.push(MapEvent::PinchStart));
    let m = Rc::clone(mapui); ui.on_map_pinch(move |x, y, sc| m.borrow_mut().pending.push(MapEvent::Pinch(x, y, sc)));
    let m = Rc::clone(mapui); ui.on_map_zoom_step(move |d| m.borrow_mut().pending.push(MapEvent::ZoomStep(d)));
    let m = Rc::clone(mapui); ui.on_map_zoom_fit(move || m.borrow_mut().pending.push(MapEvent::Fit));
    let m = Rc::clone(mapui); ui.on_map_resized(move |w, h| m.borrow_mut().canvas = (w, h));
    let m = Rc::clone(mapui); ui.on_map_zoom_back(move || m.borrow_mut().pending.push(MapEvent::Back));
    let m = Rc::clone(mapui); ui.on_map_open_app(move || m.borrow_mut().pending.push(MapEvent::OpenApp));
    let m = Rc::clone(mapui); ui.on_map_row_tapped(move |i| m.borrow_mut().pending.push(MapEvent::DRow(i.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_row_held(move |i| m.borrow_mut().pending.push(MapEvent::DHold(i.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_row_picked(move |i| m.borrow_mut().pending.push(MapEvent::DSelect(i.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_row_slid(move |i, f| m.borrow_mut().pending.push(MapEvent::DSlide(i.max(0) as usize, f)));
    let m = Rc::clone(mapui); ui.on_map_choice_picked(move |i| m.borrow_mut().pending.push(MapEvent::Choice(i.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_choices_cancel(move || m.borrow_mut().pending.push(MapEvent::Cancel));
    let m = Rc::clone(mapui); ui.on_map_wire_delete(move |i| m.borrow_mut().pending.push(MapEvent::WireDelete(i.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_wire_row_focus(move |i| m.borrow_mut().pending.push(MapEvent::WireRow(i.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_wire_close(move || m.borrow_mut().pending.push(MapEvent::WireClose));
    let m = Rc::clone(mapui); ui.on_map_new_patch(move || m.borrow_mut().pending.push(MapEvent::NewPatch));
    let m = Rc::clone(mapui); ui.on_map_new_held(move || m.borrow_mut().pending.push(MapEvent::NewHeld));
    let m = Rc::clone(mapui); ui.on_map_all_show(move || m.borrow_mut().pending.push(MapEvent::AllShow));
    let m = Rc::clone(mapui); ui.on_map_all_close(move || m.borrow_mut().pending.push(MapEvent::AllClose));
    let m = Rc::clone(mapui); ui.on_map_all_tapped(move |i| m.borrow_mut().pending.push(MapEvent::AllTap(i.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_all_act(move |k| m.borrow_mut().pending.push(MapEvent::AllAct(k.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_all_chip_picked(move |i| m.borrow_mut().pending.push(MapEvent::AllChip(i.max(0) as usize)));
    let m = Rc::clone(mapui); ui.on_map_auto_route_toggle(move || m.borrow_mut().pending.push(MapEvent::AutoRoute));
    let m = Rc::clone(mapui); ui.on_map_all_sort_next(move || m.borrow_mut().pending.push(MapEvent::AllSort));
}

impl Play {
    pub(crate) fn new(manifests: Vec<manifest::AppManifest>) -> Self {
        Self { view: PlayView::Off, roles: rig::Roles::new(manifests), in_rig: false }
    }
}



// ---------------------------------------------------------------------------------------------------------------------
// NEW PATCH and ALL PATCHES (the model is `patch_home`; this is the shell: the events, the apps, the screen).
// ---------------------------------------------------------------------------------------------------------------------

/// Cards per row on the ALL PATCHES screen (the D-pad steps by this many for up / down).
pub(crate) const HOME_COLS: usize = 3;

/// The ALL PATCHES screen: what is filtered and sorted, the cards, and what was last sent to the panel.
pub(crate) struct HomeUi {
    pub(crate) home: patch_home::Home,
    pub(crate) cards: Vec<patch_home::Card>,
    /// When the cards were last built from the book and the running apps (None: build them next frame).
    pub(crate) at: Option<std::time::Instant>,
    /// What the panel shows now (filter, sort, selection, card version): sent again only when it changes.
    sig: String,
    version: u32,
}

/// Writes a patch changed a moment ago (a box moved) before anything changes which patch is open.
pub(crate) fn flush_dirty(m: &mut MapUi) {
    if m.dirty.take().is_some() {
        let t = m.tab;
        let _ = m.book.save(t);
    }
}

/// The cards are built again next frame.
pub(crate) fn home_stale(m: &mut MapUi) {
    if let Some(h) = m.home.as_mut() { h.at = None; }
}

/// Shows patch `i`: the tab row follows, every overlay of the old tab lets go.
pub(crate) fn goto_tab(m: &mut MapUi, i: usize) {
    flush_dirty(m);
    m.tab = i;
    m.wire_menu = None; m.wire_focus = None; m.zoom = None; m.sel = None; m.pinned = false;
    m.choices.clear(); m.choices_title.clear(); m.status.clear();
    home_stale(m);
}

/// Starts a patch (empty, a copy of one, or a factory patch), writes it, makes it real on the buses, opens it in a new tab
/// and focuses that tab. The ALL PATCHES screen, if it was up, goes away to show it.
pub(crate) fn new_patch_of(m: &mut MapUi, kind: patch_home::NewKind, roles: &mut rig::Roles, apps: &mut Vec<(String, Box<dyn app::App>)>, w: &rig::Wiring) {
    flush_dirty(m);
    match patch_home::create(&mut m.book, kind, &roles.manifests, &patch::saves_dir()) {
        Ok(i) => {
            let problems = m.book.patches[i].apply(apps, roles, w);
            goto_tab(m, i);
            m.home = None;
            m.palette = None;
            let p = &m.book.patches[i];
            m.status = if !problems.is_empty() { problems.join(" \u{B7} ") }
                else if p.boxes.is_empty() { format!("{} started. Press ADD to put apps on it.", p.name) }
                else { format!("{} started: {} apps, {} cables.", p.name, p.boxes.len(), p.links.len()) };
        }
        Err(e) => m.status = e,
    }
}

/// The sheet of ways to start a patch (an empty one, a copy of the one on tab `at`, each factory patch).
pub(crate) fn new_menu(m: &mut MapUi, at: usize) {
    m.choices_title = "START A NEW PATCH FROM".into();
    m.choices = patch_home::new_kinds(&m.book, at).into_iter().map(|(l, k)| (l, MapPick::NewFrom(k))).collect();
}

/// The cards of every patch: the ones on the card in tab order, then the factory patches that are not on it.
pub(crate) fn home_cards(m: &MapUi, apps: &[(String, Box<dyn app::App>)]) -> Vec<patch_home::Card> {
    patch_home::cards(&m.book, m.tab, &m.cats, &|name| apps.iter().any(|(n, a)| n == name && a.running() == Some(true)))
}

/// Opens the ALL PATCHES screen with the open patch's card chosen.
pub(crate) fn home_open(m: &mut MapUi, apps: &[(String, Box<dyn app::App>)]) {
    flush_dirty(m);
    let cards = home_cards(m, apps);
    let mut home = m.home.take().map(|h| h.home).unwrap_or_default();
    home.selected = m.book.patches.get(m.tab).map(|p| format!("p{}", p.uid));
    m.home = Some(HomeUi { home, cards, at: Some(std::time::Instant::now()), sig: String::new(), version: 0 });
    m.zoom = None; m.palette = None; m.bus = None; m.wire_menu = None; m.sel = None; m.pinned = false;
    m.status.clear();
}

/// Show the card `key`: its tab, or a factory patch that is not on the card yet (written to the card, then shown).
pub(crate) fn open_card(m: &mut MapUi, key: &str, roles: &mut rig::Roles, apps: &mut Vec<(String, Box<dyn app::App>)>, w: &rig::Wiring) {
    if let Some(i) = m.book.patches.iter().position(|p| format!("p{}", p.uid) == key) {
        goto_tab(m, i);
        m.home = None;
    } else if let Some(id) = key.strip_prefix("f:").and_then(|id| patch_home::factory().iter().find(|f| f.id == id)).map(|f| f.id) {
        new_patch_of(m, patch_home::NewKind::Factory(id), roles, apps, w);
    }
}

/// DELETE on a card: ask first (a patch's file is gone for good).
pub(crate) fn delete_ask(m: &mut MapUi, c: &patch_home::Card) {
    if c.shelf {
        m.status = format!("{} is on the factory shelf, not on the card: nothing to delete.", c.name);
        return;
    }
    m.choices_title = format!("DELETE {}?", c.name.to_uppercase());
    m.choices = vec![(format!("DELETE {} FOR GOOD", c.name.to_uppercase()), MapPick::DeleteCard(c.key.clone())), ("KEEP IT".into(), MapPick::Nothing)];
}

/// The yes of the question above: the patch's own cables are let go, its file removed, the tabs follow.
pub(crate) fn delete_card(m: &mut MapUi, key: &str, apps: &mut Vec<(String, Box<dyn app::App>)>, w: &rig::Wiring) {
    flush_dirty(m);
    let Some(i) = m.book.patches.iter().position(|p| format!("p{}", p.uid) == key) else { return };
    let name = m.book.patches[i].name.clone();
    if let Err(e) = patch_home::remove(&mut m.book, i, apps, w) { m.status = e; return; }
    if i < m.views.len() { m.views.remove(i); }
    m.view_init = false;
    m.tab = (if i < m.tab { m.tab - 1 } else if i == m.tab { i.saturating_sub(1) } else { m.tab }).min(m.book.patches.len() - 1);
    m.sel = None; m.pinned = false; m.zoom = None;
    m.status = format!("{name} deleted.");
    home_stale(m);
}

/// A card as the panel draws it: from the real boxes and cables of the patch.
fn home_card(c: &patch_home::Card, sel: bool, now: u64) -> HomeCard {
    let rgb = |v: u32| slint::Color::from_rgb_u8((v >> 16) as u8, (v >> 8) as u8, v as u8);
    let rects: Vec<ThumbRect> = c.thumb.boxes.iter().map(|b| ThumbRect { x: b.x, y: b.y, w: b.w, h: b.h, c: rgb(b.rgb) }).collect();
    let paths: Vec<ThumbPath> = c.thumb.cables.iter().map(|(k, d)| ThumbPath { d: d.as_str().into(), kind: *k as i32 }).collect();
    let dots: Vec<HomeDot> = c.kinds.iter().take(4).map(|(_, v, g, _)| HomeDot { c: rgb(*v), g: (*g).into() }).collect();
    HomeCard {
        name: c.name.as_str().into(), counts: c.counts().into(), badge: c.badge().into(),
        ago: if c.shelf { "".into() } else { c.modified.map_or("UNSAVED".to_string(), |t| patch_home::ago(now, t)).into() },
        sel, open: c.open, running: c.running, shelf: c.shelf,
        rects: Rc::new(slint::VecModel::from(rects)).into(), paths: Rc::new(slint::VecModel::from(paths)).into(), dots: Rc::new(slint::VecModel::from(dots)).into(),
    }
}

/// The ALL PATCHES screen's side of the panel: the cards in the shown order, the chips, the count line.
pub(crate) fn publish_home(ui: &LiveHomeScreen, m: &mut MapUi, apps: &[(String, Box<dyn app::App>)]) {
    if m.home.is_none() {
        if ui.get_map_all_open() { ui.set_map_all_open(false); }
        return;
    }
    // The cards are rebuilt about once a second (their pictures cost a little), and at once after anything changed.
    if m.home.as_ref().is_some_and(|h| h.at.map_or(true, |t| t.elapsed() > std::time::Duration::from_millis(900))) {
        let cards = home_cards(m, apps);
        if let Some(h) = m.home.as_mut() { h.cards = cards; h.at = Some(std::time::Instant::now()); h.version = h.version.wrapping_add(1); }
    }
    let Some(h) = m.home.as_mut() else { return };
    let sel = h.home.selected_index(&h.cards);
    // Keep the choice where it is shown (a filter may have hidden the chosen card).
    if let Some(i) = sel { h.home.select(&h.cards, i); }
    let sig = format!("{:?}{:?}{:?}{}", h.home.filter, h.home.sort, h.home.selected, h.version);
    ui.set_map_all_open(true);
    if sig != h.sig {
        h.sig = sig;
        let view = h.home.view(&h.cards);
        let now = patch_home::now_secs();
        let cards: Vec<HomeCard> = view.iter().map(|&i| home_card(&h.cards[i], sel == Some(i), now)).collect();
        set_model!(ui, get_map_all_cards, set_map_all_cards, cards);
        ui.set_map_all_focus(sel.and_then(|s| view.iter().position(|&i| i == s)).map_or(-1, |p| p as i32));
        let chips: Vec<slint::SharedString> = patch_home::FILTERS.iter().map(|f| format!("{} {}", f.name(), h.cards.iter().filter(|c| f.keeps(c)).count()).into()).collect();
        set_model!(ui, get_map_all_chips, set_map_all_chips, chips);
        ui.set_map_all_chip(patch_home::FILTERS.iter().position(|f| *f == h.home.filter).unwrap_or(0) as i32);
        ui.set_map_all_sort(h.home.sort.name().into());
        let (open, shelf) = (h.cards.iter().filter(|c| !c.shelf).count(), h.cards.iter().filter(|c| c.shelf).count());
        ui.set_map_all_count(format!("SHOWING {} \u{B7} {open} OPEN \u{B7} {shelf} ON THE FACTORY SHELF \u{B7} TAP A CARD, TAP AGAIN TO OPEN", h.home.count_text(&h.cards)).into());
    }
}
