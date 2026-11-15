//! What Sorter's panel shows: everything `flavour_sampler_sorter.slint` draws, as plain data (`SorterExtra`), and the
//! picture of the map itself, which Rust paints because it is thousands of glowing dots.
//!
//! The panel is 800 x 432; the map is 520 x 316 of it, painted at twice that so it stays sharp. All positions in the
//! marks are in the map's own (logical) pixels.

use super::*;

/// A place on the map (or on its islands): a label, a pad's dot, the cursor.
#[derive(Clone, Debug, Default)]
pub struct Mark {
    pub x: f32,
    pub y: f32,
    pub rgb: u32,
    pub text: String,
    pub n: i32,
    pub shown: bool,
}

/// A kind chip: ALL (id 0) or one kind (id = kind + 1).
#[derive(Clone, Debug, Default)]
pub struct Chip {
    pub id: i32,
    pub name: String,
    pub count: i32,
    pub rgb: u32,
    pub on: bool,
    pub all: bool,
}

/// The sound being looked at: its name, kind, outline, measurements and where it is playing.
#[derive(Clone, Debug, Default)]
pub struct Card {
    pub has: bool,
    pub name: String,
    pub folder: String,
    pub kind: String,
    pub rgb: u32,
    pub unsure: bool,
    pub is_loop: bool,
    pub wave: String,
    /// 0..1 along the sound while it plays; -1 when it is not the one playing.
    pub head: f32,
    pub playing: bool,
    pub labels: Vec<String>,
    pub values: Vec<String>,
    pub level: f32,
}

/// One of the 16 pads: the sound it plays is among the most like the one you're on.
#[derive(Clone, Debug, Default)]
pub struct Pad {
    pub n: i32,
    pub rgb: u32,
    pub on: bool,
    pub label: String,
    pub playing: bool,
}

/// A row of the list.
#[derive(Clone, Debug, Default)]
pub struct Row {
    pub index: i32,
    pub name: String,
    pub folder: String,
    pub kind: String,
    pub rgb: u32,
    pub secs: String,
    pub info: String,
    pub thumb: String,
    pub level: f32,
    pub selected: bool,
    pub is_loop: bool,
    pub unsure: bool,
}

/// A pad of the kit.
#[derive(Clone, Debug, Default)]
pub struct Cell {
    pub n: i32,
    pub kind: String,
    pub rgb: u32,
    pub name: String,
    pub secs: String,
    pub info: String,
    pub thumb: String,
    pub filled: bool,
    pub locked: bool,
    pub selected: bool,
    pub playing: bool,
}

/// Everything the panel needs for one frame.
#[derive(Clone, Default)]
pub struct SorterExtra {
    /// 0 map, 1 list, 2 kit.
    pub view: i32,
    pub menu: bool,
    /// 0 a library; 1 nothing to hear; 2 listening for the first time.
    pub state: i32,
    pub busy: bool,
    pub progress: f32,
    pub count: i32,
    pub status: String,
    pub status2: String,
    pub folder: String,
    pub engine: String,
    pub message: String,
    pub hint_keys: Vec<String>,
    pub hint_texts: Vec<String>,
    /// The map as RGBA, `map_size` pixels; a new `map_gen` means new pixels.
    pub map: Option<Arc<Vec<u8>>>,
    pub map_size: (u32, u32),
    pub map_gen: u64,
    pub zoom_text: String,
    pub zoomed: bool,
    pub cursor: Mark,
    pub marks: Vec<Mark>,
    pub names: Vec<Mark>,
    pub lines: String,
    pub chips: Vec<Chip>,
    /// Index of the chip to keep in view: the first kind that is on, else 0.
    pub chip_focus: i32,
    pub card: Card,
    pub pads: Vec<Pad>,
    pub sort: i32,
    pub sorts: Vec<String>,
    pub rows: Vec<Row>,
    pub row_first: i32,
    pub row_total: i32,
    pub cells: Vec<Cell>,
    pub kit_sel: i32,
    pub kit_seed: String,
    pub kit_take: i32,
    pub kit_filled: i32,
    pub kit_locked: i32,
    pub menu_rows: Vec<String>,
    pub menu_values: Vec<String>,
    pub menu_sel: i32,
}

/// The map's picture and when it was last painted.
#[derive(Default)]
pub(super) struct MapCache {
    buf: Arc<Vec<u8>>,
    key: Option<(u32, u32, u32, u16, usize, usize, bool)>,
    gen: u64,
    in_view: usize,
}

