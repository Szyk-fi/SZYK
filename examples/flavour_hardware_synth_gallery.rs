//! Sketchbook for the hardware-synth and games families: renders each app's own body on the real device chrome
//! with that app's own kind of data (an operator-level picture for Dexed, a keybed for Rev2 ...), no audio.
//!
//!   cargo run --release --example flavour_hardware_synth_gallery -- /tmp/hw-renders [app id ...]
//!
//! Writes `<id>-800x480.png`, `<id>-1600x960.png` and `<id>-modsheet.png`.

// The simulator's modules come from the library (`src/lib.rs`); re-exported here so `crate::app::...` paths keep working.
pub use portamax_sim::{flavour};

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{Color, ModelRc, PhysicalSize, PlatformError, Rgb8Pixel, SharedPixelBuffer, SharedString, VecModel};
use std::fmt::Write as _;
use std::rc::Rc;

slint::slint! {
    import { DeviceFrame } from "slint_common/device_frame.slint";
    import { FlavourModSheet } from "slint_common/flavour_kit.slint";
    import { Flavour, RoveState } from "slint_common/flavour.slint";
    import { HardwareSynthBody } from "slint_common/flavour_family_hardware_synth.slint";
    import { HwCellsPanel } from "slint_common/flavour_hardware_synth_cells.slint";
    import { GamesMenuPanel } from "slint_common/flavour_games_menu.slint";
    import { DawCell, DawPaint } from "slint_common/studio_daw.slint";
    export { Flavour, RoveState, DawCell, DawPaint }

    export component Gallery inherits DeviceFrame {
        in property <Flavour> fl;
        in property <RoveState> st;
        in property <string> name: "Plaits";
        in property <bool> modsheet: false;
        flavour: root.fl;
        accent: root.fl.accent;
        screen-bg: root.fl.bg;
        screen-ink: root.fl.ink;
        app-name: root.name;
        breadcrumb: "OFFLINE / SOFTWARE RENDER";
        inline-hint: true;
        hint-line: root.st.hint;
        bar: [{ label: "F1  HOME", active: false }, { label: "F2  MIDI ARM", active: false }, { label: "F3  ARP", active: false }, { label: "F4  MIXER", active: false }];
        function-enabled: [true, true, true, true];
        in-out property <float> phase: 0.31;
        // 0 a Rove body, 1 a cell panel (Analog Drums, Vocoder), 2 the games menu
        in property <int> mode: 0;
        in property <[DawCell]> cells;
        if root.mode == 1 : HwCellsPanel { width: root.display-width; height: root.body-height; f: root.fl; cells: root.cells; }
        if root.mode == 2 : GamesMenuPanel {
            width: root.display-width - 36px; height: root.body-height; f: root.fl; x: 18px;
            names: ["System", "Scale", "Filter", "Volume", "Autosave"]; values: ["NES", "Integer", "Sharp", "80%", "On"]; selected: 1;
            console: "NES"; consoles: ["NES", "SNES", "Arcade", "Game Boy", "Neo Geo"]; rom: "Super Pixel Quest (USA).nes"; loaded: "Super Pixel Quest"; count: 42;
            status: "Playing. Menu to pause, Select+Start to quit."; running: true; has-frame: false;
        }
        if root.mode == 0 : HardwareSynthBody { width: root.display-width; height: root.body-height; f: root.fl; s: root.st; phase: root.phase; }
        if root.modsheet && root.mode == 0 : FlavourModSheet {
            width: root.display-width; height: root.body-height; f: root.fl;
            mod-title: "Timbre"; mod-note: "Hold a dial to move it with something."; mod-rows: ["Source", "Depth"]; mod-values: ["Sine LFO", "25%"]; mod-sel: 0; mod-next-label: "";
        }
    }
}

include!("slint_common/flavour_glue.rs");
include!("slint_common/flavour_hardware_synth_samples.rs");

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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = args.get(1).expect("usage: flavour_hardware_synth_gallery OUTPUT_DIR [app id ...]").clone();
    std::fs::create_dir_all(&dir).unwrap();
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Still(window.clone()))).unwrap();
    let ui = Gallery::new().unwrap();
    ui.show().unwrap();
    let wanted: Vec<String> = args[2..].to_vec();
    for (id, mode, cells) in cell_samples() {
        if !wanted.is_empty() && !wanted.iter().any(|w| *w == id) {
            continue;
        }
        let e = flavour::tables().iter().flat_map(|t| t.entries.iter()).find(|e| e.id == id).expect("no registry entry");
        ui.set_fl(flavour_to_slint(e.def));
        ui.set_name(e.name.into());
        ui.set_st(base_state());
        ui.set_mode(mode);
        ui.set_cells(ModelRc::new(VecModel::from(cells)));
        ui.set_modsheet(false);
        for (suffix, w, h, scale) in [("800x480", 800u32, 480u32, 1.0f32), ("1600x960", 1600, 960, 2.0)] {
            window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: scale });
            window.set_size(PhysicalSize::new(w, h));
            save(&window, w, h, &format!("{dir}/{}-{suffix}.png", e.id));
        }
        println!("rendered {}", e.name);
    }
    ui.set_mode(0);
    for s in samples() {
        if !wanted.is_empty() && !wanted.iter().any(|w| w == s.id) {
            continue;
        }
        let e = flavour::tables().iter().flat_map(|t| t.entries.iter()).find(|e| e.id == s.id).expect("no registry entry");
        ui.set_fl(flavour_to_slint(e.def));
        ui.set_name(e.name.into());
        ui.set_st(s.st);
        ui.set_modsheet(false);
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
