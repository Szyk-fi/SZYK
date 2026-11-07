//! Lo-fi: a tape degrader (wow, flutter, saturation, dropouts, snags, stop) and a sample-rate / bit-depth
//! crusher with vinyl surface noise. The degrader is mono; the stereo dips of the pedals it is inspired by
//! (mono-to-stereo, spread) have nothing to act on here and are not offered.

use super::defs::*;
use super::dsp::*;

// ---------------------------------------------------------------- Tape Loss
static LOSS_CTLS: [Ctl; 13] = [
    knob("WOW", 0.3, Unit::pct()), knob("VOLUME", 0.5, Unit::db(-12.0, 9.0)), knob("SATURATE", 0.35, Unit::pct()), knob("FAILURE", 0.2, Unit::pct()), knob("FLUTTER", 0.3, Unit::pct()),
    sw("MODEL", &["FERRIC", "CHROME", "METAL", "WORN"], 0), sw("PERFORM", &["STOP", "FILTER", "FAIL"], 0), sw("NOISE", &["NONE", "MILD", "HEAVY"], 1), sw("DRY", &["NONE", "SMALL", "UNITY"], 0),
    dip("DRY TYPE", false), dip("DROP BYPASS", false), dip("SNAG BYPASS", false), dip("HUM BYPASS", false),
];
pub struct Loss { d: Delay, wow: Drift, fl: Phase, fln: Drift, n: Noise, bump: Biquad, hf1: Biquad, hf2: Biquad, hum: Phase, hum_lp: OnePole, base: f32, speed: f32, snag: f32, snag_t: f32,
    drop_env: f32, drop_t: f32, dc: DcBlock, dry_sat: DcBlock, fade: f32 }
