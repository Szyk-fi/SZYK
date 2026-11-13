//! Renders every flavoured look on the real device chrome with representative data, no audio, in seconds.
//! The fast loop for designing a family (the full shell is slint_home_live; this is its sketchbook).
//!
//!   cargo run --release --example flavour_gallery -- /tmp/flavour-renders [app-name ...]
//!
//! Writes `<name>-800x480.png` (the panel at 1x) and `<name>-1600x960.png` (the same panel at 2x scale).
//! With no names, renders every app that has a registry entry.

// The simulator's modules come from the library (`src/lib.rs`); re-exported here so `crate::app::...` paths keep working.
pub use portamax_sim::{flavour};

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{PhysicalSize, PlatformError, Rgb8Pixel, SharedPixelBuffer};
use std::rc::Rc;

slint::slint! {
    import { DeviceFrame } from "slint_common/device_frame.slint";
    import { FlavourScreen } from "slint_common/flavour_screen.slint";
    import { NiMixerBoard } from "slint_common/flavour_family_pro_tool.slint";
    import { FlavourListPanel } from "slint_common/flavour_pro_tool_list.slint";
    import { FlavourChopPanel } from "slint_common/flavour_sampler_chop.slint";
    import { Flavour } from "slint_common/flavour.slint";
    export { Flavour }

    export component Gallery inherits DeviceFrame {
        in property <int> which: 0;
        in property <Flavour> fl;
        in property <string> trace;
        in property <string> fill;
        in property <string> name: "Plaits";
        in property <string> kicker: "MACRO OSCILLATOR \u{B7} BANK 2";
        in property <string> engine: "Virtual Analog";
        in property <int> pick: 0;
        in property <bool> modsheet: false;
        in property <[float]> chopwave;
        in property <[string]> lnames;
        in property <[string]> lvalues;
        in property <[float]> llevels;
        in property <[int]> lkinds;
        in property <[int]> lcounts;
        in property <[bool]> lgroups;
        flavour: root.fl;
        accent: root.fl.accent;
        screen-bg: root.fl.bg;
        screen-ink: root.fl.ink;
        app-name: root.name;
        breadcrumb: "OFFLINE / SOFTWARE RENDER";
        inline-hint: root.which == 0;
        hint-line: "TURN WITH \u{25C4}\u{25BA}  \u{B7}  L1 + STICK SETS DIAL  \u{B7}  R1 MENU";
        bar: [{ label: "F1  HOME", active: false }, { label: "F2  MIDI ARM", active: false }, { label: "F3  ARP", active: false }, { label: "F4  MIXER", active: false }];
        function-enabled: [true, true, true, true];
        if root.which == 0 : FlavourScreen {
            width: root.display-width; height: root.body-height;
            flavour: root.fl;
            kicker: root.kicker; title: root.engine; layer: "NOTES";
            trace-path: root.trace; fill-path: root.fill; dim-path: ""; accent-path: "";
            leds: [rgb(46, 230, 107), rgb(46, 230, 107), rgb(46, 230, 107), rgb(46, 230, 107), rgb(46, 230, 107), rgb(46, 230, 107), rgb(46, 230, 107), rgb(46, 230, 107)]; led-active: 2;
            pads: [#232323, #ffa21f, #232323, #232323, #232323, #232323, #ffa21f, #232323, #232323, #232323, #232323, #232323, #232323, #232323, #232323, #232323];
            tag-left: "ENGINE 3 / 24"; tag-right: "SCOPE";
            dial-labels: ["HARMONICS", "TIMBRE", "MORPH", "DECAY"];
            dial-values: ["0.50", "0.31", "0.72", "0.44"];
            dial-subs: ["", "", "", ""];
            dial-norms: [0.5, 0.31, 0.72, 0.44];
            dial-focus: root.pick == 0 ? [2, 0, 0, 0] : root.pick == 1 ? [0, 2, 0, 0] : [0, 0, 2, 0];
            dial-mod: [0, 0.25, 0, 0]; dial-mod-now: [0, 0.4, 0, 0];
            footer: "PITCH A3"; level: 0.62; level-text: "-8.2 dB";
            hint: root.hint-line; action: "";
            mod-open: root.modsheet; mod-title: "Timbre"; mod-note: "Hold a dial to move it with something."; mod-rows: ["Source", "Depth"]; mod-values: ["Sine LFO", "25%"];
        }
        if root.which == 2 : FlavourChopPanel {
            width: root.display-width; height: root.body-height;
            f: root.fl; ink: root.fl.ink; accent: root.fl.accent; paper: root.fl.well;
            view: 4; pad: 2; bank: 0; banks: 2; count: 8; filename: "amen_break_174.wav"; status: "Slice 3 of 8 \u{B7} tap the waveform to move a flag";
            names: ["kick", "snare", "hat", "ghost", "crash", "ride", "tom", "rim", "", "", "", "", "", "", "", ""];
            loaded: [true, true, true, true, true, true, true, true, false, false, false, false, false, false, false, false];
            heads: [-1, -1, 0.4, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1];
            wave: root.chopwave; markers: [0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875]; seconds: 2.4;
            rows: ["a", "b"]; values: ["1", "2"]; selected: 0; library-files: []; library-ids: []; library-selected: 0; erase: ""; backing-name: "";
            bpm: 120; queued-pad: -1;
        }
        if root.which == 3 : FlavourListPanel {
            width: root.display-width; height: root.body-height;
            f: root.fl; app: root.name; row-names: root.lnames; row-values: root.lvalues; row-levels: root.llevels; row-kinds: root.lkinds; row-counts: root.lcounts; row-is-group: root.lgroups;
            selected-row: root.pick; total: root.lnames.length; top: 0; window-rows: root.lnames.length;
        }
        if root.which == 1 : NiMixerBoard {
            width: root.display-width; height: root.body-height;
            f: root.fl;
            names: ["Plaits", "Dexed", "Pulsar", "Chop", "Voltage", "Clouds", "Looper", "June-60"];
            faders: [0.667, 0.58, 0.72, 0.45, 0.667, 0.3, 0.5, 0.667];
            lives: [0.72, 0.4, 0.9, 0.15, 0.0, 0.55, 0.3, 0.82];
            dbs: ["-1.2 dB", "-4.0 dB", "0.0 dB", "-8.5 dB", "-inf", "-9.9 dB", "-6.0 dB", "-1.2 dB"];
            muted: [false, false, false, false, true, false, false, false];
            solo: [false, false, false, false, false, true, false, false];
            armed: [false, false, true, false, false, false, false, false];
            selected: root.pick; master: 0.62; master-db: "-2.0 dB";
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

/// Row data for the apps whose screen is the wide parameter list (the same shapes the apps send at run time).
#[allow(clippy::type_complexity)]
fn list_scene(id: &str) -> Option<(Vec<&'static str>, Vec<&'static str>, Vec<f32>, Vec<i32>, Vec<i32>)> {
    Some(match id {
        "adsr" => (vec!["Attack", "Decay", "Sustain", "Release"], vec!["12 ms", "198 ms", "70%", "289 ms"], vec![0.2, 0.45, 0.7, 0.5], vec![1, 1, 1, 1], vec![0, 0, 0, 0]),
        "chance" => (vec!["Probability 1", "Mode 1", "Probability 2", "Mode 2"], vec!["70% to A", "Direct", "30% to A", "Gated"], vec![0.7, -1.0, 0.3, -1.0], vec![1, 0, 1, 0], vec![0, 0, 0, 0]),
        "scale_snap" => (vec!["Scale", "Root", "Transpose", "Mode", "Output"], vec!["Dorian", "D", "+0 st", "Track", "C4"], vec![0.2, 0.18, 0.5, 0.0, -1.0], vec![3, 3, 1, 3, 0], vec![16, 12, 0, 2, 0]),
        "pads" => (vec!["Plays", "Pad notes", "Scale", "Root", "Octave"], vec!["Follows screen", "scale", "Minor pentatonic", "A", "+0"], vec![-1.0; 5], vec![0; 5], vec![0; 5]),
        "samples" => (vec!["Samples/", "kick_808.wav", "amen_174.wav", "vox_oneshot.wav"], vec!["FOLDER", "0:01  mono", "0:06  stereo", "0:02  mono"], vec![-1.0; 4], vec![0; 4], vec![0; 4]),
        _ => return None,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = args.get(1).expect("usage: flavour_gallery OUTPUT_DIR [app name ...]").clone();
    std::fs::create_dir_all(&dir).unwrap();
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Still(window.clone()))).unwrap();
    let ui = Gallery::new().unwrap();
    ui.show().unwrap();
    let wanted: Vec<String> = args[2..].to_vec();
    let mut trace = String::from("M 0 80");
    let mut fill = String::from("M 0 80");
    for i in 0..=240 {
        let x = i as f32 * 760.0 / 240.0;
        let t = i as f32 / 240.0 * std::f32::consts::TAU * 3.0;
        let y = 80.0 - ((t).sin() * 0.55 + (t * 3.0).sin() * 0.25 + (t * 5.0).sin() * 0.1) * 62.0;
        trace.push_str(&format!(" L {x:.1} {y:.1}"));
        fill.push_str(&format!(" L {x:.1} {y:.1}"));
    }
    fill.push_str(" L 760 80 Z");
    let cw: Vec<f32> = (0..240).map(|i| { let t = i as f32 / 240.0; let hit = (t * 8.0).fract(); (0.12 + 0.85 * (-hit * 5.0).exp() * (0.6 + 0.4 * (t * 37.0).sin().abs())).min(1.0) }).collect();
    ui.set_chopwave(std::rc::Rc::new(slint::VecModel::from(cw)).into());
    ui.set_trace(trace.into());
    ui.set_fill(String::new().into());
    let _ = fill;
    for table in flavour::tables() {
        for e in table.entries {
            if !wanted.is_empty() && !wanted.iter().any(|w| w == e.name || w == e.id) {
                continue;
            }
            ui.set_fl(flavour_to_slint(e.def));
            ui.set_name(e.name.into());
            let list = list_scene(e.id);
            if let Some((n, v, l, k, c)) = &list {
                use slint::{ModelRc, VecModel};
                let ss = |a: &[&str]| -> ModelRc<slint::SharedString> { ModelRc::new(VecModel::from(a.iter().map(|x| slint::SharedString::from(*x)).collect::<Vec<_>>())) };
                ui.set_lnames(ss(n)); ui.set_lvalues(ss(v));
                ui.set_llevels(ModelRc::new(VecModel::from(l.clone()))); ui.set_lkinds(ModelRc::new(VecModel::from(k.clone()))); ui.set_lcounts(ModelRc::new(VecModel::from(c.clone())));
                ui.set_lgroups(ModelRc::new(VecModel::from(vec![false; n.len()])));
            }
            ui.set_which(if e.id == "mixer" { 1 } else if e.id == "chop" { 2 } else if list.is_some() { 3 } else { 0 });
            if e.id == "plaits" {
                ui.set_kicker("MACRO OSCILLATOR \u{B7} BANK 2".into());
                ui.set_engine("Virtual Analog".into());
            }
            match e.id {
                "soundfont" => { ui.set_kicker("SOUNDFONT PLAYER".into()); ui.set_engine("Grand Piano".into()); }
                "scope" => { ui.set_kicker("SIGNAL SCOPE".into()); ui.set_engine("Waveform".into()); }
                "vector_filter" => { ui.set_kicker("VECTOR FILTER".into()); ui.set_engine("Low pass".into()); }
                "atlas" => { ui.set_kicker("TEXTURE \u{B7} PLAY".into()); ui.set_engine("Evolving Glass".into()); }
                "arp" => { ui.set_kicker("ARPEGGIATOR".into()); ui.set_engine("Up 1/16".into()); }
                "cv_tools" => { ui.set_kicker("CV SOURCE".into()); ui.set_engine("Lane 1 \u{B7} Ramp Up".into()); }
                "oc" => { ui.set_kicker("ORNAMENTS & CRIMES".into()); ui.set_engine("CopierMaschine".into()); }
                "sorter" => { ui.set_kicker("SAMPLE SORTER".into()); ui.set_engine("Sorter".into()); }
                "sample_hunter" => { ui.set_kicker("SAMPLE HUNTER".into()); ui.set_engine("Take 3".into()); }
                _ => {}
            }
            for (suffix, w, h, scale) in [("800x480", 800u32, 480u32, 1.0f32), ("1600x960", 1600, 960, 2.0)] {
                window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: scale });
                window.set_size(PhysicalSize::new(w, h));
                save(&window, w, h, &format!("{dir}/{}-{suffix}.png", e.id));
            }
            ui.set_modsheet(true);
            window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
            window.set_size(PhysicalSize::new(800, 480));
            save(&window, 800, 480, &format!("{dir}/{}-modsheet.png", e.id));
            ui.set_modsheet(false);
            println!("rendered {}", e.name);
        }
    }
}
