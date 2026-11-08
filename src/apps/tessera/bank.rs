//! The generated factory bank. Each category has a few hand-designed archetypes (a complete way of making that kind of
//! sound) and a few colour choices per archetype (tables, filter models, motion, effect chains) that change what you
//! hear; a preset is one archetype in one colour. Nothing is randomised, and every program is unique by construction
//! (the tests also check it by distance). Gains are measured and baked in `bank_gains.rs`.

use super::arp::{ArpP, SeqStep};
use super::filter::{MODEL_DIODE, MODEL_FORMANT, MODEL_LADDER, MODEL_SVF};
use super::patch::*;
use super::presets::*;

fn pick<T: Copy>(v: &[T], i: usize) -> T {
    v[i % v.len()]
}

const ADJ: [&str; 64] = [
    "Amber", "Hollow", "Velvet", "Brittle", "Distant", "Burnt", "Quiet", "Electric", "Silent", "Painted", "Slow", "Glass", "Northern", "Copper", "Paper", "Salt",
    "Winter", "Neon", "Dusty", "Lunar", "Ember", "Cobalt", "Gentle", "Rusted", "Open", "Hidden", "Wandering", "Pale", "Crimson", "Lacquered", "Tidal", "Weathered",
    "Midnight", "Sunlit", "Granite", "Floating", "Twisted", "Woven", "Frozen", "Sleepy", "Bright", "Iron", "Thin", "Heavy", "Mossy", "Silver", "Opal", "Static",
    "Tender", "Wild", "Folded", "Forgotten", "Honeyed", "Smoked", "Hazy", "Marble", "Restless", "Ivory", "Coastal", "Jade", "Scarlet", "Faded", "Austere", "Gilded",
];

fn nouns(cat: usize) -> &'static [&'static str] {
    match cat {
        BASS => &["Anchor", "Foundation", "Undertow", "Basement", "Pillar", "Engine", "Trench", "Tremor", "Keel", "Bedrock", "Furnace", "Cellar", "Rumble", "Plinth"],
        LEAD => &["Signal", "Flare", "Voice", "Banner", "Comet", "Torch", "Arrow", "Horizon", "Beacon", "Spire", "Rider", "Ribbon", "Wing", "Spark"],
        PAD => &["Harbour", "Meadow", "Canopy", "Tide", "Veil", "Garden", "Aurora", "Lagoon", "Haze", "Terrace", "Drift", "Cloud", "Shelter", "Bloom"],
        KEYS => &["Parlour", "Lounge", "Hallway", "Studio", "Corner", "Avenue", "Salon", "Balcony", "Alley", "Gallery", "Station", "Landing"],
        PLUCK => &["Pebble", "Thread", "Needle", "Twig", "Raindrop", "Stitch", "Pin", "Whisker", "Dewdrop", "Nib", "Thimble", "Clasp"],
        BELL => &["Chime", "Carillon", "Tinkle", "Gong", "Vesper", "Crystal", "Tolling", "Marimba", "Glockenspiel", "Mallet", "Toll", "Ringlet"],
        TEXT => &["Static", "Grain", "Weave", "Fabric", "Murmur", "Dust", "Mist", "Shimmer", "Flicker", "Whisper"],
        FXC => &["Sweep", "Impact", "Glitch", "Zap", "Swoosh", "Rewind", "Drop", "Surge", "Crackle", "Siren", "Warp", "Burst"],
        ORGANIC => &["Reed", "Hollow Log", "Breath", "Kettle", "Bow", "Whistle", "Pipe", "Gourd"],
        STRINGS => &["Ensemble", "Quartet", "Section", "Sonata", "Largo", "Cello Room", "Violin Hall", "Orchestra", "Chamber", "Adagio", "Bowing", "Legato", "Fiddle", "Serenade"],
        BRASS => &["Fanfare", "Horn Stack", "Brass Wall", "Trumpet Room", "Bugle", "Section Hit", "Swell Horn", "Bell Mouth", "Cornet Hall", "Trombone Row", "Brass Band", "Salute"],
        ORGAN => &["Chapel", "Cathedral Loft", "Drawbar Rail", "Pipe Gallery", "Reed Chest", "Church Floor", "Tonewheel Hall", "Bellows", "Cabinet", "Vestry", "Choir Loft", "Manual"],
        CHOIR => &["Chorale", "Hymn", "Litany", "Vocalise", "Round", "Antiphon", "Cantata", "Psalm", "Choirboys", "Voices", "Aria", "Madrigal"],
        DRONE => &["Monolith", "Bourdon", "Pedal Tone", "Hum", "Fathom", "Abyss", "Continuum", "Ground", "Stasis", "Axis", "Vigil", "Long Tone"],
        AMBIENT => &["Dawn", "Mirage", "Estuary", "Skyline", "Memory", "Glow", "Afterimage", "Lull", "Daydream", "Reverie", "Twilight", "Stillness", "Moonlight", "Fog"],
        CHIP => &["Cartridge", "Pixel", "Arcade", "Console", "Sprite", "Level", "Boss", "Bitmap", "Joystick", "Quest", "Blip", "Chiplet", "Respawn", "Credit"],
        CINEMA => &["Trailer", "Overture", "Threshold", "Prophecy", "Siege", "Descent", "Rising", "Reckoning", "Titan", "Omen", "Horizon Line", "Finale", "Dread", "Epic"],
        EXPER => &["Experiment", "Anomaly", "Paradox", "Fracture", "Prototype", "Mutation", "Theorem", "Oddity", "Cipher", "Glitch Garden", "Skew", "Machine", "Riddle", "Chimera"],
        SCAPE => &["Valley", "Coastline", "Forest Floor", "Marsh", "Desert", "Canyon", "Rainfall", "Cavern", "Harbourside", "Steppe"],
        PERC => &["Kick", "Snare", "Hat", "Tom", "Clap", "Rim", "Conga", "Shaker", "Cowbell", "Clave", "Block", "Pop", "Thud", "Snap", "Tick", "Slap"],
        ARP => &["Loop", "Cascade", "Ladder", "Orbit", "Spiral", "Cycle", "Sequence", "Run", "Pattern", "Gallop", "Staircase", "Pulse", "Lattice", "Carousel", "Ripple", "Turnstile"],
        _ => &["Start", "Blank", "Canvas", "Basic", "Plain", "Seed", "Frame", "Skeleton"],
    }
}

// ----------------------------------------------------------------- shared colour choices
/// Wavetable tables by character.
const T_BRIGHT: [usize; 8] = [0, 2, 14, 15, 28, 30, 16, 31];
const T_SOFT: [usize; 8] = [1, 10, 17, 29, 5, 3, 32, 13];
const T_VOCAL: [usize; 4] = [3, 4, 5, 3];
const T_GLASSY: [usize; 6] = [8, 7, 26, 18, 9, 27];

/// Effect chains: 0 dry-ish room, 1 hall, 2 chorus+room, 3 delay+room, 4 phaser+room, 5 drive+delay, 6 flanger+hall, 7 chorus+delay+hall.
fn chain(l: &mut LayerPatch, id: usize, wet: f32) {
    let w = wet.clamp(0.05, 1.0);
    match id % 8 {
        0 => fx(l, 0, 5, [0.3, 0.35, 0.5, 0.0, 0.8, 0.12 * w * 2.0]),
        1 => fx(l, 0, 5, [0.8, 0.8, 0.45, 0.2, 1.0, 0.4 * w]),
        2 => {
            fx(l, 0, 2, [0.25, 0.5, 0.4, 0.3, 0.8, 0.4 * w]);
            fx(l, 1, 5, [0.5, 0.5, 0.5, 0.1, 1.0, 0.2 * w]);
        }
        3 => {
            fx(l, 0, 4, [0.5, 0.62, 0.38, 0.5, 0.6, 0.3 * w]);
            fx(l, 1, 5, [0.55, 0.55, 0.5, 0.1, 1.0, 0.2 * w]);
        }
        4 => {
            fx(l, 0, 1, [0.2, 0.6, 0.45, 0.5, 0.6, 0.45 * w]);
            fx(l, 1, 5, [0.5, 0.5, 0.5, 0.1, 1.0, 0.2 * w]);
        }
        5 => {
            fx(l, 0, 7, [0.35, 0.6, 0.5, 0.5, 0.0, 0.45 * w]);
            fx(l, 1, 4, [0.4, 0.55, 0.3, 0.5, 0.5, 0.25 * w]);
        }
        6 => {
            fx(l, 0, 3, [0.15, 0.5, 0.35, 0.5, 0.7, 0.35 * w]);
            fx(l, 1, 5, [0.8, 0.8, 0.5, 0.2, 1.0, 0.35 * w]);
        }
        _ => {
            fx(l, 0, 2, [0.2, 0.5, 0.4, 0.3, 0.8, 0.35 * w]);
            fx(l, 1, 4, [0.5, 0.6, 0.4, 0.5, 0.6, 0.2 * w]);
            fx(l, 2, 5, [0.8, 0.8, 0.5, 0.2, 1.0, 0.3 * w]);
        }
    }
}

fn motion(l: &mut LayerPatch, slot: usize, lfo_i: usize, shape: usize, hz: f32, dest: usize, amt: f32) {
    lfo(l, lfo_i, shape, hz);
    m(l, slot, S_LFO0 + lfo_i, dest, amt, S_NONE);
}

fn vibrato(l: &mut LayerPatch, slot: usize, lfo_i: usize, hz: f32, depth: f32) {
    lfo(l, lfo_i, 0, hz);
    l.lfo[lfo_i].delay = 0.35;
    l.lfo[lfo_i].fade_in = 0.5;
    m(l, slot, S_LFO0 + lfo_i, D_PITCH, depth, S_NONE);
    m(l, slot + 1, S_WHEEL, D_PITCH, 0.01, S_LFO0 + lfo_i);
}

/// Percussive envelopes: amp one-shot style (sustain 0).
fn hit(l: &mut LayerPatch, decay: f32, rel: f32) {
    env(l, 0, 0.001, decay, 0.0, rel);
}

