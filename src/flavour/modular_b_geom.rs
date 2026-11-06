//! Geometry for the modular part B pictures (Kinks, Links, Blades, Blinds, Ears, Frames, Yarns, Shelves, Ripples,
//! Beads, Umbra): pure functions, no state, used by three callers that must agree:
//!
//!   * the apps (`mi_analog` and friends) build a *model* of the picture from their real controls and output
//!     (an EQ response, two filter responses, a grain list, the output trace) and hand it over as
//!     `RoveExtra { graph: K_*, curve, curve_hi, extras, grains, trace }`;
//!   * the shell's `rove_graph` turns that into the four path strings the Rove screen carries (`paths`);
//!   * `flavour_gallery` builds sample models with the same functions, so a still is the real geometry.
//!
//! The flavoured screen (examples/slint_common/flavour_family_modular_b.slint) draws the four paths in each
//! app's own style. Numbers that are not shapes (output peaks, gains, gate states) travel in `leds`, one
//! colour per value (`pack`): the Slint side reads them back with `.red / 255`.
//!
//! Canvas sizes are fixed per kind (below) and the Slint side fits them with a uniform scale, so a circle stays a
//! circle. Nothing here allocates on the audio thread: it runs in the UI frame.
use std::f64::consts::PI;
use std::fmt::Write as _;

pub const K_EQ: u8 = 70;
pub const K_DUAL: u8 = 71;
pub const K_RIPPLE: u8 = 72;
pub const K_POLAR: u8 = 73;
pub const K_BEADS: u8 = 74;
pub const K_SHAPES: u8 = 75;
pub const K_EAR: u8 = 76;

/// The canvas (width, height) a kind is drawn on. The Slint side fits it with a uniform scale.
pub fn canvas(kind: u8) -> (f32, f32) {
    match kind {
        K_DUAL | K_RIPPLE => (560.0, 300.0),
        K_POLAR => (400.0, 400.0),
        K_SHAPES => (760.0, 220.0),
        K_EAR => (760.0, 76.0),
        _ => (760.0, 200.0),
    }
}

/// The four strings a picture is drawn from.
#[derive(Default, Clone, Debug)]
pub struct Paths {
    pub stroke: String,
    pub fill: String,
    pub accent: String,
    pub dim: String,
}

/// What a model hands over (all of it optional, whatever the kind needs).
#[derive(Default, Clone, Copy)]
pub struct Geo<'a> {
    pub trace: &'a [f32],
    pub curve: &'a [[f32; 2]],
    pub hi: [f32; 2],
    pub extras: &'a [Vec<f32>],
    pub grains: &'a [[f32; 4]],
}

/// A value 0..1 as one 8-bit channel.
pub fn byte(v: f32) -> u32 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u32
}

/// Three values 0..1 as one `leds` colour (0xRRGGBB).
pub fn pack(a: f32, b: f32, c: f32) -> u32 {
    (byte(a) << 16) | (byte(b) << 8) | byte(c)
}

/// A 16-bit value 0..65535 as (high byte, low byte) in two channels.
pub fn pack16(v: u32, c: f32) -> u32 {
    (((v >> 8) & 255) << 16) | ((v & 255) << 8) | byte(c)
}

// ------------------------------------------------------------------------------------------- responses

