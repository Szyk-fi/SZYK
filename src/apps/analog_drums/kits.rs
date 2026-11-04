//! The kits: six drum machines, each voice built the way that machine builds
//! it. `recipe` turns (kit, voice, panel dials, accent) into a `dsp::Recipe`.
//!
//! What each kit is modelled on (documented in docs/DRUMS.md; the UI uses only
//! the neutral names):
//!
//! * `Rhythm78`: the late-70s all-analog rhythm box. Kick and bongos are
//!   pinged resonators with soft edges, the snare is filtered noise plus a
//!   decaying tone, the metallic voices come from a higher, more ringing
//!   oscillator bank, plus tambourine, guiro (a scraped, amplitude-modulated
//!   noise), claves and maracas. Accent is a stronger, brighter lift.
//! * `Compact6`: the small analog box: gritty driven kick, one-oscillator
//!   snare, thin high-passed metal hats.
//! * `Digital7`: sample-based originally. No recording is used here: the same
//!   voices are synthesised and then given the digital stage's character
//!   (12-bit-ish quantisation, a held sample rate).
//! * `Boom8`: bridged-T kick/toms/conga/clave (pulse into a resonator), two-tone
//!   snare plus noise, six-square metal bank for hats/cymbal, two-square cowbell.
//! * `Punch9`: swept VCO kick with an attack click, distorted; two-VCO snare
//!   with a longer noise tail; a different metal bank; bright long hats.
//! * `Rhythm8k`: the studio-grade successor of the first: the same circuits
//!   tightened and brightened.
//!
//! Frequencies and times are chosen to sound like the machines; they are not
//! measured from schematics. A voice a machine never had (a 606 clap, a 909
//! cowbell) is built in that machine's style and marked with `*` on screen.

use super::dsp::{Filt, Layer, Recipe, Src};

pub const VOICES: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kit {
    Rhythm78,
    Compact6,
    Digital7,
    Boom8,
    Punch9,
    Rhythm8k,
}

pub const KITS: [Kit; 6] = [Kit::Rhythm78, Kit::Compact6, Kit::Digital7, Kit::Boom8, Kit::Punch9, Kit::Rhythm8k];

impl Kit {
    pub fn index(self) -> usize {
        KITS.iter().position(|k| *k == self).unwrap_or(0)
    }
    pub fn from_index(i: usize) -> Kit {
        KITS[i.min(KITS.len() - 1)]
    }
    /// On-screen name: neutral, no manufacturer marks.
    pub fn name(self) -> &'static str {
        match self {
            Kit::Rhythm78 => "RHYTHM 78",
            Kit::Compact6 => "COMPACT 6",
            Kit::Digital7 => "DIGITAL 7",
            Kit::Boom8 => "BOOM 8",
            Kit::Punch9 => "PUNCH 9",
            Kit::Rhythm8k => "RHYTHM 8K",
        }
    }
    pub fn blurb(self) -> &'static str {
        match self {
            Kit::Rhythm78 => "soft analog, bongos",
            Kit::Compact6 => "small, gritty analog",
            Kit::Digital7 => "digital, crunchy",
            Kit::Boom8 => "bridged-T, long boom",
            Kit::Punch9 => "swept VCO, hard",
            Kit::Rhythm8k => "tight studio analog",
        }
    }
    fn is_78(self) -> bool {
        matches!(self, Kit::Rhythm78 | Kit::Rhythm8k)
    }
}

const SHORT: [&str; VOICES] = ["BD", "SD", "LT", "MT", "HT", "RS", "CP", "CH", "OH", "CY", "RD", "CB", "CL", "MA", "CG", "TB"];
const LONG: [&str; VOICES] = ["Bass drum", "Snare", "Low tom", "Mid tom", "Hi tom", "Rimshot", "Clap", "Closed hat", "Open hat", "Cymbal", "Ride", "Cowbell", "Clave", "Maracas", "Conga", "Tambourine"];

pub fn short(kit: Kit, v: usize) -> &'static str {
    if kit.is_78() {
        match v {
            2 => return "BL",
            3 => return "BH",
            4 => return "BM",
            10 => return "GU",
            _ => {}
        }
    }
    SHORT[v.min(VOICES - 1)]
}

pub fn long(kit: Kit, v: usize) -> &'static str {
    if kit.is_78() {
        match v {
            2 => return "Bongo low",
            3 => return "Bongo high",
            4 => return "Bongo mute",
            10 => return "Guiro",
            _ => {}
        }
    }
    LONG[v.min(VOICES - 1)]
}

/// Whether the original machine had this voice. When it did not, the voice is
/// built in that machine's circuit style.
pub fn on_original(kit: Kit, v: usize) -> bool {
    match kit {
        Kit::Boom8 => !matches!(v, 10 | 15),
        Kit::Punch9 => v <= 10,
        Kit::Compact6 => matches!(v, 0 | 1 | 2 | 4 | 7 | 8 | 9),
        Kit::Digital7 => v <= 11 || v == 15,
        Kit::Rhythm78 | Kit::Rhythm8k => !matches!(v, 6 | 14),
    }
}

