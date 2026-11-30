//! The shared pieces an app needs to live on the wide canvas (`ui_kit::pan`): a list of widgets in canvas
//! coordinates, the painting of that list, a touch that lands on the same list, and the pan bookkeeping every wide
//! app repeats (the latched view offset, the finger on a slider with fine adjust, the loupe, the panel the app wants
//! in view, the D-pad hop, the pan settings rows). Dexed has its own copy of the idea; the apps after it use this one.
//!
//! An app builds `Vec<Wd<A>>` from what it knows each time it paints or is touched (cheap: a few hundred
//! rectangles), `paint`s the window of it at the view offset, and routes a finger through `pointer_at`, which hands
//! back what the finger did (`Out`). What a widget means is the app's own action type `A`. Plain flat tiles on black,
//! one accent, Barlow 14 px and up, every touch target 48 px or more (`audit` checks it).

use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::fine::{self, Fine};
use crate::ui_kit::pan::{PanSettings, WideSpec, PAN_ROWS};
use crate::ui_kit::{self, text as draw_text, Face};

pub const W: i32 = 800;
pub const H: i32 = 432;
/// The first row of a panel's content band (below the fixed header) and the last pixel row of it (the shell's
/// slider strip starts at 380).
pub const TOP: i32 = 52;
pub const BOTTOM: i32 = 372;
pub const ROW: i32 = 48;
pub const PANEL_W: i32 = 704;
pub const GAP: i32 = 16;
pub const MARGIN: i32 = 48;
/// A row of sliders on a panel: 48 px high, 2 px between rows (six rows fit under a 20 px caption row).
pub const PITCH: i32 = 50;

pub const BG: u32 = ui_kit::BG;
pub const TILE: u32 = ui_kit::TILE;
pub const LINE: u32 = ui_kit::LINE2;
pub const INK: u32 = ui_kit::INK;
pub const DIM: u32 = ui_kit::DIM;
pub const WHITE: u32 = 0xFFFFFF;
/// The design highlight of the wide canvas (what every app was drawn with before the owner chose a colour).
pub const NATIVE_ACCENT: u32 = 0xCC2C00;
static KIT_ACCENT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(NATIVE_ACCENT);
/// Set by the shell every frame for the app on screen (`theme::accent_for(name, NATIVE_ACCENT)`); apps and the shared
/// pieces (slider bar, platter tile, fine-adjust loupe) all paint with it. Nothing set: the design colour.
pub fn set_accent(rgb: u32) { KIT_ACCENT.store(rgb & 0xFFFFFF, std::sync::atomic::Ordering::Relaxed); }
pub fn accent() -> u32 { KIT_ACCENT.load(std::sync::atomic::Ordering::Relaxed) }
/// The dark fill of a slider and of the selected thing: the design colour exactly at default, else the highlight darkened.
pub fn fill() -> u32 { fill_for(accent()) }
pub fn fill_for(a: u32) -> u32 {
    if a == NATIVE_ACCENT { return 0x501B0D; }
    let s = |v: u32| ((v as f32) * 0.40) as u32;
    (s((a >> 16) & 0xFF) << 16) | (s((a >> 8) & 0xFF) << 8) | s(a & 0xFF)
}
/// The dark red of a slider's fill and of the selected thing.

/// The canvas x where panel `p` starts (all panels are `PANEL_W` wide with a `GAP`).
pub fn panel_x(p: usize) -> i32 {
    p as i32 * (PANEL_W + GAP)
}

/// The panel nearest to a window whose left edge is at canvas x `view_x`.
pub fn panel_at(view_x: f32, count: usize) -> usize {
    (((view_x + MARGIN as f32) / (PANEL_W + GAP) as f32).round().max(0.0) as usize).min(count.saturating_sub(1))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x as f32 && x < (self.x + self.w) as f32 && y >= self.y as f32 && y < (self.y + self.h) as f32
    }
    pub fn center(&self) -> (f32, f32) {
        (self.x as f32 + self.w as f32 / 2.0, self.y as f32 + self.h as f32 / 2.0)
    }
    pub fn shifted(&self, dx: i32) -> Rect {
        Rect::new(self.x + dx, self.y, self.w, self.h)
    }
    pub fn overlaps(&self, o: &Rect) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Plain,
    Accent,
    Quiet,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    /// A flat tile with a label (centred, or left with `left`) and an optional right-hand value.
    Btn { label: String, right: String, on: bool, tone: Tone, left: bool },
    /// A horizontal slider: `frac` 0..1 is the fill, `steps` the number of positions of a stepped control (0 for a
    /// continuous one), `cur` the position now, `fine` true when a finger should get fine adjust (`steps` is then the
    /// resolution), `badge` 1 or 2 when a hero dial sits on it.
    Slider { id: usize, label: String, value: String, frac: f32, steps: i32, cur: i32, badge: u8 },
    /// Text: `big` is the 24 px face, otherwise 14 px lines cut at word breaks.
    Text { s: String, tone: Tone, big: bool },
    /// What the app paints itself (a graph, a meter, a keyboard). With `touch` a finger on it is reported as
    /// `Out::Touch` with the finger's place inside it, 0..1.
    Custom { id: usize, touch: bool },
}

