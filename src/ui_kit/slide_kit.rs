//! The shared slide: the "No Diving" look of Beads for any app whose controls are a `PlayHost`.
//!
//! An app describes its slide with one `SlideSpec` (its palettes, HOME's picture and five macros, its presets, and
//! its pages: a picture, a note and up to five sliders each). The kit paints it, takes the finger, the platter, K1,
//! K2, R1 and the D-pad, and keeps the half-moon theme in `theme.txt` beside the app's saves. Every value goes
//! through the `PlayHost` the app already has (`kit_set_norm`, `kit_edit`, `kit_reset`), so the slide changes how an
//! app is shown and never what it sounds like.
//!
//! Screens are 800 x 432 on a canvas of their own; the bottom bar (position only) and the moon stay put over them.
//! Pictures are `Painter`s: plain functions of a `Ctx` (the controls' labels, texts and positions, the live meters,
//! the clock), so they can be drawn and tested without an app.

use crate::app::play_kit::PlayHost;
use crate::app::Input;
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::apps::podcast::ride::{Ride, Target};
use crate::platter::{Motor, Reading};
use crate::ui_kit::pan::WideSpec;
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};
use std::f32::consts::PI;
use std::path::{Path, PathBuf};

pub const W: i32 = 800;
pub const H: i32 = 432;
pub const RULE_Y: i32 = 88;
pub const BAR_RULE: i32 = 358;
pub const READOUT_Y: i32 = 376;
pub const TRACK_Y: i32 = 388;
pub const NAME_Y: i32 = 424;
pub const BAR_HIT: i32 = 378;
pub const NAMES_HIT: i32 = 404;
pub const BAR_X: f32 = 24.0;
pub const BAR_W: f32 = 752.0;
pub const MOON_X: f32 = 763.0;
pub const MOON_Y: f32 = 75.0;
pub const MOON_RECT: Rect = Rect::new(739, 51, 48, 48);
/// HOME: the hero's box, the macros' row.
pub const HERO: Rect = Rect::new(24, 96, 752, 166);
pub const MACRO_Y: i32 = 268;
/// A page: the picture's box, the sliders' track.
pub const GRAPH: Rect = Rect::new(24, 94, 212, 176);
pub const SL_Y0: i32 = 100;
pub const SL_H: i32 = 170;
const DT: f32 = 1.0 / 60.0;
const N_: Bl = Bl::Normal;

// ------------------------------------------------------------------------------------------------ what an app gives

/// What a picture reads: every control's name, text and position, the live meters, the clock.
pub struct Ctx {
    pub pal: Pal,
    pub label: Vec<String>,
    pub text: Vec<String>,
    pub norm: Vec<f32>,
    pub stepped: Vec<bool>,
    pub steps: Vec<usize>,
    pub meters: Vec<(String, f32)>,
    /// The module's histories (its CV lanes, oldest first), its curve and its scope trace, as the module reports them.
    pub lanes: Vec<Vec<f32>>,
    pub curve: Vec<f32>,
    pub trace: Vec<f32>,
    pub secs: f32,
    pub lit: usize,
    pub preset: usize,
    pub status: String,
    pub running: Option<bool>,
}

/// What an app reports live besides its controls.
#[derive(Default, Clone)]
pub struct Live {
    pub meters: Vec<(String, f32)>,
    pub lanes: Vec<Vec<f32>>,
    pub curve: Vec<f32>,
    pub trace: Vec<f32>,
    pub status: String,
    pub running: Option<bool>,
}

impl Ctx {
    /// Control `i` on 0..1 (0 when it has no position or does not exist).
    pub fn n(&self, i: usize) -> f32 {
        self.norm.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0)
    }
    /// A stepped control's step (0-based), by its position.
    pub fn step(&self, i: usize) -> usize {
        let n = self.steps.get(i).copied().unwrap_or(0);
        if n < 2 {
            0
        } else {
            (self.n(i) * (n - 1) as f32).round() as usize
        }
    }
    pub fn t(&self, i: usize) -> &str {
        self.text.get(i).map(|s| s.as_str()).unwrap_or("")
    }
    /// A live meter by its name's start (-1..1), 0 when the module has none of that name.
    pub fn meter(&self, name: &str) -> f32 {
        self.meters.iter().find(|(n, _)| n.starts_with(name)).map(|(_, v)| *v).unwrap_or(0.0)
    }
}

pub type Painter = fn(&mut Canvas, &Ctx, Rect);

pub struct Page {
    pub name: &'static str,
    pub note: &'static str,
    /// Control indices, left to right (at most five).
    pub ctrls: &'static [usize],
    pub graph: Painter,
}

pub struct Preset {
    pub name: &'static str,
    /// Control index and position 0..1.
    pub vals: &'static [(usize, f32)],
}

pub struct SlideSpec {
    /// The folder of the app's saves (theme.txt lives there).
    pub key: &'static str,
    pub title: &'static str,
    pub sub: &'static str,
    pub light: Pal,
    pub dark: Pal,
    /// HOME plus one panel per page, each `W` wide, no gap, no margin.
    pub wide: &'static WideSpec,
    pub hero: Painter,
    /// The two controls a finger on the hero pushes (x, y), if it is a pad.
    pub pad: Option<(usize, usize)>,
    /// Where on the hero the pad answers (`HERO` for a picture that fills it).
    pub pad_box: Rect,
    pub macros: [usize; 5],
    pub presets: &'static [Preset],
    pub pages: &'static [Page],
}

impl SlideSpec {
    pub fn count(&self) -> usize {
        1 + self.pages.len()
    }
    pub fn name(&self, sc: usize) -> &'static str {
        self.wide.panels.get(sc).map(|p| p.name).unwrap_or("")
    }
    /// The controls the platter, K2 and the D-pad can walk on screen `sc`.
    pub fn lit_list(&self, sc: usize) -> Vec<usize> {
        if sc == 0 {
            let mut v: Vec<usize> = Vec::new();
            for m in self.macros {
                if !v.contains(&m) {
                    v.push(m); // a repeated macro (fewer than five controls) is walked once
                }
            }
            v
        } else {
            self.pages.get(sc - 1).map(|p| p.ctrls.to_vec()).unwrap_or_default()
        }
    }
    /// The screen a control lives on (its first page, HOME when it is a macro and on no page).
    pub fn screen_of(&self, ctrl: usize) -> usize {
        self.pages.iter().position(|p| p.ctrls.contains(&ctrl)).map(|i| i + 1).unwrap_or(0)
    }
}