#[derive(Clone, Copy)]
struct Cx {
    re: f64,
    im: f64,
}
impl Cx {
    const ONE: Cx = Cx { re: 1.0, im: 0.0 };
    fn new(re: f64, im: f64) -> Cx {
        Cx { re, im }
    }
    fn add(self, o: Cx) -> Cx {
        Cx::new(self.re + o.re, self.im + o.im)
    }
    fn sub(self, o: Cx) -> Cx {
        Cx::new(self.re - o.re, self.im - o.im)
    }
    fn mul(self, o: Cx) -> Cx {
        Cx::new(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
    fn scale(self, k: f64) -> Cx {
        Cx::new(self.re * k, self.im * k)
    }
    fn div(self, o: Cx) -> Cx {
        let d = o.re * o.re + o.im * o.im;
        Cx::new((self.re * o.re + self.im * o.im) / d, (self.im * o.re - self.re * o.im) / d)
    }
    fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }
}

/// The frequency of point `i` of `n` on a 20 Hz .. 20 kHz log axis.
pub fn axis_hz(i: usize, n: usize) -> f64 {
    20.0 * 1000f64.powf(i as f64 / (n - 1).max(1) as f64)
}

/// Where a frequency sits on that axis, 0..1.
pub fn axis_x(hz: f64) -> f32 {
    ((hz / 20.0).max(1e-6).ln() / 1000f64.ln()).clamp(0.0, 1.0) as f32
}

/// The normalised analogue frequency of a TPT stage: `s = j tan(pi f / sr) / g`.
fn s_of(f: f64, fc: f64, sr: f64) -> Cx {
    let g = (PI * fc.clamp(1.0, 0.45 * sr) / sr).tan();
    Cx::new(0.0, (PI * f.min(0.499 * sr) / sr).tan() / g)
}

/// One-pole low-pass of a TPT stage.
fn lp1(s: Cx) -> Cx {
    Cx::ONE.div(Cx::ONE.add(s))
}

/// State-variable denominator `s^2 + k s + 1`.
fn svf_den(s: Cx, k: f64) -> Cx {
    s.mul(s).add(s.scale(k)).add(Cx::ONE)
}

fn db_of(h: Cx) -> f64 {
    20.0 * h.abs().max(1e-6).log10()
}

/// Gain in dB as 0..1 up the plot: an EQ plot spans +-18 dB.
pub fn eq_y(db: f64) -> f32 {
    (0.5 + db / 36.0).clamp(0.0, 1.0) as f32
}

/// Gain in dB as 0..1 up the plot: a filter plot spans -48 .. +24 dB.
pub fn filter_y(db: f64) -> f32 {
    ((db + 48.0) / 72.0).clamp(0.0, 1.0) as f32
}

/// The knob settings of Shelves (physical values: frequencies are the 0..1 knobs, gains dB, Q 1..10).
#[derive(Clone, Copy, Debug)]
pub struct EqParams {
    pub low_f: f32,
    pub low_db: f32,
    pub p1_f: f32,
    pub p1_db: f32,
    pub p1_q: f32,
    pub p2_f: f32,
    pub p2_db: f32,
    pub p2_q: f32,
    pub hi_f: f32,
    pub hi_db: f32,
}

fn eq_hz(knob: f32) -> f64 {
    20.0 * 1000f64.powf(knob as f64)
}

/// The exact magnitude response of the Shelves engine (low shelf, two parametric sections, high shelf),
/// 128 points, and the four band markers as [x, y, x, y, ...] on the plot.
pub fn eq_model(p: &EqParams, sr: f32) -> (Vec<[f32; 2]>, Vec<f32>) {
    let sr = sr as f64;
    let lin = |d: f32| 10f64.powf(d as f64 / 20.0);
    let (gl, gh, a1, a2) = (lin(p.low_db), lin(p.hi_db), lin(p.p1_db), lin(p.p2_db));
    let (k1, k2) = (1.0 / (p.p1_q.max(0.5) as f64), 1.0 / (p.p2_q.max(0.5) as f64));
    let (fl, f1, f2, fh) = (eq_hz(p.low_f), eq_hz(p.p1_f), eq_hz(p.p2_f), eq_hz(p.hi_f));
    let n = 128;
    let curve = (0..n)
        .map(|i| {
            let f = axis_hz(i, n);
            let low = Cx::ONE.add(lp1(s_of(f, fl, sr)).scale(gl - 1.0));
            let band = |fc: f64, a: f64, k: f64| {
                let s = s_of(f, fc, sr);
                Cx::ONE.add(s.div(svf_den(s, k)).scale((a - 1.0) * k))
            };
            let high = Cx::ONE.add(Cx::ONE.sub(lp1(s_of(f, fh, sr))).scale(gh - 1.0));
            let h = low.mul(band(f1, a1, k1)).mul(band(f2, a2, k2)).mul(high);
            [i as f32 / (n - 1) as f32, eq_y(db_of(h))]
        })
        .collect();
    let marks = vec![axis_x(fl), eq_y(p.low_db as f64), axis_x(f1), eq_y(p.p1_db as f64), axis_x(f2), eq_y(p.p2_db as f64), axis_x(fh), eq_y(p.hi_db as f64)];
    (curve, marks)
}

const OCT_SPAN: f64 = 11.1357;
fn cutoff_hz(knob: f32) -> f64 {
    8.0 * (knob as f64 * OCT_SPAN).exp2()
}

/// The response of Ripples' four-pole ladder at the selected output (0 LP2, 1 BP2, 2 LP3, 3 LP4), with the
/// knob settings, and the peak (x, y) on the plot.
pub fn ripple_model(freq_knob: f32, res: f32, gain_knob: f32, out: usize, sr: f32) -> (Vec<[f32; 2]>, [f32; 2]) {
    let sr = sr as f64;
    let fc = cutoff_hz(freq_knob);
    let k = res.clamp(0.0, 1.0) as f64 * 4.2;
    let gain = ((gain_knob as f64) * 2.0).clamp(0.0, 4.0);
    let n = 128;
    let mut peak = (0usize, -1e9f64);
    let curve: Vec<[f32; 2]> = (0..n)
        .map(|i| {
            let f = axis_hz(i, n);
            let l = lp1(s_of(f, fc, sr));
            let l2 = l.mul(l);
            let l4 = l2.mul(l2);
            let den = Cx::ONE.add(l4.scale(k));
            let h = match out {
                0 => l2.div(den),
                1 => l.mul(Cx::ONE.sub(l)).scale(2.0).div(den),
                2 => l2.mul(l).div(den),
                _ => l4.div(den),
            }
            .scale(gain);
            let db = db_of(h);
            if db > peak.1 {
                peak = (i, db);
            }
            [i as f32 / (n - 1) as f32, filter_y(db)]
        })
        .collect();
    let p = curve[peak.0];
    (curve, [p[0], p[1]])
}

/// One Blades filter (`res` 0..1, `mode` 0 LP .. 0.5 BP .. 1 HP) at frequency `f`.
fn blades_h(f: f64, fc: f64, res: f64, mode: f64, sr: f64) -> Cx {
    let k = 2.0 * (1.0 - res.clamp(0.0, 1.0) * 1.08);
    let s = s_of(f, fc, sr);
    let d = svf_den(s, k);
    let lp = Cx::ONE.div(d);
    let bp = s.div(d).scale(k.clamp(0.25, 2.0));
    let hp = s.mul(s).div(d);
    if mode < 0.5 {
        lp.scale(1.0 - 2.0 * mode).add(bp.scale(2.0 * mode))
    } else {
        bp.scale(2.0 - 2.0 * mode).add(hp.scale(2.0 * mode - 1.0))
    }
}

/// The knob settings of Blades.
#[derive(Clone, Copy, Debug)]
pub struct BladesParams {
    pub f1: f32,
    pub f2: f32,
    pub res1: f32,
    pub res2: f32,
    pub mode1: f32,
    pub mode2: f32,
    pub routing: f32,
    pub coupled: bool,
}

/// Responses of Blades: filter 1, filter 2 (as the second stage sees it) and the main output, plus the two
/// cutoffs on the axis. Filter 2's input is the dry signal (single), the dry signal (parallel) or filter 1 (series).
pub fn blades_model(p: &BladesParams, sr: f32) -> (Vec<[f32; 2]>, Vec<f32>, Vec<f32>, [f32; 2]) {
    let sr = sr as f64;
    let oct1 = p.f1 as f64 * OCT_SPAN;
    let oct2 = if p.coupled { oct1 + (p.f2 as f64 - 0.5) * OCT_SPAN } else { p.f2 as f64 * OCT_SPAN };
    let (fc1, fc2) = (8.0 * oct1.clamp(-4.0, OCT_SPAN + 3.0).exp2(), 8.0 * oct2.clamp(-4.0, OCT_SPAN + 3.0).exp2());
    let r = p.routing.clamp(0.0, 1.0) as f64;
    let (par, ser) = if r <= 0.5 { (2.0 * r, 0.0) } else { (2.0 * (1.0 - r), 2.0 * r - 1.0) };
    let n = 128;
    let (mut c1, mut c2, mut cm) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
    for i in 0..n {
        let f = axis_hz(i, n);
        let h1 = blades_h(f, fc1, p.res1 as f64, p.mode1 as f64, sr);
        let h2 = blades_h(f, fc2, p.res2 as f64, p.mode2 as f64, sr);
        let h2e = h2.mul(Cx::new(par, 0.0).add(h1.scale(ser)));
        let main = h1.scale(1.0 - r).add(h2e.scale(r));
        let x = i as f32 / (n - 1) as f32;
        c1.push([x, filter_y(db_of(h1))]);
        c2.push(filter_y(db_of(h2e)));
        cm.push(filter_y(db_of(main)));
    }
    (c1, c2, cm, [axis_x(fc1), axis_x(fc2)])
}

// ----------------------------------------------------------------------------------------------- paths

fn f1(v: f32) -> String {
    format!("{v:.1}")
}

fn poly(out: &mut String, pts: &[(f32, f32)], close: bool) {
    for (i, (x, y)) in pts.iter().enumerate() {
        let _ = write!(out, "{} {} {} ", if i == 0 { "M" } else { "L" }, f1(*x), f1(*y));
    }
    if close && !pts.is_empty() {
        out.push_str("Z ");
    }
}

fn circle(out: &mut String, cx: f32, cy: f32, r: f32) {
    let _ = write!(out, "M {} {} A {r:.1} {r:.1} 0 1 0 {} {} A {r:.1} {r:.1} 0 1 0 {} {} Z ", f1(cx - r), f1(cy), f1(cx + r), f1(cy), f1(cx - r), f1(cy));
}

fn line(out: &mut String, x0: f32, y0: f32, x1: f32, y1: f32) {
    let _ = write!(out, "M {} {} L {} {} ", f1(x0), f1(y0), f1(x1), f1(y1));
}

/// The plot runs from `TOP` down to `h - TOP` on a canvas `h` high.
const TOP: f32 = 8.0;

fn plot_y(y01: f32, h: f32) -> f32 {
    (h - TOP) - y01.clamp(0.0, 1.0) * (h - 2.0 * TOP)
}

fn plot_points(curve: &[[f32; 2]], w: f32, h: f32) -> Vec<(f32, f32)> {
    curve.iter().map(|p| (p[0].clamp(0.0, 1.0) * w, plot_y(p[1], h))).collect()
}

fn octave_grid(dim: &mut String, w: f32, h: f32) {
    for hz in [50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0] {
        let x = axis_x(hz) * w;
        line(dim, x, TOP, x, h - TOP);
    }
}

fn sign_lobes(trace: &[f32], gain: f32, w: f32, mid: f32, amp: f32) -> (String, String, String) {
    let n = trace.len();
    let mut stroke = String::new();
    let (mut pos, mut neg) = (String::new(), String::new());
    let pts: Vec<(f32, f32, f32)> = trace
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let a = (v * gain).clamp(-1.0, 1.0);
            (i as f32 * w / (n - 1) as f32, mid - a * amp, a)
        })
        .collect();
    poly(&mut stroke, &pts.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>(), false);
    let mut i = 0;
    while i < n {
        if pts[i].2 == 0.0 {
            i += 1;
            continue;
        }
        let sign = pts[i].2 > 0.0;
        let mut j = i;
        while j + 1 < n && pts[j + 1].2 != 0.0 && (pts[j + 1].2 > 0.0) == sign {
            j += 1;
        }
        let mut run: Vec<(f32, f32)> = Vec::new();
        // The zero crossing before the run, then the run, then the crossing after it.
        if i > 0 {
            let (a, b) = (pts[i - 1], pts[i]);
            let t = if (b.2 - a.2).abs() > 1e-6 { -a.2 / (b.2 - a.2) } else { 1.0 };
            run.push((a.0 + (b.0 - a.0) * t.clamp(0.0, 1.0), mid));
        } else {
            run.push((pts[i].0, mid));
        }
        for p in &pts[i..=j] {
            run.push((p.0, p.1));
        }
        if j + 1 < n {
            let (a, b) = (pts[j], pts[j + 1]);
            let t = if (b.2 - a.2).abs() > 1e-6 { -a.2 / (b.2 - a.2) } else { 0.0 };
            run.push((a.0 + (b.0 - a.0) * t.clamp(0.0, 1.0), mid));
        } else {
            run.push((pts[j].0, mid));
        }
        poly(if sign { &mut pos } else { &mut neg }, &run, true);
        i = j + 1;
    }
    (stroke, pos, neg)
}