/// What the fourth dial is called for this voice.
pub fn labels(kit: Kit, v: usize) -> [&'static str; 4] {
    let snap = match v {
        0 | 2 | 3 | 4 | 11 | 13 => "ATTACK",
        1 => "SNAPPY",
        5 | 12 => "CLICK",
        6 => "SPREAD",
        7 | 8 | 9 => "TICK",
        10 => {
            if kit.is_78() {
                "SCRAPE"
            } else {
                "TICK"
            }
        }
        _ => "SLAP",
    };
    ["TUNE", "DECAY", "TONE", snap]
}

pub fn defaults(_kit: Kit, _v: usize) -> [f32; 5] {
    [0.5, 0.5, 0.5, 0.5, 0.8]
}

/// The note each voice answers to, and the other notes that also play it
/// (General MIDI percussion, with the Roland assignments for the hand
/// percussion). The first is the one pad play sends.
pub fn voice_note(v: usize) -> u8 {
    [36, 38, 41, 45, 48, 37, 39, 42, 46, 49, 51, 56, 75, 70, 64, 54][v.min(VOICES - 1)]
}

pub fn note_voice(n: u8) -> Option<usize> {
    Some(match n {
        35 | 36 => 0,
        38 | 40 => 1,
        41 | 43 | 61 => 2,
        45 | 47 | 60 => 3,
        48 | 50 | 62 => 4,
        37 => 5,
        39 => 6,
        42 | 44 => 7,
        46 => 8,
        49 | 52 | 55 | 57 => 9,
        51 | 53 | 59 | 73 | 74 => 10,
        56 => 11,
        75 | 76 | 77 => 12,
        69 | 70 => 13,
        63 | 64 => 14,
        54 | 58 => 15,
        _ => return None,
    })
}

/// A hat chokes the open hat.
pub fn chokes(v: usize) -> Option<usize> {
    (v == 7).then_some(8)
}

/// One slot of the panel after accent has been folded in.
#[derive(Clone, Copy)]
struct P {
    tune: f32,
    decay: f32,
    tone: f32,
    snap: f32,
}

fn tm(t: f32, oct: f32) -> f32 {
    2f32.powf((t - 0.5) * 2.0 * oct)
}
fn dm(d: f32) -> f32 {
    3f32.powf((d - 0.5) * 2.0)
}
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn l4(a: Layer, b: Layer, c: Layer, d: Layer) -> [Layer; 4] {
    [a, b, c, d]
}

const M808: [f32; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];
const M909: [f32; 6] = [263.0, 400.0, 421.0, 474.0, 587.0, 845.0];
const M606: [f32; 6] = [322.0, 466.0, 530.0, 740.0, 1020.0, 1380.0];
const M707: [f32; 6] = [235.0, 335.0, 456.0, 613.0, 790.0, 1090.0];
const M78: [f32; 6] = [360.0, 540.0, 700.0, 1000.0, 1450.0, 2050.0];
const M8K: [f32; 6] = [330.0, 480.0, 650.0, 900.0, 1250.0, 1800.0];

fn metal_table(kit: Kit) -> [f32; 6] {
    match kit {
        Kit::Boom8 => M808,
        Kit::Punch9 => M909,
        Kit::Compact6 => M606,
        Kit::Digital7 => M707,
        Kit::Rhythm78 => M78,
        Kit::Rhythm8k => M8K,
    }
}

/// The digital stage of the sample-based machine.
fn digital(kit: Kit) -> (u8, u8) {
    if kit == Kit::Digital7 {
        (10, 2)
    } else {
        (0, 1)
    }
}

