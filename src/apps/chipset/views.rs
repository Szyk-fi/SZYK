//! Chipset's five pictures, all drawn from the engine's real state: the channel strip's oscilloscopes (the true
//! pulse, triangle, wave and noise shapes), the keys, the 32-step wave editor, the macro editor and the spectrum of
//! the actual output. Black ground, flat tiles, hairlines and one accent colour.

use super::chip::DUTY_NAMES;
use super::drums::KIT_NAMES;
use super::fft;
use super::macros::*;
use super::model::*;
use super::shared::*;
use super::ui::*;
use crate::apps::pedalboard::canvas::Canvas;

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

    /// The note of each key of the PLAY view (the scale from the Low note, or the drum kit).
    pub fn key_notes(&self) -> Vec<i32> {
        if self.drums {
            return (36..52).collect();
        }
        let mask = ScaleMask::new(self.scale, self.root);
        let first = mask.nearest(self.low);
        (0..12).map(|i| if self.scale <= 0 { (self.low + i).clamp(0, 127) } else { mask.step(first, i).clamp(0, 127) }).collect()
    }
}

/// A mark that rises from a key when its note starts, and fades.
struct Trail {
    x: f32,
    y: f32,
    vy: f32,
    len: i32,
    life: f32,
}

pub struct Visuals {
    pub t: f32,
    trails: Vec<Trail>,
    last_strike: [u32; MAX_CH],
    last_drum: u32,
    pub spec: [f32; BANDS],
    peaks: [f32; BANDS],
    last_tap: u32,
    /// The note that started last (the PLAY view shows it when nothing is held), -1 = none yet.
    pub last_note: i32,
    /// The step the finger last touched in the wave editor (for the caption), 255 = none.
    pub cursor: u8,
}

pub const BANDS: usize = 48;

impl Visuals {
    pub fn new() -> Visuals {
        Visuals { t: 0.0, trails: Vec::with_capacity(200), last_strike: [0; MAX_CH], last_drum: 0, spec: [0.0; BANDS], peaks: [0.0; BANDS], last_tap: 0, last_note: -1, cursor: 255 }
    }

