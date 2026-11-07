//! Delays: BBD echo, interval echo (clock-stepped BBD), tape echo, clean digital delay, reverse echo and an
//! always-recording memory (Echo Collector). All delay memory is allocated in `new`; time changes slew (so
//! turning the time knob bends pitch like the real thing) and tap tempo comes in through `Ctx`.

use super::defs::*;
use super::dsp::*;
use super::modfx::Bbd;

/// Right-channel state of a delay-type pedal. The board runs two instances of every pedal; the left one is the
/// pedal as it always was, the right one has its own delay time (R TIME, a ratio of the left's) or, with
/// PING-PONG, the same time but hears the input half a delay late, so its repeats fall between the left's.
pub struct Side { pub right: bool, pre: Delay }
impl Side {
    pub fn new() -> Side { Side { right: false, pre: Delay::new(2) } }
    pub fn make_right(&mut self, sr: f32) { self.right = true; self.pre = Delay::new((sr * 0.9) as usize); }
    #[inline]
    fn ping(c: &Ctx, dip: f32) -> bool { c.mode == 2 || dip > 0.5 }
    /// Scale for this instance's delay time.
    pub fn k(&self, c: &Ctx, ratio: f32, dip: f32) -> f32 { if self.right && c.mode > 0 && !Self::ping(c, dip) { ratio } else { 1.0 } }
    /// The input to the delay line.
    #[inline]
    pub fn feed(&mut self, x: f32, t: f32, c: &Ctx, dip: f32) -> f32 {
        if self.right && c.mode > 0 && Self::ping(c, dip) { self.pre.push(x); self.pre.cubic(0.5 * t * c.sr) } else { x }
    }
}
impl Default for Side { fn default() -> Self { Side::new() } }

fn sync_secs(c: &Ctx, div: usize, free: f32) -> f32 {
    if c.tapped && div > 0 { 60.0 / c.bpm.max(20.0) * [1.0f32, 0.75, 0.5][(div - 1).min(2)] } else { free }
}

// ---------------------------------------------------------------- Bucket Echo (analog BBD echo with chorus / vibrato)
static BUCKET_CTLS: [Ctl; 11] = [
    knob("BLEND", 0.5, Unit::pct()), knob("FEEDBACK", 0.45, Unit::pct()), knob("DELAY", 0.45, Unit::log(40.0, 550.0, " ms")),
    knob("RATE", 0.3, Unit::log(0.2, 8.0, " Hz")), knob("DEPTH", 0.3, Unit::pct()), knob("LEVEL", 0.5, Unit::db(-12.0, 12.0)),
    sw("MODE", &["ECHO", "CHORUS", "VIBRATO"], 0), hsw("SYNC", &["FREE", "1/4", "DOT 1/8", "1/8"], 0), hknob("AGE", 0.3, Unit::pct()), hknob("R TIME", 0.4, Unit::lin(0.25, 1.5, "x", 2)), dip("PING-PONG", false),
];
pub struct Bucket { sd: Side, bbd: Bbd, ph: Phase, fb: f32, ds: Sm, dc: DcBlock }
impl Bucket { pub fn new(sr: f32) -> Self { Bucket { sd: Side::new(), bbd: Bbd::new(sr, 0.6, 4096.0), ph: Phase(0.0), fb: 0.0, ds: Sm::new(0.2, 0.05, sr), dc: DcBlock::default() } } }
impl Pedal for Bucket {
    fn set_right(&mut self, sr: f32) { self.sd.make_right(sr); self.ph.0 = 0.37; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let t = (sync_secs(c, v[7] as usize, v[2] * 1e-3) * self.sd.k(c, v[9], v[10])).clamp(0.02, 0.55);
        self.bbd.tune(t, v[8]);
        let modamt = [0.0f32, 0.08, 0.16][(v[6] as usize).min(2)] * v[4];
        let fbv = v[1] * 1.04;
        let g = db(v[5]);
        let vib = v[6] as usize == 2;
        let Bucket { bbd, ph, fb, ds, dc, sd } = self;
        for s in io.iter_mut() {
            let p = ph.step(v[3], c.sr);
            let d = ds.next(t) * (1.0 + modamt * sine(p));
            let w = bbd.run(sd.feed(*s, t, c, v[10]) + *fb * fbv, d);
            *fb = flush(knee(dc.run(w), 1.1));
            let wet = w * v[0] * 1.3;
            *s = ((if vib { *s * (1.0 - 0.8 * v[0]) } else { *s * (1.0 - 0.35 * v[0]) }) + wet) * g;
        }
    }
}
mk!(make_bucket, Bucket);