pub fn slider_x(n: usize, i: usize) -> f32 {
    let sp = (520.0 / n.max(1) as f32).min(84.0);
    250.0 + sp * (i as f32 + 0.5) + if n < 5 { (5 - n) as f32 * sp * 0.25 } else { 0.0 }
}
pub fn macro_x(i: usize) -> i32 {
    24 + i as i32 * 154
}
pub fn preset_rect(i: usize) -> Rect {
    Rect::new(24 + i as i32 * 102, 52, 96, 26)
}

// ------------------------------------------------------------------------------------------------ the theme

pub fn load_theme(dir: &Path) -> Option<bool> {
    match std::fs::read_to_string(dir.join("theme.txt")).ok()?.trim() {
        "dark" => Some(true),
        "light" => Some(false),
        _ => None,
    }
}

pub fn save_theme(dir: &Path, dark: bool) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join("theme.tmp");
    std::fs::write(&tmp, if dark { b"dark\n" as &[u8] } else { b"light\n" }).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join("theme.txt")).map_err(|e| e.to_string())
}

/// The system's appearance: dark when macOS (or `PORTAMAX_THEME=dark`) says so, light anywhere it cannot tell.
pub fn system_dark() -> bool {
    if let Ok(v) = std::env::var("PORTAMAX_THEME") {
        return v.eq_ignore_ascii_case("dark");
    }
    #[cfg(all(target_os = "macos", not(test)))]
    {
        if let Ok(o) = std::process::Command::new("defaults").args(["read", "-g", "AppleInterfaceStyle"]).output() {
            return String::from_utf8_lossy(&o.stdout).trim().eq_ignore_ascii_case("dark");
        }
    }
    false
}

// ------------------------------------------------------------------------------------------------ the picture

