//! Beads' picture: one slide of ten screens of 800 px (HOME, INPUTS, QUALITY, GRAINS, RANDOM, MIX, THROWS, ROUTES,
//! MOMENTS, BUFFER) in two themes, light (blue) and dark (red). The look is the mock `beads-mockup.html`: the cloud,
//! five macros, a slider page for each of the module's groups and the four pages of the play surface.
//!
//! This file has the palettes, the anti-aliased pen every shape is drawn with (blended flat colours, exact edge
//! coverage, screen blending in dark and multiply in light for the grains), the geometry and the hit zones the touch
//! and the tests read, and the cloud's grain tracker. `draw.rs` paints the screens, `touch.rs` is the finger, the
//! platter and the hardware.

use super::*;
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::wide_kit::Rect;

pub const W: i32 = 800;
pub const H: i32 = 432;
pub const N: usize = 10;
pub const MAX_SCROLL: f32 = ((N - 1) as i32 * W) as f32;

pub const S_HOME: usize = 0;
pub const S_INPUTS: usize = 1;
pub const S_QUALITY: usize = 2;
pub const S_GRAINS: usize = 3;
pub const S_RANDOM: usize = 4;
pub const S_MIX: usize = 5;
pub const S_THROWS: usize = 6;
pub const S_ROUTES: usize = 7;
pub const S_MOMENTS: usize = 8;
pub const S_BUFFER: usize = 9;
pub const NAMES: [&str; N] = ["HOME", "INPUTS", "QUALITY", "GRAINS", "RANDOM", "MIX", "THROWS", "ROUTES", "MOMENTS", "BUFFER"];

static PANELS: [Panel; N] = [
    Panel { name: "HOME", width: W },
    Panel { name: "INPUTS", width: W },
    Panel { name: "QUALITY", width: W },
    Panel { name: "GRAINS", width: W },
    Panel { name: "RANDOM", width: W },
    Panel { name: "MIX", width: W },
    Panel { name: "THROWS", width: W },
    Panel { name: "ROUTES", width: W },
    Panel { name: "MOMENTS", width: W },
    Panel { name: "BUFFER", width: W },
];
/// Ten screens of 800 px, no gap, no margin: nothing of a neighbour shows at rest.
pub static SPEC: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

/// The rule under a screen's header, the bar and its parts (window pixels).
pub const RULE_Y: i32 = 88;
pub const BAR_RULE: i32 = 358;
pub const READOUT_Y: i32 = 376;
pub const TRACK_Y: i32 = 388;
pub const NAME_Y: i32 = 424;
/// A press at or below this is on the bar (above the names it takes the thumb, on the names it jumps).
pub const BAR_HIT: i32 = 378;
pub const NAMES_HIT: i32 = 404;
pub const BAR_X: f32 = 24.0;
pub const BAR_W: f32 = 752.0;
/// The half-moon (theme) key.
pub const MOON_X: f32 = 763.0;
pub const MOON_Y: f32 = 75.0;
pub const MOON_RECT: Rect = Rect::new(739, 51, 48, 48);

/// The cloud on HOME.
pub const CX0: f32 = 24.0;
pub const CX1: f32 = 776.0;
pub const CY0: f32 = 96.0;
pub const CY1: f32 = 262.0;
pub const MACRO_Y: i32 = 268;
/// A slider's track on the slider pages.
pub const SL_Y0: i32 = 100;
pub const SL_H: i32 = 170;

pub const MEDIA_NAMES: [&str; 4] = ["DIRTY TAPE", "CLEAN TAPE", "VINTAGE DIGITAL", "DIGITAL"];
pub const MEDIA_SUB: [&str; 4] = ["DARK, WOBBLY", "SOFT, STEADY", "GRITTY, ALIASED", "CLEAN, EXACT"];
pub const MEDIA_LED: [u32; 4] = [0x800030, 0xff9000, 0x00ffc0, 0xc0c0d0];
/// What the pitch slider can say (the snap steps of the knob law), lowest first.
pub const PSNAP: [i32; 13] = [-24, -12, -7, -4, -3, -1, 0, 1, 3, 4, 7, 12, 24];

