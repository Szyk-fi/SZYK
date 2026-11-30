//! The plain look shared by Encore, Chipset and Phrase: its type, its colours and its few shapes.
//!
//! The app pictures are drawn on a plain RGBA canvas that has no font engine (its own text is the Spleen bitmaps), so
//! the Barlow faces are baked into small coverage atlases by `tools/gen_ui_type.py` from the fonts in `assets/fonts/`
//! and included here. Three sizes only: 14, 24 and 46 px; nothing is smaller than 14.
//!
//! The colours: a black ground, warm ink, flat dark tiles and hairlines. An app adds one accent of its own.
//!
//! The shapes are the ones the look needs and the canvas does not have: a ring of stepped segments, a thin arc with
//! round ends, and a stack of flat translucent discs (the only glow there is: no gradients, no shadows, no blur);
//! then the furniture built from them: a flat tile, a plain word with an underline, a segmented control, a hairline
//! meter and the settings sheet.

use crate::apps::pedalboard::canvas::Canvas;
use std::f32::consts::TAU;

pub mod fine;
pub mod pan;
pub mod slide_kit;
pub mod wide_kit;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Face {
    /// Barlow 400, 14 px: captions.
    R14,
    /// Barlow 500, 14 px: labels and values.
    M14,
    /// Barlow 600, 14 px: the notes on pads and keys.
    S14,
    /// Barlow Condensed 600, 14 px: short names in small places.
    C14,
    /// Barlow Condensed 600, 24 px: the wordmark, numerals and the name of a mode.
    C24,
    /// Barlow Condensed 600, 46 px: the one large word or number of a screen.
    C46,
    /// Barlow Condensed 600, 16 px: the legends printed on a pedal (knob names, taglines, short names).
    C16,
    /// Righteous 24 px: a pedal's name plate, the rounded retro lettering.
    PRight,
    /// Rajdhani Bold 26 px: a pedal's name plate, the squared studio lettering.
    PRaj,
    /// DM Serif Display 24 px: a pedal's name plate, the vintage lettering.
    PSerif,
}

impl Face {
    fn blob(self) -> &'static [u8] {
        match self {
            Face::R14 => include_bytes!("type/barlow-regular-14.bin"),
            Face::M14 => include_bytes!("type/barlow-medium-14.bin"),
            Face::S14 => include_bytes!("type/barlow-semibold-14.bin"),
            Face::C14 => include_bytes!("type/barlow-condensed-semibold-14.bin"),
            Face::C24 => include_bytes!("type/barlow-condensed-semibold-24.bin"),
            Face::C46 => include_bytes!("type/barlow-condensed-semibold-46.bin"),
            Face::C16 => include_bytes!("type/barlow-condensed-semibold-16.bin"),
            Face::PRight => include_bytes!("type/righteous-24.bin"),
            Face::PRaj => include_bytes!("type/rajdhani-bold-26.bin"),
            Face::PSerif => include_bytes!("type/dmserif-24.bin"),
        }
    }
    /// The size in pixels.
    pub fn px(self) -> i32 {
        self.blob()[4] as i32
    }
}

struct Glyph {
    adv: f32,
    left: i32,
    top: i32,
    w: i32,
    h: i32,
    cov: &'static [u8],
}

fn glyph(face: Face, ch: char) -> Glyph {
    let b = face.blob();
    let n = b[5] as usize;
    let i = match ch {
        ' '..='~' => ch as usize - 32,
        '\u{b7}' => 95,
        _ => '?' as usize - 32,
    }
    .min(n - 1);
    let r = &b[6 + i * 12..6 + i * 12 + 12];
    let (w, h) = (r[6] as usize, r[7] as usize);
    let off = 6 + n * 12 + u32::from_le_bytes([r[8], r[9], r[10], r[11]]) as usize;
    Glyph { adv: u16::from_le_bytes([r[0], r[1]]) as f32 / 16.0, left: i16::from_le_bytes([r[2], r[3]]) as i32, top: i16::from_le_bytes([r[4], r[5]]) as i32, w: w as i32, h: h as i32, cov: &b[off..off + w * h] }
}

/// The width of `s` in pixels with `track` pixels between the letters.
pub fn width(s: &str, face: Face, track: f32) -> i32 {
    let n = s.chars().count();
    if n == 0 {
        return 0;
    }
    (s.chars().map(|ch| glyph(face, ch).adv).sum::<f32>() + track * (n - 1) as f32).ceil() as i32
}