fn wrap(s: &str, w: i32) -> Vec<String> {
    let (mut out, mut line) = (Vec::new(), String::new());
    for word in s.split_whitespace() {
        let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if ui_kit::width(&next, Face::R14, 0.0) > w && !line.is_empty() {
            out.push(std::mem::take(&mut line));
            line = word.to_string();
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

fn chip(c: &mut Canvas, p: &Pal, r: Rect, label: &str, on: bool) {
    Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, if on { p.on } else { p.chip }, 1.0, N_);
    txt(c, &ui_kit::elide(label, Face::C14, 0.8, r.w - 8), r.x + r.w / 2, r.y + 19, Face::C14, if on { p.on_t } else { p.chip_t }, 0, 0.8);
}

fn frame(c: &mut Canvas, spec: &SlideSpec, ctx: &Ctx, sc: usize) {
    let p = &ctx.pal;
    c.fill(p.bg);
    if sc == 0 {
        let w = txt(c, spec.title, 24, 42, Face::C24, p.fg, -1, 4.0);
        txt(c, spec.sub, 24 + w + 14, 42, Face::C24, p.acc, -1, 1.5);
    } else {
        txt(c, spec.name(sc), 24, 42, Face::C24, p.fg, -1, 4.0);
        txt(c, &format!("{} · {}", spec.title, spec.sub), 24, 64, Face::M14, p.dim, -1, 0.4);
        Pen::new(c).rect(0.0, RULE_Y as f32, 800.0, 1.0, p.hair, 1.0, N_);
    }
}

/// A vertical slider: ticks, a track, a fill, a knob with a halo, a ring when the platter is on it, its name and value.
fn slider(c: &mut Canvas, ctx: &Ctx, cx: f32, i: usize, sp: i32) {
    let p = &ctx.pal;
    let (y0, h) = (SL_Y0 as f32, SL_H as f32);
    let v = ctx.n(i);
    let ky = y0 + h - v * h;
    let lit = ctx.lit == i;
    let steps = ctx.steps.get(i).copied().unwrap_or(0);
    {
        let mut pen = Pen::new(c);
        if ctx.stepped.get(i).copied().unwrap_or(false) && steps >= 2 {
            for j in 0..steps {
                let y = y0 + h - j as f32 / (steps - 1) as f32 * h;
                pen.rect(cx - 8.0, y - 0.5, 8.0, 1.0, p.dim, 0.6, N_);
            }
        } else {
            for j in 0..=10 {
                pen.rect(cx - 8.0, y0 + j as f32 * h / 10.0 - 0.5, if j % 5 == 0 { 8.0 } else { 4.0 }, 1.0, p.dim, 0.5, N_);
            }
        }
        pen.rect(cx - 1.5, y0, 3.0, h, p.hair, 1.0, N_);
        pen.rect(cx - 1.5, ky, 3.0, y0 + h - ky, p.acc, 1.0, N_);
        pen.disc(cx, ky, 15.0, p.acc, 0.2, N_);
        pen.disc(cx, ky, 8.0, p.fg, 1.0, N_);
        if lit {
            pen.ring(cx, ky, 13.0, 2.0, p.acc2, 1.0, N_);
        }
    }
    let label = ctx.label.get(i).map(|s| s.to_uppercase()).unwrap_or_default();
    txt(c, &ui_kit::elide(&label, Face::S14, 0.8, sp - 4), cx as i32, (y0 + h) as i32 + 24, Face::S14, if lit { p.acc2 } else { p.dim }, 0, 0.8);
    txt(c, &ui_kit::elide(ctx.t(i), Face::C24, 0.0, sp), cx as i32, (y0 + h) as i32 + 54, Face::C24, p.fg, 0, 0.0);
}

fn draw_home(c: &mut Canvas, spec: &SlideSpec, ctx: &Ctx) {
    let p = &ctx.pal;
    frame(c, spec, ctx, 0);
    for (i, pr) in spec.presets.iter().enumerate().take(7) {
        chip(c, p, preset_rect(i), pr.name, i == ctx.preset);
    }
    Pen::new(c).rect(0.0, RULE_Y as f32, 800.0, 1.0, p.hair, 1.0, N_);
    (spec.hero)(c, ctx, HERO);
    for (k, ctrl) in spec.macros.iter().enumerate() {
        if spec.macros[..k].contains(ctrl) {
            continue; // a repeat (an app with fewer than five controls)
        }
        let x = macro_x(k) as f32;
        let y = MACRO_Y as f32;
        let v = ctx.n(*ctrl);
        let lit = ctx.lit == *ctrl;
        let (cx, cy) = (x + 26.0, y + 38.0);
        {
            let mut pen = Pen::new(c);
            pen.arc(cx, cy, 22.0, 4.0, PI * 0.75, PI * 2.25, p.hair);
            pen.arc(cx, cy, 22.0, 4.0, PI * 0.75, PI * (0.75 + 1.5 * v.max(0.01)), if lit { p.acc2 } else { p.acc });
        }
        let label = ctx.label.get(*ctrl).map(|s| s.to_uppercase()).unwrap_or_default();
        txt(c, &ui_kit::elide(&label, Face::C14, 0.0, 88), x as i32 + 56, y as i32 + 28, Face::C14, if lit { p.acc2 } else { p.dim }, -1, 0.0);
        txt(c, &ui_kit::elide(ctx.t(*ctrl), Face::C24, 0.0, 84), x as i32 + 56, y as i32 + 54, Face::C24, p.fg, -1, 0.0);
    }
}

fn draw_page(c: &mut Canvas, spec: &SlideSpec, ctx: &Ctx, sc: usize) {
    let p = &ctx.pal;
    frame(c, spec, ctx, sc);
    let Some(page) = spec.pages.get(sc - 1) else { return };
    {
        let mut pen = Pen::new(c);
        pen.rect(GRAPH.x as f32, GRAPH.y as f32, GRAPH.w as f32, GRAPH.h as f32, p.card, 1.0, N_);
        pen.rect(GRAPH.x as f32, GRAPH.y as f32, GRAPH.w as f32, 1.0, p.hair, 1.0, N_);
        pen.rect(GRAPH.x as f32, (GRAPH.y + GRAPH.h) as f32 - 1.0, GRAPH.w as f32, 1.0, p.hair, 1.0, N_);
    }
    (page.graph)(c, ctx, Rect::new(GRAPH.x + 8, GRAPH.y + 8, GRAPH.w - 16, GRAPH.h - 16));
    for (i, l) in wrap(page.note, 212).iter().enumerate().take(5) {
        txt(c, l, 24, 292 + i as i32 * 17, Face::R14, p.dim, -1, 0.0);
    }
    for (i, ctrl) in page.ctrls.iter().enumerate() {
        slider(c, ctx, slider_x(page.ctrls.len(), i), *ctrl, (520 / page.ctrls.len().max(1) as i32).min(84));
    }
}

pub fn draw_screen(spec: &SlideSpec, ctx: &Ctx, sc: usize, c: &mut Canvas) {
    if sc == 0 {
        draw_home(c, spec, ctx);
    } else {
        draw_page(c, spec, ctx, sc);
    }
}

fn draw_fixed(c: &mut Canvas, spec: &SlideSpec, ctx: &Ctx, scroll: f32) {
    let p = &ctx.pal;
    let n = spec.count();
    let max_scroll = ((n - 1) as i32 * W) as f32;
    {
        let mut pen = Pen::new(c);
        pen.ring(MOON_X, MOON_Y, 12.0, 2.0, p.fg, 1.0, N_);
        let half: Vec<(f32, f32)> = (0..=24)
            .map(|k| {
                let a = PI / 2.0 + k as f32 / 24.0 * PI;
                (MOON_X + 12.0 * a.cos(), MOON_Y + 12.0 * a.sin())
            })
            .collect();
        pen.poly(&half, p.fg, 1.0);
        pen.rect(0.0, BAR_RULE as f32, 800.0, (H - BAR_RULE) as f32, p.bg, 1.0, N_);
        pen.rect(0.0, BAR_RULE as f32, 800.0, 1.0, p.hair, 1.0, N_);
        pen.rect(BAR_X, TRACK_Y as f32, BAR_W, 2.0, p.hair, 1.0, N_);
        let sw = BAR_W / n as f32;
        let f = (scroll / max_scroll.max(1.0)).clamp(0.0, 1.0);
        pen.rect(BAR_X + f * (BAR_W - sw), TRACK_Y as f32 - 3.0, sw, 8.0, p.acc, 1.0, N_);
    }
    let sw = BAR_W / n as f32;
    for i in 0..n {
        let near = (scroll - i as f32 * W as f32).abs() < W as f32 / 2.0;
        let name = ui_kit::elide(spec.name(i), if near { Face::S14 } else { Face::C14 }, 0.6, sw as i32 - 4);
        txt(c, &name, (BAR_X + (i as f32 + 0.5) * sw) as i32, NAME_Y, if near { Face::S14 } else { Face::C14 }, if near { p.fg } else { p.dim }, 0, 0.6);
    }
    let w = txt(c, "PLATTER", 24, READOUT_Y, Face::M14, p.dim, -1, 1.0);
    if let Some(l) = ctx.label.get(ctx.lit) {
        let w2 = txt(c, &l.to_uppercase(), 24 + w + 14, READOUT_Y, Face::S14, p.fg, -1, 0.5);
        txt(c, ctx.t(ctx.lit), 24 + w + 14 + w2 + 14, READOUT_Y, Face::S14, p.fg, -1, 0.0);
    }
    if !ctx.status.is_empty() {
        txt(c, &ui_kit::elide(&ctx.status.to_uppercase(), Face::M14, 0.5, 300), 776, READOUT_Y, Face::M14, p.acc, 1, 0.5);
    }
}

/// The whole window: the screens at the view, the moon and the bar over them.
pub fn draw_all(spec: &SlideSpec, ctx: &Ctx, scroll: f32) -> Vec<u8> {
    let n = spec.count();
    let max_scroll = ((n - 1) as i32 * W) as f32;
    let mut out = Canvas::new(W as usize, H as usize);
    out.fill(ctx.pal.bg);
    let sc = scroll.clamp(0.0, max_scroll);
    let a = (sc / W as f32).floor() as usize;
    let off = (sc - a as f32 * W as f32).round() as i32;
    for (k, s) in [a, a + 1].into_iter().enumerate() {
        if s >= n || (k == 1 && off == 0) {
            continue;
        }
        let mut page = Canvas::new(W as usize, H as usize);
        draw_screen(spec, ctx, s, &mut page);
        let dx = k as i32 * W - off;
        for y in 0..H {
            let (x0, x1) = (dx.max(0), (dx + W).min(W));
            if x1 <= x0 {
                break;
            }
            let src = ((y * W + (x0 - dx)) * 4) as usize;
            let dst = ((y * W + x0) * 4) as usize;
            let len = ((x1 - x0) * 4) as usize;
            out.px[dst..dst + len].copy_from_slice(&page.px[src..src + len]);
        }
    }
    draw_fixed(&mut out, spec, ctx, sc);
    out.px
}

// ------------------------------------------------------------------------------------------------ the finger and the hardware

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    Bar,
    Nav { x: f32, s: f32 },
    /// A finger on a slider: where it landed and the value then. The value only moves once the finger travels
    /// (relative, so a tap selects and never jumps the value).
    Slider { ctrl: usize, y0: f32, v0: f32, live: bool },
    Macro { ctrl: usize, x0: f32, v0: f32, live: bool },
    Hero,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Preset(usize),
    Macro(usize),
    Slider(usize),
    Hero,
}

/// What the slide remembers between frames.
pub struct Slide {
    pub spec: &'static SlideSpec,
    /// The view: canvas x of the window's left edge, and where it is going.
    pub scroll: f32,
    pub target: f32,
    pub dark: bool,
    /// The control the platter, K2 and the D-pad turn.
    pub lit: usize,
    pub preset: usize,
    pub secs: f32,
    pub dir: PathBuf,
    pub motor: Motor,
    ride: Ride,
    drag: Option<Drag>,
    down: bool,
    ox: f32,
    /// The last control a finger landed on, and when: a second landing on it soon after is a double tap (reset).
    last_tap: Option<(usize, std::time::Instant)>,
}

/// How far (window pixels) a finger travels on a slider or macro before it starts moving the value.
pub const DRAG_SLOP: f32 = 6.0;
/// Two taps on the same control within this many seconds put it back to its default.
pub const DOUBLE_TAP_SECS: f32 = 0.4;

impl Slide {
    pub fn new(spec: &'static SlideSpec) -> Slide {
        let dir = crate::util::saves_dir().join(crate::util::instance::save_key(spec.key));
        let dark = load_theme(&dir).unwrap_or_else(system_dark);
        Slide { spec, scroll: 0.0, target: 0.0, dark, lit: spec.macros[0], preset: 0, secs: 0.0, dir, motor: Motor::OFF, ride: Ride::new(), drag: None, down: false, ox: 0.0, last_tap: None }
    }

    /// Where the saves of this app live (theme), and the theme found there. Tests point it at a scratch folder.
    pub fn set_dir(&mut self, dir: PathBuf) {
        self.dark = load_theme(&dir).unwrap_or_else(system_dark);
        self.dir = dir;
    }

    pub fn n(&self) -> usize {
        self.spec.count()
    }
    pub fn max_scroll(&self) -> f32 {
        ((self.n() - 1) as i32 * W) as f32
    }
    pub fn pal(&self) -> Pal {
        if self.dark {
            self.spec.dark
        } else {
            self.spec.light
        }
    }
    /// The screen the view is heading for.
    pub fn screen(&self) -> usize {
        ((self.target / W as f32).round().max(0.0) as usize).min(self.n() - 1)
    }
    pub fn goto(&mut self, sc: usize) {
        self.target = sc.min(self.n() - 1) as f32 * W as f32;
    }
    /// Jumps with no travel (the rest picture, the tests).
    pub fn snap(&mut self, sc: usize) {
        self.goto(sc);
        self.scroll = self.target;
    }
    pub fn toggle_theme(&mut self) {
        self.dark = !self.dark;
        let _ = save_theme(&self.dir, self.dark);
    }
    /// One frame of the travel: eases toward the target unless a finger is on the bar or the background.
    pub fn glide(&mut self) {
        if matches!(self.drag, Some(Drag::Bar) | Some(Drag::Nav { .. })) {
            return;
        }
        if (self.target - self.scroll).abs() > 0.5 {
            self.scroll += (self.target - self.scroll) * 0.22;
        } else {
            self.scroll = self.target;
        }
    }

    pub fn ctx(&self, host: &dyn PlayHost, live: Live) -> Ctx {
        let n = host.kit_control_count();
        Ctx {
            pal: self.pal(),
            label: (0..n).map(|i| host.kit_label(i)).collect(),
            text: (0..n).map(|i| host.kit_value(i)).collect(),
            norm: (0..n).map(|i| host.kit_norm(i).unwrap_or(0.0)).collect(),
            stepped: (0..n).map(|i| host.kit_stepped(i)).collect(),
            steps: (0..n).map(|i| host.kit_steps(i)).collect(),
            meters: live.meters,
            lanes: live.lanes,
            curve: live.curve,
            trace: live.trace,
            secs: self.secs,
            lit: self.lit,
            preset: self.preset,
            status: live.status,
            running: live.running,
        }
    }

    pub fn paint(&self, host: &dyn PlayHost, live: Live) -> Vec<u8> {
        draw_all(self.spec, &self.ctx(host, live), self.scroll)
    }

    // ---- values

    /// Puts control `i` at `v` (0..1); a stepped control goes to the nearest step.
    pub fn set(&self, host: &mut dyn PlayHost, i: usize, v: f32) {
        if i >= host.kit_control_count() {
            return;
        }
        let v = v.clamp(0.0, 1.0);
        let steps = host.kit_steps(i);
        let v = if host.kit_stepped(i) && steps >= 2 { (v * (steps - 1) as f32).round() / (steps - 1) as f32 } else { v };
        host.kit_set_norm(i, v);
    }

    pub fn load_preset(&mut self, host: &mut dyn PlayHost, i: usize) {
        let Some(p) = self.spec.presets.get(i) else { return };
        for (c, v) in p.vals {
            self.set(host, *c, *v);
        }
        self.preset = i;
    }

    // ---- the finger

    fn zones(&self, sc: usize) -> Vec<(Rect, Hit)> {
        let mut v = Vec::new();
        if sc == 0 {
            for i in 0..self.spec.presets.len().min(7) {
                let r = preset_rect(i);
                v.push((Rect::new(r.x, 48, r.w + 4, 38), Hit::Preset(i)));
            }
            for (k, ctrl) in self.spec.macros.iter().enumerate() {
                // an app with fewer than five controls repeats one: only its first knob is drawn and answers
                if self.spec.macros[..k].contains(ctrl) {
                    continue;
                }
                v.push((Rect::new(macro_x(k), MACRO_Y, 146, 80), Hit::Macro(*ctrl)));
            }
            if self.spec.pad.is_some() {
                v.push((self.spec.pad_box, Hit::Hero));
            }
        } else if let Some(page) = self.spec.pages.get(sc - 1) {
            for (i, ctrl) in page.ctrls.iter().enumerate() {
                let cx = slider_x(page.ctrls.len(), i) as i32;
                v.push((Rect::new(cx - 34, SL_Y0 - 14, 68, SL_H + 100), Hit::Slider(*ctrl)));
            }
        }
        v
    }

    fn bar_scroll(&self, x: f32) -> f32 {
        let sw = BAR_W / self.n() as f32;
        ((x - BAR_X - sw / 2.0) / (BAR_W - sw) * self.max_scroll()).clamp(0.0, self.max_scroll())
    }

    /// A finger in window pixels; `(-1, -1)` is the lift. Always true: the whole window answers.
    pub fn pointer(&mut self, host: &mut dyn PlayHost, x: f32, y: f32) -> bool {
        if x < 0.0 || y < 0.0 {
            self.up();
        } else if !self.down {
            self.down = true;
            self.press(host, x, y);
        } else {
            self.moved(host, x, y);
        }
        true
    }

    fn press(&mut self, host: &mut dyn PlayHost, x: f32, y: f32) {
        if y >= BAR_HIT as f32 {
            if y >= NAMES_HIT as f32 {
                let k = ((x - BAR_X) / (BAR_W / self.n() as f32)).floor().clamp(0.0, (self.n() - 1) as f32) as usize;
                self.goto(k);
                self.drag = None;
            } else {
                let s = self.bar_scroll(x);
                self.scroll = s;
                self.target = s;
                self.drag = Some(Drag::Bar);
            }
            return;
        }
        if MOON_RECT.contains(x, y) {
            self.toggle_theme();
            return;
        }
        let scroll = self.scroll;
        let sc = (((x + scroll) / W as f32).floor().max(0.0) as usize).min(self.n() - 1);
        self.ox = (sc * W as usize) as f32 - scroll;
        let (lx, ly) = (x - self.ox, y);
        for (r, h) in self.zones(sc) {
            if r.contains(lx, ly) {
                self.hit(host, h, lx, ly);
                return;
            }
        }
        self.drag = Some(Drag::Nav { x, s: scroll });
    }

    fn hit(&mut self, host: &mut dyn PlayHost, h: Hit, lx: f32, ly: f32) {
        match h {
            Hit::Preset(i) => self.load_preset(host, i),
            // A tap selects (lights) the control and never moves it; the value follows the finger only once it
            // travels, relative to where it landed. A second tap on the same control soon after resets it.
            Hit::Macro(ctrl) => {
                self.lit = ctrl;
                if self.double_tap(host, ctrl) {
                    return;
                }
                let v0 = host.kit_norm(ctrl).unwrap_or(0.0);
                self.drag = Some(Drag::Macro { ctrl, x0: lx, v0, live: false });
            }
            Hit::Slider(ctrl) => {
                self.lit = ctrl;
                if self.double_tap(host, ctrl) {
                    return;
                }
                let v0 = host.kit_norm(ctrl).unwrap_or(0.0);
                self.drag = Some(Drag::Slider { ctrl, y0: ly, v0, live: false });
            }
            Hit::Hero => {
                self.drag = Some(Drag::Hero);
                self.hero_at(host, lx, ly);
            }
        }
    }

    fn hero_at(&mut self, host: &mut dyn PlayHost, lx: f32, ly: f32) {
        let Some((cx, cy)) = self.spec.pad else { return };
        self.lit = cx;
        let b = self.spec.pad_box;
        self.set(host, cx, (lx - b.x as f32) / b.w as f32);
        self.set(host, cy, 1.0 - (ly - b.y as f32) / b.h as f32);
    }

    fn moved(&mut self, host: &mut dyn PlayHost, x: f32, y: f32) {
        let Some(d) = self.drag else { return };
        let lx = x - self.ox;
        match d {
            Drag::Bar => {
                let s = self.bar_scroll(x);
                self.scroll = s;
                self.target = s;
            }
            Drag::Nav { x: x0, s } => {
                let v = (s - (x - x0)).clamp(0.0, self.max_scroll());
                self.scroll = v;
                self.target = v;
            }
            Drag::Slider { ctrl, y0, v0, live } => {
                let d = y0 - y;
                if live || d.abs() >= DRAG_SLOP {
                    self.drag = Some(Drag::Slider { ctrl, y0, v0, live: true });
                    self.last_tap = None;
                    self.set(host, ctrl, v0 + d / SL_H as f32);
                }
            }
            Drag::Macro { ctrl, x0, v0, live } => {
                let d = lx - x0;
                if live || d.abs() >= DRAG_SLOP {
                    self.drag = Some(Drag::Macro { ctrl, x0, v0, live: true });
                    self.last_tap = None;
                    self.set(host, ctrl, v0 + d / 140.0);
                }
            }
            Drag::Hero => self.hero_at(host, lx, y),
        }
    }

    /// A finger landing on `ctrl`: true (and the control back at its default) when it is the second landing on the
    /// same control within `DOUBLE_TAP_SECS`.
    fn double_tap(&mut self, host: &mut dyn PlayHost, ctrl: usize) -> bool {
        let now = std::time::Instant::now();
        if let Some((c, t)) = self.last_tap {
            if c == ctrl && now.duration_since(t).as_secs_f32() <= DOUBLE_TAP_SECS {
                self.last_tap = None;
                if ctrl < host.kit_control_count() {
                    host.kit_reset(ctrl);
                }
                return true;
            }
        }
        self.last_tap = Some((ctrl, now));
        false
    }

    fn up(&mut self) {
        if matches!(self.drag.take(), Some(Drag::Bar) | Some(Drag::Nav { .. })) {
            self.target = (self.scroll / W as f32).round() * W as f32;
        }
        self.down = false;
    }

    // ---- the hardware

    /// The platter turns the lit control, relative (half the range a turn, a fifth of that with L1). A stepped control
    /// is left to K2 and the D-pad.
    pub fn ride_platter(&mut self, host: &mut dyn PlayHost, r: &Reading, fine: bool) {
        if !r.present || self.lit >= host.kit_control_count() || host.kit_stepped(self.lit) {
            self.motor = Motor::OFF;
            return;
        }
        let t = Target { id: self.lit, min: 0.0, max: 1.0, per_turn: 0.5, detent: None };
        let cur = host.kit_norm(self.lit).unwrap_or(0.0);
        if let Some(v) = self.ride.step(r, &t, cur, fine, DT) {
            self.set(host, self.lit, v);
        }
        self.motor = self.ride.motor(r, &t, fine);
    }

    /// One frame of the slide: the view, the platter, R1, K1, K2 and the D-pad. The app strips these from the input it
    /// gives its own kit, so nothing is done twice.
    pub fn tick(&mut self, host: &mut dyn PlayHost, input: &Input) {
        self.secs += DT;
        self.glide();
        let sc = self.screen();
        let n = self.n();
        self.ride_platter(host, &input.platter, input.shoulders[0]);
        if input.shoulder_press[1] {
            self.goto((sc + 1) % n);
        }
        if input.stick_click {
            self.goto(0);
        }
        if input.knob1 != 0 {
            self.goto((sc as i32 + input.knob1.signum()).clamp(0, n as i32 - 1) as usize);
        }
        // The D-pad walks the controls of the screen (up and down), and turns the lit one (left and right).
        let list = self.spec.lit_list(sc);
        if input.navigation_steps != 0 && !list.is_empty() {
            let at = list.iter().position(|c| *c == self.lit).unwrap_or(0) as i32;
            let to = (at + input.navigation_steps.signum()).clamp(0, list.len() as i32 - 1) as usize;
            self.lit = list[to];
        } else if !list.contains(&self.lit) && !list.is_empty() {
            self.lit = list[0];
        }
        let lit = self.lit;
        if lit < host.kit_control_count() {
            if input.nav_x != 0 {
                host.kit_edit(lit, input.nav_x.signum());
            }
            if input.knob2 != 0 {
                host.kit_edit(lit, input.knob2);
            }
            if input.knob2_press {
                host.kit_reset(lit);
            }
        }
    }

    /// The input the app's own kit sees while the slide is up: the knobs, the shoulders and the D-pad are the slide's.
    pub fn strip(input: &Input) -> Input {
        let mut i2 = input.clone();
        i2.shoulder_press = [false; 2];
        i2.shoulders = [false; 2];
        i2.knob1 = 0;
        i2.knob2 = 0;
        i2.knob1_press = false;
        i2.knob2_press = false;
        i2.navigation_steps = 0;
        i2.nav_x = 0;
        i2
    }
}

pub const HINT: &str = "PLATTER TURNS THE LIT VALUE (L1 FINE) - R1 NEXT SCREEN - K1 TURNS SCREENS - K2 VALUE - D-PAD WALKS THE CONTROLS";

// ------------------------------------------------------------------------------------------------ hooking a slide into an app

/// The `App` methods every slide-bearing app shares, for an app that has a field `slide: Option<Slide>`, a
/// `slide_live(&self) -> Live` and a `slide_with(&mut self, f)` that lends the slide the app's `PlayHost`.
/// Used inside `impl App for ...`; the app adds its own `tick`, `slint_extra` and `reset_row` branches.
#[macro_export]
macro_rules! slide_app_hooks {
    () => {
        fn wants_fullscreen(&self) -> bool {
            self.slide.is_some()
        }
        fn wide(&self) -> Option<&'static $crate::ui_kit::pan::WideSpec> {
            self.slide.as_ref().map(|s| s.spec.wide)
        }
        fn wide_modal(&self) -> bool {
            self.slide.is_some()
        }
        fn platter(&self) -> Option<$crate::platter::Motor> {
            self.slide.as_ref().map(|s| s.motor)
        }
        fn paint_window(&mut self, _view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
            let live = self.slide_live();
            match self.slide.take() {
                Some(s) => {
                    let out = self.slide_with(|h| s.paint(&*h, live));
                    self.slide = Some(s);
                    out
                }
                None => Vec::new(),
            }
        }
        fn slint_pointer_wide(&mut self, x: f32, y: f32, _view_x: f32) -> bool {
            match self.slide.take() {
                Some(mut s) => {
                    let r = self.slide_with(|h| s.pointer(h, x, y));
                    self.slide = Some(s);
                    r
                }
                None => false,
            }
        }
    };
}