fn kick(kit: Kit, p: P) -> Recipe {
    let ft = tm(p.tune, 0.6);
    let dk = dm(p.decay);
    let tone = p.tone;
    let sn = p.snap;
    let (layers, gain, drive, lp) = match kit {
        // Bridged-T: the trigger pulse pings a resonator at ~49 Hz; the first
        // few ms ring higher (the pitch click), the decay is the network's.
        Kit::Boom8 => {
            let f = 49.0 * ft;
            (
                l4(
                    Layer::ring(f, 0.42 * dk, 1.0).sweep(f * 3.4, 0.010).pulse(0.0008),
                    Layer::noise(0.0025, 0.55 * sn).filter(Filt::Bp, 2400.0, 1.2),
                    Layer::OFF,
                    Layer::OFF,
                ),
                1.0,
                1.5,
                lerp(160.0, 3800.0, tone),
            )
        }
        // A VCO swept down by a fast pitch envelope, a click, then hard drive.
        Kit::Punch9 => {
            let f = 50.0 * ft;
            (
                l4(
                    Layer::tone(Src::Sine, f, 0.32 * dk, 1.0).sweep(f * lerp(2.5, 8.0, tone), 0.011),
                    Layer::noise(0.0018, 0.9 * sn).filter(Filt::Hp, 3800.0, 0.7),
                    Layer::tone(Src::Sine, f * 3.0, 0.03, 0.18 * sn).sweep(f * 9.0, 0.004),
                    Layer::OFF,
                ),
                0.85,
                2.4,
                0.0,
            )
        }
        Kit::Compact6 => {
            let f = 66.0 * ft;
            (
                l4(
                    Layer::ring(f, 0.20 * dk, 1.0).sweep(f * 2.6, 0.008).pulse(0.0006),
                    Layer::noise(0.003, 0.5 * sn).filter(Filt::Bp, 3000.0, 1.0),
                    Layer::OFF,
                    Layer::OFF,
                ),
                1.0,
                2.0,
                lerp(250.0, 5000.0, tone),
            )
        }
        Kit::Digital7 => {
            let f = 54.0 * ft;
            (
                l4(
                    Layer::tone(Src::Sine, f, 0.26 * dk, 1.0).sweep(f * 2.9, 0.016),
                    Layer::noise(0.004, 0.6 * sn).filter(Filt::Bp, 1800.0, 0.9),
                    Layer::OFF,
                    Layer::OFF,
                ),
                0.95,
                1.2,
                lerp(500.0, 9000.0, tone),
            )
        }
        Kit::Rhythm78 => {
            let f = 62.0 * ft;
            (
                l4(
                    Layer::ring(f, 0.16 * dk, 1.0).sweep(f * 1.8, 0.02).pulse(0.0012),
                    Layer::noise(0.004, 0.9 * sn).filter(Filt::Bp, 1500.0, 0.8),
                    Layer::OFF,
                    Layer::OFF,
                ),
                1.0,
                1.1,
                lerp(140.0, 1400.0, tone),
            )
        }
        Kit::Rhythm8k => {
            let f = 58.0 * ft;
            (
                l4(
                    Layer::tone(Src::Sine, f, 0.22 * dk, 1.0).sweep(f * 2.2, 0.02),
                    Layer::ring(f * 2.0, 0.07 * dk, 0.25).pulse(0.0006),
                    Layer::noise(0.003, 0.9 * sn).filter(Filt::Bp, 2200.0, 1.0),
                    Layer::OFF,
                ),
                0.95,
                1.3,
                lerp(220.0, 3500.0, tone),
            )
        }
    };
    let (bits, hold) = digital(kit);
    Recipe { layers, metal: [0.0; 6], gain, drive, lp, bits, hold }
}

fn snare(kit: Kit, p: P) -> Recipe {
    let ft = tm(p.tune, 0.5);
    let dk = dm(p.decay);
    let tone = p.tone;
    let sn = p.snap;
    let (layers, gain, drive, lp) = match kit {
        // Two pinged tone networks (~180 and ~330 Hz) and noise through a high-pass.
        Kit::Boom8 => (
            l4(
                Layer::ring(180.0 * ft, 0.075 * dk, 0.8).sweep(225.0 * ft, 0.006).pulse(0.0008),
                Layer::ring(330.0 * ft, 0.055 * dk, lerp(0.15, 0.6, tone)).pulse(0.0008),
                Layer::noise(0.17 * dk, 0.12 + 1.0 * sn).filter(Filt::Hp, lerp(1500.0, 3600.0, tone), 0.8),
                Layer::OFF,
            ),
            0.9,
            1.2,
            0.0,
        ),
        // Two VCOs with pitch envelopes, a long noise tail and a short bright crack.
        Kit::Punch9 => (
            l4(
                Layer::tone(Src::Sine, 185.0 * ft, 0.09 * dk, 0.8).sweep(330.0 * ft, 0.012),
                Layer::tone(Src::Tri, 330.0 * ft, 0.06 * dk, lerp(0.1, 0.55, tone)),
                Layer::noise(0.21 * dk, 0.15 + 1.2 * sn).filter(Filt::Hp, 2300.0, 0.7),
                Layer::noise(0.009, 0.5).filter(Filt::Hp, 5200.0, 0.7),
            ),
            0.85,
            1.5,
            0.0,
        ),
        Kit::Compact6 => (
            l4(
                Layer::ring(215.0 * ft, 0.06 * dk, 0.9).pulse(0.0007),
                Layer::noise(0.13 * dk, 0.1 + 1.0 * sn).filter(Filt::Hp, lerp(2200.0, 4600.0, tone), 0.8),
                Layer::OFF,
                Layer::OFF,
            ),
            0.9,
            1.3,
            0.0,
        ),
        Kit::Digital7 => (
            l4(
                Layer::tone(Src::Sine, 190.0 * ft, 0.08 * dk, 0.8).sweep(260.0 * ft, 0.02),
                Layer::tone(Src::Sine, 330.0 * ft, 0.05 * dk, lerp(0.1, 0.5, tone)),
                Layer::noise(0.15 * dk, 0.1 + 1.0 * sn).filter(Filt::Bp, lerp(2600.0, 5200.0, tone), 0.8),
                Layer::OFF,
            ),
            0.9,
            1.0,
            0.0,
        ),
        Kit::Rhythm78 | Kit::Rhythm8k => {
            let tight = if kit == Kit::Rhythm8k { 0.8 } else { 1.0 };
            (
                l4(
                    Layer::ring(200.0 * ft, 0.09 * dk * tight, 0.8).sweep(240.0 * ft, 0.008).pulse(0.001),
                    Layer::ring(340.0 * ft, 0.05 * dk * tight, lerp(0.1, 0.4, tone)).pulse(0.001),
                    Layer::noise(0.16 * dk * tight, 0.1 + 0.9 * sn).filter(Filt::Bp, lerp(1500.0, 3800.0, tone), 1.1),
                    Layer::OFF,
                ),
                0.95,
                1.1,
                0.0,
            )
        }
    };
    let (bits, hold) = digital(kit);
    Recipe { layers, metal: [0.0; 6], gain, drive, lp, bits, hold }
}

