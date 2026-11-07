//! The faceplate: every view of the app described as cells of a 784 x 360 panel (the shell draws them in the app's
//! flavour, see `examples/slint_common/flavour_hardware_synth_amp.slint`) plus the list of touch targets.
//!
//! Roles ride in `align` (>= 10) of cells without text:
//!   10 knob (fill alpha = position, size 1 = centre-zero, radius 1 = focused)
//!   11 LED meter (fill alpha = level, size 1 = hot colour)     12 lamp / switch (fill alpha = on, radius 1 = focused)
//!   13 recessed well                                          14 footswitch (fill alpha = lit, radius 1 = focused)
//!   15 response bar (size 0 = mic A, 1 = mic B; fill alpha = weight)   16 view tab (fill alpha = current)
//!   17 step box (a picker with arrows, radius 1 = focused)    18 marker line (size 1 = hot)
//!   19 chain block (fill alpha = on, radius 1 = focused)       20 connector
//!   21 speaker cone (size = number of cones' index, unused)   22 microphone dot (size 0 = A, 1 = B)
//!   23 list row (fill alpha = selected)                       24 echo / decay bar
//! Text cells (non-empty `text`) keep `align` 0 left, 1 centre, 2 right.

use super::params::*;
use super::{AmpApp, Ctl, View, VIEWS};
use crate::app::{DawCell, Paint};
use crate::display::FrameBuffer;
use std::sync::atomic::Ordering;

#[derive(Clone, Debug)]
pub enum HitKind {
    Knob,
    Toggle,
    Step,
    Scene(usize),
    View(View),
    Save,
    RigRow(usize),
    ModelRow(usize),
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub ctl: Ctl,
    pub kind: HitKind,
}

const INK: Paint = Paint { k: 1, rgb: 0, a: 1.0 };
const DIM: Paint = Paint { k: 1, rgb: 0, a: 0.72 };
const ACCENT: Paint = Paint { k: 2, rgb: 0, a: 1.0 };
const DARK: Paint = Paint { k: 3, rgb: 0, a: 1.0 };

fn lit(a: f32) -> Paint {
    Paint { k: 2, rgb: 0, a: a.clamp(0.0, 1.0) }
}

/// A meter position (0..1) from a linear level: -60 dB to 0 dB.
fn meter(x: f32) -> f32 {
    ((20.0 * x.max(1e-4).log10() + 60.0) / 60.0).clamp(0.0, 1.0)
}

struct B {
    cells: Vec<DawCell>,
    hits: Vec<Hit>,
}