/// Map pixels drawn per panel pixel.
pub const SCALE: usize = 2;
/// The panel's list shows this many rows.
pub const LIST_ROWS: usize = 7;

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn blend(buf: &mut [u8], i: usize, c: [f32; 3], a: f32) {
    if a <= 0.0 {
        return;
    }
    let a = a.min(1.0);
    for k in 0..3 {
        let d = buf[i + k] as f32;
        buf[i + k] = (d + (c[k] * 255.0 - d) * a) as u8;
    }
}

/// One dot, anti-aliased, with a dark rim that keeps neighbours apart and a sheen on the bigger ones; a loop is a ring.
fn dot(buf: &mut [u8], bw: usize, bh: usize, cx: f32, cy: f32, r: f32, col: [f32; 3], ring: bool, alpha: f32) {
    let sc = SCALE as f32;
    let reach = r + 2.0 * sc;
    let x0 = ((cx - reach).floor().max(0.0)) as usize;
    let y0 = ((cy - reach).floor().max(0.0)) as usize;
    let x1 = ((cx + reach).ceil().min(bw as f32 - 1.0)).max(0.0) as usize;
    let y1 = ((cy + reach).ceil().min(bh as f32 - 1.0)).max(0.0) as usize;
    for py in y0..=y1 {
        for px in x0..=x1 {
            let (dx, dy) = (px as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
            let d = (dx * dx + dy * dy).sqrt();
            let i = (py * bw + px) * 4;
            let rim = ((r + 1.6 * sc - d) / sc).clamp(0.0, 1.0);
            blend(buf, i, [0.0, 0.02, 0.04], 0.55 * rim * alpha);
            if ring {
                let cov = (0.95 * sc - (d - (r - 0.95 * sc)).abs() + 0.5).clamp(0.0, 1.0);
                blend(buf, i, col, cov * alpha);
            } else {
                let cov = (r - d + 0.5).clamp(0.0, 1.0);
                blend(buf, i, col, cov * alpha);
                if r > 3.0 * sc {
                    let (sx, sy) = (px as f32 + 0.5 - (cx - 0.28 * r), py as f32 + 0.5 - (cy - 0.3 * r));
                    let s = ((0.4 * r - (sx * sx + sy * sy).sqrt()) / (0.3 * sc)).clamp(0.0, 1.0) * 0.32 * cov;
                    blend(buf, i, [1.0, 1.0, 1.0], s * alpha);
                }
            }
        }
    }
}

fn rect(buf: &mut [u8], bw: usize, bh: usize, x: i32, y: i32, w: i32, h: i32, col: [f32; 3], a: f32) {
    for py in y.max(0)..(y + h).min(bh as i32) {
        for px in x.max(0)..(x + w).min(bw as i32) {
            blend(buf, (py as usize * bw + px as usize) * 4, col, a);
        }
    }
}

/// A waveform outline as bars, in a `w` x `h` box (a Slint Path in those pixels).
pub(super) fn wave_path(bins: &[u8], w: f32, h: f32) -> String {
    if bins.is_empty() {
        return String::new();
    }
    let n = bins.len() as f32;
    let step = w / n;
    let gap = (step * 0.28).min(1.6);
    let mut s = String::with_capacity(bins.len() * 36);
    for (i, &b) in bins.iter().enumerate() {
        let half = ((b as f32 / 255.0).max(0.05) * (h / 2.0 - 0.5)).max(0.8);
        let (x0, x1) = (i as f32 * step + gap / 2.0, (i as f32 + 1.0) * step - gap / 2.0);
        let (y0, y1) = (h / 2.0 - half, h / 2.0 + half);
        s += &format!("M {x0:.1} {y0:.1} L {x1:.1} {y0:.1} L {x1:.1} {y1:.1} L {x0:.1} {y1:.1} Z ");
    }
    s
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-6).log10()
}

fn secs_text(s: f32) -> String {
    if s >= 10.0 {
        format!("{s:.1} s")
    } else if s >= 1.0 {
        format!("{s:.2} s")
    } else {
        format!("{:.0} ms", s * 1000.0)
    }
}

/// "A3 · -12 dB" or "~120 bpm · -9 dB": what a row says besides its name.
fn info_text(a: &Analysis) -> String {
    let mut parts: Vec<String> = Vec::new();
    if a.is_loop && a.bpm > 0.0 {
        parts.push(format!("~{:.0} bpm", a.bpm));
    } else if a.pitch > 0.0 {
        parts.push(note_name(a.pitch));
    }
    if a.rms > 0.0 {
        parts.push(format!("{:.0} dB", db(a.rms)));
    }
    parts.join(" \u{B7} ")
}

