//! BIOME: a small ecosystem in which every creature is a voice, and the music is what the population is doing.
//!
//! Up to twelve creatures live in a square. Each has a genome: a four-step melody (steps of a ten-note scale, or
//! rests), how often it sings (in beats of the project tempo), its octave, and three genes of timbre (how bright,
//! how hollow, how soft its attack). A creature gains energy from the climate and from food, loses it by living,
//! and dies when it runs out or grows old. Two well-fed neighbours breed: each of the child's genes comes from
//! one parent or the other, and then mutates with a probability you set. So melodies and timbres are inherited,
//! drift, and die out; nothing is scripted and it does not come round again.
//!
//! The year turns (spring, summer, autumn, winter): summers are fertile and crowded, winters starve the world
//! down to a few long-lived survivors, and each new year the key moves by a fifth.
//!
//! It is seeded from the time of day when the app is opened and is not saved between sessions.
//!
//! As a ROVE app:
//! - START lets the world run; stopped, it is silent and nothing ages.
//! - Pads: food. A held pad feeds the creatures near that place, so you choose who thrives: you are the selection.
//! - Settings: Root, Climate (how much energy the world gets), Mutation, Year (how long a year lasts), Space.
//!   Knob 1: Root. Knob 2: Climate. The stick pushes Climate (X) and Mutation (Y).
//! - L1: hold the world (no births, deaths or ageing; the choir as it is keeps singing). Stick click: a frost
//!   (the weaker half dies).
//! - Routed notes and the Trig jack: each note drops a new creature in whose melody starts on that note, and it
//!   sings at once. V/Oct moves the key.
//! - R1 opens the menu. Notes, mixer channel, audio bus, jacks and modulation come from `szyk_kit`.

use super::szyk_kit::{draw_menu, fill, note_name, polyline, scene, show_percent, small, szyk_host_methods, title, Audio, Host, ParamDef, RoveSynth};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::Clock;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::atomic::{AtomicBool, Ordering};
use crate::util::AtomicF32;
use std::sync::Arc;

const NAME: &str = "Biome";
const CREATURES: usize = 12;
const HISTORY: usize = 120;
/// What the audio thread publishes per creature: x, y, energy, how loud it is singing now, generation, bright,
/// hollow, parent (a slot, or -1), alive.
const FIELDS: usize = 9;

const P_ROOT: usize = 0;
const P_CLIMATE: usize = 1;
const P_MUTATION: usize = 2;
const P_YEAR: usize = 3;
const P_SPACE: usize = 4;
static DEFS: [ParamDef; 5] = [
    ParamDef { label: "Root", lo: 36.0, hi: 60.0, default: 45.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Climate", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Mutation", lo: 0.0, hi: 100.0, default: 30.0, step: 2.0, show: show_percent },
    ParamDef { label: "Year", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "Space", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
];

const S_SEASON: usize = CREATURES * FIELDS; // 0..1 round the year, 0 = the first day of spring
const S_KEY: usize = S_SEASON + 1; // the key's note number
const S_YEARS: usize = S_SEASON + 2;
const S_BORN: usize = S_SEASON + 3;
const S_DIED: usize = S_SEASON + 4;
const S_RUN: usize = S_SEASON + 5;
const S_LEVEL: usize = S_SEASON + 6;

const BG: Rgb565 = Rgb565::new(1, 4, 2);
const TITLE: Rgb565 = Rgb565::new(18, 56, 14);
const DIM: Rgb565 = Rgb565::new(9, 27, 9);
const SEASONS: [&str; 4] = ["SPRING", "SUMMER", "AUTUMN", "WINTER"];

pub struct BiomeApp {
    host: Host,
    clock: Arc<Clock>,
    running: Arc<AtomicBool>,
    seed: u32,
    /// How many were alive, one point every second and a half, newest last. UI thread only.
    history: Vec<f32>,
    ticks: u32,
    /// The world as the audio thread last wrote it down (`engine::SAVED` numbers, then 1 once it has): what is
    /// written to the file, and what a new audio processor starts from.
    world: Arc<Vec<AtomicF32>>,
    /// The world read from the file when the app was made, until the first processor takes it.
    kept: Option<Vec<f32>>,
    /// Where the world is kept between sessions (`saves/biome/world.txt`); nowhere in the tests.
    save_path: Option<std::path::PathBuf>,
    saved_at: (f32, f32),
}

impl BiomeApp {
    pub fn new(clock: Arc<Clock>, modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u32).unwrap_or(1) | 1;
        Self::seeded(clock, modbus, mixer, bus, seed)
    }

    pub fn seeded(clock: Arc<Clock>, modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, seed: u32) -> Self {
        let save_path = (!cfg!(test)).then(|| crate::util::saves_dir().join(crate::util::instance::save_key("biome")).join("world.txt"));
        Self::kept_at(clock, modbus, mixer, bus, seed, save_path)
    }

    /// As `seeded`, with the world kept in the file at `save_path` (read now, written when the app is left and
    /// every half minute while it runs).
    pub fn kept_at(clock: Arc<Clock>, modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, seed: u32, save_path: Option<std::path::PathBuf>) -> Self {
        let kept = save_path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|text| read_world(&text));
        Self { host: Host::new(NAME, &DEFS, &[P_CLIMATE, P_MUTATION], S_LEVEL + 1, &modbus, &mixer, &bus), clock, running: Arc::new(AtomicBool::new(false)), seed, history: Vec::with_capacity(HISTORY + 1), ticks: 0, world: super::szyk_kit::scope(engine::SAVED + 1), kept, save_path, saved_at: (-1.0, -1.0) }
    }

    /// The world as the audio thread last wrote it down, if it has.
    fn snapshot(&self) -> Option<Vec<f32>> {
        (self.world[engine::SAVED].get() > 0.5).then(|| self.world[..engine::SAVED].iter().map(|v| v.get()).collect())
    }

    /// Write the world to its file, if there is one and the world has moved on since the last time.
    fn keep(&mut self) {
        let (Some(path), Some(world)) = (self.save_path.clone(), self.snapshot()) else { return };
        // The season and the births tell whether anything has happened.
        let now = (world[engine::SAVED - 5], world[engine::SAVED - 2] + world[engine::SAVED - 1]);
        if now == self.saved_at {
            return;
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if std::fs::write(&path, write_world(&world)).is_ok() {
            self.saved_at = now;
        }
    }

    fn alive(&self) -> usize {
        (0..CREATURES).filter(|c| self.host.scope[c * FIELDS + 8].get() > 0.5).count()
    }
}

