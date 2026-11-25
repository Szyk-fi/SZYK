//! Per-track insert effects: up to four in a row on every track, before the strip (fader, pan, sends).
//!
//! Built in: FILTER, DRIVE, CRUSH, EQ, CHORUS, and the three that can listen to another signal, SQUEEZE
//! (compressor), GATE and LIMIT. SQUEEZE and GATE take a KEY: their own signal, another track, or any app's
//! output off the AudioBus. A key is only read. It never changes the track or app it comes from, so a kick that
//! ducks a pad is still heard (the Studio is not a processor in the sense of `AUDIO_PATHS.md`: reading a source
//! does not take it out of the Mixer).
//!
//! Real-time rules: `Slot::process` never allocates, locks or panics; every buffer is made in `Slot::new`.
//! All four parameters of an insert are 0..1 and mean different things per kind (`names`, `show`).

use serde::{Deserialize, Serialize};

pub const SLOTS: usize = 4;
pub const NPAR: usize = 4;
/// `InsertRt::key`: the signal going through the insert itself.
pub const KEY_OWN: u8 = 255;
/// `InsertRt::key`: an app's output, read from the AudioBus (the insert's own key buffer).
pub const KEY_APP: u8 = 254;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Filter,
    Drive,
    Crush,
    Eq,
    Squeeze,
    Gate,
    Limit,
    Chorus,
    #[default]
    #[serde(other)]
    Off,
}

impl Kind {
    /// What the ADD list offers, in order.
    pub const ALL: [Kind; 8] = [Kind::Filter, Kind::Drive, Kind::Crush, Kind::Eq, Kind::Squeeze, Kind::Gate, Kind::Limit, Kind::Chorus];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Off => "OFF",
            Kind::Filter => "FILTER",
            Kind::Drive => "DRIVE",
            Kind::Crush => "CRUSH",
            Kind::Eq => "EQ",
            Kind::Squeeze => "SQUEEZE",
            Kind::Gate => "GATE",
            Kind::Limit => "LIMIT",
            Kind::Chorus => "CHORUS",
        }
    }

    /// The four parameters' names, in order.
    pub fn names(self) -> [&'static str; NPAR] {
        match self {
            Kind::Off => ["", "", "", ""],
            Kind::Filter => ["CUTOFF", "RESO", "MODE", "MIX"],
            Kind::Drive => ["DRIVE", "TONE", "LEVEL", "MIX"],
            Kind::Crush => ["BITS", "RATE", "GAIN", "MIX"],
            Kind::Eq => ["LOW", "MID", "MID FREQ", "HIGH"],
            Kind::Squeeze => ["THRESH", "RATIO", "RELEASE", "MAKEUP"],
            Kind::Gate => ["THRESH", "RANGE", "RELEASE", "HOLD"],
            Kind::Limit => ["CEILING", "RELEASE", "GAIN", ""],
            Kind::Chorus => ["RATE", "DEPTH", "DELAY", "MIX"],
        }
    }

    /// Factory values (0..1 each).
    pub fn defaults(self) -> [f32; NPAR] {
        match self {
            Kind::Off => [0.0; NPAR],
            Kind::Filter => [0.6, 0.2, 0.0, 1.0],
            Kind::Drive => [0.3, 0.7, 0.667, 1.0],
            Kind::Crush => [0.3, 0.0, 0.0, 1.0],
            Kind::Eq => [0.5, 0.5, 0.45, 0.5],
            Kind::Squeeze => [0.5, 0.4, 0.3, 0.2],
            Kind::Gate => [0.4, 0.8, 0.3, 0.1],
            Kind::Limit => [0.9, 0.3, 0.0, 0.0],
            Kind::Chorus => [0.25, 0.4, 0.4, 0.5],
        }
    }

    /// True for the kinds that can be keyed from another signal.
    pub fn takes_key(self) -> bool {
        matches!(self, Kind::Squeeze | Kind::Gate)
    }

    /// True for the kinds that reduce gain (they report it for the meter).
    pub fn reduces(self) -> bool {
        matches!(self, Kind::Squeeze | Kind::Gate | Kind::Limit)
    }
}

/// Where a SQUEEZE or GATE listens.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Key {
    /// The signal going through it.
    #[default]
    Own,
    /// Another track's signal (0..7).
    Track(u8),
    /// An app's output, by its AudioBus name.
    App(String),
}