    pub fn update(&mut self, live: &Live, view: usize, dt: f32) {
        self.t += dt;
        // a new note leaves a mark over its key
        let keys = live.key_notes();
        let top = if live.drums { PY + PH - 104 } else { PY + PH - 76 };
        for i in 0..live.nch.min(MAX_CH) {
            let c = &live.chans[i];
            if c.strike != self.last_strike[i] {
                self.last_strike[i] = c.strike;
                if live.drums {
                    // a drum's channels play pitches of their own: the kit's marks come from the hits below
                    continue;
                }
                if c.on {
                    self.last_note = c.note;
                }
                if c.on && self.trails.len() < 180 {
                    let ix = keys.iter().position(|n| *n == c.note).unwrap_or((c.note.rem_euclid(12)) as usize).min(keys.len().saturating_sub(1));
                    let (kx, _, kw, _) = key_rect(ix, live.drums);
                    self.trails.push(Trail { x: (kx + kw / 2) as f32, y: (top - 10) as f32, vy: 70.0 + c.vol as f32 * 6.0, len: 8 + c.vol as i32, life: 1.0 });
                }
            }
        }
        if live.drum_hits != self.last_drum {
            self.last_drum = live.drum_hits;
            if live.drums && self.trails.len() < 180 {
                let (kx, _, kw, _) = key_rect((live.drum_last as usize).min(15), true);
                self.trails.push(Trail { x: (kx + kw / 2) as f32, y: (top - 10) as f32, vy: 130.0, len: 14, life: 1.0 });
                self.last_note = 36 + (live.drum_last as i32).min(15);
            }
        }
        for b in self.trails.iter_mut() {
            b.y -= b.vy * dt;
            b.life -= dt * 0.55;
        }
        // (a mark stops under the large type at the top)
        self.trails.retain(|b| b.life > 0.0 && b.y > (PY + 92) as f32);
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

/// STRIP: one live oscilloscope per channel, with its name, its note and its sixteen volume steps.
pub fn strip(c: &mut Canvas, live: &Live, th: &Theme) {
    let n = live.nch.max(1);
    let (cols, rows) = if n > 4 { (2, (n + 1) / 2) } else { (1, n) };
    let gap = if cols == 2 { 28 } else { 0 };
    let cw = (PW + gap) / cols as i32;
    let chh = PH / rows as i32;
    let name_w = if cols == 2 { 146 } else { 152 };
    let mut pts = [(0.0f32, 0.0f32); SCOPE_N];
    for i in 0..n {
        let ch = &live.chans[i];
        let (x, y) = (PX + (i / rows) as i32 * cw, PY + (i % rows) as i32 * chh);
        let w = cw - gap;
        if i % rows > 0 {
            c.rect(x, y, w, 1, LINE);
        }
        let mid = y + chh / 2;
        text(c, &clip(&kind_name(ch), Face::C24, 2.0, name_w - 10), x, mid - 4, Face::C24, if ch.on { INK } else { OFF }, -1, 2.0);
        let line2 = if ch.on { format!("{}  \u{b7}  {:.0} HZ", note_name(ch.note), ch.freq) } else { "REST".to_string() };
        text(c, &line2, x, mid + 15, Face::R14, DIM, -1, 1.5);
        // sixteen volume steps
        if ch.on {
            for k in 0..16 {
                c.rect(x + k * 7, mid + 24, 5, 2, if (k as u8) < ch.vol { th.accent } else { LINE2 });
            }
        }
        // the scope: a hairline at rest, the true shape when the channel sounds
        let (sx, sw) = (x + name_w, w - name_w);
        c.rect(sx, mid, sw, 1, LINE2);
        if ch.on {
            let amp = (chh / 2 - 10) as f32 * (0.18 + 0.82 * ch.vol as f32 / 15.0);
            for (k, p) in pts.iter_mut().enumerate() {
                *p = (sx as f32 + k as f32 * (sw as f32 - 1.0) / (SCOPE_N as f32 - 1.0), mid as f32 + 0.5 - ch.scope[k] * amp);
            }
            trace(c, &pts, 1.5, th.accent);
        }
    }
}

/// PLAY: the keys (the pads' scale, or the drum kit) as flat tiles, the notes held in large type, and a mark that
/// rises from a key each time its note starts.
pub fn play(c: &mut Canvas, live: &Live, vis: &Visuals, th: &Theme) {
    let notes = live.key_notes();
    let name = |i: usize, n: i32| if live.drums { KIT_NAMES[i].to_string() } else { note_name(n) };
    for b in &vis.trails {
        c.rect_a(b.x as i32 - 1, b.y as i32, 3, b.len, th.accent, b.life.clamp(0.0, 1.0));
    }
    let held: Vec<String> = notes.iter().enumerate().filter(|(_, n)| live.held[(**n as usize).min(127)]).map(|(i, n)| name(i, *n)).take(5).collect();
    if held.is_empty() {
        // nothing held: the note that started last stays, dimmed (an arpeggio's note may be one no key has)
        let n = vis.last_note;
        text(c, if n >= 0 { "LAST" } else { "TOUCH A KEY OR PLAY THE PADS" }, PX, PY + 24, Face::R14, DIM, -1, 2.5);
        if n >= 0 {
            let words = if live.drums && (36..52).contains(&n) { KIT_NAMES[(n - 36) as usize].to_string() } else { note_name(n) };
            text(c, &words, PX, PY + 76, Face::C46, OFF, -1, 3.0);
        }
    } else {
        text(c, "HELD", PX, PY + 24, Face::R14, DIM, -1, 2.5);
        text(c, &clip(&held.join("  "), Face::C46, 3.0, PW), PX, PY + 76, Face::C46, INK, -1, 3.0);
    }
    for (i, n) in notes.iter().enumerate() {
        let (x, y, w, h) = key_rect(i, live.drums);
        let on = live.held[(*n as usize).min(127)];
        tile(c, x, y, w, h, 8.0, if on { th.accent } else { TILE });
        text(c, &clip(&name(i, *n), Face::S14, 0.5, w - 12), x + 8, y + h - 12, Face::S14, if on { 0x000000 } else { SOFT }, -1, 0.5);
        if !live.drums && (*n - live.root).rem_euclid(12) == 0 {
            c.circle((x + w - 11) as f32, (y + 11) as f32, 2.5, if on { 0x000000 } else { th.accent });
        }
    }
}

/// WAVE: a 32-step, 4-bit table drawn by touch: each step a column with its level marked across it.
pub fn wave(c: &mut Canvas, live: &Live, vis: &Visuals, th: &Theme) {
    let gh = 16 * WG_CH;
    for i in 0..32 {
        let x = WG_X + i * WG_CW;
        let v = live.wave[i as usize].min(15) as i32;
        let top = WG_Y + (15 - v) * WG_CH;
        c.rect(x + 1, WG_Y, WG_CW - 2, gh, TILE);
        c.rect_a(x + 1, top, WG_CW - 2, WG_Y + gh - top, th.accent, 0.16);
        c.rect(x + 1, top, WG_CW - 2, 3, th.accent);
        if i % 8 == 0 && i > 0 {
            c.rect(x, WG_Y, 1, gh, TICK);
        }
    }
    if vis.cursor < 32 {
        c.rect_a(WG_X + vis.cursor as i32 * WG_CW + 1, WG_Y, WG_CW - 2, gh, INK, 0.10);
    }
    words(c, &["PREV", "NEXT", "INVERT", "SMOOTH"], PX, WORDS_Y, 4 * WORD_W, 48, None, th.accent);
    let right = WG_X + 32 * WG_CW;
    let name = WAVE_NAMES[(live.wave_ix.max(0) as usize).min(WAVE_NAMES.len() - 1)];
    let nw = text(c, name, right, WORDS_Y + 33, Face::C24, INK, 1, 3.0);
    let cap = if vis.cursor < 32 { format!("STEP {}  \u{b7}  {}", vis.cursor + 1, live.wave[vis.cursor as usize]) } else { "DRAW ON THE GRID".to_string() };
    text(c, &cap, right - nw - 16, WORDS_Y + 31, Face::R14, DIM, 1, 1.5);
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

pub const MODE_NAMES: [&str; 4] = ["DRAW", "LOOP", "RELEASE", "END"];

/// MACRO: one step line (volume, arpeggio, pitch or duty) of the lead or bass instrument, with its loop and release
/// markers, and a playhead for every channel that is running it.
pub fn macros_view(c: &mut Canvas, live: &Live, th: &Theme, instr: usize, line: usize, mode: usize) {
    let m = &live.macs[instr.min(1)][line];
    let right = MG_X + 32 * MG_CW;
    words(c, &MACRO_NAMES, PX, PY, 4 * LINE_W, 48, Some(line), th.accent);
    let mark = |at: u8| if at == NONE { "\u{b7}".to_string() } else { (at + 1).to_string() };
    text(c, &format!("LENGTH {}   LOOP {}   RELEASE {}", m.len, mark(m.loop_at), mark(m.rel_at)), right, PY + 29, Face::R14, DIM, 1, 1.5);
    let (lo, hi) = macro_geometry(line);
    let zero_y = macro_y(line, 0.clamp(lo, hi));
    let (vy, base) = (MG_Y + MG_RAIL, MG_Y + MG_RAIL + MG_VH);
    c.rect(MG_X, vy, 32 * MG_CW, 1, LINE2);
    c.rect(MG_X, base, 32 * MG_CW, 1, LINE);
    for i in 0..32usize {
        let x = MG_X + i as i32 * MG_CW;
        if i % 4 == 0 {
            c.rect(x, vy - 4, 1, 4, TICK);
        }
        if i < m.len as usize {
            let y = macro_y(line, m.v[i] as i32);
            let (a, b) = (y.min(zero_y), y.max(zero_y));
            let released = m.rel_at != NONE && i >= m.rel_at as usize;
            c.rect_a(x + 2, a, MG_CW - 4, (b - a).max(3), th.accent, if released { 0.35 } else { 0.22 });
            c.rect(x + 2, if y <= zero_y { a } else { b - 3 }, MG_CW - 4, 3, if released { DIM } else { th.accent });
        } else {
            c.rect(x + 2, zero_y, MG_CW - 4, 1, LINE2);
        }
    }
    if lo < 0 {
        c.rect(MG_X, zero_y, 32 * MG_CW, 1, TICK);
    }
    // the markers: a letter on the rail and a hairline down the values
    let flag = |c: &mut Canvas, at: i32, txt: &str, rgb: u32| {
        let x = MG_X + at * MG_CW;
        text(c, txt, x + MG_CW / 2, MG_Y + 16, Face::M14, rgb, 0, 0.0);
        c.rect(x, vy, 1, MG_VH, rgb);
    };
    if m.loop_at != NONE && m.loop_at == m.rel_at {
        flag(c, m.loop_at as i32, "LR", INK);
    } else {
        if m.loop_at != NONE {
            flag(c, m.loop_at as i32, "L", INK);
        }
        if m.rel_at != NONE {
            flag(c, m.rel_at as i32, "R", DIM);
        }
    }
    c.rect((MG_X + m.len as i32 * MG_CW).min(right - 1), vy, 1, MG_VH, TICK);
    // playheads
    for i in 0..live.nch {
        let ch = &live.chans[i];
        let ins = if ch.role == 1 { 1 } else { 0 };
        if ch.on && ins == instr.min(1) {
            let x = MG_X + (ch.macpos[line] as i32).min(31) * MG_CW;
            c.rect_a(x + 1, vy, MG_CW - 2, MG_VH, INK, 0.08);
            c.rect(x + 2, vy - 3, MG_CW - 4, 3, INK);
        }
    }
    segments(c, &INSTR_NAMES, MAC_INSTR.0, MAC_INSTR.1 + 4, MAC_INSTR.2, 40, Some(instr.min(1)), Face::M14);
    segments(c, &MODE_NAMES, MAC_MODE.0, MAC_MODE.1 + 4, MAC_MODE.2, 40, Some(mode.min(3)), Face::M14);
}

/// SPECTRUM: forty-eight log-spaced bands of the real output as thin lines, each with a tick where it last peaked.
pub fn spectrum(c: &mut Canvas, live: &Live, vis: &Visuals, th: &Theme) {
    let (x0, base, hh, bw) = (PX + 2, PY + PH - 36, 236, 13);
    for g in 0..5 {
        let y = base - hh * g / 4;
        c.rect(PX, y, BANDS as i32 * bw + 4, 1, if g == 0 { LINE2 } else { LINE });
    }
    for i in 0..BANDS {
        let h = (vis.spec[i] * hh as f32) as i32;
        let x = x0 + i as i32 * bw;
        if h > 1 {
            c.rect_a(x + 4, base - h, 3, h, th.accent, 0.45 + 0.55 * vis.spec[i]);
        }
        let ph = (vis.peaks[i] * hh as f32) as i32;
        if ph > 2 {
            c.rect(x + 2, base - ph - 2, 7, 1, INK);
        }
    }
    text(c, "HZ", PX, base + 22, Face::R14, DIM, -1, 1.5);
    for (f, txt) in [(100.0f32, "100"), (1000.0, "1K"), (10_000.0, "10K")] {
        let i = (BANDS as f32 * (f / 40.0).ln() / 400.0f32.ln()).clamp(0.0, BANDS as f32);
        text(c, txt, x0 + (i * bw as f32) as i32, base + 22, Face::R14, DIM, 0, 1.5);
    }
    text(c, if live.raw { "RAW  \u{b7}  ALIASED" } else { "CLEAN  \u{b7}  BAND-LIMITED" }, PX + PW - 2, PY + 16, Face::R14, DIM, 1, 2.0);
}
