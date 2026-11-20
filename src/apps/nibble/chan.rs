//! One channel of the chip: a generator (pulse, triangle, wave or noise), the macro lines that steer it, the hardware-style
//! envelope and length counter, the arpeggio list of the chord trick, portamento, slide, vibrato and tremolo.
//!
//! Time here is the FRAME TICK (60 a second by default, `Clock`): macros, the arpeggio, the envelope, the length counter and
//! the vibrato all move once per tick, the way a console driver ran them, so their steps are heard. The sample loop only
//! reads the numbers a tick left (`vol`, `duty`, `pitch`) and turns them into samples.

use super::chip::*;
use super::drums::noise_hit;
use super::macros::*;
use super::model::*;
use super::shared::default_of;

/// Settings the channel reads, as plain numbers (made once per block by the engine).
#[derive(Clone, Copy)]
pub struct Cfg {
    pub voicing: i32,
    pub keys: i32,
    pub glide_s: f32,
    pub split: Option<u8>,
    pub chord: usize,
    pub arp_frames: u32,
    pub arp_order: i32,
    pub clock: f32,
    pub register: bool,
    pub dutysw: usize,
    pub decay: u32,
    pub length: usize,
    pub vib_depth: f32,
    pub vib_hz: f32,
    pub vib_delay: u32,
    pub trem: f32,
    pub slide: f32,
    pub noise_short: bool,
    pub noise_pitch: usize,
    pub clean: bool,
    pub console: bool,
    pub bits: u32,
    pub rate_hz: f32,
    pub colour: usize,
    pub pan: i32,
    pub vel: i32,
    pub press: i32,
    pub bend_range: f32,
    pub echo: f32,
    pub space: f32,
}

impl Cfg {
    pub fn read(sh: &super::shared::Shared) -> Cfg {
        let g = |i: usize| sh.t.get(i);
        let cv_space = sh.cv[0].get();
        let cv_crush = sh.cv[1].get();
        let bits_i = (g(P_BITS) as f32 + if cv_crush.is_finite() { cv_crush.clamp(-1.0, 1.0) * 4.0 } else { 0.0 }).round().clamp(0.0, 8.0) as usize;
        let space = g(P_SPACE) as f32 / 10.0 + if cv_space.is_finite() { cv_space.clamp(-1.0, 1.0) } else { 0.0 };
        Cfg {
            voicing: g(P_VOICING),
            keys: g(P_KEYS),
            glide_s: GLIDES_MS[g(P_GLIDE).clamp(0, 9) as usize] * 0.001,
            split: split_note(g(P_SPLIT)),
            chord: g(P_CHORD).clamp(0, 9) as usize,
            arp_frames: g(P_ARPSPD).clamp(1, 8) as u32,
            arp_order: g(P_ARPORD),
            clock: CLOCKS[g(P_CLOCK).clamp(0, 3) as usize].1,
            register: g(P_TUNING) == 1,
            dutysw: g(P_DUTYSW).clamp(0, 3) as usize,
            decay: g(P_DECAY).clamp(0, 15) as u32,
            length: g(P_LENGTH).clamp(0, 15) as usize,
            vib_depth: g(P_VIB) as f32 / 10.0 * 0.55,
            vib_hz: 2.0 + g(P_VIBRATE) as f32 * 0.8,
            vib_delay: g(P_VIBDLY) as u32 * 3,
            trem: g(P_TREM) as f32 / 10.0 * 6.0,
            slide: g(P_SLIDE) as f32,
            noise_short: g(P_NOISEMODE) == 1,
            noise_pitch: g(P_NOISEPITCH).clamp(0, 16) as usize,
            clean: g(P_ALIAS) == 0,
            console: g(P_MIX) == 1,
            bits: BITS[bits_i],
            rate_hz: RATES[g(P_RATE).clamp(0, 7) as usize],
            colour: g(P_COLOUR).clamp(0, 3) as usize,
            pan: g(P_PAN),
            vel: g(P_VEL),
            press: g(P_PRESS),
            bend_range: g(P_BEND).clamp(1, 12) as f32,
            echo: g(P_ECHO) as f32 / 10.0,
            space: space.clamp(0.0, 1.0),
        }
    }
}