/// Voices 2..=4. Toms on the analog and digital machines, bongos on the rhythm boxes.
fn tom(kit: Kit, k: usize, p: P) -> Recipe {
    let ft = tm(p.tune, 0.7);
    let dk = dm(p.decay);
    let tone = p.tone;
    let sn = p.snap;
    let (layers, gain, drive, lp) = match kit {
        Kit::Boom8 => {
            let f = [98.0, 140.0, 196.0][k] * ft;
            let t = [0.34, 0.28, 0.22][k] * dk;
            (
                l4(Layer::ring(f, t, 1.0).sweep(f * 1.6, 0.02).pulse(0.0010), Layer::noise(0.004, 0.4 * sn).filter(Filt::Bp, 1500.0, 1.0), Layer::OFF, Layer::OFF),
                1.0,
                1.2,
                lerp(500.0, 8000.0, tone),
            )
        }
        Kit::Punch9 => {
            let f = [92.0, 140.0, 210.0][k] * ft;
            let t = [0.30, 0.25, 0.20][k] * dk;
            (
                l4(Layer::tone(Src::Sine, f, t, 1.0).sweep(f * 2.2, 0.014), Layer::noise(0.006, 0.7 * sn).filter(Filt::Hp, 3000.0, 0.7), Layer::OFF, Layer::OFF),
                0.9,
                1.6,
                lerp(600.0, 9000.0, tone),
            )
        }
        Kit::Compact6 => {
            let f = [95.0, 135.0, 190.0][k] * ft;
            let t = [0.20, 0.17, 0.14][k] * dk;
            (
                l4(Layer::tone(Src::Tri, f, t, 1.0).sweep(f * 1.8, 0.012), Layer::noise(0.004, 0.5 * sn).filter(Filt::Bp, 2000.0, 1.0), Layer::OFF, Layer::OFF),
                0.95,
                1.5,
                lerp(500.0, 7000.0, tone),
            )
        }
        Kit::Digital7 => {
            let f = [82.0, 125.0, 190.0][k] * ft;
            let t = [0.30, 0.25, 0.20][k] * dk;
            (
                l4(Layer::tone(Src::Sine, f, t, 1.0).sweep(f * 1.9, 0.02), Layer::noise(0.005, 0.5 * sn).filter(Filt::Bp, 1800.0, 0.9), Layer::OFF, Layer::OFF),
                0.95,
                1.0,
                lerp(500.0, 9000.0, tone),
            )
        }
        Kit::Rhythm78 | Kit::Rhythm8k => {
            // Bongo low, bongo high, bongo muted: a short resonator and a skin slap.
            let (fm, tm8): (f32, f32) = if kit == Kit::Rhythm8k { (1.06, 0.75) } else { (1.0, 1.0) };
            let f = [190.0, 275.0, 345.0][k] * ft * fm;
            let t = [0.13, 0.10, 0.045][k] * dk * tm8;
            (
                l4(Layer::ring(f, t, 1.0).sweep(f * 1.3, 0.006).pulse(0.0006), Layer::noise(0.006, 0.7 * sn).filter(Filt::Bp, 1800.0, 1.2), Layer::OFF, Layer::OFF),
                1.0,
                1.1,
                lerp(700.0, 9000.0, tone),
            )
        }
    };
    let (bits, hold) = digital(kit);
    Recipe { layers, metal: [0.0; 6], gain, drive, lp, bits, hold }
}