/// The six presets of HOME: name, time, size, density, pitch, shape, dry/wet, feedback, reverb, then the four random
/// amounts (time, size, pitch, shape). Pitch is in the mockup's 13 steps (0 to 1), the rest are the knob positions.
pub const PRESETS: [(&str, [f32; 12]); 6] = [
    ("SMEAR", [0.35, 0.7, 0.55, 0.5, 0.6, 0.5, 0.45, 0.4, 0.55, 0.6, 0.5, 0.5]),
    ("SHIMMER", [0.5, 0.45, 0.7, 0.9, 0.55, 0.6, 0.5, 0.7, 0.5, 0.5, 0.6, 0.55]),
    ("DUST", [0.6, 0.12, 0.35, 0.5, 0.1, 0.7, 0.3, 0.2, 0.75, 0.7, 0.6, 0.5]),
    ("STUTTER", [0.15, 0.2, 0.9, 0.5, 0.0, 0.9, 0.2, 0.1, 0.5, 0.5, 0.5, 0.5]),
    ("RAIN", [0.7, 0.18, 0.8, 0.64, 0.45, 0.6, 0.4, 0.5, 0.7, 0.6, 0.7, 0.6]),
    ("FREEZE PAD", [0.45, 0.85, 0.6, 0.5, 0.6, 0.85, 0.6, 0.7, 0.5, 0.55, 0.5, 0.5]),
];

/// The eight places a route can point, in the order of the play kit's controls 0 to 7.
pub const TARGETS: [(Selection, &str); 8] = [
    (Selection::Time, "TIME"),
    (Selection::Size, "SIZE"),
    (Selection::Density, "DENSITY"),
    (Selection::Pitch, "PITCH"),
    (Selection::Shape, "SHAPE"),
    (Selection::Feedback, "FEEDBACK"),
    (Selection::DryWet, "DRY/WET"),
    (Selection::Reverb, "REVERB"),
];
pub const ROUTE_ROWS: [&str; 4] = ["STICK X", "STICK Y", "HAND L", "HAND R"];
/// The throws' words: name and what it does.
pub const THROWS: [(&str, &str); 8] = [
    ("FREEZE", "HOLD THE LOOP"),
    ("DELAY", "SIZE TO MAX"),
    ("REVERSE", "SIZE LOW"),
    ("SCATTER", "TIME RANDOM UP"),
    ("SPRAY", "PITCH RANDOM UP"),
    ("FEEDBACK", "TO 85%"),
    ("OCT UP", "+12 ST"),
    ("OCT DN", "-12 ST"),
];
/// The eight values a moment's thumbnail shows, as indices of the play kit's controls.
pub const THUMB: [usize; 8] = [0, 1, 2, 3, 4, 6, 5, 7];

// ------------------------------------------------------------------------------------------------ palettes

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pal {
    pub dark: bool,
    pub bg: u32,
    pub fg: u32,
    pub dim: u32,
    pub hair: u32,
    pub acc: u32,
    pub acc2: u32,
    pub card: u32,
    pub card2: u32,
    pub chip: u32,
    pub chip_t: u32,
    pub on: u32,
    pub on_t: u32,
    pub mid: u32,
    pub core: u32,
}

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf4f0e6, fg: 0x14213d, dim: 0x6a7284, hair: 0xd8d2c0, acc: 0x1d4fd6, acc2: 0xd6402b, card: 0xe9e3d1, card2: 0xddd6c0, chip: 0xe6dfcc, chip_t: 0x14213d, on: 0x1d4fd6, on_t: 0xf4f0e6, mid: 0x7a3fb0, core: 0x14213d };
pub const DARK: Pal = Pal { dark: true, bg: 0x000000, fg: 0xffffff, dim: 0x8a8a8a, hair: 0x1c1c1c, acc: 0xff2a1f, acc2: 0x6f9bff, card: 0x0d0d0d, card2: 0x1a1a1a, chip: 0x141414, chip_t: 0xcfcfcf, on: 0xff2a1f, on_t: 0x000000, mid: 0xc08cff, core: 0xffffff };

pub fn pal(dark: bool) -> Pal {
    if dark {
        DARK
    } else {
        LIGHT
    }
}

impl Pal {
    /// The grains' blend: screen on black, multiply on paper.
    pub fn blend(&self) -> Bl {
        if self.dark {
            Bl::Screen
        } else {
            Bl::Multiply
        }
    }
}

