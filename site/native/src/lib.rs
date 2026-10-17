#![allow(dead_code)]
pub mod app;
pub mod arpeggiator;
pub mod audio;
pub mod audio_bus;
pub mod clock;
pub mod clouds_ffi;
pub mod display;
pub mod led_output;
pub mod mixer_bus;
pub mod modbus;
pub mod note_bus;
pub mod paramlist;
pub mod plaits_ffi;
pub mod spleen_fonts;
pub mod util;
pub mod apps {
    pub mod ai_input;
    pub mod beads;
    pub mod bebot;
    pub mod black_hole;
    pub mod bloom;
    pub mod chop;
    pub mod chordsmith;
    pub mod clouds;
    pub mod collection;
    pub mod dexed;
    pub mod grid_kit;
    pub mod hum;
    pub mod kids_kit;
    pub mod kria;
    pub mod mi_kit;
    pub mod nebula;
    pub mod neural;
    pub mod norns_engine;
    pub mod oc;
    pub mod plaits;
    pub mod plaits_layout;
    pub mod plaits_play;
    pub mod pulsar;
    pub mod sorter;
    pub mod teletype;
    pub mod teletype_grid;
    pub mod timbre_map;
    pub mod turing_machine;
    pub mod vector_filter;
    pub mod vistas;
    pub mod voltage;
    pub mod voltage_fx;
}
use app::{App, Input};
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
pub mod platform {
    use std::{
        cell::RefCell,
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
    };
    type Task = (Arc<AtomicBool>, Box<dyn FnMut() -> bool>);
    thread_local! {static JOBS:RefCell<Vec<Task>>=RefCell::new(Vec::new());}
    pub struct Job(Arc<AtomicBool>);
    impl Drop for Job {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }
    impl Job {
        pub fn join(self) -> Result<(), ()> {
            Ok(())
        }
    }
    pub fn repeat(f: impl FnMut() -> bool + 'static) -> Job {
        let stop = Arc::new(AtomicBool::new(false));
        JOBS.with(|j| j.borrow_mut().push((stop.clone(), Box::new(f))));
        Job(stop)
    }
    pub fn poll() {
        JOBS.with(|j| {
            j.borrow_mut()
                .retain_mut(|(s, f)| !s.load(Ordering::Relaxed) && f())
        });
    }
    pub fn spawn<F: FnOnce() -> T, T>(f: F) {
        f();
    }
}
const IDS: &[(&str, &str)] = &[
    ("chop", "Chop"),
    ("turing_machine", "Turing Machine"),
    ("voltage", "Voltage"),
    ("bebot", "Wisp"),
    ("vector_filter", "Vector Filter"),
    ("orbit", "Orbit"),
    ("constellation", "Constellation"),
    ("dream", "Dream"),
    ("scope", "Scope"),
    ("radio", "Radio"),
    ("plaits", "Plaits"),
    ("bloom", "Anemone"),
    ("nebula", "Nebula"),
    ("beads", "Beads"),
    ("clouds", "Clouds"),
    ("chordsmith", "Chordsmith"),
    ("vistas", "Vistas"),
    ("black-hole", "Umbra"),
    ("dexed", "Dexed"),
    ("pulsar", "Pulsar"),
    ("sorter", "Sorter"),
    ("timbre-map", "Timbre Map"),
    ("teletype", "Teletype"),
    ("norns", "Norns"),
    ("oc", "O&C"),
];
struct Slot {
    app: Box<dyn App>,
    dsp: Option<Box<dyn audio::AudioProcessor>>,
    input: Input,
    audio: Vec<f32>,
    notes: note_bus::NoteView,
    tail: usize,
}
struct Host {
    norns_queue: Arc<apps::norns_engine::Queue>,
    message: Vec<u8>,
    slots: Vec<Option<Slot>>,
    selected: usize,
    ctx: app::AppContext,
    fb: display::FrameBuffer,
    state: Vec<u8>,
    bus: Arc<audio_bus::AudioBus>,
    notes: Arc<note_bus::NoteBus>,
    source: Arc<Mutex<Vec<f32>>>,
    input: Vec<f32>,
    clock: Arc<clock::Clock>,
    frame: Vec<u8>,
    drawn: usize,
}
thread_local! { static HOST:RefCell<Option<Host>>=const {RefCell::new(None)}; }
fn with<T>(f: impl FnOnce(&mut Host) -> T) -> T {
    HOST.with(|h| f(h.borrow_mut().as_mut().expect("rove_init")))
}
impl Host {
    fn ensure(&mut self, n: usize) {
        if n >= IDS.len() || self.slots[n].is_some() {
            return;
        }
        let id = IDS[n].0;
        let mut app: Box<dyn App> = match id {
            "chop" => Box::new(apps::chop::Chop::new(
                apps::kids_kit::Sound::new("Chop", &self.ctx.get(), &self.ctx.get(), &self.bus),
                self.bus.clone(),
                Some(self.notes.clone()),
                Some("/rove/saves/chop".into()),
                "/rove/media".into(),
            )),
            "turing_machine" => apps::turing_machine::create(&self.ctx, id),
            "voltage" => apps::voltage::create(&self.ctx, id),
            "bebot" => apps::bebot::create(&self.ctx, id),
            "vector_filter" => apps::vector_filter::create(&self.ctx, id),
            "plaits" => apps::plaits::create(&self.ctx, id),
            "bloom" => apps::bloom::create(&self.ctx, id),
            "nebula" => apps::nebula::create(&self.ctx, id),
            "beads" => apps::beads::create(&self.ctx, id),
            "clouds" => apps::clouds::create(&self.ctx, id),
            "chordsmith" => apps::chordsmith::create(&self.ctx, id),
            "vistas" => apps::vistas::create(&self.ctx, id),
            "black-hole" => apps::black_hole::create(&self.ctx, id),
            "dexed" => apps::dexed::create(&self.ctx, id),
            "pulsar" => apps::pulsar::create(&self.ctx, id),
            "sorter" => apps::sorter::create(&self.ctx, id),
            "timbre-map" => apps::timbre_map::create(&self.ctx, id),
            "teletype" => apps::teletype::create(&self.ctx, id),
            "oc" => apps::oc::create(&self.ctx, id),
            "norns" => Box::new(NativeNorns {
                queue: self.norns_queue.clone(),
                ctx: self.ctx.clone(),
            }),
            _ => apps::collection::create(&self.ctx, id),
        };
        let dsp = app.audio_processor();
        self.slots[n] = Some(Slot {
            app,
            dsp,
            input: Input::default(),
            audio: vec![0.; 256],
            notes: note_bus::NoteView::default(),
            tail: 0,
        });
    }
    fn tick(&mut self) {
        for n in 0..IDS.len() {
            if self.notes.settings_wanted(&IDS[n].0.replace('-',"_")) || self.notes.requested(&IDS[n].0.replace('-', "_"))
                || self.bus.requested(&IDS[n].0.replace('-', "_"))
                || self
                    .ctx
                    .get::<modbus::ModBus>()
                    .requested(&IDS[n].0.replace('-', "_"))
            {
                self.ensure(n);
            }
            if let Some(s) = self.slots[n].as_mut() {
                if let Some(idx) = self.notes.instrument_index(IDS[n].1) {
                    if let Some(inbox) = self.notes.inbox(idx) {
                        inbox.poll(&mut s.notes);
                        s.input.midi_keys = app::MidiKeys(s.notes.keys);
                    }
                    self.notes
                        .publish_settings(idx, s.app.instrument_settings());
                    for (index, delta) in self.notes.take_setting_edits(idx) {
                        s.app.adjust_setting(index, delta);
                    }
                }
                s.app.tick(&s.input);
                s.app.background_tick();
            }
        }
    }
}
#[no_mangle]
pub extern "C" fn rove_init() {
    HOST.with(|slot| {
        let bus = Arc::new(audio_bus::AudioBus::new());
        let source = bus.register("Browser input");
        let notes = Arc::new(note_bus::NoteBus::new());
        let mods = Arc::new(modbus::ModBus::new());
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../manifests.json")).unwrap();
        for m in manifest.as_array().unwrap() {
            let id = m["id"].as_str().unwrap();
            for name in m["audio"].as_array().unwrap() {
                bus.declare(id, name.as_str().unwrap());
            }
            for name in m["mods"].as_array().unwrap() {
                mods.declare(id, name.as_str().unwrap());
            }
            for name in m["notes"].as_array().unwrap() {
                notes.declare_source(id, name.as_str().unwrap());
            }
            if m["notesIn"] == true {
                notes.declare_instrument(id, m["name"].as_str().unwrap());
            }
        }
        let mixer = Arc::new(mixer_bus::MixerBus::new());
        let clock = clock::Clock::shared();
        let mut ctx = app::AppContext::new();
        ctx.provide(bus.clone())
            .provide(notes.clone())
            .provide(mods)
            .provide(mixer)
            .provide_named("sensitivity", Arc::new(util::AtomicF32::new(1.)))
            .provide_named("nav_speed", Arc::new(util::AtomicF32::new(1.)));
        *slot.borrow_mut() = Some(Host {
            norns_queue: Arc::new(apps::norns_engine::Queue::default()),
            message: vec![0; 65536],
            slots: (0..IDS.len()).map(|_| None).collect(),
            selected: 0,
            ctx,
            fb: display::FrameBuffer::new(),
            state: Vec::new(),
            bus,
            notes,
            source,
            input: vec![0.; 128],
            clock,
            frame: vec![0; 640 * 360 * 4],
            drawn: usize::MAX,
        });
    });
}
#[no_mangle]
pub extern "C" fn rove_open(n: usize) {
    with(|h| {
        if n < IDS.len() {
            h.ensure(n);
            h.selected = n;
            h.slots[n].as_mut().unwrap().app.on_enter();
        }
    })
}
#[no_mangle]
pub extern "C" fn rove_pad(p: usize, on: u32) {
    with(|h| {
        if let Some(s) = h.slots[h.selected].as_mut() {
            if p < 16 {
                s.input.grid[p] = on != 0;
                s.input.pad_pressure[p] = if on != 0 { 0.8 } else { 0. };
                s.app.tick(&s.input);
            }
        }
    })
}
#[no_mangle]
pub extern "C" fn rove_control(kind: u32, value: i32) {
    with(|h| {
        if let Some(s) = h.slots[h.selected].as_mut() {
            let mut i = s.input;
            match kind {
                0 => i.knob1 = value,
                1 => i.knob2 = value,
                2 => i.knob1_press = true,
                3 => i.knob2_press = true,
                4 => i.top[value.clamp(0, 3) as usize] = true,
                5 => i.shoulder_press[1] = true,
                6 => {
                    s.app.toggle_grid_mode();
                    return;
                }
                7 => {
                    s.app.toggle_running();
                    return;
                }
                8 => i.navigation_steps = value,
                9 => {
                    i.nav_x = value;
                    i.knob2 = value;
                }
                _ => {}
            }
            s.app.tick(&i);
        }
    })
}
#[no_mangle]
pub extern "C" fn rove_adjust(index: usize, delta: i32) {
    with(|h| {
        if let Some(s) = h.slots[h.selected].as_mut() {
            s.app.controller_select(index);
            s.app.controller_adjust(index, delta);
        }
    })
}
#[no_mangle]
pub extern "C" fn rove_touch(x: f32, y: f32) {
    with(|h| {
        if let Some(s) = h.slots[h.selected].as_mut() {
            s.app.slint_pointer_pick(x, y);
        }
    })
}
#[no_mangle]
pub extern "C" fn rove_surface(x: f32, y: f32, l: f32, r: f32, l1: u32, r1: u32) {
    with(|h| {
        if let Some(s) = h.slots[h.selected].as_mut() {
            s.input.stick = [x, y];
            s.input.hands = [l, r];
            s.input.shoulders = [l1 != 0, r1 != 0];
        }
    })
}
#[no_mangle]
pub extern "C" fn rove_tick() {
    with(|h| h.tick());
    platform::poll();
}
#[no_mangle]
pub extern "C" fn rove_draw() -> *const u8 {
    with(|h| {
        if h.drawn != h.selected {
            h.fb.blank();
            h.drawn = h.selected;
        }
        if let Some(s) = h.slots[h.selected].as_mut() {
            s.app.draw(&mut h.fb);
        }
        for (p, out) in h.fb.buffer().iter().zip(h.frame.chunks_exact_mut(4)) {
            out[0] = (p >> 16) as u8;
            out[1] = (p >> 8) as u8;
            out[2] = *p as u8;
            out[3] = 255;
        }
        h.frame.as_ptr()
    })
}
#[no_mangle]
pub extern "C" fn rove_input() -> *mut f32 {
    with(|h| h.input.as_mut_ptr())
}
#[no_mangle]
pub extern "C" fn rove_render(frames: usize) {
    with(|h| {
        let mut input = h.source.lock().unwrap();
        input.clear();
        input.extend_from_slice(&h.input[..frames.min(128)]);
        drop(input);
        for (n, slot) in h.slots.iter_mut().enumerate() {
            let Some(s) = slot.as_mut() else {
                continue;
            };
            let active = n == h.selected
                || IDS[n].0 == "chop"
                || IDS[n].0 == "norns"
                || s.app.running() == Some(true)
                || s.app.needs_background_audio()
                || h.notes.requested(&IDS[n].0.replace('-', "_"))
                || h.bus.requested(&IDS[n].0.replace('-', "_"))
                || h.ctx
                    .get::<modbus::ModBus>()
                    .requested(&IDS[n].0.replace('-', "_"));
            if active {
                s.tail = 96000;
            } else {
                s.tail = s.tail.saturating_sub(frames);
            }
            s.audio.resize(frames * 2, 0.);
            s.audio.fill(0.);
            if s.tail > 0 {
                if let Some(dsp) = s.dsp.as_mut() {
                    dsp.process(&mut s.audio, 2, 48000.);
                    if IDS[n].0 == "norns" {
                        let out = h.bus.register("Norns");
                        let mut out = out.lock().unwrap();
                        out.clear();
                        out.extend(s.audio.chunks_exact(2).map(|f| (f[0] + f[1]) * 0.5));
                    }
                }
            }
        }
        for slot in h.slots.iter_mut().flatten(){for sample in &mut slot.audio{*sample=sample.tanh();}}
        h.clock.end_block(frames, 48000.);
    })
}
#[no_mangle]
pub extern "C" fn rove_audio(n: usize) -> *const f32 {
    with(|h| {
        h.slots
            .get(n)
            .and_then(|s| s.as_ref())
            .map_or(std::ptr::null(), |s| s.audio.as_ptr())
    })
}
#[no_mangle]
pub extern "C" fn rove_state() -> *const u8 {
    with(|h| {
        let s = h.slots[h.selected].as_mut().unwrap();
        let extra=match s.app.slint_extra(){app::SlintExtra::Screen(frame)=>serde_json::json!({"Screen":{"width":frame.width,"height":frame.height}}),extra=>serde_json::to_value(extra).unwrap()};
        h.state=serde_json::to_vec(&serde_json::json!({"id":IDS[h.selected].0,"rows":s.app.slint_rows(),"controls":s.app.controller_settings().unwrap_or_else(||s.app.instrument_settings()),"selected":s.app.slint_selected(),"extra":extra,"column":s.app.play_column(),"running":s.app.running(),"layer":s.app.grid_mode_label(),"hint":s.app.hint(),"leds":s.app.grid_led_overlay().map(|c|match c{led_output::PadColor::Off=>0,led_output::PadColor::Green=>3,led_output::PadColor::Red=>4,led_output::PadColor::Blue=>1,led_output::PadColor::Yellow=>2}),"audioSources":h.bus.names(),"modNames":h.ctx.get::<modbus::ModBus>().names(),"instruments":h.notes.instruments(),"noteSources":h.notes.sources().iter().map(|(name,_,route)|(name.clone(),h.notes.route_name(route.load(std::sync::atomic::Ordering::Relaxed)))).collect::<Vec<_>>()})).unwrap();
        h.state.as_ptr()
    })
}
#[no_mangle]
pub extern "C" fn rove_state_len() -> usize {
    with(|h| h.state.len())
}
#[no_mangle]
pub extern "C" fn rove_refresh() {
    with(|h| {
        if let Some(s) = h.slots[h.selected].as_mut() {
            s.app.on_enter();
        }
    })
}
#[no_mangle]
pub extern "C" fn rove_leave() {
    with(|h| {
        if let Some(s) = h.slots[h.selected].as_mut() {
            s.input = Input::default();
            s.app.tick(&s.input);
            s.app.on_exit();
        }
    })
}
#[no_mangle]
pub extern "C" fn rove_route(source: usize, target: i32) {
    with(|h| {
        if let Some((_, _, route)) = h.notes.sources().get(source) {
            let old = route.load(std::sync::atomic::Ordering::Relaxed);
            if old != target as usize {
                // use native route stepping to release held notes
                let dest = if target < 0 {
                    note_bus::INTERNAL
                } else {
                    target as usize
                };
                let sources = h.notes.sources();
                sources[source]
                    .2
                    .store(dest, std::sync::atomic::Ordering::Relaxed);
            }
        }
    })
}

