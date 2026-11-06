//! Lazy application instance and demand-controlled DSP. Never constructs an
//! installed app merely to list its name or register its dormant audio slot.
use crate::app::{App, Input, SlintExtra, SystemRole};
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
}
impl LazyApp {
    pub fn new(id: String, make: Rc<dyn Fn() -> Box<dyn App>>, bus: Arc<AudioBus>) -> Self {
        Self { id, make, instance: None, processor: Arc::new(crate::util::primed_mutex(None)), enabled: Arc::new(AtomicBool::new(false)), screen_open: false, performance_active: false, last_input: None, bus, modbus: None, notes: None, inbox: None, view: Default::default(), delivering: false, outputs: Vec::new(), grid_client: false, studio: None, scope: None, gate: Arc::new(crate::audio_bus::SourceGate::new()) }
    }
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
            self.outputs=self.bus.owned_indices(&self.id);
            for i in first..self.bus.len(){if !self.outputs.contains(&i){self.outputs.push(i);}}
            for &i in &self.outputs { self.bus.attach_gate(i, &self.gate); }
            let publications=self.outputs.iter().filter(|i|!self.bus.is_claimed(**i)).map(|i|self.bus.register(self.bus.source_name(*i))).collect::<Vec<_>>();
            *self.processor.lock().unwrap() = app.audio_processor().map(|inner| if publications.is_empty(){inner}else{Box::new(PublishingProcessor{inner,publications}) as Box<dyn AudioProcessor>});
            self.instance = Some(app);
        }
        self.instance.as_mut().unwrap().as_mut()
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
        let needed = self.instance.as_ref().is_some_and(|app| requested || self.screen_open || self.performance_active || app.running() == Some(true) || app.needs_background_audio()
            || self.last_input.is_some_and(|t| t.elapsed() < Duration::from_secs(5)));
        if self.enabled.swap(needed, Ordering::AcqRel) && !needed {
            for index in self.outputs.clone() { if let Some(buffer) = self.bus.peek(index) { buffer.lock().unwrap().fill(0.0); } }
        }
    }
}
struct PublishingProcessor {inner:Box<dyn AudioProcessor>,publications:Vec<Arc<Mutex<Vec<f32>>>>}
impl AudioProcessor for PublishingProcessor {
    fn process(&mut self,out:&mut[f32],channels:usize,rate:f32){self.inner.process(out,channels,rate);if channels==0{return;}for buffer in &self.publications {if let Ok(mut b)=buffer.try_lock(){b.clear();b.extend(out.chunks(channels).map(|frame|frame.iter().sum::<f32>()/frame.len() as f32));}}}
}
struct DeferredProcessor { processor: Arc<Mutex<Option<Box<dyn AudioProcessor>>>>, enabled: Arc<AtomicBool>, scope: Option<(Arc<crate::audio_bus::ScopeTap>, crate::audio_bus::ScopeWriter)>, gate: Arc<crate::audio_bus::SourceGate>, gain: f32 }
impl AudioProcessor for DeferredProcessor {
    fn is_active(&self) -> bool { self.enabled.load(Ordering::Acquire) }
    fn process(&mut self, out: &mut [f32], channels: usize, rate: f32) {
        if !self.is_active() { out.fill(0.0); return; }
        match self.processor.try_lock() { Ok(mut g) => { if let Some(processor) = g.as_mut() { processor.process(out, channels, rate); } else { out.fill(0.0); } } Err(_) => out.fill(0.0) } // never wait for the UI thread building the app
        // The Patch map's live scope: atomics only, and nothing at all unless the map is watching.
        if let Some((tap, writer)) = self.scope.as_mut() { writer.push(tap, out, channels); }
        // The dry send: what the Mixer hears of this app. Applied here, after the app has published its raw output to the
        // audio bus, so closing it never changes what a cable carries. Ramped across the block so it does not click.
        let target = self.gate.dry();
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
    }
}
impl App for LazyApp {
    fn system_role(&self) -> Option<SystemRole> { match self.id.as_str() { "mixer" => Some(SystemRole::Mixer), "settings" => Some(SystemRole::Settings), _ => self.instance.as_ref().and_then(|a| a.system_role()) } }
    fn supports_pad_lock(&self) -> bool { self.inbox.is_some() || self.instance.as_ref().is_some_and(|a| a.supports_pad_lock()) }
    fn set_performance_active(&mut self, active: bool) {
        if self.performance_active == active { return; }
        self.performance_active = active;
        if active { self.ensure(); self.wake(); }
        else if !self.screen_open { if let Some(app) = self.instance.as_mut() { app.on_exit(); } }
        self.update_activity();
    }
    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> {
        self.instance.as_ref().and_then(|a| a.controller_settings())
    }
    fn controller_adjust(&mut self, index: usize, delta: i32) {
        self.ensure().controller_adjust(index, delta);
        self.wake();
    }
    fn controller_select(&mut self, index: usize) {
        self.ensure().controller_select(index);
    }
    fn instrument_settings(&self) -> Vec<crate::app::Setting> { self.instance.as_ref().map_or_else(Vec::new, |a| a.instrument_settings()) }
    fn instance_params(&self) -> Vec<crate::app::Param> { self.instance.as_ref().map_or_else(Vec::new, |a| a.instance_params()) }
    fn restore_params(&mut self, saved: &[crate::app::Param]) { self.ensure().restore_params(saved); self.wake(); }
    fn adjust_setting(&mut self, index: usize, delta: i32) { self.ensure().adjust_setting(index, delta); self.wake(); }
    fn play_surface(&self) -> bool { self.instance.as_ref().is_some_and(|a| a.play_surface()) }
    fn owns_shoulders(&self) -> bool { self.instance.as_ref().is_some_and(|a| a.owns_shoulders()) }
    fn play_column(&self) -> Option<crate::app::PlayColumn> { self.instance.as_ref().and_then(|a| a.play_column()) }
    // The wrapped app's own hint line (without this every override of `App::hint` was dead in the shell).
    fn hint(&self) -> String { self.instance.as_ref().map_or_else(|| crate::app::hints::LIST.to_string(), |a| a.hint()) }
    fn transport_action(&self) -> Option<&'static str> { self.instance.as_ref().and_then(|a| a.transport_action()) }
    fn running(&self) -> Option<bool> { self.instance.as_ref().and_then(|a| a.running()) }
    fn wants_fullscreen(&self) -> bool { self.instance.as_ref().is_some_and(|a| a.wants_fullscreen()) }
    fn grid_mode_label(&self) -> Option<&'static str> { self.instance.as_ref().and_then(|a| a.grid_mode_label()) }
    fn on_enter(&mut self) { self.screen_open = true; if !self.performance_active { self.ensure().on_enter(); } self.wake(); }
    fn take_jump(&mut self) -> Option<String> { self.instance.as_mut().and_then(|a| a.take_jump()) }
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool { self.ensure(); self.instance.as_mut().is_some_and(|a| a.set_audio_input(port, source)) }
    fn set_cv_lane(&mut self, lane: usize, spec: &crate::app::CvLaneSpec) -> bool { self.ensure(); self.instance.as_mut().is_some_and(|a| a.set_cv_lane(lane, spec)) }
    fn cv_lane_for(&self, target: usize) -> Option<(usize, crate::app::CvLaneSpec)> { self.instance.as_ref().and_then(|a| a.cv_lane_for(target)) }
    fn clear_cv_lane(&mut self, lane: usize) -> bool { self.instance.as_mut().is_some_and(|a| a.clear_cv_lane(lane)) }
    fn cv_lanes_for(&self, target: usize) -> Vec<(usize, crate::app::CvLaneSpec)> { self.instance.as_ref().map(|a| a.cv_lanes_for(target)).unwrap_or_default() }
    fn free_cv_lane(&self) -> Option<usize> { self.instance.as_ref().and_then(|a| a.free_cv_lane()) }
    fn on_exit(&mut self) { if let Some(app) = self.instance.as_mut() { if self.performance_active { app.on_performance_blur(); } else { app.on_exit(); } } self.screen_open = false; self.update_activity(); }
    fn tick(&mut self, input: &Input) { let input = self.with_bus_notes(input); self.delivering = false; self.ensure().tick(&input); self.wake(); }
    fn draw(&mut self, fb: &mut FrameBuffer) { self.ensure().draw(fb); }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> { Some(Box::new(DeferredProcessor { processor: Arc::clone(&self.processor), enabled: Arc::clone(&self.enabled), scope: self.scope.as_ref().map(|t| (Arc::clone(t), crate::audio_bus::ScopeWriter::new())), gate: Arc::clone(&self.gate), gain: 1.0 })) }
    fn toggle_running(&mut self) { self.ensure().toggle_running(); self.wake(); }
    fn toggle_grid_mode(&mut self) { self.ensure().toggle_grid_mode(); self.wake(); }
    fn background_tick(&mut self) {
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
    fn slint_pointer_pick(&mut self, x:f32, y:f32) { self.ensure().slint_pointer_pick(x,y); self.wake(); }
    fn grid_led_overlay(&self) -> [PadColor;16] { self.instance.as_ref().map_or([PadColor::Off;16], |a| a.grid_led_overlay()) }
    fn slint_rows(&self) -> Vec<(String,String,bool)> { self.instance.as_ref().map_or_else(Vec::new, |a| a.slint_rows()) }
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