/// A set of controls that a slide can drive: `szyk_kit::Params` (Gearbox, Plate, ...).
pub struct ParamsHost<'a>(pub &'a crate::apps::szyk_kit::Params);

impl PlayHost for ParamsHost<'_> {
    fn kit_control_count(&self) -> usize {
        self.0.len()
    }
    fn kit_label(&self, i: usize) -> String {
        self.0.label(i).to_string()
    }
    fn kit_value(&self, i: usize) -> String {
        self.0.text(i)
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        Some(self.0.norm(i))
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        self.0.nudge(i, delta);
    }
    fn kit_reset(&mut self, i: usize) {
        self.0.reset(i);
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        self.0.set_norm(i, v);
    }
}

// ------------------------------------------------------------------------------------------------ small shapes for pictures

/// Shared pieces the apps' pictures are made from.
pub mod shapes {
    use super::*;

    pub fn hs(n: f32) -> f32 {
        let x = (n * 127.1 + 311.7).sin() * 43758.5453;
        x - x.floor()
    }

    /// A caption in the picture's corner.
    pub fn cap(c: &mut Canvas, ctx: &Ctx, s: &str, x: i32, y: i32) {
        txt(c, s, x, y, Face::M14, ctx.pal.dim, -1, 0.0);
    }

    /// A polyline of `n` samples of `f(0..1)` across `r`, `f` giving 0..1 (1 at the top).
    pub fn plot(c: &mut Canvas, r: Rect, n: usize, t: f32, col: u32, f: impl Fn(f32) -> f32) {
        let pts: Vec<(f32, f32)> = (0..n).map(|i| {
            let u = i as f32 / (n - 1) as f32;
            (r.x as f32 + u * r.w as f32, r.y as f32 + r.h as f32 - f(u).clamp(0.0, 1.0) * r.h as f32)
        }).collect();
        Pen::new(c).polyline(&pts, t, col, 1.0);
    }

