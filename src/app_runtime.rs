//! Lazy application instance and demand-controlled DSP. Never constructs an
//! installed app merely to list its name or register its dormant audio slot.
use crate::app::{App, Input, SlintExtra, SystemRole};
#[path = "assign_menu.rs"]
mod assign_menu;
use assign_menu::GenericAssign;
use crate::{audio::AudioProcessor, audio_bus::AudioBus, display::FrameBuffer, led_output::PadColor};
use std::{rc::Rc, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}}, time::{Duration, Instant}};

pub struct LazyApp {
    id: String,
    make: Rc<dyn Fn() -> Box<dyn App>>,
    instance: Option<Box<dyn App>>,
    processor: Arc<Mutex<Option<Box<dyn AudioProcessor>>>>,
    enabled: Arc<AtomicBool>,
    screen_open: bool,
    performance_active: bool,
    last_input: Option<Instant>,
    bus: Arc<AudioBus>,
    /// Writing into one of this app's declared modulation inputs wakes it.
    modbus: Option<Arc<crate::modbus::ModBus>>,
    /// Notes other apps play on this one (instruments only), delivered to
    /// the app as MIDI keys -- see note_bus.rs.
    notes: Option<Arc<crate::note_bus::NoteBus>>,
    inbox: Option<crate::note_bus::NoteInboxRef>,
    view: crate::note_bus::NoteView,
    /// Bus notes were held when last delivered off screen (so their
    /// release gets delivered too).
    delivering: bool,
    outputs: Vec<usize>,
    /// The app plays the shared grid (manifest `grid_client`): handing the
    /// grid to it builds it, so it can draw and read keys at once.
    grid_client: bool,
    /// Arming a track from the Mixer wants the Studio built and running.
    studio: Option<Arc<crate::studio_link::StudioLink>>,
    /// The live-scope tap of this app's audio output (the Patch map's zoomed box), see `audio_bus::ScopeTap`.
    scope: Option<Arc<crate::audio_bus::ScopeTap>>,
    /// The dry send of this app's audio (see `audio_bus::SourceGate`), applied after the app has published its raw output.
    gate: Arc<crate::audio_bus::SourceGate>,
    /// STOP / PANIC / stop-on-leave, shared by every app (see `audio_bus::SoundCtl`).
    sound: Arc<crate::audio_bus::SoundCtl>,
    /// The audio thread's view of a stop: output fades to zero while set, `faded` says it got there.
    muted: Arc<AtomicBool>,
    faded: Arc<AtomicBool>,
    /// Stopped by STOP / PANIC / leaving: the DSP sleeps (even when patched) until the player touches the app again.
    latched: bool,
    /// The latch came from STOP / PANIC (not from leaving): opening the app does not undo it, only touching it does.
    hard_stopped: bool,
    /// When the app was left; the stop-on-leave decision is taken a moment later, once we know where the player went.
    leave_at: Option<Instant>,
    seen_epoch: u32,
    /// The manifest says it takes an audio input (an effect).
    audio_in: bool,
    /// The manifest category is `effect`: a processor, whose bus reads make its sources "consumed" (docs/AUDIO_PATHS.md).
    is_processor: bool,
    /// A cable (the Patch map, a Rig) set one of its audio inputs.
    audio_patched: u32,
    /// An effect can pick the built-in test tone (`audio_bus::TEST_TONE`) as its source; it plays only while the effect is on screen.
    tone: Option<ToneInput>,
    /// An instrument that also takes an audio input (Starlab): it sounds from its pads, so an empty input is a hint, not a fault.
    hybrid: Option<&'static str>,
    /// What the settings read when the app was first built (`defaults.rs`): the target of a double tap.
    defaults: Option<crate::defaults::Defaults>,
    defaults_ticks: u8,
    /// The app is built on the play kit (it has shown a play column): its router lives in the kit.
    kit: bool,
    /// ASSIGN for every app that is not on the kit: its menu rows are the targets (assign_menu.rs).
    generic: Option<GenericAssign>,
}
/// A frame of input that is the player doing something to the app (not a stick resting, not a depth sensor's noise).
fn user_touch(i: &Input) -> bool {
    i.grid.iter().any(|g| *g) || i.midi_keys.0.iter().any(|v| *v > 0) || i.knob1 != 0 || i.knob2 != 0 || i.nav_x != 0 || i.navigation_steps != 0
        || i.knob1_press || i.knob2_press || i.stick_click || i.shoulder_press.iter().any(|b| *b) || i.board_touch.is_some() || i.nav_select
}
impl LazyApp {
    /// ASSIGN after the app's own tick: a kit app has already routed inside its kit; any other app is routed here, through its menu rows.
    fn assign_tick(&mut self, input: &Input) {
        let Some(app) = self.instance.as_mut() else { return };
        if !self.kit && app.play_column().is_some() { self.kit = true; self.generic = None; }
        if self.kit { return; }
        let id = &self.id;
        self.generic.get_or_insert_with(|| GenericAssign::new(id, !cfg!(test))).tick(app.as_mut(), input);
    }
    pub fn new(id: String, make: Rc<dyn Fn() -> Box<dyn App>>, bus: Arc<AudioBus>) -> Self {
        Self { id, make, instance: None, processor: Arc::new(crate::util::primed_mutex(None)), enabled: Arc::new(AtomicBool::new(false)), screen_open: false, performance_active: false, last_input: None, modbus: None, notes: None, inbox: None, view: Default::default(), delivering: false, outputs: Vec::new(), grid_client: false, studio: None, scope: None, gate: Arc::new(crate::audio_bus::SourceGate::new()), seen_epoch: bus.sound().epoch(), sound: bus.sound(), muted: Arc::new(AtomicBool::new(false)), faded: Arc::new(AtomicBool::new(false)), latched: false, hard_stopped: false, leave_at: None, audio_in: false, is_processor: false, audio_patched: 0, tone: None, hybrid: None, defaults: None, defaults_ticks: 0, kit: false, generic: None, bus }
    }
    /// The manifest says this app is an effect (takes an audio input).
    pub fn with_audio_in(mut self, audio_in: bool) -> Self { self.audio_in = audio_in; self }
    /// Lets an effect pick the built-in test tone as its source (`buf` is that bus source's block).
    pub fn with_test_tone(mut self, buf: Arc<Mutex<Vec<f32>>>) -> Self {
        self.tone = Some(ToneInput { buf, fg: Arc::new(AtomicBool::new(false)) });
        self
    }
    /// An effect opened with nothing to listen to is silent, and says why: a toast names the cure. (It never makes sound by
    /// itself: no app plays on open. Picking "Test Tone" as its source, in the app's own source row or on the Patch map, does.)
    fn announce_no_input(&self) {
        if self.tone.is_none() || self.audio_patched != 0 { return; }
        let Some(app) = self.instance.as_ref() else { return };
        let ports: Vec<Option<usize>> = (0..4).map_while(|p| app.audio_input_source(p)).collect();
        if !ports.is_empty() && ports.iter().all(|p| p.is_none()) {
            match self.hybrid {
                Some("") => {}
                Some(text) => self.sound.flash(text),
                None => self.sound.flash("NO INPUT PATCHED: PICK TEST TONE AS THE SOURCE TO HEAR IT"),
            }
        }
    }
    /// The app is an instrument that also processes an input: opening it with nothing patched says the pads play it.
    pub fn with_hybrid(mut self, notice: Option<&'static str>) -> Self { self.hybrid = notice; self }
    /// Marks the app as a processor (manifest category `effect`): what it reads from the bus is heard through it.
    pub fn with_processor(mut self, on: bool) -> Self { self.is_processor = on; self }
    /// Names this app's audio output for the Patch map's live scope (the manifest name). The audio
    /// thread then folds each rendered block into the tap, but only while the map is watching it.
    pub fn with_scope(mut self, name: &str) -> Self {
        self.scope = Some(self.bus.scope(name));
        self
    }
    pub fn with_studio(mut self, link: Arc<crate::studio_link::StudioLink>) -> Self {
        self.studio = Some(link);
        self
    }
    pub fn with_modbus(mut self, modbus: Arc<crate::modbus::ModBus>) -> Self {
        self.modbus = Some(modbus);
        self
    }
    /// Marks the app as playing the shared grid (see `grid_client`).
    pub fn with_grid(mut self) -> Self {
        self.grid_client = true;
        self
    }
    pub fn with_notes(mut self, notes: Arc<crate::note_bus::NoteBus>, inbox: Option<crate::note_bus::NoteInboxRef>) -> Self {
        self.notes = Some(notes);
        self.inbox = inbox;
        self
    }
    /// Bus notes merged into a frame's input, as if played on a keyboard.
    fn with_bus_notes(&mut self, input: &Input) -> Input {
        let mut merged = input.clone();
        if let Some(inbox) = self.inbox.as_ref() {
            inbox.poll(&mut self.view);
            for (k, v) in merged.midi_keys.0.iter_mut().zip(self.view.keys.iter()) {
                *k = (*k).max(*v);
            }
        }
        merged
    }
    fn ensure(&mut self) -> &mut dyn App {
        if self.instance.is_none() {
            let first = self.bus.len();
            let mut app = (self.make)();
            self.defaults = Some(crate::defaults::Defaults::capture(app.as_ref()));
            self.outputs=self.bus.owned_indices(&self.id);
            for i in first..self.bus.len(){if !self.outputs.contains(&i){self.outputs.push(i);}}
            for &i in &self.outputs { self.bus.attach_gate(i, &self.gate); }
            let publications=self.outputs.iter().filter(|i|!self.bus.is_claimed(**i)).map(|i|self.bus.register(self.bus.source_name(*i))).collect::<Vec<_>>();
            *self.processor.lock().unwrap() = app.audio_processor().map(|inner| if publications.is_empty(){inner}else{Box::new(PublishingProcessor{inner,publications}) as Box<dyn AudioProcessor>});
            self.instance = Some(app);
        }
        self.instance.as_mut().unwrap().as_mut()
    }
    /// The player touched the app again (or opened it): it may sound again, with a short fade-in.
    fn unlatch(&mut self) {
        self.leave_at = None;
        if self.latched || self.muted.load(Ordering::Acquire) {
            self.latched = false;
            self.hard_stopped = false;
            self.muted.store(false, Ordering::Release);
            self.faded.store(false, Ordering::Release);
        }
    }
    /// Stops this app's sound, the same for every app. `hard` (STOP / PANIC) also stops its transport and calls its
    /// own `silence()`; the soft form (you left it) only releases what is held, fades the output out over ~20 ms
    /// and puts the DSP to sleep, so coming back resumes where it was. Either way the output is muted on the audio
    /// side with a click-free ramp (`DeferredProcessor`) and the app sleeps (even a patched one) until it is touched.
    pub fn silence_app(&mut self, hard: bool) {
        if let Some(app) = self.instance.as_mut() {
            if hard {
                if app.running() == Some(true) { app.toggle_running(); }
                app.silence();
            }
            app.tick(&Input::default()); // every held key, pad and gate goes up
        }
        self.view = Default::default();
        self.delivering = false;
        self.latched = true;
        self.hard_stopped = hard;
        self.leave_at = None;
        self.muted.store(true, Ordering::Release);
        self.faded.store(false, Ordering::Release);
        self.update_activity();
    }
    /// Whether leaving the app should stop it: not when it is pinned, pad-locked, or part of a patch (a cable in or
    /// out, a note route, a modulation route, an effect with its input set, the grid or the Studio's arming).
    fn leave_stops_it(&self) -> bool { self.leave_blockers().is_empty() }
    /// Why leaving this app does not stop it (empty = it stops). Used by the audit tests to name the reason.
    pub fn leave_blockers(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if self.screen_open { v.push("on screen"); }
        // A sequencer, scape, generator, loop or player that was started keeps going when left: it is not a held note.
        if self.instance.as_ref().is_some_and(|a| a.self_running()) { v.push("playing by itself"); }
        if self.performance_active { v.push("pad-locked"); }
        if self.instance.is_none() { v.push("not built"); }
        if self.instance.as_ref().is_some_and(|a| a.system_role().is_some()) || self.id == "mixer" || self.id == "settings" { v.push("system app"); }
        if self.sound.pinned(&self.id) { v.push("pinned"); }
        if self.gate.feeds() > 0 { v.push("audio cable out"); }
        if self.audio_patched != 0 { v.push("audio input cabled"); }
        if self.bus.requested(&self.id) { v.push("its audio is being read"); }
        if self.audio_in && self.instance.as_ref().is_some_and(|a| a.needs_background_audio()) { v.push("effect with an input set"); }
        if self.modbus.as_ref().is_some_and(|m| m.requested(&self.id) || m.source_requested(&self.id)) { v.push("modulation route"); }
        if let Some(n) = self.notes.as_ref() {
            let id = self.id.as_str();
            if n.requested(id) { v.push("notes arrive from another app"); }
            if n.settings_wanted(id) { v.push("settings read by a source"); }
            if n.sources().iter().any(|(_, owner, route)| owner == id && { let r = route.load(Ordering::Relaxed); r != crate::note_bus::INTERNAL && r != crate::note_bus::NONE }) { v.push("note route out"); }
        }
        if self.grid_client && crate::apps::grid_kit::grid().focus_owner().as_deref() == Some(self.id.as_str()) { v.push("plays the grid"); }
        if self.id == "studio" && self.studio.as_ref().is_some_and(|l| l.wanted()) { v.push("armed in the Studio"); }
        v
    }
    /// Publishes this instrument's settings for the sources that list them,
    /// and applies the edits they queued.
    fn serve_settings(&mut self) {
        let Some(notes) = self.notes.clone() else { return };
        if !notes.settings_wanted(&self.id) {
            return;
        }
        let slots = notes.slots_of(&self.id);
        let app = self.ensure();
        for slot in slots {
            for (index, delta) in notes.take_setting_edits(slot) {
                app.adjust_setting(index, delta);
            }
            notes.publish_settings(slot, app.instrument_settings());
            notes.publish_setting_shapes(slot, app.setting_shapes());
        }
    }
    fn wake(&mut self) { self.last_input = Some(Instant::now()); self.enabled.store(true, Ordering::Release); }
    fn update_activity(&mut self) {
        let settings_wanted = self.notes.as_ref().is_some_and(|n| n.settings_wanted(&self.id));
        let grid_wanted = self.grid_client && crate::apps::grid_kit::grid().focus_owner().as_deref() == Some(self.id.as_str());
        let studio_wanted = self.id == "studio" && self.studio.as_ref().is_some_and(|l| l.wanted());
        let requested=settings_wanted || grid_wanted || studio_wanted || self.bus.requested(&self.id) || self.modbus.as_ref().is_some_and(|m| m.requested(&self.id) || m.source_requested(&self.id)) || self.notes.as_ref().is_some_and(|n| n.requested(&self.id));
        if requested {self.ensure();}
        // Left and put to sleep by stop-on-leave, but now something patched in wants it: an effect started reading its
        // audio, another app sends it notes, a modulation route reads or writes it. Only the player's own STOP / PANIC
        // keeps it down (`hard_stopped`); a leave must never leave a patch silent.
        let patch_wants = self.bus.requested(&self.id) || self.modbus.as_ref().is_some_and(|m| m.requested(&self.id) || m.source_requested(&self.id)) || self.notes.as_ref().is_some_and(|n| n.requested(&self.id));
        if patch_wants && self.latched && !self.hard_stopped { self.unlatch(); }
        let needed = if self.latched { self.instance.is_some() && !self.faded.load(Ordering::Acquire) } else { self.instance.as_ref().is_some_and(|app| requested || self.screen_open || self.performance_active || app.running() == Some(true) || app.self_running() || app.needs_background_audio()
            || self.last_input.is_some_and(|t| t.elapsed() < Duration::from_secs(5))) };
        if self.enabled.swap(needed, Ordering::AcqRel) && !needed {
            for index in self.outputs.clone() { if let Some(buffer) = self.bus.peek(index) { buffer.lock().unwrap().fill(0.0); } }
        }
    }
}
/// What an effect needs to hear the test tone: the shared bus source, and whether this effect is on screen (the tone is
/// written as silence otherwise, so an effect off screen is as quiet as it ever was).
struct ToneInput { buf: Arc<Mutex<Vec<f32>>>, fg: Arc<AtomicBool> }
struct ToneWriter { buf: Arc<Mutex<Vec<f32>>>, fg: Arc<AtomicBool>, phase: f32 }
impl ToneWriter {
    /// Fills the source's block (no allocation: the bus buffers are primed to `BUS_FRAMES`). Silence off screen.
    fn write(&mut self, frames: usize, rate: f32) {
        let level = if self.fg.load(Ordering::Acquire) { crate::audio_bus::TEST_TONE_LEVEL } else { 0.0 };
        let step = crate::audio_bus::TEST_TONE_HZ / rate.max(1.0);
        if let Ok(mut b) = self.buf.try_lock() {
            b.clear();
            for _ in 0..frames.min(crate::audio_bus::BUS_FRAMES) {
                self.phase = (self.phase + step).fract();
                b.push(level * (self.phase * std::f32::consts::TAU).sin());
            }
        }
    }
}
struct PublishingProcessor {inner:Box<dyn AudioProcessor>,publications:Vec<Arc<Mutex<Vec<f32>>>>}
impl AudioProcessor for PublishingProcessor {
    fn process(&mut self,out:&mut[f32],channels:usize,rate:f32){self.inner.process(out,channels,rate);if channels==0{return;}for buffer in &self.publications {if let Ok(mut b)=buffer.try_lock(){b.clear();b.extend(out.chunks(channels).map(|frame|frame.iter().sum::<f32>()/frame.len() as f32));}}}
}
struct DeferredProcessor { processor: Arc<Mutex<Option<Box<dyn AudioProcessor>>>>, enabled: Arc<AtomicBool>, scope: Option<(Arc<crate::audio_bus::ScopeTap>, crate::audio_bus::ScopeWriter)>, gate: Arc<crate::audio_bus::SourceGate>, is_proc: bool, track: crate::audio_bus::MonitorTrack, gain: f32, muted: Arc<AtomicBool>, faded: Arc<AtomicBool>, mute_gain: f32, tone: Option<ToneWriter> }
impl AudioProcessor for DeferredProcessor {
    fn is_active(&self) -> bool { self.enabled.load(Ordering::Acquire) }
    fn process(&mut self, out: &mut [f32], channels: usize, rate: f32) {
        if !self.is_active() { out.fill(0.0); return; }
        if let Some(t) = self.tone.as_mut() { t.write(out.len() / channels.max(1), rate); }
        // A processor's bus reads mark its sources as consumed (the source then plays only through it, see `SourceGate`).
        let _reader = if self.is_proc { Some(crate::audio_bus::ReaderScope::enter(&self.gate)) } else { None };
        match self.processor.try_lock() { Ok(mut g) => { if let Some(processor) = g.as_mut() { processor.process(out, channels, rate); } else { out.fill(0.0); } } Err(_) => out.fill(0.0) } // never wait for the UI thread building the app
        // The Patch map's live scope: atomics only, and nothing at all unless the map is watching.
        if let Some((tap, writer)) = self.scope.as_mut() { writer.push(tap, out, channels); }
        // The dry send: what the Mixer hears of this app. Applied here, after the app has published its raw output to the
        // audio bus, so closing it never changes what a cable carries. Ramped across the block so it does not click.
        // MONITOR / HEAR: a source a processor reads leaves the Mixer unless DIRECT (or a cable's dry send) keeps it; a
        // processor on HEAR = Dry is out of the Mixer. Both only scale what goes to the Mixer; the DSP keeps running.
        let (direct, own) = self.track.update(&self.gate, out.len() / channels.max(1), rate);
        let target = self.gate.dry() * direct * own;
        if target != 1.0 || self.gain != 1.0 {
            let frames = (out.len() / channels.max(1)).max(1);
            let step = (target - self.gain) / frames as f32;
            let mut g = self.gain;
            for frame in out.chunks_mut(channels.max(1)) {
                g += step;
                for s in frame.iter_mut() { *s *= g; }
            }
            self.gain = target;
        }
        // STOP / PANIC / left: a ~20 ms linear ramp to zero (and back up), so a stop never clicks. At zero the block is
        // written as exact silence (0 x NaN would not be). Atomics only; `faded` tells the UI thread it may sleep the app.
        let want = if self.muted.load(Ordering::Acquire) { 0.0f32 } else { 1.0 };
        if self.mute_gain != 1.0 || want != 1.0 {
            let step = 1.0 / (0.02 * rate).max(1.0);
            for frame in out.chunks_mut(channels.max(1)) {
                self.mute_gain = if want > self.mute_gain { (self.mute_gain + step).min(want) } else if want < self.mute_gain { (self.mute_gain - step).max(want) } else { want };
                if self.mute_gain == 0.0 { frame.fill(0.0); } else { for s in frame.iter_mut() { *s *= self.mute_gain; } }
            }
        }
        self.faded.store(want == 0.0 && self.mute_gain == 0.0, Ordering::Release);
    }
}
impl App for LazyApp {
    fn system_role(&self) -> Option<SystemRole> { match self.id.as_str() { "mixer" => Some(SystemRole::Mixer), "settings" => Some(SystemRole::Settings), _ => self.instance.as_ref().and_then(|a| a.system_role()) } }
    fn supports_pad_lock(&self) -> bool { self.inbox.is_some() || self.instance.as_ref().is_some_and(|a| a.supports_pad_lock()) }
    fn set_performance_active(&mut self, active: bool) {
        if self.performance_active == active { return; }
        self.performance_active = active;
        if active { self.ensure(); self.wake(); }
        else if !self.screen_open { if let Some(app) = self.instance.as_mut() { app.on_exit(); } if self.sound.stop_on_leave() { self.leave_at = Some(Instant::now()); } }
        self.update_activity();
    }
    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> {
        self.instance.as_ref().and_then(|a| a.controller_settings())
    }
    fn controller_adjust(&mut self, index: usize, delta: i32) {
        self.unlatch();
        self.ensure().controller_adjust(index, delta);
        self.wake();
    }
    fn controller_select(&mut self, index: usize) {
        self.ensure().controller_select(index);
    }
    fn instrument_settings(&self) -> Vec<crate::app::Setting> { self.instance.as_ref().map_or_else(Vec::new, |a| a.instrument_settings()) }
    fn instance_params(&self) -> Vec<crate::app::Param> { self.instance.as_ref().map_or_else(Vec::new, |a| a.instance_params()) }
    fn presets(&mut self) -> Option<&mut dyn crate::app::PresetSource> { self.ensure().presets() }
    fn restore_params(&mut self, saved: &[crate::app::Param]) { self.ensure().restore_params(saved); self.wake(); }
    fn adjust_setting(&mut self, index: usize, delta: i32) { self.ensure().adjust_setting(index, delta); self.wake(); }
    fn reset_setting(&mut self, label: &str) -> bool { self.unlatch(); self.ensure(); let d = self.defaults.clone().unwrap_or_default(); let ok = crate::defaults::reset_setting(self.instance.as_mut().unwrap().as_mut(), &d, label); self.wake(); ok }
    fn audio_input_source(&self, port: usize) -> Option<Option<usize>> { self.instance.as_ref().and_then(|a| a.audio_input_source(port)) }
    fn focus_setting(&mut self, label: &str) -> bool { let ok = self.ensure().focus_setting(label); self.wake(); ok }
    fn row_tap_presses_select(&self) -> bool { self.instance.as_ref().map_or(true, |a| a.row_tap_presses_select()) }
    fn reset_row(&mut self, row: usize) -> bool { self.unlatch(); self.ensure(); let d = self.defaults.clone().unwrap_or_default(); let ok = crate::defaults::reset_row(self.instance.as_mut().unwrap().as_mut(), &d, row); self.wake(); ok }
    fn play_surface(&self) -> bool { self.instance.as_ref().is_some_and(|a| a.play_surface()) }
    fn owns_shoulders(&self) -> bool { self.instance.as_ref().is_some_and(|a| a.owns_shoulders()) }
    fn platter(&self) -> Option<crate::platter::Motor> { self.instance.as_ref().and_then(|a| a.platter()) }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> { self.instance.as_ref().and_then(|a| a.wide()) }
    fn paint_window(&mut self, view_x: i32, w: i32, h: i32) -> Vec<u8> { self.ensure().paint_window(view_x, w, h) }
    fn slint_pointer_wide(&mut self, x: f32, y: f32, view_x: f32) -> bool { self.unlatch(); let r = self.ensure().slint_pointer_wide(x, y, view_x); self.wake(); r }
    fn focus_panel(&mut self) -> Option<usize> { self.instance.as_mut().and_then(|a| a.focus_panel()) }
    fn take_panel_hop(&mut self) -> i32 { self.instance.as_mut().map_or(0, |a| a.take_panel_hop()) }
    fn wide_modal(&self) -> bool { self.instance.as_ref().is_some_and(|a| a.wide_modal()) }
    fn wide_own_bar(&self) -> bool { self.instance.as_ref().is_some_and(|a| a.wide_own_bar()) }
    fn pan_settings(&self) -> crate::ui_kit::pan::PanSettings { self.instance.as_ref().map_or_else(Default::default, |a| a.pan_settings()) }
    fn play_column(&self) -> Option<crate::app::PlayColumn> { self.instance.as_ref().and_then(|a| a.play_column()) }
    fn assign_view(&self) -> Option<crate::app::assign::AssignView> {
        let a = self.instance.as_ref()?;
        if self.kit { return a.assign_view(); }
        let g = self.generic.as_ref().filter(|g| g.available())?;
        Some(g.view(a.as_ref(), &self.id))
    }
    fn assign_available(&self) -> bool { self.kit || self.generic.as_ref().is_some_and(|g| g.available()) }
    fn assign_takes_surface(&self) -> bool { self.generic.as_ref().is_some_and(|g| g.takes_surface()) }
    fn assign_routing(&self) -> crate::app::assign::Routing {
        use crate::app::assign::Routing;
        let Some(a) = self.instance.as_ref() else { return Routing::Unknown };
        if self.kit { return if a.assign_own() { Routing::Own } else { Routing::Kit }; }
        match assign_menu::menu_exclusion(a.as_ref()) { None => Routing::Menu, Some(why) => Routing::Excluded(why) }
    }
    // The wrapped app's own hint line (without this every override of `App::hint` was dead in the shell).
    fn hint(&self) -> String {
        let h = self.instance.as_ref().map_or_else(|| crate::app::hints::LIST.to_string(), |a| a.hint());
        // Where the line has room, say how to stop the sound: the same gesture in every app.
        const STOP_HINT: &str = " \u{B7} HOLD MIXER STOPS";
        if h.chars().count() + STOP_HINT.chars().count() <= crate::contract::HINT_MAX && !h.contains("STOP") { h + STOP_HINT } else { h }
    }
    fn transport_action(&self) -> Option<&'static str> { self.instance.as_ref().and_then(|a| a.transport_action()) }
    fn running(&self) -> Option<bool> { self.instance.as_ref().and_then(|a| a.running()) }
    fn self_running(&self) -> bool { self.instance.as_ref().is_some_and(|a| a.self_running()) }
    fn wants_fullscreen(&self) -> bool { self.instance.as_ref().is_some_and(|a| a.wants_fullscreen()) }
    fn grid_mode_label(&self) -> Option<&'static str> { self.instance.as_ref().and_then(|a| a.grid_mode_label()) }
    fn is_stopped(&self) -> bool { self.latched }
    fn leave_blockers(&self) -> Vec<&'static str> { LazyApp::leave_blockers(self) }
    fn silence(&mut self) { self.silence_app(true); }
    fn stop_sound(&mut self) { self.silence_app(true); }
    fn on_enter(&mut self) { if self.hard_stopped { self.leave_at = None; } else { self.unlatch(); } self.sound.set_system_foreground(self.system_role().is_some()); self.screen_open = true; if let Some(t) = self.tone.as_ref() { t.fg.store(true, Ordering::Release); } if !self.performance_active { self.ensure().on_enter(); } if self.audio_in { self.announce_no_input(); } self.wake(); }
    fn take_jump(&mut self) -> Option<String> { self.instance.as_mut().and_then(|a| a.take_jump()) }
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        self.ensure();
        let ok = self.instance.as_mut().is_some_and(|a| a.set_audio_input(port, source));
        if ok && port < 32 { if source.is_some() { self.audio_patched |= 1 << port; } else { self.audio_patched &= !(1 << port); } }
        // A new cable into a stopped effect is the player patching it: it sounds (a leave or STOP before must not outlive it).
        if ok && source.is_some() { self.unlatch(); self.wake(); }
        ok
    }
    fn set_cv_lane(&mut self, lane: usize, spec: &crate::app::CvLaneSpec) -> bool { self.ensure(); self.instance.as_mut().is_some_and(|a| a.set_cv_lane(lane, spec)) }
    fn cv_lane_for(&self, target: usize) -> Option<(usize, crate::app::CvLaneSpec)> { self.instance.as_ref().and_then(|a| a.cv_lane_for(target)) }
    fn clear_cv_lane(&mut self, lane: usize) -> bool { self.instance.as_mut().is_some_and(|a| a.clear_cv_lane(lane)) }
    fn cv_lanes_for(&self, target: usize) -> Vec<(usize, crate::app::CvLaneSpec)> { self.instance.as_ref().map(|a| a.cv_lanes_for(target)).unwrap_or_default() }
    fn free_cv_lane(&self) -> Option<usize> { self.instance.as_ref().and_then(|a| a.free_cv_lane()) }
    fn on_exit(&mut self) {
        if let (Some(g), Some(app)) = (self.generic.as_mut(), self.instance.as_mut()) { g.release(app.as_mut()); }
        if let Some(app) = self.instance.as_mut() { if self.performance_active { app.on_performance_blur(); } else { app.on_exit(); } }
        self.screen_open = false;
        if let Some(t) = self.tone.as_ref() { t.fg.store(false, Ordering::Release); }
        if self.system_role().is_some() { self.sound.set_system_foreground(false); }
        if self.sound.stop_on_leave() { self.leave_at = Some(Instant::now()); }
        self.update_activity();
    }
    fn tick(&mut self, input: &Input) { if self.latched && user_touch(input) { self.unlatch(); } let input = self.with_bus_notes(input); self.delivering = false; self.ensure().tick(&input);
        self.assign_tick(&input);
        // Rows that only exist once the app has polled or scanned: their first value is their starting value too.
        if self.defaults_ticks < 2 { self.defaults_ticks += 1; if let (Some(d), Some(a)) = (self.defaults.as_mut(), self.instance.as_ref()) { d.merge(a.as_ref()); } }
        // A STOP row in the app's own menu (`app::request_stop`): the same path as holding MIXER.
        if crate::app::take_stop_request() { self.silence_app(true); crate::app::take_stop_request(); self.sound.flash(format!("STOPPED: {}", self.id.to_uppercase())); return; }
        self.wake(); }
    fn draw(&mut self, fb: &mut FrameBuffer) { self.ensure().draw(fb); }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> { Some(Box::new(DeferredProcessor { processor: Arc::clone(&self.processor), enabled: Arc::clone(&self.enabled), scope: self.scope.as_ref().map(|t| (Arc::clone(t), crate::audio_bus::ScopeWriter::new())), gate: Arc::clone(&self.gate), is_proc: self.is_processor, track: Default::default(), gain: 1.0, muted: Arc::clone(&self.muted), faded: Arc::clone(&self.faded), mute_gain: 1.0, tone: self.tone.as_ref().map(|t| ToneWriter { buf: Arc::clone(&t.buf), fg: Arc::clone(&t.fg), phase: 0.0 }) })) }
    fn toggle_running(&mut self) { self.unlatch(); self.ensure().toggle_running(); self.wake(); }
    fn toggle_grid_mode(&mut self) { self.unlatch(); self.ensure().toggle_grid_mode(); self.wake(); }
    fn background_tick(&mut self) {
        let epoch = self.sound.epoch();
        if epoch != self.seen_epoch { self.seen_epoch = epoch; self.silence_app(true); } // PANIC
        if self.leave_at.is_some_and(|t| t.elapsed() >= Duration::from_millis(60)) && !self.sound.system_foreground() {
            self.leave_at = None;
            if self.leave_stops_it() { self.silence_app(false); }
            else if self.leave_blockers() == ["playing by itself"] {
                // It keeps playing; only what the player was holding goes up (no tick reaches an app off screen).
                if let Some(app) = self.instance.as_mut() { app.tick(&Input::default()); }
                self.view = Default::default();
                self.delivering = false;
            }
        }
        self.update_activity();
        self.serve_settings();
        // An instrument off screen still plays what other apps send it:
        // its notes arrive as keys on an otherwise empty frame.
        if !self.screen_open && !self.performance_active && self.inbox.is_some() {
            let input = self.with_bus_notes(&Input::default());
            let any = self.view.any();
            if any || self.delivering {
                self.ensure().tick(&input);
            }
            self.delivering = any;
        }
        if self.enabled.load(Ordering::Acquire) { if let Some(app) = self.instance.as_mut() { app.background_tick(); } }
    }
    fn slint_pointer_pick(&mut self, x:f32, y:f32) { self.unlatch(); self.ensure().slint_pointer_pick(x,y); self.wake(); }
    fn grid_led_overlay(&self) -> [PadColor;16] { self.instance.as_ref().map_or([PadColor::Off;16], |a| a.grid_led_overlay()) }
    fn slint_rows(&self) -> Vec<(String,String,bool)> { self.instance.as_ref().map_or_else(Vec::new, |a| a.slint_rows()) }
    fn take_open_request(&mut self) -> Option<String> { self.instance.as_mut().and_then(|a| a.take_open_request()) }
    fn slint_panel(&self) -> Option<(Vec<String>, Vec<f32>, Vec<String>)> { self.instance.as_ref().and_then(|a| a.slint_panel()) }
    fn slint_selected(&self) -> usize { self.instance.as_ref().map_or(0, |a| a.slint_selected()) }
    fn setting_shapes(&self) -> Vec<crate::app::RowShape> { self.instance.as_ref().map_or_else(Vec::new, |a| a.setting_shapes()) }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> { self.instance.as_ref().map_or_else(Vec::new, |a| a.slint_row_shapes()) }
    fn slint_windowed_rows(&mut self, n:usize) -> (Vec<(String,String,bool)>,usize,bool,bool) { self.ensure().slint_windowed_rows(n) }
    fn slint_levels(&mut self, n:usize) -> Vec<Option<f32>> { self.ensure().slint_levels(n) }
    fn slint_scale_info(&self) -> Option<crate::app::music_scales::ScaleInfo> { self.instance.as_ref().and_then(|a| a.slint_scale_info()) }
    fn slint_extra(&mut self) -> SlintExtra { self.ensure().slint_extra() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, sync::atomic::AtomicUsize};
    struct CounterApp(Arc<AtomicUsize>);
    struct CounterDsp(Arc<AtomicUsize>);
    impl AudioProcessor for CounterDsp { fn process(&mut self, out:&mut [f32], _:usize, _:f32) { self.0.fetch_add(1,Ordering::Relaxed); out.fill(0.1); } }
    impl App for CounterApp {
        fn tick(&mut self,_:&Input) {}
        fn draw(&mut self,_:&mut FrameBuffer) {}
        fn audio_processor(&mut self)->Option<Box<dyn AudioProcessor>> { Some(Box::new(CounterDsp(self.0.clone()))) }
    }
    #[test]
    fn hundred_installed_apps_do_no_dsp_until_used_and_sleep_after_use() {
        let constructions = Rc::new(Cell::new(0));
        let calls = Arc::new(AtomicUsize::new(0));
        let engine = crate::audio::new_engine(Arc::new(crate::util::AtomicF32::new(1.0)));
        let bus = Arc::new(AudioBus::new());
        let mut apps:Vec<_> = (0..100).map(|i| {
            let count = constructions.clone(); let calls = calls.clone();
            LazyApp::new(format!("app-{i}"), Rc::new(move || { count.set(count.get()+1); Box::new(CounterApp(calls.clone())) }), bus.clone())
        }).collect();
        for app in &mut apps { engine.add(app.audio_processor().unwrap()); app.background_tick(); }
        let mut output = [1.0;64]; engine.process(&mut output,2,48000.0);
        assert_eq!(constructions.get(),0); assert_eq!(calls.load(Ordering::Relaxed),0); assert!(output.iter().all(|v| *v==0.0));
        apps[47].on_enter(); engine.process(&mut output,2,48000.0);
        assert_eq!(constructions.get(),1); assert_eq!(calls.load(Ordering::Relaxed),1);
        apps[47].on_exit(); apps[47].last_input = Some(Instant::now()-Duration::from_secs(6)); apps[47].background_tick();
        engine.process(&mut output,2,48000.0); assert_eq!(calls.load(Ordering::Relaxed),1);
        apps[47].on_enter(); engine.process(&mut output,2,48000.0);
        assert_eq!(constructions.get(),1); assert_eq!(calls.load(Ordering::Relaxed),2);
    }
}

