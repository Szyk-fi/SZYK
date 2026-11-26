//! BIOME: a small ecosystem in which every creature is a voice, and the music is what the population is doing.
//!
//! Three kinds of life share a square (the rules are in `biome/ecology.rs`, the sound in `biome/engine.rs`):
//! - Plants (moss, fungus) grow with the climate and the seasons, are grazed, and sprout where creatures die. A grown plant
//!   holds a soft drone, and a bloom rings a small bell.
//! - Grazers (finch, songbird, elder) eat the plants, breed when well fed and sing the melody. Every one has a genome: a
//!   four-step melody (steps of the scale, or rests), how often it sings, its octave and three genes of timbre. A child
//!   takes every gene from one parent or the other, and then each gene may mutate (the Mutation setting).
//! - Hunters (heron, drummer) eat grazers, breed only into a world with plenty of prey, and are the bass and the
//!   percussion. Every hunt is a strike.
//!
//! You are the climate (Climate: how much energy the world gets; Mutation; Year; Hunters: how many hunters the world
//! will keep), the hand and the pads:
//! - The stick moves the hand. What it does comes from the Hand setting: FEED (food and a pull), SCARE (they run), SHELTER
//!   (grazers under it cannot be hunted and eat less) or HERD (grazers follow it).
//! - A pad calls or plants a species where the hand is (or near the middle): the top row the rare ones that discoveries
//!   unlock (songbird, fungus, drummer, elder), then moss, then a heron, then a finch.
//! - L1 holds the world; a click of the stick is a frost (the weaker half does not see the morning).
//! - Everything sung is in the key (the root, moved a fifth by each year) and in the Scale, so the choir cannot clash.
//!
//! The screen shows what happens: each note sung is a soft ripple, each family has its own colour of line to its
//! parent, a mutation is a white glow, the seasons wash the world in four colours, and an ecosystem health readout
//! (every role present and in proportion; no goal to score) sits at the left, with the discoveries that open more species.
//! The world is saved between sessions (`saves/biome/world.txt`) and a Seed code starts a world that can be told to a friend.
//!
//! As a ROVE app: START lets the world run (stopped, it is silent and nothing ages; a pad still brings a creature that
//! sings once). Routed notes and the Trig jack each drop a grazer in whose melody starts on that note; V/Oct moves the
//! key. R1 opens the menu. Notes, mixer channel, audio bus, jacks and modulation come from `szyk_kit`.

use super::szyk_kit::{draw_menu, fill, note_name, polyline, scene, show_percent, small, szyk_host_methods, title, Audio, Host, ParamDef};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::Clock;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::util::AtomicF32;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[path = "biome/ecology.rs"]
pub(crate) mod ecology;
#[path = "biome/engine.rs"]
pub(crate) mod engine;

use ecology::{DRUMMER, FUNGUS, HERON, PLANTS, SLOTS};
use engine::{FIELDS, PLANT_AT, PLANT_FIELDS, RIPPLES, RIPPLE_AT, RIPPLE_FIELDS, TAIL};

const NAME: &str = "Biome";
const HISTORY: usize = 120;

pub const P_ROOT: usize = 0;
pub const P_CLIMATE: usize = 1;
pub const P_MUTATION: usize = 2;
pub const P_YEAR: usize = 3;
pub const P_SPACE: usize = 4;
pub const P_HAND: usize = 5;
pub const P_SCALE: usize = 6;
pub const P_HUNTERS: usize = 7;
pub const P_SEED: usize = 8;

const HANDS: [&str; 4] = ["FEED", "SCARE", "SHELTER", "HERD"];
const SCALE_NAMES: [&str; 5] = ["MINOR PENT", "MAJOR PENT", "DORIAN", "LYDIAN", "HIRAJOSHI"];

fn show_hand(v: f32) -> String {
    HANDS[(v.round().max(0.0) as usize).min(3)].to_string()
}

fn show_scale(v: f32) -> String {
    SCALE_NAMES[(v.round().max(0.0) as usize).min(4)].to_string()
}