/// `s` cut to the characters that fit in `max` pixels.
pub fn clip(s: &str, face: Face, track: f32, max: i32) -> String {
    let mut out = String::new();
    let mut w = 0.0;
    for ch in s.chars() {
        w += glyph(face, ch).adv;
        if w > max as f32 {
            break;
        }
        w += track;
        out.push(ch);
    }
    out.trim_end().to_string()
}

/// `s` if it fits in `max` pixels; else its start and two dots, so a cut name reads as cut.
pub fn elide(s: &str, face: Face, track: f32, max: i32) -> String {
    if width(s, face, track) <= max {
        return s.to_string();
    }
    let dots = "..";
    format!("{}{}", clip(s, face, track, max - width(dots, face, track) - track.ceil() as i32), dots)
}

/// Text with its baseline at `y`; `align`: -1 left, 0 centre, 1 right of `x`. Returns the width drawn.
pub fn text(c: &mut Canvas, s: &str, x: i32, y: i32, face: Face, rgb: u32, align: i8, track: f32) -> i32 {
    let w = width(s, face, track);
    let mut pen = match align {
        0 => x as f32 - w as f32 / 2.0,
        a if a > 0 => (x - w) as f32,
        _ => x as f32,
    };
    for ch in s.chars() {
        let g = glyph(face, ch);
        let (gx, gy) = (pen.round() as i32 + g.left, y - g.top);
        for row in 0..g.h {
            for col in 0..g.w {
                let a = g.cov[(row * g.w + col) as usize];
                if a != 0 {
                    c.put(gx + col, gy + row, rgb, a as f32 / 255.0);
                }
            }
        }
        pen += g.adv + track;
    }
    w
}

/// A ring of `lit.len()` stepped segments, the first starting at the top, clockwise. A lit step (its value is its
/// opacity) is `w` thick in `rgb`; the others are thin and dark. Under them runs a one-pixel circle.
pub fn steps(c: &mut Canvas, cx: f32, cy: f32, r: f32, w: f32, lit: &[f32], rgb: u32, gap: f32) {
    let n = lit.len().max(1);
    let pad = r + w / 2.0 + 1.0;
    let (lo, hi) = ((r - w / 2.0 - 1.0).max(0.0).powi(2), pad * pad);
    for yy in ((cy - pad) as i32).max(0)..((cy + pad) as i32 + 1).min(c.h) {
        for xx in ((cx - pad) as i32).max(0)..((cx + pad) as i32 + 1).min(c.w) {
            let (px, py) = (xx as f32 + 0.5 - cx, yy as f32 + 0.5 - cy);
            let d2 = px * px + py * py;
            if d2 < lo || d2 > hi {
                continue;
            }
            let rr = d2.sqrt();
            let off = (rr - r).abs();
            c.put(xx, yy, 0x242424, (1.0 - off).clamp(0.0, 1.0));
            let f = px.atan2(-py).rem_euclid(TAU) / TAU * n as f32;
            let i = (f as usize).min(n - 1);
            let fr = f - i as f32;
            let along = fr.min(1.0 - fr) * (TAU * rr / n as f32) - gap / 2.0;
            let (hw, col, a) = if lit[i] > 0.0 { (w / 2.0, rgb, lit[i]) } else { (w * 0.175, 0x2C2C2C, 1.0) };
            c.put(xx, yy, col, (along + 0.5).clamp(0.0, 1.0) * (hw - off + 0.5).clamp(0.0, 1.0) * a);
        }
    }
}