// ---------------------------------------------------------------- Interval Echo (delay time stepped by musical intervals)
static INTERVAL_CTLS: [Ctl; 15] = [
    knob("INT 1", 0.708, Unit::lin(-12.0, 12.0, " st", 0)), knob("INT 2", 0.5, Unit::lin(-12.0, 12.0, " st", 0)), knob("MIX", 0.5, Unit::pct()),
    knob("LPF", 0.6, Unit::log(900.0, 12000.0, " Hz")), knob("REGEN", 0.45, Unit::pct()), knob("GLIDE", 0.35, Unit::log(0.01, 1.5, " s")),
    knob("TIME", 0.4, Unit::log(60.0, 600.0, " ms")), sw("WAVE", &["TRI", "SINE", "SQUARE"], 1), sw("SMOOTH", &["CLEAN", "RANDOM", "GLITCH"], 0),
    dip("MODULATION", false), dip("STEP", false), hknob("AGE", 0.25, Unit::pct()), hsw("SYNC", &["FREE", "1/4", "DOT 1/8", "1/8"], 0), hknob("R TIME", 0.4, Unit::lin(0.25, 1.5, "x", 2)), dip("PING-PONG", false),
];
pub struct Interval { sd: Side, bbd: Bbd, fb: f32, lp: Biquad, dly: Sm, step: usize, clock: f32, ph: Phase, n: Noise, held: f32, last_aux: bool, semi: Sm, dc: DcBlock }
impl Interval {
    pub fn new(sr: f32) -> Self { Interval { sd: Side::new(), bbd: Bbd::new(sr, 0.7, 4096.0), fb: 0.0, lp: Biquad::lowpass(5000.0, 1.0, sr), dly: Sm::new(0.2, 0.05, sr), step: 0, clock: 0.0, ph: Phase(0.0), n: Noise::new(31), held: 0.0, last_aux: false, semi: Sm::new(0.0, 0.1, sr), dc: DcBlock::default() } }
}
impl Pedal for Interval {
    fn set_right(&mut self, sr: f32) { self.sd.make_right(sr); self.n = Noise::new(97); }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let t0 = (sync_secs(c, v[12] as usize, v[6] * 1e-3) * self.sd.k(c, v[13], v[14])).clamp(0.05, 0.6);
        let modmode = v[9] > 0.5;
        let stepmode = v[10] > 0.5;
        let ints = [0.0, v[0].round(), if v[1].abs() < 0.5 { 0.0 } else { v[1].round() }];
        let nsteps = if v[1].abs() < 0.5 { 2 } else { 3 };
        self.lp.retune(Biquad::lowpass(v[3], lerp(2.5, 0.8, ((v[3] - 900.0) / 11100.0).clamp(0.0, 1.0)), c.sr));
        self.bbd.tune(t0, v[11]);
        // Holding the second footswitch is "runaway": regeneration forced past unity (the soft clip keeps it bounded).
        let regen = if c.aux { 1.06 } else { v[4] * 1.02 };
        let glide = time_coef(v[5], c.sr);
        let Interval { bbd, fb, lp, dly, step, clock, ph, n, held, last_aux, semi, dc, sd } = self;
        if stepmode && c.aux && !*last_aux { *step = (*step + 1) % nsteps; }
        *last_aux = c.aux;
        for s in io.iter_mut() {
            if !stepmode {
                *clock += 1.0 / c.sr;
                if *clock >= t0 { *clock -= t0; *step = (*step + 1) % nsteps; }
            }
            // Delay time moves while the clock glides between steps: moving the clock is what changes the pitch of repeats.
            let target = if modmode {
                let p = ph.step(lerp(0.1, 12.0, (v[0] + 12.0) / 24.0), c.sr);
                let w = match v[7] as usize { 0 => tri(p), 1 => sine(p), _ => square(p) };
                let w = match v[8] as usize {
                    0 => w,
                    1 => if p > 0.5 { *held } else { *held = n.white() * 0.5 + w * 0.5; w },
                    _ => if p > 0.5 { n.white() } else { w },
                };
                t0 * 2f32.powf(-w * ((v[1] + 12.0) / 24.0 * 6.0) / 12.0)
            } else { t0 * 2f32.powf(-ints[*step] / 12.0) };
            let st = semi.next(target);
            dly.y += (st - dly.y) * glide.min(1.0);
            let w = bbd.run(sd.feed(*s, t0, c, v[14]) + *fb * regen * 0.9, dly.y.clamp(0.02, 0.62));
            *fb = flush(knee(lp.run(dc.run(w)), 1.0));
            *s = *s + w * v[2] * 1.6;
        }
    }
}
mk!(make_interval, Interval);

