//! KEPLER: a small solar system where every planet is an FM voice.
//!
//! Up to six planets move under gravity (Newton's law, softened close in so nothing flies off to infinity)
//! around a faint star in the middle and around every pad that is held, which is a sun as heavy as its pressure.
//! A planet is a sine voice at its note. Its motion is its sound: speeding up bends it sharp (Doppler), passing a
//! sun feeds the voice back into itself (brighter), and two planets passing close modulate each other's phase.
//! A steady orbit is a steady tone; a slingshot is a scream.
//!
//! As a ROVE app:
//! - Pads: suns. Routed notes: each note launches a planet at its pitch; it sings while the note is held and
//!   then fades over Life.
//! - L1: launch a planet at Root (so it plays without a keyboard). Stick click: clear the sky.
//! - Settings: Root, Gravity, Doppler, Life. Knob 1: Root. Knob 2: Gravity. The stick pushes Gravity (X) and
//!   Doppler (Y).
//! - R1 opens the menu. Notes, mixer channel, audio bus, jacks and modulation come from `szyk_kit`.

use super::szyk_kit::{capture, draw_menu, fill, polyline, scene, show_percent, small, strip_wave, szyk_host_methods, title, Audio, Host, ParamDef, RoveSynth};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::Arc;

const NAME: &str = "Kepler";
const PLANETS: usize = 6;
const TRAIL: usize = 36;

const P_ROOT: usize = 0;
const P_GRAVITY: usize = 1;
const P_DOPPLER: usize = 2;
const P_LIFE: usize = 3;
static DEFS: [ParamDef; 4] = [
    ParamDef { label: "Root", lo: 24.0, hi: 84.0, default: 57.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Gravity", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Doppler", lo: 0.0, hi: 100.0, default: 30.0, step: 2.0, show: show_percent },
    ParamDef { label: "Life", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
];

// `host.scope`: per planet x, y, loudness, then:
const S_OUT: usize = PLANETS * 3; // ..+64
const S_LEVEL: usize = S_OUT + 64;

const BG: Rgb565 = Rgb565::new(1, 1, 5);
const TITLE: Rgb565 = Rgb565::new(31, 50, 18);
const DIM: Rgb565 = Rgb565::new(14, 24, 12);

pub struct KeplerApp {
    host: Host,
    /// Where each planet has been over the last frames, newest last: drawn as its trail. UI thread only.
    trails: [Vec<(f32, f32)>; PLANETS],
}

impl KeplerApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        Self { host: Host::new(NAME, &DEFS, &[P_GRAVITY, P_DOPPLER], S_LEVEL + 1, &modbus, &mixer, &bus), trails: std::array::from_fn(|_| Vec::with_capacity(TRAIL + 1)) }
    }
}

/// The sky on the panel: the unit square, 250 units a side, like the pads.
fn place(x: f32, y: f32) -> (f32, f32) {
    (135.0 + x * 250.0, 6.0 + y * 250.0)
}

impl App for KeplerApp {
    szyk_host_methods!();