#[no_mangle]
pub extern "C" fn rove_route_step(source: usize, step: i32) {
    with(|h|{if let Some((_,owner,_))=h.notes.sources().get(source){if let Some(n)=IDS.iter().position(|(id,_)|id.replace('-',"_")==*owner){h.ensure(n);}}h.notes.step_source(source,step);});
}

#[no_mangle]
pub extern "C" fn rove_row(row: usize, delta: i32, activate: u32) {
    with(|h| {
        if let Some(s) = h.slots[h.selected].as_mut() {
            let i = Input {
                controller_edit: true,
                controller_row: Some(row),
                knob2: delta,
                knob1_press: activate & 1 != 0,
                knob2_press: activate & 2 != 0,
                ..s.input
            };
            s.app.tick(&i);
        }
    })
}

struct NativeNorns {
    queue: Arc<apps::norns_engine::Queue>,
    ctx: app::AppContext,
}
impl App for NativeNorns {
    fn tick(&mut self, _: &Input) {}
    fn draw(&mut self, _: &mut display::FrameBuffer) {}
    fn audio_processor(&mut self) -> Option<Box<dyn audio::AudioProcessor>> {
        let mods = self.ctx.get();
        let mixer: Arc<mixer_bus::MixerBus> = self.ctx.get();
        let (a, b) = mixer.register("Norns", &mods);
        let mut p = apps::norns_engine::Processor::new(
            self.queue.clone(),
            a,
            b,
            Arc::new(util::AtomicF32::new(0.)),
        );
        let (_, notes) = note_bus::NoteRoute::new(self.ctx.try_get(), "Norns", "norns", true);
        p.notes = notes;
        Some(Box::new(p))
    }
}
#[no_mangle]
pub extern "C" fn rove_message() -> *mut u8 {
    with(|h| h.message.as_mut_ptr())
}
#[no_mangle]
pub extern "C" fn rove_norns_commands(len: usize) {
    with(|h| {
        h.ensure(23);
        let Ok(commands) =
            serde_json::from_slice::<Vec<Vec<serde_json::Value>>>(&h.message[..len.min(65536)])
        else {
            return;
        };
        use apps::norns_engine::Cmd;
        for c in commands {
            let kind = c.first().and_then(|v| v.as_str()).unwrap_or("");
            let name = c.get(1).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let args = c
                .iter()
                .skip(2)
                .filter_map(|v| v.as_f64().map(|n| n as f32))
                .collect();
            let cmd = match kind {
                "engine" => Cmd::Engine(name, args),
                "softcut" => Cmd::Softcut(name, args),
                "audio" => Cmd::Audio(name, args),
                "reset" => Cmd::Reset,
                "midi" => Cmd::Midi(
                    c.iter()
                        .skip(1)
                        .flat_map(|v| v.as_array().cloned().unwrap_or_else(|| vec![v.clone()]))
                        .filter_map(|v| v.as_u64().map(|n| n as u8))
                        .collect(),
                ),
                _ => continue,
            };
            h.norns_queue.push(cmd);
        }
    })
}

