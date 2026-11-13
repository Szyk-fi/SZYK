//! Sketchbook for the organic and kids families: every app drawn on the real chrome from sample data shaped like
//! what the app really sends (the same four paths `rove_graph` builds in slint_home_live.rs), no audio, in seconds.
//!
//!   cargo run --release --example flavour_organic_gallery -- /tmp/renders [app id ...]
//!
//! Writes `<id>-800x480.png`, `<id>-1600x960.png` and `<id>-modsheet.png`.

// The simulator's modules come from the library (`src/lib.rs`); re-exported here so `crate::app::...` paths keep working.
pub use portamax_sim::{flavour};

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{PhysicalSize, PlatformError, Rgb8Pixel, SharedPixelBuffer};
use std::fmt::Write as _;
use std::rc::Rc;

slint::slint! {
    import { DeviceFrame } from "slint_common/device_frame.slint";
    import { FlavourScreen } from "slint_common/flavour_screen.slint";
    import { Flavour } from "slint_common/flavour.slint";
    export { Flavour }

    export component Gallery inherits DeviceFrame {
        in property <Flavour> fl;
        in property <string> trace;
        in property <string> fill;
        in property <string> dim;
        in property <string> acc;
        in property <string> name: "Anemone";
        in property <string> kicker;
        in property <string> ttl;
        in property <string> tag-l;
        in property <string> tag-r;
        in property <[string]> labels;
        in property <[string]> values;
        in property <[float]> norms;
        in property <int> pw: 760;
        in property <int> ph: 160;
        in property <bool> split: false;
        in property <bool> surface: false;
        in property <float> level: 0.5;
        in property <string> level-text: "-12 dB";
        in property <int> pick: 0;
        in property <bool> modsheet: false;
        in property <string> action: "";
        flavour: root.fl;
        accent: root.fl.accent;
        screen-bg: root.fl.bg;
        screen-ink: root.fl.ink;
        app-name: root.name;
        breadcrumb: "OFFLINE / SOFTWARE RENDER";
        inline-hint: true;
        bar: [{ label: "F1  HOME", active: false }, { label: "F2  MIDI ARM", active: false }, { label: "F3  PLAY", active: false }, { label: "F4  MIXER", active: false }];
        function-enabled: [true, true, true, true];
        FlavourScreen {
            width: root.display-width; height: root.body-height;
            flavour: root.fl;
            kicker: root.kicker; title: root.ttl; layer: "NOTES";
            trace-path: root.trace; fill-path: root.fill; dim-path: root.dim; accent-path: root.acc;
            leds: []; led-active: -1;
            pads: [#232323, #ffa21f, #232323, #232323, #232323, #232323, #ffa21f, #232323, #232323, #232323, #232323, #232323, #232323, #232323, #232323, #232323];
            tag-left: root.tag-l; tag-right: root.tag-r;
            dial-labels: root.labels; dial-values: root.values; dial-subs: ["", "", "", ""]; dial-norms: root.norms;
            dial-focus: root.pick == 0 ? [2, 0, 0, 0] : [0, 2, 0, 0];
            dial-mod: [0, 0.25, 0, 0]; dial-mod-now: [0, 0.4, 0, 0];
            footer: ""; level: root.level; level-text: root.level-text;
            picture-width: root.pw; picture-height: root.ph; split: root.split; tall: true; surface: root.surface;
            hint: "L1 + STICK SETS DIAL \u{B7} \u{25C4}\u{25BA} TURN \u{B7} R1 MENU"; action: root.action;
            mod-open: root.modsheet; mod-title: "Timbre"; mod-note: "Hold a dial to move it with something."; mod-rows: ["Source", "Depth"]; mod-values: ["Sine LFO", "25%"];
        }
    }
}

include!("slint_common/flavour_glue.rs");

struct Still(Rc<MinimalSoftwareWindow>);
impl Platform for Still {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

fn save(window: &MinimalSoftwareWindow, w: u32, h: u32, path: &str) {
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
    slint::platform::update_timers_and_animations();
    window.request_redraw();
    window.draw_if_needed(|r| {
        r.render(pixels.make_mut_slice(), w as usize);
    });
    let mut enc = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(pixels.as_bytes()).unwrap();
}

// ---- sample data, shaped like the shell's rove_graph output ----
struct Rng(u32);
impl Rng {
    fn f(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16777216.0
    }
}
fn dot(s: &mut String, x: f32, y: f32, r: f32) {
    let _ = write!(s, "M {:.1} {:.1} A {r:.1} {r:.1} 0 1 0 {:.1} {:.1} A {r:.1} {r:.1} 0 1 0 {:.1} {:.1} Z ", x - r, y, x + r, y, x - r, y);
}
fn rect(s: &mut String, x: f32, y: f32, w: f32, h: f32) {
    let _ = write!(s, "M {x:.1} {y:.1} L {:.1} {y:.1} L {:.1} {:.1} L {x:.1} {:.1} Z ", x + w, x + w, y + h, y + h);
}
fn line(s: &mut String, pts: &[(f32, f32)]) {
    for (i, (x, y)) in pts.iter().enumerate() {
        let _ = write!(s, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
    }
}

#[derive(Default)]
struct Sample {
    trace: String,
    fill: String,
    dim: String,
    acc: String,
    pw: i32,
    ph: i32,
    split: bool,
    surface: bool,
    kicker: &'static str,
    title: String,
    tl: String,
    tr: String,
    labels: [&'static str; 4],
    values: [&'static str; 4],
    norms: [f32; 4],
    level: f32,
    level_text: &'static str,
    action: &'static str,
}

fn sample(id: &str) -> Sample {
    let mut r = Rng(7);
    let mut s = Sample { pw: 760, ph: 160, level: 0.55, level_text: "-9.0 dB", ..Default::default() };
    match id {
        "bloom" => {
            s.pw = 520; s.ph = 300; s.split = true; s.level = 0.0; s.level_text = "";
            s.kicker = "ORBITAL SEQUENCER"; s.title = "Shape 1 \u{B7} Halo".into(); s.tl = "PLAYING".into(); s.tr = "5 TRIGGERS \u{B7} 7 NOTES".into();
            s.labels = ["SPEED", "OUTER ANGLE OFFSET", "PROBABILITY", "DOT ANGLE OFFSET"]; s.values = ["0.16", "+4%", "85%", "+11%"]; s.norms = [0.16, 0.54, 0.85, 0.61]; s.action = "SHAPE 1 \u{25B8}";
            let (cx, cy, rad) = (260.0, 150.0, 140.0);
            dot(&mut s.dim, cx, cy, rad);
            for k in 1..8 { dot(&mut s.dim, cx, cy, rad * k as f32 / 8.0); }
            for k in 0..5 {
                let a = k as f32 * 1.3 + 0.4;
                let (x, y) = (cx + rad * a.cos(), cy + rad * a.sin());
                if k == 1 { dot(&mut s.acc, x, y, 6.0) } else if k % 2 == 0 { dot(&mut s.fill, x, y, 5.0) } else { dot(&mut s.trace, x, y, 4.0) }
            }
            for k in 0..7 {
                let (rr, a) = (rad * (0.15 + 0.11 * k as f32), k as f32 * 2.1 + 0.3);
                let (x, y) = (cx + rr * a.cos(), cy + rr * a.sin());
                if k == 3 { dot(&mut s.acc, x, y, 5.0) } else { dot(&mut s.fill, x, y, 3.5) }
            }
        }
        "nebula" => {
            s.pw = 520; s.ph = 300; s.split = true; s.level = 0.0; s.level_text = "";
            s.kicker = "GRAVITY SEQUENCER"; s.title = "42 particles \u{B7} 3 wells".into(); s.tl = "ORBITING".into(); s.tr = "GRAVITY 0.50".into();
            s.labels = ["GRAVITY", "DAMPING", "CAPTURE RADIUS", "TIMBRE"]; s.values = ["0.50", "0.35", "0.12", "0.50"]; s.norms = [0.5, 0.35, 0.12, 0.5];
            let (cx, cy, rad) = (260.0, 150.0, 140.0);
            dot(&mut s.dim, cx, cy, rad);
            let wells = [(-0.45f32, 0.35f32), (0.5, 0.3), (0.05, -0.5)];
            for (k, (wx, wy)) in wells.iter().enumerate() {
                let (x, y) = (cx + wx * rad, cy + wy * rad);
                if k == 2 { dot(&mut s.acc, x, y, 10.0) } else if k == 0 { dot(&mut s.trace, x, y, 9.0) } else { dot(&mut s.dim, x, y, 7.0) }
                for _ in 0..14 {
                    let (a, d) = (r.f() * 6.28, r.f().powf(1.6) * 0.42);
                    dot(&mut s.fill, x + a.cos() * d * rad, y + a.sin() * d * rad, 1.5 + r.f() * 3.0);
                }
            }
            for _ in 0..12 { dot(&mut s.fill, cx + (r.f() - 0.5) * rad * 1.6, cy + (r.f() - 0.5) * rad * 1.6, 1.5 + r.f() * 2.0); }
        }
        "singularity" => {
            s.pw = 520; s.ph = 300; s.split = true; s.level = 0.6; s.level_text = "50%";
            s.kicker = "ALIEN PROCESS"; s.title = "Spiral".into(); s.tl = "CHAOS 0.847".into(); s.tr = "MIX 50%".into();
            s.labels = ["AMOUNT", "RATE", "FEEDBACK", "MIX"]; s.values = ["0.50", "0.50", "50%", "0.50"]; s.norms = [0.5, 0.5, 0.5, 0.5];
            let (cx, cy, sc) = (260.0, 150.0, 140.0);
            let pts: Vec<(f32, f32)> = (0..90).map(|i| { let t = i as f32 / 89.0; let a = t * 18.0; let rr = (1.0 - t * 0.85) * 0.9; (cx + a.cos() * rr * sc, cy + a.sin() * rr * sc * 0.97) }).collect();
            for (i, (x, y)) in pts.iter().enumerate() { let _ = write!(if i + 1 == pts.len() { &mut s.trace } else { &mut s.dim }, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" }); }
            let (x, y) = *pts.last().unwrap();
            s.trace = format!("M {:.1} {:.1} L {x:.1} {y:.1}", pts[88].0, pts[88].1);
            dot(&mut s.acc, x, y, 6.0);
            let _ = write!(s.dim, "M {cx:.1} {:.1} L {cx:.1} {:.1} M {:.1} {cy:.1} L {:.1} {cy:.1} ", cy - sc, cy + sc, cx - sc, cx + sc);
        }
        "swarm" => {
            s.ph = 180; s.kicker = "FLOCKING VOICES"; s.title = "Swarm \u{B7} Elements".into(); s.tl = "SCENE ELEMENTS COLONY".into(); s.tr = "PLAYING".into();
            s.labels = ["COHESION", "PITCH SPREAD", "TONE COLOR", "MUTATION"]; s.values = ["0.70", "0.20", "50%", "0.20"]; s.norms = [0.7, 0.2, 0.5, 0.2];
            let h = 180.0;
            let wave: Vec<(f32, f32)> = (0..120).map(|i| { let x = i as f32 * 760.0 / 119.0; (x, h / 2.0 + (i as f32 * 0.35).sin() * h * 0.1) }).collect();
            line(&mut s.dim, &wave);
            for k in 0..9 {
                let (x, y) = (20.0 + (0.1 + 0.1 * k as f32 + r.f() * 0.04) * 720.0, h * 0.5 - ((k as f32 * 0.9 + 0.5).sin()) * h * 0.32);
                dot(&mut s.fill, x, y, 5.0);
                let _ = write!(s.trace, "M {x:.1} {:.1} L {x:.1} {:.1} ", y + 7.0, h - 6.0);
            }
        }
        "orbit" => {
            s.pw = 520; s.ph = 300; s.split = true; s.kicker = "GENERATIVE INSTRUMENT"; s.title = "Orbit \u{B7} Plucked string".into(); s.tl = "SCENE SOLAR PLUCKS".into(); s.tr = "PLAYING".into();
            s.labels = ["TEMPO", "PROBABILITY", "TONE COLOR", "MOTION DEPTH"]; s.values = ["110", "1.00", "50%", "0%"]; s.norms = [0.5, 1.0, 0.5, 0.0];
            let (cx, cy, rr) = (260.0, 150.0, 136.0);
            let _ = write!(s.trace, "M {:.1} {cy:.1} A {rr} {rr} 0 1 0 {:.1} {cy:.1} A {rr} {rr} 0 1 0 {:.1} {cy:.1} ", cx - rr, cx + rr, cx - rr);
            for i in 0..16 {
                let a = std::f32::consts::TAU * i as f32 / 16.0 - 1.5708;
                let (x, y) = (cx + rr * a.cos(), cy + rr * a.sin());
                if [0, 4, 8, 11].contains(&i) { dot(&mut s.fill, x, y, 6.0) } else { dot(&mut s.trace, x, y, 3.5) }
                if i == 5 { dot(&mut s.acc, x, y, 8.0) }
            }
            let wave: Vec<(f32, f32)> = (0..100).map(|i| (i as f32 * 5.2, cy + (i as f32 * 0.4).sin() * 40.0)).collect();
            line(&mut s.dim, &wave);
        }
        "constellation" => {
            s.ph = 180; s.kicker = "HARMONY EXPLORER"; s.title = "Constellation \u{B7} Glass".into(); s.tl = "SCENE ORION".into(); s.tr = "PLAYING".into();
            s.labels = ["TENSION", "SPREAD", "TONE COLOR", "DRIFT"]; s.values = ["0.40", "0.65", "50%", "0.30"]; s.norms = [0.4, 0.65, 0.5, 0.3];
            let stars: Vec<(f32, f32)> = (0..14).map(|_| (30.0 + r.f() * 700.0, 20.0 + r.f() * 140.0)).collect();
            for i in 0..stars.len() { for j in i + 1..stars.len() {
                let d = ((stars[i].0 - stars[j].0).powi(2) + (stars[i].1 - stars[j].1).powi(2)).sqrt();
                if d < 170.0 { let _ = write!(if (i + j) % 3 == 0 { &mut s.trace } else { &mut s.dim }, "M {:.1} {:.1} L {:.1} {:.1} ", stars[i].0, stars[i].1, stars[j].0, stars[j].1); }
            } }
            let _ = write!(s.acc, "M 380 4 L 380 176 ");
        }
        "dream" => {
            s.ph = 180; s.kicker = "DRIFTING INSTRUMENT"; s.title = "Dream \u{B7} Calm".into(); s.tl = "SCENE MORNING VEILS".into(); s.tr = "PLAYING".into();
            s.labels = ["DRIFT", "SOFTNESS", "TONE COLOR", "MOTION RATE"]; s.values = ["0.30", "0.55", "50%", "0.20"]; s.norms = [0.3, 0.55, 0.5, 0.2];
            let w: Vec<(f32, f32)> = (0..200).map(|i| { let x = i as f32 * 760.0 / 199.0; let t = i as f32 * 0.07; (x, 90.0 - (t.sin() * 0.5 + (t * 2.3).sin() * 0.25) * 70.0) }).collect();
            line(&mut s.trace, &w);
        }
        "vistas" => {
            s.ph = 180; s.kicker = "CINEMATIC SCAPES"; s.title = "Dusk \u{B7} D minor".into(); s.tl = "FOUR LAYERS".into(); s.tr = "CHORD 3 / 4".into();
            s.labels = ["DENSITY", "BRIGHTNESS", "MOTION", "SPACE"]; s.values = ["0.60", "0.45", "0.30", "0.70"]; s.norms = [0.6, 0.45, 0.3, 0.7];
            for (i, lv) in [0.8f32, 0.5, 0.3, 0.65].iter().enumerate() {
                let y = 12.0 + i as f32 * 36.0;
                let _ = write!(s.dim, "M 8 {:.1} L 260 {:.1} ", y + 30.0, y + 30.0);
                rect(&mut s.fill, 8.0, y + 4.0, 252.0 * lv, 26.0);
            }
            let _ = write!(s.dim, "M 300 12 L 300 168 ");
            for k in 0..6 { let x = 740.0 - k as f32 * 70.0; let y = 150.0 - (0.3 + 0.4 * ((k * 3 % 5) as f32 / 5.0)) * 130.0; if k == 0 { dot(&mut s.acc, x, y, 5.0) } else { dot(&mut s.fill, x, y, 3.5) } }
            let _ = write!(s.trace, "M 300 176 L 520 176 ");
        }
        "bebot" => {
            s.pw = 520; s.ph = 300; s.split = true; s.surface = true; s.kicker = "XY SYNTH"; s.title = "Glass Harp".into(); s.tl = "MAJOR \u{B7} PENTATONIC".into(); s.tr = "C3-C5".into();
            s.labels = ["FILTER", "ECHO", "REVERB", "DRIVE"]; s.values = ["0.62", "0.30", "0.45", "0.10"]; s.norms = [0.62, 0.3, 0.45, 0.1]; s.level_text = "PLAYING";
            for i in 0..=24 { let x = i as f32 / 24.0 * 520.0; let _ = write!(if i % 3 != 1 { &mut s.trace } else { &mut s.dim }, "M {x:.1} 0 L {x:.1} 300 "); }
            let (x, y) = (300.0, 110.0);
            dot(&mut s.acc, x, y, 14.0);
            let _ = write!(s.dim, "M 0 {y:.1} L 520 {y:.1} ");
        }
        "pams" => {
            s.ph = 180; s.kicker = "CLOCK & MODULATION"; s.title = "Channel 2 \u{B7} Euclid".into(); s.tl = "120 BPM \u{B7} /2".into(); s.tr = "PITCH".into(); s.level_text = "+0.42";
            s.labels = ["DIVISION", "SWING", "PATTERN", "SHAPE"]; s.values = ["/2", "12%", "5/8", "Tri"]; s.norms = [0.4, 0.12, 0.62, 0.3];
            for ln in 0..3 { let p: Vec<(f32, f32)> = (0..120).map(|i| (i as f32 * 760.0 / 119.0, 90.0 - ((i as f32 * (0.1 + 0.06 * ln as f32) + ln as f32).sin()) * 60.0)).collect(); line(&mut s.dim, &p); }
            let p: Vec<(f32, f32)> = (0..120).map(|i| (i as f32 * 760.0 / 119.0, 90.0 - ((i as f32 * 0.17).sin().signum() * 0.6 + (i as f32 * 0.17).sin() * 0.3) * 70.0)).collect();
            line(&mut s.trace, &p);
            let _ = write!(s.trace, "M 0 90 L 760 90 ");
        }
        "natural_gate" => {
            s.ph = 180; s.kicker = "DUAL LOW-PASS GATE"; s.title = "Ping".into(); s.tl = "CH1 OPEN 62%".into(); s.tr = "CH2 OPEN 35%".into();
            s.labels = ["LEVEL 1", "DECAY 1", "LEVEL 2", "DECAY 2"]; s.values = ["0.62", "0.40", "0.35", "0.55"]; s.norms = [0.62, 0.4, 0.35, 0.55];
            let w = 760.0; let lane_h = 84.0;
            for c in 0..2 {
                let top = 4.0 + c as f32 * (lane_h + 4.0); let base = top + lane_h - 4.0; let x1 = w - 40.0;
                let _ = write!(s.dim, "M 0 {base:.1} L {x1:.1} {base:.1} ");
                let _ = write!(s.fill, "M 0 {base:.1} ");
                for i in 0..60 { let x = i as f32 * x1 / 59.0; let v = (-(i as f32) * 0.06).exp() * (0.8 - 0.3 * c as f32) * (1.0 + 0.2 * (i as f32 * 0.9).sin()); let _ = write!(s.fill, "L {x:.1} {:.1} ", base - v.clamp(0.0, 1.0) * (lane_h - 8.0)); }
                let _ = write!(s.fill, "L {x1:.1} {base:.1} Z ");
                let _ = write!(s.dim, "M {:.1} {top:.1} L {:.1} {base:.1} L {:.1} {base:.1} L {:.1} {top:.1} Z ", w - 30.0, w - 30.0, w - 10.0, w - 10.0);
                let open = if c == 0 { 0.62 } else { 0.35 };
                rect(&mut s.fill, w - 30.0, base - open * (lane_h - 4.0), 20.0, open * (lane_h - 4.0));
            }
            rect(&mut s.acc, w - 30.0, 4.0, 20.0, lane_h - 4.0);
        }
        "mouth_drums" => {
            s.pw = 640; s.ph = 380; s.kicker = "BEATBOX TO DRUMS"; s.title = "Mouth Drums".into(); s.level_text = "";
        }
        "chordsmith" => {
            s.kicker = "CHORD INSTRUMENT \u{B7} SLOT 2/8"; s.title = "Cmaj7".into(); s.tl = "C MAJOR".into(); s.tr = "PLAYS PIANO".into(); s.level = 1.0; s.level_text = "4 NOTES";
            s.labels = ["Style", "Strum", "Tempo", "Octave"]; s.values = ["Block", "35%", "96", "+1"]; s.norms = [0.2, 0.35, 0.4, 0.6];
            let white = |n: i32| !matches!(n.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
            let mut wx = 0; let mut key_x = std::collections::HashMap::new();
            for n in 36..72 { if white(n) { key_x.insert(n, wx as f32 * 36.0); wx += 1; } }
            let lit = [48, 52, 55, 59]; let root = 48;
            let (top, bottom, bb) = (28.0f32, 152.0f32, 104.0f32);
            for n in 36..72 {
                if !white(n) { continue; }
                let x = key_x[&n] + 2.0;
                if lit.contains(&n) { rect(&mut s.fill, x, top, 32.0, bottom - top); }
                if root == n { let _ = write!(s.acc, "M {x:.1} {bottom:.1} L {:.1} {bottom:.1} ", x + 32.0); }
                let _ = write!(s.dim, "M {x:.1} {top:.1} L {x:.1} {bottom:.1} L {:.1} {bottom:.1} L {:.1} {top:.1} Z ", x + 32.0, x + 32.0);
            }
            for n in 36..72 {
                if white(n) { continue; }
                let x = key_x[&(n - 1)] + 26.0;
                if lit.contains(&n) { rect(&mut s.fill, x, top, 20.0, bb - top); }
                let _ = write!(s.trace, "M {x:.1} {top:.1} L {x:.1} {bb:.1} L {:.1} {bb:.1} L {:.1} {top:.1} Z ", x + 20.0, x + 20.0);
            }
        }
        "turing_machine" => {
            s.pw = 520; s.ph = 300; s.split = true; s.kicker = "SHIFT REGISTER"; s.title = "8 steps \u{B7} Half locked".into(); s.tl = "KEEP 62%".into(); s.tr = "PULSE".into(); s.level = 0.55; s.level_text = "CV 0.55";
            s.labels = ["LOCK", "LENGTH", "RANGE", "OFFSET"]; s.values = ["62%", "8", "0.70", "0.20"]; s.norms = [0.62, 0.5, 0.7, 0.2];
            let (w, h) = (520.0f32, 300.0f32);
            let (cx, cy, rad) = ((w - 60.0) / 2.0, h / 2.0, (w - 60.0).min(h) / 2.0 - 18.0);
            let bits = [1, 0, 1, 1, 0, 0, 1, 0, 1, 1, 0, 1, 0, 0, 1, 0];
            for i in 0..16 {
                let a = std::f32::consts::TAU * i as f32 / 16.0 - 1.5708;
                let (x, y) = (cx + rad * a.cos(), cy + rad * a.sin());
                let in_loop = i < 8;
                if bits[i] == 1 { dot(if in_loop { &mut s.fill } else { &mut s.dim }, x, y, if in_loop { 7.0 } else { 4.0 }) } else { dot(if in_loop { &mut s.trace } else { &mut s.dim }, x, y, if in_loop { 5.0 } else { 2.5 }) }
            }
            let a = std::f32::consts::TAU * 3.0 / 16.0 - 1.5708;
            dot(&mut s.acc, cx + (rad + 14.0) * a.cos(), cy + (rad + 14.0) * a.sin(), 3.0);
            dot(&mut s.fill, cx, cy, 10.0);
            let (bx, bh) = (w - 60.0, h - 20.0);
            rect(&mut s.fill, bx, h - 10.0 - 0.55 * bh, 14.0, 0.55 * bh);
            let _ = write!(s.dim, "M {bx:.1} 10 L {bx:.1} {:.1} L {:.1} {:.1} L {:.1} 10 Z ", h - 10.0, bx + 14.0, h - 10.0, bx + 14.0);
        }
        _ => {}
    }
    s
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = args.get(1).expect("usage: flavour_organic_gallery OUTPUT_DIR [app id ...]").clone();
    std::fs::create_dir_all(&dir).unwrap();
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Still(window.clone()))).unwrap();
    let ui = Gallery::new().unwrap();
    ui.show().unwrap();
    let wanted: Vec<String> = args[2..].to_vec();
    let mut ids: Vec<&str> = Vec::new();
    ids.extend(flavour::organic::APPS.iter().copied());
    ids.extend(flavour::kids::APPS.iter().copied());
    for id in ids {
        if !wanted.is_empty() && !wanted.iter().any(|w| w == id) { continue; }
        let Some(def) = flavour::lookup(id) else { continue; };
        let name = flavour::tables().iter().flat_map(|t| t.entries.iter()).find(|e| e.id == id).map(|e| e.name).unwrap_or(id);
        let sm = sample(id);
        ui.set_fl(flavour_to_slint(def));
        ui.set_name(name.into());
        ui.set_trace(sm.trace.clone().into()); ui.set_fill(sm.fill.clone().into()); ui.set_dim(sm.dim.clone().into()); ui.set_acc(sm.acc.clone().into());
        ui.set_pw(sm.pw); ui.set_ph(sm.ph); ui.set_split(sm.split); ui.set_surface(sm.surface);
        ui.set_kicker(sm.kicker.into()); ui.set_ttl(sm.title.clone().into()); ui.set_tag_l(sm.tl.clone().into()); ui.set_tag_r(sm.tr.clone().into());
        ui.set_labels(Rc::new(slint::VecModel::from(sm.labels.iter().map(|s| slint::SharedString::from(*s)).collect::<Vec<_>>())).into());
        ui.set_values(Rc::new(slint::VecModel::from(sm.values.iter().map(|s| slint::SharedString::from(*s)).collect::<Vec<_>>())).into());
        ui.set_norms(Rc::new(slint::VecModel::from(sm.norms.to_vec())).into());
        ui.set_level(sm.level); ui.set_level_text(sm.level_text.into()); ui.set_action(sm.action.into());
        ui.set_modsheet(false);
        for (suffix, w, h, scale) in [("800x480", 800u32, 480u32, 1.0f32), ("1600x960", 1600, 960, 2.0)] {
            window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: scale });
            window.set_size(PhysicalSize::new(w, h));
            save(&window, w, h, &format!("{dir}/{id}-{suffix}.png"));
        }
        ui.set_modsheet(true);
        window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
        window.set_size(PhysicalSize::new(800, 480));
        save(&window, 800, 480, &format!("{dir}/{id}-modsheet.png"));
        ui.set_modsheet(false);
        println!("rendered {id}");
    }
}
