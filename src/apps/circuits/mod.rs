//! CIRCUITS: build a synth from the ground up, and let it age (`docs/CIRCUITS.md`). The app plays a patch of blocks:
//! `blocks` are small models of real circuits whose parts (`model`) are drawn from the unit's SERIAL, worn by AGE, moved
//! by TEMP and warmed up on their own thermal time constants; `graph` compiles a patch into a voice graph and swaps it in
//! with a crossfade; `engine` is the audio side; `collections` are the starter patches, `params` the control list and
//! `ui` the pages (PATCH, BLOCK, PLAY, ENV, WEAR), `discrete` the PARTS solver and `bench` its page (BENCH). This file is the app glue: input, the mixer, the buses and the patch
//! the screen is editing.

// Some model parts (rails, the discrete converter) and layout helpers are exercised by the tests and the M4 work only.
#![allow(dead_code)]

pub mod bench;
pub mod blocks;
pub mod blocks3;
pub mod blocks4;
pub mod blocks5;
pub mod blocks6;
pub mod blocks7;
pub mod blocks8;
pub mod blocks13;
pub mod blocks12;
pub mod blocks11;
pub mod blocks10;
pub mod blocks9;
pub mod collections;
pub mod discrete;
pub mod engine;
pub mod graph;
pub mod model;
pub mod params;
pub mod patch_view;
pub mod schem;
pub mod ui;

mod drama;
mod library;
#[cfg(test)]
mod blocks2_tests;
#[cfg(test)]
mod bench_tests;
#[cfg(test)]
mod blocks3_tests;
#[cfg(test)]
mod blocks4_tests;
#[cfg(test)]
mod blocks5_tests;
#[cfg(test)]
mod blocks6_tests;
#[cfg(test)]
mod blocks7_tests;
#[cfg(test)]
mod blocks8_tests;
#[cfg(test)]
mod blocks13_tests;
#[cfg(test)]
mod blocks12_tests;
#[cfg(test)]
mod blocks11_tests;
#[cfg(test)]
mod blocks10_tests;
#[cfg(test)]
mod blocks9_tests;
#[cfg(test)]
mod blocks_tests;
#[cfg(test)]
mod discrete_tests;
#[cfg(test)]
mod drama_tests;
#[cfg(test)]
mod finish_tests;
#[cfg(test)]
mod m4_tests;
#[cfg(test)]
mod model_tests;
#[cfg(test)]
mod patch_tests;
#[cfg(test)]
mod preset_tests;
#[cfg(test)]
mod tests;

use crate::app::{App, Input, Param, RowShape, ScreenExtra, SlintExtra};
use crate::apps::pedalboard::canvas::Canvas;
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::FrameBuffer;
use crate::mixer_bus::MixerBus;
use crate::modbus::{jack, ModBus, ModuleJacks, NoteEdge, TrigNote};
use crate::note_bus::{NoteBus, NoteInboxRef, NoteView};
use crate::util::AtomicF32;
use engine::*;
use graph::{compile, Handover, VOICE_BUDGET};
use params::*;
use std::sync::{Arc, Mutex};
use ui::{Frame, Ui, PAD_NOTES};

pub const ID: &str = "circuits";
pub const NAME: &str = "Circuits";

pub struct CircuitsApp {
    lib: Option<library::Library>,
    pending_wear: Vec<(usize, usize, f32)>,
    pub(crate) sh: Arc<Shared>,
    out: Arc<Mutex<Vec<f32>>>,
    mix: (Arc<AtomicF32>, Arc<AtomicF32>),
    cv: [Arc<AtomicF32>; N_EXT],
    jacks: ModuleJacks,
    inbox: Option<Arc<NoteInboxRef>>,
    view: NoteView,
    view_prev: [u8; 128],
    strikes_prev: [u8; 128],
    pub(crate) ui: Ui,
    canvas: Canvas,
    pad_held: [bool; 16],
    keys_prev: [u8; 128],
    touching: bool,
    taken: bool,
    ho: Arc<Handover>,
    coll: usize,
    keep_roles: Option<[f32; N_PINS]>,
}