#[derive(Clone, PartialEq, Debug)]
pub struct Wd<A> {
    pub r: Rect,
    pub kind: Kind,
    pub act: Option<A>,
    /// In window pixels (the header), not canvas pixels: the pan does not move it.
    pub fixed: bool,
}

/// The widgets of one frame, built with a few helpers.
pub struct Build<A> {
    pub ws: Vec<Wd<A>>,
}

impl<A: Copy + PartialEq> Build<A> {
    pub fn new() -> Build<A> {
        Build { ws: Vec::new() }
    }
    pub fn push(&mut self, r: Rect, kind: Kind, act: Option<A>) {
        self.ws.push(Wd { r, kind, act, fixed: false });
    }
    pub fn fixed(&mut self, r: Rect, kind: Kind, act: Option<A>) {
        self.ws.push(Wd { r, kind, act, fixed: true });
    }
    pub fn btn(&mut self, r: Rect, label: &str, act: A, on: bool, tone: Tone) {
        self.push(r, Kind::Btn { label: label.to_string(), right: String::new(), on, tone, left: false }, Some(act));
    }
    pub fn fixed_btn(&mut self, r: Rect, label: &str, act: A, on: bool, tone: Tone) {
        self.fixed(r, Kind::Btn { label: label.to_string(), right: String::new(), on, tone, left: false }, Some(act));
    }
    #[allow(clippy::too_many_arguments)]
    pub fn slider(&mut self, r: Rect, id: usize, label: &str, value: &str, frac: f32, steps: i32, cur: i32, badge: u8) {
        self.push(r, Kind::Slider { id, label: label.to_string(), value: value.to_string(), frac, steps, cur, badge }, None);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn fixed_slider(&mut self, r: Rect, id: usize, label: &str, value: &str, frac: f32, steps: i32, cur: i32, badge: u8) {
        self.fixed(r, Kind::Slider { id, label: label.to_string(), value: value.to_string(), frac, steps, cur, badge }, None);
    }
    pub fn text(&mut self, r: Rect, s: &str, tone: Tone, big: bool) {
        self.push(r, Kind::Text { s: s.to_string(), tone, big }, None);
    }
    pub fn fixed_text(&mut self, r: Rect, s: &str, tone: Tone, big: bool) {
        self.fixed(r, Kind::Text { s: s.to_string(), tone, big }, None);
    }
    pub fn custom(&mut self, r: Rect, id: usize, touch: bool) {
        self.push(r, Kind::Custom { id, touch }, None);
    }
}

impl<A: Copy + PartialEq> Default for Build<A> {
    fn default() -> Self {
        Build::new()
    }
}

/// A cell of a panel's grid: `cols` columns across the panel, row `row` (rows are `PITCH` apart, starting at `top`).
pub fn cell(panel: usize, col: usize, cols: usize, row: usize, top: i32) -> Rect {
    let gap = 8;
    let cw = (PANEL_W - gap * (cols as i32 - 1)) / cols as i32;
    Rect::new(panel_x(panel) + col as i32 * (cw + gap), top + row as i32 * PITCH, cw, ROW)
}

/// A cell that spans `cspan` columns and `rspan` rows.
pub fn span(panel: usize, col: usize, cols: usize, row: usize, top: i32, cspan: usize, rspan: usize) -> Rect {
    let a = cell(panel, col, cols, row, top);
    let b = cell(panel, col + cspan - 1, cols, row + rspan - 1, top);
    Rect::new(a.x, a.y, b.x + b.w - a.x, b.y + b.h - a.y)
}

// ------------------------------------------------------------------------------------------------ painting

fn tile(c: &mut Canvas, r: Rect, rgb: u32) {
    ui_kit::tile(c, r.x, r.y, r.w, r.h, 8.0, rgb);
}

/// Text on a tile: centred (`align` 0), left (-1) or right (1), vertically centred.
pub fn label(c: &mut Canvas, r: Rect, s: &str, face: Face, rgb: u32, align: i8) {
    let s = ui_kit::clip(s, face, 1.0, r.w - 16);
    let x = match align {
        0 => r.x + r.w / 2,
        a if a > 0 => r.x + r.w - 10,
        _ => r.x + 10,
    };
    draw_text(c, &s, x, r.y + r.h / 2 + 5, face, rgb, align, 1.0);
}

pub fn button(c: &mut Canvas, r: Rect, lab: &str, right: &str, on: bool, tone: Tone, left: bool) {
    let hot = on || tone == Tone::Accent;
    tile(c, r, if hot { accent() } else { TILE });
    let ink = if hot { WHITE } else if tone == Tone::Quiet { DIM } else { INK };
    label(c, r, lab, Face::M14, ink, if left { -1 } else { 0 });
    if !right.is_empty() {
        label(c, r, right, Face::M14, if hot { WHITE } else { DIM }, 1);
    }
}

/// A slider's label on the left and its value on the right, the value never covering the label.
fn label_in(c: &mut Canvas, r: Rect, lab: &str, value: &str) {
    let vw = ui_kit::width(value, Face::S14, 1.0);
    let room = (r.w - 20 - vw - 8).max(0);
    let l = ui_kit::clip(lab, Face::M14, 1.0, room);
    draw_text(c, &l, r.x + 10, r.y + r.h / 2 + 5, Face::M14, INK, -1, 1.0);
    draw_text(c, value, r.x + r.w - 10, r.y + r.h / 2 + 5, Face::S14, WHITE, 1, 1.0);
}

pub fn slider_tile(c: &mut Canvas, r: Rect, lab: &str, value: &str, frac: f32, badge: u8) {
    tile(c, r, TILE);
    let fw = ((r.w as f32 * frac.clamp(0.0, 1.0)) as i32).max(if frac > 0.0 { 10 } else { 0 });
    if fw > 0 {
        ui_kit::tile(c, r.x, r.y, fw.min(r.w), r.h, 8.0, fill());
        c.rect(r.x + 3, r.y + r.h - 3, (fw.min(r.w) - 6).max(0), 3, accent());
    }
    label_in(c, r, lab, value);
    if badge > 0 {
        // the dial that sits on this slider: a small ring with its number at the top right corner
        let (cx, cy) = ((r.x + r.w - 9) as f32, (r.y + 9) as f32);
        c.circle(cx, cy, 8.0, accent());
        draw_text(c, &badge.to_string(), cx as i32, cy as i32 + 5, Face::S14, WHITE, 0, 0.0);
    }
}

fn text_block(c: &mut Canvas, r: Rect, t: &str, tone: Tone, big: bool) {
    let rgb = match tone {
        Tone::Plain => INK,
        Tone::Accent => accent(),
        Tone::Quiet => DIM,
    };
    if big {
        draw_text(c, t, r.x, r.y + r.h / 2 + 8, Face::C24, rgb, -1, 1.0);
        return;
    }
    let per = (r.w / 9).max(1) as usize;
    let mut line = String::new();
    let mut y = r.y + 14;
    for word in t.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > per {
            draw_text(c, &line, r.x, y, Face::M14, rgb, -1, 1.0);
            y += 18;
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    draw_text(c, &line, r.x, y, Face::M14, rgb, -1, 1.0);
}

/// Paint the widgets that show in the window at canvas x `view_x`; `custom` paints a `Kind::Custom` (its rect is in
/// window coordinates).
pub fn paint_widgets<A>(c: &mut Canvas, ws: &[Wd<A>], view_x: i32, custom: &mut dyn FnMut(&mut Canvas, Rect, usize)) {
    c.fill(BG);
    for w in ws {
        let r = if w.fixed { w.r } else { w.r.shifted(-view_x) };
        if r.x >= W || r.x + r.w <= 0 {
            continue;
        }
        match &w.kind {
            Kind::Btn { label: l, right, on, tone, left } => button(c, r, l, right, *on, *tone, *left),
            Kind::Slider { label: l, value, frac, badge, .. } => slider_tile(c, r, l, value, *frac, *badge),
            Kind::Text { s, tone, big } => text_block(c, r, s, *tone, *big),
            Kind::Custom { id, .. } => custom(c, r, *id),
        }
    }
}

// ------------------------------------------------------------------------------------------------ the finger

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Down,
    Move,
    Up,
}

/// What a finger did on the widgets.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Out<A> {
    None,
    /// A press on a widget that has an action.
    Act(A),
    /// A slider's new value: `t` 0..1 along its track (for a stepped slider the position over `steps - 1`), `idx` the
    /// step (-1 for a continuous one), `first` on the press.
    Set { id: usize, t: f32, idx: i32, first: bool },
    /// A finger on a `Custom` widget with `touch`: where in it, 0..1.
    Touch { id: usize, fx: f32, fy: f32, phase: Phase },
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    id: usize,
    custom: bool,
    r: Rect,
    fixed: bool,
    steps: i32,
    /// Where the finger landed (canvas x) and the value then (0..1, and the step for a stepped slider). A press only
    /// selects; the value moves relative to these once the finger has travelled `SLOP` px.
    x0: f32,
    t0: f32,
    i0: i32,
    live: bool,
}