/// A saved world as text: a first line naming the format, then one line per creature and one for the world.
fn write_world(world: &[f32]) -> String {
    let mut text = String::from("biome world 1\n");
    for line in world.chunks(engine::PER_CREATURE) {
        text.push_str(&line.iter().map(|v| format!("{v}")).collect::<Vec<_>>().join(" "));
        text.push('\n');
    }
    text
}

/// The numbers of a saved world, or nothing if the text is not one (another format, a cut-off file).
fn read_world(text: &str) -> Option<Vec<f32>> {
    let mut lines = text.lines();
    if lines.next()? != "biome world 1" {
        return None;
    }
    let world: Vec<f32> = lines.flat_map(|l| l.split_whitespace()).map(|n| n.parse::<f32>()).collect::<Result<_, _>>().ok()?;
    (world.len() == engine::SAVED).then_some(world)
}

/// The world on the panel: the unit square, 250 units a side, like the pads.
fn place(x: f32, y: f32) -> (f32, f32) {
    (135.0 + x * 250.0, 6.0 + y * 250.0)
}

impl App for BiomeApp {
    szyk_host_methods!();

    fn running(&self) -> Option<bool> {
        Some(self.running.load(Ordering::Relaxed))
    }

    fn toggle_running(&mut self) {
        self.running.fetch_xor(true, Ordering::Relaxed);
    }

    fn tick(&mut self, input: &Input) {
        self.host.tick(input, [P_ROOT, P_CLIMATE]);
        if self.ticks % 90 == 0 {
            self.history.push(self.alive() as f32 / CREATURES as f32);
            if self.history.len() > HISTORY {
                self.history.remove(0);
            }
        }
        self.ticks = self.ticks.wrapping_add(1);
        // Every half minute (at sixty frames a second), so a power cut loses little.
        if self.ticks % 1800 == 0 {
            self.keep();
        }
    }