/// Scale that brings the trace's peak to about 0.9 of the plot (never more than 8 times).
fn trace_gain(trace: &[f32]) -> f32 {
    let peak = trace.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if peak > 0.001 { (0.9 / peak).clamp(1.0, 8.0) } else { 1.0 }
}

/// The four path strings for graph kind `kind`, or `None` for a kind that is not one of this file's.
pub fn paths(kind: u8, g: &Geo) -> Option<Paths> {
    let mut p = Paths::default();
    match kind {
        K_EQ => {
            let (w, h) = canvas(kind);
            octave_grid(&mut p.dim, w, h);
            for db in [-12.0f64, -6.0, 6.0, 12.0] {
                let y = plot_y(eq_y(db), h);
                line(&mut p.dim, 0.0, y, w, y);
            }
            let pts = plot_points(g.curve, w, h);
            poly(&mut p.stroke, &pts, false);
            if !pts.is_empty() {
                let base = plot_y(0.5, h);
                let mut area = vec![(pts[0].0, base)];
                area.extend(pts.iter().copied());
                area.push((pts[pts.len() - 1].0, base));
                poly(&mut p.fill, &area, true);
            }
            if let Some(m) = g.extras.first() {
                for b in m.chunks(2).filter(|c| c.len() == 2) {
                    let (x, y) = (b[0] * w, plot_y(b[1], h));
                    line(&mut p.dim, x, plot_y(0.5, h), x, y);
                    circle(&mut p.accent, x, y, 7.0);
                }
            }
        }
        K_DUAL => {
            let (w, h) = canvas(kind);
            octave_grid(&mut p.dim, w, h);
            for db in [-24.0f64, 0.0, 12.0] {
                let y = plot_y(filter_y(db), h);
                line(&mut p.dim, 0.0, y, w, y);
            }
            poly(&mut p.stroke, &plot_points(g.curve, w, h), false);
            if let Some(c2) = g.extras.first() {
                let pts: Vec<(f32, f32)> = c2.iter().enumerate().map(|(i, v)| (i as f32 * w / (c2.len() - 1).max(1) as f32, plot_y(*v, h))).collect();
                poly(&mut p.accent, &pts, false);
            }
            if let Some(cm) = g.extras.get(1) {
                let mut pts: Vec<(f32, f32)> = cm.iter().enumerate().map(|(i, v)| (i as f32 * w / (cm.len() - 1).max(1) as f32, plot_y(*v, h))).collect();
                if !pts.is_empty() {
                    pts.push((w, h - TOP));
                    pts.insert(0, (0.0, h - TOP));
                    poly(&mut p.fill, &pts, true);
                }
            }
            for x in g.hi {
                if x >= 0.0 {
                    let x = x.clamp(0.0, 1.0) * w;
                    let _ = write!(p.dim, "M {} {} L {} {} L {} {} Z ", f1(x - 6.0), f1(h - 1.0), f1(x + 6.0), f1(h - 1.0), f1(x), f1(h - 13.0));
                }
            }
        }
        K_RIPPLE => {
            let (w, h) = canvas(kind);
            let pts = plot_points(g.curve, w, h);
            poly(&mut p.stroke, &pts, false);
            if !pts.is_empty() {
                let mut area = pts.clone();
                area.push((w, h));
                area.insert(0, (0.0, h));
                poly(&mut p.fill, &area, true);
            }
            let (cx, cy) = (g.hi[0].clamp(0.0, 1.0) * w, plot_y(g.hi[1], h));
            let res = g.extras.first().and_then(|e| e.first()).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            let rings = 2 + (res * 6.0).round() as usize;
            for k in 0..rings {
                circle(&mut p.dim, cx, cy, 16.0 + k as f32 * 20.0);
            }
            circle(&mut p.accent, cx, cy, 6.5);
        }
        K_POLAR => {
            let n = g.trace.len().max(2);
            let gain = trace_gain(g.trace);
            let (cx, cy, r0, amp) = (200.0f32, 200.0f32, 112.0f32, 52.0f32);
            let mut ring: Vec<(f32, f32)> = Vec::with_capacity(n);
            let mut energy = 0.0f32;
            for i in 0..n {
                let v = g.trace.get(i).copied().unwrap_or(0.0);
                energy += v * v;
                let t = i as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let r = r0 + (v * gain).clamp(-1.0, 1.0) * amp;
                ring.push((cx + r * t.cos(), cy + r * t.sin()));
            }
            let rms = (energy / n as f32).sqrt() * gain;
            poly(&mut p.stroke, &ring, true);
            poly(&mut p.fill, &ring, true);
            for r in [64.0f32, 150.0, 172.0, 192.0] {
                circle(&mut p.dim, cx, cy, r);
            }
            line(&mut p.dim, cx - 192.0, cy, cx + 192.0, cy);
            line(&mut p.dim, cx, cy - 192.0, cx, cy + 192.0);
            circle(&mut p.accent, cx, cy, 86.0 - 14.0 * rms.min(1.0));
        }
        K_BEADS => {
            let (w, h) = canvas(kind);
            let mid = h / 2.0;
            let n = g.trace.len();
            let gain = trace_gain(g.trace);
            let y_at = |x: f32| -> f32 {
                if n < 2 {
                    return mid;
                }
                let f = (x / w).clamp(0.0, 1.0) * (n - 1) as f32;
                let (i, t) = (f.floor() as usize, f - f.floor());
                let (a, b) = (g.trace[i], g.trace[(i + 1).min(n - 1)]);
                mid - ((a + (b - a) * t) * gain).clamp(-1.0, 1.0) * 52.0
            };
            let mut thread: Vec<(f32, f32)> = Vec::new();
            for i in 0..=96 {
                let x = i as f32 * w / 96.0;
                thread.push((x, y_at(x)));
            }
            poly(&mut p.stroke, &thread, false);
            for gr in g.grains {
                let (age, pan, size, env) = (gr[0].clamp(0.0, 1.0), gr[1].clamp(0.0, 1.0), gr[2].clamp(0.0, 1.0), gr[3].clamp(0.0, 1.0));
                let x = 14.0 + age * (w - 28.0);
                let y = (y_at(x) + (pan - 0.5) * 70.0).clamp(14.0, h - 14.0);
                let r = 3.0 + size * 9.0;
                if env > 0.66 { circle(&mut p.accent, x, y, r) } else if env > 0.25 { circle(&mut p.fill, x, y, r) } else { circle(&mut p.dim, x, y, r * 0.8) }
            }
        }
        K_SHAPES => {
            let (w, h) = canvas(kind);
            let (mid, amp) = (h / 2.0, 92.0);
            if g.trace.len() >= 2 {
                let (stroke, pos, neg) = sign_lobes(g.trace, trace_gain(g.trace), w, mid, amp);
                p.stroke = stroke;
                p.fill = pos;
                p.accent = neg;
            } else {
                line(&mut p.stroke, 0.0, mid, w, mid);
            }
            line(&mut p.dim, 0.0, mid - amp, w, mid - amp);
            line(&mut p.dim, 0.0, mid + amp, w, mid + amp);
            for i in 1..8 {
                let x = i as f32 * w / 8.0;
                line(&mut p.dim, x, 6.0, x, h - 6.0);
            }
        }
        K_EAR => {
            let (w, h) = canvas(kind);
            let (mid, amp) = (h / 2.0, h / 2.0 - 6.0);
            let n = g.trace.len();
            if n >= 8 {
                let gain = trace_gain(g.trace);
                let line_pts: Vec<(f32, f32)> = g.trace.iter().enumerate().map(|(i, v)| (i as f32 * w / (n - 1) as f32, mid - (v * gain).clamp(-1.0, 1.0) * amp)).collect();
                poly(&mut p.stroke, &line_pts, false);
                // The envelope: the peak of each stretch of eight samples, smoothed, mirrored.
                let bins = n / 8;
                let env: Vec<f32> = (0..bins).map(|b| g.trace[b * 8..(b * 8 + 8).min(n)].iter().fold(0.0f32, |m, v| m.max(v.abs())) * gain).collect();
                let smooth: Vec<f32> = (0..bins).map(|b| ((env[b.saturating_sub(1)] + 2.0 * env[b] + env[(b + 1).min(bins - 1)]) / 4.0).clamp(0.0, 1.0)).collect();
                let up: Vec<(f32, f32)> = smooth.iter().enumerate().map(|(b, e)| (b as f32 * w / (bins - 1).max(1) as f32, mid - e * amp)).collect();
                let down: Vec<(f32, f32)> = smooth.iter().enumerate().map(|(b, e)| (b as f32 * w / (bins - 1).max(1) as f32, mid + e * amp)).collect();
                poly(&mut p.accent, &up, false);
                poly(&mut p.accent, &down, false);
                let mut hull = up.clone();
                hull.extend(down.iter().rev().copied());
                poly(&mut p.fill, &hull, true);
            } else {
                line(&mut p.stroke, 0.0, mid, w, mid);
            }
            line(&mut p.dim, 0.0, mid, w, mid);
            for i in 1..10 {
                let x = i as f32 * w / 10.0;
                line(&mut p.dim, x, mid - 5.0, x, mid + 5.0);
            }
        }
        _ => return None,
    }
    Some(p)
}

