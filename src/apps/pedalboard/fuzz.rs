//! More overdrive, distortion, boost and fuzz pedals (each runs its nonlinear section at 4x, like `drive`), plus a bit-crushing fuzz.
//!
//! One small engine, `Stomp`, serves all of them; each `Kind` is its own signal path (gain staging, clipper, tone) with its own controls.
//! None of these copies a circuit's values or a maker's look: the names, faces and blurbs are original, and the nonlinearities are
//! smooth approximations of the *kind* of device they are in the spirit of.

use super::defs::*;
use super::dsp::*;
use std::f32::consts::PI;

fn lvl_gain(l: f32) -> f32 { db(-24.0 + 36.0 * l) }
/// Tilt equaliser around ~1 kHz: 0 = dark, 1 = bright, 0.5 = flat.
#[inline]
fn tilt(y: f32, lo: f32, t: f32) -> f32 { lo * (1.5 - t) + (y - lo) * (0.35 + 1.3 * t) }
#[inline]
fn eq3(b: &mut [Biquad; 3], x: f32) -> f32 { let y = b[0].run(x); let y = b[1].run(y); b[2].run(y) }
#[inline]
fn tube(x: f32, vp: f32, vn: f32, bias: f32) -> f32 { knee2(x + bias, vp, vn) - knee2(bias, vp, vn) }

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind { Clean, Tube, Treble, Metal, Tape, Warm, Octa, Velcro, Bender, Fold, Slam, Blue, Crunch, Bit }

pub struct Stomp {
    kind: Kind,
    os: Os4,
    pre: OnePole,
    lf: OnePole,
    low: OnePole,
    tone: OnePole,
    post: OnePole,
    eq: [Biquad; 3],
    dc: DcBlock,
    env: Env,
    gg: f32,
    open: bool,
    sag: f32,
    ph: f32,
    held: f32,
}
impl Stomp {
    fn new(sr: f32, kind: Kind) -> Stomp {
        let s4 = sr * 4.0;
        Stomp {
            kind, os: Os4::new(), pre: OnePole::lp(100.0, s4), lf: OnePole::lp(8000.0, s4), low: OnePole::lp(150.0, s4), tone: OnePole::lp(1000.0, sr), post: OnePole::lp(8000.0, sr),
            eq: [Biquad::lowshelf(120.0, 0.0, sr), Biquad::peak(900.0, 0.8, 0.0, sr), Biquad::highshelf(3500.0, 0.0, sr)], dc: DcBlock::default(), env: Env::new(0.002, 0.05, sr),
            gg: 1.0, open: true, sag: 0.0, ph: 0.0, held: 0.0,
        }
    }
}

