//! Nibble's six pictures, all drawn from the engine's real state: the channel strip's oscilloscopes (the true pulse,
//! triangle, wave and noise shapes), the pixel keyboard, the 32-step wave editor, the macro editor, the spectrum of the
//! actual output, and the sprite. Black background, flat fills, glows made of layered translucent shapes.

use super::chip::DUTY_NAMES;
use super::drums::KIT_NAMES;
use super::fft;
use super::macros::*;
use super::model::*;
use super::shared::*;
use super::ui::*;
use crate::apps::pedalboard::canvas::{mix, Canvas, Fnt};

#[derive(Clone, Copy)]
pub struct ChanLive {
    pub kind: u8,
    pub role: u8,
    pub on: bool,
    pub gate: bool,
    pub note: i32,
    pub vol: u8,
    pub duty: u8,
    pub freq: f32,
    pub pan: f32,
    pub short: bool,
    pub strike: u32,
    pub macpos: [u8; MACROS],
    pub scope: [f32; SCOPE_N],
}

impl ChanLive {
    pub fn new() -> ChanLive {
        ChanLive { kind: 0, role: 0, on: false, gate: false, note: -1, vol: 0, duty: 2, freq: 0.0, pan: 0.0, short: false, strike: 0, macpos: [0; MACROS], scope: [0.0; SCOPE_N] }
    }
}

/// What the screen thread copies out of the engine's link each frame.
pub struct Live {
    pub chans: [ChanLive; MAX_CH],
    pub nch: usize,
    pub level: f32,
    pub peak: f32,
    pub drum_hits: u32,
    pub drum_last: u8,
    pub mono: Vec<f32>,
    pub tap_seq: u32,
    pub wave: [u8; 32],
    pub macs: [[Macro; MACROS]; INSTRS],
    pub held: [bool; 128],
    pub low: i32,
    pub scale: i32,
    pub root: i32,
    pub drums: bool,
    pub wave_ix: i32,
    pub raw: bool,
}

impl Live {
    pub fn new() -> Live {
        Live {
            chans: [ChanLive::new(); MAX_CH],
            nch: 3,
            level: 0.0,
            peak: 0.0,
            drum_hits: 0,
            drum_last: 0,
            mono: vec![0.0; fft::N],
            tap_seq: 0,
            wave: [8; 32],
            macs: [[Macro::EMPTY; MACROS]; INSTRS],
            held: [false; 128],
            low: 48,
            scale: 7,
            root: 0,
            drums: false,
            wave_ix: 0,
            raw: false,
        }
    }

    pub fn read(&mut self, sh: &Shared, want_mono: bool, want_scope: bool) {
        use std::sync::atomic::Ordering::Relaxed;
        let o = &sh.out;
        self.nch = (o.nch.load(Relaxed) as usize).clamp(1, MAX_CH);
        for i in 0..MAX_CH {
            let s = &o.chans[i];
            let c = &mut self.chans[i];
            c.kind = s.kind.load(Relaxed);
            c.role = s.role.load(Relaxed);
            c.on = s.on.load(Relaxed);
            c.gate = s.gate.load(Relaxed);
            c.note = s.note.load(Relaxed);
            c.vol = s.vol.load(Relaxed);
            c.duty = s.duty.load(Relaxed);
            c.freq = s.freq.get();
            c.pan = s.pan.get();
            c.short = s.short.load(Relaxed);
            c.strike = s.strike.load(Relaxed);
            for k in 0..MACROS {
                c.macpos[k] = s.macpos[k].load(Relaxed);
            }
            if want_scope {
                for (d, a) in c.scope.iter_mut().zip(s.scope.iter()) {
                    *d = a.get();
                }
            }
        }
        self.level = o.level.get();
        self.peak = o.peak.get();
        self.drum_hits = o.drum_hits.load(Relaxed);
        self.drum_last = o.drum_last.load(Relaxed);
        let seq = o.tap_seq.load(Relaxed);
        if want_mono && seq != self.tap_seq {
            for (d, a) in self.mono.iter_mut().zip(o.mono.iter()) {
                *d = a.get();
            }
        }
        self.tap_seq = seq;
        self.wave = sh.edit.wave_table();
        for i in 0..INSTRS {
            for k in 0..MACROS {
                self.macs[i][k] = sh.edit.macro_of(i, k);
            }
        }
        for n in 0..128 {
            self.held[n] = sh.keys[n].load(Relaxed) > 0;
        }
        self.low = sh.get(P_LOW);
        self.scale = sh.get(P_SCALE);
        self.root = sh.get(P_ROOT);
        self.drums = sh.get(P_KEYS) == 2;
        self.wave_ix = sh.get(P_WAVE);
        self.raw = sh.get(P_ALIAS) == 1;
    }