// ---------------------------------------------------------------- Tape Echo (three heads, wow, flutter, saturation, age)
static TAPE_CTLS: [Ctl; 14] = [
    knob("TIME", 0.45, Unit::log(70.0, 380.0, " ms")), knob("REPEATS", 0.4, Unit::pct()), knob("ECHO", 0.5, Unit::pct()),
    knob("BASS", 0.5, Unit::pct()), knob("TREBLE", 0.45, Unit::pct()), knob("WOW", 0.3, Unit::pct()), knob("FLUTTER", 0.3, Unit::pct()), knob("SATURATE", 0.4, Unit::pct()),
    sw("HEADS", &["H1", "H2", "H3", "H1+2", "H2+3", "H1+3", "ALL"], 3),
    hknob("AGE", 0.3, Unit::pct()), hknob("DROPOUT", 0.15, Unit::pct()), hsw("SYNC", &["FREE", "1/4", "DOT 1/8", "1/8"], 0), hknob("R TIME", 0.4, Unit::lin(0.25, 1.5, "x", 2)), dip("PING-PONG", false),
];
pub struct Tape { sd: Side, d: Delay, wow: Drift, flut: Phase, flut_n: Drift, hiss: Noise, lp: OnePole, bass: Biquad, treb: Biquad, bump: Biquad, fb: f32, ds: Sm, drop_env: f32, drop_t: f32, drop_n: Noise, dc: DcBlock }
impl Tape {
    pub fn new(sr: f32) -> Self {
        Tape { sd: Side::new(), d: Delay::new((sr * 1.4) as usize), wow: Drift::new(21, 0.9, sr), flut: Phase(0.0), flut_n: Drift::new(22, 25.0, sr), hiss: Noise::new(23), lp: OnePole::lp(5500.0, sr),
            bass: Biquad::lowshelf(150.0, 0.0, sr), treb: Biquad::highshelf(3500.0, 0.0, sr), bump: Biquad::peak(90.0, 0.8, 2.5, sr), fb: 0.0, ds: Sm::new(0.2, 0.08, sr),
            drop_env: 1.0, drop_t: 1.0, drop_n: Noise::new(24), dc: DcBlock::default() }
    }
}
impl Pedal for Tape {
    fn set_right(&mut self, sr: f32) { self.sd.make_right(sr); self.wow = Drift::new(61, 0.9, sr); self.hiss = Noise::new(63); self.drop_n = Noise::new(64); }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let t = (sync_secs(c, v[11] as usize, v[0] * 1e-3) * self.sd.k(c, v[12], v[13])).clamp(0.05, 0.4);
        let age = v[9];
        self.lp.set(lerp(9000.0, 2800.0, age), c.sr);
        self.bass.retune(Biquad::lowshelf(150.0, (v[3] - 0.5) * 18.0, c.sr));
        self.treb.retune(Biquad::highshelf(3500.0, (v[4] - 0.5) * 18.0, c.sr));
        let heads: [f32; 3] = match v[8] as usize { 0 => [1.0, 0.0, 0.0], 1 => [0.0, 1.0, 0.0], 2 => [0.0, 0.0, 1.0], 3 => [1.0, 1.0, 0.0], 4 => [0.0, 1.0, 1.0], 5 => [1.0, 0.0, 1.0], _ => [1.0, 1.0, 1.0] };
        let nh = (heads[0] + heads[1] + heads[2]).max(1.0);
        let wow_d = (0.0006 + 0.0025 * v[5] + 0.002 * age) * t.sqrt() * 2.0;
        let flut_d = 0.00004 + 0.00045 * v[6] + 0.0003 * age;
        let drive = 1.0 + 5.0 * v[7];
        let hiss = 0.0004 + 0.012 * age * age;
        let drop_rate = v[10] * (0.5 + 3.0 * age) / c.sr; // expected dropouts per second
        let Tape { d, wow, flut, flut_n, hiss: hn, lp, bass, treb, bump, fb, ds, drop_env, drop_t, drop_n, dc, sd } = self;
        for s in io.iter_mut() {
            let x = *s;
            // Speed variation: slow random wow plus a ~7 Hz flutter with a little noise, as delay-time modulation.
            let fl = sine(flut.step(7.0 + 1.5 * flut_n.next(), c.sr)) + 0.3 * flut_n.next();
            let tm = ds.next(t) + (wow.next() * wow_d + fl * flut_d);
            // record: input plus feedback through the tape saturation and head bump
            let rec = knee((sd.feed(x, t, c, v[13]) + *fb) * drive, 1.0) / drive;
            d.push(bump.run(rec));
            let mut e = 0.0;
            for (k, h) in heads.iter().enumerate() { if *h > 0.0 { e += d.cubic(tm * (k as f32 + 1.0) * c.sr); } }
            e /= nh.sqrt();
            // dropouts: random short level dips whose odds grow with age
            if drop_n.uni() < drop_rate { *drop_t = 0.0; }
            *drop_t = (*drop_t + 1.0 / c.sr * 5.0).min(1.0);
            let target = if *drop_t < 1.0 { 0.15 + 0.85 * *drop_t } else { 1.0 };
            *drop_env += (target - *drop_env) * 0.01;
            let e = e * *drop_env + hn.white() * hiss;
            let e = dc.run(lp.lowpass(treb.run(bass.run(e))));
            *fb = flush(e * v[1] * 1.05);
            *s = x + e * v[2] * 1.5 * drive.sqrt();
        }
    }
}
mk!(make_tape, Tape);