impl Pedal for Stomp {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let (sr, s4) = (c.sr, c.sr * 4.0);
        let Stomp { kind, os, pre, lf, low, tone, post, eq, dc, env, gg, open, sag, ph, held } = self;
        match *kind {
            Kind::Clean => {
                // GAIN, TONE, LEVEL, MODE
                let g = db(lerp(0.0, 30.0, v[0]));
                let mode = v[3] as usize;
                eq[0].retune(Biquad::lowshelf(120.0, if mode == 2 { 4.0 } else { 0.0 }, sr));
                eq[2].retune(Biquad::highshelf(3000.0, if mode == 1 { 6.0 } else { 0.0 }, sr));
                tone.set(1000.0, sr);
                let lg = lvl_gain(v[2]) * 0.9;
                for s in io.iter_mut() {
                    let y = os.run(*s, |u| knee(u * g, 1.6));
                    let y = eq3(eq, y);
                    let lo = tone.lowpass(y);
                    *s = dc.run(tilt(y, lo, v[1])) * lg / (1.0 + 0.02 * g);
                }
            }
            Kind::Tube => {
                // DRIVE, BASS, TREBLE, LEVEL
                let (g1, g2) = (1.0 + 25.0 * v[0], 1.0 + 6.0 * v[0]);
                pre.set(80.0, s4);
                lf.set(9000.0, s4);
                eq[0].retune(Biquad::lowshelf(120.0, (v[1] - 0.5) * 14.0, sr));
                eq[2].retune(Biquad::highshelf(3500.0, (v[2] - 0.5) * 14.0, sr));
                let lg = lvl_gain(v[3]) * 0.5;
                for s in io.iter_mut() {
                    let y = os.run(*s, |u| {
                        let a = tube(u * g1, 1.0, 0.8, 0.2);
                        let a = pre.highpass(a);
                        lf.lowpass(tube(a * g2, 1.2, 0.9, 0.15))
                    });
                    *s = dc.run(eq3(eq, y)) * lg;
                }
            }
            Kind::Treble => {
                // GAIN, TONE, LEVEL, TRANSISTOR
                let g = 1.0 + 40.0 * v[0].powf(1.5);
                pre.set(expmap(v[1], 250.0, 2000.0), s4);
                lf.set(8000.0, s4);
                let vf = if v[3] > 0.5 { 0.6 } else { 0.35 };
                let lg = lvl_gain(v[2]) * 0.8;
                for s in io.iter_mut() {
                    let y = os.run(*s, |u| lf.lowpass(knee2(pre.highpass(u) * g, vf, vf * 1.4)));
                    *s = dc.run(y) * lg;
                }
            }
            Kind::Metal => {
                // DIST, LOW, HIGH, LEVEL, MID, MID FREQ
                let g = 1.0 + 300.0 * v[0].powf(1.5);
                pre.set(100.0, s4);
                lf.set((3.0e6 / g).clamp(2500.0, 12000.0), s4);
                eq[0].retune(Biquad::lowshelf(100.0, (v[1] - 0.5) * 24.0, sr));
                eq[1].retune(Biquad::peak(v[5], 1.2, (v[4] - 0.5) * 30.0, sr));
                eq[2].retune(Biquad::highshelf(5500.0, (v[2] - 0.5) * 24.0, sr));
                let lg = lvl_gain(v[3]) * 0.55;
                for s in io.iter_mut() {
                    let y = os.run(*s, |u| {
                        let b = lf.lowpass(pre.highpass(u) * g);
                        knee(clip4(b, 0.5) * 2.0, 1.0)
                    });
                    *s = dc.run(eq3(eq, y)) * lg;
                }
            }
            Kind::Tape => {
                // DRIVE, WARMTH, HEAD BUMP, LEVEL
                let g = db(lerp(0.0, 24.0, v[0]));
                post.set(expmap(1.0 - v[1], 3000.0, 16000.0), sr);
                eq[0].retune(Biquad::lowshelf(90.0, v[2] * 7.0, sr));
                let lg = lvl_gain(v[3]) * 0.85 / (1.0 + 0.03 * g);
                for s in io.iter_mut() {
                    let y = os.run(*s, |u| { let a = u * g * 0.6; knee(a + 0.12 * a * a, 0.9) });
                    *s = dc.run(eq[0].run(post.lowpass(y))) * lg;
                }
            }
            Kind::Warm => {
                // GAIN, BASS, TREBLE, LEVEL, IRON
                let kk = 1.0 + 4.0 * v[4];
                let g = 1.0 + 10.0 * v[0].powf(1.5);
                low.set(150.0, s4);
                eq[0].retune(Biquad::lowshelf(120.0, (v[1] - 0.5) * 14.0, sr));
                eq[2].retune(Biquad::highshelf(4000.0, (v[2] - 0.5) * 14.0, sr));
                let lg = lvl_gain(v[3]) * 0.9 / (1.0 + 0.05 * g);
                for s in io.iter_mut() {
                    let y = os.run(*s, |u| {
                        // the core saturates on low frequencies first
                        let lo = low.lowpass(u);
                        let a = u - lo + knee(lo * kk, 1.0) / kk;
                        tube(a * g, 1.2, 0.9, 0.1)
                    });
                    *s = dc.run(eq3(eq, y)) * lg;
                }
            }
            Kind::Octa => {
                // FUZZ, OCTAVE, TONE, LEVEL
                let g = 1.0 + 60.0 * v[0].powf(1.5);
                pre.set(100.0, s4);
                post.set(expmap(v[2], 1200.0, 9000.0), sr);
                let lg = lvl_gain(v[3]) * 0.8;
                let o = v[1];
                for s in io.iter_mut() {
                    let y = os.run(*s, |u| {
                        let a = clip4(pre.highpass(u) * g, 0.5);
                        // full-wave rectification doubles the frequency: the octave
                        a * (1.0 - 0.6 * o) + (a.abs() - 0.25) * 2.2 * o
                    });
                    *s = post.lowpass(dc.run(y)) * lg;
                }
            }
            Kind::Velcro => {
                // FUZZ, GATE, DECAY, LEVEL, TONE
                let g = 1.0 + 80.0 * v[0].powf(1.5);
                let thr = expmap(v[1], 0.01, 0.4);
                let rel = time_coef(expmap(v[2], 0.02, 0.6), sr);
                post.set(expmap(v[4], 1500.0, 9000.0), sr);
                lf.set(6000.0, s4);
                let lg = lvl_gain(v[3]) * 0.55;
                for s in io.iter_mut() {
                    let e = env.run(*s);
                    if e > thr * 1.5 { *open = true } else if e < thr { *open = false }
                    *gg += ((if *open { 1.0 } else { 0.0 }) - *gg) * if *open { 0.2 } else { rel };
                    let gated = *s * *gg;
                    let y = os.run(gated, |u| knee(clip4(lf.lowpass(u * g), 0.4) * 2.2, 0.85));
                    *s = post.lowpass(dc.run(y)) * lg;
                }
            }
            Kind::Bender => {
                // FUZZ, TONE, LEVEL, ATTACK, TRANSISTOR
                let g2 = 1.0 + 40.0 * v[0].powf(1.5);
                let (vp, vn) = if v[4] > 0.5 { (0.6, 0.7) } else { (0.35, 0.7) };
                pre.set(80.0, s4);
                lf.set(6500.0, s4);
                eq[1].retune(Biquad::peak(800.0, 0.8, -4.0, sr));
                tone.set(1000.0, sr);
                let lg = lvl_gain(v[2]) * 1.0;
                for s in io.iter_mut() {
                    let y = os.run(*s, |u| {
                        let a = knee2(pre.highpass(u * 6.0), 1.0, 0.8);
                        lf.lowpass(knee2(a * g2 * 0.4, vp, vn))
                    });
                    let y = eq3(eq, y);
                    let lo = tone.lowpass(y);
                    let y = tilt(y, lo, v[1]);
                    // the starved supply gives under a loud note
                    *sag += (y.abs() - *sag) * 0.002;
                    *s = dc.run(y / (1.0 + v[3] * 1.5 * *sag)) * lg;
                }
            }
            Kind::Fold => {
                // FUZZ, FOLD, TONE, LEVEL
                let g = 1.0 + 20.0 * v[0].powf(1.5);
                let kf = 1.0 + 7.0 * v[1];
                post.set(expmap(v[2], 1500.0, 9000.0), sr);
                let lg = lvl_gain(v[3]) * 0.8;
                for s in io.iter_mut() {
                    let y = os.run(*s, |u| {
                        let a = knee(u * g, 1.0);
                        lerp(a, (a * kf).sin(), v[1].min(1.0)) * 0.8
                    });
                    *s = post.lowpass(dc.run(y)) * lg;
                }
            }
            Kind::Slam => {
                // DIST, TONE, LEVEL, CLIPPING, PRESENCE
                let g = 1.0 + 120.0 * v[0].powf(1.7);
                pre.set(120.0, s4);
                lf.set((4.0e6 / g).clamp(2500.0, 12000.0), s4);
                tone.set(1000.0, sr);
                eq[2].retune(Biquad::highshelf(3500.0, (v[4] - 0.5) * 16.0, sr));
                let clip = v[3] as usize;
                let lg = lvl_gain(v[2]) * 0.8;
                for s in io.iter_mut() {
                    let y = os.run(*s, |u| {
                        let b = lf.lowpass(pre.highpass(u) * g);
                        match clip { 0 => knee(b, 0.9), 1 => clip4(b, 0.45), _ => clip4(b, 1.2) }
                    });
                    let lo = tone.lowpass(y);
                    *s = dc.run(eq3(eq, tilt(y, lo, v[1]))) * lg;
                }
            }
            Kind::Blue => {
                // GAIN, TONE, LEVEL, VOICING
                let g = 1.0 + 14.0 * v[0].powf(1.4);
                let voicing = v[3] as usize;
                eq[1].retune(Biquad::peak(900.0, 0.8, if voicing == 1 { 4.0 } else { 0.0 }, sr));
                eq[0].retune(Biquad::lowshelf(150.0, match voicing { 0 => -4.0, 2 => 4.0, _ => 0.0 }, sr));
                tone.set(1000.0, sr);
                let lg = lvl_gain(v[2]) * 0.9;
                for s in io.iter_mut() {
                    let y = os.run(*s, |u| knee2(u * g, 0.9, 0.75) * 0.75 + u * 0.35 * (1.0 - v[0]));
                    let y = eq3(eq, y);
                    let lo = tone.lowpass(y);
                    *s = dc.run(tilt(y, lo, v[1])) * lg;
                }
            }
            Kind::Crunch => {
                // GAIN, TONE, LEVEL, PRESENCE, VOICE
                let g = 1.0 + 50.0 * v[0].powf(1.6);
                let voice = v[4] as usize;
                pre.set([80.0, 110.0, 160.0][voice.min(2)], s4);
                lf.set(7000.0, s4);
                eq[1].retune(Biquad::peak([650.0, 800.0, 1100.0][voice.min(2)], 0.8, 5.0, sr));
                eq[2].retune(Biquad::highshelf(3500.0, (v[3] - 0.5) * 14.0, sr));
                tone.set(1000.0, sr);
                let lg = lvl_gain(v[2]) * 0.4;
                for s in io.iter_mut() {
                    let y = os.run(*s, |u| {
                        let a = tube(pre.highpass(u) * g * 0.5, 1.0, 0.8, 0.12);
                        lf.lowpass(tube(a * (1.0 + g * 0.3), 1.0, 0.8, 0.1))
                    });
                    let y = eq3(eq, y);
                    let lo = tone.lowpass(y);
                    *s = dc.run(tilt(y, lo, v[1])) * lg;
                }
            }
            Kind::Bit => {
                // FUZZ, BITS, RATE, LEVEL
                let g = db(lerp(0.0, 30.0, v[0]));
                let lv = (v[1]).exp2();
                let inc = (v[2] / sr).min(1.0);
                let lg = lvl_gain(v[3]) * 0.8;
                for s in io.iter_mut() {
                    let y = os.run(*s, |u| knee(u * g, 0.8));
                    *ph += inc;
                    if *ph >= 1.0 {
                        *ph -= 1.0;
                        *held = ((y * 0.5 + 0.5) * lv).floor() / lv * 2.0 - 1.0 + 1.0 / lv;
                    }
                    *s = dc.run(*held) * lg;
                }
            }
        }
        let _ = PI;
    }
}