    /// The note of each key of the PIXELS view (the scale from the Low note, or the drum kit).
    pub fn key_notes(&self) -> Vec<i32> {
        if self.drums {
            return (36..52).collect();
        }
        let mask = ScaleMask::new(self.scale, self.root);
        let first = mask.nearest(self.low);
        (0..12).map(|i| if self.scale <= 0 { (self.low + i).clamp(0, 127) } else { mask.step(first, i).clamp(0, 127) }).collect()
    }
}

struct Block {
    x: f32,
    y: f32,
    vy: f32,
    wob: f32,
    col: u32,
    size: i32,
    life: f32,
}

pub struct Visuals {
    pub t: f32,
    blocks: Vec<Block>,
    last_strike: [u32; MAX_CH],
    last_drum: u32,
    pub spec: [f32; BANDS],
    peaks: [f32; BANDS],
    last_tap: u32,
    jump: f32,
    vy: f32,
    squash: f32,
    mouth: f32,
    scroll: f32,
    /// The step the finger last touched in the wave editor (for the caption), 255 = none.
    pub cursor: u8,
}

pub const BANDS: usize = 48;

impl Visuals {
    pub fn new() -> Visuals {
        Visuals { t: 0.0, blocks: Vec::with_capacity(200), last_strike: [0; MAX_CH], last_drum: 0, spec: [0.0; BANDS], peaks: [0.0; BANDS], last_tap: 0, jump: 0.0, vy: 0.0, squash: 0.0, mouth: 0.0, scroll: 0.0, cursor: 255 }
    }

    pub fn jump_px(&self) -> i32 {
        self.jump as i32
    }

    pub fn mouth_open(&self) -> f32 {
        self.mouth
    }

    pub fn hop(&mut self, strength: f32) {
        if self.jump < 2.0 {
            self.vy = self.vy.max(150.0 + 160.0 * strength);
        }
    }

    pub fn update(&mut self, live: &Live, view: usize, th: &Theme, dt: f32) {
        self.t += dt;
        // new notes spawn pixels
        let keys = live.key_notes();
        for i in 0..live.nch.min(MAX_CH) {
            let c = &live.chans[i];
            if c.strike != self.last_strike[i] {
                self.last_strike[i] = c.strike;
                if c.on && self.blocks.len() < 180 {
                    let col = th.pal[(c.kind as usize).min(3)];
                    let size = 12 + (c.vol as i32 / 5) * 6;
                    if view == 5 {
                        let w = ((i as f32 * 1.7 + self.t * 3.0).sin()) * 40.0;
                        self.blocks.push(Block { x: 360.0 + w, y: (PY + PH - 190) as f32, vy: 90.0 + c.vol as f32 * 3.0, wob: w, col, size, life: 1.0 });
                        self.hop(c.vol as f32 / 30.0);
                    } else {
                        let ix = keys.iter().position(|n| *n == c.note).unwrap_or_else(|| ((c.note.rem_euclid(12)) as usize * 12 / 12).min(11));
                        let kx = if live.drums { 8 + (ix % 8) as i32 * 89 + 43 } else { 4 + ix.min(11) as i32 * 60 + 28 };
                        self.blocks.push(Block { x: kx as f32, y: (PY + PH - 100) as f32, vy: 70.0 + c.vol as f32 * 6.0, wob: 0.0, col, size, life: 1.0 });
                    }
                }
            }
        }
        if live.drum_hits != self.last_drum {
            self.last_drum = live.drum_hits;
            self.vy = self.vy.max(320.0);
        }
        for b in self.blocks.iter_mut() {
            b.y -= b.vy * dt;
            b.life -= dt * 0.55;
            b.x += (self.t * 6.0 + b.wob).sin() * 12.0 * dt * if b.wob != 0.0 { 1.0 } else { 0.0 };
        }
        self.blocks.retain(|b| b.life > 0.0 && b.y > (PY + 6) as f32);
        // the sprite's hop
        self.vy -= 900.0 * dt;
        self.jump += self.vy * dt;
        if self.jump <= 0.0 {
            if self.vy < -150.0 {
                self.squash = 1.0;
            }
            self.jump = 0.0;
            self.vy = 0.0;
        }
        self.squash = (self.squash - dt * 5.0).max(0.0);
        let target = (live.level * 16.0).min(2.0);
        self.mouth += (target - self.mouth) * (dt * 14.0).min(1.0);
        self.scroll += dt * (18.0 + live.level * 260.0);
        // the spectrum
        if view == 4 && live.tap_seq != self.last_tap {
            self.last_tap = live.tap_seq;
            let m = fft::magnitudes(&live.mono);
            let hz = 48_000.0 / fft::N as f32;
            for i in 0..BANDS {
                let f0 = 40.0 * (400.0f32).powf(i as f32 / BANDS as f32);
                let f1 = 40.0 * (400.0f32).powf((i + 1) as f32 / BANDS as f32);
                let (b0, b1) = ((f0 / hz) as usize, ((f1 / hz).ceil() as usize).max((f0 / hz) as usize + 1));
                let mut peak = 0.0f32;
                for b in b0..b1.min(m.len()) {
                    peak = peak.max(m[b]);
                }
                let db = 20.0 * (peak + 1e-5).log10();
                let n = ((db + 78.0) / 78.0).clamp(0.0, 1.0);
                self.spec[i] += (n - self.spec[i]) * if n > self.spec[i] { 0.7 } else { 0.18 };
                self.peaks[i] = (self.peaks[i] - 0.012).max(self.spec[i]);
            }
        }
    }
}

