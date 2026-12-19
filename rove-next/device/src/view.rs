//! Snapshot views built on the render worker for the UI.
use crate::{
    about,
    messages::{CableView, ControlSlot, ModuleView},
    scope::Scopes,
    space::{self, Space},
    visual,
};
use rove_runtime::{
    app_host::{Host, Id},
    cartridge::Icon,
    launcher_view::{self, ControlView},
    patch_app,
};

/// Quick controls shown on a module and in the inspector.
pub const MACROS: usize = 4;

/// What a cartridge is for on the Rack.
pub fn kind(icon: Icon) -> &'static str {
    match icon {
        Icon::Synth => "synth",
        Icon::Delay | Icon::Reverb => "effect",
        Icon::Envelope => "modulator",
    }
}

/// A control's name, as the app's own patch names it when it has one.
pub fn label(host: &Host, id: Id, key: &str, fallback: &str) -> String {
    host.state(id)
        .map(patch_app::macro_labels)
        .and_then(|labels| labels.into_iter().find(|(k, _)| *k == key))
        .map_or_else(|| fallback.to_string(), |(_, label)| label)
}

fn title(host: &Host, id: Id) -> String {
    host.instances()
        .find(|i| i.0 == id)
        .map(|(_, package, ..)| crate::category::display_title(package.title()))
        .unwrap_or_default()
}

/// An app's quick controls: the first controls of its first page, which is
/// where every cartridge puts its most important ones. Apps without a page
/// layout use their first controls in declaration order.
pub fn macros(host: &Host, id: Id) -> Vec<ControlView> {
    let Some(state) = host.state(id) else {
        return Vec::new();
    };
    let all = launcher_view::controls(state);
    let first_page = host
        .instances()
        .find(|i| i.0 == id)
        .and_then(|(_, package, ..)| package.ui())
        .and_then(|ui| ui.pages().first());
    match first_page {
        Some(page) => page
            .controls
            .iter()
            .filter_map(|cid| all.iter().find(|c| c.id == cid).copied())
            .take(MACROS)
            .collect(),
        None => all.into_iter().take(MACROS).collect(),
    }
}

fn control_label(host: &Host, id: Id, key: &str) -> String {
    let fallback = host
        .state(id)
        .map(launcher_view::controls)
        .and_then(|all| all.into_iter().find(|c| c.id == key).map(|c| c.label))
        .unwrap_or(key);
    label(host, id, key, fallback)
}

/// The shell's shape for an app. The device's own reading (signal ports make
/// a modulator) wins, then a declared profile can say the app is played
/// (performance) or steps (sequencer) rather than a plain sound or effect.
pub fn shape(
    host: &Host,
    registry: &rove_runtime::registry::Registry,
    id: Id,
    kind: &str,
) -> String {
    use rove_sdk::profile::Kind;
    let declared = host
        .instances()
        .find(|i| i.0 == id)
        .and_then(|(_, c, ..)| registry.profile(c.engine()))
        .map(|p| p.kind);
    match declared {
        Some(k @ (Kind::Performance | Kind::Sequencer)) if kind != "modulator" => k.key().into(),
        _ => kind.into(),
    }
}

/// The set's rigs with what the shell shows about each.
pub fn rigs(space: &Space, modules: &[ModuleView]) -> Vec<crate::messages::RigView> {
    space
        .rigs()
        .iter()
        .map(|r| {
            let apps: Vec<&ModuleView> = modules.iter().filter(|m| m.rig == r.id).collect();
            crate::messages::RigView {
                id: r.id,
                name: r.name.clone(),
                patch: r.patch,
                single: r.single,
                apps: apps.iter().map(|m| m.id).collect(),
                mute: !apps.is_empty() && apps.iter().all(|m| m.mute),
                solo: !apps.is_empty() && apps.iter().all(|m| m.solo),
                peak: apps
                    .iter()
                    .filter(|m| !m.mute)
                    .map(|m| m.peak)
                    .fold(0.0, f32::max),
            }
        })
        .collect()
}