macro_rules! stomp {
    ($make:ident, $kind:expr) => { fn $make(sr: f32) -> Box<dyn Pedal> { Box::new(Stomp::new(sr, $kind)) } };
}
stomp!(make_clean, Kind::Clean);
stomp!(make_tube, Kind::Tube);
stomp!(make_treble, Kind::Treble);
stomp!(make_metal, Kind::Metal);
stomp!(make_tape, Kind::Tape);
stomp!(make_warm, Kind::Warm);
stomp!(make_octa, Kind::Octa);
stomp!(make_velcro, Kind::Velcro);
stomp!(make_bender, Kind::Bender);
stomp!(make_fold, Kind::Fold);
stomp!(make_slam, Kind::Slam);
stomp!(make_blue, Kind::Blue);
stomp!(make_crunch, Kind::Crunch);
stomp!(make_bit, Kind::Bit);

static CLEAN_CTLS: [Ctl; 4] = [knob("GAIN", 0.4, Unit::pct()), knob("TONE", 0.5, Unit::pct()), knob("LEVEL", 0.5, Unit::pct()), sw("MODE", &["FLAT", "BRIGHT", "FULL"], 0)];
static TUBE_CTLS: [Ctl; 4] = [knob("DRIVE", 0.45, Unit::pct()), knob("BASS", 0.5, Unit::pct()), knob("TREBLE", 0.5, Unit::pct()), knob("LEVEL", 0.5, Unit::pct())];
static TREBLE_CTLS: [Ctl; 4] = [knob("GAIN", 0.5, Unit::pct()), knob("TONE", 0.5, Unit::pct()), knob("LEVEL", 0.5, Unit::pct()), sw("TRANSISTOR", &["GE", "SI"], 0)];
static METAL_CTLS: [Ctl; 6] = [
    knob("DIST", 0.6, Unit::pct()), knob("LOW", 0.5, Unit::pct()), knob("HIGH", 0.5, Unit::pct()), knob("LEVEL", 0.5, Unit::pct()),
    hknob("MID", 0.4, Unit::pct()), hknob("MID FREQ", 0.5, Unit::log(200.0, 5000.0, " Hz")),
];
static TAPE_CTLS: [Ctl; 4] = [knob("DRIVE", 0.45, Unit::pct()), knob("WARMTH", 0.5, Unit::pct()), knob("HEAD BUMP", 0.4, Unit::pct()), knob("LEVEL", 0.5, Unit::pct())];
static WARM_CTLS: [Ctl; 5] = [knob("GAIN", 0.4, Unit::pct()), knob("BASS", 0.5, Unit::pct()), knob("TREBLE", 0.5, Unit::pct()), knob("LEVEL", 0.5, Unit::pct()), hknob("IRON", 0.4, Unit::pct())];
static OCTA_CTLS: [Ctl; 4] = [knob("FUZZ", 0.5, Unit::pct()), knob("OCTAVE", 0.5, Unit::pct()), knob("TONE", 0.5, Unit::pct()), knob("LEVEL", 0.5, Unit::pct())];
static VELCRO_CTLS: [Ctl; 5] = [
    knob("FUZZ", 0.55, Unit::pct()), knob("GATE", 0.5, Unit::pct()), knob("DECAY", 0.4, Unit::pct()), knob("LEVEL", 0.5, Unit::pct()), hknob("TONE", 0.5, Unit::pct()),
];
static BENDER_CTLS: [Ctl; 5] = [
    knob("FUZZ", 0.6, Unit::pct()), knob("TONE", 0.5, Unit::pct()), knob("LEVEL", 0.5, Unit::pct()), hknob("SAG", 0.5, Unit::pct()), sw("TRANSISTOR", &["GE", "SI"], 0),
];
static FOLD_CTLS: [Ctl; 4] = [knob("FUZZ", 0.5, Unit::pct()), knob("FOLD", 0.4, Unit::pct()), knob("TONE", 0.5, Unit::pct()), knob("LEVEL", 0.5, Unit::pct())];
static SLAM_CTLS: [Ctl; 5] = [
    knob("DIST", 0.5, Unit::pct()), knob("TONE", 0.5, Unit::pct()), knob("LEVEL", 0.5, Unit::pct()), sw("CLIPPING", &["SOFT", "HARD", "LED"], 1), hknob("PRESENCE", 0.5, Unit::pct()),
];
static BLUE_CTLS: [Ctl; 4] = [knob("GAIN", 0.4, Unit::pct()), knob("TONE", 0.5, Unit::pct()), knob("LEVEL", 0.5, Unit::pct()), sw("VOICING", &["TOUCHY", "MID", "FAT"], 1)];
static CRUNCH_CTLS: [Ctl; 5] = [
    knob("GAIN", 0.5, Unit::pct()), knob("TONE", 0.5, Unit::pct()), knob("LEVEL", 0.5, Unit::pct()), hknob("PRESENCE", 0.5, Unit::pct()), sw("VOICE", &["LOOSE", "BITE", "TIGHT"], 1),
];
static BIT_CTLS: [Ctl; 4] = [
    knob("FUZZ", 0.35, Unit::pct()), knob("BITS", 0.55, Unit::lin(2.0, 14.0, " bit", 0)), knob("RATE", 0.8, Unit::log(1500.0, 48000.0, " Hz")), knob("LEVEL", 0.5, Unit::pct()),
];