fn kind_name(c: &ChanLive) -> String {
    match c.kind {
        0 => format!("PULSE {}", DUTY_NAMES[(c.duty as usize).min(3)]),
        1 => "TRIANGLE".to_string(),
        2 => "WAVE 32".to_string(),
        _ => if c.short { "NOISE SHORT" } else { "NOISE LONG" }.to_string(),
    }
}

/// STRIP: one live oscilloscope per channel, with its volume steps and note.
pub fn strip(c: &mut Canvas, live: &Live, th: &Theme) {
    let n = live.nch.max(1);
    let (cols, rows) = if n > 4 { (2, (n + 1) / 2) } else { (1, n) };
    let cw = (PW - 16) / cols as i32;
    let chh = (PH - 8) / rows as i32;
    for i in 0..n {
        let ch = &live.chans[i];
        let (col_i, row) = ((i / rows) as i32, (i % rows) as i32);
        let (x, y) = (8 + col_i * cw, PY + 4 + row * chh);
        let col = th.pal[(ch.kind as usize).min(3)];
        c.rrect_a(x, y + 2, cw - 4, chh - 4, 10.0, th.deep, 1.0);
        let lit = if ch.on { 1.0 } else { 0.0 };
        if ch.on {
            glow(c, (x + 8) as f32, (y + chh / 2) as f32, 40.0, col, 0.20);
            c.rrect_a(x, y + 2, cw - 4, chh - 4, 10.0, col, 0.07);
        }
        c.rect_a(x, y + 8, 4, chh - 16, col, if ch.on { 1.0 } else { 0.3 });
        label(c, &kind_name(ch), x + 14, y + 8, Fnt::M, if ch.on { th.ink } else { th.dim }, -1);
        let line2 = if ch.on { format!("{} {:.0}HZ", note_name(ch.note), ch.freq) } else { "REST".to_string() };
        label(c, &line2, x + 14, y + 28, Fnt::M, if ch.on { col } else { th.dim }, -1);
        // sixteen volume steps
        let sy = y + chh - 22;
        for k in 0..16 {
            let on = (k as u8) < ch.vol;
            c.rect(x + 14 + k * 8, sy, 6, 10, if on { col } else { mix(0x000000, col, 0.16) });
        }
        // the scope
        let sx = x + 150;
        let sw = cw - 150 - 14;
        let mid = (y + chh / 2) as f32;
        let amp = (chh / 2 - 10) as f32;
        c.rect_a(sx, mid as i32, sw, 1, col, 0.22);
        let a = if ch.on { (0.18 + 0.82 * ch.vol as f32 / 15.0) * lit } else { 0.0 };
        let mut prev: Option<(f32, f32)> = None;
        for k in 0..SCOPE_N {
            let px = sx as f32 + k as f32 * (sw as f32 - 1.0) / (SCOPE_N as f32 - 1.0);
            let py = mid - ch.scope[k] * amp * a;
            if let Some(p) = prev {
                if a > 0.0 {
                    soft_line(c, p.0, p.1, px, py, 3.2, col, 0.16);
                    soft_line(c, p.0, p.1, px, py, 1.2, col, 0.95);
                }
            }
            prev = Some((px, py));
        }
        if !ch.on {
            c.rect_a(sx, mid as i32, sw, 2, th.dim, 0.5);
        }
    }
}