// -------------------------------------------------------------------------------------------- samples

/// A representative model of each kind, for the gallery and the tests (not used by the apps).
pub struct Sample {
    pub trace: Vec<f32>,
    pub curve: Vec<[f32; 2]>,
    pub hi: [f32; 2],
    pub extras: Vec<Vec<f32>>,
    pub grains: Vec<[f32; 4]>,
}

impl Sample {
    pub fn geo(&self) -> Geo<'_> {
        Geo { trace: &self.trace, curve: &self.curve, hi: self.hi, extras: &self.extras, grains: &self.grains }
    }
}

fn wave(n: usize, f: impl Fn(f32) -> f32) -> Vec<f32> {
    (0..n).map(|i| f(i as f32 / (n - 1) as f32)).collect()
}

pub fn sample(kind: u8) -> Sample {
    let tau = std::f32::consts::TAU;
    let mut s = Sample { trace: Vec::new(), curve: Vec::new(), hi: [-1.0, -1.0], extras: Vec::new(), grains: Vec::new() };
    match kind {
        K_EQ => {
            let (c, m) = eq_model(&EqParams { low_f: 0.2, low_db: 7.0, p1_f: 0.42, p1_db: -9.0, p1_q: 3.0, p2_f: 0.62, p2_db: 6.5, p2_q: 2.0, hi_f: 0.82, hi_db: 5.0 }, 48_000.0);
            s.curve = c;
            s.extras = vec![m];
        }
        K_DUAL => {
            let (c1, c2, cm, hi) = blades_model(&BladesParams { f1: 0.45, f2: 0.62, res1: 0.55, res2: 0.4, mode1: 0.0, mode2: 0.5, routing: 0.5, coupled: false }, 48_000.0);
            s.curve = c1;
            s.extras = vec![c2, cm];
            s.hi = hi;
        }
        K_RIPPLE => {
            let (c, pk) = ripple_model(0.55, 0.72, 0.5, 3, 48_000.0);
            s.curve = c;
            s.hi = pk;
            s.extras = vec![vec![0.72]];
        }
        K_POLAR => s.trace = wave(240, |t| (t * tau * 3.0).sin() * 0.55 + (t * tau * 7.0).sin() * 0.22 + (t * tau * 2.0).cos() * 0.15),
        K_BEADS => {
            s.trace = wave(240, |t| (t * tau * 2.0).sin() * 0.5 * (1.0 - t * 0.5));
            for i in 0..34 {
                let f = i as f32;
                s.grains.push([((f * 0.2931).fract() + f * 0.0007).fract(), (f * 0.6180).fract(), (f * 0.3719).fract(), ((f * 0.1337).fract() * 1.2).min(1.0)]);
            }
        }
        K_SHAPES => s.trace = wave(240, |t| ((t * tau * 3.0).sin() * 0.9).max(0.0)),
        K_EAR => s.trace = wave(240, |t| (t * tau * 14.0).sin() * (0.25 + 0.7 * (t * tau * 2.0).sin().abs().powf(2.0))),
        _ => {}
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers_in_canvas(p: &str, w: f32, h: f32) {
        let toks: Vec<&str> = p.split_whitespace().collect();
        let mut i = 0;
        while i < toks.len() {
            match toks[i] {
                "M" | "L" => {
                    let (x, y): (f32, f32) = (toks[i + 1].parse().unwrap(), toks[i + 2].parse().unwrap());
                    assert!(x.is_finite() && y.is_finite() && x >= -2.0 && x <= w + 2.0 && y >= -40.0 && y <= h + 40.0, "{x},{y} outside {w}x{h}: {p}");
                    i += 3;
                }
                "A" => i += 8,
                _ => i += 1,
            }
        }
    }

    #[test]
    fn every_sample_makes_finite_paths_inside_its_canvas() {
        for k in [K_EQ, K_DUAL, K_RIPPLE, K_POLAR, K_BEADS, K_SHAPES, K_EAR] {
            let (w, h) = canvas(k);
            let s = sample(k);
            let p = paths(k, &s.geo()).unwrap_or_else(|| panic!("kind {k}"));
            assert!(!p.stroke.is_empty() || !p.fill.is_empty(), "kind {k} drew nothing");
            for (name, part) in [("stroke", &p.stroke), ("fill", &p.fill), ("dim", &p.dim), ("accent", &p.accent)] {
                if k == K_RIPPLE && name == "dim" {
                    continue; // the rings run past the canvas on purpose (the screen clips them)
                }
                numbers_in_canvas(part, w, h);
            }
        }
        assert!(paths(1, &Geo::default()).is_none());
    }

    #[test]
    fn a_flat_eq_is_flat_and_a_boost_lifts_its_band() {
        let flat = EqParams { low_f: 0.25, low_db: 0.0, p1_f: 0.45, p1_db: 0.0, p1_q: 2.0, p2_f: 0.65, p2_db: 0.0, p2_q: 2.0, hi_f: 0.8, hi_db: 0.0 };
        let (c, _) = eq_model(&flat, 48_000.0);
        assert!(c.iter().all(|p| (p[1] - 0.5).abs() < 0.002), "flat EQ is not flat");
        let boosted = EqParams { p1_db: 12.0, ..flat };
        let (c, m) = eq_model(&boosted, 48_000.0);
        let at = c.iter().min_by(|a, b| (a[0] - m[2]).abs().partial_cmp(&(b[0] - m[2]).abs()).unwrap()).unwrap();
        assert!((at[1] - eq_y(12.0)).abs() < 0.02, "the centre of a +12 dB band is {}", at[1]);
        let low = EqParams { low_db: 12.0, ..flat };
        assert!((eq_model(&low, 48_000.0).0[0][1] - eq_y(12.0)).abs() < 0.02, "a low shelf's floor is its gain");
    }

    #[test]
    fn the_ladder_resonates_at_its_cutoff_and_rolls_off_above_it() {
        let (c, pk) = ripple_model(0.5, 0.9, 0.5, 3, 48_000.0);
        let fc = cutoff_hz(0.5);
        assert!((pk[0] - axis_x(fc)).abs() < 0.08, "peak at {} not near the cutoff {}", pk[0], axis_x(fc));
        assert!(c[127][1] < c[0][1], "a low-pass falls");
        let (flat, _) = ripple_model(0.5, 0.0, 0.5, 3, 48_000.0);
        assert!(pk[1] > flat.iter().map(|p| p[1]).fold(0.0, f32::max), "resonance lifts the peak");
    }

    #[test]
    fn blades_morphs_between_low_and_high_pass() {
        let mut p = BladesParams { f1: 0.5, f2: 0.5, res1: 0.2, res2: 0.2, mode1: 0.0, mode2: 0.0, routing: 0.0, coupled: false };
        let (lp, _, _, _) = blades_model(&p, 48_000.0);
        assert!(lp[0][1] > lp[127][1]);
        p.mode1 = 1.0;
        let (hp, _, _, _) = blades_model(&p, 48_000.0);
        assert!(hp[127][1] > hp[0][1]);
    }

    #[test]
    fn values_pack_and_unpack() {
        let c = pack(0.0, 0.5, 1.0);
        assert_eq!((c >> 16) & 255, 0);
        assert_eq!((c >> 8) & 255, 128);
        assert_eq!(c & 255, 255);
        let c = pack16(0xABCD, 0.0);
        assert_eq!(((c >> 16) & 255) << 8 | ((c >> 8) & 255), 0xABCD);
    }
}
