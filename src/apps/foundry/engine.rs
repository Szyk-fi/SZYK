//! Foundry's audio thread: the step clock, the lanes' strikes, the texture clouds, the voices, the space.
//!
//! Each block it reads the `Model` back from the atomics, polls the pads, the note bus and the modulation inputs,
//! then runs sample by sample: the clock's steps (sample-exact, `StepFollower`), a small queue per lane for strikes
//! that come late (nudge, humanise, ratchets, rolls), texture strikes drawn as a Poisson process, four voices per
//! lane, a resonator bank and a reverb, a DC blocker and a soft clip. Nothing here allocates, locks or waits:
//! the bus buffers are only `try_lock`ed, as in every other app.

use super::gen::{lane_len, lane_step, Cond, M_TEXTURE};
use super::model::*;
use super::sources::*;
use crate::clock::{StepFollower, Transport};
use crate::note_bus::{NoteInboxRef, NoteOut, NoteView};
use crate::modbus::ModBus;
use crate::util::AtomicF32;
use std::f32::consts::PI;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};

/// Voices per lane.
pub const VPL: usize = 4;
const QN: usize = 16;
const CHUNK: usize = 256;
/// The note a lane's strikes send (and the notes 36..43 that play the lanes): the General MIDI kick upwards.
pub const NOTE0: u8 = 36;

/// What the processor is connected to besides the shared state (all optional: the tests run it bare).
#[derive(Default)]
pub struct Wiring {
    pub mix_level: Option<Arc<AtomicF32>>,
    pub ext_mix_level: Option<Arc<AtomicF32>>,
    pub bus: Option<Arc<Mutex<Vec<f32>>>>,
    pub inbox: Option<Arc<NoteInboxRef>>,
    pub hits_out: Option<NoteOut>,
    /// Modulation inputs added to DENSITY, CHAOS, TENSION.
    pub cv: [Option<Arc<AtomicF32>>; 3],
    /// "Foundry: Lane N Trig": a rise through 0.5 strikes lane N (at the height it reached), as a pad does.
    pub trig_in: [Option<Arc<AtomicF32>>; NL],
    /// "Foundry: V/Oct": transposes every strike (1.0 = 60 semitones, the bus's 1 V/oct scaling).
    pub voct: Option<Arc<AtomicF32>>,
    /// The modulation outputs: a gate per lane and the last strike's velocity.
    pub outs: Option<Outs>,
}

/// Where the engine writes its modulation outputs on the bus.
pub struct Outs {
    pub modbus: Arc<ModBus>,
    /// "Foundry: Lane N Gate", high for GATE_S after each strike of lane N.
    pub gate: [usize; NL],
    /// "Foundry: Velocity", the last strike's velocity (0..1), held.
    pub vel: usize,
}

/// How long a lane's gate output stays high after a strike (long enough to cross any one block).
const GATE_S: f32 = 0.012;

#[derive(Clone, Copy, Default)]
struct Ev {
    at: f32,
    vel: f32,
    on: bool,
}

/// A Schroeder allpass on a fixed buffer.
struct Diff {
    buf: Box<[f32]>,
    w: usize,
    len: usize,
}

impl Diff {
    fn run(&mut self, x: f32, g: f32) -> f32 {
        let n = self.buf.len();
        let d = self.buf[(self.w + n - self.len) % n];
        let y = -g * x + d;
        self.buf[self.w] = fz(x + g * y);
        self.w = (self.w + 1) % n;
        y
    }
}

/// The shared space: a resonator bank (four tuned combs) and a four-line feedback delay network.
struct Space {
    line: [Box<[f32]>; 4],
    lw: usize,
    lp: [f32; 4],
    diff: [Diff; 2],
    comb: [Box<[f32]>; 4],
    cw: usize,
    clp: [f32; 4],
}

/// The FDN's lines at 48 kHz and ROOM 0.5 (mutually prime, 34 to 47 ms).
const LINES: [f32; 4] = [1637.0, 1847.0, 2063.0, 2251.0];
/// The resonator's comb ratios over its root: root, fifth, octave, twelfth.
const COMBS: [f32; 4] = [1.0, 1.5, 2.0, 3.0];

impl Space {
    fn new() -> Space {
        let b = |n: usize| vec![0.0f32; n].into_boxed_slice();
        Space { line: std::array::from_fn(|_| b(8192)), lw: 0, lp: [0.0; 4], diff: [Diff { buf: b(1024), w: 0, len: 142 }, Diff { buf: b(1024), w: 0, len: 379 }], comb: std::array::from_fn(|_| b(4096)), cw: 0, clp: [0.0; 4] }
    }

