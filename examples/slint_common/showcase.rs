//! The ROVE showcase film: a short piece of music played on the real apps, rendered offline.
//!
//! `cargo run --example slint_home_live -- --render-showcase OUTPUT_DIRECTORY` plays a scripted
//! performance on the real app engines (Pulsar drums, Voltage bass, Dexed electric piano, Plaits lead,
//! Anemone bells), mixes them with the real `MixBus`, and draws every video frame with the real
//! Slint console through the software renderer. Nothing is sampled or faked: it is the same code
//! the simulator runs, only clocked by the film instead of by a sound card and a window.
//!
//! Output: `showcase.wav` (the mix) and `showcase-silent.mp4` (the picture), muxed by the caller.
//! Set SHOWCASE_AUDIO_ONLY=1 to skip the picture while tuning the music.
use super::*;
use crate::apps::prism;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use slint::{PhysicalSize, Rgb8Pixel, SharedPixelBuffer};
use std::io::Write;

const SR: f32 = 48_000.0;
const BLOCK: usize = 400; // 120 Hz control rate
const FPS: usize = 60;
const BPM: f64 = 82.0;
const BEAT: f64 = 60.0 / BPM;
const T0: f64 = 8.4; // the downbeat of bar 0

fn build_registry() -> (Registry, Arc<MixerBus>) {
    let mixer = Arc::new(MixerBus::new());
    let registry = Registry::new(registry::standard_context(
        Arc::new(AtomicF32::new(1000.0)),
        Arc::new(audio_devices::AudioDeviceState::new("Film".into())),
        Arc::new(AtomicF32::new(0.1)),
        Arc::new(AtomicF32::new(3.0)),
        Arc::new(ModBus::new()),
        Arc::new(AudioBus::new()),
        Arc::new(AtomicF32::new(1.0)),
        Arc::clone(&mixer),
        Arc::new(prism::PrismCcTargets::new()),
        Arc::new(std::sync::atomic::AtomicBool::new(false)),
        Arc::new(midi_map::MidiMap::new()),
        Arc::new(theme::ThemeColor::new(theme::ACCENT_DEFAULT_HUE, theme::ACCENT_DEFAULT_SAT, theme::ACCENT_DEFAULT_VAL)),
        Arc::new(theme::ThemeColor::new(theme::BG_DEFAULT_HUE, theme::BG_DEFAULT_SAT, theme::BG_DEFAULT_VAL)),
        Arc::new(note_bus::NoteBus::new()),
    ));
    (registry, mixer)
}

