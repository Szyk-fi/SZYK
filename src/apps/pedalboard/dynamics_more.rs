//! More dynamics: optical, FET, vari-mu, studio and sustain compressors, a look-ahead limiter, a noise gate, an expander,
//! an envelope-driven ducker, a volume pedal and an auto-swell. One engine (`Dyn`) holds the shared state; each `Kind` is its own
//! detector / gain computer. Gain is computed per sample from a smoothed level in dB, never allocated, and every state is flushed.

use super::defs::*;
use super::dsp::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind { Glow, Fet, Mu, Studio, Sustain, Limit, Gate, Expand, Duck, Volume, Swell }

#[inline]
fn lin_to_db(x: f32) -> f32 { 20.0 * (x + 1e-9).log10() }
/// Soft-knee downward compression: dB of gain (<= 0) for a level in dB.
#[inline]
fn comp_db(level: f32, thr: f32, ratio: f32, knee: f32) -> f32 {
    let over = level - thr;
    let slope = 1.0 / ratio - 1.0;
    if over <= -knee * 0.5 { 0.0 } else if over >= knee * 0.5 { slope * over } else { slope * (over + knee * 0.5).powi(2) / (2.0 * knee) }
}

pub struct Dyn {
    kind: Kind,
    det: Env,
    fast: Env,
    slow: Env,
    gr: f32,
    hist: f32,
    gs: Sm,
    pre: OnePole,
    tone: OnePole,
    dc: DcBlock,
    look: Delay,
    hold: u32,
    open: bool,
    g: f32,
    armed: bool,
    rise: f32,
    peak: f32,
}
impl Dyn {
    fn new(sr: f32, kind: Kind) -> Dyn {
        Dyn {
            kind, det: Env::new(0.005, 0.1, sr), fast: Env::new(0.0005, 0.02, sr), slow: Env::new(0.03, 0.25, sr), gr: 0.0, hist: 0.0, gs: Sm::new(1.0, 0.003, sr),
            pre: OnePole::lp(2500.0, sr), tone: OnePole::lp(1000.0, sr), dc: DcBlock::default(), look: Delay::new(512), hold: 0, open: false, g: 1.0, armed: true, rise: 1.0, peak: 0.0,
        }
    }
}
#[inline]
fn tilt(y: f32, lo: f32, t: f32) -> f32 { lo * (1.5 - t) + (y - lo) * (0.35 + 1.3 * t) }

