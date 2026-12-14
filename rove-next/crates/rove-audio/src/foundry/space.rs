//! Foundry's shared resonator and room, ported from the legacy engine.rs.
use super::kit::LANES;
use rove_dsp::Ramp;
use std::f32::consts::PI;

pub const FIRST_SEND: u32 = 200;
pub const ROOM: u32 = 216;
pub const DECAY: u32 = 217;
pub const TONE: u32 = 218;
pub const RETURN: u32 = 219;
pub const PITCH: u32 = 220;
pub const FEEDBACK: u32 = 221;
const LINE: usize = 8192;
const COMB: usize = 4096;
const LINES: [f32; 4] = [1637.0, 1847.0, 2063.0, 2251.0];
const COMBS: [f32; 4] = [1.0, 1.5, 2.0, 3.0];

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub room: f32,
    pub decay: f32,
    pub tone: f32,
    pub return_level: f32,
    pub pitch: f32,
    pub feedback: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            room: 0.5,
            decay: 0.4,
            tone: 0.5,
            return_level: 0.3,
            pitch: 0.5,
            feedback: 0.3,
        }
    }
}

impl Settings {
    fn valid(self) -> bool {
        [
            self.room,
            self.decay,
            self.tone,
            self.return_level,
            self.pitch,
            self.feedback,
        ]
        .iter()
        .all(|v| (0.0..=1.0).contains(v))
    }
}

fn fz(x: f32) -> f32 {
    (x + 1e-18) - 1e-18
}

fn memory(n: usize) -> Box<[f32]> {
    vec![0.0; n].into_boxed_slice()
}

struct Diff {
    buffer: Box<[f32]>,
    cursor: usize,
    length: usize,
}

impl Diff {
    fn new(length: usize) -> Self {
        Self {
            buffer: memory(1024),
            cursor: 0,
            length,
        }
    }

    fn tick(&mut self, x: f32) -> f32 {
        let n = self.buffer.len();
        let d = self.buffer[(self.cursor + n - self.length) % n];
        let y = -0.6 * x + d;
        self.buffer[self.cursor] = fz(x + 0.6 * y);
        self.cursor = (self.cursor + 1) % n;
        y
    }
}

struct Coefficients {
    ld: [usize; 4],
    lg: [Ramp; 4],
    lpc: Ramp,
    ret: Ramp,
    cd: [f32; 4],
    cfb: Ramp,
    clpc: f32,
}

impl Coefficients {
    fn new(s: Settings, rate: u32) -> Self {
        let sr = rate as f32;
        let scale = sr / 48000.0 * (0.5 + s.room);
        let ld = LINES.map(|n| ((n * scale) as usize).clamp(16, LINE - 2));
        let root = 110.0 * 2_f32.powf((s.pitch - 0.5) * 4.0);
        Self {
            ld,
            lg: ld.map(|n| Ramp::new(Self::loop_gain(n, s.decay, sr))),
            lpc: Ramp::new(Self::tone(s.tone, sr)),
            ret: Ramp::new(s.return_level * 0.6),
            cd: COMBS.map(|ratio| (sr / (root * ratio)).clamp(2.0, (COMB - 6) as f32)),
            cfb: Ramp::new(0.6 + 0.39 * s.feedback),
            clpc: 1.0 - (-2.0 * PI * 6000.0 / sr).exp(),
        }
    }

    fn loop_gain(delay: usize, decay: f32, rate: f32) -> f32 {
        let t60 = 0.3 * 2_f32.powf(decay * 5.0);
        10_f32.powf(-3.0 * delay as f32 / (t60 * rate))
    }

    fn tone(value: f32, rate: f32) -> f32 {
        let cut = 1200.0 * 2_f32.powf(value * 3.7);
        1.0 - (-2.0 * PI * cut / rate).exp()
    }

    fn set_live(&mut self, id: u32, value: f32, rate: u32) -> bool {
        let frames = rate / 200;
        let sr = rate as f32;
        match id {
            DECAY => {
                for (gain, delay) in self.lg.iter_mut().zip(self.ld) {
                    if !gain.set(Self::loop_gain(delay, value, sr), frames) {
                        return false;
                    }
                }
                true
            }
            TONE => self.lpc.set(Self::tone(value, sr), frames),
            RETURN => self.ret.set(value * 0.6, frames),
            FEEDBACK => self.cfb.set(0.6 + 0.39 * value, frames),
            _ => false,
        }
    }
}

/// All delay memory is allocated during preparation. Independent mono
/// inputs drive the room and the tuned comb bank, producing stereo returns.
pub struct Space {
    k: Coefficients,
    rate: u32,
    line: [Box<[f32]>; 4],
    lw: usize,
    lp: [f32; 4],
    diff: [Diff; 2],
    comb: [Box<[f32]>; 4],
    cw: usize,
    clp: [f32; 4],
}