/// What a tick needs besides the channel: the settings, the macro lines of both instruments, the performance controls.
pub struct Tick<'a> {
    pub cfg: &'a Cfg,
    pub macs: &'a [[Macro; MACROS]; INSTRS],
    pub pressure: f32,
    pub modw: f32,
    /// A random number for the RANDOM arpeggio order.
    pub rnd: u32,
}

/// The loudness of each generator at the same 4-bit volume (a triangle has half the swing of a pulse).
pub const KIND_TRIM: [f32; 4] = [1.0, 1.4, 1.0, 0.8];

/// A hit on the noise channel: timer index, short mode, frames it lasts, volume.
#[derive(Clone, Copy)]
pub struct Hit {
    pub timer: u8,
    pub short: bool,
    pub frames: u8,
    pub vol: u8,
}

#[derive(Clone, Copy)]
pub struct Chan {
    pub role: Role,
    pub kind: Kind,
    pub on: bool,
    pub gate: bool,
    /// The key that holds the channel (a POLY note), 255 for none.
    pub key: u8,
    pub vel: f32,
    pub age: u32,
    pub strike: u32,
    pub frames: u32,
    rel_frames: u32,
    pub runs: [MacroRun; MACROS],
    pub notes: [u8; 8],
    pub n: u8,
    pub pos: u8,
    arp_ctr: u32,
    arp_dir: i8,
    cur: f32,
    vib_ph: f32,
    trem_ph: f32,
    duty_ph: u32,
    env_level: u32,
    env_t: f32,
    len_left: i32,
    pub vol: u8,
    pub duty: u8,
    /// Pitch in semitones as the last tick left it (bend and the V/Oct jack are added by the sample loop).
    pub pitch: f32,
    pub pan: f32,
    pan_s: f32,
    ping: bool,
    pub hit: Option<Hit>,
    pulse: Pulse,
    tri_ph: f32,
    wave_ph: f32,
    pub noise: Noise,
    noise_mean: f32,
    pub amp: f32,
    amp_t: f32,
    pub inc: f32,
    pub rate: f32,
    pub freq: f32,
    pub trim: f32,
}

impl Chan {
    pub fn new(role: Role, kind: Kind) -> Chan {
        Chan {
            role,
            kind,
            on: false,
            gate: false,
            key: 255,
            vel: 1.0,
            age: 0,
            strike: 0,
            frames: 0,
            rel_frames: 0,
            runs: [MacroRun::default(); MACROS],
            notes: [60; 8],
            n: 1,
            pos: 0,
            arp_ctr: 0,
            arp_dir: 1,
            cur: 60.0,
            vib_ph: 0.0,
            trem_ph: 0.0,
            duty_ph: 0,
            env_level: 15,
            env_t: 0.0,
            len_left: -1,
            vol: 0,
            duty: 2,
            pitch: 60.0,
            pan: 0.0,
            pan_s: 0.0,
            ping: false,
            hit: None,
            pulse: Pulse::default(),
            tri_ph: 0.0,
            wave_ph: 0.0,
            noise: Noise::default(),
            noise_mean: 0.5,
            amp: 0.0,
            amp_t: 0.0,
            inc: 0.0,
            rate: 0.0,
            freq: 0.0,
            trim: 1.0,
        }
    }

    pub fn instr(&self) -> usize {
        if self.role == Role::Bass {
            1
        } else {
            0
        }
    }

    /// Lets everything go at once and silences the channel (STOP, a voicing change).
    pub fn kill(&mut self) {
        self.on = false;
        self.gate = false;
        self.key = 255;
        self.amp = 0.0;
        self.amp_t = 0.0;
        self.vol = 0;
        self.hit = None;
    }