/// PIXELS: pixel blocks rise from the keys as notes sound; the keys are the pads' scale (or the drum kit).
pub fn pixels(c: &mut Canvas, live: &Live, vis: &Visuals, th: &Theme) {
    let top = PY + 6;
    let keys_top = if live.drums { PY + PH - 104 } else { PY + PH - 80 };
    let mut gy = top;
    while gy < keys_top {
        let mut gx = 12;
        while gx < PW {
            c.rect_a(gx, gy, 2, 2, th.dim, 0.35);
            gx += 24;
        }
        gy += 24;
    }
    for b in &vis.blocks {
        let (x, y) = (((b.x as i32) / 6) * 6 - b.size / 2, ((b.y as i32) / 6) * 6);
        let f = b.life.clamp(0.0, 1.0);
        if y > keys_top - b.size {
            continue;
        }
        block(c, x, y, b.size, b.size, mix(0x000000, b.col, 0.55 + 0.45 * f), f * 0.7);
    }
    let notes = live.key_notes();
    for (i, n) in notes.iter().enumerate() {
        if live.held[(*n as usize).min(127)] {
            let (x, _, w, _) = key_rect(i, live.drums);
            for k in 1..=3 {
                let bw = w * k / 3;
                c.rect_a(x + (w - bw) / 2, top, bw, keys_top - top, th.pal[i % 4], 0.05);
            }
        }
    }
    for (i, n) in notes.iter().enumerate() {
        let (x, y, w, h) = key_rect(i, live.drums);
        let held = live.held[(*n as usize).min(127)];
        let col = th.pal[i % 4];
        if held {
            block(c, x, y, w, h, col, 0.9);
            let name = if live.drums { KIT_NAMES[i].to_string() } else { note_name(*n) };
            label(c, &name, x + w / 2, y + h / 2 - 8, Fnt::M, 0x000000, 0);
        } else {
            c.rect_a(x, y, w, h, col, 0.14);
            c.rect_a(x, y, w, 2, col, 0.55);
            let name = if live.drums { KIT_NAMES[i].to_string() } else { note_name(*n) };
            label(c, &name, x + w / 2, y + h / 2 - 8, Fnt::M, th.dim, 0);
        }
    }
}