impl Space {
    pub fn new(settings: Settings, rate: u32) -> Option<Self> {
        if !settings.valid() || !(8000..=192000).contains(&rate) {
            return None;
        }
        Some(Self {
            k: Coefficients::new(settings, rate),
            rate,
            line: std::array::from_fn(|_| memory(LINE)),
            lw: 0,
            lp: [0.0; 4],
            diff: [Diff::new(142), Diff::new(379)],
            comb: std::array::from_fn(|_| memory(COMB)),
            cw: 0,
            clp: [0.0; 4],
        })
    }

    /// Change non-delay-length coefficients without clearing the delay state.
    /// The caller retains the base settings for future preparation.
    pub fn set_live(&mut self, id: u32, value: f32) -> bool {
        if !(0.0..=1.0).contains(&value) {
            return false;
        }
        self.k.set_live(id, value, self.rate)
    }

    pub fn tick(&mut self, room: f32, resonator: f32) -> (f32, f32) {
        let room = rove_dsp::finite_sample(room).clamp(-8.0, 8.0);
        let resonator = rove_dsp::finite_sample(resonator).clamp(-8.0, 8.0);
        let k = &mut self.k;
        let cfb = k.cfb.tick();
        let lpc = k.lpc.tick();
        let ret = k.ret.tick();
        let mut res = [0.0; 4];
        for (i, out) in res.iter_mut().enumerate() {
            let d = k.cd[i];
            let di = d as usize;
            let f = d - di as f32;
            let a = self.comb[i][(self.cw + COMB - di) % COMB];
            let b = self.comb[i][(self.cw + COMB - di - 1) % COMB];
            let y = a + (b - a) * f;
            self.clp[i] = fz(self.clp[i] + (y - self.clp[i]) * k.clpc);
            self.comb[i][self.cw] = fz(resonator * (1.0 - cfb) * 2.0 + cfb * self.clp[i]);
            *out = y;
        }
        self.cw = (self.cw + 1) % COMB;
        let rl = res[0] + res[2];
        let rr = res[1] + res[3];
        let x0 = self.diff[0].tick(room + 0.3 * (rl + rr));
        let x = self.diff[1].tick(x0);
        let mut o = [0.0; 4];
        for (i, out) in o.iter_mut().enumerate() {
            *out = self.line[i][(self.lw + LINE - k.ld[i]) % LINE];
            self.lp[i] = fz(self.lp[i] + (*out - self.lp[i]) * lpc);
        }
        let sum = self.lp.iter().sum::<f32>() * 0.5;
        for (i, line) in self.line.iter_mut().enumerate() {
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            line[self.lw] = fz(x * sign * 0.5 + k.lg[i].tick() * (self.lp[i] - sum));
        }
        self.lw = (self.lw + 1) % LINE;
        (
            (o[0] + o[2]) * ret + rl * 0.5,
            (o[1] + o[3]) * ret + rr * 0.5,
        )
    }
}

pub(super) struct Sends {
    settings: Settings,
    targets: [[f32; 2]; LANES],
    ramps: [[Ramp; 2]; LANES],
    space: Space,
}

impl Sends {
    pub(super) fn new(settings: Settings, targets: [[f32; 2]; LANES]) -> Option<Self> {
        if !targets.iter().flatten().all(|v| (0.0..=1.0).contains(v)) {
            return None;
        }
        Some(Self {
            settings,
            targets,
            ramps: targets.map(|s| s.map(Ramp::new)),
            space: Space::new(settings, 48000)?,
        })
    }

    pub(super) fn prepare(&mut self, rate: u32) -> bool {
        let Some(space) = Space::new(self.settings, rate) else {
            return false;
        };
        self.space = space;
        self.ramps = self.targets.map(|s| s.map(Ramp::new));
        true
    }

    pub(super) fn set(&mut self, id: u32, value: f32, rate: u32) -> bool {
        if matches!(id, DECAY | TONE | RETURN | FEEDBACK) {
            if !self.space.set_live(id, value) {
                return false;
            }
            match id {
                DECAY => self.settings.decay = value,
                TONE => self.settings.tone = value,
                RETURN => self.settings.return_level = value,
                FEEDBACK => self.settings.feedback = value,
                _ => return false,
            }
            return true;
        }
        let Some(index) = id.checked_sub(FIRST_SEND) else {
            return false;
        };
        if index >= (LANES * 2) as u32 || !(0.0..=1.0).contains(&value) {
            return false;
        }
        let (lane, bus) = (index as usize / 2, index as usize % 2);
        self.targets[lane][bus] = value;
        self.ramps[lane][bus].set(value, rate / 200)
    }

    pub(super) fn tick(&mut self, mono: [f32; LANES]) -> (f32, f32) {
        let (mut room, mut resonator) = (0.0, 0.0);
        for (value, [a, b]) in mono.into_iter().zip(&mut self.ramps) {
            room += value * a.tick();
            resonator += value * b.tick();
        }
        self.space.tick(room * 0.5, resonator * 0.5)
    }
}