// ---------------------------------------------------------------- Clean Delay (digital delay with ranges and hold)
static CLEAN_CTLS: [Ctl; 10] = [
    knob("E.LEVEL", 0.5, Unit::pct()), knob("F.BACK", 0.4, Unit::pct()), knob("TIME", 0.45, Unit::pct()),
    sw("RANGE", &["12-50 ms", "50-200 ms", "200-800 ms"], 2), hknob("TONE", 0.7, Unit::pct()), hknob("MOD", 0.0, Unit::pct()),
    hsw("SYNC", &["FREE", "1/4", "DOT 1/8", "1/8"], 0), dip("HOLD LATCH", false), hknob("R TIME", 0.4, Unit::lin(0.25, 1.5, "x", 2)), dip("PING-PONG", false),
];
pub struct Clean { sd: Side, d: Delay, ds: Sm, fb: f32, lp: Biquad, ph: Phase, dc: DcBlock, hold: Sm }
impl Clean { pub fn new(sr: f32) -> Self { Clean { sd: Side::new(), d: Delay::new((sr * 0.9) as usize), ds: Sm::new(0.2, 0.06, sr), fb: 0.0, lp: Biquad::lowpass(9000.0, 0.7, sr), ph: Phase(0.0), dc: DcBlock::default(), hold: Sm::new(0.0, 0.01, sr) } } }
impl Pedal for Clean {
    fn set_right(&mut self, sr: f32) { self.sd.make_right(sr); }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let (lo, hi) = [(0.0125f32, 0.05f32), (0.05, 0.2), (0.2, 0.8)][(v[3] as usize).min(2)];
        let t = (sync_secs(c, v[6] as usize, lo * (hi / lo).powf(v[2])) * self.sd.k(c, v[8], v[9])).clamp(0.0125, 0.8);
        self.lp.retune(Biquad::lowpass(expmap(v[4], 1500.0, 14000.0), 0.7, c.sr));
        let Clean { d, ds, fb, lp, ph, dc, hold, sd } = self;
        let held = c.aux;
        for s in io.iter_mut() {
            let m = 1.0 + 0.004 * v[5] * sine(ph.step(0.8, c.sr));
            let dt = ds.next(t) * m;
            let h = hold.next(if held { 1.0 } else { 0.0 });
            // Hold: input is cut and the feedback goes to unity, so the buffer repeats what it has.
            let inp = sd.feed(*s, t, c, v[9]) * (1.0 - h);
            let w = d.cubic(dt * c.sr);
            let fbk = lerp(v[1] * 1.0, 1.0, h);
            d.push(flush(inp + *fb * fbk));
            *fb = lp.run(dc.run(w)).clamp(-4.0, 4.0);
            *s = *s + w * v[0] * 1.4;
        }
    }
}
mk!(make_clean, Clean);