impl Pedal for Dyn {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let sr = c.sr;
        let Dyn { kind, det, fast, slow, gr, hist, gs, pre, tone, dc, look, hold, open, g, armed, rise, peak } = self;
        match *kind {
            Kind::Glow => {
                // SQUASH, LEVEL, BLEND, CELL
                let thr = lerp(-6.0, -42.0, v[0]);
                let mk = db(lerp(-4.0, 16.0, v[1]));
                let (rel_lo, rel_hi) = if v[3] > 0.5 { (0.25, 3.0) } else { (0.08, 1.4) };
                det.set(0.012, 0.06, sr);
                let a_att = time_coef(0.012, sr);
                let a_h = time_coef(2.5, sr);
                for s in io.iter_mut() {
                    let x = *s;
                    let lvl = lin_to_db(det.run(x));
                    let target = -comp_db(lvl, thr, 5.0, 14.0);
                    // the cell remembers how long it has been lit: release slows down
                    *hist += (target.min(30.0) / 30.0 - *hist) * a_h;
                    let rel = time_coef(lerp(rel_lo, rel_hi, hist.clamp(0.0, 1.0)), sr);
                    *gr += (target - *gr) * if target > *gr { a_att } else { rel };
                    *gr = flush(*gr);
                    let wet = x * db(-*gr) * mk;
                    *s = lerp(x * db(lerp(-4.0, 16.0, v[1]) * 0.35), wet, v[2]) * 0.7;
                }
            }
            Kind::Fet => {
                // INPUT, OUTPUT, ATTACK, RELEASE, RATIO
                let ind = lerp(0.0, 30.0, v[0]);
                let ing = db(ind);
                let outg = db(lerp(-24.0, 6.0, v[1]));
                det.set(v[2] * 1e-3, v[3] * 1e-3, sr);
                let ratio = [4.0, 8.0, 12.0, 20.0][(v[4] as usize).min(3)];
                for s in io.iter_mut() {
                    let x = *s * ing;
                    let lvl = lin_to_db(det.run(x));
                    let gdb = comp_db(lvl, -12.0, ratio, 3.0);
                    // the FET grips the peaks and colours them a little
                    let y = knee(x * db(gdb), 1.4);
                    *s = dc.run(y + 0.03 * y * y) * outg * 0.75;
                }
            }
            Kind::Mu => {
                // THRESHOLD, ATTACK, RELEASE, OUTPUT
                let thr = lerp(-4.0, -40.0, v[0]);
                det.set(v[1] * 1e-3, 0.02, sr);
                let a_rel = time_coef(v[2] * 1e-3, sr);
                let outg = db(lerp(-12.0, 12.0, v[3]));
                let mk = db(lerp(0.0, 8.0, v[0]));
                for s in io.iter_mut() {
                    let x = *s;
                    let lvl = lin_to_db(det.run(x));
                    let over = (lvl - thr).max(0.0);
                    // the ratio grows with the reduction, as the tube's gain curve bends
                    let ratio = 1.4 + 0.12 * over;
                    let target = -comp_db(lvl, thr, ratio, 20.0);
                    *gr += (target - *gr) * if target > *gr { time_coef(0.02, sr) } else { a_rel };
                    *gr = flush(*gr);
                    let y = x * db(-*gr) * mk;
                    *s = dc.run(y + 0.08 * y * y - 0.04 * y * y * y) * outg * 0.8;
                }
            }
            Kind::Studio => {
                // THRESHOLD, RATIO, ATTACK, RELEASE, MAKEUP, MIX
                let thr = v[0];
                let ratio = v[1];
                det.set(v[2] * 1e-3, 0.005, sr);
                let a_att = time_coef(v[2] * 1e-3, sr);
                let a_rel = time_coef(v[3] * 1e-3, sr);
                let mk = db(v[4]);
                for s in io.iter_mut() {
                    let x = *s;
                    let lvl = lin_to_db(det.run(x));
                    let target = -comp_db(lvl, thr, ratio, 6.0);
                    *gr += (target - *gr) * if target > *gr { a_att } else { a_rel };
                    *gr = flush(*gr);
                    *s = lerp(x, x * db(-*gr) * mk, v[5]) * 0.8;
                }
            }
            Kind::Sustain => {
                // SUSTAIN, LEVEL, TONE, ATTACK, NOISE
                let thr = lerp(-10.0, -62.0, v[0]);
                let mk = db((-thr * 0.5).min(30.0) * 0.8) * db(lerp(-9.0, 9.0, v[1]));
                let a_att = time_coef(if v[3] > 0.5 { 0.004 } else { 0.0008 }, sr);
                let a_rel = time_coef(0.6, sr);
                det.set(0.001, 0.05, sr);
                tone.set(1000.0, sr);
                let exp_thr = lerp(-90.0, -52.0, v[4]);
                for s in io.iter_mut() {
                    let x = *s;
                    let lvl = lin_to_db(det.run(x));
                    let mut target = -comp_db(lvl, thr, 12.0, 8.0);
                    // below the floor the gain stops rising, so the hiss is not pulled up
                    if lvl < exp_thr { target = (target - (exp_thr - lvl) * 1.5).max(0.0); }
                    let gain = -target;
                    *gr += (gain - *gr) * if gain < *gr { a_att } else { a_rel };
                    *gr = flush(*gr);
                    let y = x * db(*gr) * mk.min(db(30.0));
                    let y = knee(y, 1.2);
                    let lo = tone.lowpass(y);
                    *s = dc.run(tilt(y, lo, v[2])) * 1.5;
                }
            }
            Kind::Limit => {
                // GAIN, CEILING, RELEASE, MODE
                let ing = db(v[0]);
                let ceil = db(v[1]);
                let a_rel = time_coef(v[2] * 1e-3, sr);
                let a_att = time_coef(0.0006, sr);
                let warm = v[3] > 0.5;
                for s in io.iter_mut() {
                    let x = *s * ing;
                    look.push(x);
                    // the detector sees the signal one millisecond before it is heard
                    let a = x.abs();
                    *peak = if a > *peak { a } else { *peak + (a - *peak) * a_rel };
                    *peak = flush(*peak);
                    let tgt = if *peak > ceil { ceil / *peak } else { 1.0 };
                    *g += (tgt - *g) * if tgt < *g { a_att } else { a_rel };
                    *g = flush(*g);
                    let d = look.at(48);
                    let y = d * *g;
                    let y = if warm { knee(y, ceil * 1.1) } else { y };
                    *s = y.clamp(-ceil, ceil);
                }
            }
            Kind::Gate => {
                // THRESHOLD, RELEASE, HOLD, RANGE, MODE
                let thr = db(lerp(-70.0, -20.0, v[0]));
                let a_rel = time_coef(v[1] * 1e-3, sr);
                let hold_n = (v[2] * 1e-3 * sr) as u32;
                let floor = if v[3] <= 0.0 { 0.0 } else { db(lerp(-80.0, -6.0, 1.0 - v[3])) };
                let choke = v[4] > 0.5;
                det.set(0.001, 0.03, sr);
                let a_att = time_coef(0.0015, sr);
                for s in io.iter_mut() {
                    let x = *s;
                    let e = det.run(x);
                    if e > thr * 1.3 { *open = true; *hold = hold_n; }
                    else if e < thr { if *hold > 0 { *hold -= 1 } else { *open = false } }
                    let tgt = if *open { 1.0 } else { floor };
                    *g += (tgt - *g) * if *open { a_att } else if choke { a_rel * 4.0 } else { a_rel };
                    *g = flush(*g);
                    *s = x * *g;
                }
            }
            Kind::Expand => {
                // THRESHOLD, RATIO, ATTACK, RELEASE
                let thr = v[0];
                let ratio = v[1];
                det.set(v[2] * 1e-3, v[3] * 1e-3, sr);
                let a_dn = time_coef(v[3] * 0.5e-3, sr);
                let a_up = time_coef(v[2] * 1e-3, sr);
                for s in io.iter_mut() {
                    let x = *s;
                    let lvl = lin_to_db(det.run(x));
                    let tgt = if lvl < thr { ((lvl - thr) * (ratio - 1.0)).max(-60.0) } else { 0.0 };
                    *gr += (tgt - *gr) * if tgt < *gr { a_dn } else { a_up };
                    *gr = flush(*gr);
                    *s = x * db(*gr);
                }
            }
            Kind::Duck => {
                // DEPTH, TIME, SENSE, LEVEL
                det.set(expmap(v[1], 0.01, 0.5), expmap(v[1], 0.05, 1.5), sr);
                let outg = db(lerp(-6.0, 12.0, v[3]));
                let sens = 4.0 + 40.0 * v[2];
                for s in io.iter_mut() {
                    let x = *s;
                    let e = det.run(x) * sens;
                    // the louder the sustained note, the further the volume sinks under it
                    let duck = e / (1.0 + e);
                    *s = x * (1.0 - v[0] * 0.95 * duck) * outg;
                }
            }
            Kind::Volume => {
                // VOLUME, MIN, TAPER, BOOST
                let pos = v[0];
                let curve = match v[2] as usize { 0 => pos * pos, 1 => pos, _ => pos * pos * pos };
                let tgt = (v[1] + (1.0 - v[1]) * curve) * db(v[3]);
                for s in io.iter_mut() { *s *= gs.next(tgt); }
            }
            Kind::Swell => {
                // SENSE, RISE, LEVEL, SHAPE
                let thr = lerp(0.35, 0.01, v[0]);
                let ratio = lerp(5.0, 1.25, v[0]);
                let step = 1.0 / (v[1] * 1e-3 * sr);
                let outg = db(lerp(-6.0, 9.0, v[2]));
                let soft = v[3] < 0.5;
                fast.set(0.0005, 0.03, sr);
                slow.set(0.02, 0.3, sr);
                for s in io.iter_mut() {
                    let x = *s;
                    look.push(x);
                    let f = fast.run(x);
                    let sl = slow.run(x);
                    if *armed && f > thr && f > sl * ratio { *armed = false; *rise = 0.0; *hold = (0.12 * sr) as u32; }
                    if !*armed && *hold > 0 { *hold -= 1; } else if !*armed && f < thr * 0.7 { *armed = true; }
                    *rise = (*rise + step).min(1.0);
                    let shape = if soft { *rise * *rise * (3.0 - 2.0 * *rise) } else { *rise };
                    // the audio is held back 3 ms so the gain is down before the pick arrives
                    let d = look.at(144);
                    *s = d * shape * outg;
                }
            }
        }
        let _ = (pre, dc);
    }
}