/// One insert in a track's chain, as the project keeps it.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Insert {
    pub kind: Kind,
    #[serde(default = "yes")]
    pub on: bool,
    pub p: [f32; NPAR],
    #[serde(default)]
    pub key: Key,
}

fn yes() -> bool {
    true
}

impl Insert {
    pub fn new(kind: Kind) -> Insert {
        Insert { kind, on: true, p: kind.defaults(), key: Key::Own }
    }
    /// As the audio thread has it.
    pub fn rt(&self) -> InsertRt {
        let key = match &self.key {
            Key::Own => KEY_OWN,
            Key::Track(k) => *k,
            Key::App(_) => KEY_APP,
        };
        InsertRt { kind: self.kind, on: self.on, p: self.p, key }
    }

    /// Pulls a loaded insert into range.
    pub fn sanitize(&mut self) {
        for v in &mut self.p {
            *v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 };
        }
        if let Key::Track(t) = self.key {
            if t as usize >= super::model::TRACKS {
                self.key = Key::Own;
            }
        }
        if !self.kind.takes_key() {
            self.key = Key::Own;
        }
    }
}

/// An insert as the audio thread has it.
#[derive(Clone, Copy, Debug)]
pub struct InsertRt {
    pub kind: Kind,
    pub on: bool,
    pub p: [f32; NPAR],
    pub key: u8,
}

impl Default for InsertRt {
    fn default() -> Self {
        InsertRt { kind: Kind::Off, on: false, p: [0.0; NPAR], key: KEY_OWN }
    }
}

impl InsertRt {
    pub fn active(&self) -> bool {
        self.on && self.kind != Kind::Off
    }
}

// ------------------------------------------------------------------ readouts

fn exp_map(v: f32, lo: f32, hi: f32) -> f32 {
    lo * (hi / lo).powf(v.clamp(0.0, 1.0))
}

