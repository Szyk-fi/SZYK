//! FLOCK: a flock of birds, each one a stream of sound grains.
//!
//! Up to 24 birds fly in a square by the three flocking rules (stay close, steer the same way, keep a little
//! apart). Each bird sings short sine grains: how high it flies is its pitch (snapped to a minor pentatonic
//! scale over three octaves), how fast it flies is how often and how loud it sings, and left to right is where
//! it sits between the two speakers. A tight flock is a tone, a scattered one is a cloud.
//!
//! The grains are sine bursts under a Hann window, made here; nothing is sampled. (It does not record: the
//! Level jack is a VCA, not an audio input.)
//!
//! As a ROVE app:
//! - The 4 x 4 pads are 16 places in the square. A held pad calls the flock there, harder for more pressure,
//!   and lets it sing: the flock is heard while a pad or a routed note is held and fades when let go.
//! - Routed notes: the lowest held note is the bottom of the scale instead of Root.
//! - Settings: Root, Birds, Cohesion (how strongly they flock rather than wander), Grain (length), Lift (where
//!   in the square, low to high, the flock likes to be). Opens with Cohesion selected.
//!   The stick pushes Cohesion (X) and Lift (Y).
//! - L1: freeze (the birds hang where they are and keep singing). Stick click: scatter them.
//! - R1 opens the menu. Notes, mixer channel, audio bus, jacks and modulation come from `szyk_kit`.

use super::szyk_kit::{capture, draw_menu, fill, scene, show_percent, small, strip_wave, szyk_host_methods, title, Audio, Host, ParamDef, RoveSynth};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::Arc;

const NAME: &str = "Flock";
const BIRDS: usize = 24;

const P_ROOT: usize = 0;
const P_BIRDS: usize = 1;
const P_COHESION: usize = 2;
const P_GRAIN: usize = 3;
const P_LIFT: usize = 4;
fn show_count(v: f32) -> String {
    format!("{v:.0}")
}
static DEFS: [ParamDef; 5] = [
    ParamDef { label: "Root", lo: 24.0, hi: 72.0, default: 45.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Birds", lo: 2.0, hi: BIRDS as f32, default: 16.0, step: 1.0, show: show_count },
    ParamDef { label: "Cohesion", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Grain", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "Lift", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
];

// `host.scope`: per bird x, y, vx, vy, then:
const S_SING: usize = BIRDS * 4; // ..+BIRDS: how loud each bird's grain is right now
const S_OUT: usize = S_SING + BIRDS; // ..+64
const S_COUNT: usize = S_OUT + 64;
const S_FROZEN: usize = S_COUNT + 1;
const S_HEARD: usize = S_COUNT + 2;
const S_LEVEL: usize = S_COUNT + 3;

const BG: Rgb565 = Rgb565::new(1, 3, 6);
const TITLE: Rgb565 = Rgb565::new(20, 48, 31);
const DIM: Rgb565 = Rgb565::new(9, 24, 18);

pub struct FlockApp {
    host: Host,
    /// The slide (`flock_slide.rs`, the "Murmuration" look); `None`: the Szyk panel and its menu.
    slide: Option<crate::ui_kit::slide_kit::Slide>,
}

impl FlockApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        Self { host: Host::new(NAME, &DEFS, &[P_COHESION, P_LIFT], S_LEVEL + 1, &modbus, &mixer, &bus), slide: Some(crate::ui_kit::slide_kit::Slide::new(&super::flock_slide::SPEC)) }
    }

    /// What the slide's pictures read besides the settings: the birds (x, y, how loud each sings), the pads, the
    /// sound, the count and the state.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let sc = &self.host.scope;
        let count = (sc[S_COUNT].get() as usize).min(BIRDS);
        let xs: Vec<f32> = (0..count).map(|b| sc[b * 4].get()).collect();
        let ys: Vec<f32> = (0..count).map(|b| sc[b * 4 + 1].get()).collect();
        let sing: Vec<f32> = (0..count).map(|b| sc[S_SING + b].get()).collect();
        let pads: Vec<f32> = self.host.surface.controls().pads.to_vec();
        let trace: Vec<f32> = (0..64).map(|i| sc[S_OUT + i].get()).collect();
        let meters = vec![("Count".into(), count as f32), ("Frozen".into(), sc[S_FROZEN].get()), ("Heard".into(), sc[S_HEARD].get()), ("Level".into(), sc[S_LEVEL].get())];
        crate::ui_kit::slide_kit::Live { meters, lanes: vec![xs, ys, sing, pads], trace, ..Default::default() }
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn crate::app::play_kit::PlayHost) -> R) -> R {
        f(&mut crate::ui_kit::slide_kit::ParamsHost(&self.host.params))
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }
}

