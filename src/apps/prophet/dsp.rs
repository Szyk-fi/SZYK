//! Original software DSP for the Rev2 patch architecture. It is not Sequential
//! firmware or a calibrated Curtis circuit model. All storage is preallocated.
use super::{Shared, State};
use crate::audio::AudioProcessor;
use std::{
    f32::consts::{PI, TAU},
    sync::{atomic::Ordering, Arc},
};
const CONTROL_FRAMES: u32 = 8;

fn seconds(x: f32) -> f32 {
    0.001 * 20000.0f32.powf((x / 127.).clamp(0., 1.))
}
// Interpolate CreativeSpiral's measured VCA attack anchors (seconds).
// This fits one observed hardware response, not the firmware lookup table.
fn amp_attack(x: f32) -> f32 {
    const POINTS: [(f32, f32); 17] = [
        (0., 0.003),
        (7., 0.010),
        (15., 0.031),
        (23., 0.075),
        (31., 0.135),
        (39., 0.195),
        (47., 0.260),
        (55., 0.390),
        (63., 0.605),
        (71., 0.735),
        (79., 0.950),
        (87., 1.260),
        (95., 1.830),
        (103., 3.060),
        (111., 6.080),
        (119., 14.220),
        (127., 24.660),
    ];
    let x = x.clamp(0., 127.);
    for pair in POINTS.windows(2) {
        if x <= pair[1].0 {
            let t = (x - pair[0].0) / (pair[1].0 - pair[0].0);
            return pair[0].1 * (pair[1].1 / pair[0].1).powf(t);
        }
    }
    POINTS[16].1
}
fn random(r: &mut u32) -> f32 {
    *r ^= *r << 13;
    *r ^= *r >> 17;
    *r ^= *r << 5;
    *r as f32 / u32::MAX as f32 * 2. - 1.
}
/// Cutoff offset in semitones. Zero is the measured scale (forum measurements of
/// the hardware: one semitone per unit, 105 = 440 Hz). An octave shift briefly
/// looked better against recordings only because the filter lacked the feed-through
/// below; with `FILTER_LEAK` in place the shift gained under 1.5 dB mean error and
/// made cutoffs above 120 6 dB too bright, so it was removed.
const CUTOFF_SHIFT: f32 = 0.;
/// Positive filter-envelope sweeps are scaled up by 1.5. Against 99 dry REVField
/// recordings the programs that open their filter with an envelope (and low-cutoff
/// programs in particular) rendered 7-17 dB quieter and darker than the recordings;
/// 1.5 lowers the mean band error from 13.6 to 12.9 dB and the quietest group's
/// level gap from 13 to 10 dB, while 2-3 over-brighten open-filter programs.
/// A fit to recordings, not a measured value.
const FILTER_ENV_POSITIVE: f32 = 1.5;
fn envp(amount: f32) -> f32 {
    if amount > 127. {
        127. + (amount - 127.) * FILTER_ENV_POSITIVE
    } else {
        amount
    }
}
/// Feed-through around the filter: 2% of the unfiltered oscillator mix,
/// low-passed by a one-pole at 1 kHz, is added to the output. The ideal
/// 24 dB/octave cascade attenuates a sawtooth, pulse or saw+triangle far more
/// than the recorded Rev2 does: against 103 dry REVField recordings the app was
/// 10-25 dB too dark above 1 kHz for those waves and 30+ dB for cutoffs below 60.
/// The leak lowers the mean third-octave band error from 18 to 12 dB and levels
/// the bias across waves and cutoffs; a flat (unfiltered) leak overshot above
/// 4 kHz against Sequential's factory demos, hence the low-pass. Both numbers
/// are fits to recordings, not measured circuit values.
const FILTER_LEAK: f32 = 0.02;
const FILTER_LEAK_HZ: f32 = 1000.;
fn frequency(n: f32) -> f32 {
    440. * ((n - 69.) / 12.).exp2()
}
fn blep(t: f32, d: f32) -> f32 {
    if t < d {
        let x = t / d;
        2. * x - x * x - 1.
    } else if t > 1. - d {
        let x = (t - 1.) / d;
        x * x + 2. * x + 1.
    } else {
        0.
    }
}
// Integrated BLEP correction for slope discontinuities in shaped ramps.
fn blamp(t: f32, d: f32) -> f32 {
    if t < d {
        d * (1. - t / d).powi(3) / 3.
    } else if t > 1. - d {
        d * (1. + (t - 1.) / d).powi(3) / 3.
    } else {
        0.
    }
}
fn lfo_wave(phase: f32, shape: usize, held: f32) -> f32 {
    match shape {
        0 => 1. - 4. * (phase - 0.5).abs(),
        1 => phase,
        2 => 1. - phase,
        3 => {
            if phase < 0.5 {
                1.
            } else {
                0.
            }
        }
        _ => held,
    }
}
fn soft_ceiling(x: f32) -> f32 {
    // Leave normal instrument levels linear; round only overload peaks.
    let a = x.abs();
    if a <= 0.3 {
        x
    } else {
        x.signum() * (0.3 + 0.7 * ((a - 0.3) / 0.7).tanh())
    }
}
fn wave(t: f32, d: f32, shape: u8, modulation: f32) -> f32 {
    let pw = (modulation / 100.).clamp(0.02, 0.98);
    let phase = if shape == 4 {
        t
    } else {
        let s = (modulation / 100.).clamp(0.02, 0.98);
        if t < s {
            t * 0.5 / s
        } else {
            0.5 + (t - s) * 0.5 / (1. - s)
        }
    };
    let width = (modulation / 100.).clamp(0.02, 0.98);
    let edge = (t - width).rem_euclid(1.);
    let slope_jump = 1. / (1. - width) - 1. / width;
    let saw = 2. * phase - 1. - blep(t, d) - (0.5 - width)
        + 0.5 * slope_jump * (blamp(edge, d) - blamp(t, d));
    let tri = 1. - 4. * (phase - 0.5).abs()
        + (1. / width + 1. / (1. - width)) * (blamp(t, d) - blamp(edge, d));
    match shape {
        1 => saw,
        2 => (saw + tri) * 0.5,
        3 => tri,
        4 => {
            (if t < pw { 1. } else { -1. }) - (2. * pw - 1.) + blep(t, d)
                - blep((t - pw).rem_euclid(1.), d)
        }
        _ => 0.,
    }
}
#[derive(Clone, Copy, Default)]
struct Envelope {
    v: f32,
    stage: u8,
    delay: f32,
    held: bool,
}
#[derive(Clone, Copy, Default)]
struct EnvCoeffs {
    delay: f32,
    a: f32,
    d: f32,
    s: f32,
    r: f32,
}
impl EnvCoeffs {
    fn new(p: &[f32; 256], e: usize, sr: f32) -> Self {
        Self {
            delay: if p[38 + e] > 0. {
                seconds(p[38 + e]) * sr
            } else {
                0.
            },
            a: 1.
                / (if e == 1 {
                    amp_attack(p[42])
                } else {
                    seconds(p[41 + e])
                } * sr),
            d: (-6.9078 / (seconds(p[44 + e]) * sr)).exp(),
            s: p[47 + e] / 127.,
            r: (-6.9078 / (seconds(p[50 + e]) * sr)).exp(),
        }
    }
}
impl Envelope {
    fn on(&mut self, c: EnvCoeffs) {
        self.held = true;
        self.delay = c.delay;
        self.stage = 1;
    }
    fn off(&mut self) {
        self.held = false;
        if self.stage != 0 {
            self.stage = 4;
        }
    }
    fn tick(&mut self, c: EnvCoeffs, repeat: bool) -> f32 {
        if self.delay > 0. && self.stage == 1 {
            self.delay -= 1.;
            return self.v;
        }
        match self.stage {
            1 => {
                self.v = (self.v + c.a).min(1.);
                if self.v >= 1. {
                    self.stage = 2;
                }
            }
            2 => {
                self.v = c.s + (self.v - c.s) * c.d;
                if (self.v - c.s).abs() < 0.001 {
                    if repeat && self.held {
                        self.on(c);
                    } else {
                        self.stage = 3;
                    }
                }
            }
            3 => self.v = c.s,
            4 => {
                self.v *= c.r;
                if self.v < 0.00001 {
                    self.v = 0.;
                    if repeat && self.held {
                        self.on(c);
                    } else {
                        self.stage = 0;
                    }
                }
            }
            _ => self.v = 0.,
        }
        self.v
    }
}
#[derive(Clone, Copy, Default)]
struct Filter {
    z: [f32; 4],
    g: f32,
}
impl Filter {
    fn tune(&mut self, hz: f32, sr: f32) {
        let t = (PI * hz.clamp(0.5, sr * 0.38) / sr).tan();
        self.g = t / (1. + t);
    }
    fn tick(&mut self, x: f32, res: f32, four: bool) -> f32 {
        let g = self.g;
        let poles = if four { 4 } else { 2 };
        let k = if four { 4.15 } else { 1.85 } * (res / 127.).clamp(0., 1.);
        let s = if four {
            (1. - g) * (g * g * g * self.z[0] + g * g * self.z[1] + g * self.z[2] + self.z[3])
        } else {
            (1. - g) * (g * self.z[0] + self.z[1])
        };
        let mut u = (x - k * s) / (1. + k * g.powi(poles as i32));
        // Saturate the loop drive, not the integrator memory. Clipping memory
        // every sample caused an artificial loss of body and wrong filter decay.
        u = 4. * (u / 4.).tanh();
        for z in &mut self.z[..poles] {
            let v = (u - *z) * g;
            u = v + *z;
            *z = (u + v).clamp(-8., 8.);
            if z.abs() < 1e-20 {
                *z = 0.;
            }
        }
        u.clamp(-8., 8.)
    }
}
/// All 52 numeric modulation destinations. Multiple paths accumulate; a
/// preceding control tick feeds amount-to-amount paths without recursion.
fn route(m: &mut [f32; 256], dest: usize, amount: f32) {
    let offsets: &[usize] = match dest {
        1 => &[0],
        2 => &[1],
        3 => &[0, 1],
        4 => &[14],
        5 => &[16],
        6 => &[15],
        7 => &[6],
        8 => &[7],
        9 => &[6, 7],
        10 => &[22],
        11 => &[23],
        12 => &[25],
        13 => &[27],
        14 => &[29],
        15 => &[53],
        16 => &[54],
        17 => &[55],
        18 => &[56],
        19 => &[53, 54, 55, 56],
        20 => &[61],
        21 => &[62],
        22 => &[63],
        23 => &[64],
        24 => &[61, 62, 63, 64],
        25 => &[32],
        26 => &[33],
        27 => &[34],
        28 => &[32, 33, 34],
        29 => &[41],
        30 => &[42],
        31 => &[43],
        32 => &[41, 42, 43],
        33 => &[44],
        34 => &[45],
        35 => &[46],
        36 => &[44, 45, 46],
        37 => &[50],
        38 => &[51],
        39 => &[52],
        40 => &[50, 51, 52],
        41 => &[85],
        42 => &[86],
        43 => &[87],
        44 => &[88],
        45 => &[89],
        46 => &[90],
        47 => &[91],
        48 => &[92],
        49 => &[21],
        50 => &[117],
        51 => &[118],
        52 => &[119],
        _ => &[],
    };
    // Published hardware measurements: matrix pitch amounts use half
    // semitones; direct LFO pitch amounts have four times finer resolution.
    let scale = if dest <= 3 {
        63.5
    } else if (20..=24).contains(&dest) {
        508.
    } else {
        127.
    };
    for &i in offsets {
        m[i] += amount * scale;
    }
}
#[derive(Clone, Copy)]
struct Voice {
    note: u8,
    vel: f32,
    held: bool,
    age: u64,
    phase: [f32; 2],
    sub: f32,
    pitch: [f32; 2],
    detune: f32,
    drift: [f32; 2],
    drift_target: [f32; 2],
    drift_remaining: u32,
    pan: f32,
    env: [Envelope; 3],
    ec: [EnvCoeffs; 3],
    filter: Filter,
    lfo_phase: [f32; 4],
    lfo: [f32; 4],
    lfo_hold: [f32; 4],
    mod_previous: [f32; 256],
    leak_lp: f32,
    freq: [f32; 2],
    shape_mod: [f32; 2],
    params: [f32; 256],
    last: f32,
    rng: u32,
    tick: u32,
}
impl Voice {
    fn new(i: usize) -> Self {
        Self {
            note: 60,
            vel: 0.,
            held: false,
            age: 0,
            phase: [i as f32 * 0.137 % 1., i as f32 * 0.317 % 1.],
            sub: 0.,
            pitch: [60.; 2],
            detune: 0.,
            drift: [0.; 2],
            drift_target: [0.; 2],
            drift_remaining: 0,
            pan: 0.,
            env: [Envelope::default(); 3],
            ec: [EnvCoeffs::default(); 3],
            filter: Filter::default(),
            lfo_phase: std::array::from_fn(|l| ((i * 7 + l * 11) as f32 * 0.137).fract()),
            lfo: [0.; 4],
            lfo_hold: [0.; 4],
            mod_previous: [0.; 256],
            leak_lp: 0.,
            freq: [0.; 2],
            shape_mod: [50.; 2],
            params: [0.; 256],
            last: 0.,
            rng: 0x8913281u32.wrapping_add(i as u32 * 7919),
            tick: 0,
        }
    }
    fn on(&mut self, n: u8, vel: u8, age: u64, p: &[f32; 256], sr: f32, legato: bool) {
        let active = self.held;
        self.note = n;
        self.vel = vel as f32 / 127.;
        self.age = age;
        self.held = true;
        for e in 0..3 {
            self.ec[e] = EnvCoeffs::new(p, e, sr);
            if !legato || !active {
                self.env[e].on(self.ec[e]);
            }
        }
        for o in 0..2 {
            if p[19] < 0.5 || (p[18] as usize % 2 == 1 && !active) || p[8 + o] <= 0. {
                self.pitch[o] = n as f32;
            }
            if p[12 + o] > 0.5 {
                self.phase[o] = 0.;
            }
        }
        for l in 0..4 {
            if p[73 + l] > 0.5 {
                self.lfo_phase[l] = 0.;
            }
        }
        self.tick = 0;
    }
    fn off(&mut self) {
        self.held = false;
        for e in &mut self.env {
            e.off();
        }
    }
    fn control(&mut self, p: &[f32; 256], state: &State, seq: [f32; 4], sr: f32, bpm: f32) {
        let mut sources = [0.; 23];
        sources[1..5].copy_from_slice(&seq);
        sources[5..9].copy_from_slice(&self.lfo);
        for e in 0..3 {
            sources[9 + e] = self.env[e].v;
        }
        sources[12] = state.bend;
        sources[13] = state.wheel;
        sources[14] = state.pressure;
        sources[15] = state.breath;
        sources[16] = state.foot;
        sources[17] = state.expression;
        sources[18] = self.vel;
        sources[19] = self.note as f32 / 127.;
        sources[20] = random(&mut self.rng);
        sources[21] = 1.;
        sources[22] = self.last;
        let mut m = [0.; 256];
        for slot in 0..8 {
            let src = (p[77 + slot] as usize).min(22);
            route(
                &mut m,
                p[93 + slot] as usize,
                sources[src] * (p[85 + slot] + self.mod_previous[85 + slot] - 127.) / 127.,
            );
        }
        for (slot, src) in [13, 14, 15, 18, 16].iter().enumerate() {
            route(
                &mut m,
                p[102 + slot * 2] as usize,
                sources[*src] * (p[101 + slot * 2] - 127.) / 127.,
            );
        }
        for l in 0..4 {
            route(
                &mut m,
                p[65 + l] as usize,
                self.lfo[l] * (p[61 + l] + self.mod_previous[61 + l]) / 127.
                    * if (1..=3).contains(&(p[65 + l] as usize)) {
                        0.25
                    } else {
                        1.
                    },
            );
        }
        route(
            &mut m,
            p[30] as usize,
            self.env[2].v * (p[34] + self.mod_previous[34] - 127.) / 127.
                * (1. - p[37] / 127. * (1. - self.vel)),
        );
        for t in 0..4 {
            let dest = p[111 + t] as usize;
            if dest <= 3 && dest > 0 {
                route(&mut m, dest, seq[t] * 125. / 127.);
            } else {
                route(&mut m, dest, seq[t]);
            }
        }
        self.mod_previous = m;
        self.params = std::array::from_fn(|i| p[i] + m[i]);
        self.advance_lfos(p, &m, sr, bpm);
        for e in 0..3 {
            self.ec[e] = EnvCoeffs::new(&self.params, e, sr);
        }
        if self.drift_remaining == 0 {
            self.drift_target = std::array::from_fn(|_| random(&mut self.rng));
            self.drift_remaining = (sr * (4. + 16. * random(&mut self.rng).abs())) as u32;
        }
        self.drift_remaining = self.drift_remaining.saturating_sub(CONTROL_FRAMES);
        let drift_slew = 1. - (-(CONTROL_FRAMES as f32) / (sr * 3.)).exp();
        for o in 0..2 {
            self.drift[o] += (self.drift_target[o] - self.drift[o]) * drift_slew;
        }
        for o in 0..2 {
            let target = state.tuning[self.note as usize];
            let glide = seconds(p[8 + o]) * 0.2;
            if p[19] < 0.5 || p[8 + o] <= 0. {
                self.pitch[o] = target;
            } else if p[18] < 2. {
                let move_by = CONTROL_FRAMES as f32 * 12. / (glide * sr);
                self.pitch[o] += (target - self.pitch[o]).clamp(-move_by, move_by);
            } else {
                self.pitch[o] += (target - self.pitch[o])
                    * (1. - (-(CONTROL_FRAMES as f32) / (glide * sr)).exp());
            }
            let pitch = if p[10 + o] > 0.5 {
                self.pitch[o] - 24.
            } else {
                0.
            };
            self.freq[o] = frequency(
                pitch
                    + self.params[o]
                    + (p[2 + o] - 50.) / 100.
                    + state.bend * p[20]
                    + self.detune
                    + self.drift[o] * (self.params[21].clamp(0., 127.) / 127.).powi(2) * 4.
                    + state.master_coarse
                    + state.master_fine / 100.,
            )
            .clamp(0.01, sr * 0.35);
            self.shape_mod[o] = self.params[6 + o].clamp(0., 99.);
        }
        let env = self.env[0].v * (envp(self.params[32]) - 127.) * (1. - p[35] / 127. * (1. - self.vel));
        let cut = self.params[22] + env + p[24] / 64. * (self.note as f32 + 12.);
        self.filter.tune(frequency(cut - 36. + CUTOFF_SHIFT), sr);
    }
    fn advance_lfos(&mut self, p: &[f32; 256], m: &[f32; 256], sr: f32, bpm: f32) {
        for l in 0..4 {
            let rate = (p[53 + l] + m[53 + l]).clamp(0., 150.);
            let hz = if p[69 + l] > 0.5 {
                let periods = [
                    32.,
                    16.,
                    8.,
                    6.,
                    4.,
                    3.,
                    2.,
                    1.5,
                    1.,
                    2. / 3.,
                    0.5,
                    1. / 3.,
                    0.25,
                    1. / 6.,
                    0.125,
                    0.0625,
                ];
                // Edisyn's hardware editor groups the 0..150 dial into
                // nine-value clock-division bands, not a separate >127 mode.
                let idx = (rate / 9.) as usize;
                bpm / 60. / (periods[idx.min(15)] * step_beats(p[131] as usize, 0))
            } else {
                0.022 * (500.0f32 / 0.022).powf(rate / 150.)
            };
            let next = self.lfo_phase[l] + CONTROL_FRAMES as f32 * hz / sr;
            if next >= 1. {
                self.lfo_hold[l] = random(&mut self.rng);
            }
            self.lfo_phase[l] = next.fract();
            let t = self.lfo_phase[l];
            self.lfo[l] = lfo_wave(t, p[57 + l] as usize, self.lfo_hold[l]);
        }
    }
    fn sample(&mut self, p: &[f32; 256], state: &State, seq: [f32; 4], sr: f32, bpm: f32) -> f32 {
        if self.tick % CONTROL_FRAMES == 0 {
            self.control(p, state, seq, sr, bpm);
        }
        self.tick = self.tick.wrapping_add(1);
        for e in 0..3 {
            self.env[e].tick(self.ec[e], e == 2 && p[31] > 0.5);
        }
        let d = [self.freq[0] / sr, self.freq[1] / sr];
        let a = wave(self.phase[0], d[0], p[4] as u8, self.shape_mod[0]);
        let b = wave(self.phase[1], d[1], p[5] as u8, self.shape_mod[1]);
        self.phase[0] = (self.phase[0] + d[0]).fract();
        let next = self.phase[1] + d[1];
        self.phase[1] = next.fract();
        if next >= 1. && p[17] > 0.5 {
            self.phase[0] = self.phase[1] / d[1] * d[0];
        }
        self.sub = (self.sub + d[0] * 0.5).fract();
        let sub = wave(self.sub, d[0] * 0.5, 4, 50.);
        if self.env[1].stage == 0 && self.params[27] <= 0. && !self.held {
            self.last = 0.;
            return 0.;
        }
        let mix = (self.params[14] / 127.).clamp(0., 1.);
        let noise = random(&mut self.rng);
        let signal = a * (1. - mix)
            + b * mix
            + sub * self.params[15].clamp(0., 127.) / 127.
            + noise * self.params[16].clamp(0., 127.) / 127.;
        if self.params[25] > 0. {
            let cut = self.params[22]
                + self.env[0].v * (envp(self.params[32]) - 127.) * (1. - p[35] / 127. * (1. - self.vel))
                + p[24] / 64. * (self.note as f32 + 12.)
                + a * self.params[25] * 0.5;
            self.filter.tune(frequency(cut - 36. + CUTOFF_SHIFT), sr);
        }
        let filtered = self
            .filter
            .tick(signal * 0.45 + 1e-6, self.params[23], p[26] > 0.5)
            + {
                let a = 1. - (-TAU * FILTER_LEAK_HZ / sr).exp();
                self.leak_lp += (signal * 0.45 - self.leak_lp) * a;
                self.leak_lp * FILTER_LEAK
            };
        // Velocity adds to the envelope amount rather than scaling it down: 65 of
        // Sequential's 512 factory programs (Livid Saws among them) set the amp
        // envelope amount near 0 with velocity at 127 and depend on velocity to
        // open the VCA; scaling would leave them silent.
        let amount = (self.params[33] + p[36] * self.vel).clamp(0., 127.);
        let amp = (self.env[1].v * amount / 127. + self.params[27] / 127.).clamp(0., 2.);
        self.last = (filtered * amp).clamp(-4., 4.);
        self.last
    }
}
pub fn step_beats(div: usize, step: usize) -> f32 {
    let base = [
        2.,
        1.,
        0.5,
        0.5,
        0.5,
        1. / 3.,
        0.25,
        0.25,
        0.25,
        1. / 6.,
        0.125,
        1. / 12.,
        0.0625,
    ][div.min(12)];
    let swing = match div {
        3 | 7 => 1. / 6.,
        4 | 8 => 1. / 3.,
        _ => 0.,
    };
    base * (1. + if step % 2 == 0 { swing } else { -swing })
}
struct Effects {
    ring: Box<[[f32; 2]]>,
    pos: usize,
    phase: f32,
    chorus_phase: f32,
    ap: [[f32; 6]; 2],
    last: [f32; 2],
    tone: [f32; 2],
    hp: [Filter; 2],
    kind: u8,
    reverb: [Box<[f32]>; 8],
    reverb_tone: [f32; 8],
    reverb_age: usize,
}
impl Effects {
    fn new() -> Self {
        Self {
            ring: vec![[0.; 2]; 192002].into_boxed_slice(),
            pos: 0,
            phase: 0.,
            chorus_phase: 0.,
            ap: [[0.; 6]; 2],
            last: [0.; 2],
            tone: [0.; 2],
            hp: [Filter::default(); 2],
            kind: 0,
            reverb: std::array::from_fn(|_| vec![0.; 65536].into_boxed_slice()),
            reverb_tone: [0.; 8],
            reverb_age: 0,
        }
    }
    fn read(&self, delay: f32, c: usize) -> f32 {
        let d = delay.clamp(1., self.ring.len() as f32 - 2.);
        let w = d as usize;
        let f = d.fract();
        let i = (self.pos + self.ring.len() - w) % self.ring.len();
        let j = (i + self.ring.len() - 1) % self.ring.len();
        self.ring[i][c] * (1. - f) + self.ring[j][c] * f
    }
    fn process(
        &mut self,
        x: [f32; 2],
        p: &[f32; 256],
        sr: f32,
        bpm: f32,
        note: u8,
        modulation: [f32; 3],
    ) -> [f32; 2] {
        let kind = if p[116] > 0.5 { p[115] as u8 } else { 0 };
        let mix = ((p[117] + modulation[0]) / 127.).clamp(0., 1.);
        let a = ((p[118] + modulation[1]) / 255.).clamp(0., 1.);
        let b = ((p[119] + modulation[2]) / 127.).clamp(0., 1.);
        if kind != self.kind {
            self.ap = [[0.; 6]; 2];
            self.last = [0.; 2];
            self.kind = kind;
            self.reverb_tone = [0.; 8];
            self.reverb_age = 0;
        }
        self.phase = (self.phase + (0.03 + 8. * a * a) / sr).fract();
        self.chorus_phase = (self.chorus_phase + (0.03 + 8. * a * a) * 0.73 / sr).fract();
        let lfo = (self.phase * TAU).sin();
        let mut wet = x;
        let mut write = [0.; 2];
        match kind {
            1..=3 => {
                let mut time = 0.001 + 0.999 * a;
                if p[120] > 0.5 {
                    let beats = [
                        4.,
                        3.,
                        2.,
                        1.5,
                        1.,
                        2. / 3.,
                        0.75,
                        0.5,
                        1. / 3.,
                        0.375,
                        0.25,
                    ];
                    time = beats[((p[118] + modulation[1]).clamp(0., 255.) as usize).min(10)] * 60.
                        / bpm;
                    while time > 1. {
                        time *= 0.5;
                    }
                }
                for c in 0..2 {
                    wet[c] = self.read(time * sr, c);
                    if kind == 3 {
                        self.tone[c] += 0.08 * (wet[c] - self.tone[c]);
                        wet[c] = self.tone[c].tanh();
                    }
                    write[c] = x[if kind == 1 { 0 } else { c }]
                        + wet[if kind == 2 { 1 - c } else { c }] * b * 0.98;
                }
            }
            4 | 8 | 9 => {
                for c in 0..2 {
                    let l = if c == 0 {
                        lfo
                    } else {
                        (self.phase * TAU + PI * 0.5).sin()
                    };
                    let delay = if kind == 4 {
                        sr * (0.018 + 0.01 * b * l)
                    } else {
                        sr * (0.003 + 0.0028 * b * l)
                    };
                    let delayed = self.read(delay, c);
                    let dry = if kind == 4 {
                        x[c]
                    } else {
                        self.read(sr * 0.003, c)
                    };
                    wet[c] = if kind == 4 {
                        let second = self.read(
                            sr * (0.022
                                + 0.005
                                    * b
                                    * (self.chorus_phase * TAU + c as f32 * PI + 1.1).sin()),
                            c,
                        );
                        (delayed + second) * 0.5
                    } else {
                        dry - delayed
                    };
                    write[c] = x[c] + if kind == 8 { delayed * 0.75 } else { 0. };
                }
            }
            5..=7 => {
                let g = (0.15 + 0.75 * (lfo * 0.5 + 0.5) * b).clamp(0.05, 0.92);
                let feedback = if kind == 5 {
                    0.72
                } else if kind == 6 {
                    0.22
                } else {
                    0.45
                };
                for c in 0..2 {
                    let mut u = x[c] + self.last[c] * feedback;
                    for z in &mut self.ap[c] {
                        let y = *z - g * u;
                        *z = u + g * y;
                        u = y;
                    }
                    self.last[c] = u.clamp(-4., 4.);
                    wet[c] = (x[c] + u) * 0.5;
                }
            }
            10 => {
                // Eight independent delay lines with an energy-preserving
                // Householder feedback matrix, rather than a shared four-tap comb.
                // Logical age invalidates old tails without clearing megabytes
                // on the audio callback when the effect is selected.
                let times = [
                    0.0297, 0.0371, 0.0411, 0.0437, 0.0531, 0.0617, 0.0719, 0.0797,
                ];
                let size = 0.45 + 1.7 * a;
                let decay = 0.3 + 7. * a;
                let damping = 1. - (-TAU * (1000. + 15000. * b * b) / sr).exp();
                let mut taps = [0.; 8];
                let mut lengths = [0; 8];
                let pos = self.reverb_age & 65535;
                for i in 0..8 {
                    let len = (times[i] * size * sr).round().clamp(1., 65535.) as usize;
                    lengths[i] = len;
                    let delayed = if self.reverb_age >= len {
                        self.reverb[i][pos.wrapping_sub(len) & 65535]
                    } else {
                        0.
                    };
                    self.reverb_tone[i] += damping * (delayed - self.reverb_tone[i]);
                    taps[i] = self.reverb_tone[i];
                }
                let sum = taps.iter().sum::<f32>() * 0.25;
                for i in 0..8 {
                    let feedback = (-6.9078 * lengths[i] as f32 / sr / decay).exp();
                    let input = (if i % 2 == 0 { x[0] } else { x[1] }) * 0.5;
                    self.reverb[i][pos] = (input + (taps[i] - sum) * feedback).clamp(-8., 8.);
                }
                wet[0] =
                    (taps[0] + taps[1] - taps[2] + taps[3] - taps[4] + taps[5] - taps[6] - taps[7])
                        * 0.3535534;
                wet[1] =
                    (taps[0] - taps[1] + taps[2] + taps[3] + taps[4] - taps[5] - taps[6] - taps[7])
                        * 0.3535534;
                self.reverb_age = self.reverb_age.saturating_add(1);
            }
            11 => {
                let hz = if p[119] > 0.5 {
                    frequency(note as f32) * 0.125 * 64.0f32.powf(a)
                } else {
                    0.1 * 20000.0f32.powf(a)
                };
                self.phase = (self.phase - (0.03 + 8. * a * a) / sr + hz / sr).rem_euclid(1.);
                for c in 0..2 {
                    wet[c] = x[c] * (self.phase * TAU).sin();
                }
            }
            12 => {
                for c in 0..2 {
                    let u = (x[c] * (1. + a * 60.)).tanh();
                    self.tone[c] += (0.01 + 0.99 * b) * (u - self.tone[c]);
                    wet[c] = self.tone[c];
                }
            }
            13 => {
                for c in 0..2 {
                    self.hp[c].tune(20. * 900.0f32.powf(a), sr);
                    wet[c] = x[c] - self.hp[c].tick(x[c], b * 127., false);
                }
            }
            _ => {}
        }
        self.ring[self.pos] = write.map(|v| if v.is_finite() { v.clamp(-4., 4.) } else { 0. });
        self.pos = (self.pos + 1) % self.ring.len();
        if kind == 0 {
            x
        } else {
            std::array::from_fn(|c| x[c] * (1. - mix) + wet[c] * mix)
        }
    }
}
struct Layer {
    voices: [Voice; 16],
    prior: [u8; 128],
    age: [u64; 128],
    serial: u64,
    step: usize,
    elapsed: f32,
    first: bool,
    generated: [u8; 128],
    ties: [bool; 128],
    poly_notes: [Option<u8>; 6],
    poly_vel: [u8; 6],
    gate: [usize; 4],
    seq: [f32; 4],
    seq_target: [f32; 4],
    gate_off: bool,
    duration: f32,
    count: usize,
    fx: Effects,
    order: [u8; 128],
    order_len: usize,
    arp_index: usize,
    last_run: bool,
}
impl Layer {
    fn new() -> Self {
        Self::with_seed(0)
    }
    fn with_seed(seed: usize) -> Self {
        Self {
            voices: std::array::from_fn(|i| Voice::new(i + seed)),
            prior: [0; 128],
            age: [0; 128],
            serial: 0,
            step: 0,
            elapsed: 0.,
            first: true,
            generated: [0; 128],
            ties: [false; 128],
            poly_notes: [None; 6],
            poly_vel: [0; 6],
            gate: [0; 4],
            seq: [0.; 4],
            seq_target: [0.; 4],
            gate_off: false,
            duration: 0.,
            count: 16,
            fx: Effects::new(),
            order: [0; 128],
            order_len: 0,
            arp_index: 0,
            last_run: false,
        }
    }
    fn keys(&mut self, notes: &[u8; 128], p: &[f32; 256], sr: f32) {
        let phrase_start = self.prior.iter().all(|&n| n == 0);
        let shared_phase = self
            .voices
            .iter()
            .find(|v| v.held)
            .map(|v| v.lfo_phase)
            .unwrap_or([0.; 4]);
        for n in 0..128 {
            if notes[n] > 0 && self.prior[n] == 0 {
                self.serial = self.serial.wrapping_add(1);
                self.age[n] = self.serial;
            }
        }
        if p[123] > 0.5 {
            let key = match p[122] as usize % 3 {
                0 => (0..128).find(|&n| notes[n] > 0),
                1 => (0..128).rev().find(|&n| notes[n] > 0),
                _ => (0..128)
                    .filter(|&n| notes[n] > 0)
                    .max_by_key(|&n| self.age[n]),
            };
            let used = if p[124] >= 16. {
                self.count
            } else {
                (p[124] as usize + 1).min(self.count)
            };
            for i in 0..self.count {
                let v = &mut self.voices[i];
                if let Some(n) = key.filter(|_| i < used) {
                    let retrigger = p[122] >= 3. && self.prior[n] == 0;
                    if !v.held || v.note != n as u8 || retrigger {
                        v.detune = if used > 1 {
                            (i as f32 / (used - 1) as f32 * 2. - 1.) * p[208] / 16. * 0.5
                        } else {
                            0.
                        };
                        v.on(n as u8, notes[n], self.age[n], p, sr, p[122] < 3.);
                        for l in 0..4 {
                            if p[73 + l] > 0.5 {
                                v.lfo_phase[l] = if phrase_start { 0. } else { shared_phase[l] };
                            }
                        }
                    }
                } else if v.held {
                    v.off();
                }
            }
        } else {
            for v in &mut self.voices {
                if v.held && notes[v.note as usize] == 0 {
                    v.off();
                }
            }
            for n in 0..128 {
                if notes[n] == 0 || self.prior[n] > 0 {
                    continue;
                }
                let i = (0..self.count)
                    .filter(|&i| self.voices[i].env[1].stage == 0 && !self.voices[i].held)
                    .min_by_key(|&i| self.voices[i].age)
                    .or_else(|| {
                        (0..self.count)
                            .filter(|&i| !self.voices[i].held)
                            .min_by(|&a, &b| {
                                self.voices[a].env[1].v.total_cmp(&self.voices[b].env[1].v)
                            })
                    })
                    .unwrap_or_else(|| {
                        (0..self.count)
                            .min_by_key(|&i| self.voices[i].age)
                            .unwrap_or(0)
                    });
                let v = &mut self.voices[i];
                v.detune = 0.;
                v.on(n as u8, notes[n], self.age[n], p, sr, false);
                for l in 0..4 {
                    if p[73 + l] > 0.5 {
                        v.lfo_phase[l] = if phrase_start { 0. } else { shared_phase[l] };
                    }
                }
            }
        }
        for (i, v) in self.voices.iter_mut().enumerate() {
            v.pan = (if i % 2 == 0 { -1. } else { 1. }) * p[29] / 127.;
        }
        self.prior = *notes;
    }
    fn schedule(
        &mut self,
        held: &[u8; 128],
        p: &[f32; 256],
        state: &State,
        sr: f32,
        bpm: f32,
    ) -> [u8; 128] {
        let arp = p[136] > 0.5;
        let poly = p[139] > 0.5 && state.playing && !arp;
        let gated = p[139] < 0.5 && !arp;
        let down = held.iter().any(|v| *v > 0);
        let fresh =
            (0..128).any(|n| held[n] > 0 && !self.order[..self.order_len].contains(&(n as u8)));
        if fresh {
            if p[135] > 0.5 && arp {
                self.order_len = 0;
            }
            for n in 0..128 {
                if held[n] > 0
                    && !self.order[..self.order_len].contains(&(n as u8))
                    && self.order_len < 128
                {
                    self.order[self.order_len] = n as u8;
                    self.order_len += 1;
                }
            }
            if gated && (p[138] == 0. || p[138] == 2.) {
                self.gate = [0; 4];
                self.step = 0;
                self.elapsed = 0.;
                self.first = true;
            }
        }
        if !state.hold {
            let mut len = 0;
            for i in 0..self.order_len {
                let n = self.order[i];
                if held[n as usize] > 0 {
                    self.order[len] = n;
                    len += 1;
                }
            }
            self.order_len = len;
        }
        if poly && !self.last_run {
            self.step = 0;
            self.elapsed = 0.;
            self.first = true;
        }
        self.last_run = poly;
        let run = poly || ((arp || gated) && down);
        let duration = if self.duration > 0. {
            self.duration
        } else {
            step_beats(p[131] as usize, self.step) * 60. / bpm
        };
        let key_step = gated && p[138] == 4.;
        let trigger = run
            && (self.first
                || if key_step {
                    fresh
                } else {
                    self.elapsed >= duration
                });
        if trigger {
            self.first = false;
            self.elapsed = 0.;
            self.gate_off = false;
            self.duration = step_beats(p[131] as usize, self.step) * 60. / bpm;
            if arp {
                self.generated = [0; 128];
                let mut list = [0u8; 384];
                let mut velocities = [0u8; 384];
                let mut len = 0;
                let octaves = (p[133] as usize + 1).min(3);
                for oct in 0..octaves {
                    for j in 0..self.order_len {
                        let n = if p[132] == 4. {
                            self.order[j] as usize
                        } else {
                            let mut sorted = self.order;
                            sorted[..self.order_len].sort_unstable();
                            sorted[j] as usize
                        };
                        let velocity = held[n].max(1);
                        let n = n + oct * 12;
                        if n < 128 {
                            list[len] = n as u8;
                            velocities[len] = velocity;
                            len += 1;
                        }
                    }
                }
                if len > 0 {
                    let repeat = (p[134] as usize + 1).min(4);
                    let idx = self.arp_index / repeat;
                    let k = match p[132] as usize {
                        1 => len - 1 - idx % len,
                        2 => {
                            let period = (len * 2).saturating_sub(2).max(1);
                            let at = idx % period;
                            if at < len {
                                at
                            } else {
                                period - at
                            }
                        }
                        3 => {
                            (self
                                .serial
                                .wrapping_mul(1664525)
                                .wrapping_add(self.arp_index as u64 * 1013904223)
                                as usize)
                                % len
                        }
                        _ => idx % len,
                    };
                    let n = list[k];
                    self.generated[n as usize] = velocities[k];
                    self.arp_index = self.arp_index.wrapping_add(1);
                }
            } else if poly {
                self.generated = [0; 128];
                self.ties = [false; 128];
                let b = state.layer * 1024;
                let mut length = 64;
                for s in 0..64 {
                    if state.patch.data[b + 320 + s] < 128 {
                        length = s.max(1);
                        break;
                    }
                }
                self.step %= length;
                let mut continuing = [false; 128];
                for track in 0..6 {
                    let n = state.patch.data[b + 256 + track * 128 + self.step];
                    let vel = state.patch.data[b + 320 + track * 128 + self.step];
                    if n == 128 && vel >= 129 {
                        if let Some(note) = self.poly_notes[track] {
                            self.generated[note as usize] = self.poly_vel[track];
                            continuing[note as usize] = true;
                        }
                    } else if n < 128 && vel >= 129 {
                        let transpose = held
                            .iter()
                            .position(|v| *v > 0)
                            .map_or(0, |n| n as i32 - 60);
                        let note = (n as i32 + transpose).clamp(0, 127) as u8;
                        self.poly_notes[track] = Some(note);
                        self.poly_vel[track] = vel - 128;
                        self.generated[note as usize] = vel - 128;
                    } else {
                        self.poly_notes[track] = None;
                        self.poly_vel[track] = 0;
                    }
                    let next = (self.step + 1) % length;
                    if state.patch.data[b + 256 + track * 128 + next] == 128
                        && state.patch.data[b + 320 + track * 128 + next] >= 129
                    {
                        if let Some(note) = self.poly_notes[track] {
                            self.ties[note as usize] = true;
                        }
                    }
                }
                for n in 0..128 {
                    if self.generated[n] > 0 && !continuing[n] {
                        self.prior[n] = 0;
                    }
                }
                for v in &mut self.voices {
                    if v.held && !continuing[v.note as usize] {
                        v.off();
                    }
                }
            } else if gated {
                for t in 0..4 {
                    let offset = 140 + t * 16;
                    let step = self.gate[t];
                    let mut value = p[offset + step];
                    if value == 126. {
                        self.gate[t] = 0;
                        value = p[offset];
                    }
                    self.seq_target[t] = if value >= 126. { 0. } else { value / 125. };
                    self.gate[t] = (self.gate[t] + 1) % 16;
                }
                if p[138] < 2. && p[140 + self.gate[0].wrapping_add(15) % 16] != 127. {
                    for v in &mut self.voices {
                        if v.held {
                            for e in 0..3 {
                                v.env[e].on(v.ec[e]);
                            }
                        }
                    }
                }
            }
            self.step = self.step.wrapping_add(1);
        }
        if gated {
            for t in 0..4 {
                if t % 2 == 0 && p[112 + t] == 53. {
                    let seconds = 0.001 * 10000.0f32.powf(self.seq_target[t + 1]);
                    self.seq[t] +=
                        (self.seq_target[t] - self.seq[t]) * (1. - (-1. / (seconds * sr)).exp());
                } else {
                    self.seq[t] = self.seq_target[t];
                }
            }
            if p[138] < 2. && !self.gate_off && self.elapsed >= duration * 0.5 {
                for v in &mut self.voices {
                    if v.held {
                        for e in &mut v.env {
                            e.off();
                        }
                    }
                }
                self.gate_off = true;
            }
            let prior_step = self.gate[0].wrapping_add(15) % 16;
            if p[138] < 2. && p[140 + prior_step] == 127. {
                for v in &mut self.voices {
                    for e in &mut v.env {
                        e.off();
                    }
                }
            }
        }
        if run && !key_step {
            self.elapsed += 1. / sr;
        }
        if !run {
            self.generated = [0; 128];
            if !down {
                self.first = true;
                self.arp_index = 0;
            }
        }
        if arp || poly {
            if self.elapsed >= duration * 0.5 {
                let mut out = self.generated;
                for n in 0..128 {
                    if !self.ties[n] {
                        out[n] = 0;
                    }
                }
                out
            } else {
                self.generated
            }
        } else {
            *held
        }
    }
    fn render(&mut self, p: &[f32; 256], state: &State, sr: f32, bpm: f32) -> [f32; 2] {
        let mut out = [0.; 2];
        let mut fxmod = [0.; 3];
        let mut active = 0;
        for (i, v) in self.voices[..self.count].iter_mut().enumerate() {
            let u = v.sample(p, state, self.seq, sr, bpm);
            let pan = if p[209] > 0.5 {
                (v.pan + v.mod_previous[29] / 127.).clamp(-1., 1.)
            } else {
                (if i % 2 == 0 { -1. } else { 1. }) * (v.params[29] / 127.).clamp(0., 1.)
            };
            out[0] += u * ((1. - pan) * 0.5).sqrt();
            out[1] += u * ((1. + pan) * 0.5).sqrt();
            if v.env[1].stage > 0 {
                active += 1;
                for i in 0..3 {
                    fxmod[i] += v.mod_previous[117 + i];
                }
            }
        }
        if active > 0 {
            for m in &mut fxmod {
                *m /= active as f32;
            }
        }
        let gain = 0.3 * (p[28] / 127.).clamp(0., 1.);
        out = out.map(|v| v * gain);
        let low = (0..128).find(|&n| self.prior[n] > 0).unwrap_or(60) as u8;
        self.fx.process(out, p, sr, bpm, low, fxmod)
    }
}
pub struct Processor {
    shared: Arc<Shared>,
    state: State,
    layers: [Layer; 2],
    generation: u32,
    params: [[f32; 256]; 2],
    clock: Arc<crate::clock::Clock>,
    tail: f32,
    level: f32,
    /// The Level jack only (no Mixer fader), smoothed: what the audio bus carries, so a processor reading Rev2 hears it whatever its strip is at.
    raw_level: f32,
    jacks: crate::modbus::ModuleJacks,
    trig: crate::modbus::TrigNote,
    trig_key: Option<u8>,
}
impl Processor {
    pub fn new(shared: Arc<Shared>) -> Self {
        Self {
            jacks: shared.jacks.clone(),
            trig: crate::modbus::TrigNote::new(),
            trig_key: None,
            shared,
            state: State::default(),
            layers: [Layer::new(), Layer::with_seed(16)],
            generation: u32::MAX,
            params: [[0.; 256]; 2],
            clock: crate::clock::Clock::shared(),
            tail: 0.,
            level: 0.,
            raw_level: 0.,
        }
    }
}
impl AudioProcessor for Processor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sr: f32) {
        if channels == 0 || !sr.is_finite() || !(8000.0..=192000.0).contains(&sr) {
            buffer.fill(0.);
            return;
        }
        if let Ok(s) = self.shared.state.try_lock() {
            self.state = *s;
        }
        // Jacks: V/Oct transposes every held key by whole semitones (read per block, so a
        // change restarts the held notes), Trig holds a key (middle C) while its gate is high.
        let fired = self.jacks.poll_trig();
        for e in self.trig.step(&self.jacks, fired, 0.0).into_iter().flatten() {
            self.trig_key = match e {
                crate::modbus::NoteEdge::On(n) => Some(n),
                crate::modbus::NoteEdge::Off(_) => None,
            };
        }
        if let Some(k) = self.trig_key {
            self.state.notes[k as usize] = self.state.notes[k as usize].max(100);
        }
        let semis = self.jacks.semitones().round() as i32;
        if semis != 0 {
            let shift = |a: &[u8; 128]| {
                let mut o = [0u8; 128];
                for (n, &v) in a.iter().enumerate() {
                    let t = n as i32 + semis;
                    if v > 0 && (0..128).contains(&t) {
                        o[t as usize] = v;
                    }
                }
                o
            };
            self.state.notes = shift(&self.state.notes);
            self.state.midi_notes = [shift(&self.state.midi_notes[0]), shift(&self.state.midi_notes[1])];
        }
        if self.generation != self.state.generation {
            for layer in &mut self.layers {
                for v in &mut layer.voices {
                    v.off();
                }
                layer.prior = [0; 128];
                layer.first = true;
            }
            self.generation = self.state.generation;
        }
        for layer in 0..2 {
            let b = layer * 1024;
            for i in 0..256 {
                self.params[layer][i] = self.state.patch.data[b + i] as f32;
            }
            for (j, &i) in [22, 23, 6, 7, 14, 15, 16, 32].iter().enumerate() {
                self.params[layer][i] = (self.params[layer][i]
                    + self.shared.mods[layer * 8 + j].get() * 127.)
                    .clamp(0., 255.);
            }
        }
        let snap = self.clock.snap();
        let mut layer_states = [self.state; 2];
        for (l, s) in layer_states.iter_mut().enumerate() {
            s.layer = l;
            if self.state.follow_clock && !snap.running {
                s.playing = false;
            }
        }
        let mode = if self.state.multi {
            1
        } else {
            self.state.patch.data[231].min(2)
        };
        let voices = if self.state.voices == 8 { 8 } else { 16 };
        let count = if mode > 0 { voices / 2 } else { voices };
        for l in &mut self.layers {
            l.count = count;
        }
        let target = (self.shared.level.get() + self.shared.external.get()).clamp(0., 2.) * self.jacks.level();
        let slew = 1. - (-1. / (sr * 0.01)).exp();
        let decay = (-1. / (sr * 0.8)).exp();
        let mut bus = self.shared.output.try_lock().ok();
        if let Some(b) = bus.as_mut() {
            let len = (buffer.len() / channels).min(b.capacity());
            b.resize(len, 0.);
        }
        let mut peak = 0.0f32;
        for (frame_i, frame) in buffer.chunks_mut(channels).enumerate() {
            let mut sum = [0.; 2];
            for layer in 0..if mode == 0 { 1 } else { 2 } {
                let mut held = self.state.notes;
                for n in 0..128 {
                    held[n] = held[n]
                        .max(self.state.midi_notes[if self.state.multi { layer } else { 0 }][n]);
                }
                if mode == 2 {
                    let split = self.state.patch.data[232];
                    for n in 0..128 {
                        if (layer == 0 && n >= split as usize) || (layer == 1 && n < split as usize)
                        {
                            held[n] = 0;
                        }
                    }
                }
                let p = &self.params[layer];
                let bpm = if self.state.follow_clock {
                    snap.bpm
                } else {
                    p[130].clamp(30., 250.)
                };
                let state = &layer_states[layer];
                let notes = self.layers[layer].schedule(&held, p, state, sr, bpm);
                if notes != self.layers[layer].prior {
                    self.layers[layer].keys(&notes, p, sr);
                }
                let x = self.layers[layer].render(p, state, sr, bpm);
                for c in 0..2 {
                    sum[c] += x[c];
                }
            }
            self.level += (target - self.level) * slew;
            self.raw_level += (self.jacks.level().clamp(0., 2.) - self.raw_level) * slew;
            let raw = sum.map(|v| if v.is_finite() { soft_ceiling(v * 4. * self.raw_level) } else { 0. });
            sum = sum.map(|v| {
                if v.is_finite() {
                    // Restore useful instrument output after the conservative
                    // voice/filter and effect input gains. Keeping makeup here
                    // leaves effect drive and imported patch balances intact;
                    // the soft ceiling handles dense chords and stacked layers.
                    soft_ceiling(v * 4. * self.level)
                } else {
                    0.
                }
            });
            if self.state.mono {
                sum = [(sum[0] + sum[1]) * 0.5; 2];
            }
            peak = peak.max(sum[0].abs()).max(sum[1].abs());
            self.tail = (self.tail * decay).max(sum[0].abs()).max(sum[1].abs());
            for (c, v) in frame.iter_mut().enumerate() {
                *v = if channels == 1 {
                    (sum[0] + sum[1]) * 0.5
                } else {
                    sum[c % 2]
                };
            }
            if let Some(b) = bus.as_mut() {
                if frame_i < b.len() {
                    // Pre-fader (docs/AUDIO_PATHS.md): the Mixer strip scales `sum`, not this.
                    b[frame_i] = (raw[0] + raw[1]) * 0.5;
                }
            }
        }
        self.shared.peak.set(peak);
        self.shared
            .tail
            .store(self.tail > 0.00002 || self.state.playing, Ordering::Relaxed);
    }
}
#[cfg(test)]
mod behavior {
    use super::*;
    #[test]
    fn lfo_polarity_matches_trills_and_centered_vibrato() {
        for shape in 0..5 {
            let v: Vec<_> = (0..1000)
                .map(|i| lfo_wave(i as f32 / 1000., shape, -0.4))
                .collect();
            if (1..=3).contains(&shape) {
                assert!(v.iter().all(|&x| (0. ..=1.).contains(&x)));
                assert!((v.iter().sum::<f32>() / 1000. - 0.5).abs() < 0.002);
            } else if shape == 0 {
                assert!((v.iter().sum::<f32>() / 1000.).abs() < 0.002);
            } else {
                assert!(v.iter().all(|&x| x == -0.4));
            }
        }
    }
    #[test]
    fn layers_have_independent_oscillator_and_modulation_seeds() {
        let a = Layer::new();
        let b = Layer::with_seed(16);
        for i in 0..16 {
            assert_ne!(a.voices[i].phase, b.voices[i].phase);
            assert_ne!(a.voices[i].rng, b.voices[i].rng);
            assert_ne!(a.voices[i].lfo_phase, b.voices[i].lfo_phase);
        }
    }
    #[test]
    fn output_ceiling_preserves_quiet_signals_and_bounds_overloads() {
        for i in -300..=300 {
            let x = i as f32 / 1000.;
            assert_eq!(soft_ceiling(x), x);
        }
        let mut previous = 0.;
        for i in 0..10000 {
            let x = i as f32 / 1000.;
            let y = soft_ceiling(x);
            assert!(y >= previous && y <= 1.);
            assert_eq!(soft_ceiling(-x), -y);
            previous = y;
        }
    }
    #[test]
    fn free_lfos_continue_through_silence() {
        let state = State::default();
        let p = std::array::from_fn(|i| state.patch.data[i] as f32);
        let mut v = Voice::new(0);
        let phase = v.lfo_phase[0];
        for _ in 0..4800 {
            assert_eq!(v.sample(&p, &state, [0.; 4], 48000., 120.), 0.);
        }
        assert!((v.lfo_phase[0] - phase).abs() > 0.001);
        assert!(v.drift.iter().any(|d| d.abs() > 0.001));
        assert!(v.phase.iter().any(|d| d.abs() > 0.001));
    }
    #[test]
    fn high_free_lfo_rates_and_clock_division_bands_are_independent() {
        let state = State::default();
        let mut p = std::array::from_fn(|i| state.patch.data[i] as f32);
        let mut v = Voice::new(0);
        let m = [0.; 256];
        let advance = |v: &mut Voice, p: &[f32; 256], bpm| {
            v.lfo_phase = [0.; 4];
            v.advance_lfos(p, &m, 48000., bpm);
            v.lfo_phase[0]
        };
        p[53] = 150.;
        let fast = advance(&mut v, &p, 120.);
        assert!((fast - 500. * 8. / 48000.).abs() < 1e-5);
        assert_eq!(fast, advance(&mut v, &p, 60.));
        p[69] = 1.;
        p[53] = 72.; // 1 sequencer step (not 72/127 free rate).
        p[131] = 1.; // quarter note
        let synced = advance(&mut v, &p, 120.);
        assert!((synced - 2. * 8. / 48000.).abs() < 1e-6);
        p[53] = 80.;
        assert_eq!(synced, advance(&mut v, &p, 120.));
        p[53] = 81.;
        assert!((advance(&mut v, &p, 120.) / synced - 1.5).abs() < 1e-5);
        assert!((step_beats(12, 0) - 1. / 16.).abs() < 1e-6);
    }
    #[test]
    fn matrix_can_modulate_auxiliary_amount_and_open_an_idle_vca() {
        let state = State::default();
        let mut p = std::array::from_fn(|i| state.patch.data[i] as f32);
        let mut v = Voice::new(0);
        v.on(69, 100, 1, &p, 48000., false);
        v.env[2].v = 1.;
        p[30] = 1.;
        p[77] = 21.;
        p[85] = 151.; // DC +24 to Env3 Amount
        p[93] = 27.;
        v.control(&p, &state, [0.; 4], 48000., 120.);
        v.control(&p, &state, [0.; 4], 48000., 120.);
        assert!((v.freq[0] - 880.).abs() < 0.01);
        p[30] = 0.;
        p[85] = 254.;
        p[93] = 13.; // DC opens VCA without a gate.
        let mut idle = Voice::new(1);
        let audio: Vec<_> = (0..4096)
            .map(|_| idle.sample(&p, &state, [0.; 4], 48000., 120.))
            .collect();
        assert!(audio.iter().any(|s| s.abs() > 0.001));
        assert!(audio.iter().all(|s| s.is_finite()));
    }
    #[test]
    fn filter_absolute_cutoff_and_attack_follow_measured_anchors() {
        let state = State::default();
        let mut p = std::array::from_fn(|i| state.patch.data[i] as f32);
        let mut v = Voice::new(0);
        let hz = |g: f32| (g / (1. - g)).atan() * 48000. / PI;
        p[22] = 105.;
        p[24] = 0.;
        v.control(&p, &state, [0.; 4], 48000., 120.);
        assert!((hz(v.filter.g) - 440.).abs() < 0.01);
        p[22] = 0.;
        v.control(&p, &state, [0.; 4], 48000., 120.);
        assert!((hz(v.filter.g) - frequency(-36. + CUTOFF_SHIFT)).abs() < 1e-5);
        p[22] = 24.;
        p[24] = 64.;
        v.note = 69;
        v.control(&p, &state, [0.; 4], 48000., 120.);
        assert!((hz(v.filter.g) - 440.).abs() < 0.01);
        assert!((amp_attack(63.) - 0.605).abs() < 1e-6);
        assert!((amp_attack(127.) - 24.660).abs() < 1e-5);
        for i in 1..128 {
            assert!(amp_attack(i as f32) > amp_attack((i - 1) as f32));
        }
    }
    #[test]
    fn reference_pitch_is_exact_and_slop_is_slow_and_independent() {
        let state = State::default();
        let mut p = std::array::from_fn(|i| state.patch.data[i] as f32);
        let mut v = Voice::new(0);
        v.on(69, 100, 1, &p, 48000., false);
        for _ in 0..100 {
            v.control(&p, &state, [0.; 4], 48000., 120.);
            assert!((v.freq[0] - 440.).abs() < 0.001);
        }
        p[21] = 127.;
        v.control(&p, &state, [0.; 4], 48000., 120.);
        let mut previous = v.freq;
        let mut largest = 0.0f32;
        for _ in 0..12000 {
            v.control(&p, &state, [0.; 4], 48000., 120.);
            for o in 0..2 {
                largest = largest.max((1200. * (v.freq[o] / previous[o]).log2()).abs());
                assert!((1200. * (v.freq[o] / 440.).log2()).abs() <= 400.01);
            }
            previous = v.freq;
        }
        assert!(largest < 0.03, "control-rate pitch jump: {largest} cents");
        assert!((v.drift[0] - v.drift[1]).abs() > 0.01);
    }
    #[test]
    fn direct_lfo_and_matrix_pitch_depths_use_different_resolutions() {
        let state = State::default();
        let mut p = std::array::from_fn(|i| state.patch.data[i] as f32);
        let mut v = Voice::new(0);
        v.on(69, 100, 1, &p, 48000., false);
        p[61] = 96.;
        p[65] = 1.;
        v.lfo[0] = 1.;
        v.control(&p, &state, [0.; 4], 48000., 120.);
        assert!((v.freq[0] - 880.).abs() < 0.01);
        p[61] = 0.;
        p[65] = 0.;
        p[77] = 21.;
        p[85] = 151.;
        p[93] = 1.;
        v.control(&p, &state, [0.; 4], 48000., 120.);
        assert!((v.freq[0] - 880.).abs() < 0.01);
        p[65] = 1.;
        p[93] = 20.;
        v.mod_previous = [0.; 256];
        v.control(&p, &state, [0.; 4], 48000., 120.);
        v.lfo[0] = 1.;
        v.control(&p, &state, [0.; 4], 48000., 120.);
        assert!((v.freq[0] - 880.).abs() < 0.01);
    }
    #[test]
    fn filter_key_tracking_at_64_follows_semitones() {
        let state = State::default();
        let mut p = std::array::from_fn(|i| state.patch.data[i] as f32);
        p[22] = 60.;
        p[24] = 64.;
        let mut v = Voice::new(0);
        v.on(60, 100, 1, &p, 48000., false);
        v.control(&p, &state, [0.; 4], 48000., 120.);
        let hz = |g: f32| (g / (1. - g)).atan() * 48000. / PI;
        let low = hz(v.filter.g);
        v.note = 72;
        v.control(&p, &state, [0.; 4], 48000., 120.);
        assert!((hz(v.filter.g) / low - 2.).abs() < 0.001);
    }
    #[test]
    fn filter_audio_mod_uses_oscillator_one() {
        let state = State::default();
        for audible in [false, true] {
            let mut p = std::array::from_fn(|i| state.patch.data[i] as f32);
            p[22] = 60.;
            p[25] = 127.;
            p[4] = if audible { 1. } else { 0. };
            p[5] = 1.;
            let mut v = Voice::new(0);
            v.on(60, 100, 1, &p, 48000., false);
            let mut min = 1.0f32;
            let mut max = 0.0f32;
            for _ in 0..2000 {
                v.sample(&p, &state, [0.; 4], 48000., 120.);
                min = min.min(v.filter.g);
                max = max.max(v.filter.g);
            }
            if audible {
                assert!(max - min > 0.01);
            } else {
                assert!(max - min < 1e-6);
            }
        }
    }
    #[test]
    fn auxiliary_repeat_does_not_insert_a_release_segment() {
        let mut e = [Envelope::default(); 2];
        let c = EnvCoeffs {
            delay: 0.,
            a: 0.2,
            d: 0.5,
            s: 0.25,
            r: 0.999,
        };
        for v in &mut e {
            v.on(c);
        }
        for _ in 0..1000 {
            let a = e[0].tick(c, true);
            let b = e[1].tick(EnvCoeffs { r: 0.1, ..c }, true);
            assert!((a - b).abs() < 1e-6);
        }
        for v in &mut e {
            v.off();
        }
        assert!(e[0].tick(c, true) > e[1].tick(EnvCoeffs { r: 0.1, ..c }, true));
    }
    #[test]
    fn four_pole_filter_keeps_low_frequency_body() {
        let mut f = Filter::default();
        f.tune(200., 48000.);
        let mut y = 0.;
        for _ in 0..48000 {
            y = f.tick(0.25, 0., true);
        }
        assert!((y - 0.25).abs() < 0.003, "DC gain: {y}");
    }
    #[test]
    fn fixed_pan_is_balanced_with_eight_voices_and_key_sync_does_not_retrigger_a_chord() {
        let state = State::default();
        let mut p = std::array::from_fn(|i| state.patch.data[i] as f32);
        p[209] = 1.;
        p[29] = 127.;
        p[73] = 1.;
        let mut l = Layer::new();
        l.count = 8;
        let mut notes = [0; 128];
        notes[60] = 100;
        l.keys(&notes, &p, 48000.);
        l.voices[0].lfo_phase[0] = 0.37;
        notes[64] = 100;
        l.keys(&notes, &p, 48000.);
        assert!((l.voices[1].lfo_phase[0] - 0.37).abs() < 1e-6);
        assert!(l.voices[..8].iter().map(|v| v.pan).sum::<f32>().abs() < 1e-6);
    }
    #[test]
    fn shaped_oscillators_remove_dc_and_reduce_triangle_aliases() {
        for shape in 1..=4 {
            for width in [10., 50., 90.] {
                let mean = (0..8192)
                    .map(|i| wave(i as f32 / 8192., 1. / 128., shape, width))
                    .sum::<f32>()
                    / 8192.;
                assert!(mean.abs() < 0.005, "shape {shape} width {width}: DC {mean}");
            }
        }
        let mut naive = [0.; 2];
        let mut corrected = [0.; 2];
        for i in 0..6144 {
            let t = (i as f32 * 7000. / 48000.).fract();
            let phase = TAU * i as f32 * 13000. / 48000.;
            let raw = 1. - 4. * (t - 0.5).abs();
            let clean = wave(t, 7000. / 48000., 3, 50.);
            for (c, trig) in [phase.cos(), phase.sin()].into_iter().enumerate() {
                naive[c] += raw * trig;
                corrected[c] += clean * trig;
            }
        }
        let power = |v: [f32; 2]| v[0] * v[0] + v[1] * v[1];
        assert!(power(corrected) < power(naive) * 0.6);
    }
    #[test]
    fn wet_chorus_has_no_undelayed_dry_copy() {
        let mut fx = Effects::new();
        let mut p = [0.; 256];
        p[115] = 4.;
        p[116] = 1.;
        p[117] = 127.;
        p[118] = 80.;
        p[119] = 90.;
        assert_eq!(fx.process([1.; 2], &p, 48000., 120., 60, [0.; 3]), [0.; 2]);
    }
    #[test]
    fn reverb_has_a_diffuse_stereo_tail_and_decays() {
        let mut fx = Effects::new();
        let mut p = [0.; 256];
        p[115] = 10.;
        p[116] = 1.;
        p[117] = 127.;
        p[118] = 150.;
        p[119] = 90.;
        let mut early = 0.;
        let mut late = 0.;
        let mut lr = 0.;
        let mut ll = 0.;
        let mut rr = 0.;
        for i in 0..144000 {
            let y = fx.process(
                if i == 0 { [1.; 2] } else { [0.; 2] },
                &p,
                48000.,
                120.,
                60,
                [0.; 3],
            );
            assert!(y.iter().all(|v| v.is_finite() && v.abs() <= 1.));
            if (4800..48000).contains(&i) {
                early += y[0] * y[0] + y[1] * y[1];
                lr += y[0] * y[1];
                ll += y[0] * y[0];
                rr += y[1] * y[1];
            }
            if i > 96000 {
                late += y[0] * y[0] + y[1] * y[1];
            }
        }
        assert!(
            early > 0.01 && late < early * 0.2,
            "tail energy {early} -> {late}"
        );
        assert!((lr / (ll * rr).sqrt()).abs() < 0.95);
    }
    fn output(patch: super::super::patch::Patch, notes: &[usize], level: f32) -> Vec<f32> {
        output_secs(patch, notes, level, 1)
    }
    fn output_secs(patch: super::super::patch::Patch, notes: &[usize], level: f32, secs: usize) -> Vec<f32> {
        use super::super::AtomicF32;
        use std::sync::{atomic::AtomicBool, Mutex};
        let mut state = State::default();
        state.patch = patch;
        for &note in notes {
            state.notes[note] = 100;
        }
        let shared = Arc::new(Shared {
            state: Mutex::new(state),
            mods: (0..16).map(|_| Arc::new(AtomicF32::new(0.))).collect(),
            jacks: crate::modbus::ModuleJacks::register(&crate::modbus::ModBus::new(), "Rev2", crate::modbus::jack::ALL),
            output: Arc::new(Mutex::new(Vec::with_capacity(256))),
            level: Arc::new(AtomicF32::new(level)),
            external: Arc::new(AtomicF32::new(0.)),
            peak: AtomicF32::new(0.),
            tail: AtomicBool::new(false),
        });
        let mut processor = Processor::new(shared);
        let mut audio = vec![0.; 48_000 * secs];
        processor.process(&mut audio, 2, 48_000.);
        audio[10_000..].to_vec()
    }
    fn rms(audio: &[f32]) -> f32 {
        (audio.iter().map(|v| v * v).sum::<f32>() / audio.len() as f32).sqrt()
    }
    // ---- Spectral comparison with recordings (ignored dev tool).
    // REV2_DIR holds REVfield1.wav, REVfield2.wav ... one 16-bit clip per
    // REVfield program in bank order. For every 2 s window the notes played
    // are estimated, replayed through the same program here, and the two
    // spectra compared in third-octave bands after each is scaled to unit
    // total power, so loudness is ignored and only spectral shape counts.
    const THIRDS: usize = 24;
    fn third_centers() -> [f32; THIRDS] {
        std::array::from_fn(|i| 63. * 2f32.powf(i as f32 / 3.))
    }
    fn mags(x: &[f32], at: usize, n: usize) -> Vec<f32> {
        use rustfft::{num_complex::Complex, FftPlanner};
        let fft = FftPlanner::<f32>::new().plan_fft_forward(n);
        let mut b: Vec<Complex<f32>> = (0..n)
            .map(|k| Complex::new(x.get(at + k).copied().unwrap_or(0.) * (0.5 - 0.5 * (2. * PI * k as f32 / n as f32).cos()), 0.))
            .collect();
        fft.process(&mut b);
        b[..n / 2].iter().map(|c| c.norm()).collect()
    }
    fn estimate_notes(x: &[f32], at: usize, sr: f32) -> Vec<usize> {
        let n = 16_384;
        let mut m = mags(x, at, n);
        let bin = |hz: f32| (hz * n as f32 / sr).round() as usize;
        let strength = |m: &[f32], note: usize| {
            let f = 440. * ((note as f32 - 69.) / 12.).exp2();
            (bin(f * 0.971)..=bin(f * 1.03)).map(|i| m[i.min(m.len() - 1)]).fold(0f32, f32::max)
        };
        let mut notes: Vec<usize> = Vec::new();
        let mut first = 0f32;
        for _ in 0..4 {
            let (best, v) = (33..84).map(|nt| (nt, strength(&m, nt))).fold((0, 0f32), |a, b| if b.1 > a.1 { b } else { a });
            if first == 0. { first = v; }
            if v < first * 0.35 || v <= 0. { break; }
            if !notes.contains(&best) { notes.push(best); }
            let f = 440. * ((best as f32 - 69.) / 12.).exp2();
            for h in 1..=12 {
                let c = bin(f * h as f32);
                for i in c.saturating_sub(3)..=(c + 3).min(m.len() - 1) { m[i] *= 0.05; }
            }
        }
        notes
    }
    /// Third-octave band powers (dB re total) averaged over the frames of `x`.
    fn thirds_db(x: &[f32], sr: f32) -> [f32; THIRDS] {
        let n = 16_384;
        let c = third_centers();
        let mut acc = [0f64; THIRDS];
        let mut total = 0f64;
        let mut at = 0;
        while at + n <= x.len() {
            let m = mags(x, at, n);
            for (i, v) in m.iter().enumerate().skip(1) {
                let hz = i as f32 * sr / n as f32;
                let p = (*v as f64) * (*v as f64);
                total += p;
                for (b, cb) in c.iter().enumerate() {
                    if hz >= cb / 1.122 && hz < cb * 1.122 { acc[b] += p; }
                }
            }
            at += n / 2;
        }
        std::array::from_fn(|b| (10. * ((acc[b] / total.max(1e-30)).max(1e-12)).log10()) as f32)
    }
    fn median(mut v: Vec<f32>) -> f32 {
        v.sort_by(|a, b| a.total_cmp(b));
        v.get(v.len() / 2).copied().unwrap_or(0.)
    }
    #[test]
    #[ignore]
    fn reference_spectral_match() {
        let Ok(dir) = std::env::var("REV2_DIR") else { return };
        let syx = std::env::var("REV2_SYX").unwrap_or_else(|_| "patches/prophet-rev2/REVField-User-Bank-1.syx".into());
        let b = std::fs::read(syx).unwrap();
        let progs = super::super::patch::import(&b).unwrap();
        let step: usize = std::env::var("REV2_STEP").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        // REV2_MAP: lines of "<clip number> <program index in the .syx>"; the
        // default pairs clip k with program k-1.
        let pairs: Vec<(usize, usize)> = match std::env::var("REV2_MAP") {
            Ok(f) => std::fs::read_to_string(f)
                .unwrap()
                .lines()
                .filter_map(|l| {
                    let mut it = l.split_whitespace().map(|v| v.parse::<usize>());
                    Some((it.next()?.ok()?, it.next()?.ok()?))
                })
                .collect(),
            Err(_) => (1..=progs.len()).step_by(step).map(|k| (k, k - 1)).collect(),
        };
        let centers = third_centers();
        eprintln!("SPEC bands (Hz): {}", centers.iter().map(|c| format!("{c:.0}")).collect::<Vec<_>>().join(" "));
        let mut all: Vec<[f32; THIRDS]> = Vec::new();
        for (k, pi) in pairs {
            let Ok(mut r) = hound::WavReader::open(format!("{dir}/REVfield{k}.wav")) else { continue };
            let sr = r.spec().sample_rate as f32;
            let ch = r.spec().channels as usize;
            let raw: Vec<f32> = r.samples::<i16>().map(|v| v.unwrap() as f32 / 32768.).collect();
            let x: Vec<f32> = raw.chunks(ch).map(|c| c.iter().sum::<f32>() / ch as f32).collect();
            let win = (sr * 2.) as usize;
            let mut deltas: Vec<[f32; THIRDS]> = Vec::new();
            let mut levels: Vec<f32> = Vec::new();
            let mut cen = (Vec::new(), Vec::new());
            for w in 0..x.len() / win {
                let seg = &x[w * win..(w + 1) * win];
                if (seg.iter().map(|v| v * v).sum::<f32>() / win as f32).sqrt() < 0.005 { continue; }
                let notes = estimate_notes(&x, w * win + win / 4, sr);
                if notes.is_empty() { continue; }
                let mut patch = progs[pi];
                if std::env::var("REV2_DRY").is_ok() {
                    // The recording has no effects: switch the layer FX off.
                    patch.data[116] = 0;
                    patch.data[1024 + 116] = 0;
                }
                let out = output_secs(patch, &notes, 1., 6);
                let mono: Vec<f32> = out.chunks(2).map(|c| (c[0] + c[1]) * 0.5).collect();
                let tail = &mono[mono.len().saturating_sub(48_000 * 2)..];
                if (tail.iter().map(|v| v * v).sum::<f32>() / tail.len() as f32).sqrt() < 0.002 { continue; }
                let (a, bnd) = (thirds_db(seg, sr), thirds_db(tail, 48_000.));
                deltas.push(std::array::from_fn(|i| bnd[i] - a[i]));
                let r_ref = (seg.iter().map(|v| v * v).sum::<f32>() / seg.len() as f32).sqrt();
                let r_syn = (tail.iter().map(|v| v * v).sum::<f32>() / tail.len() as f32).sqrt();
                levels.push(20. * (r_syn / r_ref.max(1e-9)).max(1e-6).log10());
                let cen_of = |t: &[f32]| -> f32 {
                    let p = |v: &[f32; THIRDS]| { let w: Vec<f32> = v.iter().map(|d| 10f32.powf(d / 10.)).collect(); w.iter().zip(&centers).map(|(a, c)| a * c).sum::<f32>() / w.iter().sum::<f32>() };
                    p(&thirds_db(t, if std::ptr::eq(t, tail) { 48_000. } else { sr }))
                };
                cen.0.push(cen_of(seg));
                cen.1.push(cen_of(tail));
            }
            if deltas.is_empty() { eprintln!("SPEC {k:2} {:<14} no usable windows", progs[pi].name(0)); continue; }
            let med: [f32; THIRDS] = std::array::from_fn(|i| median(deltas.iter().map(|d| d[i]).collect()));
            eprintln!(
                "SPEC {k:2} {:<14} windows {:2} level synth-ref {:+.1} dB centroid ref {:5.0} synth {:5.0} Hz | synth-ref dB per band: {}",
                progs[pi].name(0), deltas.len(), median(levels.clone()), median(cen.0), median(cen.1),
                med.iter().map(|d| format!("{d:+.0}")).collect::<Vec<_>>().join(" ")
            );
            all.push(med);
        }
        let overall: Vec<String> = (0..THIRDS).map(|i| format!("{:+.0}", median(all.iter().map(|d| d[i]).collect()))).collect();
        eprintln!("SPEC median over clips: {}", overall.join(" "));
        let err = (all.iter().map(|d| d.iter().map(|v| v * v).sum::<f32>() / THIRDS as f32).sum::<f32>() / all.len().max(1) as f32).sqrt();
        eprintln!("SPEC rms band error over clips: {err:.2} dB");
    }
    #[test]
    fn velocity_adds_to_the_amp_envelope_amount_so_amount_zero_programs_sound() {
        use super::super::patch::Patch;
        // Sequential's factory "Livid Saws" and 64 other programs set the amp
        // envelope amount near 0 and velocity sensitivity to 127.
        let mut patch = Patch::default();
        patch.data[33] = 0;
        patch.data[36] = 127;
        assert!(rms(&output(patch, &[60], 1.)) > 0.02, "velocity opens the VCA");
        patch.data[36] = 0;
        assert!(rms(&output(patch, &[60], 1.)) < 1e-5, "with no velocity sensitivity amount 0 is silent");
    }
    #[test]
    fn init_note_has_useful_output_and_preserves_volume_controls() {
        use super::super::patch::Patch;
        let patch = Patch::default();
        let loud = output(patch, &[60], 1.);
        assert!(rms(&loud) > 0.10 && rms(&loud) < 0.20);
        let mut quiet = patch;
        quiet.data[28] /= 2;
        let quiet = output(quiet, &[60], 1.);
        assert!(rms(&quiet) < rms(&loud) * 0.60);
        assert!(rms(&output(patch, &[60], 0.5)) < rms(&loud) * 0.60);
        assert_eq!(rms(&output(patch, &[60], 0.)), 0.);
    }
    #[test]
    fn dense_and_stacked_chords_remain_finite_without_hard_clipping() {
        use super::super::patch::Patch;
        let notes: Vec<_> = (48..64).collect();
        for mode in [0, 1] {
            let mut patch = Patch::default();
            patch.data[231] = mode;
            let audio = output(patch, &notes, 1.);
            assert!(audio.iter().all(|v| v.is_finite() && v.abs() < 1.));
            assert!(rms(&audio) > 0.25);
            // Ordinary dense chords should not live on the soft ceiling.
            let hot = audio.iter().filter(|v| v.abs() > 0.95).count();
            assert!(hot as f32 / (audio.len() as f32) < 0.02);
        }
    }
    #[test]
    fn poly_ties_keep_only_their_track_and_do_not_release_between_steps() {
        let mut state = State::default();
        state.playing = true;
        state.patch.data[131] = 6;
        for (i, v) in [
            (256, 60),
            (257, 128),
            (258, 0),
            (320, 227),
            (321, 227),
            (322, 0),
            (384, 64),
            (385, 67),
            (448, 227),
            (449, 227),
        ] {
            state.patch.data[i] = v;
        }
        let p = std::array::from_fn(|i| state.patch.data[i] as f32);
        let mut l = Layer::new();
        let held = [0; 128];
        let notes = l.schedule(&held, &p, &state, 48000., 120.);
        l.keys(&notes, &p, 48000.);
        let age = l
            .voices
            .iter()
            .find(|v| v.note == 60 && v.held)
            .unwrap()
            .age;
        for _ in 0..6100 {
            let notes = l.schedule(&held, &p, &state, 48000., 120.);
            if notes != l.prior {
                l.keys(&notes, &p, 48000.);
            }
        }
        assert_eq!(
            l.voices
                .iter()
                .find(|v| v.note == 60 && v.held)
                .unwrap()
                .age,
            age
        );
        assert!(l.prior[67] > 0);
        assert_eq!(l.prior[64], 0);
    }
    #[test]
    fn native_poly_velocity_rest_and_reset_have_the_hardware_encoding() {
        let mut state = State::default();
        state.playing = true;
        // Independent editor wire encoding: 127 reset, 128 rest, 129 velocity 1,
        // 255 velocity 127. Reset terminates the sequence regardless of its note.
        for (offset, value) in [
            (256, 60),
            (257, 62),
            (258, 64),
            (259, 67),
            (320, 129),
            (321, 128),
            (322, 255),
            (323, 127),
        ] {
            state.patch.data[offset] = value;
        }
        let p = std::array::from_fn(|i| state.patch.data[i] as f32);
        let mut l = Layer::new();
        let held = [0; 128];
        assert_eq!(l.schedule(&held, &p, &state, 48000., 120.)[60], 1);
        l.elapsed = 1.;
        assert!(l
            .schedule(&held, &p, &state, 48000., 120.)
            .iter()
            .all(|v| *v == 0));
        l.elapsed = 1.;
        assert_eq!(l.schedule(&held, &p, &state, 48000., 120.)[64], 127);
        l.elapsed = 1.;
        let notes = l.schedule(&held, &p, &state, 48000., 120.);
        assert_eq!(notes[60], 1);
        assert_eq!(notes[67], 0);
    }
    #[test]
    fn all_numeric_mod_destinations_reach_a_real_parameter() {
        for dest in 1..=52 {
            let mut m = [0.; 256];
            route(&mut m, dest, 0.5);
            assert!(m.iter().any(|v| *v != 0.), "{dest}");
        }
    }
    #[test]
    fn gated_slew_smooths_track_one_and_half_step_closes_the_gate() {
        let mut state = State::default();
        state.patch.data[139] = 0;
        state.patch.data[131] = 6;
        state.patch.data[111] = 10;
        state.patch.data[112] = 53;
        state.patch.data[140] = 125;
        state.patch.data[156] = 125;
        let p = std::array::from_fn(|i| state.patch.data[i] as f32);
        let mut l = Layer::new();
        let mut held = [0; 128];
        held[60] = 100;
        let n = l.schedule(&held, &p, &state, 48000., 120.);
        l.keys(&n, &p, 48000.);
        assert!(l.seq[0] > 0. && l.seq[0] < 0.01);
        for _ in 0..4000 {
            l.schedule(&held, &p, &state, 48000., 120.);
        }
        assert!(l.gate_off);
        assert_eq!(l.voices[0].env[1].stage, 4);
        assert!(l.seq[0] < 1.);
    }
    #[test]
    fn sixteen_voice_limit_and_unison_note_priority_work() {
        let mut p = [0.; 256];
        p[123] = 1.;
        p[124] = 15.;
        p[122] = 0.;
        let mut l = Layer::new();
        let mut held = [0; 128];
        held[60] = 100;
        held[72] = 100;
        l.keys(&held, &p, 48000.);
        assert!(l.voices.iter().all(|v| v.held && v.note == 60));
        p[122] = 1.;
        l.keys(&held, &p, 48000.);
        assert!(l.voices.iter().all(|v| v.held && v.note == 72));
    }
}