// ------------------------------------------------------------------------------------------------ the pen

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bl {
    Normal,
    Screen,
    Multiply,
}

fn blend(d: u32, s: u32, bl: Bl) -> u32 {
    let ch = |sh: u32| {
        let (d, s) = (((d >> sh) & 255) as f32, ((s >> sh) & 255) as f32);
        let v = match bl {
            Bl::Normal => s,
            Bl::Screen => 255.0 - (255.0 - d) * (255.0 - s) / 255.0,
            Bl::Multiply => d * s / 255.0,
        };
        v.round().clamp(0.0, 255.0) as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// Every shape of the picture goes through this: a flat colour at an alpha, blended with what is under it, the edge
/// pixels carrying the exact fraction of the shape that covers them.
pub struct Pen<'a> {
    pub c: &'a mut Canvas,
    pub clip: (i32, i32, i32, i32),
}

impl<'a> Pen<'a> {
    pub fn new(c: &'a mut Canvas) -> Pen<'a> {
        let (w, h) = (c.w, c.h);
        Pen { c, clip: (0, 0, w, h) }
    }

    pub fn px(&mut self, x: i32, y: i32, col: u32, a: f32, bl: Bl) {
        if a <= 0.002 || x < self.clip.0 || y < self.clip.1 || x >= self.clip.2 || y >= self.clip.3 {
            return;
        }
        match bl {
            Bl::Normal => self.c.put(x, y, col, a),
            _ => {
                let d = self.c.get(x, y);
                self.c.put(x, y, blend(d, col, bl), a);
            }
        }
    }

    /// A rectangle at fractional coordinates: each edge pixel gets the exact share it covers.
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, col: u32, a: f32, bl: Bl) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        for yy in (y.floor() as i32)..((y + h).ceil() as i32) {
            let cy = ((yy + 1) as f32).min(y + h) - (yy as f32).max(y);
            if cy <= 0.0 {
                continue;
            }
            for xx in (x.floor() as i32)..((x + w).ceil() as i32) {
                let cx = ((xx + 1) as f32).min(x + w) - (xx as f32).max(x);
                if cx > 0.0 {
                    self.px(xx, yy, col, cx * cy * a, bl);
                }
            }
        }
    }

    pub fn disc(&mut self, cx: f32, cy: f32, r: f32, col: u32, a: f32, bl: Bl) {
        let (y0, y1) = (((cy - r - 1.0) as i32).max(self.clip.1), ((cy + r + 2.0) as i32).min(self.clip.3));
        let (x0, x1) = (((cx - r - 1.0) as i32).max(self.clip.0), ((cx + r + 2.0) as i32).min(self.clip.2));
        for yy in y0..y1 {
            for xx in x0..x1 {
                let d = ((xx as f32 + 0.5 - cx).powi(2) + (yy as f32 + 0.5 - cy).powi(2)).sqrt() - r;
                self.px(xx, yy, col, (0.5 - d).clamp(0.0, 1.0) * a, bl);
            }
        }
    }

    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, t: f32, col: u32, a: f32, bl: Bl) {
        let pad = r + t + 2.0;
        let (y0, y1) = (((cy - pad) as i32).max(self.clip.1), ((cy + pad) as i32).min(self.clip.3));
        let (x0, x1) = (((cx - pad) as i32).max(self.clip.0), ((cx + pad) as i32).min(self.clip.2));
        for yy in y0..y1 {
            for xx in x0..x1 {
                let d = ((xx as f32 + 0.5 - cx).powi(2) + (yy as f32 + 0.5 - cy).powi(2)).sqrt() - r;
                self.px(xx, yy, col, (0.5 - (d.abs() - t / 2.0)).clamp(0.0, 1.0) * a, bl);
            }
        }
    }

    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, t: f32, col: u32, a: f32, bl: Bl) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let l2 = (dx * dx + dy * dy).max(1e-6);
        let pad = t + 2.0;
        let (ya, yb) = (((y0.min(y1) - pad) as i32).max(self.clip.1), ((y0.max(y1) + pad) as i32).min(self.clip.3));
        let (xa, xb) = (((x0.min(x1) - pad) as i32).max(self.clip.0), ((x0.max(x1) + pad) as i32).min(self.clip.2));
        for yy in ya..yb {
            for xx in xa..xb {
                let (px, py) = (xx as f32 + 0.5 - x0, yy as f32 + 0.5 - y0);
                let u = ((px * dx + py * dy) / l2).clamp(0.0, 1.0);
                let d = ((px - u * dx).powi(2) + (py - u * dy).powi(2)).sqrt() - t / 2.0;
                self.px(xx, yy, col, (0.5 - d).clamp(0.0, 1.0) * a, bl);
            }
        }
    }

    /// A horizontal dashed line (a dash and a gap, in pixels).
    pub fn dashed(&mut self, x0: f32, x1: f32, y: f32, dash: f32, gap: f32, t: f32, col: u32, a: f32) {
        let mut x = x0;
        while x < x1 {
            self.rect(x, y - t / 2.0, dash.min(x1 - x), t, col, a, Bl::Normal);
            x += dash + gap;
        }
    }

    pub fn polyline(&mut self, pts: &[(f32, f32)], t: f32, col: u32, a: f32) {
        for w in pts.windows(2) {
            self.line(w[0].0, w[0].1, w[1].0, w[1].1, t, col, a, Bl::Normal);
        }
    }

    /// An arc of a ring from angle `a0` to `a1` (radians, 0 at the right, clockwise on screen), round ends.
    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, t: f32, a0: f32, a1: f32, col: u32) {
        let n = (((a1 - a0).abs() * r / 2.0).ceil() as usize).max(2);
        let at = |k: f32| (cx + r * k.cos(), cy + r * k.sin());
        let mut prev = at(a0);
        for i in 1..=n {
            let q = at(a0 + (a1 - a0) * i as f32 / n as f32);
            self.line(prev.0, prev.1, q.0, q.1, t, col, 1.0, Bl::Normal);
            prev = q;
        }
        let s = at(a0);
        self.disc(s.0, s.1, t / 2.0, col, 1.0, Bl::Normal);
        self.disc(prev.0, prev.1, t / 2.0, col, 1.0, Bl::Normal);
    }

    /// A filled polygon (even-odd), the edges covered exactly across and by four sub-scanlines down.
    pub fn poly(&mut self, pts: &[(f32, f32)], col: u32, alpha: f32) {
        if pts.len() < 3 || alpha <= 0.0 {
            return;
        }
        let (mut y0, mut y1, mut x0, mut x1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for p in pts {
            y0 = y0.min(p.1);
            y1 = y1.max(p.1);
            x0 = x0.min(p.0);
            x1 = x1.max(p.0);
        }
        let (ya, yb) = ((y0.floor() as i32).max(self.clip.1), (y1.ceil() as i32).min(self.clip.3));
        let (xa, xb) = ((x0.floor() as i32).max(self.clip.0), (x1.ceil() as i32).min(self.clip.2));
        if xb <= xa || yb <= ya {
            return;
        }
        const SUB: usize = 4;
        let mut cov = vec![0.0f32; (xb - xa) as usize];
        let mut xs: Vec<f32> = Vec::with_capacity(pts.len());
        for y in ya..yb {
            cov.iter_mut().for_each(|v| *v = 0.0);
            for s in 0..SUB {
                let sy = y as f32 + (s as f32 + 0.5) / SUB as f32;
                xs.clear();
                for i in 0..pts.len() {
                    let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                    if (a.1 <= sy && b.1 > sy) || (b.1 <= sy && a.1 > sy) {
                        xs.push(a.0 + (sy - a.1) / (b.1 - a.1) * (b.0 - a.0));
                    }
                }
                xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                for pair in xs.chunks_exact(2) {
                    let (l, r) = (pair[0].max(xa as f32), pair[1].min(xb as f32));
                    if r <= l {
                        continue;
                    }
                    for px in (l.floor() as i32)..(r.ceil() as i32) {
                        let (cl, cr) = ((px as f32).max(l), ((px + 1) as f32).min(r));
                        cov[(px - xa) as usize] += (cr - cl) / SUB as f32;
                    }
                }
            }
            for (k, v) in cov.iter().enumerate() {
                if *v > 0.004 {
                    self.px(xa + k as i32, y, col, v.min(1.0) * alpha, Bl::Normal);
                }
            }
        }
    }
}