/// WAVE: a 32-step, 4-bit table drawn by touch; the preview shows two cycles of what the channels play.
pub fn wave(c: &mut Canvas, live: &Live, vis: &Visuals, th: &Theme) {
    let col = th.pal[2];
    for i in 0..32 {
        let x = WG_X + i * WG_CW;
        let v = live.wave[i as usize].min(15) as i32;
        for r in 0..16 {
            let level = 15 - r;
            let y = WG_Y + r * WG_CH;
            let filled = level <= v;
            if filled {
                let top = level == v;
                c.rect(x + 1, y + 1, WG_CW - 2, WG_CH - 2, if top { col } else { mix(0x000000, col, 0.42) });
                if top {
                    c.rect_a(x + 1, y + 1, WG_CW - 2, 2, 0xFFFFFF, 0.3);
                }
            } else {
                c.rect_a(x + 1, y + 1, WG_CW - 2, WG_CH - 2, th.dim, 0.07);
            }
        }
        if i % 8 == 0 {
            c.rect_a(x, WG_Y, 1, 16 * WG_CH, th.dim, 0.45);
        }
    }
    // the cursor step
    if vis.cursor < 32 {
        let x = WG_X + vis.cursor as i32 * WG_CW;
        c.rect_a(x, WG_Y, WG_CW, 16 * WG_CH, th.ink, 0.10);
    }
    let name = WAVE_NAMES[(live.wave_ix.max(0) as usize).min(WAVE_NAMES.len() - 1)];
    let cap = if vis.cursor < 32 { format!("{}  STEP {:>2} = {:>2}", name, vis.cursor + 1, live.wave[vis.cursor as usize]) } else { format!("{}  DRAW ON THE GRID", name) };
    label(c, &cap, WG_X, WG_Y + 16 * WG_CH + 8, Fnt::M, th.ink, -1);
    let names = ["< WAVE", "WAVE >", "INVERT", "SMOOTH"];
    for (k, nm) in names.iter().enumerate() {
        let y = PY + 4 + k as i32 * 52;
        pill(c, 596, y, 116, 48, col, 1.0, false);
        label(c, nm, 596 + 58, y + 16, Fnt::M, th.ink, 0);
    }
    // the preview: the table as the channel plays it (a staircase, two cycles)
    let (px, py, pw, ph) = (596, PY + 216, 116, 100);
    c.rrect_a(px, py, pw, ph, 8.0, th.deep, 1.0);
    let mid = (py + ph / 2) as f32;
    c.rect_a(px + 4, mid as i32, pw - 8, 1, col, 0.25);
    let pts = 64;
    let mut prev: Option<(f32, f32)> = None;
    for k in 0..pts {
        let ph_ = (k as f32 / pts as f32 * 2.0).fract();
        let v = live.wave[((ph_ * 32.0) as usize).min(31)] as f32 / 15.0 * 2.0 - 1.0;
        let x = (px + 6) as f32 + k as f32 * (pw as f32 - 12.0) / (pts as f32 - 1.0);
        let y = mid - v * (ph as f32 / 2.0 - 8.0);
        if let Some(p) = prev {
            soft_line(c, p.0, p.1, x, y, 3.0, col, 0.14);
            soft_line(c, p.0, p.1, x, y, 1.1, col, 0.95);
        }
        prev = Some((x, y));
    }
}

pub fn macro_geometry(line: usize) -> (i32, i32) {
    (MACRO_MIN[line] as i32, MACRO_MAX[line] as i32)
}

/// The y of value `v` on a macro line (top of the value area to its bottom).
pub fn macro_y(line: usize, v: i32) -> i32 {
    let (lo, hi) = macro_geometry(line);
    let t = (hi - v) as f32 / (hi - lo).max(1) as f32;
    MG_Y + MG_RAIL + 4 + (t * (MG_VH - 8) as f32) as i32
}