/// How far a finger travels on a slider before the value starts to follow it (a tap selects, never jumps).
pub const SLOP: f32 = 6.0;

/// The state every wide app keeps: where the finger is, the view it came down on, fine adjust, the panel it wants in
/// view, the D-pad hop and the pan settings.
pub struct WideCore {
    pub pan: PanSettings,
    fine: Fine,
    finger: (f32, f32),
    down: bool,
    view: f32,
    drag: Option<Drag>,
    focus: Option<usize>,
    hop: i32,
    seen_view: f32,
}

impl Default for WideCore {
    fn default() -> Self {
        WideCore::new()
    }
}

impl WideCore {
    pub fn new() -> WideCore {
        WideCore { pan: PanSettings::default(), fine: Fine::idle(), finger: (0.0, 0.0), down: false, view: 0.0, drag: None, focus: None, hop: 0, seen_view: 0.0 }
    }

    /// One frame (fine adjust counts the finger's pause in frames).
    pub fn tick(&mut self) {
        self.fine.tick();
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn in_fine(&self) -> bool {
        self.fine.in_fine()
    }

    /// A panel the app wants in view (the shell takes it once).
    pub fn want_panel(&mut self, p: usize) {
        self.focus = Some(p);
    }
    pub fn take_focus(&mut self) -> Option<usize> {
        self.focus.take()
    }
    /// A D-pad hop (-1 or +1) the app had no use for (the shell takes it once).
    pub fn want_hop(&mut self, d: i32) {
        self.hop = d.signum();
    }
    pub fn take_hop(&mut self) -> i32 {
        std::mem::take(&mut self.hop)
    }
    /// The panel the window was last painted nearest to.
    pub fn current_panel(&self, spec: &WideSpec) -> usize {
        panel_at(self.seen_view, spec.count())
    }
    /// The next panel (or the first after the last when `wrap`), as a hop or a jump.
    pub fn next_panel(&mut self, spec: &WideSpec, wrap: bool) {
        let cur = self.current_panel(spec);
        if cur + 1 < spec.count() {
            self.hop = 1;
        } else if wrap {
            self.focus = Some(0);
        }
    }

    /// A finger at window (x, y) with the view at `view_x` when it came down, `(-1, -1)` when it lifts. True when the
    /// press landed on a control (a press that did not belongs to the background, which pans).
    pub fn pointer_at<A: Copy + PartialEq>(&mut self, ws: &[Wd<A>], x: f32, y: f32, view_x: f32) -> (bool, Out<A>) {
        if x < 0.0 || y < 0.0 {
            let was = self.drag.take();
            self.fine.end();
            self.down = false;
            let out = match was {
                Some(d) if d.custom => Out::Touch { id: d.id, fx: 0.0, fy: 0.0, phase: Phase::Up },
                _ => Out::None,
            };
            return (false, out);
        }
        self.finger = (x, y);
        if let Some(d) = self.drag {
            // the latched view: the control stays under the finger however far the view has moved since
            let cx = if d.fixed { x } else { x + self.view };
            return (true, self.drag_to(d, cx, y, false));
        }
        if self.down {
            return (false, Out::None);
        }
        self.down = true;
        self.view = view_x;
        for w in ws.iter().rev() {
            let cx = if w.fixed { x } else { x + self.view };
            if !w.r.contains(cx, y) {
                continue;
            }
            match &w.kind {
                Kind::Slider { id, steps, cur, frac, .. } => {
                    let d = Drag { id: *id, custom: false, r: w.r, fixed: w.fixed, steps: *steps, x0: cx, t0: frac.clamp(0.0, 1.0), i0: *cur, live: false };
                    self.drag = Some(d);
                    if *steps > 1 {
                        self.fine.begin(w.r.w as f32, *steps - 1, *cur, cx);
                    }
                    return (true, self.drag_to(d, cx, y, true));
                }
                Kind::Custom { id, touch: true } => {
                    let d = Drag { id: *id, custom: true, r: w.r, fixed: w.fixed, steps: 0, x0: cx, t0: 0.0, i0: 0, live: true };
                    self.drag = Some(d);
                    return (true, self.drag_to(d, cx, y, true));
                }
                _ => {
                    if let Some(a) = w.act {
                        return (true, Out::Act(a));
                    }
                }
            }
        }
        (false, Out::None)
    }

    fn drag_to<A>(&mut self, d: Drag, cx: f32, cy: f32, first: bool) -> Out<A> {
        if d.custom {
            let fx = ((cx - d.r.x as f32) / d.r.w as f32).clamp(0.0, 1.0);
            let fy = ((cy - d.r.y as f32) / d.r.h as f32).clamp(0.0, 1.0);
            return Out::Touch { id: d.id, fx, fy, phase: if first { Phase::Down } else { Phase::Move } };
        }
        // The press selects: it reports the value as it is (so the app can light the control and see a double tap)
        // and the value only follows once the finger has travelled, relative to where it landed.
        if first {
            return if d.steps > 1 {
                let max = d.steps - 1;
                let i = d.i0.clamp(0, max);
                Out::Set { id: d.id, t: i as f32 / max as f32, idx: i, first }
            } else {
                Out::Set { id: d.id, t: d.t0, idx: -1, first }
            };
        }
        let dx = cx - d.x0;
        if !d.live {
            if dx.abs() < SLOP {
                return Out::None;
            }
            if let Some(dd) = self.drag.as_mut() {
                dd.live = true;
            }
        }
        let t = (d.t0 + dx / d.r.w.max(1) as f32).clamp(0.0, 1.0);
        if d.steps > 1 {
            let max = d.steps - 1;
            let idx = match self.fine.moved(cx) {
                // fine: relative to where the finger paused, one step to every six px
                Some(v) => v,
                None => {
                    let v = (d.i0 as f32 + dx / d.r.w.max(1) as f32 * d.steps as f32).round().clamp(0.0, max as f32) as i32;
                    self.fine.set_value(v);
                    v
                }
            };
            Out::Set { id: d.id, t: idx as f32 / max as f32, idx, first }
        } else {
            Out::Set { id: d.id, t, idx: -1, first }
        }
    }

    /// The loupe above a finger that is on a slider: the exact value while the finger covers it.
    pub fn paint_loupe<A>(&self, c: &mut Canvas, ws: &[Wd<A>], view_x: i32) {
        let Some(d) = self.drag else { return };
        if d.custom {
            return;
        }
        let Some((l, v, r)) = ws.iter().find_map(|w| match &w.kind {
            Kind::Slider { id, label, value, .. } if *id == d.id && w.fixed == d.fixed && w.r == d.r => Some((label.clone(), value.clone(), w.r)),
            _ => None,
        }) else {
            return;
        };
        let win = if d.fixed { r } else { r.shifted(-view_x) };
        let at = fine::loupe_rect(self.finger.0, (win.x, win.y, win.w, win.h), (W, H));
        let ruler = d.steps > 1 && self.fine.enabled();
        fine::draw_loupe(c, at, &l, &v, self.fine.position(), (d.steps - 1).max(0), ruler, self.fine.in_fine());
    }

    /// The window at `view_x`, 800 x 432 RGBA, without the shell's edge strips and slider.
    pub fn paint<A>(&mut self, ws: &[Wd<A>], view_x: i32, custom: &mut dyn FnMut(&mut Canvas, Rect, usize)) -> Vec<u8> {
        self.seen_view = view_x as f32;
        let mut c = Canvas::new(W as usize, H as usize);
        paint_widgets(&mut c, ws, view_x, custom);
        self.paint_loupe(&mut c, ws, view_x);
        c.px
    }

    // ---- the pan settings rows (appended after the app's own settings rows)
    pub fn pan_rows(&self) -> Vec<crate::app::Setting> {
        self.pan.rows().into_iter().map(|(l, v)| crate::app::Setting { label: l.to_string(), value: v }).collect()
    }
    pub fn pan_shapes(&self) -> Vec<crate::app::RowShape> {
        let n = self.pan.norms();
        vec![crate::app::RowShape::Slider(n[0]), crate::app::RowShape::choice(n[1] as usize, 2), crate::app::RowShape::Toggle(self.pan.momentum), crate::app::RowShape::Toggle(self.pan.haptic)]
    }
    pub fn pan_params(&self) -> Vec<crate::app::Param> {
        self.pan.rows().into_iter().map(|(l, v)| crate::app::Param { label: l.to_string(), value: v, norm: None }).collect()
    }
    pub fn pan_restore(&mut self, saved: &[crate::app::Param]) {
        let rows: Vec<(String, String)> = saved.iter().map(|p| (p.label.clone(), p.value.clone())).collect();
        if rows.iter().any(|(l, _)| l.starts_with("Pan: ")) {
            self.pan = PanSettings::from_rows(&rows);
        }
    }
    /// An adjust of a settings row at `index - first` (the app's own rows come first, `first` of them).
    pub fn pan_adjust(&mut self, i: usize, delta: i32) {
        if i < PAN_ROWS {
            self.pan.adjust(i, delta);
        }
    }
}

// ------------------------------------------------------------------------------------------------ the audit

/// What a picture's widgets must satisfy, as a list of complaints (empty when clean): every interactive widget is at
/// least 48 px both ways, nothing sits outside the content band (or the window, for fixed ones), nothing overlaps
/// another on the same panel, and no widget straddles two panels.
pub fn audit<A: Copy + PartialEq + std::fmt::Debug>(ws: &[Wd<A>], panels: usize) -> Vec<String> {
    let mut bad = Vec::new();
    let canvas_w = panel_x(panels.max(1) - 1) + PANEL_W;
    for (i, w) in ws.iter().enumerate() {
        let interactive = w.act.is_some() || matches!(w.kind, Kind::Slider { .. } | Kind::Custom { touch: true, .. });
        let what = format!("#{i} {:?}", w.kind);
        if interactive && (w.r.w < 48 || w.r.h < 48) {
            bad.push(format!("{what}: {}x{} is under 48 px", w.r.w, w.r.h));
        }
        if w.fixed {
            if w.r.x < 0 || w.r.y < 0 || w.r.x + w.r.w > W || w.r.y + w.r.h > H {
                bad.push(format!("{what}: a fixed widget outside the window {:?}", w.r));
            }
        } else {
            if w.r.y < TOP - 4 || w.r.y + w.r.h > BOTTOM + 1 {
                bad.push(format!("{what}: outside the content band {:?}", w.r));
            }
            if w.r.x < 0 || w.r.x + w.r.w > canvas_w {
                bad.push(format!("{what}: outside the canvas {:?}", w.r));
            }
            let p = (w.r.x / (PANEL_W + GAP)) as usize;
            if p < panels && w.r.x + w.r.w > panel_x(p) + PANEL_W {
                bad.push(format!("{what}: straddles panels {:?}", w.r));
            }
        }
    }
    for (i, a) in ws.iter().enumerate() {
        for (j, b) in ws.iter().enumerate().skip(i + 1) {
            if a.fixed != b.fixed {
                continue;
            }
            let (ia, ib) = (a.act.is_some() || matches!(a.kind, Kind::Slider { .. } | Kind::Custom { touch: true, .. }), b.act.is_some() || matches!(b.kind, Kind::Slider { .. } | Kind::Custom { touch: true, .. }));
            if ia && ib && a.r.overlaps(&b.r) {
                bad.push(format!("#{i} {:?} overlaps #{j} {:?}", a.r, b.r));
            }
        }
    }
    bad
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_kit::pan::Panel;

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum A {
        Go,
    }

    static TEST_PANELS: [Panel; 5] = [Panel { name: "ONE", width: PANEL_W }, Panel { name: "TWO", width: PANEL_W }, Panel { name: "THREE", width: PANEL_W }, Panel { name: "FOUR", width: PANEL_W }, Panel { name: "FIVE", width: PANEL_W }];
    static TEST_SPEC: WideSpec = WideSpec { panels: &TEST_PANELS, gap: GAP, margin: MARGIN };
    fn tests_spec() -> &'static WideSpec {
        &TEST_SPEC
    }