/// Text with its baseline at `y`; `align` -1 left, 0 centre, 1 right.
pub fn txt(c: &mut Canvas, s: &str, x: i32, y: i32, face: Face, col: u32, align: i8, track: f32) -> i32 {
    ui_kit::text(c, s, x, y, face, col, align, track)
}

use crate::ui_kit::{self, Face};

// ------------------------------------------------------------------------------------------------ what the picture shows

/// Everything one frame of the picture reads from the app.
pub struct Model<'a> {
    pub pal: Pal,
    pub pots: [f32; NUM_POTS],
    pub gain: u32,
    pub freeze: bool,
    pub media: usize,
    pub seed_locked: bool,
    pub seed_on: bool,
    pub view: &'a View,
    /// IN L and IN R: the bus index, or `NO_SOURCE`.
    pub src: [usize; 2],
    /// The sources a row can show (the bus's live names, never Beads' own), as (bus index, name).
    pub sources: Vec<(usize, String)>,
    pub src_top: [usize; 2],
    pub routes: [Option<usize>; 4],
    /// Where the hands are (the real sensors, or the finger standing in for one).
    pub hands: [f32; 2],
    pub thr: Option<usize>,
    pub moments: [Option<[f32; 8]>; 8],
    pub mom_on: Option<usize>,
    pub lit: Selection,
    pub preset: usize,
    pub scroll: f32,
    pub secs: f32,
    pub status: &'a str,
    pub tracker: &'a Tracker,
}