/// The square on the panel: 250 units a side, like the pads.
fn place(x: f32, y: f32) -> (f32, f32) {
    (135.0 + x * 250.0, 6.0 + y * 250.0)
}

impl App for FlockApp {
    szyk_host_methods!();

    crate::slide_app_hooks!();

    fn tick(&mut self, input: &Input) {
        if let Some(mut s) = self.slide.take() {
            self.host.tick_slide(input, [P_ROOT, P_COHESION], &mut s);
            self.slide = Some(s);
            return;
        }
        self.host.tick(input, [P_ROOT, P_COHESION]);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        if self.host.menu {
            return SlintExtra::None;
        }
        let pads = self.host.surface.controls().pads;
        let scope = &self.host.scope;
        let count = (scope[S_COUNT].get() as usize).min(BIRDS);
        // The square, and the 15 pitch lines the birds snap to (low at the bottom).
        let mut field = String::from("M 135 6 L 385 6 L 385 256 L 135 256 Z ");
        for i in 1..16 {
            field.push_str(&format!("M 135 {y:.1} l 5 0 M 380 {y:.1} l 5 0 ", y = 6.0 + i as f32 * 250.0 / 16.0));
        }
        // Each bird: a short stroke along its heading. The singing ones are drawn again in the second colour.
        let (mut birds, mut singing, mut marks) = (String::new(), String::new(), Vec::<f32>::new());
        for b in 0..count {
            let (x, y) = place(scope[b * 4].get(), scope[b * 4 + 1].get());
            let (vx, vy) = (scope[b * 4 + 2].get(), scope[b * 4 + 3].get());
            let speed = (vx * vx + vy * vy).sqrt().max(1e-4);
            let (dx, dy) = (vx / speed * 7.0, vy / speed * 7.0);
            let stroke = format!("M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} M {:.1} {:.1} L {:.1} {:.1} ", x - dx - dy * 0.5, y - dy + dx * 0.5, x + dx, y + dy, x - dx + dy * 0.5, y - dy - dx * 0.5, x - dx, y - dy, x + dx, y + dy);
            let loud = scope[S_SING + b].get();
            if loud > 0.05 {
                singing.push_str(&stroke);
            } else {
                birds.push_str(&stroke);
            }
        }
        for (i, p) in pads.iter().enumerate() {
            if *p > 0.02 {
                let (x, y) = place((i % 4) as f32 * 0.25 + 0.125, (i / 4) as f32 * 0.25 + 0.125);
                marks.extend([x, y, 4.0 + 3.0 * p, 2.0]);
            }
        }
        let out: Vec<f32> = (0..64).map(|i| scope[S_OUT + i].get()).collect();
        let heard = scope[S_HEARD].get() > 0.5;
        SlintExtra::Szyk(self.host.dress(scene(
            6,
            "FLOCK",
            &format!("GRAIN FLOCK \u{B7} {count} BIRDS"),
            if scope[S_FROZEN].get() > 0.5 { "FROZEN" } else if heard { "SINGING" } else { "FLYING" },
            heard,
            scope[S_LEVEL].get(),
            vec![self.host.params.dial(P_ROOT, false), self.host.params.dial(P_COHESION, true), self.host.params.dial(P_GRAIN, false), self.host.params.dial(P_LIFT, false)],
            [field, birds, singing, strip_wave(&out)],
            pads,
            marks,
            "THE SUM OF THE GRAINS",
            "PADS call + sing   STICK cohesion / lift   L1 freeze   CLICK scatter   R1 menu",
        )))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(FlockProcessor { audio: self.host.audio(), engine: engine::Flock::new(48_000.0), rate: 0.0 }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        small(fb, &format!("Root {}   Cohesion {}", self.host.params.text(P_ROOT), self.host.params.text(P_COHESION)), 20, 56, DIM);
        let count = (self.host.scope[S_COUNT].get() as usize).min(BIRDS);
        for b in 0..count {
            let (x, y) = (self.host.scope[b * 4].get(), self.host.scope[b * 4 + 1].get());
            fill(fb, 200 + (x * 240.0) as i32, 76 + (y * 240.0) as i32, 5, 5, TITLE);
        }
        small(fb, "Pads: call the flock there and let it sing.  Stick: cohesion / lift", 20, 328, DIM);
        small(fb, "L1: freeze   Stick click: scatter   R1: menu", 20, 344, DIM);
    }
}

struct FlockProcessor {
    audio: Audio,
    engine: engine::Flock,
    rate: f32,
}

impl AudioProcessor for FlockProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine = engine::Flock::new(sample_rate); // plain struct, no heap
            self.rate = sample_rate;
        }
        let c = self.audio.controls((P_COHESION, Some(0)), (P_LIFT, Some(1)));
        let root = crate::song_key::pad_root(self.audio.params.get(P_ROOT) as u8);
        self.audio.key_edges(root, |_, _| {});
        let note = self.audio.lowest_held();
        let heard = note.is_some() || c.pads.iter().any(|p| *p > 0.02);
        self.engine.set(note.unwrap_or(root) as f32 + self.audio.transpose(), self.audio.params.get(P_BIRDS) as usize, self.audio.params.norm(P_GRAIN), heard);
        self.engine.set_controls(&c);
        self.engine.render(buffer, channels);
        let scope = &self.audio.scope;
        self.engine.publish(&scope[..S_OUT]);
        capture(&scope[S_OUT..S_OUT + 64], buffer, channels, 8);
        scope[S_COUNT].set(self.audio.params.get(P_BIRDS));
        scope[S_FROZEN].set(if c.l1 { 1.0 } else { 0.0 });
        scope[S_HEARD].set(if heard { 1.0 } else { 0.0 });
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, RoveSynth, PAD_SCALE};
    use super::BIRDS;
    use crate::util::AtomicF32;

    #[derive(Clone, Copy, Default)]
    struct Bird {
        x: f32,
        y: f32,
        vx: f32,
        vy: f32,
        /// The grain being sung: where in it (0..1, 1 = none), its length in samples, its pitch step per
        /// sample, its loudness, and the oscillator's phase. `wait` is the samples left until the next one.
        at: f32,
        step: f32,
        turn: f32,
        loud: f32,
        phase: f32,
        wait: f32,
        pan: f32,
    }

    pub struct Flock {
        sr: f32,
        birds: [Bird; BIRDS],
        count: usize,
        pitch: f32,
        grain: f32,
        heard: bool,
        env: f32,
        cohesion: f32,
        lift: f32,
        frozen: bool,
        scatter: bool,
        /// Seconds left of a fright: after a scatter the birds forget the flock for half a second.
        startled: f32,
        pads: [f32; 16],
        rng: Rng,
    }

    impl Flock {
        pub fn new(sr: f32) -> Self {
            let mut rng = Rng(0x1F2E_3D4C);
            let mut birds = [Bird::default(); BIRDS];
            for b in birds.iter_mut() {
                *b = Bird { x: 0.5 + 0.3 * rng.bipolar(), y: 0.5 + 0.3 * rng.bipolar(), vx: 0.2 * rng.bipolar(), vy: 0.2 * rng.bipolar(), at: 1.0, wait: sr * 0.2 * (1.0 + rng.bipolar()), ..Bird::default() };
            }
            Self { sr, birds, count: 16, pitch: 45.0, grain: 0.4, heard: false, env: 0.0, cohesion: 0.6, lift: 0.5, frozen: false, scatter: false, startled: 0.0, pads: [0.0; 16], rng }
        }

        /// The bottom of the scale (a note number), how many birds, the grain length 0..1, and whether it is heard.
        pub fn set(&mut self, pitch: f32, count: usize, grain: f32, heard: bool) {
            self.pitch = pitch;
            self.count = count.clamp(1, BIRDS);
            self.grain = grain;
            self.heard = heard;
        }

        /// Per bird x, y, vx, vy, then per bird how loud its grain is now.
        pub fn publish(&self, out: &[AtomicF32]) {
            for (b, bird) in self.birds.iter().enumerate() {
                out[b * 4].set(bird.x);
                out[b * 4 + 1].set(bird.y);
                out[b * 4 + 2].set(bird.vx);
                out[b * 4 + 3].set(bird.vy);
                let window = if bird.at < 1.0 { 0.5 - 0.5 * sin01(bird.at + 0.25) } else { 0.0 };
                out[BIRDS * 4 + b].set(if b < self.count { window * bird.loud } else { 0.0 });
            }
        }

        /// One step of the flight, `dt` seconds long.
        fn fly(&mut self, dt: f32) {
            let n = self.count;
            let snapshot = self.birds;
            if self.scatter {
                self.startled = 0.5;
            }
            let cohesion = if self.startled > 0.0 { 0.0 } else { self.cohesion };
            self.startled = (self.startled - dt).max(0.0);
            for i in 0..n {
                let me = snapshot[i];
                let (mut cx, mut cy, mut ax, mut ay, mut sx, mut sy, mut near) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0f32);
                for (j, other) in snapshot.iter().enumerate().take(n) {
                    if i == j {
                        continue;
                    }
                    let (dx, dy) = (other.x - me.x, other.y - me.y);
                    let d2 = dx * dx + dy * dy;
                    if d2 < 0.16 {
                        cx += other.x;
                        cy += other.y;
                        ax += other.vx;
                        ay += other.vy;
                        near += 1.0;
                        if d2 < 0.0081 {
                            let d = libm::sqrtf(d2).max(0.004);
                            sx -= dx / d * (0.09 - d);
                            sy -= dy / d * (0.09 - d);
                        }
                    }
                }
                let (mut fx, mut fy) = (0.0, 0.0);
                if near > 0.0 {
                    // Towards the middle of the neighbours, and towards their heading.
                    fx += (cx / near - me.x) * 2.2 * cohesion + (ax / near - me.vx) * 1.2 * cohesion;
                    fy += (cy / near - me.y) * 2.2 * cohesion + (ay / near - me.vy) * 1.2 * cohesion;
                }
                fx += sx * 160.0;
                fy += sy * 160.0;
                // A held pad pulls, by its pressure, and the pull does not blow up close to it.
                for (p, pressure) in self.pads.iter().enumerate() {
                    if *pressure > 0.02 {
                        let (dx, dy) = ((p % 4) as f32 * 0.25 + 0.125 - me.x, (p / 4) as f32 * 0.25 + 0.125 - me.y);
                        let d = libm::sqrtf(dx * dx + dy * dy) + 0.08;
                        fx += dx / d * pressure * 1.6;
                        fy += dy / d * pressure * 1.6;
                    }
                }
                // Lift is a height the flock leans towards; the rest is each bird's own wandering.
                fy += ((1.0 - self.lift) - me.y) * 0.5;
                let wander = 0.9 * (1.0 - 0.8 * self.cohesion);
                fx += self.rng.bipolar() * wander;
                fy += self.rng.bipolar() * wander;
                // The walls push back from 8% in.
                fx += (0.08 - me.x).max(0.0) * 60.0 - (me.x - 0.92).max(0.0) * 60.0;
                fy += (0.08 - me.y).max(0.0) * 60.0 - (me.y - 0.92).max(0.0) * 60.0;

                let b = &mut self.birds[i];
                b.vx += fx * dt;
                b.vy += fy * dt;
                if self.scatter {
                    let (dx, dy) = (b.x - 0.5 + 0.01 * self.rng.bipolar(), b.y - 0.5 + 0.01 * self.rng.bipolar());
                    let d = libm::sqrtf(dx * dx + dy * dy).max(0.02);
                    b.vx += dx / d * 0.9;
                    b.vy += dy / d * 0.9;
                }
                let speed = libm::sqrtf(b.vx * b.vx + b.vy * b.vy);
                let want = clamp(speed, 0.06, 0.7);
                if speed > 1e-6 {
                    b.vx *= want / speed;
                    b.vy *= want / speed;
                } else {
                    b.vx = 0.06;
                }
                b.x = clamp(b.x + b.vx * dt, 0.0, 1.0);
                b.y = clamp(b.y + b.vy * dt, 0.0, 1.0);
            }
            self.scatter = false;
        }
    }

    impl RoveSynth for Flock {
        fn note_on(&mut self, _note: u8, _vel: f32) {}
        fn note_off(&mut self, _note: u8) {}

        fn set_controls(&mut self, c: &Controls) {
            self.cohesion = 0.5 + 0.5 * c.joy_x;
            self.lift = 0.5 + 0.5 * c.joy_y;
            self.frozen = c.l1;
            self.scatter |= c.r1;
            self.pads = c.pads;
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let channels = channels.max(1);
            let frames = out.len() / channels;
            if !self.frozen {
                // The flight runs once a block; a long block is cut into steps of at most 10 ms.
                let mut left = frames as f32 / self.sr;
                while left > 0.0 {
                    let dt = left.min(0.01);
                    self.fly(dt);
                    left -= dt;
                }
            }
            let gain = 0.55 / libm::sqrtf(self.count as f32);
            // 20 ms to 220 ms.
            let length = self.sr * (0.02 + 0.2 * self.grain * self.grain);
            for frame in out.chunks_mut(channels) {
                self.env += ((if self.heard { 1.0 } else { 0.0 }) - self.env) * if self.heard { 0.002 } else { 0.0002 };
                let (mut left, mut right) = (0.0, 0.0);
                for b in self.birds.iter_mut().take(self.count) {
                    if b.at >= 1.0 {
                        b.wait -= 1.0;
                        if b.wait <= 0.0 && self.heard {
                            // A new grain: the height is the pitch, the speed is how loud and how soon the next.
                            let speed = libm::sqrtf(b.vx * b.vx + b.vy * b.vy);
                            let degree = (((1.0 - b.y) * 16.0) as usize).min(15);
                            let cents = b.vx * 30.0;
                            b.turn = mtof(self.pitch + PAD_SCALE[degree] as f32 + cents * 0.01).min(self.sr * 0.4) / self.sr;
                            b.step = 1.0 / length;
                            b.loud = 0.35 + 0.65 * clamp(speed / 0.7, 0.0, 1.0);
                            b.pan = b.x;
                            b.at = 0.0;
                            b.phase = 0.0;
                            b.wait = length * (0.15 + 1.6 * (0.5 + 0.5 * self.rng.bipolar()) * (1.0 - 0.6 * b.loud));
                        }
                        continue;
                    }
                    let s = (0.5 - 0.5 * sin01(b.at + 0.25)) * sin01(b.phase) * b.loud;
                    b.phase = wrap01(b.phase + b.turn);
                    b.at += b.step;
                    left += s * (1.0 - b.pan);
                    right += s * b.pan;
                }
                let (left, right) = (sat(left * gain * self.env * 1.4), sat(right * gain * self.env * 1.4));
                if channels == 1 {
                    frame[0] = sat((left + right) * 0.7);
                } else {
                    for (c, o) in frame.iter_mut().enumerate() {
                        *o = if c % 2 == 0 { left } else { right };
                    }
                }
            }
            for b in self.birds.iter_mut() {
                if !(b.x.is_finite() && b.y.is_finite() && b.vx.is_finite() && b.vy.is_finite()) {
                    *b = Bird { x: 0.5, y: 0.5, vx: 0.1, vy: 0.0, at: 1.0, ..Bird::default() };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_app() -> FlockApp {
        let mut a = FlockApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
        a.slide = None; // these tests drive the menu and its panel; the slide has its own tests
        a
    }

    fn run(p: &mut Box<dyn AudioProcessor>, blocks: usize, channels: usize) -> Vec<f32> {
        let mut buffer = vec![0.0f32; 1024 * channels];
        for _ in 0..blocks {
            p.process(&mut buffer, channels, 48_000.0);
        }
        buffer
    }

    fn peak(b: &[f32]) -> f32 {
        b.iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    fn spread(app: &FlockApp) -> f32 {
        let n = app.host.params.get(P_BIRDS) as usize;
        let pos: Vec<(f32, f32)> = (0..n).map(|b| (app.host.scope[b * 4].get(), app.host.scope[b * 4 + 1].get())).collect();
        let (cx, cy) = (pos.iter().map(|p| p.0).sum::<f32>() / n as f32, pos.iter().map(|p| p.1).sum::<f32>() / n as f32);
        (pos.iter().map(|p| (p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sum::<f32>() / n as f32).sqrt()
    }

    #[test]
    fn it_sings_while_a_pad_is_held_and_fades_when_let_go() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        assert!(peak(&run(&mut p, 40, 1)) == 0.0, "nothing held: the birds fly in silence");
        app.tick(&Input { grid: std::array::from_fn(|i| i == 5), ..Default::default() });
        let on = run(&mut p, 60, 1);
        assert!(peak(&on) > 0.03 && on.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "singing and in range: {}", peak(&on));
        app.tick(&Input::default());
        assert!(peak(&run(&mut p, 900, 1)) < 0.001, "let go: it fades out");
    }

    #[test]
    fn a_held_pad_calls_the_flock_to_it() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        app.tick(&Input { grid: std::array::from_fn(|i| i == 15), pad_pressure: [1.0; 16], ..Default::default() });
        run(&mut p, 300, 1);
        let n = app.host.params.get(P_BIRDS) as usize;
        let (x, y) = (0..n).fold((0.0, 0.0), |a, b| (a.0 + app.host.scope[b * 4].get() / n as f32, a.1 + app.host.scope[b * 4 + 1].get() / n as f32));
        assert!(x > 0.6 && y > 0.6, "the flock's middle moved to the bottom-right pad: {x} {y}");
    }

    #[test]
    fn cohesion_tightens_the_flock_and_a_click_scatters_it() {
        let settle = |cohesion: f32| {
            let mut app = new_app();
            app.host.params.set(P_COHESION, cohesion);
            let mut p = app.audio_processor().unwrap();
            run(&mut p, 600, 1);
            (app, p)
        };
        let (loose, _) = settle(0.0);
        let (mut tight, mut p) = settle(100.0);
        assert!(spread(&tight) < spread(&loose) * 0.8, "tight {} loose {}", spread(&tight), spread(&loose));
        let before = spread(&tight);
        tight.tick(&Input { stick_click: true, ..Default::default() });
        run(&mut p, 1, 1);
        tight.tick(&Input::default());
        // A tight flock closes up again within a second, so look for the widest moment.
        let mut widest = 0.0f32;
        for _ in 0..30 {
            run(&mut p, 1, 1);
            widest = widest.max(spread(&tight));
        }
        assert!(widest > before * 1.3, "a stick click scatters: {before} -> {widest}");
    }

    #[test]
    fn height_is_pitch_and_l1_freezes_the_flight() {
        // With Lift at the top the grains are higher than with Lift at the bottom: count zero crossings.
        let crossings = |lift: f32| {
            let mut app = new_app();
            app.host.params.set(P_LIFT, lift);
            app.host.params.set(P_COHESION, 100.0);
            let mut p = app.audio_processor().unwrap();
            run(&mut p, 500, 1);
            app.tick(&Input { midi_keys: { let mut k = crate::app::MidiKeys::default(); k.0[45] = 100; k }, ..Default::default() });
            let mut total = 0;
            for _ in 0..40 {
                let b = run(&mut p, 1, 1);
                total += b.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
            }
            total
        };
        let (low, high) = (crossings(0.0), crossings(100.0));
        assert!(high as f32 > low as f32 * 1.5, "high {high} low {low}");

        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        app.tick(&Input { shoulders: [true, false], ..Default::default() });
        run(&mut p, 2, 1);
        let at = (app.host.scope[0].get(), app.host.scope[1].get());
        run(&mut p, 50, 1);
        assert_eq!(at, (app.host.scope[0].get(), app.host.scope[1].get()), "frozen birds do not move");
    }

    #[test]
    fn two_channels_carry_left_and_right_and_a_storm_stays_finite() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        app.tick(&Input { grid: std::array::from_fn(|i| i == 4), pad_pressure: [1.0; 16], ..Default::default() });
        run(&mut p, 300, 2);
        let b = run(&mut p, 20, 2);
        let (l, r) = (b.chunks(2).map(|f| f[0].abs()).sum::<f32>(), b.chunks(2).map(|f| f[1].abs()).sum::<f32>());
        assert!(l > r * 1.5, "the flock is at a left-hand pad, so the left channel is louder: {l} {r}");

        let mut e = engine::Flock::new(48_000.0);
        let mut seed = 11u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        let mut out = vec![0.0f32; 512];
        for _ in 0..500 {
            let mut c = super::super::szyk_kit::Controls::default();
            for p in c.pads.iter_mut() {
                *p = if next() > 0.6 { next() } else { 0.0 };
            }
            c.joy_x = next() * 2.0 - 1.0;
            c.joy_y = next() * 2.0 - 1.0;
            c.l1 = next() > 0.8;
            c.r1 = next() > 0.5;
            e.set(10.0 + next() * 100.0, (next() * 30.0) as usize, next(), next() > 0.2);
            e.set_controls(&c);
            e.render(&mut out, 2);
            assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        }
    }

    #[test]
    fn the_menu_and_the_panel_work() {
        let mut app = new_app();
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("the panel") };
        assert_eq!((x.kind, x.dials.len(), x.paths.len()), (6, 4, 4));
        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(app.host.menu && matches!(app.slint_extra(), SlintExtra::None));
        app.adjust_setting(P_BIRDS, -4);
        assert_eq!(app.host.params.get(P_BIRDS), 12.0);
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(FlockApp::new(ctx.get(), ctx.get(), ctx.get()))
}

/// A fresh app for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> FlockApp {
    FlockApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()))
}

/// The name of setting `i` (the slide's tests check their indices against it).
#[cfg(test)]
pub fn control_name(i: usize) -> &'static str {
    DEFS[i].label
}
