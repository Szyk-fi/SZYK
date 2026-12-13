//! Independent desktop editor for the same App Maker that runs on ROVE.
//! Run: cargo run --release --example app_maker_desktop
use portamax_sim::{app::{App, Input}, apps::app_maker::AppMakerApp, audio, audio_devices::AudioHost, util::{self, AtomicF32}};
use slint::{ComponentHandle, Model, Timer, TimerMode, VecModel};
use std::{cell::RefCell, rc::Rc, sync::{Arc, mpsc}, time::Duration};

slint::slint! {
    import { Button, LineEdit, TextEdit, ScrollView } from "std-widgets.slint";

    export struct MakerRow { label: string, setting: string }
    export component MakerWindow inherits Window {
        title: "ROVE / App Maker";
        width: 1180px; height: 800px;
        min-width: 860px; min-height: 640px;
        background: #080b10;
        in property <[MakerRow]> rows;
        in property <string> status;
        in property <string> summary;
        in property <string> skill-note;
        in property <string> research-status;
        in property <string> audio-status;
        in property <string> validation-report: "Generate an instrument to run its offline checks.";
        in property <bool> validating;
        in property <bool> scanning-models;
        in property <string> model-status: "Discover installed models from Ollama.";
        in property <float> level;
        in property <bool> busy;
        in property <bool> researching;
        in-out property <string> brief;
        in-out property <string> topic;
        in-out property <string> host;
        in-out property <string> model;
        callback edit-row(int, int, bool);
        callback save-settings();
        callback research();
        callback validate-patch();
        callback scan-models();
        callback next-model();
        callback pad(int, bool);

        VerticalLayout {
            padding: 18px; spacing: 12px;
            HorizontalLayout {
                Text { text: "ROVE  /  APP MAKER"; color: #e5e9f1; font-size: 24px; font-weight: 700; }
                Text { text: root.busy ? "MODEL WORKING" : "WORKSPACE READY"; color: #e0b65a; horizontal-alignment: right; vertical-alignment: center; }
            }
            Text { text: "DESIGN  ·  RESEARCH  ·  GENERATE  ·  AUDITION  ·  INSTALL"; color: #8998ac; font-size: 12px; }
            HorizontalLayout {
                spacing: 16px;
                Rectangle {
                    background: #121820; border-radius: 8px; horizontal-stretch: 1;
                    VerticalLayout {
                        padding: 12px; spacing: 8px;
                        Text { text: "01   INSTRUMENT CHECKLIST"; color: #e0b65a; font-weight: 700; }
                        Text { text: "AUTO = generated choice. Use − / + to choose or tap to toggle."; color: #aab5c5; wrap: word-wrap; font-size: 12px; }
                        ScrollView {
                            vertical-stretch: 1;
                            VerticalLayout {
                                spacing: 4px;
                                for row[i] in root.rows: Rectangle {
                                    height: 38px; background: i < 9 ? #202c37 : #18212a; border-radius: 4px;
                                    HorizontalLayout {
                                        padding: 4px; spacing: 4px;
                                        Text { text: row.label; color: #e1e6ee; font-size: 13px; horizontal-stretch: 1; vertical-alignment: center; overflow: elide; }
                                        Button { text: "−"; width: 30px; enabled: !root.busy && !root.researching && !root.validating; clicked => { root.edit-row(i, -1, false); } }
                                        Button { text: row.setting; horizontal-stretch: 1; enabled: !root.busy && !root.researching && !root.validating; clicked => { root.edit-row(i, 0, true); } }
                                        Button { text: "+"; width: 30px; enabled: !root.busy && !root.researching && !root.validating; clicked => { root.edit-row(i, 1, false); } }
                                    }
                                }
                            }
                        }
                    }
                }
                Rectangle {
                    background: #121820; border-radius: 8px; horizontal-stretch: 1;
                    VerticalLayout {
                        padding: 12px; spacing: 8px;
                        Text { text: "02   CREATIVE BRIEF"; color: #e0b65a; font-weight: 700; }
                        TextEdit { text <=> root.brief; vertical-stretch: 1; }
                        Text { text: "OLLAMA CONNECTION"; color: #aab5c5; font-size: 12px; }
                        LineEdit { text <=> root.host; placeholder-text: "http://127.0.0.1:11434"; }
                        LineEdit { text <=> root.model; placeholder-text: "Ollama model name"; }
                        HorizontalLayout {
                            Button { text: root.scanning-models ? "SCANNING..." : "FIND MODELS"; enabled: !root.scanning-models; clicked => { root.scan-models(); } }
                            Button { text: "NEXT MODEL"; enabled: !root.scanning-models && !root.busy; clicked => { root.next-model(); } }
                        }
                        Text { text: root.model-status; color: #aab5c5; wrap: word-wrap; font-size: 11px; }
                        Button { text: "SAVE BRIEF / APPLY MODEL"; enabled: !root.busy && !root.researching && !root.validating; clicked => { root.save-settings(); } }
                        Text { text: "03   RESEARCH & SKILLS"; color: #e0b65a; font-weight: 700; }
                        LineEdit { text <=> root.topic; placeholder-text: "e.g. granular synthesis"; }
                        Button { text: root.researching ? "COLLECTING SOURCES..." : "COLLECT PUBLIC REFERENCES"; enabled: !root.busy && !root.researching && !root.validating; clicked => { root.research(); } }
                        Text { text: root.research-status; color: #aab5c5; wrap: word-wrap; font-size: 12px; }
                        Text { text: "Selected skill / preview"; color: #8998ac; font-size: 12px; }
                        TextEdit { text: root.skill-note; read-only: true; vertical-stretch: 1; }
                    }
                }
                Rectangle {
                    background: #121820; border-radius: 8px; horizontal-stretch: 1;
                    VerticalLayout {
                        padding: 12px; spacing: 8px;
                        Text { text: "04   LIVE AUDITION"; color: #e0b65a; font-weight: 700; }
                        Text { text: root.audio-status; color: #aab5c5; font-size: 12px; wrap: word-wrap; }
                        Rectangle {
                            height: 8px; background: #263341; border-radius: 3px;
                            Rectangle { x: 0px; width: parent.width * root.level; height: parent.height; background: #e0b65a; border-radius: 3px; }
                        }
                        TextEdit { text: root.summary; read-only: true; vertical-stretch: 1; }
                        Button { text: root.validating ? "VALIDATING..." : "VALIDATE INSTRUMENT"; enabled: !root.validating && !root.busy && !root.researching; clicked => { root.validate-patch(); } }
                        TextEdit { text: root.validation-report; read-only: true; vertical-stretch: 1; }
                        VerticalLayout {
                            spacing: 5px;
                            for r in 4: HorizontalLayout {
                                spacing: 5px;
                                for c in 4: Rectangle {
                                    height: 48px; border-radius: 5px;
                                    background: hit.pressed ? #e0b65a : #233a49;
                                    Text { text: "\{r*4+c+1}"; color: hit.pressed ? #10151b : #dbe5ed; horizontal-alignment: center; vertical-alignment: center; }
                                    hit := TouchArea { changed pressed => { root.pad(r*4+c, self.pressed); } }
                                }
                            }
                        }
                        Text { text: "Hold a pad to audition the current instrument."; color: #8998ac; wrap: word-wrap; font-size: 12px; }
                    }
                }
            }
            Rectangle {
                height: 52px; border-radius: 5px; background: #19212c;
                Text { x: 12px; width: parent.width - 24px; height: parent.height; text: root.status; color: #e4e9ef; wrap: word-wrap; vertical-alignment: center; }
            }
        }
    }
}

type ResearchResult = Result<String, String>;

fn input(row: Option<usize>, delta: i32, press: bool, held: [bool;16]) -> Input {
    Input { controller_row: row, knob2: delta, knob1_press: press, grid: held, ..Default::default() }
}
fn apply_settings(app: &mut AppMakerApp, ui: &MakerWindow) -> Result<(), String> {
    app.desktop_set_endpoint(ui.get_host().as_str(), ui.get_model().as_str())?;
    app.desktop_save_text(false, ui.get_brief().as_str())?;
    app.desktop_persist_endpoint()
}
fn make_rows(app: &AppMakerApp) -> Vec<MakerRow> {
    app.slint_rows().into_iter().map(|(label, setting, _)| MakerRow { label: label.into(), setting: setting.into() }).collect()
}
fn main() -> Result<(), slint::PlatformError> {
    if std::env::var_os("SLINT_BACKEND").is_none() {
        std::env::set_var("SLINT_BACKEND", "winit-software");
    }
    let mut maker = AppMakerApp::desktop();
    maker.on_enter();
    let engine = audio::new_engine(Arc::new(AtomicF32::new(0.65)));
    if let Some(processor) = maker.audio_processor() { engine.add(processor); }
    let (_audio_host, audio_state) = AudioHost::open_resilient(engine);
    let ui = MakerWindow::new()?;
    ui.set_audio_status(format!("Output: {}", audio_state.current_output()).into());
    ui.set_brief(maker.desktop_text(false).into());
    ui.set_topic(maker.desktop_text(true).into());
    let (host, model) = maker.desktop_endpoint();
    ui.set_host(host.into()); ui.set_model(model.into());
    ui.set_research_status("Collect a topic, then select LEARN SKILL in the checklist. Discovery uses Wikipedia.".into());
    ui.set_skill_note(maker.desktop_skill_preview().into());
    let model = Rc::new(VecModel::from(make_rows(&maker)));
    ui.set_rows(model.clone().into());
    let app = Rc::new(RefCell::new(maker));
    let held = Rc::new(RefCell::new([false;16]));
    let worker: Rc<RefCell<Option<mpsc::Receiver<ResearchResult>>>> = Rc::default();
    let validator: Rc<RefCell<Option<mpsc::Receiver<String>>>> = Rc::default();
    let model_scan: Rc<RefCell<Option<mpsc::Receiver<Result<Vec<String>, String>>>>> = Rc::default();
    let installed_models: Rc<RefCell<Vec<String>>> = Rc::default();

    {
        let held = held.clone();
        ui.on_pad(move |i, down| { if (0..16).contains(&i) { held.borrow_mut()[i as usize] = down; } });
    }
    {
        let app = app.clone(); let held = held.clone(); let weak = ui.as_weak();
        let worker = worker.clone(); let validator = validator.clone();
        ui.on_edit_row(move |row, delta, press| {
            let Some(ui) = weak.upgrade() else { return };
            let mut app = app.borrow_mut();
            if app.desktop_busy() || worker.borrow().is_some() || validator.borrow().is_some() || row < 0 || row as usize >= app.slint_rows().len() { return; }
            // ASK OLLAMA and LEARN SKILL use the visible endpoint, not stale settings.
            if (row == 1 || row == 6) && press {
                if let Err(e) = apply_settings(&mut app, &ui) {
                    ui.set_research_status(format!("Settings: {e}").into()); return;
                }
            }
            if press && matches!(row, 0 | 1 | 2 | 3 | 5) { ui.set_validation_report("Run validation for the current generated instrument.".into()); }
            app.tick(&input(Some(row as usize), delta, press, *held.borrow()));
        });
    }
    {
        let app = app.clone(); let weak = ui.as_weak();
        ui.on_save_settings(move || {
            let Some(ui) = weak.upgrade() else { return };
            let result = apply_settings(&mut app.borrow_mut(), &ui);
            ui.set_research_status(match result { Ok(()) => "Brief and model settings saved.".into(), Err(e) => format!("Settings: {e}").into() });
        });
    }
    {
        let app = app.clone(); let worker = worker.clone(); let weak = ui.as_weak();
        ui.on_research(move || {
            let Some(ui) = weak.upgrade() else { return };
            if worker.borrow().is_some() || app.borrow().desktop_busy() { return; }
            let topic = ui.get_topic().trim().to_string();
            if topic.is_empty() || topic.chars().count() > 120 {
                ui.set_research_status("Enter a topic of 1–120 characters.".into()); return;
            }
            let (tx, rx) = mpsc::channel();
            let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/app_maker_research.py");
            let dest = util::saves_dir().join("app_maker");
            match std::thread::Builder::new().name("app-maker-research".into()).spawn(move || {
                let result = std::process::Command::new("python3").arg(script).arg("--output").arg(dest).arg("--").arg(topic).output()
                    .map_err(|e| e.to_string()).and_then(|o| {
                        if o.status.success() { Ok(String::from_utf8_lossy(&o.stdout).into_owned()) }
                        else { Err(String::from_utf8_lossy(&o.stderr).chars().take(1000).collect()) }
                    });
                let _ = tx.send(result);
            }) {
                Ok(_) => { *worker.borrow_mut() = Some(rx); ui.set_researching(true); ui.set_research_status("Collecting references (network access required)...".into()); }
                Err(e) => ui.set_research_status(format!("Could not start research: {e}").into()),
            }
        });
    }

    {
        let app = app.clone(); let validator = validator.clone(); let weak = ui.as_weak();
        let worker = worker.clone();
        ui.on_validate_patch(move || {
            let Some(ui) = weak.upgrade() else { return };
            if validator.borrow().is_some() || worker.borrow().is_some() || app.borrow().desktop_busy() { return; }
            let Some(patch) = app.borrow().desktop_validation_patch() else {
                ui.set_validation_report("Generate an instrument first.".into()); return;
            };
            let (tx, rx) = mpsc::channel();
            match std::thread::Builder::new().name("app-maker-validation".into()).spawn(move || {
                let _ = tx.send(AppMakerApp::desktop_validate_patch(&patch));
            }) {
                Ok(_) => { *validator.borrow_mut() = Some(rx); ui.set_validating(true); ui.set_validation_report("Rendering offline at 48 kHz...".into()); }
                Err(e) => ui.set_validation_report(format!("Cannot start validator: {e}").into()),
            }
        });
    }
    {
        let scan = model_scan.clone(); let weak = ui.as_weak();
        ui.on_scan_models(move || {
            let Some(ui) = weak.upgrade() else { return };
            if scan.borrow().is_some() { return; }
            let host = ui.get_host().trim().to_string();
            let (tx, rx) = mpsc::channel();
            match std::thread::Builder::new().name("app-maker-models".into()).spawn(move || {
                let _ = tx.send(AppMakerApp::desktop_installed_models(&host));
            }) {
                Ok(_) => { *scan.borrow_mut() = Some(rx); ui.set_scanning_models(true); ui.set_model_status("Connecting to Ollama...".into()); }
                Err(e) => ui.set_model_status(format!("Cannot start scan: {e}").into()),
            }
        });
    }
    {
        let models = installed_models.clone(); let weak = ui.as_weak();
        ui.on_next_model(move || {
            let Some(ui) = weak.upgrade() else { return };
            let models = models.borrow();
            if models.is_empty() { ui.set_model_status("Find installed models first.".into()); return; }
            let current = ui.get_model();
            let next = models.iter().position(|m| m == current.as_str()).map(|i| (i+1)%models.len()).unwrap_or(0);
            ui.set_model(models[next].as_str().into());
            ui.set_model_status(format!("Model {}/{} selected; save to keep it.", next+1, models.len()).into());
        });
    }
    let timer = Timer::default();
    {
        let app = app.clone(); let weak = ui.as_weak(); let held = held.clone(); let worker = worker.clone();
        let mut last_skill = String::new();
        let mut last_status = String::new();
        timer.start(TimerMode::Repeated, Duration::from_millis(33), move || {
            let Some(ui) = weak.upgrade() else { return };
            let result = worker.borrow().as_ref().map(|r| r.try_recv());
            if let Some(result) = result {
                match result {
                    Ok(out) => {
                        *worker.borrow_mut() = None; ui.set_researching(false);
                        ui.set_research_status(match out { Ok(s) => s.into(), Err(e) => format!("Research failed: {e}").into() });
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        *worker.borrow_mut() = None; ui.set_researching(false); ui.set_research_status("Research worker stopped.".into());
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
            let scan_result = model_scan.borrow().as_ref().map(|r| r.try_recv());
            if let Some(result) = scan_result {
                match result {
                    Ok(out) => {
                        *model_scan.borrow_mut() = None; ui.set_scanning_models(false);
                        match out {
                            Ok(models) => {
                                ui.set_model_status(format!("Connected: {} installed model(s).", models.len()).into());
                                *installed_models.borrow_mut() = models;
                            }
                            Err(e) => { installed_models.borrow_mut().clear(); ui.set_model_status(format!("Ollama: {e}").into()); }
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        *model_scan.borrow_mut() = None; ui.set_scanning_models(false); ui.set_model_status("Model scan stopped.".into());
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
            let validation_result = validator.borrow().as_ref().map(|r| r.try_recv());
            if let Some(result) = validation_result {
                match result {
                    Ok(report) => {
                        *validator.borrow_mut() = None; ui.set_validating(false); ui.set_validation_report(report.into());
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        *validator.borrow_mut() = None; ui.set_validating(false); ui.set_validation_report("Validation worker stopped.".into());
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
            let mut app = app.borrow_mut();
            app.tick(&input(None, 0, false, *held.borrow()));
            for (i, row) in make_rows(&app).into_iter().enumerate() {
                if model.row_data(i).is_some_and(|old| old.label != row.label || old.setting != row.setting) { model.set_row_data(i, row); }
            }
            let status = app.hint();
            // The chosen skill and any completed learning/toggle operation change the preview.
            let skill = app.slint_rows().get(7).map(|row| row.1.clone()).unwrap_or_default();
            if last_skill != skill || last_status != status {
                ui.set_skill_note(app.desktop_skill_preview().into());
                last_skill = skill; last_status = status.clone();
            }
            ui.set_status(status.into()); ui.set_summary(app.desktop_summary().into());
            ui.set_busy(app.desktop_busy()); ui.set_level(app.desktop_level());
        });
    }
    ui.run()
}