    /// Starts a note. `notes` is the arpeggio list (one note for a plain note). `start_pos` picks where in the list it begins.
    pub fn start(&mut self, notes: &[u8], key: u8, vel: u8, stamp: u32, start_pos: usize, tk: &Tick) {
        let cfg = tk.cfg;
        let was_sounding = self.on && (self.gate || self.amp > 0.02);
        self.on = true;
        self.gate = true;
        self.key = key;
        self.hit = None;
        let n = notes.len().clamp(1, 8);
        for i in 0..n {
            self.notes[i] = notes.get(i).copied().unwrap_or(60);
        }
        self.n = n as u8;
        self.pos = (start_pos % n) as u8;
        self.arp_ctr = 0;
        self.arp_dir = 1;
        self.vel = vel as f32 / 127.0;
        self.age = stamp;
        self.strike = self.strike.wrapping_add(1);
        self.frames = 0;
        self.rel_frames = 0;
        self.runs = [MacroRun::default(); MACROS];
        self.env_level = 15;
        self.env_t = 0.0;
        self.len_left = if cfg.length > 0 { ((LENGTHS[cfg.length] as f32 / 120.0) * cfg.clock).round() as i32 } else { -1 };
        self.vib_ph = 0.0;
        self.trem_ph = 0.0;
        self.duty_ph = 0;
        self.ping = !self.ping;
        let target = self.notes[self.pos as usize] as f32;
        if !(cfg.glide_s > 0.0 && was_sounding) {
            self.cur = target;
        }
        if !was_sounding {
            self.pulse.phase = 0.0;
            self.tri_ph = 0.0;
            self.wave_ph = 0.0;
            self.amp = 0.0;
            self.noise.reset(cfg.noise_short);
            self.noise_mean = lfsr_mean(cfg.noise_short);
        }
        self.eval(tk);
    }

    /// Starts a hit on this (noise) channel: a hat or a crash with its own timer and a straight volume fall.
    pub fn start_hit(&mut self, kind: super::drums::DrumKind, vel: u8, stamp: u32, tk: &Tick) {
        let Some((timer, short, frames, vol)) = noise_hit(kind) else { return };
        let was = self.on && self.amp > 0.02;
        self.on = true;
        self.gate = true;
        self.key = 255;
        self.hit = Some(Hit { timer, short, frames, vol });
        self.n = 1;
        self.pos = 0;
        self.vel = vel as f32 / 127.0;
        self.age = stamp;
        self.strike = self.strike.wrapping_add(1);
        self.frames = 0;
        self.rel_frames = 0;
        self.runs = [MacroRun::default(); MACROS];
        self.env_level = 15;
        self.len_left = -1;
        self.ping = !self.ping;
        if !was {
            self.amp = 0.0;
        }
        self.noise.reset(short);
        self.noise_mean = lfsr_mean(short);
        self.eval(tk);
    }

    /// Replaces the arpeggio list of a channel that is already sounding (a held chord changed) without restarting it.
    pub fn retarget(&mut self, notes: &[u8], vel: u8) {
        let n = notes.len().clamp(1, 8);
        for i in 0..n {
            self.notes[i] = notes.get(i).copied().unwrap_or(60);
        }
        self.n = n as u8;
        if self.pos as usize >= n {
            self.pos = 0;
        }
        self.vel = vel as f32 / 127.0;
    }

    pub fn release(&mut self) {
        if self.gate {
            self.gate = false;
            self.key = 255;
            self.rel_frames = 0;
        }
    }

