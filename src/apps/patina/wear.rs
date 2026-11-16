//! The wear engine: one [`Wear`] turns a clean mono signal into one of the forty characters of PATINA, each a
//! recipe of numbers ([`Vals`]) for the same chain of real blocks (`blocks.rs`). AGE slides every number of a
//! character from its mild value to its ruined one, so the ladder runs two ways: along the pads from a clean
//! tape to a collapse, and along AGE inside each character.
//!
//! The chain, in order (a stage whose numbers are neutral is skipped and costs nothing):
//!  1. a presence gate: noise only lives while the input has sounded in the last two seconds, so an effect with
//!     nothing patched stays silent
//!  2. input band limit (high-pass, then a 4th-order low-pass that erase and underwater sweep)
//!  3. the tape path: a delay line read with wow, flutter, drift, melt, a chew (random slowdown with a catch-up) and
//!     a loop of the last 60 to 100 ms (a tape caught in the machine)
//!  4. a pitch shifter for battery sag and underwater
//!  5. head bump, an HF dip, an air shelf, then tape saturation
//!  6. bit depth and sample rate (zero-order hold, aliasing on purpose), the rattle of a broken speaker, a
//!     feedback comb for a tin, music-box resonators, a ghost (a quiet reversed copy and a print-through echo),
//!     dust grains that follow the signal, resonant whistles
//!  7. noise (hiss, hum, rumble, crackle, a stray tone, head-switch bursts, a squelch tail, a pulse hash) added
//!     before or after a compander, dropouts on the signal
//!  8. the speaker band limit and a last soft limit
//!
//! Real-time rules: everything is allocated in `new`; `process` has no locks, no allocation and no panics; every
//! state is flushed; the output is finite and never beyond 1.4.

use super::blocks::*;

