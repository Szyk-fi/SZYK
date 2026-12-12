//! The two `slint!` blocks: the popout window and the home screen with every panel.

slint::slint! {
    export component PopoutWindow inherits Window {
        in property <image> frame;
        in property <string> window-title;
        title: root.window-title;
        preferred-width: 640px;
        preferred-height: 360px;
        min-width: 320px;
        min-height: 180px;
        background: #05070b;
        callback key(string, bool);
        init => { fs.focus(); }
        fs := FocusScope {
            key-pressed(event) => { root.key(event.text, true); accept }
            key-released(event) => { root.key(event.text, false); accept }
            Image {
                source: root.frame;
                width: parent.width;
                height: parent.height;
                image-fit: contain;
                image-rendering: pixelated;
            }
        }
    }
}

slint::slint! {
    import { Rev2Panel } from "rev2_panel.slint";
    import { ForgePanel } from "forge_panel.slint";
    import { OraclePanel } from "oracle_panel.slint";
    import { PulsarPanel } from "pulsar_panel.slint";
    import { TinkertonePanel } from "tinkertone_panel.slint";
    import { TinkertonePanel } from "flavour_kids_tinkertone.slint";
    export { ShowcaseStyle } from "showcase_style.slint";
    import { StudioPanel } from "studio_panel.slint";
    import { TapeList } from "flavour_tape_studio_list.slint";
    import { TapeCollectionPanel, TapeDawPanel } from "flavour_tape_studio_panels.slint";
    import { CrtList } from "flavour_retro_crt_list.slint";
    import { CrtNornsPanel, CrtGridPanel } from "flavour_retro_crt_panels.slint";
    import { ChopPanel } from "chop_panel.slint";
    import { FlavourChopPanel } from "flavour_sampler_chop.slint";
    import { FlavourSorterPanel, SorterState, SorterChip, SorterMark, SorterCard, SorterPad, SorterRow, SorterCell } from "flavour_sampler_sorter.slint";
    import { FlavourProjectsPanel, PrjState, PrjRow } from "flavour_tape_projects.slint";
    import { FlavourVfMenuPanel, VfmState, VfmRow } from "flavour_glass_vf_menu.slint";
    import { FlavourTesseraPanel, TsState, TsDial } from "flavour_glass_tessera.slint";
    import { SzState, SzDial } from "flavour_glass_szyk.slint";
    import { SzykLogo } from "szyk_logo.slint";
    import { FlavourMembranePanel } from "flavour_glass_membrane.slint";
    import { FlavourMurmurPanel } from "flavour_glass_murmur.slint";
    import { FlavourBentPanel } from "flavour_glass_bent.slint";
    import { FlavourGraftPanel } from "flavour_glass_graft.slint";
    import { FlavourScenePanel } from "flavour_glass_scene.slint";
    export { PrjState, PrjRow }
    export { SorterState, SorterChip, SorterMark, SorterCard, SorterPad, SorterRow, SorterCell }
    import { FlavourListPanel } from "flavour_pro_tool_list.slint";
    import { FlavourHunterPanel } from "flavour_sampler_hunter.slint";
    import { FlavourSeqPanel } from "flavour_sampler_seq.slint";
    import { FlavourSettingsPanel, FlavourControllerPanel, FlavourCvOutPanel } from "flavour_pro_tool_panels.slint";
    import { DawPanel, DawCell, DawPaint } from "studio_daw.slint";
    import { HwCellsPanel } from "flavour_hardware_synth_cells.slint";
    import { GamesMenuPanel } from "flavour_games_menu.slint";
    import { SeqPanel, SeqItem } from "seq_panel.slint";
    import { PlayColumn } from "play_column.slint";
    import { ControllerPanel } from "controller_panel.slint";
    import { VectorFilterPanel } from "vector_filter_panel.slint";
    import { SettingsPanel } from "settings_panel.slint";
    import { LauncherPanel } from "launcher_panel.slint";
    import { StyleLauncher, LPrim } from "style_launcher.slint";
    export { LPrim }
    import { HomeTiles } from "home_tiles.slint";
    import { PresetSheet } from "preset_sheet.slint";
    import { AssignSheet, AssignBanner } from "assign_sheet.slint";
    import { MapPanel, MapBox, MapCable, MapRow, MapMini, PickRow, GuideRow, HomeCard } from "map_panel.slint";
    import { NameKeyboard, KbCell } from "keyboard.slint";
    import { ControlsPanel, CtlCell } from "controls_panel.slint";
    import { RoveScreen } from "rove_screen.slint";
    import { FlavourScreen } from "flavour_screen.slint";
    import { NiMixerBoard } from "flavour_family_pro_tool.slint";
    import { Flavour } from "flavour.slint";
    export { Flavour }
    import { MixerBoard } from "mixer_board.slint";
    import { RetroPanel, RetroGameView } from "retro_panel.slint";
    import { NornsPanel } from "norns_panel.slint";
    import { AtlasPanel } from "atlas_panel.slint";
    import { GridPanel } from "grid_panel.slint";
    import { PortalPanel } from "portal_panel.slint";
    import { ScalePanel } from "scale_panel.slint";
    import { CollectionPanel } from "collection_panel.slint";
    import { DeviceFrame, BarSegment, ParamListColumn } from "device_frame.slint";

    import { InstrumentLabel, InstrumentHeading, ScopeSurface, SignalTrace, ValueTrack, InstrumentPanel, VectorSegment } from "instrument_widgets.slint";

    import { BebotPanel } from "bebot_panel.slint";
    import { BloomPanel } from "bloom_panel.slint";
    import { GpuLabPanel } from "gpu_lab_panel.slint";
    import { MilkPanel } from "milk_panel.slint";
    import { LiquidPanel } from "liquid_panel.slint";
    import { DjPanel } from "dj_panel.slint";
    import { BuskerPanel } from "busker_panel.slint";
    import { PsychePanel } from "psyche_panel.slint";

    export component LiveHomeScreen inherits DeviceFrame {
        in property <bool> rk3588-mode: false;
        in property <bool> rk3588-screen-only: false;
        force-rk3588-panel: root.rk3588-screen-only;
        out property <bool> gpu-lab-active: !root.on-home && !root.splash-active && root.active-app-name == "Prism 3D";
        in-out property <int> gpu-lab-scene: 0;
        in-out property <int> gpu-lab-quality: 2;
        in-out property <bool> gpu-lab-paused: false;
        in-out property <bool> gpu-lab-cap: true;
        in-out property <bool> gpu-lab-demo: false;
        in-out property <float> gpu-lab-intensity: 1.8;
        in-out property <float> gpu-lab-zoom: 1.0;
        in-out property <float> gpu-lab-palette: 0.0;
        in property <image> gpu-lab-image;
        in property <string> gpu-lab-stats: "Waiting for native WGPU renderer";
        in property <string> gpu-lab-target: "RK3588S2 / Mali-G610 MC4 / 8 GiB LPDDR5";
        in property <string> gpu-lab-host: "Host not measured";
        out property <bool> milk-active: !root.on-home && !root.splash-active && root.active-app-name == "MILK";
        in property <[string]> milk-state: ["","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","",""];
        in property <float> milk-mix: 0;
        in property <[float]> milk-mod-values: [0,0,0,0,0,0,0,0,0];
        in property <[float]> milk-fx: [0,0,0,0,0,0,0,0,0];
        in property <image> milk-preview-a;
        in property <image> milk-preview-b;
        in property <image> milk-video-preview;
        in property <float> milk-video-opacity: 100;
        in property <[float]> milk-generator-values: [45,50,25,65];
        in property <float> milk-demo-level: 35;
        callback milk-action(int,float);
        out property <bool> liquid-active: !root.on-home && !root.splash-active && root.active-app-name == "LIQUID LIGHT";
        in-out property <bool> liquid-advanced: false;
        changed liquid-active => { root.liquid-advanced = false; if !root.liquid-active && root.liquid-portrait { root.liquid-portrait = false; root.liquid-rotate(false); } }
        in property <[string]> liquid-state: ["","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","",""];
        in property <[float]> liquid-values: [255,10,138,55,85,30,0,120,65,45,100,30,25,20,0,50,0,0,0,0,65,100,100,100,100,100,100,100,55,70,65,85,65,75,85,0,45,35,100,0,0,0,100,95,0,0,28,0,0,0,0,0,0,0,0,0,0,0,0,0,0,40,0,0,0,0,0,20,160,44,7,-4,100,36,100,71,70,0,0,0,0,50,50,0,0,55,0,0,0,0,0,0,0,70,0,0,100,55,72,55,80,0,0,0,0,0,0,80,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,80,0,0,0,0,0,0,0,25,100,0,0,0];
        in property <image> liquid-preview;
        callback liquid-action(int,float);
        callback liquid-drip(float,float);
        in-out property <bool> liquid-portrait: false;
        callback liquid-rotate(bool);
        out property <bool> dj-active: !root.on-home && !root.splash-active && root.active-app-name == "DJ";
        out property <bool> busker-active: !root.on-home && !root.splash-active && root.active-app-name == "Busker";
        in property <[string]> busker-text;
        in property <[float]> busker-num;
        in property <[string]> busker-picker;
        callback busker-action(int,float);
        // Set while a host app (Busker) has sent the player into another app: a chip to go back.
        in property <string> host-return-label;
        callback host-return();
        in-out property <bool> dj-portrait: false;
        in-out property <bool> busker-portrait: false;
        callback busker-rotate(bool);
        portrait-panel: ((root.dj-active && root.dj-portrait) || (root.busker-active && root.busker-portrait) || (root.psyche-active && root.psyche-portrait) || (root.liquid-active && root.liquid-portrait)) && root.rk3588-screen-only;
        out property <bool> psyche-active: !root.on-home && !root.splash-active && root.active-app-name == "PSYCHE";
        in-out property <bool> psyche-portrait:false;
        changed psyche-active => { if !root.psyche-active && root.psyche-portrait {root.psyche-portrait=false;root.psyche-rotate(false);} }
        in property <[string]> psyche-state:["","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","",""];
        in property <[float]> psyche-values:[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0];
        in property <image> psyche-preview;
        callback psyche-action(int,float);
        callback psyche-touch(float,float);
        callback psyche-rotate(bool);
        changed busker-active => { if !root.busker-active && root.busker-portrait { root.busker-portrait = false; root.busker-rotate(false); } }
        changed dj-active => { if !root.dj-active && root.dj-portrait { root.dj-portrait = false; root.dj-rotate(false); } }
        in property <[string]> dj-state: ["","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","","",""];
        in property <[float]> dj-values: [0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0];
        in property <[float]> dj-wave: [0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0];
        in property <[image]> dj-images;
        in property <[bool]> dj-cues: [false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false,false];
        callback dj-action(int,float);
        callback dj-rotate(bool);
        // Boot sequence (SZYK -> ROVE, see startup_logo.rs): blanks the
        // title/breadcrumb/bottom bar entirely while a splash stage is
        // showing, same bare-screen look `os.rs`'s own `draw_splash`
        // has on the real device -- only the centered logo, nothing
        // else. See the full-screen overlay at the end of the body
        // below for the logo itself.
        in-out property <bool> splash-active: true;
        in-out property <bool> preview-render: false;
        in-out property <image> splash-image;
        in-out property <bool> splash-is-szyk: true;
        // Boot fade: black screen, SZYK fades in and out, ROVE fades in and out, then the menu fades up from black.
        in-out property <float> splash-alpha: 0.0;
        in-out property <float> splash-fade: 1.0;
        in-out property <bool> splash-logo-on: false;
        in-out property <bool> splash-fading: false;
        app-name: root.splash-active ? "" : (root.on-home ? (root.play-view == 5 ? "Patch" : "ROVE") : root.active-app-name);
        in property <bool> audio-connected: true;
        breadcrumb: root.splash-active ? "" : root.notice != "" ? root.notice : ((!root.audio-connected && !root.preview-render ? "AUDIO UNAVAILABLE / SETTINGS" : root.on-home ? "SELECT AN APP" : (root.midi-target-label != "" ? "PADS → " + root.midi-target-label : root.preview-render ? "OFFLINE / SOFTWARE RENDER" : root.audio-connected ? "LIVE -- REAL AUDIO" : "AUDIO UNAVAILABLE / SETTINGS")) + (root.cpu-visible ? "   CPU " + Math.round(root.cpu-load-pct) + "%" : ""));
        // F1 doubles as a shortcut to Settings while already on the
        // home screen (Home itself would be a no-op there); F3 only
        // shows Start/Stop when the active app actually has a
        // transport (`transport-label` is empty for one that
        // doesn't -- see `App::running`), instead of showing a
        // Start/Stop button on apps with nothing to start.
        bar: root.splash-active ? [
            { label: "", active: false },
            { label: "", active: false },
            { label: "", active: false },
            { label: "", active: false },
        ] : [
            { label: root.on-home ? (root.play-view == 5 ? root.map-f1 : root.play-view > 0 ? "BACK" : root.home-tiles ? (root.has-settings ? "SETTINGS" : "—") : "BACK") : (root.in-rig ? "MAP" : "HOME"), active: false },
            {
                label: (root.trig-slot == 2 && !root.on-home) ? root.trig-label : root.on-home ? (root.play-view == 5 ? root.map-f2 : root.home-tiles ? "APPS" : "CATEGORY") : root.grid-mode-label != "" ? "PADS: " + root.grid-mode-label : (root.midi-target-label != "" ? "DISARM" : "MIDI ARM"),
                active: (root.trig-slot == 2 && !root.on-home) ? root.trig-held : root.grid-mode-label != "" ? root.grid-mode-label == "PAD" : root.midi-target-label != "",
            },
            { label: (root.trig-slot == 3 && !root.on-home) ? root.trig-label : root.on-home ? (root.play-view == 5 ? root.map-f3 : "RECENT") : root.transport-action == "" ? "—" : "" + root.transport-action, active: (root.trig-slot == 3 && !root.on-home) ? root.trig-held : !root.on-home && root.transport-label == "RUNNING" },
            { label: root.has-mixer ? "MIXER" : "—", active: false },
        ];
        // Both driven live from `theme::ThemeColor` every tick (see
        // Settings' color wheel, `active-kind == 25` below) --
        // recolors every `root.accent`/`root.screen-bg` reference in
        // this whole file at once, not just Settings' own panel.
        accent: root.live-accent;
        screen-bg: root.live-bg;
        screen-ink: root.live-ink;
        // Retro's full-screen game view -- see `DeviceFrame.hide-chrome`'s
        // own doc comment.
        boot-screen: root.splash-active;
        hide-chrome: root.splash-active || (root.liquid-active && !root.liquid-advanced) || (!root.on-home && ((root.active-kind == 30 && !root.retro-menu-visible) || (root.active-kind == 43 || root.active-kind == 44 || root.active-kind == 45 || root.active-kind == 51)));
        in-out property <color> live-accent: #FFA21F;
        in-out property <color> live-bg: #000000;
        // The active app's own text-ink color (white by default,
        // dark for a light-bodied app) -- see `ParamListColumn.ink`.
        // Home/launcher and Settings' own wheel stay plain white,
        // same as before; only an app with its own fixed palette
        // (see `app_palette` in Rust) overrides this.
        in-out property <color> live-ink: #FFFFFF;
        // The active app's flavour (src/flavour/), set by `apply_flavour`; `on` false keeps the existing look.
        in-out property <Flavour> live-flavour;
        // tape_studio / retro_crt families: which of their apps swap which shared panel for their own twin.
        property <bool> tape-family: root.live-flavour.on && root.live-flavour.family == 3;
        property <bool> tape-list: root.tape-family && (root.active-app-name == "Now Playing" || root.active-app-name == "Projects");
        property <bool> tape-collection: root.tape-family && (root.active-app-name == "Master" || root.active-app-name == "Memories" || root.active-app-name == "Radio");
        // Sample Hunter's menu (the collection panel) is a sample browser of its own (flavour_sampler_hunter.slint).
        property <bool> hunter-menu: root.live-flavour.on && root.active-app-name == "Sample Hunter";
        property <bool> crt-list: root.live-flavour.on && root.live-flavour.family == 4 && (root.active-app-name == "Files" || root.active-app-name == "MIDI Learn");
        property <bool> crt-narrow: root.live-flavour.on && root.live-flavour.family == 4 && (root.active-kind == 40 || root.active-kind == 41);
        // Apps whose whole screen is the wide parameter list and which have a flavoured version of it (flavour_pro_tool_list.slint).
        property <bool> flavour-list: root.live-flavour.on && (root.active-app-name == "ADSR" || root.active-app-name == "Chance" || root.active-app-name == "Scale Snap" || root.active-app-name == "Pads" || root.active-app-name == "Samples");
        flavour: root.live-flavour;

        in-out property <bool> on-home: true;
        in-out property <string> active-app-name: "";
        out property <bool> live-title-held: root.title-held;
        in-out property <string> transport-label: "";
        in-out property <string> transport-action: "";
        // The TRIGGER / GATE button takes a free F key (`trigger_buttons.rs`): 2 = F2, 3 = F3, 0 = none.
        in-out property <int> trig-slot: 0;
        in-out property <string> trig-label: "";
        in-out property <bool> trig-held: false;
        in-out property <bool> pad-lock-available: false;
        in-out property <bool> has-settings: true;
        in-out property <bool> has-mixer: true;
        in-out property <string> hint-text: "";
        hint-line: root.splash-active ? "" : root.hint-text;
        inline-hint: !root.on-home && ((root.active-kind == 47 && !(root.rove-full && root.rove-screen-shown)) || (root.active-kind == 53 && root.flavour.on) || (root.active-kind == 54 && root.flavour.on) || (root.active-kind == 55 && root.flavour.on)) && !root.splash-active;
        hide-bar: root.on-home && root.home-tiles && root.play-view == 0;
        function-enabled: [!root.splash-active && (!root.on-home || !root.home-tiles || root.has-settings), !root.splash-active, !root.splash-active && (root.on-home || root.transport-action != "" || root.trig-slot == 3), !root.splash-active && root.has-mixer];
        // Which app pads/notes currently go to -- "" when nothing's
        // armed. Names the playing instrument while any app is edited.
        in-out property <string> midi-target-label: "";
        in-out property <[string]> keyboard-options <=> self.key-target-options;
        in-out property <int> keyboard-choice <=> self.key-target-index;
        callback keyboard-target-picked(int);
        key-target-selected(i) => { root.keyboard-target-picked(i); }
        key-target-current-available: !root.on-home;
        callback midi-arm-clicked();
        midi-arm-toggled => { root.midi-arm-clicked(); }
        // Non-"" while the active app claims F2 for its own grid mode
        // (see `App::grid_mode_label`) instead of the default MIDI Arm
        // behavior above -- the Sequencer's Step/Pad toggle today.
        in-out property <string> grid-mode-label: "";

        in-out property <[string]> home-names: [];
        in property <[int]> home-ids; in property <[bool]> home-running;
        in property <int> home-category; in property <int> home-total; in property <int> home-count;
        in property <string> home-title; in property <string> home-description; in property <string> home-family;
        // Launcher pictures (set by `set_launcher_icons`, only when the visible rows or the selection change).
        in-out property <image> home-icon; in-out property <bool> home-icon-ok: false;
        // The selected app's screenshot (assets/app_previews) and the accent of its flavour, for the frame around it.
        in-out property <image> home-preview; in-out property <bool> home-preview-ok: false; in-out property <color> home-preview-accent: #FFDA8A;
        // FIND (the letters in the launcher) and the first-run tour card.
        in-out property <bool> home-find-open: false; in property <string> home-find-query;
        callback home-find-key(string); callback home-tour();
        in property <int> tour-page: -1; in property <int> tour-count: 1; in property <string> tour-title; in property <string> tour-body; in property <bool> tour-last;
        callback tour-act(int);
        callback play-dial-edited(int, int);
        callback home-scroll-to(float);
        in-out property <int> home-offset: 0;
        // Launcher style (Settings > Appearance): 0 the list above, 1 to 5 DECK, ORBIT, WALL, MARQUEE, SHELF, painted from the
        // display list `style-prims` (src/launcher_styles.rs). `snap-launcher` draws the same list over the whole window at the SNAP size.
        in property <int> launcher-style: 0;
        in property <[LPrim]> style-prims;
        in property <bool> snap-launcher: false;
        callback style-pointer(int, float, float);
        callback style-wheel(float, float);
        callback style-resized(float, float);
        callback home-category-picked(int); callback home-open(int);
        // Home has two levels: the 4x2 tile grid, and (behind the Apps,
        // Files and Tools tiles) the launcher list.
        in-out property <bool> home-tiles: true;
        // Play (Home's PATCH tile): 0 off, 5 the Patch map.
        in-out property <int> play-view: 0;
        in-out property <bool> in-rig: false;
        // The Patch map.
        in-out property <[string]> map-tabs: [];
        in-out property <int> map-tab-sel: 0;
        in-out property <[DawCell]> daw-cells: [];
        in-out property <[SeqItem]> seq-items: [];
        in-out property <[MapBox]> map-boxes: [];
        in-out property <[MapCable]> map-cables: [];
        in-out property <string> map-zoom-title: "";
        in-out property <[MapRow]> map-zoom-rows: [];
        in-out property <string> map-zoom-sub: "";
        in-out property <[MapMini]> map-zoom-mini: [];
        in-out property <length> map-zoom-focus-y: 0px;
        in-out property <length> map-zoom-focus-h: 0px;
        in-out property <int> map-zoom-focus-col: 0;
        in-out property <length> map-zoom-content-l: 0px;
        in-out property <length> map-zoom-scroll-l: 0px;
        in-out property <string> map-choices-title: "";
        in-out property <[string]> map-choices: [];
        in-out property <string> map-status: "";
        in-out property <string> map-guide: "";
        in-out property <int> map-guide-level: 0;
        in-out property <[GuideRow]> map-guide-rows: [];
        in-out property <int> map-choice-focus: -1;
        in-out property <string> map-preview: "";
        in-out property <int> map-preview-kind: 0;
        in-out property <float> map-zoom: 1.0;
        in-out property <length> map-tab-scroll: 0px;
        callback map-delete-patch();
        // NEW PATCH (tap: an empty patch, hold: choose where it starts from) and ALL PATCHES (every patch as a card).
        in-out property <bool> map-auto-route: false; callback map-auto-route-toggle(); callback map-new-patch(); callback map-new-held(); callback map-all-show(); callback map-all-close();
        callback map-all-tapped(int); callback map-all-act(int); callback map-all-chip-picked(int); callback map-all-sort-next();
        in-out property <bool> map-all-open: false;
        in-out property <[HomeCard]> map-all-cards: [];
        in-out property <[string]> map-all-chips: [];
        in-out property <int> map-all-chip: 0;
        in-out property <string> map-all-sort: "RECENT";
        in-out property <string> map-all-count: "";
        in-out property <int> map-all-focus: -1;
        // The Add palette (F2) and the bus list (F3) over the map.
        in-out property <bool> map-palette-open: false;
        in-out property <[string]> map-palette-cats: [];
        in-out property <int> map-palette-cat: 0;
        in-out property <[PickRow]> map-palette-rows: [];
        in-out property <int> map-palette-focus: 0;
        in-out property <bool> map-bus-open: false;
        in-out property <bool> map-bus-wired: false;
        in-out property <string> map-bus-title: "";
        in-out property <[PickRow]> map-bus-src: [];
        in-out property <[PickRow]> map-bus-tgt: [];
        in-out property <[PickRow]> map-bus-wires: [];
        in-out property <int> map-bus-col: 0;
        in-out property <int> map-bus-src-focus: 0;
        in-out property <int> map-bus-tgt-focus: 0;
        in-out property <int> map-bus-wire-focus: 0;
        in-out property <int> map-zoom-focus: 0;
        in-out property <bool> map-selecting: false;
        // The list behind a wire's handle.
        in-out property <bool> map-wm-open: false;
        in-out property <string> map-wm-title: "";
        in-out property <[PickRow]> map-wm-rows: [];
        in-out property <int> map-wm-focus: 0;
        in-out property <length> map-wm-x: 0px; in-out property <length> map-wm-y: 0px; in-out property <length> map-wm-w: 300px; in-out property <length> map-wm-h: 100px;
        callback map-wire-delete(int); callback map-wire-row-focus(int); callback map-wire-close();
        // What F2 and F3 are on the map right now ("" = nothing).
        in-out property <string> map-f1: "BACK";
        in-out property <string> map-f2: "ADD";
        in-out property <string> map-f3: "BUS";
        callback map-palette-cat-picked(int); callback map-palette-picked(int); callback map-palette-cancel();
        callback map-bus-src-tapped(int); callback map-bus-tgt-tapped(int); callback map-bus-wire-tapped(int);
        callback map-bus-wire-depth(int, int); callback map-bus-wire-invert(int); callback map-bus-wire-remove(int); callback map-bus-cancel();
        callback map-pointer(int, length, length); callback map-wheel(length, length, float); callback map-pinch-start(); callback map-pinch(length, length, float);
        callback map-zoom-step(int); callback map-zoom-fit(); callback map-resized(length, length);
        // Set when the open app fails the control contract (src/contract.rs).
        in-out property <string> notice: "";
        callback map-tab-picked(int); callback map-rename();
        callback map-zoom-back(); callback map-open-app(); callback map-row-tapped(int); callback map-row-held(int); callback map-row-picked(int); callback map-row-slid(int, float);
        callback map-choice-picked(int); callback map-choices-cancel();
        // The on-screen keyboard (slint_common/keyboard.slint), driven by src/keyboard.rs.
        in-out property <bool> kb-open: false;
        in-out property <string> kb-title: "";
        in-out property <string> kb-text: "";
        in-out property <[KbCell]> kb-keys: [];
        callback kb-tapped(int);
        in-out property <int> home-tile: 0;
        callback home-tile-picked(int); callback home-tile-focused(int);
        in-out property <int> home-selected: 0;
        in-out property <bool> home-more-above: false;
        in-out property <bool> home-more-below: false;

        in-out property <string> r2-program;
        in-out property <string> r2-source;
        in-out property <string> r2-status;
        in-out property <[string]> r2-sections;
        in-out property <int> r2-section;
        in-out property <int> r2-layer;
        in-out property <int> r2-page;
        in-out property <int> r2-pages;
        in-out property <int> r2-sequence-page;
        in-out property <int> r2-velocity-track;
        in-out property <int> r2-selected;
        in-out property <[string]> r2-labels;
        in-out property <[string]> r2-values;
        in-out property <[float]> r2-norms;
        in-out property <[bool]> r2-keys;
        in-out property <bool> r2-dirty;
        in-out property <bool> r2-comparing;
        in-out property <float> r2-peak;
        in-out property <[string]> row-names: [];
        in-out property <[string]> row-values: [];
        in-out property <[bool]> row-is-group: [];
        in-out property <[float]> row-levels: [];
        in-out property <[int]> row-kinds: [];
        in-out property <[int]> row-counts: [];
        in-out property <bool> menu-touching: false;
        in-out property <int> selected-row: 0;
        in-out property <bool> more-above: false;
        in-out property <bool> more-below: false;

        in-out property <int> navigation-delta: 0;
        in-out property <float> live-stick-x <=> self.stick-x;
        in-out property <float> live-stick-y <=> self.stick-y;
        navigation-pressed(direction) => {
            if direction == 0 { root.navigation-delta -= 1; }
            if direction == 2 { root.navigation-delta += 1; }
            if direction == 1 { root.knob2-delta += root.dpad-step; root.nav-x-delta += root.dpad-step; }
            if direction == 3 { root.knob2-delta -= root.dpad-step; root.nav-x-delta -= root.dpad-step; }
            if direction == 4 { root.knob1-clicked(); }
        }
        // While a play-surface app is up, the shoulders are its own held
        // buttons (read from l1-held/r1-held); clicks are only counted.
        shoulder-pressed(side) => {
            if root.play-surface { if side == 0 { root.l1-presses += 1; } else { root.r1-presses += 1; } }
            else if side == 0 { root.navigation-delta += 5; }
            else { root.knob1-clicked(); }
        }
        in property <bool> play-surface: false;
        stick-owned: root.play-surface;
        in-out property <int> l1-presses: 0;
        in-out property <int> r1-presses: 0;
        in-out property <int> live-stick-clicks <=> self.stick-clicks;
        in-out property <bool> live-platter-held <=> self.platter-held;
        in-out property <float> live-platter-px <=> self.platter-px;
        in-out property <float> live-platter-py <=> self.platter-py;
        in-out property <float> live-platter-wheel <=> self.platter-wheel;
        in-out property <int> live-platter-keys <=> self.platter-keys;
        in-out property <bool> live-platter-spin <=> self.platter-spin;
        in property <bool> live-platter-shown; platter-shown: root.live-platter-shown;
        in property <float> live-platter-angle; platter-angle: root.live-platter-angle;
        in-out property <float> live-hand-l <=> self.hand-l;
        in-out property <float> live-hand-r <=> self.hand-r;
        in-out property <bool> live-l1-held <=> self.l1-held;
        in-out property <bool> live-r1-held <=> self.r1-held;
        in-out property <float> knob1-delta: 0;
        // Vol+ / Vol- on the Rove's right edge: steps since the host last read them (the host moves the master volume).
        in-out property <int> volume-delta: 0;
        volume-step(n) => { root.volume-delta += n; }
        // The Power key: set here, taken (and cleared) by the host, which restarts the simulator from cold.
        in-out property <bool> power-requested: false;
        power-pressed => { root.power-requested = true; }
        in-out property <float> knob2-delta: 0;
        // D-pad left/right, also counted into knob2-delta (see Input::nav_x)
        in-out property <int> nav-x-delta: 0;

        // Which bespoke visual (if any) the active app gets, beyond
        // the generic list every app already has -- 0 = generic list
        // only, full width (this covers Sequencer too: its own real
        // visual is the physical pad matrix lighting via
        // `live-pad-colors` below, not a side panel); 1 = Plaits
        // (engine dots + analyzer); 2 = Voltage (2x2 panel grid); 3 =
        // Analyzer (its own mode-switching panel); 4 = Cascade
        // (operator routing graph).
        in-out property <int> active-kind: 0;
        in property <int> studio-kind;in property <string> studio-title;in property <string> studio-subtitle;in property <string> studio-detail;
        in property <[string]> studio-labels;in property <[string]> studio-values;in property <[float]> studio-levels;in property <[float]> studio-wave;in property <[float]> studio-points;in property <float> studio-progress;in property <float> studio-peak;

        // --- Plaits-specific state (active-kind == 1) ---
        in-out property <string> plaits-engine-name: "";
        in-out property <int> plaits-engine-bank: 0;
        in-out property <int> plaits-engine-led: 0;
        property <[color]> plaits-bank-colors: [rgb(255, 194, 31), rgb(46, 230, 107), rgb(255, 58, 42)]; // yellow, green, red as on the module (src/apps/engine_leds.rs)
        in-out property <int> plaits-analyzer-kind: 0;
        in-out property <string> plaits-analyzer-name: "Spectrum";
        in-out property <[float]> plaits-spectrum: [];
        // Real connected-line-segment geometry (see
        // `polyline_segments`), not raw samples -- 4 parallel arrays,
        // one entry per segment: center x/y, length, rotation.
        in-out property <[float]> plaits-waveform-mid-x: [];
        in-out property <[float]> plaits-waveform-mid-y: [];
        in-out property <[float]> plaits-waveform-length: [];
        in-out property <[float]> plaits-waveform-angle: [];
        in-out property <float> plaits-peak-level: 0;
        in-out property <float> plaits-rms-level: 0;
        in-out property <string> plaits-pitch-name: "--";

        // --- Analyzer-specific state (active-kind == 3) -- same
        // shape as Plaits' own analyzer half, no engine dots. ---
        in-out property <int> analyzer-kind: 0;
        in-out property <string> analyzer-name: "Spectrum";
        in-out property <[float]> analyzer-spectrum: [];
        in-out property <[float]> analyzer-waveform-mid-x: [];
        in-out property <[float]> analyzer-waveform-mid-y: [];
        in-out property <[float]> analyzer-waveform-length: [];
        in-out property <[float]> analyzer-waveform-angle: [];
        in-out property <float> analyzer-peak-level: 0;
        in-out property <float> analyzer-rms-level: 0;
        in-out property <string> analyzer-pitch-name: "--";

        // --- Voltage-specific state (active-kind == 2): the real
        // 2x2 Oscillators/Filter/Amp-Envelope/LFO panel grid, each as
        // real connected-line-segment geometry (see
        // `polyline_segments`) -- 4 parallel arrays per curve.
        in-out property <[float]> voltage-oscillator-mid-x: [];
        in-out property <[float]> voltage-oscillator-mid-y: [];
        in-out property <[float]> voltage-oscillator-length: [];
        in-out property <[float]> voltage-oscillator-angle: [];
        in-out property <[float]> voltage-filter-mid-x: [];
        in-out property <[float]> voltage-filter-mid-y: [];
        in-out property <[float]> voltage-filter-length: [];
        in-out property <[float]> voltage-filter-angle: [];
        in-out property <float> voltage-filter-cutoff-frac: 0;
        in-out property <bool> voltage-filter-has-swept: false;
        in-out property <float> voltage-filter-swept-frac: 0;
        in-out property <[float]> voltage-amp-env-mid-x: [];
        in-out property <[float]> voltage-amp-env-mid-y: [];
        in-out property <[float]> voltage-amp-env-length: [];
        in-out property <[float]> voltage-amp-env-angle: [];
        in-out property <[float]> voltage-lfo-mid-x: [];
        in-out property <[float]> voltage-lfo-mid-y: [];
        in-out property <[float]> voltage-lfo-length: [];
        in-out property <[float]> voltage-lfo-angle: [];
        in-out property <string> voltage-preset;

        // --- Cascade-specific state (active-kind == 4): the real FM
        // operator-routing graph. ---
        in-out property <string> cascade-algorithm-name: "";
        in-out property <[bool]> cascade-carriers: [];
        in-out property <[float]> cascade-connection-mid-x: [];
        in-out property <[float]> cascade-connection-mid-y: [];
        in-out property <[float]> cascade-connection-length: [];
        in-out property <[float]> cascade-connection-angle: [];
        in-out property <int> cascade-feedback-op: -1;

        // --- Anemone-specific state (active-kind == 29): its own
        // dedicated botanical panel (see `BloomVisual`/
        // `BloomPalette`) -- Madness keeps the shared "Shape" look
        // below since it wasn't asked to change.
        in-out property <int> bloom-shape-index: 0;
        in-out property <bool> bloom-running: false;
        in-out property <string> bloom-pattern-name: "Spiral";
        in-out property <[float]> bloom-outer-x: [];
        in-out property <[float]> bloom-outer-y: [];
        in-out property <[bool]> bloom-outer-active: [];
        in-out property <[bool]> bloom-outer-lit: [];
        in-out property <[float]> bloom-outer-flash-angle: [];
        in-out property <[bool]> bloom-outer-flash-active: [];
        in-out property <[float]> bloom-inner-x: [];
        in-out property <[float]> bloom-inner-y: [];
        in-out property <[bool]> bloom-inner-lit: [];
        in-out property <[float]> bloom-inner-frac: [];
        in-out property <[float]> bloom-line-mid-x: [];
        in-out property <[float]> bloom-line-mid-y: [];
        in-out property <[float]> bloom-line-length: [];
        in-out property <[float]> bloom-line-angle: [];

        // --- Madness-specific state (active-kind == 5): the real
        // orbiting-dots clock face, still on the shared "Shape" look
        // (see `ShapeVisual`). Flattened into parallel arrays (Slint
        // has no array-of-struct property type).
        in-out property <[float]> shape-outer-x: [];
        in-out property <[float]> shape-outer-y: [];
        in-out property <[bool]> shape-outer-active: [];
        in-out property <[bool]> shape-outer-lit: [];
        in-out property <[float]> shape-inner-x: [];
        in-out property <[float]> shape-inner-y: [];
        in-out property <[bool]> shape-inner-lit: [];
        in-out property <bool> shape-closed: false;
        in-out property <bool> shape-running: false;
        // The connecting web (Harmony-Bloom-style glow lines) --
        // derived once per frame from the same `shape-inner-x/y`
        // points above (see the `SlintExtra::Shape` match arm), same
        // "fraction of radius, angle in degrees" convention every
        // other rotated line-segment visual in this file uses
        // (Magnito's loop trace, Voltage's curves, ...).
        in-out property <[float]> shape-inner-line-mid-x: [];
        in-out property <[float]> shape-inner-line-mid-y: [];
        in-out property <[float]> shape-inner-line-length: [];
        in-out property <[float]> shape-inner-line-angle: [];
        // One flash line per *lit* outer dot, center to that dot --
        // same fraction-of-radius convention, length always 1.0 since
        // outer dots sit exactly on the boundary ring.
        in-out property <[float]> shape-outer-flash-angle: [];
        in-out property <[bool]> shape-outer-flash-active: [];

        // --- Nebula-specific state (active-kind == 6): the real
        // gravity-well particle arena. ---
        in-out property <[float]> nebula-well-x: [];
        in-out property <[float]> nebula-well-y: [];
        in-out property <[bool]> nebula-well-active: [];
        in-out property <[bool]> nebula-well-lit: [];
        in-out property <[float]> nebula-particle-x: [];
        in-out property <[float]> nebula-particle-y: [];
        in-out property <[float]> nebula-particle-brightness: [];

        // --- Tape-specific state (active-kind == 7): 4 real track
        // lanes + playhead. ---
        in-out property <[string]> tape-track-status: [];
        in-out property <[int]> tape-track-kind: [];
        in-out property <float> tape-playhead-frac: 0;

        // --- Pam's-specific state (active-kind == 8): the real CV
        // monitor scope for the browsed channel. ---
        in-out property <int> pams-channel-index: 0;
        in-out property <[float]> pams-history: [];
        in-out property <float> pams-value: 0;

        // --- Singularity-specific state (active-kind == 9): the real
        // chaotic orbiting point. ---
        in-out property <float> orbit-x: 0;
        in-out property <float> orbit-y: 0;
        in-out property <float> orbit-value: 0;

        // --- Prism-specific state (active-kind == 10): the real
        // tap-time/rate map. ---
        in-out property <[float]> prism-tick-x: [];
        in-out property <[float]> prism-tick-height: [];
        in-out property <string> prism-caption: "";

        // --- Nautilus-specific state (active-kind == 11): the real
        // 8-line delay network + mode/Chroma/Sonar state. ---
        property <[color]> nautilus-mode-colors: [
            #4090E0, #B060E0, #30C0A0, #E0C030, #FF4D4D, #E060A0,
        ];
        in-out property <string> nautilus-delay-mode-name: "";
        in-out property <int> nautilus-delay-mode-index: 0;
        in-out property <string> nautilus-feedback-mode-name: "";
        in-out property <int> nautilus-feedback-mode-index: 0;
        in-out property <string> nautilus-chroma-name: "";
        in-out property <int> nautilus-chroma-index: 0;
        in-out property <bool> nautilus-frozen: false;
        in-out property <float> nautilus-feedback-amount: 0;
        in-out property <[float]> nautilus-line-level: [];
        in-out property <[bool]> nautilus-line-pulse: [];
        in-out property <[bool]> nautilus-line-active: [];

        // --- Sequencer-specific state (active-kind == 12): the real
        // on-screen 4x4 step grid. ---
        in-out property <string> sequencer-header: "";
        in-out property <[bool]> sequencer-step-active: [];
        in-out property <[bool]> sequencer-step-trimmed: [];
        in-out property <[bool]> sequencer-step-playhead: [];
        in-out property <[bool]> sequencer-step-focused: [];
        in-out property <[string]> sequencer-step-label: [];
        // Pattern bank strip + Song arrangement strip -- always shown
        // above the step grid/pad bank, since which pattern is live
        // (and where a running Song is) matters regardless of which
        // track/pad you're currently focused on.
        in-out property <int> sequencer-current-pattern: 0;
        in-out property <int> sequencer-num-patterns: 8;
        in-out property <bool> sequencer-song-mode: false;
        in-out property <int> sequencer-song-pos: 0;
        in-out property <int> sequencer-song-length: 8;
        in-out property <[int]> sequencer-song-slot-pattern: [];
        in-out property <[int]> sequencer-song-slot-repeats: [];
        // Pad Perform's own 4x4 bank -- replaces the step grid above
        // while active (see the `sequencer-pad-perform` gate below).
        in-out property <bool> sequencer-pad-perform: false;
        in-out property <int> sequencer-last-touched-pad: 0;
        in-out property <[bool]> sequencer-pad-loaded: [];

        // --- Clouds-specific state (active-kind == 13): the real
        // playback-mode indicator + granular output monitor. ---
        property <[color]> clouds-mode-colors: [#5CF07A, #FF4D4D, #E0C030, #4090E0];
        in-out property <int> clouds-mode: 0;
        in-out property <string> clouds-mode-name: "";
        in-out property <bool> clouds-frozen: false;
        in-out property <[float]> clouds-waveform-mid-x: [];
        in-out property <[float]> clouds-waveform-mid-y: [];
        in-out property <[float]> clouds-waveform-length: [];
        in-out property <[float]> clouds-waveform-angle: [];

        // --- Beads-specific state (active-kind == 14): the real
        // grain cloud -- a scrolling capture-buffer snapshot with
        // each currently active grain plotted at its real read
        // position, sized/glowing by its real envelope amplitude. ---
        in-out property <string> beads-mode-name: "";
        in-out property <bool> beads-frozen: false;
        in-out property <bool> beads-delay-mode: false;
        in-out property <[float]> beads-waveform-mid-x: [];
        in-out property <[float]> beads-waveform-mid-y: [];
        in-out property <[float]> beads-waveform-length: [];
        in-out property <[float]> beads-waveform-angle: [];
        in-out property <[float]> beads-grain-x: [];
        in-out property <[float]> beads-grain-brightness: [];
        // --- SYLPH: the singing synthesizer's panel ---
        in-out property <string> sylph-title: "";
        in-out property <[string]> sylph-lyrics: [];
        in-out property <int> sylph-cur: -1;
        in-out property <[float]> sylph-note-x: [];
        in-out property <[float]> sylph-note-y: [];
        in-out property <[float]> sylph-note-w: [];
        in-out property <int> sylph-cur-note: -1;
        in-out property <float> sylph-playhead: 0;
        in-out property <float> sylph-f1: 0.5;
        in-out property <float> sylph-f2: 0.5;
        in-out property <float> sylph-level: 0;
        in-out property <string> sylph-ph: "";
        in-out property <string> sylph-pitch: "";
        in-out property <string> sylph-line: "";

        // --- Umbra-specific state (active-kind == 15): the real
        // category badge + oscilloscope + per-algorithm parameter
        // meters. ---
        property <[color]> black-hole-category-colors: [
            #4090E0, #B060E0, #30C0A0, #E0C030, #FF4D4D, #E060A0, #FF9040, #5CF07A, #C0C0C0,
        ];
        in-out property <string> black-hole-algorithm-name: "";
        in-out property <string> black-hole-category-name: "";
        in-out property <int> black-hole-category-index: 0;
        in-out property <bool> black-hole-clip: false;
        in-out property <[float]> black-hole-waveform-mid-x: [];
        in-out property <[float]> black-hole-waveform-mid-y: [];
        in-out property <[float]> black-hole-waveform-length: [];
        in-out property <[float]> black-hole-waveform-angle: [];
        in-out property <[string]> black-hole-param-labels: [];
        in-out property <[float]> black-hole-param-values: [];
        in-out property <[bool]> black-hole-param-bold: [];

        // --- Queen of Pentacles-specific state (active-kind == 16):
        // the real chaotic-map trajectory + live CV/Gate/Delta output
        // state. ---
        in-out property <string> qop-map-name: "";
        in-out property <float> qop-r: 0;
        in-out property <bool> qop-frozen: false;
        in-out property <[float]> qop-trajectory-mid-x: [];
        in-out property <[float]> qop-trajectory-mid-y: [];
        in-out property <[float]> qop-trajectory-length: [];
        in-out property <[float]> qop-trajectory-angle: [];
        in-out property <float> qop-cv: 0;
        in-out property <float> qop-smooth-cv: 0;
        in-out property <bool> qop-gate: false;
        in-out property <string> qop-gate-mode-name: "";
        in-out property <float> qop-delta: 0;
        in-out property <float> qop-threshold: 0;

        // --- Natural Gate-specific state (active-kind == 17): the
        // real per-channel envelope trace + gate-open/hit state. ---
        in-out property <[float]> ng-ch1-trace-mid-x: [];
        in-out property <[float]> ng-ch1-trace-mid-y: [];
        in-out property <[float]> ng-ch1-trace-length: [];
        in-out property <[float]> ng-ch1-trace-angle: [];
        in-out property <float> ng-ch1-now: 0;
        in-out property <float> ng-ch1-open: 0;
        in-out property <bool> ng-ch1-hit: false;
        in-out property <[float]> ng-ch2-trace-mid-x: [];
        in-out property <[float]> ng-ch2-trace-mid-y: [];
        in-out property <[float]> ng-ch2-trace-length: [];
        in-out property <[float]> ng-ch2-trace-angle: [];
        in-out property <float> ng-ch2-now: 0;
        in-out property <float> ng-ch2-open: 0;
        in-out property <bool> ng-ch2-hit: false;

        // --- Turing Machine-specific state (active-kind == 18): the
        // real 16-bit shift register + Locks-derived lock state. ---
        in-out property <[bool]> tm-bits: [];
        in-out property <int> tm-active-len: 16;
        in-out property <int> tm-write-index: 0;
        in-out property <bool> tm-pulse: false;
        in-out property <float> tm-cv: 0;
        in-out property <float> tm-keep-probability: 0;
        in-out property <bool> tm-inverted-feedback: false;
        in-out property <bool> tm-double-locked: false;

        // --- Rainmaker-specific state (active-kind == 19): the real
        // 16-tap timing map. ---
        in-out property <string> rm-groove-name: "";
        in-out property <float> rm-groove-amount: 0;
        in-out property <string> rm-grid-label: "";
        in-out property <float> rm-beats-spanned: 1;
        in-out property <[float]> rm-tap-time: [];
        in-out property <[float]> rm-tap-level: [];
        in-out property <[float]> rm-tap-pan: [];
        in-out property <[bool]> rm-tap-muted: [];

        // --- StarLab-specific state (active-kind == 20): the real
        // oscilloscope + texture/LFO/tank-energy state. ---
        property <[color]> starlab-texture-colors: [#4090E0, #B060E0, #30C0A0];
        in-out property <string> starlab-texture-name: "";
        in-out property <int> starlab-texture-index: 0;
        in-out property <bool> starlab-infinite: false;
        in-out property <bool> starlab-karplus: false;
        in-out property <float> starlab-lfo-phase: 0;
        in-out property <float> starlab-tank-energy: 0;
        in-out property <[float]> starlab-waveform-mid-x: [];
        in-out property <[float]> starlab-waveform-mid-y: [];
        in-out property <[float]> starlab-waveform-length: [];
        in-out property <[float]> starlab-waveform-angle: [];

        // --- Warps-specific state (active-kind == 21): real carrier/
        // modulator/output traces, or a vocoder band meter when that
        // algorithm slot is engaged. ---
        in-out property <string> warps-algorithm-name: "";
        in-out property <bool> warps-is-vocoder: false;
        in-out property <bool> warps-vocoder-frozen: false;
        in-out property <bool> warps-osc-enabled: false;
        in-out property <string> warps-osc-waveform-name: "";
        in-out property <[float]> warps-carrier-mid-x: [];
        in-out property <[float]> warps-carrier-mid-y: [];
        in-out property <[float]> warps-carrier-length: [];
        in-out property <[float]> warps-carrier-angle: [];
        in-out property <[float]> warps-modulator-mid-x: [];
        in-out property <[float]> warps-modulator-mid-y: [];
        in-out property <[float]> warps-modulator-length: [];
        in-out property <[float]> warps-modulator-angle: [];
        in-out property <[float]> warps-output-mid-x: [];
        in-out property <[float]> warps-output-mid-y: [];
        in-out property <[float]> warps-output-length: [];
        in-out property <[float]> warps-output-angle: [];
        in-out property <[float]> warps-vocoder-bands: [];

        // --- Mixer-specific state (active-kind == 22): real per-
        // channel strips -- fader position plus a live VU peak. ---
        in-out property <float> mixer-master: 1;
        in-out property <[float]> mixer-fader: [];
        in-out property <[float]> mixer-live: [];
        in-out property <[string]> mixer-names: [];
        in-out property <[string]> mixer-dbs: [];
        in-out property <[bool]> mixer-muted: [];
        in-out property <[bool]> mixer-solo: [];
        in-out property <[bool]> mixer-armed: [];
        in-out property <[string]> mixer-monitor: [];
        in-out property <[string]> mixer-hear: [];
        in-out property <bool> mixer-studio-recording: false;
        in-out property <int> mixer-selected: -1;
        in-out property <string> mixer-master-db: "";
        callback mixer-touched(int, int, int);

        // --- CV Out-specific state (active-kind == 23): real per-
        // channel output levels (manual offset + external modulation,
        // the same value actually sent as a MIDI CC). ---
        in-out property <int> cv-out-midi-channel: 1;
        in-out property <[float]> cv-out-levels: [];
        in-out property <[int]> cv-out-numbers: [];

        // --- Magnito-specific state (active-kind == 24): the real
        // hysteresis-loop XY trace + tape-character state. ---
        in-out property <[float]> magnito-loop-mid-x: [];
        in-out property <[float]> magnito-loop-mid-y: [];
        in-out property <[float]> magnito-loop-length: [];
        in-out property <[float]> magnito-loop-angle: [];
        in-out property <float> magnito-bias: 0;
        in-out property <bool> magnito-unlimited: false;
        in-out property <[float]> magnito-wobble-mid-x: [];
        in-out property <[float]> magnito-wobble-mid-y: [];
        in-out property <[float]> magnito-wobble-length: [];
        in-out property <[float]> magnito-wobble-angle: [];
        in-out property <float> magnito-wow-flutter-depth: 0;
        in-out property <float> magnito-hiss-level: 0;
        in-out property <float> magnito-wear: 0;
        in-out property <bool> magnito-dropout: false;
        in-out property <float> magnito-output-peak: 0;

        in-out property <int> settings-section;
        in-out property <string> settings-detail;
        in-out property <string> settings-value;
        in-out property <string> settings-help;
        in-out property <string> settings-output;
        in-out property <string> settings-input;
        in-out property <int> settings-count;
        // --- Settings' color wheel (active-kind == 25): hue +
        // saturation picked directly off the wheel below, brightness
        // browsed via the ordinary list -- see `ThemeExtra`. ---
        in-out property <bool> theme-editing-bg: false;
        in-out property <string> theme-hex: "";
        in-out property <float> theme-marker-x: 0;
        in-out property <float> theme-marker-y: 0;
        in-out property <color> theme-accent-swatch: #5CF07A;
        in-out property <color> theme-bg-swatch: #000000;
        callback theme-wheel-picked(float, float);
        in property <bool> ch-ending;in property <int> ch-queued-pad;in property <bool> ch-sync;in property <bool> ch-fit-samples;in property <int> ch-grid;in property <float> ch-sample-beats;in property <float> ch-backing-beats;in property <float> ch-beat-position;
        in property <[string]> ch-library-files;in property <[int]> ch-library-ids;in property <int> ch-library-selected;in property <string> ch-erase;in property <bool> ch-loaded-backing;in property <string> ch-backing-name;
        in property <int> ch-view;in property <int> ch-pad;in property <int> ch-bank;in property <int> ch-banks;in property <int> ch-count;
        in property <string> ch-filename;in property <string> ch-status;
        in property <[string]> ch-names;in property <[bool]> ch-loaded;in property <[float]> ch-heads;
        in property <[float]> ch-zoom-wave;in property <float> ch-wave-zoom;in property <float> ch-wave-start;in property <float> ch-source-seconds;
        in property <[float]> ch-wave;in property <[float]> ch-markers;
        in property <float> ch-seconds;in property <bool> ch-previewing;in property <float> ch-preview-head;
        in property <bool> ch-beat;in property <float> ch-bpm;in property <string> ch-beat-pattern;
        in property <bool> ch-armed;in property <bool> ch-recording;in property <bool> ch-looping;in property <float> ch-loop-head;
        in property <[string]> ch-rows;in property <[string]> ch-values;in property <int> ch-selected;
        in-out property <SorterState> srt;
        in-out property <PrjState> prj;
        in-out property <VfmState> vfm;
        in-out property <TsState> tsp;
        // Membrane, Murmur, Bent and Graft share one state; `szk` says which of the four pictures it is.
        in-out property <SzState> szp;
        in-out property <int> szk;
        callback open-presets();
        callback library-search(string);
        callback screen-touched(float, float);
        callback parameter-touched(int, int);
        callback menu-scroll-to(float);
        callback menu-page-picked(int);
        callback menu-slid(int, float);
        in-out property <int> menu-total: 0;
        in-out property <int> menu-top: 0;
        in-out property <int> menu-visible: 0;

        // --- Tonestack-specific state (active-kind == 26): the real
        // post-chain output waveform + level/gate telemetry. ---
        in-out property <string> tonestack-voicing-name: "";
        in-out property <[float]> tonestack-waveform-mid-x: [];
        in-out property <[float]> tonestack-waveform-mid-y: [];
        in-out property <[float]> tonestack-waveform-length: [];
        in-out property <[float]> tonestack-waveform-angle: [];
        in-out property <float> tonestack-output-peak: 0;
        in-out property <bool> tonestack-gate-closed: false;

        // --- Sample Drum-specific state (active-kind == 27): the
        // real per-channel output waveform + slice position. ---
        in-out property <int> sample-drum-channel: 0;
        in-out property <string> sample-drum-sample-name: "";
        in-out property <int> sample-drum-num-slices: 1;
        in-out property <int> sample-drum-step-index: 0;
        in-out property <[float]> sample-drum-waveform-mid-x: [];
        in-out property <[float]> sample-drum-waveform-mid-y: [];
        in-out property <[float]> sample-drum-waveform-length: [];
        in-out property <[float]> sample-drum-waveform-angle: [];
        // The *source* sample's own waveform (0..1 peaks) and slice
        // cut points (0..1 fractions of the sample), for the slice
        // view -- see `SampleDrumExtra::source_waveform`/
        // `slice_bounds`. Distinct from the live-output waveform
        // above, which is what's actually sounding right now.
        in-out property <[float]> sample-drum-source-waveform: [];
        in-out property <[float]> sample-drum-slice-lowers: [];
        in-out property <[float]> sample-drum-slice-uppers: [];

        in property <bool> scale-visible;
        in property <string> scale-name;
        in property <string> scale-root;
        in property <string> scale-notes;
        in property <[bool]> scale-keys;
        in property <[string]> portal-sources; in property <[string]> portal-targets;
        in property <[float]> portal-amounts; in property <[float]> portal-levels;
        in property <[bool]> portal-enabled; in property <int> portal-cable;
        in property <bool> portal-active; in property <string> portal-status;
        in property <[float]> forge-wave;
        in property <[float]> forge-starts;
        in property <[float]> forge-ends;
        in property <[float]> forge-levels;
        in property <[string]> forge-labels;
        in property <string> forge-name;
        in property <string> forge-status;
        in property <string> forge-mode;
        in property <string> forge-source;
        in property <int> forge-chunk;
        in property <bool> forge-busy;
        in property <bool> forge-recording;
        in property <float> forge-duration;

        // --- Oracle (active-kind == 35): see `OracleExtra`. ---
        in property <string> oracle-patch-name;
        in property <string> oracle-kind-label;
        in property <int> oracle-mode;
        in property <[float]> oracle-node-x;
        in property <[float]> oracle-node-y;
        in property <[float]> oracle-node-w;
        in property <float> oracle-node-h: 12;
        in property <[string]> oracle-node-label;
        in property <[float]> oracle-node-activity;
        in property <[bool]> oracle-node-voice;
        in property <[float]> oracle-edge-mid-x;
        in property <[float]> oracle-edge-mid-y;
        in property <[float]> oracle-edge-length;
        in property <[float]> oracle-edge-angle;
        in property <int> oracle-forward-edges;
        in property <[float]> oracle-scope-mid-x;
        in property <[float]> oracle-scope-mid-y;
        in property <[float]> oracle-scope-length;
        in property <[float]> oracle-scope-angle;
        in property <[int]> oracle-snaps;
        in property <bool> oracle-morph-on;
        in property <float> oracle-morph;
        in property <string> oracle-info;
        in property <string> oracle-status;
        in property <bool> oracle-unstable;
        in property <string> oracle-explain;
        in property <string> oracle-thinking;
        in property <float> oracle-mic-level;
        // --- Pulsar (active-kind == 36): see `PulsarExtra`. ---
        in property <string> pulsar-genre;
        in property <float> pulsar-bpm: 120;
        in property <int> pulsar-slot;
        in property <int> pulsar-playing-slot: -1;
        in property <[bool]> pulsar-slot-filled;
        in property <bool> pulsar-in-fill;
        in property <int> pulsar-bar;
        in property <int> pulsar-bars: 1;
        in property <string> pulsar-pad-mode;
        in property <bool> pulsar-record;
        in property <[string]> pulsar-lane-names;
        in property <int> pulsar-lane;
        in property <[bool]> pulsar-lane-locked;
        in property <[bool]> pulsar-lane-muted;
        in property <[float]> pulsar-lane-flash;
        in property <[float]> pulsar-cell-vel;
        in property <[int]> pulsar-cell-mark;
        in property <int> pulsar-playhead: -1;
        in property <int> pulsar-cursor-lane: -1;
        in property <int> pulsar-cursor-col: -1;
        in property <float> pulsar-swing: 50;
        in property <float> pulsar-peak;
        in property <string> pulsar-status;
        // --- Controller app (active-kind == 39): see `ControllerExtra`. ---
        in property <string> ctl-name;
        in property <bool> ctl-connected;
        in property <string> ctl-map;
        in property <string> ctl-learning;
        in property <[bool]> ctl-buttons;
        in property <[float]> ctl-axes;
        in property <string> ctl-status;
        // The Controls page (active-kind 48): the device diagram.
        in property <[CtlCell]> ctl-cells;
        in property <string> ctl-detail;
        in property <string> ctl-unbound;
        in property <string> ctl-legend;
        callback ctl-touched(int);
        // --- Shared play column (src/play_kit.rs), in place of the list. ---
        in property <bool> pc-active;
        in property <string> pc-layer;
        in property <[string]> pc-dial-labels;
        in property <[string]> pc-dial-values;
        in property <[float]> pc-dial-norms;
        in property <[int]> pc-dial-knobs;
        in property <string> pc-knob2-extra;
        in property <[string]> pc-pad-labels;
        in property <[int]> pc-pad-state;
        in property <float> pc-stick-x;
        in property <float> pc-stick-y;
        in property <string> pc-stick-label;
        in property <float> pc-hand-l;
        in property <float> pc-hand-r;
        in property <string> pc-hand-l-label;
        in property <string> pc-hand-r-label;
        in property <string> pc-line;
        in property <string> pc-status;
        // --- Tinkertone (active-kind == 37): see `TinkertoneExtra`. ---
        in property <[bool]> tt-keys-held;
        in property <int> tt-window;
        in property <bool> tt-bass-layer;
        in property <int> tt-bass-held: -1;
        in property <int> tt-bass-sounding: -1;
        in property <int> tt-preset;
        in property <[string]> tt-preset-tones;
        in property <bool> tt-vibrato;
        in property <bool> tt-sustain;
        in property <string> tt-rhythm;
        in property <float> tt-tempo: 120;
        in property <bool> tt-playing;
        in property <bool> tt-synchro;
        in property <bool> tt-fill;
        in property <string> tt-bass-mode;
        in property <bool> tt-line-rec;
        in property <[int]> tt-line;
        in property <int> tt-line-pos: -1;
        in property <string> tt-chord;
        in property <int> tt-step;
        in property <int> tt-steps: 16;
        in property <int> tt-steps-per-beat: 4;
        in property <int> tt-bar;
        in property <[float]> tt-drum-flash;
        in property <float> tt-volume;
        in property <float> tt-accomp;
        in property <float> tt-peak;
        in property <[float]> filter-xyz;
        in property <[float]> filter-wave;
        in property <string> filter-source;
        in property <string> filter-mode;
        in property <bool> filter-enabled;
        in property <[float]> collection-terrain;
        in property <[float]> collection-visual-lines;
        in property <int> collection-kind;
        in property <[float]> collection-controls;
        in property <[float]> collection-buffer;
        in property <[float]> collection-tracks;
        in property <[float]> collection-voice-phases;
        in property <[float]> collection-notes;
        in property <[float]> collection-genes;
        in property <[string]> collection-library-files;in property <[int]> collection-library-ids;in property <int> collection-library-selected;in property <bool> collection-has-library;in property <bool> collection-library-previewing;
        in property <[string]> collection-files;
        in property <[string]> collection-source-names;
        in property <string> collection-reference;
        in property <string> collection-instrument;
        in property <bool> collection-frozen;
        in property <bool> collection-alternate;

        in property <string> collection-status;
        in property <string> collection-source;
        in property <string> collection-hint;
        in property <[float]> collection-wave;
        in property <[float]> collection-spectrum;
        in property <[float]> collection-levels;
        in property <[bool]> collection-pads;
        in property <float> collection-peak;
        in property <float> collection-rms;
        in property <float> collection-phase;
        in property <float> collection-duration;
        in property <int> collection-step;
        in property <bool> collection-recording;
        in property <bool> collection-playing;
        // --- Retro-specific state (active-kind == 30): the NES's own
        // real rendered frame, straight from `tetanes_core` -- see
        // `RetroExtra`. ---
        // --- Atlas (active-kind == 42): see `AtlasExtra`. ---
        in property <string> atlas-name;
        in property <string> atlas-category;
        in property <string> atlas-description;
        in property <string> atlas-index;
        in property <[string]> atlas-macro-names;
        in property <[float]> atlas-macro-values;
        in property <[bool]> atlas-macro-used;
        in property <float> atlas-morph;
        in property <int> atlas-states: 1;
        in property <string> atlas-morph-label;
        in property <bool> atlas-spectrum-view: true;
        in property <[float]> atlas-spectrum;
        in property <[float]> atlas-scope-mid-x;
        in property <[float]> atlas-scope-mid-y;
        in property <[float]> atlas-scope-length;
        in property <[float]> atlas-scope-angle;
        in property <string> atlas-voices;
        in property <float> atlas-load;
        in property <string> atlas-depth;
        in property <string> atlas-status;
        // --- Grid (active-kind == 41): a monospace text panel ---
        in property <string> rove-kicker;
        in property <string> rove-title;
        in property <string> rove-layer;
        in property <string> rove-trace-path;
        in property <string> rove-fill-path;
        in property <string> rove-dim-path;
        in property <float> rove-fill-alpha: 0.85;
        in property <int> rove-picture-height: 160;
        in property <bool> rove-tall: false;
        in property <int> rove-picture-width: 760;
        in property <bool> rove-split: false;
        in property <string> rove-action: "";
        callback rove-action-pressed();
        in property <image> rove-screen;
        in property <bool> rove-screen-shown: false;
        // The app's own screen filling the panel (O&C, norns): a tap leaves it.
        in-out property <bool> rove-full: false;
        in property <bool> rove-surface: false;
        callback surface-touched(float, float, bool);
        in property <string> rove-accent-path;
        in property <[color]> rove-leds;
        in property <int> rove-led-active;
        in property <[string]> rove-led-labels;
        in property <string> rove-tag-left;
        in property <string> rove-tag-right;
        in property <[string]> rove-dial-labels;
        in property <[string]> rove-dial-values;
        in property <[string]> rove-dial-subs;
        in property <[float]> rove-dial-norms;
        in property <[int]> rove-dial-focus;
        in property <string> rove-footer;
        in property <float> rove-level;
        in property <string> rove-level-text;
        in property <string> grid-caption;
        in property <string> grid-title;
        in property <[string]> grid-cells;
        in property <[float]> grid-col-x;
        in property <int> grid-cols: 1;
        in property <int> grid-rows;
        in property <int> grid-highlight: -1;
        in property <string> grid-footer;
        in property <float> grid-meter: -1;
        // --- Norns (active-kind == 40): the script's own screen ---
        in property <image> norns-frame;
        in property <string> norns-title;
        in property <string> norns-mode;
        in property <string> norns-status;
        in property <float> norns-peak;
        in-out property <string> retro-console-name: "NES";
        in-out property <[string]> retro-consoles;
        in-out property <string> retro-rom-name: "";
        in-out property <bool> retro-running: false;
        in-out property <bool> retro-menu-visible: true;
        in-out property <string> retro-status: "";
        in-out property <image> retro-frame;
        in-out property <bool> retro-touch-visible: false;
        in-out property <[int]> retro-touch-codes;
        in-out property <[string]> retro-touch-labels;
        in-out property <[int]> retro-touch-rects;
        in-out property <[bool]> retro-touch-down;
        // A Kids app's own full screen (active-kind 43).
        in-out property <image> screen-frame;
        in property <float> frame-width: 640;
        in property <float> frame-height: 360;
        in property <string> retro-loaded-name;
        in property <int> retro-rom-count;
        in property <bool> retro-has-frame;

        // --- Visualizer-specific state (active-kind == 28): the
        // real analyzer readout (scene-kind == 0) or one of the two
        // audio-reactive pixel-art scenes (see `VisualizerExtra`). ---
        in-out property <int> visualizer-mode-kind: 0;
        in-out property <string> visualizer-mode-name: "";
        in-out property <[float]> visualizer-spectrum: [];
        in-out property <[float]> visualizer-waveform-mid-x: [];
        in-out property <[float]> visualizer-waveform-mid-y: [];
        in-out property <[float]> visualizer-waveform-length: [];
        in-out property <[float]> visualizer-waveform-angle: [];
        in-out property <float> visualizer-peak-level: 0;
        in-out property <float> visualizer-rms-level: 0;
        in-out property <string> visualizer-pitch-name: "--";
        in-out property <int> visualizer-scene-kind: 0;
        in-out property <string> visualizer-scene-name: "Off";
        in-out property <float> visualizer-bass-level: 0;
        in-out property <float> visualizer-treble-level: 0;
        in-out property <float> visualizer-beat-pulse: 0;
        in-out property <float> visualizer-car-x: 0;
        in-out property <bool> visualizer-cat-paw-left: true;
        in-out property <bool> visualizer-monitor-on: false;

        // --- Real engine-load readout (Settings > Show CPU Usage) --
        // see `MixBus::load`'s own doc comment for exactly what this
        // measures (this simulator's own real processing cost versus
        // real-time, not a cycle-accurate STM32H7 model). ---
        in-out property <bool> cpu-visible: false;
        in-out property <float> cpu-load-pct: 0;

        // Re-exposed so Rust can hook them: callbacks/properties
        // declared on the inherited `DeviceFrame` aren't automatically
        // visible to this component's own generated Rust API.
        out property <length> live-display-width: root.display-width;
        out property <length> live-display-height: root.display-height;
        out property <length> live-display-x: root.display-x;
        out property <length> live-display-y: root.display-y;
        // Only increase row capacity where the shared panel can actually fit it.
        // Fixed bespoke panels retain their own row contract.
        out property <int> live-menu-row-capacity: root.rk3588-mode && root.body-height >= 425px && root.active-kind == 0 && !root.flavour-list && !root.tape-list && !root.crt-list && !root.pc-active ? 6 : 5;
        out property <int> live-home-row-capacity: root.rk3588-mode && root.body-height >= 425px ? 7 : 6;
        callback pad-toggled(int, bool);
        pad-pressed(i, down) => { root.pad-toggled(i, down); }
        callback knob1-clicked();
        callback knob2-clicked();
        knob1-pressed => { root.knob1-clicked(); }
        knob2-pressed => { root.knob2-clicked(); }
        callback f-clicked(int);
        f-pressed(i) => { root.f-clicked(i); }
        callback f-down(int, bool);
        f-held(i, down) => { root.f-down(i, down); }
        // The Deck: hold HOME and the 16 pads are app slots (8 pinned, 8 recent). It stays open until an app is picked or HOME is pressed again.
        in-out property <bool> deck-open: false;
        // The ASSIGN sheet (src/assign.rs, docs/ASSIGN.md): which control moves which parameter.
        in-out property <bool> assign-open: false;
        in-out property <bool> assign-avail: false;
        in-out property <bool> assign-glow: false;
        assign-available: root.assign-avail;
        assign-lit: root.assign-glow;
        callback assign-chip();
        assign-pressed => { root.assign-chip(); }
        in-out property <bool> assign-learning: false;
        in-out property <string> assign-learn-text: "";
        in-out property <string> assign-title: "";
        in-out property <string> assign-status: "";
        in-out property <bool> assign-default: true;
        in-out property <bool> assign-spring-only: false;
        in-out property <int> assign-focus: 0;
        in-out property <[string]> assign-src-names: [];
        in-out property <[string]> assign-src-sums: [];
        in-out property <[float]> assign-src-pos: [];
        in-out property <[bool]> assign-src-bi: [];
        in-out property <int> assign-sel-src: 0;
        in-out property <string> assign-src-live: "";
        in-out property <string> assign-src-help: "";
        in-out property <[string]> assign-slot-targets: [];
        in-out property <[string]> assign-slot-values: [];
        in-out property <[float]> assign-slot-norms: [];
        in-out property <[int]> assign-slot-amounts: [];
        in-out property <[string]> assign-slot-curves: [];
        in-out property <[string]> assign-slot-modes: [];
        in-out property <[bool]> assign-slot-stale: [];
        in-out property <int> assign-sel-slot: 0;
        in-out property <bool> assign-can-add: true;
        in-out property <bool> assign-picker-open: false;
        in-out property <string> assign-pick-title: "";
        in-out property <[string]> assign-pick-names: [];
        in-out property <[string]> assign-pick-values: [];
        in-out property <[float]> assign-pick-norms: [];
        in-out property <[bool]> assign-pick-ok: [];
        in-out property <int> assign-pick-cur: -1;
        in-out property <int> assign-pick-sel: 0;
        callback assign-src(int);
        callback assign-slot(int);
        callback assign-pick-open(int);
        callback assign-pick(int);
        callback assign-amount(int, int);
        callback assign-step(int, int);
        callback assign-curve(int);
        callback assign-mode(int);
        callback assign-learn(int);
        callback assign-remove(int);
        callback assign-btn(int);
        callback assign-meter(float, bool);
        callback assign-cancel();
        // The preset sheet (src/presets, docs/PRESETS.md): one browser over every app that has presets.
        // The COLOUR sheet (src/colour_sheet.rs, docs/THEME.md): the highlight colour of the app on screen. FOLLOW, 12 swatches,
        // a hue track and a brightness track, every change live on the app behind it. Rows are 48 px tall, text 14 px or more.
        in-out property <bool> colour-open: false;
        in-out property <string> colour-title: "";
        in-out property <string> colour-note: "";
        in-out property <string> colour-hex: "";
        in-out property <bool> colour-following: true;
        in-out property <int> colour-focus: 1;
        in-out property <int> colour-swatch: -1;
        in-out property <float> colour-hue: 0;
        in-out property <float> colour-bright: 1;
        in-out property <color> colour-now: #FFFFFF;
        in-out property <color> colour-on: #000000;
        in-out property <[color]> colour-swatches: [];
        in-out property <[color]> colour-hue-strip: [];
        callback colour-follow();
        callback colour-pick(int);
        callback colour-hue-set(float);
        callback colour-bright-set(float);
        callback colour-close();
        in-out property <bool> preset-open: false;
        in-out property <string> preset-title: "";
        in-out property <[string]> preset-chips: [];
        in-out property <int> preset-chip-sel: 0;
        in-out property <[string]> preset-names: [];
        in-out property <[string]> preset-cats: [];
        in-out property <[bool]> preset-current: [];
        in-out property <[bool]> preset-fav: [];
        in-out property <[bool]> preset-user: [];
        in-out property <[bool]> preset-broken: [];
        in-out property <bool> preset-can-manage: false;
        in-out property <bool> preset-confirm: false;
        in-out property <int> preset-selected: -1;
        in-out property <string> preset-letter: "ANY";
        in-out property <string> preset-page: "";
        in-out property <string> preset-note: "";
        in-out property <bool> preset-selected-fav: false;
        callback preset-row(int);
        callback preset-star(int);
        callback preset-chip(int);
        callback preset-btn(int);
        // Hold a Rove dial: the mod sheet.
        in-out property <[float]> rove-dial-mod: [];
        in-out property <[float]> rove-dial-mod-now: [];
        in-out property <bool> mod-open: false;
        in-out property <string> mod-title: "";
        in-out property <string> mod-note: "";
        in-out property <[string]> mod-rows: [];
        in-out property <[string]> mod-values: [];
        in-out property <int> mod-sel: 0;
        callback rove-dial-held(int);
        callback mod-row-picked(int);
        callback mod-row-edited(int, int);
        callback mod-remove();
        callback mod-close();
        in-out property <string> mod-next-label: "";
        callback mod-next();
        in-out property <[string]> deck-names: [];
        in-out property <[bool]> deck-pinned: [];
        in-out property <int> deck-current: -1;
        in-out property <int> deck-pressed: -1;
        callback deck-picked(int);
        callback deck-pin(int);
        in-out property <angle> live-knob1-angle <=> self.knob1-angle;
        in-out property <angle> live-knob2-angle <=> self.knob2-angle;
        in-out property <[color]> live-pad-colors: [
            #232323, #232323, #232323, #232323,
            #232323, #232323, #232323, #232323,
            #232323, #232323, #232323, #232323,
            #232323, #232323, #232323, #232323,
        ];
        pad-colors: root.live-pad-colors;

        if root.gpu-lab-active : GpuLabPanel {
            x: 0px; y: 0px; width: root.display-width; height: root.body-height;
            scene <=> root.gpu-lab-scene;
            quality <=> root.gpu-lab-quality;
            paused <=> root.gpu-lab-paused;
            capped <=> root.gpu-lab-cap;
            demo <=> root.gpu-lab-demo;
            intensity <=> root.gpu-lab-intensity;
            zoom <=> root.gpu-lab-zoom;
            palette <=> root.gpu-lab-palette;
            picture: root.gpu-lab-image;
            stats: root.gpu-lab-stats;
            target-spec: root.gpu-lab-target;
            host-spec: root.gpu-lab-host;
        }
        if root.milk-active : MilkPanel {
            x: 0px; y: 0px; width: root.display-width; height: root.body-height;
            state: root.milk-state; preview-a: root.milk-preview-a; preview-b: root.milk-preview-b; mix: root.milk-mix; fx-values: root.milk-fx; mod-values: root.milk-mod-values; video-preview: root.milk-video-preview; video-opacity: root.milk-video-opacity; generator-values: root.milk-generator-values; demo-level: root.milk-demo-level;
            action(i,v) => { root.milk-action(i,v); }
        }
        if root.liquid-active && !root.liquid-advanced : LiquidPanel {
            x:0px; y:0px; width:root.display-width; height:root.body-height;
            state:root.liquid-state; values:root.liquid-values; preview:root.liquid-preview;
            portrait:root.liquid-portrait; rotation-available:root.rk3588-screen-only;
            rotate(tall)=>{root.liquid-portrait=tall;root.liquid-rotate(tall);}
            action(i,v) => { root.liquid-action(i,v); }
            drip(x,y) => { root.liquid-drip(x,y); }
            pressure(kind,x,y) => { root.liquid-drip(kind == 1 ? 2.0 + x : kind == 2 ? 4.0 + x : 6.0,y); }
            advanced => { root.liquid-advanced = true; }
        }
        if root.psyche-active : PsychePanel {
            x:0px; y:0px; width:root.display-width; height:root.body-height;
            state:root.psyche-state; values:root.psyche-values; preview:root.psyche-preview; portrait:root.psyche-portrait;
            action(i,v)=>{root.psyche-action(i,v);}
            touch-image(x,y)=>{root.psyche-touch(x,y);}
            rotate(v)=>{root.psyche-portrait=v;root.psyche-action(34,v?1.0:0.0);root.psyche-rotate(v);}
        }
        if root.dj-active : DjPanel {
            x:0px; y:0px; width:root.display-width; height:root.body-height;
            state:root.dj-state; values:root.dj-values; waveform:root.dj-wave; images:root.dj-images; cues:root.dj-cues; portrait:root.dj-portrait;
            action(i,v)=>{root.dj-action(i,v);}
            rotate(v)=>{root.dj-portrait=v;root.dj-rotate(v);}
        }
        if root.busker-active : BuskerPanel {
            x:0px; y:0px; width:root.display-width; height:root.body-height;
            text:root.busker-text; num:root.busker-num; picker:root.busker-picker;
            clock:root.busker-text[32]; part:Math.round(root.busker-num[48]); scene:Math.round(root.busker-num[49]);
            portrait:root.busker-portrait;
            action(i,v)=>{root.busker-action(i,v);}
            rotate(v)=>{root.busker-portrait=v;root.busker-rotate(v);}
        }
        if root.host-return-label != "" && !root.on-home : Rectangle {
            x:root.display-width - 168px; y:6px; width:160px; height:40px; border-radius:20px; background:#ffb300;
            Text { text:root.host-return-label; color:#000000; font-size:16px; font-weight:700; horizontal-alignment:center; vertical-alignment:center; }
            TouchArea { clicked => { root.host-return(); } }
        }
        if !root.splash-active && !root.gpu-lab-active && !root.milk-active && !root.dj-active && !root.busker-active && !root.psyche-active && (!root.liquid-active || root.liquid-advanced) : Rectangle {
        HorizontalLayout {
            // Retro's full-screen game view needs the video edge to
            // edge, not just chrome-free -- see `hide-chrome`'s doc
            // comment for the rest of this same fullscreen path.
            property <bool> retro-fullscreen: !root.on-home && ((root.active-kind == 30 && !root.retro-menu-visible) || (root.active-kind == 43 || root.active-kind == 44 || root.active-kind == 45 || root.active-kind == 51));
            // A flavoured Rove screen or Mixer draws its own full-bleed surface (see docs/APP_FLAVOURS.md).
            property <bool> flavour-mine: !root.on-home && root.active-kind == 0 && (root.tape-list || root.crt-list);
            property <bool> flavour-body: !root.on-home && root.flavour.on && ((root.active-kind == 47 && !(root.rove-full && root.rove-screen-shown)) || root.active-kind == 22 || (root.active-kind == 52 && root.flavour.on) || (root.active-kind == 53 && root.flavour.on) || (root.active-kind == 54 && root.flavour.on) || (root.active-kind == 55 && root.flavour.on) || (root.active-kind == 0 && root.flavour-list) || (root.active-kind == 31 && root.hunter-menu));
            padding-left: self.retro-fullscreen || self.flavour-body || self.flavour-mine ? 0px : 18px;
            padding-right: self.retro-fullscreen || self.flavour-body || self.flavour-mine ? 0px : 18px;
            padding-top: self.retro-fullscreen || self.flavour-body || self.flavour-mine ? 0px : 4px;
            spacing: self.retro-fullscreen ? 0px : 20px;

            if root.on-home && root.play-view == 5 : MapPanel {
                width: parent.width - 36px;
                tabs: root.map-tabs; tab-sel: root.map-tab-sel; boxes: root.map-boxes; cables: root.map-cables;
                zoom-title: root.map-zoom-title; zoom-rows: root.map-zoom-rows; zoom-sub: root.map-zoom-sub; zoom-mini: root.map-zoom-mini; zoom-focus-y: root.map-zoom-focus-y; zoom-focus-h: root.map-zoom-focus-h; zoom-focus-col: root.map-zoom-focus-col; zoom-content-l: root.map-zoom-content-l; zoom-scroll-l <=> root.map-zoom-scroll-l; choices-title: root.map-choices-title; choices: root.map-choices; choice-focus: root.map-choice-focus; preview: root.map-preview; preview-kind: root.map-preview-kind; status: root.map-status; guide: root.map-guide; guide-level: root.map-guide-level; guide-rows: root.map-guide-rows; zoom: root.map-zoom; tab-scroll <=> root.map-tab-scroll;
                accent: root.accent; ink: root.live-ink; paper: root.live-bg;
                tab-picked(i) => { root.map-tab-picked(i); } rename => { root.map-rename(); } delete-patch => { root.map-delete-patch(); }
                auto-route: root.map-auto-route; auto-route-toggle => { root.map-auto-route-toggle(); } new-patch => { root.map-new-patch(); } new-held => { root.map-new-held(); } all-show => { root.map-all-show(); } all-close => { root.map-all-close(); }
                all-tapped(i) => { root.map-all-tapped(i); } all-act(k) => { root.map-all-act(k); } all-chip-picked(i) => { root.map-all-chip-picked(i); } all-sort-next => { root.map-all-sort-next(); }
                all-open: root.map-all-open; all-cards: root.map-all-cards; all-chips: root.map-all-chips; all-chip: root.map-all-chip; all-sort: root.map-all-sort; all-count: root.map-all-count; all-focus: root.map-all-focus;
                palette-open: root.map-palette-open; palette-cats: root.map-palette-cats; palette-cat: root.map-palette-cat; palette-rows: root.map-palette-rows; palette-focus: root.map-palette-focus;
                bus-open: root.map-bus-open; bus-wired: root.map-bus-wired; bus-title: root.map-bus-title; bus-src: root.map-bus-src; bus-tgt: root.map-bus-tgt; bus-wires: root.map-bus-wires;
                bus-col: root.map-bus-col; bus-src-focus: root.map-bus-src-focus; bus-tgt-focus: root.map-bus-tgt-focus; bus-wire-focus: root.map-bus-wire-focus; zoom-focus: root.map-zoom-focus; selecting: root.map-selecting;
                wm-open: root.map-wm-open; wm-title: root.map-wm-title; wm-rows: root.map-wm-rows; wm-focus: root.map-wm-focus; wm-x: root.map-wm-x; wm-y: root.map-wm-y; wm-w: root.map-wm-w; wm-h: root.map-wm-h;
                wire-delete(i) => { root.map-wire-delete(i); } wire-row-focus(i) => { root.map-wire-row-focus(i); } wire-close => { root.map-wire-close(); }
                palette-cat-picked(i) => { root.map-palette-cat-picked(i); } palette-picked(i) => { root.map-palette-picked(i); } palette-cancel => { root.map-palette-cancel(); }
                bus-src-tapped(i) => { root.map-bus-src-tapped(i); } bus-tgt-tapped(i) => { root.map-bus-tgt-tapped(i); } bus-wire-tapped(i) => { root.map-bus-wire-tapped(i); }
                bus-wire-depth(i, d) => { root.map-bus-wire-depth(i, d); } bus-wire-invert(i) => { root.map-bus-wire-invert(i); } bus-wire-remove(i) => { root.map-bus-wire-remove(i); } bus-cancel => { root.map-bus-cancel(); }
                pointer(k, x, y) => { root.map-pointer(k, x, y); } wheel(x, y, d) => { root.map-wheel(x, y, d); } pinch-start => { root.map-pinch-start(); } pinch(x, y, sc) => { root.map-pinch(x, y, sc); }
                zoom-step(d) => { root.map-zoom-step(d); } zoom-fit => { root.map-zoom-fit(); } resized(w, h) => { root.map-resized(w, h); }
                zoom-back => { root.map-zoom-back(); } open-app => { root.map-open-app(); } row-tapped(i) => { root.map-row-tapped(i); } row-held(i) => { root.map-row-held(i); } row-picked(i) => { root.map-row-picked(i); } row-slid(i, f) => { root.map-row-slid(i, f); }
                choice-picked(i) => { root.map-choice-picked(i); } choices-cancel => { root.map-choices-cancel(); }
            }
            if root.on-home && root.home-tiles && root.play-view == 0 : HomeTiles {
                width: parent.width - 36px;
                pad: 0px;
                selected: root.home-tile;
                accent: root.accent;
                ink: root.live-ink;
                paper: root.live-bg;
                picked(i) => { root.home-tile-picked(i); }
                focused(i) => { root.home-tile-focused(i); }
            }
            // The layout is taller than the visible body (the bar below sits over it), so the panel takes the body's own height.
            if root.on-home && !root.home-tiles && root.launcher-style != 0 : VerticalLayout {
                width: parent.width - 36px; alignment: start;
                StyleLauncher {
                    height: root.body-height - 4px;
                    prims: root.style-prims;
                    pointer(k, x, y) => { root.style-pointer(k, x, y); }
                    wheel(x, y) => { root.style-wheel(x, y); }
                    resized(w, h) => { if !root.snap-launcher { root.style-resized(w, h); } }
                }
            }
            if root.on-home && !root.home-tiles && root.launcher-style == 0 : LauncherPanel {
                width: parent.width - 36px; native-wide: root.rk3588-mode && root.display-width >= 950px;
                names:root.home-names;ids:root.home-ids;running:root.home-running;selected:root.home-selected;
                offset:root.home-offset;scroll-to(p)=>{root.home-scroll-to(p);}
                category:root.home-category;total:root.home-total;count:root.home-count;above:root.home-more-above;below:root.home-more-below;
                title:root.home-title;description:root.home-description;family:root.home-family;
                detail-icon:root.home-icon;detail-has-icon:root.home-icon-ok;
                preview:root.home-preview;has-preview:root.home-preview-ok;preview-accent:root.home-preview-accent;
                find-open:root.home-find-open;find-query:root.home-find-query;
                find-toggle=>{root.home-find-open=!root.home-find-open;}
                find-key(k)=>{if k=="DONE"{root.home-find-open=false;}else{root.home-find-key(k);}}
                tour=>{root.home-tour();}
                category-picked(i)=>{root.home-category-picked(i);} open-app(i)=>{root.home-open(i);}
            }
            // Anemone keeps its dedicated orbital layout; all other apps use
            // the shared parameter rail with their own ink, paper, and accent.
            if !root.on-home && !(root.active-kind == 0 && root.flavour-list) && root.active-kind != 47 && root.active-kind != 22 && root.active-kind != 29 && root.active-kind != 31 && root.active-kind != 32 && root.active-kind != 30 && root.active-kind != 25 && root.active-kind != 33 && root.active-kind != 34 && root.active-kind != 43 && root.active-kind != 44 && root.active-kind != 45 && root.active-kind != 51 && root.active-kind != 52 && root.active-kind != 53 && root.active-kind != 54 && root.active-kind != 55 && root.active-kind != 48 && root.active-kind != 49 && root.active-kind != 50 && !root.pc-active && !(root.active-kind == 0 && (root.tape-list || root.crt-list)) && !root.crt-narrow : ParamListColumn {
                width: root.active-kind == 0 ? parent.width - 36px : max(278px, (root.display-width - 56px) * 0.48);
                wide: root.active-kind == 0;
                row-names: root.row-names;
                row-values: root.row-values;
                row-is-group: root.row-is-group;
                row-levels: root.row-levels;
                row-kinds: root.row-kinds;
                row-counts: root.row-counts;
                touching <=> root.menu-touching;
                selected-row: root.selected-row;
                more-above: root.more-above;
                more-below: root.more-below;
                accent: root.accent;
                ink: root.live-ink;
                instrument-style: true;
                row-picked(i) => { root.parameter-touched(i, 0); }
                row-adjusted(i, delta) => { root.parameter-touched(i, delta); }
                row-slid(i, f) => { root.menu-slid(i, f); }
                total: root.menu-total; top: root.menu-top; window-rows: root.menu-visible;
                scroll-to(f) => { root.menu-scroll-to(f); }
                page-picked(n) => { root.menu-page-picked(n); }
                paper: root.live-bg;
            }

            if !root.on-home && root.active-kind == 0 && root.flavour-list && !root.pc-active : FlavourListPanel {
                horizontal-stretch: 1; f: root.flavour; app: root.active-app-name;
                row-names: root.row-names; row-values: root.row-values; row-is-group: root.row-is-group; row-levels: root.row-levels;
                row-kinds: root.row-kinds; row-counts: root.row-counts;
                touching <=> root.menu-touching;
                selected-row: root.selected-row;
                row-picked(i) => { root.parameter-touched(i, 0); }
                row-adjusted(i, delta) => { root.parameter-touched(i, delta); }
                row-slid(i, f) => { root.menu-slid(i, f); }
                total: root.menu-total; top: root.menu-top; window-rows: root.menu-visible;
                scroll-to(f) => { root.menu-scroll-to(f); }
                page-picked(n) => { root.menu-page-picked(n); }
            }

            if !root.on-home && root.pc-active && root.active-kind != 47 && root.active-kind != 29 && root.active-kind != 31 && root.active-kind != 32 && root.active-kind != 30 && root.active-kind != 25 && root.active-kind != 33 && root.active-kind != 34 && root.active-kind != 43 && root.active-kind != 44 && root.active-kind != 51 && root.active-kind != 52 && root.active-kind != 53 && root.active-kind != 54 && root.active-kind != 55 : PlayColumn {
                width: max(278px, (root.display-width - 56px) * 0.48);
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                layer: root.pc-layer;
                dial-edited(i, delta) => { root.play-dial-edited(i, delta); }
                pad-pressed(i,down) => { root.pad-toggled(i,down); }
                layer-pressed => { root.f-clicked(1); }
                menu-pressed => { root.r1-presses += 1; }
                stick-moved(x,y) => { root.live-stick-x = x; root.live-stick-y = y; }
                hand-moved(i,value) => { if i == 0 {root.live-hand-l = value;} else {root.live-hand-r = value;} }
                dial-labels: root.pc-dial-labels; dial-values: root.pc-dial-values; dial-norms: root.pc-dial-norms; dial-knobs: root.pc-dial-knobs;
                knob2-extra: root.pc-knob2-extra;
                pad-labels: root.pc-pad-labels; pad-state: root.pc-pad-state;
                stick-x: root.pc-stick-x; stick-y: root.pc-stick-y; stick-label: root.pc-stick-label;
                hand-l: root.pc-hand-l; hand-r: root.pc-hand-r; hand-l-label: root.pc-hand-l-label; hand-r-label: root.pc-hand-r-label;
                line: root.pc-line; status: root.pc-status;
            }
            if !root.on-home && root.active-kind == 47 && root.rove-full && root.rove-screen-shown : Rectangle {
                width: parent.width - 36px; background: root.live-bg;
                Image { width: 100%; height: 100%; source: root.rove-screen; image-fit: contain; image-rendering: pixelated; }
                Rectangle {
                    x: parent.width - 70px; y: 6px; width: 62px; height: 28px; border-radius: 4px; border-width: 1px; border-color: root.live-ink.with-alpha(0.35);
                    Text { text: "EXIT"; color: root.live-ink; font-family: "JetBrains Mono"; font-size: 12px; horizontal-alignment: center; vertical-alignment: center; }
                }
                TouchArea { clicked => { root.rove-full = false; } }
            }
            if !root.on-home && root.active-kind == 47 && !(root.rove-full && root.rove-screen-shown) && !root.flavour.on : RoveScreen {
                width: parent.width - 36px;
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                kicker: root.rove-kicker; title: root.rove-title; layer: root.rove-layer;
                trace-path: root.rove-trace-path; fill-path: root.rove-fill-path; dim-path: root.rove-dim-path; pads: root.live-pad-colors; fill-alpha: root.rove-fill-alpha; accent-path: root.rove-accent-path; leds: root.rove-leds; led-active: root.rove-led-active; tag-left: root.rove-tag-left; tag-right: root.rove-tag-right;
                dial-labels: root.rove-dial-labels; dial-values: root.rove-dial-values; dial-subs: root.rove-dial-subs; hint: root.hint-text; action: root.rove-action; dial-norms: root.rove-dial-norms; dial-focus: root.rove-dial-focus;
                footer: root.rove-footer; level: root.rove-level; level-text: root.rove-level-text;
                picture-height: root.rove-picture-height; tall: root.rove-tall; picture-width: root.rove-picture-width; split: root.rove-split; screen: root.rove-screen; screen-shown: root.rove-screen-shown; surface: root.rove-surface;
                dial-mod: root.rove-dial-mod; dial-mod-now: root.rove-dial-mod-now; mod-open: root.mod-open; mod-title: root.mod-title; mod-note: root.mod-note; mod-rows: root.mod-rows; mod-values: root.mod-values; mod-sel: root.mod-sel; mod-next-label: root.mod-next-label;
                dial-held(i) => { root.rove-dial-held(i); }
                mod-row-picked(i) => { root.mod-row-picked(i); }
                mod-row-edited(i, d) => { root.mod-row-edited(i, d); }
                mod-next => { root.mod-next(); }
                mod-remove => { root.mod-remove(); }
                mod-close => { root.mod-close(); }
                surface-touched(x, y, p) => { root.surface-touched(x, y, p); }
                full-pressed => { root.rove-full = true; }
                action-pressed => { root.rove-action-pressed(); }
                dial-edited(i, delta) => { root.play-dial-edited(i, delta); }
                layer-pressed => { root.f-clicked(1); }
                menu-pressed => { root.r1-presses += 1; }
            }
            if !root.on-home && root.active-kind == 47 && !(root.rove-full && root.rove-screen-shown) && root.flavour.on : FlavourScreen {
                flavour: root.flavour;
                horizontal-stretch: 1;
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                kicker: root.rove-kicker; title: root.rove-title; layer: root.rove-layer;
                trace-path: root.rove-trace-path; fill-path: root.rove-fill-path; dim-path: root.rove-dim-path; pads: root.live-pad-colors; fill-alpha: root.rove-fill-alpha; accent-path: root.rove-accent-path; leds: root.rove-leds; led-active: root.rove-led-active; led-labels: root.rove-led-labels; tag-left: root.rove-tag-left; tag-right: root.rove-tag-right;
                dial-labels: root.rove-dial-labels; dial-values: root.rove-dial-values; dial-subs: root.rove-dial-subs; hint: root.hint-text; action: root.rove-action; dial-norms: root.rove-dial-norms; dial-focus: root.rove-dial-focus;
                footer: root.rove-footer; level: root.rove-level; level-text: root.rove-level-text;
                picture-height: root.rove-picture-height; tall: root.rove-tall; picture-width: root.rove-picture-width; split: root.rove-split; screen: root.rove-screen; screen-shown: root.rove-screen-shown; surface: root.rove-surface;
                dial-mod: root.rove-dial-mod; dial-mod-now: root.rove-dial-mod-now; mod-open: root.mod-open; mod-title: root.mod-title; mod-note: root.mod-note; mod-rows: root.mod-rows; mod-values: root.mod-values; mod-sel: root.mod-sel; mod-next-label: root.mod-next-label;
                dial-held(i) => { root.rove-dial-held(i); }
                mod-row-picked(i) => { root.mod-row-picked(i); }
                mod-row-edited(i, d) => { root.mod-row-edited(i, d); }
                mod-next => { root.mod-next(); }
                mod-remove => { root.mod-remove(); }
                mod-close => { root.mod-close(); }
                surface-touched(x, y, p) => { root.surface-touched(x, y, p); }
                full-pressed => { root.rove-full = true; }
                action-pressed => { root.rove-action-pressed(); }
                dial-edited(i, delta) => { root.play-dial-edited(i, delta); }
                layer-pressed => { root.f-clicked(1); }
                menu-pressed => { root.r1-presses += 1; }
            }
            if !root.on-home && root.active-kind == 39 && !root.flavour.on : ControllerPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                pad-name: root.ctl-name; connected: root.ctl-connected; map: root.ctl-map; learning: root.ctl-learning;
                buttons: root.ctl-buttons; axes: root.ctl-axes; status: root.ctl-status;
            }
            if !root.on-home && root.active-kind == 39 && root.flavour.on : FlavourControllerPanel {
                width: max(306px, (root.display-width - 56px) * 0.52); f: root.flavour;
                pad-name: root.ctl-name; connected: root.ctl-connected; map: root.ctl-map; learning: root.ctl-learning;
                buttons: root.ctl-buttons; axes: root.ctl-axes; status: root.ctl-status;
            }
            if !root.on-home && root.active-kind == 48 : ControlsPanel {
                width: parent.width - 36px;
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                cells: root.ctl-cells; detail: root.ctl-detail; unbound: root.ctl-unbound; legend: root.ctl-legend; status: root.ctl-status; learning: root.ctl-learning;
                cell-tapped(i) => { root.ctl-touched(i); }
            }
            if !root.on-home && root.active-kind == 42 : AtlasPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                ink: root.live-ink; accent: root.accent;
                caption: "ATLAS / META-SYNTH";
                name: root.atlas-name; category: root.atlas-category; description: root.atlas-description; index: root.atlas-index;
                macro-names: root.atlas-macro-names; macro-values: root.atlas-macro-values; macro-used: root.atlas-macro-used;
                morph: root.atlas-morph; states: root.atlas-states; morph-label: root.atlas-morph-label;
                spectrum-view: root.atlas-spectrum-view; spectrum: root.atlas-spectrum;
                scope-mid-x: root.atlas-scope-mid-x; scope-mid-y: root.atlas-scope-mid-y; scope-length: root.atlas-scope-length; scope-angle: root.atlas-scope-angle;
                voices: root.atlas-voices; load: root.atlas-load; depth: root.atlas-depth; status: root.atlas-status;
            }
                        if !root.on-home && root.active-kind == 0 && root.tape-list && !root.pc-active : TapeList {
                horizontal-stretch: 1; f: root.flavour; app: root.active-app-name;
                row-names: root.row-names; row-values: root.row-values; row-is-group: root.row-is-group; row-levels: root.row-levels;
                row-kinds: root.row-kinds; row-counts: root.row-counts;
                touching <=> root.menu-touching;
                selected-row: root.selected-row;
                row-picked(i) => { root.parameter-touched(i, 0); }
                row-adjusted(i, delta) => { root.parameter-touched(i, delta); }
                row-slid(i, f) => { root.menu-slid(i, f); }
                total: root.menu-total; top: root.menu-top; window-rows: root.menu-visible;
                page-picked(n) => { root.menu-page-picked(n); }
            }
            if !root.on-home && root.active-kind == 0 && root.crt-list && !root.pc-active : CrtList {
                horizontal-stretch: 1; wide: true; f: root.flavour; app: root.active-app-name;
                row-names: root.row-names; row-values: root.row-values; row-is-group: root.row-is-group; row-levels: root.row-levels;
                row-kinds: root.row-kinds; row-counts: root.row-counts;
                touching <=> root.menu-touching;
                selected-row: root.selected-row;
                row-picked(i) => { root.parameter-touched(i, 0); }
                row-adjusted(i, delta) => { root.parameter-touched(i, delta); }
                row-slid(i, f) => { root.menu-slid(i, f); }
                total: root.menu-total; top: root.menu-top; window-rows: root.menu-visible;
                page-picked(n) => { root.menu-page-picked(n); }
            }
            if !root.on-home && root.crt-narrow && !root.pc-active : CrtList {
                width: max(278px, (root.display-width - 56px) * 0.48); wide: false; f: root.flavour; app: root.active-app-name;
                more-above: root.more-above; more-below: root.more-below;
                row-names: root.row-names; row-values: root.row-values; row-is-group: root.row-is-group; row-levels: root.row-levels;
                row-kinds: root.row-kinds; row-counts: root.row-counts;
                touching <=> root.menu-touching;
                selected-row: root.selected-row;
                row-picked(i) => { root.parameter-touched(i, 0); }
                row-adjusted(i, delta) => { root.parameter-touched(i, delta); }
                row-slid(i, f) => { root.menu-slid(i, f); }
                total: root.menu-total; top: root.menu-top; window-rows: root.menu-visible;
                page-picked(n) => { root.menu-page-picked(n); }
            }
            if !root.on-home && root.active-kind == 41 && root.crt-narrow : CrtGridPanel {
                width: max(306px, (root.display-width - 56px) * 0.52); f: root.flavour;
                caption: root.grid-caption; title: root.grid-title; cells: root.grid-cells; cols: root.grid-cols; col-x: root.grid-col-x; rows: root.grid-rows;
                highlight: root.grid-highlight; footer: root.grid-footer; meter: root.grid-meter;
            }
            if !root.on-home && root.active-kind == 40 && root.crt-narrow : CrtNornsPanel {
                width: max(306px, (root.display-width - 56px) * 0.52); f: root.flavour;
                frame: root.norns-frame; title: root.norns-title; mode: root.norns-mode;
                status: root.norns-status; peak: root.norns-peak;
            }
            if !root.on-home && root.active-kind == 41 && !root.crt-narrow : GridPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                ink: root.live-ink; accent: root.accent;
                caption: root.grid-caption; title: root.grid-title; cells: root.grid-cells; cols: root.grid-cols; col-x: root.grid-col-x; rows: root.grid-rows;
                highlight: root.grid-highlight; footer: root.grid-footer; meter: root.grid-meter;
            }
            if !root.on-home && root.active-kind == 40 && !root.crt-narrow : NornsPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                frame: root.norns-frame; title: root.norns-title; mode: root.norns-mode;
                status: root.norns-status; peak: root.norns-peak;
            }
            if !root.on-home && root.active-kind == 37 && !root.flavour.on : TinkertonePanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                keys-held: root.tt-keys-held; window: root.tt-window; bass-layer: root.tt-bass-layer;
                bass-held: root.tt-bass-held; bass-sounding: root.tt-bass-sounding;
                preset: root.tt-preset; preset-tones: root.tt-preset-tones; vibrato: root.tt-vibrato; sustain: root.tt-sustain;
                rhythm: root.tt-rhythm; tempo: root.tt-tempo; playing: root.tt-playing; synchro: root.tt-synchro; fill: root.tt-fill;
                bass-mode: root.tt-bass-mode; line-rec: root.tt-line-rec; line: root.tt-line; line-pos: root.tt-line-pos; chord: root.tt-chord;
                step: root.tt-step; steps: root.tt-steps; steps-per-beat: root.tt-steps-per-beat; bar: root.tt-bar;
                drum-flash: root.tt-drum-flash; volume: root.tt-volume; accomp: root.tt-accomp; peak: root.tt-peak;
            }
            if !root.on-home && root.active-kind == 37 && root.flavour.on : TinkertonePanel {
                f: root.flavour;
                width: max(306px, (root.display-width - 56px) * 0.52); horizontal-stretch: 0;
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                keys-held: root.tt-keys-held; window: root.tt-window; bass-layer: root.tt-bass-layer;
                bass-held: root.tt-bass-held; bass-sounding: root.tt-bass-sounding;
                preset: root.tt-preset; preset-tones: root.tt-preset-tones; vibrato: root.tt-vibrato; sustain: root.tt-sustain;
                rhythm: root.tt-rhythm; tempo: root.tt-tempo; playing: root.tt-playing; synchro: root.tt-synchro; fill: root.tt-fill;
                bass-mode: root.tt-bass-mode; line-rec: root.tt-line-rec; line: root.tt-line; line-pos: root.tt-line-pos; chord: root.tt-chord;
                step: root.tt-step; steps: root.tt-steps; steps-per-beat: root.tt-steps-per-beat; bar: root.tt-bar;
                drum-flash: root.tt-drum-flash; volume: root.tt-volume; accomp: root.tt-accomp; peak: root.tt-peak;
            }
            if !root.on-home && root.active-kind == 35 : OraclePanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                patch-name: root.oracle-patch-name; kind-label: root.oracle-kind-label; mode: root.oracle-mode;
                node-x: root.oracle-node-x; node-y: root.oracle-node-y; node-w: root.oracle-node-w; node-h: root.oracle-node-h;
                node-label: root.oracle-node-label; node-activity: root.oracle-node-activity; node-voice: root.oracle-node-voice;
                edge-mid-x: root.oracle-edge-mid-x; edge-mid-y: root.oracle-edge-mid-y; edge-length: root.oracle-edge-length; edge-angle: root.oracle-edge-angle;
                forward-edges: root.oracle-forward-edges;
                scope-mid-x: root.oracle-scope-mid-x; scope-mid-y: root.oracle-scope-mid-y; scope-length: root.oracle-scope-length; scope-angle: root.oracle-scope-angle;
                snaps: root.oracle-snaps; morph-on: root.oracle-morph-on; morph: root.oracle-morph;
                info: root.oracle-info; status: root.oracle-status; unstable: root.oracle-unstable;
                explain: root.oracle-explain; thinking: root.oracle-thinking; mic-level: root.oracle-mic-level;
            }
            if !root.on-home && root.active-kind == 36 : PulsarPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                genre: root.pulsar-genre; bpm: root.pulsar-bpm; slot: root.pulsar-slot; playing-slot: root.pulsar-playing-slot;
                slot-filled: root.pulsar-slot-filled; in-fill: root.pulsar-in-fill; bar: root.pulsar-bar; bars: root.pulsar-bars;
                pad-mode: root.pulsar-pad-mode; record: root.pulsar-record;
                lane-names: root.pulsar-lane-names; lane: root.pulsar-lane; lane-locked: root.pulsar-lane-locked;
                lane-muted: root.pulsar-lane-muted; lane-flash: root.pulsar-lane-flash;
                cell-vel: root.pulsar-cell-vel; cell-mark: root.pulsar-cell-mark; playhead: root.pulsar-playhead;
                cursor-lane: root.pulsar-cursor-lane; cursor-col: root.pulsar-cursor-col;
                swing: root.pulsar-swing; peak: root.pulsar-peak; status: root.pulsar-status;
            }
            if !root.on-home && root.active-kind == 34 : ForgePanel {
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                play: root.pc-active;
                width: parent.width - 36px;paper:root.live-bg;ink:root.live-ink;accent:root.accent;
                names:root.row-names;values:root.row-values;selected:root.selected-row;more-above:root.more-above;more-below:root.more-below;
                wave:root.forge-wave;starts:root.forge-starts;ends:root.forge-ends;levels:root.forge-levels;labels:root.forge-labels;clip-name:root.forge-name;status:root.forge-status;mode:root.forge-mode;source:root.forge-source;chunk:root.forge-chunk;busy:root.forge-busy;recording:root.forge-recording;duration:root.forge-duration;
                action(x,y)=>{root.theme-wheel-picked(x,y);}
            }
            if !root.on-home && root.active-kind == 33 : VectorFilterPanel {
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                play: root.pc-active;
                width: parent.width - 36px;paper:root.live-bg;ink:root.live-ink;accent:root.accent;
                names:root.row-names;values:root.row-values;selected:root.selected-row;
                xyz:root.filter-xyz;wave:root.filter-wave;source:root.filter-source;mode:root.filter-mode;enabled:root.filter-enabled;
                pick(x,y)=>{root.theme-wheel-picked(x,y);}
            }
            if !root.on-home && root.active-kind == 32 : PortalPanel {
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                width: parent.width - 36px;paper:root.live-bg;ink:root.live-ink;accent:root.accent;
                names:root.row-names;values:root.row-values;selected:root.selected-row;more-above:root.more-above;more-below:root.more-below;
                sources:root.portal-sources;targets:root.portal-targets;amounts:root.portal-amounts;levels:root.portal-levels;enabled:root.portal-enabled;cable:root.portal-cable;active:root.portal-active;status:root.portal-status;
                choose(x,y)=>{root.theme-wheel-picked(x,y);}
            }
            if !root.on-home && root.active-kind == 31 && root.tape-collection : TapeCollectionPanel {
                f: root.flavour;
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                play: root.pc-active;
                width: parent.width - 36px;
                terrain: root.collection-terrain;
                visual-lines:root.collection-visual-lines;
                kind: root.collection-kind; paper: root.live-bg; ink: root.live-ink; accent: root.accent;
                names: root.row-names; values: root.row-values; selected: root.selected-row;
                more-above: root.more-above; more-below: root.more-below;
                status: root.collection-status; source: root.collection-source; hint: root.collection-hint;
                wave: root.collection-wave; spectrum: root.collection-spectrum; levels: root.collection-levels;
                pads: root.collection-pads; peak: root.collection-peak; rms: root.collection-rms;
                phase: root.collection-phase; duration: root.collection-duration; step: root.collection-step;
                recording: root.collection-recording; playing: root.collection-playing;
                controls: root.collection-controls;
                buffer: root.collection-buffer;
                tracks: root.collection-tracks;
                voice-phases: root.collection-voice-phases;
                notes: root.collection-notes;
                genes: root.collection-genes;
                library-files:root.collection-library-files;library-ids:root.collection-library-ids;library-selected:root.collection-library-selected;has-library:root.collection-has-library;library-previewing:root.collection-library-previewing;search(q)=>{root.library-search(q);}
                files: root.collection-files;
                source-names: root.collection-source-names;
                reference: root.collection-reference;
                instrument: root.collection-instrument;
                frozen: root.collection-frozen;
                alternate: root.collection-alternate;
                pad(i,down) => {root.pad-toggled(i,down);} xy(x,y) => {root.theme-wheel-picked(x,y);}
                title: root.active-app-name;
            }
            if !root.on-home && root.active-kind == 31 && root.hunter-menu : FlavourHunterPanel {
                horizontal-stretch: 1; f: root.flavour;
                names: root.row-names; values: root.row-values; selected: root.selected-row;
                controls: root.collection-controls; buffer: root.collection-buffer; pads: root.collection-pads;
                source: root.collection-source; source-names: root.collection-source-names;
                peak: root.collection-peak; phase: root.collection-phase; duration: root.collection-duration;
                recording: root.collection-recording; playing: root.collection-playing;
                status: root.collection-status; hint: root.collection-hint;
                parameter-touched(i, d) => { root.parameter-touched(i, d); }
                xy(x, y) => { root.theme-wheel-picked(x, y); }
                menu-pressed => { root.r1-presses += 1; }
            }
            if !root.on-home && root.active-kind == 31 && !root.tape-collection && !root.hunter-menu : CollectionPanel {
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                play: root.pc-active;
                width: parent.width - 36px;
                terrain: root.collection-terrain;
                visual-lines:root.collection-visual-lines;
                kind: root.collection-kind; paper: root.live-bg; ink: root.live-ink; accent: root.accent;
                names: root.row-names; values: root.row-values; selected: root.selected-row;
                more-above: root.more-above; more-below: root.more-below;
                status: root.collection-status; source: root.collection-source; hint: root.collection-hint;
                wave: root.collection-wave; spectrum: root.collection-spectrum; levels: root.collection-levels;
                pads: root.collection-pads; peak: root.collection-peak; rms: root.collection-rms;
                phase: root.collection-phase; duration: root.collection-duration; step: root.collection-step;
                recording: root.collection-recording; playing: root.collection-playing;
                controls: root.collection-controls;
                buffer: root.collection-buffer;
                tracks: root.collection-tracks;
                voice-phases: root.collection-voice-phases;
                notes: root.collection-notes;
                genes: root.collection-genes;
                library-files:root.collection-library-files;library-ids:root.collection-library-ids;library-selected:root.collection-library-selected;has-library:root.collection-has-library;library-previewing:root.collection-library-previewing;search(q)=>{root.library-search(q);}
                files: root.collection-files;
                source-names: root.collection-source-names;
                reference: root.collection-reference;
                instrument: root.collection-instrument;
                frozen: root.collection-frozen;
                alternate: root.collection-alternate;
                pad(i,down) => {root.pad-toggled(i,down);} xy(x,y) => {root.theme-wheel-picked(x,y);}
                title: root.active-app-name;
            }
            if !root.on-home && root.active-kind == 46 : StudioPanel {
                width:max(306px,(root.display-width - 56px)*0.52);ink:root.live-ink;accent:root.accent;
                kind:root.studio-kind;title:root.studio-title;subtitle:root.studio-subtitle;detail:root.studio-detail;
                pad(i,down)=>{root.screen-touched(down?3002:3003,i);}
                labels:root.studio-labels;values:root.studio-values;levels:root.studio-levels;wave:root.studio-wave;points:root.studio-points;progress:root.studio-progress;peak:root.studio-peak;
            }
            // (No side panel beside a plain menu: the list takes the whole screen.)
            // --- Plaits: real engine-selection dots + real
            // mode-switching analyzer -- same content
            // slint_plaits_live.rs has on its own. ---
            if !root.on-home && root.active-kind == 1 : VerticalLayout {
                padding-bottom: 8px;
                spacing: 6px;
                InstrumentHeading {
                    caption: "MACRO OSCILLATOR / BANK " + (root.plaits-engine-bank + 1);
                    title: root.plaits-engine-name;
                    ink: root.live-ink;
                    accent: root.plaits-bank-colors[root.plaits-engine-bank];
                }
                HorizontalLayout {
                    height: 40px;
                    spacing: 5px;
                    for model in [0, 1, 2, 3, 4, 5, 6, 7] : Rectangle {
                        border-radius:8px;
                        border-width: 1px;
                        border-color: root.plaits-bank-colors[root.plaits-engine-bank].with-alpha(model == root.plaits-engine-led ? 1 : 0.2);
                        background: model == root.plaits-engine-led ? root.plaits-bank-colors[root.plaits-engine-bank] : transparent;
                        Text {
                            text: model + 1;
                            horizontal-alignment: center;
                            vertical-alignment: center;
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                            color: model == root.plaits-engine-led ? root.live-bg : root.live-ink.with-alpha(0.72);
                        }
                    }
                }
                InstrumentLabel { text: root.plaits-analyzer-name + " / LIVE OUTPUT"; ink: root.live-ink; }
                ScopeSurface {
                    ink: root.live-ink;
                    accent: root.accent;
                    vertical-stretch: 1;

                    if root.plaits-analyzer-kind == 0 : HorizontalLayout {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        spacing: 2px;
                        for level in root.plaits-spectrum : Rectangle {
                            horizontal-stretch: 1;
                            Rectangle {
                                y: parent.height - self.height;
                                width: 100%;
                                height: level * parent.height;
                                background: root.accent;
                            }
                        }
                    }

                    if root.plaits-analyzer-kind == 1 : Rectangle {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        Rectangle {
                            y: parent.height / 2;
                            width: 100%; height: 1px;
                            background: root.live-ink.with-alpha(0.12);
                        }
                        SignalTrace {
                            width: 100%; height: 100%;
                            stroke-width: 3px;
                            round-caps: true;
                            mid-x: root.plaits-waveform-mid-x;
                            mid-y: root.plaits-waveform-mid-y;
                            lengths: root.plaits-waveform-length;
                            angles: root.plaits-waveform-angle;
                            trace: root.accent;
                        }
                    }

                    if root.plaits-analyzer-kind == 2 : VerticalLayout {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        spacing: 14px;
                        for row in [{ label: "Peak", level: root.plaits-peak-level }, { label: "RMS", level: root.plaits-rms-level }] : VerticalLayout {
                            height: 40px;
                            spacing: 4px;
                            Rectangle {
                                height: 20px;
                                border-width: 1px;
                                border-color: root.live-ink.with-alpha(0.15);
                                Rectangle {
                                    x: 0px; y: 0px;
                                    width: parent.width * row.level;
                                    height: 100%;
                                    background: root.accent;
                                }
                            }
                            Text {
                                text: row.label;
                                color: root.live-ink.with-alpha(0.72);
                                font-family: "JetBrains Mono";
                                font-size: 12px;
                            }
                        }
                    }

                    if root.plaits-analyzer-kind == 3 : VerticalLayout {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        alignment: center;
                        Text {
                            horizontal-alignment: center;
                            text: root.plaits-pitch-name;
                            color: root.accent;
                            font-family: "Space Grotesk";
                            font-weight: 700;
                            font-size: 36px;
                        }
                        Text {
                            horizontal-alignment: center;
                            text: "(autocorrelation)";
                            color: root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                        }
                    }
                }
            }

            // --- Analyzer: the same real mode-switching panel as
            // Plaits, no engine dots. ---
            if !root.on-home && root.active-kind == 3 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "SIGNAL / ANALYSIS";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: root.analyzer-name;
                    color: root.accent;
                    font-family: "Space Grotesk";
                    font-weight: 700;
                    font-size: 22px;
                }
                Rectangle {
                    vertical-stretch: 1;
                    // the trace is laid out for a fixed canvas; clip so
                    // it can never draw past the panel
                    clip: true;

                    if root.analyzer-kind == 0 : HorizontalLayout {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        spacing: 2px;
                        for level in root.analyzer-spectrum : Rectangle {
                            horizontal-stretch: 1;
                            Rectangle {
                                y: parent.height - self.height;
                                width: 100%;
                                height: level * parent.height;
                                background: root.accent;
                            }
                        }
                    }

                    if root.analyzer-kind == 1 : Rectangle {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        Rectangle {
                            y: parent.height / 2;
                            width: 100%; height: 1px;
                            background: root.live-ink.with-alpha(0.12);
                        }
                        for i in root.analyzer-waveform-mid-x.length : VectorSegment {
                        center-x: root.analyzer-waveform-mid-x[i] * 1px;
                        center-y: root.analyzer-waveform-mid-y[i] * 1px;
                        delta-x: root.analyzer-waveform-length[i] * cos(root.analyzer-waveform-angle[i] * 1deg);
                        delta-y: root.analyzer-waveform-length[i] * sin(root.analyzer-waveform-angle[i] * 1deg);
                        trace: root.accent; line-width: 2px;
                    }
                    }

                    if root.analyzer-kind == 2 : VerticalLayout {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        alignment: center;
                        Text {
                            horizontal-alignment: center;
                            text: "Spectrogram";
                            color: root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                        }
                        Text {
                            horizontal-alignment: center;
                            text: "(not rendered live -- see Spectrum)";
                            color: root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                        }
                    }

                    if root.analyzer-kind == 3 : VerticalLayout {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        spacing: 14px;
                        for row in [{ label: "Peak", level: root.analyzer-peak-level }, { label: "RMS", level: root.analyzer-rms-level }] : VerticalLayout {
                            height: 30px;
                            spacing: 4px;
                            Rectangle {
                                height: 20px;
                                border-width: 1px;
                                border-color: root.live-ink.with-alpha(0.15);
                                Rectangle {
                                    x: 0px; y: 0px;
                                    width: parent.width * row.level;
                                    height: 100%;
                                    background: root.accent;
                                }
                            }
                            Text {
                                text: row.label;
                                color: root.live-ink.with-alpha(0.72);
                                font-family: "JetBrains Mono";
                                font-size: 12px;
                            }
                        }
                    }

                    if root.analyzer-kind == 4 : VerticalLayout {
                        x: 0px; y: 0px;
                        width: 100%; height: 100%;
                        alignment: center;
                        Text {
                            horizontal-alignment: center;
                            text: root.analyzer-pitch-name;
                            color: root.accent;
                            font-family: "Space Grotesk";
                            font-weight: 700;
                            font-size: 36px;
                        }
                        Text {
                            horizontal-alignment: center;
                            text: "(autocorrelation)";
                            color: root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                        }
                    }
                }

                }
            }

            // --- Voltage: the real 2x2 Oscillators/Filter/Amp
            // Envelope/LFO panel grid -- each a bar-plot sketch of
            // the actual curve `draw_*_panel` computes from the
            // current knobs (see `VoltageApp::voltage_panels`). ---
            if !root.on-home && root.active-kind == 2 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: root.voltage-preset != "" ? root.voltage-preset : "SUBTRACTIVE / VOICE";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 10px;
                // Explicit equal widths on all 4 boxes (matching the
                // PANEL_W the Rust side assumes when it lays out each
                // curve's segments) instead of GridLayout's own
                // column auto-sizing -- that sized each column by its
                // widest child (the "Amp Envelope"/"Oscillators"
                // labels are wider text than "Filter"/"LFO"), so the
                // left column ended up wider than the right one while
                // every curve still assumed the same fixed width,
                // overflowing the narrower Filter/LFO boxes.
                HorizontalLayout {
                    spacing: 10px;
                    Rectangle {
                        width: 138px;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.12);
                        VerticalLayout {
                            padding: 4px;
                            Text { text: "Oscillators"; color: root.accent; font-family: "JetBrains Mono"; font-size:14px; }
                            Rectangle {
                                vertical-stretch: 1;
                                for i in root.voltage-oscillator-mid-x.length : VectorSegment {
                        center-x: root.voltage-oscillator-mid-x[i] * 1px;
                        center-y: root.voltage-oscillator-mid-y[i] * 1px;
                        delta-x: root.voltage-oscillator-length[i] * cos(root.voltage-oscillator-angle[i] * 1deg);
                        delta-y: root.voltage-oscillator-length[i] * sin(root.voltage-oscillator-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.9); line-width: 2px;
                    }
                            }
                        }
                    }
                    Rectangle {
                        width: 138px;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.12);
                        VerticalLayout {
                            padding: 4px;
                            Text { text: "Filter"; color: root.accent; font-family: "JetBrains Mono"; font-size:14px; }
                            Rectangle {
                                vertical-stretch: 1;
                                for i in root.voltage-filter-mid-x.length : VectorSegment {
                        center-x: root.voltage-filter-mid-x[i] * 1px;
                        center-y: root.voltage-filter-mid-y[i] * 1px;
                        delta-x: root.voltage-filter-length[i] * cos(root.voltage-filter-angle[i] * 1deg);
                        delta-y: root.voltage-filter-length[i] * sin(root.voltage-filter-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.9); line-width: 2px;
                    }
                                Rectangle {
                                    x: root.voltage-filter-cutoff-frac * parent.width;
                                    y: 0px; width: 1px; height: 100%;
                                    background: rgba(255, 80, 80, 0.7);
                                }
                                if root.voltage-filter-has-swept : Rectangle {
                                    x: root.voltage-filter-swept-frac * parent.width;
                                    y: 0px; width: 1px; height: 100%;
                                    background: rgba(220, 180, 30, 0.7);
                                }
                            }
                        }
                    }
                }
                HorizontalLayout {
                    spacing: 10px;
                    Rectangle {
                        width: 138px;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.12);
                        VerticalLayout {
                            padding: 4px;
                            Text { text: "Amp Envelope"; color: root.accent; font-family: "JetBrains Mono"; font-size:14px; }
                            Rectangle {
                                vertical-stretch: 1;
                                for i in root.voltage-amp-env-mid-x.length : VectorSegment {
                        center-x: root.voltage-amp-env-mid-x[i] * 1px;
                        center-y: root.voltage-amp-env-mid-y[i] * 1px;
                        delta-x: root.voltage-amp-env-length[i] * cos(root.voltage-amp-env-angle[i] * 1deg);
                        delta-y: root.voltage-amp-env-length[i] * sin(root.voltage-amp-env-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.9); line-width: 2px;
                    }
                            }
                        }
                    }
                    Rectangle {
                        width: 138px;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.12);
                        VerticalLayout {
                            padding: 4px;
                            Text { text: "LFO"; color: root.accent; font-family: "JetBrains Mono"; font-size:14px; }
                            Rectangle {
                                vertical-stretch: 1;
                                for i in root.voltage-lfo-mid-x.length : VectorSegment {
                        center-x: root.voltage-lfo-mid-x[i] * 1px;
                        center-y: root.voltage-lfo-mid-y[i] * 1px;
                        delta-x: root.voltage-lfo-length[i] * cos(root.voltage-lfo-angle[i] * 1deg);
                        delta-y: root.voltage-lfo-length[i] * sin(root.voltage-lfo-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.9); line-width: 2px;
                    }
                            }
                        }
                    }
                }

                }
            }

            // --- Cascade: the real FM operator-routing graph. ---
            if !root.on-home && root.active-kind == 4 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "FM / OPERATOR ROUTING";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 8px;
                Text {
                    text: "ALGORITHM: " + root.cascade-algorithm-name;
                    color: root.accent;
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                }
                Rectangle {
                    vertical-stretch: 1;
                    // Connections, drawn first so operator boxes sit
                    // on top of the lines feeding them -- real straight
                    // segments between true box centers (computed in
                    // Rust, see `cascade_connection_lines`).
                    for i in root.cascade-connection-mid-x.length : VectorSegment {
                        center-x: root.cascade-connection-mid-x[i] * 1px;
                        center-y: root.cascade-connection-mid-y[i] * 1px;
                        delta-x: root.cascade-connection-length[i] * cos(root.cascade-connection-angle[i] * 1deg);
                        delta-y: root.cascade-connection-length[i] * sin(root.cascade-connection-angle[i] * 1deg);
                        trace: rgba(60, 140, 200, 0.6); line-width: 2px;
                    }
                    for op in [0, 1, 2, 3, 4, 5] : Rectangle {
                        property <bool> carrier: op < root.cascade-carriers.length && root.cascade-carriers[op];
                        // Serpentine layout -- 0,1,2 left-to-right on
                        // top, 5,4,3 left-to-right on bottom -- so a
                        // consecutive-index chain (the common case)
                        // always connects adjacent boxes instead of
                        // jumping diagonally across the grid. Must
                        // match `cascade_op_center` in app.rs exactly.
                        property <int> op-col: op < 3 ? mod(op, 3) : 5 - op;
                        x: 20px + self.op-col * 90px;
                        y: 10px + floor(op / 3) * 60px;
                        width: 70px; height: 26px;
                        border-radius: 4px;
                        background: self.carrier ? root.accent.with-alpha(0.18) : rgba(60, 140, 200, 0.12);
                        border-width: 1px;
                        border-color: self.carrier ? root.accent : rgba(60, 140, 200, 0.4);
                        // A real lit LED per carrier -- the same way
                        // the physical module's own carrier-output
                        // indicators work, not just a text label.
                        Rectangle {
                            x: 6px; y: parent.height / 2 - 3px;
                            width: 6px; height: 6px;
                            border-radius: 3px;
                            background: parent.carrier ? root.accent : root.live-ink.with-alpha(0.08);
                        }
                        Text {
                            text: "Op" + (op + 1) + (op == root.cascade-feedback-op ? " FB" : "");
                            color: parent.carrier ? root.accent : rgba(140, 190, 230, 0.9);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                            horizontal-alignment: center;
                            vertical-alignment: center;
                            width: 100%; height: 100%;
                        }
                    }
                }

                }
            }

            // --- Anemone/Madness: the real orbiting-dots clock face --
            // outer trigger-reference dots on a fixed ring, inner
            // note dots each at their own live-drifting angle. ---
            if !root.on-home && root.active-kind == 5 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "GENERATIVE / GEOMETRY";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: root.shape-running ? "running" : "stopped";
                    color: root.accent;
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                }
                Rectangle {
                    vertical-stretch: 1;
                    property <length> cx: self.width / 2;
                    property <length> cy: self.height / 2;
                    property <length> radius: min(self.width, self.height) / 2 - 14px;
                    Rectangle {
                        x: parent.cx - parent.radius; y: parent.cy - parent.radius;
                        width: parent.radius * 2; height: parent.radius * 2;
                        border-radius: parent.radius;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.1);
                    }
                    // The connecting web between consecutive inner
                    // dots -- Anemone's own spiral (innermost to
                    // outermost), Madness's closed ring. Drawn under
                    // the dots themselves.
                    for i in root.shape-inner-line-length.length : VectorSegment {
                        center-x: parent.cx + root.shape-inner-line-mid-x[i] * parent.radius;
                        center-y: parent.cy + root.shape-inner-line-mid-y[i] * parent.radius;
                        delta-x: root.shape-inner-line-length[i] * parent.radius / 1px * cos(root.shape-inner-line-angle[i] * 1deg);
                        delta-y: root.shape-inner-line-length[i] * parent.radius / 1px * sin(root.shape-inner-line-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.55); line-width: 1.5px;
                    }
                    for i in root.shape-outer-flash-active.length : VectorSegment {
                        visible: root.shape-outer-flash-active[i];
                        center-x: parent.cx + cos(root.shape-outer-flash-angle[i] * 1deg) * parent.radius / 2;
                        center-y: parent.cy + sin(root.shape-outer-flash-angle[i] * 1deg) * parent.radius / 2;
                        delta-x: parent.radius / 1px * cos(root.shape-outer-flash-angle[i] * 1deg);
                        delta-y: parent.radius / 1px * sin(root.shape-outer-flash-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.7); line-width: 2px;
                    }
                    // Denser patterns (more inner dots -- Anemone now
                    // allows up to 32, Harmony-Bloom-style, instead of
                    // the original 16) shrink every dot a step so a
                    // fully-populated shape reads as a woven web
                    // instead of a smear of overlapping circles.
                    property <bool> dense: root.shape-inner-x.length > 16;
                    for i in [0, 1, 2, 3, 4, 5, 6, 7] : Rectangle {
                        property <bool> valid: i < root.shape-outer-x.length;
                        property <length> dd: (self.valid && root.shape-outer-lit[i]) ? (parent.dense ? 11px : 14px) : (parent.dense ? 7px : 9px);
                        visible: self.valid;
                        x: parent.cx + (self.valid ? root.shape-outer-x[i] : 0) * parent.radius - self.dd / 2;
                        y: parent.cy + (self.valid ? root.shape-outer-y[i] : 0) * parent.radius - self.dd / 2;
                        width: self.dd; height: self.dd;
                        border-radius: self.dd / 2;
                        background: !self.valid ? transparent : (!root.shape-outer-active[i] ? root.live-ink.with-alpha(0.08) : root.shape-outer-lit[i] ? root.accent : root.accent.with-alpha(0.4));
                    }
                    for i in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31] : Rectangle {
                        property <bool> valid: i < root.shape-inner-x.length;
                        property <length> dd: (self.valid && root.shape-inner-lit[i]) ? (parent.dense ? 8px : 12px) : (parent.dense ? 4px : 7px);
                        visible: self.valid;
                        x: parent.cx + (self.valid ? root.shape-inner-x[i] : 0) * parent.radius - self.dd / 2;
                        y: parent.cy + (self.valid ? root.shape-inner-y[i] : 0) * parent.radius - self.dd / 2;
                        width: self.dd; height: self.dd;
                        border-radius: self.dd / 2;
                        background: !self.valid ? transparent : root.shape-inner-lit[i] ? root.accent : root.accent.with-alpha(0.45);
                    }
                }

                }
            }

            // --- Nebula: the real gravity-well particle arena. ---
            if !root.on-home && root.active-kind == 6 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "PARTICLES / GRAVITY";
                ink: root.live-ink; accent: root.accent;
                Rectangle {
                property <length> cx: self.width / 2;
                property <length> cy: self.height / 2;
                property <length> radius: min(self.width, self.height) / 2 - 14px;
                    Rectangle { x: parent.cx - parent.radius; y: parent.cy; width: 2 * parent.radius; height: 1px; background: root.live-ink.with-alpha(0.08); }
                    Rectangle { x: parent.cx; y: parent.cy - parent.radius; width: 1px; height: 2 * parent.radius; background: root.live-ink.with-alpha(0.08); }

                Rectangle {
                    x: parent.cx - parent.radius; y: parent.cy - parent.radius;
                    width: parent.radius * 2; height: parent.radius * 2;
                    border-radius: parent.radius;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                }
                for i in [0, 1, 2] : Rectangle {
                    property <bool> valid: i < root.nebula-well-x.length;
                    property <length> dd: (self.valid && root.nebula-well-lit[i]) ? 18px : 13px;
                    visible: self.valid;
                    x: parent.cx + (self.valid ? root.nebula-well-x[i] : 0) * parent.radius - self.dd / 2;
                    y: parent.cy + (self.valid ? root.nebula-well-y[i] : 0) * parent.radius - self.dd / 2;
                    width: self.dd; height: self.dd;
                    border-radius: self.dd / 2;
                    border-width: self.valid && root.nebula-well-lit[i] ? 3px : 2px;
                    border-color: !self.valid ? transparent : (!root.nebula-well-active[i] ? root.live-ink.with-alpha(0.1) : root.nebula-well-lit[i] ? #00ff88 : #0088cc);
                }
                for i in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] : Rectangle {
                    property <bool> valid: i < root.nebula-particle-x.length;
                    visible: self.valid;
                    x: parent.cx + (self.valid ? root.nebula-particle-x[i] : 0) * parent.radius - 5px;
                    y: parent.cy + (self.valid ? root.nebula-particle-y[i] : 0) * parent.radius - 5px;
                    width:10px;height:10px;
                    border-radius:5px;
                    background: !self.valid ? transparent : root.accent.with-alpha(0.35 + 0.65 * root.nebula-particle-brightness[i]);
                }

                }
            }

            // --- Tape: 4 real track lanes + playhead. ---
            if !root.on-home && root.active-kind == 7 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "RECORDER / FOUR TRACK";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 12px;
                padding-top: 8px;
                for t in [0, 1, 2, 3] : Rectangle {
                    property <bool> valid: t < root.tape-track-status.length;
                    property <int> kind: self.valid ? root.tape-track-kind[t] : 0;
                    height: 42px;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.12);
                    background: self.kind == 2 ? rgba(180, 30, 30, 0.25) : self.kind == 1 ? root.accent.with-alpha(0.15) : root.live-ink.with-alpha(0.03);
                    Text { x: 8px; y: 5px; text: "0" + (t + 1); color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; }
                    if self.kind != 0 : Rectangle {
                        x: root.tape-playhead-frac * (parent.width - 2px);
                        y: 0px; width: 2px; height: 100%;
                        background: root.accent;
                    }
                    Text {
                        text: parent.valid ? root.tape-track-status[t] : "";
                        color: root.accent;
                        font-family: "JetBrains Mono";
                        font-size: 12px;
                        vertical-alignment: center;
                        horizontal-alignment: center;
                        width: 100%; height: 100%;
                    }
                }

                }
            }

            // --- Pam's: the real CV monitor scope. ---
            if !root.on-home && root.active-kind == 8 : VerticalLayout {
                padding-bottom: 8px;
                spacing: 8px;
                InstrumentHeading {
                    caption: "CLOCK / MODULATION";
                    title: "CHANNEL " + (root.pams-channel-index < 9 ? "0" : "") + (root.pams-channel-index + 1);
                    ink: root.live-ink; accent: root.accent;
                }
                HorizontalLayout {
                    height: 24px; spacing: 4px;
                    for channel in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9] : Rectangle {
                        background: channel == root.pams-channel-index ? root.accent : root.accent.with-alpha(0.07);
                        Text {
                            text: channel + 1; horizontal-alignment: center;
                            vertical-alignment: center; font-size: 12px;
                            color: channel == root.pams-channel-index ? root.live-bg : root.accent.with-alpha(0.72);
                        }
                    }
                }
                InstrumentLabel { text: "BIPOLAR CV / CHANNEL HISTORY"; ink: root.live-ink; }
                ScopeSurface {
                    ink: root.live-ink; accent: root.accent;
                    vertical-stretch: 1;
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: rgba(255, 255, 255, 0.1);
                    }
                    HorizontalLayout {
                        x: 0px; y: 0px; width: 100%; height: 100%;
                        spacing: 0px;
                        for v in root.pams-history : Rectangle {
                            horizontal-stretch: 1;
                            property <length> mag: (v >= 0 ? v : -v) * (parent.height / 2);
                            Rectangle {
                                y: v >= 0 ? parent.height / 2 - mag : parent.height / 2;
                                width: 100%; height: mag;
                                background: root.accent.with-alpha(0.75);
                            }
                        }
                    }
                }
                Text {
                    text: "value: " + Math.round(root.pams-value * 100) / 100;
                    color: rgba(255, 255, 255, 0.4);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                }
            }

            // --- Singularity: the real chaotic orbiting point. ---
            if !root.on-home && root.active-kind == 9 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "CHAOS / ORBIT";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 8px;
                Text {
                    text: "chaos: " + Math.round(root.orbit-value * 10000) / 10000;
                    color: root.accent;
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                }
                Rectangle {
                    vertical-stretch: 1;
                    property <length> cx: self.width / 2;
                    property <length> cy: self.height / 2;
                    property <length> radius: min(self.width, self.height) / 2 - 14px;
                    Rectangle { x: parent.cx - parent.radius; y: parent.cy; width: 2 * parent.radius; height: 1px; background: root.live-ink.with-alpha(0.08); }
                    Rectangle { x: parent.cx; y: parent.cy - parent.radius; width: 1px; height: 2 * parent.radius; background: root.live-ink.with-alpha(0.08); }

                    Rectangle {
                        x: parent.cx - parent.radius; y: parent.cy - parent.radius;
                        width: parent.radius * 2; height: parent.radius * 2;
                        border-radius: parent.radius;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.1);
                    }
                    Rectangle {
                        x: parent.cx + root.orbit-x * parent.radius - 7px;
                        y: parent.cy + root.orbit-y * parent.radius - 7px;
                        width: 14px; height: 14px;
                        border-radius: 7px;
                        background: root.accent;
                    }
                }

                }
            }

            // --- Prism: the real tap-time/rate map. ---
            if !root.on-home && root.active-kind == 10 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "DELAY / TAP DISTRIBUTION";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 8px;
                padding-top: 0px;
                Rectangle {
                    vertical-stretch: 1;
                    Rectangle {
                        y: parent.height - 1px;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.15);
                    }
                    for i in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] : Rectangle {
                        property <bool> valid: i < root.prism-tick-x.length;
                        visible: self.valid;
                        x: (self.valid ? root.prism-tick-x[i] : 0) * (parent.width - 4px);
                        width: 3px;
                        property <length> h: (self.valid ? root.prism-tick-height[i] : 0) * parent.height;
                        y: parent.height - self.h;
                        height: self.h;
                        background: root.accent.with-alpha(0.4 + 0.6 * (self.valid ? root.prism-tick-height[i] : 0));
                    }
                }
                Text {
                    text: root.prism-caption;
                    color: root.accent;
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                }

                }
            }

            // --- Nautilus: the real 8-channel gate LEDs. ---
            if !root.on-home && root.active-kind == 11 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "DELAY / EIGHT LINES";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: root.nautilus-delay-mode-name + " / " + root.nautilus-feedback-mode-name + (root.nautilus-frozen ? "  (frozen)" : "");
                    color: root.nautilus-mode-colors[root.nautilus-delay-mode-index];
                    font-family: "Space Grotesk";
                    font-weight: 700;
                    font-size: 15px;
                    wrap: word-wrap;
                    width: 260px;
                }
                Text {
                    text: "chroma: " + root.nautilus-chroma-name;
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                }
                Rectangle { height: 4px; }
                Text {
                    text: "DELAY LINES";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                Rectangle {
                    height: 130px;
                    for i in root.nautilus-line-level.length : Rectangle {
                        Text {
                            x: 6px; y: 4px; text: i + 1;
                            color: root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono"; font-size: 12px;
                        }

                        property <bool> active: i < root.nautilus-line-active.length && root.nautilus-line-active[i];
                        property <bool> pulse: i < root.nautilus-line-pulse.length && root.nautilus-line-pulse[i];
                        property <float> lvl: root.nautilus-line-level[i];
                        x: mod(i, 4) * (parent.width / 4);
                        y: floor(i / 4) * (parent.height / 2);
                        width: parent.width / 4 - 6px;
                        height: parent.height / 2 - 6px;
                        border-radius: 4px;
                        opacity: self.active ? 1.0 : 0.3;
                        background: root.nautilus-mode-colors[root.nautilus-delay-mode-index].with-alpha(0.15 + min(1.0, self.lvl) * 0.65);
                        border-width: self.pulse ? 2px : 1px;
                        border-color: self.pulse ? #ffffff : root.live-ink.with-alpha(0.15);
                        animate background { duration: 60ms; }
                    }
                }
                Rectangle { height: 2px; }
                Text { text: "feedback " + Math.round(root.nautilus-feedback-amount * 100) + "%"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; }

                }
            }

            // --- Sequencer: pattern bank + (Song mode) arrangement
            // strip, above whichever 4x4 grid is live -- the real
            // step grid normally, or the Pad Perform bank while that
            // mode's on (see `sequencer-pad-perform`). ---
            if !root.on-home && root.active-kind == 12 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "PATTERN / PERFORMANCE";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                HorizontalLayout {
                    spacing: 3px;
                    height: 14px;
                    for p in root.sequencer-num-patterns : Rectangle {
                        border-radius: 2px;
                        background: p == root.sequencer-current-pattern ? root.accent : root.live-ink.with-alpha(0.12);
                        Text {
                            text: p + 1;
                            color: p == root.sequencer-current-pattern ? #0a0a0a : root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                            horizontal-alignment: center;
                            vertical-alignment: center;
                            width: 100%; height: 100%;
                        }
                    }
                }
                if root.sequencer-song-mode : HorizontalLayout {
                    spacing: 3px;
                    height: 20px;
                    for pat[i] in root.sequencer-song-slot-pattern : Rectangle {
                        property <bool> in-range: i < root.sequencer-song-length;
                        property <bool> playing: i == root.sequencer-song-pos;
                        visible: self.in-range;
                        border-radius: 2px;
                        background: self.playing ? root.accent : root.live-ink.with-alpha(0.08);
                        border-width: self.playing ? 0px : 1px;
                        border-color: root.live-ink.with-alpha(0.15);
                        Text {
                            text: (pat + 1) + "x" + (i < root.sequencer-song-slot-repeats.length ? root.sequencer-song-slot-repeats[i] : 1);
                            color: parent.playing ? #0a0a0a : root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                            horizontal-alignment: center;
                            vertical-alignment: center;
                            width: 100%; height: 100%;
                        }
                    }
                }
                Text {
                    text: root.sequencer-header;
                    color: root.accent;
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    wrap: word-wrap;
                }
                if !root.sequencer-pad-perform : Rectangle {
                    vertical-stretch: 1;
                    for label[i] in root.sequencer-step-label : Rectangle {
                        property <bool> active: i < root.sequencer-step-active.length && root.sequencer-step-active[i];
                        property <bool> trimmed: i < root.sequencer-step-trimmed.length && root.sequencer-step-trimmed[i];
                        property <bool> playhead: i < root.sequencer-step-playhead.length && root.sequencer-step-playhead[i];
                        property <bool> focused: i < root.sequencer-step-focused.length && root.sequencer-step-focused[i];
                        x: mod(i, 4) * (parent.width / 4);
                        y: floor(i / 4) * (parent.height / 4);
                        width: parent.width / 4 - 5px;
                        height: parent.height / 4 - 5px;
                        border-radius: 3px;
                        opacity: self.trimmed ? 0.35 : 1.0;
                        background: self.active ? root.accent.with-alpha(self.playhead ? 1.0 : 0.55) : root.live-ink.with-alpha(0.06);
                        border-width: self.focused ? 2px : 1px;
                        border-color: self.focused ? #ffffff : (self.playhead ? root.accent : root.live-ink.with-alpha(0.15));
                        Text {
                            text: label;
                            color: parent.active ? #0a0a0a : root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                            horizontal-alignment: right;
                            vertical-alignment: top;
                            x: 0px; y: 2px;
                            width: parent.width - 4px; height: 100%;
                        }
                    }
                }
                if root.sequencer-pad-perform : Rectangle {
                    vertical-stretch: 1;
                    for loaded[i] in root.sequencer-pad-loaded : Rectangle {
                        property <bool> focused: i == root.sequencer-last-touched-pad;
                        x: mod(i, 4) * (parent.width / 4);
                        y: floor(i / 4) * (parent.height / 4);
                        width: parent.width / 4 - 5px;
                        height: parent.height / 4 - 5px;
                        border-radius: 3px;
                        background: loaded ? root.accent.with-alpha(0.55) : root.live-ink.with-alpha(0.06);
                        border-width: self.focused ? 2px : 1px;
                        border-color: self.focused ? #ffffff : root.live-ink.with-alpha(0.15);
                        Text {
                            text: i + 1;
                            color: loaded ? #0a0a0a : root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                            horizontal-alignment: right;
                            vertical-alignment: top;
                            x: 0px; y: 2px;
                            width: parent.width - 4px; height: 100%;
                        }
                    }
                }

                }
            }

            // --- Clouds: real playback-mode indicator dots (one per
            // mode, current one lit in its own color) + the real
            // granular output's scrolling monitor. ---
            if !root.on-home && root.active-kind == 13 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "GRANULAR / CLOUD";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: "MODE";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                HorizontalLayout {
                    spacing: 10px;
                    height: 22px;
                    for m in [0, 1, 2, 3] : Rectangle {
                        width: 20px; height: 20px;
                        border-radius: 10px;
                        background: m == root.clouds-mode ? root.clouds-mode-colors[m] : root.live-ink.with-alpha(0.14);
                        animate background { duration: 60ms; }
                    }
                }
                Text {
                    text: root.clouds-mode-name + (root.clouds-frozen ? "  (frozen)" : "");
                    color: root.accent;
                    font-family: "Space Grotesk";
                    font-weight: 700;
                    font-size: 28px;
                    wrap: word-wrap;
                    width: parent.width;
                }
                Rectangle { height: 6px; }
                Text {
                    text: "OUTPUT";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                Rectangle {
                    vertical-stretch: 1;
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.12);
                    }
                    for i in root.clouds-waveform-mid-x.length : VectorSegment {
                        center-x: root.clouds-waveform-mid-x[i] * 1px;
                        center-y: root.clouds-waveform-mid-y[i] * 1px;
                        delta-x: root.clouds-waveform-length[i] * cos(root.clouds-waveform-angle[i] * 1deg);
                        delta-y: root.clouds-waveform-length[i] * sin(root.clouds-waveform-angle[i] * 1deg);
                        trace: root.clouds-frozen ? #2090C8 : root.accent; line-width: 2px;
                    }
                }

                }
            }

            // --- SYLPH: the lyric line with the syllable being sung lit, the note roll with its playhead, and the vowel
            // chart (first two formants) with the sung phoneme and pitch. ---
            if !root.on-home && root.active-kind == 90 : VerticalLayout {
                padding-bottom: 8px;
                spacing: 6px;
                InstrumentHeading {
                    caption: "SINGING SYNTHESIZER";
                    title: root.sylph-title;
                    ink: root.live-ink; accent: root.accent;
                }
                HorizontalLayout {
                    spacing: 4px;
                    height: 34px;
                    for syl[i] in root.sylph-lyrics : Rectangle {
                        border-radius: 6px;
                        background: i == root.sylph-cur ? root.accent : root.live-ink.with-alpha(0.08);
                        Text {
                            text: syl;
                            color: i == root.sylph-cur ? #101018 : root.live-ink;
                            horizontal-alignment: center;
                            vertical-alignment: center;
                            font-size: 15px;
                        }
                    }
                }
                ScopeSurface {
                    ink: root.live-ink;
                    accent: root.accent;
                    vertical-stretch: 1;
                    border-width: 1px;
                    border-color: rgba(255, 255, 255, 0.1);
                    border-radius: 12px;
                    for nx[i] in root.sylph-note-x : Rectangle {
                        x: 6px + nx * (parent.width - 12px);
                        y: 6px + root.sylph-note-y[i] * (parent.height - 22px);
                        width: max(5px, root.sylph-note-w[i] * (parent.width - 12px) - 2px);
                        height: 10px;
                        border-radius: 4px;
                        background: i == root.sylph-cur-note ? root.accent : root.live-ink.with-alpha(0.35);
                    }
                    Rectangle {
                        x: 6px + root.sylph-playhead * (parent.width - 12px);
                        width: 2px;
                        height: 100%;
                        background: root.live-ink.with-alpha(0.7);
                    }
                }
                HorizontalLayout {
                    spacing: 10px;
                    height: 92px;
                    ScopeSurface {
                        width: 150px;
                        ink: root.live-ink;
                        accent: root.accent;
                        border-width: 1px;
                        border-color: rgba(255, 255, 255, 0.1);
                        border-radius: 12px;
                        Rectangle {
                            x: 6px + (1.0 - root.sylph-f2) * (parent.width - 26px);
                            y: 6px + root.sylph-f1 * (parent.height - 26px);
                            width: 14px;
                            height: 14px;
                            border-radius: 7px;
                            background: root.accent.with-alpha(0.3 + 0.7 * root.sylph-level);
                        }
                    }
                    VerticalLayout {
                        spacing: 4px;
                        Text { text: root.sylph-ph + "   " + root.sylph-pitch; font-size: 26px; color: root.live-ink; }
                        Text { text: root.sylph-line; font-size: 13px; color: root.live-ink.with-alpha(0.7); overflow: elide; }
                        Rectangle {
                            height: 8px;
                            background: root.live-ink.with-alpha(0.1);
                            border-radius: 4px;
                            Rectangle {
                                width: parent.width * root.sylph-level;
                                background: root.accent;
                                border-radius: 4px;
                            }
                        }
                    }
                }
            }

            // --- Beads: the real grain cloud -- a scrolling capture-
            // buffer snapshot with each currently active grain
            // plotted at its real read position, glowing by its real
            // envelope amplitude. ---
            if !root.on-home && root.active-kind == 14 : VerticalLayout {
                padding-bottom: 8px;
                spacing: 6px;
                InstrumentHeading {
                    caption: "TEXTURE SYNTHESIZER";
                    title: root.beads-delay-mode ? "DELAY" : root.beads-mode-name;
                    ink: root.live-ink; accent: root.accent;
                }
                InstrumentLabel {
                    text: (root.beads-frozen ? "FROZEN" : "CAPTURING") + " / " + root.beads-grain-x.length + " ACTIVE GRAINS";
                    ink: root.live-ink;
                }
                ScopeSurface {
                    ink: root.live-ink;
                    accent: root.accent;
                    vertical-stretch: 1;
                    border-width: 1px;
                    border-color: rgba(255, 255, 255, 0.1);
                    border-radius: 12px;
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.12);
                    }
                    // The buffer waveform, as a real connected curve.
                    SignalTrace {
                        width: 100%; height: 100%;
                        source-height: 150;
                        mid-x: root.beads-waveform-mid-x;
                        mid-y: root.beads-waveform-mid-y;
                        lengths: root.beads-waveform-length;
                        angles: root.beads-waveform-angle;
                        trace: root.accent.with-alpha(0.7);
                    }
                    // Each active grain, scattered along the buffer
                    // at its real read position, glowing by its real
                    // envelope amplitude.
                    for i in root.beads-grain-x.length : Rectangle {
                        property <float> b: root.beads-grain-brightness[i];
                        x: 8px + root.beads-grain-x[i] * (parent.width - 16px) - self.width / 2;
                        y: parent.height * (0.8 - self.b * 0.6) - self.height / 2;
                        width: 5px + self.b * 9px;
                        height: self.width;
                        border-radius: self.width / 2;
                        background: root.accent.with-alpha(0.25 + self.b * 0.75);

                    }
                }
                InstrumentLabel { text: "X  BUFFER POSITION / Y  ENVELOPE"; ink: root.live-ink; }
            }

            // --- Umbra: real category badge + clip LED + an
            // oscilloscope of the actual processed output (works the
            // same regardless of which of the 24 algorithms is
            // active) + this algorithm's real per-slot parameter
            // meters. ---
            if !root.on-home && root.active-kind == 15 : VerticalLayout {
                padding-bottom: 8px;
                spacing: 6px;
                Text {
                    text: "MULTI EFFECT / CATEGORY";
                    color: root.live-ink.with-alpha(0.7);
                    font-family: "JetBrains Mono";
                    font-size: 13px;
                    letter-spacing: 0.5px;
                }
                HorizontalLayout {
                    spacing: 8px;
                    height: 16px;
                    Rectangle {
                        width: 10px; height: 10px;
                        y: 3px;
                        border-radius: 5px;
                        background: root.black-hole-category-colors[root.black-hole-category-index];
                    }
                    Text {
                        text: root.black-hole-category-name;
                        color: root.black-hole-category-colors[root.black-hole-category-index];
                        font-family: "JetBrains Mono";
                        font-weight: 700;
                        font-size: 13px;
                    }
                    Rectangle { horizontal-stretch: 1; }
                    Rectangle {
                        width: 10px; height: 10px;
                        y: 3px;
                        border-radius: 5px;
                        background: root.black-hole-clip ? #FF4D4D : rgba(255, 255, 255, 0.12);
                    }
                    Text {
                        text: "CLIP";
                        color: root.black-hole-clip ? #FF4D4D : rgba(255, 255, 255, 0.3);
                        font-family: "JetBrains Mono";
                        font-size: 13px;
                    }
                }
                Text {
                    text: root.black-hole-algorithm-name;
                    color: root.black-hole-category-colors[root.black-hole-category-index];
                    font-family: "Space Grotesk";
                    font-weight: 700;
                    font-size: 28px;
                    overflow: elide;
                }
                Rectangle { height: 4px; }
                Text {
                    text: "OUTPUT";
                    color: root.live-ink.with-alpha(0.7);
                    font-family: "JetBrains Mono";
                    font-size: 13px;
                    letter-spacing: 0.5px;
                }
                ScopeSurface {
                    ink: root.live-ink;
                    accent: root.accent;
                    height: 90px;
                    border-width: 1px;
                    border-color: rgba(255, 255, 255, 0.1);
                    border-radius: 4px;
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: rgba(255, 255, 255, 0.12);
                    }
                    SignalTrace {
                        width: 100%; height: 100%;
                        source-height: 110;
                        mid-x: root.black-hole-waveform-mid-x;
                        mid-y: root.black-hole-waveform-mid-y;
                        lengths: root.black-hole-waveform-length;
                        angles: root.black-hole-waveform-angle;
                        trace: root.accent.with-alpha(0.7);
                    }
                }
                Rectangle { height: 4px; }
                Text {
                    text: "PARAMETERS";
                    color: root.live-ink.with-alpha(0.7);
                    font-family: "JetBrains Mono";
                    font-size: 13px;
                    letter-spacing: 0.5px;
                }
                HorizontalLayout {
                    spacing: 10px;
                    for i in [0, 1, 2] : ValueTrack {
                        label: i < root.black-hole-param-labels.length ? root.black-hole-param-labels[i] : "";
                        value: i < root.black-hole-param-values.length ? root.black-hole-param-values[i] : 0;
                        ink: root.live-ink;
                        accent: i < root.black-hole-param-bold.length && root.black-hole-param-bold[i] ? #e59df2 : root.accent;
                    }
                }
            }

            // --- Queen of Pentacles: the real chaotic-map trajectory
            // + live CV/Gate/Delta output state. ---
            if !root.on-home && root.active-kind == 16 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "CHAOS / GATE + CV";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: "MAP";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                Text {
                    text: root.qop-map-name + "  r=" + Math.round(root.qop-r * 1000) / 1000 + (root.qop-frozen ? "  (frozen)" : "");
                    color: root.accent;
                    font-family: "Space Grotesk";
                    font-weight: 700;
                    font-size: 20px;
                    wrap: word-wrap;
                    width: 260px;
                }
                Rectangle { height: 4px; }
                Text {
                    text: "TRAJECTORY";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                Rectangle {
                    height: 110px;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                    border-radius: 4px;
                    Rectangle {
                        y: parent.height * (1.0 - root.qop-threshold);
                        width: 100%; height: 1px;
                        background: rgba(255, 80, 80, 0.4);
                    }
                    for i in root.qop-trajectory-mid-x.length : VectorSegment {
                        center-x: root.qop-trajectory-mid-x[i] * 1px;
                        center-y: root.qop-trajectory-mid-y[i] * 1px;
                        delta-x: root.qop-trajectory-length[i] * cos(root.qop-trajectory-angle[i] * 1deg);
                        delta-y: root.qop-trajectory-length[i] * sin(root.qop-trajectory-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.8); line-width: 2px;
                    }
                }
                Rectangle { height: 4px; }
                HorizontalLayout {
                    spacing: 14px;
                    height: 40px;
                    Rectangle {
                        width: 14px; height: 14px;
                        y: 4px;
                        border-radius: 7px;
                        background: root.qop-gate ? root.accent : root.live-ink.with-alpha(0.12);
                    }
                    VerticalLayout {
                        Text { text: root.qop-gate-mode-name; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; }
                        Text { text: "CV " + Math.round(root.qop-cv * 100) + "%  smooth " + Math.round(root.qop-smooth-cv * 100) + "%"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; }
                        Text { text: "delta " + Math.round(root.qop-delta * 100) + "%"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; }
                    }
                }

                }
            }

            // --- Natural Gate: two mirrored channel panels, each a
            // real envelope trace (the same value simultaneously
            // driving the VCA and the lowpass brightness) + a hit LED.
            if !root.on-home && root.active-kind == 17 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "DYNAMICS / DUAL ENVELOPE";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: "ENVELOPES";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                HorizontalLayout {
                    spacing: 10px;
                    vertical-stretch: 1;
                    VerticalLayout {
                        spacing: 4px;
                        HorizontalLayout {
                            spacing: 6px;
                            height: 16px;
                            Text { text: "CH1"; color: root.accent; font-family: "JetBrains Mono"; font-weight: 700; font-size: 12px; }
                            Rectangle { horizontal-stretch: 1; }
                            Rectangle {
                                width: 8px; height: 8px; y: 2px;
                                border-radius: 4px;
                                background: root.ng-ch1-hit ? root.accent : root.live-ink.with-alpha(0.12);
                            }
                        }
                        Rectangle {
                            vertical-stretch: 1;
                            border-width: 1px;
                            border-color: root.live-ink.with-alpha(0.1);
                            border-radius: 4px;
                            background: root.accent.with-alpha(root.ng-ch1-open * 0.12);
                            for i in root.ng-ch1-trace-mid-x.length : VectorSegment {
                        center-x: root.ng-ch1-trace-mid-x[i] * 1px;
                        center-y: root.ng-ch1-trace-mid-y[i] * 1px;
                        delta-x: root.ng-ch1-trace-length[i] * cos(root.ng-ch1-trace-angle[i] * 1deg);
                        delta-y: root.ng-ch1-trace-length[i] * sin(root.ng-ch1-trace-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.8); line-width: 2px;
                    }
                        }
                        Text { text: "open " + Math.round(root.ng-ch1-open * 100) + "%"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; }
                    }
                    VerticalLayout {
                        spacing: 4px;
                        HorizontalLayout {
                            spacing: 6px;
                            height: 16px;
                            Text { text: "CH2"; color: root.accent; font-family: "JetBrains Mono"; font-weight: 700; font-size: 12px; }
                            Rectangle { horizontal-stretch: 1; }
                            Rectangle {
                                width: 8px; height: 8px; y: 2px;
                                border-radius: 4px;
                                background: root.ng-ch2-hit ? root.accent : root.live-ink.with-alpha(0.12);
                            }
                        }
                        Rectangle {
                            vertical-stretch: 1;
                            border-width: 1px;
                            border-color: root.live-ink.with-alpha(0.1);
                            border-radius: 4px;
                            background: root.accent.with-alpha(root.ng-ch2-open * 0.12);
                            for i in root.ng-ch2-trace-mid-x.length : VectorSegment {
                        center-x: root.ng-ch2-trace-mid-x[i] * 1px;
                        center-y: root.ng-ch2-trace-mid-y[i] * 1px;
                        delta-x: root.ng-ch2-trace-length[i] * cos(root.ng-ch2-trace-angle[i] * 1deg);
                        delta-y: root.ng-ch2-trace-length[i] * sin(root.ng-ch2-trace-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.8); line-width: 2px;
                    }
                        }
                        Text { text: "open " + Math.round(root.ng-ch2-open * 100) + "%"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; }
                    }
                }

                }
            }

            // --- Turing Machine: the real 16-bit shift register as a
            // 4x4 grid, plus the real Locks-derived keep-probability
            // and lock-side state. ---
            if !root.on-home && root.active-kind == 18 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "RANDOM / SHIFT REGISTER";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: "REGISTER";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 14px;
                    letter-spacing: 0.5px;
                }
                Rectangle {
                    height: 176px;
                    for i in root.tm-bits.length : Rectangle {
                        Text {
                            x: 6px; y: 4px; text: i + 1;
                            color: parent.lit ? root.live-bg : root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono"; font-size: 14px;
                        }

                        property <bool> active: i < root.tm-active-len;
                        property <bool> lit: i < root.tm-bits.length && root.tm-bits[i];
                        property <bool> write-here: i == root.tm-write-index;
                        x: mod(i, 4) * (parent.width / 4);
                        y: floor(i / 4) * (parent.height / 4);
                        width: parent.width / 4 - 5px;
                        height: parent.height / 4 - 5px;
                        border-radius: 8px;
                        opacity: self.active ? 1.0 : 0.25;
                        background: self.lit ? root.accent.with-alpha(0.85) : root.live-ink.with-alpha(0.07);
                        border-width: self.write-here ? 2px : 1px;
                        border-color: self.write-here ? #ffffff : root.live-ink.with-alpha(0.15);
                        animate background { duration: 60ms; }
                    }
                }
                Rectangle { height: 2px; }
                HorizontalLayout {
                    spacing: 10px;
                    height: 14px;
                    Rectangle {
                        width: 10px; height: 10px; y: 2px;
                        border-radius: 5px;
                        background: root.tm-pulse ? root.accent : root.live-ink.with-alpha(0.12);
                    }
                    Text { text: "pulse"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 14px; }
                    Text { text: "cv " + Math.round(root.tm-cv * 100) + "%"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 14px; }
                    Rectangle { horizontal-stretch: 1; }
                    Text {
                        text: root.tm-double-locked ? "dbl lock" : (root.tm-inverted-feedback ? "locking" : "");
                        color: root.tm-double-locked ? #FFA040 : root.live-ink.with-alpha(0.72);
                        font-family: "JetBrains Mono";
                        font-size: 14px;
                    }
                }
                Rectangle {
                    height: 8px;
                    border-radius: 8px;
                    background: root.live-ink.with-alpha(0.1);
                    Rectangle {
                        x: 0px; y: 0px;
                        width: parent.width * root.tm-keep-probability;
                        height: 100%;
                        border-radius: 8px;
                        background: root.tm-inverted-feedback ? #FFA040 : root.accent;
                        animate width { duration: 80ms; }
                    }
                }
                Text { text: "keep probability " + Math.round(root.tm-keep-probability * 100) + "%"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 14px; }

                }
            }

            // --- Rainmaker: the real 16-tap timing map -- each tap
            // positioned by its true GRID+GROOVE-adjusted delay time,
            // height/brightness from its real level, color from its
            // real pan, muted taps greyed rather than hidden. ---
            if !root.on-home && root.active-kind == 19 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "RHYTHMIC / TAP MAP";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: root.rm-grid-label + "  --  " + root.rm-groove-name + " " + Math.round(root.rm-groove-amount * 100) + "%";
                    color: root.accent;
                    font-family: "Space Grotesk";
                    font-weight: 700;
                    font-size: 16px;
                    wrap: word-wrap;
                    width: 260px;
                }
                Rectangle { height: 4px; }
                Text {
                    text: "TAP MAP";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                Rectangle {
                    vertical-stretch: 1;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                    border-radius: 4px;
                    // Beat-boundary gridlines.
                    for b in [1, 2, 3, 4, 5, 6, 7] : Rectangle {
                        property <float> frac: b / max(1.0, root.rm-beats-spanned);
                        visible: self.frac <= 1.0;
                        x: self.frac * parent.width;
                        width: 1px; height: 100%;
                        background: root.live-ink.with-alpha(0.08);
                    }
                    Rectangle {
                        y: parent.height - 1px;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.15);
                    }
                    for i in root.rm-tap-time.length : Rectangle {
                        property <float> lvl: root.rm-tap-level[i];
                        property <float> pan: root.rm-tap-pan[i];
                        property <bool> muted: root.rm-tap-muted[i];
                        x: root.rm-tap-time[i] * (parent.width - 6px);
                        width: 6px;
                        height: max(3px, self.lvl * (parent.height - 6px));
                        y: parent.height - self.height;
                        border-radius: 2px;
                        opacity: self.muted ? 0.25 : 1.0;
                        background: self.pan < -0.15 ? #4090E0.with-alpha(0.5 + self.lvl * 0.5) : self.pan > 0.15 ? root.accent.with-alpha(0.5 + self.lvl * 0.5) : root.live-ink.with-alpha(0.6 + self.lvl * 0.4);
                        animate height { duration: 80ms; }
                    }
                }

                }
            }

            // --- StarLab: real texture/mode badges + a moving LFO
            // phase indicator + a real oscilloscope of the processed
            // output + a real tank-energy meter. ---
            if !root.on-home && root.active-kind == 20 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "REVERB / TEXTURE";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                HorizontalLayout {
                    spacing: 8px;
                    height: 16px;
                    Rectangle {
                        width: 10px; height: 10px; y: 3px;
                        border-radius: 5px;
                        background: root.starlab-texture-colors[root.starlab-texture-index];
                    }
                    Text {
                        text: root.starlab-texture-name + (root.starlab-karplus ? "  (Karplus)" : "") + (root.starlab-infinite ? "  \u{221E}" : "");
                        color: root.starlab-texture-colors[root.starlab-texture-index];
                        font-family: "JetBrains Mono";
                        font-weight: 700;
                        font-size: 12px;
                    }
                }
                Rectangle {
                    height: 100px;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                    border-radius: 4px;
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.12);
                    }
                    for i in root.starlab-waveform-mid-x.length : VectorSegment {
                        center-x: root.starlab-waveform-mid-x[i] * 1px;
                        center-y: root.starlab-waveform-mid-y[i] * 1px;
                        delta-x: root.starlab-waveform-length[i] * cos(root.starlab-waveform-angle[i] * 1deg);
                        delta-y: root.starlab-waveform-length[i] * sin(root.starlab-waveform-angle[i] * 1deg);
                        trace: root.starlab-texture-colors[root.starlab-texture-index].with-alpha(0.8); line-width: 2px;
                    }
                    // Real LFO phase, as a dot sweeping the top edge.
                    Rectangle {
                        x: root.starlab-lfo-phase * (parent.width - 8px);
                        y: -3px;
                        width: 8px; height: 8px;
                        border-radius: 4px;
                        background: #FFA040;
                    }
                }
                Rectangle { height: 2px; }
                Text { text: "TANK ENERGY"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; letter-spacing: 0.5px; }
                Rectangle {
                    height: 8px;
                    border-radius: 4px;
                    background: root.live-ink.with-alpha(0.1);
                    Rectangle {
                        x: 0px; y: 0px;
                        width: parent.width * root.starlab-tank-energy;
                        height: 100%;
                        border-radius: 4px;
                        background: root.starlab-texture-colors[root.starlab-texture-index];
                        animate width { duration: 120ms; }
                    }
                }

                }
            }

            // --- Warps: real carrier/modulator/output traces
            // overlaid (so how two signals combine into a third is
            // visible at a glance), or a real 12-band vocoder meter
            // when that algorithm slot is engaged. ---
            if !root.on-home && root.active-kind == 21 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "MODULATION / CROSSOVER";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: root.warps-algorithm-name + (root.warps-osc-enabled ? "  (osc: " + root.warps-osc-waveform-name + ")" : "") + (root.warps-vocoder-frozen ? "  frozen" : "");
                    color: root.accent;
                    font-family: "Space Grotesk";
                    font-weight: 700;
                    font-size: 16px;
                    wrap: word-wrap;
                    width: 260px;
                }
                Rectangle { height: 4px; }
                if !root.warps-is-vocoder : VerticalLayout {
                    spacing: 3px;
                    Text { text: "CARRIER / MODULATOR / OUTPUT"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; letter-spacing: 0.5px; }
                    Rectangle {
                        vertical-stretch: 1;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.1);
                        border-radius: 4px;
                        Rectangle {
                            y: parent.height / 2;
                            width: 100%; height: 1px;
                            background: root.live-ink.with-alpha(0.1);
                        }
                        for i in root.warps-carrier-mid-x.length : VectorSegment {
                        center-x: root.warps-carrier-mid-x[i] * 1px;
                        center-y: root.warps-carrier-mid-y[i] * 1px;
                        delta-x: root.warps-carrier-length[i] * cos(root.warps-carrier-angle[i] * 1deg);
                        delta-y: root.warps-carrier-length[i] * sin(root.warps-carrier-angle[i] * 1deg);
                        trace: #4090E0.with-alpha(0.55); line-width: 2px;
                    }
                        for i in root.warps-modulator-mid-x.length : VectorSegment {
                        center-x: root.warps-modulator-mid-x[i] * 1px;
                        center-y: root.warps-modulator-mid-y[i] * 1px;
                        delta-x: root.warps-modulator-length[i] * cos(root.warps-modulator-angle[i] * 1deg);
                        delta-y: root.warps-modulator-length[i] * sin(root.warps-modulator-angle[i] * 1deg);
                        trace: #FFA040.with-alpha(0.55); line-width: 2px;
                    }
                        for i in root.warps-output-mid-x.length : VectorSegment {
                        center-x: root.warps-output-mid-x[i] * 1px;
                        center-y: root.warps-output-mid-y[i] * 1px;
                        delta-x: root.warps-output-length[i] * cos(root.warps-output-angle[i] * 1deg);
                        delta-y: root.warps-output-length[i] * sin(root.warps-output-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.9); line-width: 2px;
                    }
                    }
                }
                if root.warps-is-vocoder : VerticalLayout {
                    spacing: 3px;
                    Text { text: "VOCODER BANDS"; color: root.live-ink.with-alpha(0.72); font-family: "JetBrains Mono"; font-size: 12px; letter-spacing: 0.5px; }
                    HorizontalLayout {
                        vertical-stretch: 1;
                        spacing: 3px;
                        for i in root.warps-vocoder-bands.length : Rectangle {
                            horizontal-stretch: 1;
                            Rectangle {
                                y: parent.height - self.height;
                                width: 100%;
                                height: max(2px, min(1.0, root.warps-vocoder-bands[i]) * parent.height);
                                border-radius: 2px;
                                background: root.accent.with-alpha(0.5 + min(1.0, root.warps-vocoder-bands[i]) * 0.5);
                                animate height { duration: 60ms; }
                            }
                        }
                    }
                }

                }
            }

            // --- Mixer: the console board, one strip per app. ---
            if !root.on-home && root.active-kind == 22 && !root.flavour.on : MixerBoard {
                width: parent.width - 36px;
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                names: root.mixer-names; faders: root.mixer-fader; lives: root.mixer-live; dbs: root.mixer-dbs;
                muted: root.mixer-muted; solo: root.mixer-solo; armed: root.mixer-armed; monitor: root.mixer-monitor; hear: root.mixer-hear; studio-recording: root.mixer-studio-recording; selected: root.mixer-selected;
                master: root.mixer-master / 1.5; master-db: root.mixer-master-db;
                touched(c, d, a) => { root.mixer-touched(c, d, a); }
            }

            if !root.on-home && root.active-kind == 22 && root.flavour.on : NiMixerBoard {
                horizontal-stretch: 1; f: root.flavour;
                names: root.mixer-names; faders: root.mixer-fader; lives: root.mixer-live; dbs: root.mixer-dbs;
                muted: root.mixer-muted; solo: root.mixer-solo; armed: root.mixer-armed; monitor: root.mixer-monitor; hear: root.mixer-hear; studio-recording: root.mixer-studio-recording; selected: root.mixer-selected;
                master: root.mixer-master / 1.5; master-db: root.mixer-master-db;
                touched(c, d, a) => { root.mixer-touched(c, d, a); }
            }

            // --- CV Out: real per-channel output levels (manual
            // offset + external modulation), as a compact 8x4 grid --
            // the same value actually sent as a MIDI CC. ---
            if !root.on-home && root.active-kind == 23 && !root.flavour.on : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "CONTROL / MIDI OUTPUT";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                Text {
                    text: "MIDI CHANNEL " + root.cv-out-midi-channel;
                    color: root.accent;
                    font-family: "JetBrains Mono";
                    font-weight: 700;
                    font-size: 12px;
                }
                Rectangle { height: 4px; }
                Text {
                    text: "32 OUTPUTS";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                Rectangle {
                    vertical-stretch: 1;
                    for i in root.cv-out-levels.length : Rectangle {
                        property <float> lvl: root.cv-out-levels[i];
                        property <int> num: i < root.cv-out-numbers.length ? root.cv-out-numbers[i] : i + 1;
                        x: mod(i, 8) * (parent.width / 8);
                        y: floor(i / 8) * (parent.height / 4);
                        width: parent.width / 8 - 4px;
                        height: parent.height / 4 - 4px;
                        border-radius: 3px;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.1);
                        background: root.accent.with-alpha(0.12 + self.lvl * 0.75);
                        animate background { duration: 60ms; }
                        Text {
                            text: parent.num;
                            color: parent.lvl > 0.5 ? #0a0a0a : root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                            horizontal-alignment: center;
                            vertical-alignment: center;
                            width: 100%; height: 100%;
                        }
                    }
                }

                }
            }

            if !root.on-home && root.active-kind == 23 && root.flavour.on : FlavourCvOutPanel {
                width: max(306px, (root.display-width - 56px) * 0.52); f: root.flavour;
                channel: root.cv-out-midi-channel; levels: root.cv-out-levels; numbers: root.cv-out-numbers;
            }

            // --- Magnito: the real hysteresis-loop XY trace (input
            // vs. output across the tape-saturation follower) plus
            // real tape-character meters. ---
            if !root.on-home && root.active-kind == 24 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "TAPE / SATURATION";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 4px;
                HorizontalLayout {
                    spacing: 8px;
                    height: 16px;
                    Text {
                        text: "HYSTERESIS LOOP";
                        color: root.live-ink.with-alpha(0.72);
                        font-family: "JetBrains Mono";
                        font-size: 12px;
                        letter-spacing: 0.5px;
                    }
                    Rectangle { horizontal-stretch: 1; }
                    Text {
                        text: root.magnito-unlimited ? "UNLIMITED" : "bias " + Math.round(root.magnito-bias * 100) + "%";
                        color: root.magnito-unlimited ? #FF4D4D : root.live-ink.with-alpha(0.72);
                        font-family: "JetBrains Mono";
                        font-size: 12px;
                    }
                }
                HorizontalLayout {
                    alignment: center;
                    Rectangle {
                        width: 108px; height: 108px;
                        border-width: 1px;
                        border-color: root.live-ink.with-alpha(0.1);
                        border-radius: 4px;
                        // Reference diagonal -- what a perfectly clean,
                        // uncolored signal would trace.
                        VectorSegment {
                            center-x: parent.width / 2; center-y: parent.height / 2;
                            delta-x: parent.width / 1px - 4; delta-y: -parent.height / 1px + 4;
                            trace: root.live-ink.with-alpha(0.16); line-width: 1px;
                        }
                        for i in root.magnito-loop-mid-x.length : VectorSegment {
                        center-x: root.magnito-loop-mid-x[i] * (108px / 132);
                        center-y: root.magnito-loop-mid-y[i] * (108px / 132);
                        delta-x: root.magnito-loop-length[i] * (108.0 / 132.0) * cos(root.magnito-loop-angle[i] * 1deg);
                        delta-y: root.magnito-loop-length[i] * (108.0 / 132.0) * sin(root.magnito-loop-angle[i] * 1deg);
                        trace: root.magnito-unlimited ? #FF4D4D.with-alpha(0.8) : root.accent.with-alpha(0.8); line-width: 2px;
                    }
                    }
                }
                Rectangle { height: 2px; }
                Text {
                    text: "WOW / FLUTTER";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                Rectangle {
                    height: 46px;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                    border-radius: 4px;
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.08);
                    }
                    for i in root.magnito-wobble-mid-x.length : VectorSegment {
                        center-x: root.magnito-wobble-mid-x[i] * 1px;
                        center-y: root.magnito-wobble-mid-y[i] * 1px;
                        delta-x: root.magnito-wobble-length[i] * cos(root.magnito-wobble-angle[i] * 1deg);
                        delta-y: root.magnito-wobble-length[i] * sin(root.magnito-wobble-angle[i] * 1deg);
                        trace: #FFA040.with-alpha(0.7); line-width: 2px;
                    }
                }
                Rectangle { height: 4px; }
                HorizontalLayout {
                    spacing: 10px;
                    height: 24px;
                    for m in [
                        { label: "WOW/FL", value: root.magnito-wow-flutter-depth },
                        { label: "HISS", value: root.magnito-hiss-level },
                        { label: "WEAR", value: root.magnito-wear },
                        { label: "OUT", value: root.magnito-output-peak },
                    ] : VerticalLayout {
                        spacing: 2px;
                        Rectangle {
                            height: 6px;
                            border-radius: 3px;
                            background: root.live-ink.with-alpha(0.1);
                            Rectangle {
                                x: 0px; y: 0px;
                                width: parent.width * min(1.0, m.value);
                                height: 100%;
                                border-radius: 3px;
                                background: root.accent.with-alpha(0.75);
                                animate width { duration: 80ms; }
                            }
                        }
                        Text {
                            text: m.label;
                            color: root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                        }
                    }
                    Rectangle {
                        width: 10px; height: 10px; y: 2px;
                        border-radius: 5px;
                        background: root.magnito-dropout ? #FF4D4D : root.live-ink.with-alpha(0.12);
                    }
                }

                }
            }

            // --- Settings: the real accent/background color wheel
            // (hue + saturation picked directly off it; brightness
            // stays a plain browsed row, like every other Settings
            // value) -- see `ThemeExtra`. ---
            if !root.on-home && root.active-kind == 25 && !root.flavour.on : SettingsPanel {
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                width: parent.width - 36px;paper:root.live-bg;ink:root.live-ink;accent:root.accent;
                names:root.row-names;values:root.row-values;groups:root.row-is-group;selected:root.selected-row;above:root.more-above;below:root.more-below;
                section:root.settings-section;detail:root.settings-detail;value:root.settings-value;help:root.settings-help;
                output:root.settings-output;input:root.settings-input;count:root.settings-count;
                marker-x:root.theme-marker-x;marker-y:root.theme-marker-y;editing-bg:root.theme-editing-bg;hex:root.theme-hex;
                accent-swatch:root.theme-accent-swatch;bg-swatch:root.theme-bg-swatch;
                pick(x,y)=>{root.theme-wheel-picked(x,y);}
            }

            if !root.on-home && root.active-kind == 25 && root.flavour.on : FlavourSettingsPanel {
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                width: parent.width - 36px; f: root.flavour;
                names:root.row-names;values:root.row-values;groups:root.row-is-group;selected:root.selected-row;above:root.more-above;below:root.more-below;
                section:root.settings-section;detail:root.settings-detail;value:root.settings-value;help:root.settings-help;
                output:root.settings-output;input:root.settings-input;count:root.settings-count;
                marker-x:root.theme-marker-x;marker-y:root.theme-marker-y;editing-bg:root.theme-editing-bg;hex:root.theme-hex;
                accent-swatch:root.theme-accent-swatch;bg-swatch:root.theme-bg-swatch;
                pick(x,y)=>{root.theme-wheel-picked(x,y);}
            }

            // --- Tonestack: the real post-chain output waveform +
            // level/gate telemetry (see `TonestackExtra`). ---
            if !root.on-home && root.active-kind == 26 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "TONE / SIGNAL CHAIN";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                HorizontalLayout {
                    spacing: 8px;
                    height: 16px;
                    Text {
                        text: root.tonestack-voicing-name;
                        color: root.accent;
                        font-family: "JetBrains Mono";
                        font-weight: 700;
                        font-size: 12px;
                    }
                    Rectangle { horizontal-stretch: 1; }
                    Rectangle {
                        width: 10px; height: 10px; y: 3px;
                        border-radius: 5px;
                        background: root.tonestack-gate-closed ? #FF4D4D : root.live-ink.with-alpha(0.12);
                    }
                    Text {
                        text: root.tonestack-gate-closed ? "GATED" : "open";
                        color: root.tonestack-gate-closed ? #FF4D4D : root.live-ink.with-alpha(0.72);
                        font-family: "JetBrains Mono";
                        font-size: 12px;
                    }
                }
                Rectangle {
                    height: 90px;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                    border-radius: 4px;
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.08);
                    }
                    for i in root.tonestack-waveform-mid-x.length : VectorSegment {
                        center-x: root.tonestack-waveform-mid-x[i] * 1px;
                        center-y: root.tonestack-waveform-mid-y[i] * 1px;
                        delta-x: root.tonestack-waveform-length[i] * cos(root.tonestack-waveform-angle[i] * 1deg);
                        delta-y: root.tonestack-waveform-length[i] * sin(root.tonestack-waveform-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.85); line-width: 2px;
                    }
                }
                Rectangle { height: 2px; }
                Text {
                    text: "OUTPUT";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                    letter-spacing: 0.5px;
                }
                Rectangle {
                    height: 8px;
                    border-radius: 4px;
                    background: root.live-ink.with-alpha(0.1);
                    Rectangle {
                        x: 0px; y: 0px;
                        width: parent.width * min(1.0, root.tonestack-output-peak);
                        height: 100%;
                        border-radius: 4px;
                        background: root.tonestack-output-peak > 0.95 ? #FF4D4D : root.accent;
                        animate width { duration: 60ms; }
                    }
                }

                }
            }

            // --- Sample Drum: the real per-channel output waveform
            // + slice position (see `SampleDrumExtra`). ---
            if !root.on-home && root.active-kind == 27 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "SAMPLE / SLICE ENGINE";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                HorizontalLayout {
                    spacing: 8px;
                    height: 16px;
                    Text {
                        text: "CH" + (root.sample-drum-channel + 1);
                        color: root.accent;
                        font-family: "JetBrains Mono";
                        font-weight: 700;
                        font-size: 12px;
                    }
                    Text {
                        text: root.sample-drum-sample-name;
                        color: root.live-ink.with-alpha(0.72);
                        font-family: "JetBrains Mono";
                        font-size: 12px;
                        vertical-alignment: center;
                    }
                    Rectangle { horizontal-stretch: 1; }
                    Text {
                        text: "slice " + (root.sample-drum-step-index + 1) + "/" + root.sample-drum-num-slices;
                        color: root.live-ink.with-alpha(0.72);
                        font-family: "JetBrains Mono";
                        font-size: 12px;
                    }
                }
                Rectangle {
                    height: 88px;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                    border-radius: 4px;
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.08);
                    }
                    for i in root.sample-drum-waveform-mid-x.length : VectorSegment {
                        center-x: root.sample-drum-waveform-mid-x[i] * 1px;
                        center-y: root.sample-drum-waveform-mid-y[i] * 1px;
                        delta-x: root.sample-drum-waveform-length[i] * cos(root.sample-drum-waveform-angle[i] * 1deg);
                        delta-y: root.sample-drum-waveform-length[i] * sin(root.sample-drum-waveform-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.85); line-width: 2px;
                    }
                }
                Text {
                    text: "SOURCE / SLICE BOUNDARIES";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                }

                // The source sample with its slice cut points marked
                // -- "designate when the cuts are going to be,
                // visually" (see `SampleDrumExtra::slice_bounds`).
                // The slice the next trigger will fire is highlighted.
                Rectangle {
                    height: 60px;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                    border-radius: 4px;
                    clip: true;
                    if root.sample-drum-slice-lowers.length > root.sample-drum-step-index && root.sample-drum-step-index >= 0 : Rectangle {
                        x: root.sample-drum-slice-lowers[root.sample-drum-step-index] * parent.width;
                        width: (root.sample-drum-slice-uppers[root.sample-drum-step-index] - root.sample-drum-slice-lowers[root.sample-drum-step-index]) * parent.width;
                        height: 100%;
                        background: root.accent.with-alpha(0.18);
                    }
                    Rectangle {
                        y: parent.height / 2;
                        width: 100%; height: 1px;
                        background: root.live-ink.with-alpha(0.08);
                    }
                    for peak[i] in root.sample-drum-source-waveform : Rectangle {
                        x: i * (parent.width / root.sample-drum-source-waveform.length);
                        y: parent.height / 2 - (peak * parent.height / 2);
                        width: (parent.width / root.sample-drum-source-waveform.length) + 1px;
                        height: peak * parent.height;
                        background: root.live-ink.with-alpha(0.55);
                    }
                    for lower[i] in root.sample-drum-slice-lowers : Rectangle {
                        x: lower * parent.width;
                        width: 1px;
                        height: 100%;
                        background: root.accent.with-alpha(0.7);
                    }
                }
                Text {
                    text: "PAD 1 / CH1  ·  PAD 2 / CH2";
                    color: root.live-ink.with-alpha(0.72);
                    font-family: "JetBrains Mono";
                    font-size: 12px;
                }

                }
            }

            // --- Visualizer: the real analyzer readout, or one of
            // the two audio-reactive pixel-art scenes (see
            // `VisualizerExtra`). ---
            if !root.on-home && root.active-kind == 28 : InstrumentPanel {
                width: max(306px, (root.display-width - 56px) * 0.52);
                caption: "SIGNAL / VISUALIZER";
                ink: root.live-ink; accent: root.accent;
                VerticalLayout {
                spacing: 6px;
                HorizontalLayout {
                    spacing: 8px;
                    height: 16px;
                    Text {
                        text: root.visualizer-scene-kind == 0 ? root.visualizer-mode-name : root.visualizer-scene-name;
                        color: root.accent;
                        font-family: "JetBrains Mono";
                        font-weight: 700;
                        font-size: 12px;
                    }
                    Rectangle { horizontal-stretch: 1; }
                    Rectangle {
                        width: 8px; height: 8px; y: 4px;
                        border-radius: 4px;
                        background: root.visualizer-monitor-on ? root.accent : root.live-ink.with-alpha(0.15);
                    }
                    Text {
                        text: root.visualizer-monitor-on ? "MON" : "muted";
                        color: root.visualizer-monitor-on ? root.accent : root.live-ink.with-alpha(0.72);
                        font-family: "JetBrains Mono";
                        font-size: 12px;
                    }
                }
                Rectangle {
                    height: 130px;
                    border-width: 1px;
                    border-color: root.live-ink.with-alpha(0.1);
                    border-radius: 4px;
                    clip: true;

                    if root.visualizer-scene-kind == 0 && root.visualizer-mode-kind == 0 : HorizontalLayout {
                        x: 4px; y: 4px;
                        width: parent.width - 8px; height: parent.height - 8px;
                        spacing: 2px;
                        for level in root.visualizer-spectrum : Rectangle {
                            horizontal-stretch: 1;
                            Rectangle {
                                y: parent.height - self.height;
                                width: 100%;
                                height: max(level, 0.01) * parent.height;
                                background: root.accent;
                            }
                        }
                    }

                    if root.visualizer-scene-kind == 0 && root.visualizer-mode-kind == 1 : Rectangle {
                        Rectangle {
                            y: parent.height / 2;
                            width: 100%; height: 1px;
                            background: root.live-ink.with-alpha(0.08);
                        }
                        for i in root.visualizer-waveform-mid-x.length : VectorSegment {
                        center-x: root.visualizer-waveform-mid-x[i] * 1px;
                        center-y: root.visualizer-waveform-mid-y[i] * 1px;
                        delta-x: root.visualizer-waveform-length[i] * cos(root.visualizer-waveform-angle[i] * 1deg);
                        delta-y: root.visualizer-waveform-length[i] * sin(root.visualizer-waveform-angle[i] * 1deg);
                        trace: root.accent.with-alpha(0.85); line-width: 2px;
                    }
                    }

                    if root.visualizer-scene-kind == 0 && root.visualizer-mode-kind == 3 : VerticalLayout {
                        x: 10px; y: 10px;
                        width: parent.width - 20px; height: parent.height - 20px;
                        spacing: 14px;
                        for row in [{ label: "PEAK", level: root.visualizer-peak-level }, { label: "RMS", level: root.visualizer-rms-level }] : VerticalLayout {
                            spacing: 4px;
                            Text {
                                text: row.label;
                                color: root.live-ink.with-alpha(0.72);
                                font-family: "JetBrains Mono";
                                font-size: 12px;
                            }
                            Rectangle {
                                height: 16px;
                                border-width: 1px;
                                border-color: root.live-ink.with-alpha(0.15);
                                Rectangle {
                                    x: 0px; y: 0px;
                                    width: parent.width * row.level;
                                    height: 100%;
                                    background: root.accent;
                                }
                            }
                        }
                    }

                    if root.visualizer-scene-kind == 0 && root.visualizer-mode-kind == 4 : VerticalLayout {
                        alignment: center;
                        Text {
                            horizontal-alignment: center;
                            text: root.visualizer-pitch-name;
                            color: root.accent;
                            font-family: "JetBrains Mono";
                            font-weight: 700;
                            font-size: 28px;
                        }
                    }

                    if root.visualizer-scene-kind == 0 && root.visualizer-mode-kind == 2 : VerticalLayout {
                        alignment: center;
                        Text {
                            horizontal-alignment: center;
                            text: "(spectrogram not rendered here)";
                            color: root.live-ink.with-alpha(0.72);
                            font-family: "JetBrains Mono";
                            font-size: 12px;
                        }
                    }

                    // Boxer -- bobs on bass energy, jabs both gloves
                    // outward on a beat hit.
                    if root.visualizer-scene-kind == 1 : Rectangle {
                        x: 0px; y: 0px; width: 100%; height: 100%;
                        property <length> bob: root.visualizer-bass-level * 6px;
                        property <length> punch: root.visualizer-beat-pulse * 26px;
                        Rectangle {
                            y: parent.height - 10px;
                            width: 100%; height: 1px;
                            background: root.live-ink.with-alpha(0.1);
                        }
                        Rectangle {
                            x: parent.width / 2 - 16px; y: parent.height - 44px - parent.bob;
                            width: 32px; height: 36px;
                            background: root.accent;
                            border-radius: 4px;
                        }
                        Rectangle {
                            x: parent.width / 2 - 9px; y: parent.height - 62px - parent.bob;
                            width: 18px; height: 18px;
                            background: root.accent;
                            border-radius: 4px;
                        }
                        Rectangle {
                            x: parent.width / 2 - 26px - parent.punch; y: parent.height - 48px - parent.bob;
                            width: 14px; height: 14px;
                            background: white;
                            border-radius: 7px;
                        }
                        Rectangle {
                            x: parent.width / 2 + 12px + parent.punch; y: parent.height - 48px - parent.bob;
                            width: 14px; height: 14px;
                            background: white;
                            border-radius: 7px;
                        }
                    }

                    // Car -- drives left to right on a loop, hops on
                    // a beat, headlight brightens with treble energy.
                    if root.visualizer-scene-kind == 2 : Rectangle {
                        x: 0px; y: 0px; width: 100%; height: 100%;
                        property <length> car-x-px: root.visualizer-car-x * (parent.width - 70px);
                        property <length> car-y: parent.height - 42px - root.visualizer-beat-pulse * 8px;
                        Rectangle {
                            y: parent.height - 10px;
                            width: 100%; height: 1px;
                            background: root.live-ink.with-alpha(0.1);
                        }
                        Rectangle {
                            x: parent.car-x-px; y: parent.car-y;
                            width: 70px; height: 18px;
                            background: root.accent;
                            border-radius: 6px;
                        }
                        Rectangle {
                            x: parent.car-x-px + 14px; y: parent.car-y - 9px;
                            width: 40px; height: 10px;
                            background: root.accent;
                            border-radius: 4px;
                        }
                        Rectangle {
                            x: parent.car-x-px + 64px; y: parent.car-y + 5px;
                            width: 6px; height: 6px;
                            background: white;
                            opacity: 0.35 + root.visualizer-treble-level * 0.65;
                            border-radius: 3px;
                        }
                    }

                    // Cat -- a maneki-neko DJ: head/ears nod on the
                    // beat, its raised paw swings side to side with
                    // every beat onset, boombox shows a tiny live
                    // spectrum readout.
                    if root.visualizer-scene-kind == 3 : Rectangle {
                        x: 0px; y: 0px; width: 100%; height: 100%;
                        property <length> bob: root.visualizer-beat-pulse * 5px;
                        property <length> paw-x: parent.width / 2 - 40px + (root.visualizer-cat-paw-left ? -1 : 1) * root.visualizer-beat-pulse * 14px;
                        Rectangle {
                            y: parent.height - 10px;
                            width: 100%; height: 1px;
                            background: root.live-ink.with-alpha(0.1);
                        }
                        // Body + head.
                        Rectangle {
                            x: parent.width / 2 - 26px; y: parent.height - 66px;
                            width: 52px; height: 50px;
                            background: white;
                            border-radius: 4px;
                        }
                        Rectangle {
                            x: parent.width / 2 - 22px; y: parent.height - 100px - parent.bob;
                            width: 44px; height: 38px;
                            background: white;
                            border-radius: 4px;
                        }
                        // Headphones.
                        for ear_x[i] in [parent.width / 2 - 30px, parent.width / 2 + 12px] : Rectangle {
                            x: ear_x; y: parent.height - 108px - parent.bob;
                            width: 18px; height: 18px;
                            background: black;
                            border-radius: 9px;
                            Rectangle {
                                x: 3px; y: 3px; width: 12px; height: 12px;
                                background: #cc1a10;
                                border-radius: 6px;
                            }
                        }
                        // Eyes + bell/collar.
                        for eye_x in [parent.width / 2 - 12px, parent.width / 2 + 6px] : Rectangle {
                            x: eye_x; y: parent.height - 84px - parent.bob;
                            width: 5px; height: 7px;
                            background: black;
                        }
                        Rectangle {
                            x: parent.width / 2 - 26px; y: parent.height - 56px;
                            width: 52px; height: 5px;
                            background: #cc1a10;
                        }
                        Rectangle {
                            x: parent.width / 2 - 5px; y: parent.height - 54px;
                            width: 9px; height: 9px;
                            background: #d6ae3a;
                            border-radius: 4px;
                        }
                        // Raised, swinging paw.
                        Rectangle {
                            x: parent.paw-x; y: parent.height - 108px - parent.bob;
                            width: 11px; height: 22px;
                            background: white;
                            border-radius: 2px;
                            Rectangle {
                                width: 100%; height: 5px;
                                background: #cc1a10;
                            }
                        }
                        // Boombox + tiny spectrum readout.
                        Rectangle {
                            x: parent.width / 2 - 40px; y: parent.height - 34px;
                            width: 80px; height: 24px;
                            background: #0a140a;
                            border-radius: 3px;
                        }
                        HorizontalLayout {
                            x: parent.width / 2 - 38px; y: parent.height - 46px;
                            width: 76px; height: 12px;
                            spacing: 2px;
                            for level in root.visualizer-spectrum : Rectangle {
                                horizontal-stretch: 1;
                                Rectangle {
                                    y: parent.height - self.height;
                                    width: 100%;
                                    height: max(level, 0.05) * parent.height;
                                    background: root.accent;
                                }
                            }
                        }
                    }
                }

                }
            }

            // --- Retro: the NES's own real rendered frame (see
            // `RetroExtra`) -- a plain image, not redrawn shapes, since
            // an emulated game's video is a real pixel buffer already,
            // not something worth re-describing as vector primitives.
            // Two entirely separate variants, not one panel that just
            // resizes -- "totally full screen" means no `InstrumentPanel`
            // chrome (its own caption row/border/padding) at all while
            // playing, not just a bigger box within it.
            if !root.on-home && root.active-kind == 30 && root.retro-menu-visible && !(root.flavour.on && root.flavour.family == 10) : RetroPanel {
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                width: parent.width - 36px;paper:root.live-bg;ink:root.live-ink;accent:root.accent;
                names:root.row-names;values:root.row-values;selected:root.selected-row;
                console:root.retro-console-name;consoles:root.retro-consoles;rom:root.retro-rom-name;loaded:root.retro-loaded-name;count:root.retro-rom-count;
                status:root.retro-status;running:root.retro-running;frame:root.retro-frame;has-frame:root.retro-has-frame;
                action(x,y)=>{root.theme-wheel-picked(x,y);}
            }

            if !root.on-home && root.active-kind == 30 && root.retro-menu-visible && root.flavour.on && root.flavour.family == 10 : GamesMenuPanel {
                f: root.flavour;
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                width: parent.width - 36px;paper:root.live-bg;ink:root.live-ink;accent:root.accent;
                names:root.row-names;values:root.row-values;selected:root.selected-row;
                console:root.retro-console-name;consoles:root.retro-consoles;rom:root.retro-rom-name;loaded:root.retro-loaded-name;count:root.retro-rom-count;
                status:root.retro-status;running:root.retro-running;frame:root.retro-frame;has-frame:root.retro-has-frame;
                action(x,y)=>{root.theme-wheel-picked(x,y);}
            }

            // Full-screen: no panel border, no caption, no padding --
            // just the game filling the entire 640x360 screen, edge to
            // edge, with the title/breadcrumb/bottom-bar chrome above
            // also collapsed via `hide-chrome`.
            if !root.on-home && root.active-kind == 30 && !root.retro-menu-visible : RetroGameView {
                frame: root.retro-frame; accent: root.accent;
                touch-visible: root.retro-touch-visible; codes: root.retro-touch-codes; labels: root.retro-touch-labels; rects: root.retro-touch-rects; held: root.retro-touch-down;
                action(x,y)=>{root.theme-wheel-picked(x,y);}
            }

            if !root.on-home && root.active-kind == 49 && (root.flavour.on && root.flavour.family == 1 && (root.flavour.bevel == 9px || root.flavour.bevel == 10px || root.flavour.bevel == 11px || root.flavour.bevel == 13px)) : HwCellsPanel {
                vertical-stretch: 1;
                f: root.flavour;
                cells: root.daw-cells;
                touched(x, y) => { root.screen-touched(x, y); }
            }

            if !root.on-home && root.active-kind == 49 && root.tape-family : TapeDawPanel {
                vertical-stretch: 1;
                f: root.flavour;
                cells: root.daw-cells;
                touched(x, y) => { root.screen-touched(x, y); }
            }

            if !root.on-home && root.active-kind == 49 && !(root.flavour.on && root.flavour.family == 1 && (root.flavour.bevel == 9px || root.flavour.bevel == 10px || root.flavour.bevel == 11px || root.flavour.bevel == 13px))  && !root.tape-family : DawPanel {
                vertical-stretch: 1;
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                cells: root.daw-cells;
                touched(x, y) => { root.screen-touched(x, y); }
            }

            if !root.on-home && root.active-kind == 50 && !root.flavour.on : SeqPanel {
                vertical-stretch: 1;
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                items: root.seq-items;
                touched(x, y) => { root.screen-touched(x, y); }
            }

            if !root.on-home && root.active-kind == 50 && root.flavour.on : FlavourSeqPanel {
                vertical-stretch: 1; f: root.flavour; app: root.active-app-name;
                items: root.seq-items;
                touched(x, y) => { root.screen-touched(x, y); }
            }

            if !root.on-home && root.active-kind == 45 && !root.flavour.on : ChopPanel {
                ink: root.live-ink; accent: root.accent; paper: root.live-bg;
                view:root.ch-view;pad:root.ch-pad;bank:root.ch-bank;banks:root.ch-banks;count:root.ch-count;
                filename:root.ch-filename;status:root.ch-status;names:root.ch-names;loaded:root.ch-loaded;heads:root.ch-heads;
                zoom-wave:root.ch-zoom-wave;wave-zoom:root.ch-wave-zoom;wave-start:root.ch-wave-start;source-seconds:root.ch-source-seconds;
                wave:root.ch-wave;markers:root.ch-markers;seconds:root.ch-seconds;
                previewing:root.ch-previewing;preview-head:root.ch-preview-head;
                ending:root.ch-ending;queued-pad:root.ch-queued-pad;sync:root.ch-sync;fit-samples:root.ch-fit-samples;grid:root.ch-grid;sample-beats:root.ch-sample-beats;backing-beats:root.ch-backing-beats;beat-position:root.ch-beat-position;
                library-files:root.ch-library-files;library-ids:root.ch-library-ids;library-selected:root.ch-library-selected;erase:root.ch-erase;loaded-backing:root.ch-loaded-backing;backing-name:root.ch-backing-name;search(q)=>{root.library-search(q);}
                beat:root.ch-beat;bpm:root.ch-bpm;beat-pattern:root.ch-beat-pattern;
                armed:root.ch-armed;recording:root.ch-recording;looping:root.ch-looping;loop-head:root.ch-loop-head;
                rows:root.ch-rows;values:root.ch-values;selected:root.ch-selected;
                action(x,y)=>{root.screen-touched(x,y);}
            }

            if !root.on-home && root.active-kind == 45 && root.flavour.on : FlavourChopPanel {
                f: root.flavour;
                ink: root.flavour.ink; accent: root.flavour.accent; paper: root.flavour.well;
                view:root.ch-view;pad:root.ch-pad;bank:root.ch-bank;banks:root.ch-banks;count:root.ch-count;
                filename:root.ch-filename;status:root.ch-status;names:root.ch-names;loaded:root.ch-loaded;heads:root.ch-heads;
                zoom-wave:root.ch-zoom-wave;wave-zoom:root.ch-wave-zoom;wave-start:root.ch-wave-start;source-seconds:root.ch-source-seconds;
                wave:root.ch-wave;markers:root.ch-markers;seconds:root.ch-seconds;
                previewing:root.ch-previewing;preview-head:root.ch-preview-head;
                ending:root.ch-ending;queued-pad:root.ch-queued-pad;sync:root.ch-sync;fit-samples:root.ch-fit-samples;grid:root.ch-grid;sample-beats:root.ch-sample-beats;backing-beats:root.ch-backing-beats;beat-position:root.ch-beat-position;
                library-files:root.ch-library-files;library-ids:root.ch-library-ids;library-selected:root.ch-library-selected;erase:root.ch-erase;loaded-backing:root.ch-loaded-backing;backing-name:root.ch-backing-name;search(q)=>{root.library-search(q);}
                beat:root.ch-beat;bpm:root.ch-bpm;beat-pattern:root.ch-beat-pattern;
                armed:root.ch-armed;recording:root.ch-recording;looping:root.ch-looping;loop-head:root.ch-loop-head;
                rows:root.ch-rows;values:root.ch-values;selected:root.ch-selected;
                action(x,y)=>{root.screen-touched(x,y);}
            }

            if !root.on-home && root.active-kind == 51 && root.flavour.on : FlavourSorterPanel {
                f: root.flavour;
                s: root.srt;
                action(x,y)=>{root.screen-touched(x,y);}
            }

            if !root.on-home && root.active-kind == 52 && root.flavour.on : FlavourProjectsPanel {
                f: root.flavour;
                s: root.prj;
                horizontal-stretch: 1;
                action(x,y)=>{root.screen-touched(x,y);}
            }

            if !root.on-home && root.active-kind == 53 && root.flavour.on : FlavourVfMenuPanel {
                f: root.flavour;
                s: root.vfm;
                horizontal-stretch: 1;
                action(x,y)=>{root.screen-touched(x,y);}
                menu-pressed => { root.r1-presses += 1; }
            }

            if !root.on-home && root.active-kind == 54 && root.flavour.on : FlavourTesseraPanel {
                f: root.flavour;
                s: root.tsp;
                horizontal-stretch: 1;
                action(x,y)=>{root.screen-touched(x,y);}
                menu-pressed => { root.r1-presses += 1; }
                open-presets => { root.open-presets(); }
            }

            if !root.on-home && root.active-kind == 55 && root.flavour.on && root.szk == 0 : FlavourMembranePanel {
                f: root.flavour;
                s: root.szp;
                horizontal-stretch: 1;
                dial-edited(i, d) => { root.play-dial-edited(i, d); }
                menu-pressed => { root.r1-presses += 1; }
            }

            if !root.on-home && root.active-kind == 55 && root.flavour.on && root.szk == 1 : FlavourMurmurPanel {
                f: root.flavour;
                s: root.szp;
                horizontal-stretch: 1;
                dial-edited(i, d) => { root.play-dial-edited(i, d); }
                menu-pressed => { root.r1-presses += 1; }
            }

            if !root.on-home && root.active-kind == 55 && root.flavour.on && root.szk == 2 : FlavourBentPanel {
                f: root.flavour;
                s: root.szp;
                horizontal-stretch: 1;
                dial-edited(i, d) => { root.play-dial-edited(i, d); }
                menu-pressed => { root.r1-presses += 1; }
            }

            if !root.on-home && root.active-kind == 55 && root.flavour.on && root.szk == 3 : FlavourGraftPanel {
                f: root.flavour;
                s: root.szp;
                horizontal-stretch: 1;
                dial-edited(i, d) => { root.play-dial-edited(i, d); }
                menu-pressed => { root.r1-presses += 1; }
            }

            // Plate, Throat, Flock, Kepler, Strange: one layered picture each (flavour_glass_scene.slint).
            if !root.on-home && root.active-kind == 55 && root.flavour.on && root.szk >= 4 : FlavourScenePanel {
                f: root.flavour;
                s: root.szp;
                horizontal-stretch: 1;
                dial-edited(i, d) => { root.play-dial-edited(i, d); }
                menu-pressed => { root.r1-presses += 1; }
            }

            if !root.on-home && root.active-kind == 44 : Rev2Panel {
                program: root.r2-program; source: root.r2-source; status: root.r2-status;
                sections: root.r2-sections; section: root.r2-section; layer: root.r2-layer;
                page: root.r2-page; pages: root.r2-pages; sequence-page: root.r2-sequence-page; velocity-track: root.r2-velocity-track; selected: root.r2-selected;
                labels: root.r2-labels; values: root.r2-values; norms: root.r2-norms;
                keys: root.r2-keys; dirty: root.r2-dirty; comparing: root.r2-comparing; peak: root.r2-peak;
                action(x,y) => { root.screen-touched(x,y); }
            }

            // A Kids app: its own picture, the whole screen.
            if !root.on-home && root.active-kind == 43 && root.active-app-name == "Wisp" : BebotPanel {
                frame: root.screen-frame;
                frame-width: root.frame-width; frame-height: root.frame-height;
                finger(x, y) => { root.screen-touched(x, y); }
            }

            if !root.on-home && root.active-kind == 43 && root.active-app-name != "Wisp" : Rectangle {
                background: black;
                Image {
                    source: root.screen-frame;
                    image-fit: contain;
                    width: 100%; height: 100%;
                }
                // Clicks and touches, in the picture's own 640x360 pixels
                // (undoing the contain-fit); (-1, -1) when let go. The Grid
                // app presses keys with it; other full-screen apps ignore it.
                TouchArea {
                    property <float> sc: min(self.width / (root.frame-width * 1px), self.height / (root.frame-height * 1px));
                    property <float> fx: (self.mouse-x - (self.width - root.frame-width * 1px * sc) / 2) / 1px / sc;
                    property <float> fy: (self.mouse-y - (self.height - root.frame-height * 1px * sc) / 2) / 1px / sc;
                    pointer-event(e) => {
                        if e.kind == PointerEventKind.down {
                            root.screen-touched(fx, fy);
                        } else if e.kind == PointerEventKind.up || e.kind == PointerEventKind.cancel {
                            root.screen-touched(-1, -1);
                        }
                    }
                    moved => { if self.pressed { root.screen-touched(fx, fy); } }
                }
            }

            if !root.on-home && root.active-kind == 29 : BloomPanel {
                parameter-touched(i,d) => { root.parameter-touched(i,d); }
                play: root.pc-active;
                row-names: root.row-names;
                row-values: root.row-values;
                row-is-group: root.row-is-group;
                selected-row: root.selected-row;
                more-above: root.more-above;
                more-below: root.more-below;
                running: root.bloom-running;
                shape-index: root.bloom-shape-index;
                pattern-name: root.bloom-pattern-name;
                outer-x: root.bloom-outer-x;
                outer-y: root.bloom-outer-y;
                outer-active: root.bloom-outer-active;
                outer-lit: root.bloom-outer-lit;
                outer-flash-angle: root.bloom-outer-flash-angle;
                inner-x: root.bloom-inner-x;
                inner-y: root.bloom-inner-y;
                inner-lit: root.bloom-inner-lit;
                inner-frac: root.bloom-inner-frac;
                line-mid-x: root.bloom-line-mid-x;
                line-mid-y: root.bloom-line-mid-y;
                line-length: root.bloom-line-length;
                line-angle: root.bloom-line-angle;
                toggle-running => { root.f-clicked(2); }
            }
        }
        // Full-width panels (Anemone, Collection, Vector Filter, Forge) keep
        // their own layout; on the play view their list steps aside and the
        // shared play column sits in its place.
        if !root.on-home && root.pc-active && (root.active-kind == 29 || root.active-kind == 31 || root.active-kind == 33 || root.active-kind == 34) : PlayColumn {
            x: 18px; y: 4px;
            width: root.active-kind == 29 ? 244px : 300px;
            height: root.body-height - 8px;
            ink: root.live-ink; accent: root.accent; paper: root.live-bg;
            layer: root.pc-layer;
            dial-edited(i, delta) => { root.play-dial-edited(i, delta); }
                pad-pressed(i,down) => { root.pad-toggled(i,down); }
                layer-pressed => { root.f-clicked(1); }
                menu-pressed => { root.r1-presses += 1; }
                stick-moved(x,y) => { root.live-stick-x = x; root.live-stick-y = y; }
                hand-moved(i,value) => { if i == 0 {root.live-hand-l = value;} else {root.live-hand-r = value;} }
                dial-labels: root.pc-dial-labels; dial-values: root.pc-dial-values; dial-norms: root.pc-dial-norms; dial-knobs: root.pc-dial-knobs;
            knob2-extra: root.pc-knob2-extra;
            pad-labels: root.pc-pad-labels; pad-state: root.pc-pad-state;
            stick-x: root.pc-stick-x; stick-y: root.pc-stick-y; stick-label: root.pc-stick-label;
            hand-l: root.pc-hand-l; hand-r: root.pc-hand-r; hand-l-label: root.pc-hand-l-label; hand-r-label: root.pc-hand-r-label;
            line: root.pc-line; status: root.pc-status;
        }

        }

        // Hydra's flavoured screen draws its own scale keys inside the water window's layout: no second panel on top of it.
        if root.liquid-active && root.liquid-advanced : Rectangle {
            x:root.display-width - 112px; y:0px; width:108px; height:28px; background:#243747; border-radius:4px;
            Text { text:"LIVE PIPETTE"; color:#ffffff; horizontal-alignment:center; vertical-alignment:center; font-size:11px; }
            TouchArea { clicked => { root.liquid-advanced = false; } }
        }
        if root.scale-visible && !root.on-home && !root.splash-active && !(root.flavour.on && root.active-app-name == "Hydra") : ScalePanel {
            x: root.active-kind == 29 ? 278px : (root.active-kind == 31 || root.active-kind == 33 || root.active-kind == 34) ? 338px : max(278px, (root.display-width - 56px) * 0.48) + 38px; y: 4px;
            width: root.display-width - self.x - 18px; height: root.body-height - 8px;
            paper: root.live-bg; ink: root.live-ink; accent: root.accent;
            scale-name: root.scale-name; root-note: root.scale-root; notes: root.scale-notes; keys: root.scale-keys;
        }
        // The Deck over everything but the bars: tap a slot (or press its pad)
        // to jump; hold a slot in the top two rows to pin the current app there.
        if root.deck-open && !root.splash-active : Rectangle {
            width: root.display-width; height: root.display-height - 40px - 48px;
            background: root.screen-bg.with-alpha(0.96);
            Text { x: 18px; y: 10px; text: "DECK"; color: root.screen-ink; font-family: "JetBrains Mono"; font-size: 12px; font-weight: 700; letter-spacing: 3px; }
            Text { x: 70px; y: 10px; text: "PINNED  \u{B7}  RECENT        hold a slot to pin this app"; color: root.screen-ink.with-alpha(0.6); font-family: "JetBrains Mono"; font-size: 11px; letter-spacing: 1px; }
            for name[i] in root.deck-names : slot := Rectangle {
                property <bool> pinned: i < root.deck-pinned.length && root.deck-pinned[i];
                property <bool> here: i == root.deck-current;
                property <bool> empty: name == "";
                x: 18px + mod(i, 4) * 192px; y: 34px + floor(i / 4) * 82px; width: 184px; height: 74px; border-radius: 6px;
                background: i == root.deck-pressed ? root.accent : transparent;
                border-width: 1px; border-color: slot.here ? root.accent : slot.pinned ? root.screen-ink.with-alpha(0.7) : slot.empty ? root.screen-ink.with-alpha(0.12) : root.screen-ink.with-alpha(0.35);
                Text { x: 12px; y: 8px; text: i + 1; color: i == root.deck-pressed ? root.screen-bg : root.screen-ink.with-alpha(0.5); font-family: "JetBrains Mono"; font-size: 11px; }
                Text { x: 12px; y: 30px; width: parent.width - 24px; text: slot.empty ? "\u{2014}" : name; color: i == root.deck-pressed ? root.screen-bg : slot.here ? root.accent : slot.empty ? root.screen-ink.with-alpha(0.3) : root.screen-ink; font-family: "JetBrains Mono"; font-size: 17px; font-weight: slot.here || slot.pinned ? 700 : 500; overflow: elide; }
                Text { x: parent.width - self.width - 10px; y: 8px; text: slot.pinned ? "PIN" : (i < 8 ? "" : "RECENT"); color: root.screen-ink.with-alpha(0.45); font-family: "JetBrains Mono"; font-size: 9px; letter-spacing: 1px; }
                TouchArea {
                    property <bool> long: false;
                    pointer-event(e) => {
                        if e.kind == PointerEventKind.down { self.long = false; hold.running = true; }
                        else if e.kind == PointerEventKind.up || e.kind == PointerEventKind.cancel { hold.running = false; }
                    }
                    hold := Timer { interval: 650ms; running: false; triggered => { self.running = false; parent.long = true; root.deck-pin(i); } }
                    clicked => { if !self.long { root.deck-picked(i); } }
                }
            }
        }
        // The on-screen keyboard covers the screen while a text field is being edited.
        // The preset sheet over everything but the bars (the name keyboard of RENAME is drawn above it).
        if root.preset-open && !root.splash-active : PresetSheet {
            y: -4px; width: root.display-width; height: root.display-height - 40px - 48px;
            ink: root.screen-ink; paper: root.screen-bg; accent: root.accent;
            title: root.preset-title; chips: root.preset-chips; chip-sel: root.preset-chip-sel;
            names: root.preset-names; cats: root.preset-cats; current: root.preset-current; fav: root.preset-fav; user: root.preset-user; broken: root.preset-broken; can-manage: root.preset-can-manage; confirm: root.preset-confirm;
            selected: root.preset-selected; letter: root.preset-letter; page: root.preset-page; note: root.preset-note; selected-fav: root.preset-selected-fav;
            pick(i) => { root.preset-row(i); }
            star(i) => { root.preset-star(i); }
            chip(i) => { root.preset-chip(i); }
            btn(i) => { root.preset-btn(i); }
        }
        // The COLOUR sheet over the app (above the bars, like the preset sheet). Flat fills only: the software renderer has no gradients.
        if root.colour-open && !root.splash-active : Rectangle {
            y: -4px; width: root.display-width; height: root.display-height - 44px;
            background: root.screen-bg;
            TouchArea {}
            Text { x: 16px; y: 2px; width: parent.width - 200px; height: 40px; text: root.colour-title; color: root.screen-ink; font-size: 18px; font-weight: 700; letter-spacing: 1px; vertical-alignment: center; overflow: elide; }
            Rectangle {
                x: parent.width - 176px; y: 4px; width: 160px; height: 36px; border-radius: 6px; background: root.colour-now;
                Text { text: root.colour-hex; color: root.colour-on; font-size: 16px; font-weight: 700; horizontal-alignment: center; vertical-alignment: center; }
            }
            // FOLLOW
            Rectangle {
                x: 16px; y: 46px; width: parent.width - 32px; height: 48px; border-radius: 6px;
                border-width: root.colour-focus == 0 ? 3px : 1px; border-color: root.colour-focus == 0 ? root.screen-ink : root.screen-ink.with-alpha(0.35);
                Text { x: 14px; text: "FOLLOW THE SHARED HIGHLIGHT"; color: root.screen-ink; font-size: 15px; font-weight: 700; vertical-alignment: center; }
                Rectangle {
                    x: parent.width - 98px; y: 8px; width: 84px; height: 32px; border-radius: 16px;
                    background: root.colour-following ? root.colour-now : transparent;
                    border-width: 1px; border-color: root.colour-following ? root.colour-now : root.screen-ink.with-alpha(0.55);
                    Text { text: root.colour-following ? "ON" : "OFF"; color: root.colour-following ? root.colour-on : root.screen-ink; font-size: 14px; font-weight: 700; horizontal-alignment: center; vertical-alignment: center; }
                }
                TouchArea { clicked => { root.colour-follow(); } }
            }
            // SWATCHES
            Rectangle {
                x: 16px; y: 102px; width: parent.width - 32px; height: 52px; border-radius: 6px;
                border-width: root.colour-focus == 1 ? 3px : 0px; border-color: root.screen-ink;
                for c[i] in root.colour-swatches : Rectangle {
                    x: 2px + i * (parent.width - 4px) / 12; y: 2px; width: (parent.width - 4px) / 12 - 4px; height: 48px; border-radius: 6px; background: c;
                    border-width: i == root.colour-swatch ? 4px : 0px; border-color: root.screen-ink;
                    TouchArea { clicked => { root.colour-pick(i); } }
                }
            }
            // HUE
            Rectangle {
                x: 16px; y: 160px; width: parent.width - 32px; height: 48px; border-radius: 6px;
                border-width: root.colour-focus == 2 ? 3px : 1px; border-color: root.colour-focus == 2 ? root.screen-ink : root.screen-ink.with-alpha(0.35);
                Text { x: 10px; width: 80px; text: "HUE"; color: root.screen-ink; font-size: 14px; font-weight: 700; vertical-alignment: center; }
                hue-track := Rectangle {
                    x: 90px; y: 6px; width: parent.width - 104px; height: 36px; background: #000000;
                    for c[i] in root.colour-hue-strip : Rectangle { x: i * parent.width / 24; width: parent.width / 24 + 1px; height: parent.height; background: c; }
                    Rectangle { x: root.colour-hue * (parent.width - 8px); width: 8px; height: parent.height; background: #FFFFFF; border-width: 2px; border-color: #000000; }
                    TouchArea {
                        pointer-event(e) => { if e.kind == PointerEventKind.down { root.colour-hue-set(clamp(self.mouse-x / self.width, 0, 1)); } }
                        moved => { if self.pressed { root.colour-hue-set(clamp(self.mouse-x / self.width, 0, 1)); } }
                    }
                }
            }
            // BRIGHTNESS
            Rectangle {
                x: 16px; y: 214px; width: parent.width - 32px; height: 48px; border-radius: 6px;
                border-width: root.colour-focus == 3 ? 3px : 1px; border-color: root.colour-focus == 3 ? root.screen-ink : root.screen-ink.with-alpha(0.35);
                Text { x: 10px; width: 80px; text: "LIGHT"; color: root.screen-ink; font-size: 14px; font-weight: 700; vertical-alignment: center; }
                Rectangle {
                    x: 90px; y: 6px; width: parent.width - 104px; height: 36px; background: #000000;
                    for i in 16 : Rectangle { x: i * parent.width / 16; width: parent.width / 16 + 1px; height: parent.height; background: root.colour-now.with-alpha((i + 1) / 16); }
                    Rectangle { x: root.colour-bright * (parent.width - 8px); width: 8px; height: parent.height; background: #FFFFFF; border-width: 2px; border-color: #000000; }
                    TouchArea {
                        pointer-event(e) => { if e.kind == PointerEventKind.down { root.colour-bright-set(clamp(self.mouse-x / self.width, 0, 1)); } }
                        moved => { if self.pressed { root.colour-bright-set(clamp(self.mouse-x / self.width, 0, 1)); } }
                    }
                }
            }
            Text { x: 16px; y: 270px; width: parent.width - 180px; height: 48px; text: root.colour-note; color: root.screen-ink.with-alpha(0.75); font-size: 14px; letter-spacing: 0.6px; vertical-alignment: center; overflow: elide; }
            Rectangle {
                x: parent.width - 156px; y: 270px; width: 140px; height: 48px; border-radius: 6px; background: root.colour-now;
                Text { text: "DONE"; color: root.colour-on; font-size: 16px; font-weight: 700; letter-spacing: 1px; horizontal-alignment: center; vertical-alignment: center; }
                TouchArea { clicked => { root.colour-close(); } }
            }
        }
        if root.kb-open && !root.splash-active : NameKeyboard {
            y: 0px; width: root.display-width; height: root.body-height;
            title: root.kb-title; text: root.kb-text; keys: root.kb-keys;
            ink: root.live-ink; accent: root.accent; paper: root.live-bg;
            key-tapped(i) => { root.kb-tapped(i); }
        }
        // The first-run tour: a card over the home screen. BACK / NEXT (START on the last page) / SKIP, each 36 px tall at least.
        if root.tour-page >= 0 && !root.splash-active : Rectangle {
            y: 0px; width: root.display-width; height: root.body-height; background: #000000f4;
            TouchArea {}
            Rectangle {
                x: 40px; y: 22px; width: parent.width - 80px; height: parent.height - 44px; border-radius: 10px; background: #101014; border-width: 1px; border-color: root.accent;
                Text {x: 28px; y: 18px; text: "TOUR  " + (root.tour-page + 1) + " / " + root.tour-count; color: root.accent; font-size: 13px; letter-spacing: 1.5px; font-weight: 600;}
                Text {x: 28px; y: 44px; width: parent.width - 56px; text: root.tour-title; color: #FFFFFF; font-family: "Space Grotesk"; font-size: 32px; font-weight: 700; overflow: elide;}
                Text {x: 28px; y: 100px; width: parent.width - 56px; height: parent.height - 190px; text: root.tour-body; color: #d0d0d8; font-size: 19px; wrap: word-wrap; overflow: elide;}
                for d[i] in root.tour-count : Rectangle {x: 28px + i * 18px; y: parent.height - 78px; width: 10px; height: 10px; border-radius: 5px; background: i == root.tour-page ? root.accent : #ffffff33;}
                Rectangle {x: 28px; y: parent.height - 58px; width: 120px; height: 40px; border-radius: 6px; background: #ffffff14;
                    Text {text: "SKIP"; color: #FFFFFF; font-size: 14px; font-weight: 700; letter-spacing: 1px; horizontal-alignment: center; vertical-alignment: center;}
                    TouchArea {clicked => { root.tour-act(0); }}
                }
                Rectangle {x: parent.width - 28px - 120px - 10px - 120px; y: parent.height - 58px; width: 120px; height: 40px; border-radius: 6px; background: #ffffff14; visible: root.tour-page > 0;
                    Text {text: "BACK"; color: #FFFFFF; font-size: 14px; font-weight: 700; letter-spacing: 1px; horizontal-alignment: center; vertical-alignment: center;}
                    TouchArea {enabled: root.tour-page > 0; clicked => { root.tour-act(1); }}
                }
                Rectangle {x: parent.width - 28px - 120px; y: parent.height - 58px; width: 120px; height: 40px; border-radius: 6px; background: root.accent;
                    Text {text: root.tour-last ? "START" : "NEXT"; color: #000000; font-size: 14px; font-weight: 700; letter-spacing: 1px; horizontal-alignment: center; vertical-alignment: center;}
                    TouchArea {clicked => { root.tour-act(2); }}
                }
            }
        }
        // Cover the complete display, including the title and footer. The
        // launcher is not instantiated during boot, so no rows can bleed out.
        // The ASSIGN sheet, and the slim bar that stands in for it while Learn waits for a parameter.
        if root.assign-open && !root.splash-active : AssignSheet {
            y: -4px; width: root.display-width; height: root.display-height - 40px - 48px;
            ink: root.screen-ink; paper: root.screen-bg; accent: root.accent;
            title: root.assign-title; status: root.assign-status; is-default: root.assign-default; spring-only: root.assign-spring-only; cursor: root.assign-focus;
            src-names: root.assign-src-names; src-sums: root.assign-src-sums; src-pos: root.assign-src-pos; src-bi: root.assign-src-bi; sel-src: root.assign-sel-src;
            src-live-text: root.assign-src-live; src-help: root.assign-src-help;
            slot-targets: root.assign-slot-targets; slot-values: root.assign-slot-values; slot-norms: root.assign-slot-norms; slot-amounts: root.assign-slot-amounts;
            slot-curves: root.assign-slot-curves; slot-modes: root.assign-slot-modes; slot-stale: root.assign-slot-stale; sel-slot: root.assign-sel-slot; can-add: root.assign-can-add;
            picker-open: root.assign-picker-open; pick-title: root.assign-pick-title; pick-names: root.assign-pick-names; pick-values: root.assign-pick-values;
            pick-norms: root.assign-pick-norms; pick-ok: root.assign-pick-ok; pick-cur: root.assign-pick-cur; pick-sel: root.assign-pick-sel;
            src(i) => { root.assign-src(i); }
            slot(i) => { root.assign-slot(i); }
            pick-open(i) => { root.assign-pick-open(i); }
            pick(i) => { root.assign-pick(i); }
            amount(i, p) => { root.assign-amount(i, p); }
            step(i, d) => { root.assign-step(i, d); }
            curve(i) => { root.assign-curve(i); }
            mode(i) => { root.assign-mode(i); }
            learn(i) => { root.assign-learn(i); }
            remove(i) => { root.assign-remove(i); }
            btn(i) => { root.assign-btn(i); }
            meter(v, down) => { root.assign-meter(v, down); }
        }
        if root.assign-learning && !root.assign-open && !root.splash-active : AssignBanner {
            x: 8px; y: 0px; width: root.display-width - 16px; height: 44px;
            ink: root.screen-ink; paper: root.screen-bg; accent: root.accent; text: root.assign-learn-text;
            cancel => { root.assign-cancel(); }
        }
        if root.snap-launcher && !root.splash-active : StyleLauncher {
            // The SNAP's 320 x 240 screen at the top left corner of the window (the picture is cropped to it, below the 40 px title bar).
            x: 0px; y: 0px; width: 320px; height: 240px;
            prims: root.style-prims;
            pointer(k, x, y) => { root.style-pointer(k, x, y); }
            wheel(x, y) => { root.style-wheel(x, y); }
            resized(w, h) => { root.style-resized(w, h); }
        }
        if root.splash-active || root.splash-fading : Rectangle {
            y: root.hide-chrome ? 0px : -40px; width: root.display-width; height: root.display-height;
            Rectangle { background: #000000; opacity: root.splash-fade; }
            if root.splash-active && root.splash-logo-on && root.splash-is-szyk : Path {
                // The SZYK wordmark as a vector path (assets/brand/szyk-logo.svg), the original, scaled uniformly
                // to fit the box 24 px / 20 px inside the screen and centred, like the ROVE image below.
                property <float> k: min((parent.width - 48px) / 1px / SzykLogo.view-width, (parent.height - 40px) / 1px / SzykLogo.view-height);
                width: SzykLogo.view-width * k * 1px; height: SzykLogo.view-height * k * 1px;
                x: (parent.width - self.width) / 2; y: (parent.height - self.height) / 2;
                viewbox-width: SzykLogo.view-width; viewbox-height: SzykLogo.view-height;
                commands: SzykLogo.commands;
                fill: #F5F1E8;
                opacity: root.splash-alpha;
            }
            if root.splash-active && root.splash-logo-on && !root.splash-is-szyk : Image {
                source: @image-url("../../assets/svg_src/rove_logo.svg");
                colorize: #F5F1E8;
                x: 24px; y: 20px; width: parent.width - 48px; height: parent.height - 40px;
                image-fit: contain;
                opacity: root.splash-alpha;
            }
        }

        knob1-dragged(delta) => { root.knob1-delta += delta; }
        knob2-dragged(delta) => { root.knob2-delta += delta; }
    }
}