    /// One frame tick: move every counter on, then work out the numbers the sample loop reads.
    pub fn tick(&mut self, tk: &Tick) {
        if !self.on {
            return;
        }
        let cfg = tk.cfg;
        let dt = 1.0 / cfg.clock;
        let ins = &tk.macs[self.instr()];
        self.frames += 1;
        if !self.gate {
            self.rel_frames += 1;
        }
        for k in 0..MACROS {
            self.runs[k].step(&ins[k], self.gate);
        }
        // the arpeggio list (the fast-arpeggio trick: one channel plays a chord a note at a time)
        if self.n > 1 {
            self.arp_ctr += 1;
            if self.arp_ctr >= cfg.arp_frames {
                self.arp_ctr = 0;
                let n = self.n as i32;
                let p = self.pos as i32;
                let next = match cfg.arp_order {
                    1 => (p - 1).rem_euclid(n),
                    2 => {
                        if self.arp_dir > 0 && p >= n - 1 {
                            self.arp_dir = -1;
                        } else if self.arp_dir < 0 && p <= 0 {
                            self.arp_dir = 1;
                        }
                        (p + self.arp_dir as i32).clamp(0, n - 1)
                    }
                    3 => (tk.rnd >> 8) as i32 % n,
                    _ => (p + 1) % n,
                };
                self.pos = next as u8;
                self.ping = !self.ping;
            }
        }
        // the hardware-style envelope: the volume falls one step every (decay + 1) quarter-frames
        if cfg.decay > 0 {
            self.env_t += dt;
            let every = (cfg.decay + 1) as f32 / 240.0;
            while self.env_t >= every && self.env_level > 0 {
                self.env_t -= every;
                self.env_level -= 1;
            }
        }
        if self.len_left > 0 {
            self.len_left -= 1;
        }
        self.vib_ph = (self.vib_ph + cfg.vib_hz * dt).fract();
        self.trem_ph = (self.trem_ph + 5.5 * dt).fract();
        // portamento: only a held single note glides (an arpeggio would smear)
        let target = self.notes[self.pos as usize] as f32;
        if cfg.glide_s > 0.0 && self.n == 1 {
            let k = 1.0 - (-dt / cfg.glide_s).exp();
            self.cur += (target - self.cur) * k;
        } else {
            self.cur = target;
        }
        self.eval(tk);
    }

    /// The numbers a tick leaves: volume, duty and pitch.
    fn eval(&mut self, tk: &Tick) {
        let cfg = tk.cfg;
        let ins = &tk.macs[self.instr()];
        // ---- volume: 4 bits, so sixteen steps and nothing between
        let mv = self.runs[M_VOL].value(&ins[M_VOL], 15).clamp(0, 15) as f32;
        let mut v = mv;
        if let Some(h) = self.hit {
            v = h.vol as f32 * (1.0 - self.frames as f32 / h.frames.max(1) as f32).max(0.0);
        }
        if let Some(h) = self.hit {
            if self.frames >= h.frames as u32 {
                self.gate = false;
            }
        }
        if cfg.decay > 0 {
            v *= self.env_level as f32 / 15.0;
        }
        let vel = match cfg.vel {
            0 => 1.0,
            1 => 0.55 + 0.45 * self.vel,
            _ => 0.12 + 0.88 * self.vel,
        };
        let mut scale = vel;
        let pressure = if tk.pressure.is_finite() { tk.pressure.clamp(0.0, 1.0) } else { 0.0 };
        if cfg.press == 1 && pressure > 0.0 {
            scale *= 0.4 + 0.6 * pressure;
        }
        v *= scale;
        if cfg.trem > 0.0 {
            v -= cfg.trem * (0.5 - 0.5 * (self.trem_ph * std::f32::consts::TAU).cos());
        }
        if !self.gate && self.hit.is_none() {
            let vm = &ins[M_VOL];
            let fade = if vm.rel_at != NONE {
                // the line carries its own release; only a line that never reaches silence is faded after it ought to have ended
                let need = vm.len.saturating_sub(vm.rel_at) as u32 + 3;
                if self.rel_frames > need {
                    (1.0 - (self.rel_frames - need) as f32 / 3.0).max(0.0)
                } else {
                    1.0
                }
            } else {
                (1.0 - self.rel_frames as f32 / 3.0).max(0.0)
            };
            v *= fade;
        }
        let mut vi = v.round().clamp(0.0, 15.0) as u8;
        if vi == 0 && mv > 0.0 && scale > 0.08 && v > 0.2 && self.hit.is_none() {
            vi = 1;
        }
        if self.len_left == 0 {
            vi = 0;
        }
        self.vol = vi;
        // ---- duty
        let mut duty = if cfg.dutysw > 0 {
            let step = DUTYSWEEP_FRAMES[cfg.dutysw];
            let i = (self.frames / step.max(1)) % 6;
            [0u8, 1, 2, 3, 2, 1][i as usize]
        } else {
            self.runs[M_DUTY].value(&ins[M_DUTY], default_of(M_DUTY)).clamp(0, 3) as u8
        };
        if cfg.press == 3 && pressure > 0.0 {
            duty = (duty + (pressure * 2.4) as u8) % 4;
        }
        self.duty = duty;
        // ---- pitch
        let mut semis = self.cur;
        semis += self.runs[M_ARP].value(&ins[M_ARP], 0) as f32;
        semis += self.runs[M_PIT].value(&ins[M_PIT], 0) as f32 / 16.0;
        if cfg.slide != 0.0 {
            let len = (0.12 * cfg.clock).max(2.0);
            semis += cfg.slide * (1.0 - self.frames as f32 / len).max(0.0);
        }
        let mut depth = cfg.vib_depth;
        if cfg.press == 2 {
            depth += pressure * 0.5;
        }
        depth += tk.modw.clamp(0.0, 1.0) * 0.5;
        if depth > 0.0 && self.frames >= cfg.vib_delay {
            let fade = ((self.frames - cfg.vib_delay) as f32 / 6.0).min(1.0);
            semis += depth * fade * (self.vib_ph * std::f32::consts::TAU).sin();
        }
        self.pitch = if semis.is_finite() { semis.clamp(0.0, 135.0) } else { 60.0 };
        // ---- pan
        let slot_pan = match cfg.pan {
            0 => 0.0,
            1 => 0.0,
            _ => {
                if self.ping {
                    0.6
                } else {
                    -0.6
                }
            }
        };
        self.pan = slot_pan;
        self.amp_t = vi as f32 / 15.0 * self.trim * KIND_TRIM[kind_idx(self.kind)];
        if vi == 0 && !self.gate && self.amp < 1e-4 {
            self.on = false;
        }
    }

