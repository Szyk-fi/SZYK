//! Sketchbook for the tape-and-analog-studio and retro-CRT families: renders each of their 14 apps on the real
//! device chrome with representative state, in seconds. (flavour_gallery.rs is shared; this one is ours so the
//! families never edit the same file.)
//!
//!   cargo run --release --example flavour_tapecrt_gallery -- /tmp/renders [id ...]
//!
//! Writes `<id>-800x480.png`, `<id>-1600x960.png` (the panel at 2x) and, where the app has one, `<id>-alt.png`
//! (its menu or second view).

// The simulator's modules come from the library (`src/lib.rs`); re-exported here so `crate::app::...` paths keep working.
pub use portamax_sim::{flavour};

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{PhysicalSize, PlatformError, Rgb8Pixel, SharedPixelBuffer};
use std::fmt::Write as _;
use std::rc::Rc;

slint::slint! {
    import { DeviceFrame } from "slint_common/device_frame.slint";
    import { TapeStudioBody } from "slint_common/flavour_family_tape_studio.slint";
    import { RetroCrtBody } from "slint_common/flavour_family_retro_crt.slint";
    import { RoveState } from "slint_common/flavour.slint";
    import { Flavour } from "slint_common/flavour.slint";
    export { Flavour }

    export component Gallery inherits DeviceFrame {
        in property <int> which: 0;
        in property <Flavour> fl;
        in property <string> name: "Field";
        in property <bool> alt: false;
        in property <string> kicker;
        in property <string> ttl;
        in property <string> layer;
        in property <string> trace;
        in property <string> fill;
        in property <string> dim;
        in property <string> accent-path;
        in property <string> tag-left;
        in property <string> tag-right;
        in property <string> footer;
        in property <float> level: 0.5;
        in property <string> level-text;
        in property <[string]> dial-labels;
        in property <[string]> dial-values;
        in property <[float]> dial-norms;
        in property <[color]> leds;
        in property <int> led-active: -1;
        in property <[color]> pads;
        in property <int> picture-height: 160;
        in property <int> picture-width: 760;
        in property <bool> tall: false;
        in property <image> screen;
        in property <bool> screen-shown: false;
        in property <string> action;
        flavour: root.fl;
        accent: root.fl.accent;
        screen-bg: root.fl.bg;
        screen-ink: root.fl.ink;
        app-name: root.name;
        breadcrumb: "OFFLINE / SOFTWARE RENDER";
        inline-hint: root.which == 0;
        hint-line: "\u{2191}\u{2193} ROW \u{B7} L1 PAGE \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} SELECT OPEN";
        bar: [{ label: "F1  HOME", active: false }, { label: "F2  --", active: false }, { label: "F3  PLAY", active: false }, { label: "F4  MIXER", active: false }];
        function-enabled: [true, true, true, true];
        in property <float> phase: 0.0;
        property <RoveState> st: {
            kicker: root.kicker, title: root.ttl, layer: root.layer,
            trace-path: root.trace, fill-path: root.fill, dim-path: root.dim, accent-path: root.accent-path, fill-alpha: 0.85,
            leds: root.leds, pads: root.pads, led-active: root.led-active,
            tag-left: root.tag-left, tag-right: root.tag-right,
            dial-labels: root.dial-labels, dial-values: root.dial-values, dial-subs: root.dial-values, dial-norms: root.dial-norms,
            dial-focus: [2, 0, 0, 0], dial-mod: [0, 0, 0, 0], dial-mod-now: [0, 0, 0, 0],
            footer: root.footer, level: root.level, level-text: root.level-text,
            picture-height: root.picture-height, picture-width: root.picture-width, tall: root.tall, split: false,
            screen: root.screen, screen-shown: root.screen-shown, surface: true, hint: root.hint-line, action: root.action,
        };
        if root.which == 0 && root.fl.family == 3 : TapeStudioBody {
            width: root.display-width; height: root.body-height; f: root.fl; s: root.st; phase: root.phase;
        }
        if root.which == 0 && root.fl.family == 4 : RetroCrtBody {
            width: root.display-width; height: root.body-height; f: root.fl; s: root.st; phase: root.phase;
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

fn strs(v: &[&str]) -> slint::ModelRc<slint::SharedString> {
    Rc::new(slint::VecModel::from(v.iter().map(|s| slint::SharedString::from(*s)).collect::<Vec<_>>())).into()
}
fn floats(v: &[f32]) -> slint::ModelRc<f32> {
    Rc::new(slint::VecModel::from(v.to_vec())).into()
}
fn colors(v: &[u32]) -> slint::ModelRc<slint::Color> {
    Rc::new(slint::VecModel::from(v.iter().map(|c| slint::Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, *c as u8)).collect::<Vec<_>>())).into()
}

/// A take's envelope as the shell's graph 33 draws it (mirrored fill, picture 760 x `h`).
fn take_paths(n: usize, h: f32, head: f32) -> (String, String) {
    let mid = h / 2.0;
    let env: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / (n - 1) as f32;
            let a = (t * 22.0).sin().abs() * 0.55 + (t * 7.0).sin().abs() * 0.3 + 0.08;
            (a * (0.4 + 0.6 * (t * 3.1).sin().abs())).clamp(0.0, 1.0)
        })
        .collect();
    let mut fill = format!("M 0 {mid:.1} ");
    for (i, a) in env.iter().enumerate() {
        let _ = write!(fill, "L {:.1} {:.1} ", i as f32 / (n - 1) as f32 * 760.0, mid - a * (mid - 8.0));
    }
    for (i, a) in env.iter().enumerate().rev() {
        let _ = write!(fill, "L {:.1} {:.1} ", i as f32 / (n - 1) as f32 * 760.0, mid + a * (mid - 8.0));
    }
    fill.push_str("Z ");
    let px = head * 760.0;
    (fill, format!("M {px:.1} 4 L {px:.1} {:.1} ", h - 4.0))
}

