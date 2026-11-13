//! The sketchbook for modular part B (Kinks, Links, Blades, Blinds, Ears, Frames, Yarns, Shelves, Ripples, Beads, Umbra):
//! every module on the real device chrome with a representative screen state, no audio, in seconds. The pictures are
//! built by the same geometry functions the apps and the shell use (src/flavour/modular_b_geom.rs).
//!
//!   cargo run --release --example flavour_gallery_modular_b -- /tmp/renders [app id or name ...]
//!
//! Writes `<id>-800x480.png`, `<id>-1600x960.png`, `<id>-focus-800x480.png` (another dial focused) and
//! `<id>-modsheet.png`.

// The simulator's modules come from the library (`src/lib.rs`); re-exported here so `crate::app::...` paths keep working.
pub use portamax_sim::{flavour};

use flavour::modular_b_geom as geom;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{Color, ModelRc, PhysicalSize, PlatformError, Rgb8Pixel, SharedPixelBuffer, SharedString, VecModel};
use std::rc::Rc;

slint::slint! {
    import { DeviceFrame } from "slint_common/device_frame.slint";
    import { ModularBBody } from "slint_common/flavour_family_modular_b.slint";
    import { FlavourModSheet } from "slint_common/flavour_kit.slint";
    import { Flavour, RoveState } from "slint_common/flavour.slint";
    export { Flavour }

    export component Gallery inherits DeviceFrame {
        in property <Flavour> fl;
        in property <string> name: "Plaits";
        in property <string> kicker;
        in property <string> ttl;
        in property <string> trace;
        in property <string> fill;
        in property <string> dimp;
        in property <string> accentp;
        in property <[color]> ledv;
        in property <int> ledact: -1;
        in property <[string]> dlabels;
        in property <[string]> dvals;
        in property <[string]> dsubs;
        in property <[float]> dnorms;
        in property <[int]> dfocus;
        in property <string> tagl;
        in property <string> tagr;
        in property <string> foot;
        in property <float> lvl: 0.6;
        in property <string> lvltext: "-8.0 dB";
        in property <bool> modsheet: false;
        flavour: root.fl;
        accent: root.fl.accent;
        screen-bg: root.fl.bg;
        screen-ink: root.fl.ink;
        app-name: root.name;
        breadcrumb: "OFFLINE / SOFTWARE RENDER";
        inline-hint: true;
        hint-line: "PAD PICKS A DIAL \u{B7} WIGGLE STICK OR HAND TO BIND \u{B7} \u{25C4}\u{25BA} TURN \u{B7} R1 MENU";
        bar: [{ label: "F1  HOME", active: false }, { label: "F2  MIDI ARM", active: false }, { label: "F3  ARP", active: false }, { label: "F4  MIXER", active: false }];
        function-enabled: [true, true, true, true];
        property <RoveState> st: {
            kicker: root.kicker, title: root.ttl, layer: "CONTROLS",
            trace-path: root.trace, fill-path: root.fill, dim-path: root.dimp, accent-path: root.accentp, fill-alpha: 0.85,
            leds: root.ledv, pads: [#232323, #ffa21f, #232323, #232323, #232323, #232323, #ffa21f, #232323, #232323, #232323, #232323, #232323, #232323, #232323, #232323, #232323], led-active: root.ledact,
            tag-left: root.tagl, tag-right: root.tagr,
            dial-labels: root.dlabels, dial-values: root.dvals, dial-subs: root.dsubs, dial-norms: root.dnorms,
            dial-focus: root.dfocus, dial-mod: [0, 0.2, 0, 0], dial-mod-now: [0, 0.35, 0, 0],
            footer: root.foot, level: root.lvl, level-text: root.lvltext,
            picture-height: 160, picture-width: 760, tall: false, split: false, screen-shown: false, surface: false, hint: root.hint-line, action: "",
        };
        ModularBBody {
            width: root.display-width; height: root.body-height;
            f: root.fl; s: root.st; phase: 0;
        }
        if root.modsheet : FlavourModSheet {
            width: root.display-width; height: root.body-height; f: root.fl;
            mod-title: "Gain"; mod-note: "Hold a dial to move it with something."; mod-rows: ["Source", "Depth"]; mod-values: ["Sine LFO", "25%"]; mod-sel: 0; mod-next-label: "";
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

/// What one module's screen shows in a still.
struct Sc {
    kicker: &'static str,
    title: &'static str,
    kind: u8,
    tags: (&'static str, &'static str),
    foot: &'static str,
    dials: Vec<(&'static str, &'static str, &'static str, f32)>,
    leds: Vec<u32>,
    led_active: i32,
    level: f32,
    level_text: &'static str,
    trace: Vec<f32>,
}

fn wave(n: usize, f: impl Fn(f32) -> f32) -> Vec<f32> {
    (0..n).map(|i| f(i as f32 / (n - 1) as f32)).collect()
}

fn scene(id: &str) -> Sc {
    let tau = std::f32::consts::TAU;
    match id {
        "kinks" => Sc {
            kicker: "UTILITIES", title: "Kinks", kind: geom::K_SHAPES, tags: ("OUTPUT", "SCOPE"), foot: "hearing Inverted",
            dials: vec![("MONITOR", "Inverted", "", 0.0), ("MONITOR", "Inverted", "", 0.0)],
            leds: [0.62, 0.31, 0.55, 0.74, 0.40, 0.22, 0.48].iter().map(|v| geom::pack(*v, 0.0, 0.0)).collect(), led_active: 0,
            level: 0.62, level_text: "-5.1 dB",
            trace: wave(240, |t| -((t * tau * 3.0).sin() * 0.7 + (t * tau * 7.0).sin() * 0.2)),
        },
        "links" => Sc {
            kicker: "BUFFERED MULTIPLE", title: "Links", kind: 0, tags: ("OUTPUT", "SCOPE"), foot: "hearing Mix",
            dials: vec![("MONITOR", "Mix", "", 1.0), ("MONITOR", "Mix", "", 1.0)],
            leds: [0.74, 0.74, 0.74, 0.52, 0.52, 0.46].iter().map(|v| geom::pack(*v, 0.0, 0.0)).collect(), led_active: 5,
            level: 0.55, level_text: "-6.8 dB", trace: wave(240, |t| (t * tau * 4.0).sin() * 0.5),
        },
        "blades" => Sc {
            kicker: "DUAL FILTER", title: "Blades", kind: geom::K_DUAL, tags: ("OUTPUT", "SCOPE"), foot: "hearing Out 1",
            dials: vec![("FREQUENCY 1", "379", "Hz", 0.45), ("FREQUENCY 2", "1.84", "kHz", 0.62), ("RESONANCE 1", "55%", "", 0.55), ("RESONANCE 2", "40%", "", 0.4)],
            leds: Vec::new(), led_active: 0, level: 0.6, level_text: "-7.0 dB", trace: wave(240, |t| (t * tau * 5.0).sin() * 0.4),
        },
        "blinds" => Sc {
            kicker: "QUAD POLARIZER", title: "Blinds", kind: 0, tags: ("OUTPUT", "SCOPE"), foot: "hearing Out 4",
            dials: vec![("GAIN 1", "+82%", "", 0.91), ("GAIN 2", "+10%", "", 0.55), ("GAIN 3", "-36%", "", 0.32), ("GAIN 4", "-90%", "", 0.05)],
            leds: vec![geom::pack(0.8, 0.91, 0.0), geom::pack(0.15, 0.55, 0.0), geom::pack(0.35, 0.32, 0.0), geom::pack(0.7, 0.05, 0.0)], led_active: 3,
            level: 0.5, level_text: "-9.0 dB", trace: wave(240, |t| (t * tau * 2.0).sin() * 0.3),
        },
        "ears" => Sc {
            kicker: "CONTACT MIC", title: "Ears", kind: geom::K_EAR, tags: ("OUTPUT", "SCOPE"), foot: "hearing Audio",
            dials: vec![("GAIN", "+20", "dB", 0.5), ("FOLLOWER", "Medium", "", 0.5), ("GATE SENSITIVITY", "Medium", "", 0.5), ("MONITOR", "Audio", "", 0.0)],
            leds: vec![geom::pack(0.7, 0.55, 1.0)], led_active: 0, level: 0.7, level_text: "-4.0 dB",
            trace: wave(240, |t| (t * tau * 14.0).sin() * (0.25 + 0.7 * (t * tau * 2.0).sin().abs().powf(2.0))),
        },
        "frames" => {
            let mut leds = vec![geom::pack(0.8, 0.45, 0.95), geom::pack(0.2, 0.37, 0.0)];
            for t in [0u32, 7000, 16000, 26000, 37000, 50000, 65535] {
                leds.push(geom::pack16(t, if t == 26000 { 1.0 } else { 0.0 }));
            }
            Sc {
                kicker: "KEYFRAMER", title: "7 keyframes", kind: 0, tags: ("CH 1 \u{B7} CH 2", "CH 3 \u{B7} CH 4"), foot: "keyframer \u{B7} 7 keyframes",
                dials: vec![("FRAME", "37%", "", 0.37), ("MODULATION", "+100%", "", 1.0), ("GAIN 1", "80%", "", 0.8), ("GAIN 2", "45%", "", 0.45)],
                leds, led_active: 3, level: 0.5, level_text: "-8.0 dB", trace: Vec::new(),
            }
        }
        "yarns" => Sc {
            kicker: "MIDI INTERFACE", title: "4M", kind: 0, tags: ("OUTPUT", "SCOPE"), foot: "4M \u{B7} running",
            dials: vec![("PLAY CHANNEL", "1", "", 0.0), ("PLAY CHANNEL", "1", "", 0.0)],
            leds: vec![geom::pack(0.45, 1.0, 0.0), geom::pack(0.62, 1.0, 0.0), geom::pack(0.30, 0.0, 0.0), geom::pack(0.74, 1.0, 0.0)], led_active: -1,
            level: 0.4, level_text: "-12.0 dB", trace: wave(240, |t| (t * tau * 6.0).sin() * 0.3),
        },
        "shelves" => Sc {
            kicker: "EQUALIZER", title: "Shelves", kind: geom::K_EQ, tags: ("OUTPUT", "SCOPE"), foot: "hearing Out",
            dials: vec![("LOW FREQ", "112", "Hz", 0.2), ("LOW GAIN", "+7.0", "dB", 0.73), ("P1 FREQ", "448", "Hz", 0.42), ("P1 GAIN", "-9.0", "dB", 0.2)],
            leds: Vec::new(), led_active: 0, level: 0.6, level_text: "-7.5 dB", trace: wave(240, |t| (t * tau * 5.0).sin() * 0.4),
        },
        "ripples" => Sc {
            kicker: "FOUR-POLE FILTER", title: "Ripples", kind: geom::K_RIPPLE, tags: ("OUTPUT", "SCOPE"), foot: "hearing LP4",
            dials: vec![("FREQUENCY", "1.12", "kHz", 0.55), ("RESONANCE", "72%", "", 0.72), ("FM AMOUNT", "+0%", "", 0.5), ("GAIN", "50%", "", 0.5)],
            leds: vec![geom::pack(0.3, 0.0, 0.0), geom::pack(0.2, 0.0, 0.0), geom::pack(0.5, 0.0, 0.0), geom::pack(0.8, 0.0, 0.0)], led_active: 3,
            level: 0.62, level_text: "-6.0 dB", trace: wave(240, |t| (t * tau * 3.0).sin() * 0.6),
        },
        "beads" => Sc {
            kicker: "TEXTURE SYNTHESIZER", title: "Switching", kind: geom::K_BEADS, tags: ("34 GRAINS", "LIVE"), foot: "Digital \u{B7} 4.0 S",
            dials: vec![("TIME", "0.5", "s back", 0.35), ("SIZE", "105", "ms", 0.4), ("DENSITY", "6.1", "Hz", 0.5), ("PITCH", "+0", "st", 0.5)],
            leds: vec![0x7A3B3B, 0xB08A3A, 0x2F8F7A, 0xD9D2F0], led_active: 3, level: 0.5, level_text: "-9.0 dB", trace: Vec::new(),
        },
        _ => Sc {
            kicker: "DELAY \u{B7} EFFECT", title: "Dual Delay", kind: geom::K_POLAR, tags: ("OUTPUT", "SCOPE"), foot: "1 Dual Delay",
            dials: vec![("FEEDBACK", "50%", "", 0.5), ("TIME LEFT", "750", "ms", 0.5), ("TIME RIGHT", "750", "ms", 0.5), ("DRY/WET", "50%", "", 0.5)],
            leds: Vec::new(), led_active: 0, level: 0.6, level_text: "-7.0 dB", trace: Vec::new(),
        },
    }
}

fn strings(v: impl IntoIterator<Item = &'static str>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(v.into_iter().map(SharedString::from).collect::<Vec<_>>()))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = args.get(1).expect("usage: flavour_gallery_modular_b OUTPUT_DIR [app id or name ...]").clone();
    std::fs::create_dir_all(&dir).unwrap();
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Still(window.clone()))).unwrap();
    let ui = Gallery::new().unwrap();
    ui.show().unwrap();
    let wanted: Vec<String> = args[2..].to_vec();
    for (id, _) in flavour::modular_b::IDS {
        let e = flavour::tables().iter().flat_map(|t| t.entries.iter()).find(|e| e.id == id).unwrap();
        if !wanted.is_empty() && !wanted.iter().any(|w| w == e.name || w == e.id) {
            continue;
        }
        let sc = scene(id);
        ui.set_fl(flavour_to_slint(e.def));
        ui.set_name(e.name.into());
        ui.set_kicker(sc.kicker.into());
        ui.set_ttl(sc.title.into());
        let sample = if id == "beads" || id == "black_hole" || id == "kinks" || id == "ears" {
            let mut s = geom::sample(sc.kind);
            if !sc.trace.is_empty() {
                s.trace = sc.trace.clone();
            }
            s
        } else {
            geom::sample(sc.kind)
        };
        let p = geom::paths(sc.kind, &sample.geo()).unwrap_or_default();
        ui.set_trace(p.stroke.into());
        ui.set_fill(p.fill.into());
        ui.set_dimp(p.dim.into());
        ui.set_accentp(p.accent.into());
        ui.set_ledv(ModelRc::new(VecModel::from(sc.leds.iter().map(|c| Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, *c as u8)).collect::<Vec<_>>())));
        ui.set_ledact(sc.led_active);
        ui.set_dlabels(strings(sc.dials.iter().map(|d| d.0)));
        ui.set_dvals(strings(sc.dials.iter().map(|d| d.1)));
        ui.set_dsubs(strings(sc.dials.iter().map(|d| d.2)));
        ui.set_dnorms(ModelRc::new(VecModel::from(sc.dials.iter().map(|d| d.3).collect::<Vec<_>>())));
        ui.set_tagl(sc.tags.0.into());
        ui.set_tagr(sc.tags.1.into());
        ui.set_foot(sc.foot.into());
        ui.set_lvl(sc.level);
        ui.set_lvltext(sc.level_text.into());
        let focus = |i: usize| ModelRc::new(VecModel::from((0..sc.dials.len()).map(|k| if k == i { 2 } else { 0 }).collect::<Vec<i32>>()));
        ui.set_dfocus(focus(0));
        for (suffix, w, h, scale) in [("800x480", 800u32, 480u32, 1.0f32), ("1600x960", 1600, 960, 2.0)] {
            window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: scale });
            window.set_size(PhysicalSize::new(w, h));
            save(&window, w, h, &format!("{dir}/{id}-{suffix}.png"));
        }
        ui.set_dfocus(focus(sc.dials.len().min(3)));
        window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
        window.set_size(PhysicalSize::new(800, 480));
        save(&window, 800, 480, &format!("{dir}/{id}-focus-800x480.png"));
        ui.set_modsheet(true);
        save(&window, 800, 480, &format!("{dir}/{id}-modsheet.png"));
        ui.set_modsheet(false);
        println!("rendered {}", e.name);
    }
}
