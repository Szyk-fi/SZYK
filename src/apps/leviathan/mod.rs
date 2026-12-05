//! LEVIATHAN: gigantic cinematic low end, the kind that fills a theatre or a stage. Trailer braams, sub drops, risers
//! into impacts and huge sustained beds.
//!
//! Every note is five layers (`engine.rs`): a pure SUB with its own pitch fall and an 808 boom mode, a BRAAM of 7-16
//! detuned band-limited saws through a slowly opening ladder filter and vowel formants (the brass bark), GRIT (driven,
//! folded and high-passed so small speakers hear it), AIR (a noise swell) and an IMPACT (a falling sine thump and a
//! noise crack). A riser (a time-reversed swell of noise and a rising tone) can lead into a hit: the stick click starts
//! one that lands on a hit, and the SCORE starts one before each of its chord changes.
//!
//! The master is built to be loud and safe in a big room: the reverb never hears the sub, everything under the
//! crossover (120 Hz) is mono, an eight-pole high-pass at Floor (20-40 Hz) keeps infrasound off the speakers, then a
//! DC blocker, a glue compressor and a true-peak look-ahead limiter at -1 dBTP.
//!
//! Playing it:
//! - Pads: notes of Root's scale (bottom-left lowest, `pad_order`). Pressure opens the filter and grows Size.
//! - Routed notes (any sequencer, a keyboard) play it the same way; V/Oct, Trig and Level jacks as every voice here.
//! - L1: DROP. Every sounding note falls by Drop octaves over Fall time (it stops at Floor).
//! - Stick click: PRE-ROLL. A riser of Rise length that lands on a hit of the last note.
//! - Stick: pushes Dread (left/right) and Size (up/down) while held.
//! - Platter (Platter = TAPE): the motor turns it at 33 1/3 rpm and the platter is the tape: a hand slowing it lowers
//!   every pitch by exactly the speed ratio, a stop is a tape stop, a push speeds it up (to x2).
//! - SCORE on: hold a pad (or a note) and an eight-step progression plays from it by itself.
//!
//! Not the same thing as Tectonic (a mono bass of slow drifting modulators): Leviathan is polyphonic, layered for
//! hits and beds, and its point is size and safety in a room.

pub mod dsp;
pub mod engine;
pub mod params;
pub mod presets;
pub mod slide;
#[cfg(test)]
mod tests;

use crate::app::play_kit::PlayHost;
use crate::app::{App, Input, SlintExtra};
use crate::apps::szyk_kit::{draw_menu, fill, small, szyk_host_methods, title, Host, Params};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::platter::{Motor, Reading, RPM_33F};
use crate::ui_kit::slide_kit::{Live, Slide};
use crate::util::AtomicF32;
use embedded_graphics::pixelcolor::Rgb565;
use engine::*;
use params::*;
use std::sync::Arc;

pub const NAME: &str = "Leviathan";
/// The settings that also get a modulation input ("Leviathan: Size" ...): the five macros.
const CV: [usize; 5] = [SIZE, DREAD, IMPACT, RISE, DROP];
/// What the menu selects when the app opens: Size.
const MAIN: [usize; 2] = [DREAD, SIZE];
/// The motor's torque on the TAPE platter, mN m: a slipmat, so a hand easily slows it and it comes back to speed in
/// about a second when let go.
const TAPE_TORQUE: f32 = 1.2;

const BG: Rgb565 = Rgb565::new(0, 2, 3);
const INK: Rgb565 = Rgb565::new(28, 59, 30);
const DIM: Rgb565 = Rgb565::new(11, 36, 20);

/// The slide's view of the settings: the shared `Params`, with the named choices stepped.
pub struct LevHost<'a>(pub &'a Params);

impl PlayHost for LevHost<'_> {
    fn kit_control_count(&self) -> usize {
        self.0.len()
    }
    fn kit_label(&self, i: usize) -> String {
        self.0.label(i).to_string()
    }
    fn kit_value(&self, i: usize) -> String {
        self.0.text(i)
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        Some(self.0.norm(i))
    }
    fn kit_stepped(&self, i: usize) -> bool {
        stepped(i)
    }
    fn kit_steps(&self, i: usize) -> usize {
        steps(i)
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        self.0.nudge(i, delta);
    }
    fn kit_reset(&mut self, i: usize) {
        self.0.reset(i);
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        self.0.set_norm(i, v);
    }
}

/// The platter as the tape: the speed against 33 1/3 rpm, held at exactly 1 while nobody touches it and it is turning
/// at speed (so the motor's small ripple never wobbles the pitch), and followed exactly from the first touch until it
/// is back at speed.
#[derive(Clone, Copy, Debug)]
pub struct Tape {
    pub following: bool,
    pub ratio: f32,
}

impl Tape {
    pub fn new() -> Tape {
        Tape { following: false, ratio: 1.0 }
    }
    pub fn step(&mut self, r: &Reading) -> f32 {
        if !r.present {
            self.following = false;
            self.ratio = 1.0;
            return 1.0;
        }
        let measured = (r.rpm() / RPM_33F).clamp(0.0, 2.0);
        if r.touched {
            self.following = true;
        } else if (measured - 1.0).abs() < 0.02 {
            self.following = false;
        }
        self.ratio = if self.following { measured } else { 1.0 };
        self.ratio
    }
}