macro_rules! vals {
    ($($f:ident: $d:expr, $g:expr;)*) => {
        /// One character at one age: every number its chain reads. Neutral values leave a stage out.
        #[derive(Clone, Copy, Debug)]
        pub struct Vals { $(pub $f: f32,)* }
        pub const NEUTRAL: Vals = Vals { $($f: $d,)* };
        impl Vals {
            /// `t` of the way from `self` to `o` (frequencies geometrically, the rest linearly).
            pub fn mix(&self, o: &Vals, t: f32) -> Vals {
                Vals { $($f: if $g { geo(self.$f, o.$f, t) } else { self.$f + (o.$f - self.$f) * t },)* }
            }
            fn slew(&mut self, to: &Vals, a: f32) { $({ let dl = to.$f - self.$f; if dl.abs() < 1.0e-6 * (1.0 + to.$f.abs()) { self.$f = to.$f; } else { self.$f += dl * a; } })* }
            /// Every field with its name (for the docs and the tests).
            pub fn fields(&self) -> Vec<(&'static str, f32)> { vec![$((stringify!($f), self.$f),)*] }
        }
    };
}

fn geo(a: f32, b: f32, t: f32) -> f32 {
    if a > 0.0 && b > 0.0 { a * (b / a).powf(t) } else { a + (b - a) * t }
}

vals! {
    hiss_db: -120.0, false;   // tape or surface hiss, dB (-120 off)
    hiss_col: 0.0, false;     // -1 bright, 0 white, 1 pink
    hum_db: -120.0, false;    // 50 Hz mains and its harmonics
    rumble_db: -120.0, false; // very low noise (a motor, a road, a turntable)
    wow: 0.0, false;          // slow speed error, peak fraction of pitch
    wow_hz: 0.8, false;
    flutter: 0.0, false;      // fast speed error
    flutter_hz: 9.0, false;
    drift: 0.0, false;        // slow random speed error
    hp: 10.0, true;           // input band limit, Hz
    lp: 20000.0, true;
    lp_q: 0.0, false;         // 0 = flat 4th-order, otherwise a resonant 2nd-order low-pass of this Q
    shp: 10.0, true;          // speaker band limit, Hz
    slp: 20000.0, true;
    bump_db: 0.0, false;      // head bump
    bump_hz: 80.0, false;
    dip_db: 0.0, false;       // azimuth-style HF dip
    dip_hz: 6500.0, false;
    air_db: 0.0, false;       // high shelf at 8 kHz
    drive: 0.0, false;        // tape saturation
    crackle: 0.0, false;      // clicks per second
    pops: 0.0, false;         // pops per second
    click_db: -30.0, false;
    dropout: 0.0, false;      // dropouts per second
    dropout_depth: 0.8, false;
    dropout_ms: 30.0, false;
    bits: 16.0, false;
    rate: 48000.0, true;      // Hz; at or above the sample rate it is off
    rate_wob: 0.0, false;     // random wobble of that rate, fraction
    comp: 0.0, false;         // compander amount
    pump: 0.0, false;         // 1: noise goes in before the compander (it breathes)
    tone_db: -120.0, false;   // a stray tone: a whine, a heterodyne, a station
    tone_hz: 1000.0, true;
    tone_wander: 0.0, false;
    burst_hz: 0.0, false;     // head-switch bursts per second
    burst_db: -120.0, false;
    comb_ms: 1.0, false;      // a feedback comb (a cavity)
    comb_fb: 0.0, false;
    comb_mix: 0.0, false;
    chime: 0.0, false;        // music-box resonators
    hash_db: -120.0, false;   // one-bit pulse noise that follows the signal
    hash_hz: 4000.0, true;
    sag: 0.0, false;          // a dying battery: pitch and gain sink over fourteen seconds
    chew: 0.0, false;         // random slowdowns per second
    stutter: 0.0, false;      // loops of the last 60 to 100 ms per second
    erase: 0.0, false;        // treble leaves and returns
    ghost: 0.0, false;        // a quiet reversed copy and a print-through echo
    melt: 0.0, false;         // wow and flutter grow the longer it plays (multiplier at full)
    whistle: 0.0, false;      // resonant whistles per second
    rattle: 0.0, false;       // a broken speaker
    dust: 0.0, false;         // grains that follow the signal's level
    squelch: -120.0, false;   // a noise tail when the signal stops, dB
    swell: 0.0, false;        // noise swells and stray tones come and go
    fade: 0.0, false;         // the signal fades in and out
    wob: 0.0, false;          // octaves of slow low-pass wobble
    wob_hz: 0.3, false;
    shift: 0.0, false;        // a steady pitch change, fraction (-0.05 = 5 % down)
}

/// One of the forty characters: a name, what it models, and its mild and ruined numbers.
pub struct Char {
    pub name: &'static str,
    pub models: &'static str,
    pub lo: Vals,
    pub hi: Vals,
}

macro_rules! v {
    ($($f:ident: $x:expr),* $(,)?) => { Vals { $($f: $x,)* ..NEUTRAL } };
}

pub const NCH: usize = 40;
pub const PER_BANK: usize = 8;
pub const BANKS: [&str; 5] = ["CLEAN-ISH", "LO-FI", "VIDEO + TOY", "WEIRD", "RUIN"];

pub fn bank_of(ch: usize) -> usize {
    ch.min(NCH - 1) / PER_BANK
}

pub static CHARS: [Char; NCH] = [
    // ---- bank 1: clean-ish, hi-fi to gentle ----
    Char { name: "STUDIO", models: "a good tape machine at full tilt: a little saturation, a slight head bump, a trace of hiss",
        lo: v! { hiss_db: -84.0, drive: 0.15, bump_db: 1.0, bump_hz: 70.0, wow: 0.0001 },
        hi: v! { hiss_db: -66.0, drive: 0.5, bump_db: 2.5, bump_hz: 70.0, wow: 0.0006, flutter: 0.0003, lp: 17000.0, hp: 25.0 } },
    Char { name: "REEL 15", models: "a reel to reel at 15 inches a second: soft saturation, hiss, head bump, a gentle loss of treble",
        lo: v! { hiss_db: -76.0, hiss_col: -0.1, drive: 0.35, bump_db: 2.0, bump_hz: 65.0, wow: 0.0004, wow_hz: 0.6, flutter: 0.0003, lp: 19000.0 },
        hi: v! { hiss_db: -58.0, drive: 0.9, bump_db: 3.5, bump_hz: 65.0, wow: 0.0014, flutter: 0.0008, lp: 14000.0, hp: 30.0 } },
    Char { name: "REEL 7", models: "a reel to reel at 7.5 inches a second: more hiss, audible wow, treble rolled off, a fatter bump",
        lo: v! { hiss_db: -66.0, hiss_col: -0.1, drive: 0.55, bump_db: 3.0, bump_hz: 90.0, wow: 0.0012, flutter: 0.0008, flutter_hz: 7.0, lp: 13000.0, hp: 35.0 },
        hi: v! { hiss_db: -50.0, drive: 1.1, bump_db: 4.5, bump_hz: 90.0, wow: 0.003, flutter: 0.0018, flutter_hz: 7.0, lp: 8500.0, hp: 45.0, dropout: 0.1, dropout_depth: 0.4, dropout_ms: 20.0 } },
    Char { name: "CHROME", models: "a good cassette on chrome tape: bright hiss, small wow and flutter, a faint dip in the top",
        lo: v! { hiss_db: -60.0, hiss_col: -0.3, drive: 0.4, wow: 0.0016, wow_hz: 1.2, flutter: 0.001, flutter_hz: 11.0, lp: 15000.0, hp: 40.0, dip_db: -1.5, dip_hz: 8000.0 },
        hi: v! { hiss_db: -48.0, hiss_col: -0.4, drive: 0.9, wow: 0.0035, wow_hz: 1.2, flutter: 0.002, flutter_hz: 11.0, lp: 11000.0, hp: 50.0, dip_db: -4.0, dip_hz: 7500.0, dropout: 0.05, dropout_depth: 0.4, dropout_ms: 15.0 } },
    Char { name: "CASSETTE", models: "an everyday cassette: loud hiss, wow and flutter, an azimuth-style dip in the treble, now and then a dropout",
        lo: v! { hiss_db: -52.0, hiss_col: -0.4, drive: 0.7, wow: 0.003, wow_hz: 1.1, flutter: 0.0016, flutter_hz: 10.0, lp: 11000.0, hp: 50.0, dip_db: -3.0, dip_hz: 7000.0, dropout: 0.15, dropout_depth: 0.5, dropout_ms: 15.0 },
        hi: v! { hiss_db: -42.0, hiss_col: -0.4, drive: 1.3, wow: 0.006, wow_hz: 1.1, flutter: 0.003, flutter_hz: 10.0, lp: 7500.0, hp: 80.0, dip_db: -7.0, dip_hz: 6000.0, dropout: 0.6, dropout_depth: 0.7, dropout_ms: 20.0 } },
    Char { name: "VINYL", models: "a record: crackle and pops, surface hiss, rumble from the turntable, a slow wobble once a turn",
        lo: v! { hiss_db: -64.0, hiss_col: 0.2, crackle: 6.0, pops: 0.5, click_db: -28.0, rumble_db: -54.0, wow: 0.0008, wow_hz: 0.555, drive: 0.2, lp: 17000.0, hp: 30.0 },
        hi: v! { hiss_db: -48.0, hiss_col: 0.2, crackle: 70.0, pops: 3.0, click_db: -20.0, rumble_db: -40.0, wow: 0.003, wow_hz: 0.555, drive: 0.6, lp: 10000.0, hp: 40.0 } },
    Char { name: "RADIO", models: "a broadcast signal: a band-limited voice and music squeezed by a compressor, a little static",
        lo: v! { hp: 150.0, lp: 7500.0, comp: 0.35, drive: 0.3, hiss_db: -64.0, hiss_col: 0.4 },
        hi: v! { hp: 300.0, lp: 3800.0, comp: 0.9, drive: 0.9, hiss_db: -44.0, hiss_col: 0.4, crackle: 4.0, click_db: -26.0 } },
    Char { name: "CAR", models: "a car stereo: a loudness curve with big bass and bright top, a compressor, road rumble and a tired speaker",
        lo: v! { bump_db: 4.0, bump_hz: 70.0, air_db: 2.0, comp: 0.3, rumble_db: -52.0, hiss_db: -72.0, hiss_col: 1.0, drive: 0.3, lp: 16000.0 },
        hi: v! { bump_db: 8.0, bump_hz: 70.0, air_db: 5.0, comp: 0.7, rumble_db: -34.0, hiss_db: -50.0, hiss_col: 1.0, drive: 1.0, lp: 9000.0, hp: 50.0, shp: 90.0, slp: 9000.0 } },
    // ---- bank 2: lo-fi ----
    Char { name: "WORN", models: "a cassette played a thousand times: dull, wobbly, hissy, with frequent dropouts",
        lo: v! { hiss_db: -46.0, hiss_col: -0.3, wow: 0.007, wow_hz: 0.9, flutter: 0.004, flutter_hz: 10.0, lp: 7000.0, hp: 100.0, dip_db: -6.0, dip_hz: 5500.0, dropout: 0.6, dropout_depth: 0.6, dropout_ms: 25.0, drive: 1.0 },
        hi: v! { hiss_db: -34.0, hiss_col: -0.3, wow: 0.016, wow_hz: 0.9, flutter: 0.008, flutter_hz: 10.0, drift: 0.004, lp: 3800.0, hp: 180.0, dip_db: -10.0, dip_hz: 4500.0, dropout: 2.5, dropout_depth: 0.9, dropout_ms: 35.0, drive: 1.8 } },
    Char { name: "8-BIT", models: "an early sampler: bit reduction and a held sample rate with no anti-alias filter, so it aliases",
        lo: v! { bits: 9.0, rate: 24000.0, slp: 12000.0, hiss_db: -84.0 },
        hi: v! { bits: 3.5, rate: 4500.0, slp: 4000.0, hiss_db: -66.0 } },
    Char { name: "PHONE", models: "a telephone line: a 300 to 3400 Hz band, clipping, crackle, hum, and at the end a digital grit",
        lo: v! { hp: 300.0, lp: 3400.0, drive: 1.3, crackle: 1.0, click_db: -34.0, hiss_db: -64.0, hum_db: -70.0, comp: 0.3 },
        hi: v! { hp: 450.0, lp: 2600.0, drive: 3.0, crackle: 14.0, click_db: -22.0, hiss_db: -44.0, hum_db: -48.0, comp: 0.5, dropout: 0.3, dropout_depth: 0.8, dropout_ms: 40.0, bits: 10.0, rate: 8000.0 } },
    Char { name: "AM RADIO", models: "an AM set: a narrow band, a heterodyne whine from a neighbouring station, static and fading",
        lo: v! { hp: 120.0, lp: 5000.0, hiss_db: -62.0, hiss_col: 0.6, tone_db: -54.0, tone_hz: 3200.0, tone_wander: 0.02, comp: 0.4, crackle: 1.0, click_db: -30.0, fade: 0.1 },
        hi: v! { hp: 250.0, lp: 3000.0, hiss_db: -42.0, hiss_col: 0.7, tone_db: -34.0, tone_hz: 4200.0, tone_wander: 0.12, comp: 0.8, drive: 0.8, crackle: 10.0, click_db: -24.0, fade: 0.5 } },
    Char { name: "SHORTWAVE", models: "a distant station: a drifting carrier, deep fading, atmospherics, a sweeping low-pass",
        lo: v! { hp: 200.0, lp: 4500.0, hiss_db: -56.0, hiss_col: 0.5, tone_db: -50.0, tone_hz: 1200.0, tone_wander: 0.3, fade: 0.35, drift: 0.002, crackle: 3.0, pops: 0.3, click_db: -26.0 },
        hi: v! { hp: 300.0, lp: 3000.0, hiss_db: -38.0, hiss_col: 0.5, tone_db: -30.0, tone_hz: 1200.0, tone_wander: 0.9, fade: 0.85, drift: 0.01, crackle: 25.0, pops: 2.0, click_db: -20.0, wob: 0.6, wob_hz: 0.2, comp: 0.5 } },
    Char { name: "ANSWERING", models: "an answering machine's micro cassette: narrow, wobbly, hum from the motor, now and then a dropout",
        lo: v! { hp: 250.0, lp: 4200.0, hiss_db: -50.0, hiss_col: -0.2, wow: 0.008, wow_hz: 1.1, flutter: 0.005, drive: 1.0, comp: 0.3, dropout: 0.2, dropout_depth: 0.7, dropout_ms: 25.0, hum_db: -64.0 },
        hi: v! { hp: 400.0, lp: 2600.0, hiss_db: -36.0, hiss_col: -0.2, wow: 0.02, wow_hz: 1.1, flutter: 0.012, drive: 1.8, comp: 0.5, dropout: 1.5, dropout_depth: 0.9, dropout_ms: 35.0, hum_db: -46.0, bits: 11.0, rate: 11025.0 } },
    Char { name: "TIN", models: "a speaker in a biscuit tin: a short feedback comb for the cavity, a thin small-speaker band",
        lo: v! { shp: 200.0, slp: 6500.0, comb_ms: 0.9, comb_fb: 0.5, comb_mix: 0.5, drive: 0.6 },
        hi: v! { shp: 350.0, slp: 3500.0, comb_ms: 1.4, comb_fb: 0.82, comb_mix: 0.85, drive: 1.5, hiss_db: -62.0 } },
    Char { name: "OLD TV", models: "the speaker of an old television: a small-cone band, mains buzz, a compressed boxy sound",
        lo: v! { shp: 140.0, slp: 7500.0, hum_db: -56.0, drive: 0.5, comp: 0.2, hiss_db: -76.0, hiss_col: 0.3 },
        hi: v! { shp: 260.0, slp: 4200.0, hum_db: -30.0, drive: 1.6, comp: 0.5, hiss_db: -56.0, hiss_col: 0.3, crackle: 3.0, click_db: -28.0, bump_db: 5.0, bump_hz: 400.0 } },
    // ---- bank 3: video tape and toys ----
    Char { name: "VIDEO", models: "a video tape's audio track: pitch wobbling with the picture, a head-switch tick, a few dropouts",
        lo: v! { wow: 0.002, wow_hz: 1.3, flutter: 0.003, flutter_hz: 15.0, drift: 0.003, hiss_db: -58.0, hiss_col: 0.2, burst_hz: 50.0, burst_db: -54.0, lp: 13000.0, hp: 40.0, drive: 0.4, dropout: 0.1, dropout_depth: 0.5, dropout_ms: 8.0 },
        hi: v! { wow: 0.006, wow_hz: 1.3, flutter: 0.01, flutter_hz: 15.0, drift: 0.01, hiss_db: -44.0, hiss_col: 0.2, burst_hz: 50.0, burst_db: -38.0, lp: 7500.0, hp: 60.0, drive: 0.9, dropout: 1.2, dropout_depth: 0.8, dropout_ms: 12.0 } },
    Char { name: "WORN VIDEO", models: "a video tape copied too many times: loose pitch, loud head-switch noise, long dropouts",
        lo: v! { wow: 0.008, wow_hz: 1.0, flutter: 0.008, flutter_hz: 15.0, drift: 0.008, hiss_db: -46.0, burst_hz: 50.0, burst_db: -40.0, dropout: 1.0, dropout_depth: 0.8, dropout_ms: 15.0, lp: 8000.0, hp: 80.0, drive: 1.0 },
        hi: v! { wow: 0.02, wow_hz: 1.0, flutter: 0.02, flutter_hz: 15.0, drift: 0.02, hiss_db: -34.0, burst_hz: 50.0, burst_db: -28.0, dropout: 4.0, dropout_depth: 0.95, dropout_ms: 25.0, lp: 4500.0, hp: 120.0, drive: 1.8 } },
    Char { name: "TOY KEYS", models: "a toy keyboard: a tiny speaker, four-bit sound at a low rate with its aliasing",
        lo: v! { shp: 350.0, slp: 7000.0, bits: 6.0, rate: 16000.0, drive: 0.8, hiss_db: -76.0 },
        hi: v! { shp: 600.0, slp: 3500.0, bits: 4.0, rate: 7000.0, drive: 2.0, hiss_db: -60.0 } },
    Char { name: "TALKER", models: "a talking toy: the playback speed wanders and the sample rate wobbles with it",
        lo: v! { bits: 8.0, rate: 12000.0, rate_wob: 0.1, wow: 0.01, wow_hz: 2.0, slp: 4500.0, shp: 300.0, drive: 1.0, hiss_db: -64.0 },
        hi: v! { bits: 5.0, rate: 7000.0, rate_wob: 0.5, wow: 0.04, wow_hz: 3.5, flutter: 0.02, slp: 3000.0, shp: 500.0, drive: 2.0, hiss_db: -50.0 } },
    Char { name: "MUSIC BOX", models: "a music box: resonant metal bars ring along with the sound, a cranked, slightly uneven speed",
        lo: v! { chime: 0.5, hp: 300.0, lp: 9000.0, wow: 0.002, wow_hz: 0.5, drive: 0.3 },
        hi: v! { chime: 1.6, hp: 700.0, lp: 6000.0, wow: 0.008, wow_hz: 0.5, flutter: 0.004, flutter_hz: 6.0, hiss_db: -60.0, comb_ms: 0.5, comb_fb: 0.3, comb_mix: 0.2 } },
    Char { name: "HANDHELD", models: "a handheld game console: one-bit pulse noise that rides the sound, a low bit depth and rate",
        lo: v! { hash_db: -46.0, hash_hz: 4000.0, bits: 8.0, rate: 22000.0, slp: 9000.0, shp: 200.0, drive: 0.6 },
        hi: v! { hash_db: -28.0, hash_hz: 7000.0, bits: 4.0, rate: 8000.0, slp: 4000.0, shp: 400.0, drive: 1.4 } },
    Char { name: "DYING", models: "a toy with a dying battery: pitch and level sink over fourteen seconds, then it is swapped and starts again",
        lo: v! { sag: 0.5, hiss_db: -70.0, drive: 0.5, shp: 200.0, slp: 8000.0 },
        hi: v! { sag: 1.0, hiss_db: -50.0, drive: 1.5, shp: 300.0, slp: 3500.0, bits: 7.0, rate: 12000.0 } },
    Char { name: "WALKIE", models: "a cheap walkie-talkie: a narrow voice band, compander pumping, a squelch tail when the signal stops",
        lo: v! { hp: 300.0, lp: 3200.0, comp: 0.5, squelch: -34.0, hiss_db: -60.0, hiss_col: 0.5, drive: 1.0 },
        hi: v! { hp: 400.0, lp: 2600.0, comp: 1.0, pump: 1.0, squelch: -22.0, hiss_db: -40.0, hiss_col: 0.5, crackle: 6.0, click_db: -26.0, dropout: 0.5, dropout_depth: 0.9, dropout_ms: 30.0, bits: 9.0, rate: 9000.0, drive: 2.0 } },
    // ---- bank 4: weird ----
    Char { name: "CHEW", models: "a tape chewed by the machine: random slowdowns and pitch dives that catch up again",
        lo: v! { chew: 0.15, wow: 0.003, wow_hz: 1.0, flutter: 0.002, hiss_db: -56.0, drive: 0.6, lp: 12000.0, hp: 50.0 },
        hi: v! { chew: 1.2, wow: 0.01, wow_hz: 1.0, flutter: 0.006, hiss_db: -44.0, drive: 1.2, lp: 7500.0, hp: 80.0, dropout: 0.5, dropout_depth: 0.6, dropout_ms: 20.0 } },
    Char { name: "EATEN", models: "a tape eaten by the machine: the last tenth of a second loops and stutters until the tape frees itself",
        lo: v! { stutter: 0.12, chew: 0.05, hiss_db: -60.0, drive: 0.5 },
        hi: v! { stutter: 1.0, chew: 0.3, wow: 0.008, hiss_db: -46.0, lp: 7000.0, drive: 1.3, dropout: 0.5, dropout_depth: 0.7, dropout_ms: 20.0 } },
    Char { name: "ERASE", models: "a tape passing a magnet: the treble drains away and slowly returns, over and over",
        lo: v! { erase: 0.35, hiss_db: -62.0, wow: 0.002, drive: 0.4 },
        hi: v! { erase: 1.0, hiss_db: -46.0, wow: 0.006, drive: 0.9 } },
    Char { name: "UNDERWATER", models: "a tape at the bottom of a tank: a dark moving low-pass, a heavy slow wobble, a lowered pitch",
        lo: v! { lp: 2800.0, lp_q: 0.9, wob: 0.6, wob_hz: 0.25, wow: 0.005, wow_hz: 0.35, shift: -0.02, hiss_db: -66.0, hiss_col: 1.0 },
        hi: v! { lp: 600.0, lp_q: 2.5, wob: 1.4, wob_hz: 0.4, wow: 0.02, wow_hz: 0.3, shift: -0.07, hiss_db: -50.0, hiss_col: 1.0, drive: 0.5 } },
    Char { name: "GHOST", models: "print-through: a quiet backwards copy of the sound and a faint echo behind it, like layers of tape bleeding",
        lo: v! { ghost: 0.25, hiss_db: -66.0, wow: 0.001 },
        hi: v! { ghost: 0.9, hiss_db: -52.0, wow: 0.004, lp: 9000.0, drive: 0.5 } },
    Char { name: "MELT", models: "a tape left in the sun: wow and flutter grow the longer it plays, up to a loose sway",
        lo: v! { melt: 2.0, wow: 0.002, wow_hz: 0.7, flutter: 0.001, hiss_db: -62.0, drive: 0.5 },
        hi: v! { melt: 10.0, wow: 0.004, wow_hz: 0.7, flutter: 0.003, drift: 0.006, hiss_db: -48.0, drive: 1.1, lp: 8000.0 } },
    Char { name: "BETWEEN", models: "a radio between stations: noise swells, stray tones drift in and out, the voice fades",
        lo: v! { swell: 0.35, tone_db: -58.0, tone_hz: 900.0, tone_wander: 0.15, hiss_db: -56.0, hiss_col: 0.3, fade: 0.25, hp: 120.0, lp: 7000.0 },
        hi: v! { swell: 1.0, tone_db: -32.0, tone_hz: 1800.0, tone_wander: 0.8, hiss_db: -34.0, hiss_col: 0.4, fade: 0.8, crackle: 8.0, click_db: -26.0, comp: 0.6, pump: 1.0, hp: 200.0, lp: 4500.0 } },
    Char { name: "HAUNTED", models: "something in the machine: resonant whistles sweep through the sound at random",
        lo: v! { whistle: 0.15, hiss_db: -64.0, lp: 10000.0, wow: 0.002 },
        hi: v! { whistle: 0.9, hiss_db: -52.0, wow: 0.006, lp: 6000.0, hp: 100.0, drift: 0.004 } },
    // ---- bank 5: ruin ----
    Char { name: "BROKEN", models: "a torn speaker cone: a fast random clip, a buzzing rattle, a thin box of a sound",
        lo: v! { rattle: 0.3, shp: 200.0, slp: 9000.0, drive: 0.8 },
        hi: v! { rattle: 1.0, shp: 500.0, slp: 4500.0, drive: 2.5, crackle: 10.0, click_db: -22.0 } },
    Char { name: "DUST", models: "dust in the gears: grains of crackle whose density follows how loud the sound is",
        lo: v! { dust: 0.25, hiss_db: -70.0 },
        hi: v! { dust: 1.0, hiss_db: -56.0, crackle: 20.0, click_db: -26.0 } },
    Char { name: "BLOWN", models: "tape pushed far past its limit: heavy saturation, flattened and fuzzy",
        lo: v! { drive: 3.0, bump_db: 3.0, hiss_db: -64.0, hp: 60.0, lp: 9000.0 },
        hi: v! { drive: 12.0, bump_db: 4.0, hiss_db: -48.0, crackle: 4.0, lp: 5500.0, hp: 120.0 } },
    Char { name: "SHRED", models: "a shredded recording: a wandering sample rate, small bit depth, slowdowns and loops",
        lo: v! { bits: 10.0, rate: 16000.0, rate_wob: 0.5, chew: 0.3, stutter: 0.1, wow: 0.01, hiss_db: -56.0 },
        hi: v! { bits: 5.0, rate: 5000.0, rate_wob: 1.2, chew: 1.5, stutter: 1.2, wow: 0.03, flutter: 0.02, hiss_db: -42.0, dropout: 2.0, dropout_depth: 0.9, dropout_ms: 25.0 } },
    Char { name: "BURIED", models: "a recording dug up from the ground: dark, crushed, hissing, with long dropouts",
        lo: v! { lp: 1800.0, hp: 120.0, bits: 9.0, rate: 12000.0, hiss_db: -48.0, drive: 1.2, wob: 0.3, wob_hz: 0.2 },
        hi: v! { lp: 480.0, hp: 250.0, bits: 4.0, rate: 5000.0, hiss_db: -34.0, drive: 2.5, dropout: 1.0, dropout_depth: 1.0, dropout_ms: 60.0, wob: 1.0, wob_hz: 0.2 } },
    Char { name: "LOSS", models: "a signal on its way out: long dropouts, swells of noise, a ticking head switch, a fading voice",
        lo: v! { dropout: 1.5, dropout_depth: 0.8, dropout_ms: 40.0, hiss_db: -56.0, fade: 0.3, swell: 0.2 },
        hi: v! { dropout: 6.0, dropout_depth: 1.0, dropout_ms: 120.0, hiss_db: -36.0, fade: 1.0, swell: 1.0, burst_hz: 7.0, burst_db: -30.0, bits: 8.0, rate: 14000.0 } },
    Char { name: "WARBLE", models: "a vibrato far past any machine: pitch swinging by several per cent, fast and slow at once",
        lo: v! { wow: 0.02, wow_hz: 3.0, flutter: 0.01, flutter_hz: 6.0, drift: 0.01, hiss_db: -64.0 },
        hi: v! { wow: 0.09, wow_hz: 4.5, flutter: 0.06, flutter_hz: 11.0, drift: 0.06, hiss_db: -50.0 } },
    Char { name: "COLLAPSE", models: "everything at once: speed error, crush, dropouts, chew, loops, rattle, a dying pitch, whistles and noise",
        lo: v! { wow: 0.01, flutter: 0.008, hiss_db: -50.0, drive: 1.5, bits: 10.0, rate: 16000.0, dropout: 1.0, dropout_depth: 0.8, chew: 0.3, crackle: 10.0, lp: 8000.0, hp: 80.0, sag: 0.4, melt: 6.0 },
        hi: v! { wow: 0.05, flutter: 0.04, drift: 0.03, hiss_db: -30.0, drive: 4.0, bits: 3.5, rate: 4000.0, dropout: 8.0, dropout_depth: 1.0, dropout_ms: 60.0, chew: 2.0, stutter: 0.8, crackle: 80.0, pops: 6.0, rattle: 0.6, swell: 0.8, tone_db: -30.0, tone_hz: 700.0, whistle: 0.6, sag: 1.0, melt: 10.0, lp: 2200.0, hp: 200.0, shp: 150.0, slp: 2800.0, erase: 0.8, hum_db: -40.0, dust: 0.5 } },
];

/// The wet path's own latency in samples: the dry signal is delayed by the same amount before they are mixed.
pub const BASE_DELAY: usize = 40;
const LINE: usize = 16384;
const CTL: usize = 64;
const GRAINS: usize = 8;

#[derive(Clone, Copy, Default)]
struct Grain {
    left: u32,
    total: u32,
    ph: f32,
    inc: f32,
    amp: f32,
}

#[derive(Clone, Copy, Default)]
struct Whistle {
    left: u32,
    total: u32,
    f0: f32,
    f1: f32,
}

pub struct Wear {
    rng: Rng,
    primed: bool,
    cur: Vals,
    tgt: Vals,
    noise: f32,
    wowk: f32,
    sr: f32,
    ctl: usize,
    // presence
    alive_left: u32,
    alive_g: f32,
    env_in: Follower,
    env_slow: Follower,
    // filters
    prehp: Biquad,
    prelp: [Biquad; 2],
    posthp: Biquad,
    postlp: Biquad,
    bump: Biquad,
    dip: Biquad,
    air: Biquad,
    // tape path
    line: DelayLine,
    wf: WowFlutter,
    melt_t: f32,
    chew_off: f32,
    chew_target: f32,
    chew_left: u32,
    loop_on: bool,
    loop_len: u32,
    loop_pos: u32,
    loop_left: u32,
    loop_g: f32,
    shifter: Shifter,
    shift_g: f32,
    sag_t: f32,
    erase_ph: f32,
    wob_ph: f32,
    // character stages
    crush: Crusher,
    rate_w: Wander,
    comp: Compander,
    drop: Dropout,
    crackle: Crackle,
    comb: DelayLine,
    comb_lp: OnePole,
    chime: [Biquad; 3],
    rev: Reverser,
    rattle_w: Wander,
    rattle_ph: f32,
    grains: [Grain; GRAINS],
    whistle: Whistle,
    whistle_bp: Biquad,
    // noise
    pink: Pink,
    prev_w: f32,
    hum_ph: f32,
    rumble: [OnePole; 2],
    tone_ph: f32,
    tone_w: Wander,
    swell_w: Wander,
    tone_env_w: Wander,
    fade_w: Wander,
    burst_ph: f32,
    burst_left: u32,
    squelch_armed: bool,
    squelch_left: u32,
    squelch_bp: [OnePole; 2],
    hash: Lfsr,
    off_first: f32,
    off_last: f32,
    /// How fast the tape ran over the last block (1 is right; wow and flutter make it wander, a chew dips it).
    pub speed: f32,
    // derived at control rate
    d: Derived,
}

#[derive(Clone, Copy, Default)]
struct Derived {
    hiss: f32,
    hum: f32,
    rumble: f32,
    clicks: f32,
    pops: f32,
    click_amp: f32,
    tone: f32,
    burst: f32,
    squelch: f32,
    hash: f32,
    ratio: f32,
    wow: f32,
    flutter: f32,
    drift: f32,
    shift_ratio: f32,
    sag_gain: f32,
    prehp_on: bool,
    prelp_on: bool,
    posthp_on: bool,
    postlp_on: bool,
    bump_on: bool,
    dip_on: bool,
    air_on: bool,
}

impl Wear {
    pub fn new(seed: u32) -> Self {
        let mut s = Wear {
            rng: Rng::new(seed),
            primed: false,
            cur: NEUTRAL,
            tgt: NEUTRAL,
            noise: 1.0,
            wowk: 1.0,
            sr: 48_000.0,
            ctl: 0,
            alive_left: 0,
            alive_g: 0.0,
            env_in: Follower::default(),
            env_slow: Follower::default(),
            prehp: Biquad::default(),
            prelp: [Biquad::default(), Biquad::default()],
            posthp: Biquad::default(),
            postlp: Biquad::default(),
            bump: Biquad::default(),
            dip: Biquad::default(),
            air: Biquad::default(),
            line: DelayLine::new(LINE),
            wf: WowFlutter::default(),
            melt_t: 0.0,
            chew_off: 0.0,
            chew_target: 0.0,
            chew_left: 0,
            loop_on: false,
            loop_len: 4000,
            loop_pos: 0,
            loop_left: 0,
            loop_g: 0.0,
            shifter: Shifter::new(),
            shift_g: 0.0,
            sag_t: 0.0,
            erase_ph: 0.0,
            wob_ph: 0.0,
            crush: Crusher::default(),
            rate_w: Wander::default(),
            comp: Compander::default(),
            drop: Dropout::default(),
            crackle: Crackle::default(),
            comb: DelayLine::new(4096),
            comb_lp: OnePole::default(),
            chime: [Biquad::default(), Biquad::default(), Biquad::default()],
            rev: Reverser::new(),
            rattle_w: Wander::default(),
            rattle_ph: 0.0,
            grains: [Grain::default(); GRAINS],
            whistle: Whistle::default(),
            whistle_bp: Biquad::default(),
            pink: Pink::default(),
            prev_w: 0.0,
            hum_ph: 0.0,
            rumble: [OnePole::default(), OnePole::default()],
            tone_ph: 0.0,
            tone_w: Wander::default(),
            swell_w: Wander::default(),
            tone_env_w: Wander::default(),
            fade_w: Wander::default(),
            burst_ph: 0.0,
            burst_left: 0,
            squelch_armed: false,
            squelch_left: 0,
            squelch_bp: [OnePole::default(), OnePole::default()],
            hash: Lfsr::default(),
            off_first: 0.0,
            off_last: 0.0,
            speed: 1.0,
            d: Derived::default(),
        };
        s.d.ratio = 1.0;
        s.d.shift_ratio = 1.0;
        s.d.sag_gain = 1.0;
        s
    }

    /// Chooses the character and the three global amounts. AGE 0..1 mild to ruined, NOISE and WOW scale every noise
    /// source and every speed error (1 is as designed, 0 is none, 2 is double). Nothing allocates.
    pub fn set(&mut self, ch: usize, age: f32, noise: f32, wow: f32) {
        let c = &CHARS[ch.min(NCH - 1)];
        let age = if age.is_finite() { age.clamp(0.0, 1.0) } else { 0.0 };
        self.tgt = c.lo.mix(&c.hi, age);
        self.noise = if noise.is_finite() { noise.clamp(0.0, 3.0) } else { 1.0 };
        self.wowk = if wow.is_finite() { wow.clamp(0.0, 3.0) } else { 1.0 };
        if !self.primed {
            self.cur = self.tgt;
            self.primed = true;
            self.ctl = CTL;
        }
    }

    /// Sets every number directly (a test, or a recipe that is not one of the forty), at the current NOISE and WOW.
    pub fn set_vals(&mut self, v: Vals) {
        self.tgt = v;
        if !self.primed {
            self.cur = v;
            self.primed = true;
            self.ctl = CTL;
        }
    }

    /// NOISE and WOW alone (see `set`).
    pub fn set_amounts(&mut self, noise: f32, wow: f32) {
        self.noise = if noise.is_finite() { noise.clamp(0.0, 3.0) } else { 1.0 };
        self.wowk = if wow.is_finite() { wow.clamp(0.0, 3.0) } else { 1.0 };
    }

    /// Whether the noise bed is on (the input sounded in the last two seconds).
    pub fn alive(&self) -> bool {
        self.alive_g > 0.01
    }

    /// How present the input is, 0..1 (the noise bed's gate).
    pub fn presence(&self) -> f32 {
        self.alive_g
    }

    fn control(&mut self, sr: f32) {
        self.cur.slew(&self.tgt, 0.2);
        let v = self.cur;
        let n = self.noise;
        let d = &mut self.d;
        d.hiss = db(v.hiss_db) * n;
        d.hum = db(v.hum_db) * n;
        d.rumble = db(v.rumble_db) * n * 5.0;
        d.clicks = v.crackle * n;
        d.pops = v.pops * n;
        d.click_amp = db(v.click_db);
        d.tone = db(v.tone_db) * n;
        d.burst = db(v.burst_db) * n;
        d.squelch = db(v.squelch) * n;
        d.hash = db(v.hash_db) * n;
        d.ratio = (v.rate / sr).clamp(0.005, 1.0);
        let melt = 1.0 + v.melt * self.melt_t.min(1.0);
        d.wow = v.wow * self.wowk * melt;
        d.flutter = v.flutter * self.wowk * melt;
        d.drift = v.drift * self.wowk * melt;
        // Battery: sag follows t squared; the shifter does the pitch and the gain sinks with it.
        let droop = v.sag * self.sag_t * self.sag_t;
        d.shift_ratio = ((1.0 - 0.4 * droop) * (1.0 + v.shift)).clamp(0.5, 1.5);
        d.sag_gain = 1.0 - 0.7 * droop;
        // Filters.
        let erase_c = 0.5 - 0.5 * fast_sin(self.erase_ph);
        let wob = if v.wob > 0.0 { fast_sin(self.wob_ph) * v.wob } else { 0.0 };
        let lp = (v.lp * fast_exp2(-7.0 * v.erase * erase_c + wob)).clamp(40.0, sr * 0.45);
        d.prehp_on = v.hp > 12.0;
        d.prelp_on = lp < sr * 0.4 || v.lp_q > 0.0;
        d.posthp_on = v.shp > 12.0;
        d.postlp_on = v.slp < sr * 0.4;
        d.bump_on = v.bump_db.abs() > 0.05;
        d.dip_on = v.dip_db.abs() > 0.05;
        d.air_on = v.air_db.abs() > 0.05;
        if d.prehp_on {
            self.prehp.set(Kind::Hp, v.hp, 0.707, 0.0, sr);
        }
        if d.prelp_on {
            if v.lp_q > 0.0 {
                self.prelp[0].set(Kind::Lp, lp, v.lp_q, 0.0, sr);
                self.prelp[1].set(Kind::Lp, lp, 0.707, 0.0, sr);
            } else {
                self.prelp[0].set(Kind::Lp, lp, 0.5412, 0.0, sr);
                self.prelp[1].set(Kind::Lp, lp, 1.3066, 0.0, sr);
            }
        }
        if d.posthp_on {
            self.posthp.set(Kind::Hp, v.shp, 0.8, 0.0, sr);
        }
        if d.postlp_on {
            self.postlp.set(Kind::Lp, v.slp, 0.8, 0.0, sr);
        }
        if d.bump_on {
            self.bump.set(Kind::Peak, v.bump_hz, 0.9, v.bump_db, sr);
        }
        if d.dip_on {
            self.dip.set(Kind::Peak, v.dip_hz, 1.2, v.dip_db, sr);
        }
        if d.air_on {
            self.air.set(Kind::HighShelf, 8000.0, 0.707, v.air_db, sr);
        }
        if v.chime > 0.0 {
            for (i, f) in [1568.0f32, 2093.0, 2637.0].iter().enumerate() {
                self.chime[i].set(Kind::Bp, *f, 30.0, 0.0, sr);
            }
        }
        if v.comb_mix > 0.0 {
            self.comb_lp.set(5500.0, sr);
        }
        self.squelch_bp[0].set(3200.0, sr);
        self.squelch_bp[1].set(900.0, sr);
        self.rumble[0].set(35.0, sr);
        self.rumble[1].set(60.0, sr);
        // A whistle's resonator follows its sweep.
        if self.whistle.left > 0 {
            let p = 1.0 - self.whistle.left as f32 / self.whistle.total.max(1) as f32;
            let f = self.whistle.f0 * (self.whistle.f1 / self.whistle.f0).powf(p);
            self.whistle_bp.set(Kind::Bp, f, 30.0, 0.0, sr);
        }
        // Slow clocks (one control step of time each).
        let dt = CTL as f32 / sr;
        self.erase_ph += dt / 9.0;
        self.erase_ph -= self.erase_ph.floor();
        self.wob_ph += dt * v.wob_hz;
        self.wob_ph -= self.wob_ph.floor();
        if self.alive_left > 0 {
            self.melt_t = (self.melt_t + dt / 25.0).min(1.0);
            self.sag_t += dt / 14.0;
            if self.sag_t >= 1.0 {
                self.sag_t = 0.0; // the battery is swapped
            }
        } else if self.alive_g < 0.01 {
            self.melt_t = 0.0;
            self.sag_t = 0.0;
        }
        self.shift_g = flush(self.shift_g + (if (d.shift_ratio - 1.0).abs() > 0.002 { 1.0 } else { 0.0 } - self.shift_g) * 0.1);
    }

    /// Processes `input` into `out` (the shorter of the two). The wet signal only; the caller mixes the dry.
    pub fn process(&mut self, input: &[f32], out: &mut [f32], sr: f32) {
        let sr = if sr.is_finite() { sr.clamp(8000.0, 192_000.0) } else { 48_000.0 };
        if sr != self.sr {
            self.sr = sr;
            self.ctl = CTL;
        }
        let n = input.len().min(out.len());
        let (att, rel) = (coef(0.002, sr), coef(0.15, sr));
        let (att_s, rel_s) = (coef(0.005, sr), coef(0.06, sr));
        let alive_c = coef(0.25, sr);
        let (comp_a, comp_r) = (coef(0.004, sr), coef(0.12, sr));
        let (comp_r_pump, loopc) = (coef(0.45, sr), coef(0.003, sr));
        let alive_len = (2.0 * sr) as u32;
        for i in 0..n {
            if self.ctl >= CTL {
                self.ctl = 0;
                self.control(sr);
            }
            self.ctl += 1;
            let v = self.cur;
            let d = self.d;
            let x = if input[i].is_finite() { input[i].clamp(-4.0, 4.0) } else { 0.0 };
            // 1. presence
            let e = self.env_in.tick(x, att, rel);
            let e_fast = self.env_slow.tick(x, att_s, rel_s);
            if x.abs() > 0.0008 {
                self.alive_left = alive_len;
            } else if self.alive_left > 0 {
                self.alive_left -= 1;
            }
            self.alive_g = flush(self.alive_g + ((self.alive_left > 0) as u32 as f32 - self.alive_g) * alive_c);
            let live = self.alive_g;
            // The signal fades and the noise swells, at random, for a station that comes and goes.
            let fade_g = if v.fade > 0.0 { 1.0 - v.fade * (0.5 + 0.5 * self.fade_w.tick(&mut self.rng, 0.35, sr)) * 0.95 } else { 1.0 };
            // 2. input band limit
            let mut y = x * fade_g;
            if d.prehp_on {
                y = self.prehp.tick(y);
            }
            if d.prelp_on {
                let t = self.prelp[0].tick(y);
                y = self.prelp[1].tick(t);
            }
            // 3. the tape path
            if !self.loop_on {
                self.line.write(y);
            }
            let mut off = self.wf.tick(&mut self.rng, d.wow, v.wow_hz, d.flutter, v.flutter_hz, d.drift, sr);
            if v.chew > 0.0 || self.chew_off != 0.0 {
                if self.chew_left == 0 && self.chew_off.abs() < 1.0 && live > 0.5 && self.rng.chance(v.chew / sr) {
                    self.chew_left = ((0.08 + 0.22 * self.rng.unit()) * sr) as u32;
                }
                if self.chew_left > 0 {
                    self.chew_left -= 1;
                    self.chew_target = 5000.0;
                } else {
                    self.chew_target = 0.0;
                }
                let step = if self.chew_target > self.chew_off { 0.35 } else { 0.25 };
                self.chew_off += (self.chew_target - self.chew_off).clamp(-step, step);
                off += self.chew_off;
            }
            if i == 0 {
                self.off_first = off;
            }
            self.off_last = off;
            let mut w = self.line.read_cubic(BASE_DELAY as f32 + off);
            // The loop: the line stops, and its last 60 to 100 ms play round.
            if v.stutter > 0.0 || self.loop_on || self.loop_g > 0.001 {
                if !self.loop_on && live > 0.5 && self.rng.chance(v.stutter / sr) {
                    self.loop_on = true;
                    self.loop_len = ((0.06 + 0.04 * self.rng.unit()) * sr) as u32;
                    self.loop_pos = 0;
                    self.loop_left = self.loop_len * (3 + (self.rng.next_u32() % 7));
                } else if self.loop_on {
                    self.loop_left = self.loop_left.saturating_sub(1);
                    if self.loop_left == 0 {
                        self.loop_on = false;
                    }
                }
                let target = self.loop_on as u32 as f32;
                self.loop_g += (target - self.loop_g) * loopc;
                if self.loop_g > 0.001 {
                    let lr = self.line.read_cubic((self.loop_len - self.loop_pos.min(self.loop_len - 1)) as f32);
                    self.loop_pos += 1;
                    if self.loop_pos >= self.loop_len {
                        self.loop_pos = 0;
                    }
                    w += (lr - w) * self.loop_g;
                }
            }
            y = w;
            // 4. pitch
            if self.shift_g > 0.001 {
                let s = self.shifter.tick(y, d.shift_ratio);
                y += (s - y) * self.shift_g;
            }
            y *= 1.0 - (1.0 - d.sag_gain) * live;
            // 5. head, dip, air, saturation
            if d.bump_on {
                y = self.bump.tick(y);
            }
            if d.dip_on {
                y = self.dip.tick(y);
            }
            if d.air_on {
                y = self.air.tick(y);
            }
            y = sat(y, v.drive);
            // 6. character stages
            if v.bits < 16.0 || d.ratio < 1.0 {
                let ratio = if v.rate_wob > 0.0 { (d.ratio * (1.0 + v.rate_wob * 0.6 * self.rate_w.tick(&mut self.rng, 3.0, sr))).clamp(0.005, 1.0) } else { d.ratio };
                y = self.crush.tick(y, v.bits, ratio);
            }
            if v.rattle > 0.0 {
                let rw = self.rattle_w.tick(&mut self.rng, 380.0, sr);
                self.rattle_ph += 137.0 / sr;
                self.rattle_ph -= self.rattle_ph.floor();
                let th = 0.4 - 0.28 * v.rattle;
                let g = 1.0 + v.rattle * (2.0 + 5.0 * rw.abs());
                let clipped = (y * g).clamp(-th, th) * (0.55 / th.max(0.1));
                let buzz = if self.rattle_ph < 0.5 { 1.0 } else { -1.0 };
                y = clipped + y * buzz * v.rattle * 0.5;
            }
            if v.comb_mix > 0.0 {
                let c = self.comb_lp.lp(self.comb.read_lin(v.comb_ms * 0.001 * sr));
                let o = y + c * v.comb_fb.min(0.85);
                self.comb.write(flush(o));
                y += (o - y) * v.comb_mix;
            }
            if v.chime > 0.0 {
                let r = self.chime[0].tick(y) + self.chime[1].tick(y) * 0.8 + self.chime[2].tick(y) * 0.6;
                y += r * v.chime * 1.5;
            }
            if v.ghost > 0.0 {
                let echo = self.line.read_lin(8200.0);
                y += (self.rev.tick(y) * 0.8 + echo * 0.4) * v.ghost * 0.6;
            }
            if v.dust > 0.0 {
                y *= 1.0 - 0.6 * v.dust;
                let rate = 200.0 * v.dust * self.noise * (0.05 + e * 6.0).min(2.0) * live.min(1.0);
                if self.rng.chance(rate / sr) {
                    if let Some(g) = self.grains.iter_mut().find(|g| g.left == 0) {
                        g.total = ((0.0008 + 0.003 * self.rng.unit()) * sr) as u32 + 4;
                        g.left = g.total;
                        g.ph = 0.0;
                        g.inc = (1500.0 + 5000.0 * self.rng.unit()) / sr;
                        g.amp = (0.05 + 0.5 * e.min(1.0)) * (0.4 + 0.6 * self.rng.unit());
                    }
                }
                for g in self.grains.iter_mut() {
                    if g.left > 0 {
                        let p = 1.0 - g.left as f32 / g.total as f32;
                        y += fast_sin(g.ph) * g.amp * (0.5 - 0.5 * fast_sin(p + 0.25));
                        g.ph += g.inc;
                        g.left -= 1;
                    }
                }
            }
            if v.whistle > 0.0 || self.whistle.left > 0 {
                if self.whistle.left == 0 && live > 0.5 && self.rng.chance(v.whistle / sr) {
                    self.whistle.total = ((0.6 + 0.9 * self.rng.unit()) * sr) as u32;
                    self.whistle.left = self.whistle.total;
                    self.whistle.f0 = 400.0 + 1100.0 * self.rng.unit();
                    self.whistle.f1 = if self.rng.chance(0.5) { self.whistle.f0 * (2.0 + 3.0 * self.rng.unit()) } else { self.whistle.f0 * (0.2 + 0.3 * self.rng.unit()) };
                    self.ctl = CTL; // set the resonator now
                }
                if self.whistle.left > 0 {
                    let p = 1.0 - self.whistle.left as f32 / self.whistle.total.max(1) as f32;
                    let env = fast_sin(p * 0.5);
                    let ex = y * 0.7 + self.rng.bipolar() * 0.01 * live;
                    y += self.whistle_bp.tick(ex) * env.max(0.0) * 12.0;
                    self.whistle.left -= 1;
                }
            }
            // 7. noise and the compander
            let mut noise = 0.0;
            if d.hiss > 0.0 {
                let wv = self.rng.bipolar();
                let p = self.pink.tick(wv);
                let col = v.hiss_col;
                let h = if col >= 0.0 { wv + (p - wv) * col } else { wv + ((wv - self.prev_w) * 0.7 - wv) * (-col) };
                self.prev_w = wv;
                let swell = if v.swell > 0.0 { 1.0 + v.swell * 5.0 * (self.swell_w.tick(&mut self.rng, 0.5, sr) * 0.5 + 0.5).powi(2) } else { 1.0 };
                noise += h * d.hiss * swell * 0.6;
            }
            if d.hum > 0.0 {
                self.hum_ph += 50.0 / sr;
                self.hum_ph -= self.hum_ph.floor();
                noise += (fast_sin(self.hum_ph) * 0.7 + fast_sin(self.hum_ph * 2.0) * 0.3 + fast_sin(self.hum_ph * 3.0) * 0.15) * d.hum;
            }
            if d.rumble > 0.0 {
                let w0 = self.rng.bipolar();
                let t = self.rumble[0].lp(w0);
                let r = self.rumble[1].lp(t);
                noise += r * d.rumble;
            }
            if d.clicks > 0.0 || d.pops > 0.0 {
                noise += self.crackle.tick(&mut self.rng, d.clicks, d.pops, d.click_amp, sr);
            }
            if d.tone > 0.0 {
                let w = if v.tone_wander > 0.0 { self.tone_w.tick(&mut self.rng, 0.4, sr) } else { 0.0 };
                self.tone_ph += v.tone_hz * (1.0 + v.tone_wander * w) / sr;
                self.tone_ph -= self.tone_ph.floor();
                let gate = if v.swell > 0.0 { let t = self.tone_env_w.tick(&mut self.rng, 0.3, sr) * 0.5 + 0.5; ((t - 0.35) * 3.0).clamp(0.0, 1.0) } else { 1.0 };
                noise += fast_sin(self.tone_ph) * d.tone * gate;
            }
            if d.burst > 0.0 && v.burst_hz > 0.0 {
                self.burst_ph += v.burst_hz / sr;
                if self.burst_ph >= 1.0 {
                    self.burst_ph -= 1.0;
                    self.burst_left = (0.0005 * sr) as u32 + 2;
                }
                if self.burst_left > 0 {
                    self.burst_left -= 1;
                    noise += self.rng.bipolar() * d.burst * 3.0;
                }
            }
            if d.squelch > 0.0 {
                if e_fast > 0.02 {
                    self.squelch_armed = true;
                } else if self.squelch_armed && e_fast < 0.004 {
                    self.squelch_armed = false;
                    self.squelch_left = (0.09 * sr) as u32;
                }
                if self.squelch_left > 0 {
                    let t = self.squelch_left as f32 / (0.09 * sr);
                    self.squelch_left -= 1;
                    let w0 = self.rng.bipolar();
                    let band = self.squelch_bp[0].lp(w0) - self.squelch_bp[1].lp(w0);
                    noise += band * d.squelch * 5.0 * t * t;
                }
            }
            if d.hash > 0.0 {
                noise += self.hash.tick(v.hash_hz, sr) * d.hash * (e * 4.0).min(1.0);
            }
            noise *= live;
            if v.pump > 0.0 {
                y += noise;
                y = self.comp.tick(y, v.comp, comp_a, comp_r_pump);
            } else {
                y = self.comp.tick(y, v.comp, comp_a, comp_r);
                y += noise;
            }
            if v.dropout > 0.0 || self.drop.events > 0 {
                y *= self.drop.tick(&mut self.rng, v.dropout, v.dropout_depth, v.dropout_ms, sr);
            }
            // 8. the speaker
            if d.posthp_on {
                y = self.posthp.tick(y);
            }
            if d.postlp_on {
                y = self.postlp.tick(y);
            }
            out[i] = soft_limit(y);
        }
        if n > 1 {
            let sp = (1.0 - (self.off_last - self.off_first) / (n as f32 - 1.0)).clamp(0.2, 3.0);
            self.speed += (sp - self.speed) * 0.5;
        }
    }
}

#[cfg(test)]
#[path = "wear/tests.rs"]
mod tests;