#[cfg(test)] mod demand_tests {
 use super::*;use std::cell::Cell;
 struct Silent;impl App for Silent{fn tick(&mut self,_:&Input){}fn draw(&mut self,_:&mut FrameBuffer){}}
 #[test] fn catalog_read_wakes_only_the_requested_owner(){let bus=Arc::new(AudioBus::new());bus.declare("bloom","Anemone");bus.declare("plaits","Plaits");let count=Rc::new(Cell::new(0));let make={let c=count.clone();Rc::new(move||{c.set(c.get()+1);Box::new(Silent) as Box<dyn App>})};let mut bloom=LazyApp::new("bloom".into(),make.clone(),bus.clone());let mut plaits=LazyApp::new("plaits".into(),make,bus.clone());bus.names();bus.peek(0);bloom.background_tick();plaits.background_tick();assert_eq!(count.get(),0);bus.get(0);bloom.background_tick();plaits.background_tick();assert_eq!(count.get(),1);assert!(bloom.instance.is_some());assert!(plaits.instance.is_none());}
}

#[cfg(test)]
mod performance_lifecycle_tests {
    use super::*;
    struct Player { frames: Arc<Mutex<Vec<Input>>>, exits: Arc<std::sync::atomic::AtomicUsize> }
    impl App for Player {
        fn tick(&mut self, i: &Input) { self.frames.lock().unwrap().push(*i); }
        fn draw(&mut self, _: &mut FrameBuffer) {}
        fn on_exit(&mut self) { self.exits.fetch_add(1, Ordering::Relaxed); }
    }
    #[test]
    fn pinned_lazy_instrument_defers_exit_and_merges_bus_notes_once_per_performance_tick() {
        let notes = Arc::new(crate::note_bus::NoteBus::new());
        let slot = notes.declare_instrument("player", "Player").unwrap();
        let frames = Arc::new(Mutex::new(Vec::new())); let exits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let make = { let frames = frames.clone(); let exits = exits.clone(); Rc::new(move || Box::new(Player { frames: frames.clone(), exits: exits.clone() }) as Box<dyn App>) };
        let mut app = LazyApp::new("player".into(), make, Arc::new(AudioBus::new()))
            .with_notes(notes.clone(), Some(notes.inbox_ref(slot)));
        assert!(app.supports_pad_lock(), "declared instruments are selectable without constructing them");
        assert!(app.instance.is_none());
        app.on_enter(); app.set_performance_active(true);
        notes.inbox(slot).unwrap().note_on(67, 80);
        let mut input = Input::default(); input.midi_keys.0[60] = 100;
        app.tick(&input); app.on_exit(); app.background_tick();
        assert_eq!(exits.load(Ordering::Relaxed), 0);
        assert_eq!(frames.lock().unwrap().len(), 1, "background work must not inject a bus-only tick between held keyboard frames");
        app.tick(&input);
        let last = *frames.lock().unwrap().last().unwrap();
        assert_eq!(last.midi_keys.0[60], 100); assert_eq!(last.midi_keys.0[67], 80);
        app.set_performance_active(false);
        assert_eq!(exits.load(Ordering::Relaxed), 1);
        app.background_tick();
        let last = *frames.lock().unwrap().last().unwrap();
        assert_eq!(last.midi_keys.0[60], 0); assert_eq!(last.midi_keys.0[67], 80);
    }
}

