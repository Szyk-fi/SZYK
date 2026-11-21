//! The audio engine: key edges become notes, notes start channels, a frame tick (60 a second by default) moves every
//! channel's macros, and the sample loop turns the channels into a mono-safe stereo mix and runs the output chain
//! (bit and sample-rate reduction, speaker colour, echo, space, soft clip). Nothing here allocates after `new`.

use super::chan::*;
use super::chip::*;
use super::drums::*;
use super::macros::*;
use super::model::*;
use super::shared::*;
use crate::apps::vantage::dsp::{Echo, Reverb};
use std::sync::atomic::Ordering::Relaxed;

pub const MAXB: usize = 256;
const NDRUM: usize = 6;
/// What both sides share: left and right gains sum to this, whatever the pan.
const PAN_G: f32 = 1.4;
const NOISE_ONLY: u8 = 255;

pub struct Engine {
    sr: f32,
    pub ch: [Chan; MAX_CH],
    pub nch: usize,
    pub drums: [Drum; NDRUM],
    held: [u8; 128],
    stamp: u32,
    rr: usize,
    until_tick: f32,
    rnd: u32,
    macs: [[Macro; MACROS]; INSTRS],
    lv: [f32; 32],
    wmean: f32,
    rev: u32,
    voicing: i32,
    panic_seen: u32,
    amp_k: f32,
    crush_ph: f32,
    crush_h: [f32; 2],
    hp: [f32; 2],
    lp1: [f32; 2],
    lp2: [f32; 2],
    dc: [f32; 2],
    echo: Echo,
    reverb: Reverb,
    ring: [f32; MONO_N],
    ring_n: usize,
    scope_ct: usize,
    level: f32,
    peak: f32,
    pub ticks: u64,
    kinds: [Kind; 3],
    trim: f32,
}

