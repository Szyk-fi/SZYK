//! EMCEE: a rap-flow generator with a voice that babbles the sound of the words, not the words.
//!
//! * `flow.rs`: sixteen styles (boom bap, old school, west-coast bounce, call and response, crunk, trap triplet,
//!   double time, chopper, sing-rap, mumble, drill, grime, multisyllabic, freestyle, robot, abstract) turn a seed
//!   and a handful of controls into a syllable pattern: where each syllable falls, how long and loud, its pitch
//!   contour, its vowel and consonants, where the breaths and ad-libs go. Same inputs, same flow.
//! * `voice.rs`: a formant synthesiser that speaks those syllables as vowel-and-consonant shapes, with speaking or
//!   sung pitch (key, scale, autotune-style glide), four voice types and a size knob, grit and fry, breaths,
//!   ad-lib shouts and a doubler. It has no text, no dictionary and no recordings.
//! * `engine.rs`: the controls and the audio-thread engine. It follows the project clock (or free-runs at its
//!   tempo) and publishes ten signal outputs: Trig, Accent, Gate, Breath, Phrase, Phrase End, Bar, Env, Pitch and
//!   Ad-lib, plus notes (the pitch contour, or a drum map) to any instrument over the note bus.
//! * `ui.rs`: the self-drawn 800x480 picture (Flow, Style, Voice, Out) and its touch zones.
//!
//! See docs/EMCEE.md.

pub mod engine;
pub mod flow;
pub mod ui;
pub mod voice;
#[cfg(test)]
mod tests;

use crate::app::{App, Input, Param, ScreenExtra, SlintExtra};
use crate::apps::pedalboard::canvas::Canvas;
use crate::audio::AudioProcessor;
use crate::clock::Clock;
use crate::display::FrameBuffer;
use crate::modbus::ModBus;
use crate::note_bus::{NoteBus, NoteOut, NoteRoute};
use engine::*;
use flow::*;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use ui::{Act, Frame, Hit, Ui, View, PH, PW};

pub const NAME: &str = "Emcee";
pub const ID: &str = "emcee";

struct Touch {
    hit: Option<Hit>,
    sy: f32,
    v0: f32,
    moved: bool,
}

pub struct EmceeApp {
    sh: Arc<Shared>,
    modbus: Arc<ModBus>,
    clock: Arc<Clock>,
    route: NoteRoute,
    notes: Option<NoteOut>,
    src: [usize; N_OUT],
    pat: Box<Pattern>,
    gp: GenParams,
    ui: Ui,
    canvas: Canvas,
    prev_pad: [bool; 16],
    touch: Option<Touch>,
    out_now: [f32; N_OUT],
    secs: f32,
    /// the Reseed gate input is declared as soon as the app exists; the audio engine takes the jack when it is built
    reseed: Option<crate::modbus::GateJack>,
}

impl EmceeApp {
    pub fn new(modbus: Arc<ModBus>, bus: Option<Arc<NoteBus>>, clock: Arc<Clock>) -> Self {
        let modbus_decl = Arc::clone(&modbus);
        let sh = Arc::new(Shared::new(&modbus));
        let src = OUT_NAMES.map(|n| modbus.declare_source(ID, n).expect("mod bus has room for Emcee"));
        let (route, notes) = NoteRoute::new(bus, NAME, ID, true);
        let gp = sh.gen_params();
        let mut pat = Box::new(Pattern::new());
        generate(&gp, &mut pat);
        EmceeApp { sh, modbus, clock, route, notes: Some(notes), src, pat, gp, ui: Ui::new(), canvas: Canvas::new(PW, PH), prev_pad: [false; 16], touch: None, out_now: [0.0; N_OUT], secs: 0.0, reseed: Some(crate::modbus::GateJack::register(&modbus_decl, MOD_IN[3])) }
    }

    pub fn shared(&self) -> Arc<Shared> {
        Arc::clone(&self.sh)
    }