pub fn modules(host: &Host, space: &Space, scopes: &Scopes) -> Vec<ModuleView> {
    space
        .modules()
        .iter()
        .map(|m| {
            let peak = host
                .instances()
                .find(|i| i.0 == m.id)
                .map_or(0.0, |(.., peak)| peak);
            let app = host
                .instances()
                .find(|i| i.0 == m.id)
                .map(|(_, p, ..)| p.id().to_string());
            ModuleView {
                id: m.id,
                app: app.clone().unwrap_or_default(),
                title: title(host, m.id),
                kind: space::kind(host, m.id).map_or("sound", |k| k.key()).into(),
                shape: String::new(),
                rig: m.rig,
                solo: m.solo,
                about: app.as_deref().map(about::describe).unwrap_or("").into(),
                x: m.x,
                y: m.y,
                pads: m.pads,
                level: m.level,
                mute: m.mute,
                selected: space.selected() == Some(m.id),
                peak,
                macros: macros(host, m.id)
                    .iter()
                    .map(|c| ControlSlot {
                        key: c.id.to_string(),
                        label: label(host, m.id, c.id, c.label),
                        value: format_value(c.value, c.unit),
                        normalized: c.normalized,
                        live: live(host, m.id, c.id, c.normalized),
                        range: range(host, m.id, c.id, c.normalized),
                    })
                    .collect(),
                targets: host
                    .modulation_targets()
                    .filter(|&(to, _)| to == m.id)
                    .map(|(_, key)| (key.to_string(), control_label(host, m.id, key)))
                    .collect(),
                outputs: space::mod_outputs(host, m.id)
                    .into_iter()
                    .map(String::from)
                    .collect(),
                scopes: space::mod_outputs(host, m.id)
                    .into_iter()
                    .map(|o| scopes.trace(m.id, o))
                    .collect(),
                visual: visual_kind(host, m.id).into(),
                wave: visual::wave(host, m.id),
                spectrum: match visual_kind(host, m.id) {
                    "filter" => visual::spectrum(host, m.id),
                    _ => Vec::new(),
                },
                cutoff: visual::cutoff_hz(host, m.id).map(|hz| (visual::position(hz), hz)),
                levels: scopes.levels(m.id),
                loops: match app.as_deref() {
                    Some(crate::busker::APP) => crate::busker::view(host, m.id)
                        .into_iter()
                        .map(|l| (l.status, l.position))
                        .collect(),
                    _ => Vec::new(),
                },
                audio_in: host.state(m.id).is_some_and(|s| s.descriptor().audio_input),
                live_input: host.live_inputs().any(|id| id == m.id),
                bypass: host.bypassed(m.id),
            }
        })
        .collect()
}

/// Where modulation is moving a control right now: the stored value plus
/// the cable's offset, as the processor applies it (normalized, clamped to
/// 0..1; see set_modulation in rove-audio). The value is the offset of the
/// last rendered block, which is what the listener hears.
pub fn live(host: &Host, id: Id, control: &str, normalized: f32) -> Option<f32> {
    let route = host
        .modulations()
        .iter()
        .find(|r| r.to == id && r.control == control)?;
    let cv = host
        .modulation_value(route.from, route.output)
        .unwrap_or(0.0);
    Some((normalized + route.depth * cv).clamp(0.0, 1.0))
}

/// The span a modulation cable can move a control across: its set value
/// plus and minus the depth, clamped, as the processor applies it.
pub fn range(host: &Host, id: Id, control: &str, normalized: f32) -> Option<(f32, f32)> {
    let route = host
        .modulations()
        .iter()
        .find(|r| r.to == id && r.control == control)?;
    let d = route.depth.abs();
    Some((
        (normalized - d).clamp(0.0, 1.0),
        (normalized + d).clamp(0.0, 1.0),
    ))
}