// ----------------------------------------------------------------- the categories
fn bass(p: &mut Program, v: usize) {
    let (arch, c) = (v % 5, v / 5);
    let l = a(p);
    l.play = 1;
    l.glide = pick(&[0.0, 0.04, 0.08], c + arch);
    match arch {
        0 => {
            // sub: sine/triangle fundamental plus a filtered saw above
            va(l, 0, pick(&[0.0, 0.33, 0.0], c), 0.9, 1, 0.0);
            va(l, 1, 0.66, pick(&[0.3, 0.45, 0.2], c), 2, 0.1);
            l.osc[1].semi = pick(&[0.0, 12.0, -12.0], c);
            flt(l, 0, pick(&[MODEL_LADDER, MODEL_DIODE, MODEL_SVF], c), 1, pick(&[0.26, 0.32, 0.22], c), 0.15, 0.35);
            env(l, 0, 0.003, 0.35 + 0.15 * c as f32, 0.85, 0.12);
            env(l, 1, 0.002, 0.25, 0.2, 0.2);
        }
        1 => {
            // wavetable bass with a moving position
            wt(l, 0, pick(&[13, 16, 17, 28, 29], c), 0.2, 0.9);
            va(l, 1, 0.0, 0.5, 1, 0.0);
            l.osc[1].semi = -12.0;
            flt(l, 0, MODEL_LADDER, 1, pick(&[0.4, 0.34, 0.46, 0.3], c), 0.25, 0.4);
            env(l, 0, 0.002, 0.3, 0.8, 0.1);
            env(l, 1, 0.002, pick(&[0.25, 0.4, 0.15, 0.5], c), 0.1, 0.15);
            motion(l, 0, 0, 1, pick(&[0.4, 0.8, 1.6, 0.25], c), dparam(0, 1), 0.5);
        }
        2 => {
            // FM bass: carrier and a modulator at a simple ratio
            kern(l, 0, 2, 2, 0.85);
            l.osc[0].kern[1].ratio = pick(&[1.0, 2.0, 0.5, 3.0], c);
            l.osc[0].kern[0].mod_amt = pick(&[0.5, 0.65, 0.4, 0.75], c);
            l.osc[0].kern[1].d = 0.2;
            l.osc[0].kern[1].s = 0.3;
            flt(l, 0, MODEL_SVF, 1, 0.5, 0.0, 0.0);
            env(l, 0, 0.002, 0.3, 0.75, 0.1);
        }
        3 => {
            // reese: detuned saws, slowly beating
            va(l, 0, 0.66, 0.7, 2, pick(&[0.15, 0.25, 0.35, 0.2], c));
            va(l, 1, 0.66, 0.6, 2, pick(&[0.2, 0.3, 0.4, 0.25], c));
            l.osc[1].semi = pick(&[0.07, 0.12, 0.2, 0.05], c);
            flt(l, 0, pick(&[MODEL_LADDER, MODEL_SVF, MODEL_DIODE, MODEL_LADDER], c), 1, 0.3, 0.25, 0.0);
            env(l, 0, 0.004, 0.4, 0.9, 0.15);
            motion(l, 0, 0, 0, pick(&[0.2, 0.35, 0.5, 0.15], c), dcut(0), 0.3);
            l.unison = 2;
            l.uni_detune = 0.3;
        }
        _ => {
            // plucked bass: a string resonator with a sub underneath
            res(l, 0, pick(&[0, 7, 2], c), 1, pick(&[0.3, 0.4, 0.2], c), 0.4, 0.9);
            va(l, 1, 0.0, 0.5, 1, 0.0);
            flt(l, 0, MODEL_SVF, 1, 0.5, 0.0, 0.0);
            env(l, 0, 0.001, pick(&[0.5, 0.35, 0.7], c), 0.3, 0.15);
            l.play = 1;
        }
    }
    chain(l, pick(&[0, 3, 5, 2], c + arch), 0.3);
}

fn lead(p: &mut Program, v: usize) {
    let (arch, c) = (v % 5, v / 5);
    let l = a(p);
    l.play = 2;
    l.glide = pick(&[0.05, 0.09, 0.03], c);
    match arch {
        0 => {
            va(l, 0, pick(&[0.66, 1.0, 0.66], c), 0.7, 2, 0.12);
            va(l, 1, 0.66, 0.4, 2, 0.1);
            l.osc[1].semi = pick(&[7.0, 12.0, 0.1], c);
            flt(l, 0, MODEL_SVF, 1, pick(&[0.62, 0.7, 0.55], c), 0.2, 0.25);
            env(l, 0, 0.006, 0.3, 0.85, 0.25);
            env(l, 1, 0.005, 0.4, 0.5, 0.3);
            vibrato(l, 0, 0, pick(&[5.2, 5.8, 4.6], c), 0.007);
        }
        1 => {
            wt(l, 0, pick(&T_BRIGHT, c), 0.35, 0.8);
            wt(l, 1, pick(&T_BRIGHT, c + 3), 0.6, 0.3);
            l.osc[1].semi = 12.0;
            flt(l, 0, MODEL_LADDER, 1, 0.7, 0.15, 0.15);
            env(l, 0, 0.004, 0.3, 0.85, 0.3);
            motion(l, 1, 1, 1, pick(&[0.5, 1.0, 0.3], c), dparam(0, 1), 0.3);
            vibrato(l, 2, 0, 5.4, 0.006);
        }
        2 => {
            kern(l, 0, 2, 2, 0.85);
            l.osc[0].kern[1].ratio = pick(&[2.0, 3.0, 1.0], c);
            l.osc[0].kern[0].mod_amt = pick(&[0.4, 0.55, 0.3], c);
            l.osc[0].kern[1].s = 0.6;
            flt(l, 0, MODEL_SVF, 1, 0.8, 0.0, 0.0);
            env(l, 0, 0.005, 0.3, 0.85, 0.25);
            vibrato(l, 0, 0, 5.5, 0.006);
        }
        3 => {
            // hoover-like: sync'd saws, wide unison
            va(l, 0, 0.66, 0.8, 4, 0.3);
            l.osc[0].p[3] = 0.4;
            l.osc[0].p[4] = 1.0;
            flt(l, 0, MODEL_LADDER, 1, 0.6, 0.2, 0.0);
            env(l, 0, 0.008, 0.3, 0.9, 0.3);
            motion(l, 0, 0, 2, pick(&[0.3, 0.6, 0.2], c), dparam(0, 3), 0.5);
            l.unison = 3;
            l.uni_spread = 0.8;
        }
        _ => {
            // breathy: formant-filtered saw, expressive
            va(l, 0, 0.66, 0.8, 3, 0.1);
            part(l, 1, pick(&[8, 13, 14], c), 1, 0.2);
            flt(l, 0, MODEL_FORMANT, 1, pick(&[0.5, 0.58, 0.45], c), 0.3, 0.2);
            env(l, 0, 0.05, 0.3, 0.9, 0.3);
            vibrato(l, 0, 0, 5.0, 0.007);
        }
    }
    chain(l, pick(&[3, 5, 7, 1, 2], c + arch), 0.35);
}

fn pad(p: &mut Program, v: usize) {
    let (arch, c) = (v % 5, v / 5);
    let l = a(p);
    env(l, 0, pick(&[0.9, 1.4, 0.6, 1.1], c), 1.0, 1.0, pick(&[1.6, 2.2, 1.2, 1.8], c));
    match arch {
        0 => {
            wt(l, 0, pick(&T_SOFT, c), 0.2, 0.7);
            wt(l, 1, pick(&T_SOFT, c + 4), 0.5, 0.5);
            l.osc[1].semi = pick(&[0.1, 7.0, 12.0, -12.0], c);
            motion(l, 0, 0, 1, pick(&[0.07, 0.12, 0.05, 0.09], c), dparam(0, 1), 0.7);
            motion(l, 1, 1, 7, 0.1, dparam(1, 1), 0.5);
            flt(l, 0, MODEL_SVF, 1, pick(&[0.55, 0.65, 0.5], c), 0.1, 0.0);
        }
        1 => {
            va(l, 0, 0.66, 0.6, 6, pick(&[0.3, 0.2, 0.4], c));
            va(l, 1, pick(&[0.33, 1.0, 0.0], c), 0.4, 3, 0.2);
            l.osc[1].semi = pick(&[12.0, -12.0, 7.0], c);
            flt(l, 0, pick(&[MODEL_LADDER, MODEL_DIODE, MODEL_SVF], c), 1, pick(&[0.4, 0.5, 0.35], c), 0.12, 0.2);
            env(l, 1, 1.2, 1.0, 0.6, 1.0);
            motion(l, 0, 0, 0, 0.09, dcut(0), 0.2);
            l.unison = 2;
            l.uni_spread = 0.8;
        }
        2 => {
            part(l, 0, pick(&[2, 9, 0, 14], c), 2, 0.7);
            wt(l, 1, pick(&T_SOFT, c), 0.3, 0.4);
            motion(l, 0, 0, 7, 0.13, dparam(1, 1), 0.6);
            flt(l, 0, MODEL_SVF, 1, 0.65, 0.1, 0.0);
        }
        3 => {
            kern(l, 0, 3, 3, 0.8);
            l.osc[0].kern[1].ratio = pick(&[2.0, 1.0, 3.0, 0.5], c);
            l.osc[0].kern[2].ratio = pick(&[1.0, 2.0, 4.0, 1.0], c);
            l.osc[0].kern[0].mod_amt = 0.25;
            l.osc[0].kern[1].mod_amt = 0.2;
            motion(l, 0, 0, 1, 0.08, dparam(0, 2), 0.4);
            flt(l, 0, MODEL_SVF, 1, 0.55, 0.1, 0.0);
        }
        _ => {
            va(l, 0, 0.66, 0.7, 4, 0.2);
            wt(l, 1, pick(&T_VOCAL, c), 0.4, 0.4);
            flt(l, 0, MODEL_FORMANT, 1, pick(&[0.45, 0.55, 0.62, 0.5], c), 0.25, 0.0);
            motion(l, 0, 0, 7, 0.1, dcut(0), 0.35);
        }
    }
    chain(l, pick(&[1, 7, 6, 2], c + arch), 0.7);
}