#[derive(Clone, Debug)]
enum Ev {
    Splash(bool),
    Home(&'static str),
    Open(&'static str),
    PadOn(&'static str, &'static str),
    PadOff(&'static str, &'static str),
    Toggle(&'static str),
    Master(f32),
    End,
}

struct Film {
    events: Vec<(f64, Ev)>,
}

impl Film {
    fn at(&mut self, t: f64, e: Ev) {
        self.events.push((t, e));
    }
    /// A note by its pad label: `beat` counts from the downbeat of bar 0.
    fn note(&mut self, app: &'static str, label: &'static str, beat: f64, len: f64) {
        let t = T0 + beat * BEAT;
        self.at(t, Ev::PadOn(app, label));
        self.at(t + len * BEAT * 0.94, Ev::PadOff(app, label));
    }
    fn chord(&mut self, app: &'static str, labels: &[&'static str], beat: f64, len: f64) {
        for (i, l) in labels.iter().enumerate() {
            // a hair of strum, like a hand rather than a machine
            self.note(app, l, beat + i as f64 * 0.012, len);
        }
    }
}

/// The piece: C minor, 82 BPM, i - iv - VI - v on a lo-fi shuffle.
fn score() -> Film {
    let mut f = Film { events: Vec::new() };
    let bar = |n: usize| n as f64 * 4.0; // in beats
    // ---- the picture: who is on screen ----
    f.at(0.0, Ev::Splash(true));
    f.at(2.0, Ev::Splash(false));
    f.at(4.0, Ev::Home("Pulsar"));
    f.at(5.6, Ev::Open("Pulsar"));
    let cut = |f: &mut Film, n: usize, app: &'static str| {
        let t = T0 + bar(n) * BEAT;
        f.at(t - 1.55, Ev::Home(app));
        f.at(t - 0.55, Ev::Open(app));
    };
    cut(&mut f, 2, "Voltage");
    cut(&mut f, 6, "Dexed");
    cut(&mut f, 10, "Plaits");
    cut(&mut f, 14, "Anemone");
    cut(&mut f, 18, "Mixer");
    f.at(T0 + bar(22) * BEAT - 1.2, Ev::Open("Pulsar"));
    f.at(T0 + bar(25) * BEAT + 0.4, Ev::Splash(false));
    // ---- drums: Pulsar's own Lo-Fi pattern from bar 0 ----
    f.at(T0, Ev::Toggle("Pulsar"));
    // ---- bass and chords ----
    let chords: [&[&'static str]; 4] = [
        &["C3", "D#3", "G3", "A#3", "D4"], // Cm9
        &["F3", "G#3", "C4", "D#4"],       // Fm7
        &["G#3", "A#3", "C4", "D#4"],      // Ab add9
        &["G3", "A#3", "D4"],              // Gm
    ];
    // Voltage's "After Hours Sub" plays an octave and more below the other keyboards: its pads run C2 to D#3
    let roots = ["C2", "F2", "G#2", "G2"];
    let leaps = ["G2", "C3", "D#3", "D3"];
    for cycle in 0..6 {
        for (i, notes) in chords.iter().enumerate() {
            let b = bar(2 + cycle * 4 + i);
            let r = roots[i];
            f.note("Voltage", r, b, 1.3);
            f.note("Voltage", r, b + 1.5, 0.45);
            f.note("Voltage", r, b + 2.5, 0.7);
            f.note("Voltage", leaps[i], b + 3.5, 0.4);
            if cycle >= 1 {
                // a lazy comp: on 1, the and of 2, and 4
                f.chord("Dexed", notes, b, 1.35);
                f.chord("Dexed", notes, b + 1.5, 0.45);
                f.chord("Dexed", notes, b + 3.0, 0.7);
            }
        }
    }
    // ---- the tune (Plaits, scale-locked) ----
    let phrase1: [&[(&'static str, f64, f64)]; 4] = [
        &[("G4", 0.0, 1.0), ("A#4", 1.0, 0.5), ("C5", 1.5, 1.5), ("A#4", 3.5, 0.5)],
        &[("C5", 0.0, 1.0), ("D#5", 1.0, 0.5), ("C5", 1.5, 0.5), ("A#4", 2.0, 2.0)],
        &[("D#5", 0.0, 1.5), ("G5", 1.5, 0.5), ("F5", 2.0, 1.0), ("D#5", 3.0, 1.0)],
        &[("F5", 0.0, 1.0), ("G5", 1.0, 1.0), ("F5", 2.0, 0.5), ("C5", 3.0, 1.0)],
    ];
    let phrase2: [&[(&'static str, f64, f64)]; 4] = [
        &[("G5", 0.0, 1.0), ("A#5", 1.0, 0.5), ("G5", 1.5, 0.5), ("F5", 2.0, 1.0), ("D#5", 3.0, 1.0)],
        &[("C5", 0.0, 0.5), ("D#5", 0.5, 0.5), ("F5", 1.0, 1.5), ("G5", 2.5, 0.5), ("F5", 3.0, 1.0)],
        &[("G5", 0.0, 1.0), ("D#5", 1.0, 1.0), ("F5", 2.0, 0.5), ("D#5", 2.5, 0.5), ("C5", 3.0, 1.0)],
        &[("A#4", 0.0, 1.0), ("C5", 1.0, 1.0), ("F5", 2.0, 1.0), ("G5", 3.0, 1.5)],
    ];
    for (cycle, second) in [(2usize, false), (3, true), (4, false), (5, true)] {
        for i in 0..4 {
            let b = bar(2 + cycle * 4 + i);
            for (n, s, l) in if second { phrase2[i] } else { phrase1[i] } {
                f.note("Plaits", n, b + s, *l);
            }
        }
    }
    // ---- bells: Anemone's own generative orbits from cycle 3 ----
    f.at(T0 + bar(2 + 3 * 4) * BEAT, Ev::Toggle("Anemone"));
    // ---- the end: a long breath out ----
    let fade_from = T0 + bar(24) * BEAT;
    for k in 0..40 {
        let x = k as f32 / 39.0;
        f.at(fade_from + k as f64 * 0.12, Ev::Master((1.0 - x).max(0.0).powf(1.6)));
    }
    f.at(T0 + bar(26) * BEAT + 1.0, Ev::End);
    f.events.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    f
}

struct Player {
    name: &'static str,
    app: Box<dyn App>,
    held: [bool; 16],
}

fn pad_of(app: &dyn App, label: &str) -> Option<usize> {
    app.play_column()?.pad_labels.iter().position(|l| l == label)
}

fn step(app: &mut Box<dyn App>, row: usize, steps: usize) {
    let sel = app.slint_selected() as i32;
    app.tick(&Input { navigation_steps: row as i32 - sel, ..Default::default() });
    for _ in 0..steps {
        app.tick(&Input { knob2: 1, ..Default::default() });
        app.tick(&Input::default());
    }
}

fn row_of(app: &dyn App, name: &str) -> usize {
    app.slint_rows().iter().position(|r| r.0.trim() == name).unwrap_or_else(|| panic!("no row {name}"))
}

/// Sets up each instrument the way a player would: a sound, then back to the play view.
fn dress(name: &'static str, app: &mut Box<dyn App>) {
    app.on_enter();
    app.tick(&Input { shoulder_press: [false, true], ..Default::default() }); // R1: menu
    match name {
        "Pulsar" => {
            step(app, row_of(app.as_ref(), "Genre"), 13); // Lo-Fi
            // the genre only picks the kit and tempo once GENERATE has run on it
            let g = app.slint_rows().iter().position(|r| r.0.trim().contains("GENERATE")).unwrap();
            app.tick(&Input { navigation_steps: g as i32 - app.slint_selected() as i32, ..Default::default() });
            app.tick(&Input { knob2_press: true, ..Default::default() });
            println!("Pulsar: {:?}", app.slint_rows().iter().filter(|r| r.0.contains("Groove") || r.0.contains("Genre")).collect::<Vec<_>>());
        }
        "Voltage" => step(app, row_of(app.as_ref(), "Preset"), 17), // After Hours Sub
        "Dexed" => step(app, row_of(app.as_ref(), "Voice"), 2), // Dream EP
        "Plaits" => {
            app.tick(&Input { knob1_press: true, ..Default::default() }); // open the Engine group
            let at = app.slint_rows().iter().position(|r| r.0 == "Engine").unwrap();
            step(app, at, 11); // Virtual Analog -> String
            println!("Plaits engine: {}", app.slint_rows()[at].1);
            app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
            edit_play_dial(app.as_mut(), 3, 10); // Decay: let the plucks ring
            edit_play_dial(app.as_mut(), 1, -2); // Brightness: a little warmer
            app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        }
        "Anemone" => {
            app.tick(&Input { navigation_steps: 1, ..Default::default() });
            app.tick(&Input { knob1_press: true, ..Default::default() });
            let r = row_of(app.as_ref(), "Main scale");
            step(app, r, 1); // Major -> Minor pentatonic
            println!("Anemone scale: {}", app.slint_rows()[r].1);
            // park the cursor on the first row, so the play view shows the orbits and not the scale picker
            app.tick(&Input { navigation_steps: -(app.slint_selected() as i32), ..Default::default() });
        }
        _ => {}
    }
    app.tick(&Input { shoulder_press: [false, true], ..Default::default() }); // R1: back to play
    println!("{name}: dials {:?}", app.play_column().map(|c| c.dials.iter().map(|d| format!("{}={}", d.label, d.value)).collect::<Vec<_>>()));
}

fn show_app(ui: &LiveHomeScreen, name: &str, app: &mut Box<dyn App>, held: [bool; 16]) {
    ui.set_splash_active(false);
    ui.set_on_home(false);
    let (rows, selected, above, below) = app.slint_windowed_rows(VISIBLE_ROWS);
    ui.set_row_names(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.0.clone().into()).collect::<Vec<slint::SharedString>>())).into());
    ui.set_row_values(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.1.clone().into()).collect::<Vec<slint::SharedString>>())).into());
    ui.set_row_is_group(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.2).collect::<Vec<bool>>())).into());
    ui.set_selected_row(selected as i32);
    ui.set_more_above(above);
    ui.set_more_below(below);
    ui.set_active_app_name(name.into());
    ui.set_grid_mode_label(app.grid_mode_label().unwrap_or("").into());
    ui.set_transport_action(app.transport_action().unwrap_or("").into());
    ui.set_hint_text(app.hint().into());
    ui.set_pad_lock_available(app.supports_pad_lock());
    let levels = app.slint_levels(VISIBLE_ROWS);
    ui.set_row_levels(Rc::new(slint::VecModel::from(levels.into_iter().map(|l| l.unwrap_or(-1.0)).collect::<Vec<_>>())).into());
    ui.set_transport_label(match app.running() { Some(true) => "RUNNING", Some(false) => "STOPPED", None => "" }.into());
    let (bg, ink, accent, _) = app_palette(name).unwrap_or((slint::Color::from_rgb_u8(20, 25, 31), slint::Color::from_rgb_u8(231, 237, 244), slint::Color::from_rgb_u8(165, 188, 233), slint::Color::from_rgb_u8(137, 148, 170)));
    ui.set_live_bg(bg);
    ui.set_live_ink(ink);
    ui.set_live_accent(accent);
    apply_scale_visual(ui, app.slint_scale_info());
    apply_play_column(ui, app.play_column());
    apply_instrument_visual(ui, app.slint_extra());
    let pads = pad_lights::compose(app.grid_led_overlay(), held);
    let colors: Vec<slint::Color> = pads.iter().map(|&c| { let (r, g, b) = pad_lights::rgb(c); slint::Color::from_rgb_u8(r, g, b) }).collect();
    ui.set_live_pad_colors(Rc::new(slint::VecModel::from(colors)).into());
}