macro_rules! dynm {
    ($make:ident, $kind:expr) => { fn $make(sr: f32) -> Box<dyn Pedal> { Box::new(Dyn::new(sr, $kind)) } };
}
dynm!(make_glow, Kind::Glow);
dynm!(make_fet, Kind::Fet);
dynm!(make_mu, Kind::Mu);
dynm!(make_studio, Kind::Studio);
dynm!(make_sustain, Kind::Sustain);
dynm!(make_limit, Kind::Limit);
dynm!(make_gate, Kind::Gate);
dynm!(make_expand, Kind::Expand);
dynm!(make_duck, Kind::Duck);
dynm!(make_volume, Kind::Volume);
dynm!(make_swell, Kind::Swell);

static GLOW_CTLS: [Ctl; 4] = [knob("SQUASH", 0.5, Unit::pct()), knob("LEVEL", 0.5, Unit::pct()), knob("BLEND", 1.0, Unit::pct()), sw("CELL", &["FAST", "SLOW"], 0)];
static FET_CTLS: [Ctl; 5] = [
    knob("INPUT", 0.45, Unit::pct()), knob("OUTPUT", 0.55, Unit::pct()), knob("ATTACK", 0.3, Unit::log(0.2, 8.0, " ms")), knob("RELEASE", 0.4, Unit::log(50.0, 1100.0, " ms")),
    sw("RATIO", &["4:1", "8:1", "12:1", "20:1"], 1),
];
static MU_CTLS: [Ctl; 4] = [knob("THRESHOLD", 0.45, Unit::pct()), knob("ATTACK", 0.4, Unit::log(5.0, 60.0, " ms")), knob("RELEASE", 0.5, Unit::log(200.0, 5000.0, " ms")), knob("OUTPUT", 0.5, Unit::pct())];
static STUDIO_CTLS: [Ctl; 6] = [
    knob("THRESHOLD", 0.45, Unit::db(0.0, -40.0)), knob("RATIO", 0.3, Unit::lin(1.5, 20.0, ":1", 1)), knob("ATTACK", 0.4, Unit::log(0.5, 60.0, " ms")), knob("RELEASE", 0.4, Unit::log(20.0, 1000.0, " ms")),
    knob("MAKEUP", 0.3, Unit::db(0.0, 20.0)), hknob("MIX", 1.0, Unit::pct()),
];
static SUSTAIN_CTLS: [Ctl; 5] = [
    knob("SUSTAIN", 0.55, Unit::pct()), knob("LEVEL", 0.5, Unit::pct()), knob("TONE", 0.5, Unit::pct()), sw("ATTACK", &["FAST", "SOFT"], 0), hknob("NOISE", 0.4, Unit::pct()),
];
static LIMIT_CTLS: [Ctl; 4] = [knob("GAIN", 0.4, Unit::db(0.0, 24.0)), knob("CEILING", 0.8, Unit::db(-12.0, 0.0)), knob("RELEASE", 0.4, Unit::log(10.0, 600.0, " ms")), sw("MODE", &["CLEAN", "WARM"], 0)];
static GATE_CTLS: [Ctl; 5] = [
    knob("THRESHOLD", 0.8, Unit::pct()), knob("RELEASE", 0.4, Unit::log(20.0, 800.0, " ms")), knob("HOLD", 0.2, Unit::lin(0.0, 300.0, " ms", 0)), knob("RANGE", 1.0, Unit::pct()), sw("MODE", &["GATE", "CHOKE"], 0),
];
static EXPAND_CTLS: [Ctl; 4] = [knob("THRESHOLD", 0.8, Unit::db(-60.0, -18.0)), knob("RATIO", 0.35, Unit::lin(1.2, 8.0, ":1", 1)), knob("ATTACK", 0.3, Unit::log(0.5, 40.0, " ms")), knob("RELEASE", 0.4, Unit::log(30.0, 800.0, " ms"))];
static DUCK_CTLS: [Ctl; 4] = [knob("DEPTH", 0.6, Unit::pct()), knob("TIME", 0.4, Unit::pct()), knob("SENSE", 0.5, Unit::pct()), knob("LEVEL", 0.4, Unit::pct())];
static VOLUME_CTLS: [Ctl; 4] = [knob("VOLUME", 0.75, Unit::pct()), knob("MIN", 0.0, Unit::pct()), sw("TAPER", &["AUDIO", "LINEAR", "STEEP"], 0), knob("BOOST", 0.25, Unit::db(0.0, 12.0))];
static SWELL_CTLS: [Ctl; 4] = [knob("SENSE", 0.6, Unit::pct()), knob("RISE", 0.5, Unit::log(30.0, 2500.0, " ms")), knob("LEVEL", 0.5, Unit::pct()), sw("SHAPE", &["SOFT", "LINEAR"], 0)];