    /// One sample: reverb input, resonator input, the model, the sample rate. Returns (left, right).
    #[inline]
    fn run(&mut self, rin: f32, cin: f32, k: &SpaceK) -> (f32, f32) {
        // resonator: x + fb * lowpass(delay), input scaled by (1 - fb) so its peaks stay near unity
        let mut res = [0.0f32; 4];
        let cn = 4096;
        for i in 0..4 {
            let d = k.cd[i];
            let di = d.floor();
            let f = d - di;
            let a = self.comb[i][(self.cw + cn - di as usize) % cn];
            let bb = self.comb[i][(self.cw + cn - di as usize - 1) % cn];
            let y = a + (bb - a) * f;
            self.clp[i] = fz(self.clp[i] + (y - self.clp[i]) * k.clpc);
            self.comb[i][self.cw] = fz(cin * (1.0 - k.cfb) * 2.0 + k.cfb * self.clp[i]);
            res[i] = y;
        }
        self.cw = (self.cw + 1) % cn;
        let rl = res[0] + res[2];
        let rr = res[1] + res[3];
        // reverb: two diffusers, then the network (Householder feedback I - 2/N 11^T, a lowpass and a gain per line)
        let x0 = self.diff[0].run(rin + 0.3 * (rl + rr), 0.6);
        let x = self.diff[1].run(x0, 0.6);
        let n = 8192;
        let mut o = [0.0f32; 4];
        for i in 0..4 {
            let d = k.ld[i];
            o[i] = self.line[i][(self.lw + n - d) % n];
            self.lp[i] = fz(self.lp[i] + (o[i] - self.lp[i]) * k.lpc);
        }
        let s = (self.lp[0] + self.lp[1] + self.lp[2] + self.lp[3]) * 0.5;
        for i in 0..4 {
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            self.line[i][self.lw] = fz(x * sign * 0.5 + k.lg[i] * (self.lp[i] - s));
        }
        self.lw = (self.lw + 1) % n;
        let wl = (o[0] + o[2]) * k.ret;
        let wr = (o[1] + o[3]) * k.ret;
        (wl + rl * 0.5, wr + rr * 0.5)
    }
}

/// The space's coefficients for a block.
struct SpaceK {
    ld: [usize; 4],
    lg: [f32; 4],
    lpc: f32,
    ret: f32,
    cd: [f32; 4],
    cfb: f32,
    clpc: f32,
}

impl SpaceK {
    fn of(m: &Model, sr: f32) -> SpaceK {
        let sc = sr / 48_000.0 * (0.5 + m.room);
        let t60 = decay_secs(m.decay);
        let ld: [usize; 4] = std::array::from_fn(|i| ((LINES[i] * sc) as usize).clamp(16, 8190));
        let lg = std::array::from_fn(|i| 10f32.powf(-3.0 * ld[i] as f32 / (t60 * sr)));
        let cut = 1200.0 * 2f32.powf(m.tone * 3.7);
        let lpc = 1.0 - (-2.0 * PI * cut / sr).exp();
        let root = 110.0 * 2f32.powf(m.reso_pitch / 12.0);
        let cd = std::array::from_fn(|i| (sr / (root * COMBS[i])).clamp(2.0, 4090.0));
        SpaceK { ld, lg, lpc, ret: m.space * 0.6, cd, cfb: 0.6 + 0.39 * m.reso_fb, clpc: 1.0 - (-2.0 * PI * 6000.0 / sr).exp() }
    }
}

pub struct Engine {
    pub sh: Arc<Shared>,
    clock: Arc<Transport>,
    w: Wiring,
    voices: Vec<Voice>,
    rng: Rng,
    q: [[Ev; QN]; NL],
    follower: StepFollower,
    was_follow: bool,
    step: u64,
    since: f32,
    seen_trig: [u32; NL],
    roll: [f32; NL],
    space: Space,
    dc: [[f32; 2]; 2],
    peak: [f32; NL],
    flash: [u32; NL],
    view: NoteView,
    seen_strikes: [u8; 128],
    hit_count: u64,
    mono: [f32; CHUNK],
    trig_hi: [bool; NL],
    gate_left: [u32; NL],
    gate_hit: [bool; NL],
    last_vel: f32,
    transpose: f32,
}

/// What a block needs of each lane, worked out once.
#[derive(Clone, Copy, Default)]
struct LaneK {
    gain: f32,
    send: f32,
    reso: f32,
    audible: bool,
    tex_p: f32,
}