#[inline]
fn soft(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

#[inline]
fn quant(x: f32, q: f32) -> f32 {
    (x.clamp(-1.0, 1.0) * q).round() / q
}

/// High-pass and low-pass corner of each speaker colour (0 = none).
const COLOUR_HZ: [(f32, f32); 4] = [(0.0, 0.0), (330.0, 5200.0), (70.0, 4000.0), (750.0, 3100.0)];

impl Engine {
    pub fn new(sr: f32) -> Box<Engine> {
        let sr = sr.clamp(8_000.0, 192_000.0);
        let mut e = Box::new(Engine {
            sr,
            ch: std::array::from_fn(|_| Chan::new(Role::Lead, Kind::Pulse)),
            nch: 0,
            drums: [Drum::default(); NDRUM],
            held: [0; 128],
            stamp: 1,
            rr: 0,
            until_tick: 0.0,
            rnd: 0x2545_f491,
            macs: [[Macro::EMPTY; MACROS]; INSTRS],
            lv: [0.5; 32],
            wmean: 0.5,
            rev: u32::MAX,
            voicing: -1,
            panic_seen: 0,
            amp_k: 1.0 - (-1.0 / (sr * 0.0015)).exp(),
            crush_ph: 0.0,
            crush_h: [0.0; 2],
            hp: [0.0; 2],
            lp1: [0.0; 2],
            lp2: [0.0; 2],
            dc: [0.0; 2],
            echo: Echo::new(),
            reverb: Reverb::new(sr),
            ring: [0.0; MONO_N],
            ring_n: 0,
            scope_ct: 0,
            level: 0.0,
            peak: 0.0,
            ticks: 0,
            kinds: [Kind::Pulse, Kind::Pulse, Kind::Tri],
            trim: 1.0,
        });
        e.reverb.set_rate(sr);
        e
    }

    pub fn sample_rate(&self) -> f32 {
        self.sr
    }

    /// Follows the device's rate (no allocation: the buffers were made for the largest rate).
    pub fn set_rate(&mut self, sr: f32) {
        if (sr - self.sr).abs() < 1.0 || !(8000.0..=200_000.0).contains(&sr) {
            return;
        }
        self.sr = sr;
        self.amp_k = 1.0 - (-1.0 / (sr * 0.0015)).exp();
        self.reverb.set_rate(sr);
        self.echo.clear();
    }

    /// True while any channel or drum still makes sound.
    pub fn sounding(&self) -> bool {
        self.ch[..self.nch].iter().any(|c| c.on) || self.drums.iter().any(|d| d.active)
    }

    /// Lets every note go and silences everything at once (the panic).
    pub fn silence(&mut self) {
        for c in self.ch.iter_mut() {
            c.kill();
        }
        for d in self.drums.iter_mut() {
            d.stop();
        }
        self.echo.clear();
        self.reverb.clear();
        self.crush_h = [0.0; 2];
        self.hp = [0.0; 2];
        self.lp1 = [0.0; 2];
        self.lp2 = [0.0; 2];
    }

    fn kind_of(&self, role: Role, lead_ix: usize) -> Kind {
        match role {
            Role::Lead => self.kinds[lead_ix % 2],
            Role::Bass => self.kinds[2],
            Role::Perc => Kind::Noise,
        }
    }

    fn apply_roles(&mut self, voicing: i32, keep: bool) {
        let rs = roles(voicing);
        self.nch = rs.len().min(MAX_CH);
        let n = self.nch as f32;
        let chg = 0.30 * (3.0 / n.max(3.0)).sqrt();
        let mut lead_ix = 0;
        for (i, &role) in rs.iter().enumerate().take(MAX_CH) {
            let kind = self.kind_of(role, lead_ix);
            if role == Role::Lead {
                lead_ix += 1;
            }
            if keep && self.ch[i].role == role {
                self.ch[i].kind = kind;
            } else {
                self.ch[i] = Chan::new(role, kind);
            }
            self.ch[i].trim = self.trim * chg;
        }
        for i in self.nch..MAX_CH {
            self.ch[i].kill();
        }
    }

    fn sync(&mut self, sh: &Shared, cfg: &Cfg) {
        let p = sh.panic.load(Relaxed);
        if p != self.panic_seen {
            self.panic_seen = p;
            self.silence();
            for n in 0..128 {
                self.held[n] = sh.keys[n].load(Relaxed);
            }
        }
        let rev = sh.edit.rev.load(Relaxed);
        let mut changed = false;
        if rev != self.rev {
            self.rev = rev;
            for i in 0..INSTRS {
                for k in 0..MACROS {
                    self.macs[i][k] = sh.edit.macro_of(i, k);
                }
            }
            self.lv = levels(&sh.edit.wave_table());
            self.wmean = mean_of(&self.lv);
            for i in 0..3 {
                self.kinds[i] = kind_from(sh.edit.kinds[i].load(Relaxed));
            }
            let t = sh.edit.trim.get();
            self.trim = if t.is_finite() { t.clamp(0.1, 4.0) } else { 1.0 };
            changed = true;
        }
        if cfg.voicing != self.voicing {
            self.voicing = cfg.voicing;
            self.apply_roles(cfg.voicing, false);
            for d in self.drums.iter_mut() {
                d.stop();
            }
            self.held = [0; 128];
        } else if changed {
            let v = self.voicing;
            self.apply_roles(v, true);
        }
        for c in self.ch[..self.nch].iter_mut() {
            if c.kind == Kind::Noise {
                c.set_noise_mode(cfg.noise_short);
            }
        }
    }

    fn next_rnd(&mut self) -> u32 {
        let mut x = self.rnd;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rnd = x;
        x
    }

    fn chord_list(cfg: &Cfg, note: u8, out: &mut [u8; 8]) -> usize {
        let (_, offs, count) = CHORDS[cfg.chord.min(CHORDS.len() - 1)];
        let count = (count as usize).clamp(1, 4);
        for i in 0..count {
            out[i] = (note as i32 + offs[i] as i32).clamp(0, 127) as u8;
        }
        count
    }

    fn free(c: &Chan) -> bool {
        !c.on || (!c.gate && c.amp < 0.02)
    }

    fn alloc(&mut self, note: u8, pref: Role) -> usize {
        let n = self.nch;
        if let Some(i) = (0..n).find(|&i| self.ch[i].role != Role::Perc && self.ch[i].gate && self.ch[i].key == note) {
            return i;
        }
        let pick = |s: &Engine, role: Option<Role>| -> Option<usize> {
            (0..n).find(|&i| s.ch[i].role != Role::Perc && role.map_or(true, |r| s.ch[i].role == r) && Engine::free(&s.ch[i]))
        };
        if let Some(i) = pick(self, Some(pref)).or_else(|| pick(self, None)) {
            return i;
        }
        let oldest = |s: &Engine, role: Option<Role>| -> Option<usize> {
            (0..n)
                .filter(|&i| s.ch[i].role != Role::Perc && role.map_or(true, |r| s.ch[i].role == r))
                .min_by_key(|&i| (s.ch[i].gate as u8, s.ch[i].age))
        };
        oldest(self, Some(pref)).or_else(|| oldest(self, None)).unwrap_or(0)
    }

    fn note_on(&mut self, sh: &Shared, cfg: &Cfg, n: u8, vel: u8) {
        self.stamp = self.stamp.wrapping_add(1);
        let stamp = self.stamp;
        let macs = self.macs;
        let rnd = self.next_rnd();
        let tk = Tick { cfg, macs: &macs, pressure: sh.pressure.get(), modw: sh.modw.get(), rnd };
        match cfg.keys {
            2 => {
                let kind = kind_for_note(n);
                let idx = (n as i32 - 36).rem_euclid(16) as u8;
                sh.out.drum_last.store(idx, Relaxed);
                sh.out.drum_hits.fetch_add(1, Relaxed);
                let mut done = false;
                if noise_hit(kind).is_some() {
                    let nch = self.nch;
                    let start = self.rr;
                    for k in 0..nch {
                        let i = (start + k) % nch;
                        if self.ch[i].role == Role::Perc && Engine::free(&self.ch[i]) {
                            self.ch[i].start_hit(kind, vel, stamp, &tk);
                            self.rr = i + 1;
                            done = true;
                            break;
                        }
                    }
                    if !done {
                        if let Some(i) = (0..nch).filter(|&i| self.ch[i].role == Role::Perc).min_by_key(|&i| self.ch[i].age) {
                            self.ch[i].start_hit(kind, vel, stamp, &tk);
                            done = true;
                        }
                    }
                }
                if !done {
                    let i = self.drums.iter().position(|d| !d.active).unwrap_or_else(|| {
                        (0..NDRUM).min_by_key(|&i| self.drums[i].age).unwrap_or(0)
                    });
                    self.drums[i].start(kind, vel as f32 / 127.0, stamp);
                }
            }
            1 => {} // ARP: handled once all the edges are in
            _ => {
                let pref = match cfg.split {
                    Some(s) if n < s => Role::Bass,
                    _ => Role::Lead,
                };
                let i = self.alloc(n, pref);
                let mut list = [n; 8];
                let cnt = if self.ch[i].role == Role::Bass { 1 } else { Engine::chord_list(cfg, n, &mut list) };
                self.ch[i].start(&list[..cnt], n, vel, stamp, 0, &tk);
            }
        }
    }

    fn note_off(&mut self, cfg: &Cfg, n: u8) {
        if cfg.keys == 0 {
            for c in self.ch[..self.nch].iter_mut() {
                if c.gate && c.key == n {
                    c.release();
                }
            }
        }
    }

    /// ARP: the held notes become one list that the first lead channel steps through; a bass channel holds the lowest.
    fn arp_update(&mut self, sh: &Shared, cfg: &Cfg) {
        let mut list = [0u8; 8];
        let mut n = 0;
        let mut vel = 0u8;
        let mut lowest = 255u8;
        for k in 0..128 {
            let v = self.held[k];
            if v > 0 {
                if n < 8 {
                    list[n] = k as u8;
                    n += 1;
                }
                vel = vel.max(v);
                lowest = lowest.min(k as u8);
            }
        }
        if n == 1 && cfg.chord > 0 {
            n = Engine::chord_list(cfg, list[0], &mut list);
        }
        let macs = self.macs;
        let rnd = self.next_rnd();
        let tk = Tick { cfg, macs: &macs, pressure: sh.pressure.get(), modw: sh.modw.get(), rnd };
        self.stamp = self.stamp.wrapping_add(1);
        let stamp = self.stamp;
        let lead = (0..self.nch).find(|&i| self.ch[i].role == Role::Lead);
        let bass = (0..self.nch).find(|&i| self.ch[i].role == Role::Bass);
        if let Some(i) = lead {
            if n == 0 {
                self.ch[i].release();
            } else if self.ch[i].gate {
                self.ch[i].retarget(&list[..n], vel);
            } else {
                self.ch[i].start(&list[..n], 254, vel, stamp, 0, &tk);
            }
        }
        if let Some(i) = bass {
            if n == 0 {
                self.ch[i].release();
            } else {
                let b = lowest.saturating_sub(12).max(24);
                if self.ch[i].gate {
                    self.ch[i].retarget(&[b], vel);
                } else {
                    self.ch[i].start(&[b], 254, vel, stamp, 0, &tk);
                }
            }
        }
    }

    fn keys(&mut self, sh: &Shared, cfg: &Cfg) {
        let armed = sh.armed.load(Relaxed);
        let jack = sh.jack_vel.load(Relaxed);
        let mut edges = false;
        for n in 0..128usize {
            let mut v = if armed { sh.keys[n].load(Relaxed) } else { 0 };
            if n == 60 && armed {
                v = v.max(jack);
            }
            let h = self.held[n];
            if v > 0 && h == 0 {
                self.held[n] = v;
                self.note_on(sh, cfg, n as u8, v);
                edges = true;
            } else if v == 0 && h > 0 {
                self.held[n] = 0;
                self.note_off(cfg, n as u8);
                edges = true;
            } else {
                self.held[n] = v;
            }
        }
        if cfg.keys == 1 && edges {
            self.arp_update(sh, cfg);
        }
        if cfg.keys != 1 {
            // leaving ARP: let the list channels go
            for c in self.ch[..self.nch].iter_mut() {
                if c.gate && c.key == 254 {
                    c.release();
                }
            }
        }
    }

    /// Works out each channel's generator increment for this stretch of samples.
    fn prep(&mut self, cfg: &Cfg, bend: f32) {
        let sr = self.sr;
        for c in self.ch[..self.nch].iter_mut() {
            if !c.on {
                continue;
            }
            let mut f = mtof(c.pitch + bend);
            if !f.is_finite() {
                f = 440.0;
            }
            match c.kind {
                Kind::Pulse => {
                    if cfg.register {
                        f = register_hz(f, 16.0);
                    }
                    c.inc = (f / sr).min(MAX_INC);
                }
                Kind::Tri | Kind::Wave => {
                    if cfg.register {
                        f = register_hz(f, 32.0);
                    }
                    c.inc = (f / sr).min(MAX_INC);
                }
                Kind::Noise => {
                    let clock = if let Some(h) = c.hit {
                        noise_clock_of(h.timer as usize)
                    } else if cfg.noise_pitch > 0 {
                        noise_clock_of(cfg.noise_pitch - 1)
                    } else {
                        noise_clock_for(f)
                    };
                    c.rate = (clock / sr).min(6.0);
                }
            }
            c.freq = f;
        }
    }

    pub fn run_block(&mut self, sh: &Shared, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        let cfg = Cfg::read(sh);
        self.sync(sh, &cfg);
        self.keys(sh, &cfg);
        let bend_in = sh.bend.get();
        let bend = (if bend_in.is_finite() { bend_in.clamp(-1.0, 1.0) } else { 0.0 }) * cfg.bend_range + {
            let t = sh.transpose.get();
            if t.is_finite() {
                t.clamp(-48.0, 48.0)
            } else {
                0.0
            }
        };
        let sr = self.sr;
        let tick_len = sr / cfg.clock;
        let (hp_hz, lp_hz) = COLOUR_HZ[cfg.colour];
        let khp = 1.0 - (-std::f32::consts::TAU * hp_hz / sr).exp();
        let klp = 1.0 - (-std::f32::consts::TAU * lp_hz.min(sr * 0.45) / sr).exp();
        let q = (1u32 << (cfg.bits.clamp(2, 16) - 1)) as f32;
        let crush_on = cfg.bits < 16 || cfg.rate_hz < sr * 0.99;
        let crush_step = (cfg.rate_hz / sr).min(1.0);
        let delay = (0.21 * sr) as usize;
        let (echo_mix, space) = (cfg.echo, cfg.space);
        let mut i = 0;
        while i < n {
            let seg = (self.until_tick.ceil().max(1.0) as usize).min(n - i);
            self.prep(&cfg, bend);
            for k in i..i + seg {
                let (mut ml, mut mr) = (0.0f32, 0.0f32);
                for c in self.ch[..self.nch].iter_mut() {
                    if !c.on {
                        continue;
                    }
                    let s = c.render(cfg.clean, self.amp_k, &self.lv, self.wmean);
                    let (gl, gr) = c.pan_gains();
                    ml += s * gl;
                    mr += s * gr;
                }
                for d in self.drums.iter_mut() {
                    if d.active {
                        let s = d.next(sr, cfg.clean) * 0.3;
                        ml += s * 0.5;
                        mr += s * 0.5;
                    }
                }
                ml *= PAN_G;
                mr *= PAN_G;
                if cfg.console {
                    ml = soft(ml * 1.7) * 0.62;
                    mr = soft(mr * 1.7) * 0.62;
                }
                if !(ml.is_finite() && mr.is_finite()) {
                    ml = 0.0;
                    mr = 0.0;
                }
                let mut x = [ml, mr];
                if crush_on {
                    self.crush_ph += crush_step;
                    if self.crush_ph >= 1.0 {
                        self.crush_ph -= 1.0;
                        self.crush_h = [quant(x[0], q), quant(x[1], q)];
                    }
                    x = self.crush_h;
                }
                if cfg.colour > 0 {
                    for s in 0..2 {
                        self.hp[s] += (x[s] - self.hp[s]) * khp;
                        let mut y = x[s] - self.hp[s];
                        self.lp1[s] += (y - self.lp1[s]) * klp;
                        self.lp2[s] += (self.lp1[s] - self.lp2[s]) * klp;
                        y = self.lp2[s];
                        if cfg.colour == 2 {
                            y = soft(y * 1.5) * 0.8;
                        }
                        x[s] = y;
                    }
                }
                if echo_mix > 0.0 {
                    let (el, er) = self.echo.run(x[0], x[1], delay, 0.45 * echo_mix + 0.1, 0.35);
                    x[0] += el * echo_mix * 0.7;
                    x[1] += er * echo_mix * 0.7;
                }
                if space > 0.0 {
                    let (rl, rr) = self.reverb.run((x[0] + x[1]) * 0.5);
                    x[0] += rl * space * 0.8;
                    x[1] += rr * space * 0.8;
                }
                for s in 0..2 {
                    self.dc[s] += (x[s] - self.dc[s]) * 0.0006;
                    x[s] -= self.dc[s];
                }
                let (ol, or) = (soft(x[0]), soft(x[1]));
                l[k] = ol;
                r[k] = or;
                let mono = (ol + or) * 0.5;
                self.ring[self.ring_n] = mono;
                self.ring_n += 1;
                if self.ring_n >= MONO_N {
                    self.ring_n = 0;
                    for (a, v) in sh.out.mono.iter().zip(self.ring.iter()) {
                        a.set(*v);
                    }
                    sh.out.tap_seq.fetch_add(1, Relaxed);
                }
                let a = mono.abs();
                self.level += (a - self.level) * if a > self.level { 0.02 } else { 0.0003 };
                self.peak = (self.peak * 0.99995).max(a);
            }
            self.until_tick -= seg as f32;
            if self.until_tick <= 0.0 {
                self.until_tick += tick_len;
                self.ticks += 1;
                let rnd = self.next_rnd();
                let macs = self.macs;
                let tk = Tick { cfg: &cfg, macs: &macs, pressure: sh.pressure.get(), modw: sh.modw.get(), rnd };
                for c in self.ch[..self.nch].iter_mut() {
                    c.tick(&tk);
                }
            }
            i += seg;
        }
        self.publish(sh, n, cfg.clock);
    }

    fn publish(&mut self, sh: &Shared, n: usize, _clock: f32) {
        let o = &sh.out;
        o.nch.store(self.nch as u8, Relaxed);
        o.level.set(self.level);
        o.peak.set(self.peak);
        self.scope_ct += n;
        let scope = self.scope_ct as f32 >= self.sr / 30.0;
        if scope {
            self.scope_ct = 0;
        }
        let mut first: Option<(f32, bool)> = None;
        for i in 0..MAX_CH {
            let co = &o.chans[i];
            if i >= self.nch {
                co.on.store(false, Relaxed);
                continue;
            }
            let c = &self.ch[i];
            co.kind.store(kind_index(c.kind), Relaxed);
            co.role.store(c.role as u8, Relaxed);
            co.on.store(c.on, Relaxed);
            co.gate.store(c.gate, Relaxed);
            co.note.store(if c.on { c.pitch.round() as i32 } else { -1 }, Relaxed);
            co.vol.store(if c.on { c.vol } else { 0 }, Relaxed);
            co.duty.store(c.duty, Relaxed);
            co.freq.set(if c.on { c.freq } else { 0.0 });
            co.pan.set(c.pan);
            co.short.store(c.noise.short, Relaxed);
            co.strike.store(c.strike, Relaxed);
            for k in 0..MACROS {
                co.macpos[k].store(c.runs[k].pos.min(254), Relaxed);
            }
            if c.on && c.gate && first.is_none() {
                first = Some((c.pitch, true));
            }
            if scope {
                let mut sc = [0.0f32; SCOPE_N];
                scope_shape(c, &self.lv, &mut sc);
                for (a, v) in co.scope.iter().zip(sc.iter()) {
                    a.set(*v);
                }
            }
        }
        o.voct.set(first.map_or(0.0, |f| (f.0 - 60.0) / 12.0));
        o.gate.store(first.is_some(), Relaxed);
    }
}

/// Two cycles of a channel's true shape, -1 to 1 (pulse width, 16-level triangle, the 32-step table, the register).
pub fn scope_shape(c: &Chan, lv: &[f32; 32], out: &mut [f32; SCOPE_N]) {
    let mut lfsr = c.noise.lfsr.max(1);
    let short = c.noise.short;
    for (p, o) in out.iter_mut().enumerate() {
        let ph = (p as f32 / SCOPE_N as f32 * 2.0).fract();
        *o = match c.kind {
            Kind::Pulse => {
                if ph < DUTIES[c.duty as usize & 3] {
                    1.0
                } else {
                    -1.0
                }
            }
            Kind::Tri => TRI_LEVELS[(ph * 32.0) as usize & 31] as f32 / 7.5 - 1.0,
            Kind::Wave => lv[(ph * 32.0) as usize & 31] * 2.0 - 1.0,
            Kind::Noise => {
                if p % 2 == 0 {
                    lfsr = lfsr_step(lfsr, short);
                }
                (lfsr_out(lfsr) - 0.5) * 2.0
            }
        };
    }
    let _ = NOISE_ONLY;
}