fn level_norm(a: &Analysis) -> f32 {
    if a.rms <= 0.0 {
        0.0
    } else {
        ((db(a.rms) + 48.0) / 48.0).clamp(0.0, 1.0)
    }
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(n.saturating_sub(1)).collect();
        t.push('\u{2026}');
        t
    }
}

impl Sorter {
    /// The kind chips: ALL, then each kind that has sounds in it.
    fn chips(&self) -> Vec<Chip> {
        let total: usize = self.counts.iter().sum();
        let mut v = vec![Chip { id: 0, name: "ALL".into(), count: total as i32, rgb: 0xE8F1F5, on: self.mask == ALL, all: true }];
        for c in 0..CATS {
            if self.counts[c] > 0 {
                v.push(Chip { id: c as i32 + 1, name: kind_name(c).to_uppercase(), count: self.counts[c] as i32, rgb: class_hex(c), on: self.mask & (1 << c) != 0, all: false });
            }
        }
        v
    }

    fn card(&self, es: &[Entry], i: usize) -> Card {
        let Some(e) = es.get(i) else { return Card::default() };
        let a = &e.a;
        let kind = if a.is_loop {
            format!("LOOP \u{B7} {} HITS \u{B7} STARTS {}", a.hits, CLASSES[a.class].to_uppercase())
        } else if a.confident() {
            format!("{} {:.0}%", CLASSES[a.class].to_uppercase(), a.probs[a.class] * 100.0)
        } else {
            format!("{}? {:.0}%", CLASSES[a.class].to_uppercase(), a.probs[a.class] * 100.0)
        };
        let folder = Path::new(&e.path).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        let (pos, len) = (self.play_pos.load(Ordering::Relaxed), self.play_len.load(Ordering::Relaxed));
        let mine = self.auditioning == Some(i) && len > 0;
        let dash = || "\u{2014}".to_string();
        Card {
            has: true,
            name: e.name(),
            folder,
            kind,
            rgb: class_hex(cat_of(e)),
            unsure: !a.is_loop && !a.confident(),
            is_loop: a.is_loop,
            wave: wave_path(&a.wave, 232.0, 52.0),
            head: if mine { (pos as f32 / len as f32).min(1.0) } else { -1.0 },
            playing: mine && pos < len,
            labels: vec!["LENGTH".into(), "LEVEL".into(), if a.is_loop { "TEMPO".into() } else { "PITCH".into() }, "PEAK".into()],
            values: vec![
                secs_text(a.secs),
                if a.rms > 0.0 { format!("{:.0} dB", db(a.rms)) } else { dash() },
                if a.is_loop {
                    if a.bpm > 0.0 { format!("~{:.0}", a.bpm) } else { dash() }
                } else if a.pitch > 0.0 {
                    note_name(a.pitch)
                } else {
                    dash()
                },
                if a.peak > 0.0 { format!("{:.0} dB", db(a.peak)) } else { dash() },
            ],
            level: level_norm(a),
        }
    }

    fn row(&self, es: &[Entry], index: usize, i: usize, selected: bool) -> Row {
        let e = &es[i];
        let a = &e.a;
        let kind = if a.is_loop { "LOOP".to_string() } else { format!("{}{}", CLASSES[a.class].to_uppercase(), if a.confident() { "" } else { "?" }) };
        Row {
            index: index as i32,
            name: short(&e.name(), 40),
            folder: short(&Path::new(&e.path).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default(), 26),
            kind,
            rgb: class_hex(cat_of(e)),
            secs: secs_text(a.secs),
            info: info_text(a),
            thumb: wave_path(&a.wave, 96.0, 24.0),
            level: level_norm(a),
            selected,
            is_loop: a.is_loop,
            unsure: !a.is_loop && !a.confident(),
        }
    }