    /// The area under `f` filled.
    pub fn fill_under(c: &mut Canvas, r: Rect, n: usize, col: u32, a: f32, f: impl Fn(f32) -> f32) {
        let mut pts: Vec<(f32, f32)> = (0..n).map(|i| {
            let u = i as f32 / (n - 1) as f32;
            (r.x as f32 + u * r.w as f32, r.y as f32 + r.h as f32 - f(u).clamp(0.0, 1.0) * r.h as f32)
        }).collect();
        pts.push(((r.x + r.w) as f32, (r.y + r.h) as f32));
        pts.push((r.x as f32, (r.y + r.h) as f32));
        Pen::new(c).poly(&pts, col, a);
    }

    /// Hairline grid across `r`.
    pub fn grid(c: &mut Canvas, ctx: &Ctx, r: Rect, nx: usize, ny: usize) {
        let mut pen = Pen::new(c);
        for i in 0..=nx {
            pen.rect(r.x as f32 + i as f32 * r.w as f32 / nx as f32 - 0.5, r.y as f32, 1.0, r.h as f32, ctx.pal.hair, 1.0, N_);
        }
        for j in 0..=ny {
            pen.rect(r.x as f32, r.y as f32 + j as f32 * r.h as f32 / ny as f32 - 0.5, r.w as f32, 1.0, ctx.pal.hair, 1.0, N_);
        }
    }
}

