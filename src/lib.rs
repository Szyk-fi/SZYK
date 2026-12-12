//! The ROVE software simulation as a library: every module of the simulator, so the binary (`src/main.rs`) and the
//! Slint front ends in `examples/` link one compiled copy instead of each compiling the whole tree by `#[path]`.
//! Tests live with their modules and run with `cargo test --release --lib`.

pub mod app;
pub mod apps;
pub mod arpeggiator;
pub mod audio;
pub mod audio_bus;
pub mod out_pairs;
pub mod rack;
pub mod viewer;
pub mod viewer_designs;
pub mod audio_devices;
pub mod clock;
pub mod clouds_ffi;
pub mod controller;
pub mod contract;
pub mod controller_map;
pub mod defaults;
pub mod trigger_buttons;
pub mod ui_kit;
pub mod touch_range;
pub mod display;
pub mod target_profile;
pub mod raster;
#[cfg(target_os = "macos")]
pub mod gamepad;
pub mod gamepad_gilrs;
pub mod led_output;
pub mod pad_lights;
pub mod pad_order;
pub mod rove_body;
pub mod snap_input;
pub mod launcher_styles;
#[cfg(test)]
pub mod pad_order_audit;
#[cfg(test)]
pub mod effects_audit;
#[cfg(test)]
pub mod sound_audit;
pub mod manifest;
pub mod midi_map;
pub mod mixer_bus;
pub mod modbus;
pub mod note_bus;
pub mod player_bus;
pub mod midi_devices;
pub mod io_cards;
pub mod factory_patches;
pub mod instances;
pub mod keyboard;
pub mod os;
pub mod paramlist;
pub mod presets;
pub mod plaits_ffi;
pub mod platter;
pub mod registry;
pub mod rig;
#[cfg(test)]
pub mod test_rng;
#[cfg(test)]
pub mod row_audit;
#[cfg(test)]
pub mod dpad_audit;
pub mod theme_audit;
#[cfg(test)]
pub mod rt_audit;
#[cfg(test)]
pub mod stop_audit;
#[cfg(test)]
pub mod glass_controls_audit;
#[cfg(test)]
pub mod layout_stability_audit;
#[cfg(test)]
pub mod transport_audit;
#[cfg(test)]
pub mod app_walk_audit;
pub mod aa_pictures;
#[cfg(test)]
pub mod docs_audit;
#[cfg(test)]
pub mod firmware_audit;
#[cfg(test)]
pub mod plaits_palette_tests;
pub mod patch;
pub mod patch_guide;
pub mod patch_map;
pub mod patch_home;
#[cfg(test)]
pub mod patch_stress;
#[cfg(test)]
pub mod audio_paths_audit;
#[cfg(test)]
pub mod patch_fixes;
pub mod remote;
pub mod song_key;
pub mod spleen_fonts;
pub mod startup_logo;
pub mod studio_link;
pub mod synthesis;
pub mod flavour;
pub mod colour_sheet;
pub mod theme;
pub mod util;
pub mod zones;
pub mod zone_sim;

/// Stand-in for the eventual STM32Cube.AI inference call.
/// Called once per audio block. Replace the body with a real model call
/// when you have one, and time it — that's the number that tells you
/// whether your buffer size and expected NPU throughput are compatible.
pub fn run_inference(block: &mut [f32]) {
    // no-op for now — identity pass-through
    let _ = block;
}