fn db_to_lin(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

fn lin_to_db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

/// A parameter as a person reads it ("-18 DB", "2.4 KHZ").
pub fn show(kind: Kind, i: usize, v: f32) -> String {
    let hz = |f: f32| if f >= 1000.0 { format!("{:.1} KHZ", f / 1000.0) } else { format!("{:.0} HZ", f) };
    let pct = |x: f32| format!("{:.0} %", x * 100.0);
    match (kind, i) {
        (Kind::Filter, 0) => hz(exp_map(v, 20.0, 20_000.0)),
        (Kind::Filter, 1) => pct(v),
        (Kind::Filter, 2) => (if v < 0.34 { "LOW PASS" } else if v < 0.67 { "HIGH PASS" } else { "BAND PASS" }).into(),
        (Kind::Drive, 0) => format!("{:.0} DB", lin_to_db(1.0 + v * 30.0)),
        (Kind::Drive, 1) => hz(exp_map(v, 500.0, 16_000.0)),
        (Kind::Drive, 2) => format!("{:+.0} DB", v * 18.0 - 12.0),
        (Kind::Crush, 0) => format!("{:.0} BITS", crush_bits(v)),
        (Kind::Crush, 1) => format!("1 / {:.0}", 1.0 + v * 31.0),
        (Kind::Crush, 2) => format!("+{:.0} DB", v * 12.0),
        (Kind::Eq, 0) | (Kind::Eq, 1) | (Kind::Eq, 3) => format!("{:+.1} DB", (v - 0.5) * 24.0),
        (Kind::Eq, 2) => hz(exp_map(v, 200.0, 5000.0)),
        (Kind::Squeeze, 0) | (Kind::Gate, 0) => format!("{:.0} DB", gate_thresh(kind, v)),
        (Kind::Squeeze, 1) => format!("{:.1} : 1", 1.0 + v * 19.0),
        (Kind::Squeeze, 2) | (Kind::Gate, 2) => format!("{:.0} MS", exp_map(v, 10.0, 1000.0)),
        (Kind::Squeeze, 3) => format!("+{:.0} DB", v * 18.0),
        (Kind::Gate, 1) => format!("-{:.0} DB", v * 80.0),
        (Kind::Gate, 3) => format!("{:.0} MS", v * 500.0),
        (Kind::Limit, 0) => format!("{:.1} DB", limit_ceiling_db(v)),
        (Kind::Limit, 1) => format!("{:.0} MS", exp_map(v, 10.0, 500.0)),
        (Kind::Limit, 2) => format!("+{:.0} DB", v * 18.0),
        (Kind::Chorus, 0) => format!("{:.2} HZ", exp_map(v, 0.1, 5.0)),
        (Kind::Chorus, 1) | (Kind::Filter, 3) | (Kind::Drive, 3) | (Kind::Crush, 3) | (Kind::Chorus, 3) => pct(v),
        (Kind::Chorus, 2) => format!("{:.0} MS", 5.0 + v * 20.0),
        _ => String::new(),
    }
}

fn crush_bits(v: f32) -> f32 {
    (16.0 - v * 14.0).round().clamp(2.0, 16.0)
}

fn gate_thresh(kind: Kind, v: f32) -> f32 {
    if kind == Kind::Gate { -60.0 + v * 60.0 } else { -40.0 + v * 40.0 }
}

fn limit_ceiling_db(v: f32) -> f32 {
    -12.0 + v * 12.0
}

// -------------------------------------------------------------------- the DSP

#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn flat() -> Biquad {
        Biquad { b0: 1.0, ..Default::default() }
    }
    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
    fn set(&mut self, b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) {
        let r = 1.0 / a0;
        self.b0 = b0 * r;
        self.b1 = b1 * r;
        self.b2 = b2 * r;
        self.a1 = a1 * r;
        self.a2 = a2 * r;
    }
    /// RBJ shelf (`high`: high shelf, else low shelf) of `db` at `f`.
    fn shelf(&mut self, high: bool, f: f32, db: f32, sr: f32) {
        let a = 10f32.powf(db / 40.0);
        let w = std::f32::consts::TAU * f / sr;
        let (s, c) = w.sin_cos();
        let alpha = s / 2.0 * std::f32::consts::SQRT_2;
        let tsa = 2.0 * a.sqrt() * alpha;
        if high {
            self.set(a * ((a + 1.0) + (a - 1.0) * c + tsa), -2.0 * a * ((a - 1.0) + (a + 1.0) * c), a * ((a + 1.0) + (a - 1.0) * c - tsa), (a + 1.0) - (a - 1.0) * c + tsa, 2.0 * ((a - 1.0) - (a + 1.0) * c), (a + 1.0) - (a - 1.0) * c - tsa);
        } else {
            self.set(a * ((a + 1.0) - (a - 1.0) * c + tsa), 2.0 * a * ((a - 1.0) - (a + 1.0) * c), a * ((a + 1.0) - (a - 1.0) * c - tsa), (a + 1.0) + (a - 1.0) * c + tsa, -2.0 * ((a - 1.0) + (a + 1.0) * c), (a + 1.0) + (a - 1.0) * c - tsa);
        }
    }
    /// RBJ peaking EQ.
    fn peak(&mut self, f: f32, db: f32, q: f32, sr: f32) {
        let a = 10f32.powf(db / 40.0);
        let w = std::f32::consts::TAU * f / sr;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * q);
        self.set(1.0 + alpha * a, -2.0 * c, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * c, 1.0 - alpha / a);
    }
}

const CHORUS_LEN: usize = 4096;

/// One insert's state. Made once per slot, reused for whatever kind is put in it.
pub struct Slot {
    kind: Kind,
    /// Smoothed parameters.
    ps: [f32; NPAR],
    primed: bool,
    bq: [Biquad; 3],
    eq_for: [f32; 4],
    svf: [f32; 2],
    env: f32,
    gain: f32,
    hold: f32,
    open: bool,
    hold_v: f32,
    ph: f32,
    tone: f32,
    lfo: f32,
    dly: Vec<f32>,
    w: usize,
    /// Gain reduction of the last block in dB (positive), for the meter.
    pub gr: f32,
}