#[cfg(test)]
mod routing_lifecycle_tests {
    use super::*;
    use std::{cell::Cell,sync::atomic::AtomicUsize};
    struct TapApp{bus:Arc<AudioBus>,reads:Arc<AtomicUsize>}
    struct TapDsp{bus:Arc<AudioBus>,reads:Arc<AtomicUsize>}
    impl App for TapApp {
        fn tick(&mut self,_:&Input){}fn draw(&mut self,_:&mut FrameBuffer){}
        fn audio_processor(&mut self)->Option<Box<dyn AudioProcessor>>{Some(Box::new(TapDsp{bus:self.bus.clone(),reads:self.reads.clone()}))}
    }
    impl AudioProcessor for TapDsp{
        fn process(&mut self,out:&mut[f32],_:usize,_:f32){out.fill(0.);if let Some(source)=self.bus.get(0){if source.lock().unwrap().iter().any(|s|*s==0.25){self.reads.fetch_add(1,Ordering::Relaxed);}}}
    }
    struct Source;struct Tone;
    impl App for Source{fn tick(&mut self,_:&Input){}fn draw(&mut self,_:&mut FrameBuffer){}fn audio_processor(&mut self)->Option<Box<dyn AudioProcessor>>{Some(Box::new(Tone))}}
    impl AudioProcessor for Tone{fn process(&mut self,out:&mut[f32],_:usize,_:f32){out.fill(0.25);}}
    #[test]
    fn source_is_published_on_demand_and_sleeps_after_the_last_reader_closes(){
        let bus=Arc::new(AudioBus::new());bus.declare("source","Source");
        let builds=Rc::new(Cell::new(0));let count=builds.clone();
        let mut source=LazyApp::new("source".into(),Rc::new(move||{count.set(count.get()+1);Box::new(Source)}),bus.clone());
        let reads=Arc::new(AtomicUsize::new(0));let b=bus.clone();let r=reads.clone();
        let mut sink=LazyApp::new("scope".into(),Rc::new(move||Box::new(TapApp{bus:b.clone(),reads:r.clone()})),bus.clone());
        let engine=crate::audio::new_engine(Arc::new(crate::util::AtomicF32::new(1.)));
        engine.add(source.audio_processor().unwrap());engine.add(sink.audio_processor().unwrap());let mut out=[0.;64];
        sink.on_enter();engine.process(&mut out,2,48000.);assert_eq!(builds.get(),0);
        source.background_tick();engine.process(&mut out,2,48000.);assert_eq!(builds.get(),1);assert_eq!(reads.load(Ordering::Relaxed),1);
        sink.on_exit();sink.last_input=Some(Instant::now()-Duration::from_secs(6));sink.background_tick();
        std::thread::sleep(Duration::from_millis(550));source.background_tick();
        assert!(!source.enabled.load(Ordering::Acquire));engine.process(&mut out,2,48000.);assert!(out.iter().all(|s|*s==0.));
        assert!(bus.peek(0).unwrap().lock().unwrap().iter().all(|s|*s==0.));
        sink.on_enter();engine.process(&mut out,2,48000.);source.background_tick();engine.process(&mut out,2,48000.);
        assert_eq!(builds.get(),1,"reopening reuses source state");assert_eq!(reads.load(Ordering::Relaxed),2);
    }
}