    pub(super) fn build_extra(&mut self) -> SorterExtra {
        let s = Arc::clone(&self.s);
        let es = s.entries.lock().unwrap_or_else(|p| p.into_inner());
        let busy = s.busy.load(Ordering::Relaxed);
        let (done, total) = (s.done.load(Ordering::Relaxed), s.total.load(Ordering::Relaxed));
        let mut x = SorterExtra { view: self.view as i32, menu: self.menu, busy, count: es.len() as i32, ..Default::default() };
        x.progress = if total > 0 { (done as f32 / total as f32).clamp(0.0, 1.0) } else { 0.0 };
        x.state = if es.is_empty() { if busy { 2 } else { 1 } } else { 0 };
        x.folder = {
            let comps: Vec<String> = self.media.components().rev().take(2).map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
            comps.into_iter().rev().collect::<Vec<_>>().join("/") + "/"
        };
        x.engine = s.load.lock().map(|l| l.clone()).unwrap_or_default();
        if self.message.1 > 0 {
            x.message = self.message.0.clone();
        }
        let kinds = self.counts.iter().filter(|&&c| c > 0).count();
        if busy {
            x.status = format!("Listening {} of {}", thousands(done), thousands(total));
            if let Some(t0) = self.scan_started {
                let el = t0.elapsed().as_secs_f32();
                if el > 1.5 && done > 0 {
                    let rate = done as f32 / el;
                    let left = (total.saturating_sub(done)) as f32 / rate.max(0.01);
                    x.status2 = format!("{rate:.0} a second \u{B7} {} left", if left >= 90.0 { format!("{:.0} min", left / 60.0) } else { format!("{:.0} s", left.max(1.0)) });
                }
            }
        } else {
            x.status = format!("{} sounds", thousands(es.len()));
            x.status2 = format!("{kinds} kinds");
        }
        let hints: Vec<(&str, &str)> = if self.menu {
            vec![("UP DOWN", "row"), ("LEFT RIGHT", "change"), ("SELECT", "run"), ("R1", "close")]
        } else if es.is_empty() {
            vec![("R1", "menu"), ("F2", "view")]
        } else {
            match VIEWS[self.view] {
                View::Map => vec![("D-PAD", "walk"), ("L1+LEFT RIGHT", "zoom"), ("SELECT", "play"), ("PADS", "16 most alike"), ("L1", "kind"), ("F2", "view"), ("R1", "menu")],
                View::List => vec![("UP DOWN", "sound"), ("LEFT RIGHT", "sort"), ("L1+LEFT RIGHT", "page"), ("SELECT", "play"), ("PADS", "most alike"), ("L1", "kind"), ("F2", "view")],
                View::Kit => vec![("PADS", "play"), ("L1+LEFT RIGHT", "pad"), ("UP DOWN", "swap"), ("LEFT RIGHT", "take"), ("SELECT", "build"), ("L1", "lock"), ("K2", "export")],
            }
        };
        x.hint_keys = hints.iter().map(|h| h.0.to_string()).collect();
        x.hint_texts = hints.iter().map(|h| h.1.to_string()).collect();
        x.menu_sel = self.menu_sel as i32;
        let on = |b: bool| if b { "ON" } else { "OFF" };
        x.menu_rows = ["View", "Dots sized by", "Play while walking", "Lines to the pads", "Names on the map", "Rescan the library", "Export the kit"].iter().map(|s| s.to_string()).collect();
        x.menu_values = vec![
            ["MAP", "LIST", "KIT"][self.view].to_string(),
            if self.opts.size_by_loud { "LEVEL" } else { "LENGTH" }.to_string(),
            on(self.opts.audition_on_walk).to_string(),
            on(self.opts.lines).to_string(),
            on(self.opts.names).to_string(),
            format!("{} sounds", thousands(es.len())),
            format!("{} of 16 pads", self.kit.iter().filter(|k| k.is_some()).count()),
        ];
        if es.is_empty() {
            return x;
        }
        // the layout can be behind the library by a moment: lay it out now rather than show nothing
        if self.points.is_empty() {
            self.points = project(&es);
            self.points_for = es.len();
            self.points_ver = s.version.load(Ordering::Relaxed);
            self.counts = [0; CATS];
            for e in es.iter() {
                self.counts[cat_of(e)] += 1;
            }
            self.anchors = cluster_anchors(&es, &self.points);
            if !self.cursor_chosen {
                self.cur = typical_start(&es);
                self.cursor_chosen = true;
            }
            self.find_neighbours(&es);
        }
        self.cur = self.cur.min(es.len() - 1);
        let (pos, len) = (self.play_pos.load(Ordering::Relaxed), self.play_len.load(Ordering::Relaxed));
        let sounding = |i: usize| self.auditioning == Some(i) && len > 0 && pos < len;
        match VIEWS[self.view] {
            View::Map | View::List => {
                x.chips = self.chips();
                x.chip_focus = if x.chips.iter().skip(1).any(|c| c.on) && !x.chips[0].on { x.chips.iter().position(|c| c.on && !c.all).unwrap_or(0) as i32 } else { 0 };
                x.card = self.card(&es, self.cur);
                x.pads = (0..16)
                    .map(|p| match self.neighbours.get(p).and_then(|&i| es.get(i).map(|e| (i, e))) {
                        Some((i, e)) => Pad { n: p as i32 + 1, rgb: class_hex(cat_of(e)), on: true, label: short(&e.name(), 9), playing: sounding(i) },
                        None => Pad { n: p as i32 + 1, ..Default::default() },
                    })
                    .collect();
            }
            View::Kit => {}
        }
        match VIEWS[self.view] {
            View::Map => self.map_parts(&es, &mut x),
            View::List => {
                let list = self.list_with(&es);
                x.sorts = SORTS.iter().map(|s| s.label().to_string()).collect();
                x.sort = SORTS.iter().position(|&s| s == self.sort).unwrap_or(0) as i32;
                x.row_total = list.len() as i32;
                let first = self.list_pos.saturating_sub(LIST_ROWS / 2).min(list.len().saturating_sub(LIST_ROWS));
                x.row_first = first as i32;
                x.rows = list.iter().enumerate().skip(first).take(LIST_ROWS).map(|(r, &i)| self.row(&es, r, i, r == self.list_pos)).collect();
            }
            View::Kit => {
                let seed = self.kit_seed.and_then(|i| es.get(i));
                x.kit_seed = seed.map(|e| e.name()).unwrap_or_default();
                x.card = seed.map(|_| self.card(&es, self.kit_seed.unwrap_or(0))).unwrap_or_default();
                x.kit_take = self.variation as i32 + 1;
                x.kit_sel = self.kit_sel as i32;
                x.kit_filled = self.kit.iter().filter(|k| k.is_some()).count() as i32;
                x.kit_locked = self.locked.iter().filter(|&&l| l).count() as i32;
                x.cells = (0..16)
                    .map(|p| {
                        let class = KIT_SLOTS[p];
                        let mut c = Cell { n: p as i32 + 1, kind: CLASSES[class].to_uppercase(), rgb: class_hex(class), locked: self.locked[p], selected: p == self.kit_sel, ..Default::default() };
                        if let Some((i, e)) = self.kit[p].and_then(|i| es.get(i).map(|e| (i, e))) {
                            c.filled = true;
                            c.name = short(&e.name(), 22);
                            c.secs = secs_text(e.a.secs);
                            c.info = info_text(&e.a);
                            c.thumb = wave_path(&e.a.wave, 104.0, 20.0);
                            c.playing = sounding(i);
                        }
                        c
                    })
                    .collect();
            }
        }
        x
    }

