//! The ROVE patch-guide graph picture.
use super::*;

/// A trace (-1..1) as the path the Rove screen's graph draws, on a 760 x 160 canvas.
/// The Rove graph panel, one picture per kind of instrument (760x160 canvas):
/// 0 scope line, 1 spectrum bars, 2 concentric rings with a strike marker,
/// 3 grain scatter in a window, 4 filled curve with a pivot, 5 step
/// segments, 6 mirrored envelope, 7 grain cloud (each grain a block placed by
/// position and height, as wide as it is long and as tall as it is loud, over a
/// faint strip of the output). Returns (stroked path, filled path).
/// Every shape is computed from the app's own trace.
pub(crate) fn rove_graph(r: &app::RoveExtra) -> (String, String, String, String) {
    use std::fmt::Write as _;
    let (kind, trace, grains) = (r.graph, r.trace.as_slice(), r.grains.as_slice());
    // The modular-B flavours (src/flavour/modular_b_geom.rs) draw their own pictures, kinds 70..=79.
    if (70..=79).contains(&kind) {
        let geo = flavour::modular_b_geom::Geo { trace, curve: &r.curve, hi: r.curve_hi, extras: &r.extras, grains };
        if let Some(p) = flavour::modular_b_geom::paths(kind, &geo) {
            return (p.stroke, p.fill, p.accent, p.dim);
        }
    }
    let mut accent = String::new();
    let mut dim = String::new();
    let n = trace.len();
    if n < 4 && !(8..=60).contains(&kind) {
        return ("M 0 80 L 760 80".into(), String::new(), accent, dim);
    }
    let n = n.max(4);
    let trace: Vec<f32> = if trace.len() < 4 { vec![0.0; 4] } else { trace.to_vec() };
    let trace = trace.as_slice();
    let peak = trace.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let gain = if peak > 0.001 { (0.9 / peak).clamp(1.0, 8.0) } else { 1.0 };
    let at = |f: f32| -> f32 { trace[((f * (n - 1) as f32) as usize).min(n - 1)] * gain };
    let rect = |s: &mut String, x: f32, y: f32, w: f32, h: f32| {
        let _ = write!(s, "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} Z ", x, y, x + w, y, x + w, y + h, x, y + h);
    };
    let mut stroke = String::new();
    let mut fill = String::new();
    match kind {
        1 => {
            // Spectrum: a DFT of the trace window, one bar per bin.
            const BARS: usize = 40;
            let m = n.min(128);
            let mut mags = [0.0f32; BARS];
            for (k, mag) in mags.iter_mut().enumerate() {
                let bin = (k + 1) as f32 * 0.8;
                let (mut re, mut im) = (0.0f32, 0.0f32);
                for (i, v) in trace.iter().take(m).enumerate() {
                    let a = std::f32::consts::TAU * bin * i as f32 / m as f32;
                    re += v * a.cos();
                    im -= v * a.sin();
                }
                *mag = (re * re + im * im).sqrt() / m as f32;
            }
            let top = mags.iter().fold(1e-4f32, |a, b| a.max(*b));
            for (k, mag) in mags.iter().enumerate() {
                let h = (mag / top).sqrt() * 140.0 * (top * 8.0).min(1.0).max(0.05);
                rect(&mut fill, 8.0 + k as f32 * 18.6, 154.0 - h.max(2.0), 10.0, h.max(2.0));
            }
            stroke.push_str("M 0 154 L 760 154");
        }
        2 => {
            // Rings: three concentric dotted rings, each swelling with its third of the trace.
            for (ring, r0) in [30.0f32, 55.0, 78.0].iter().enumerate() {
                let (a, b) = (ring * n / 3, (ring + 1) * n / 3);
                let e = (trace[a..b].iter().map(|v| v * v).sum::<f32>() / (b - a) as f32).sqrt() * gain;
                let r = r0 + e.min(1.0) * 8.0;
                let dots = (std::f32::consts::TAU * r / 15.7) as usize;
                for d in 0..dots {
                    let t = d as f32 / dots as f32 * std::f32::consts::TAU;
                    rect(&mut fill, 380.0 + r * t.cos() - 2.5, 80.0 + r * t.sin() * 0.95 - 2.5, 5.0, 5.0);
                }
            }
            // The strike marker rides the latest sample.
            let level = at(1.0).abs().min(1.0);
            let (cx, cy, rr) = (380.0 + 55.0, 80.0, 5.0 + level * 5.0);
            let _ = write!(fill, "M {:.1} {:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {:.1} Z ", cx - rr, cy, cx + rr, cy, cx - rr, cy);
            stroke.push_str("M 380 80 L 435 80");
        }
        3 => {
            // Grains: a scatter of short ticks, and the window they are drawn from.
            let mut energy = 0.0f32;
            for g in 0..60 {
                let f = g as f32 / 59.0;
                let v = at(f);
                energy += v.abs();
                rect(&mut fill, f * 740.0 + 4.0, 80.0 - v.clamp(-1.0, 1.0) * 68.0, 14.0, 3.0);
            }
            let w = (60.0 + energy / 60.0 * 300.0).clamp(60.0, 360.0);
            let (x0, x1) = (380.0 - w / 2.0, 380.0 + w / 2.0);
            let _ = write!(stroke, "M {x0:.1} 6 L {x1:.1} 6 L {x1:.1} 154 L {x0:.1} 154 Z");
        }
        4 => {
            // Filled curve (an envelope or LFO), with a pivot line at its peak.
            let mut peak_i = 0;
            let _ = write!(fill, "M 0 150 ");
            for i in 0..n {
                let x = i as f32 * 760.0 / (n - 1) as f32;
                let y = 150.0 - (trace[i].clamp(-1.0, 1.0) * 0.5 + 0.5) * 140.0;
                if trace[i] > trace[peak_i] { peak_i = i; }
                let _ = write!(fill, "L {x:.1} {y:.1} ");
                let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            let _ = write!(fill, "L 760 150 Z ");
            let px = peak_i as f32 * 760.0 / (n - 1) as f32;
            let _ = write!(stroke, "M {px:.1} 6 L {px:.1} 154");
        }
        5 => {
            // Segments: eight steps, each as tall as its stretch of the output.
            for seg in 0..8 {
                let (a, b) = (seg * n / 8, ((seg + 1) * n / 8).max(seg * n / 8 + 1));
                let m = trace[a..b].iter().sum::<f32>() / (b - a) as f32;
                let h = (m.clamp(0.0, 1.0) * 140.0).max(3.0);
                rect(&mut fill, seg as f32 * 95.0 + 3.0, 154.0 - h, 89.0, h);
            }
            stroke.push_str("M 0 154 L 760 154");
        }
        8 | 9 => {
            // A curve over time (an envelope or a segment chain), the picked part in the accent.
            let pts: Vec<(f32, f32)> = r.curve.iter().map(|p| (p[0] * 760.0, 150.0 - p[1].clamp(0.0, 1.0) * 140.0)).collect();
            for (i, (x, y)) in pts.iter().enumerate() {
                let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            if kind == 9 && !pts.is_empty() {
                let _ = write!(fill, "M 0 150 ");
                for (x, y) in &pts { let _ = write!(fill, "L {x:.1} {y:.1} "); }
                let _ = write!(fill, "L 760 150 Z ");
            }
            let (h0, h1) = (r.curve_hi[0] * 760.0, r.curve_hi[1] * 760.0);
            if r.curve_hi[1] > r.curve_hi[0] {
                let mut started = false;
                for w in r.curve.windows(2) {
                    let (a, b) = ((w[0][0] * 760.0, 150.0 - w[0][1] * 140.0), (w[1][0] * 760.0, 150.0 - w[1][1] * 140.0));
                    if b.0 >= h0 - 0.5 && a.0 <= h1 + 0.5 {
                        if !started { let _ = write!(accent, "M {:.1} {:.1} ", a.0, a.1); started = true; }
                        let _ = write!(accent, "L {:.1} {:.1} ", b.0, b.1);
                    }
                }
            }
        }
        50 => {
            // Dexed: the six operators' output levels as columns on the left,
            // the output waveform on the right.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let ops = r.curve.len().max(1) as f32;
            let colw = 270.0 / ops;
            for (i, p) in r.curve.iter().enumerate() {
                let bh = (p[1].clamp(0.0, 1.0) * (h - 40.0)).max(2.0);
                rect(&mut fill, 10.0 + i as f32 * colw + 4.0, h - 14.0 - bh, colw - 8.0, bh);
                let _ = write!(dim, "M {:.1} {:.1} L {:.1} {:.1} ", 10.0 + i as f32 * colw + 4.0, h - 14.0, 10.0 + (i as f32 + 1.0) * colw - 4.0, h - 14.0);
            }
            let (x0, x1) = (300.0, w - 10.0);
            for (i, v) in trace.iter().enumerate() {
                let x = x0 + i as f32 * (x1 - x0) / (n - 1) as f32;
                let y = h / 2.0 - (v * gain).clamp(-1.0, 1.0) * (h / 2.0 - 12.0);
                let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            let _ = write!(dim, "M {x0:.1} {:.1} L {x1:.1} {:.1} ", h / 2.0, h / 2.0);
        }
        54 => {
            // Ledger: the pattern grid. One lane per track down the picture,
            // the rows across; a hit as a block sized by its volume, the row
            // playing as a column in the accent; the output faint behind.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let len = r.curve_hi[1].max(1.0);
            let tracks = r.extras.len().max(1) as f32;
            let (cw, ch) = (w / len, (h - 8.0) / tracks);
            for (i, v) in trace.iter().enumerate() {
                let x = i as f32 * w / (n - 1) as f32;
                let y = h / 2.0 - (v * gain).clamp(-1.0, 1.0) * (h / 2.0 - 8.0);
                let _ = write!(dim, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            for (t, lane) in r.extras.iter().enumerate() {
                let y = 4.0 + t as f32 * ch;
                let _ = write!(dim, "M 0 {:.1} L {w:.1} {:.1} ", y + ch, y + ch);
                for (row, v) in lane.iter().enumerate() {
                    if *v <= 0.0 { continue; }
                    let bh = (ch - 4.0) * (0.35 + 0.65 * v.clamp(0.0, 1.0));
                    rect(&mut fill, row as f32 * cw + 1.0, y + ch - 2.0 - bh, (cw - 2.0).max(1.0), bh);
                }
            }
            for b in 0..(len as usize) {
                if b % 4 == 0 { let x = b as f32 * cw; let _ = write!(dim, "M {x:.1} 2 L {x:.1} {:.1} ", h - 2.0); }
            }
            if r.curve_hi[0] >= 0.0 {
                let x = r.curve_hi[0] * cw;
                rect(&mut accent, x, 2.0, cw.max(2.0), h - 4.0);
            }
        }
        55 => {
            // Rev2: the output waveform across the top, the two octaves of
            // keys along the bottom (held keys in the accent).
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let (top, mid) = (h - 46.0, (h - 46.0) / 2.0);
            for (i, v) in trace.iter().enumerate() {
                let x = i as f32 * w / (n - 1) as f32;
                let y = mid - (v * gain).clamp(-1.0, 1.0) * (mid - 8.0);
                let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            let _ = write!(dim, "M 0 {mid:.1} L {w:.1} {mid:.1} ");
            // 24 keys from C: 14 white, 10 black.
            let whites = [0, 2, 4, 5, 7, 9, 11, 12, 14, 16, 17, 19, 21, 23];
            let kw = w / 14.0;
            let held = |i: usize| r.curve.get(i).is_some_and(|p| p[1] > 0.5);
            for (wi, &k) in whites.iter().enumerate() {
                let x = wi as f32 * kw;
                if held(k) { rect(&mut accent, x + 1.0, top + 2.0, kw - 2.0, 40.0); } else {
                    let _ = write!(dim, "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} Z ", x + 1.0, top + 2.0, x + kw - 1.0, top + 2.0, x + kw - 1.0, top + 42.0, x + 1.0, top + 42.0);
                }
            }
            for k in 0..24usize {
                if whites.contains(&k) { continue; }
                let before = whites.iter().filter(|&&wk| wk < k).count() as f32;
                let x = before * kw - kw * 0.3;
                if held(k) { rect(&mut accent, x, top + 2.0, kw * 0.6, 24.0); } else { rect(&mut fill, x, top + 2.0, kw * 0.6, 24.0); }
            }
        }
        56 => {
            // Trellis: the chord's notes lit on a keyboard, the output scope, a pitch strip, and the loop's progress along the foot.
            // extras[0] = [view, loop state, play mode, loop progress]; curve = [note, 1] for each sounding chord note.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let ex = r.extras.first().cloned().unwrap_or_default();
            let view = ex.first().copied().unwrap_or(3.0) as i32;
            let (lstate, prog) = (ex.get(1).copied().unwrap_or(0.0), ex.get(3).copied().unwrap_or(0.0));
            let lit = |k: i32| r.curve.iter().any(|p| p[0] as i32 == k && p[1] > 0.5);
            let scope = |stroke: &mut String, dim: &mut String, y0: f32, y1: f32| {
                let mid = (y0 + y1) / 2.0;
                for (i, v) in trace.iter().enumerate() {
                    let x = i as f32 * w / (n - 1) as f32;
                    let y = mid - (v * gain).clamp(-1.0, 1.0) * ((y1 - y0) / 2.0 - 4.0);
                    let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
                }
                let _ = write!(dim, "M 0 {mid:.1} L {w:.1} {mid:.1} ");
            };
            let keys = |_fill: &mut String, accent: &mut String, dim: &mut String, lo: i32, hi: i32, y0: f32, kh: f32| {
                let is_white = |k: i32| matches!(k.rem_euclid(12), 0 | 2 | 4 | 5 | 7 | 9 | 11);
                let whites = (lo..=hi).filter(|&k| is_white(k)).count().max(1) as f32;
                let kw = w / whites;
                let mut wi = 0.0f32;
                for k in lo..=hi {
                    if is_white(k) {
                        let x = wi * kw;
                        if lit(k) { rect(accent, x + 1.0, y0, kw - 2.0, kh); } else {
                            let _ = write!(dim, "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} Z ", x + 1.0, y0, x + kw - 1.0, y0, x + kw - 1.0, y0 + kh, x + 1.0, y0 + kh);
                        }
                        wi += 1.0;
                    }
                }
                wi = 0.0;
                for k in lo..=hi {
                    if is_white(k) { wi += 1.0; continue; }
                    let x = wi * kw - kw * 0.3;
                    if lit(k) { rect(accent, x, y0, kw * 0.6, kh * 0.6); } else { rect(dim, x, y0, kw * 0.6, kh * 0.6); }
                }
            };
            match view {
                0 => scope(&mut stroke, &mut dim, 4.0, h - 10.0),
                1 => keys(&mut fill, &mut accent, &mut dim, 48, 83, 6.0, h - 18.0),
                2 => keys(&mut fill, &mut accent, &mut dim, 36, 95, 6.0, h - 18.0),
                3 => { scope(&mut stroke, &mut dim, 2.0, 48.0); keys(&mut fill, &mut accent, &mut dim, 48, 83, 54.0, h - 70.0); }
                4 => {
                    // Tones: a pitch strip, one bar for every sounding note (C marks every octave).
                    for k in 36..=96i32 {
                        let x = (k - 36) as f32 * w / 61.0;
                        if k % 12 == 0 { rect(&mut dim, x, 4.0, 2.0, h - 16.0); }
                        if lit(k) { rect(&mut accent, x - 2.0, 10.0, w / 61.0 + 4.0, h - 28.0); }
                    }
                }
                _ => { scope(&mut stroke, &mut dim, 2.0, h / 2.0 - 4.0); keys(&mut fill, &mut accent, &mut dim, 48, 83, h / 2.0, h / 2.0 - 14.0); }
            }
            if lstate > 0.5 {
                rect(&mut dim, 0.0, h - 5.0, w, 2.0);
                rect(&mut accent, 0.0, h - 7.0, (w * prog.clamp(0.0, 1.0)).max(3.0), 6.0);
            }
        }
        51 => {
            // Starlab: the tank's output across the picture, the LFO as a ring
            // on the right (its phase a dot, its value the dot's size), the
            // tank's energy as the ring's fill.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let (x0, x1) = (0.0, w - 170.0);
            for (i, v) in trace.iter().enumerate() {
                let x = x0 + i as f32 * (x1 - x0) / (n - 1) as f32;
                let y = h / 2.0 - (v * gain).clamp(-1.0, 1.0) * (h / 2.0 - 12.0);
                let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            let _ = write!(dim, "M {x0:.1} {:.1} L {x1:.1} {:.1} ", h / 2.0, h / 2.0);
            let (cx, cy) = (w - 85.0, h / 2.0);
            let ring = |s: &mut String, rr: f32| {
                let _ = write!(s, "M {:.1} {cy:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {cy:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {cy:.1} Z ", cx - rr, cx + rr, cx - rr);
            };
            let rmax = h / 2.0 - 14.0;
            ring(&mut dim, rmax);
            let energy = r.extras.first().and_then(|e| e.first()).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            if energy > 0.01 { ring(&mut fill, rmax * energy.sqrt()); }
            let a = r.curve_hi[0].rem_euclid(1.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let (px, py) = (cx + rmax * a.cos(), cy + rmax * a.sin());
            let pr = 4.0 + r.curve_hi[1].abs().clamp(0.0, 1.0) * 5.0;
            let _ = write!(accent, "M {:.1} {py:.1} A {pr:.1} {pr:.1} 0 1 0 {:.1} {py:.1} A {pr:.1} {pr:.1} 0 1 0 {:.1} {py:.1} Z ", px - pr, px + pr, px - pr);
        }
        52 => {
            // Vistas: the four layers' levels as rows on the left, the last
            // six chords as note dots on the right (newest at the right edge),
            // the progress through the chord as a line under them.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let rows = r.curve.len().max(1) as f32;
            let rh = (h - 24.0) / rows;
            for (i, p) in r.curve.iter().enumerate() {
                let y = 12.0 + i as f32 * rh;
                let _ = write!(dim, "M 8 {:.1} L 260 {:.1} ", y + rh - 6.0, y + rh - 6.0);
                rect(&mut fill, 8.0, y + 4.0, 252.0 * p[1].clamp(0.0, 1.0), rh - 10.0);
            }
            let (x0, x1) = (300.0, w - 12.0);
            let _ = write!(dim, "M {x0:.1} 12 L {x0:.1} {:.1} ", h - 12.0);
            for g in grains {
                let x = x1 - g[0] * (x1 - x0) / 6.0;
                let y = h - 12.0 - ((g[1] - 36.0) / 48.0).clamp(0.0, 1.0) * (h - 24.0);
                let rr = if g[0] < 0.5 { 5.0 } else { 3.5 };
                let _ = write!(if g[0] < 0.5 { &mut accent } else { &mut fill }, "M {:.1} {y:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {y:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {y:.1} Z ", x - rr, x + rr, x - rr);
            }
            let px = x0 + r.curve_hi[0].clamp(0.0, 1.0) * (x1 - x0);
            let _ = write!(stroke, "M {x0:.1} {:.1} L {px:.1} {:.1} ", h - 4.0, h - 4.0);
        }
        53 => {
            // Natural Gate: two lanes, one per channel: the envelope's history
            // as a filled curve, the gate's opening now as a bar at the right,
            // a hit as a flash.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let lane_h = (h - 12.0) / 2.0;
            let flash = r.grains.first().copied().unwrap_or([0.0; 4]);
            let lanes: Vec<&Vec<f32>> = std::iter::once(&r.trace).chain(r.extras.iter()).collect();
            for (c, env) in lanes.iter().enumerate().take(2) {
                let top = 4.0 + c as f32 * (lane_h + 4.0);
                let base = top + lane_h - 4.0;
                let x1 = w - 40.0;
                let _ = write!(dim, "M 0 {base:.1} L {x1:.1} {base:.1} ");
                if env.len() >= 2 {
                    let _ = write!(fill, "M 0 {base:.1} ");
                    for (i, v) in env.iter().enumerate() {
                        let x = i as f32 * x1 / (env.len() - 1) as f32;
                        let _ = write!(fill, "L {x:.1} {:.1} ", base - v.clamp(0.0, 1.0) * (lane_h - 8.0));
                    }
                    let _ = write!(fill, "L {x1:.1} {base:.1} Z ");
                }
                let open = r.curve_hi[c].clamp(0.0, 1.0);
                let _ = write!(dim, "M {:.1} {top:.1} L {:.1} {base:.1} L {:.1} {base:.1} L {:.1} {top:.1} Z ", w - 30.0, w - 30.0, w - 10.0, w - 10.0);
                rect(&mut fill, w - 30.0, base - open * (lane_h - 4.0), 20.0, open * (lane_h - 4.0));
                if flash[1 + c * 2] > 0.5 { rect(&mut accent, w - 30.0, top, 20.0, lane_h - 4.0); }
            }
        }
        10 => {
            // Level bars, one row per value (two channels, or a vocoder's bands as columns).
            let vals: Vec<f32> = r.curve.iter().map(|p| p[1]).collect();
            if vals.len() > 4 {
                let w = 744.0 / vals.len() as f32;
                for (i, v) in vals.iter().enumerate() {
                    let h = (v.clamp(0.0, 1.0) * 140.0).max(2.0);
                    rect(&mut fill, 8.0 + i as f32 * w + 2.0, 154.0 - h, w - 4.0, h);
                }
                stroke.push_str("M 0 154 L 760 154");
            } else {
                let rows = vals.len().max(1);
                let rh = 120.0 / rows as f32;
                for (i, v) in vals.iter().enumerate() {
                    let y = 26.0 + i as f32 * (rh + 10.0);
                    let _ = write!(stroke, "M 8 {y:.1} L 752 {y:.1} L 752 {:.1} L 8 {:.1} Z ", y + rh - 10.0, y + rh - 10.0);
                    rect(&mut fill, 8.0, y, 744.0 * v.clamp(0.0, 1.0), rh - 10.0);
                }
            }
        }
        7 => {
            for (i, v) in trace.iter().enumerate() {
                let x = i as f32 * 760.0 / (n - 1) as f32;
                let y = 150.0 - (v * gain).abs().min(1.0) * 18.0;
                let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            for g in grains {
                let w = 6.0 + g[2] * 70.0;
                let h = 3.0 + g[3] * 14.0;
                rect(&mut fill, 8.0 + g[0] * (744.0 - w), 8.0 + g[1] * 116.0 - h / 2.0, w, h);
            }
        }
        41 => {
            // Studio: eight track lanes. Each take as a mirrored envelope (filled;
            // dim when silenced), an armed lane's ● and the chosen lane's bracket
            // at the left, the beat grid faint, the head in the accent.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let lanes = r.extras.len().max(1);
            let lane_h = (h - 8.0) / lanes as f32;
            let (x0, x1) = (28.0, 756.0);
            let dot = |s: &mut String, x: f32, y: f32, rad: f32| {
                let _ = write!(s, "M {:.1} {:.1} A {rad:.1} {rad:.1} 0 1 0 {:.1} {:.1} A {rad:.1} {rad:.1} 0 1 0 {:.1} {:.1} Z ", x - rad, y, x + rad, y, x - rad, y);
            };
            let bars_hint = r.tag_right.split("BPM \u{B7} ").nth(1).and_then(|t| t.split(' ').next()).and_then(|b| b.parse::<usize>().ok()).unwrap_or(4);
            for b in 0..bars_hint * 4 {
                let x = x0 + (x1 - x0) * b as f32 / (bars_hint * 4) as f32;
                let _ = write!(dim, "M {x:.1} 4 L {x:.1} {:.1} ", h - 4.0);
            }
            for (i, take) in r.extras.iter().enumerate() {
                let yc = 4.0 + lane_h * (i as f32 + 0.5);
                let bits = r.curve.get(i).map(|p| p[0] as u32).unwrap_or(0);
                let (armed, silenced, sourced) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
                let _ = write!(dim, "M {x0:.1} {yc:.1} L {x1:.1} {yc:.1} ");
                let m = take.len().max(2);
                let amp = lane_h * 0.46;
                let target = if silenced { &mut dim } else { &mut fill };
                let _ = write!(target, "M {x0:.1} {yc:.1} ");
                for (k, v) in take.iter().enumerate() { let _ = write!(target, "L {:.1} {:.1} ", x0 + (x1 - x0) * k as f32 / (m - 1) as f32, yc - v.clamp(0.0, 1.0) * amp); }
                for (k, v) in take.iter().enumerate().rev() { let _ = write!(target, "L {:.1} {:.1} ", x0 + (x1 - x0) * k as f32 / (m - 1) as f32, yc + v.clamp(0.0, 1.0) * amp); }
                target.push_str("Z ");
                if armed { dot(&mut accent, 14.0, yc, 4.5); } else if sourced { dot(&mut stroke, 14.0, yc, 3.0); } else { dot(&mut dim, 14.0, yc, 2.5); }
                if r.curve_hi[1] as usize == i {
                    let _ = write!(accent, "M 3 {:.1} L 3 {:.1} ", yc - lane_h * 0.42, yc + lane_h * 0.42);
                }
                // The live meter at the right edge.
                let peak = r.curve.get(i).map(|p| p[1]).unwrap_or(0.0);
                if peak > 0.01 { rect(&mut fill, x1 + 1.0, yc - peak * amp, 3.0, peak * amp * 2.0); }
            }
            if r.curve_hi[0] >= 0.0 {
                let x = x0 + (x1 - x0) * r.curve_hi[0].clamp(0.0, 1.0);
                let _ = write!(accent, "M {x:.1} 2 L {x:.1} {:.1} ", h - 2.0);
            }
        }
        40 => {
            // Wisp: the XY field. One line per note across the span, the ones
            // on the scale bright, the finger as a ring in the accent.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            for p in &r.curve {
                let x = p[0] * w;
                let _ = write!(if p[1] > 0.5 { &mut stroke } else { &mut dim }, "M {x:.1} 0 L {x:.1} {h:.1} ");
            }
            if r.curve_hi[0] >= 0.0 {
                let (x, y) = (r.curve_hi[0] * w, (1.0 - r.curve_hi[1]) * h);
                let _ = write!(accent, "M {:.1} {y:.1} A 14 14 0 1 0 {:.1} {y:.1} A 14 14 0 1 0 {:.1} {y:.1} Z ", x - 14.0, x + 14.0, x - 14.0);
                let _ = write!(dim, "M 0 {y:.1} L {w:.1} {y:.1} ");
            }
        }
        39 => {
            // Chordsmith: three octaves of keys (C2..B4), the chord's notes
            // filled, its root in the accent.
            const LOW: i32 = 36;
            let white = |n: i32| !matches!(n.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
            let mut wx = 0;
            let mut key_x = std::collections::HashMap::new();
            for n in LOW..LOW + 36 {
                if white(n) { key_x.insert(n, wx as f32 * 36.0); wx += 1; }
            }
            let lit: Vec<i32> = r.curve.iter().map(|p| p[0] as i32).collect();
            let root = r.curve_hi[0] as i32;
            // White keys first, then the black ones over them.
            let (top, bottom, black_bottom) = (28.0, 152.0, 104.0);
            for n in LOW..LOW + 36 {
                if !white(n) { continue; }
                let x = key_x[&n] + 2.0;
                if lit.contains(&n) { rect(&mut fill, x, top, 32.0, bottom - top); }
                if root == n { let _ = write!(accent, "M {x:.1} {bottom:.1} L {:.1} {bottom:.1} ", x + 32.0); }
                let _ = write!(dim, "M {x:.1} {top:.1} L {x:.1} {bottom:.1} L {:.1} {bottom:.1} L {:.1} {top:.1} Z ", x + 32.0, x + 32.0);
            }
            // Black keys: hatched dark, solid when lit.
            for n in LOW..LOW + 36 {
                if white(n) { continue; }
                let x = key_x[&(n - 1)] + 26.0;
                if lit.contains(&n) {
                    rect(&mut fill, x, top, 20.0, black_bottom - top);
                } else {
                    for k in 0..7 { let kx = x + 1.5 + k as f32 * 2.9; let _ = write!(dim, "M {kx:.1} {top:.1} L {kx:.1} {black_bottom:.1} "); }
                }
                let _ = write!(stroke, "M {x:.1} {top:.1} L {x:.1} {black_bottom:.1} L {:.1} {black_bottom:.1} L {:.1} {top:.1} Z ", x + 20.0, x + 20.0);
                if root == n { let _ = write!(accent, "M {x:.1} {black_bottom:.1} L {:.1} {black_bottom:.1} ", x + 20.0); }
            }
        }
        34 => {
            // Nebula: the arena. Wells as rings (active ones solid, the one that
            // just fired in the accent), particles as dots sized by speed.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let (cx, cy, rad) = (w / 2.0, h / 2.0, w.min(h) / 2.0 - 10.0);
            let ring = |s: &mut String, x: f32, y: f32, rr: f32| {
                let _ = write!(s, "M {:.1} {:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {:.1} Z ", x - rr, y, x + rr, y, x - rr, y);
            };
            ring(&mut dim, cx, cy, rad);
            for w in &r.extras {
                if w.len() < 4 { continue; }
                let (x, y) = (cx + w[0] * rad, cy + w[1] * rad);
                if w[3] > 0.5 { ring(&mut accent, x, y, 10.0); } else if w[2] > 0.5 { ring(&mut stroke, x, y, 9.0); } else { ring(&mut dim, x, y, 7.0); }
            }
            for g in grains {
                let (x, y) = (cx + g[0] * rad, cy + g[1] * rad);
                let rr = 1.5 + g[2] * 3.0;
                ring(&mut fill, x, y, rr);
            }
        }
        35 => {
            // Singularity: the chaos value's spiral path, its newest point in the accent.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let (cx, cy, sc) = (w / 2.0, h / 2.0, w.min(h) / 2.0 - 10.0);
            let pts: Vec<(f32, f32)> = r.curve.iter().map(|p| (cx + p[0] * sc, cy + p[1] * sc)).collect();
            for (i, (x, y)) in pts.iter().enumerate() {
                let _ = write!(if i + 1 == pts.len() { &mut stroke } else { &mut dim }, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            if let Some(&(x, y)) = pts.last() {
                let _ = write!(accent, "M {:.1} {y:.1} A 6 6 0 1 0 {:.1} {y:.1} A 6 6 0 1 0 {:.1} {y:.1} Z ", x - 6.0, x + 6.0, x - 6.0);
            }
            let _ = write!(dim, "M {cx:.1} {:.1} L {cx:.1} {:.1} M {:.1} {cy:.1} L {:.1} {cy:.1} ", cy - sc, cy + sc, cx - sc, cx + sc);
        }
        36 => {
            // Turing Machine: the register as a ring of bits (set bits filled,
            // the loop's bits bright, the rest faint), the write point in the
            // accent, the pulse as a flash in the middle.
            let dot = |s: &mut String, x: f32, y: f32, rr: f32| {
                let _ = write!(s, "M {:.1} {:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {:.1} Z ", x - rr, y, x + rr, y, x - rr, y);
            };
            let len = r.curve_hi[0].max(1.0);
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let (cx, cy, rad) = ((w - 60.0) / 2.0, h / 2.0, (w - 60.0).min(h) / 2.0 - 18.0);
            for p in &r.curve {
                let i = p[0];
                let a = std::f32::consts::TAU * i / 16.0 - std::f32::consts::FRAC_PI_2;
                let (x, y) = (cx + rad * a.cos(), cy + rad * a.sin());
                let in_loop = i < len;
                if p[1] > 0.5 { dot(if in_loop { &mut fill } else { &mut dim }, x, y, if in_loop { 7.0 } else { 4.0 }); } else { dot(if in_loop { &mut stroke } else { &mut dim }, x, y, if in_loop { 5.0 } else { 2.5 }); }
            }
            let a = std::f32::consts::TAU * r.curve_hi[1] / 16.0 - std::f32::consts::FRAC_PI_2;
            dot(&mut accent, cx + (rad + 14.0) * a.cos(), cy + (rad + 14.0) * a.sin(), 3.0);
            if let Some(e) = r.extras.first() {
                if e.get(1).copied().unwrap_or(0.0) > 0.5 { dot(&mut fill, cx, cy, 10.0); } else { dot(&mut dim, cx, cy, 10.0); }
                // The CV as a bar on the right, the keep probability on the left.
                let cv = e.first().copied().unwrap_or(0.0);
                let (bx, bh) = (w - 60.0, h - 20.0);
                rect(&mut fill, bx, h - 10.0 - cv * bh, 14.0, cv * bh);
                let _ = write!(dim, "M {bx:.1} 10 L {bx:.1} {:.1} L {:.1} {:.1} L {:.1} 10 Z ", h - 10.0, bx + 14.0, h - 10.0, bx + 14.0);
            }
        }
        37 => {
            // Vector Filter: the response as set, filled; the cutoff in the
            // accent; the output's waveform faint behind.
            for (i, v) in trace.iter().enumerate() {
                let _ = write!(dim, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, i as f32 * 760.0 / (n - 1) as f32, 80.0 - (v * gain).clamp(-1.0, 1.0) * 60.0);
            }
            let pts: Vec<(f32, f32)> = r.curve.iter().map(|p| (p[0] * 760.0, 152.0 - p[1] * 140.0)).collect();
            if !pts.is_empty() {
                let _ = write!(fill, "M 0 152 ");
                for (x, y) in &pts { let _ = write!(fill, "L {x:.1} {y:.1} "); }
                let _ = write!(fill, "L 760 152 Z ");
                for (i, (x, y)) in pts.iter().enumerate() { let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" }); }
            }
            if r.curve_hi[0] >= 0.0 {
                let px = r.curve_hi[0].clamp(0.0, 1.0) * 760.0;
                let _ = write!(accent, "M {px:.1} 6 L {px:.1} 154 ");
            }
        }
        38 => {
            // Anemone: the shape's ring with its trigger dots, the note dots at
            // their orbits inside; whatever just fired in the accent.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let (cx, cy, rad) = (w / 2.0, h / 2.0, w.min(h) / 2.0 - 10.0);
            let dot = |s: &mut String, x: f32, y: f32, rr: f32| {
                let _ = write!(s, "M {:.1} {:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {:.1} A {rr:.1} {rr:.1} 0 1 0 {:.1} {:.1} Z ", x - rr, y, x + rr, y, x - rr, y);
            };
            dot(&mut dim, cx, cy, rad);
            for g in grains {
                let (x, y) = (cx + g[0] * rad, cy + g[1] * rad);
                if g[2] > 0.0 {
                    // Outer trigger: solid when active, outlined when not.
                    if g[3] > 0.5 { dot(&mut accent, x, y, 6.0); } else if g[2] > 0.75 { dot(&mut fill, x, y, 5.0); } else { dot(&mut stroke, x, y, 4.0); }
                } else {
                    let frac = -g[2];
                    dot(&mut dim, cx, cy, rad * frac);
                    if g[3] > 0.5 { dot(&mut accent, x, y, 5.0); } else { dot(&mut fill, x, y, 3.5); }
                }
            }
        }
        31 => {
            // Orbit: the 16 pads around an orbit, a gate lit as a filled dot, the
            // beat in the accent; the output faint behind it.
            // Round: the orbit is a circle, as big as the picture allows.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let rr = w.min(h) / 2.0 - 14.0;
            let (cx, cy, rx, ry) = (w / 2.0, h / 2.0, rr, rr);
            let dot = |s: &mut String, x: f32, y: f32, rad: f32| {
                let _ = write!(s, "M {:.1} {:.1} A {rad:.1} {rad:.1} 0 1 0 {:.1} {:.1} A {rad:.1} {rad:.1} 0 1 0 {:.1} {:.1} Z ", x - rad, y, x + rad, y, x - rad, y);
            };
            for (i, v) in trace.iter().enumerate() {
                let _ = write!(dim, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, i as f32 * w / (n - 1) as f32, cy - (v * gain).clamp(-1.0, 1.0) * ry * 0.5);
            }
            let _ = write!(stroke, "M {:.1} {:.1} A {rx:.1} {ry:.1} 0 1 0 {:.1} {:.1} A {rx:.1} {ry:.1} 0 1 0 {:.1} {:.1} ", cx - rx, cy, cx + rx, cy, cx - rx, cy);
            let at = |i: f32| { let a = std::f32::consts::TAU * i / 16.0 - std::f32::consts::FRAC_PI_2; (cx + rx * a.cos(), cy + ry * a.sin()) };
            for p in &r.curve {
                let (x, y) = at(p[0]);
                if p[1] > 0.5 { dot(&mut fill, x, y, 6.0); } else { dot(&mut stroke, x, y, 3.5); }
            }
            if r.curve_hi[0] >= 0.0 {
                let (x, y) = at(r.curve_hi[0] * 16.0);
                dot(&mut accent, x, y, 8.0);
            }
        }
        32 => {
            // Swarm: each voice as a dot at its pitch (left low, right high),
            // rising and falling with its own phase; the output faint behind.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            for (i, v) in trace.iter().enumerate() {
                let _ = write!(dim, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, i as f32 * 760.0 / (n - 1) as f32, h / 2.0 - (v * gain).clamp(-1.0, 1.0) * h * 0.25);
            }
            for p in &r.curve {
                let (x, y) = (20.0 + p[0] * 720.0, h * 0.5 - (p[1] * std::f32::consts::TAU).sin() * h * 0.32);
                let _ = write!(fill, "M {:.1} {:.1} A 5 5 0 1 0 {:.1} {:.1} A 5 5 0 1 0 {:.1} {:.1} Z ", x - 5.0, y, x + 5.0, y, x - 5.0, y);
                let _ = write!(stroke, "M {x:.1} {:.1} L {x:.1} {:.1} ", y + 7.0, h - 6.0);
            }
        }
        33 => {
            // A take: its envelope, mirrored, with the trim points or the record head.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let mid = h / 2.0;
            if r.curve.is_empty() {
                let _ = write!(dim, "M 0 {mid:.1} L 760 {mid:.1} ");
            }
            let _ = write!(fill, "M 0 {mid:.1} ");
            for p in &r.curve { let _ = write!(fill, "L {:.1} {:.1} ", p[0] * 760.0, mid - p[1] * (mid - 8.0)); }
            for p in r.curve.iter().rev() { let _ = write!(fill, "L {:.1} {:.1} ", p[0] * 760.0, mid + p[1] * (mid - 8.0)); }
            fill.push_str("Z ");
            for x in r.curve_hi {
                if x >= 0.0 {
                    let px = x.clamp(0.0, 1.0) * 760.0;
                    let _ = write!(accent, "M {px:.1} 4 L {px:.1} {:.1} ", h - 4.0);
                }
            }
        }
        30 => {
            // An app's own geometry (collection_visuals.rs): seven floats per
            // segment, in 0..1, bright ones as the trace, faint ones dim, with
            // any marked x positions (trim points, a record head) in the accent.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            if let Some(lines) = r.extras.first() {
                for seg in lines.chunks_exact(7) {
                    let target = if seg[4] >= 0.55 { &mut stroke } else { &mut dim };
                    let _ = write!(target, "M {:.1} {:.1} L {:.1} {:.1} ", seg[0] * 760.0, seg[1] * h, seg[2] * 760.0, seg[3] * h);
                }
            }
            for x in r.curve_hi {
                if x >= 0.0 {
                    let px = x.clamp(0.0, 1.0) * 760.0;
                    let _ = write!(accent, "M {px:.1} 4 L {px:.1} {:.1} ", h - 4.0);
                }
            }
        }
        12 => {
            // Braids: one cycle of the waveform, bold, over its spectrum as dim bars.
            if let Some(spec) = r.extras.first() {
                let w = 744.0 / spec.len().max(1) as f32;
                for (i, v) in spec.iter().enumerate() {
                    let h = (v.clamp(0.0, 1.0) * 140.0).max(1.5);
                    rect(&mut fill, 8.0 + i as f32 * w + 1.5, 152.0 - h, w - 3.0, h);
                }
            }
            for (i, p) in r.curve.iter().enumerate() {
                let _ = write!(stroke, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, p[0] * 760.0, 80.0 - p[1].clamp(-1.0, 1.0) * 66.0);
            }
            dim.push_str("M 0 80 L 760 80");
        }
        13 => {
            // Rings: three dotted rings (low, mid, high of the output), their dots
            // as big as that band is loud; the exciter position on the horizontal;
            // one dot per voice below.
            dim.push_str("M 0 80 L 760 80 M 380 0 L 380 160 ");
            let dot = |s: &mut String, x: f32, y: f32, rad: f32| {
                let _ = write!(s, "M {:.1} {:.1} A {rad:.1} {rad:.1} 0 1 0 {:.1} {:.1} A {rad:.1} {rad:.1} 0 1 0 {:.1} {:.1} Z ", x - rad, y, x + rad, y, x - rad, y);
            };
            for (ring, radius) in [30.0f32, 55.0, 78.0].iter().enumerate() {
                let energy = r.curve.get(ring).map(|p| p[1]).unwrap_or(0.0).clamp(0.0, 1.0);
                let count = 12 + ring * 6;
                for k in 0..count {
                    let a = std::f32::consts::TAU * k as f32 / count as f32;
                    let (x, y) = (380.0 + radius * a.cos(), 80.0 + radius * a.sin());
                    dot(&mut fill, x, y, 1.2 + energy * 3.3);
                }
            }
            let pos = r.curve_hi[0].clamp(0.0, 1.0);
            let px = 380.0 + 25.0 + pos * 60.0;
            let _ = write!(accent, "M 380 80 L {px:.1} 80 ");
            dot(&mut accent, px, 80.0, 5.0);
        }
        14 => {
            // Elements: the string's first three modes as standing waves, each as
            // loud as that harmonic is now, their sum bold, the pick at POSITION.
            let amps: Vec<f32> = r.curve.iter().map(|p| p[1].clamp(0.0, 1.0)).collect();
            let scale = [52.0f32, 30.0, 18.0];
            dim.push_str("M 0 80 L 760 80 ");
            rect(&mut fill, 0.0, 58.0, 6.0, 44.0);
            rect(&mut fill, 754.0, 58.0, 6.0, 44.0);
            for (k, a) in amps.iter().enumerate().take(3) {
                for i in 0..=96 {
                    let x = i as f32 * 760.0 / 96.0;
                    let y = 80.0 - a * scale[k] * ((k + 1) as f32 * std::f32::consts::PI * x / 760.0).sin();
                    let _ = write!(dim, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
                }
            }
            for i in 0..=96 {
                let x = i as f32 * 760.0 / 96.0;
                let y = 80.0 - amps.iter().enumerate().take(3).map(|(k, a)| a * scale[k] * ((k + 1) as f32 * std::f32::consts::PI * x / 760.0).sin()).sum::<f32>();
                let _ = write!(stroke, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
            }
            let px = 6.0 + r.curve_hi[0].clamp(0.0, 1.0) * 748.0;
            let _ = write!(accent, "M {px:.1} 8 L {px:.1} 152 ");
        }
        15 => {
            // Marbles: X1-X3 as dots at the voltage each step landed on (three
            // bands), the T gates as ticks underneath, Y as a faint line.
            let lanes = &r.extras;
            let m = lanes.first().map(|l| l.len()).unwrap_or(0).max(2);
            let x_of = |i: usize| i as f32 * 760.0 / (m - 1) as f32;
            for band in 0..3 {
                let top = 6.0 + band as f32 * 40.0;
                let _ = write!(dim, "M 0 {:.1} L 760 {:.1} ", top + 36.0, top + 36.0);
                if let Some(lane) = lanes.get(3 + band) {
                    let mut prev = f32::NAN;
                    for (i, v) in lane.iter().enumerate() {
                        if (v - prev).abs() > 0.002 || i + 1 == lane.len() {
                            rect(&mut fill, x_of(i) - 2.5, top + 36.0 - v.clamp(0.0, 1.0) * 32.0 - 2.5, 5.0, 5.0);
                        }
                        prev = *v;
                    }
                }
            }
            for t in 0..3 {
                if let Some(lane) = lanes.get(t) {
                    for (i, v) in lane.iter().enumerate() {
                        if *v > 0.5 {
                            rect(&mut fill, x_of(i) - 0.5, 130.0 + t as f32 * 8.0, 1.5, 6.0);
                        }
                    }
                }
            }
            if let Some(y) = lanes.get(6) {
                for (i, v) in y.iter().enumerate() {
                    let _ = write!(dim, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, x_of(i), 154.0 - v.clamp(0.0, 1.0) * 28.0);
                }
            }
        }
        16 => {
            // Peaks: channel A above the line and B below it, both filled.
            let lanes = &r.extras;
            dim.push_str("M 0 80 L 760 80 ");
            for (ch, lane) in lanes.iter().enumerate().take(2) {
                let m = lane.len().max(2);
                let sign = if ch == 0 { -1.0 } else { 1.0 };
                let target = if ch == 0 { &mut fill } else { &mut stroke };
                let _ = write!(target, "M 0 80 ");
                for (i, v) in lane.iter().enumerate() {
                    let _ = write!(target, "L {:.1} {:.1} ", i as f32 * 760.0 / (m - 1) as f32, 80.0 + sign * v.clamp(0.0, 1.0) * 70.0);
                }
                let _ = write!(target, "L 760 80 Z ");
            }
        }
        11 => {
            // Every CV lane on one fixed -1..1 scale: the chosen lane bright, the
            // others dim behind it, and the drawn curve (if any) in the accent.
            let h = if r.picture_height == 0 { 160.0 } else { r.picture_height as f32 };
            let w = if r.picture_width == 0 { 760.0 } else { r.picture_width as f32 };
            let (mid, amp) = (h / 2.0, h / 2.0 - 10.0);
            let line = |s: &mut String, pts: &[f32]| {
                let m = pts.len().max(2);
                for (i, v) in pts.iter().enumerate() {
                    let x = i as f32 * w / (m - 1) as f32;
                    let y = mid - v.clamp(-1.0, 1.0) * amp;
                    let _ = write!(s, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
                }
            };
            for extra in &r.extras {
                if extra.len() >= 2 { line(&mut dim, extra); }
            }
            if r.trace.len() >= 2 { line(&mut stroke, &r.trace); }
            let _ = write!(stroke, "M 0 {mid:.1} L {w:.1} {mid:.1} ");
            for (i, p) in r.curve.iter().enumerate() {
                let (x, y) = (p[0] * w, h - 10.0 - p[1].clamp(0.0, 1.0) * (h - 20.0));
                let _ = write!(accent, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
                if (p[0] - r.curve_hi[0]).abs() < 0.001 { rect(&mut fill, x - 4.0, y - 4.0, 8.0, 8.0); }
            }
        }
        6 => {
            // Mirrored envelope: the output's size, either side of the centre line.
            for b in 0..60 {
                let h = (at(b as f32 / 59.0).abs() * 68.0).clamp(1.5, 76.0);
                rect(&mut fill, b as f32 * 12.6 + 3.0, 80.0 - h, 8.0, h * 2.0);
            }
        }
        _ => {
            let (mid, amp) = if r.picture_height > 160 { (r.picture_height as f32 / 2.0, r.picture_height as f32 * 0.44) } else { (80.0, 70.0) };
            for (i, v) in trace.iter().enumerate() {
                let x = i as f32 * 760.0 / (n - 1) as f32;
                let y = mid - (v * gain).clamp(-1.0, 1.0) * amp;
                let _ = write!(stroke, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, x, y);
            }
            // Secondary traces (a cross-modulator's two inputs), dimmer, on the same scale.
            let all = r.extras.iter().flatten().fold(peak, |m, v| m.max(v.abs()));
            let g2 = if all > 0.001 { (0.9 / all).clamp(0.5, 8.0) } else { 1.0 };
            for extra in &r.extras {
                for (i, v) in extra.iter().enumerate() {
                    let x = i as f32 * 760.0 / (extra.len().max(2) - 1) as f32;
                    let y = 80.0 - (v * g2).clamp(-1.0, 1.0) * 70.0;
                    let _ = write!(dim, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, x, y);
                }
            }
        }
    }
    (stroke, fill, accent, dim)
}