#[cfg(test)]
mod live_scope_tests {
    use super::*;
    use crate::audio_bus::{ScopeReader, SCOPE_BIN};

    struct Sine;
    struct SineDsp(usize);
    impl App for Sine { fn tick(&mut self, _: &Input) {} fn draw(&mut self, _: &mut FrameBuffer) {} fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> { Some(Box::new(SineDsp(0))) } }
    impl AudioProcessor for SineDsp {
        fn process(&mut self, out: &mut [f32], channels: usize, _: f32) {
            for frame in out.chunks_mut(channels) { let v = 0.6 * (2.0 * std::f32::consts::PI * 330.0 * self.0 as f32 / 48_000.0).sin(); frame.fill(v); self.0 += 1; }
        }
    }

    fn lazy(bus: &Arc<AudioBus>) -> LazyApp {
        let mut app = LazyApp::new("sine".into(), Rc::new(|| Box::new(Sine) as Box<dyn App>), bus.clone()).with_scope("Sine");
        app.on_enter();
        app
    }

    #[test]
    fn a_real_app_through_its_runtime_wrapper_shows_up_on_its_tap_only_while_watched() {
        let bus = Arc::new(AudioBus::new());
        let mut app = lazy(&bus);
        let engine = crate::audio::new_engine(Arc::new(crate::util::AtomicF32::new(1.0)));
        engine.add(app.audio_processor().unwrap());
        let tap = bus.scope("Sine");
        let mut reader = ScopeReader::new(&tap);
        let mut out = [0.0f32; 1024];
        engine.process(&mut out, 2, 48_000.0);
        assert_eq!(tap.head(), 0, "unwatched: nothing recorded");
        for _ in 0..6 { tap.arm(); engine.process(&mut out, 2, 48_000.0); }
        let (lo, hi) = reader.drain(&tap).expect("watched: bins arrived");
        assert!((hi - 0.6).abs() < 0.02 && (lo + 0.6).abs() < 0.02, "the app's own output, before the mixer: {lo}..{hi}");
        assert_eq!(tap.head() as usize, 6 * 512 / SCOPE_BIN, "one bin per {SCOPE_BIN} frames");
    }