/// A thin arc with round ends from angle `a0` to `a1` (radians, 0 = up, clockwise, `a1` > `a0`), `w` thick.
pub fn arc(c: &mut Canvas, cx: f32, cy: f32, r: f32, w: f32, a0: f32, a1: f32, rgb: u32, alpha: f32) {
    let at = |a: f32| (cx + r * a.sin(), cy - r * a.cos());
    let (e0, e1) = (at(a0), at(a1));
    let (mut x0, mut x1, mut y0, mut y1) = (e0.0.min(e1.0), e0.0.max(e1.0), e0.1.min(e1.1), e0.1.max(e1.1));
    let n = (((a1 - a0) / 0.1).ceil() as i32).max(1);
    for k in 1..n {
        let p = at(a0 + (a1 - a0) * k as f32 / n as f32);
        (x0, x1, y0, y1) = (x0.min(p.0), x1.max(p.0), y0.min(p.1), y1.max(p.1));
    }
    let pad = w / 2.0 + 2.0;
    for yy in ((y0 - pad) as i32).max(0)..((y1 + pad) as i32 + 1).min(c.h) {
        for xx in ((x0 - pad) as i32).max(0)..((x1 + pad) as i32 + 1).min(c.w) {
            let (px, py) = (xx as f32 + 0.5, yy as f32 + 0.5);
            let rel = ((px - cx).atan2(cy - py) - a0).rem_euclid(TAU);
            let d = if rel <= a1 - a0 {
                (((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r).abs()
            } else {
                ((px - e0.0).powi(2) + (py - e0.1).powi(2)).min((px - e1.0).powi(2) + (py - e1.1).powi(2)).sqrt()
            };
            c.put(xx, yy, rgb, (w / 2.0 - d + 0.5).clamp(0.0, 1.0) * alpha);
        }
    }
}

/// The glow: flat translucent discs (radius, opacity) on top of each other, with the middle (`inner`) left black.
pub fn halo(c: &mut Canvas, cx: f32, cy: f32, discs: &[(f32, f32)], inner: f32, rgb: u32) {
    let pad = discs.iter().fold(0.0f32, |m, d| m.max(d.0));
    for yy in ((cy - pad) as i32).max(0)..((cy + pad) as i32 + 1).min(c.h) {
        for xx in ((cx - pad) as i32).max(0)..((cx + pad) as i32 + 1).min(c.w) {
            let d2 = (xx as f32 + 0.5 - cx).powi(2) + (yy as f32 + 0.5 - cy).powi(2);
            if d2 < inner * inner {
                continue;
            }
            for (r, a) in discs {
                if d2 <= r * r {
                    c.put(xx, yy, rgb, *a);
                }
            }
        }
    }
}

/// A chevron pointing left (`dir` < 0) or right, 8 px deep and 16 px tall, its point at (`x`, `y`).
pub fn chevron(c: &mut Canvas, x: f32, y: f32, dir: f32, rgb: u32) {
    c.line(x - 8.0 * dir, y - 8.0, x, y, 1.5, rgb);
    c.line(x, y, x - 8.0 * dir, y + 8.0, 1.5, rgb);
}

/// A small arrow, 10 px long, pointing up (`up`) or right, its middle at (`x`, `y`).
pub fn arrow(c: &mut Canvas, x: f32, y: f32, up: bool, rgb: u32) {
    if up {
        c.line(x, y + 5.0, x, y - 5.0, 1.2, rgb);
        c.line(x - 3.5, y - 1.5, x, y - 5.0, 1.2, rgb);
        c.line(x + 3.5, y - 1.5, x, y - 5.0, 1.2, rgb);
    } else {
        c.line(x - 5.0, y, x + 5.0, y, 1.2, rgb);
        c.line(x + 1.5, y - 3.5, x + 5.0, y, 1.2, rgb);
        c.line(x + 1.5, y + 3.5, x + 5.0, y, 1.2, rgb);
    }
}

// ---------------------------------------------------------------------------------------------- colours and furniture

/// The whole app picture: the screen's width, 1:1, above the shell's bottom bar.
pub const W: i32 = 800;
pub const H: i32 = 432;
pub const BG: u32 = 0x000000;
pub const INK: u32 = 0xEDE8DF;
pub const DIM: u32 = 0x8A857C;
/// A word that cannot be used now.
pub const OFF: u32 = 0x5A564F;
pub const TILE: u32 = 0x131313;
pub const LINE: u32 = 0x1E1E1E;
pub const LINE2: u32 = 0x2A2A2A;
pub const TICK: u32 = 0x4A4740;
/// A step under full ink: notes on pads, values in a list.
pub const SOFT: u32 = 0xCFCAC0;
/// The four lane colours (KIT, BASS, KEYS, LEAD), for screens that show several channels or outputs.
pub const LANE_RGB: [u32; 4] = [0xE8705F, 0x4FB6D9, 0xA58BE8, 0xE9B44C];

/// A flat tile.
pub fn tile(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, r: f32, rgb: u32) {
    c.rrect_a(x, y, w, h, r, rgb, 1.0);
}

/// A word in a row of plain words: lit with a 2 px underline when it is on, grey when it cannot be used.
pub fn word(c: &mut Canvas, s: &str, cx: i32, y: i32, on: bool, usable: bool, light: u32) {
    let col = if !usable {
        OFF
    } else if on {
        light
    } else {
        INK
    };
    text(c, s, cx, y, Face::M14, col, 0, 2.0);
    if on {
        c.rect(cx - 15, y + 9, 30, 2, light);
    }
}

/// A row of plain words in equal cells from `x`, `w` wide in all and `h` tall, with a short hairline between
/// neighbours: `on` is underlined in `light`. The words sit on the cell's middle line.
pub fn words(c: &mut Canvas, names: &[&str], x: i32, y: i32, w: i32, h: i32, on: Option<usize>, light: u32) {
    let n = names.len().max(1) as i32;
    for (k, name) in names.iter().enumerate() {
        let x0 = x + k as i32 * w / n;
        let x1 = x + (k as i32 + 1) * w / n;
        let lit = on == Some(k);
        text(c, name, (x0 + x1) / 2, y + h / 2 + 5, Face::M14, if lit { light } else { INK }, 0, 2.0);
        if lit {
            c.rect((x0 + x1) / 2 - 15, y + h / 2 + 14, 30, 2, light);
        }
        if k > 0 {
            c.rect(x0, y + h / 2 - 12, 1, 24, LINE2);
        }
    }
}

/// One segmented control: a tile of equal segments, the chosen one filled with ink and its word in black.
pub fn segments(c: &mut Canvas, names: &[&str], x: i32, y: i32, w: i32, h: i32, on: Option<usize>, face: Face) {
    tile(c, x, y, w, h, 12.0, TILE);
    let n = names.len().max(1) as i32;
    let (base, track) = if face == Face::C24 { (h / 2 + 8, 1.0) } else { (h / 2 + 5, 1.5) };
    for (k, name) in names.iter().enumerate() {
        let x0 = x + k as i32 * w / n;
        let sw = x + (k as i32 + 1) * w / n - x0;
        let lit = on == Some(k);
        if lit {
            tile(c, x0 + 3, y + 3, sw - 6, h - 6, 9.0, INK);
        }
        text(c, &clip(name, face, track, sw - 10), x0 + sw / 2, y + base, face, if lit { 0x000000 } else { INK }, 0, track);
    }
}

/// A hairline meter: a one-pixel rule `w` long that fills, two pixels thick, with the value (0..1).
pub fn meter(c: &mut Canvas, x: i32, y: i32, w: i32, frac: f32, rgb: u32) {
    c.rect(x, y + 1, w, 1, LINE2);
    let fw = (w as f32 * frac.clamp(0.0, 1.0)) as i32;
    if fw > 0 {
        c.rect(x, y, fw, 2, rgb);
    }
}

/// A line through `pts`, `t` thick, in one colour and opacity (the canvas's own `line` has no opacity).
pub fn trace(c: &mut Canvas, pts: &[(f32, f32)], t: f32, rgb: u32) {
    for p in pts.windows(2) {
        c.line(p[0].0, p[0].1, p[1].0, p[1].1, t, rgb);
    }
}

/// A row of small dots, the last at `right`: one per page or mode, the current one larger and in `light`.
pub fn dots(c: &mut Canvas, right: f32, y: f32, n: usize, at: usize, light: u32) {
    for i in 0..n {
        let x = right - 3.5 - (n - 1 - i) as f32 * 11.0;
        c.circle(x, y, if i == at { 3.5 } else { 2.5 }, if i == at { light } else { TICK });
    }
}

// the settings sheet
const COL_X: [i32; 2] = [24, 424];
const COL_W: i32 = 352;
const ROW_Y0: i32 = 56;
pub const ROW_H: i32 = 48;
pub const ROWS_PER_PAGE: usize = 12;
pub const SHEET_Y: i32 = 376;
pub const SHEET_H: i32 = 52;
/// The left edges of the sheet's four words, each `SHEET_W` wide.
pub const SHEET_X: [i32; 4] = [24, 174, 324, 626];
pub const SHEET_W: i32 = 150;

/// The rectangle of sheet row `i` on its page (0..12), column-major: six down the left, six down the right.
pub fn sheet_row(i: usize) -> (i32, i32, i32, i32) {
    let (col, r) = (i / 6, i % 6);
    (COL_X[col.min(1)], ROW_Y0 + r as i32 * ROW_H, COL_W, ROW_H)
}

/// One row of the sheet: its caption, its value, and where the value sits between its ends (0..1).
pub struct SheetRow<'a> {
    pub label: &'a str,
    pub value: &'a str,
    pub frac: f32,
}

/// What the settings sheet shows.
pub struct Sheet<'a> {
    /// Grey words after SETTINGS (they end in a middle dot), then one word in the accent.
    pub sub: &'a str,
    pub name: &'a str,
    pub accent: u32,
    pub rows: &'a [SheetRow<'a>],
    pub focus: usize,
    pub page: usize,
    pub pages: usize,
    pub status: &'a str,
    /// The four words along the bottom, at `SHEET_X`.
    pub words: [&'a str; 4],
}