#[no_mangle]
pub extern "C" fn rove_target(n: usize) {
    with(|h| {
        if n < IDS.len() {
            h.ensure(n);
            h.selected = n;
        }
    })
}
#[no_mangle]
pub extern "C" fn rove_stop() {
    with(|h| {
        if let Some(s) = h.slots[h.selected].as_mut() {
            s.input = Input::default();
            s.app.tick(&s.input);
            if s.app.running() == Some(true) {
                s.app.toggle_running();
            }
            s.app.on_exit();
            if let Some(c)=s.app.as_mut().browser_any().downcast_mut::<apps::chop::Chop>() {use std::sync::atomic::Ordering;c.s.beat_playing.store(false,Ordering::Relaxed);c.s.loop_armed.store(false,Ordering::Relaxed);c.s.preview_playing.store(false,Ordering::Relaxed);c.s.clear_voices.store(true,Ordering::Relaxed);}
        }
    })
}

#[no_mangle]
pub extern "C" fn rove_dial(index: usize, delta: i32) {
    with(|h| {
        let Some(s) = h.slots[h.selected].as_mut() else {
            return;
        };
        let Some(col) = s.app.play_column() else {
            return;
        };
        let Some(d) = col.dials.get(index) else {
            return;
        };
        let label = d.label.clone();
        for _ in 0..64 {
            let Some(col) = s.app.play_column() else {
                return;
            };
            if col
                .dials
                .iter()
                .any(|d| d.label == label && d.knob == 2)
            {
                let input = Input {
                    nav_x: delta,
                    knob2: delta,
                    ..s.input
                };
                s.app.tick(&input);
                return;
            }
            s.app.tick(&Input {
                knob1_press: true,
                ..s.input
            });
        }
    })
}
#[no_mangle]
pub extern "C" fn rove_mod_value(index: usize) -> f32 {
    with(|h| {
        h.ctx
            .get::<modbus::ModBus>()
            .get(index)
            .map_or(0., |v| v.get())
    })
}

#[no_mangle]
pub extern "C" fn rove_files_changed() {
    with(|h| {
        for s in h.slots.iter_mut().flatten() {
            let a = s.app.as_mut().browser_any();
            if let Some(a) = a.downcast_mut::<apps::dexed::DexedApp>() {
                a.browser_refresh_files();
            } else if let Some(a) = a.downcast_mut::<apps::collection::CollectionApp>() {
                a.browser_refresh_files();
            } else if let Some(a) = a.downcast_mut::<apps::pulsar::PulsarApp>() {
                a.browser_refresh_files();
            } else if let Some(a) = a.downcast_mut::<apps::teletype::TeletypeApp>() {
                a.browser_refresh_files();
            }
        }
        if let Some(s) = h.slots[h.selected].as_mut() {
            s.app.on_enter();
        }
    })
}