/// The Ledger pattern grid as the shell's graph 54 draws it.
fn ledger_paths(h: f32) -> (String, String, String) {
    let (w, len, tracks) = (760.0f32, 16.0f32, 8.0f32);
    let (cw, ch) = (w / len, (h - 8.0) / tracks);
    let (mut fill, mut dim, mut accent) = (String::new(), String::new(), String::new());
    for t in 0..8 {
        let y = 4.0 + t as f32 * ch;
        let _ = write!(dim, "M 0 {:.1} L {w:.1} {:.1} ", y + ch, y + ch);
        for row in 0..16 {
            let hit = match t {
                0 => row % 4 == 0,
                1 => row % 8 == 4,
                2 => row % 2 == 0,
                3 => row == 3 || row == 11,
                4 => row % 4 == 2,
                5 => row == 0 || row == 7 || row == 10,
                _ => false,
            };
            if !hit {
                continue;
            }
            let bh = (ch - 4.0) * (0.55 + 0.15 * ((row + t) % 4) as f32);
            let (x, y2) = (row as f32 * cw + 1.0, y + ch - 2.0 - bh);
            let _ = write!(fill, "M {x:.1} {y2:.1} L {:.1} {y2:.1} L {:.1} {:.1} L {x:.1} {:.1} Z ", x + cw - 2.0, x + cw - 2.0, y2 + bh, y2 + bh);
        }
    }
    for b in 0..16 {
        if b % 4 == 0 {
            let x = b as f32 * cw;
            let _ = write!(dim, "M {x:.1} 2 L {x:.1} {:.1} ", h - 2.0);
        }
    }
    let x = 5.0 * cw;
    let _ = write!(accent, "M {x:.1} 2 L {:.1} 2 L {:.1} {:.1} L {x:.1} {:.1} Z ", x + cw, x + cw, h - 2.0, h - 2.0);
    (fill, dim, accent)
}