fn rim(kit: Kit, p: P) -> Recipe {
    let ft = tm(p.tune, 0.5);
    let dk = dm(p.decay);
    let tone = p.tone;
    let sn = p.snap;
    let (layers, gain, drive) = match kit {
        Kit::Boom8 => (
            l4(Layer::ring(455.0 * ft, 0.016 * dk, 0.6).pulse(0.0005), Layer::ring(1650.0 * ft, 0.009 * dk, 0.5).pulse(0.0003), Layer::noise(0.003, 0.2 + 0.7 * sn).filter(Filt::Hp, 3000.0, 0.7), Layer::OFF),
            1.0,
            1.4,
        ),
        Kit::Punch9 => (
            l4(Layer::ring(500.0 * ft, 0.02 * dk, 0.6).pulse(0.0005), Layer::ring(1100.0 * ft, 0.012 * dk, 0.5).pulse(0.0003), Layer::noise(0.005, 0.2 + 0.7 * sn).filter(Filt::Bp, 3200.0, 0.9), Layer::OFF),
            1.0,
            1.6,
        ),
        Kit::Compact6 => (
            l4(Layer::tone(Src::Square, 900.0 * ft, 0.010 * dk, 0.5).duty(0.3), Layer::ring(1800.0 * ft, 0.008 * dk, 0.4).pulse(0.0003), Layer::noise(0.003, 0.2 + 0.7 * sn).filter(Filt::Hp, 2800.0, 0.7), Layer::OFF),
            0.9,
            1.5,
        ),
        Kit::Digital7 => (
            l4(Layer::ring(480.0 * ft, 0.02 * dk, 0.6).pulse(0.0005), Layer::ring(1200.0 * ft, 0.01 * dk, 0.5).pulse(0.0003), Layer::noise(0.004, 0.2 + 0.7 * sn).filter(Filt::Bp, 3500.0, 0.9), Layer::OFF),
            1.0,
            1.0,
        ),
        Kit::Rhythm78 => (
            l4(Layer::ring(800.0 * ft, 0.018 * dk, 0.7).pulse(0.0006), Layer::ring(1700.0 * ft, 0.008 * dk, 0.4).pulse(0.0003), Layer::noise(0.004, 0.15 + 0.6 * sn).filter(Filt::Hp, 2500.0, 0.7), Layer::OFF),
            1.0,
            1.2,
        ),
        // The later machine's rim: a higher, tighter pair with a crisper click.
        Kit::Rhythm8k => (
            l4(Layer::ring(960.0 * ft, 0.012 * dk, 0.7).pulse(0.0004), Layer::ring(2100.0 * ft, 0.006 * dk, 0.5).pulse(0.0002), Layer::noise(0.003, 0.2 + 0.7 * sn).filter(Filt::Hp, 3200.0, 0.7), Layer::OFF),
            1.0,
            1.4,
        ),
    };
    let (bits, hold) = digital(kit);
    Recipe { layers, metal: [0.0; 6], gain, drive, lp: lerp(2500.0, 16000.0, tone), bits, hold }
}

fn clap(kit: Kit, p: P) -> Recipe {
    let ft = tm(p.tune, 0.4);
    let dk = dm(p.decay);
    let tone = p.tone;
    // SPREAD stretches the gap between the bursts.
    let gap = 0.0085 * lerp(0.6, 1.6, p.snap);
    let (layers, gain, drive) = match kit {
        // Four noise bursts, then a "room" tail, through one band-pass.
        Kit::Boom8 => {
            let c = lerp(800.0, 1700.0, tone) * ft;
            (
                l4(
                    Layer::noise(0.018, 1.0).filter(Filt::Bp, c, 1.4).burst(4, gap),
                    Layer::noise(0.15 * dk, 0.5).filter(Filt::Bp, c, 1.4).after(4.0 * gap),
                    Layer::OFF,
                    Layer::OFF,
                ),
                1.1,
                1.2,
            )
        }
        Kit::Punch9 => {
            let c = lerp(1000.0, 2300.0, tone) * ft;
            (
                l4(
                    Layer::noise(0.02, 0.9).filter(Filt::Bp, c, 1.0).burst(4, gap),
                    Layer::noise(0.22 * dk, 0.5).filter(Filt::Bp, c, 1.0).after(4.0 * gap),
                    Layer::noise(0.015, 0.3).filter(Filt::Hp, 3800.0, 0.7).burst(4, gap),
                    Layer::OFF,
                ),
                1.0,
                1.3,
            )
        }
        Kit::Compact6 => {
            let c = lerp(1300.0, 3600.0, tone) * ft;
            (
                l4(
                    Layer::noise(0.012, 0.9).filter(Filt::Hp, c, 0.8).burst(3, gap),
                    Layer::noise(0.09 * dk, 0.4).filter(Filt::Hp, c, 0.8).after(3.0 * gap),
                    Layer::OFF,
                    Layer::OFF,
                ),
                0.9,
                1.4,
            )
        }
        Kit::Digital7 => {
            let c = lerp(900.0, 2200.0, tone) * ft;
            (
                l4(
                    Layer::noise(0.016, 1.0).filter(Filt::Bp, c, 1.2).burst(4, gap),
                    Layer::noise(0.12 * dk, 0.5).filter(Filt::Bp, c, 1.2).after(4.0 * gap),
                    Layer::OFF,
                    Layer::OFF,
                ),
                1.0,
                1.0,
            )
        }
        Kit::Rhythm8k => {
            let c = lerp(1000.0, 2400.0, tone) * ft;
            (
                l4(
                    Layer::noise(0.012, 0.9).filter(Filt::Bp, c, 1.5).burst(3, gap * 1.1),
                    Layer::noise(0.08 * dk, 0.4).filter(Filt::Bp, c, 1.5).after(3.0 * gap * 1.1),
                    Layer::OFF,
                    Layer::OFF,
                ),
                1.0,
                1.2,
            )
        }
        Kit::Rhythm78 => {
            let c = lerp(900.0, 2000.0, tone) * ft;
            (
                l4(
                    Layer::noise(0.014, 0.9).filter(Filt::Bp, c, 1.3).burst(2, gap * 1.4),
                    Layer::noise(0.10 * dk, 0.45).filter(Filt::Bp, c, 1.3).after(2.0 * gap * 1.4),
                    Layer::OFF,
                    Layer::OFF,
                ),
                1.0,
                1.1,
            )
        }
    };
    let (bits, hold) = digital(kit);
    Recipe { layers, metal: [0.0; 6], gain, drive, lp: 0.0, bits, hold }
}