// ---------------------------------------------------------------- Reverse Echo
static REVERSE_CTLS: [Ctl; 9] = [
    knob("TIME", 0.5, Unit::log(120.0, 1500.0, " ms")), knob("FEEDBACK", 0.35, Unit::pct()), knob("MIX", 0.5, Unit::pct()),
    knob("TONE", 0.6, Unit::pct()), sw("MODE", &["REVERSE", "FORWARD", "BOTH"], 0), hknob("SMEAR", 0.0, Unit::pct()), hsw("SYNC", &["FREE", "1/4", "DOT 1/8", "1/8"], 0), hknob("R TIME", 0.4, Unit::lin(0.25, 1.5, "x", 2)), dip("PING-PONG", false),
];
pub struct Reverse { sd: Side, sh: Shifter, fwd: Delay, fb: f32, lp: OnePole, ds: Sm, dc: DcBlock, ph: Phase }
impl Reverse { pub fn new(sr: f32) -> Self { Reverse { sd: Side::new(), sh: Shifter::new((sr * 1.6) as usize), fwd: Delay::new((sr * 1.6) as usize), fb: 0.0, lp: OnePole::lp(5000.0, sr), ds: Sm::new(0.4, 0.08, sr), dc: DcBlock::default(), ph: Phase(0.0) } } }
impl Pedal for Reverse {
    fn set_right(&mut self, sr: f32) { self.sd.make_right(sr); self.ph.0 = 0.5; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let t = (sync_secs(c, v[6] as usize, v[0] * 1e-3) * self.sd.k(c, v[7], v[8])).clamp(0.1, 1.55);
        self.lp.set(expmap(v[3], 1200.0, 12000.0), c.sr);
        let mode = v[4] as usize;
        let Reverse { sh, fwd, fb, lp, ds, dc, ph, sd } = self;
        for s in io.iter_mut() {
            let tt = ds.next(t);
            sh.set_win(tt * c.sr);
            let x = sd.feed(*s, t, c, v[8]) + *fb;
            // ratio -1 reads the window backwards at normal speed: exactly a reversal of the last `t` seconds
            let r = sh.run(x, -1.0 - 0.02 * v[5] * sine(ph.step(0.4, c.sr)));
            fwd.push(x);
            let f = fwd.cubic(tt * c.sr);
            let w = match mode { 0 => r, 1 => f, _ => 0.7 * (r + f) };
            let w = dc.run(lp.lowpass(w));
            *fb = flush(knee(w * v[1], 1.3));
            *s = *s * (1.0 - 0.4 * v[2]) + w * v[2] * 1.4;
        }
    }
}
mk!(make_reverse, Reverse);