impl Slot {
    pub fn new() -> Slot {
        Slot {
            kind: Kind::Off,
            ps: [0.0; NPAR],
            primed: false,
            bq: [Biquad::flat(); 3],
            eq_for: [f32::NAN; 4],
            svf: [0.0; 2],
            env: 0.0,
            gain: 1.0,
            hold: 0.0,
            open: false,
            hold_v: 0.0,
            ph: 0.0,
            tone: 0.0,
            lfo: 0.0,
            dly: vec![0.0; CHORUS_LEN],
            w: 0,
            gr: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.primed = false;
        self.bq = [Biquad::flat(); 3];
        self.eq_for = [f32::NAN; 4];
        self.svf = [0.0; 2];
        self.env = 0.0;
        self.gain = 1.0;
        self.hold = 0.0;
        self.open = false;
        self.hold_v = 0.0;
        self.ph = 0.0;
        self.tone = 0.0;
        self.dly.fill(0.0);
        self.gr = 0.0;
    }

    /// Runs the insert over `buf` in place. `key` is the signal a SQUEEZE or GATE listens to (None = `buf`
    /// itself); it is only read.
    pub fn process(&mut self, rt: &InsertRt, key: Option<&[f32]>, buf: &mut [f32], sr: f32) {
        if rt.kind != self.kind {
            self.reset();
            self.kind = rt.kind;
        }
        // A parameter that is not a number (or out of range) never reaches the maths.
        let mut target = rt.p;
        for v in &mut target {
            *v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 };
        }
        if !self.primed {
            self.ps = target;
            self.primed = true;
        } else {
            for k in 0..NPAR {
                self.ps[k] += (target[k] - self.ps[k]) * 0.35;
            }
        }
        let p = self.ps;
        let n = buf.len();
        let sr = sr.max(8000.0);
        self.gr = 0.0;
        match rt.kind {
            Kind::Off => {}
            Kind::Filter => self.filter(p, buf, sr),
            Kind::Drive => self.drive(p, buf, sr),
            Kind::Crush => self.crush(p, buf),
            Kind::Eq => self.eq(p, buf, sr),
            Kind::Squeeze => self.squeeze(p, key, buf, sr),
            Kind::Gate => self.gate(p, key, buf, sr),
            Kind::Limit => self.limit(p, buf, sr),
            Kind::Chorus => self.chorus(p, buf, sr),
        }
        // Whatever happened inside, nothing broken leaves the insert.
        let mut bad = false;
        for x in buf[..n].iter_mut() {
            if !x.is_finite() {
                *x = 0.0;
                bad = true;
            } else if x.abs() > 16.0 {
                *x = x.clamp(-16.0, 16.0);
            }
        }
        if bad {
            self.reset();
        }
    }

    fn filter(&mut self, p: [f32; 4], buf: &mut [f32], sr: f32) {
        let fc = exp_map(p[0], 20.0, 20_000.0).min(sr * 0.45);
        let g = (std::f32::consts::PI * fc / sr).tan();
        let k = 2.0 - 1.95 * p[1].clamp(0.0, 1.0);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let mode = if p[2] < 0.34 { 0 } else if p[2] < 0.67 { 1 } else { 2 };
        let mix = p[3];
        let (mut ic1, mut ic2) = (self.svf[0], self.svf[1]);
        for x in buf.iter_mut() {
            let v3 = *x - ic2;
            let v1 = a1 * ic1 + a2 * v3;
            let v2 = ic2 + a2 * ic1 + a3 * v3;
            ic1 = 2.0 * v1 - ic1;
            ic2 = 2.0 * v2 - ic2;
            let y = match mode {
                0 => v2,
                1 => *x - k * v1 - v2,
                _ => v1 * k,
            };
            *x = *x + (y - *x) * mix;
        }
        self.svf = [ic1, ic2];
    }

    fn drive(&mut self, p: [f32; 4], buf: &mut [f32], sr: f32) {
        let g = 1.0 + p[0] * 30.0;
        let norm = 1.0 / g.tanh();
        let fc = exp_map(p[1], 500.0, 16_000.0).min(sr * 0.45);
        let a = 1.0 - (-std::f32::consts::TAU * fc / sr).exp();
        let trim = db_to_lin(p[2] * 18.0 - 12.0);
        let mix = p[3];
        let mut lp = self.tone;
        for x in buf.iter_mut() {
            let y = (*x * g).tanh() * norm;
            lp += (y - lp) * a;
            *x = *x + (lp * trim - *x) * mix;
        }
        self.tone = lp;
    }

    fn crush(&mut self, p: [f32; 4], buf: &mut [f32]) {
        let steps = (2f32).powf(crush_bits(p[0]) - 1.0);
        let inv = 1.0 / steps;
        let step = 1.0 / (1.0 + p[1] * 31.0);
        let gain = db_to_lin(p[2] * 12.0);
        let mix = p[3];
        let (mut ph, mut held) = (self.ph, self.hold_v);
        for x in buf.iter_mut() {
            ph += step;
            if ph >= 1.0 {
                ph -= 1.0;
                held = ((*x * gain).clamp(-1.0, 1.0) * steps).round() * inv;
            }
            *x = *x + (held - *x) * mix;
        }
        self.ph = ph;
        self.hold_v = held;
    }