    /// The map's picture, the cursor, the pads' dots and lines, and the islands' names.
    fn map_parts(&mut self, es: &[Entry], x: &mut SorterExtra) {
        self.render_map(es);
        x.map = Some(Arc::clone(&self.map.buf));
        x.map_size = ((MAP_W * SCALE) as u32, (MAP_H * SCALE) as u32);
        x.map_gen = self.map.gen;
        x.zoomed = self.zoom > 1.05;
        x.zoom_text = if self.zoom > 1.05 { format!("{:.1}x \u{B7} {} in view", self.zoom, thousands(self.map.in_view)) } else { "whole library".to_string() };
        let (w, h) = (MAP_W as f32, MAP_H as f32);
        let inside = |p: (f32, f32), m: f32| p.0 >= m && p.1 >= m && p.0 <= w - m && p.1 <= h - m;
        if let (Some(&p), Some(e)) = (self.points.get(self.cur), es.get(self.cur)) {
            let c = self.to_map(p);
            x.cursor = Mark { x: c.0, y: c.1, rgb: class_hex(cat_of(e)), text: short(&e.name(), 28), n: 0, shown: inside(c, 2.0) };
            let mut lines = String::new();
            // the numbered badges are drawn about 24 px wide: where the sounds sit closer than that on the map the
            // badges are pushed apart (and off the cursor) so every number can be read
            let mut at: Vec<(usize, usize, (f32, f32))> = Vec::new();
            for (n, &i) in self.neighbours.iter().enumerate() {
                if let (Some(_), Some(&q)) = (es.get(i), self.points.get(i)) { at.push((n, i, self.to_map(q))); }
            }
            let mut pos: Vec<(f32, f32)> = at.iter().map(|a| a.2).collect();
            spread_badges(&mut pos, c, 25.0);
            for (k, &(n, i, _)) in at.iter().enumerate() {
                let Some(e) = es.get(i) else { continue };
                let m = pos[k];
                if self.opts.lines {
                    if let Some((a, b)) = clip_line(c, m, w, h) {
                        lines += &format!("M {:.1} {:.1} L {:.1} {:.1} ", a.0, a.1, b.0, b.1);
                    }
                }
                x.marks.push(Mark { x: m.0, y: m.1, rgb: class_hex(cat_of(e)), text: if self.zoom >= 6.0 { short(&e.name(), 14) } else { String::new() }, n: n as i32 + 1, shown: inside(m, 6.0) });
            }
            x.lines = lines;
        }
        // the islands' names, biggest first, none on top of another
        if self.opts.names && self.zoom < 9.0 {
            let mut anchors = self.anchors.clone();
            anchors.sort_by(|a, b| b.2.cmp(&a.2));
            let mut placed: Vec<(f32, f32, f32)> = Vec::new();
            for (cat, p, n) in anchors {
                if self.mask & (1 << cat) == 0 {
                    continue;
                }
                let c = self.to_map(p);
                let text = format!("{} \u{B7} {}", kind_name(cat).to_uppercase(), thousands(n));
                let tw = 7.4 * text.chars().count() as f32 + 18.0;
                let at = (c.0, c.1 - 20.0);
                let ok = inside((at.0, at.1), 14.0) && at.0 - tw / 2.0 >= 2.0 && at.0 + tw / 2.0 <= w - 2.0 && !placed.iter().any(|&(px, py, pw)| (px - at.0).abs() < (pw + tw) / 2.0 + 4.0 && (py - at.1).abs() < 24.0);
                if ok {
                    placed.push((at.0, at.1, tw));
                }
                x.names.push(Mark { x: at.0, y: at.1, rgb: class_hex(cat), text, n: 0, shown: ok });
            }
        }
    }