    #[test]
    fn the_wrapper_adds_no_allocation_to_the_audio_path_while_watched() {
        use crate::apps::studio::tests::alloc_guard;
        let bus = Arc::new(AudioBus::new());
        let mut app = lazy(&bus);
        let mut p = app.audio_processor().unwrap();
        let tap = bus.scope("Sine");
        let mut out = vec![0.0f32; 1024];
        p.process(&mut out, 2, 48_000.0); // first block builds nothing more: the app is already ensured below
        app.background_tick();
        tap.arm();
        let ((), n) = alloc_guard::count(|| { for _ in 0..100 { tap.arm(); p.process(&mut out, 2, 48_000.0); } });
        assert_eq!(n, 0, "DeferredProcessor with a watched tap made {n} allocator calls");
        assert!(tap.head() > 0, "and it did capture");
    }
}

#[cfg(test)]
mod stop_fade_tests {
    use super::*;
    struct Dc;
    struct DcDsp;
    impl AudioProcessor for DcDsp { fn process(&mut self, out: &mut [f32], _: usize, _: f32) { out.fill(0.5); } }
    impl App for Dc { fn tick(&mut self, _: &Input) {} fn draw(&mut self, _: &mut FrameBuffer) {} fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> { Some(Box::new(DcDsp)) } }