/// The settings sheet: twelve rows a page in two columns, each a caption, its value and a hairline that fills with
/// the value; the row in focus is lit in the accent. Four plain words along the bottom.
pub fn sheet(c: &mut Canvas, s: &Sheet) {
    c.fill(BG);
    let rgb = s.accent;
    let x = 24 + text(c, "SETTINGS", 24, 31, Face::C24, INK, -1, 5.0) + 22;
    let x = x + text(c, s.sub, x, 30, Face::R14, DIM, -1, 1.5) + 8;
    text(c, s.name, x, 30, Face::M14, rgb, -1, 1.5);
    for i in 0..s.pages {
        let px = 776.0 - 3.5 - (s.pages - 1 - i) as f32 * 11.0;
        c.circle(px, 24.0, if i == s.page { 3.5 } else { 2.5 }, if i == s.page { INK } else { TICK });
    }
    c.rect(24, 48, 752, 1, LINE);
    for (i, row) in s.rows.iter().enumerate().take(ROWS_PER_PAGE) {
        let (x, y, w, _) = sheet_row(i);
        let on = i == s.focus;
        if on {
            c.circle(x as f32 - 10.0, y as f32 + 17.5, 3.0, rgb);
        }
        let lw = text(c, &clip(&row.label.to_uppercase(), Face::R14, 1.5, w / 2), x, y + 22, Face::R14, if on { INK } else { DIM }, -1, 1.5);
        text(c, &clip(&row.value.to_uppercase(), Face::M14, 1.0, w - lw - 16), x + w, y + 22, Face::M14, if on { rgb } else { SOFT }, 1, 1.0);
        c.rect(x, y + 34, w, 1, LINE2);
        let fw = (w as f32 * row.frac.clamp(0.0, 1.0)) as i32;
        if fw > 0 {
            c.rect(x, y + 33, fw, 2, if on { rgb } else { DIM });
        }
    }
    if !s.status.is_empty() {
        text(c, &clip(&s.status.to_uppercase(), Face::M14, 1.5, 720), W / 2, 364, Face::M14, INK, 0, 1.5);
    }
    c.rect(24, SHEET_Y, 752, 1, LINE);
    for (k, name) in s.words.iter().enumerate() {
        if name.is_empty() {
            continue;
        }
        text(c, name, SHEET_X[k] + SHEET_W / 2, SHEET_Y + 32, Face::M14, INK, 0, 2.0);
        if k > 0 {
            c.rect(SHEET_X[k], SHEET_Y + 15, 1, 24, LINE2);
        }
    }
}