    /// Paints the map: islands of soft colour where each kind gathers, then every sound a dot (a ring for a loop).
    fn render_map(&mut self, es: &[Entry]) {
        let key = (self.zoom.to_bits(), self.pan.0.to_bits(), self.pan.1.to_bits(), self.mask, es.len(), self.points_ver, self.opts.size_by_loud);
        if self.map.key == Some(key) && !self.map.buf.is_empty() {
            return;
        }
        let (w, h) = (MAP_W, MAP_H);
        let (bw, bh) = (w * SCALE, h * SCALE);
        let z = self.zoom;
        let lz = z.ln();
        let n = es.len().min(self.points.len());
        let screen: Vec<(f32, f32)> = (0..n).map(|i| self.to_map(self.points[i])).collect();

        // 1. where each kind gathers, as light on a quarter-size grid
        const Q: usize = 4;
        let (gw, gh) = (w / Q + 3, h / Q + 3);
        let mut field = vec![[0.0f32; 4]; gw * gh];
        let rad = (24.0 + 7.0 * lz.min(3.5)) / Q as f32;
        let ri = rad.ceil() as i32;
        let mut in_view = 0usize;
        for i in 0..n {
            let e = &es[i];
            if !self.visible(e) {
                continue;
            }
            let (x, y) = screen[i];
            if x >= 0.0 && y >= 0.0 && x <= w as f32 && y <= h as f32 {
                in_view += 1;
            }
            let m = rad * Q as f32 + 4.0;
            if x < -m || y < -m || x > w as f32 + m || y > h as f32 + m {
                continue;
            }
            let col = class_rgb(cat_of(e));
            let (cx, cy) = (x / Q as f32 + 1.0, y / Q as f32 + 1.0);
            for gy in ((cy as i32 - ri).max(0))..=((cy as i32 + ri).min(gh as i32 - 1)) {
                for gx in ((cx as i32 - ri).max(0))..=((cx as i32 + ri).min(gw as i32 - 1)) {
                    let (dx, dy) = (gx as f32 - cx, gy as f32 - cy);
                    let d2 = (dx * dx + dy * dy) / (rad * rad);
                    if d2 >= 1.0 {
                        continue;
                    }
                    let k = (1.0 - d2) * (1.0 - d2) * 0.15;
                    let f = &mut field[gy as usize * gw + gx as usize];
                    f[0] += col[0] * k;
                    f[1] += col[1] * k;
                    f[2] += col[2] * k;
                    f[3] += k;
                }
            }
        }

        // 2. the ground: glass, a faint grid that follows the zoom, the islands and their coasts
        let step = if z < 3.0 { 1.0 / 8.0 } else if z < 6.0 { 1.0 / 16.0 } else if z < 12.0 { 1.0 / 32.0 } else { 1.0 / 64.0 };
        let half = 0.5 / (z * MAP_E);
        let mut col_line = vec![false; w];
        let mut row_line = vec![false; h];
        let mut k = ((self.pan.0 - half) / step).ceil();
        while k * step <= self.pan.0 + half && k < 200.0 {
            let px = self.to_map((k * step, 0.0)).0.round() as i32;
            if px >= 0 && (px as usize) < w {
                col_line[px as usize] = true;
            }
            k += 1.0;
        }
        let mut k = ((self.pan.1 - half) / step).ceil();
        while k * step <= self.pan.1 + half && k < 200.0 {
            let py = self.to_map((0.0, k * step)).1.round() as i32;
            if py >= 0 && (py as usize) < h {
                row_line[py as usize] = true;
            }
            k += 1.0;
        }
        let bg = [6.0 / 255.0, 12.0 / 255.0, 17.0 / 255.0];
        let mut buf = vec![255u8; bw * bh * 4];
        for ly in 0..h {
            let fy = ly as f32 / Q as f32 + 1.0;
            let (y0, ty) = (fy as usize, fy.fract());
            for lx in 0..w {
                let fx = lx as f32 / Q as f32 + 1.0;
                let (x0, tx) = (fx as usize, fx.fract());
                let at = |gx: usize, gy: usize| field[gy * gw + gx];
                let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
                let mut f = [0.0f32; 4];
                for j in 0..4 {
                    f[j] = (a[j] * (1.0 - tx) + b[j] * tx) * (1.0 - ty) + (c[j] * (1.0 - tx) + d[j] * tx) * ty;
                }
                let mut rgb = bg;
                let dens = f[3];
                if dens > 1e-4 {
                    let hue = [f[0] / dens, f[1] / dens, f[2] / dens];
                    let fill = 0.40 * (1.0 - (-dens * 1.8).exp());
                    let coast = (-((dens - 0.5) / 0.07).powi(2)).exp() * 0.32;
                    rgb = mix(bg, [hue[0] * 0.92, hue[1] * 0.92, hue[2] * 0.92], fill);
                    for j in 0..3 {
                        rgb[j] += hue[j] * coast;
                    }
                }
                if col_line[lx] || row_line[ly] {
                    for c in rgb.iter_mut() {
                        *c += 0.03;
                    }
                }
                // a little darker toward the corners, like glass
                let (ex, ey) = (lx as f32 / w as f32 - 0.5, ly as f32 / h as f32 - 0.5);
                let v = 1.0 - 0.28 * (ex * ex + ey * ey);
                let px = [(rgb[0] * v).clamp(0.0, 1.0), (rgb[1] * v).clamp(0.0, 1.0), (rgb[2] * v).clamp(0.0, 1.0)];
                for sy in 0..SCALE {
                    for sx in 0..SCALE {
                        let i = ((ly * SCALE + sy) * bw + lx * SCALE + sx) * 4;
                        buf[i] = (px[0] * 255.0) as u8;
                        buf[i + 1] = (px[1] * 255.0) as u8;
                        buf[i + 2] = (px[2] * 255.0) as u8;
                    }
                }
            }
        }

        // 3. the sounds: the kinds not showing are faint specks, the rest dots sized by level or length
        let sc = SCALE as f32;
        let size_t = |e: &Entry| -> f32 {
            if self.opts.size_by_loud {
                ((db(e.a.rms) + 42.0) / 36.0).clamp(0.0, 1.0)
            } else {
                ((1.0 + e.a.secs * 4.0).ln() / (1.0 + 4.0 * 8.0f32).ln()).clamp(0.0, 1.0)
            }
        };
        for pass in 0..2 {
            for i in 0..n {
                let e = &es[i];
                let vis = self.visible(e);
                if (pass == 0) == vis {
                    continue;
                }
                let (x, y) = screen[i];
                if x < -14.0 || y < -14.0 || x > w as f32 + 14.0 || y > h as f32 + 14.0 {
                    continue;
                }
                if vis {
                    let r = ((2.3 + 2.7 * size_t(e)) * (1.0 + 0.30 * lz)).min(11.0);
                    dot(&mut buf, bw, bh, x * sc, y * sc, r * sc, class_rgb(cat_of(e)), e.a.is_loop, 1.0);
                } else {
                    dot(&mut buf, bw, bh, x * sc, y * sc, 1.5 * sc, [0.45, 0.52, 0.6], false, 0.4);
                }
            }
        }

        // 4. the minimap, once zoomed: the whole library in a corner with a frame on what's in view
        if z > 1.05 {
            let (mw, mh) = (112 * SCALE, 70 * SCALE);
            let (mx, my) = (bw - mw - 8 * SCALE, 8 * SCALE);
            rect(&mut buf, bw, bh, mx as i32, my as i32, mw as i32, mh as i32, [0.01, 0.03, 0.05], 0.82);
            let edge = [0.55, 0.7, 0.8];
            rect(&mut buf, bw, bh, mx as i32, my as i32, mw as i32, SCALE as i32, edge, 0.3);
            rect(&mut buf, bw, bh, mx as i32, (my + mh - SCALE) as i32, mw as i32, SCALE as i32, edge, 0.3);
            rect(&mut buf, bw, bh, mx as i32, my as i32, SCALE as i32, mh as i32, edge, 0.3);
            rect(&mut buf, bw, bh, (mx + mw - SCALE) as i32, my as i32, SCALE as i32, mh as i32, edge, 0.3);
            let to_mini = |p: (f32, f32)| (mx as f32 + 3.0 * sc + p.0 * (mw as f32 - 6.0 * sc), my as f32 + 3.0 * sc + (1.0 - p.1) * (mh as f32 - 6.0 * sc));
            let skip = (n / 3000).max(1);
            for i in (0..n).step_by(skip) {
                if !self.visible(&es[i]) {
                    continue;
                }
                let (px, py) = to_mini(self.points[i]);
                rect(&mut buf, bw, bh, px as i32, py as i32, SCALE as i32, SCALE as i32, class_rgb(cat_of(&es[i])), 0.95);
            }
            let (a, b) = (to_mini((self.pan.0 - half, self.pan.1 + half)), to_mini((self.pan.0 + half, self.pan.1 - half)));
            let (x0, x1) = (a.0.max(mx as f32) as i32, b.0.min((mx + mw - SCALE) as f32) as i32);
            let (y0, y1) = (a.1.max(my as f32) as i32, b.1.min((my + mh - SCALE) as f32) as i32);
            let t = SCALE as i32;
            rect(&mut buf, bw, bh, x0, y0, (x1 - x0 + t).max(t), t, [1.0, 1.0, 1.0], 0.95);
            rect(&mut buf, bw, bh, x0, y1, (x1 - x0 + t).max(t), t, [1.0, 1.0, 1.0], 0.95);
            rect(&mut buf, bw, bh, x0, y0, t, (y1 - y0 + t).max(t), [1.0, 1.0, 1.0], 0.95);
            rect(&mut buf, bw, bh, x1, y0, t, (y1 - y0 + t).max(t), [1.0, 1.0, 1.0], 0.95);
        }
        self.map.buf = Arc::new(buf);
        self.map.key = Some(key);
        self.map.gen += 1;
        self.map.in_view = in_view;
    }
}