// ---------------------------------------------------------------- Echo Collector (always-recording memory: scan, spread, collect, freeze)
static COLLECT_CTLS: [Ctl; 15] = [
    knob("TIME", 0.4, Unit::log(60.0, 1200.0, " ms")), knob("REPEATS", 0.4, Unit::pct()), knob("MIX", 0.5, Unit::pct()), knob("SCAN", 0.0, Unit::lin(0.0, 10.0, " s", 1)),
    knob("SPREAD", 0.0, Unit::pct()), knob("DROPOUT", 0.25, Unit::pct()), knob("FILTER", 0.5, Unit::pct()), knob("SMEAR", 0.0, Unit::pct()),
    sw("MEMORY", &["ECHO", "SCAN", "OVERDUB"], 0), dip("MANUAL SCAN", true), dip("COLLECT", false), hknob("WORN", 0.3, Unit::pct()), hsw("SYNC", &["FREE", "1/4", "DOT 1/8", "1/8"], 0), hknob("R TIME", 0.4, Unit::lin(0.25, 1.5, "x", 2)), dip("PING-PONG", false),
];
pub struct Collector { sd: Side, mem: Delay, ds: Sm, scan: Sm, fb: f32, svf: Svf, drop_env: f32, drop_n: Noise, drop_t: f32, frozen: bool, loop_len: f32, loop_pos: f32, lp: OnePole, walk: f32, smear: Delay, sph: Phase, dc: DcBlock }
impl Collector {
    pub fn new(sr: f32) -> Self {
        Collector { sd: Side::new(), mem: Delay::new((sr * 11.0) as usize), ds: Sm::new(0.2, 0.08, sr), scan: Sm::new(0.0, 0.25, sr), fb: 0.0, svf: Svf::new(2000.0, 0.7, sr), drop_env: 1.0,
            drop_n: Noise::new(77), drop_t: 1.0, frozen: false, loop_len: 0.0, loop_pos: 0.0, lp: OnePole::lp(8000.0, sr), walk: 0.0, smear: Delay::new(4096), sph: Phase(0.0), dc: DcBlock::default() }
    }
}
impl Pedal for Collector {
    fn set_right(&mut self, sr: f32) { self.sd.make_right(sr); self.drop_n = Noise::new(78); self.sph.0 = 0.5; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let t = (sync_secs(c, v[12] as usize, v[0] * 1e-3) * self.sd.k(c, v[13], v[14])).clamp(0.05, 1.3);
        let ks = if self.sd.right && c.mode > 0 { 1.37 } else { 1.0 };
        let mode = v[8] as usize;
        let manual = v[9] > 0.5;
        let hp_mode = v[6] > 0.5;
        self.svf.set(if hp_mode { expmap((v[6] - 0.5) * 2.0, 30.0, 6000.0) } else { expmap(v[6] * 2.0, 200.0, 14000.0) }, 0.7, c.sr);
        self.lp.set(lerp(9000.0, 3000.0, v[11]), c.sr);
        let drop_rate = v[5] * (1.0 + 4.0 * v[11]) * 0.7 / c.sr;
        let Collector { mem, ds, scan, fb, svf, drop_env, drop_n, drop_t, frozen, loop_len, loop_pos, lp, walk, smear, sph, dc, sd } = self;
        // Freeze (second footswitch) turns the memory into a micro-looper over the last `t` seconds.
        if c.aux && !*frozen { *frozen = true; *loop_len = t * c.sr; *loop_pos = 0.0; }
        if !c.aux { *frozen = false; }
        for s in io.iter_mut() {
            let x = *s;
            let tt = ds.next(t) * c.sr;
            let tgt_scan = if manual { v[3] } else { // auto: a slow random walk through the past
                *walk += drop_n.white() * 0.0004 - 0.00002 * (*walk - 3.0); (*walk).clamp(0.0, 10.0) };
            let sc = scan.next(if mode == 1 || v[10] > 0.5 || mode == 2 { tgt_scan } else { 0.0 });
            if !*frozen {
                let rec = sd.feed(x, t, c, v[14]) + *fb * (if mode == 2 { 0.97 } else { 1.0 });
                mem.push(flush(rec));
            }
            // main echo tap
            let echo = if *frozen {
                let d = *loop_len - *loop_pos;
                *loop_pos += 1.0; if *loop_pos >= *loop_len { *loop_pos -= *loop_len; }
                let fade = (d.min(*loop_pos + 1.0) / 256.0).min(1.0);
                mem.cubic(d.max(1.0)) * fade
            } else { mem.cubic(tt) };
            // a second moment from further back (spread), and the scanned moment
            let past = mem.cubic((tt + sc * ks * c.sr).min(c.sr * 10.5));
            let moment = if sc > 0.01 { past } else { echo };
            let mut w = lerp(echo, moment, if mode == 1 { 1.0 } else { 0.0 }) + v[4] * past * 0.8;
            // random dropouts of the playback
            if drop_n.uni() < drop_rate { *drop_t = 0.0; }
            *drop_t = (*drop_t + 1.0 / c.sr * 3.0).min(1.0);
            let target = if *drop_t < 1.0 { 0.0 } else { 1.0 };
            *drop_env += (target - *drop_env) * if target > *drop_env { 0.0008 } else { 0.01 };
            w *= *drop_env;
            // smear: a short modulated diffusion
            if v[7] > 0.0 { smear.push(w); let m = 40.0 + 30.0 * sine(sph.step(0.31, c.sr)); w = lerp(w, 0.5 * (w + smear.lin(m * v[7] + 3.0)), v[7]); }
            // filter: below centre low-passes, above centre high-passes
            let w = { let o = svf.run(w); if hp_mode { o.hp } else { o.lp } };
            let w = dc.run(lp.lowpass(w));
            *fb = flush(knee(w * v[1] * 1.0, 1.2));
            *s = x * (1.0 - 0.3 * v[2]) + w * v[2] * 1.5;
        }
    }
}
mk!(make_collect, Collector);