fn sample(ui: &Gallery, id: &str) {
    ui.set_alt(false);
    ui.set_which(0);
    ui.set_trace(String::new().into());
    ui.set_fill(String::new().into());
    ui.set_dim(String::new().into());
    ui.set_accent_path(String::new().into());
    ui.set_screen_shown(false);
    ui.set_tall(true);
    ui.set_picture_height(160);
    ui.set_picture_width(760);
    ui.set_action("".into());
    ui.set_layer("PADS \u{B7} PLAYER".into());
    ui.set_leds(colors(&[]));
    ui.set_led_active(-1);
    ui.set_pads(colors(&[0x232323; 16]));
    let off = 0x232323u32;
    match id {
        "field" => {
            let (fill, acc) = take_paths(220, 180.0, 0.42);
            ui.set_picture_height(180);
            ui.set_fill(fill.into());
            ui.set_accent_path(acc.into());
            ui.set_kicker("FIELD RECORDER".into());
            ui.set_ttl("Recording".into());
            ui.set_tag_left("31.4 S".into());
            ui.set_tag_right("\u{25CF} REC".into());
            ui.set_dial_labels(strs(&["INPUT GAIN", "OUTPUT", "LOW CUT HZ", "PRE-ROLL SECONDS"]));
            ui.set_dial_values(strs(&["1.00", "0.80", "40", "1.00"]));
            ui.set_dial_norms(floats(&[0.5, 0.8, 0.2, 0.3]));
            ui.set_footer("Recording to library/field-003.wav".into());
            ui.set_level(0.64);
            ui.set_level_text("-17.2 dB".into());
            ui.set_pads(colors(&[0xe0a030, off, off, off, off, off, off, off, off, off, off, off, 0xe0a030, 0xe0a030, off, off]));
        }
        "orca" => {
            let (w, h) = (640u32, 360u32);
            let mut buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(w, h);
            let px = buf.make_mut_slice();
            for p in px.iter_mut() {
                *p = slint::Rgba8Pixel { r: 2, g: 8, b: 4, a: 255 };
            }
            let mut put = |x: u32, y: u32, c: [u8; 3]| {
                if x < w && y < h {
                    px[(y * w + x) as usize] = slint::Rgba8Pixel { r: c[0], g: c[1], b: c[2], a: 255 };
                }
            };
            for gy in 0..(h / 14) {
                for gx in 0..(w / 10) {
                    put(gx * 10 + 4, gy * 14 + 7, [20, 70, 36]);
                }
            }
            let word = |put: &mut dyn FnMut(u32, u32, [u8; 3]), gx: u32, gy: u32, s: &str, c: [u8; 3]| {
                for (i, ch) in s.bytes().enumerate() {
                    for dy in 0..9u32 {
                        for dx in 0..6u32 {
                            let on = ((ch as u32 * 31 + dx * 7 + dy * 13) % 5) < 2 || dx == 0 && ch != b' ' && dy % 2 == 0;
                            if on && ch != b' ' {
                                put((gx + i as u32) * 10 + dx + 1, gy * 14 + dy + 2, c);
                            }
                        }
                    }
                }
            };
            word(&mut put, 3, 4, "D8F2", [90, 255, 140]);
            word(&mut put, 3, 6, "C5E4A", [90, 255, 140]);
            word(&mut put, 9, 9, "#######", [50, 170, 90]);
            word(&mut put, 9, 10, "#  X  #", [50, 170, 90]);
            word(&mut put, 9, 11, "#######", [50, 170, 90]);
            word(&mut put, 14, 14, "T24K", [255, 160, 40]);
            word(&mut put, 30, 3, "IEIEIEIEIE", [90, 255, 140]);
            word(&mut put, 30, 18, "E.S.A.S.H", [90, 255, 140]);
            for y in 0..14 {
                for x in 0..10 {
                    put(2 * 10 + x, 4 * 14 + y, [255, 150, 30]);
                }
            }
            ui.set_screen(slint::Image::from_rgba8(buf));
            ui.set_screen_shown(true);
            ui.set_kicker("LIVECODING SEQUENCER".into());
            ui.set_ttl("Orca".into());
            ui.set_tag_left("TICK 8".into());
            ui.set_tag_right("RUNNING".into());
            ui.set_dial_labels(strs(&["BPM", "RELEASE", "VOICE", "OCTAVE"]));
            ui.set_dial_values(strs(&["120", "0.40", "SAW", "3"]));
            ui.set_dial_norms(floats(&[0.31, 0.4, 0.66, 0.5]));
            ui.set_footer("Orca: 128 bpm".into());
            ui.set_picture_height(380);
        }
        "ledger" => {
            let (fill, dim, acc) = ledger_paths(260.0);
            ui.set_picture_height(260);
            ui.set_fill(fill.into());
            ui.set_dim(dim.into());
            ui.set_accent_path(acc.into());
            ui.set_kicker("TRACKER".into());
            ui.set_ttl("Pattern 01 \u{B7} 16 rows".into());
            ui.set_tag_left("TRACK 1 \u{B7} BASS DRUM".into());
            ui.set_tag_right("120 BPM \u{B7} PLAYING".into());
            ui.set_dial_labels(strs(&["ATTACK/PUNCH", "DECAY", "TRACK", "ENGINE"]));
            ui.set_dial_values(strs(&["58%", "50%", "1 \u{B7} Bass Drum", "Bass Drum"]));
            ui.set_dial_norms(floats(&[0.58, 0.5, 0.0, 0.2]));
            ui.set_footer("P01 row 05/16".into());
            ui.set_leds(colors(&[0xDADADA, 0xDADADA, 0x555555, 0xDADADA, 0xDADADA, 0xDADADA, 0xDADADA, 0xDADADA]));
            ui.set_led_active(0);
            ui.set_pads(colors(&[0xe0e0c0, off, off, off, off, off, 0xe0e0c0, off, off, off, off, off, off, off, off, off]));
        }
        "looper" => {
            let (fill, acc) = take_paths(160, 70.0, 0.37);
            ui.set_picture_height(70);
            ui.set_fill(fill.into());
            ui.set_accent_path(acc.into());
            ui.set_kicker("INPUT  Audio input".into());
            ui.set_ttl("OVERDUB".into());
            ui.set_tag_left("4.00 s   8 beats".into());
            ui.set_tag_right("sync Beat  /  HALF".into());
            ui.set_dial_labels(strs(&["Level", "Feedback", "Thru", "Mix"]));
            ui.set_dial_values(strs(&["100%", "70%", "100%", "100%"]));
            ui.set_dial_norms(floats(&[1.0, 0.7, 1.0, 0.8]));
            ui.set_footer("BUTTON: REC / OVERDUB / PLAY".into());
            ui.set_level(0.55);
            ui.set_leds(colors(&[0x7BD88A, 0x7BD88A, 0x7BD88A, 0x2a2a2a, 0x2a2a2a, 0x2a2a2a, 0x2a2a2a, 0x2a2a2a]));
            ui.set_led_active(2);
            ui.set_phase(0.12);
        }
        _ => {}
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = args.get(1).expect("usage: flavour_tapecrt_gallery OUTPUT_DIR [id ...]").clone();
    std::fs::create_dir_all(&dir).unwrap();
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Still(window.clone()))).unwrap();
    let ui = Gallery::new().unwrap();
    ui.show().unwrap();
    let wanted: Vec<String> = args[2..].to_vec();
    let mine = [flavour::tape_studio::TABLE.entries, flavour::retro_crt::TABLE.entries];
    for entries in mine {
        for e in entries {
            if !wanted.is_empty() && !wanted.iter().any(|w| w == e.name || w == e.id) {
                continue;
            }
            ui.set_fl(flavour_to_slint(e.def));
            ui.set_name(e.name.into());
            sample(&ui, e.id);
            for (suffix, w, h, scale) in [("800x480", 800u32, 480u32, 1.0f32), ("1600x960", 1600, 960, 2.0)] {
                window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: scale });
                window.set_size(PhysicalSize::new(w, h));
                save(&window, w, h, &format!("{dir}/{}-{suffix}.png", e.id));
            }
            println!("rendered {}", e.name);
        }
    }
}