fn keys(p: &mut Program, v: usize) {
    let (arch, c) = (v % 4, v / 4);
    let l = a(p);
    l.vel_sens = 0.8;
    match arch {
        0 => {
            // tine electric piano: two-operator FM with a bright, fast-dying modulator
            kern(l, 0, 2, 2, 0.85);
            l.osc[0].kern[1].ratio = pick(&[1.0, 14.0, 2.0], c);
            l.osc[0].kern[0].mod_amt = pick(&[0.45, 0.3, 0.55], c);
            l.osc[0].kern[1].d = 0.4;
            l.osc[0].kern[1].s = 0.0;
            env(l, 0, 0.002, pick(&[1.6, 1.2, 2.0], c), 0.0, 0.3);
            flt(l, 0, MODEL_SVF, 1, 0.8, 0.0, 0.0);
            chain(l, pick(&[2, 4, 0], c), 0.4);
        }
        1 => {
            // clavinet-like pluck keys from a bright table
            wt(l, 0, 19, 0.3, 0.9);
            va(l, 1, 0.66, pick(&[0.2, 0.0, 0.3], c), 1, 0.0);
            flt(l, 0, MODEL_SVF, pick(&[3, 3, 1], c), pick(&[0.5, 0.42, 0.6], c), pick(&[0.3, 0.2, 0.4], c), pick(&[0.35, 0.5, 0.25], c));
            env(l, 0, 0.001, pick(&[0.7, 0.45, 1.0], c), 0.0, 0.15);
            env(l, 1, 0.001, 0.18, 0.0, 0.1);
            chain(l, pick(&[0, 5, 4], c), 0.3);
        }
        2 => {
            // hammered piano: hammer table + a struck string
            wt(l, 0, 22, 0.2, 0.6);
            res(l, 1, 0, 1, pick(&[0.6, 0.7, 0.5], c), 0.5, 0.6);
            env(l, 0, 0.001, pick(&[1.8, 1.4, 2.4], c), 0.0, 0.35);
            flt(l, 0, MODEL_SVF, 1, pick(&[0.85, 0.7, 0.9], c), 0.0, 0.0);
            chain(l, pick(&[1, 0, 2], c), 0.3);
        }
        _ => {
            // soft tonewheel-ish keys
            wt(l, 0, pick(&[18, 6, 10], c), 0.3, 0.8);
            va(l, 1, 0.0, 0.3, 1, 0.0);
            l.osc[1].semi = 12.0;
            env(l, 0, 0.004, pick(&[1.2, 0.8, 1.6], c), 0.35, 0.3);
            flt(l, 0, MODEL_SVF, 1, 0.7, 0.0, 0.0);
            motion(l, 0, 0, 0, pick(&[4.5, 5.5, 3.8], c), dosc(0, 1), 0.12);
            chain(l, pick(&[2, 4, 7], c), 0.4);
        }
    }
}

fn pluck(p: &mut Program, v: usize) {
    let (arch, c) = (v % 4, v / 4);
    let l = a(p);
    match arch {
        0 => {
            res(l, 0, pick(&[0, 6, 0], c), pick(&[1, 5, 0], c), pick(&[0.45, 0.35, 0.55], c), pick(&[0.6, 0.7, 0.5], c), 0.9);
            hit(l, pick(&[1.1, 0.7, 1.6], c), 0.3);
            flt(l, 0, MODEL_SVF, 1, 0.9, 0.0, 0.0);
        }
        1 => {
            va(l, 0, pick(&[0.66, 1.0, 0.33], c), 0.8, 2, 0.1);
            flt(l, 0, MODEL_LADDER, 1, pick(&[0.22, 0.3, 0.17], c), 0.25, pick(&[0.6, 0.5, 0.7], c));
            hit(l, pick(&[0.28, 0.2, 0.4], c), 0.1);
            env(l, 1, 0.001, pick(&[0.2, 0.14, 0.3], c), 0.0, 0.1);
        }
        2 => {
            kern(l, 0, 2, 2, 0.9);
            l.osc[0].kern[1].ratio = pick(&[3.0, 5.0, 2.0], c);
            l.osc[0].kern[1].d = 0.12;
            l.osc[0].kern[1].s = 0.0;
            l.osc[0].kern[0].mod_amt = pick(&[0.7, 0.5, 0.8], c);
            hit(l, pick(&[0.7, 0.5, 0.9], c), 0.25);
            flt(l, 0, MODEL_SVF, 1, 0.9, 0.0, 0.0);
        }
        _ => {
            wt(l, 0, pick(&[5, 7, 18], c), 0.2, 0.8);
            part(l, 1, 5, 0, 0.5);
            hit(l, pick(&[0.6, 0.4, 0.8], c), 0.2);
            flt(l, 0, MODEL_SVF, 1, pick(&[0.75, 0.6, 0.85], c), 0.1, 0.0);
        }
    }
    chain(l, pick(&[0, 3, 2, 5], c + arch), 0.3);
}

fn bells(p: &mut Program, v: usize) {
    let (arch, c) = (v % 4, v / 4);
    let l = a(p);
    match arch {
        0 => {
            res(l, 0, 5, 0, pick(&[0.8, 0.65, 0.9], c), 0.55, 0.85);
            wt(l, 1, pick(&[7, 8, 26], c), 0.1, 0.25);
            hit(l, pick(&[2.8, 1.8, 3.6], c), 1.0);
        }
        1 => {
            kern(l, 0, 2, 2, 0.85);
            l.osc[0].kern[1].ratio = pick(&[3.5, 7.1, 5.4], c);
            l.osc[0].kern[0].mod_amt = pick(&[0.6, 0.5, 0.7], c);
            l.osc[0].kern[1].d = 0.5;
            l.osc[0].kern[1].s = 0.0;
            hit(l, pick(&[2.2, 1.4, 3.0], c), 0.8);
        }
        2 => {
            res(l, 0, pick(&[7, 2, 6], c), 1, pick(&[0.4, 0.3, 0.5], c), 0.65, 0.9);
            hit(l, pick(&[1.0, 0.7, 1.4], c), 0.4);
        }
        _ => {
            part(l, 0, pick(&[3, 4, 12], c), 0, 0.8);
            res(l, 1, 6, 1, 0.5, 0.6, 0.4);
            hit(l, pick(&[2.0, 1.4, 2.8], c), 0.8);
        }
    }
    flt(l, 0, MODEL_SVF, 1, 0.95, 0.0, 0.0);
    chain(l, pick(&[1, 3, 6, 2], c + arch), 0.5);
}

fn texture(p: &mut Program, v: usize) {
    let (arch, c) = (v % 3, v / 3);
    let l = a(p);
    env(l, 0, pick(&[1.0, 1.6, 0.7], c), 1.0, 1.0, pick(&[1.8, 2.4, 1.4], c));
    match arch {
        0 => {
            part(l, 0, pick(&[15, 13, 8, 7], c), 2, 0.8);
            wt(l, 1, pick(&[23, 24, 25, 9], c), 0.3, 0.3);
            motion(l, 0, 0, 6, pick(&[0.6, 1.1, 0.35], c), dcut(0), 0.4);
            flt(l, 0, MODEL_SVF, 7, 0.6, 0.3, 0.0);
        }
        1 => {
            wt(l, 0, pick(&[23, 24, 32, 25], c), 0.4, 0.7);
            motion(l, 0, 0, 7, pick(&[0.2, 0.4, 0.12], c), dparam(0, 1), 0.8);
            motion(l, 1, 1, 6, 0.9, dosc(0, 2), 0.3);
            flt(l, 0, MODEL_SVF, 1, 0.6, 0.2, 0.0);
        }
        _ => {
            kern(l, 0, 3, 4, 0.7);
            l.osc[0].kern[1].ratio = pick(&[1.41, 2.7, 3.3], c);
            l.osc[0].kern[0].mod_amt = 0.5;
            l.osc[0].kern[2].ratio = pick(&[0.5, 1.9, 4.7], c);
            motion(l, 0, 0, 7, 0.3, dparam(0, 1), 0.6);
            flt(l, 0, MODEL_SVF, 1, 0.55, 0.15, 0.0);
        }
    }
    chain(l, pick(&[1, 6, 7], c + arch), 0.7);
}

fn fxc(p: &mut Program, v: usize) {
    let (arch, c) = (v % 4, v / 4);
    let l = a(p);
    match arch {
        0 => {
            // riser
            va(l, 0, 0.66, 0.6, 4, 0.4);
            part(l, 1, 7, 2, 0.4);
            flt(l, 0, MODEL_SVF, 3, 0.1, pick(&[0.4, 0.55, 0.3], c), 0.0);
            env(l, 0, pick(&[2.5, 3.5, 1.8], c), 0.5, 1.0, 1.0);
            env(l, 1, pick(&[3.0, 4.0, 2.2], c), 0.5, 1.0, 1.0);
            m(l, 0, S_ENV0 + 1, dcut(0), 1.0, S_NONE);
            m(l, 1, S_ENV0 + 1, D_PITCH, pick(&[0.1, 0.18, 0.05], c), S_NONE);
            chain(l, 6, 0.5);
        }
        1 => {
            // impact / downlifter
            part(l, 0, pick(&[7, 12, 11], c), 0, 0.9);
            va(l, 1, 0.0, 0.7, 1, 0.0);
            l.osc[1].semi = -24.0;
            env(l, 0, 0.001, pick(&[1.8, 1.2, 2.6], c), 0.0, 1.5);
            env(l, 1, 0.001, 0.4, 0.0, 0.3);
            m(l, 0, S_ENV0 + 1, D_PITCH, pick(&[0.35, 0.5, 0.2], c), S_NONE);
            flt(l, 0, MODEL_LADDER, 1, 0.35, 0.2, 0.0);
            chain(l, 1, 0.7);
        }
        2 => {
            // glitchy sample-and-hold blips
            wt(l, 0, pick(&[24, 13, 25], c), 0.5, 0.7);
            kern(l, 1, 2, 2, 0.4);
            l.osc[1].kern[1].ratio = 5.0;
            motion(l, 0, 0, 6, pick(&[7.0, 11.0, 4.0], c), D_PITCH, 0.25);
            motion(l, 1, 1, 6, pick(&[5.0, 9.0, 3.0], c), dparam(0, 1), 0.9);
            env(l, 0, 0.001, pick(&[0.5, 0.3, 0.7], c), 0.0, 0.15);
            flt(l, 0, MODEL_SVF, 1, 0.8, 0.2, 0.0);
            chain(l, 5, 0.4);
        }
        _ => {
            // laser zaps: fast pitch fall
            va(l, 0, pick(&[0.66, 1.0, 0.0], c), 0.8, 1, 0.0);
            env(l, 0, 0.001, pick(&[0.3, 0.5, 0.2], c), 0.0, 0.1);
            env(l, 1, 0.001, pick(&[0.18, 0.28, 0.12], c), 0.0, 0.1);
            m(l, 0, S_ENV0 + 1, D_PITCH, pick(&[0.5, 0.7, 0.35], c), S_NONE);
            flt(l, 0, MODEL_SVF, 3, 0.7, 0.4, 0.0);
            chain(l, 3, 0.4);
        }
    }
}