pub static DEFS: [PedalDef; 6] = [
    PedalDef { id: "bucket_echo", name: "Bucket Echo", cat: Cat::Delay, ctls: &BUCKET_CTLS, trails: true, aux: Some("TAP"), ramp_face: false,
        look: look(0x2F7F4A, 0xE8F5E9, 0x0B2414, 0xF0FFF4, 0xF4FFF7, 0xFF4A3A, Case::Wide), make: make_bucket,
        blurb: "Analog bucket-brigade echo up to 550 ms: it darkens as it lengthens, with chorus and vibrato from the same chip." },
    PedalDef { id: "interval_echo", name: "Interval Echo", cat: Cat::Delay, ctls: &INTERVAL_CTLS, trails: true, aux: Some("RUNAWAY"), ramp_face: true,
        look: look(0xD6C79A, 0x2B2410, 0x2B2410, 0xFFF6DC, 0x1D1807, 0x2FD0A0, Case::Boutique), make: make_interval,
        blurb: "Analog echo whose clock steps through musical intervals, so repeats climb and fall in pitch with a glide." },
    PedalDef { id: "tape_echo", name: "Tape Echo", cat: Cat::Delay, ctls: &TAPE_CTLS, trails: true, aux: Some("TAP"), ramp_face: false,
        look: look(0x3E3A36, 0xD9B26A, 0x15130F, 0xF6E4B8, 0xF4E7C6, 0xFF5A36, Case::Rack), make: make_tape,
        blurb: "Three-head tape echo: wow, flutter, saturation, head bump and an age control with hiss and dropouts." },
    PedalDef { id: "clean_delay", name: "Clean Delay", cat: Cat::Delay, ctls: &CLEAN_CTLS, trails: true, aux: Some("HOLD"), ramp_face: false,
        look: look(0x6DB3D8, 0x0B2738, 0x0B1F2C, 0xEAF6FF, 0x062234, 0xFF4040, Case::Compact), make: make_clean,
        blurb: "Digital delay in three ranges with a tone control in the feedback and a hold that loops the buffer." },
    PedalDef { id: "reverse_echo", name: "Reverse Echo", cat: Cat::Delay, ctls: &REVERSE_CTLS, trails: true, aux: Some("TAP"), ramp_face: false,
        look: look(0x8E2F6C, 0xF7DDF0, 0x2B0E20, 0xFFE9F8, 0xFFF0FA, 0xFFE14A, Case::Tall), make: make_reverse,
        blurb: "Windowed reverse delay with feedback, forward and both-way modes." },
    PedalDef { id: "echo_collector", name: "Echo Collector", cat: Cat::Delay, ctls: &COLLECT_CTLS, trails: true, aux: Some("FREEZE"), ramp_face: true,
        look: look(0xF2C94C, 0x2B2208, 0x241B05, 0xFFF1C2, 0x1F1804, 0xD6302A, Case::Boutique), make: make_collect,
        blurb: "An always-recording memory: echoes, scans back through the past, spreads two moments, drops out and freezes into a micro-loop." },
];