    fn eq(&mut self, p: [f32; 4], buf: &mut [f32], sr: f32) {
        let now = [p[0], p[1], p[2], p[3]];
        if now.iter().zip(self.eq_for.iter()).any(|(a, b)| !(a - b).abs().le(&1e-4)) {
            self.eq_for = now;
            self.bq[0].shelf(false, 120.0, (p[0] - 0.5) * 24.0, sr);
            self.bq[1].peak(exp_map(p[2], 200.0, 5000.0).min(sr * 0.4), (p[1] - 0.5) * 24.0, 1.0, sr);
            self.bq[2].shelf(true, 6000.0_f32.min(sr * 0.4), (p[3] - 0.5) * 24.0, sr);
        }
        for x in buf.iter_mut() {
            let mut y = *x;
            for b in &mut self.bq {
                y = b.tick(y);
            }
            *x = y;
        }
    }

    fn squeeze(&mut self, p: [f32; 4], key: Option<&[f32]>, buf: &mut [f32], sr: f32) {
        let thr = gate_thresh(Kind::Squeeze, p[0]);
        let ratio = 1.0 + p[1] * 19.0;
        let rel = (-1.0 / (exp_map(p[2], 10.0, 1000.0) * 0.001 * sr)).exp();
        let att = (-1.0 / (0.003 * sr)).exp();
        let makeup = db_to_lin(p[3] * 18.0);
        let knee = 4.0f32;
        let (mut env, mut gain) = (self.env, self.gain);
        let mut worst = 0.0f32;
        for (i, x) in buf.iter_mut().enumerate() {
            let k = match key {
                Some(k) => k.get(i).copied().unwrap_or(0.0),
                None => *x,
            };
            let a = k.abs();
            env = if a > env { a + (env - a) * att } else { a + (env - a) * rel };
            let db = lin_to_db(env);
            let over = db - thr;
            let red = if over <= -knee * 0.5 {
                0.0
            } else if over >= knee * 0.5 {
                over * (1.0 - 1.0 / ratio)
            } else {
                let t = over + knee * 0.5;
                (1.0 - 1.0 / ratio) * t * t / (2.0 * knee)
            };
            let target = db_to_lin(-red);
            gain += (target - gain) * if target < gain { 0.2 } else { 0.01 };
            worst = worst.max(-lin_to_db(gain));
            *x *= gain * makeup;
        }
        self.env = env;
        self.gain = gain;
        self.gr = worst;
    }

    fn gate(&mut self, p: [f32; 4], key: Option<&[f32]>, buf: &mut [f32], sr: f32) {
        let thr = db_to_lin(gate_thresh(Kind::Gate, p[0]));
        let close_thr = thr * 0.707;
        let floor = db_to_lin(-80.0 * p[1]);
        let rel = (-1.0 / (exp_map(p[2], 10.0, 1000.0) * 0.001 * sr)).exp();
        let att = 1.0 - (-1.0 / (0.001 * sr)).exp();
        let hold_n = p[3] * 0.5 * sr;
        let (mut env, mut gain, mut hold, mut open) = (self.env, self.gain, self.hold, self.open);
        let mut worst = 0.0f32;
        let envrel = (-1.0 / (0.01 * sr)).exp();
        for (i, x) in buf.iter_mut().enumerate() {
            let k = match key {
                Some(k) => k.get(i).copied().unwrap_or(0.0),
                None => *x,
            };
            let a = k.abs();
            env = if a > env { a } else { a + (env - a) * envrel };
            if env >= thr {
                open = true;
                hold = hold_n;
            } else if env < close_thr {
                if hold > 0.0 {
                    hold -= 1.0;
                } else {
                    open = false;
                }
            }
            let target = if open { 1.0 } else { floor };
            gain = if target > gain { gain + (target - gain) * att } else { target + (gain - target) * rel };
            worst = worst.max(-lin_to_db(gain));
            *x *= gain;
        }
        self.env = env;
        self.gain = gain;
        self.hold = hold;
        self.open = open;
        self.gr = worst;
    }

    fn limit(&mut self, p: [f32; 4], buf: &mut [f32], sr: f32) {
        let ceil = db_to_lin(limit_ceiling_db(p[0]));
        let rel = (-1.0 / (exp_map(p[1], 10.0, 500.0) * 0.001 * sr)).exp();
        let pre = db_to_lin(p[2] * 18.0);
        let mut gain = self.gain;
        let mut worst = 0.0f32;
        for x in buf.iter_mut() {
            let v = *x * pre;
            let a = v.abs();
            let need = if a > ceil { ceil / a } else { 1.0 };
            gain = if need < gain { need } else { 1.0 + (gain - 1.0) * rel };
            if gain > need {
                gain = need;
            }
            worst = worst.max(-lin_to_db(gain));
            *x = (v * gain).clamp(-ceil, ceil);
        }
        self.gain = gain;
        self.gr = worst;
    }