fn organic(p: &mut Program, v: usize) {
    let (arch, c) = (v % 4, v / 4);
    let l = a(p);
    match arch {
        0 => {
            res(l, 0, 4, 0, 0.5, 0.5, 0.8);
            l.osc[0].p[10] = pick(&[0.5, 0.7], c);
            part(l, 1, 8, 1, 0.3);
            env(l, 0, 0.08, 0.3, 0.9, 0.3);
            vibrato(l, 0, 0, 5.0, 0.005);
        }
        1 => {
            res(l, 0, 0, 5, 0.75, 0.5, 0.9);
            l.osc[0].p[10] = pick(&[0.7, 0.9], c);
            env(l, 0, 0.3, 0.4, 1.0, 0.6);
            vibrato(l, 0, 0, 5.4, 0.005);
        }
        2 => {
            part(l, 0, pick(&[6, 11, 5], c), 0, 0.8);
            res(l, 1, 7, 0, 0.4, 0.5, 0.4);
            hit(l, 1.1, 0.4);
        }
        _ => {
            part(l, 0, pick(&[1, 8, 13], c), 1, 0.7);
            res(l, 1, 3, 0, 0.35, 0.5, 0.5);
            env(l, 0, 0.12, 0.3, 0.95, 0.4);
        }
    }
    flt(l, 0, MODEL_SVF, 1, 0.8, 0.1, 0.0);
    chain(l, pick(&[1, 0, 2], c), 0.4);
}

fn strings(p: &mut Program, v: usize) {
    let (arch, c) = (v % 4, v / 4);
    let l = a(p);
    match arch {
        0 => {
            wt(l, 0, 20, pick(&[0.3, 0.5, 0.7, 0.4], c), 0.8);
            va(l, 1, 0.66, 0.35, 4, 0.2);
            env(l, 0, pick(&[0.28, 0.45, 0.18, 0.6], c), 0.5, 0.9, 0.6);
            flt(l, 0, MODEL_SVF, 1, pick(&[0.62, 0.72, 0.55, 0.68], c), 0.05, 0.0);
            l.unison = 2;
        }
        1 => {
            va(l, 0, 0.66, 0.7, 6, pick(&[0.2, 0.3, 0.14, 0.25], c));
            flt(l, 0, MODEL_LADDER, 1, pick(&[0.45, 0.55, 0.38, 0.5], c), 0.1, 0.2);
            env(l, 0, pick(&[0.3, 0.5, 0.2, 0.4], c), 0.5, 0.9, 0.7);
            env(l, 1, 0.5, 0.6, 0.8, 0.7);
            l.unison = 2;
            l.uni_spread = 0.7;
        }
        2 => {
            part(l, 0, 9, 1, 0.9);
            va(l, 1, 0.66, 0.25, 3, 0.2);
            env(l, 0, pick(&[0.22, 0.35, 0.15, 0.5], c), 0.5, 1.0, 0.6);
            flt(l, 0, MODEL_SVF, 1, 0.65, 0.05, 0.0);
        }
        _ => {
            res(l, 0, 0, 5, 0.7, pick(&[0.5, 0.6, 0.45, 0.55], c), 0.9);
            l.osc[0].p[10] = pick(&[0.8, 0.65, 0.9, 0.75], c);
            wt(l, 1, 20, 0.5, 0.3);
            env(l, 0, 0.25, 0.4, 1.0, 0.6);
            vibrato(l, 0, 0, pick(&[5.2, 4.6, 5.8, 5.0], c), 0.006);
            l.play = 2;
        }
    }
    chain(l, pick(&[2, 7, 1, 4], c + arch), 0.5);
}

fn brass(p: &mut Program, v: usize) {
    let (arch, c) = (v % 3, v / 3);
    let l = a(p);
    match arch {
        0 => {
            wt(l, 0, 21, pick(&[0.3, 0.45, 0.6, 0.2], c), 0.8);
            va(l, 1, 0.66, 0.4, 2, 0.1);
            flt(l, 0, MODEL_LADDER, 1, pick(&[0.35, 0.3, 0.42, 0.28], c), 0.1, pick(&[0.5, 0.6, 0.4, 0.7], c));
            env(l, 0, pick(&[0.05, 0.08, 0.03, 0.12], c), 0.3, 0.9, 0.2);
            env(l, 1, pick(&[0.12, 0.2, 0.08, 0.25], c), 0.4, 0.6, 0.3);
        }
        1 => {
            va(l, 0, 0.66, 0.8, 4, 0.12);
            va(l, 1, 0.66, 0.5, 3, 0.1);
            l.osc[1].semi = pick(&[0.1, -12.0, 7.0, 0.05], c);
            flt(l, 0, MODEL_SVF, 1, pick(&[0.33, 0.4, 0.3, 0.36], c), 0.15, pick(&[0.6, 0.5, 0.7, 0.45], c));
            env(l, 0, 0.04, 0.3, 0.9, 0.25);
            env(l, 1, pick(&[0.1, 0.15, 0.07, 0.2], c), 0.5, 0.5, 0.3);
            l.unison = 2;
        }
        _ => {
            part(l, 0, 14, 1, 0.8);
            wt(l, 1, 21, 0.5, 0.4);
            flt(l, 0, MODEL_SVF, 1, pick(&[0.55, 0.62, 0.5, 0.58], c), 0.1, 0.0);
            env(l, 0, pick(&[0.18, 0.1, 0.25, 0.14], c), 0.4, 0.95, 0.3);
        }
    }
    m(l, 3, S_VEL, dcut(0), 0.25, S_NONE);
    vibrato(l, 4, 0, 5.0, 0.004);
    chain(l, pick(&[1, 0, 2], c + arch), 0.35);
}

fn organ(p: &mut Program, v: usize) {
    let (arch, c) = (v % 4, v / 4);
    let l = a(p);
    env(l, 0, 0.006, 0.3, 1.0, 0.08);
    match arch {
        0 => {
            wt(l, 0, 6, pick(&[0.2, 0.5, 0.8], c), 0.8);
            va(l, 1, 0.0, 0.3, 1, 0.0);
            l.osc[1].semi = 12.0;
            va(l, 2, 0.0, 0.2, 1, 0.0);
            l.osc[2].semi = 19.0;
        }
        1 => {
            kern(l, 0, 1, pick(&[4, 5, 6], c), 0.7);
            for (k, r) in [1.0, 2.0, 3.0, 4.0, 6.0, 8.0].iter().enumerate() {
                l.osc[0].kern[k].ratio = *r;
                l.osc[0].kern[k].level = 0.8 / (1.0 + k as f32 * 0.5);
                l.osc[0].kern[k].s = 1.0;
                l.osc[0].kern[k].mod_amt = 0.0;
            }
        }
        2 => {
            part(l, 0, 10, 1, 0.9);
            wt(l, 1, 6, 0.3, 0.3);
            env(l, 0, 0.03, 0.3, 1.0, 0.2);
        }
        _ => {
            va(l, 0, pick(&[1.0, 0.33, 1.0], c), 0.6, 2, 0.05);
            l.osc[0].p[1] = 0.3;
            va(l, 1, 0.0, 0.4, 1, 0.0);
            l.osc[1].semi = 12.0;
            flt(l, 0, MODEL_SVF, 1, 0.6, 0.0, 0.0);
        }
    }
    motion(l, 0, 0, 0, pick(&[6.0, 5.2, 7.0], c), dosc(0, 1), 0.06);
    flt(l, 0, MODEL_SVF, 1, pick(&[0.75, 0.55, 0.9], c), 0.0, 0.0);
    chain(l, pick(&[2, 1, 4], c + arch), 0.4);
}

fn choir(p: &mut Program, v: usize) {
    let (arch, c) = (v % 3, v / 3);
    let l = a(p);
    env(l, 0, pick(&[0.5, 0.8, 0.35, 0.65], c), 0.5, 1.0, pick(&[1.0, 1.6, 0.8, 1.3], c));
    match arch {
        0 => {
            part(l, 0, pick(&[0, 1, 2, 0], c), 1, 0.8);
            wt(l, 1, pick(&[3, 4, 4, 3], c), 0.3, 0.4);
            flt(l, 0, MODEL_FORMANT, 1, pick(&[0.5, 0.6, 0.45, 0.55], c), 0.2, 0.0);
        }
        1 => {
            wt(l, 0, pick(&[4, 3, 4, 5], c), pick(&[0.2, 0.5, 0.8, 0.35], c), 0.8);
            wt(l, 1, 4, 0.6, 0.4);
            l.osc[1].semi = 0.1;
            motion(l, 0, 0, 7, 0.12, dparam(0, 1), 0.5);
            flt(l, 0, MODEL_SVF, 1, 0.7, 0.0, 0.0);
            l.unison = 2;
        }
        _ => {
            va(l, 0, 0.66, 0.7, 4, 0.15);
            part(l, 1, pick(&[1, 0, 13, 8], c), 1, 0.3);
            flt(l, 0, MODEL_FORMANT, 1, pick(&[0.42, 0.52, 0.6, 0.48], c), 0.35, 0.0);
            motion(l, 0, 0, 7, 0.15, dcut(0), 0.4);
        }
    }
    vibrato(l, 2, 1, 5.2, 0.004);
    chain(l, pick(&[1, 7, 6], c + arch), 0.6);
}

fn drone(p: &mut Program, v: usize) {
    let (arch, c) = (v % 3, v / 3);
    let l = a(p);
    l.play = 2;
    l.glide = 0.3;
    env(l, 0, pick(&[1.5, 2.2, 1.0, 3.0], c), 1.0, 1.0, pick(&[3.0, 2.0, 4.0, 2.5], c));
    match arch {
        0 => {
            va(l, 0, 0.33, 0.7, 4, 0.1);
            wt(l, 1, pick(&[31, 10, 29, 1], c), 0.1, 0.4);
            l.osc[1].semi = -12.0;
            flt(l, 0, MODEL_SVF, 1, pick(&[0.28, 0.35, 0.22, 0.3], c), 0.1, 0.0);
            motion(l, 0, 0, 0, pick(&[0.05, 0.08, 0.03, 0.11], c), dcut(0), 0.3);
        }
        1 => {
            kern(l, 0, 3, 3, 0.8);
            l.osc[0].kern[1].ratio = pick(&[1.0, 1.5, 2.0, 0.5], c);
            l.osc[0].kern[2].ratio = pick(&[2.0, 3.0, 1.01, 4.0], c);
            l.osc[0].kern[0].mod_amt = 0.3;
            l.osc[0].kern[1].mod_amt = 0.2;
            motion(l, 0, 0, 7, 0.07, dparam(0, 1), 0.5);
            flt(l, 0, MODEL_SVF, 1, 0.4, 0.1, 0.0);
        }
        _ => {
            part(l, 0, pick(&[1, 9, 10, 2], c), 2, 0.8);
            va(l, 1, 0.0, 0.5, 1, 0.0);
            l.osc[1].semi = -12.0;
            flt(l, 0, MODEL_LADDER, 1, 0.35, 0.15, 0.0);
            motion(l, 0, 0, 7, 0.1, dparam(0, 4), 0.2);
        }
    }
    chain(l, pick(&[1, 6, 7], c + arch), 0.6);
}

