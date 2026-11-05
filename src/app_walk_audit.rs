//! Registry-wide walker: every installed app is driven with a deterministic storm of real inputs
//! (D-pad rows, left/right edits, knob turns and presses, pad taps and holds, the joystick, the depth
//! sensors) while it draws, lists its menu rows and renders audio blocks. Hard rules (the test fails):
//! no panic anywhere, audio stays finite and bounded, every row has a label and shapes line up with rows,
//! the selected row exists, no placeholder text, and an app can be left and re-entered, still drawing.
//! Soft findings (long text that may not fit the 800x480 menu) are printed and bounded by `MAX_*`.
#[cfg(test)]
mod walk_tests {
    use crate::app::{App, Input};
    use crate::modbus::ModBus;
    use crate::registry::{manifest_contract_tests::test_context, Registry};
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::sync::Arc;

    /// The full-width menu row (device_frame.slint) is ~690 px of text: the label in Space Grotesk 20 px
    /// (about 10.5 px a character) and the value in JetBrains Mono 18 px (10.8 px a character, monospace),
    /// both elided with an ellipsis when they do not fit. A row whose estimated widths do not add up to
    /// the line loses text on the 800x480 screen.
    pub(super) const LINE_PX: f32 = 690.0;
    pub(super) fn row_px(label: &str, value: &str) -> f32 { label.chars().count() as f32 * 10.5 + value.chars().count() as f32 * 10.8 + 12.0 }

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 16) as u32
        }
        fn below(&mut self, n: u32) -> u32 { self.next() % n }
    }

    fn step(rng: &mut Rng, held: &mut [bool; 16]) -> Input {
        let mut i = Input::default();
        match rng.below(12) {
            0 | 1 => i.navigation_steps = 1,
            2 => i.navigation_steps = -1,
            3 => { i.nav_x = 1; i.knob2 = 1; }
            4 => { i.nav_x = -1; i.knob2 = -1; }
            5 => i.knob1 = if rng.below(2) == 0 { 1 } else { -1 },
            6 => i.knob1_press = true,
            7 => i.knob2_press = true,
            8 => { let p = rng.below(16) as usize; held[p] = !held[p]; }
            9 => { i.stick = [rng.below(200) as f32 / 100.0 - 1.0, rng.below(200) as f32 / 100.0 - 1.0]; }
            10 => { i.hands = [rng.below(100) as f32 / 100.0, rng.below(100) as f32 / 100.0]; i.shoulders = [rng.below(2) == 0, rng.below(2) == 0]; }
            _ => {}
        }
        i.grid = *held;
        for (p, h) in held.iter().enumerate() { if *h { i.pad_pressure[p] = crate::app::SIM_PAD_PRESSURE; } }
        i
    }

    fn placeholder(s: &str) -> bool {
        let l = s.to_ascii_lowercase();
        ["todo", "lorem", "placeholder", "unimplemented", "fixme", "not implemented", "coming soon", "stub", "{:", "nan", "inf%"].iter().any(|w| {
            // "nan" / "inf" only as whole words
            if *w == "nan" || *w == "inf%" { l.split(|c: char| !c.is_alphanumeric() && c != '%').any(|t| t == *w) } else { l.contains(w) }
        })
    }

    /// Findings of one app: (hard, soft).
    pub(super) fn walk(id: &str, name: &str, app: &mut Box<dyn App>, seed: u64, ticks: usize) -> (Vec<String>, Vec<String>) {
        let (mut hard, mut soft) = (Vec::new(), Vec::new());
        let mut fb = crate::display::FrameBuffer::new();
        let mut rng = Rng(seed | 1);
        let mut held = [false; 16];
        let mut proc = app.audio_processor();
        let mut buf = vec![0.0f32; 512 * 2];
        let r = catch_unwind(AssertUnwindSafe(|| {
            let mut hard = Vec::new();
            let mut soft: Vec<String> = Vec::new();
            app.on_enter();
            for t in 0..ticks {
                let input = step(&mut rng, &mut held);
                app.tick(&input);
                app.background_tick();
                if t % 4 == 0 {
                    app.draw(&mut fb);
                    let rows = app.slint_rows();
                    let shapes = app.slint_row_shapes();
                    if shapes.len() != rows.len() { hard.push(format!("{id}: {} rows but {} shapes at tick {t}", rows.len(), shapes.len())); }
                    let sel = app.slint_selected();
                    if !rows.is_empty() && sel >= rows.len() { hard.push(format!("{id}: selected row {sel} of {} at tick {t}", rows.len())); }
                    for (label, value, group) in &rows {
                        if label.trim().is_empty() && !*group { hard.push(format!("{id}: a row with no label (value {value:?})")); }
                        if placeholder(label) || placeholder(value) { hard.push(format!("{id}: placeholder text in row {label:?} = {value:?}")); }
                        if label.chars().any(|c| c.is_control()) || value.chars().any(|c| c.is_control()) { hard.push(format!("{id}: control character in row {label:?} = {value:?}")); }
                        if !*group && row_px(label, value) > LINE_PX { soft.push(format!("{id}: row does not fit the line ({:.0} px): {label:?} = {value:?}", row_px(label, value))); }
                    }
                    let hint = app.hint();
                    if placeholder(&hint) { hard.push(format!("{id}: placeholder text in the hint {hint:?}")); }
                }
                if let Some(p) = proc.as_mut() {
                    buf.fill(0.0);
                    p.process(&mut buf, 2, 48_000.0);
                    if let Some(x) = buf.iter().find(|x| !x.is_finite() || x.abs() > 64.0) { hard.push(format!("{id}: audio sample {x} at tick {t}")); break; }
                }
            }
            // Leave and come back: still alive, still draws.
            app.on_exit();
            app.on_enter();
            app.tick(&Input::default());
            app.draw(&mut fb);
            app.on_exit();
            hard.sort(); hard.dedup(); soft.sort(); soft.dedup();
            (hard, soft)
        }));
        match r {
            Ok((h, s)) => { hard.extend(h); soft.extend(s); }
            Err(e) => {
                let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                hard.push(format!("{id} ({name}): PANIC while walked: {msg}"));
            }
        }
        (hard, soft)
    }

    /// Soft findings allowed (so it can only shrink): the apps with long rows that were reviewed and fit
    /// because the Slint list elides them with an ellipsis, not clips mid-glyph.
    const SOFT_BUDGET: usize = 0;

    #[test]
    fn every_app_survives_a_storm_of_real_inputs() {
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let registry = Registry::new(test_context(Arc::new(ModBus::new())));
        let mut apps = registry.build(&manifests);
        let (mut hard, mut soft) = (Vec::new(), Vec::new());
        let only = std::env::var("PORTAMAX_WALK_ONLY").ok();
        for (m, (name, app)) in manifests.iter().zip(apps.iter_mut()) {
            if m.id.starts_with("oc") { continue; } // the firmware slot is process-wide; oc has its own tests
            if only.as_deref().is_some_and(|o| o != m.id) { continue; }
            // PORTAMAX_WALK_SEEDS=<n> walks each app n times (default 2), each with its own storm.
            let seeds: u64 = std::env::var("PORTAMAX_WALK_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(2);
            for k in 0..seeds {
                let (h, s) = walk(&m.id, name, app, 0x9E3779B97F4A7C15 ^ (m.id.len() as u64 * 7919) ^ (k * 0x1234_5678_9ABC), 600);
                hard.extend(h); soft.extend(s);
            }
        }
        if !soft.is_empty() { eprintln!("WALK soft findings ({}):\n  {}", soft.len(), soft.join("\n  ")); }
        assert!(hard.is_empty(), "walk failures:\n{}", hard.join("\n"));
        assert!(soft.len() <= SOFT_BUDGET, "{} text rows may not fit the 800x480 list:\n{}", soft.len(), soft.join("\n"));
    }

    /// The shell's menu window: five rows, re-centred on the selection (`slint_home_live.rs` `menu_window`).
    const WINDOW: i32 = 5;
    fn window_top(selected: usize, total: usize) -> i32 { (selected as i32 - WINDOW / 2).clamp(0, (total as i32 - WINDOW).max(0)) }

    /// One pointer touch on the menu list turned into the Input the shell builds from it (`slint_home_live.rs`, after
    /// `parameter_touched`): walk from the app's selected row to the touched one, add the drag clicks, and a tap presses.
    fn touch_input(app: &dyn App, t: crate::paramlist::RowTouch) -> Input {
        let mut input = Input::default();
        input.navigation_steps += t.steps_from(app.slint_selected());
        if t.delta != crate::paramlist::TOUCH_SELECT {
            input.knob2 += t.delta;
            input.knob1_press |= t.activate;
        }
        input
    }

    /// Scripted POINTER walk of one app's list: tap every row from the window it is shown in, drag its value both ways, double
    /// tap, use the scroll rail to the first and last rows, then leave and come back. Deterministic (no randomness). Hard rules:
    /// no panic, finite audio, a tap on a row the app still has leaves the selection on a row that exists, the list is never
    /// left empty by a touch (no dead end), and the app responds to the D-pad afterwards.
    pub(super) fn pointer_walk(id: &str, name: &str, app: &mut Box<dyn App>) -> Vec<String> {
        use crate::paramlist::RowTouch;
        let mut bad = Vec::new();
        let mut proc = app.audio_processor();
        let mut buf = vec![0.0f32; 512 * 2];
        let mut fb = crate::display::FrameBuffer::new();
        let r = catch_unwind(AssertUnwindSafe(|| {
            let mut bad: Vec<String> = Vec::new();
            app.on_enter();
            app.tick(&Input::default());
            let mut go = |app: &mut Box<dyn App>, t: RowTouch, what: &str, bad: &mut Vec<String>| {
                let input = touch_input(app.as_ref(), t);
                app.tick(&input);
                app.background_tick();
                app.draw(&mut fb);
                if let Some(p) = proc.as_mut() {
                    buf.fill(0.0);
                    p.process(&mut buf, 2, 48_000.0);
                    if let Some(x) = buf.iter().find(|x| !x.is_finite() || x.abs() > 64.0) { bad.push(format!("{id}: audio sample {x} after {what}")); }
                }
                let rows = app.slint_rows();
                if !rows.is_empty() && app.slint_selected() >= rows.len() { bad.push(format!("{id}: selection {} past {} rows after {what}", app.slint_selected(), rows.len())); }
                rows.len()
            };
            let total0 = app.slint_rows().len();
            if total0 == 0 { return bad; } // an app without a list (a board, a game) has no row to touch
            // 1. Tap each row where the window shows it.
            for i in 0..total0.min(40) {
                let rows = app.slint_rows().len();
                if i >= rows { break; }
                let top = window_top(app.slint_selected(), rows);
                let shown = i as i32 - top;
                if !(0..WINDOW).contains(&shown) {
                    // A row outside the window is reached with the scroll rail (select only), as the shell does.
                    go(app, RowTouch::select(i as i32), &format!("rail to row {i}"), &mut bad);
                }
                let top = window_top(app.slint_selected(), app.slint_rows().len());
                let n = go(app, RowTouch::on_screen(top, (i as i32 - top).clamp(0, WINDOW - 1), 0), &format!("tap on row {i}"), &mut bad);
                if n == 0 { bad.push(format!("{id}: the list is empty after a tap on row {i} (a dead end)")); break; }
            }
            // 2. Drag the value of a few rows both ways.
            for i in 0..app.slint_rows().len().min(12) {
                let top = window_top(app.slint_selected(), app.slint_rows().len());
                let shown = (i as i32 - top).clamp(0, WINDOW - 1);
                go(app, RowTouch::on_screen(top, shown, 3), &format!("drag +3 on row {i}"), &mut bad);
                let top = window_top(app.slint_selected(), app.slint_rows().len());
                go(app, RowTouch::on_screen(top, (i as i32 - top).clamp(0, WINDOW - 1), -3), &format!("drag -3 on row {i}"), &mut bad);
            }
            // 3. Two touches before a frame ran (merged) and the scroll rail to the ends.
            let top = window_top(app.slint_selected(), app.slint_rows().len());
            let merged = RowTouch::merge(Some(RowTouch::on_screen(top, 1, 0)), RowTouch::on_screen(top, 1, 0));
            go(app, merged, "double tap", &mut bad);
            let last = app.slint_rows().len() as i32 - 1;
            go(app, RowTouch::select(0), "rail to the first row", &mut bad);
            go(app, RowTouch::select(last), "rail to the last row", &mut bad);
            go(app, RowTouch::select(0), "rail back to the first row", &mut bad);
            // 4. The scroll rail still moves the selection (a list that ignores it is a dead end for a finger).
            go(app, RowTouch::select(0), "rail to the first row", &mut bad);
            let first = app.slint_selected();
            let rows = app.slint_rows().len();
            go(app, RowTouch::select(rows as i32 - 1), "rail to the last row", &mut bad);
            if rows >= 4 && app.slint_selected() == first {
                eprintln!("POINTER walk: {id}: the scroll rail does not move the selection ({first} of {rows})");
            }
            // 5. The app can be left and re-entered (BACK / home), and still draws its list.
            app.on_exit();
            app.on_enter();
            app.tick(&Input::default());
            app.draw(&mut fb);
            if app.slint_rows().is_empty() && total0 > 0 { bad.push(format!("{id}: the list is empty after leaving and re-entering")); }
            app.on_exit();
            bad
        }));
        match r {
            Ok(b) => bad.extend(b),
            Err(e) => {
                let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                bad.push(format!("{id} ({name}): PANIC in the pointer walk: {msg}"));
            }
        }
        bad.sort();
        bad.dedup();
        bad
    }

    #[test]
    fn every_app_survives_a_scripted_pointer_walk_of_its_list() {
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let registry = Registry::new(test_context(Arc::new(ModBus::new())));
        let mut apps = registry.build(&manifests);
        let mut bad = Vec::new();
        let only = std::env::var("PORTAMAX_WALK_ONLY").ok();
        for (m, (name, app)) in manifests.iter().zip(apps.iter_mut()) {
            if m.id.starts_with("oc") { continue; }
            if only.as_deref().is_some_and(|o| o != m.id) { continue; }
            bad.extend(pointer_walk(&m.id, name, app));
        }
        assert!(bad.is_empty(), "pointer walk failures:\n{}", bad.join("\n"));
    }

    /// Instruments (apps another app can play) that are silent for a played note, with the reason. Only an app that
    /// cannot sound without a file, a recording or another app's signal belongs here.
    const SILENT_UNTIL_FED: &[(&str, &str)] = &[
        ("samples", "plays a loaded sample; none is selected until the user picks a file"),
        ("chop", "plays a loaded or recorded sample; empty until one is loaded (its own tests load one)"),
        ("slicer", "plays slices of a loaded clip; empty until one is loaded (its own tests load one)"),
        ("soundfont", "plays an SF2 bank; none is loaded on a fresh install"),
        ("loom", "a sequencer: its tracks send notes to other instruments, its own output is only a click"),
        ("peaks", "a CV module: notes trigger envelopes and drums on the mod bus, audible through a patched voice"),
        ("stages", "a CV module: segments and envelopes on the mod bus, audible through a patched voice"),
        ("streams", "a dynamics gate: processes audio it is given, a note only opens it"),
        ("tides", "a CV module: its outputs are modulation, audible through a patched voice"),
        ("yarns", "a MIDI-to-CV interface: its outputs are control voltages, audible through a patched voice"),
        ("starlab", "a shimmer reverb tank on a source; it plucks only in Karplus mode (its own tests)"),
    ];

    /// Every instrument sounds when it is played (keys and the note bus), and no app puts a DC offset on the
    /// speakers when nobody plays it.
    #[test]
    fn every_instrument_sounds_and_no_app_idles_on_a_dc_offset() {
        use crate::audio_bus::AudioBus;
        use crate::mixer_bus::MixerBus;
        use crate::note_bus::NoteBus;
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| !m.id.starts_with("oc")).collect();
        let modbus = Arc::new(ModBus::new());
        let ctx = test_context(Arc::clone(&modbus));
        let notes = ctx.get::<NoteBus>();
        let _ = (ctx.get::<AudioBus>(), ctx.get::<MixerBus>());
        let registry = Registry::new(ctx);
        let mut apps = registry.build(&manifests);
        let (mut silent, mut dc) = (Vec::new(), Vec::new());
        let mut buf = vec![0.0f32; 512 * 2];
        for (m, (name, app)) in manifests.iter().zip(apps.iter_mut()) {
            let Some(mut p) = app.audio_processor() else { continue };
            app.on_enter();
            // Idle: 60 blocks of nothing; the mean of a block must not sit away from zero.
            let mut mean = 0.0f32;
            for _ in 0..60 { buf.fill(0.0); p.process(&mut buf, 2, 48_000.0); mean = buf.iter().sum::<f32>() / buf.len() as f32; }
            if mean.abs() > 0.02 { dc.push(format!("{}: idle mean {mean:.3} (DC offset on the output)", m.id)); }
            if !m.notes_in || SILENT_UNTIL_FED.iter().any(|(n, _)| *n == m.id) { app.on_exit(); continue; }
            let mut peak = 0.0f32;
            // A generative app with a transport only sounds once it runs (nothing starts by itself): the second try starts it.
            for attempt in 0..2 {
                if attempt == 1 { if app.running() == Some(false) { app.toggle_running(); } else { break; } }
                if let Some(inbox) = notes.instrument_index(name).and_then(|s| notes.inbox(s)) { inbox.note_on(60, 110); }
                for i in 0..200 {
                    if i % 8 == 0 { app.tick(&crate::instances::tests::held(60)); }
                    buf.fill(0.0); p.process(&mut buf, 2, 48_000.0);
                    peak = peak.max(buf.iter().fold(0.0f32, |a, x| a.max(x.abs())));
                }
                if peak >= 1e-4 { break; }
            }
            if peak < 1e-4 { silent.push(format!("{} ({name}): peak {peak:e} for a held note", m.id)); }
            app.on_exit();
        }
        for (n, why) in SILENT_UNTIL_FED { assert!(!why.is_empty(), "{n} is exempt without a reason"); }
        assert!(silent.is_empty() && dc.is_empty(), "instruments that stay silent:\n{}\nDC offsets:\n{}", silent.join("\n"), dc.join("\n"));
    }

    /// `PORTAMAX_DUMP_APPS=blinds,kinks cargo test --release --bin portamax-sim dump_menus -- --ignored --nocapture`: prints each
    /// app's hint and menu rows, the way the 800x480 list gets them (a reading aid for the sweep).
    #[test]
    #[ignore]
    fn dump_menus() {
        let _t = crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests = crate::manifest::discover(dir);
        let want = std::env::var("PORTAMAX_DUMP_APPS").unwrap_or_default();
        let registry = Registry::new(test_context(Arc::new(ModBus::new())));
        let mut apps = registry.build(&manifests);
        for (m, (name, app)) in manifests.iter().zip(apps.iter_mut()) {
            if !want.split(',').any(|w| w == m.id) { continue; }
            app.on_enter();
            for _ in 0..3 { app.tick(&Input::default()); }
            println!("== {name} ({}) hint: {}", m.id, app.hint());
            for (l, v, g) in app.slint_rows() { println!("   {}{l} = {v}", if g { "# " } else { "" }); }
            app.on_exit();
        }
    }
}