impl B {
    fn text(&mut self, x: f32, y: f32, w: f32, t: &str, size: f32, ink: Paint, align: u8) {
        let (x, w) = if x < 0.0 { (0.0, w + x) } else { (x, w) };
        let w = w.min(784.0 - x);
        self.cells.push(DawCell { x, y, w, h: size + 6.0, fill: Paint::default(), line: Paint::default(), text: t.to_string(), ink, size, align, radius: 0.0 });
    }
    fn role(&mut self, x: f32, y: f32, w: f32, h: f32, fill: Paint, role: u8, size: f32, radius: f32) {
        self.cells.push(DawCell { x, y, w, h, fill, line: Paint::default(), text: String::new(), ink: Paint::default(), size, align: role, radius });
    }
    fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, ctl: Ctl, kind: HitKind) {
        self.hits.push(Hit { x, y, w, h, ctl, kind });
    }

    fn focused(app: &AmpApp, c: Ctl) -> bool {
        super::controls(app.view).get(app.focus).copied() == Some(c)
    }

    /// A rotary knob with its legend and value under it.
    fn knob(&mut self, app: &AmpApp, x: f32, y: f32, d: f32, p: usize) {
        let c = Ctl::P(p);
        let bipolar = DEFS[p].min < 0 && DEFS[p].max > 0;
        self.role(x, y, d, d, lit(app.ctl_norm(c)), 10, if bipolar { 1.0 } else { 0.0 }, if Self::focused(app, c) { 1.0 } else { 0.0 });
        self.text(x - 24.0, y + d + 1.0, d + 48.0, legend(p), 11.0, DIM, 1);
        self.text(x - 24.0, y + d + 14.0, d + 48.0, &app.ctl_text(c), 12.0, INK, 1);
        self.hit(x - 14.0, y - 4.0, d + 28.0, d + 36.0, c, HitKind::Knob);
    }

    /// A picker with a small legend, tapped left for previous and right for next.
    fn step(&mut self, app: &AmpApp, x: f32, y: f32, w: f32, c: Ctl, legend: &str) {
        self.role(x, y, w, 38.0, Paint::default(), 17, 0.0, if Self::focused(app, c) { 1.0 } else { 0.0 });
        self.text(x + 18.0, y + 2.0, w - 36.0, legend, 10.0, DIM, 0);
        self.text(x + 18.0, y + 15.0, w - 36.0, &app.ctl_text(c), 14.0, INK, 1);
        self.hit(x, y, w, 38.0, c, HitKind::Step);
    }

    fn switch(&mut self, app: &AmpApp, x: f32, y: f32, w: f32, p: usize, label: &str) {
        let c = Ctl::P(p);
        let on = app.sh.t.get(p) == 1;
        self.role(x, y, w, 38.0, lit(if on { 1.0 } else { 0.0 }), 12, 0.0, if Self::focused(app, c) { 1.0 } else { 0.0 });
        self.text(x + 2.0, y + 10.0, w - 4.0, label, 13.0, if on { DARK } else { INK }, 1);
        self.hit(x, y, w, 38.0, c, HitKind::Toggle);
    }

    fn header(&mut self, app: &AmpApp) {
        for (i, (v, name)) in VIEWS.iter().enumerate() {
            let x = 12.0 + i as f32 * 82.0;
            let cur = *v == app.view;
            self.role(x, 3.0, 78.0, 36.0, lit(if cur { 1.0 } else { 0.0 }), 16, 0.0, 0.0);
            self.text(x, 11.0, 78.0, name, 14.0, if cur { DARK } else { INK }, 1);
            self.hit(x, 3.0, 78.0, 36.0, Ctl::Scene, HitKind::View(*v));
        }
        let cpu = app.sh.cpu.get();
        self.text(510.0, 3.0, 262.0, &app.rig_name.to_uppercase(), 14.0, ACCENT, 2);
        self.text(510.0, 21.0, 262.0, &format!("{}  \u{B7}  CPU {:.0}%", app.input_label(), cpu * 100.0), 11.0, DIM, 2);
    }

    fn footer(&mut self, app: &AmpApp) {
        for s in 0..3 {
            let x = 12.0 + s as f32 * 74.0;
            self.role(x, 322.0, 68.0, 36.0, lit(if app.scene == s { 1.0 } else { 0.0 }), 14, 0.0, 0.0);
            self.text(x, 330.0, 68.0, &format!("SCENE {}", ["A", "B", "C"][s]), 12.0, if app.scene == s { DARK } else { INK }, 1);
            self.hit(x, 322.0, 68.0, 36.0, Ctl::Scene, HitKind::Scene(s));
        }
        let byp = app.sh.t.get(P_BYPASS) == 1;
        self.role(240.0, 322.0, 88.0, 36.0, lit(if byp { 1.0 } else { 0.0 }), 14, 0.0, if B::focused(app, Ctl::P(P_BYPASS)) { 1.0 } else { 0.0 });
        self.text(240.0, 330.0, 88.0, "BYPASS", 12.0, if byp { DARK } else { INK }, 1);
        self.hit(240.0, 322.0, 88.0, 36.0, Ctl::P(P_BYPASS), HitKind::Toggle);
        for (k, (label, v, hot)) in [("IN", app.sh.in_level.get(), 0.0), ("OUT", app.sh.out_level.get(), 0.0)].into_iter().enumerate() {
            let y = 326.0 + k as f32 * 15.0;
            self.text(344.0, y - 4.0, 34.0, label, 10.0, DIM, 0);
            self.role(378.0, y, 250.0, 10.0, Paint::default(), 13, 0.0, 0.0);
            self.role(378.0, y, (250.0 * meter(v)).max(2.0), 10.0, lit(1.0), 11, hot, 0.0);
        }
        let clip = app.sh.clip.get() > 0.0;
        self.role(642.0, 326.0, 12.0, 12.0, lit(if clip { 1.0 } else { 0.0 }), 12, 0.0, 0.0);
        self.text(658.0, 322.0, 40.0, "CLIP", 10.0, DIM, 0);
        let open = app.sh.gate_gain.get() > 0.5;
        self.role(642.0, 342.0, 12.0, 12.0, lit(if open { 1.0 } else { 0.0 }), 12, 0.0, 0.0);
        self.text(658.0, 338.0, 40.0, "GATE", 10.0, DIM, 0);
        self.text(700.0, 322.0, 72.0, &format!("{:.0}%", app.sh.cpu.get() * 100.0), 16.0, INK, 2);
        self.text(700.0, 340.0, 72.0, "CPU", 10.0, DIM, 2);
    }
}

