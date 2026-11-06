//! Registry-wide audit of the `Firmware` setting. An app whose manifest lists `firmware = [..]` (a Mutable
//! Instruments module with alternate firmwares) must:
//! - show a `Firmware` row in its menu, drawn as a choice with one segment per firmware, listing exactly the
//!   manifest's names in the manifest's order, Stock first, and offer the same setting to the launcher and the
//!   node view (`instrument_settings`, `adjust_setting`);
//! - save it with the patch (`instance_params` / `restore_params`) so a copy and a reopened patch come back on
//!   the same firmware;
//! - switch on the audio thread without a single allocator call, in every direction, and keep sounding finite.
//! Every app that gains alternates is covered by adding the manifest line; nothing here names an app.

use crate::app::{App, Input, RowShape};
use crate::apps::studio::tests::alloc_guard;
use crate::audio_bus::AudioBus;
use crate::instances::tests::TURN;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::registry::manifest_contract_tests::test_context;
use crate::registry::Registry;
use std::rc::Rc;
use std::sync::Arc;

fn firmware_index(a: &dyn App) -> Option<usize> {
    a.instrument_settings().iter().position(|s| s.label == "Firmware")
}

#[test]
fn every_app_with_alternate_firmwares_lists_saves_and_switches_them() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
    let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| m.firmware.len() > 1).collect();
    assert!(manifests.len() >= 2, "Clouds and Tides 1 have alternate firmwares; found {:?}", manifests.iter().map(|m| &m.id).collect::<Vec<_>>());
    for m in &manifests {
        assert_eq!(m.firmware[0], "Stock", "{}: stock first", m.id);
    }
    let modbus = Arc::new(ModBus::new());
    let ctx = test_context(Arc::clone(&modbus));
    let _ = (ctx.get::<AudioBus>(), ctx.get::<MixerBus>());
    let registry = Rc::new(Registry::new(ctx));
    let mut apps = registry.build(&manifests);
    assert_eq!(apps.len(), manifests.len());
    let mut bad: Vec<String> = Vec::new();
    for ((id, app), m) in apps.iter_mut().zip(manifests.iter()) {
        let n = m.firmware.len();
        app.on_enter(); // the registry builds the app lazily
        app.tick(&Input::default());
        // The menu row: a Choice with one segment per firmware, showing the first.
        let rows = app.slint_rows();
        let shapes = app.slint_row_shapes();
        let Some(at) = rows.iter().position(|(l, _, g)| !g && l == "Firmware") else {
            bad.push(format!("{id}: no Firmware row in the menu"));
            continue;
        };
        if rows[at].1 != m.firmware[0] { bad.push(format!("{id}: opens on {:?}, not Stock", rows[at].1)); }
        if shapes.get(at) != Some(&RowShape::Choice(0, n)) { bad.push(format!("{id}: Firmware row is {:?}, want Choice(0, {n})", shapes.get(at))); }
        // The launcher / node view setting walks the manifest's list, in order, and wraps.
        let Some(idx) = firmware_index(app.as_ref()) else {
            bad.push(format!("{id}: no Firmware setting for the launcher and node view"));
            continue;
        };
        let mut saved = Vec::new();
        for k in 0..n {
            let shown = app.instrument_settings()[idx].value.clone();
            if shown != m.firmware[k] { bad.push(format!("{id}: step {k} reads {shown:?}, manifest says {:?}", m.firmware[k])); }
            // A copy made from what is saved comes back on the same firmware.
            let params = app.instance_params();
            if !params.iter().any(|p| p.label == "Firmware" && p.norm.is_some()) { bad.push(format!("{id}: Firmware is not a saved parameter")); }
            saved.push(params);
            app.adjust_setting(idx, 1);
        }
        let back = app.instrument_settings()[idx].value.clone();
        if back != m.firmware[0] { bad.push(format!("{id}: after {n} steps reads {back:?}, wanted {:?} (wrap)", m.firmware[0])); }
        let mut rebuilt = registry.build(std::slice::from_ref(m));
        let copy = &mut rebuilt[0].1;
        for (k, params) in saved.iter().enumerate() {
            copy.restore_params(params);
            let ci = firmware_index(copy.as_ref()).unwrap();
            let shown = copy.instrument_settings()[ci].value.clone();
            if shown != m.firmware[k] { bad.push(format!("{id}: restore of firmware {k} gives {shown:?}")); }
        }
    }
    assert!(bad.is_empty(), "firmware audit:\n{}", bad.join("\n"));
}

#[test]
fn switching_firmware_on_the_audio_thread_allocates_nothing_for_every_app_that_has_alternates() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
    let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| m.firmware.len() > 1).collect();
    let modbus = Arc::new(ModBus::new());
    let ctx = test_context(Arc::clone(&modbus));
    let _ = (ctx.get::<AudioBus>(), ctx.get::<MixerBus>());
    let registry = Rc::new(Registry::new(ctx));
    let mut apps = registry.build(&manifests);
    let mut bad: Vec<String> = Vec::new();
    for ((id, app), m) in apps.iter_mut().zip(manifests.iter()) {
        let Some(mut proc) = app.audio_processor() else { continue };
        app.on_enter();
        app.tick(&Input::default());
        let idx = firmware_index(app.as_ref()).expect("Firmware setting");
        if app.running() == Some(false) { app.toggle_running(); }
        app.tick(&crate::instances::tests::held(60));
        let mut buf = vec![0.0f32; 512 * 2];
        for _ in 0..6 { buf.fill(0.0); proc.process(&mut buf, 2, 48_000.0); }
        let mut calls = 0usize;
        let mut finite = true;
        // Every ordered pair of firmwares, with blocks between the switches and during the cross-fade.
        for round in 0..(m.firmware.len() * 2) {
            app.adjust_setting(idx, 1);
            app.tick(&crate::instances::tests::held(60 + round as u8));
            for _ in 0..8 {
                buf.fill(0.0);
                calls += alloc_guard::count(|| proc.process(&mut buf, 2, 48_000.0)).1;
                finite &= buf.iter().all(|v| v.is_finite());
            }
        }
        if calls > 0 { bad.push(format!("{id}: {calls} allocator calls while switching firmware")); }
        if !finite { bad.push(format!("{id}: non-finite output while switching firmware")); }
        let _ = Input::default();
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