pub static DEFS: [PedalDef; 14] = [
    pdef("clean_lift", "Clean Lift", Cat::Drive, &CLEAN_CTLS, look(0xE8E4D4, 0x2B2B2B, 0x1A1A1A, 0xFFFFFF, 0x16140E, 0x4AE0FF, Case::Compact), make_clean,
        "Clean boost: up to thirty decibels of lift that stays open until you push it, with flat, bright and full voicings."),
    pdef("tube_push", "Tube Push", Cat::Drive, &TUBE_CTLS, look(0x6B1F1F, 0xE8D8C0, 0x1A0A0A, 0xF4E8D8, 0xFFEFEF, 0xFFAA33, Case::Boutique), make_tube,
        "Two tube-style stages that warm and thicken the note, with separate bass and treble shelves."),
    pdef("treble_booster", "Treble Booster", Cat::Drive, &TREBLE_CTLS, look(0xC9CED4, 0x30343A, 0x1B1B1B, 0xFFFFFF, 0x101418, 0xFF3030, Case::Compact), make_treble,
        "Germanium or silicon treble boost: a small input cap thins the lows before the gain, so the note cuts and sings."),
    pdef("iron_metal", "Iron Metal", Cat::Drive, &METAL_CTLS, look(0x0F0F12, 0xFF3A2A, 0x2A2A30, 0xFFFFFF, 0xE8E8EC, 0xFF2020, Case::Slab), make_metal,
        "High-gain metal distortion with a tight low end and a three-band equaliser whose middle can be swept."),
    pdef("tape_heat", "Tape Heat", Cat::Drive, &TAPE_CTLS, look(0x8C5A2B, 0x2A1A0A, 0x1E1208, 0xFFF3DC, 0xFFF3DC, 0xFFC04A, Case::Wide), make_tape,
        "Tape saturation: soft compression and even harmonics, a head bump in the lows and a warmth control that rolls off the top."),
    pdef("warm_pre", "Warm Pre", Cat::Drive, &WARM_CTLS, look(0x2F4F4F, 0xD8E8E0, 0x0C1414, 0xF0FFF8, 0xF0FFF8, 0xFFB060, Case::Boutique), make_warm,
        "Preamp boost with a transformer that saturates on the lows first, then a tube stage and two tone shelves."),
    pdef("octa_fuzz", "Octa Fuzz", Cat::Drive, &OCTA_CTLS, look(0x5B2A86, 0xE8D0FF, 0x14081C, 0xF4ECFF, 0xF4ECFF, 0xFFD040, Case::Round), make_octa,
        "Fuzz with a rectified octave blended in: thin, hollow and ringing in the upper register."),
    pdef("velcro_gate", "Velcro Gate", Cat::Drive, &VELCRO_CTLS, look(0x3A3F2A, 0xC8D0A0, 0x12140C, 0xF2F4E0, 0xF2F4E0, 0xFF6A2A, Case::Tall), make_velcro,
        "Gated fuzz that cuts off abruptly as the note decays: tight, spitty and hard to tame."),
    pdef("bender_fuzz", "Bender Fuzz", Cat::Drive, &BENDER_CTLS, look(0x1D2F4F, 0xE8D8A8, 0x0A0F18, 0xEAF2FF, 0xEAF2FF, 0xFFA030, Case::Wide), make_bender,
        "Three-stage transistor fuzz with a scooped middle and a supply that sags under a loud note."),
    pdef("fold_fuzz", "Fold Fuzz", Cat::Drive, &FOLD_CTLS, look(0x0F5F5A, 0xBFFFF0, 0x08201E, 0xE6FFFC, 0xE6FFFC, 0xFF5A8A, Case::Boutique), make_fold,
        "Fuzz into a wavefolder: the peaks fold back on themselves, so the sound gets brighter as you play harder."),
    pdef("slam_dist", "Slam Dist", Cat::Drive, &SLAM_CTLS, look(0xE86A1A, 0x2A1200, 0x1A0A00, 0xFFF0DC, 0x1A0A00, 0xFFFFFF, Case::Compact), make_slam,
        "Hard distortion with soft, hard or LED clipping, a tight low cut and a presence control."),
    pdef("blue_keys", "Blue Keys", Cat::Drive, &BLUE_CTLS, look(0x2C5FA8, 0xE8F0FF, 0x0C1830, 0xF2F6FF, 0xF2F6FF, 0xFFE070, Case::Compact), make_blue,
        "Low-gain overdrive that keeps your clean note underneath: touchy, mid or fat, for blues and breakup."),
    pdef("crunch_box", "Crunch Box", Cat::Drive, &CRUNCH_CTLS, look(0xB8322A, 0xFFE8C0, 0x1A0806, 0xFFF1EA, 0xFFF1EA, 0xFFFFFF, Case::Slab), make_crunch,
        "Amp-in-a-box crunch: two stages, a mid-forward voicing you can loosen or tighten, and a presence shelf."),
    pdef("bit_fuzz", "Bit Fuzz", Cat::LoFi, &BIT_CTLS, look(0x2A2A2A, 0xFF9AD0, 0x101010, 0xFFFFFF, 0xFF9AD0, 0x6AFF9A, Case::Slab), make_bit,
        "Fuzz into a bit crusher: choose the bit depth and the sample rate, and let the aliasing in."),
];