fn amp_view(b: &mut B, app: &AmpApp) {
    let big = [P_IN_TRIM, P_GATE, P_GAIN, P_BASS, P_MID, P_TREBLE, P_PRES, P_MASTER];
    for (i, p) in big.iter().enumerate() {
        b.knob(app, 26.0 + i as f32 * 95.0, 48.0, 62.0, *p);
    }
    b.step(app, 12.0, 156.0, 232.0, Ctl::P(P_AMP), "AMP");
    b.switch(app, 252.0, 156.0, 84.0, P_BOOST_ON, "BOOST");
    b.step(app, 344.0, 156.0, 148.0, Ctl::P(P_EQPOS), "TONE STACK");
    b.step(app, 500.0, 156.0, 92.0, Ctl::P(P_OS), "OVERSMP");
    b.switch(app, 600.0, 156.0, 84.0, P_LEVEL_MATCH, "MATCH");
    let small = [P_BOOST_LVL, P_BOOST_TIGHT, P_SAG, P_AMP_IN, P_AMP_OUT, P_GATE_REL];
    for (i, p) in small.iter().enumerate() {
        b.knob(app, 38.0 + i as f32 * 96.0, 208.0, 48.0, *p);
    }
    // the neural model card
    b.role(600.0, 204.0, 172.0, 112.0, Paint::default(), 13, 0.0, 0.0);
    b.step(app, 604.0, 208.0, 164.0, Ctl::Model, "NEURAL MODEL");
    let neural = app.sh.t.get(P_AMP) == 4;
    let lines: Vec<String> = match (&app.model_info, neural) {
        (Some(i), true) => vec![i.arch.clone(), format!("{} weights", i.weights), format!("{}k MAC/s  load {:.0}%", i.macs * app.sh.rate.get() as u64 / 1000, app.sh.model_cpu.get() * 100.0)],
        (None, true) => vec![if app.model_msg.is_empty() { "No model: dry DI".to_string() } else { app.model_msg.clone() }, "put .nam / .json in".into(), "amp/models on the card".into()],
        _ => vec!["Built-in physical".into(), "model".into(), format!("{} {:.0}x OS", super::amps::AMP_NAMES[(app.sh.t.get(P_AMP) as usize).min(3)], [1.0, 2.0, 4.0][app.sh.t.get(P_OS).clamp(0, 2) as usize])],
    };
    for (k, l) in lines.iter().enumerate() {
        b.text(608.0, 250.0 + k as f32 * 18.0, 160.0, l, 11.0, if k == 0 { INK } else { DIM }, 0);
    }
}