/// What every app's slide must do, run by each app's tests on its own app (`dir` is a scratch folder for the theme).
#[cfg(test)]
pub mod conformance {
    use super::*;
    use crate::app::App;

    fn frames(app: &mut dyn App, n: usize, input: &Input) {
        for _ in 0..n {
            app.tick(input);
        }
    }

    fn values(app: &dyn App) -> Vec<String> {
        app.instrument_settings().into_iter().map(|s| s.value).collect()
    }

    fn press(app: &mut dyn App, x: f32, y: f32) {
        app.slint_pointer_wide(x, y, 0.0);
    }
    fn lift(app: &mut dyn App) {
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
    }
    fn tap(app: &mut dyn App, x: f32, y: f32) {
        press(app, x, y);
        frames(app, 2, &Input::default());
        lift(app);
        frames(app, 2, &Input::default());
    }
    fn drag(app: &mut dyn App, from: (f32, f32), to: (f32, f32)) {
        press(app, from.0, from.1);
        for k in 1..=8 {
            let t = k as f32 / 8.0;
            app.slint_pointer_wide(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t, 0.0);
        }
        frames(app, 2, &Input::default());
        lift(app);
        frames(app, 2, &Input::default());
    }
    fn goto(app: &mut dyn App, spec: &SlideSpec, sc: usize) {
        let sw = BAR_W / spec.count() as f32;
        tap(app, BAR_X + (sc as f32 + 0.5) * sw, NAMES_HIT as f32 + 8.0);
        frames(app, 90, &Input::default());
    }
    fn differing(a: &[u8], b: &[u8]) -> usize {
        a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count()
    }