impl Engine {
    pub fn new(sh: Arc<Shared>, clock: Arc<Transport>, w: Wiring) -> Engine {
        Engine {
            sh,
            clock,
            w,
            voices: (0..NL * VPL).map(|_| Voice::new()).collect(),
            rng: Rng::new(0xF0_0D),
            q: [[Ev::default(); QN]; NL],
            follower: StepFollower::default(),
            was_follow: false,
            step: 0,
            since: 0.0,
            seen_trig: [0; NL],
            roll: [0.0; NL],
            space: Space::new(),
            dc: [[0.0; 2]; 2],
            peak: [0.0; NL],
            flash: [0; NL],
            view: NoteView::default(),
            seen_strikes: [0; 128],
            hit_count: 0,
            mono: [0.0; CHUNK],
            trig_hi: [false; NL],
            gate_left: [0; NL],
            gate_hit: [false; NL],
            last_vel: 0.0,
            transpose: 0.0,
        }
    }

    fn push(&mut self, l: usize, at: f32, vel: f32) {
        if let Some(e) = self.q[l].iter_mut().find(|e| !e.on) {
            *e = Ev { at, vel, on: true };
        }
    }

    /// Strikes lane `l` now: its source with its sound, the conductor's pull, `semis` more pitch, `pan` more place.
    fn fire(&mut self, m: &Model, c: &Cond, l: usize, vel: f32, semis: f32, pan: f32, sr: f32) {
        let ln = &m.lanes[l];
        let src = ln.src as usize % NSRC;
        self.hit_count = self.hit_count.wrapping_add(1);
        let seed = (gen_seed(m.seed, l, self.hit_count) as u32) | 1;
        let h = Hit {
            src,
            freq: BASE_HZ[src] * 2f32.powf((ln.pitch + semis + self.transpose) / 12.0),
            vel,
            // tension brightens and shortens, chaos roughens (docs/FOUNDRY.md)
            material: (ln.mat + (c.tension - 0.3) * 0.25).clamp(0.0, 1.0),
            size: ln.size,
            damp: (ln.damp + (c.tension - 0.3).max(0.0) * 0.3).clamp(0.0, 1.0),
            grit: (ln.grit + c.chaos * 0.3).clamp(0.0, 1.0),
            seed,
        };
        let base = l * VPL;
        let mut pick = base;
        let mut best = f32::MAX;
        for i in base..base + VPL {
            let lv = self.voices[i].level();
            if !self.voices[i].active() {
                pick = i;
                break;
            }
            if lv < best {
                best = lv;
                pick = i;
            }
        }
        let v = &mut self.voices[pick];
        v.trigger(&h, sr);
        let p = ((ln.pan + pan).clamp(-1.0, 1.0) + 1.0) * 0.25 * PI;
        v.gl = p.cos();
        v.gr = p.sin();
        self.flash[l] = self.flash[l].wrapping_add(1);
        self.gate_left[l] = (GATE_S * sr) as u32;
        self.gate_hit[l] = true;
        self.last_vel = vel;
        if let Some(o) = self.w.hits_out.as_mut() {
            o.trigger(NOTE0 + l as u8, (vel * 127.0).clamp(1.0, 127.0) as u8, (0.03 * sr) as u32);
        }
    }

    fn on_step(&mut self, m: &Model, c: &Cond, step_len: f32, k: &[LaneK; NL]) {
        let g = self.step;
        for l in 0..NL {
            let ln = &m.lanes[l];
            self.sh.pos[l].store(g, Relaxed);
            if ln.mode == M_TEXTURE || !k[l].audible {
                continue;
            }
            let h = lane_step(&ln.a, &ln.b, m.morph, c, ln.mode, m.seed, l, g, ln.rec, ln.rec_acc);
            if !h.hit {
                continue;
            }
            let n = h.ratchet.max(1);
            for r in 0..n {
                let at = h.delay * step_len + r as f32 * step_len / n as f32;
                self.push(l, at, h.vel * (1.0 - 0.15 * r as f32));
            }
        }
    }