fn show_seed(v: f32) -> String {
    if v < 0.5 { "OPEN".to_string() } else { format!("#{:02}", v.round() as u32) }
}

static DEFS: [ParamDef; 9] = [
    ParamDef { label: "Root", lo: 36.0, hi: 60.0, default: 45.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Climate", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Mutation", lo: 0.0, hi: 100.0, default: 30.0, step: 2.0, show: show_percent },
    ParamDef { label: "Year", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "Space", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Hand", lo: 0.0, hi: 3.0, default: 0.0, step: 1.0, show: show_hand },
    ParamDef { label: "Scale", lo: 0.0, hi: 4.0, default: 0.0, step: 1.0, show: show_scale },
    ParamDef { label: "Hunters", lo: 0.0, hi: 100.0, default: 50.0, step: 5.0, show: show_percent },
    ParamDef { label: "Seed", lo: 0.0, hi: 99.0, default: 0.0, step: 1.0, show: show_seed },
];

// What the audio thread publishes after the creatures, plants and ripples (`engine::TAIL`).
const S_SEASON: usize = TAIL; // 0..1 round the year, 0 = the first day of spring
const S_KEY: usize = S_SEASON + 1; // the key's note number
const S_YEARS: usize = S_SEASON + 2;
const S_BORN: usize = S_SEASON + 3;
const S_DIED: usize = S_SEASON + 4;
const S_RUN: usize = S_SEASON + 5;
const S_HEALTH: usize = S_SEASON + 6;
const S_UNLOCKED: usize = S_SEASON + 7;
const S_HAND_X: usize = S_SEASON + 8;
const S_HAND_Y: usize = S_SEASON + 9;
const S_HAND: usize = S_SEASON + 10;
const S_FOUND: usize = S_SEASON + 11; // which discovery + 1 (0 none)
const S_FOUND_AGE: usize = S_SEASON + 12;
const S_GRAZERS: usize = S_SEASON + 13;
const S_HUNTERS: usize = S_SEASON + 14;
const S_EATEN: usize = S_SEASON + 15;
const S_MUTATIONS: usize = S_SEASON + 16;
const S_HUNT_AGE: usize = S_SEASON + 17;
const S_PLANTS: usize = S_SEASON + 18;
const S_LEVEL: usize = S_SEASON + 19;

const BG: Rgb565 = Rgb565::new(1, 4, 2);
const TITLE: Rgb565 = Rgb565::new(18, 56, 14);
const DIM: Rgb565 = Rgb565::new(9, 27, 9);
const SEASONS: [&str; 4] = ["SPRING", "SUMMER", "AUTUMN", "WINTER"];
/// The seasons' glow styles in the panel (green, gold, orange, ice).
const SEASON_STYLE: [f32; 4] = [8.0, 9.0, 10.0, 11.0];
/// What each discovery is and the species it opens (bit order of `World::unlocked`).
const FOUND: [(&str, &str); 4] = [("FIRST HUNT", "FUNGUS"), ("FIRST BLOOM", "SONGBIRD"), ("A RECOVERY", "DRUMMER"), ("A LONG LINE", "ELDER")];

pub struct BiomeApp {
    host: Host,
    clock: Arc<Clock>,
    running: Arc<AtomicBool>,
    seed: u32,
    /// The ecosystem's health, one point every second and a half, newest last. UI thread only.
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
        let seed = if cfg!(test) { 0x5eed_1235 } else { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u32).unwrap_or(1) | 1 }; // a fixed seed in tests: two runs must be comparable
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
        let tail = engine::SAVED - 10;
        let now = (world[tail], world[tail + 3] + world[tail + 4]);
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

    pub fn params(&self) -> &Arc<super::szyk_kit::Params> {
        &self.host.params
    }

    /// Seconds (as a fraction of a ripple's life, 0 new, 1 gone) since the newest ripple of this kind (1 a sung note, 2 a hunt,
    /// 3 a bloom, 4 a birth, 5 a mutation, 6 a frost, 7 a discovery), if one is still showing. For the stills and the tests.
    pub fn ripple_age(&self, kind: u8) -> Option<f32> {
        (0..RIPPLES)
            .filter(|r| self.host.scope[RIPPLE_AT + r * RIPPLE_FIELDS + 3].get() as u8 == kind && self.host.scope[RIPPLE_AT + r * RIPPLE_FIELDS + 2].get() < 1.0)
            .map(|r| self.host.scope[RIPPLE_AT + r * RIPPLE_FIELDS + 2].get())
            .fold(None, |m: Option<f32>, a| Some(m.map_or(a, |m| m.min(a))))
    }

    fn alive(&self) -> usize {
        (0..SLOTS).filter(|c| self.host.scope[c * FIELDS + 8].get() > 0.5).count()
    }
}