impl Model<'_> {
    pub fn pot(&self, i: usize) -> f32 {
        self.pots[i]
    }
    pub fn mode_name(&self) -> &'static str {
        if self.pots[POT_SIZE] > 0.99 {
            "DELAY"
        } else if self.src[0] == crate::audio_bus::NO_SOURCE && self.src[1] == crate::audio_bus::NO_SOURCE {
            "SYNTH"
        } else {
            MEDIA_NAMES[self.media % 4]
        }
    }
    pub fn stereo(&self) -> bool {
        self.src[0] != crate::audio_bus::NO_SOURCE && self.src[1] != crate::audio_bus::NO_SOURCE
    }
    pub fn buffer_s(&self) -> f32 {
        self.view.buffer_seconds.max(0.1)
    }
}

/// The position 0 to 1 of a selection.
pub fn norm_of(m: &Model, sel: Selection) -> f32 {
    match sel {
        Selection::Gain => m.gain as f32 / 255.0,
        _ => sel.pot().map(|p| m.pots[p]).unwrap_or(0.0),
    }
}

pub fn label_of(sel: Selection) -> &'static str {
    match sel {
        Selection::Time => "TIME",
        Selection::Size => "SIZE",
        Selection::Density => "DENSITY",
        Selection::Pitch => "PITCH",
        Selection::Shape => "SHAPE",
        Selection::Feedback => "FEEDBACK",
        Selection::DryWet => "DRY/WET",
        Selection::Reverb => "REVERB",
        Selection::Gain => "INPUT GAIN",
        Selection::TimeAmt => "TIME RANDOM",
        Selection::SizeAmt => "SIZE RANDOM",
        Selection::PitchAmt => "PITCH RANDOM",
        Selection::ShapeAmt => "SHAPE RANDOM",
        Selection::Freeze => "FREEZE",
        Selection::Quality => "QUALITY",
        Selection::SourceL => "IN L",
        Selection::SourceR => "IN R",
    }
}

/// The grains per second DENSITY makes with no seed cable (0 at the centre: seed only).
pub fn density_rate(d: f32) -> f32 {
    const MAX_HZ: f32 = 130.812_78;
    if d < 0.48 {
        MAX_HZ * 2f32.powf(-d * 16.0)
    } else if d > 0.52 {
        0.5 * MAX_HZ * 2f32.powf(-(1.0 - d) * 16.0)
    } else {
        0.0
    }
}