    struct Asker;
    impl App for Asker { fn tick(&mut self, _: &Input) { crate::app::request_stop(); } fn draw(&mut self, _: &mut FrameBuffer) {} fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> { Some(Box::new(DcDsp)) } }

    /// A STOP row in an app's own menu (`app::request_stop` from its tick) takes the same path as holding MIXER: the output
    /// fades to zero, the app is stopped, the toast names it, and the request does not linger for the next tick.
    #[test]
    fn a_stop_row_request_stops_the_app_like_the_mixer_hold() {
        let bus = Arc::new(AudioBus::new());
        let sound = bus.sound();
        let mut app = LazyApp::new("asker".into(), Rc::new(|| Box::new(Asker) as Box<dyn App>), bus);
        let mut p = app.audio_processor().unwrap();
        app.on_enter();
        let mut out = vec![0.0f32; 1024];
        p.process(&mut out, 2, 48_000.0);
        assert!(out.iter().all(|s| *s == 0.5));
        app.tick(&Input::default());
        assert!(app.is_stopped(), "the request stopped the app");
        assert_eq!(sound.toast().as_deref(), Some("STOPPED: ASKER"));
        assert!(!crate::app::take_stop_request(), "the request was used up");
        for _ in 0..4 { p.process(&mut out, 2, 48_000.0); }
        assert!(out.iter().all(|s| *s == 0.0), "silent after the fade");
    }