fn hat(kit: Kit, open: bool, p: P) -> Recipe {
    let r = tm(p.tune, 0.5);
    let dk = dm(p.decay);
    let tone = p.tone;
    let sn = p.snap;
    let base = match (kit, open) {
        (Kit::Boom8, false) => 0.040,
        (Kit::Boom8, true) => 0.35,
        (Kit::Punch9, false) => 0.050,
        (Kit::Punch9, true) => 0.45,
        (Kit::Compact6, false) => 0.045,
        (Kit::Compact6, true) => 0.30,
        (Kit::Digital7, false) => 0.035,
        (Kit::Digital7, true) => 0.30,
        (Kit::Rhythm78, false) => 0.060,
        (Kit::Rhythm78, true) => 0.35,
        (Kit::Rhythm8k, false) => 0.045,
        (Kit::Rhythm8k, true) => 0.40,
    };
    let t = base * dk;
    let bright = match kit {
        Kit::Punch9 => 1.15,
        Kit::Compact6 => 1.1,
        Kit::Rhythm78 => 0.85,
        _ => 1.0,
    };
    let sizzle = if kit == Kit::Punch9 { 0.3 } else { 0.0 };
    let layers = l4(
        Layer::metal(r, t, 0.55).filter(Filt::Bp, lerp(2800.0, 5200.0, tone) * bright, 0.9),
        Layer::metal(r, t * 0.8, 0.65).filter(Filt::Hp, lerp(6000.0, 9500.0, tone) * bright, 0.7),
        Layer::noise(0.006, 0.1 + 0.9 * sn).filter(Filt::Hp, 7000.0, 0.7),
        if open { Layer::metal(r, t * 2.2, 0.22 + sizzle).filter(Filt::Hp, 8000.0 * bright, 0.7) } else { Layer::noise(t * 0.7, sizzle).filter(Filt::Hp, 9000.0, 0.7) },
    );
    let (bits, hold) = digital(kit);
    Recipe { layers, metal: metal_table(kit), gain: 0.9, drive: 0.0, lp: 0.0, bits, hold }
}

fn cymbal(kit: Kit, p: P) -> Recipe {
    let r = tm(p.tune, 0.5);
    let dk = dm(p.decay);
    let tone = p.tone;
    let sn = p.snap;
    let base = match kit {
        Kit::Boom8 => 1.2,
        Kit::Punch9 => 1.6,
        Kit::Compact6 => 0.9,
        Kit::Digital7 => 1.1,
        Kit::Rhythm78 => 1.0,
        Kit::Rhythm8k => 1.2,
    };
    let t = base * dk;
    let layers = l4(
        Layer::metal(r, t, 0.5).filter(Filt::Bp, lerp(3000.0, 6000.0, tone), 0.8),
        Layer::metal(r, t * 0.7, 0.5).filter(Filt::Hp, 7000.0, 0.7),
        Layer::noise(t * 0.5, if kit == Kit::Punch9 { 0.2 } else { 0.08 }).filter(Filt::Hp, 6000.0, 0.7),
        Layer::noise(0.005, 0.1 + 0.8 * sn).filter(Filt::Hp, 6500.0, 0.7),
    );
    let (bits, hold) = digital(kit);
    Recipe { layers, metal: metal_table(kit), gain: 0.85, drive: 0.0, lp: 0.0, bits, hold }
}