fn ambient(p: &mut Program, v: usize) {
    let (arch, c) = (v % 4, v / 4);
    let l = a(p);
    env(l, 0, pick(&[1.2, 1.8, 0.9, 2.2], c), 1.0, 1.0, pick(&[2.4, 3.2, 1.8, 2.8], c));
    match arch {
        0 => {
            wt(l, 0, pick(&T_GLASSY, c), 0.2, 0.7);
            wt(l, 1, pick(&T_GLASSY, c + 2), 0.5, 0.4);
            l.osc[1].semi = 12.0;
            motion(l, 0, 0, 1, pick(&[0.06, 0.09, 0.04], c), dparam(0, 1), 0.7);
        }
        1 => {
            va(l, 0, 0.33, 0.6, 5, 0.25);
            part(l, 1, pick(&[1, 4, 13], c), 2, 0.4);
            motion(l, 0, 0, 0, pick(&[0.07, 0.1, 0.05], c), dcut(0), 0.3);
            l.unison = 2;
        }
        2 => {
            kern(l, 0, 2, 4, 0.7);
            l.osc[0].kern[1].ratio = 2.0;
            l.osc[0].kern[0].mod_amt = 0.2;
            l.osc[0].kern[2].ratio = pick(&[3.0, 4.0, 5.0], c);
            l.osc[0].kern[1].mod_amt = 0.2;
            l.osc[0].kern[2].mod_amt = 0.15;
            motion(l, 0, 0, 7, 0.1, dparam(0, 2), 0.5);
        }
        _ => {
            res(l, 0, pick(&[5, 6, 2], c), 4, 0.9, 0.5, 0.8);
            l.osc[0].p[10] = 0.7;
            wt(l, 1, pick(&T_SOFT, c), 0.4, 0.4);
            motion(l, 0, 0, 7, 0.08, dparam(1, 1), 0.5);
        }
    }
    flt(l, 0, MODEL_SVF, 1, pick(&[0.6, 0.7, 0.5, 0.65], c), 0.1, 0.0);
    fx(l, 0, 4, [0.55, 0.65, 0.55, 0.45, 0.8, 0.3]);
    fx(l, 1, 5, [0.9, 0.9, 0.5, 0.25, 1.0, 0.45]);
}

fn chiptune(p: &mut Program, v: usize) {
    let (arch, c) = (v % 4, v / 4);
    let l = a(p);
    match arch {
        0 => {
            va(l, 0, 1.0, 0.8, 1, 0.0);
            l.osc[0].p[1] = pick(&[0.25, 0.125, 0.5, 0.375], c);
            env(l, 0, 0.001, 0.25, pick(&[0.7, 0.5, 0.85, 0.6], c), 0.04);
            motion(l, 0, 0, 4, pick(&[6.0, 8.0, 10.0, 4.0], c), dparam(0, 1), 0.2);
        }
        1 => {
            va(l, 0, 0.33, 0.9, 1, 0.0);
            env(l, 0, 0.001, 0.3, 0.9, 0.05);
            l.play = 1;
            m(l, 0, S_ENV0 + 1, D_PITCH, pick(&[0.0, 0.03, 0.06, 0.1], c), S_NONE);
            env(l, 1, 0.001, 0.06, 0.0, 0.05);
        }
        2 => {
            // noise channel
            l.noise = 0.8;
            l.noise_route = 0;
            l.osc[0].level = 0.0;
            flt(l, 0, MODEL_SVF, 2, pick(&[0.6, 0.75, 0.5, 0.85], c), 0.2, 0.0);
            env(l, 0, 0.001, pick(&[0.06, 0.12, 0.2, 0.04], c), 0.0, 0.03);
        }
        _ => {
            wt(l, 0, pick(&[30, 0, 29, 14], c), pick(&[0.0, 0.4, 0.2, 0.8], c), 0.8);
            l.osc[0].p[10] = 2.0 / 3.0;
            l.osc[0].p[11] = 0.0;
            env(l, 0, 0.001, 0.2, 0.7, 0.05);
            motion(l, 0, 0, 4, 7.0, D_PITCH, 0.01);
        }
    }
    if arch != 2 {
        flt(l, 0, MODEL_SVF, 1, 0.95, 0.0, 0.0);
    }
    if matches!(c, 1 | 3) {
        fx(l, 0, 4, [0.4, 0.55, 0.3, 0.6, 0.0, 0.25]);
    }
}

fn cinematic(p: &mut Program, v: usize) {
    let (arch, c) = (v % 4, v / 4);
    let l = a(p);
    match arch {
        0 => {
            // braam: huge brass chord, slow filter bloom
            va(l, 0, 0.66, 0.8, 6, 0.3);
            wt(l, 1, 21, 0.6, 0.5);
            l.osc[1].semi = -12.0;
            env(l, 0, pick(&[0.18, 0.1, 0.3, 0.14], c), 2.0, 0.5, 2.5);
            env(l, 1, pick(&[0.5, 0.35, 0.8, 0.4], c), 2.0, 0.3, 2.0);
            flt(l, 0, MODEL_LADDER, 1, 0.22, 0.2, 0.5);
            l.unison = 2;
        }
        1 => {
            // low pulse / heartbeat tone
            kern(l, 0, 2, 2, 0.9);
            l.osc[0].kern[1].ratio = 0.5;
            l.osc[0].kern[0].mod_amt = 0.4;
            env(l, 0, 0.002, pick(&[0.9, 1.3, 0.6, 1.8], c), 0.0, 0.8);
            env(l, 1, 0.001, 0.15, 0.0, 0.1);
            m(l, 0, S_ENV0 + 1, D_PITCH, 0.15, S_NONE);
            flt(l, 0, MODEL_LADDER, 1, 0.25, 0.1, 0.0);
        }
        2 => {
            // tension swell
            wt(l, 0, pick(&[27, 32, 9, 31], c), 0.2, 0.7);
            va(l, 1, 0.66, 0.4, 5, 0.35);
            env(l, 0, pick(&[2.0, 3.0, 1.5, 2.6], c), 1.0, 1.0, 2.5);
            env(l, 1, pick(&[2.4, 3.4, 1.8, 3.0], c), 1.0, 1.0, 2.0);
            m(l, 0, S_ENV0 + 1, dparam(0, 1), 0.7, S_NONE);
            m(l, 1, S_ENV0 + 1, dcut(0), 0.7, S_NONE);
            flt(l, 0, MODEL_SVF, 1, 0.3, 0.3, 0.0);
        }
        _ => {
            // epic bell and choir hit
            res(l, 0, 5, 0, 0.9, 0.5, 0.8);
            part(l, 1, 2, 0, 0.5);
            env(l, 0, 0.004, pick(&[3.0, 4.0, 2.4, 3.6], c), 0.0, 3.0);
            flt(l, 0, MODEL_SVF, 1, 0.85, 0.0, 0.0);
        }
    }
    fx(l, 0, 5, [pick(&[1.0f32, 0.8, 0.9, 0.7], c), 0.92, pick(&[0.4f32, 0.25, 0.55, 0.15], c), 0.3, 1.0, 0.45]);
    l.osc[0].level = (l.osc[0].level * pick(&[1.0f32, 0.9, 1.0, 0.85], c)).min(1.0);
    l.filt[0].res = (l.filt[0].res + pick(&[0.0f32, 0.1, 0.2, 0.05], c)).min(0.9);
    l.unison = pick(&[0usize, 1, 2, 3], c + arch).max(l.unison);
}

fn exper(p: &mut Program, v: usize) {
    let (arch, c) = (v % 4, v / 4);
    let l = a(p);
    match arch {
        0 => {
            kern(l, 0, 5, 6, 0.7);
            for (k, r) in [1.0, 1.41, 2.23, 3.17, 4.9, 6.1].iter().enumerate() {
                l.osc[0].kern[k].ratio = *r * pick(&[1.0, 0.5, 1.5, 2.0], c);
                l.osc[0].kern[k].mod_amt = 0.3;
                l.osc[0].kern[k].self_mod = pick(&[0.2, 0.4, 0.1, 0.5], c);
            }
            env(l, 0, 0.01, 0.8, 0.5, 0.5);
            flt(l, 0, MODEL_SVF, 1, 0.8, 0.2, 0.0);
            motion(l, 0, 0, 6, 3.0, dparam(0, 1), 0.3);
        }
        1 => {
            part(l, 0, pick(&[7, 15, 12, 3], c), 2, 0.8);
            l.osc[0].p[9] = 1.0;
            va(l, 1, 0.66, 0.3, 2, 0.1);
            l.ring = pick(&[0.5, 0.7, 0.35, 0.8], c);
            env(l, 0, 0.1, 0.6, 0.8, 0.8);
            motion(l, 0, 0, 6, pick(&[2.0, 5.0, 1.0, 9.0], c), dosc(1, 0), 0.2);
            flt(l, 0, MODEL_SVF, 7, 0.55, 0.4, 0.0);
        }
        2 => {
            wt(l, 0, pick(&[24, 25, 13, 23], c), 0.5, 0.8);
            l.osc[0].p[2] = 0.9;
            motion(l, 0, 0, 6, pick(&[4.0, 8.0, 2.0, 12.0], c), dparam(0, 0), 0.5);
            motion(l, 1, 1, 7, 0.8, dparam(0, 1), 0.8);
            env(l, 0, 0.005, 0.6, 0.6, 0.4);
            flt(l, 0, MODEL_SVF, pick(&[1, 7, 3, 9], c), 0.6, 0.35, 0.0);
        }
        _ => {
            va(l, 0, 0.66, 0.8, 2, 0.1);
            l.osc[0].p[4] = 1.0;
            l.osc[0].p[3] = 0.9;
            va(l, 1, 1.0, 0.5, 1, 0.0);
            l.osc[1].semi = pick(&[7.0, 5.0, 13.0, 6.0], c);
            l.ring = 0.5;
            motion(l, 0, 0, 7, pick(&[0.3, 0.5, 0.8, 0.2], c), dparam(0, 3), 0.9);
            env(l, 0, 0.004, 0.5, 0.7, 0.3);
            flt(l, 0, MODEL_DIODE, 1, 0.5, 0.4, 0.2);
        }
    }
    chain(l, pick(&[5, 6, 3, 7], c + arch), 0.5);
}