    fn chorus(&mut self, p: [f32; 4], buf: &mut [f32], sr: f32) {
        let rate = exp_map(p[0], 0.1, 5.0) / sr;
        let base = (5.0 + p[2] * 20.0) * 0.001 * sr;
        let depth = p[1] * 0.004 * sr;
        let mix = p[3];
        let (mut ph, mut w) = (self.lfo, self.w);
        let len = self.dly.len();
        for x in buf.iter_mut() {
            self.dly[w] = *x;
            let d = (base + depth * (ph * std::f32::consts::TAU).sin()).clamp(1.0, (len - 2) as f32);
            let r = w as f32 + len as f32 - d;
            let i0 = r as usize % len;
            let fr = r - r.floor();
            let wet = self.dly[i0] * (1.0 - fr) + self.dly[(i0 + 1) % len] * fr;
            *x = *x * (1.0 - 0.5 * mix) + wet * mix * 0.7;
            w = (w + 1) % len;
            ph += rate;
            if ph >= 1.0 {
                ph -= 1.0;
            }
        }
        self.lfo = ph;
        self.w = w;
    }
}

impl Default for Slot {
    fn default() -> Self {
        Slot::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn rt(kind: Kind, p: [f32; 4]) -> InsertRt {
        InsertRt { kind, on: true, p, key: KEY_OWN }
    }

    fn sine(n: usize, hz: f32, amp: f32) -> Vec<f32> {
        (0..n).map(|i| (i as f32 * hz * std::f32::consts::TAU / SR).sin() * amp).collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    /// Runs `src` through a fresh slot in blocks of 256 and returns the output.
    fn run(r: &InsertRt, key: Option<&[f32]>, src: &[f32]) -> (Vec<f32>, f32) {
        let mut s = Slot::new();
        let mut out = src.to_vec();
        let mut worst = 0.0f32;
        for (c, kc) in out.chunks_mut(256).zip(0..) {
            let k = key.map(|k| &k[kc * 256..kc * 256 + c.len()]);
            s.process(r, k, c, SR);
            worst = worst.max(s.gr);
        }
        (out, worst)
    }

    #[test]
    fn filter_low_pass_keeps_lows_and_removes_highs() {
        let r = rt(Kind::Filter, [0.35, 0.1, 0.0, 1.0]); // about 250 Hz low pass
        let (lo, _) = run(&r, None, &sine(9600, 80.0, 0.5));
        let (hi, _) = run(&r, None, &sine(9600, 6000.0, 0.5));
        assert!(rms(&lo[2000..]) > 0.3, "80 Hz passes: {}", rms(&lo[2000..]));
        assert!(rms(&hi[2000..]) < 0.02, "6 kHz is gone: {}", rms(&hi[2000..]));
        let r = rt(Kind::Filter, [0.35, 0.1, 0.5, 1.0]);
        let (lo, _) = run(&r, None, &sine(9600, 80.0, 0.5));
        let (hi, _) = run(&r, None, &sine(9600, 6000.0, 0.5));
        assert!(rms(&lo[2000..]) < 0.15 && rms(&hi[2000..]) > 0.3, "high pass is the other way round");
    }

    #[test]
    fn drive_adds_harmonics_and_stays_bounded() {
        let r = rt(Kind::Drive, [1.0, 1.0, 0.667, 1.0]);
        let (y, _) = run(&r, None, &sine(9600, 220.0, 0.9));
        assert!(y.iter().all(|v| v.abs() < 1.5));
        // A hard-driven sine is closer to a square: rms rises against its peak.
        let ratio = rms(&y[2000..]) / y[2000..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(ratio > 0.8, "squared off: {ratio}");
    }

    #[test]
    fn crush_quantises_to_the_bit_depth() {
        let r = rt(Kind::Crush, [1.0, 0.0, 0.0, 1.0]); // 2 bits
        let (y, _) = run(&r, None, &sine(4800, 100.0, 0.8));
        let mut levels: Vec<i32> = y[100..].iter().map(|v| (v * 1000.0).round() as i32).collect();
        levels.sort();
        levels.dedup();
        assert!(levels.len() <= 5 && levels.iter().all(|l| l % 500 == 0), "2 bits make the levels -1, -0.5, 0, 0.5, 1: {levels:?}");
        let r = rt(Kind::Crush, [0.0, 1.0, 0.0, 1.0]); // 16 bits, 1/32 rate
        let (y, _) = run(&r, None, &sine(4800, 100.0, 0.8));
        let steps = y[100..].windows(2).filter(|w| w[0] != w[1]).count();
        assert!(steps < 4800 / 20, "sample and hold: {steps}");
    }

    #[test]
    fn eq_boosts_and_cuts_the_band_it_names() {
        // Mid +12 dB at 1 kHz (p2 chosen for about 1 kHz), the rest flat.
        let f = (1000.0f32 / 200.0).ln() / (5000.0f32 / 200.0).ln();
        let r = rt(Kind::Eq, [0.5, 1.0, f, 0.5]);
        let (y, _) = run(&r, None, &sine(9600, 1000.0, 0.1));
        let gain = rms(&y[2000..]) / rms(&sine(9600, 1000.0, 0.1)[2000..]);
        assert!((gain - 4.0).abs() < 0.8, "+12 dB is about x4: {gain}");
        let r = rt(Kind::Eq, [0.5, 0.0, f, 0.5]);
        let (y, _) = run(&r, None, &sine(9600, 1000.0, 0.5));
        let gain = rms(&y[2000..]) / rms(&sine(9600, 1000.0, 0.5)[2000..]);
        assert!((gain - 0.25).abs() < 0.06, "-12 dB is about x0.25: {gain}");
        let r = rt(Kind::Eq, [0.5; 4]);
        let (y, _) = run(&r, None, &sine(9600, 300.0, 0.5));
        let gain = rms(&y[2000..]) / rms(&sine(9600, 300.0, 0.5)[2000..]);
        assert!((gain - 1.0).abs() < 0.03, "flat is flat: {gain}");
    }

    #[test]
    fn squeeze_reduces_a_loud_signal_and_leaves_a_quiet_one() {
        let r = rt(Kind::Squeeze, [0.5, 1.0, 0.3, 0.0]); // thresh -20 dB, 20:1
        let (loud, gr) = run(&r, None, &sine(24_000, 440.0, 0.8));
        assert!(rms(&loud[12_000..]) < rms(&sine(24_000, 440.0, 0.8)[12_000..]) * 0.5, "ducked");
        assert!(gr > 6.0, "reports its reduction: {gr}");
        let (quiet, gr) = run(&r, None, &sine(24_000, 440.0, 0.02));
        assert!((rms(&quiet[12_000..]) / rms(&sine(24_000, 440.0, 0.02)[12_000..]) - 1.0).abs() < 0.05);
        assert!(gr < 0.5);
    }

    #[test]
    fn squeeze_ducks_a_pad_under_a_kick_key_and_the_key_is_untouched() {
        let n = 48_000;
        let pad = sine(n, 220.0, 0.3);
        // Kick: a decaying low sine every 12000 samples.
        let mut kick = vec![0.0f32; n];
        for b in 0..4 {
            for i in 0..3000 {
                kick[b * 12_000 + i] = (i as f32 * 60.0 * std::f32::consts::TAU / SR).sin() * (1.0 - i as f32 / 3000.0) * 0.9;
            }
        }
        let kick_before = kick.clone();
        let r = InsertRt { kind: Kind::Squeeze, on: true, p: [0.4, 1.0, 0.25, 0.0], key: 3 };
        let (ducked, _) = run(&r, Some(&kick), &pad);
        let under = rms(&ducked[12_100..12_900]);
        let between = rms(&ducked[20_000..23_000]);
        assert!(under < between * 0.5, "the pad dips while the kick sounds: {under} vs {between}");
        assert_eq!(kick, kick_before, "the key signal is read, never changed");
        // Same key, but a pad with no kick: nothing ducks.
        let (calm, gr) = run(&r, Some(&vec![0.0; n]), &pad);
        assert!(gr < 0.1 && (rms(&calm[10_000..]) / rms(&pad[10_000..]) - 1.0).abs() < 0.02, "a silent key does nothing");
    }

    #[test]
    fn gate_closes_below_the_threshold_and_opens_for_the_key() {
        let n = 24_000;
        let quiet = sine(n, 300.0, 0.02);
        let r = rt(Kind::Gate, [0.5, 1.0, 0.1, 0.0]); // thresh -30 dB, -80 dB range
        let (y, gr) = run(&r, None, &quiet);
        assert!(rms(&y[12_000..]) < rms(&quiet[12_000..]) * 0.05, "closed");
        assert!(gr > 20.0);
        let loud = sine(n, 300.0, 0.5);
        let (y, _) = run(&r, None, &loud);
        assert!(rms(&y[2000..]) > rms(&loud[2000..]) * 0.95, "open");
        // Keyed by something else: the quiet signal passes while the key is loud.
        let rk = InsertRt { key: 1, ..r };
        let (y, _) = run(&rk, Some(&loud), &quiet);
        assert!(rms(&y[2000..]) > rms(&quiet[2000..]) * 0.9, "a loud key opens the gate");
    }

    #[test]
    fn limiter_never_passes_the_ceiling() {
        let r = rt(Kind::Limit, [0.5, 0.2, 0.5, 0.0]); // -6 dB ceiling, +9 dB in
        let ceil = db_to_lin(-6.0);
        let mut src = sine(24_000, 100.0, 1.0);
        for v in src[5000..5100].iter_mut() {
            *v = 4.0; // a spike
        }
        let (y, gr) = run(&r, None, &src);
        assert!(y.iter().all(|v| v.abs() <= ceil + 1e-4), "peak {}", y.iter().fold(0.0f32, |m, v| m.max(v.abs())));
        assert!(gr > 6.0);
    }

    #[test]
    fn chorus_is_a_delayed_blend_and_stays_in_range() {
        let r = rt(Kind::Chorus, [0.3, 0.5, 0.4, 0.5]);
        let (y, _) = run(&r, None, &sine(24_000, 440.0, 0.5));
        assert!(y.iter().all(|v| v.abs() < 1.0));
        assert!(rms(&y[4000..]) > 0.2);
        assert!(y[4000..] != sine(24_000, 440.0, 0.5)[4000..], "it changes the sound");
    }

    #[test]
    fn every_kind_survives_garbage_and_extremes_without_nan() {
        for kind in Kind::ALL {
            for p in [[0.0; 4], [1.0; 4], [0.5; 4], [f32::NAN, 0.2, 2.0, -1.0]] {
                let mut s = Slot::new();
                let r = rt(kind, p);
                let mut x = sine(2048, 1000.0, 3.0);
                x[100] = f32::INFINITY;
                x[200] = f32::NAN;
                for c in x.chunks_mut(256) {
                    s.process(&r, None, c, SR);
                    assert!(c.iter().all(|v| v.is_finite() && v.abs() <= 16.0), "{kind:?} {p:?}");
                }
            }
        }
    }

    #[test]
    fn changing_kind_in_a_slot_resets_its_state() {
        let mut s = Slot::new();
        let mut a = sine(512, 100.0, 1.0);
        s.process(&rt(Kind::Filter, [0.1, 0.9, 0.0, 1.0]), None, &mut a, SR);
        let mut b = vec![0.0f32; 256];
        s.process(&rt(Kind::Drive, [0.0, 1.0, 0.667, 1.0]), None, &mut b, SR);
        assert!(b.iter().all(|v| v.abs() < 1e-6), "a fresh kind starts from silence");
    }

    #[test]
    fn json_round_trip_and_unknown_kinds_load_as_off() {
        let i = Insert { kind: Kind::Squeeze, on: true, p: [0.1, 0.2, 0.3, 0.4], key: Key::App("Analog Drums".into()) };
        let s = serde_json::to_string(&i).unwrap();
        assert_eq!(serde_json::from_str::<Insert>(&s).unwrap(), i);
        let odd: Insert = serde_json::from_str(r#"{"kind":"warpdrive","p":[0.1,0.2,0.3,0.4]}"#).unwrap();
        assert_eq!(odd.kind, Kind::Off);
        assert!(odd.on);
        assert_eq!(odd.key, Key::Own);
    }

    #[test]
    fn every_kind_names_its_parameters_and_reads_them_out() {
        for k in Kind::ALL {
            let names = k.names();
            assert!(names[0] != "" && names[1] != "" && names[2] != "");
            for (i, nm) in names.iter().enumerate() {
                if !nm.is_empty() {
                    for v in [0.0, 0.5, 1.0] {
                        assert!(!show(k, i, v).is_empty(), "{k:?} {nm} {v}");
                    }
                }
            }
        }
    }
}