    fn sheet() -> Vec<Wd<A>> {
        let mut b = Build::new();
        b.fixed_btn(Rect::new(4, 0, 96, 48), "HEAD", A::Go, false, Tone::Plain);
        b.btn(cell(1, 0, 4, 0, TOP), "GO", A::Go, false, Tone::Plain);
        b.slider(cell(1, 1, 4, 0, TOP), 7, "CUT", "1.0 kHz", 0.5, 0, -1, 0);
        b.slider(cell(1, 2, 4, 0, TOP), 8, "FINE", "50", 0.5, 100, 50, 0);
        b.slider(cell(1, 3, 4, 0, TOP), 9, "PICK", "B", 0.5, 4, 2, 0);
        b.custom(span(1, 0, 4, 1, TOP, 4, 2), 3, true);
        b.ws
    }

    #[test]
    fn cells_tile_a_panel_and_a_span_covers_its_cells() {
        let a = cell(0, 0, 4, 0, TOP);
        let d = cell(0, 3, 4, 0, TOP);
        assert_eq!(a.x, 0);
        assert!(d.x + d.w <= PANEL_W && d.x + d.w >= PANEL_W - 3, "four columns fill the panel: {d:?}");
        let s = span(0, 0, 4, 0, TOP, 2, 2);
        assert_eq!((s.x, s.y), (a.x, a.y));
        assert_eq!(s.y + s.h, TOP + PITCH + ROW);
        assert_eq!(panel_x(2), 2 * (PANEL_W + GAP));
        assert_eq!(panel_at(-48.0, 5), 0);
        assert_eq!(panel_at(2.0 * 720.0 - 48.0, 5), 2);
        assert_eq!(panel_at(99_999.0, 5), 4);
    }