/// The speakers of a cabinet: (centre x, centre y, diameter) in the cabinet well.
fn cones(cab: i32, x: f32, y: f32, w: f32, h: f32) -> Vec<(f32, f32, f32)> {
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    match cab {
        1 => vec![(cx, cy - 46.0, 84.0), (cx, cy + 46.0, 84.0)],
        2 | 3 => vec![(cx - 48.0, cy - 46.0, 84.0), (cx + 48.0, cy - 46.0, 84.0), (cx - 48.0, cy + 46.0, 84.0), (cx + 48.0, cy + 46.0, 84.0)],
        4 => vec![(cx, cy, 148.0)],
        _ => vec![(cx, cy, 128.0)],
    }
}

fn freq_x(f: f32, x0: f32, w: f32) -> f32 {
    x0 + ((f / 30.0).ln() / (18_000.0f32 / 30.0).ln()).clamp(0.0, 1.0) * w
}

fn cab_view(b: &mut B, app: &AmpApp) {
    let t = &app.sh.t;
    let cab = t.get(P_CAB);
    b.role(12.0, 48.0, 208.0, 172.0, Paint::default(), 13, 0.0, 0.0);
    let cs = cones(cab, 12.0, 48.0, 208.0, 172.0);
    for (cx, cy, d) in &cs {
        b.role(cx - d / 2.0, cy - d / 2.0, *d, *d, Paint::default(), 21, 0.0, 0.0);
    }
    let mic = t.norm(P_MIC);
    let (cx, cy, d) = cs[0];
    b.role(cx - 8.0, cy + 8.0, 16.0, 16.0, lit(1.0 - 0.7 * mic), 22, 0.0, 0.0);
    b.role(cx + d * 0.30 - 8.0, cy - d * 0.30 - 8.0, 16.0, 16.0, lit(0.3 + 0.7 * mic), 22, 1.0, 0.0);
    b.text(18.0, 52.0, 60.0, "A", 12.0, INK, 0);
    // response curves of the two microphones, and where the cuts sit
    b.role(232.0, 48.0, 540.0, 138.0, Paint::default(), 13, 0.0, 0.0);
    let (x0, w, base, hmax) = (240.0, 524.0, 182.0, 104.0);
    if let Some(v) = &app.cab_view {
        let n = v.curve_a.len().min(v.curve_b.len()).max(1);
        let step = w / n as f32;
        for k in 0..n {
            let ha = ((v.curve_a[k] + 30.0) / 50.0).clamp(0.02, 1.0) * hmax;
            let hb = ((v.curve_b[k] + 30.0) / 50.0).clamp(0.02, 1.0) * hmax;
            b.role(x0 + k as f32 * step, base - ha, step * 0.46, ha, lit(0.45 + 0.55 * (1.0 - mic)), 15, 0.0, 0.0);
            b.role(x0 + k as f32 * step + step * 0.5, base - hb, step * 0.46, hb, lit(0.45 + 0.55 * mic), 15, 1.0, 0.0);
        }
    }
    let (lo, hi) = (low_cut_hz(t.get(P_LOW_CUT)), high_cut_hz(t.get(P_HIGH_CUT)));
    b.role(freq_x(lo, x0, w), 54.0, 2.0, 126.0, ACCENT, 18, 1.0, 0.0);
    b.role(freq_x(hi, x0, w), 54.0, 2.0, 126.0, ACCENT, 18, 1.0, 0.0);
    b.text(freq_x(lo, x0, w) + 4.0, 52.0, 80.0, &format!("{:.0} Hz", lo), 10.0, DIM, 0);
    b.text(freq_x(hi, x0, w) - 84.0, 52.0, 80.0, &format!("{:.1} kHz", hi / 1000.0), 10.0, DIM, 2);
    for (f, l) in [(100.0, "100"), (1000.0, "1k"), (10000.0, "10k")] {
        b.text(freq_x(f, x0, w) - 20.0, 166.0, 40.0, l, 9.0, DIM, 1);
    }
    let (na, nb, la, lb) = match &app.cab_view {
        Some(v) => (v.name_a.clone(), v.name_b.clone(), v.length_a, v.length_b),
        None => ("-".into(), "-".into(), 0, 0),
    };
    let sr = app.sh.rate.get().max(8000.0);
    b.text(232.0, 189.0, 270.0, &format!("A  {}  {:.0} ms", na, la as f32 / sr * 1000.0), 10.0, DIM, 0);
    b.text(502.0, 189.0, 270.0, &format!("B  {}  {:.0} ms", nb, lb as f32 / sr * 1000.0), 10.0, DIM, 2);
    b.switch(app, 232.0, 206.0, 76.0, P_CAB_ON, "CAB");
    b.step(app, 316.0, 206.0, 140.0, Ctl::P(P_CAB), "CABINET");
    b.step(app, 464.0, 206.0, 150.0, Ctl::IrA, "IR A (MIC 1)");
    b.step(app, 622.0, 206.0, 150.0, Ctl::IrB, "IR B (MIC 2)");
    for (i, p) in [P_MIC, P_LOW_CUT, P_HIGH_CUT, P_CAB_LEVEL, P_OUT].iter().enumerate() {
        b.knob(app, 252.0 + i as f32 * 102.0, 250.0, 36.0, *p);
    }
    b.text(14.0, 224.0, 208.0, &format!("MIC  {:.0}% A  {:.0}% B", (1.0 - mic) * 100.0, mic * 100.0), 11.0, DIM, 1);
}