impl CircuitsApp {
    pub fn new(modbus: Arc<ModBus>, bus: Arc<AudioBus>, mixer: Arc<MixerBus>, notes: Option<Arc<NoteBus>>) -> Self {
        let out = bus.register(NAME);
        let mix = mixer.register(NAME, &modbus);
        let cv: [Arc<AtomicF32>; N_EXT] = std::array::from_fn(|i| modbus.register(CV_IN[i]));
        let jacks = ModuleJacks::register(&modbus, NAME, jack::VOCT | jack::TRIG);
        let inbox = notes.and_then(|b| b.register_instrument(ID, NAME));
        CircuitsApp {
            lib: None,
            pending_wear: Vec::new(),
            sh: Arc::new(Shared::new()),
            out,
            mix,
            cv,
            jacks,
            inbox,
            view: NoteView::default(),
            view_prev: [0; 128],
            strikes_prev: [0; 128],
            ui: Ui::new(),
            canvas: Canvas::new(ui::W as usize, ui::H as usize),
            pad_held: [false; 16],
            keys_prev: [0; 128],
            touching: false,
            taken: false,
            ho: Handover::new(),
            coll: 0,
            keep_roles: None,
        }
    }

    pub fn shared(&self) -> Arc<Shared> {
        Arc::clone(&self.sh)
    }

    /// Collection changes and patch edits: compile off the audio thread, hand the graph over, free what comes back.
    pub(crate) fn sync_patch(&mut self) {
        while self.ho.drain_retired().is_some() {}
        let c = self.sh.pick(P_COLL).min(collections::count() - 1);
        let keep = self.keep_roles.take();
        if c != self.coll {
            self.coll = c;
            self.ui.patch = collections::build(c);
            self.ui.select(0);
            self.ui.dirty = true;
        }
        if self.ui.dirty {
            self.ui.dirty = false;
            let serial = self.sh.val(P_SERIAL) as u32;
            match compile(&self.ui.patch, serial, VOICE_BUDGET) {
                Ok(g) => {
                    self.ho.submit(g);
                    self.sh.load_patch(&self.ui.patch);
                    // wear a preset carries is put on after the patch is loaded, which clears the overrides of the last one
                    for (b, p, w) in std::mem::take(&mut self.pending_wear) {
                        self.sh.set_part_wear(b, p, Some(w));
                    }
                    if let Some(k) = keep {
                        // a role control saved away from its centre keeps its value; one at the centre follows the collection
                        for (r, v) in k.iter().enumerate() {
                            if (*v - DEFS[P_PIN + r].def).abs() > 1e-4 {
                                self.sh.set(P_PIN + r, *v);
                            }
                        }
                    }
                    self.ui.status.clear();
                }
                Err(e) => self.ui.status = e.to_uppercase(),
            }
        }
    }

    pub(crate) fn paint(&mut self) {
        let f = Frame { sh: &self.sh };
        self.ui.paint(&mut self.canvas, &f);
    }

    fn pads(&mut self, input: &Input) {
        for k in 0..16 {
            let held = input.grid[k];
            if held && !self.pad_held[k] {
                let p = input.pad_pressure[k];
                let vel = if p > 0.0 { (50.0 + p * 77.0) as u8 } else { 100 };
                self.ui.last_note = PAD_NOTES[k];
                self.sh.note_on(PAD_NOTES[k], vel.clamp(1, 127));
            } else if !held && self.pad_held[k] {
                self.sh.note_off(PAD_NOTES[k]);
            }
            self.pad_held[k] = held;
        }
    }

    fn keys(&mut self, input: &Input) {
        for n in 0..128 {
            let v = input.midi_keys.0[n];
            let was = self.keys_prev[n];
            if v > 0 && was == 0 {
                self.ui.last_note = n as u8;
                self.sh.note_on(n as u8, v);
            } else if v == 0 && was > 0 {
                self.sh.note_off(n as u8);
            }
            self.keys_prev[n] = v;
        }
        // notes another app plays on the bus
        if let Some(inbox) = self.inbox.clone() {
            inbox.poll(&mut self.view);
            for n in 0..128 {
                let (v, was) = (self.view.keys[n], self.view_prev[n]);
                let strike = self.view.strikes[n] != self.strikes_prev[n];
                if was > 0 && (v == 0 || strike) {
                    self.sh.note_off(n as u8);
                }
                if v > 0 && (was == 0 || strike) {
                    self.sh.note_on(n as u8, v);
                }
                self.view_prev[n] = v;
                self.strikes_prev[n] = self.view.strikes[n];
            }
        }
    }