/// What a selection says, in few characters (the module's own laws).
pub fn val(m: &Model, sel: Selection) -> String {
    let p = |i: usize| m.pots[i];
    match sel {
        Selection::Time => format!("{:.1} s", m.buffer_s() * p(POT_TIME)),
        Selection::Size => {
            if p(POT_SIZE) > 0.99 {
                return "delay".into();
            }
            let (s, rev) = grain_seconds(p(POT_SIZE));
            let t = if s >= 1.0 { format!("{s:.1} s") } else { format!("{:.0} ms", s * 1000.0) };
            if rev {
                format!("{t} rev")
            } else {
                t
            }
        }
        Selection::Density => {
            let d = p(POT_DENSITY);
            let r = density_rate(d);
            if d >= 0.48 && d <= 0.52 {
                "seed".into()
            } else {
                format!("{}{:.1}/s", if d > 0.52 { "~" } else { "" }, r)
            }
        }
        Selection::Pitch => {
            let st = pitch_semitones(p(POT_PITCH)).round() as i32;
            if st > 0 {
                format!("+{st} st")
            } else {
                format!("{st} st")
            }
        }
        Selection::Shape => shape_name(p(POT_SHAPE)).to_uppercase(),
        Selection::Feedback | Selection::DryWet | Selection::Reverb => format!("{:.0}%", p(sel.pot().unwrap_or(0)) * 100.0),
        Selection::Gain => gain_text(m.gain),
        Selection::TimeAmt | Selection::SizeAmt | Selection::ShapeAmt | Selection::PitchAmt => {
            let a = attenurandomizer(p(sel.pot().unwrap_or(0)));
            if a == 0.0 {
                "off".into()
            } else if a > 0.0 {
                format!("+{:.0}%", a * 100.0)
            } else {
                format!("-{:.0}%", -a * 100.0)
            }
        }
        Selection::Freeze => if m.freeze { "on" } else { "off" }.into(),
        Selection::Quality => MEDIA_NAMES[m.media % 4].into(),
        Selection::SourceL | Selection::SourceR => String::new(),
    }
}

/// The knob position that makes the pitch law sit on `st` semitones (one of `PSNAP`), in the middle of its plateau.
pub fn pitch_norm_for(st: i32) -> f32 {
    const INT: [i32; 7] = [0, 1, 3, 4, 7, 12, 24];
    let k = INT.iter().position(|v| *v == st.abs()).unwrap_or(0);
    let d = if k == 6 { 6.0 } else { k as f32 + 0.12 };
    let detune = (d / 6.0).min(1.0);
    0.5 + 0.5 * detune * if st < 0 { -1.0 } else { 1.0 }
}

/// The step of `PSNAP` nearest to a height on the cloud's pitch axis (0 at the top, 1 at the bottom).
pub fn pitch_step_at(fy: f32) -> i32 {
    let st = ((0.5 - fy) / 0.45 * 24.0).clamp(-24.0, 24.0);
    *PSNAP.iter().min_by(|a, b| (**a as f32 - st).abs().partial_cmp(&(**b as f32 - st).abs()).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(&0)
}

/// The controls of a screen in the order the D-pad walks them.
pub fn lit_list(sc: usize) -> Vec<Selection> {
    match sc {
        S_HOME => vec![Selection::Time, Selection::Size, Selection::Density, Selection::Pitch, Selection::DryWet],
        S_INPUTS => vec![Selection::Gain],
        S_GRAINS => vec![Selection::Density, Selection::Time, Selection::Size, Selection::Shape, Selection::Pitch],
        S_RANDOM => vec![Selection::TimeAmt, Selection::SizeAmt, Selection::PitchAmt, Selection::ShapeAmt],
        S_MIX => vec![Selection::Feedback, Selection::DryWet, Selection::Reverb],
        S_BUFFER => vec![Selection::Time],
        _ => vec![],
    }
}

/// A slider page's sliders, left to right.
pub fn page_sliders(sc: usize) -> &'static [(Selection, &'static str)] {
    match sc {
        S_GRAINS => &[(Selection::Density, "DENSITY"), (Selection::Time, "TIME"), (Selection::Size, "SIZE"), (Selection::Shape, "SHAPE"), (Selection::Pitch, "PITCH")],
        S_RANDOM => &[(Selection::TimeAmt, "TIME"), (Selection::SizeAmt, "SIZE"), (Selection::PitchAmt, "PITCH"), (Selection::ShapeAmt, "SHAPE")],
        S_MIX => &[(Selection::Feedback, "FEEDBACK"), (Selection::DryWet, "DRY/WET"), (Selection::Reverb, "REVERB")],
        _ => &[],
    }
}