/// A saved world as text: a first line naming the format, then one line per creature and one for the rest.
fn write_world(world: &[f32]) -> String {
    let mut text = String::from("biome world 2\n");
    for line in world.chunks(engine::PER_CREATURE) {
        text.push_str(&line.iter().map(|v| format!("{v}")).collect::<Vec<_>>().join(" "));
        text.push('\n');
    }
    text
}

/// The numbers of a saved world, or nothing if the text is not one (another format, a cut-off file).
fn read_world(text: &str) -> Option<Vec<f32>> {
    let mut lines = text.lines();
    if lines.next()? != "biome world 2" {
        return None;
    }
    let world: Vec<f32> = lines.flat_map(|l| l.split_whitespace()).map(|n| n.parse::<f32>()).collect::<Result<_, _>>().ok()?;
    (world.len() == engine::SAVED).then_some(world)
}

/// The world on the panel: the unit square, 250 units a side, like the pads.
fn place(x: f32, y: f32) -> (f32, f32) {
    (135.0 + x * 250.0, 6.0 + y * 250.0)
}

fn health_word(h: f32) -> &'static str {
    if h > 0.85 {
        "THRIVING"
    } else if h > 0.65 {
        "HEALTHY"
    } else if h > 0.4 {
        "STRAINED"
    } else {
        "FRAGILE"
    }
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
            self.history.push(self.host.scope[S_HEALTH].get());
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
        let season = scope[S_SEASON].get();
        let quarter = ((season * 4.0) as usize).min(3);
        let running = scope[S_RUN].get() > 0.5;
        // The world's edge and the pad grid; the family lines (a path per family, to the living parent); the bodies.
        let mut ground = String::from("M 135 6 L 385 6 L 385 256 L 135 256 Z ");
        let mut family: [String; 4] = Default::default();
        let (mut bodies, mut singers, mut marks) = (String::new(), String::new(), Vec::new());
        // The season: a wide soft wash over the whole world in the season's colour, and a lighter one in the next
        // season's colour as it nears (so the palette moves through the year, not in steps).
        let into = (season * 4.0).fract();
        marks.extend([260.0, 131.0, 250.0, SEASON_STYLE[quarter]]);
        if into > 0.6 {
            marks.extend([260.0, 131.0, 120.0 + 130.0 * (into - 0.6) * 2.5, SEASON_STYLE[(quarter + 1) % 4]]);
        }
        let mut oldest = 0;
        for c in 0..SLOTS {
            if read(c, 8) < 0.5 {
                continue;
            }
            let (x, y) = place(read(c, 0), read(c, 1));
            let parent = read(c, 7);
            if parent >= 0.0 && (parent as usize) < SLOTS && read(parent as usize, 8) > 0.5 {
                let (px, py) = place(read(parent as usize, 0), read(parent as usize, 1));
                family[(read(c, 10) as usize).min(3)].push_str(&format!("M {x:.1} {y:.1} L {px:.1} {py:.1} "));
            }
            oldest = oldest.max(read(c, 4) as u32);
            let (energy, bright, hollow, loud, species) = (read(c, 2), read(c, 5), read(c, 6), read(c, 3), read(c, 9) as u8);
            let size = 7.0 + 11.0 * energy.clamp(0.0, 1.4);
            let hunter = species == HERON || species == DRUMMER;
            let body = if hunter {
                // A hunter is a diamond (a heron long and narrow, a drummer square on).
                let (w, h) = if species == HERON { (0.55, 1.15) } else { (0.9, 0.9) };
                polyline([(x, y - size * h), (x + size * w, y), (x, y + size * h), (x - size * w, y), (x, y - size * h)].into_iter())
            } else {
                // A grazer's body is its timbre: ten spokes whose lengths are the levels of its five partials (the same
                // formula the voice uses), so a bright creature is spiky and a hollow one has every other spoke short.
                polyline((0..=10).map(|k| {
                    let h = (k % 10) / 2 + 1;
                    let level = engine::partial(h, bright, hollow);
                    let r = size * if k % 2 == 0 { 0.45 + 0.9 * level } else { 0.4 };
                    let a = k as f32 / 10.0 * std::f32::consts::TAU + c as f32;
                    (x + r * a.cos(), y + r * a.sin())
                }))
            };
            if loud > 0.03 {
                singers.push_str(&body);
                marks.extend([x, y, size + 12.0 * loud.min(1.0), if hunter { 13.0 } else { 6.0 }]);
            } else {
                bodies.push_str(&body);
            }
            // A mutation: a white glow that fades over eight seconds.
            let m = read(c, 11);
            if m > 0.02 {
                marks.extend([x, y, 14.0 + 22.0 * m, 5.0]);
            }
        }
        // The plants: a green glow that grows with them.
        for p in 0..PLANTS {
            let o = PLANT_AT + p * PLANT_FIELDS;
            if scope[o + 3].get() > 0.5 {
                let (x, y) = place(scope[o].get(), scope[o + 1].get());
                let size = scope[o + 2].get();
                marks.extend([x, y, 5.0 + 22.0 * size, 12.0]);
                if scope[o + 4].get() as u8 == FUNGUS {
                    marks.extend([x, y, 1.6, 1.0]);
                }
            }
        }
        // Every ripple still going: a note (the panel's trace colour), a hunt (rose), a bloom (green), a birth, a
        // mutation (white), a frost (ice) or a discovery (gold). It swells and then shrinks to nothing, so it never pops.
        for r in 0..RIPPLES {
            let o = RIPPLE_AT + r * RIPPLE_FIELDS;
            let (age, kind) = (scope[o + 2].get(), scope[o + 3].get() as u8);
            if kind > 0 && age < 1.0 {
                let (x, y) = place(scope[o].get(), scope[o + 1].get());
                let style = [0.0, 6.0, 13.0, 12.0, 7.0, 5.0, 11.0, 9.0][(kind as usize).min(7)];
                let reach = [0.0, 34.0, 60.0, 52.0, 30.0, 40.0, 220.0, 150.0][(kind as usize).min(7)];
                marks.extend([x, y, 4.0 + reach * 0.5 * (age * (1.0 - age) * 4.0).sqrt() + reach * 0.5 * age * (1.0 - age), style]);
            }
        }
        // The hand: a soft glow whose colour says what it is doing.
        let hand = scope[S_HAND].get();
        let mode = (self.host.params.get(P_HAND) as usize).min(3);
        if hand > 0.05 {
            let (x, y) = place(scope[S_HAND_X].get(), scope[S_HAND_Y].get());
            marks.extend([x, y, 26.0 + 30.0 * hand, [12.0, 13.0, 11.0, 9.0][mode]]);
        }
        for (i, p) in pads.iter().enumerate() {
            if *p > 0.02 {
                let (x, y) = place((i % 4) as f32 * 0.25 + 0.125, (i / 4) as f32 * 0.25 + 0.125);
                marks.extend([x, y, 10.0 + 12.0 * p, 0.0]);
            }
        }
        for i in 1..4 {
            let t = i as f32 * 62.5;
            ground.push_str(&format!("M {:.1} 6 l 0 3 M {:.1} 253 l 0 3 M 135 {:.1} l 3 0 M 382 {:.1} l 3 0 ", 135.0 + t, 135.0 + t, 6.0 + t, 6.0 + t));
        }
        // The strip: the ecosystem's health over the last three minutes, and a tick where the year stands.
        let mut strip = polyline(self.history.iter().enumerate().map(|(i, v)| (520.0 - (self.history.len() - 1 - i) as f32 * 520.0 / (HISTORY - 1) as f32, 50.0 - v * 44.0)));
        for q in 0..4 {
            strip.push_str(&format!("M {:.1} 50 l 0 -4 ", q as f32 * 130.0));
        }
        strip.push_str(&format!("M {x:.1} 50 l 0 -12 M {:.1} 38 l 6 0 ", season * 520.0 - 3.0, x = season * 520.0));
        let key = note_name(scope[S_KEY].get().clamp(0.0, 127.0) as u8);
        let health = scope[S_HEALTH].get();
        let mut extra = self.host.dress(scene(
            10,
            "BIOME",
            &format!("GEN {oldest} \u{B7} {} ALIVE \u{B7} KEY {}", self.alive(), key.trim_end_matches(|ch: char| ch.is_ascii_digit() || ch == '-')),
            if running { SEASONS[quarter] } else { "STOPPED" },
            running,
            scope[S_LEVEL].get(),
            vec![self.host.params.dial(P_CLIMATE, true), self.host.params.dial(P_MUTATION, false), self.host.params.dial(P_HUNTERS, false), self.host.params.dial(P_HAND, false)],
            [ground, bodies, singers, strip],
            pads,
            marks,
            "HEALTH \u{B7} LAST 3 MIN \u{B7} THE TICK IS THE TIME OF YEAR",
            "START world   PADS call a species   STICK the hand   L1 hold   CLICK frost",
        ));
        extra.paths.extend(family);
        // The left: how the ecosystem is (a health word and what lives), or a discovery just made; the right: the
        // settings the four cards do not show and the world's counts.
        let unlocked = scope[S_UNLOCKED].get() as u8;
        let found = scope[S_FOUND].get() as usize;
        let (small_line, name, about) = if found > 0 && scope[S_FOUND_AGE].get() < 10.0 {
            let (what, opens) = FOUND[(found - 1).min(3)];
            ("DISCOVERY".to_string(), what.to_string(), format!("{opens} can now be called with a pad (top row)."))
        } else {
            let opened: Vec<&str> = [(1u8, "SONGBIRD"), (2, "FUNGUS"), (4, "DRUMMER"), (8, "ELDER")].iter().filter(|(b, _)| unlocked & b != 0).map(|(_, n)| *n).collect();
            (
                format!("ECOSYSTEM {:.0}%", health * 100.0),
                health_word(health).to_string(),
                format!("{} grazers sing, {} hunters keep time, {} plants drone.\nOPEN: {}", scope[S_GRAZERS].get(), scope[S_HUNTERS].get(), scope[S_PLANTS].get(), if opened.is_empty() { "NONE YET".to_string() } else { opened.join(" ") }),
            )
        };
        let p = &self.host.params;
        extra.labels.extend([
            small_line,
            name,
            about,
            format!("HAND {}\nSCALE {}\nYEAR {} \u{B7} SEED {}\nBORN {} \u{B7} EATEN {}\nMUTATIONS {}", p.text(P_HAND), p.text(P_SCALE), scope[S_YEARS].get(), p.text(P_SEED), scope[S_BORN].get(), scope[S_EATEN].get(), scope[S_MUTATIONS].get()),
        ]);
        SlintExtra::Szyk(extra)
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        let mut engine = engine::Biome::new(48_000.0, self.seed);
        // The world goes on from where it was: as the last processor left it, else as the file has it, else new.
        if let Some(world) = self.snapshot().or_else(|| self.kept.take()) {
            engine.load(&world);
        }
        let seed_row = self.host.params.get(P_SEED).round() as u32;
        Some(Box::new(BiomeProcessor { audio: self.host.audio(), engine, clock: Arc::clone(&self.clock), running: Arc::clone(&self.running), rate: 48_000.0, world: Arc::clone(&self.world), blocks: 0, seed_row }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        small(fb, &format!("{} alive   Root {}   Climate {}   Hand {}", self.alive(), self.host.params.text(P_ROOT), self.host.params.text(P_CLIMATE), self.host.params.text(P_HAND)), 20, 56, DIM);
        for c in 0..SLOTS {
            if self.host.scope[c * FIELDS + 8].get() > 0.5 {
                let s = 4 + (self.host.scope[c * FIELDS + 2].get() * 6.0) as u32;
                fill(fb, 200 + (self.host.scope[c * FIELDS].get() * 240.0) as i32, 76 + (self.host.scope[c * FIELDS + 1].get() * 240.0) as i32, s, s, TITLE);
            }
        }
        small(fb, "START: run the world.  Pads: call a species.  Stick: the hand", 20, 328, DIM);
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
    /// The Seed row as last seen: a world is started anew when it changes, never because a world was restored.
    seed_row: u32,
}

impl AudioProcessor for BiomeProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine.set_rate(sample_rate); // the room was sized for any rate when the engine was built
            self.rate = sample_rate;
        }
        let c = self.audio.raw_controls();
        let climate = self.audio.effective(P_CLIMATE, 0.0, Some(0));
        let mutation = self.audio.effective(P_MUTATION, 0.0, Some(1));
        let p = &self.audio.params;
        let root = crate::song_key::pad_root(p.get(P_ROOT) as u8);
        let running = self.running.load(Ordering::Relaxed);
        let settings = engine::Settings { root: root as f32 + self.audio.transpose(), year: p.norm(P_YEAR), space: p.norm(P_SPACE), bpm: self.clock.bpm(), running, climate, mutation, hunters: p.norm(P_HUNTERS), scale: p.get(P_SCALE).round() as usize, hand_mode: p.get(P_HAND).round() as u8 };
        let seed_row = p.get(P_SEED).round() as u32;
        self.engine.set(&settings);
        if seed_row != self.seed_row {
            self.seed_row = seed_row;
            self.engine.reseed(seed_row);
        }
        self.engine.set_controls(&c);
        let engine = &mut self.engine;
        let transpose = self.audio.transpose();
        self.audio.key_edges(root, |note, vel| if vel > 0 { engine.newcomer(note as f32 + transpose, vel as f32 / 127.0) });
        self.engine.render(buffer, channels);
        let scope = &self.audio.scope;
        self.engine.publish(&scope[..TAIL]);
        let w = &self.engine.world;
        scope[S_SEASON].set(w.season);
        scope[S_KEY].set(self.engine.key());
        scope[S_YEARS].set(w.years as f32);
        scope[S_BORN].set(w.born as f32);
        scope[S_DIED].set(w.died as f32);
        scope[S_RUN].set(if running { 1.0 } else { 0.0 });
        scope[S_HEALTH].set(w.health());
        scope[S_UNLOCKED].set(w.unlocked as f32);
        scope[S_HAND_X].set(w.hand_x);
        scope[S_HAND_Y].set(w.hand_y);
        scope[S_HAND].set(w.hand);
        scope[S_FOUND].set(self.engine.found as f32);
        scope[S_FOUND_AGE].set(self.engine.found_age);
        scope[S_GRAZERS].set(w.count(ecology::Role::Grazer) as f32);
        scope[S_HUNTERS].set(w.count(ecology::Role::Hunter) as f32);
        scope[S_EATEN].set(w.eaten as f32);
        scope[S_MUTATIONS].set(w.mutations as f32);
        scope[S_HUNT_AGE].set(self.engine.hunt_age);
        scope[S_PLANTS].set(w.plants_alive() as f32);
        // The world is written down for the app about twice a second.
        if self.blocks % 48 == 0 {
            self.engine.save(&self.world[..engine::SAVED]);
            self.world[engine::SAVED].set(1.0);
        }
        self.blocks = self.blocks.wrapping_add(1);
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(BiomeApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
#[path = "biome/tests.rs"]
mod tests;