pub struct LeviathanApp {
    pub host: Host,
    pub slide: Option<Slide>,
    pub speed: Arc<AtomicF32>,
    tape: Tape,
    motor: Motor,
}

impl LeviathanApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        let host = Host::new(NAME, &DEFS, &CV, SCOPE_LEN, &modbus, &mixer, &bus);
        // what the screens show before the audio thread has run: the tape at speed, the score stopped
        host.scope[S_SPEED].set(1.0);
        host.scope[S_STEP].set(-1.0);
        Self { host, slide: Some(Slide::new(&slide::SPEC)), speed: Arc::new(AtomicF32::new(1.0)), tape: Tape::new(), motor: Motor::spin(RPM_33F, TAPE_TORQUE) }
    }

    fn slide_live(&self) -> Live {
        let s = &self.host.scope;
        let m = |name: &str, i: usize| (name.to_string(), s[i].get());
        Live {
            meters: vec![m("Level", S_LEVEL), m("Glue", S_GLUE), m("Limit", S_LIMIT), m("Peak", S_PEAK), m("Riser", S_RISER), m("Step", S_STEP), m("Voices", S_VOICES), m("Speed", S_SPEED), m("SubHz", S_SUBHZ), m("Fenv", S_FENV), m("Low", S_LOW), m("High", S_HIGH), m("Side", S_SIDE)],
            lanes: vec![(0..WAVE).map(|k| s[S_WAVE + k].get()).collect(), (0..6).map(|k| s[S_LAYERS + k].get()).collect()],
            status: if self.host.params.get(SCORE) >= 0.5 { "SCORE".into() } else { String::new() },
            ..Default::default()
        }
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn PlayHost) -> R) -> R {
        f(&mut LevHost(&self.host.params))
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }

    /// The platter, every frame: the motor's command and the tape speed for the audio thread.
    fn platter_tick(&mut self, r: &Reading) {
        let tape = self.host.params.get(PLATTER) >= 0.5;
        if tape {
            self.motor = Motor::spin(RPM_33F, TAPE_TORQUE);
            self.speed.set(self.tape.step(r));
        } else {
            self.motor = Motor::OFF;
            self.tape = Tape::new();
            self.speed.set(1.0);
        }
    }
}

impl App for LeviathanApp {
    szyk_host_methods!();

    fn wants_fullscreen(&self) -> bool {
        self.slide.is_some()
    }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        self.slide.as_ref().map(|s| s.spec.wide)
    }
    fn wide_modal(&self) -> bool {
        self.slide.is_some()
    }
    /// The platter is the instrument's tape, never a value knob, so the app always answers for it while the slide is up.
    fn platter(&self) -> Option<Motor> {
        self.slide.as_ref().map(|_| self.motor)
    }
    fn paint_window(&mut self, _view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        let live = self.slide_live();
        match self.slide.take() {
            Some(s) => {
                let out = self.slide_with(|h| s.paint(&*h, live));
                self.slide = Some(s);
                out
            }
            None => Vec::new(),
        }
    }
    fn slint_pointer_wide(&mut self, x: f32, y: f32, _view_x: f32) -> bool {
        match self.slide.take() {
            Some(mut s) => {
                let r = self.slide_with(|h| s.pointer(h, x, y));
                self.slide = Some(s);
                r
            }
            None => false,
        }
    }

    fn tick(&mut self, input: &Input) {
        self.platter_tick(&input.platter);
        if let Some(mut s) = self.slide.take() {
            // The slide has the dials, R1 and the D-pad; L1 stays the app's (DROP) and the platter is the tape, so the
            // slide is shown neither.
            let mut own = Slide::strip(input);
            own.shoulders[0] = input.shoulders[0];
            self.host.menu = false;
            self.host.tick(&own, MAIN);
            let mut si = input.clone();
            si.platter = Reading::default();
            si.shoulders[0] = false;
            s.tick(&mut LevHost(&self.host.params), &si);
            self.slide = Some(s);
            return;
        }
        self.host.tick(input, MAIN);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        SlintExtra::None
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(Processor::new(self.host.audio(), Arc::clone(&self.speed))))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, INK, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, INK);
        let p = &self.host.params;
        small(fb, &format!("Size {}  Dread {}  Impact {}  Rise {}  Drop {}", p.text(SIZE), p.text(DREAD), p.text(IMPACT), p.text(RISE), p.text(DROP)), 20, 56, DIM);
        let s = &self.host.scope;
        for k in 0..6 {
            let v = (s[S_LAYERS + k].get() * 2.0).sqrt().min(1.0);
            fill(fb, 20, 80 + k as i32 * 30, 300, 20, Rgb565::new(2, 6, 5));
            fill(fb, 20, 80 + k as i32 * 30, (300.0 * v) as u32, 20, INK);
        }
        small(fb, &format!("Tape x{:.2}   Voices {:.0}", s[S_SPEED].get(), s[S_VOICES].get()), 360, 96, DIM);
        small(fb, "Pads: notes   L1: drop   Stick click: riser into a hit   R1: menu", 20, 328, DIM);
        small(fb, "Hold a pad with Score on: the progression plays by itself", 20, 344, DIM);
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(LeviathanApp::new(ctx.get(), ctx.get(), ctx.get()))
}