    fn sync_pattern(&mut self) {
        let gp = self.sh.gen_params();
        if gp != self.gp {
            generate(&gp, &mut self.pat);
            self.gp = gp;
        }
    }

    /// Moves a control by `delta` steps (`coarse`: a bigger step).
    fn edit(&mut self, act: Act, delta: i32, coarse: bool) {
        if delta == 0 {
            return;
        }
        match act {
            Act::Param(p) => {
                let k = steps(p);
                let cur = self.sh.n(p);
                let new = match DEFS[p].kind {
                    Kind::Pick(_) => {
                        let i = self.sh.pick(p) as i32 + delta.signum() * if coarse { 2 } else { 1 };
                        i.clamp(0, k as i32 - 1) as f32 / (k - 1) as f32
                    }
                    Kind::Seed => {
                        let s = self.sh.seed() as i32 + delta * if coarse { 16 } else { 1 };
                        s.rem_euclid(1024) as f32 / 1023.0
                    }
                    _ => cur + delta as f32 * if coarse { 0.1 } else { 0.02 },
                };
                self.sh.set(p, new);
            }
            Act::Route => self.route.step(delta.signum()),
            Act::Mutate | Act::Regen => {}
        }
    }

    fn press(&mut self, act: Act) {
        match act {
            Act::Param(p) => match DEFS[p].kind {
                Kind::Pick(_) if matches!(p, P_SPEAK | P_SYNC) => {
                    let v = if self.sh.pick(p) == 1 { 0.0 } else { 1.0 };
                    self.sh.set(p, v);
                }
                _ => self.sh.set(p, DEFS[p].def),
            },
            Act::Mutate => {
                self.sh.mutate.fetch_add(1, Ordering::Relaxed);
            }
            Act::Regen => self.regen(),
            Act::Route => self.route.reset(),
        }
    }

    fn regen(&mut self) {
        // a new seed that depends on how many we have made, not on a clock: the same session replays the same way
        let n = self.sh.fired.load(Ordering::Relaxed).wrapping_add(self.sh.mutate.load(Ordering::Relaxed).wrapping_mul(131)).wrapping_add(self.sh.seed().wrapping_mul(2654435761));
        let seed = mix32(n ^ 0xE3CE) % 1024;
        self.sh.set(P_SEED, seed as f32 / 1023.0);
        self.sh.mutate.store(0, Ordering::Relaxed);
    }

    fn do_hit(&mut self, hit: Hit, t: Option<&mut Touch>) {
        match hit {
            Hit::Tab(v) => {
                self.ui.view = v;
                self.ui.cursor = 0;
            }
            Hit::Focus(a) => self.focus(a),
            Hit::Pick(p, i) => {
                let k = steps(p);
                self.sh.set(p, i as f32 / (k - 1).max(1) as f32);
                self.focus(Act::Param(p));
            }
            Hit::Dial(p) => {
                self.focus(Act::Param(p));
                if let Some(t) = t {
                    t.v0 = self.sh.n(p);
                }
            }
            Hit::Slide(p, x0, w) => {
                self.focus(Act::Param(p));
                if let Some(t) = t {
                    t.hit = Some(Hit::Slide(p, x0, w));
                }
            }
            Hit::Step(p, d) => {
                self.focus(Act::Param(p));
                self.edit(Act::Param(p), d, false);
            }
            Hit::RouteStep(d) => {
                self.focus(Act::Route);
                self.edit(Act::Route, d, false);
            }
            Hit::Mutate => self.press(Act::Mutate),
            Hit::Regen => self.press(Act::Regen),
            Hit::Toggle(p) => {
                self.focus(Act::Param(p));
                self.press(Act::Param(p));
            }
        }
    }

    fn focus(&mut self, a: Act) {
        if let Some(i) = self.ui.items.iter().position(|x| *x == a) {
            self.ui.cursor = i;
        }
    }