fn fx_view(b: &mut B, app: &AmpApp) {
    let t = &app.sh.t;
    for (side, name, on_p, knobs) in [(0, "DELAY", P_DLY_ON, [P_DLY_TIME, P_DLY_FB, P_DLY_TONE, P_DLY_MIX]), (1, "REVERB", P_REV_ON, [P_REV_DECAY, P_REV_DAMP, P_REV_PRE, P_REV_MIX])] {
        let px = 12.0 + side as f32 * 386.0;
        b.role(px, 46.0, 374.0, 266.0, Paint::default(), 13, 0.0, 0.0);
        b.text(px + 14.0, 56.0, 200.0, name, 16.0, INK, 0);
        b.switch(app, px + 278.0, 50.0, 88.0, on_p, if t.get(on_p) == 1 { "ON" } else { "OFF" });
        for (i, p) in knobs.iter().enumerate() {
            b.knob(app, px + 22.0 + i as f32 * 89.0, 100.0, 54.0, *p);
        }
        // what it does: the echoes, or the decay of the tail
        let on = t.get(on_p) == 1;
        let base = 296.0;
        if side == 0 {
            let (time, fb, mix) = (t.get(P_DLY_TIME) as f32, t.get(P_DLY_FB) as f32 / 100.0, t.get(P_DLY_MIX) as f32 / 100.0);
            b.text(px + 14.0, 200.0, 346.0, "ECHOES", 10.0, DIM, 0);
            let span = 1000.0 * 6.0;
            for k in 1..=8 {
                let at = time * k as f32;
                if at > span {
                    break;
                }
                let h = (60.0 * fb.powi(k - 1) * (0.35 + 0.65 * mix)).max(2.0);
                b.role(px + 14.0 + at / span * 346.0, base - h, 5.0, h, lit(if on { 1.0 } else { 0.3 }), 24, 0.0, 0.0);
            }
        } else {
            let (t60, pre) = (reverb_t60(t.get(P_REV_DECAY)), t.get(P_REV_PRE) as f32 / 1000.0);
            b.text(px + 14.0, 200.0, 346.0, "DECAY TO -60 dB", 10.0, DIM, 0);
            let span = (t60 * 1.25 + 0.2).max(1.0);
            for k in 0..40 {
                let tm = k as f32 / 40.0 * span;
                let db = if tm < pre { -60.0 } else { -60.0 * (tm - pre) / t60 };
                let h = ((db + 60.0) / 60.0).clamp(0.0, 1.0) * 60.0 * (0.35 + 0.65 * (t.get(P_REV_MIX) as f32 / 100.0));
                b.role(px + 14.0 + k as f32 * 8.6, base - h.max(2.0), 6.0, h.max(2.0), lit(if on { 1.0 } else { 0.3 }), 24, 1.0, 0.0);
            }
            b.text(px + 14.0, 298.0, 346.0, &format!("{:.1} s    {} ms pre-delay", t60, t.get(P_REV_PRE)), 10.0, DIM, 0);
        }
    }
}