    /// STOP ramps the output to exact zero in ~20 ms with no step bigger than one ramp increment (no click), the app then
    /// sleeps, and touching it ramps the sound back up the same way.
    #[test]
    fn stop_and_restart_are_click_free_ramps_and_the_app_sleeps_in_between() {
        let bus = Arc::new(AudioBus::new());
        let mut app = LazyApp::new("dc".into(), Rc::new(|| Box::new(Dc) as Box<dyn App>), bus);
        let mut p = app.audio_processor().unwrap();
        app.on_enter();
        let mut out = vec![0.0f32; 1024];
        p.process(&mut out, 2, 48_000.0);
        assert!(out.iter().all(|s| *s == 0.5));
        let max_step = 0.5 / (0.02 * 48_000.0) * 1.01;
        app.stop_sound();
        let mut last = 0.5f32;
        let mut zero_at = None;
        for b in 0..4 {
            p.process(&mut out, 2, 48_000.0);
            for (i, f) in out.chunks(2).enumerate() {
                assert!((f[0] - last).abs() <= max_step, "a click of {} at block {b} frame {i}", (f[0] - last).abs());
                last = f[0];
                if f[0] == 0.0 && zero_at.is_none() { zero_at = Some(b * 512 + i); }
            }
        }
        assert!(zero_at.is_some_and(|z| (900..=1100).contains(&z)), "silent after {zero_at:?} frames, wanted about 960");
        app.background_tick();
        assert!(!app.enabled.load(Ordering::Acquire), "a stopped, faded app must sleep");
        assert!(app.is_stopped());
        let mut input = Input::default();
        input.midi_keys.0[60] = 100;
        app.tick(&input);
        app.background_tick();
        assert!(!app.is_stopped() && app.enabled.load(Ordering::Acquire));
        let mut last = 0.0f32;
        let mut trace = Vec::new();
        for _ in 0..6 {
            p.process(&mut out, 2, 48_000.0);
            for f in out.chunks(2) { assert!((f[0] - last).abs() <= max_step, "a click on the way back up"); last = f[0]; }
            trace.push((out[0], last));
        }
        assert!((last - 0.5).abs() < 1e-6, "the ramp back up ended at {last}, blocks (first, last): {trace:?}");
    }
}