    fn touch(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            if self.touching {
                self.ui.up(&self.sh);
            }
            self.touching = false;
        } else if !self.touching {
            self.touching = true;
            self.ui.down(&self.sh, x, y);
        } else {
            self.ui.moved(&self.sh, x, y);
        }
    }
}

impl App for CircuitsApp {
    fn presets(&mut self) -> Option<&mut dyn crate::app::PresetSource> {
        Some(self)
    }
    fn instance_params(&self) -> Vec<Param> {
        (0..N_PARAMS).map(|i| Param { label: DEFS[i].label.to_string(), value: show(i, self.sh.n(i)), norm: Some(self.sh.n(i)) }).collect()
    }
    fn restore_params(&mut self, saved: &[Param]) {
        for p in saved {
            let Some(n) = p.norm.filter(|n| n.is_finite()) else { continue };
            if let Some(i) = index_of(&p.label) {
                self.sh.set(i, n.clamp(0.0, 1.0));
            }
        }
        self.keep_roles = Some(std::array::from_fn(|r| self.sh.n(P_PIN + r)));
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        (0..N_PARAMS).map(|i| (DEFS[i].label.to_string(), show(i, self.sh.n(i)), false)).collect()
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        (0..N_PARAMS)
            .map(|i| match DEFS[i].kind {
                Kind::Pick(l) => RowShape::choice(self.sh.pick(i), l.len()),
                _ => RowShape::Slider(self.sh.n(i)),
            })
            .collect()
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if index < N_PARAMS {
            Ui::nudge(&self.sh, index, delta, false);
        }
    }
    fn slint_selected(&self) -> usize {
        self.ui.focus.min(N_PARAMS - 1)
    }
    fn reset_row(&mut self, row: usize) -> bool {
        if row >= N_PARAMS {
            return false;
        }
        self.sh.set(row, DEFS[row].def);
        true
    }
    fn hint(&self) -> String {
        if self.ui.page == ui::Page::Bench {
            "D-PAD PART  K2 FIELD, CLICK NEXT  R1 ADD  L1+R1 WRAP  K1 CLICK DELETE".to_string()
        } else {
            "K1 PAGE  D-PAD PICK  K2 VALUE, CLICK RESET  R1 COLD START  L1+R1 SERVICE".to_string()
        }
    }
    fn wants_fullscreen(&self) -> bool {
        true
    }
    fn needs_background_audio(&self) -> bool {
        self.sh.peak.get() > 0.0005 || self.sh.voices.load(std::sync::atomic::Ordering::Relaxed) > 0 || self.pad_held.iter().any(|h| *h)
    }
    fn silence(&mut self) {
        self.sh.panic.store(1, std::sync::atomic::Ordering::Relaxed);
    }
    fn tick(&mut self, input: &Input) {
        self.sync_patch();
        self.ui.sample_drift(&self.sh);
        self.pads(input);
        self.keys(input);
        let fine = input.shoulders[0];
        // BENCH has its own keys: R1 opens the parts tray and adds the part it points at, L1+R1 wraps the board, a K1
        // click deletes (it asks first), K2 changes the field in focus, a K2 click steps to the next field, and L1 with
        // a K2 click turns NAME on and off
        // L1 + R1 + a K2 click on any page: DRAMA's SAFE RESET
        let safe = input.shoulders[0] && input.shoulders[1] && input.knob2_press;
        if safe && self.sh.drama_on() {
            Ui::safe_reset(&self.sh);
        }
        let bench = self.ui.page == ui::Page::Bench;
        if input.shoulder_press[1] && bench {
            self.ui.bench_r1(&self.sh, fine);
        } else if input.shoulder_press[1] {
            if fine {
                Ui::service(&self.sh);
            } else {
                Ui::cold_start(&self.sh);
            }
        }
        if input.knob1_press && bench {
            self.ui.bench.adding = false;
            self.ui.bench.delete();
        }
        if input.dial1() != 0 {
            self.ui.next_page(input.dial1().signum());
        }
        if input.navigation_steps != 0 {
            self.ui.move_focus(input.navigation_steps.signum());
        }
        let bench = self.ui.page == ui::Page::Bench;
        if input.knob2 != 0 && bench {
            self.ui.turn_bench(&self.sh, input.knob2, fine);
        } else if input.knob2 != 0 {
            self.ui.turn(&self.sh, input.knob2, fine);
        }
        if safe {
        } else if input.knob2_press && bench && self.ui.bench.adding {
            self.ui.bench_r1(&self.sh, false);
        } else if input.knob2_press && bench && fine {
            self.ui.bench.naming = !self.ui.bench.naming;
        } else if input.knob2_press && bench {
            self.ui.bench.next_field();
        } else if input.knob2_press {
            self.ui.reset_focus(&self.sh);
        }
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        use crate::display::{HEIGHT, WIDTH};
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        self.paint();
        let c = &self.canvas;
        let px = (0..HEIGHT as i32).flat_map(|y| (0..WIDTH as i32).map(move |x| (x, y))).map(|(x, y)| {
            let (sx, sy) = (x * c.w / WIDTH as i32, y * c.h / HEIGHT as i32);
            let i = ((sy * c.w + sx) * 4) as usize;
            Pixel(Point::new(x, y), Rgb565::new(c.px[i] >> 3, c.px[i + 1] >> 2, c.px[i + 2] >> 3))
        });
        let _ = fb.draw_iter(px);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        self.paint();
        SlintExtra::Screen(ScreenExtra { frame_rgba: self.canvas.px.clone(), width: self.canvas.w as u32, height: self.canvas.h as u32 })
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.touch(x, y);
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        if self.taken {
            return None;
        }
        self.taken = true;
        Some(Box::new(Processor {
            sh: Arc::clone(&self.sh),
            engine: Box::new(Engine::with_handover(48_000.0, Arc::clone(&self.ho))),
            cv: self.cv.clone(),
            jacks: self.jacks.clone(),
            trig: TrigNote::new(),
            out: Arc::clone(&self.out),
            mix: (Arc::clone(&self.mix.0), Arc::clone(&self.mix.1)),
            master_prev: 0.0,
        }))
    }
}