fn chain_view(b: &mut B, app: &AmpApp) {
    let t = &app.sh.t;
    let amp = (t.get(P_AMP).clamp(0, 4)) as usize;
    let gate_db = t.get(P_GATE);
    let blocks: [(&str, bool, String, Ctl, HitKind); 9] = [
        ("INPUT", true, app.input_label().replace("Auto: ", ""), Ctl::Input, HitKind::Step),
        ("GATE", gate_db > -90, if gate_db > -90 { format!("{gate_db} dB") } else { "off".into() }, Ctl::P(P_GATE), HitKind::Knob),
        ("BOOST", t.get(P_BOOST_ON) == 1, show(P_BOOST_LVL, t.get(P_BOOST_LVL)), Ctl::P(P_BOOST_ON), HitKind::Toggle),
        ("EQ", true, show(P_EQPOS, t.get(P_EQPOS)), Ctl::P(P_EQPOS), HitKind::Step),
        ("AMP", true, AMP_CHOICES[amp].to_string(), Ctl::P(P_AMP), HitKind::Step),
        ("CAB", t.get(P_CAB_ON) == 1, show(P_CAB, t.get(P_CAB)), Ctl::P(P_CAB_ON), HitKind::Toggle),
        ("DELAY", t.get(P_DLY_ON) == 1, show(P_DLY_TIME, t.get(P_DLY_TIME)), Ctl::P(P_DLY_ON), HitKind::Toggle),
        ("REVERB", t.get(P_REV_ON) == 1, show(P_REV_DECAY, t.get(P_REV_DECAY)), Ctl::P(P_REV_ON), HitKind::Toggle),
        ("OUTPUT", true, show(P_OUT, t.get(P_OUT)), Ctl::P(P_OUT), HitKind::Knob),
    ];
    for (i, (name, on, status, ctl, kind)) in blocks.into_iter().enumerate() {
        let x = 10.0 + i as f32 * 86.0;
        b.role(x, 62.0, 76.0, 64.0, lit(if on { 1.0 } else { 0.25 }), 19, 0.0, if B::focused(app, ctl) { 1.0 } else { 0.0 });
        b.text(x, 84.0, 76.0, name, 12.0, if on { DARK } else { INK }, 1);
        b.text(x - 4.0, 132.0, 84.0, &status, 10.0, DIM, 1);
        if i < 8 {
            b.role(x + 76.0, 92.0, 10.0, 4.0, lit(1.0), 20, 0.0, 0.0);
        }
        b.hit(x, 62.0, 76.0, 64.0, ctl, kind);
    }
    let cab_on = t.get(P_CAB_ON) == 1;
    let sr = app.sh.rate.get().max(8000.0);
    let os = [0.0f32, 30.0, 45.0][t.get(P_OS).clamp(0, 2) as usize];
    let lat = (if cab_on { 128.0 } else { 0.0 } + if amp < 4 { os } else { 0.0 }) / sr * 1000.0;
    b.role(12.0, 166.0, 760.0, 144.0, Paint::default(), 13, 0.0, 0.0);
    let rows = [("INPUT LEVEL", meter(app.sh.in_level.get()), 0.0), ("OUTPUT LEVEL", meter(app.sh.out_level.get()), 0.0), ("RIG CPU", app.sh.cpu.get().min(1.0), 1.0), ("NEURAL MODEL CPU", app.sh.model_cpu.get().min(1.0), 1.0)];
    for (k, (l, v, hot)) in rows.into_iter().enumerate() {
        let y = 178.0 + k as f32 * 28.0;
        b.text(26.0, y - 2.0, 170.0, l, 11.0, DIM, 0);
        b.role(200.0, y, 420.0, 14.0, Paint::default(), 13, 0.0, 0.0);
        b.role(200.0, y, (420.0 * v).max(2.0), 14.0, lit(1.0), 11, hot, 0.0);
    }
    b.text(640.0, 178.0, 120.0, "LATENCY", 10.0, DIM, 2);
    b.text(640.0, 192.0, 120.0, &format!("{lat:.1} ms"), 18.0, INK, 2);
    b.text(640.0, 222.0, 120.0, &format!("{:.0} Hz", sr), 11.0, DIM, 2);
    b.text(640.0, 238.0, 120.0, if cab_on { "cab block 128" } else { "no cabinet" }, 10.0, DIM, 2);
}