fn scape(p: &mut Program, v: usize) {
    let (arch, c) = (v % 3, v / 3);
    let l = a(p);
    env(l, 0, pick(&[1.8, 2.6, 1.2, 3.2], c), 1.0, 1.0, pick(&[3.0, 4.0, 2.4, 3.6], c));
    l.noise = pick(&[0.15, 0.1, 0.2, 0.08], c);
    l.noise_route = 0;
    match arch {
        0 => {
            part(l, 0, pick(&[15, 8, 13, 7], c), 2, 0.8);
            wt(l, 1, pick(&[24, 23, 32], c), 0.3, 0.3);
            motion(l, 0, 0, 7, 0.1, dcut(0), 0.3);
        }
        1 => {
            res(l, 0, pick(&[1, 5, 3], c), 4, 0.9, 0.35, 0.7);
            part(l, 1, 15, 2, 0.4);
            motion(l, 0, 0, 7, 0.08, dparam(0, 5), 0.3);
        }
        _ => {
            wt(l, 0, pick(&[27, 9, 31], c), 0.3, 0.6);
            part(l, 1, pick(&[13, 8, 1], c), 2, 0.5);
            motion(l, 0, 0, 1, 0.05, dparam(0, 1), 0.8);
        }
    }
    flt(l, 0, MODEL_SVF, 1, pick(&[0.72, 0.64, 0.8, 0.68], c), 0.15, 0.0);
    motion(l, 1, 1, 7, 0.15, dcut(0), 0.15);
    let (r, rev) = (pick(&[1.0f32, 0.6, 1.7, 0.35], c), pick(&[0.95f32, 0.8, 1.0, 0.7], c));
    l.lfo[0].hz *= r;
    l.lfo[1].hz *= 1.0 / r;
    l.osc[1].p[1] = pick(&[0.3f32, 0.6, 0.15, 0.8], c + arch);
    fx(l, 0, 2, [pick(&[0.2, 0.35, 0.1, 0.5], c), 0.6, 0.45, 0.4, 0.9, 0.4]);
    fx(l, 1, 5, [rev, pick(&[0.9, 0.7, 0.95, 0.6], c), 0.45, pick(&[0.3, 0.5, 0.2, 0.6], c), 1.0, 0.5]);
}

fn perc(p: &mut Program, v: usize) {
    let l = a(p);
    let c = v / 16;
    match v % 16 {
        0 | 1 | 2 => {
            // kicks: sine with a fast pitch drop
            va(l, 0, 0.0, 0.95, 1, 0.0);
            hit(l, pick(&[0.32, 0.5, 0.22], v / 16 + v % 16), 0.1);
            env(l, 1, 0.001, pick(&[0.05, 0.08, 0.03], v % 16), 0.0, 0.05);
            m(l, 0, S_ENV0 + 1, D_PITCH, pick(&[0.5, 0.7, 0.35], v % 16), S_NONE);
            flt(l, 0, MODEL_SVF, 1, pick(&[0.45, 0.35, 0.6], v % 16), 0.0, 0.0);
            l.transpose = -12.0;
        }
        3 | 4 | 5 => {
            // snares: tone + noise
            va(l, 0, 0.33, 0.5, 1, 0.0);
            l.noise = 0.8;
            hit(l, pick(&[0.2, 0.28, 0.14], v % 16), 0.08);
            env(l, 1, 0.001, 0.04, 0.0, 0.03);
            m(l, 0, S_ENV0 + 1, D_PITCH, 0.2, S_NONE);
            flt(l, 0, MODEL_SVF, 3, pick(&[0.6, 0.5, 0.7], v % 16), 0.2, 0.0);
        }
        6 | 7 => {
            // hats: high-passed noise, closed and open
            l.osc[0].level = 0.0;
            l.noise = 0.9;
            hit(l, if v % 16 == 6 { 0.06 } else { 0.35 }, 0.05);
            flt(l, 0, MODEL_SVF, 4, pick(&[0.8, 0.7, 0.88], v / 16 + v), 0.15, 0.0);
            wt(l, 1, 26, 0.5, 0.25);
        }
        8 | 9 => {
            // toms: membrane resonator
            res(l, 0, 3, 1, pick(&[0.35, 0.28], v % 16), 0.4, 0.95);
            hit(l, 0.6, 0.2);
            env(l, 1, 0.001, 0.08, 0.0, 0.05);
            m(l, 0, S_ENV0 + 1, D_PITCH, 0.2, S_NONE);
            flt(l, 0, MODEL_SVF, 1, 0.7, 0.0, 0.0);
        }
        10 => {
            // clap: stuttered noise
            l.osc[0].level = 0.0;
            l.noise = 0.9;
            lfo(l, 0, 4, 60.0);
            m(l, 0, S_LFO0, D_AMP, 0.6, S_NONE);
            hit(l, 0.18, 0.08);
            flt(l, 0, MODEL_SVF, 3, 0.55, 0.3, 0.0);
        }
        11 => {
            // rim / click
            va(l, 0, 1.0, 0.7, 1, 0.0);
            hit(l, 0.04, 0.02);
            flt(l, 0, MODEL_SVF, 3, 0.7, 0.5, 0.0);
        }
        12 | 13 => {
            // congas: struck membrane
            res(l, 0, 3, 1, 0.3, 0.55, 0.9);
            hit(l, 0.35, 0.15);
            flt(l, 0, MODEL_SVF, 1, 0.85, 0.0, 0.0);
            l.transpose = if v % 16 == 12 { 7.0 } else { 0.0 };
        }
        14 => {
            // shaker: soft noise burst
            l.osc[0].level = 0.0;
            l.noise = 0.8;
            env(l, 0, 0.02, 0.09, 0.0, 0.05);
            flt(l, 0, MODEL_SVF, 4, 0.78, 0.1, 0.0);
        }
        _ => {
            // cowbell: metallic kernel pair
            kern(l, 0, 2, 2, 0.8);
            l.osc[0].kern[1].ratio = 1.504;
            l.osc[0].kern[0].mod_amt = 0.35;
            hit(l, 0.35, 0.1);
            flt(l, 0, MODEL_SVF, 3, 0.45, 0.2, 0.0);
        }
    }
    let _ = c;
    // each voice of a group gets its own colouring so kick 1/2/3 are three different drums
    let j = v % 16;
    let (kind, prm, shape, semi) = match j {
        1 => (7, [0.35, 0.5, 0.3, 0.5, 0.0, 0.3], 0.33, 0.0),
        2 => (8, [0.6, 0.5, 0.4, 0.3, 0.2, 0.5], 0.0, -7.0),
        4 => (4, [0.1, 0.6, 0.5, 0.4, 0.0, 0.2], 0.66, 5.0),
        5 => (2, [0.6, 0.5, 0.5, 0.3, 0.0, 0.35], 1.0, -3.0),
        7 => (1, [0.4, 0.5, 0.3, 0.7, 0.0, 0.3], 0.5, 0.0),
        9 => (4, [0.2, 0.5, 0.5, 0.4, 0.0, 0.25], 0.2, -5.0),
        13 => (2, [0.4, 0.6, 0.4, 0.5, 0.0, 0.3], 0.1, 4.0),
        _ => (0, [0.5; 6], -1.0, 0.0),
    };
    if kind != 0 {
        fx(l, 1, kind, prm);
        if l.osc[0].level > 0.0 {
            if shape >= 0.0 && l.osc[0].model == super::osc::MODEL_WAVEFORM {
                l.osc[0].p[0] = shape;
            }
            l.osc[0].semi += semi;
        }
    }
    fx(l, 0, 5, [0.25, 0.3, 0.6, 0.0, 0.7, pick(&[0.1, 0.16, 0.08], v)]);
}

fn arp(p: &mut Program, v: usize) {
    let (arch, c) = (v % 4, v / 4);
    let l = a(p);
    let div = pick(&[5, 2, 8, 5], c + arch);
    match arch {
        0 => {
            va(l, 0, 0.66, 0.7, 2, 0.1);
            flt(l, 0, MODEL_LADDER, 1, pick(&[0.25, 0.32, 0.2, 0.38], c), 0.25, 0.5);
            hit(l, 0.18, 0.08);
            env(l, 1, 0.001, 0.14, 0.0, 0.05);
            p.arp = ArpP { mode: 1, pattern: pick(&[0, 2, 1, 5], c), octaves: 2, div, gate: 0.45, ..ArpP::default() };
        }
        1 => {
            res(l, 0, pick(&[0, 7, 6, 2], c), 1, 0.4, 0.6, 0.9);
            hit(l, 0.6, 0.2);
            chain(l, 3, 0.3);
            p.arp = ArpP { mode: 1, pattern: pick(&[3, 0, 6, 2], c), octaves: 3, div: 5, gate: 0.5, swing: pick(&[0.0, 0.2, 0.0, 0.3], c), ..ArpP::default() };
        }
        2 => {
            kern(l, 0, 2, 2, 0.85);
            l.osc[0].kern[1].ratio = pick(&[2.0, 3.0, 1.0, 4.0], c);
            l.osc[0].kern[1].d = 0.15;
            l.osc[0].kern[1].s = 0.0;
            l.osc[0].kern[0].mod_amt = 0.5;
            hit(l, 0.35, 0.15);
            flt(l, 0, MODEL_SVF, 1, 0.85, 0.0, 0.0);
            p.arp = ArpP { mode: 1, pattern: pick(&[5, 4, 0, 7], c), octaves: 2, div: pick(&[8, 5, 2, 8], c), gate: 0.35, rhythm_on: c % 2 == 1, rhythm: pick(&[0, 3, 5, 11], c), ..ArpP::default() };
        }
        _ => {
            // a written sequence, transposed by the lowest key
            wt(l, 0, pick(&[14, 28, 16, 2], c), 0.3, 0.7);
            flt(l, 0, MODEL_LADDER, 1, pick(&[0.3, 0.4, 0.26, 0.5], c), 0.3, 0.55);
            hit(l, 0.25, 0.1);
            env(l, 1, 0.001, 0.2, 0.0, 0.1);
            let mut ar = ArpP { mode: 2, div: 5, gate: 0.5, seq_len: 16, ..ArpP::default() };
            let phrase: [[i8; 16]; 4] = [
                [0, 0, 12, 0, 7, 0, 12, 0, 0, 0, 12, 10, 7, 0, 5, 3],
                [0, 3, 7, 12, 7, 3, 0, 3, 5, 8, 12, 15, 12, 8, 5, 3],
                [0, 0, 0, 12, 0, 0, 7, 0, 0, 0, 0, 12, 0, 10, 0, 7],
                [0, 7, 5, 7, 3, 7, 2, 7, 0, 7, 5, 7, 8, 7, 7, 7],
            ];
            for i in 0..16 {
                ar.seq[i] = SeqStep { on: !(c == 2 && i % 4 == 3), note: phrase[c % 4][i], vel: if i % 4 == 0 { 0.95 } else { 0.7 }, gate: 0.5, tie: false, lane: [(i as f32 / 15.0) * 0.8, 0.0] };
            }
            m(l, 0, S_STEP0, dcut(0), 0.35, S_NONE);
            p.arp = ar;
        }
    }
}