    #[test]
    fn a_press_lands_on_the_widget_drawn_there_at_the_latched_view() {
        let mut c = WideCore::new();
        let ws = sheet();
        let view = (panel_x(1) - 48) as f32;
        // GO on panel 1: window x = canvas x - view
        let go = ws[1].r;
        let (hit, out) = c.pointer_at(&ws, go.x as f32 - view + 5.0, go.y as f32 + 5.0, view);
        assert!(hit);
        assert_eq!(out, Out::Act(A::Go));
        c.pointer_at::<A>(&ws, -1.0, -1.0, 0.0);
        // the fixed header is not shifted by the view
        let (hit, out) = c.pointer_at(&ws, 20.0, 20.0, view);
        assert!(hit && out == Out::Act(A::Go));
        c.pointer_at::<A>(&ws, -1.0, -1.0, 0.0);
        // empty background is not a hit (the shell pans)
        let (hit, out) = c.pointer_at(&ws, 790.0, 380.0 - 4.0, view);
        assert!(!hit && out == Out::None);
    }

    #[test]
    fn a_continuous_slider_follows_the_finger_edge_to_edge_and_keeps_the_latched_view() {
        let mut c = WideCore::new();
        let ws = sheet();
        let view = (panel_x(1) - 48) as f32;
        let r = ws[2].r;
        let wx = |cx: f32| cx - view;
        // the press selects: it reports the value as it is (0.5), not where the finger landed
        let (_, out) = c.pointer_at(&ws, wx(r.x as f32 + r.w as f32 * 0.25), r.y as f32 + 10.0, view);
        match out {
            Out::Set { id, t, idx, first } => assert!(id == 7 && idx == -1 && first && (t - 0.5).abs() < 0.01, "{out:?}"),
            o => panic!("{o:?}"),
        }
        // a wobble under SLOP changes nothing
        let (_, out) = c.pointer_at(&ws, wx(r.x as f32 + r.w as f32 * 0.25) + SLOP - 1.0, r.y as f32 + 10.0, view);
        assert_eq!(out, Out::None, "a tap does not move the value");
        // the view has moved on since, the slider stays under the finger: the same window x is the same canvas x;
        // a quarter-track drag moves the value a quarter, relative to the landing point
        let (_, out) = c.pointer_at(&ws, wx(r.x as f32 + r.w as f32 * 0.5), r.y as f32 + 10.0, view + 300.0);
        match out {
            Out::Set { t, first, .. } => assert!((t - 0.75).abs() < 0.01 && !first, "{out:?}"),
            o => panic!("{o:?}"),
        }
        let (_, out) = c.pointer_at(&ws, wx(r.x as f32 + 9999.0), 0.5, view);
        assert!(matches!(out, Out::Set { t, .. } if (t - 1.0).abs() < 1e-6), "clamped at the end");
        c.pointer_at::<A>(&ws, -1.0, -1.0, 0.0);
        assert!(!c.dragging());
    }

