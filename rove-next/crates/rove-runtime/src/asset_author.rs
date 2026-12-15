//! Asset authoring bridge; no implicit install, file access or new format.
use crate::{
    author,
    cartridge::{Cartridge, Icon},
    registry::Registry,
};
use std::fmt::Write as _;

const UI: &str = "ROVE-UI 2\ntheme magenta\nwidget gain knob\nwidget harmonics knob\nwidget timbre knob\nwidget morph knob\npage synth Synth\ncontrol harmonics\ncontrol timbre\ncontrol morph\ncontrol gain\nend\nend-ui\n";

/// Produce a validated source with the custom asset selected on launch.
/// The existing compiler and installer own all validation.
pub fn source(
    registry: &Registry,
    id: &str,
    release: u32,
    title: &str,
    engine: &str,
    asset: &str,
) -> Result<String, author::Error> {
    let harmonics = match engine {
        "plaits_wavetable" => 0.5,
        "plaits_terrain" => 1.0,
        "plaits_speech" => 0.75,
        "plaits_six_bass" | "plaits_six_keys" | "plaits_six_texture" => 0.015,
        _ => return Err(author::Error::Format),
    };
    let state = registry
        .defaults(engine)
        .map_err(author::Error::Registry)?
        .with_bank(asset)
        .map_err(author::Error::Registry)?;
    let _ = Cartridge::new(id, release, title, Icon::Synth, state.clone())
        .map_err(author::Error::Package)?;
    let canonical = state.bank_source().ok_or(author::Error::Format)?;
    let mut result = format!(
        "ROVE-AUTHOR 1\nid {id}\nrelease {release}\ntitle {title}\nicon synth\nengine {engine}\n"
    );
    let _ = writeln!(result, "default harmonics={harmonics}");
    if engine == "plaits_terrain" {
        result.push_str("default morph=0.5\n");
    }
    result.push_str("bank\n");
    result.push_str(canonical);
    if !result.ends_with('\n') {
        result.push('\n');
    }
    result.push_str("ui\n");
    result.push_str(UI);
    author::compile(registry, &result)?;
    Ok(result)
}

/// Update an existing editable source's bank without changing its controls,
/// identity or UI. Explicitly select a new release for a changed cartridge.
pub fn replace(
    registry: &Registry,
    original: &str,
    release: u32,
    asset: &str,
) -> Result<String, author::Error> {
    let old = author::compile(registry, original)?;
    if release <= old.release() || old.launch().program_source().is_some() {
        return Err(author::Error::Format);
    }
    let engine = old.engine();
    if !matches!(
        engine,
        "plaits_wavetable"
            | "plaits_terrain"
            | "plaits_speech"
            | "plaits_six_bass"
            | "plaits_six_keys"
            | "plaits_six_texture"
    ) {
        return Err(author::Error::Format);
    }
    let state = old
        .launch()
        .with_bank(asset)
        .map_err(author::Error::Registry)?;
    let mut lines = original.splitn(7, '\n');
    let header: Vec<_> = lines.by_ref().take(6).collect();
    let body = lines.next().ok_or(author::Error::Format)?;
    let defaults_and_bank = if body.starts_with("ui\n") {
        ""
    } else {
        body.split_once("\nui\n").map_or(body, |(a, _)| a)
    };
    let defaults = if defaults_and_bank.starts_with("bank\n") {
        ""
    } else {
        defaults_and_bank
            .split_once("\nbank\n")
            .map_or(defaults_and_bank, |(a, _)| a)
    };
    let mut result = String::new();
    for (i, line) in header.iter().enumerate() {
        if i == 2 {
            let _ = writeln!(result, "release {release}");
        } else {
            let _ = writeln!(result, "{line}");
        }
    }
    for line in defaults.lines().filter(|line| !line.is_empty()) {
        let _ = writeln!(result, "{line}");
    }
    result.push_str("bank\n");
    result.push_str(state.bank_source().ok_or(author::Error::Format)?);
    if !result.ends_with('\n') {
        result.push('\n');
    }
    if let Some(ui) = old.ui() {
        result.push_str("ui\n");
        result.push_str(&ui.encode());
    }
    author::compile(registry, &result)?;
    Ok(result)
}