/// The audio thread's half: the engine, the cables in, the Mixer fader and the audio bus.
pub struct Processor {
    sh: Arc<Shared>,
    engine: Box<Engine>,
    cv: [Arc<AtomicF32>; N_EXT],
    jacks: ModuleJacks,
    trig: TrigNote,
    out: Arc<Mutex<Vec<f32>>>,
    mix: (Arc<AtomicF32>, Arc<AtomicF32>),
    master_prev: f32,
}

impl AudioProcessor for Processor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, rate: f32) {
        buffer.fill(0.0);
        if channels == 0 || !rate.is_finite() || rate < 1000.0 {
            return;
        }
        for i in 0..N_EXT {
            let v = self.cv[i].get();
            self.sh.ext[i].set(if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 });
        }
        // V/Oct goes into the converter of every voice; a rising edge on Trig plays the last key struck while the gate is high
        self.sh.voct.set(self.jacks.semitones());
        let fired = self.jacks.poll_trig();
        self.trig.played(self.sh.last_note.load(std::sync::atomic::Ordering::Relaxed) as u8);
        for ev in self.trig.step(&self.jacks, fired, 0.0).into_iter().flatten() {
            match ev {
                NoteEdge::On(n) => self.engine.play(n, 100, true),
                NoteEdge::Off(n) => self.engine.play(n, 0, false),
            }
        }
        self.engine.process(&self.sh, buffer, channels, rate);
        // The audio bus carries the voice at its own level with the Mixer fader at unity; only the speaker feed has the fader.
        let frames = buffer.len() / channels;
        let master = (self.mix.0.get() + self.mix.1.get()).clamp(0.0, 2.0);
        let (from, step) = (self.master_prev, (master - self.master_prev) / frames.max(1) as f32);
        self.master_prev = master;
        let mut bus = self.out.try_lock().ok();
        if let Some(b) = bus.as_mut() {
            b.clear();
        }
        for (n, frame) in buffer.chunks_mut(channels).enumerate() {
            if let Some(b) = bus.as_mut() {
                let raw = if channels == 1 { frame[0] } else { (frame[0] + frame[1]) * 0.5 };
                b.push(if raw.is_finite() { raw } else { 0.0 });
            }
            let g = from + step * n as f32;
            for s in frame.iter_mut() {
                *s *= g;
            }
        }
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(CircuitsApp::new(ctx.get(), ctx.get(), ctx.get(), ctx.try_get()))
}