/// The x of the centre of slider `i` of `n` on a slider page.
pub fn col_x(n: usize, i: usize) -> f32 {
    let sp = (520.0 / n as f32).min(84.0);
    250.0 + sp * (i as f32 + 0.5) + if n < 5 { (5 - n) as f32 * sp * 0.25 } else { 0.0 }
}

pub fn macro_x(i: usize) -> i32 {
    24 + i as i32 * 154
}
pub const MACROS: [Selection; 5] = [Selection::Time, Selection::Size, Selection::Density, Selection::Pitch, Selection::DryWet];

pub fn preset_rect(i: usize) -> Rect {
    Rect::new(24 + i as i32 * 102, 52, 96, 26)
}
pub const FREEZE_CHIP: Rect = Rect::new(468, 10, 108, 28);
pub const SEED_CHIP: Rect = Rect::new(584, 10, 92, 28);
pub const QUALITY_CHIP: Rect = Rect::new(684, 10, 92, 28);
pub const SEED_PAD: Rect = Rect::new(24, 98, 212, 140);
pub fn throw_rect(i: usize) -> Rect {
    Rect::new(260 + (i % 4) as i32 * 126, 98 + (i / 4) as i32 * 96, 118, 84)
}
pub fn route_rect(row: usize, i: usize) -> Rect {
    Rect::new(140 + i as i32 * 79, 98 + row as i32 * 44, 74, 38)
}
pub const HAND_X0: f32 = 140.0;
pub const HAND_W: f32 = 600.0;
pub fn hand_y(side: usize) -> i32 {
    300 + side as i32 * 34
}
pub fn moment_rect(i: usize) -> Rect {
    Rect::new(24 + (i % 4) as i32 * 186, 98 + (i / 4) as i32 * 118, 176, 104)
}
pub const BUF_RECT: Rect = Rect::new(24, 98, 752, 112);
pub fn src_rect(side: usize, row: usize) -> Rect {
    Rect::new(250 + side as i32 * 160, 118 + row as i32 * 38, 148, 34)
}
pub fn media_rect(i: usize) -> Rect {
    Rect::new(260 + (i % 2) as i32 * 250, 100 + (i / 2) as i32 * 98, 236, 88)
}
pub const GAIN_X: f32 = 630.0;
pub const FREEZE_BTN: Rect = Rect::new(690, 104, 86, 56);

/// What a touch can land on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Freeze,
    SeedChip,
    QualityChip,
    Preset(usize),
    Cloud,
    /// A macro on HOME: drag across it.
    Macro(Selection),
    /// A vertical slider: its track top and height.
    Slider(Selection, i32, i32),
    Src(usize, usize),
    Media(usize),
    FreezeBtn,
    Thr(usize),
    SeedPad,
    Route(usize, usize),
    Hand(usize),
    Mom(usize),
    Buffer,
}