impl Loss {
    pub fn new(sr: f32) -> Self {
        Loss { d: Delay::new((sr * 2.2) as usize), wow: Drift::new(61, 0.7, sr), fl: Phase(0.0), fln: Drift::new(62, 30.0, sr), n: Noise::new(63), bump: Biquad::peak(90.0, 0.8, 2.0, sr),
            hf1: Biquad::lowpass(11000.0, 0.7, sr), hf2: Biquad::lowpass(11000.0, 0.7, sr), hum: Phase(0.0), hum_lp: OnePole::lp(400.0, sr), base: 0.03 * sr, speed: 1.0, snag: 0.0, snag_t: 0.0,
            drop_env: 1.0, drop_t: 1.0, dc: DcBlock::default(), dry_sat: DcBlock::default(), fade: 1.0 }
    }
}
impl Pedal for Loss {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let (hf, bump_db, wear) = [(11000.0f32, 2.0f32, 0.0f32), (14000.0, 1.0, 0.0), (17000.0, 0.0, 0.0), (6500.0, 3.0, 0.4)][(v[5] as usize).min(3)];
        let perform = v[6] as usize;
        let engaged = c.aux;
        let failure = if engaged && perform == 2 { 1.0 } else { v[3] };
        let bypass_model = engaged && perform == 1;
        let stopping = engaged && perform == 0;
        let hf_fc = (hf * (1.0 - 0.6 * failure) * (1.0 - 0.4 * wear)).max(1500.0);
        self.hf1.retune(Biquad::lowpass(hf_fc, 0.7, c.sr));
        self.hf2.retune(Biquad::lowpass(hf_fc * 1.05, 0.6, c.sr));
        self.bump.retune(Biquad::peak(90.0, 0.8, bump_db, c.sr));
        let noise_amt = [0.0f32, 0.0012, 0.006][(v[7] as usize).min(2)] * (1.0 + 2.0 * wear);
        let hum_amt = if v[12] > 0.5 { 0.0 } else { noise_amt * 0.6 };
        let dry_g = [0.0f32, 0.3, 1.0][(v[8] as usize).min(2)];
        let drive = 1.0 + 6.0 * v[2];
        let wow_d = (0.0005 + 0.0035 * v[0] + 0.002 * wear) * c.sr;
        let flut_d = (0.00003 + 0.0006 * v[4] + 0.0003 * failure) * c.sr;
        let g = db(v[1]) * (1.0 + 0.4 * v[2]);
        let drop_p = if v[10] > 0.5 { 0.0 } else { failure * failure * 3.0 / c.sr };
        let snag_p = if v[11] > 0.5 { 0.0 } else { failure * failure * 1.4 / c.sr };
        let Loss { d, wow, fl, fln, n, bump, hf1, hf2, hum, hum_lp, base, speed, snag, snag_t, drop_env, drop_t, dc, dry_sat, fade } = self;
        for s in io.iter_mut() {
            let x = *s;
            // tape stop: speed ramps to zero in about a second, then climbs back above 1 until the buffer catches up
            if stopping { *speed = (*speed - 1.0 / (0.9 * c.sr)).max(0.0); } else if *speed < 1.0 { *speed = (*speed + 1.0 / (0.45 * c.sr)).min(1.0); }
            let mut sp = *speed;
            if !stopping && *fade > 0.0 { sp += 0.4; }
            let lag = *base + 0.0;
            let _ = lag;
            // snag: a brief pitch jerk
            if n.uni() < snag_p { *snag_t = 1.0; *snag = (n.white() * 0.5 + 0.3) * 0.02 * failure; }
            *snag_t = (*snag_t - 1.0 / (0.06 * c.sr)).max(0.0);
            sp += *snag * *snag_t;
            let rec = {
                let y = if bypass_model { x } else { tanh_f(x * drive) / (1.0 + 0.5 * (drive - 1.0)).sqrt() + if v[2] > 0.0 { 0.04 * v[2] * (x * drive).abs() } else { 0.0 } };
                dc.run(y)
            };
            d.push(rec);
            let fl_v = sine(fl.step(7.0 + 2.0 * fln.next(), c.sr)) + 0.4 * fln.next();
            let mut dd = *base + wow.next() * wow_d + fl_v * flut_d;
            // the stop is a delay that grows at (1 - speed) samples per sample; track it as extra delay
            *fade = (*fade + (1.0 - sp)).clamp(0.0, 2.0 * c.sr);
            dd += *fade;
            let mut y = d.cubic(dd.clamp(2.0, 2.15 * c.sr));
            if !bypass_model { y = hf2.run(hf1.run(bump.run(y))); }
            // dropouts
            if n.uni() < drop_p { *drop_t = 0.0; }
            *drop_t = (*drop_t + 1.0 / c.sr * 4.0).min(1.0);
            let tgt = if *drop_t < 1.0 { 0.1 + 0.9 * *drop_t } else { 1.0 };
            *drop_env += (tgt - *drop_env) * 0.02;
            y *= *drop_env;
            if *fade > 1.0 { y *= (1.0 - *fade / (2.0 * c.sr)).max(0.0).sqrt(); }
            // noise: hiss, plus a mechanical hum with thumps
            let thump = if n.uni() < 0.00004 { n.white() * 0.5 } else { 0.0 };
            let mech = hum_lp.lowpass(n.white() * 0.8 + thump) * 2.0 + sine(hum.step(60.0, c.sr)) * 0.25;
            y += n.white() * noise_amt + mech * hum_amt;
            let dry = if v[9] > 0.5 { tanh_f(x * (1.0 + 2.0 * v[2])) } else { x };
            let _ = dry_sat;
            *s = (y * g + dry * dry_g * 0.9).clamp(-4.0, 4.0);
        }
    }
}
mk!(make_loss, Loss);