    fn touch_down(&mut self, x: f32, y: f32) {
        let hit = self.ui.hit(x, y).map(|z| z.hit);
        let mut t = Touch { hit, sy: y, v0: 0.0, moved: false };
        if let Some(h) = hit {
            self.do_hit(h, Some(&mut t));
            if let Hit::Slide(p, x0, w) = h {
                self.sh.set(p, (x - x0 as f32) / w.max(1) as f32);
            }
        }
        self.touch = Some(t);
    }

    fn touch_move(&mut self, x: f32, y: f32) {
        let Some(t) = self.touch.as_mut() else { return };
        match t.hit {
            Some(Hit::Dial(p)) => {
                if (y - t.sy).abs() > 2.0 {
                    t.moved = true;
                }
                let v = (t.v0 + (t.sy - y) / 170.0).clamp(0.0, 1.0);
                self.sh.set(p, v);
            }
            Some(Hit::Slide(p, x0, w)) => {
                self.sh.set(p, (x - x0 as f32) / w.max(1) as f32);
            }
            _ => {}
        }
    }

    fn view_hint(&self) -> &'static str {
        match self.ui.view {
            View::Flow => "PADS STYLE - UP/DOWN ROW - LEFT/RIGHT VALUE - L1+LEFT/RIGHT COARSE - SELECT MUTATE",
            View::Style => "PADS 1-16 PICK A STYLE - DPAD MOVES - R1 NEXT VIEW",
            View::Voice => "UP/DOWN ROW - LEFT/RIGHT VALUE - L1+LEFT/RIGHT COARSE - L1+SELECT RESET",
            View::Out => "UP/DOWN ROW - LEFT/RIGHT VALUE - ROUTE SENDS NOTES TO AN INSTRUMENT",
        }
    }

    fn read_outputs(&mut self) {
        for i in 0..N_OUT {
            self.out_now[i] = if OUT_IS_GATE[i] { self.modbus.take_source_peak(self.src[i]) } else { self.modbus.peek_source(self.src[i]) };
        }
        let o = self.out_now;
        self.ui.push_scope(&o);
    }

    fn paint(&mut self) {
        self.sync_pattern();
        let route = self.route.label();
        let frame = Frame { sh: &self.sh, pat: &self.pat, route, out: self.out_now, secs: self.secs };
        self.ui.paint(&mut self.canvas, &frame);
    }
}