/// Every place on screen `sc` that answers a touch, in the screen's own coordinates, first match wins.
pub fn zones(sc: usize) -> Vec<(Rect, Hit)> {
    let mut v: Vec<(Rect, Hit)> = Vec::new();
    match sc {
        S_HOME => {
            v.push((Rect::new(FREEZE_CHIP.x, 2, FREEZE_CHIP.w, 44), Hit::Freeze));
            v.push((Rect::new(SEED_CHIP.x, 2, SEED_CHIP.w, 44), Hit::SeedChip));
            v.push((Rect::new(QUALITY_CHIP.x, 2, QUALITY_CHIP.w, 44), Hit::QualityChip));
            for i in 0..PRESETS.len() {
                let r = preset_rect(i);
                v.push((Rect::new(r.x, 48, r.w + 4, 38), Hit::Preset(i)));
            }
            for (i, s) in MACROS.iter().enumerate() {
                v.push((Rect::new(macro_x(i), MACRO_Y, 146, 80), Hit::Macro(*s)));
            }
            v.push((Rect::new(CX0 as i32, CY0 as i32, (CX1 - CX0) as i32, (CY1 - CY0) as i32), Hit::Cloud));
        }
        S_INPUTS => {
            for side in 0..2 {
                for row in 0..6 {
                    v.push((src_rect(side, row), Hit::Src(side, row)));
                }
            }
            v.push((Rect::new(GAIN_X as i32 - 34, SL_Y0 - 14, 68, SL_H + 28), Hit::Slider(Selection::Gain, SL_Y0, SL_H)));
            v.push((FREEZE_BTN, Hit::FreezeBtn));
        }
        S_QUALITY => {
            for i in 0..4 {
                v.push((media_rect(i), Hit::Media(i)));
            }
        }
        S_GRAINS | S_RANDOM | S_MIX => {
            let ids = page_sliders(sc);
            for (i, (s, _)) in ids.iter().enumerate() {
                let cx = col_x(ids.len(), i) as i32;
                v.push((Rect::new(cx - 34, SL_Y0 - 14, 68, SL_H + 100), Hit::Slider(*s, SL_Y0, SL_H)));
            }
        }
        S_THROWS => {
            v.push((SEED_PAD, Hit::SeedPad));
            for i in 0..8 {
                v.push((throw_rect(i), Hit::Thr(i)));
            }
        }
        S_ROUTES => {
            for row in 0..4 {
                for i in 0..8 {
                    v.push((route_rect(row, i), Hit::Route(row, i)));
                }
            }
            for side in 0..2 {
                v.push((Rect::new(HAND_X0 as i32 - 12, hand_y(side) - 14, HAND_W as i32 + 24, 48), Hit::Hand(side)));
            }
        }
        S_MOMENTS => {
            for i in 0..8 {
                v.push((moment_rect(i), Hit::Mom(i)));
            }
        }
        S_BUFFER => v.push((BUF_RECT, Hit::Buffer)),
        _ => {}
    }
    v
}

// ------------------------------------------------------------------------------------------------ the cloud's grains

/// One grain the engine reports, followed from frame to frame so the picture can age it.
#[derive(Clone, Copy, Debug)]
pub struct Tracked {
    pub pan: f32,
    pub speed: f32,
    pub age: f32,
    pub env: f32,
    pub born: f32,
    pub dur: f32,
}

/// A grain's mark left on the cloud: where it was, how big, which side, when.
#[derive(Clone, Copy, Debug)]
pub struct Echo {
    pub x: f32,
    pub st: f32,
    pub r: f32,
    pub pan: f32,
    pub t: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Tracker {
    pub grains: Vec<Tracked>,
    pub echoes: Vec<Echo>,
}

/// The semitones a grain plays at, from its playback speed (0 for the synth, whose speed is a frequency).
pub fn grain_st(speed: f32, synth: bool) -> f32 {
    if synth || speed.abs() < 1e-4 {
        0.0
    } else {
        (12.0 * speed.abs().log2()).clamp(-24.0, 24.0)
    }
}

/// The radius of a grain's rings on the cloud, from how long it lasts.
pub fn grain_radius(dur: f32) -> f32 {
    (14.0 + (dur * 100.0).min(80.0)) * 0.75
}

impl Tracker {
    pub fn update(&mut self, v: &View, size_pot: f32, now: f32) {
        let dur = grain_seconds(size_pot).0;
        let prev = std::mem::take(&mut self.grains);
        let mut used = vec![false; prev.len()];
        for g in v.grains() {
            let found = prev.iter().enumerate().position(|(i, p)| !used[i] && (p.pan - g.pan).abs() < 1e-4 && (p.speed - g.speed).abs() < 1e-3 && (p.age - g.age).abs() < 0.08);
            let born = match found {
                Some(i) => {
                    used[i] = true;
                    prev[i].born
                }
                None => {
                    self.echoes.push(Echo { x: g.age.clamp(0.0, 1.0), st: grain_st(g.speed, v.mode == 2), r: grain_radius(dur), pan: g.pan * 2.0 - 1.0, t: now });
                    now
                }
            };
            self.grains.push(Tracked { pan: g.pan * 2.0 - 1.0, speed: g.speed, age: g.age.clamp(0.0, 1.0), env: g.env.clamp(0.0, 1.0), born, dur });
        }
        let n = self.echoes.len();
        if n > 90 {
            self.echoes.drain(0..n - 90);
        }
        self.echoes.retain(|e| now - e.t < 3.4 && now >= e.t);
    }
}