// ---------------------------------------------------------------- Crush Lo-Fi
static CRUSH_CTLS: [Ctl; 9] = [
    knob("RATE", 0.7, Unit::log(1500.0, 48000.0, " Hz")), knob("BITS", 0.75, Unit::lin(3.0, 16.0, " bit", 0)), knob("SURFACE", 0.4, Unit::pct()), knob("WOW", 0.3, Unit::pct()),
    knob("TONE", 0.6, Unit::log(1200.0, 14000.0, " Hz")), knob("MIX", 1.0, Unit::pct()), sw("NOISE", &["DUST", "HISS", "CRACKLE"], 2),
    dip("RAW ALIAS", false), hknob("RUMBLE", 0.3, Unit::pct()),
];
pub struct Crush { aa: [Biquad; 2], hold: f32, acc: f32, d: Delay, wow: Drift, ph: Phase, n: Noise, click: f32, tone: OnePole, hiss: OnePole, rumble: OnePole, tone2: OnePole }
impl Crush {
    pub fn new(sr: f32) -> Self {
        let b = Biquad::lowpass(8000.0, 0.7, sr);
        Crush { aa: [b, b], hold: 0.0, acc: 0.0, d: Delay::new(2048), wow: Drift::new(81, 0.5, sr), ph: Phase(0.0), n: Noise::new(82), click: 0.0, tone: OnePole::lp(6000.0, sr), hiss: OnePole::lp(6000.0, sr), rumble: OnePole::lp(35.0, sr), tone2: OnePole::lp(6000.0, sr) }
    }
}
impl Pedal for Crush {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let rate = v[0].min(c.sr);
        let q = 2f32.powf(v[1].round() - 1.0);
        let raw = v[7] > 0.5;
        if !raw { let b = Biquad::lowpass((rate * 0.45).min(c.sr * 0.45), 0.7, c.sr); self.aa[0].retune(b); self.aa[1].retune(b); } else { let b = Biquad::lowpass(c.sr * 0.45, 0.7, c.sr); self.aa[0].retune(b); self.aa[1].retune(b); }
        self.tone.set(v[4], c.sr);
        self.tone2.set(v[4], c.sr);
        let (dens, hiss_g, crack_g) = match v[6] as usize { 0 => (3.0f32, 0.0006f32, 0.12f32), 1 => (0.5, 0.01, 0.02), _ => (14.0, 0.002, 0.2) };
        let dens = dens * v[2] * 2.0 / c.sr;
        let step = rate / c.sr;
        let Crush { aa, hold, acc, d, wow, ph, n, click, tone, hiss, rumble, tone2 } = self;
        for s in io.iter_mut() {
            let x = *s;
            // wow of a warped record: one turn of the platter every 1.8 s plus a little drift
            let dly = 30.0 + (sine(ph.step(0.555, c.sr)) * 0.5 + wow.next() * 0.3) * v[3] * 24.0;
            d.push(x);
            let xin = d.cubic(dly.max(2.0));
            let xin = aa[0].run(xin);
            let xin = aa[1].run(xin);
            *acc += step;
            if *acc >= 1.0 { *acc -= 1.0; *hold = xin; } // zero-order hold: the images are the point
            let crushed = ((*hold * q).round() / q).clamp(-1.0, 1.0);
            // surface: random clicks that ring briefly, hiss, and platter rumble
            if n.uni() < dens { *click = n.white() * crack_g * (0.5 + 2.0 * n.uni()); }
            *click *= 0.93;
            let surface = *click + hiss.lowpass(n.white()) * hiss_g * (0.5 + v[2]) + rumble.lowpass(n.white()) * 0.01 * v[8];
            let w = tone2.lowpass(tone.lowpass(crushed)) + surface;
            *s = lerp(x, w, v[5]);
        }
    }
}
mk!(make_crush, Crush);

pub static DEFS: [PedalDef; 2] = [
    PedalDef { id: "tape_loss", name: "Tape Loss", cat: Cat::LoFi, ctls: &LOSS_CTLS, trails: false, aux: Some("PERFORM"), ramp_face: true,
        look: look(0xB8D4E3, 0x16323F, 0x10242E, 0xEAF6FC, 0x0C1E27, 0xFF5252, Case::Boutique), make: make_loss,
        blurb: "Degrades like a worn tape deck: wow, flutter, saturation, dropouts, pitch snags, hiss and hum, with stop / filter / fail on the footswitch." },
    PedalDef { id: "crush_lofi", name: "Crush Lo-Fi", cat: Cat::LoFi, ctls: &CRUSH_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x5B5F66, 0xFFD166, 0x15171A, 0xFFE9A8, 0xFFF1C7, 0xFFD166, Case::Slab), make: make_crush,
        blurb: "Sample-rate and bit-depth reduction on a bent, crackling record: dust, hiss, rumble and wow." },
];