impl App for EmceeApp {
    fn instance_params(&self) -> Vec<Param> {
        (0..N_PARAMS).map(|i| Param { label: DEFS[i].label.to_string(), value: show(i, self.sh.n(i)), norm: Some(self.sh.n(i)) }).collect()
    }
    fn restore_params(&mut self, saved: &[Param]) {
        for p in saved {
            let Some(i) = DEFS.iter().position(|d| d.label == p.label) else { continue };
            let Some(n) = p.norm.filter(|n| n.is_finite()) else { continue };
            self.sh.set(i, n);
        }
        self.sync_pattern();
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        // Plays first, like every note source, then the settings of the instrument it plays, then Emcee's own controls
        let mut r = vec![("Plays".to_string(), self.route.label(), false)];
        r.extend(self.route.settings().into_iter().map(|s| (format!("  {}", s.label), s.value, false)));
        r.extend((0..N_PARAMS).map(|i| (DEFS[i].label.to_string(), show(i, self.sh.n(i)), false)));
        r
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        use crate::app::RowShape;
        let rows = self.slint_rows();
        let lead = rows.len() - N_PARAMS;
        let labelled = self.route.labelled_shapes();
        let mut v: Vec<RowShape> = rows[..lead]
            .iter()
            .map(|(label, value, group)| labelled.iter().find(|(l, _)| l == label).map(|(_, s)| *s).unwrap_or_else(|| RowShape::from_text(value, *group)))
            .collect();
        for i in 0..N_PARAMS {
            let n = self.sh.n(i);
            v.push(match DEFS[i].kind {
                Kind::Pick(l) => RowShape::choice(self.sh.pick(i), l.len()),
                Kind::Amt | Kind::Bi | Kind::Ms | Kind::Seed => RowShape::Slider(if n.is_finite() { n.clamp(0.0, 1.0) } else { 0.0 }),
            });
        }
        v
    }
    fn hint(&self) -> String {
        self.view_hint().to_string()
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn wants_fullscreen(&self) -> bool {
        true
    }
    /// PLAY starts the project clock the flow follows (it is silent while the clock is stopped, unless SYNC is AUTO);
    /// STOP stops it again.
    fn running(&self) -> Option<bool> {
        Some(self.sh.state.load(Ordering::Relaxed) != 0)
    }
    fn toggle_running(&mut self) {
        self.clock.toggle();
    }
    fn needs_background_audio(&self) -> bool {
        self.sh.pick(P_NOTES) > 0 && self.route.route() != crate::note_bus::INTERNAL
    }
    fn tick(&mut self, input: &Input) {
        self.secs += 1.0 / 60.0;
        self.read_outputs();
        // pads pick the style
        for k in 0..16 {
            if input.grid[k] && !self.prev_pad[k] {
                self.sh.set(P_STYLE, k as f32 / (N_STYLES - 1) as f32);
            }
        }
        self.prev_pad = input.grid;
        if input.shoulder_press[1] {
            self.ui.view = self.ui.view.next();
            self.ui.cursor = 0;
        }
        if input.knob1_press {
            self.press(Act::Mutate);
        }
        if input.stick_click {
            self.press(Act::Regen);
        }
        let n = self.ui.items.len().max(1);
        if input.navigation_steps != 0 {
            if self.ui.view == View::Style {
                self.edit(Act::Param(P_STYLE), input.navigation_steps.signum() * 4, false);
            } else {
                self.ui.cursor = (self.ui.cursor as i32 + input.navigation_steps.signum()).clamp(0, n as i32 - 1) as usize;
            }
        }
        let act = self.ui.items.get(self.ui.cursor).copied().unwrap_or(Act::Param(P_STYLE));
        if input.dial2() != 0 {
            self.edit(act, input.dial2(), false);
        }
        if input.dial1() != 0 {
            self.edit(act, input.dial1(), true);
        }
        if input.knob2_press {
            self.press(act);
        }
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        use crate::display::{HEIGHT, WIDTH};
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        self.paint();
        let c = &self.canvas;
        let px = (0..HEIGHT as i32).flat_map(|y| (0..WIDTH as i32).map(move |x| (x, y))).map(|(x, y)| {
            let (sx, sy) = (x * PW as i32 / WIDTH as i32, y * PH as i32 / HEIGHT as i32);
            let i = ((sy * c.w + sx) * 4) as usize;
            Pixel(Point::new(x, y), Rgb565::new(c.px[i] >> 3, c.px[i + 1] >> 2, c.px[i + 2] >> 3))
        });
        let _ = fb.draw_iter(px);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        self.paint();
        SlintExtra::Screen(ScreenExtra { frame_rgba: self.canvas.px.clone(), width: PW as u32, height: PH as u32 })
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.touch = None;
        } else if self.touch.is_none() {
            self.touch_down(x, y);
        } else {
            self.touch_move(x, y);
        }
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        let notes = self.notes.take()?;
        Some(Box::new(Processor { p: Proc::new(Arc::clone(&self.sh), Arc::clone(&self.clock), Arc::clone(&self.modbus), self.src, notes, 48_000.0, self.reseed.take().unwrap_or_else(|| crate::modbus::GateJack::register(&self.modbus, MOD_IN[3]))) }))
    }
}

struct Processor {
    p: Proc,
}

impl AudioProcessor for Processor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        self.p.process(buffer, channels, sample_rate);
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(EmceeApp::new(ctx.get(), ctx.try_get(), Clock::shared()))
}
