//! The play screen is a fixed set of slots (docs/LAYOUT_STABILITY.md). Without a window system this checks what the app
//! decides: the number of dials it shows must not change while the knob focus walks through every page of its controls
//! (a bank of two where the others have four re-flows the dials of the page before into another column). The picture
//! side of the same rule (the list beside the knobs moves a page at a time, no cell outside the highlight and the values
//! moves) is `PORTAMAX_VERIFY=layout_stability` in `examples/slint_home_live.rs`.
#[cfg(test)]
mod tests {
    use crate::app::{App, Input, SlintExtra};
    use crate::modbus::ModBus;
    use crate::registry::{manifest_contract_tests::test_context, Registry};
    use std::sync::Arc;

    fn dial_count(app: &mut dyn App) -> usize {
        match app.play_column() {
            Some(c) => c.dials.len(),
            None => match app.slint_extra() { SlintExtra::Rove(r) => r.dials.len(), _ => 0 },
        }
    }

    #[test]
    fn every_app_keeps_the_same_number_of_dials_on_every_page() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let registry = Registry::new(test_context(Arc::new(ModBus::new())));
        let mut apps = registry.build(&manifests);
        let mut bad = Vec::new();
        for (m, (_, app)) in manifests.iter().zip(apps.iter_mut()) {
            if m.id.starts_with("oc") { continue; }
            if m.id != "settings" && m.id != "controller" { app.on_enter(); }
            for _ in 0..3 { app.tick(&Input::default()); }
            let mut seen = vec![dial_count(app.as_mut())];
            for _ in 0..24 {
                app.tick(&Input { knob1_press: true, ..Default::default() });
                app.background_tick();
                seen.push(dial_count(app.as_mut()));
            }
            // 0 = the app is showing another screen at that moment (its own view), not a bank of dials.
            let shown: Vec<usize> = seen.iter().copied().filter(|n| *n > 0).collect();
            if let (Some(lo), Some(hi)) = (shown.iter().min(), shown.iter().max()) {
                if lo != hi { bad.push(format!("{}: {lo} to {hi} dials as the knob focus walks the pages: {seen:?}", m.id)); }
            }
            app.on_exit();
        }
        assert!(bad.is_empty(), "the dial bank changes size:\n{}", bad.join("\n"));
    }
}