fn template(p: &mut Program, v: usize) {
    match v {
        0 => wt(a(p), 0, 0, 0.0, 0.9),
        1 => va(a(p), 0, 0.66, 0.9, 1, 0.0),
        2 => part(a(p), 0, 0, 1, 0.9),
        3 => res(a(p), 0, 0, 1, 0.5, 0.5, 0.9),
        4 => kern(a(p), 0, 2, 2, 0.9),
        5 => {
            va(a(p), 0, 0.66, 0.8, 1, 0.0);
            p.patch.layer_mode = 1;
            p.patch.layers[1].active = true;
            p.patch.layers[1].osc[0].level = 0.7;
            p.patch.layers[1].osc[0].semi = 12.0;
        }
        6 => {
            va(a(p), 0, 0.0, 0.9, 1, 0.0);
            p.patch.layer_mode = 2;
            p.patch.layers[1].active = true;
            p.patch.layers[1].osc[0].level = 0.9;
            p.patch.layers[1].osc[0].p[0] = 0.66;
            p.patch.split = 60;
            p.patch.layers[0].key_hi = 59;
            p.patch.layers[1].key_lo = 60;
        }
        _ => {
            va(a(p), 0, 0.66, 0.9, 1, 0.0);
            p.arp = ArpP { mode: 1, div: 5, octaves: 1, ..ArpP::default() };
        }
    }
    let l = a(p);
    env(l, 0, 0.005, 0.4, 0.8, 0.25);
    flt(l, 0, MODEL_SVF, 1, 0.9, 0.0, 0.0);
}

/// Scales a program's loudness by `g` with the output trim (-24..+24 dB). Returns what did not fit (1.0 = all of it).
pub fn apply_gain(p: &mut Patch, g: f32) -> f32 {
    let want = 20.0 * g.max(1e-4).log10();
    let db = want.clamp(-24.0, 24.0);
    p.trim = db;
    10f32.powf((want - db) / 20.0)
}

/// (category, count, builder)
const PLAN: [(usize, usize, fn(&mut Program, usize)); 22] = [
    (BASS, 13, bass),
    (LEAD, 13, lead),
    (PAD, 14, pad),
    (KEYS, 11, keys),
    (PLUCK, 12, pluck),
    (BELL, 12, bells),
    (TEXT, 10, texture),
    (FXC, 12, fxc),
    (ORGANIC, 8, organic),
    (STRINGS, 14, strings),
    (BRASS, 12, brass),
    (ORGAN, 12, organ),
    (CHOIR, 12, choir),
    (DRONE, 12, drone),
    (AMBIENT, 14, ambient),
    (CHIP, 14, chiptune),
    (CINEMA, 14, cinematic),
    (EXPER, 14, exper),
    (SCAPE, 10, scape),
    (PERC, 16, perc),
    (ARP, 16, arp),
    (TEMPLATE, 8, template),
];

/// Final per-colour "room and release" voicing shared by every category: the later variants of an
/// archetype get their own space (a different effect in the spare last slot) and their own release
/// time, so the colours of one archetype are different instruments in different rooms, not copies.
fn finish(p: &mut Program, cat: usize, v: usize) {
    if cat == TEMPLATE || cat == BASS {
        return;
    }
    let (arch, c) = (v % 4, v / 4);
    if c == 0 {
        return;
    }
    let l = a(p);
    if l.fx[4].kind != 0 {
        return;
    }
    let mut k = (c * 3 + arch + cat) % 8;
    if cat == CHIP && matches!(k, 0 | 3 | 7) {
        k = 5; // chip tunes stay dry: a short echo instead of a room
    }
    let (kind, prm): (usize, [f32; 6]) = match k {
        0 => (5, [0.35, 0.5, 0.4, 0.5, 0.0, 0.18]),
        1 => (2, [0.3, 0.45, 0.5, 0.4, 0.0, 0.3]),
        2 => (4, [0.25, 0.4, 0.35, 0.55, 0.0, 0.2]),
        3 => (5, [0.7, 0.6, 0.25, 0.4, 0.0, 0.3]),
        4 => (1, [0.2, 0.5, 0.4, 0.6, 0.0, 0.25]),
        5 => (4, [0.6, 0.55, 0.5, 0.45, 0.0, 0.28]),
        6 => (3, [0.25, 0.4, 0.5, 0.5, 0.0, 0.22]),
        _ => (5, [0.5, 0.3, 0.6, 0.7, 0.0, 0.24]),
    };
    fx(l, 4, kind, prm);
    let mut shift = [0.0f32, 7.0, -5.0, 12.0, -12.0, 5.0][(c * 5 + arch * 3 + cat) % 6];
    if matches!(cat, LEAD | PLUCK | BELL | KEYS | CHIP | ARP) {
        shift = shift.abs(); // never push a melodic voice down into the bass register
    }
    if cat != PERC && cat != FXC && cat != ARP {
        for o in 0..3 {
            if l.osc[o].level > 0.0 {
                l.osc[o].semi += shift;
            }
        }
    }
    let k2 = [1.0f32, 0.8, 1.2, 0.65, 1.1][(c + arch * 2) % 5];
    l.filt[0].cutoff = (l.filt[0].cutoff * k2).clamp(0.05, 0.98);
    let f = [1.0f32, 1.3, 0.8, 1.6, 0.65, 1.15][(c + arch) % 6];
    l.env[0].release = (l.env[0].release * f).clamp(0.01, 6.0);
    if l.env[0].attack >= 0.05 {
        l.env[0].attack = (l.env[0].attack * (2.0 - f).max(0.5)).clamp(0.05, 8.0);
    }
}

pub fn generate() -> Vec<Entry> {
    generate_with(super::bank_gains::GAINS)
}

pub fn generate_with(gains: &[f32]) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut taken: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (cat, count, build) in PLAN {
        let words = nouns(cat);
        for v in 0..count {
            let mut prog = Program::default();
            build(&mut prog, v);
            finish(&mut prog, cat, v);
            let mut name = String::new();
            for t in 0..64 {
                let adj = ADJ[(v * 5 + cat * 11 + t) % 64];
                let noun = words[(v + t) % words.len()];
                let candidate = if cat == TEMPLATE {
                    ["Init Wavetable", "Init Waveform", "Init Particle", "Init Resonator", "Init Kernels", "Init Layers", "Init Split", "Init Arp"][v].to_string()
                } else if cat == PERC {
                    format!("{adj} {}", noun)
                } else {
                    format!("{adj} {noun}")
                };
                if !LEGACY.iter().any(|n| n.name.eq_ignore_ascii_case(&candidate)) && taken.insert(candidate.to_lowercase()) {
                    name = candidate;
                    break;
                }
            }
            out.push(Entry { name: Box::leak(name.into_boxed_str()), cat, program: prog });
        }
    }
    out
}


#[cfg(test)]
pub mod measure {
    use super::super::engine::Engine;
    use super::super::fft::fft;
    use super::super::arp::Arp;
    use super::super::patch::Patch;
    use super::super::presets::Program;

    pub struct M {
        pub peak: f32,
        /// RMS per 50 ms while the note is held (4 s).
        pub env: Vec<f32>,
        pub tail: f32,
        /// Fraction of spectral energy below 500 Hz and spectral centroid in Hz, mid-note.
        pub low_frac: f32,
        pub centroid: f32,
        pub secs_cpu: f64,
    }

    pub fn run(patch: &Patch, note: u8, hold_s: f32) -> M {
        run_prog(&Program { patch: *patch, ..Program::default() }, note, hold_s)
    }