/// Voice 10: a ride, or the scraped guiro of the rhythm boxes.
fn ride(kit: Kit, p: P) -> Recipe {
    let dk = dm(p.decay);
    let r = tm(p.tune, 0.5);
    let tone = p.tone;
    let sn = p.snap;
    if kit.is_78() {
        // A guiro: noise through a narrow band-pass, chopped by the ridges.
        let (gm, gt, gs) = if kit == Kit::Rhythm8k { (1.25, 0.7, 1.3) } else { (1.0, 1.0, 1.0) };
        let layers = l4(
            Layer::noise(0.20 * dk * gt, 1.0).filter(Filt::Bp, lerp(1800.0, 3600.0, tone) * r * gm, 2.5).scrape(lerp(40.0, 110.0, sn) * gs, 0.85).attack(0.002),
            Layer::ring(1500.0 * r, 0.05 * dk, 0.12).pulse(0.0004),
            Layer::OFF,
            Layer::OFF,
        );
        return Recipe { layers, metal: [0.0; 6], gain: 1.1, drive: 1.1, lp: 0.0, bits: 0, hold: 1 };
    }
    let t = match kit {
        Kit::Punch9 => 2.2,
        Kit::Boom8 => 1.6,
        Kit::Compact6 => 1.2,
        _ => 1.5,
    } * dk;
    let bell = match kit {
        Kit::Punch9 => 3200.0,
        Kit::Digital7 => 2800.0,
        _ => 3600.0,
    };
    let layers = l4(
        Layer::metal(r * 0.8, t, 0.45).filter(Filt::Hp, lerp(4000.0, 7000.0, tone), 0.7),
        Layer::ring(bell * r, 0.30 * dk, 0.25).pulse(0.0004),
        Layer::metal(r * 0.8, t * 0.4, 0.3).filter(Filt::Bp, 5500.0, 0.9),
        Layer::noise(0.006, 0.1 + 0.8 * sn).filter(Filt::Hp, 6500.0, 0.7),
    );
    let (bits, hold) = digital(kit);
    Recipe { layers, metal: metal_table(kit), gain: 0.85, drive: 0.0, lp: 0.0, bits, hold }
}

fn cowbell(kit: Kit, p: P) -> Recipe {
    let ft = tm(p.tune, 0.5);
    let dk = dm(p.decay);
    let tone = p.tone;
    let sn = p.snap;
    let (f, ratio, t1, t2, c) = match kit {
        // The two squares at ~540 and ~800 Hz through a band-pass; a fast first
        // decay to a low shelf, then a slower tail.
        Kit::Boom8 => (540.0, 800.0 / 540.0, 0.012, 0.28, 2640.0),
        Kit::Punch9 => (560.0, 1.5, 0.02, 0.18, 2400.0),
        Kit::Compact6 => (880.0, 1.33, 0.015, 0.14, 2800.0),
        Kit::Digital7 => (587.0, 1.46, 0.02, 0.22, 2500.0),
        Kit::Rhythm78 => (587.0, 1.4, 0.02, 0.20, 2200.0),
        Kit::Rhythm8k => (620.0, 1.42, 0.016, 0.16, 2300.0),
    };
    let layers = l4(
        Layer::pair(f * ft, ratio, t1 * dk, 0.9).filter(Filt::Bp, c * lerp(0.7, 1.4, tone), 0.9),
        Layer::pair(f * ft, ratio, t2 * dk, 0.35).filter(Filt::Bp, c * lerp(0.7, 1.4, tone), 0.9),
        Layer::noise(0.003, 0.6 * sn).filter(Filt::Hp, 3000.0, 0.7),
        Layer::OFF,
    );
    let (bits, hold) = digital(kit);
    Recipe { layers, metal: [0.0; 6], gain: 0.8, drive: 1.2, lp: 0.0, bits, hold }
}

fn clave(kit: Kit, p: P) -> Recipe {
    let ft = tm(p.tune, 0.4);
    let dk = dm(p.decay);
    let tone = p.tone;
    let sn = p.snap;
    let (f, t) = match kit {
        Kit::Boom8 => (2500.0, 0.022),
        Kit::Punch9 => (2800.0, 0.018),
        Kit::Compact6 => (2650.0, 0.020),
        Kit::Digital7 => (2400.0, 0.030),
        Kit::Rhythm78 => (2300.0, 0.040),
        Kit::Rhythm8k => (2400.0, 0.050),
    };
    // Each machine's second partial sits at a different interval.
    let ratio = match kit {
        Kit::Punch9 => 1.5,
        Kit::Compact6 => 1.12,
        Kit::Digital7 => 1.33,
        _ => 1.25,
    };
    let layers = l4(
        Layer::ring(f * ft, t * dk, 1.0).pulse(0.0003),
        Layer::ring(f * ft * ratio, t * dk * 0.6, 0.3).pulse(0.0003),
        Layer::noise(0.0015, 0.6 * sn).filter(Filt::Bp, 3000.0, 1.0),
        Layer::OFF,
    );
    let (bits, hold) = digital(kit);
    Recipe { layers, metal: [0.0; 6], gain: 0.9, drive: 1.1, lp: lerp(3000.0, 16000.0, tone), bits, hold }
}

fn maracas(kit: Kit, p: P) -> Recipe {
    let ft = tm(p.tune, 0.4);
    let dk = dm(p.decay);
    let tone = p.tone;
    // ATTACK: how quickly the shaken beads swell to full level.
    let atk = lerp(0.016, 0.0015, p.snap);
    let (t, c) = match kit {
        Kit::Rhythm78 => (0.05, 6000.0),
        Kit::Rhythm8k => (0.04, 7200.0),
        Kit::Boom8 => (0.028, 6500.0),
        Kit::Punch9 => (0.045, 8200.0),
        Kit::Compact6 => (0.025, 6800.0),
        Kit::Digital7 => (0.03, 6500.0),
    };
    let layers = l4(
        Layer::noise(t * dk, 1.0).filter(Filt::Hp, lerp(4500.0, 8000.0, tone) * ft, 0.8).attack(atk),
        Layer::noise(t * dk * 0.7, if kit == Kit::Punch9 { 0.9 } else { 0.3 }).filter(Filt::Bp, c * ft, 1.6).attack(atk),
        Layer::OFF,
        Layer::OFF,
    );
    let (bits, hold) = digital(kit);
    Recipe { layers, metal: [0.0; 6], gain: 0.8, drive: 0.0, lp: 0.0, bits, hold }
}