    #[test]
    fn a_stepped_slider_reports_the_step_and_a_fine_one_goes_relative_after_a_pause() {
        let mut c = WideCore::new();
        let ws = sheet();
        let view = (panel_x(1) - 48) as f32;
        let pick = ws[4].r;
        let (_, out) = c.pointer_at(&ws, pick.x as f32 - view + pick.w as f32 * 0.99, pick.y as f32 + 5.0, view);
        assert!(matches!(out, Out::Set { idx: 2, first: true, .. }), "the press keeps the current step: {out:?}");
        let (_, out) = c.pointer_at(&ws, pick.x as f32 - view + pick.w as f32 * 0.99 + pick.w as f32 * 0.5, pick.y as f32 + 5.0, view);
        assert!(matches!(out, Out::Set { idx: 3, .. }), "four positions, a drag right reaches the last: {out:?}");
        c.pointer_at::<A>(&ws, -1.0, -1.0, 0.0);
        // the 100-step slider on a 170 px track is coarser than 3 px a step? no: 1.7 px a step, so it gets fine
        let fine_r = ws[3].r;
        let x0 = fine_r.x as f32 - view + fine_r.w as f32 * 0.5;
        let (_, out) = c.pointer_at(&ws, x0, fine_r.y as f32 + 5.0, view);
        assert!(matches!(out, Out::Set { idx, .. } if (idx - 50).abs() <= 1), "{out:?}");
        for _ in 0..fine::HOLD_TICKS {
            c.tick();
        }
        assert!(c.in_fine(), "a pause drops into fine");
        let (_, out) = c.pointer_at(&ws, x0 + 12.0, fine_r.y as f32 + 5.0, view);
        assert!(matches!(out, Out::Set { idx, .. } if (idx - 52).abs() <= 1), "twelve px is two steps: {out:?}");
        c.pointer_at::<A>(&ws, -1.0, -1.0, 0.0);
        assert!(!c.in_fine());
    }