/// The SNAP's four soft keys as plain words under a hairline (the Rove's sheet words, at the SNAP's size).
pub fn snap_keys(c: &mut Canvas, names: &[&str; 4], shift: bool) {
    c.rect(0, 219, 320, 1, LINE);
    for i in 0..4 {
        let (x, y, w, _) = crate::snap_input::fkey_cell(i);
        // a word too long for its key is set in the condensed face
        let face = if width(names[i], Face::M14, 1.0) <= w as i32 - 14 { Face::M14 } else { Face::C14 };
        text(c, &clip(names[i], face, 1.0, w as i32 - 4), (x + w / 2.0) as i32, y as i32 + 15, face, if shift { INK } else { SOFT }, 0, 1.0);
        if i > 0 {
            c.rect(x as i32 - 1, y as i32 + 4, 1, 12, LINE2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A black canvas (a new one is white).
    fn blank(w: usize, h: usize) -> Canvas {
        let mut c = Canvas::new(w, h);
        c.fill(BG);
        c
    }

    fn lit(c: &Canvas, x: i32, y: i32, w: i32, h: i32) -> usize {
        (y..y + h).flat_map(|yy| (x..x + w).map(move |xx| (xx, yy))).filter(|(xx, yy)| c.get(*xx, *yy) != 0).count()
    }

    #[test]
    fn the_baked_faces_are_the_three_sizes_and_nothing_is_under_14_px() {
        for (f, px) in [(Face::R14, 14), (Face::M14, 14), (Face::S14, 14), (Face::C14, 14), (Face::C24, 24), (Face::C46, 46)] {
            assert_eq!(f.px(), px, "{f:?}");
            assert!(width("CHIPSET", f, 0.0) > px * 2, "{f:?} has glyphs");
            assert_eq!(width("", f, 3.0), 0);
            assert!(width(&clip("A LONG LINE OF WORDS", f, 1.0, 60), f, 1.0) <= 60, "{f:?}: clip keeps to the width");
        }
        let mut c = blank(120, 40);
        let w = text(&mut c, "Aj", 10, 24, Face::M14, INK, -1, 0.0);
        assert!(lit(&c, 10, 8, w + 2, 22) > 20 && lit(&c, 0, 0, 120, 6) == 0 && lit(&c, 0, 32, 120, 8) == 0, "text sits on its baseline");
    }

    #[test]
    fn the_sheet_has_twelve_rows_and_four_words_none_under_48_px_and_none_overlapping() {
        let mut r: Vec<(i32, i32, i32, i32)> = (0..ROWS_PER_PAGE).map(sheet_row).collect();
        r.extend(SHEET_X.iter().map(|x| (*x, SHEET_Y, SHEET_W, SHEET_H)));
        for (i, a) in r.iter().enumerate() {
            assert!(a.2 >= 48 && a.3 >= 48 && a.0 >= 0 && a.1 >= 0 && a.0 + a.2 <= W && a.1 + a.3 <= H, "{a:?}");
            for b in &r[i + 1..] {
                assert!(a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1, "{a:?} overlaps {b:?}");
            }
        }
        let mut c = Canvas::new(W as usize, H as usize);
        let rows = [SheetRow { label: "Voice", value: "Square Lead", frac: 0.5 }, SheetRow { label: "Echo", value: "20%", frac: 0.2 }];
        sheet(&mut c, &Sheet { sub: "CHIPSET  \u{b7}", name: "PLAY", accent: 0x9BD67A, rows: &rows, focus: 1, page: 0, pages: 4, status: "", words: ["PAGE 1/4", "PRESETS", "", "CLOSE"] });
        let has = |rgb: u32| (0..H).any(|y| (0..W).any(|x| c.get(x, y) == rgb));
        assert!(has(0x9BD67A) && has(INK) && has(LINE2), "the accent, the ink and the hairlines are drawn");
        assert_eq!(lit(&c, SHEET_X[2] + 1, SHEET_Y + 1, SHEET_W - 2, SHEET_H - 1), 0, "an empty word draws nothing, not even its hairline");
    }

    #[test]
    fn a_segmented_control_fills_only_the_chosen_segment_and_words_underline_the_one_that_is_on() {
        let mut c = blank(300, 60);
        segments(&mut c, &["POLY", "ARP", "DRUMS"], 0, 10, 300, 40, Some(1), Face::M14);
        assert_eq!(c.get(150, 16), INK, "the chosen segment is ink");
        assert_eq!((c.get(50, 16), c.get(250, 16)), (TILE, TILE), "the others are the tile");
        let mut c = blank(300, 60);
        words(&mut c, &["PREV", "NEXT", "SMOOTH"], 0, 0, 300, 48, Some(2), 0x7FE0C0);
        assert_eq!(c.get(250, 39), 0x7FE0C0, "a 2 px underline in the accent");
        assert_eq!(lit(&c, 0, 37, 200, 4), 0, "and none under the others");
        assert_eq!((c.get(100, 24), c.get(200, 24)), (LINE2, LINE2), "a hairline between neighbours");
        let mut c = blank(120, 10);
        meter(&mut c, 10, 4, 100, 0.5, INK);
        assert_eq!((c.get(30, 4), c.get(30, 5), c.get(90, 4), c.get(90, 5)), (INK, INK, 0, LINE2), "a rule that fills two pixels thick");
    }
}