/// MACRO: one step line (volume, arpeggio, pitch or duty) of the lead or bass instrument, with its loop and release
/// markers, and a playhead for every channel that is running it.
pub fn macros_view(c: &mut Canvas, live: &Live, th: &Theme, instr: usize, line: usize, mode: usize) {
    let col = th.pal[line % 4];
    for i in 0..4 {
        let y = PY + 4 + i as i32 * 52;
        pill(c, 8, y, 104, 48, th.pal[i % 4], 1.0, i == line);
        label(c, MACRO_NAMES[i], 8 + 52, y + 16, Fnt::M, if i == line { th.ink } else { th.dim }, 0);
    }
    pill(c, 8, PY + 212, 104, 48, th.pal[4], 1.0, false);
    label(c, INSTR_NAMES[instr.min(1)], 8 + 52, PY + 228, Fnt::M, th.ink, 0);
    pill(c, 8, PY + 264, 104, 48, th.pal[4], 1.0, mode != 0);
    label(c, ["DRAW", "LOOP", "RELEASE", "END"][mode.min(3)], 8 + 52, PY + 280, Fnt::M, th.ink, 0);
    let m = &live.macs[instr.min(1)][line];
    let (lo, hi) = macro_geometry(line);
    let zero_y = macro_y(line, 0.clamp(lo, hi));
    c.rrect_a(MG_X - 4, MG_Y, 32 * MG_CW + 8, MG_RAIL + MG_VH, 8.0, th.deep, 1.0);
    for i in 0..32usize {
        let x = MG_X + i as i32 * MG_CW;
        if i % 4 == 0 {
            c.rect_a(x, MG_Y + MG_RAIL, 1, MG_VH, th.dim, 0.30);
        }
        if i < m.len as usize {
            let v = m.v[i] as i32;
            let y = macro_y(line, v);
            let (a, b) = (y.min(zero_y), y.max(zero_y));
            let in_loop = m.loop_at != NONE && i >= m.loop_at as usize;
            let released = m.rel_at != NONE && i >= m.rel_at as usize;
            let shade = if released { 0.55 } else if in_loop { 1.0 } else { 0.8 };
            c.rect(x + 1, a, MG_CW - 2, (b - a).max(4), mix(0x000000, col, shade));
            c.rect_a(x + 1, a, MG_CW - 2, 3, 0xFFFFFF, 0.35);
        } else {
            c.rect_a(x + 1, zero_y - 1, MG_CW - 2, 2, th.dim, 0.35);
        }
    }
    if lo < 0 {
        c.rect_a(MG_X, zero_y, 32 * MG_CW, 1, th.ink, 0.35);
    }
    // markers
    let flag = |c: &mut Canvas, at: u8, txt: &str, rgb: u32| {
        if at != NONE {
            let x = MG_X + at as i32 * MG_CW;
            c.rect(x, MG_Y + 4, MG_CW, 20, rgb);
            label(c, txt, x + MG_CW / 2, MG_Y + 6, Fnt::M, 0x000000, 0);
            c.rect_a(x, MG_Y + MG_RAIL, 2, MG_VH, rgb, 0.45);
        }
    };
    flag(c, m.loop_at, "L", th.pal[1]);
    flag(c, m.rel_at, "R", th.pal[3]);
    let endx = MG_X + m.len as i32 * MG_CW;
    c.rect_a(endx, MG_Y + 4, 2, MG_RAIL + MG_VH - 8, th.ink, 0.5);
    // playheads
    for i in 0..live.nch {
        let ch = &live.chans[i];
        let ins = if ch.role == 1 { 1 } else { 0 };
        if ch.on && ins == instr.min(1) {
            let x = MG_X + (ch.macpos[line] as i32).min(31) * MG_CW;
            c.rect_a(x, MG_Y + MG_RAIL, MG_CW, MG_VH, th.ink, 0.16);
            c.rect(x, MG_Y + MG_RAIL - 4, MG_CW, 4, th.ink);
        }
    }
    let cap = format!("{} {}  LEN {}  LOOP {}  REL {}", INSTR_NAMES[instr.min(1)], MACRO_NAMES[line], m.len, if m.loop_at == NONE { "-".to_string() } else { (m.loop_at + 1).to_string() }, if m.rel_at == NONE { "-".to_string() } else { (m.rel_at + 1).to_string() });
    label(c, &cap, MG_X, MG_Y + MG_RAIL + MG_VH + 12, Fnt::M, th.ink, -1);
}

/// SPECTRUM: forty-eight log-spaced bands of the real output with peak caps.
pub fn spectrum(c: &mut Canvas, live: &Live, vis: &Visuals, th: &Theme) {
    let (x0, base, hh) = (24, PY + PH - 44, 262);
    let bw = 14;
    c.rect_a(x0 - 8, base, BANDS as i32 * bw + 16, 1, th.dim, 0.6);
    for g in 0..5 {
        let y = base - (hh as f32 * g as f32 / 4.0) as i32;
        c.rect_a(x0 - 8, y, BANDS as i32 * bw + 16, 1, th.dim, 0.15);
    }
    for i in 0..BANDS {
        let h = (vis.spec[i] * hh as f32) as i32;
        let x = x0 + i as i32 * bw;
        let col = th.pal[(i * 4 / BANDS).min(3)];
        if h > 1 {
            c.rect_a(x - 2, base - h - 2, bw + 3, h + 2, col, 0.10);
            c.rect(x, base - h, bw - 3, h, mix(0x000000, col, 0.55 + 0.45 * vis.spec[i]));
            c.rect_a(x, base - h, bw - 3, 2, 0xFFFFFF, 0.4);
        }
        let ph = (vis.peaks[i] * hh as f32) as i32;
        if ph > 2 {
            c.rect(x, base - ph - 4, bw - 3, 3, th.ink);
        }
    }
    for (f, txt) in [(100.0f32, "100"), (1000.0, "1K"), (10_000.0, "10K")] {
        let i = (BANDS as f32 * (f / 40.0).ln() / 400.0f32.ln()).clamp(0.0, BANDS as f32);
        label(c, txt, x0 + (i * bw as f32) as i32, base + 8, Fnt::M, th.dim, 0);
    }
    label(c, if live.raw { "RAW (ALIASED)" } else { "CLEAN (BAND-LIMITED)" }, PW - 12, PY + 8, Fnt::M, th.ink, 1);
    label(c, "HZ", x0 - 8, base + 8, Fnt::M, th.dim, -1);
}