pub static DEFS: [PedalDef; 11] = [
    pdef("glow_comp", "Glow Comp", Cat::Dynamics, &GLOW_CTLS, look(0xE9E0C8, 0x3A2F1A, 0x1B1810, 0xFFF6DC, 0x1C170C, 0xFF9A3A, Case::Tall), make_glow,
        "Optical compressor: a lit cell that clamps gently and lets go slower the harder it has worked, with a blend for parallel squash."),
    pdef("fast_grip", "Fast Grip", Cat::Dynamics, &FET_CTLS, look(0x20242C, 0xC9D2E0, 0x0C0E12, 0xE9F0FF, 0xE9F0FF, 0x5ADCFF, Case::Rack), make_fet,
        "FET-style compressor: drive the input into a fixed threshold, with very fast attack and a four-way ratio."),
    pdef("velvet_mu", "Velvet Mu", Cat::Dynamics, &MU_CTLS, look(0x3F5A4A, 0xE6DCC0, 0x101A14, 0xF4F0DC, 0xF4F0DC, 0xFFC25A, Case::Wide), make_mu,
        "Variable-mu compressor: a very soft knee whose ratio rises as it works, slow and glued, with a little tube colour."),
    pdef("studio_comp", "Studio Comp", Cat::Dynamics, &STUDIO_CTLS, look(0x2C3140, 0xD0D6E4, 0x10131A, 0xF0F3FA, 0xF0F3FA, 0x6AE08A, Case::Rack), make_studio,
        "Clean feed-forward compressor with every control: threshold, ratio, attack, release, make-up, and a hidden mix."),
    pdef("long_sustain", "Long Sustain", Cat::Dynamics, &SUSTAIN_CTLS, look(0x7A3B8C, 0xF0DFF6, 0x1E0F26, 0xFAF0FD, 0xFAF0FD, 0xFFD25A, Case::Compact), make_sustain,
        "Heavy sustainer: notes hang on and on, with a tilt tone control and a floor that keeps the hiss from rising."),
    pdef("hard_ceiling", "Hard Ceiling", Cat::Dynamics, &LIMIT_CTLS, look(0x1E1E22, 0xFF6A3A, 0x0A0A0C, 0xFFFFFF, 0xF2F2F4, 0xFF3A3A, Case::Slab), make_limit,
        "Look-ahead limiter: push the gain up and nothing gets past the ceiling, clean or warmly rounded."),
    pdef("quiet_gate", "Quiet Gate", Cat::Dynamics, &GATE_CTLS, look(0x2D4A3A, 0xDCEFE2, 0x0E1A14, 0xF0FFF6, 0xF0FFF6, 0x6AFFA0, Case::Compact), make_gate,
        "Noise gate with hold and range, and a choke mode that shuts the note off hard."),
    pdef("opening_expander", "Opening Expander", Cat::Dynamics, &EXPAND_CTLS, look(0x4A3A2D, 0xEFE0D0, 0x1A120C, 0xFFF4E8, 0xFFF4E8, 0xFFB45A, Case::Wide), make_expand,
        "Downward expander: quiet passages are pushed further down by a ratio you choose, gentler than a gate."),
    pdef("sidestep_duck", "Sidestep Duck", Cat::Dynamics, &DUCK_CTLS, look(0x1F3A5C, 0xD6E6FA, 0x0A1524, 0xEEF5FF, 0xEEF5FF, 0xFF8A5A, Case::Round), make_duck,
        "Envelope ducker: the louder you hold a note, the further the volume sinks, for a breathing, pumping feel."),
    pdef("volume_foot", "Volume Foot", Cat::Dynamics, &VOLUME_CTLS, look(0x8A1F2A, 0xF4DADC, 0x240A0D, 0xFFF0F1, 0xFFF0F1, 0xFFFFFF, Case::Tall), make_volume,
        "Volume pedal: the pedal position, a minimum level, three tapers and a boost at the top."),
    pdef("auto_swell", "Auto Swell", Cat::Dynamics, &SWELL_CTLS, look(0x5A3A1F, 0xF2DDC0, 0x1E1209, 0xFFF3E0, 0xFFF3E0, 0x7AE0FF, Case::Boutique), make_swell,
        "Auto-volume swell: each note starts silent and rises at your chosen speed, so the pick vanishes into a bowed sound."),
];
