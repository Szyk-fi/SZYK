//! MONSOON: rain you can play, from a mist to a storm, that never comes round the same way twice.
//!
//! Every raindrop is a note: a short tuned strike on one of 16 surfaces (the pads). The top row is glass, then tin,
//! then wood, then puddles; across a row the four surfaces are the four notes of the chord. Rain is those strikes
//! arriving at random, a few a second in a drizzle and dozens in a storm. Under the random rain a few eaves drip
//! at steady rates tied to the project tempo, which is the rhythm in it.
//!
//! A storm is bigger, not louder: as the rain thickens each drop gets shorter and quieter, the room (a small
//! stereo reverb) gets larger, a low band of wind comes up underneath and ducks under the drops, and thunder is a
//! distant low rumble. Lightning moves the chord.
//!
//! The weather moves by itself: three slow cycles (about seven, three and one minute) whose timing drifts at
//! random, so it does not repeat. The strip under the picture is the barometer: the last three minutes, and the
//! minute to come as the cycles stand now (the drift makes that a forecast, not a promise). The weather starts
//! from the time of day the app was opened; it is not saved between sessions.
//!
//! As a ROVE app:
//! - Pads: hold one to put a bucket under that surface: it drips there in time, as loud as the pressure.
//!   Columns set the rate (a beat, a half, three quarters, two thirds), rows halve or double it.
//! - Settings: Root, Weather (where the weather sits, calm to storm), Change (how fast it moves; 0 stops it),
//!   Wind (which side the rain leans to), Lock (the drips' timing, loose to exact), Space (the room).
//!   Knob 1: Root. Knob 2: Weather. The stick pushes Weather (X) and Wind (Y).
//! - L1: hold the weather where it is. Stick click: lightning now.
//! - START (the transport button) lets it rain; stopped, only your buckets and notes sound and the weather waits.
//! - Routed notes and the Trig jack: each note is one drop at that pitch (low notes are puddles, then wood, tin,
//!   glass). V/Oct moves the root.
//! - R1 opens the menu. Notes, mixer channel, audio bus, jacks and modulation come from `szyk_kit`.

use super::szyk_kit::{draw_menu, fill, note_name, polyline, scene, show_note, show_percent, small, szyk_host_methods, title, Audio, Host, ParamDef, RoveSynth};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::Clock;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::Arc;

const NAME: &str = "Monsoon";
const RIPPLES: usize = 28;
const FORECAST: usize = 16;
const HISTORY: usize = 120;

const P_ROOT: usize = 0;
const P_WEATHER: usize = 1;
const P_CHANGE: usize = 2;
const P_WIND: usize = 3;
const P_LOCK: usize = 4;
const P_SPACE: usize = 5;
static DEFS: [ParamDef; 6] = [
    ParamDef { label: "Root", lo: 24.0, hi: 60.0, default: 45.0, step: 1.0, show: show_note },
    ParamDef { label: "Weather", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "Change", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Wind", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Lock", lo: 0.0, hi: 100.0, default: 70.0, step: 2.0, show: show_percent },
    ParamDef { label: "Space", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
];

// `host.scope`: per ripple x, y, age in seconds, strength; then:
const S_FORECAST: usize = RIPPLES * 4; // ..+FORECAST: the rain to come, four seconds apart
const S_RAIN: usize = S_FORECAST + FORECAST; // how hard it is raining now, 0..1
const S_WIND: usize = S_RAIN + 1; // the wind's lean, -1..1
const S_CHORD: usize = S_RAIN + 2;
const S_FLASH: usize = S_RAIN + 3;
const S_ROOT: usize = S_RAIN + 4;
const S_RUN: usize = S_RAIN + 5;
const S_LEVEL: usize = S_RAIN + 6;

const BG: Rgb565 = Rgb565::new(1, 3, 5);
const TITLE: Rgb565 = Rgb565::new(19, 54, 31);
const DIM: Rgb565 = Rgb565::new(10, 26, 17);

/// The chords the lightning moves between, as (semitones above the root, the four notes above that, name).
const CHORDS: [(u8, [u8; 4], &str); 6] = [(0, [0, 3, 7, 10], "m7"), (8, [0, 4, 7, 11], "maj7"), (3, [0, 4, 7, 11], "maj7"), (5, [0, 3, 7, 10], "m7"), (7, [0, 3, 7, 10], "m7"), (10, [0, 4, 7, 10], "7")];

pub struct MonsoonApp {
    host: Host,
    clock: Arc<Clock>,
    /// Raining by itself (the transport button). Off when opened: nothing here sounds until asked to.
    running: Arc<std::sync::atomic::AtomicBool>,
    seed: u32,
    /// How hard it rained, one point every second and a half, newest last. UI thread only.
    history: Vec<f32>,
    ticks: u32,
}

impl MonsoonApp {
    pub fn new(clock: Arc<Clock>, modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        // The weather starts somewhere different each time: from the clock on the wall.
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u32).unwrap_or(1) | 1;
        Self::seeded(clock, modbus, mixer, bus, seed)
    }

    pub fn seeded(clock: Arc<Clock>, modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, seed: u32) -> Self {
        Self { host: Host::new(NAME, &DEFS, &[P_WEATHER, P_WIND], S_LEVEL + 1, &modbus, &mixer, &bus), clock, running: Arc::new(std::sync::atomic::AtomicBool::new(false)), seed, history: Vec::with_capacity(HISTORY + 1), ticks: 0 }
    }
}