    /// The per-sample work between control updates: nothing needs the screen's numbers.
    #[inline]
    pub fn render(&mut self, clean: bool, amp_k: f32, lv: &[f32; 32], wave_mean: f32) -> f32 {
        self.amp += (self.amp_t - self.amp) * amp_k;
        if self.amp < 1e-5 && self.amp_t == 0.0 {
            self.amp = 0.0;
            if !self.gate {
                self.on = false;
            }
            return 0.0;
        }
        let s = match self.kind {
            Kind::Pulse => self.pulse.next(self.inc, DUTIES[self.duty as usize & 3], clean),
            Kind::Tri => {
                let y = stairs(&TRI_LV, 0.5, self.tri_ph, self.inc, clean);
                self.tri_ph += self.inc;
                if self.tri_ph >= 1.0 {
                    self.tri_ph -= 1.0;
                }
                y
            }
            Kind::Wave => {
                let y = stairs(lv, wave_mean, self.wave_ph, self.inc, clean);
                self.wave_ph += self.inc;
                if self.wave_ph >= 1.0 {
                    self.wave_ph -= 1.0;
                }
                y
            }
            Kind::Noise => self.noise.next(self.rate, clean) - self.noise_mean,
        };
        s * self.amp
    }

    /// Gains for the left and right side, from the (smoothed) pan; their sum is always 1.
    #[inline]
    pub fn pan_gains(&mut self) -> (f32, f32) {
        self.pan_s += (self.pan - self.pan_s) * 0.004;
        let p = (self.pan_s.clamp(-1.0, 1.0) + 1.0) * 0.5;
        (1.0 - p, p)
    }

    pub fn set_noise_mode(&mut self, short: bool) {
        if self.noise.short != short && self.hit.is_none() {
            self.noise.short = short;
            self.noise.lfsr = 1;
            self.noise_mean = lfsr_mean(short);
        }
    }
}

pub fn kind_idx(k: Kind) -> usize {
    match k {
        Kind::Pulse => 0,
        Kind::Tri => 1,
        Kind::Wave => 2,
        Kind::Noise => 3,
    }
}

/// The triangle's levels as 0..1 (made once).
pub static TRI_LV: [f32; 32] = {
    let mut a = [0.0f32; 32];
    let mut i = 0;
    while i < 32 {
        a[i] = TRI_LEVELS[i] as f32 / 15.0;
        i += 1;
    }
    a
};