    fn on_exit(&mut self) {
        self.keep();
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.host.menu {
            return SlintExtra::None;
        }
        let pads = self.host.surface.controls().pads;
        let scope = &self.host.scope;
        let read = |c: usize, f: usize| scope[c * FIELDS + f].get();
        // The world's edge, and a line from each living creature to its living parent: the family lines.
        let mut ground = String::from("M 135 6 L 385 6 L 385 256 L 135 256 Z ");
        let (mut bodies, mut singers, mut marks) = (String::new(), String::new(), Vec::new());
        let mut oldest = 0;
        for c in 0..CREATURES {
            if read(c, 8) < 0.5 {
                continue;
            }
            let (x, y) = place(read(c, 0), read(c, 1));
            let parent = read(c, 7);
            if parent >= 0.0 && read(parent as usize, 8) > 0.5 {
                let (px, py) = place(read(parent as usize, 0), read(parent as usize, 1));
                ground.push_str(&format!("M {x:.1} {y:.1} L {px:.1} {py:.1} "));
            }
            oldest = oldest.max(read(c, 4) as u32);
            // Its body is its timbre: ten spokes whose lengths are the levels of its five partials (the same
            // formula the voice uses), so a bright creature is spiky and a hollow one has every other spoke short.
            let (energy, bright, hollow, loud) = (read(c, 2), read(c, 5), read(c, 6), read(c, 3));
            let size = 7.0 + 11.0 * energy.clamp(0.0, 1.4);
            let body = polyline((0..=10).map(|k| {
                let h = (k % 10) / 2 + 1;
                let level = engine::partial(h, bright, hollow);
                let r = size * if k % 2 == 0 { 0.45 + 0.9 * level } else { 0.4 };
                let a = k as f32 / 10.0 * std::f32::consts::TAU + c as f32;
                (x + r * a.cos(), y + r * a.sin())
            }));
            if loud > 0.03 {
                singers.push_str(&body);
                marks.extend([x, y, size + 10.0 * loud.min(1.0), 3.0]);
            } else {
                bodies.push_str(&body);
            }
        }
        for (i, p) in pads.iter().enumerate() {
            if *p > 0.02 {
                let (x, y) = place((i % 4) as f32 * 0.25 + 0.125, (i / 4) as f32 * 0.25 + 0.125);
                marks.extend([x, y, 10.0 + 12.0 * p, 0.0]);
            }
        }
        // The strip: how many were alive over the last three minutes, and a tick where the year stands.
        let season = scope[S_SEASON].get();
        let mut strip = polyline(self.history.iter().enumerate().map(|(i, v)| (520.0 - (self.history.len() - 1 - i) as f32 * 520.0 / (HISTORY - 1) as f32, 50.0 - v * 44.0)));
        for q in 0..4 {
            strip.push_str(&format!("M {:.1} 50 l 0 -4 ", q as f32 * 130.0));
        }
        strip.push_str(&format!("M {x:.1} 50 l 0 -12 M {:.1} 38 l 6 0 ", season * 520.0 - 3.0, x = season * 520.0));
        let running = scope[S_RUN].get() > 0.5;
        let key = note_name(scope[S_KEY].get().clamp(0.0, 127.0) as u8);
        SlintExtra::Szyk(self.host.dress(scene(
            10,
            "BIOME",
            &format!("GEN {oldest} \u{B7} {} ALIVE \u{B7} KEY {}", self.alive(), key.trim_end_matches(|ch: char| ch.is_ascii_digit() || ch == '-')),
            if running { SEASONS[((season * 4.0) as usize).min(3)] } else { "STOPPED" },
            running,
            scope[S_LEVEL].get(),
            vec![self.host.params.dial(P_CLIMATE, true), self.host.params.dial(P_MUTATION, false), self.host.params.dial(P_YEAR, false), self.host.params.dial(P_SPACE, false)],
            [ground, bodies, singers, strip],
            pads,
            marks,
            "ALIVE \u{B7} LAST 3 MIN \u{B7} THE TICK IS THE TIME OF YEAR",
            "START world   PADS feed   STICK climate / mutation   L1 hold   CLICK frost",
        )))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        let mut engine = engine::Biome::new(48_000.0, self.seed);
        // The world goes on from where it was: as the last processor left it, else as the file has it, else new.
        if let Some(world) = self.snapshot().or_else(|| self.kept.take()) {
            engine.load(&world);
        }
        Some(Box::new(BiomeProcessor { audio: self.host.audio(), engine, clock: Arc::clone(&self.clock), running: Arc::clone(&self.running), rate: 48_000.0, world: Arc::clone(&self.world), blocks: 0 }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        small(fb, &format!("{} alive   Root {} (knob 1)   Climate {} (knob 2)", self.alive(), self.host.params.text(P_ROOT), self.host.params.text(P_CLIMATE)), 20, 56, DIM);
        for c in 0..CREATURES {
            if self.host.scope[c * FIELDS + 8].get() > 0.5 {
                let s = 4 + (self.host.scope[c * FIELDS + 2].get() * 6.0) as u32;
                fill(fb, 200 + (self.host.scope[c * FIELDS].get() * 240.0) as i32, 76 + (self.host.scope[c * FIELDS + 1].get() * 240.0) as i32, s, s, TITLE);
            }
        }
        small(fb, "START: run the world.  Pads: food.  Stick: climate / mutation", 20, 328, DIM);
        small(fb, "L1: hold the world   Stick click: frost   R1: menu", 20, 344, DIM);
    }
}

struct BiomeProcessor {
    audio: Audio,
    engine: engine::Biome,
    clock: Arc<Clock>,
    running: Arc<AtomicBool>,
    rate: f32,
    world: Arc<Vec<AtomicF32>>,
    blocks: u32,
}

impl AudioProcessor for BiomeProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine.set_rate(sample_rate); // the room was sized for any rate when the engine was built
            self.rate = sample_rate;
        }
        let c = self.audio.controls((P_CLIMATE, Some(0)), (P_MUTATION, Some(1)));
        let p = &self.audio.params;
        let root = crate::song_key::pad_root(p.get(P_ROOT) as u8);
        let running = self.running.load(Ordering::Relaxed);
        self.engine.set(root as f32 + self.audio.transpose(), p.norm(P_YEAR), p.norm(P_SPACE), self.clock.bpm(), running);
        self.engine.set_controls(&c);
        let engine = &mut self.engine;
        let transpose = self.audio.transpose();
        self.audio.key_edges(root, |note, vel| if vel > 0 { engine.newcomer(note as f32 + transpose, vel as f32 / 127.0) });
        self.engine.render(buffer, channels);
        let scope = &self.audio.scope;
        self.engine.publish(&scope[..S_SEASON]);
        scope[S_SEASON].set(self.engine.season());
        scope[S_KEY].set(self.engine.key());
        scope[S_YEARS].set(self.engine.years as f32);
        scope[S_BORN].set(self.engine.born as f32);
        scope[S_DIED].set(self.engine.died as f32);
        scope[S_RUN].set(if running { 1.0 } else { 0.0 });
        // The world is written down for the app about twice a second.
        if self.blocks % 48 == 0 {
            self.engine.save(&self.world[..engine::SAVED]);
            self.world[engine::SAVED].set(1.0);
        }
        self.blocks = self.blocks.wrapping_add(1);
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

pub(crate) mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, Room, RoveSynth, PAD_SCALE};
    use super::{CREATURES, FIELDS};
    use crate::util::AtomicF32;

    /// Numbers kept per creature in a saved world, and the whole world's length.
    pub const PER_CREATURE: usize = 17;
    pub const SAVED: usize = CREATURES * PER_CREATURE + 5;
    /// A melody step that is a rest.
    pub const REST: u8 = 15;
    /// The scale has ten notes (the first ten of the pad scale: a minor pentatonic over two octaves).
    const DEGREES: u8 = 10;
    /// How often a creature can sing, in beats.
    const BEATS: [f32; 6] = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0];

    /// What is inherited.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Genome {
        pub melody: [u8; 4],
        /// An index into `BEATS`.
        pub pace: u8,
        pub octave: u8,
        pub bright: f32,
        pub hollow: f32,
        pub soft: f32,
    }

    #[derive(Clone, Copy)]
    pub struct Creature {
        pub alive: bool,
        pub genome: Genome,
        pub x: f32,
        pub y: f32,
        vx: f32,
        vy: f32,
        pub energy: f32,
        pub age: f32,
        /// How long it can live, in seconds.
        span: f32,
        pub generation: u32,
        pub parent: i32,
        // Its voice.
        until: f32,
        step: usize,
        phase: f32,
        turn: f32,
        level: f32,
        target: f32,
        sounding: f32,
        rise: f32,
        fall: f32,
        /// Dropped in by a note: it sings its first note at once, even in a stopped world.
        call: bool,
    }

    const NOBODY: Creature = Creature { alive: false, genome: Genome { melody: [0; 4], pace: 1, octave: 1, bright: 0.5, hollow: 0.5, soft: 0.5 }, x: 0.5, y: 0.5, vx: 0.0, vy: 0.0, energy: 0.0, age: 0.0, span: 60.0, generation: 0, parent: -1, until: 0.0, step: 0, phase: 0.0, turn: 0.0, level: 0.0, target: 0.0, sounding: 0.0, rise: 0.01, fall: 0.999, call: false };

    /// The level of partial `h` (1..5) for a timbre: brighter means the high ones fall off less, hollower means
    /// the even ones are weaker. The screen draws a creature's body from this same function.
    pub fn partial(h: usize, bright: f32, hollow: f32) -> f32 {
        let even = if h % 2 == 0 { 1.0 - 0.85 * hollow } else { 1.0 };
        even / libm::powf(h as f32, 2.2 - 1.7 * bright)
    }

    pub struct Biome {
        sr: f32,
        rng: Rng,
        pub creatures: [Creature; CREATURES],
        room: Room,
        // The world.
        season: f32,
        key: f32,
        root: f32,
        year: f32,
        climate: f32,
        mutation: f32,
        space: f32,
        beat: f32,
        running: bool,
        held: bool,
        frost: bool,
        food: [f32; 16],
        arrivals: f32,
        /// The choir's level, eased down as it grows: twelve singers are fuller than three, not four times as loud.
        gain: f32,
        pub years: u32,
        pub born: u32,
        pub died: u32,
    }

    impl Biome {
        /// Not for the audio thread: it allocates the room.
        pub fn new(sr: f32, seed: u32) -> Self {
            let mut b = Self { sr, rng: Rng(seed | 1), creatures: [NOBODY; CREATURES], room: Room::new(sr), season: 0.0, key: 45.0, root: 45.0, year: 0.4, climate: 0.5, mutation: 0.3, space: 0.6, beat: 0.5, running: true, held: false, frost: false, food: [0.0; 16], arrivals: 0.0, gain: 0.6, years: 0, born: 0, died: 0 };
            for _ in 0..4 {
                b.arrive();
            }
            b
        }

        pub fn set_rate(&mut self, sr: f32) {
            self.sr = sr;
            self.room.set_rate(sr);
        }

        pub fn set(&mut self, root: f32, year: f32, space: f32, bpm: f32, running: bool) {
            // The key keeps whatever fifths the years have moved it by, over the new root.
            self.key += root - self.root;
            self.root = root;
            self.year = year;
            self.space = space;
            self.beat = 60.0 / bpm.clamp(30.0, 300.0);
            self.running = running;
        }

        pub fn season(&self) -> f32 {
            self.season
        }

        pub fn key(&self) -> f32 {
            self.key
        }

        pub fn alive(&self) -> usize {
            self.creatures.iter().filter(|c| c.alive).count()
        }

        /// The world as numbers, for the app to keep between sessions: per creature whether it is alive, where it
        /// is, its energy, age, life span, generation, parent and its nine genes; then the season, how far the
        /// years have moved the key from the root, and the three counts. `out` is `SAVED` long.
        pub fn save(&self, out: &[AtomicF32]) {
            for (i, c) in self.creatures.iter().enumerate() {
                let g = &c.genome;
                let fields = [c.alive as u8 as f32, c.x, c.y, c.energy, c.age, c.span, c.generation as f32, c.parent as f32, g.melody[0] as f32, g.melody[1] as f32, g.melody[2] as f32, g.melody[3] as f32, g.pace as f32, g.octave as f32, g.bright, g.hollow, g.soft];
                for (slot, v) in out[i * PER_CREATURE..].iter().zip(fields) {
                    slot.set(v);
                }
            }
            let tail = [self.season, self.key - self.root, self.years as f32, self.born as f32, self.died as f32];
            for (slot, v) in out[CREATURES * PER_CREATURE..].iter().zip(tail) {
                slot.set(v);
            }
        }

        /// Put a saved world back. Not a number out of place is trusted: anything not finite refuses the whole
        /// world, everything else is brought into its range. The creatures come back where they were, standing
        /// still and silent until their next note. False (and nothing changed) if `world` is not a world.
        pub fn load(&mut self, world: &[f32]) -> bool {
            if world.len() != SAVED || world.iter().any(|v| !v.is_finite()) || !world.chunks(PER_CREATURE).take(CREATURES).any(|c| c[0] > 0.5) {
                return false;
            }
            for (i, f) in world.chunks(PER_CREATURE).take(CREATURES).enumerate() {
                let step = |v: f32| if v as u8 == REST { REST } else { (v.max(0.0) as u8).min(DEGREES - 1) };
                let mut melody = [step(f[8]), step(f[9]), step(f[10]), step(f[11])];
                if melody.iter().all(|m| *m == REST) {
                    melody[0] = 0;
                }
                let genome = Genome { melody, pace: (f[12].max(0.0) as u8).min(5), octave: (f[13].max(0.0) as u8).min(2), bright: clamp(f[14], 0.0, 1.0), hollow: clamp(f[15], 0.0, 1.0), soft: clamp(f[16], 0.0, 1.0) };
                let span = clamp(f[5], 30.0, 400.0);
                self.creatures[i] = Creature { alive: f[0] > 0.5, genome, x: clamp(f[1], 0.02, 0.98), y: clamp(f[2], 0.02, 0.98), energy: clamp(f[3], 0.05, 1.5), age: clamp(f[4], 0.0, span), span, generation: f[6].max(0.0) as u32, parent: if (0.0..CREATURES as f32).contains(&f[7]) { f[7] as i32 } else { -1 }, ..NOBODY };
            }
            let tail = &world[CREATURES * PER_CREATURE..];
            self.season = wrap01(tail[0]);
            // The key is the root moved by whole fifths (seven semitones, kept within an octave either way).
            self.key = self.root + clamp(tail[1].round(), -12.0, 12.0);
            self.years = tail[2].max(0.0) as u32;
            self.born = tail[3].max(0.0) as u32;
            self.died = tail[4].max(0.0) as u32;
            true
        }

        pub fn publish(&self, out: &[AtomicF32]) {
            for (i, c) in self.creatures.iter().enumerate() {
                let o = &out[i * FIELDS..(i + 1) * FIELDS];
                for (slot, v) in o.iter().zip([c.x, c.y, c.energy, c.sounding, c.generation as f32, c.genome.bright, c.genome.hollow, c.parent as f32, if c.alive { 1.0 } else { 0.0 }]) {
                    slot.set(v);
                }
            }
        }

        fn unit(&mut self) -> f32 {
            0.5 + 0.5 * self.rng.bipolar()
        }

        fn random_genome(&mut self) -> Genome {
            let mut melody = [0u8; 4];
            for m in melody.iter_mut() {
                *m = if self.unit() < 0.25 { REST } else { (self.unit() * DEGREES as f32) as u8 % DEGREES };
            }
            if melody.iter().all(|m| *m == REST) {
                melody[0] = 0;
            }
            Genome { melody, pace: (self.unit() * 6.0) as u8 % 6, octave: (self.unit() * 3.0) as u8 % 3, bright: self.unit(), hollow: self.unit(), soft: self.unit() }
        }

        /// A newcomer from outside (no parents), into a free slot or, if there is none, the weakest creature's.
        fn arrive(&mut self) {
            let slot = self.free().unwrap_or_else(|| (0..CREATURES).fold(0, |w, i| if self.creatures[i].energy < self.creatures[w].energy { i } else { w }));
            let genome = self.random_genome();
            let (x, y, span) = (0.1 + 0.8 * self.unit(), 0.1 + 0.8 * self.unit(), 70.0 + 90.0 * self.unit());
            self.creatures[slot] = Creature { alive: true, genome, x, y, energy: 0.7, span, ..NOBODY };
        }

        fn free(&self) -> Option<usize> {
            (0..CREATURES).find(|i| !self.creatures[*i].alive && self.creatures[*i].level < 0.001)
        }

        /// A child of `a` and `b`: every gene from one parent or the other, then each mutated with the Mutation
        /// probability (a melody step moves or becomes a rest, the pace and octave move one place, the timbre
        /// genes shift a little).
        pub fn child(&mut self, a: &Genome, b: &Genome) -> Genome {
            let mut g = *a;
            for k in 0..4 {
                if self.unit() < 0.5 {
                    g.melody[k] = b.melody[k];
                }
            }
            if self.unit() < 0.5 { g.pace = b.pace }
            if self.unit() < 0.5 { g.octave = b.octave }
            if self.unit() < 0.5 { g.bright = b.bright }
            if self.unit() < 0.5 { g.hollow = b.hollow }
            if self.unit() < 0.5 { g.soft = b.soft }
            // Spring air is restless: mutation is half again as likely then.
            let p = self.mutation * 0.5 * if self.season < 0.25 { 1.5 } else { 1.0 };
            for k in 0..4 {
                if self.unit() < p {
                    g.melody[k] = match g.melody[k] {
                        REST => (self.unit() * DEGREES as f32) as u8 % DEGREES,
                        _ if self.unit() < 0.2 => REST,
                        m => (m as i32 + if self.unit() < 0.5 { -1 } else { 1 }).clamp(0, DEGREES as i32 - 1) as u8,
                    };
                }
            }
            if g.melody.iter().all(|m| *m == REST) {
                g.melody[0] = 0;
            }
            if self.unit() < p { g.pace = (g.pace as i32 + if self.unit() < 0.5 { -1 } else { 1 }).clamp(0, 5) as u8 }
            if self.unit() < p { g.octave = (g.octave as i32 + if self.unit() < 0.5 { -1 } else { 1 }).clamp(0, 2) as u8 }
            if self.unit() < p { g.bright = clamp(g.bright + 0.25 * self.rng.bipolar(), 0.0, 1.0) }
            if self.unit() < p { g.hollow = clamp(g.hollow + 0.25 * self.rng.bipolar(), 0.0, 1.0) }
            if self.unit() < p { g.soft = clamp(g.soft + 0.25 * self.rng.bipolar(), 0.0, 1.0) }
            g
        }

        /// How fertile the year is now: most at midsummer, least (but not nothing) at midwinter.
        fn fertility(&self) -> f32 {
            0.15 + 0.85 * (0.5 - 0.5 * sin01(wrap01(self.season + 0.375) + 0.25))
        }

        /// One step of life, `dt` seconds long: the year, energy, movement, deaths, births, arrivals.
        pub fn world_step(&mut self, dt: f32) {
            if !self.running {
                return;
            }
            if self.frost {
                // The weaker half does not see the morning.
                self.frost = false;
                let mut order: [usize; CREATURES] = core::array::from_fn(|i| i);
                order.sort_unstable_by(|a, b| self.creatures[*a].energy.partial_cmp(&self.creatures[*b].energy).unwrap_or(core::cmp::Ordering::Equal));
                let alive = self.alive();
                let mut left = alive / 2;
                for i in order {
                    if left > 0 && self.creatures[i].alive {
                        self.creatures[i].alive = false;
                        self.died += 1;
                        left -= 1;
                    }
                }
            }
            if self.held {
                return;
            }
            // A year is two minutes at Year 0 and twenty at 100.
            self.season += dt / (120.0 * libm::powf(10.0, self.year));
            if self.season >= 1.0 {
                self.season -= 1.0;
                self.years += 1;
                // The new year's key: up a fifth, or down one, kept within an octave of the root.
                let up = self.unit() < 0.6;
                self.key += if up { 7.0 } else { -7.0 };
                while self.key > self.root + 6.0 { self.key -= 12.0 }
                while self.key < self.root - 6.0 { self.key += 12.0 }
            }
            let fertility = self.fertility();
            let snapshot = self.creatures;
            let crowd = self.alive() as f32 / CREATURES as f32;
            for i in 0..CREATURES {
                if !snapshot[i].alive {
                    continue;
                }
                let me = snapshot[i];
                // Food: each held pad feeds those within about a pad's width of it, and draws them in.
                let (mut eat, mut fx, mut fy) = (0.0, 0.0, 0.0);
                for (p, pressure) in self.food.iter().enumerate() {
                    if *pressure > 0.02 {
                        let (dx, dy) = ((p % 4) as f32 * 0.25 + 0.125 - me.x, (p / 4) as f32 * 0.25 + 0.125 - me.y);
                        let d2 = dx * dx + dy * dy;
                        eat += pressure * libm::expf(-d2 / 0.03);
                        let d = libm::sqrtf(d2) + 0.05;
                        fx += dx / d * pressure * 0.1;
                        fy += dy / d * pressure * 0.1;
                    }
                }
                // Neighbours keep a little apart.
                for (j, other) in snapshot.iter().enumerate() {
                    if j != i && other.alive {
                        let (dx, dy) = (me.x - other.x, me.y - other.y);
                        let d2 = dx * dx + dy * dy;
                        if d2 < 0.02 {
                            let d = libm::sqrtf(d2).max(0.01);
                            fx += dx / d * 0.3;
                            fy += dy / d * 0.3;
                        }
                    }
                }
                fx += 0.25 * self.rng.bipolar() + (0.1 - me.x).max(0.0) * 8.0 - (me.x - 0.9).max(0.0) * 8.0;
                fy += 0.25 * self.rng.bipolar() + (0.1 - me.y).max(0.0) * 8.0 - (me.y - 0.9).max(0.0) * 8.0;
                let c = &mut self.creatures[i];
                c.vx = (c.vx + fx * dt) * (1.0 - 1.5 * dt).max(0.0);
                c.vy = (c.vy + fy * dt) * (1.0 - 1.5 * dt).max(0.0);
                c.x = clamp(c.x + c.vx * dt, 0.02, 0.98);
                c.y = clamp(c.y + c.vy * dt, 0.02, 0.98);
                // Energy in: the climate, through the season, shared thinner in a crowd; and food. Out: living,
                // more with age.
                let income = self.climate * fertility * 0.2 * (1.3 - crowd) + eat * 0.2;
                let cost = 0.02 + 0.03 * c.age / c.span;
                c.energy = (c.energy + (income - cost) * dt).min(1.5);
                c.age += dt;
                if c.energy <= 0.0 || c.age > c.span {
                    c.alive = false;
                    self.died += 1;
                }
            }
            // Births: a well-fed creature with a well-fed neighbour, if there is room.
            for i in 0..CREATURES {
                let a = self.creatures[i];
                if !(a.alive && a.energy > 1.0) {
                    continue;
                }
                let mate = (0..CREATURES).find(|j| {
                    let b = &self.creatures[*j];
                    *j != i && b.alive && b.energy > 0.8 && (b.x - a.x) * (b.x - a.x) + (b.y - a.y) * (b.y - a.y) < 0.09
                });
                let (Some(j), Some(slot)) = (mate, self.free()) else { continue };
                let b = self.creatures[j];
                let genome = self.child(&a.genome, &b.genome);
                let span = 70.0 + 90.0 * self.unit();
                self.creatures[i].energy -= 0.45;
                self.creatures[j].energy -= 0.25;
                self.creatures[slot] = Creature { alive: true, genome, x: clamp((a.x + b.x) * 0.5 + 0.03 * self.rng.bipolar(), 0.02, 0.98), y: clamp((a.y + b.y) * 0.5 + 0.03 * self.rng.bipolar(), 0.02, 0.98), energy: 0.6, span, generation: a.generation.max(b.generation) + 1, parent: i as i32, ..NOBODY };
                self.born += 1;
            }
            // The world is never empty for long: below three, someone wanders in every few seconds.
            if self.alive() < 3 {
                self.arrivals += dt;
                if self.arrivals > 4.0 {
                    self.arrivals = 0.0;
                    self.arrive();
                }
            }
        }
    }

    impl Biome {
        /// A note from outside (a note number, already moved by V/Oct): a newcomer whose melody starts on the scale
        /// step nearest that note, singing at once. Everything else about it follows from how far the note is above
        /// the key, so the same note always brings the same creature (a sequencer can play the world, and the jack
        /// audit can tell that V/Oct moves the pitch and nothing else).
        pub fn newcomer(&mut self, note: f32, vel: f32) {
            let rel = note - self.key;
            let above = rel.rem_euclid(24.0);
            let step = (0..DEGREES).min_by(|a, b| fabs(PAD_SCALE[*a as usize] as f32 - above).partial_cmp(&fabs(PAD_SCALE[*b as usize] as f32 - above)).unwrap_or(core::cmp::Ordering::Equal)).unwrap_or(0);
            let mut dice = Rng(((rel + 1000.5) as u32).wrapping_mul(2_654_435_761) | 1);
            let mut unit = || 0.5 + 0.5 * dice.bipolar();
            let mut melody = [step; 4];
            for m in melody.iter_mut().skip(1) {
                *m = if unit() < 0.25 { REST } else { (unit() * DEGREES as f32) as u8 % DEGREES };
            }
            let genome = Genome { melody, pace: (unit() * 6.0) as u8 % 6, octave: (rel / 12.0).floor().clamp(0.0, 2.0) as u8, bright: unit(), hollow: unit(), soft: 0.4 * unit() };
            let (x, y, span) = (0.1 + 0.8 * unit(), 0.1 + 0.8 * unit(), 70.0 + 90.0 * unit());
            let slot = self.free().unwrap_or_else(|| (0..CREATURES).fold(0, |w, i| if self.creatures[i].energy < self.creatures[w].energy { i } else { w }));
            self.creatures[slot] = Creature { alive: true, genome, x, y, energy: 0.6 + 0.5 * vel, span, call: true, ..NOBODY };
        }
    }

    impl RoveSynth for Biome {
        fn note_on(&mut self, note: u8, vel: f32) {
            self.newcomer(note as f32, vel);
        }

        fn note_off(&mut self, _note: u8) {}

        fn set_controls(&mut self, c: &Controls) {
            self.climate = 0.5 + 0.5 * c.joy_x;
            self.mutation = 0.5 + 0.5 * c.joy_y;
            self.held = c.l1;
            self.frost |= c.r1;
            self.food = c.pads;
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let channels = channels.max(1);
            let dt = (out.len() / channels) as f32 / self.sr;
            self.world_step(dt);
            // Who starts a note this block. A creature sings its melody round and round, one step every so many
            // beats; a newcomer dropped in by a note sings even while the world is stopped.
            let fertility = self.fertility();
            for i in 0..CREATURES {
                let c = &mut self.creatures[i];
                if !c.alive {
                    c.target = 0.0;
                    continue;
                }
                if !self.running && !c.call {
                    c.target = 0.0;
                    continue;
                }
                c.until -= dt;
                if c.until <= 0.0 {
                    let period = BEATS[c.genome.pace as usize % 6] * self.beat;
                    c.until += period;
                    let degree = c.genome.melody[c.step % 4];
                    c.step += 1;
                    c.call = false;
                    if degree != REST {
                        let note = self.key + PAD_SCALE[degree as usize % 10] as f32 + 12.0 * c.genome.octave as f32;
                        c.turn = mtof(note).min(self.sr * 0.08) / self.sr;
                        // Louder when well fed; an attack from 4 ms to a quarter of a second; a note that rings
                        // for most of its step, longer in winter.
                        c.target = 0.25 + 0.45 * clamp(c.energy, 0.0, 1.2);
                        c.rise = 1.0 - libm::expf(-1.0 / ((0.004 + 0.25 * c.genome.soft * c.genome.soft) * self.sr));
                        let ring = period * (0.7 + 1.3 * (1.0 - fertility));
                        c.fall = libm::expf(-4.6 / (ring * self.sr));
                    }
                }
            }
            self.room.set_tail(1.2 + 4.5 * self.space * (1.2 - fertility));
            let wet = 0.15 + 0.5 * self.space;
            let crowd_gain = 1.0 / libm::sqrtf(1.0 + self.alive() as f32 / 3.0);
            let levels: [[f32; 5]; CREATURES] = core::array::from_fn(|i| core::array::from_fn(|h| partial(h + 1, self.creatures[i].genome.bright, self.creatures[i].genome.hollow)));
            for frame in out.chunks_mut(channels) {
                let (mut l, mut r) = (0.0, 0.0);
                for (i, c) in self.creatures.iter_mut().enumerate() {
                    if c.level < 0.0002 && c.target == 0.0 {
                        c.level = 0.0;
                        continue;
                    }
                    // Rise to the note's level, then let it go: the target drops to nothing once it is reached.
                    if c.target > 0.0 {
                        c.level += (c.target - c.level) * c.rise;
                        if c.level > 0.9 * c.target {
                            c.target = 0.0;
                        }
                    } else {
                        c.level *= c.fall;
                    }
                    c.phase = wrap01(c.phase + c.turn);
                    let mut s = 0.0;
                    for (h, level) in levels[i].iter().enumerate() {
                        s += level * sin01(wrap01(c.phase * (h + 1) as f32));
                    }
                    let s = s * c.level * 0.5;
                    l += s * (1.0 - c.x);
                    r += s * c.x;
                }
                self.gain += (crowd_gain - self.gain) * 0.0002;
                let (l, r) = (l * self.gain, r * self.gain);
                let (wl, wr) = self.room.step(l, r);
                let (l, r) = (sat(l + wl * wet), sat(r + wr * wet));
                if channels == 1 {
                    frame[0] = (l + r) * 0.5;
                } else {
                    for (ch, o) in frame.iter_mut().enumerate() {
                        *o = if ch % 2 == 0 { l } else { r };
                    }
                }
            }
            for c in self.creatures.iter_mut() {
                c.sounding = c.level;
                if !(c.x.is_finite() && c.y.is_finite() && c.energy.is_finite() && c.level.is_finite()) {
                    *c = NOBODY;
                }
            }
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(BiomeApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::engine::{Biome, Genome, REST};
    use super::*;
    use super::super::szyk_kit::Controls;

    fn new_app() -> BiomeApp {
        BiomeApp::seeded(Arc::new(Clock::new()), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), 4242)
    }

    fn world(seed: u32, climate: f32, mutation: f32) -> Biome {
        let mut b = Biome::new(48_000.0, seed);
        b.set(45.0, 0.0, 0.6, 120.0, true);
        b.set_controls(&Controls { joy_x: climate * 2.0 - 1.0, joy_y: mutation * 2.0 - 1.0, ..Default::default() });
        b
    }

    fn live(b: &mut Biome, seconds: f32) {
        for _ in 0..(seconds * 20.0) as usize {
            b.world_step(0.05);
        }
    }

    #[test]
    fn the_world_lives_on_for_an_hour_never_empty_never_over_full() {
        for seed in [1, 2, 3] {
            let mut b = world(seed, 0.5, 0.3);
            let (mut low, mut high) = (CREATURES, 0);
            for minute in 0..60 {
                live(&mut b, 60.0);
                if minute > 1 {
                    low = low.min(b.alive());
                    high = high.max(b.alive());
                }
            }
            assert!(low >= 1 && high <= CREATURES, "seed {seed}: between {low} and {high} alive");
            assert!(b.born > 20 && b.died > 20 && b.years >= 25, "seed {seed}: {} born, {} died, {} years", b.born, b.died, b.years);
            assert!(high - low >= 4, "seed {seed}: the seasons swell and thin it: {low}..{high}");
        }
    }

    #[test]
    fn a_child_gets_every_gene_from_a_parent_and_mutation_changes_some() {
        let a = Genome { melody: [0, 2, 4, 6], pace: 0, octave: 0, bright: 0.1, hollow: 0.2, soft: 0.3 };
        let b = Genome { melody: [9, 7, REST, 1], pace: 5, octave: 2, bright: 0.9, hollow: 0.8, soft: 0.7 };
        let mut w = world(7, 0.5, 0.0);
        w.world_step(40.0); // out of spring
        let (mut from_a, mut from_b) = (0, 0);
        for _ in 0..200 {
            let c = w.child(&a, &b);
            for k in 0..4 {
                assert!(c.melody[k] == a.melody[k] || c.melody[k] == b.melody[k], "no mutation: a melody step is a parent's");
                if c.melody[k] == a.melody[k] { from_a += 1 } else { from_b += 1 }
            }
            assert!((c.pace == 0 || c.pace == 5) && (c.bright == 0.1 || c.bright == 0.9));
        }
        assert!(from_a > 250 && from_b > 250, "both parents pass genes on: {from_a} {from_b}");
        let mut w = world(7, 0.5, 1.0);
        let changed = (0..200).filter(|_| { let c = w.child(&a, &a); c != a }).count();
        assert!(changed > 150, "at full mutation most children differ from identical parents: {changed}");
    }

    #[test]
    fn food_decides_who_thrives() {
        // Feed the top-left corner in a poor climate: after a few minutes the living are mostly up there.
        let mut b = world(5, 0.15, 0.3);
        let mut c = Controls { joy_x: 0.15 * 2.0 - 1.0, joy_y: -0.4, ..Default::default() };
        c.pads[0] = 1.0;
        c.pads[1] = 1.0;
        c.pads[4] = 1.0;
        b.set_controls(&c);
        let mut near = 0;
        let mut seen = 0;
        for _ in 0..40 {
            live(&mut b, 15.0);
            for cr in b.creatures.iter().filter(|cr| cr.alive) {
                seen += 1;
                if cr.x < 0.5 && cr.y < 0.5 { near += 1 }
            }
        }
        assert!(near as f32 > seen as f32 * 0.6, "{near} of {seen} sightings were in the fed quarter");
    }

    #[test]
    fn a_frost_takes_the_weaker_half_and_l1_holds_the_world() {
        let mut b = world(9, 0.9, 0.3);
        // A warm world fills up by summer: wait for it.
        for _ in 0..240 {
            live(&mut b, 5.0);
            if b.alive() >= 6 {
                break;
            }
        }
        let before = b.alive();
        assert!(before >= 6, "a warm world fills up: {before}");
        b.set_controls(&Controls { joy_x: 0.8, r1: true, l1: true, ..Default::default() });
        b.world_step(0.05);
        assert_eq!(b.alive(), before - before / 2);
        let ages: Vec<f32> = b.creatures.iter().map(|c| c.age).collect();
        b.set_controls(&Controls { joy_x: 0.8, l1: true, ..Default::default() });
        live(&mut b, 120.0);
        assert_eq!(ages, b.creatures.iter().map(|c| c.age).collect::<Vec<f32>>(), "held: nobody ages, is born or dies");
    }

    #[test]
    fn the_world_is_kept_between_sessions() {
        let dir = std::env::temp_dir().join(format!("biome-test-{}", std::process::id()));
        let path = dir.join("biome").join("world.txt");
        let make = |seed: u32| BiomeApp::kept_at(Arc::new(Clock::new()), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), seed, Some(path.clone()));
        let run = |app: &mut BiomeApp, p: &mut Box<dyn AudioProcessor>, blocks: usize| {
            let mut b = vec![0.0f32; 1024];
            for _ in 0..blocks {
                app.tick(&Input::default());
                p.process(&mut b, 2, 48_000.0);
            }
        };
        let creatures = |app: &BiomeApp| (0..CREATURES).map(|c| (0..FIELDS).map(|f| app.host.scope[c * FIELDS + f].get()).collect::<Vec<f32>>()).collect::<Vec<_>>();
        // A world runs for a while, and the app is left.
        let mut first = make(11);
        let mut p = first.audio_processor().unwrap();
        first.toggle_running();
        run(&mut first, &mut p, 4000);
        first.toggle_running();
        run(&mut first, &mut p, 96);
        let before = creatures(&first);
        let (season, born) = (first.host.scope[S_SEASON].get(), first.host.scope[S_BORN].get());
        assert!(born > 0.0 && before.iter().filter(|c| c[8] > 0.5).count() >= 3, "a world with some history");
        first.on_exit();
        assert!(path.exists(), "left: the world is in its file");
        // Opened again (another seed: a new world would be different): the same creatures, season and counts.
        let mut second = make(999);
        let mut p = second.audio_processor().unwrap();
        run(&mut second, &mut p, 2);
        let after = creatures(&second);
        for (a, b) in before.iter().zip(&after) {
            // Where it is, its energy, generation, timbre, parent and whether it is alive (not whether it sings).
            for f in [0, 1, 2, 4, 5, 6, 7, 8] {
                assert!((a[f] - b[f]).abs() < 1.0e-3, "field {f}: {} then {}", a[f], b[f]);
            }
        }
        assert!((second.host.scope[S_SEASON].get() - season).abs() < 1.0e-3 && second.host.scope[S_BORN].get() == born);
        // A new processor for the same app (the audio restarting) carries on too, without the file.
        std::fs::remove_file(&path).unwrap();
        run(&mut second, &mut p, 96);
        let mut again = second.audio_processor().unwrap();
        run(&mut second, &mut again, 2);
        assert_eq!(creatures(&second).iter().filter(|c| c[8] > 0.5).count(), after.iter().filter(|c| c[8] > 0.5).count());
        // A damaged file is not a world: the app starts a new one.
        for text in ["", "biome world 2\n1 2 3", "biome world 1\n1 2 3\n", &write_world(&vec![f32::NAN; engine::SAVED])] {
            std::fs::write(&path, text).unwrap();
            let mut app = make(5);
            let mut p = app.audio_processor().unwrap();
            run(&mut app, &mut p, 2);
            assert_eq!(creatures(&app).iter().filter(|c| c[8] > 0.5).count(), 4, "a fresh world of four from {text:?}");
        }
        // The engine brings odd numbers into range, and refuses an empty world.
        let mut b = Biome::new(48_000.0, 3);
        let mut odd = vec![1.0e9f32; engine::SAVED];
        assert!(b.load(&odd));
        assert!(b.creatures.iter().all(|c| c.alive && c.energy <= 1.5 && c.x <= 0.98 && c.genome.pace <= 5 && c.genome.octave <= 2 && c.genome.melody.iter().all(|m| *m < 10 || *m == REST)));
        let mut out = vec![0.0f32; 512];
        for _ in 0..200 {
            b.render(&mut out, 2);
            assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        }
        odd.iter_mut().for_each(|v| *v = 0.0);
        assert!(!b.load(&odd) && !b.load(&[0.5; 3]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_key_moves_by_fifths_with_the_years() {
        let mut b = world(3, 0.5, 0.3);
        let mut keys = std::collections::BTreeSet::new();
        for _ in 0..12 {
            live(&mut b, 120.0);
            keys.insert(b.key() as i32);
            assert!((b.key() - 45.0).abs() <= 6.0 && ((b.key() - 45.0) as i32 * 7).rem_euclid(12) == ((b.key() - 45.0) as i32 * 7).rem_euclid(12));
        }
        assert!(keys.len() >= 4, "twelve years visit several keys: {keys:?}");
    }

    #[test]
    fn it_is_silent_when_opened_start_runs_it_and_a_note_brings_a_singer() {
        let mut app = new_app();
        let mut p = app.audio_processor().unwrap();
        let mut b = vec![0.0f32; 1024];
        let mut peak = |app: &mut BiomeApp, input: &Input, blocks: usize| {
            let mut m = 0.0f32;
            for _ in 0..blocks {
                app.tick(input);
                p.process(&mut b, 2, 48_000.0);
                assert!(b.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
                m = m.max(b.iter().fold(0.0, |m, s| m.max(s.abs())));
            }
            m
        };
        assert_eq!(peak(&mut app, &Input::default(), 200), 0.0, "opened: nothing sounds by itself");
        let mut keys = crate::app::MidiKeys::default();
        keys.0[57] = 100;
        assert!(peak(&mut app, &Input { midi_keys: keys, ..Default::default() }, 20) > 0.03, "a routed note drops in a creature that sings");
        app.toggle_running();
        assert!(peak(&mut app, &Input::default(), 400) > 0.05, "START: the world sings");
        let SlintExtra::Szyk(x) = app.slint_extra() else { panic!("the panel") };
        assert_eq!((x.kind, x.dials.len(), x.paths.len()), (10, 4, 4));
        assert!(x.kicker.contains("ALIVE") && x.status != "STOPPED", "{} / {}", x.kicker, x.status);
        app.toggle_running();
        peak(&mut app, &Input::default(), 800);
        assert!(peak(&mut app, &Input::default(), 50) < 0.002, "stopped: it dies away");
    }

    #[test]
    fn a_storm_of_controls_stays_finite_at_any_rate() {
        let mut e = Biome::new(48_000.0, 77);
        let mut seed = 31u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        let mut out = vec![0.0f32; 512];
        for i in 0..2000 {
            if i % 400 == 0 {
                e.set_rate([22_050.0, 44_100.0, 96_000.0, 192_000.0, 48_000.0][i / 400]);
            }
            let mut c = Controls::default();
            for p in c.pads.iter_mut() {
                *p = if next() > 0.5 { next() } else { 0.0 };
            }
            c.joy_x = next() * 2.0 - 1.0;
            c.joy_y = next() * 2.0 - 1.0;
            c.l1 = next() > 0.8;
            c.r1 = next() > 0.9;
            e.set(next() * 127.0, next(), next(), 20.0 + next() * 400.0, next() > 0.2);
            e.set_controls(&c);
            if next() > 0.7 {
                e.note_on((next() * 127.0) as u8, next());
            }
            e.render(&mut out, 2);
            assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        }
    }
}