fn rig_view(b: &mut B, app: &AmpApp) {
    // rigs
    b.text(14.0, 44.0, 200.0, "RIGS", 11.0, DIM, 0);
    let n = app.rig_count();
    let first = app.rig_sel.saturating_sub(3).min(n.saturating_sub(6));
    for k in 0..6.min(n) {
        let i = first + k;
        let y = 60.0 + k as f32 * 36.0;
        let sel = i == app.rig_sel;
        b.role(12.0, y, 300.0, 34.0, lit(if sel { 1.0 } else { 0.0 }), 23, 0.0, 0.0);
        b.text(22.0, y + 8.0, 280.0, &app.rig_label(i), 14.0, if sel { DARK } else { INK }, 0);
        b.hit(12.0, y, 300.0, 36.0, Ctl::Rig, HitKind::RigRow(i));
    }
    // models
    b.text(326.0, 44.0, 200.0, "NEURAL MODELS", 11.0, DIM, 0);
    let m = app.models.len() + 1;
    let first = app.model_sel.saturating_sub(2).min(m.saturating_sub(5));
    for k in 0..5.min(m) {
        let i = first + k;
        let y = 60.0 + k as f32 * 36.0;
        let sel = i == app.model_sel;
        b.role(324.0, y, 448.0, 34.0, lit(if sel { 1.0 } else { 0.0 }), 23, 0.0, 0.0);
        let name = if i == 0 { "(none)".to_string() } else { super::stem(&app.models[i - 1]) };
        b.text(334.0, y + 8.0, 428.0, &name, 14.0, if sel { DARK } else { INK }, 0);
        b.hit(324.0, y, 448.0, 36.0, Ctl::Model, HitKind::ModelRow(i));
    }
    let lines: Vec<String> = match &app.model_info {
        Some(i) => vec![
            format!("{}   {} weights   {}k MAC/sample", i.arch, i.weights, i.macs / 1000),
            format!("receptive field {} samples   trained at {}", i.receptive, i.rate.map(|r| format!("{r:.0} Hz")).unwrap_or_else(|| "(not stated)".into())),
            format!("MCU estimate {:.0}% of one 800 MHz core", 100.0 * i.macs as f32 * 48_000.0 / (800e6 * 2.0)),
        ],
        None => vec![if app.model_msg.is_empty() { "No model loaded".to_string() } else { app.model_msg.clone() }],
    };
    for (k, l) in lines.iter().enumerate() {
        b.text(326.0, 244.0 + k as f32 * 15.0, 446.0, l, 11.0, if k == 0 { INK } else { DIM }, 0);
    }
    if !app.status.is_empty() {
        b.text(440.0, 42.0, 332.0, &app.status, 11.0, ACCENT, 2);
    }
    b.role(12.0, 294.0, 140.0, 36.0, lit(0.0), 12, 0.0, 0.0);
    b.text(12.0, 302.0, 140.0, "SAVE RIG", 13.0, INK, 1);
    b.hit(12.0, 294.0, 140.0, 36.0, Ctl::Rig, HitKind::Save);
    b.step(app, 162.0, 292.0, 250.0, Ctl::Input, "INPUT");
    b.switch(app, 420.0, 292.0, 170.0, P_LEVEL_MATCH, "LEVEL MATCH");
    b.switch(app, 598.0, 292.0, 174.0, P_BYPASS, "BYPASS");
}