    #[test]
    fn a_touch_surface_reports_where_the_finger_is_and_when_it_lifts() {
        let mut c = WideCore::new();
        let ws = sheet();
        let view = (panel_x(1) - 48) as f32;
        let r = ws[5].r;
        let (hit, out) = c.pointer_at(&ws, r.x as f32 - view + r.w as f32 * 0.5, r.y as f32 + r.h as f32 * 0.25, view);
        assert!(hit);
        assert!(matches!(out, Out::Touch { id: 3, phase: Phase::Down, fx, fy } if (fx - 0.5).abs() < 0.01 && (fy - 0.25).abs() < 0.01), "{out:?}");
        let (_, out) = c.pointer_at(&ws, r.x as f32 - view + 10.0, r.y as f32 + 1.0, view);
        assert!(matches!(out, Out::Touch { phase: Phase::Move, .. }));
        let (hit, out) = c.pointer_at::<A>(&ws, -1.0, -1.0, 0.0);
        assert!(!hit && matches!(out, Out::Touch { id: 3, phase: Phase::Up, .. }));
    }

    #[test]
    fn the_window_paints_the_widgets_that_show_and_the_loupe_while_a_finger_is_down() {
        let mut c = WideCore::new();
        let ws = sheet();
        let view = panel_x(1) - 48;
        let px = c.paint(&ws, view, &mut |_c, _r, _id| {});
        assert_eq!(px.len(), (W * H * 4) as usize);
        let lit = |px: &[u8]| px.chunks_exact(4).filter(|p| p[0] > 40 || p[1] > 40).count();
        let before = lit(&px);
        assert!(before > 2_000, "tiles and text are drawn");
        let r = ws[3].r;
        c.pointer_at(&ws, r.x as f32 - view as f32 + 40.0, r.y as f32 + 5.0, view as f32);
        let with = lit(&c.paint(&ws, view, &mut |_c, _r, _id| {}));
        assert!(with > before, "the loupe adds to the picture");
        assert_eq!(c.current_panel(tests_spec()), 1);
    }