/// Pushes badge centres apart until none is closer than `gap` to another or to the cursor `keep` (30 passes of
/// pairwise relaxation; a badge exactly on another splits along a fixed angle, so the result never varies).
pub fn spread_badges(pos: &mut [(f32, f32)], keep: (f32, f32), gap: f32) {
    for _ in 0..30 {
        let mut moved = false;
        for i in 0..pos.len() {
            let (dx, dy) = (pos[i].0 - keep.0, pos[i].1 - keep.1);
            let d = (dx * dx + dy * dy).sqrt();
            if d < gap {
                let (ux, uy) = if d < 1e-4 { ((i as f32 * 2.4).cos(), (i as f32 * 2.4).sin()) } else { (dx / d, dy / d) };
                pos[i].0 += ux * (gap - d);
                pos[i].1 += uy * (gap - d);
                moved = true;
            }
            for j in i + 1..pos.len() {
                let (dx, dy) = (pos[j].0 - pos[i].0, pos[j].1 - pos[i].1);
                let d = (dx * dx + dy * dy).sqrt();
                if d >= gap { continue; }
                let (ux, uy) = if d < 1e-4 { ((j as f32 * 2.4).cos(), (j as f32 * 2.4).sin()) } else { (dx / d, dy / d) };
                let m = (gap - d) * 0.5;
                pos[i].0 -= ux * m; pos[i].1 -= uy * m;
                pos[j].0 += ux * m; pos[j].1 += uy * m;
                moved = true;
            }
        }
        if !moved { break; }
    }
}

#[cfg(test)]
mod badge_tests {
    #[test]
    fn badges_on_one_spot_are_pushed_apart_and_off_the_cursor() {
        let mut pos = vec![(100.0f32, 100.0f32); 16];
        super::spread_badges(&mut pos, (100.0, 100.0), 25.0);
        for i in 0..16 {
            assert!(((pos[i].0 - 100.0).powi(2) + (pos[i].1 - 100.0).powi(2)).sqrt() >= 24.0, "badge {i} is on the cursor");
            for j in i + 1..16 {
                let d = ((pos[i].0 - pos[j].0).powi(2) + (pos[i].1 - pos[j].1).powi(2)).sqrt();
                assert!(d >= 22.0, "badges {i} and {j} are {d} apart");
            }
        }
        let mut far = vec![(10.0f32, 10.0f32), (200.0, 150.0)];
        super::spread_badges(&mut far, (100.0, 100.0), 25.0);
        assert_eq!(far, vec![(10.0, 10.0), (200.0, 150.0)], "badges with room stay put");
    }
}