/// Leaving an app that plays by itself (a started sequencer, scape, generator or loop) does not stop it; leaving one
/// that does not still fades out; what was held is let go either way.
#[cfg(test)]
mod self_running_leave_tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    struct Gen { on: Arc<AtomicBool>, keys_down: Arc<AtomicUsize> }
    struct GenDsp(Arc<AtomicBool>);
    impl AudioProcessor for GenDsp { fn process(&mut self, out: &mut [f32], _: usize, _: f32) { out.fill(if self.0.load(Ordering::Relaxed) { 0.25 } else { 0.0 }); } }
    impl App for Gen {
        fn tick(&mut self, i: &Input) { self.keys_down.store(i.midi_keys.0.iter().filter(|v| **v > 0).count(), Ordering::Relaxed); }
        fn draw(&mut self, _: &mut FrameBuffer) {}
        fn running(&self) -> Option<bool> { Some(self.on.load(Ordering::Relaxed)) }
        fn toggle_running(&mut self) { self.on.fetch_xor(true, Ordering::Relaxed); }
        fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> { Some(Box::new(GenDsp(self.on.clone()))) }
    }
    fn build(playing: bool) -> (LazyApp, Box<dyn AudioProcessor>, Arc<AtomicUsize>) {
        let on = Arc::new(AtomicBool::new(playing)); let keys = Arc::new(AtomicUsize::new(0));
        let make = { let (on, keys) = (on.clone(), keys.clone()); Rc::new(move || Box::new(Gen { on: on.clone(), keys_down: keys.clone() }) as Box<dyn App>) };
        let mut app = LazyApp::new("gen".into(), make, Arc::new(AudioBus::new()));
        let p = app.audio_processor().unwrap();
        (app, p, keys)
    }
    fn blocks(p: &mut Box<dyn AudioProcessor>, n: usize) -> f32 {
        let mut out = vec![0.0f32; 1024]; let mut peak = 0.0f32;
        for _ in 0..n { out.fill(0.0); p.process(&mut out, 2, 48_000.0); peak = out.iter().fold(0.0, |m, s| m.max(s.abs())); }
        peak
    }
    fn leave(app: &mut LazyApp) {
        let mut held = Input::default(); held.midi_keys.0[60] = 100;
        app.tick(&held);
        app.on_exit();
        std::thread::sleep(Duration::from_millis(80));
        app.background_tick();
    }
    #[test]
    fn a_started_generator_keeps_sounding_after_it_is_left_and_the_held_key_is_let_go() {
        let (mut app, mut p, keys) = build(true);
        app.on_enter(); blocks(&mut p, 4);
        leave(&mut app);
        assert_eq!(app.leave_blockers(), vec!["playing by itself"]);
        for _ in 0..40 { app.background_tick(); }
        assert!(blocks(&mut p, 200) > 0.2, "a running generator went quiet when it was left");
        assert!(!app.is_stopped());
        assert_eq!(keys.load(Ordering::Relaxed), 0, "the key held when the player left is still down");
    }
    #[test]
    fn the_same_app_not_started_fades_out_when_left_and_stop_still_silences_a_started_one() {
        let (mut app, mut p, _) = build(false);
        app.on_enter(); app.tick(&Input::default());
        leave(&mut app);
        blocks(&mut p, 100);
        assert!(app.is_stopped() && blocks(&mut p, 10) == 0.0, "an app that does not play by itself must still stop on leave");
        let (mut app, mut p, _) = build(true);
        app.on_enter(); leave(&mut app);
        assert!(blocks(&mut p, 100) > 0.2);
        app.stop_sound(); // MIXER hold
        blocks(&mut p, 100);
        assert!(blocks(&mut p, 10) == 0.0 && app.running() == Some(false), "STOP must end a self-running app and its transport");
    }
}