/// The 4 x 4 surfaces on the panel: the unit square, 250 units a side.
fn place(x: f32, y: f32) -> (f32, f32) {
    (135.0 + x * 250.0, 6.0 + y * 250.0)
}

fn weather_name(rain: f32) -> &'static str {
    match rain {
        r if r < 0.15 => "MIST",
        r if r < 0.4 => "DRIZZLE",
        r if r < 0.65 => "RAIN",
        r if r < 0.85 => "DOWNPOUR",
        _ => "STORM",
    }
}

impl App for MonsoonApp {
    szyk_host_methods!();

    fn running(&self) -> Option<bool> {
        Some(self.running.load(std::sync::atomic::Ordering::Relaxed))
    }

    fn toggle_running(&mut self) {
        self.running.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
    }

    fn tick(&mut self, input: &Input) {
        self.host.tick(input, [P_ROOT, P_WEATHER]);
        if self.ticks % 90 == 0 {
            self.history.push(self.host.scope[S_RAIN].get());
            if self.history.len() > HISTORY {
                self.history.remove(0);
            }
        }
        self.ticks = self.ticks.wrapping_add(1);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.host.menu {
            return SlintExtra::None;
        }
        let pads = self.host.surface.controls().pads;
        let scope = &self.host.scope;
        let (rain, wind) = (scope[S_RAIN].get(), scope[S_WIND].get());
        // The 16 surfaces: the outline and the lines between them.
        let mut ground = String::from("M 135 6 L 385 6 L 385 256 L 135 256 Z ");
        for i in 1..4 {
            let t = i as f32 * 62.5;
            ground.push_str(&format!("M {:.1} 6 L {:.1} 256 M 135 {:.1} L 385 {:.1} ", 135.0 + t, 135.0 + t, 6.0 + t, 6.0 + t));
        }
        // The rain in the air: streaks beside the field, more of them the harder it rains, leaning with the wind.
        // Where each one is drawn comes from the frame count, so they fall; how many and how slanted is the engine's.
        let mut streaks = String::new();
        let count = (rain * 46.0) as u32 + 2;
        for i in 0..count {
            let h = i.wrapping_mul(2_654_435_761).wrapping_add(self.ticks.wrapping_mul(7 + i % 5)) % 10_000;
            let side = if i % 2 == 0 { 20.0 } else { 398.0 };
            let x = side + (h % 100) as f32;
            let y = ((h / 100 + self.ticks * (3 + i % 3)) % 240) as f32 + 6.0;
            let len = 5.0 + 9.0 * rain;
            streaks.push_str(&format!("M {x:.1} {y:.1} l {:.1} {len:.1} ", wind * len * 0.8));
        }
        // Every drop that is still ringing: a ring that widens as it fades. Held pads: a bucket.
        let mut marks = Vec::new();
        let flash = scope[S_FLASH].get();
        if flash > 0.05 {
            marks.extend([260.0, 131.0, 60.0 + 200.0 * flash, 3.0]);
        }
        for r in 0..RIPPLES {
            let (x, y, age, strength) = (scope[r * 4].get(), scope[r * 4 + 1].get(), scope[r * 4 + 2].get(), scope[r * 4 + 3].get());
            if strength > 0.0 && age < 0.9 {
                let (px, py) = place(x, y);
                marks.extend([px, py, 2.0 + age * (10.0 + 26.0 * strength), 4.0]);
            }
        }
        for (i, p) in pads.iter().enumerate() {
            if *p > 0.02 {
                let (x, y) = place((i % 4) as f32 * 0.25 + 0.125, (i / 4) as f32 * 0.25 + 0.125);
                marks.extend([x, y, 9.0 + 9.0 * p, 0.0]);
            }
        }
        // The barometer: what it did (left three quarters) and what the cycles say comes next (the last quarter).
        let past = polyline(self.history.iter().enumerate().map(|(i, v)| (390.0 - (self.history.len() - 1 - i) as f32 * 390.0 / (HISTORY - 1) as f32, 50.0 - v * 46.0)));
        let next = polyline((0..FORECAST).map(|i| (396.0 + i as f32 * 124.0 / (FORECAST - 1) as f32, 50.0 - scope[S_FORECAST + i].get() * 46.0)));
        let chord = CHORDS[(scope[S_CHORD].get() as usize).min(CHORDS.len() - 1)];
        let root = note_name(((scope[S_ROOT].get() as u8).saturating_add(chord.0)) % 12 + 12);
        let chord_name = format!("{}{}", root.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-'), chord.2);
        SlintExtra::Szyk(scene(
            9,
            "MONSOON",
            &format!("16 SURFACES \u{B7} CHORD {chord_name}"),
            if scope[S_RUN].get() > 0.5 { weather_name(rain) } else { "STOPPED" },
            scope[S_RUN].get() > 0.5,
            scope[S_LEVEL].get(),
            vec![self.host.params.dial(P_WEATHER, true), self.host.params.dial(P_CHANGE, false), self.host.params.dial(P_LOCK, false), self.host.params.dial(P_SPACE, false)],
            [ground, streaks, String::new(), format!("{past}M 393 4 L 393 50 {next}")],
            pads,
            marks,
            "BAROMETER \u{B7} 3 MIN BACK \u{B7} 1 MIN AHEAD",
            "START rain   PADS drip in time   STICK weather / wind   L1 hold   CLICK lightning",
        ))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(MonsoonProcessor { audio: self.host.audio(), engine: engine::Monsoon::new(48_000.0, self.seed), clock: Arc::clone(&self.clock), running: Arc::clone(&self.running), rate: 48_000.0 }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        let rain = self.host.scope[S_RAIN].get();
        small(fb, &format!("{}   Root {} (knob 1)   Weather {} (knob 2)", weather_name(rain), self.host.params.text(P_ROOT), self.host.params.text(P_WEATHER)), 20, 56, DIM);
        for r in 0..RIPPLES {
            if self.host.scope[r * 4 + 3].get() > 0.0 && self.host.scope[r * 4 + 2].get() < 0.6 {
                fill(fb, 200 + (self.host.scope[r * 4].get() * 240.0) as i32, 76 + (self.host.scope[r * 4 + 1].get() * 240.0) as i32, 5, 5, TITLE);
            }
        }
        small(fb, "Pads: a bucket there, dripping in time.  Stick: weather / wind", 20, 328, DIM);
        small(fb, "START: rain   L1: hold the weather   Stick click: lightning   R1: menu", 20, 344, DIM);
    }
}

struct MonsoonProcessor {
    audio: Audio,
    engine: engine::Monsoon,
    clock: Arc<Clock>,
    running: Arc<std::sync::atomic::AtomicBool>,
    rate: f32,
}

impl AudioProcessor for MonsoonProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine.set_rate(sample_rate); // the room's buffers were sized for any rate when the engine was built
            self.rate = sample_rate;
        }
        let c = self.audio.controls((P_WEATHER, Some(0)), (P_WIND, Some(1)));
        let root = self.audio.params.get(P_ROOT) as u8;
        let transpose = self.audio.transpose();
        let engine = &mut self.engine;
        // A routed note, or the Trig jack going high, is one drop at that pitch.
        self.audio.key_edges(root, |note, vel| if vel > 0 { engine.play(note as f32 + transpose, vel as f32 / 127.0) });
        let p = &self.audio.params;
        let root = root as f32 + transpose;
        self.engine.set(root, p.norm(P_CHANGE), p.norm(P_LOCK), p.norm(P_SPACE), self.clock.bpm());
        self.engine.run(self.running.load(std::sync::atomic::Ordering::Relaxed));
        self.engine.set_controls(&c);
        self.engine.render(buffer, channels);
        let scope = &self.audio.scope;
        self.engine.publish(&scope[..S_RAIN]);
        scope[S_RAIN].set(self.engine.rain());
        scope[S_WIND].set(c.joy_y);
        scope[S_CHORD].set(self.engine.chord() as f32);
        scope[S_FLASH].set(self.engine.flash());
        scope[S_ROOT].set(root.clamp(0.0, 127.0));
        scope[S_RUN].set(if self.running.load(std::sync::atomic::Ordering::Relaxed) { 1.0 } else { 0.0 });
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, RoveSynth};
    use super::{CHORDS, FORECAST, RIPPLES};
    use crate::util::AtomicF32;

    const VOICES: usize = 40;
    const TAU: f32 = core::f32::consts::TAU;
    /// The three weather cycles, in seconds.
    const CYCLES: [f32; 3] = [437.0, 173.0, 61.0];
    const WEIGHTS: [f32; 3] = [0.5, 0.3, 0.2];
    /// Per row of surfaces (glass, tin, wood, puddle): octave above the root, the second partial's ratio and
    /// level, the ring time in seconds, and where the pitch starts from (a puddle's "bloop" rises into its note).
    const MATERIAL: [(f32, f32, f32, f32, f32); 4] = [(36.0, 2.76, 0.35, 0.55, 1.0), (24.0, 1.51, 0.6, 0.22, 1.0), (12.0, 2.0, 0.15, 0.07, 1.0), (12.0, 0.0, 0.0, 0.14, 0.62)];
    /// The eaves that always drip once it rains at all: surface, beats between drips, and how hard it must rain.
    const EAVES: [(usize, f32, f32); 3] = [(5, 1.0, 0.05), (10, 0.75, 0.25), (0, 1.5, 0.45)];
    /// A bucket's rate: beats between drips by column, times this by row.
    const BUCKET_BEATS: [f32; 4] = [1.0, 0.5, 0.75, 2.0 / 3.0];
    const BUCKET_ROWS: [f32; 4] = [0.5, 1.0, 1.0, 2.0];
    /// The room's four delay lines, in milliseconds, and the longest they may be in samples (192 kHz).
    const ROOM_MS: [f32; 4] = [31.7, 37.9, 43.3, 47.1];
    const ROOM_MAX: usize = 9_600;

    #[derive(Clone, Copy, Default)]
    struct Voice {
        on: bool,
        /// Samples until it starts (a drop lands somewhere inside the block, not at its start).
        wait: u32,
        ph1: f32,
        ph2: f32,
        w1: f32,
        w2: f32,
        /// The pitch slides by this factor a sample for `slide` more samples.
        glide: f32,
        slide: u32,
        g2: f32,
        amp: f32,
        decay: f32,
        rise: f32,
        left: f32,
        right: f32,
    }

    #[derive(Clone, Copy, Default)]
    struct Ripple {
        x: f32,
        y: f32,
        age: f32,
        strength: f32,
    }

    pub struct Monsoon {
        sr: f32,
        rng: Rng,
        voices: [Voice; VOICES],
        ripples: [Ripple; RIPPLES],
        next_ripple: usize,
        // The weather.
        phase: [f32; 3],
        bias: f32,
        change: f32,
        held: bool,
        /// Raining by itself. When false only buckets and played drops sound, and the weather waits.
        running: bool,
        rain: f32,
        // The rain.
        until_drop: f32,
        eaves: [f32; 3],
        buckets: [f32; 16],
        pads: [f32; 16],
        lock: f32,
        beat: f32,
        root: f32,
        chord: usize,
        wind: f32,
        // The storm.
        until_flash: f32,
        strike: bool,
        flash: f32,
        thunder_in: f32,
        thunder: f32,
        rumble: [f32; 2],
        gust: [[f32; 2]; 2],
        loud: f32,
        // The room.
        space: f32,
        room: [Vec<f32>; 4],
        len: [usize; 4],
        at: usize,
        damp: [f32; 4],
        /// Counters for the tests: drops that fell at random, and drips from eaves and buckets.
        pub drops: u32,
        pub drips: u32,
    }

    impl Monsoon {
        /// Not for the audio thread: it allocates the room.
        pub fn new(sr: f32, seed: u32) -> Self {
            let mut rng = Rng(seed | 1);
            let phase = [0.5 + 0.5 * rng.bipolar(), 0.5 + 0.5 * rng.bipolar(), 0.5 + 0.5 * rng.bipolar()];
            let mut s = Self {
                sr,
                rng,
                voices: [Voice::default(); VOICES],
                ripples: [Ripple::default(); RIPPLES],
                next_ripple: 0,
                phase,
                bias: 0.4,
                change: 0.5,
                held: false,
                running: true,
                rain: 0.3,
                until_drop: 0.2,
                eaves: [0.0; 3],
                buckets: [0.0; 16],
                pads: [0.0; 16],
                lock: 0.7,
                beat: 0.5,
                root: 45.0,
                chord: 0,
                wind: 0.0,
                until_flash: 20.0,
                strike: false,
                flash: 0.0,
                thunder_in: -1.0,
                thunder: 0.0,
                rumble: [0.0; 2],
                gust: [[0.0; 2]; 2],
                loud: 0.0,
                space: 0.6,
                room: core::array::from_fn(|_| vec![0.0; ROOM_MAX]),
                len: [1; 4],
                at: 0,
                damp: [0.0; 4],
                drops: 0,
                drips: 0,
            };
            s.set_rate(sr);
            s.rain = s.weather(0.0);
            s
        }

        /// A new sample rate: the room's lines change length. Nothing is allocated.
        pub fn set_rate(&mut self, sr: f32) {
            self.sr = sr;
            for (l, ms) in self.len.iter_mut().zip(ROOM_MS) {
                *l = ((ms * 0.001 * sr) as usize).clamp(8, ROOM_MAX - 1);
            }
            for line in self.room.iter_mut() {
                line.iter_mut().for_each(|v| *v = 0.0);
            }
        }

        pub fn set(&mut self, root: f32, change: f32, lock: f32, space: f32, bpm: f32) {
            self.root = root;
            self.change = change;
            self.lock = lock;
            self.space = space;
            self.beat = 60.0 / bpm.clamp(30.0, 300.0);
        }

        pub fn run(&mut self, running: bool) {
            self.running = running;
        }

        /// One drop at `note` (a note number), on the material its register suggests.
        pub fn play(&mut self, note: f32, vel: f32) {
            let row = if note < 48.0 { 3 } else if note < 60.0 { 2 } else if note < 72.0 { 1 } else { 0 };
            let col = (self.rng.next_u32() >> 30) as usize;
            self.drop_at(row * 4 + col, 0, 0.35 + 0.5 * vel, Some(note));
            self.drips += 1;
        }

        pub fn rain(&self) -> f32 {
            self.rain
        }

        /// For a test: every ringing drop stops now, leaving the wind, the thunder and the room.
        #[cfg(test)]
        pub fn silence_drops(&mut self) {
            for v in self.voices.iter_mut() {
                v.on = false;
            }
        }

        pub fn chord(&self) -> usize {
            self.chord
        }

        pub fn flash(&self) -> f32 {
            self.flash
        }

        /// The ripples (x, y, age, strength each), then the forecast.
        pub fn publish(&self, out: &[AtomicF32]) {
            for (i, r) in self.ripples.iter().enumerate() {
                out[i * 4].set(r.x);
                out[i * 4 + 1].set(r.y);
                out[i * 4 + 2].set(r.age);
                out[i * 4 + 3].set(r.strength);
            }
            for k in 0..FORECAST {
                out[RIPPLES * 4 + k].set(self.weather(k as f32 * 4.0));
            }
        }

        /// How hard it rains `ahead` seconds from now if the cycles keep their present timing: the three cycles
        /// added, moved up or down by the Weather setting, kept in 0..1.
        fn weather(&self, ahead: f32) -> f32 {
            let speed = self.speed();
            let mut w = 0.0;
            for k in 0..3 {
                w += WEIGHTS[k] * sin01(wrap01(self.phase[k] + ahead * speed / CYCLES[k]));
            }
            clamp(0.5 + 0.5 * w + (self.bias - 0.5) * 1.3, 0.0, 1.0)
        }

        /// How fast the weather's clock runs: stopped at Change 0, real time at 50%, four times that at 100%.
        fn speed(&self) -> f32 {
            if self.change <= 0.0 || self.held { 0.0 } else { libm::powf(16.0, self.change - 0.5) }
        }

        /// Move the weather on by `dt` seconds. The cycles' timing is nudged at random as it goes, which is what
        /// keeps it from repeating.
        pub fn weather_step(&mut self, dt: f32) {
            let speed = self.speed();
            for k in 0..3 {
                let drift = 1.0 + 0.5 * self.rng.bipolar();
                self.phase[k] = wrap01(self.phase[k] + dt * speed * drift / CYCLES[k]);
            }
            // The rain follows the weather over a couple of seconds, so a turn of the Weather dial is a change
            // in the air, not a switch.
            let target = self.weather(0.0);
            self.rain += (target - self.rain) * (dt / 1.5).min(1.0);
        }

        /// The pitch of surface `s`, as a note number: its column's note of the chord, in its row's octave.
        fn note(&self, s: usize) -> f32 {
            let (offset, tones, _) = CHORDS[self.chord];
            self.root + MATERIAL[s / 4].0 + ((offset + tones[s % 4]) % 12) as f32
        }

        /// A drop on surface `s`, `wait` samples into the block, with loudness `amp` (0..1).
        fn drop_on(&mut self, s: usize, wait: u32, amp: f32) {
            self.drop_at(s, wait, amp, None);
        }

        /// The same, at `pitch` instead of the surface's own note when one is given.
        fn drop_at(&mut self, s: usize, wait: u32, amp: f32, pitch: Option<f32>) {
            let (_, ratio, g2, ring, from) = MATERIAL[s / 4];
            // The fuller the rain, the shorter each drop rings.
            let seconds = ring * (1.0 - 0.5 * self.rain) * (0.8 + 0.4 * (0.5 + 0.5 * self.rng.bipolar()));
            let f = mtof(pitch.unwrap_or_else(|| self.note(s)) + 0.08 * self.rng.bipolar()).min(self.sr * 0.3);
            let slide = if from < 1.0 { (0.05 * self.sr) as u32 } else { 0 };
            // Where it lands: its column, pushed across by the wind.
            let x = clamp((s % 4) as f32 * 0.25 + 0.125 + 0.1 * self.rng.bipolar(), 0.02, 0.98);
            let y = clamp((s / 4) as f32 * 0.25 + 0.125 + 0.1 * self.rng.bipolar(), 0.02, 0.98);
            let pan = clamp(0.5 + (x - 0.5) * 0.9 + self.wind * 0.3, 0.0, 1.0);
            let slot = (0..VOICES).find(|i| !self.voices[*i].on).unwrap_or_else(|| {
                // All taken: the quietest one gives way.
                (0..VOICES).fold(0, |q, i| if self.voices[i].amp < self.voices[q].amp { i } else { q })
            });
            self.voices[slot] = Voice {
                on: true,
                wait,
                ph1: 0.0,
                ph2: 0.0,
                w1: f * from / self.sr,
                w2: (f * ratio).min(self.sr * 0.45) / self.sr,
                glide: if slide > 0 { libm::powf(1.0 / from, 1.0 / slide as f32) } else { 1.0 },
                slide,
                g2,
                amp,
                decay: libm::expf(-6.9 / (seconds * self.sr)),
                rise: 0.0,
                left: libm::sqrtf(1.0 - pan),
                right: libm::sqrtf(pan),
            };
            self.ripples[self.next_ripple] = Ripple { x, y, age: 0.0, strength: amp };
            self.next_ripple = (self.next_ripple + 1) % RIPPLES;
        }

        /// Everything that happens once a block: the weather, which drops fall in this block, lightning.
        fn block(&mut self, frames: usize) {
            let dt = frames as f32 / self.sr;
            for r in self.ripples.iter_mut() {
                r.age += dt;
            }
            if self.running {
                self.weather_step(dt);
            }
            // Random rain: about one drop a second in a mist, about seventy in a storm, each quieter the more
            // there are. Where they fall leans with the wind.
            let rate = 0.8 * libm::powf(90.0, self.rain);
            if self.running {
                self.until_drop -= dt;
            }
            while self.until_drop <= 0.0 {
                let wait = ((self.until_drop + dt).max(0.0) * self.sr) as u32;
                let col = clamp(2.0 + 2.2 * self.rng.bipolar() + self.wind * 1.2, 0.0, 3.99) as usize;
                let row = (self.rng.next_u32() >> 30) as usize;
                let amp = (0.35 + 0.3 * (0.5 + 0.5 * self.rng.bipolar())) * (1.0 - 0.55 * self.rain);
                self.drop_on(row * 4 + col, wait, amp);
                self.drops += 1;
                let u = ((self.rng.next_u32() >> 8) as f32 + 1.0) / 16_777_217.0;
                self.until_drop += -libm::logf(u) / rate;
            }
            // The eaves and the buckets: steady, in beats. Lock decides how exactly they keep time.
            let loose = 0.35 * (1.0 - self.lock);
            for k in 0..3 {
                let (surface, beats, needs) = EAVES[k];
                if self.rain < needs || !self.running {
                    self.eaves[k] = 0.0;
                    continue;
                }
                self.eaves[k] -= dt;
                if self.eaves[k] <= 0.0 {
                    let wait = ((self.eaves[k] + dt).max(0.0) * self.sr) as u32;
                    self.drop_on(surface, wait, 0.5 * (1.0 - 0.3 * self.rain));
                    self.drips += 1;
                    self.eaves[k] += beats * self.beat * (1.0 + loose * self.rng.bipolar());
                }
            }
            for p in 0..16 {
                if self.pads[p] <= 0.02 {
                    self.buckets[p] = 0.0; // the next press drips at once
                    continue;
                }
                self.buckets[p] -= dt;
                if self.buckets[p] <= 0.0 {
                    let wait = ((self.buckets[p] + dt).max(0.0) * self.sr) as u32;
                    self.drop_on(p, wait, 0.45 + 0.4 * self.pads[p]);
                    self.drips += 1;
                    self.buckets[p] += BUCKET_BEATS[p % 4] * BUCKET_ROWS[p / 4] * self.beat * (1.0 + loose * self.rng.bipolar());
                }
            }
            // Lightning: by itself only in heavy rain (about every 25 s in a full storm), or when asked for.
            if self.rain > 0.6 && self.running {
                self.until_flash -= dt * (self.rain - 0.6) / 0.4;
            }
            if self.until_flash <= 0.0 || self.strike {
                self.strike = false;
                self.until_flash = 25.0 * (0.6 + 0.8 * (0.5 + 0.5 * self.rng.bipolar()));
                self.flash = 1.0;
                // The chord moves to one of the other five.
                self.chord = (self.chord + 1 + (self.rng.next_u32() % (CHORDS.len() as u32 - 1)) as usize) % CHORDS.len();
                // The thunder comes after, later the further off the strike was.
                self.thunder_in = 0.3 + 2.2 * (0.5 + 0.5 * self.rng.bipolar());
            }
            self.flash *= libm::expf(-dt / 0.25);
            if self.thunder_in >= 0.0 {
                self.thunder_in -= dt;
                if self.thunder_in < 0.0 {
                    self.thunder = 1.0;
                }
            }
            self.thunder *= libm::expf(-dt / 1.6);
            // The room: about a second of tail in a mist, up to five in a storm with Space full.
            let t60 = 0.8 + 4.2 * self.space * (0.3 + 0.7 * self.rain);
            for k in 0..4 {
                self.damp[k] = libm::powf(10.0, -3.0 * ROOM_MS[k] * 0.001 / t60);
            }
        }
    }

    impl RoveSynth for Monsoon {
        fn note_on(&mut self, _note: u8, _vel: f32) {}
        fn note_off(&mut self, _note: u8) {}

        fn set_controls(&mut self, c: &Controls) {
            self.bias = 0.5 + 0.5 * c.joy_x;
            self.wind = c.joy_y;
            self.held = c.l1;
            self.strike |= c.r1;
            self.pads = c.pads;
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let channels = channels.max(1);
            self.block(out.len() / channels);
            // Wind: a narrow low band of noise from 35% rain up, never more than a murmur.
            let wind_level = if self.running { clamp((self.rain - 0.35) / 0.65, 0.0, 1.0) * 0.07 } else { 0.0 };
            let f = 2.0 * libm::sinf(core::f32::consts::PI * (260.0 + 240.0 * self.rain) / self.sr);
            // The room is fed more, and the dry rain turned down a little, as the weather grows.
            let wet = self.space * (0.25 + 0.5 * self.rain);
            let dry = 1.0 / (1.0 + 0.6 * self.rain);
            let rumble_cut = TAU * 70.0 / self.sr;
            for frame in out.chunks_mut(channels) {
                let (mut l, mut r) = (0.0, 0.0);
                for v in self.voices.iter_mut() {
                    if !v.on {
                        continue;
                    }
                    if v.wait > 0 {
                        v.wait -= 1;
                        continue;
                    }
                    v.rise = (v.rise + 1000.0 / self.sr).min(1.0);
                    let s = (sin01(v.ph1) + v.g2 * sin01(v.ph2)) * v.amp * v.rise;
                    v.ph1 = wrap01(v.ph1 + v.w1);
                    v.ph2 = wrap01(v.ph2 + v.w2);
                    if v.slide > 0 {
                        v.w1 *= v.glide;
                        v.slide -= 1;
                    }
                    v.amp *= v.decay;
                    if v.amp < 0.0003 {
                        v.on = false;
                    }
                    l += s * v.left;
                    r += s * v.right;
                }
                // How loud the drops are right now: the wind ducks under them.
                self.loud = (self.loud * 0.9995).max(fabs(l) + fabs(r));
                let duck = wind_level / (1.0 + 3.0 * self.loud);
                let mut airs = [0.0; 2];
                for (side, air) in airs.iter_mut().enumerate() {
                    let g = &mut self.gust[side];
                    let high = self.rng.bipolar() - g[0] - 0.6 * g[1];
                    g[1] += f * high;
                    g[0] += f * g[1];
                    *air = g[1] * duck * (1.0 + (if side == 0 { -0.5 } else { 0.5 }) * self.wind);
                }
                // Thunder: noise through two low filters, far away and in the middle.
                let n = self.rng.bipolar();
                self.rumble[0] += (n - self.rumble[0]) * rumble_cut;
                self.rumble[1] += (self.rumble[0] - self.rumble[1]) * rumble_cut;
                let thunder = self.rumble[1] * self.thunder * 9.0;
                let (l, r) = (l * 0.5 + airs[0] + thunder, r * 0.5 + airs[1] + thunder);

                // The room: four delay lines feeding each other through a lossless mix, a little duller each lap.
                let read: [f32; 4] = core::array::from_fn(|k| self.room[k][(self.at + ROOM_MAX - self.len[k]) % ROOM_MAX]);
                let (a, b, c, d) = (read[0] + read[1], read[0] - read[1], read[2] + read[3], read[2] - read[3]);
                let mixed = [(a + c) * 0.5, (b + d) * 0.5, (a - c) * 0.5, (b - d) * 0.5];
                for k in 0..4 {
                    let input = if k % 2 == 0 { l } else { r };
                    self.room[k][self.at] = input * 0.5 + mixed[k] * self.damp[k];
                }
                self.at = (self.at + 1) % ROOM_MAX;
                let (wl, wr) = (read[0] + read[2], read[1] + read[3]);
                let (l, r) = (sat((l * dry + wl * wet) * 1.2), sat((r * dry + wr * wet) * 1.2));
                let (l, r) = if l.is_finite() && r.is_finite() { (l, r) } else { (0.0, 0.0) };
                if channels == 1 {
                    frame[0] = (l + r) * 0.5;
                } else {
                    for (c, o) in frame.iter_mut().enumerate() {
                        *o = if c % 2 == 0 { l } else { r };
                    }
                }
            }
            if !self.room.iter().all(|line| line[self.at].is_finite()) || !self.loud.is_finite() {
                self.room.iter_mut().for_each(|line| line.iter_mut().for_each(|v| *v = 0.0));
                self.loud = 0.0;
                self.gust = [[0.0; 2]; 2];
                self.rumble = [0.0; 2];
            }
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(MonsoonApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::szyk_kit::Controls;

    fn new_app() -> MonsoonApp {
        MonsoonApp::seeded(Arc::new(Clock::new()), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), 12345)
    }

    /// An engine with the weather stopped at `weather` (0..1), settled.
    fn still(weather: f32) -> engine::Monsoon {
        let mut e = engine::Monsoon::new(48_000.0, 99);
        e.set(45.0, 0.0, 1.0, 0.6, 120.0);
        // With the cycles stopped the rain is the cycles' present value plus the bias: find the bias that gives `weather`.
        let (mut lo, mut hi) = (-1.0f32, 1.0f32);
        for _ in 0..30 {
            let mid = (lo + hi) * 0.5;
            e.set_controls(&Controls { joy_x: mid, ..Default::default() });
            for _ in 0..40 {
                e.weather_step(1.0);
            }
            if e.rain() < weather { lo = mid } else { hi = mid }
        }
        e
    }

    fn seconds(e: &mut engine::Monsoon, s: f32, channels: usize) -> Vec<f32> {
        let mut all = Vec::new();
        let mut b = vec![0.0f32; 512 * channels];
        for _ in 0..(s * 48_000.0 / 512.0) as usize {
            e.render(&mut b, channels);
            all.extend_from_slice(&b);
        }
        all
    }

    fn rms(b: &[f32]) -> f32 {
        (b.iter().map(|s| s * s).sum::<f32>() / b.len() as f32).sqrt()
    }

    #[test]
    fn a_mist_is_a_few_drops_a_second_and_a_storm_is_dozens() {
        let (mut mist, mut storm) = (still(0.05), still(0.97));
        let (d0, d1) = (mist.drops, storm.drops);
        seconds(&mut mist, 10.0, 1);
        seconds(&mut storm, 10.0, 1);
        let (m, s) = ((mist.drops - d0) as f32 / 10.0, (storm.drops - d1) as f32 / 10.0);
        assert!((0.4..3.0).contains(&m), "mist: {m} drops a second");
        assert!((35.0..110.0).contains(&s), "storm: {s} drops a second");
    }

    #[test]
    fn a_storm_is_bigger_not_louder_and_stays_in_range() {
        let (mut rain, mut storm) = (still(0.5), still(1.0));
        let (a, b) = (seconds(&mut rain, 8.0, 2), seconds(&mut storm, 8.0, 2));
        assert!(b.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        let ratio = rms(&b) / rms(&a);
        assert!((0.8..2.6).contains(&ratio), "storm against steady rain, by level: {ratio}");
        assert!(rms(&b) < 0.3, "and it leaves headroom: {}", rms(&b));
    }

    #[test]
    fn the_storm_is_drops_not_hiss() {
        // The same storm with no drops falling (the same engine, the drop voices emptied every block) is what the wind
        // and the room leave: it must be a small part of the whole.
        let mut storm = still(1.0);
        let whole = rms(&seconds(&mut storm, 6.0, 1));
        let mut bare = still(1.0);
        let mut air = Vec::new();
        let mut b = vec![0.0f32; 64];
        for _ in 0..(6.0 * 48_000.0 / 64.0) as usize {
            bare.silence_drops();
            bare.render(&mut b, 1);
            air.extend_from_slice(&b);
        }
        assert!(rms(&air) < whole * 0.4, "wind alone {} against the whole {whole}", rms(&air));
    }

    #[test]
    fn a_bucket_drips_on_the_beat() {
        // Pad 5 (second row, second column): a drip every half beat. At 120 that is four a second.
        let mut e = still(0.0);
        e.set_controls(&Controls { joy_x: -1.0, pads: std::array::from_fn(|i| if i == 5 { 1.0 } else { 0.0 }), ..Default::default() });
        let before = e.drips;
        seconds(&mut e, 10.0, 1);
        let drips = e.drips - before;
        assert!((39..=42).contains(&drips), "{drips} drips in ten seconds");
        // At half the tempo, half as many.
        e.set(45.0, 0.0, 1.0, 0.6, 60.0);
        let before = e.drips;
        seconds(&mut e, 10.0, 1);
        assert!((19..=22).contains(&(e.drips - before)), "{} at 60", e.drips - before);
    }

    #[test]
    fn lightning_moves_the_chord_and_thunder_follows() {
        let mut e = still(0.5);
        let chord = e.chord();
        let quiet = seconds(&mut e, 3.0, 1);
        e.set_controls(&Controls { joy_x: 0.0, r1: true, ..Default::default() });
        let mut b = vec![0.0f32; 512];
        e.render(&mut b, 1);
        assert!(e.chord() != chord && e.flash() > 0.5, "a strike: a new chord and a flash");
        e.set_controls(&Controls { joy_x: 0.0, ..Default::default() });
        let after = seconds(&mut e, 4.0, 1);
        // Energy under 100 Hz: a slow average of the signal.
        let low = |x: &[f32]| {
            let mut y = 0.0f32;
            (x.iter().map(|s| { y += (s - y) * 0.01; y * y }).sum::<f32>() / x.len() as f32).sqrt()
        };
        assert!(low(&after) > low(&quiet) * 3.0, "thunder: the low end rises ({} from {})", low(&after), low(&quiet));
    }

    #[test]
    fn the_weather_moves_by_itself_stops_when_held_and_never_runs_the_same_way_twice() {
        let run = |seed: u32, hold: bool| {
            let mut e = engine::Monsoon::new(48_000.0, seed);
            e.set(45.0, 1.0, 0.7, 0.6, 120.0);
            e.set_controls(&Controls { joy_x: 0.0, l1: hold, ..Default::default() });
            (0..600).map(|_| { e.weather_step(1.0); e.rain() }).collect::<Vec<f32>>()
        };
        let a = run(1, false);
        let range = a.iter().cloned().fold(0.0, f32::max) - a.iter().cloned().fold(1.0, f32::min);
        assert!(range > 0.4, "ten minutes at full Change cover a wide range of weather: {range}");
        let b = run(2, false);
        assert!(a.iter().zip(&b).any(|(x, y)| (x - y).abs() > 0.2), "another start, another day");
        let held = run(1, true);
        assert!(held.iter().all(|v| (v - held[599]).abs() < 0.05) , "L1 holds it");
    }

    #[test]
    fn it_is_stereo_takes_any_rate_and_survives_a_storm_of_controls() {
        let mut e = still(0.8);
        e.set_controls(&Controls { joy_x: 1.0, joy_y: -1.0, ..Default::default() });
        let b = seconds(&mut e, 6.0, 2);
        let (l, r) = (rms(&b.iter().step_by(2).cloned().collect::<Vec<_>>()), rms(&b.iter().skip(1).step_by(2).cloned().collect::<Vec<_>>()));
        assert!(l > r * 1.15, "wind from the right pushes the rain left: {l} {r}");

        let mut seed = 21u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        let mut out = vec![0.0f32; 512];
        for i in 0..1500 {
            if i % 300 == 0 {
                e.set_rate([22_050.0, 44_100.0, 96_000.0, 192_000.0, 48_000.0][i / 300]);
            }
            let mut c = Controls::default();
            for p in c.pads.iter_mut() {
                *p = if next() > 0.5 { next() } else { 0.0 };
            }
            c.joy_x = next() * 2.0 - 1.0;
            c.joy_y = next() * 2.0 - 1.0;
            c.l1 = next() > 0.8;
            c.r1 = next() > 0.9;
            e.set(next() * 127.0, next(), next(), next(), 20.0 + next() * 400.0);
            e.set_controls(&c);
            e.render(&mut out, 2);
            assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        }
    }

    #[test]
    fn it_is_silent_when_opened_start_makes_it_rain_and_a_note_is_a_drop() {
        let mut app = new_app();
        app.host.params.set(P_WEATHER, 100.0);
        let mut p = app.audio_processor().unwrap();
        let mut b = vec![0.0f32; 1024];
        let mut peak = |app: &mut MonsoonApp, input: &Input, blocks: usize| {
            let mut m = 0.0f32;
            for _ in 0..blocks {
                app.tick(input);
                p.process(&mut b, 2, 48_000.0);
                m = m.max(b.iter().fold(0.0, |m, s| m.max(s.abs())));
            }
            m
        };
        assert_eq!(peak(&mut app, &Input::default(), 200), 0.0, "opened: nothing sounds by itself");
        let mut keys = crate::app::MidiKeys::default();
        keys.0[72] = 100;
        assert!(peak(&mut app, &Input { midi_keys: keys, ..Default::default() }, 4) > 0.05, "a routed note is a drop");
        app.toggle_running();
        assert!(peak(&mut app, &Input::default(), 200) > 0.05, "START: it rains");
        app.toggle_running();
        peak(&mut app, &Input::default(), 600);
        assert!(peak(&mut app, &Input::default(), 50) < 0.002, "stopped: it dies away");
    }

    #[test]
    fn the_app_plays_and_the_menu_and_panel_work() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        let mut b = vec![0.0f32; 1024];
        app.tick(&Input { grid: std::array::from_fn(|i| i == 9), ..Default::default() });
        let mut loudest = 0.0f32;
        for _ in 0..100 {
            p.process(&mut b, 2, 48_000.0);
            loudest = loudest.max(b.iter().fold(0.0, |m, s| m.max(s.abs())));
        }
        assert!(loudest > 0.05, "a bucket alone is heard: {loudest}");
        assert_eq!(app.running(), Some(false));
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("the panel") };
        assert_eq!((x.kind, x.dials.len(), x.paths.len()), (9, 4, 4));
        assert!(x.kicker.contains("CHORD A") && !x.status.is_empty(), "the header names the chord and the weather: {} / {}", x.kicker, x.status);
        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(app.host.menu && matches!(app.slint_extra(), SlintExtra::None));
        assert_eq!(app.slint_rows().len(), 6);
    }
}