fn conga(kit: Kit, p: P) -> Recipe {
    let ft = tm(p.tune, 0.7);
    let dk = dm(p.decay);
    let tone = p.tone;
    let sn = p.snap;
    let layers = match kit {
        Kit::Boom8 => l4(Layer::ring(330.0 * ft, 0.16 * dk, 1.0).sweep(400.0 * ft, 0.006).pulse(0.0006), Layer::noise(0.004, 0.5 * sn).filter(Filt::Bp, 1800.0, 1.0), Layer::OFF, Layer::OFF),
        Kit::Punch9 => l4(Layer::tone(Src::Sine, 300.0 * ft, 0.15 * dk, 1.0).sweep(420.0 * ft, 0.01), Layer::noise(0.005, 0.5 * sn).filter(Filt::Bp, 2000.0, 1.0), Layer::OFF, Layer::OFF),
        Kit::Compact6 => l4(Layer::tone(Src::Tri, 320.0 * ft, 0.12 * dk, 1.0).sweep(400.0 * ft, 0.008), Layer::noise(0.004, 0.5 * sn).filter(Filt::Bp, 2200.0, 1.0), Layer::OFF, Layer::OFF),
        Kit::Digital7 => l4(Layer::tone(Src::Sine, 310.0 * ft, 0.18 * dk, 1.0).sweep(380.0 * ft, 0.01), Layer::noise(0.005, 0.5 * sn).filter(Filt::Bp, 1900.0, 1.0), Layer::OFF, Layer::OFF),
        Kit::Rhythm8k => l4(Layer::ring(228.0 * ft, 0.13 * dk, 1.0).sweep(285.0 * ft, 0.006).pulse(0.0005), Layer::noise(0.004, 0.6 * sn).filter(Filt::Bp, 1700.0, 1.0), Layer::OFF, Layer::OFF),
        Kit::Rhythm78 => l4(Layer::ring(215.0 * ft, 0.17 * dk, 1.0).sweep(260.0 * ft, 0.008).pulse(0.0007), Layer::noise(0.005, 0.5 * sn).filter(Filt::Bp, 1500.0, 1.0), Layer::OFF, Layer::OFF),
    };
    let (bits, hold) = digital(kit);
    Recipe { layers, metal: [0.0; 6], gain: 0.95, drive: 1.1, lp: lerp(700.0, 9000.0, tone), bits, hold }
}

fn tambourine(kit: Kit, p: P) -> Recipe {
    let ft = tm(p.tune, 0.4);
    let dk = dm(p.decay);
    let tone = p.tone;
    let sn = p.snap;
    let (t, swell) = match kit {
        Kit::Rhythm78 => (0.14, 0.004),
        Kit::Rhythm8k => (0.11, 0.002),
        Kit::Digital7 => (0.10, 0.001),
        _ => (0.09, 0.001),
    };
    let layers = l4(
        Layer::noise(t * dk, 0.8).filter(Filt::Bp, lerp(5000.0, 9000.0, tone) * ft, 1.2).attack(swell),
        Layer::metal(1.7 * ft, t * dk * 1.3, 0.35).filter(Filt::Hp, 5500.0, 0.7).attack(swell),
        Layer::noise(0.004, 0.1 + 0.9 * sn).filter(Filt::Hp, 6000.0, 0.7),
        Layer::OFF,
    );
    let (bits, hold) = digital(kit);
    Recipe { layers, metal: metal_table(kit), gain: 0.8, drive: 0.0, lp: 0.0, bits, hold }
}

/// The recipe for one hit. `acc` is the accent amount (0 = not accented); it
/// lifts the level and opens up the tone and the attack.
pub fn recipe(kit: Kit, v: usize, dials: [f32; 4], acc: f32) -> Recipe {
    let p = P { tune: dials[0].clamp(0.0, 1.0), decay: dials[1].clamp(0.0, 1.0), tone: (dials[2] + 0.12 * acc).clamp(0.0, 1.0), snap: (dials[3] + 0.25 * acc).clamp(0.0, 1.0) };
    let mut r = match v {
        0 => kick(kit, p),
        1 => snare(kit, p),
        2..=4 => tom(kit, v - 2, p),
        5 => rim(kit, p),
        6 => clap(kit, p),
        7 => hat(kit, false, p),
        8 => hat(kit, true, p),
        9 => cymbal(kit, p),
        10 => ride(kit, p),
        11 => cowbell(kit, p),
        12 => clave(kit, p),
        13 => maracas(kit, p),
        14 => conga(kit, p),
        _ => tambourine(kit, p),
    };
    r.gain *= 1.0 + 0.9 * acc;
    r
}