    #[test]
    fn the_audit_passes_a_clean_sheet_and_names_each_kind_of_fault() {
        let mut ws = sheet();
        // the custom surface is 2 rows tall and 704 wide: fine; the header button is 96x48
        assert_eq!(audit(&ws, 3), Vec::<String>::new());
        ws.push(Wd { r: Rect::new(panel_x(1), TOP, 40, 40), kind: Kind::Btn { label: "X".into(), right: String::new(), on: false, tone: Tone::Plain, left: false }, act: Some(A::Go), fixed: false });
        let bad = audit(&ws, 3);
        assert!(bad.iter().any(|s| s.contains("under 48")) && bad.iter().any(|s| s.contains("overlaps")), "{bad:?}");
        let mut off = sheet();
        off.push(Wd { r: Rect::new(panel_x(1), 400, 100, 48), kind: Kind::Btn { label: "X".into(), right: String::new(), on: false, tone: Tone::Plain, left: false }, act: Some(A::Go), fixed: false });
        assert!(audit(&off, 3).iter().any(|s| s.contains("content band")));
    }

    #[test]
    fn the_hop_and_the_wanted_panel_are_taken_once_and_next_panel_wraps_when_asked() {
        let spec = tests_spec();
        let mut c = WideCore::new();
        c.want_hop(5);
        assert_eq!((c.take_hop(), c.take_hop()), (1, 0));
        c.want_panel(3);
        assert_eq!((c.take_focus(), c.take_focus()), (Some(3), None));
        c.next_panel(&spec, true);
        assert_eq!(c.take_hop(), 1, "from the first panel the next is a hop");
        c.seen_view = ((spec.count() - 1) as i32 * (PANEL_W + GAP) - MARGIN) as f32;
        c.next_panel(&spec, false);
        assert_eq!((c.take_hop(), c.take_focus()), (0, None), "no wrap: nothing");
        c.next_panel(&spec, true);
        assert_eq!(c.take_focus(), Some(0), "wrap: back to the first");
    }

    #[test]
    fn the_highlight_fill_follows_the_colour_and_is_the_design_fill_at_default() {
        assert_eq!(fill_for(NATIVE_ACCENT), 0x501B0D, "nothing chosen, nothing changes");
        let blue = fill_for(0x3060FF);
        assert_ne!(blue, 0x501B0D);
        assert!(blue & 0xFF > (blue >> 16) & 0xFF, "a blue highlight gets a blue-ish fill: {blue:06X}");
        assert_eq!(fill_for(0), 0, "black stays black");
    }
}