    pub fn process(&mut self, buffer: &mut [f32], channels: usize, sr: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 {
            return;
        }
        let sr = if sr.is_finite() && sr > 1000.0 { sr } else { 48_000.0 };
        let m = self.sh.read();
        let cvs: [f32; 3] = std::array::from_fn(|i| self.w.cv[i].as_ref().map_or(0.0, |a| a.get()));
        let c = Cond { density: (m.density + cvs[0]).clamp(0.0, 1.0), chaos: (m.chaos + cvs[1]).clamp(0.0, 1.0), tension: (m.tension + cvs[2]).clamp(0.0, 1.0) };
        for (a, x) in self.sh.cond.iter().zip([c.density, c.chaos, c.tension]) {
            Shared::set(a, x);
        }
        let follow = self.clock.follows();
        if follow != self.was_follow {
            self.was_follow = follow;
            self.follower = StepFollower::default();
        }
        let snap = self.clock.snap();
        let step_len = sr * 60.0 / snap.bpm.max(1.0) / 4.0;
        let swing = m.swing * 0.4;
        if !snap.running {
            for l in 0..NL {
                self.sh.pos[l].store(u64::MAX, Relaxed);
            }
        }
        let any_solo = m.lanes.iter().any(|l| l.solo);
        let mut k = [LaneK::default(); NL];
        for (l, ln) in m.lanes.iter().enumerate() {
            let audible = !ln.mute && (!any_solo || ln.solo);
            k[l] = LaneK {
                gain: ln.level * ln.level * 1.1,
                send: ln.send,
                reso: ln.reso,
                audible,
                tex_p: if ln.mode == M_TEXTURE && audible && snap.running { tex_rate(ln.rate) / sr } else { 0.0 },
            };
        }
        self.transpose = self.w.voct.as_ref().map_or(0.0, |a| (a.get() * 60.0).clamp(-60.0, 60.0));
        // trigger inputs: a rise through 0.5 strikes the lane, a fall through 0.25 re-arms it (the bus's gate rule)
        for l in 0..NL {
            let v = self.w.trig_in[l].as_ref().map_or(0.0, |a| a.get());
            if !self.trig_hi[l] && v > 0.5 {
                self.trig_hi[l] = true;
                self.fire(&m, &c, l, v.clamp(0.5, 1.0), 0.0, 0.0, sr);
            } else if self.trig_hi[l] && v < 0.25 {
                self.trig_hi[l] = false;
            }
        }
        // the pads: a strike now, a held pad rolls (faster the harder it is pressed)
        for l in 0..NL {
            let t = self.sh.trig[l].load(Relaxed);
            if t != self.seen_trig[l] {
                self.seen_trig[l] = t;
                let v = self.sh.f(&self.sh.trig_vel[l]).clamp(0.05, 1.0);
                self.fire(&m, &c, l, v, 0.0, 0.0, sr);
                self.roll[l] = step_len;
            }
            let press = self.sh.f(&self.sh.press[l]);
            if self.sh.held[l].load(Relaxed) && press > 0.25 {
                let div = 1u32 << (1 + ((press - 0.25) / 0.75 * 3.0).min(2.99) as u32);
                let every = step_len * 4.0 / div as f32;
                while self.roll[l] < frames as f32 {
                    let at = self.roll[l].max(0.0);
                    self.push(l, at, 0.35 + 0.5 * press);
                    self.roll[l] += every;
                }
                self.roll[l] -= frames as f32;
            }
        }
        // the note bus: 36..43 play the lanes, 48 and up the chosen lane chromatically from 60
        if let Some(inbox) = self.w.inbox.clone() {
            inbox.poll(&mut self.view);
            let sel = (self.sh.sel.load(Relaxed) as usize).min(NL - 1);
            for n in 0..128 {
                if self.view.strikes[n] != self.seen_strikes[n] {
                    self.seen_strikes[n] = self.view.strikes[n];
                    let vel = self.view.keys[n].max(1) as f32 / 127.0;
                    if (NOTE0 as usize..NOTE0 as usize + NL).contains(&n) {
                        self.fire(&m, &c, n - NOTE0 as usize, vel, 0.0, 0.0, sr);
                    } else if n >= 48 {
                        self.fire(&m, &c, sel, vel, n as f32 - 60.0, 0.0, sr);
                    }
                }
            }
        }
        let sk = SpaceK::of(&m, sr);
        let master = m.master * self.w.mix_level.as_ref().map_or(1.0, |a| a.get() + self.w.ext_mix_level.as_ref().map_or(0.0, |b| b.get())).clamp(0.0, 2.0);
        let dc_r = (-2.0 * PI * 12.0 / sr).exp();
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(CHUNK);
            for i in 0..n {
                let g = done + i;
                if snap.running {
                    let beat = snap.beat_at(g, sr);
                    if let Some(st) = self.follower.poll(&snap, beat, 4, swing) {
                        self.step = st;
                        self.since = 0.0;
                        self.on_step(&m, &c, step_len, &k);
                    }
                }
                self.since += 1.0;
                // strikes that were waiting
                for l in 0..NL {
                    for e in 0..QN {
                        if self.q[l][e].on {
                            self.q[l][e].at -= 1.0;
                            if self.q[l][e].at < 0.0 {
                                self.q[l][e].on = false;
                                let v = self.q[l][e].vel;
                                self.fire(&m, &c, l, v, 0.0, 0.0, sr);
                            }
                        }
                    }
                    if k[l].tex_p > 0.0 {
                        let ln = &m.lanes[l];
                        // the cloud swells and thins once round the lane's own length
                        let len = lane_len(&ln.a, &ln.b, m.morph) as f64;
                        let ph = ((snap.beat_at(g, sr) * 4.0 / len).fract()) as f32;
                        let env = 1.0 - ln.swell * 0.5 * (1.0 + (2.0 * PI * ph).cos());
                        if self.rng.uni() < k[l].tex_p * env {
                            let u = self.rng.uni();
                            let semis = ln.scatter * 12.0 * self.rng.bi();
                            let pan = ln.scatter * self.rng.bi();
                            self.fire(&m, &c, l, 0.3 + 0.45 * u, semis, pan, sr);
                        }
                    }
                }
                let (mut l_out, mut r_out, mut rin, mut cin) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                for l in 0..NL {
                    let kk = k[l];
                    let mut lm = 0.0f32;
                    let (mut ll, mut rr) = (0.0, 0.0);
                    for v in &mut self.voices[l * VPL..(l + 1) * VPL] {
                        if v.active() {
                            let y = v.tick();
                            ll += y * v.gl;
                            rr += y * v.gr;
                            lm += y;
                        }
                    }
                    // a lane muted mid-ring keeps its tail out of the mix but still decays
                    let gain = if kk.audible { kk.gain } else { 0.0 };
                    l_out += ll * gain;
                    r_out += rr * gain;
                    rin += lm * gain * kk.send;
                    cin += lm * gain * kk.reso;
                    self.peak[l] = self.peak[l].max(lm.abs() * gain);
                }
                let (wl, wr) = self.space.run(rin * 0.5, cin * 0.5, &sk);
                let mut o = [l_out + wl, r_out + wr];
                for (c2, x) in o.iter_mut().enumerate() {
                    // DC blocker, then a soft clip that can never reach 1
                    let y = *x - self.dc[c2][0] + dc_r * self.dc[c2][1];
                    self.dc[c2][0] = *x;
                    self.dc[c2][1] = fz(y);
                    *x = (y * 0.7).tanh() * 0.98;
                }
                self.mono[i] = 0.5 * (o[0] + o[1]);
                let at = g * ch;
                if ch == 1 {
                    buffer[at] += self.mono[i] * master;
                } else {
                    buffer[at] += o[0] * master;
                    buffer[at + 1] += o[1] * master;
                }
            }
            if let Some(bus) = self.w.bus.as_ref() {
                if let Ok(mut b) = bus.try_lock() {
                    if done == 0 {
                        b.clear();
                    }
                    if b.len() + n <= b.capacity() {
                        b.extend_from_slice(&self.mono[..n]);
                    }
                }
            }
            done += n;
        }
        if let Some(o) = self.w.hits_out.as_mut() {
            o.advance(frames as u32);
        }
        // a gate that rose in this block reads high at its end even if it was shorter than the block
        for l in 0..NL {
            let high = self.gate_hit[l] || self.gate_left[l] > 0;
            self.gate_left[l] = self.gate_left[l].saturating_sub(frames as u32);
            self.gate_hit[l] = false;
            if let Some(o) = self.w.outs.as_ref() {
                o.modbus.set_source(o.gate[l], if high { 1.0 } else { 0.0 });
            }
        }
        if let Some(o) = self.w.outs.as_ref() {
            o.modbus.set_source(o.vel, self.last_vel);
        }
        // publish
        let mut pk = 0.0f32;
        for l in 0..NL {
            let old = self.sh.f(&self.sh.meter[l]);
            Shared::set(&self.sh.meter[l], if self.peak[l] > old { self.peak[l] } else { old * 0.85 });
            pk = pk.max(self.peak[l]);
            self.peak[l] = 0.0;
            self.sh.flash[l].store(self.flash[l], Relaxed);
        }
        let old = self.sh.f(&self.sh.peak);
        Shared::set(&self.sh.peak, if pk > old { pk } else { old * 0.9 });
        Shared::set(&self.sh.phase, (self.since / step_len).clamp(0.0, 1.0));
        self.clock.end_block(frames, sr);
    }

    /// How many voices are sounding (tests and the screen).
    pub fn sounding(&self) -> usize {
        self.voices.iter().filter(|v| v.active()).count()
    }
}

fn gen_seed(seed: u32, lane: usize, n: u64) -> u64 {
    super::gen::hash((seed as u64) << 32 ^ (lane as u64) << 24 ^ n)
}

impl crate::audio::AudioProcessor for Engine {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        Engine::process(self, buffer, channels, sample_rate);
    }
}