    fn tick(&mut self, input: &Input) {
        self.host.tick(input, [P_ROOT, P_GRAVITY]);
        // One point of trail per frame for every planet that is alive; a dead one loses its trail.
        for (p, trail) in self.trails.iter_mut().enumerate() {
            if self.host.scope[p * 3 + 2].get() > 0.002 {
                trail.push((self.host.scope[p * 3].get(), self.host.scope[p * 3 + 1].get()));
                if trail.len() > TRAIL {
                    trail.remove(0);
                }
            } else {
                trail.clear();
            }
        }
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.host.menu {
            return SlintExtra::None;
        }
        let pads = self.host.surface.controls().pads;
        let scope = &self.host.scope;
        // The sky's edge, the home star's cross, and a faint ring where a launch starts.
        let mut sky = String::from("M 135 6 L 385 6 L 385 256 L 135 256 Z M 254 131 L 266 131 M 260 125 L 260 137 ");
        sky.push_str(&polyline((0..=48).map(|i| {
            let a = i as f32 / 48.0 * std::f32::consts::TAU;
            place(0.5 + 0.3 * a.cos(), 0.5 + 0.3 * a.sin())
        })));
        let trails: String = self.trails.iter().filter(|t| t.len() > 1).map(|t| polyline(t.iter().map(|(x, y)| place(*x, *y)))).collect();
        // The newest quarter of each trail again, in the second colour: the direction of travel.
        let heads: String = self.trails.iter().filter(|t| t.len() > 1).map(|t| polyline(t[t.len() - t.len().min(8)..].iter().map(|(x, y)| place(*x, *y)))).collect();
        let mut marks = vec![260.0, 131.0, 3.0, 1.0];
        let mut alive = 0;
        for p in 0..PLANETS {
            let loud = scope[p * 3 + 2].get();
            if loud > 0.002 {
                alive += 1;
                let (x, y) = place(scope[p * 3].get(), scope[p * 3 + 1].get());
                marks.extend([x, y, 2.5 + 4.5 * loud.min(1.0), 2.0]);
            }
        }
        for (i, pr) in pads.iter().enumerate() {
            if *pr > 0.02 {
                let (x, y) = place((i % 4) as f32 * 0.25 + 0.125, (i / 4) as f32 * 0.25 + 0.125);
                marks.extend([x, y, 6.0 + 12.0 * pr, 0.0, x, y, 2.5, 1.0]);
            }
        }
        let out: Vec<f32> = (0..64).map(|i| scope[S_OUT + i].get()).collect();
        SlintExtra::Szyk(self.host.dress(scene(
            7,
            "KEPLER",
            "GRAVITY FM \u{B7} 6 PLANETS",
            &if alive > 0 { format!("{alive} IN ORBIT") } else { "EMPTY SKY".to_string() },
            alive > 0,
            scope[S_LEVEL].get(),
            vec![self.host.params.dial(P_ROOT, false), self.host.params.dial(P_GRAVITY, true), self.host.params.dial(P_DOPPLER, false), self.host.params.dial(P_LIFE, false)],
            [sky, trails, heads, strip_wave(&out)],
            pads,
            marks,
            "THE SUM OF THE PLANETS",
            "PADS suns   NOTES / L1 launch   STICK gravity / doppler   CLICK clear   R1 menu",
        )))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(KeplerProcessor { audio: self.host.audio(), engine: engine::Kepler::new(48_000.0), rate: 0.0, l1: false }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        small(fb, &format!("Root {} (knob 1)   Gravity {} (knob 2)", self.host.params.text(P_ROOT), self.host.params.text(P_GRAVITY)), 20, 56, DIM);
        fill(fb, 318, 194, 4, 4, DIM);
        for p in 0..PLANETS {
            if self.host.scope[p * 3 + 2].get() > 0.002 {
                fill(fb, 200 + (self.host.scope[p * 3].get() * 240.0) as i32, 76 + (self.host.scope[p * 3 + 1].get() * 240.0) as i32, 6, 6, TITLE);
            }
        }
        small(fb, "Pads: suns.  Notes or L1: launch a planet.  Stick: gravity / doppler", 20, 328, DIM);
        small(fb, "Stick click: clear the sky   R1: menu", 20, 344, DIM);
    }
}

struct KeplerProcessor {
    audio: Audio,
    engine: engine::Kepler,
    rate: f32,
    l1: bool,
}

impl AudioProcessor for KeplerProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine = engine::Kepler::new(sample_rate); // plain struct, no heap
            self.rate = sample_rate;
        }
        let c = self.audio.controls((P_GRAVITY, Some(0)), (P_DOPPLER, Some(1)));
        let root = crate::song_key::pad_root(self.audio.params.get(P_ROOT) as u8);
        // Gravity first: a launch takes its speed from it.
        self.engine.set_controls(&c);
        let engine = &mut self.engine;
        self.audio.key_edges(root, |note, vel| if vel > 0 { engine.note_on(note, vel as f32 / 127.0) } else { engine.note_off(note) });
        if c.l1 && !self.l1 {
            // A planet nobody holds: it is let go at once and fades over Life.
            self.engine.note_on(root, 0.8);
            self.engine.note_off(root);
        }
        self.l1 = c.l1;
        self.engine.set(self.audio.transpose(), self.audio.params.norm(P_LIFE));
        self.engine.render(buffer, channels);
        let scope = &self.audio.scope;
        self.engine.publish(&scope[..S_OUT]);
        capture(&scope[S_OUT..S_OUT + 64], buffer, channels, 8);
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, RoveSynth};
    use super::PLANETS;
    use crate::util::AtomicF32;

    /// The home star: always there, so a planet has something to orbit when no pad is held.
    const HOME: f32 = 0.35;
    /// Gravity is softened inside this distance (a planet passes through a sun instead of being flung to infinity).
    const SOFT: f32 = 0.05;
    /// A launch starts this far from the middle.
    const RADIUS: f32 = 0.3;

    #[derive(Clone, Copy, Default)]
    struct Planet {
        alive: bool,
        held: bool,
        note: u8,
        x: f32,
        y: f32,
        vx: f32,
        vy: f32,
        phase: f32,
        amp: f32,
        vel: f32,
        /// What its motion does to its sound, worked out at every step of the flight: the pitch bend in
        /// octaves, how much it feeds back into itself, and what it last put out.
        bend: f32,
        feedback: f32,
        out: f32,
        /// Still fading in (a planet let go at once, as L1 launches it, must be heard before it fades).
        rising: bool,
        born: u32,
    }

    pub struct Kepler {
        sr: f32,
        planets: [Planet; PLANETS],
        /// How much each planet's phase is pushed by each other one, from how close they are.
        cross: [[f32; PLANETS]; PLANETS],
        suns: [f32; 16],
        gravity: f32,
        doppler: f32,
        life: f32,
        transpose: f32,
        launches: u32,
        since: usize,
    }

    impl Kepler {
        pub fn new(sr: f32) -> Self {
            Self { sr, planets: [Planet::default(); PLANETS], cross: [[0.0; PLANETS]; PLANETS], suns: [0.0; 16], gravity: 0.6, doppler: 0.3, life: 0.5, transpose: 0.0, launches: 0, since: 0 }
        }

        pub fn set(&mut self, transpose: f32, life: f32) {
            self.transpose = transpose;
            self.life = life;
        }

        /// Per planet: x, y, loudness (0 when there is none).
        pub fn publish(&self, out: &[AtomicF32]) {
            for (i, p) in self.planets.iter().enumerate() {
                out[i * 3].set(p.x);
                out[i * 3 + 1].set(p.y);
                out[i * 3 + 2].set(if p.alive { p.amp } else { 0.0 });
            }
        }

        /// The pull on a body at (x, y), per unit of gravity.
        fn pull(&self, x: f32, y: f32) -> (f32, f32) {
            let mut f = (0.0, 0.0);
            let mut add = |sx: f32, sy: f32, mass: f32| {
                let (dx, dy) = (sx - x, sy - y);
                let d2 = dx * dx + dy * dy + SOFT * SOFT;
                let k = mass / (d2 * libm::sqrtf(d2));
                f.0 += dx * k;
                f.1 += dy * k;
            };
            add(0.5, 0.5, HOME);
            for (i, m) in self.suns.iter().enumerate() {
                if *m > 0.02 {
                    add((i % 4) as f32 * 0.25 + 0.125, (i / 4) as f32 * 0.25 + 0.125, *m);
                }
            }
            f
        }

        /// The speed of a circular orbit round the home star alone, at the launch radius: the "normal" speed.
        fn cruise(&self) -> f32 {
            libm::sqrtf(self.gravity * HOME * RADIUS * RADIUS / libm::powf(RADIUS * RADIUS + SOFT * SOFT, 1.5))
        }

        /// One step of the flight, `dt` seconds long.
        fn fly(&mut self, dt: f32) {
            let cruise = self.cruise().max(1e-3);
            for i in 0..PLANETS {
                if !self.planets[i].alive {
                    continue;
                }
                let (fx, fy) = self.pull(self.planets[i].x, self.planets[i].y);
                // The nearest sun (or the home star) decides the feedback.
                let mut near = {
                    let (dx, dy) = (self.planets[i].x - 0.5, self.planets[i].y - 0.5);
                    HOME * 0.004 / (dx * dx + dy * dy + 0.004)
                };
                for (s, m) in self.suns.iter().enumerate() {
                    if *m > 0.02 {
                        let (dx, dy) = ((s % 4) as f32 * 0.25 + 0.125 - self.planets[i].x, (s / 4) as f32 * 0.25 + 0.125 - self.planets[i].y);
                        near = near.max(m * 0.006 / (dx * dx + dy * dy + 0.006));
                    }
                }
                let p = &mut self.planets[i];
                // Velocity first, then position with the new velocity: orbits keep their energy this way.
                p.vx += fx * self.gravity * dt;
                p.vy += fy * self.gravity * dt;
                p.x += p.vx * dt;
                p.y += p.vy * dt;
                // The sky has an edge: a planet that reaches it bounces back in, a little slower.
                if p.x < 0.02 || p.x > 0.98 {
                    p.vx = -p.vx * 0.8;
                    p.x = clamp(p.x, 0.02, 0.98);
                }
                if p.y < 0.02 || p.y > 0.98 {
                    p.vy = -p.vy * 0.8;
                    p.y = clamp(p.y, 0.02, 0.98);
                }
                let speed = libm::sqrtf(p.vx * p.vx + p.vy * p.vy);
                p.bend = clamp(self.doppler * (speed / cruise - 1.0), -1.0, 1.0);
                p.feedback = clamp(near * 1.6, 0.0, 1.3);
                if !(p.x.is_finite() && p.y.is_finite() && p.vx.is_finite() && p.vy.is_finite()) {
                    p.alive = false;
                }
            }
            for i in 0..PLANETS {
                for j in 0..PLANETS {
                    self.cross[i][j] = if i != j && self.planets[i].alive && self.planets[j].alive {
                        let (dx, dy) = (self.planets[i].x - self.planets[j].x, self.planets[i].y - self.planets[j].y);
                        clamp(0.006 / (dx * dx + dy * dy + 0.004), 0.0, 1.5)
                    } else {
                        0.0
                    };
                }
            }
        }
    }

    impl RoveSynth for Kepler {
        /// Launch a planet: on the launch ring, at an angle of its own, moving along the ring at orbit speed
        /// (faster for a harder note, so hard notes make longer, more eccentric orbits).
        fn note_on(&mut self, note: u8, vel: f32) {
            let slot = (0..PLANETS).find(|i| !self.planets[*i].alive).unwrap_or_else(|| (0..PLANETS).min_by_key(|i| self.planets[*i].born).unwrap_or(0));
            let angle = wrap01(self.launches as f32 * 0.381_966);
            let (c, s) = (sin01(angle + 0.25), sin01(angle));
            let speed = self.cruise() * (0.88 + 0.2 * vel);
            self.launches += 1;
            self.planets[slot] = Planet { alive: true, held: true, note, x: 0.5 + RADIUS * c, y: 0.5 + RADIUS * s, vx: -s * speed, vy: c * speed, vel: 0.4 + 0.6 * vel, rising: true, born: self.launches, ..Planet::default() };
        }

        fn note_off(&mut self, note: u8) {
            for p in self.planets.iter_mut().filter(|p| p.alive && p.held && p.note == note) {
                p.held = false;
            }
        }

        fn set_controls(&mut self, c: &Controls) {
            // 0.15 to 2.4: an orbit of about nine seconds down to about two.
            self.gravity = 0.15 * libm::powf(16.0, 0.5 + 0.5 * c.joy_x);
            self.doppler = 0.5 + 0.5 * c.joy_y;
            self.suns = c.pads;
            if c.r1 {
                for p in self.planets.iter_mut() {
                    p.held = false;
                    p.vel = 0.0; // fades in a few milliseconds below
                }
            }
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let channels = channels.max(1);
            // 0.5 s to 30 s to fall to a thousandth once let go.
            let fade = libm::expf(-6.9 / (0.5 * libm::powf(60.0, self.life) * self.sr));
            for frame in out.chunks_mut(channels) {
                if self.since == 0 {
                    self.fly(32.0 / self.sr);
                }
                self.since = (self.since + 1) % 32;
                let mut sum = 0.0;
                let last: [f32; PLANETS] = core::array::from_fn(|i| self.planets[i].out);
                for i in 0..PLANETS {
                    let p = &mut self.planets[i];
                    if !p.alive {
                        continue;
                    }
                    if p.vel == 0.0 {
                        p.amp *= 0.995;
                        p.rising = false;
                    } else if p.rising || p.held {
                        p.amp += (p.vel - p.amp) * 0.002;
                        p.rising &= p.amp < 0.95 * p.vel;
                    } else {
                        p.amp *= fade;
                    }
                    if !p.held && !p.rising && p.amp < 0.0005 {
                        p.alive = false;
                        p.out = 0.0;
                        continue;
                    }
                    let f = (mtof(p.note as f32 + self.transpose) * pow2(p.bend)).min(self.sr * 0.4);
                    p.phase = wrap01(p.phase + f / self.sr);
                    let mut push = p.feedback * p.out * 0.16;
                    for (j, o) in last.iter().enumerate() {
                        push += self.cross[i][j] * o * 0.16;
                    }
                    p.out = sin01(wrap01(p.phase + push));
                    sum += p.out * p.amp;
                }
                let s = sat(sum * 0.4);
                for o in frame.iter_mut() {
                    *o = s;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_app() -> KeplerApp {
        KeplerApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()))
    }

    fn run(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> Vec<f32> {
        let mut buffer = vec![0.0f32; 1024];
        for _ in 0..blocks {
            p.process(&mut buffer, 1, 48_000.0);
        }
        buffer
    }

    fn peak(b: &[f32]) -> f32 {
        b.iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    fn note(n: u8) -> crate::app::MidiKeys {
        let mut k = crate::app::MidiKeys::default();
        k.0[n as usize] = 100;
        k
    }

    #[test]
    fn a_note_launches_a_planet_that_sings_while_held_and_fades_after() {
        let mut app = new_app();
        app.host.params.set(P_LIFE, 0.0);
        let mut p = app.audio_processor().unwrap();
        assert_eq!(peak(&run(&mut p, 10)), 0.0, "an empty sky is silent");
        app.tick(&Input { midi_keys: note(57), ..Default::default() });
        let on = run(&mut p, 200);
        assert!(peak(&on) > 0.1 && on.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "{}", peak(&on));
        app.tick(&Input::default());
        assert!(peak(&run(&mut p, 60)) < 0.001, "let go with Life at zero: gone within about a second");
    }

    #[test]
    fn with_no_suns_a_planet_keeps_a_steady_orbit_and_a_steady_pitch() {
        let mut app = new_app();
        app.host.params.set(P_DOPPLER, 100.0);
        let mut p = app.audio_processor().unwrap();
        app.tick(&Input { midi_keys: note(69), ..Default::default() }); // 440 Hz
        let mut far = (1.0f32, 0.0f32);
        let mut crossings = 0;
        for _ in 0..470 {
            let b = run(&mut p, 1); // ten seconds in all: more than one full orbit
            crossings += b.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
            let (x, y) = (app.host.scope[0].get() - 0.5, app.host.scope[1].get() - 0.5);
            let r = (x * x + y * y).sqrt();
            far = (far.0.min(r), far.1.max(r));
        }
        assert!(far.0 > 0.2 && far.1 < 0.45, "the orbit stays a ring: {far:?}");
        let hz = crossings as f32 / (470.0 * 1024.0 / 48_000.0);
        assert!((hz - 440.0).abs() < 25.0, "and the pitch stays near the note: {hz}");
    }

    #[test]
    fn a_sun_bends_the_orbit_and_the_pitch() {
        // The same launch with and without a heavy sun: the path and the range of pitch must both change.
        let fly = |sun: bool| {
            let mut app = new_app();
            app.host.params.set(P_DOPPLER, 100.0);
            let mut p = app.audio_processor().unwrap();
            let (mut low, mut high, mut path) = (f32::MAX, 0.0f32, Vec::new());
            for _ in 0..300 {
                app.tick(&Input { midi_keys: note(69), grid: std::array::from_fn(|i| sun && i == 3), pad_pressure: [1.0; 16], ..Default::default() });
                let b = run(&mut p, 1);
                let hz = b.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 * 48_000.0 / 1024.0;
                low = low.min(hz);
                high = high.max(hz);
                path.push((app.host.scope[0].get(), app.host.scope[1].get()));
            }
            (high / low, path)
        };
        let (plain, path_a) = fly(false);
        let (bent, path_b) = fly(true);
        assert!(bent > plain * 1.2, "pitch range with a sun {bent}, without {plain}");
        let apart = path_a.iter().zip(&path_b).map(|(a, b)| (a.0 - b.0).abs() + (a.1 - b.1).abs()).fold(0.0, f32::max);
        assert!(apart > 0.2, "the sun pulls the planet off its ring: {apart}");
    }

    #[test]
    fn l1_launches_at_root_and_a_click_clears_the_sky() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        app.tick(&Input { shoulders: [true, false], ..Default::default() });
        run(&mut p, 10);
        app.tick(&Input::default());
        assert!(peak(&run(&mut p, 10)) > 0.05, "L1 launched a planet that rings on by itself");
        app.tick(&Input { stick_click: true, ..Default::default() });
        run(&mut p, 2);
        app.tick(&Input::default());
        assert!(peak(&run(&mut p, 40)) < 0.001, "a stick click clears it");
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("the panel") };
        assert_eq!((x.kind, x.dials.len(), x.paths.len(), x.status.as_str()), (7, 4, 4, "EMPTY SKY"));
    }

    #[test]
    fn a_storm_stays_finite_and_in_range() {
        let mut e = engine::Kepler::new(48_000.0);
        let mut seed = 5u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        let mut out = vec![0.0f32; 512];
        for _ in 0..800 {
            let mut c = super::super::szyk_kit::Controls::default();
            for p in c.pads.iter_mut() {
                *p = if next() > 0.5 { next() } else { 0.0 };
            }
            c.joy_x = next() * 2.0 - 1.0;
            c.joy_y = next() * 2.0 - 1.0;
            c.r1 = next() > 0.95;
            if next() > 0.5 {
                e.note_on((next() * 127.0) as u8, next());
            }
            if next() > 0.7 {
                e.note_off((next() * 127.0) as u8);
            }
            e.set(next() * 48.0 - 24.0, next());
            e.set_controls(&c);
            e.render(&mut out, 1);
            assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(KeplerApp::new(ctx.get(), ctx.get(), ctx.get()))
}