pub const SPRITE: [&str; 13] = [
    "..##........##..",
    ".#@@#......#@@#.",
    ".#@@########@@#.",
    "#@@@@@@@@@@@@@@#",
    "#@@@@@@@@@@@@@@#",
    "#@@@WW@@@@WW@@@#",
    "#@@@WK@@@@WK@@@#",
    "#@@@@@@@@@@@@@@#",
    "#@@@@@@MM@@@@@@#",
    "#@@@@@@MM@@@@@@#",
    ".#@@@@@@@@@@@@#.",
    "..############..",
    "..##........##..",
];

/// SPRITE: a small creature that hops on the beat, opens its mouth with the level and sends the notes up as pixels.
pub fn sprite(c: &mut Canvas, live: &Live, vis: &Visuals, th: &Theme) {
    let ground = PY + PH - 64;
    // twinkling stars
    for s in 0..22 {
        let x = (s * 97 + 31) % 700 + 10;
        let y = PY + 10 + (s * 53) % 150;
        let tw = ((vis.t * 2.0 + s as f32 * 1.3).sin() * 0.5 + 0.5) * 0.7 + 0.15;
        c.rect_a(x, y, 4, 4, th.ink, tw);
    }
    // three hill layers that scroll at different speeds
    for (layer, (speed, amp, base, k)) in [(0.25f32, 36.0f32, 110, 0.18f32), (0.5, 28.0, 80, 0.30), (1.0, 18.0, 52, 0.45)].iter().enumerate() {
        let mut x = 0;
        while x < PW {
            let wx = x as f32 + vis.scroll * speed;
            let h = *base as f32 + (wx * 0.011 + layer as f32 * 2.0).sin() * amp + (wx * 0.027).sin() * amp * 0.4;
            let top = (ground as f32 - h) as i32 / 6 * 6;
            c.rect(x, top, 12, ground - top, mix(0x000000, th.pal[(layer + 1) % 4], *k * 0.35));
            x += 12;
        }
    }
    c.rect(0, ground, PW, PY + PH - ground, mix(0x000000, th.pal[2], 0.22));
    let mut x = -((vis.scroll as i32) % 48);
    while x < PW {
        c.rect(x, ground + 12, 24, 4, mix(0x000000, th.pal[2], 0.55));
        x += 48;
    }
    // the creature
    let px = 12;
    let (w, hgt) = (16 * px, 13 * px);
    let sq = (vis.squash * 6.0) as i32;
    let ox = 360 - w / 2;
    let oy = ground - hgt + sq - vis.jump as i32;
    let loud = live.level.clamp(0.0, 1.0);
    let body = th.pal[0];
    glow(c, 360.0, (oy + hgt / 2) as f32, 130.0, body, 0.10 + 0.30 * loud);
    let blink = (vis.t % 3.4) > 3.25;
    let open = vis.mouth;
    for (r, row) in SPRITE.iter().enumerate() {
        for (k, ch) in row.chars().enumerate() {
            let col = match ch {
                '#' => mix(0x000000, body, 0.35),
                '@' => body,
                'W' => if blink { body } else { th.ink },
                'K' => if blink { body } else { 0x000000 },
                'M' => {
                    if open > 0.5 && (r == 8 || open > 1.2) {
                        0x000000
                    } else {
                        body
                    }
                }
                _ => continue,
            };
            let h = if r == 12 { px - sq } else { px };
            c.rect(ox + k as i32 * px, oy + r as i32 * px + if r == 12 { sq } else { 0 }, px, h, col);
            if ch == '@' && r == 3 {
                c.rect_a(ox + k as i32 * px, oy + r as i32 * px, px, 3, 0xFFFFFF, 0.2);
            }
        }
    }
    for b in &vis.blocks {
        let (x, y) = (((b.x as i32) / 6) * 6 - b.size / 2, ((b.y as i32) / 6) * 6);
        let f = b.life.clamp(0.0, 1.0);
        block(c, x, y, b.size, b.size, mix(0x000000, b.col, 0.55 + 0.45 * f), f * 0.6);
    }
    label(c, "TAP: HOP", PW - 12, PY + PH - 24, Fnt::M, th.dim, 1);
}