/// Which picture a module draws (see ModuleView::visual).
pub fn visual_kind(host: &Host, id: Id) -> &'static str {
    let app = host
        .instances()
        .find(|i| i.0 == id)
        .map(|(_, p, ..)| p.id());
    match space::kind(host, id) {
        Some(space::Kind::Modulator) => "scope",
        _ if app == Some(crate::busker::APP) => "loops",
        _ if visual::cutoff_hz(host, id).is_some() => "filter",
        Some(space::Kind::Effect) => "levels",
        _ => "wave",
    }
}

/// A port name as people read it: "out3" is "Out 3".
pub fn port_label(port: &str) -> String {
    let digits = port.trim_start_matches(|c: char| !c.is_ascii_digit());
    let word = &port[..port.len() - digits.len()];
    let word = word.trim_end_matches(['_', '-']).replace('_', " ");
    let mut chars = word.chars();
    let word = match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    };
    match (word.is_empty(), digits.is_empty()) {
        (_, true) => word,
        (true, false) => digits.to_string(),
        (false, false) => format!("{word} {digits}"),
    }
}

pub fn chains(host: &Host, space: &Space) -> Vec<Vec<Id>> {
    let patches: Vec<(Id, Id)> = host.audio_patches().collect();
    let audio: Vec<Id> = space
        .modules()
        .iter()
        .map(|m| m.id)
        .filter(|&id| space::kind(host, id) != Some(space::Kind::Modulator))
        .collect();
    audio
        .iter()
        .filter(|&&id| !patches.iter().any(|&(_, to)| to == id))
        .map(|&head| {
            let mut chain = vec![head];
            // Patches are acyclic (the host refuses cycles), so this ends.
            while let Some(&(_, next)) = patches
                .iter()
                .find(|&&(from, _)| Some(from) == chain.last().copied())
            {
                if chain.contains(&next) {
                    break;
                }
                chain.push(next);
            }
            chain
        })
        .collect()
}

pub fn cables(host: &Host) -> Vec<CableView> {
    let audio = host.audio_patches().map(|(from, to)| CableView {
        from,
        to,
        kind: "audio".into(),
        signal: host
            .instances()
            .find(|i| i.0 == from)
            .map_or(0.0, |(.., peak)| peak),
        ..CableView::default()
    });
    let modulation = host.modulations().iter().map(|r| CableView {
        from: r.from,
        to: r.to,
        kind: "mod".into(),
        control: r.control.to_string(),
        label: control_label(host, r.to, r.control),
        depth: r.depth,
        output: r.output.to_string(),
        signal: r.depth * host.modulation_value(r.from, r.output).unwrap_or(0.0),
    });
    audio.chain(modulation).collect()
}

pub fn format_value(value: f32, unit: &str) -> String {
    let number = if value.abs() >= 100.0 {
        format!("{value:.0}")
    } else if value.abs() >= 10.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    };
    match unit {
        "" | "normalized" | "ratio" | "linear" => number,
        unit => format!("{number} {unit}"),
    }
}

/// The pedalboard: the first app in the set that hears the input, then
/// along its first outgoing audio cable to the end. Empty with no input.
pub fn pedals(host: &Host, space: &Space) -> Vec<Id> {
    // Busker's looper ends the board but is not a pedal: it has its own
    // screen, and pedals are added in front of it.
    let looper = crate::busker::looper(space);
    let mut out = Vec::new();
    let Some(mut at) = space
        .modules()
        .iter()
        .map(|m| m.id)
        .find(|id| Some(*id) != looper && host.live_inputs().any(|l| l == *id))
    else {
        return out;
    };
    loop {
        out.push(at);
        match host
            .audio_patches()
            .find(|(from, to)| *from == at && !out.contains(to) && Some(*to) != looper)
        {
            Some((_, next)) => at = next,
            None => return out,
        }
    }
}