    /// The whole program through the engine the way the app drives it, arpeggiator / sequencer included.
    pub fn run_prog(prog: &Program, note: u8, hold_s: f32) -> M {
        let patch = &prog.patch;
        let ap = prog.arp;
        let mut arp = Arp::new();
        let mut beat = 0.0f64;
        let per = 120.0 / 60.0 / 48000.0 * 480.0; // beats per 10 ms block at 120 bpm
        let mut drive = |e: &mut Engine, arp: &mut Arp, beat: &mut f64| {
            if ap.mode != 0 {
                for ev in arp.advance(&ap, *beat, *beat + per).iter() {
                    if ev.on {
                        e.note_on(patch, ev.note, ev.vel);
                    } else {
                        e.note_off(patch, ev.note);
                    }
                }
                e.ctl.step = arp.lane_out;
            }
        };
        let sr = 48000.0f32;
        let mut e = Engine::new(sr);
        let t0 = std::time::Instant::now();
        if ap.mode != 0 {
            arp.key_on(&ap, note, 0.8);
        } else {
            e.note_on(patch, note, 0.8);
        }
        let (mut l, mut r) = (vec![0.0f32; 480], vec![0.0f32; 480]);
        let mut env = Vec::new();
        let mut peak = 0.0f32;
        let mut mono: Vec<f32> = Vec::new();
        let blocks = (hold_s * 100.0) as usize; // 10 ms blocks
        let mut acc = 0.0f32;
        for b in 0..blocks {
            drive(&mut e, &mut arp, &mut beat);
            e.render(patch, 120.0, beat, &mut l, &mut r);
            beat += per;
            let mut s2 = 0.0;
            for k in 0..480 {
                let v = 0.5 * (l[k] + r[k]);
                s2 += v * v;
                peak = peak.max(l[k].abs()).max(r[k].abs());
                mono.push(v);
            }
            acc += s2 / 480.0;
            if b % 5 == 4 {
                env.push((acc / 5.0).sqrt());
                acc = 0.0;
            }
        }
        if ap.mode != 0 {
            arp.key_off(&ap, note);
        } else {
            e.note_off(patch, note);
        }
        let mut tail = 0.0f32;
        let rel_blocks = 700;
        let mut last = Vec::new();
        for b in 0..rel_blocks {
            drive(&mut e, &mut arp, &mut beat);
            e.render(patch, 120.0, beat, &mut l, &mut r);
            beat += per;
            if b >= rel_blocks - 50 {
                last.extend(l.iter().zip(r.iter()).map(|(a, b)| 0.5 * (a + b)));
            }
        }
        if !last.is_empty() {
            tail = (last.iter().map(|v| v * v).sum::<f32>() / last.len() as f32).sqrt();
        }
        let secs_cpu = t0.elapsed().as_secs_f64();
        // spectrum at 1.0 s .. 1.0 s + 8192 samples (or the end)
        let mi = env.iter().enumerate().fold((0, 0.0f32), |a, (i, &v)| if v > a.1 { (i, v) } else { a }).0;
        let start = (mi * 2400 + 480).min(mono.len().saturating_sub(8192));
        let mut re: Vec<f32> = mono[start..start + 8192].iter().enumerate().map(|(i, v)| v * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / 8192.0).cos())).collect();
        let mut im = vec![0.0; 8192];
        fft(&mut re, &mut im, false);
        let (mut tot, mut low, mut cen) = (1e-12f32, 0.0f32, 0.0f32);
        for k in 1..4096 {
            let p = re[k] * re[k] + im[k] * im[k];
            let f = k as f32 * sr / 8192.0;
            tot += p;
            cen += p * f;
            if f < 500.0 {
                low += p;
            }
        }
        M { peak, env, tail, low_frac: low / tot, centroid: cen / tot, secs_cpu }
    }

    /// Seconds until the held envelope first reaches 80% of its maximum.
    pub fn rise(m: &M) -> f32 {
        let mx = m.env.iter().cloned().fold(0.0, f32::max);
        m.env.iter().position(|&v| v >= 0.8 * mx).unwrap_or(0) as f32 * 0.05
    }
    /// Seconds after the maximum until the envelope falls below 10% of it (hold length if never).
    pub fn fall(m: &M) -> f32 {
        let (mi, mx) = m.env.iter().enumerate().fold((0, 0.0), |a, (i, &v)| if v > a.1 { (i, v) } else { a });
        m.env.iter().skip(mi).position(|&v| v < 0.1 * mx).map(|p| p as f32 * 0.05).unwrap_or(99.0)
    }
}

#[cfg(test)]
mod tests {
    use super::measure::*;
    use super::*;

    #[test]
    #[ignore]
    fn tune_gains() {
        let raw = presets_raw();
        let mut gains = vec![1.0f32; raw.len()];
        for round in 0..5 {
            let mut worst = 0.0f32;
            for (i, e) in raw.iter().enumerate() {
                let mut p = e.program;
                let left = apply_gain(&mut p.patch, gains[i]);
                let note = if e.cat == BASS { 36 } else { 60 };
                let m = run_prog(&p, note, 4.0);
                let err = (m.peak / 0.55 - 1.0).abs();
                worst = worst.max(err);
                gains[i] = (gains[i] * 0.55 / m.peak.max(1e-4)).clamp(0.05, 16.0);
                if round == 4 && (left > 1.02 || m.peak < 0.25 || m.peak > 0.9) {
                    println!("UNFIT {i} {} peak {:.2} left {:.2} gain {:.2}", e.name, m.peak, left, gains[i]);
                }
            }
            println!("round {round} worst error {worst:.2}");
        }
        let body: Vec<String> = gains.iter().map(|g| format!("{:.3}", g)).collect();
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/src/apps/tessera/bank_gains.rs"), format!("pub const GAINS: &[f32] = &[{}];\n", body.join(", "))).unwrap();
    }
}

#[cfg(test)]
mod sanity {
    use super::super::params::{encode, layout};
    use super::measure::*;
    use super::*;

    #[test]
    fn counts_names_and_fingerprints() {
        let b = presets();
        assert!(b.len() >= 300, "{}", b.len());
        for c in 0..CATEGORIES.len() {
            assert!(b.iter().filter(|e| e.cat == c).count() >= 6, "category {} has too few", CATEGORIES[c]);
        }
        let mut names: Vec<String> = b.iter().map(|e| e.name.to_lowercase()).collect();
        names.sort();
        let n = names.len();
        names.dedup();
        assert_eq!(names.len(), n, "duplicate names");
        let banned = ["waldorf", "iridium", "prism", "nave", "quantum", "blofeld", "moog", "roland", "korg", "yamaha", "oberheim", "sequential"];
        for e in b {
            let l = e.name.to_lowercase();
            assert!(!banned.iter().any(|w| l.contains(w)), "{}", e.name);
        }
        let lay = layout();
        let fp: Vec<Vec<f32>> = b
            .iter()
            .map(|e| {
                let mut v = lay.defaults();
                encode(&e.program, lay, &mut v);
                v
            })
            .collect();
        let mut worst = (f32::MAX, 0, 0);
        for i in 0..fp.len() {
            for j in 0..i {
                if b[i].cat == TEMPLATE || b[j].cat == TEMPLATE {
                    continue;
                }
                let d: f32 = fp[i].iter().zip(&fp[j]).map(|(a, b)| (a - b).abs()).sum();
                if d < worst.0 {
                    worst = (d, i, j);
                }
            }
        }
        let mut all: Vec<(f32, usize, usize)> = Vec::new();
        for i in 0..fp.len() {
            for j in 0..i {
                let d: f32 = fp[i].iter().zip(&fp[j]).map(|(a, b)| (a - b).abs()).sum();
                if d < 3.0 {
                    all.push((d, i, j));
                }
            }
        }
        all.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap());
        for (d, i, j) in all.iter().take(20) {
            println!("close {:.2} [{}] {} {} / [{}] {} {}", d, i, CATEGORIES[b[*i].cat], b[*i].name, j, CATEGORIES[b[*j].cat], b[*j].name);
        }
        println!("closest pair: {:.2} {} / {}", worst.0, b[worst.1].name, b[worst.2].name);
        assert!(worst.0 > 1.0, "near-duplicate presets {} / {} (distance {:.2})", b[worst.1].name, b[worst.2].name, worst.0);
    }

    #[test]
    fn measured_rules() {
        let mut bad: Vec<String> = Vec::new();
        let mut cpu: Vec<f64> = Vec::new();
        for (i, e) in presets().iter().enumerate() {
            let cat = CATEGORIES[e.cat];
            let note = if e.cat == BASS { 36 } else { 60 };
            let m = run_prog(&e.program, note, 4.0);
            cpu.push(m.secs_cpu);
            let mut fail = |why: String| bad.push(format!("{i:3} {cat:12} {:24} {why}", e.name));
            if !(m.peak > 0.25 && m.peak < 0.9) {
                fail(format!("peak {:.2}", m.peak));
            }
            if m.tail > 0.002 {
                fail(format!("tail {:.4}", m.tail));
            }
            let (rs, fl) = (rise(&m), fall(&m));
            // windowed means: reverb beating and slow LFOs make single 50 ms samples wobble
            let avg = |t0: f32, t1: f32| {
                let (a, b) = ((t0 / 0.05) as usize, ((t1 / 0.05) as usize).min(m.env.len()));
                m.env[a.min(b.saturating_sub(1))..b].iter().sum::<f32>() / (b.saturating_sub(a)).max(1) as f32
            };
            let early = avg(0.0, 0.2);
            let late = avg(2.5, 4.0);
            // smoothed maximum (0.25 s moving mean) so one beating peak does not set the reference
            let mx = (0..m.env.len().saturating_sub(5)).map(|k| m.env[k..k + 5].iter().sum::<f32>() / 5.0).fold(0.0, f32::max);
            match e.cat {
                BASS if !(m.low_frac > 0.8 && m.centroid < 400.0) => fail(format!("bass low {:.2} cen {:.0}", m.low_frac, m.centroid)),
                LEAD if !(fl > 3.5 && m.centroid > 150.0 && m.centroid < 3500.0) => fail(format!("lead fall {fl} cen {:.0}", m.centroid)),
                PAD if !(early < 0.6 * mx && late > 0.4 * mx) => fail(format!("pad env early {:.3} late {:.3} of {:.3}", early, late, mx)),
                PLUCK if !(fl < 2.0 && rs < 0.1) => fail(format!("pluck fall {fl} rise {rs}")),
                BELL if !(fl < 4.0 && rs < 0.35) => fail(format!("bell fall {fl} rise {rs}")),
                PERC if !(fl < 1.2 && rs < 0.1) => fail(format!("perc fall {fl}")),
                DRONE if !(late > 0.5 * mx) => fail(format!("drone does not sustain")),
                ORGAN if !(rs < 0.5 && late > 0.6 * mx) => fail(format!("organ rise {rs} late {late:.3} of {mx:.3}")),
                CHIP if !(rs < 0.25) => fail(format!("chip rise {rs}")),
                AMBIENT | SCAPE if !(early < 0.7 * mx && late > 0.3 * mx) => fail(format!("ambient env early {early:.3} late {late:.3} of {mx:.3}")),
                TEXT if !(late > 0.3 * mx) => fail(format!("texture does not sustain")),
                STRINGS | BRASS | CHOIR if !(late > 0.4 * mx) => fail(format!("section does not sustain")),
                _ => {}
            }
        }
        let worst = cpu.iter().cloned().fold(0.0, f64::max);
        let mean = cpu.iter().sum::<f64>() / cpu.len() as f64;
        println!("cpu (4s hold + 7s release, single note): worst {:.3}s mean {:.3}s", worst, mean);
        for b in &bad {
            println!("BAD {b}");
        }
        println!("{} violations", bad.len());
    }
}