fn write_wav(path: &str, samples: &[f32]) {
    let spec = hound::WavSpec { channels: 2, sample_rate: SR as u32, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for s in samples {
        w.write_sample(*s).unwrap();
    }
    w.finalize().unwrap();
}

pub fn render(directory: &str) {
    struct FilmPlatform(Rc<MinimalSoftwareWindow>, Rc<std::cell::Cell<std::time::Duration>>);
    impl Platform for FilmPlatform {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
            Ok(self.0.clone())
        }
        fn duration_since_start(&self) -> std::time::Duration {
            self.1.get()
        }
    }
    let audio_only = std::env::var("SHOWCASE_AUDIO_ONLY").is_ok();
    std::fs::create_dir_all(directory).unwrap();
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let clock = Rc::new(std::cell::Cell::new(std::time::Duration::ZERO));
    slint::platform::set_platform(Box::new(FilmPlatform(window.clone(), clock.clone()))).unwrap();
    window.set_size(PhysicalSize::new(1460, 656));
    let ui = LiveHomeScreen::new().unwrap();
    ui.set_preview_render(false);
    ui.set_audio_connected(true);
    ui.show().unwrap();

    let (registry, mixer) = build_registry();
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let all_names: Vec<String> = manifests.iter().map(|m| m.name.clone()).collect();
    launcher::install_catalog(manifests.iter().map(|m| (m.name.clone(), m.category.clone(), m.description.clone())));

    let master = Arc::new(AtomicF32::new(1.0));
    let bus = audio::MixBus::new(Arc::clone(&master));
    let mut players: Vec<Player> = Vec::new();
    for name in ["Pulsar", "Voltage", "Dexed", "Plaits", "Anemone", "Mixer"] {
        let m = manifests.iter().find(|m| m.name == name).unwrap();
        let mut app = registry.build(std::slice::from_ref(m)).pop().unwrap().1;
        dress(name, &mut app);
        if let Some(p) = app.audio_processor() {
            bus.add(p);
        }
        players.push(Player { name, app, held: [false; 16] });
    }
    println!("mixer channels: {:?}", mixer.names());
    // Balance: the band, not a sound check. (Levels are the Mixer app's own faders.)
    for (name, level) in [("Pulsar", 0.42), ("Voltage", 0.28), ("Dexed", 1.0), ("Plaits", 1.9), ("Anemone", 2.4)] {
        if let Some(i) = mixer.names().iter().position(|n| n == name) {
            if let Some(l) = mixer.level(i) {
                let solo = std::env::var("SHOWCASE_SOLO").ok();
                l.set(if solo.as_deref().is_some_and(|s| s != name) { 0.0 } else { level });
            }
        }
    }

    let film = score();
    let total_secs = film.events.last().map(|e| e.0).unwrap_or(0.0) + 1.0;
    let total_blocks = (total_secs * SR as f64 / BLOCK as f64).ceil() as usize;
    let blocks_per_frame = (SR as usize / BLOCK) / FPS;
    println!("film: {:.1} s, {} blocks", total_secs, total_blocks);

    let mut ffmpeg = if audio_only {
        None
    } else {
        let out = format!("{directory}/showcase-silent.mp4");
        Some(
            std::process::Command::new("ffmpeg")
                .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", "1460x656", "-r", &FPS.to_string(), "-i", "-"])
                .args(["-c:v", "libx264", "-preset", "slow", "-crf", "15", "-pix_fmt", "yuv420p", &out])
                .stdin(std::process::Stdio::piped())
                .spawn()
                .expect("ffmpeg"),
        )
    };
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(1460, 656);

    enum View {
        Splash(bool),
        Home(&'static str),
        App(&'static str),
    }
    let mut view = View::Splash(true);
    let mut next = 0usize;
    let mut wav: Vec<f32> = Vec::with_capacity(total_blocks * BLOCK * 2);
    let mut buf = vec![0.0f32; BLOCK * 2];
    let mut ended = false;
    for b in 0..total_blocks {
        let t = (b * BLOCK) as f64 / SR as f64;
        while next < film.events.len() && film.events[next].0 <= t {
            match &film.events[next].1 {
                Ev::Splash(szyk) => view = View::Splash(*szyk),
                Ev::Home(n) => view = View::Home(n),
                Ev::Open(n) => view = View::App(n),
                Ev::Toggle(n) => {
                    if let Some(p) = players.iter_mut().find(|p| p.name == *n) {
                        p.app.toggle_running();
                    }
                }
                Ev::PadOn(n, l) | Ev::PadOff(n, l) => {
                    let on = matches!(film.events[next].1, Ev::PadOn(..));
                    if let Some(p) = players.iter_mut().find(|p| p.name == *n) {
                        match pad_of(p.app.as_ref(), l) {
                            Some(i) => p.held[i] = on,
                            None => println!("!! {n} has no pad {l}"),
                        }
                    }
                }
                Ev::Master(v) => master.set(*v),
                Ev::End => ended = true,
            }
            next += 1;
        }
        if ended {
            break;
        }
        for p in players.iter_mut() {
            let input = Input { grid: p.held, ..Default::default() };
            p.app.tick(&input);
        }
        buf.fill(0.0);
        bus.process(&mut buf, 2, SR);
        wav.extend_from_slice(&buf);

        if !audio_only && b % blocks_per_frame == 0 {
            clock.set(std::time::Duration::from_secs_f64(t));
            match &view {
                View::Splash(szyk) => {
                    ui.set_live_bg(slint::Color::from_rgb_u8(6, 8, 8));
                    let off: Vec<slint::Color> = (0..16).map(|_| slint::Color::from_rgb_u8(35, 35, 35)).collect();
                    ui.set_live_pad_colors(Rc::new(slint::VecModel::from(off)).into());
                    ui.set_splash_active(true);
                    ui.set_splash_is_szyk(*szyk);
                    ui.set_splash_image(logo_to_slint_image(if *szyk { &startup_logo::SZYK } else { &startup_logo::ROVE }));
                }
                View::Home(sel) => {
                    ui.set_splash_active(false);
                    ui.set_on_home(true);
                    ui.set_transport_action("".into());
                    ui.set_hint_text(crate::app::hints::HOME.into());
                    ui.set_live_bg(slint::Color::from_rgb_u8(18, 27, 27));
                    ui.set_live_ink(slint::Color::from_rgb_u8(241, 240, 230));
                    ui.set_live_accent(slint::Color::from_rgb_u8(183, 214, 197));
                    let idx = all_names.iter().position(|n| n == sel).unwrap_or(0);
                    let start = idx.saturating_sub(2).min(all_names.len().saturating_sub(6));
                    let visible: Vec<usize> = (start..(start + 6).min(all_names.len())).collect();
                    ui.set_home_names(Rc::new(slint::VecModel::from(visible.iter().map(|i| slint::SharedString::from(all_names[*i].as_str())).collect::<Vec<_>>())).into());
                    ui.set_home_ids(Rc::new(slint::VecModel::from(visible.iter().map(|i| *i as i32).collect::<Vec<_>>())).into());
                    ui.set_home_running(Rc::new(slint::VecModel::from(visible.iter().map(|i| players.iter().any(|p| p.name == all_names[*i] && p.app.running() == Some(true))).collect::<Vec<_>>())).into());
                    ui.set_home_category(0);
                    ui.set_home_count(all_names.len() as i32);
                    ui.set_home_total(all_names.len() as i32);
                    ui.set_home_title(sel.to_string().into());
                    ui.set_home_description(launcher::description(sel).into());
                    ui.set_home_family(launcher::CATEGORIES[launcher::category(sel)].into());
                    ui.set_home_selected((idx - start) as i32);
                    ui.set_home_more_above(start > 0);
                    ui.set_home_more_below(start + 6 < all_names.len());
                    ui.set_pad_lock_available(false);
                    let pads: Vec<slint::Color> = (0..16).map(|_| slint::Color::from_rgb_u8(35, 35, 35)).collect();
                    ui.set_live_pad_colors(Rc::new(slint::VecModel::from(pads)).into());
                }
                View::App(n) => {
                    let p = players.iter_mut().find(|p| p.name == *n).unwrap();
                    show_app(&ui, n, &mut p.app, p.held);
                }
            }
            slint::platform::update_timers_and_animations();
            window.request_redraw();
            window.draw_if_needed(|renderer| {
                renderer.render(pixels.make_mut_slice(), 1460);
            });
            if let Some(child) = ffmpeg.as_mut() {
                child.stdin.as_mut().unwrap().write_all(pixels.as_bytes()).unwrap();
            }
        }
        if b % 2000 == 0 {
            println!("  {:.0}%  t={:.1}s", 100.0 * b as f32 / total_blocks as f32, t);
        }
    }
    if let Some(mut child) = ffmpeg {
        drop(child.stdin.take());
        child.wait().unwrap();
    }
    write_wav(&format!("{directory}/showcase.wav"), &wav);
    println!("wrote {directory}/showcase.wav ({:.1} s)", wav.len() as f32 / 2.0 / SR);
}

/// One still per app: each plays for a couple of seconds so waveforms, orbits and step grids are live, then its
/// console and its bare 800x480 screen are saved. `names` empty = the whole shortlist.
pub fn stills(directory: &str) {
    struct StillPlatform(Rc<MinimalSoftwareWindow>, Rc<std::cell::Cell<std::time::Duration>>);
    impl Platform for StillPlatform {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
            Ok(self.0.clone())
        }
        fn duration_since_start(&self) -> std::time::Duration {
            self.1.get()
        }
    }
    std::fs::create_dir_all(directory).unwrap();
    // Sorter and Chop scan a media folder: give them only the ROVE sample pack, so the pictures never show anyone
    // else's file names.
    let sandbox = std::path::Path::new(directory).join("sandbox-media");
    let pack = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("samples/Samples/ROVE Pack");
    std::fs::create_dir_all(&sandbox).unwrap();
    let _ = std::process::Command::new("cp").arg("-R").arg(&pack).arg(&sandbox).status();
    std::env::set_var("PORTAMAX_MEDIA_DIR", &sandbox);
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let clock = Rc::new(std::cell::Cell::new(std::time::Duration::ZERO));
    slint::platform::set_platform(Box::new(StillPlatform(window.clone(), clock.clone()))).unwrap();
    window.set_size(PhysicalSize::new(1460, 656));
    let ui = LiveHomeScreen::new().unwrap();
    ui.set_preview_render(false);
    ui.set_audio_connected(true);
    ui.show().unwrap();
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    launcher::install_catalog(manifests.iter().map(|m| (m.name.clone(), m.category.clone(), m.description.clone())));
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(1460, 656);
    let save = |window: &MinimalSoftwareWindow, pixels: &mut SharedPixelBuffer<Rgb8Pixel>, slug: &str| {
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|renderer| {
            renderer.render(pixels.make_mut_slice(), 1460);
        });
        let write = |path: String, w: u32, h: u32, data: &[u8]| {
            let mut enc = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), w, h);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(data).unwrap();
        };
        write(format!("{directory}/{slug}-console.png"), 1460, 656, pixels.as_bytes());
        let mut screen = Vec::with_capacity(800 * 480 * 3);
        for y in 92..572 {
            let start = (y * 1460 + 208) * 3;
            screen.extend_from_slice(&pixels.as_bytes()[start..start + 800 * 3]);
        }
        write(format!("{directory}/{slug}.png"), 800, 480, &screen);
    };
    let mut stills_time = 0.0f64; // the Slint clock only ever moves forward
    let only = std::env::var("SHOWCASE_APPS").ok();
    let list: Vec<&str> = match &only {
        Some(s) => s.split(',').collect(),
        None => vec![
            "Plaits", "Pulsar", "Voltage", "Dexed", "Anemone", "Chop", "Sorter", "Clouds", "Beads", "Umbra", "Nebula", "Constellation", "Dream",
            "Orbit", "Vector Filter", "Vistas", "Turing Machine", "Scope", "Norns", "O&C", "Teletype", "Timbre Map", "Wisp", "Chordsmith",
        ],
    };
    for name in list {
        let Some(m) = manifests.iter().find(|m| m.name == name) else { println!("skip {name}"); continue };
        let (registry, _mixer) = build_registry();
        let mut app = registry.build(std::slice::from_ref(m)).pop().unwrap().1;
        let n: &'static str = Box::leak(name.to_string().into_boxed_str());
        app.on_enter();
        let mut dsp = app.audio_processor();
        if matches!(name, "Plaits" | "Dexed" | "Voltage" | "Anemone" | "Orbit" | "Constellation" | "Dream" | "Nebula" | "Vistas" | "Pulsar" | "Turing Machine") {
            dress_play(n, &mut app);
        }
        let mut held = [false; 16];
        let mut buf = vec![0.0f32; BLOCK * 2];
        // firmware and the sound-sorting model boot on their own threads, in real time
        let slow = matches!(name, "O&C" | "Sorter" | "Chop" | "Teletype");
        let secs = if name == "O&C" || name == "Sorter" { 9.0 } else if slow { 3.0 } else { 2.75 };
        if name == "Chop" {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            chop_kit(&mut app);
        }
        let blocks = (SR as usize * secs as usize / BLOCK / 60) * 60 + 30; // ends mid-note, pads still down
        for blk in 0..blocks {
            // a little hand on the pads: a slow walk of three at a time
            let step = blk / 60;
            held = [false; 16];
            if !matches!(name, "Mixer" | "Norns" | "Scope" | "Radio" | "Settings" | "Chop") {
                for k in 0..3 {
                    held[(step * 5 + k * 3) % 16] = blk % 60 < 38;
                }
            }
            app.tick(&Input { grid: held, ..Default::default() });
            if let Some(d) = dsp.as_mut() {
                buf.fill(0.0);
                d.process(&mut buf, 2, SR);
            }
            if slow {
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
            if blk % 2 == 0 {
                stills_time += 2.0 * BLOCK as f64 / SR as f64;
                clock.set(std::time::Duration::from_secs_f64(stills_time));
            }
        }
        show_app(&ui, name, &mut app, held);
        ui.set_splash_active(false);
        let slug = name.to_lowercase().replace(' ', "-").replace('&', "and");
        save(&window, &mut pixels, &slug);
        println!("still {name}");
        app.on_exit();
    }
    // home and boot
    let names: Vec<String> = manifests.iter().map(|m| m.name.clone()).collect();
    ui.set_on_home(true);
    ui.set_hint_text(crate::app::hints::HOME.into());
    ui.set_live_bg(slint::Color::from_rgb_u8(18, 27, 27));
    ui.set_live_ink(slint::Color::from_rgb_u8(241, 240, 230));
    ui.set_live_accent(slint::Color::from_rgb_u8(183, 214, 197));
    let pick = names.iter().position(|n| n == "Plaits").unwrap_or(0);
    let first = pick.saturating_sub(2);
    let visible: Vec<usize> = (first..first + 6).collect();
    ui.set_home_names(Rc::new(slint::VecModel::from(visible.iter().map(|i| slint::SharedString::from(names[*i].as_str())).collect::<Vec<_>>())).into());
    ui.set_home_ids(Rc::new(slint::VecModel::from(visible.iter().map(|i| *i as i32).collect::<Vec<_>>())).into());
    ui.set_home_running(Rc::new(slint::VecModel::from(vec![false; 6])).into());
    ui.set_home_count(names.len() as i32);
    ui.set_home_total(names.len() as i32);
    ui.set_home_title(names[pick].clone().into());
    ui.set_home_description(launcher::description(&names[pick]).into());
    ui.set_home_family(launcher::CATEGORIES[launcher::category(&names[pick])].into());
    ui.set_home_selected((pick - first) as i32);
    ui.set_home_more_above(true);
    ui.set_home_more_below(true);
    save(&window, &mut pixels, "home");
    ui.set_on_home(false);
    ui.set_splash_active(true);
    ui.set_splash_is_szyk(true);
    ui.set_splash_image(logo_to_slint_image(&startup_logo::SZYK));
    save(&window, &mut pixels, "boot-szyk");
    ui.set_splash_is_szyk(false);
    ui.set_splash_image(logo_to_slint_image(&startup_logo::ROVE));
    save(&window, &mut pixels, "boot-rove");
}