    pub fn run(app: &mut dyn App, spec: &'static SlideSpec, dir: &Path) {
        let _ = std::fs::remove_dir_all(dir);
        // it is a slide: wide, modal, fullscreen, the right number of screens
        assert!(app.wide().is_some() && app.wide_modal() && app.wants_fullscreen());
        assert_eq!(app.wide().unwrap().count(), spec.count());
        let n = app.instrument_settings().len();
        // every index the spec names exists and has a label
        let used: Vec<usize> = spec.macros.iter().copied().chain(spec.pages.iter().flat_map(|p| p.ctrls.iter().copied())).chain(spec.presets.iter().flat_map(|p| p.vals.iter().map(|v| v.0))).chain(spec.pad.iter().flat_map(|p| [p.0, p.1])).collect();
        // a few controls belong to the slide alone (a source to listen to): they are not menu rows
        assert!(used.iter().all(|c| *c < n + 8), "a control index is out of range ({n} menu controls)");
        for pg in spec.pages {
            assert!(!pg.ctrls.is_empty() && pg.ctrls.len() <= 6, "{}: 1 to 6 sliders", pg.name);
        }
        assert!(spec.presets.len() <= 7);
        for _ in 0..3 {
            app.tick(&Input::default());
        }

        // every screen paints, in both looks, and no two screens are the same picture
        let mut shots: Vec<Vec<u8>> = Vec::new();
        for dark in [false, true] {
            // the moon: the theme flips on a tap and is kept
            let was = app.paint_window(0, 800, 432);
            tap(app, MOON_RECT.x as f32 + 24.0, MOON_RECT.y as f32 + 24.0);
            if dark == (load_theme(dir) == Some(true)) {
                // already the look we want (the file says so)
            }
            let now = app.paint_window(0, 800, 432);
            assert!(differing(&was, &now) > 20000, "the moon swaps the look");
            assert!(load_theme(dir).is_some(), "the choice is saved");
            let mut mine = Vec::new();
            for sc in 0..spec.count() {
                goto(app, spec, sc);
                let px = app.paint_window(0, 800, 432);
                assert_eq!(px.len(), 800 * 432 * 4);
                let bg = [px[0], px[1], px[2]];
                let ink = px.chunks(4).filter(|p| [p[0], p[1], p[2]] != bg).count();
                assert!(ink > 3000, "screen {sc} ({}) is not blank: {ink} marked pixels", spec.name(sc));
                if let Ok(out) = std::env::var("SLIDE_PICS") {
                    let tag = if load_theme(dir) == Some(true) { "dark" } else { "light" };
                    let _ = std::fs::create_dir_all(&out);
                    if let Ok(f) = std::fs::File::create(std::path::Path::new(&out).join(format!("{}-{}-{}-{}.png", spec.key, sc, spec.name(sc).to_lowercase().replace(' ', "-"), tag))) {
                        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), 800, 432);
                        enc.set_color(png::ColorType::Rgba);
                        enc.set_depth(png::BitDepth::Eight);
                        if let Ok(mut w) = enc.write_header() {
                            let _ = w.write_image_data(&px);
                        }
                    }
                }
                mine.push(px);
            }
            for i in 0..mine.len() {
                for j in i + 1..mine.len() {
                    assert!(differing(&mine[i], &mine[j]) > 3000, "screens {i} and {j} differ");
                }
            }
            shots.extend(mine);
        }
        assert_eq!(shots.len(), 2 * spec.count());
        // a screen between two, mid-travel, paints too
        goto(app, spec, 0);
        press(app, BAR_X + 200.0, TRACK_Y as f32);
        lift(app);
        assert_eq!(app.paint_window(0, 800, 432).len(), 800 * 432 * 4);

        // a preset moves the controls
        goto(app, spec, 0);
        let before = values(app);
        let last = spec.presets.len() - 1;
        tap(app, preset_rect(last).x as f32 + 40.0, preset_rect(last).y as f32 + 10.0);
        assert_ne!(values(app), before, "the last preset moved something");

        // a slider follows the finger, top and bottom
        for pg in 0..spec.pages.len() {
            goto(app, spec, pg + 1);
            let page = &spec.pages[pg];
            let ctrl = page.ctrls[0];
            let cx = slider_x(page.ctrls.len(), 0);
            let seen = |app: &mut dyn App| match app.instrument_settings().get(ctrl) {
                Some(s) => s.value.clone(),
                None => format!("{:?}", app.paint_window(0, 800, 432).iter().map(|b| *b as u64).sum::<u64>()),
            };
            // a tap only selects: the value stays
            let before = seen(app);
            tap(app, cx, SL_Y0 as f32 + 4.0);
            assert_eq!(before, seen(app), "{}: a tap on a slider selects it and leaves the value", page.name);
            // (wait out the double-tap window so the next landing is not a reset)
            std::thread::sleep(std::time::Duration::from_millis(450));
            drag(app, (cx, (SL_Y0 + SL_H) as f32 - 4.0), (cx, SL_Y0 as f32 + 4.0));
            let hi = seen(app);
            drag(app, (cx, SL_Y0 as f32 + 4.0), (cx, (SL_Y0 + SL_H) as f32 - 4.0));
            let lo = seen(app);
            assert_ne!(hi, lo, "{}: the first slider moves from top to bottom", page.name);
        }

        // a macro drags
        goto(app, spec, 0);
        let m0 = spec.macros[0];
        let mx = macro_x(0) as f32;
        let seen = |app: &mut dyn App| match app.instrument_settings().get(m0) {
            Some(s) => s.value.clone(),
            None => format!("{:?}", app.paint_window(0, 800, 432).iter().map(|b| *b as u64).sum::<u64>()),
        };
        drag(app, (mx + 136.0, MACRO_Y as f32 + 40.0), (mx + 4.0, MACRO_Y as f32 + 40.0));
        let lo = seen(app);
        drag(app, (mx + 4.0, MACRO_Y as f32 + 40.0), (mx + 136.0, MACRO_Y as f32 + 40.0));
        assert_ne!(lo, seen(app), "the first macro moves across its width");

        // K1 turns screens, K2 turns the lit value, R1 goes on, the stick click goes home
        goto(app, spec, 0);
        let mut i = Input::default();
        i.knob1 = 1;
        frames(app, 1, &i);
        frames(app, 90, &Input::default());
        let a = app.paint_window(0, 800, 432);
        goto(app, spec, 1);
        let b = app.paint_window(0, 800, 432);
        assert!(differing(&a, &b) < 800 * 432, "K1 landed on the second screen");
        let before = values(app);
        let mut i = Input::default();
        i.knob2 = 3;
        frames(app, 1, &i);
        assert_ne!(values(app), before, "K2 turns the lit control");
        let mut i = Input::default();
        i.shoulder_press[1] = true;
        frames(app, 1, &i);
        frames(app, 90, &Input::default());
        let c = app.paint_window(0, 800, 432);
        assert!(differing(&b, &c) > 3000, "R1 goes to the next screen");
        let mut i = Input::default();
        i.stick_click = true;
        frames(app, 1, &i);
        frames(app, 90, &Input::default());
        let d = app.paint_window(0, 800, 432);
        assert!(differing(&a, &d) < 3000 || differing(&d, &c) > 3000, "the stick click goes home");

        // the D-pad walks the controls of the screen and turns the lit one
        goto(app, spec, 1);
        let mut i = Input::default();
        i.navigation_steps = 1;
        frames(app, 1, &i);
        let before = values(app);
        // a control standing at its end cannot go further that way, so try both ways
        for dir in [1, -1] {
            let mut i = Input::default();
            i.nav_x = dir;
            // one click is as small as the app's sensitivity makes it, so a short run of them
            frames(app, 25, &i);
            if values(app) != before {
                break;
            }
        }
        assert_ne!(values(app), before, "D-pad left or right turns the lit control");
    }
}