fn tuner_view(b: &mut B, app: &AmpApp) {
    let p = app.pitch;
    b.text(12.0, 46.0, 760.0, &p.map(|p| crate::util::note_name(p.note)).unwrap_or_else(|| "--".into()), 110.0, if p.map(|p| p.cents.abs() < 5.0).unwrap_or(false) { ACCENT } else { INK }, 1);
    b.text(12.0, 184.0, 760.0, &p.map(|p| format!("{:.1} Hz   {:+.0} cents", p.hz, app.cents)).unwrap_or_else(|| "play a string".into()), 18.0, DIM, 1);
    b.role(60.0, 220.0, 664.0, 44.0, Paint::default(), 13, 0.0, 0.0);
    for k in -5..=5 {
        let x = 392.0 + k as f32 * 60.0;
        b.role(x - 1.0, if k == 0 { 222.0 } else { 232.0 }, 2.0, if k == 0 { 40.0 } else { 20.0 }, lit(0.6), 18, 0.0, 0.0);
    }
    if p.is_some() {
        let x = 392.0 + (app.cents.clamp(-50.0, 50.0) / 50.0) * 300.0;
        b.role(x - 4.0, 224.0, 8.0, 36.0, ACCENT, 18, 1.0, 0.0);
    }
    b.text(60.0, 268.0, 120.0, "FLAT", 11.0, DIM, 0);
    b.text(604.0, 268.0, 120.0, "SHARP", 11.0, DIM, 2);
    b.knob(app, 70.0, 282.0, 40.0, P_REF);
    b.switch(app, 220.0, 290.0, 200.0, P_TUNER_MUTE, "MUTE OUTPUT");
}

/// All cells and touch targets of the current view.
pub fn frame(app: &AmpApp) -> (Vec<DawCell>, Vec<Hit>) {
    let mut b = B { cells: Vec::with_capacity(256), hits: Vec::with_capacity(48) };
    b.header(app);
    match app.view {
        View::Amp => amp_view(&mut b, app),
        View::Cab => cab_view(&mut b, app),
        View::Fx => fx_view(&mut b, app),
        View::Chain => chain_view(&mut b, app),
        View::Rig => rig_view(&mut b, app),
        View::Tuner => tuner_view(&mut b, app),
    }
    if app.view != View::Rig && app.view != View::Tuner {
        b.footer(app);
    }
    if !app.status.is_empty() && app.view != View::Rig {
        b.text(12.0, 304.0, 760.0, &app.status, 11.0, ACCENT, 0);
    }
    let _ = app.sh.cpu.get();
    let _ = Ordering::Relaxed;
    (b.cells, b.hits)
}

/// The plain framebuffer screen (used when the shell has no panel for the app).
pub fn screen(app: &AmpApp, fb: &mut FrameBuffer) {
    use crate::apps::kids_kit::{self as kit, Size2};
    kit::clear(fb, kit::rgb(14, 14, 16));
    kit::text(fb, "NEURAL AMP", 12, 8, Size2::Medium, kit::WHITE, -1);
    kit::text(fb, &format!("{}  scene {}", app.rig_name, ["A", "B", "C"][app.scene]), 12, 34, Size2::Small, kit::rgb(255, 160, 60), -1);
    let rows = [P_GAIN, P_BASS, P_MID, P_TREBLE, P_PRES, P_MASTER];
    for (k, p) in rows.iter().enumerate() {
        kit::text(fb, &format!("{:<9}{}", legend(*p), app.ctl_text(Ctl::P(*p))), 12, 64 + k as i32 * 18, Size2::Small, kit::WHITE, -1);
    }
    kit::footer(fb, "R1 MENU", kit::rgb(30, 30, 34), kit::rgb(160, 160, 170));
}