/// The sounds the film uses, for the stills too.
fn dress_play(name: &'static str, app: &mut Box<dyn App>) {
    dress(name, app);
    if matches!(name, "Pulsar" | "Anemone" | "Orbit" | "Constellation" | "Dream" | "Nebula" | "Vistas" | "Turing Machine") {
        app.toggle_running();
    }
}

/// Chop opens with the ROVE pack's hip-hop kit on its pads, loaded the way a player would: pick a pad, pick a
/// sample in the library, Load.
fn chop_kit(app: &mut Box<dyn App>) {
    let kit = [
        "Kick Boom", "Kick Dusty", "Snare Boom Bap", "Snare Dusty", "Hat Closed Crisp", "Hat Open Long", "Clap Classic", "Rim Click", "Tom Mid",
        "Cymbal Crash", "Shaker Short", "Conga Low", "808 Bass F1", "Rhodes Stab Cm7", "Vibes C4", "Brass Stab Bb",
    ];
    app.tick(&Input::default());
    for (p, name) in kit.iter().enumerate() {
        let app::SlintExtra::Chop(c) = app.slint_extra() else { return };
        let Some(row) = c.library_files.iter().position(|f| f.ends_with(&format!("/{name}.wav"))) else { println!("chop: no {name}"); continue };
        let id = c.library_ids.get(row).copied().unwrap_or(row as i32);
        let mut down = Input::default();
        down.grid[p] = true;
        app.tick(&down);
        app.tick(&Input::default());
        app.slint_pointer_pick(2049.0, id as f32); // choose the sample
        app.slint_pointer_pick(2044.0, 0.0); // Load to pad
        app.tick(&Input::default());
    }
    app.slint_pointer_pick(2000.0, 0.0); // the Play tab
    app.tick(&Input::default());
}
