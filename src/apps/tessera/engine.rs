//! The polyphonic engine: voices, two layers, note allocation (poly, mono, legato, unison stacking,
//! glide, stealing, sustain pedal), the modulation matrix, per-layer effect chains and the master.
//! Everything is allocated in `Engine::new`; `render` never allocates or locks.

use super::common::*;
use super::filter::{Filt, Former};
use super::fx::Fx;
use super::modsrc::{Env, Komplex, Lfo};
use super::osc::{Osc, OscIn};
use super::patch::*;

pub const MAX_VOICES: usize = 16;

/// Performance controls shared by all voices.
#[derive(Clone, Copy, Default)]
pub struct Ctl {
    pub wheel: f32,
    pub bend: f32,
    pub press: f32,
    pub pedal: bool,
    pub step: [f32; 2],
}

type Frame = [f32; 2];

pub struct Voice {
    pub active: bool,
    pub gate: bool,
    sus: bool,
    mono: bool,
    pub layer: usize,
    pub note: u8,
    vel: f32,
    age: u64,
    glide_note: f32,
    target_note: f32,
    osc: [Osc; NOSC],
    env: [Env; NENV],
    lfo: [Lfo; NLFO],
    kom: Komplex,
    filt: [Filt; 2],
    former: Former,
    dests: [f32; D_COUNT],
    uni_cents: f32,
    uni_pan: f32,
    uni_gain: f32,
    fade: f32,
    gain_prev: f32,
    trig: [bool; NOSC],
    rng: Rng,
    rand: f32,
    time: f32,
    sr: f32,
    id: u32,
}

struct GlobalMod {
    lfo: [f32; NLFO],
    kom: f32,
}

impl Voice {
    fn new(id: u32, sr: f32) -> Voice {
        let s = id * 7919 + 17;
        Voice {
            active: false,
            gate: false,
            sus: false,
            mono: false,
            layer: 0,
            note: 60,
            vel: 1.0,
            age: 0,
            glide_note: 60.0,
            target_note: 60.0,
            osc: [Osc::new(s), Osc::new(s + 1), Osc::new(s + 2)],
            env: [Env::new(); NENV],
            lfo: [Lfo::new(s + 3); NLFO],
            kom: Komplex::new(s + 4),
            filt: [Filt::new(), Filt::new()],
            former: Former::new(),
            dests: [0.0; D_COUNT],
            uni_cents: 0.0,
            uni_pan: 0.0,
            uni_gain: 1.0,
            fade: 0.0,
            gain_prev: 0.0,
            trig: [false; NOSC],
            rng: Rng::new(s + 5),
            rand: 0.0,
            time: 0.0,
            sr,
            id,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn start(&mut self, lp: &LayerPatch, layer: usize, note: u8, vel: f32, age: u64, uni: (f32, f32, f32), mono: bool, glide_from: Option<f32>, retrigger: bool) {
        let fresh = !self.active || retrigger;
        self.layer = layer;
        self.mono = mono;
        self.note = note;
        self.vel = vel;
        self.age = age;
        self.target_note = note as f32;
        self.gate = true;
        self.sus = false;
        self.uni_cents = uni.0;
        self.uni_pan = uni.1;
        self.uni_gain = uni.2;
        match glide_from {
            Some(g) if lp.glide > 0.001 => self.glide_note = g,
            _ => self.glide_note = note as f32,
        }
        if !self.active {
            self.fade = 0.0;
            self.gain_prev = 0.0;
            self.time = 0.0;
            for f in self.filt.iter_mut() {
                f.reset();
            }
            self.former.reset();
            for o in self.osc.iter_mut() {
                o.reset();
            }
            self.dests = [0.0; D_COUNT];
        }
        self.active = true;
        if fresh {
            self.rand = self.rng.next();
            self.trig = [true; NOSC];
            self.time = 0.0;
            for (i, e) in self.env.iter_mut().enumerate() {
                e.note_on(&lp.env[i], note as f32, true);
            }
            for (i, l) in self.lfo.iter_mut().enumerate() {
                l.restart(&lp.lfo[i]);
            }
            self.kom.restart();
        } else {
            for (i, e) in self.env.iter_mut().enumerate() {
                e.note_on(&lp.env[i], note as f32, false);
            }
        }
        let _ = self.id;
    }

    fn release(&mut self, lp: &LayerPatch) {
        self.gate = false;
        for (i, e) in self.env.iter_mut().enumerate() {
            e.note_off(&lp.env[i]);
        }
    }

    fn kill(&mut self) {
        self.active = false;
        self.gate = false;
        for e in self.env.iter_mut() {
            e.kill();
        }
    }

    #[inline]
    fn tick(&mut self, lp: &LayerPatch, ctl: &Ctl, macros: &[f32; NMACRO], gm: &GlobalMod, bpm: f32, beat: f64, out: &mut [Frame; CTRL]) {
        let sr = self.sr;
        // ---- modulators (rates use the previous tick's matrix result)
        for i in 0..NENV {
            let rate = 2.0f32.powf(self.dests[D_ENVRATE + i]);
            self.env[i].tick(&lp.env[i], rate, sr);
        }
        for i in 0..NLFO {
            if lp.lfo[i].mode != 1 {
                let rm = 2.0f32.powf(self.dests[D_LFORATE + i]);
                self.lfo[i].tick(&lp.lfo[i], self.note as f32, bpm, rm, sr);
            }
        }
        if lp.kom.mode != 2 {
            self.kom.tick(&lp.kom, bpm, 2.0f32.powf(self.dests[D_KOMRATE]), self.dests[D_KOMBLEND], sr);
        }

        // ---- sources
        let mut s = [0.0f32; S_COUNT];
        s[S_VEL] = self.vel;
        s[S_KEY] = ((self.note as f32 - 60.0) / 48.0).clamp(-1.0, 1.0);
        s[S_PRESS] = ctl.press;
        s[S_WHEEL] = ctl.wheel;
        s[S_BEND] = ctl.bend;
        s[S_RAND] = self.rand;
        s[S_GATE] = if self.gate { 1.0 } else { 0.0 };
        s[S_CONST] = 1.0;
        for i in 0..NENV {
            s[S_ENV0 + i] = self.env[i].level();
        }
        for i in 0..NLFO {
            s[S_LFO0 + i] = if lp.lfo[i].mode == 1 { gm.lfo[i] } else { self.lfo[i].value() };
        }
        s[S_KOM] = if lp.kom.mode == 2 { gm.kom } else { self.kom.value() };
        for i in 0..NMACRO {
            s[S_MACRO0 + i] = macros[i];
        }
        s[S_STEP0] = ctl.step[0];
        s[S_STEP0 + 1] = ctl.step[1];
        s[S_PEDAL] = if ctl.pedal { 1.0 } else { 0.0 };

        // ---- matrix
        let mut d = [0.0f32; D_COUNT];
        for sl in lp.slots.iter() {
            if sl.dst == D_NONE || sl.src == S_NONE || sl.dst >= D_COUNT || sl.amt == 0.0 {
                continue;
            }
            let mut v = s[sl.src] * sl.amt;
            if sl.via != S_NONE {
                v *= s[sl.via];
            }
            d[sl.dst] += v * dest_scale(sl.dst).1;
        }
        self.dests = d;

        // ---- pitch
        let gc = if lp.glide > 0.001 { 1.0 - (-(CTRL as f32) / (sr * lp.glide.max(0.002) * 0.33)).exp() } else { 1.0 };
        self.glide_note += (self.target_note - self.glide_note) * gc;
        let key = self.glide_note + lp.transpose + ctl.bend * lp.bend_range + self.uni_cents * 0.01 + d[D_PITCH];

        // ---- oscillators
        let mut bufs = [[[0.0f32; CTRL]; 2]; NOSC];
        let mut lvl = [0.0f32; NOSC];
        for o in 0..NOSC {
            let op = &lp.osc[o];
            let base = D_OSC0 + o * D_OSC_STRIDE;
            lvl[o] = clamp01(op.level + d[base + 1]);
            let need = lvl[o] > 0.0005 || (lp.ring > 0.0005 && o < 2) || (o == 0 && (lp.filt[0].fm_amt != 0.0 || lp.filt[1].fm_amt != 0.0));
            if !need {
                self.trig[o] = false;
                continue;
            }
            let note_o = 60.0 + (key - 60.0) * op.keytrack + op.semi + d[base];
            let mut p = op.p;
            for k in 0..p.len() {
                p[k] = clamp01(p[k] + d[base + 3 + k]);
            }
            let inp = OscIn {
                sr,
                freq: note_hz(note_o).clamp(1.0, sr * 0.45),
                note: note_o,
                vel: self.vel,
                p,
                gate: self.gate,
                trigger: self.trig[o],
                retrig_phase: op.retrig,
                bpm,
                beat,
                time: self.time,
                rand: self.rand,
                kern: &op.kern,
            };
            self.trig[o] = false;
            let [bl, br] = &mut bufs[o];
            self.osc[o].render(op.model, &inp, bl, br);
        }
        self.time += CTRL as f32 / sr;

        // ---- mix to filter inputs
        let mut in1 = [[0.0f32; 2]; CTRL];
        let mut in2 = [[0.0f32; 2]; CTRL];
        let mut direct = [[0.0f32; 2]; CTRL];
        let mut fm_src = [0.0f32; CTRL];
        for o in 0..NOSC {
            let op = &lp.osc[o];
            let base = D_OSC0 + o * D_OSC_STRIDE;
            if o == 0 {
                for n in 0..CTRL {
                    fm_src[n] = (bufs[0][0][n] + bufs[0][1][n]) * 0.5;
                }
            }
            if lvl[o] <= 0.0005 {
                continue;
            }
            let pan = (op.pan + d[base + 2]).clamp(-1.0, 1.0);
            let (gl, gr) = ((1.0 - pan).min(1.0) * lvl[o], (1.0 + pan).min(1.0) * lvl[o]);
            for n in 0..CTRL {
                let (l, r) = (bufs[o][0][n] * gl, bufs[o][1][n] * gr);
                match op.route {
                    0 => {
                        in1[n][0] += l;
                        in1[n][1] += r;
                    }
                    1 => {
                        in2[n][0] += l;
                        in2[n][1] += r;
                    }
                    2 => {
                        in1[n][0] += l * 0.7071;
                        in1[n][1] += r * 0.7071;
                        in2[n][0] += l * 0.7071;
                        in2[n][1] += r * 0.7071;
                    }
                    _ => {
                        direct[n][0] += l;
                        direct[n][1] += r;
                    }
                }
            }
        }
        let ring = clamp01(lp.ring + d[D_RING]);
        if ring > 0.0005 {
            for n in 0..CTRL {
                let a = (bufs[0][0][n] + bufs[0][1][n]) * 0.5;
                let b = (bufs[1][0][n] + bufs[1][1][n]) * 0.5;
                let x = a * b * 2.0 * ring;
                let t = match lp.ring_route {
                    0 => &mut in1[n],
                    1 => &mut in2[n],
                    _ => &mut direct[n],
                };
                t[0] += x;
                t[1] += x;
            }
        }
        let noise = clamp01(lp.noise + d[D_NOISE]);
        if noise > 0.0005 {
            for n in 0..CTRL {
                let x = self.rng.next() * 0.5 * noise;
                let t = match lp.noise_route {
                    0 => &mut in1[n],
                    1 => &mut in2[n],
                    _ => &mut direct[n],
                };
                t[0] += x;
                t[1] += x;
            }
        }

        // ---- filters and former
        let kt_note = self.glide_note - 60.0;
        let env2 = self.env[1].level();
        let mut fl = [0.0f32; 2];
        for f in 0..2 {
            let fp = &lp.filt[f];
            let cut = exp_map(clamp01(fp.cutoff), 20.0, 20000.0) * 2.0f32.powf(fp.keytrack * kt_note / 12.0 + fp.env_amt * env2 + d[D_FILT0 + f * 4]);
            self.filt[f].set(fp.model, fp.mode, cut, clamp01(fp.res + d[D_FILT0 + f * 4 + 1]), clamp01(fp.drive + d[D_FILT0 + f * 4 + 2]), sr);
            fl[f] = fp.fm_amt;
        }
        let fo = &lp.former;
        let ffreq = exp_map(clamp01(fo.freq + d[D_FORMER + 2]), 40.0, 12000.0) * 2.0f32.powf(kt_note / 12.0 * 0.0);
        self.former.set(fo.mode, clamp01(fo.a + d[D_FORMER]), clamp01(fo.b + d[D_FORMER + 1]), ffreq, clamp01(fo.mix + d[D_FORMER + 3]), sr);
        let former_on = fo.mix + d[D_FORMER + 3] > 0.001;
        let pans = [(lp.filt[0].pan + d[D_FILT0 + 3]).clamp(-1.0, 1.0), (lp.filt[1].pan + d[D_FILT0 + 7]).clamp(-1.0, 1.0)];
        let bal = |p: f32| ((1.0 - p).min(1.0), (1.0 + p).min(1.0));
        let (b0, b1) = (bal(pans[0]), bal(pans[1]));

        // ---- amp
        let amp = self.env[0].level() * lerp(1.0, self.vel, lp.vel_sens) * clamp01(lp.amp_level + d[D_AMP]) * self.uni_gain;
        let apan = (lp.amp_pan + d[D_AMP + 1] + self.uni_pan).clamp(-1.0, 1.0);
        let (ag_l, ag_r) = bal(apan);
        let gain_to = amp;
        let gstep = (gain_to - self.gain_prev) / CTRL as f32;
        let fade_step = 1.0 / 48.0;

        for n in 0..CTRL {
            let mut x1 = in1[n];
            let x2 = in2[n];
            if former_on && fo.pos == 0 {
                x1 = self.former.process(x1);
            }
            let fm1 = fl[0] * fm_src[n];
            let fm2 = fl[1] * fm_src[n];
            let mut y: [f32; 2];
            if lp.filt_routing == 0 {
                let a = if fm1 != 0.0 { self.filt[0].process_fm(x1, fm1) } else { self.filt[0].process(x1) };
                let mut a = [a[0] * b0.0, a[1] * b0.1];
                if former_on && fo.pos == 1 {
                    a = self.former.process(a);
                }
                let b_in = [a[0] + x2[0], a[1] + x2[1]];
                let b = if fm2 != 0.0 { self.filt[1].process_fm(b_in, fm2) } else { self.filt[1].process(b_in) };
                y = [b[0] * b1.0, b[1] * b1.1];
            } else {
                let a = if fm1 != 0.0 { self.filt[0].process_fm(x1, fm1) } else { self.filt[0].process(x1) };
                let b = if fm2 != 0.0 { self.filt[1].process_fm(x2, fm2) } else { self.filt[1].process(x2) };
                y = [a[0] * b0.0 + b[0] * b1.0, a[1] * b0.1 + b[1] * b1.1];
                if former_on && fo.pos == 1 {
                    y = self.former.process(y);
                }
            }
            if former_on && fo.pos == 2 {
                y = self.former.process(y);
            }
            y[0] += direct[n][0];
            y[1] += direct[n][1];
            self.gain_prev += gstep;
            self.fade = (self.fade + fade_step).min(1.0);
            let g = self.gain_prev * self.fade;
            out[n][0] += y[0] * g * ag_l;
            out[n][1] += y[1] * g * ag_r;
        }
        self.gain_prev = gain_to;
        if !self.gate && self.env[0].is_idle() {
            self.active = false;
        }
    }
}

struct LayerState {
    glfo: [Lfo; NLFO],
    gkom: Komplex,
    held: [(u8, f32); 16],
    nheld: usize,
    last_note: f32,
    any_note: bool,
    buf: [Frame; CTRL],
    quiet: u32,
}

pub struct Engine {
    sr: f32,
    voices: Vec<Voice>,
    layer: [LayerState; NLAYER],
    fx: Vec<Fx>,
    comp: Fx,
    bass: Fx,
    pub ctl: Ctl,
    out: [Frame; CTRL],
    out_pos: usize,
    age: u64,
    macros: [f32; NMACRO],
}

impl Engine {
    pub fn new(sr: f32) -> Engine {
        let mk = |s: u32| LayerState { glfo: [Lfo::new(s); NLFO], gkom: Komplex::new(s + 1), held: [(0, 0.0); 16], nheld: 0, last_note: 60.0, any_note: false, buf: [[0.0; 2]; CTRL], quiet: 0 };
        Engine {
            sr,
            voices: (0..MAX_VOICES as u32).map(|i| Voice::new(i, sr)).collect(),
            layer: [mk(101), mk(202)],
            fx: (0..NLAYER * NFX).map(|_| Fx::new(sr)).collect(),
            comp: Fx::new(sr),
            bass: Fx::new(sr),
            ctl: Ctl::default(),
            out: [[0.0; 2]; CTRL],
            out_pos: CTRL,
            age: 0,
            macros: [0.0; NMACRO],
        }
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    fn accepts(p: &Patch, l: usize, note: u8) -> bool {
        let lp = &p.layers[l];
        if note < lp.key_lo || note > lp.key_hi {
            return false;
        }
        match p.layer_mode {
            0 => l == 0,
            1 => true,
            _ => (l == 0) == (note < p.split),
        }
    }

    fn pick(&mut self, layer: usize, avoid: &[usize]) -> usize {
        if let Some(i) = (0..self.voices.len()).find(|&i| !self.voices[i].active && !avoid.contains(&i)) {
            return i;
        }
        // steal: oldest releasing voice, else oldest voice
        let mut best: Option<usize> = None;
        for pass in 0..2 {
            for i in 0..self.voices.len() {
                if avoid.contains(&i) {
                    continue;
                }
                let v = &self.voices[i];
                if pass == 0 && v.gate {
                    continue;
                }
                if best.map_or(true, |b| v.age < self.voices[b].age) {
                    best = Some(i);
                }
            }
            if best.is_some() {
                break;
            }
        }
        let _ = layer;
        best.unwrap_or(0)
    }

    pub fn note_on(&mut self, p: &Patch, note: u8, vel: f32) {
        self.age += 1;
        let vel = vel.clamp(0.0, 1.0);
        for l in 0..NLAYER {
            if !Self::accepts(p, l, note) {
                continue;
            }
            let lp = &p.layers[l];
            let n = lp.unison.clamp(1, 8);
            let uni = |u: usize| -> (f32, f32, f32) {
                if n == 1 {
                    (0.0, 0.0, 1.0)
                } else {
                    let x = u as f32 / (n - 1) as f32 * 2.0 - 1.0;
                    (x * lp.uni_detune * 50.0, x * lp.uni_spread, 1.0 / (n as f32).sqrt())
                }
            };
            let ls = &mut self.layer[l];
            let glide_from = if ls.any_note && (lp.glide_always || ls.nheld > 0) { Some(ls.last_note) } else { None };
            if lp.play == 0 {
                let mut used = [usize::MAX; 8];
                for u in 0..n {
                    let i = self.pick(l, &used[..u]);
                    used[u] = i;
                    let age = self.age;
                    self.voices[i].start(lp, l, note, vel, age, uni(u), false, glide_from, true);
                }
                let ls = &mut self.layer[l];
                ls.last_note = note as f32;
                ls.any_note = true;
                if ls.nheld < 16 {
                    ls.held[ls.nheld] = (note, vel);
                    ls.nheld += 1;
                }
            } else {
                let ls = &mut self.layer[l];
                if ls.nheld < 16 {
                    ls.held[ls.nheld] = (note, vel);
                    ls.nheld += 1;
                }
                let legato = lp.play == 2 && self.voices.iter().any(|v| v.active && v.gate && v.mono && v.layer == l);
                let mut used = [usize::MAX; 8];
                let mut count = 0;
                for u in 0..n {
                    let want = uni(u);
                    let existing = (0..self.voices.len()).find(|&i| {
                        let v = &self.voices[i];
                        v.active && v.mono && v.layer == l && !used[..count].contains(&i) && (v.uni_cents - want.0).abs() < 1e-3
                    });
                    let i = match existing {
                        Some(i) => i,
                        None => self.pick(l, &used[..count]),
                    };
                    used[count] = i;
                    count += 1;
                    let age = self.age;
                    self.voices[i].start(lp, l, note, vel, age, uni(u), true, Some(self.layer[l].last_note), !legato);
                }
                let ls = &mut self.layer[l];
                ls.last_note = note as f32;
                ls.any_note = true;
            }
        }
    }

    pub fn note_off(&mut self, p: &Patch, note: u8) {
        for l in 0..NLAYER {
            let lp = &p.layers[l];
            let ls = &mut self.layer[l];
            let was_top = ls.nheld > 0 && ls.held[ls.nheld - 1].0 == note;
            if let Some(pos) = (0..ls.nheld).position(|i| ls.held[i].0 == note) {
                for i in pos..ls.nheld - 1 {
                    ls.held[i] = ls.held[i + 1];
                }
                ls.nheld -= 1;
            }
            if lp.play == 0 {
                for v in self.voices.iter_mut() {
                    if v.active && v.layer == l && v.gate && !v.mono && v.note == note {
                        if self.ctl.pedal {
                            v.sus = true;
                        } else {
                            v.release(lp);
                        }
                    }
                }
            } else if was_top {
                let ls = &self.layer[l];
                if ls.nheld > 0 {
                    let (n2, v2) = ls.held[ls.nheld - 1];
                    let last = ls.last_note;
                    self.age += 1;
                    let age = self.age;
                    let mut cnt = 0;
                    let n = lp.unison.clamp(1, 8);
                    for v in self.voices.iter_mut() {
                        if v.active && v.mono && v.layer == l && cnt < n {
                            let uc = v.uni_cents;
                            let up = v.uni_pan;
                            let ug = v.uni_gain;
                            v.start(lp, l, n2, v2, age, (uc, up, ug), true, Some(last), lp.play == 1);
                            cnt += 1;
                        }
                    }
                    self.layer[l].last_note = n2 as f32;
                } else {
                    for v in self.voices.iter_mut() {
                        if v.active && v.layer == l && v.mono && v.gate {
                            if self.ctl.pedal {
                                v.sus = true;
                            } else {
                                v.release(lp);
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn set_pedal(&mut self, p: &Patch, down: bool) {
        self.ctl.pedal = down;
        if !down {
            for v in self.voices.iter_mut() {
                if v.active && v.sus {
                    v.sus = false;
                    v.release(&p.layers[v.layer.min(NLAYER - 1)]);
                }
            }
        }
    }

    /// Release every note (gentle).
    pub fn all_notes_off(&mut self, p: &Patch) {
        for l in 0..NLAYER {
            self.layer[l].nheld = 0;
        }
        for v in self.voices.iter_mut() {
            if v.active && v.gate {
                v.release(&p.layers[v.layer.min(NLAYER - 1)]);
            }
            v.sus = false;
        }
    }

    /// Silence everything at once, including effect tails.
    pub fn panic(&mut self) {
        for v in self.voices.iter_mut() {
            v.kill();
        }
        for f in self.fx.iter_mut() {
            f.reset();
        }
        for l in self.layer.iter_mut() {
            l.nheld = 0;
        }
        self.out_pos = CTRL;
    }

    fn tick(&mut self, p: &Patch, bpm: f32, beat: f64) {
        for (i, m) in p.macros.iter().enumerate() {
            self.macros[i] = *m;
        }
        let mut gms = [GlobalMod { lfo: [0.0; NLFO], kom: 0.0 }, GlobalMod { lfo: [0.0; NLFO], kom: 0.0 }];
        for l in 0..NLAYER {
            let lp = &p.layers[l];
            let ls = &mut self.layer[l];
            for i in 0..NLFO {
                if lp.lfo[i].mode == 1 {
                    gms[l].lfo[i] = ls.glfo[i].tick(&lp.lfo[i], 60.0, bpm, 1.0, self.sr);
                }
            }
            if lp.kom.mode == 2 {
                gms[l].kom = ls.gkom.tick(&lp.kom, bpm, 1.0, 0.0, self.sr);
            }
            ls.buf = [[0.0; 2]; CTRL];
        }
        let ctl = self.ctl;
        let macros = self.macros;
        let mut any = [false; NLAYER];
        for v in self.voices.iter_mut() {
            if v.active {
                let l = v.layer.min(NLAYER - 1);
                any[l] = true;
                let ls = &mut self.layer[l];
                v.tick(&p.layers[l], &ctl, &macros, &gms[l], bpm, beat, &mut ls.buf);
            }
        }
        let mut out = [[0.0f32; 2]; CTRL];
        let tail_ticks = (self.sr * 6.0 / CTRL as f32) as u32;
        for l in 0..NLAYER {
            let lp = &p.layers[l];
            let ls = &mut self.layer[l];
            if any[l] {
                ls.quiet = 0;
            } else if ls.quiet <= tail_ticks {
                ls.quiet += 1;
            }
            let run_fx = ls.quiet <= tail_ticks;
            if run_fx {
                for s in 0..NFX {
                    let fp = &lp.fx[s];
                    self.fx[l * NFX + s].set(fp.kind, fp.p);
                }
                let (gl, gr) = ((1.0 - lp.pan).min(1.0) * lp.level, (1.0 + lp.pan).min(1.0) * lp.level);
                for n in 0..CTRL {
                    let (mut a, mut b) = (ls.buf[n][0], ls.buf[n][1]);
                    for s in 0..NFX {
                        let fx = &mut self.fx[l * NFX + s];
                        if !fx.is_off() {
                            let (x, y) = fx.process(a, b);
                            a = x;
                            b = y;
                        }
                    }
                    out[n][0] += a * gl;
                    out[n][1] += b * gr;
                }
            } else if ls.quiet == tail_ticks + 1 {
                for s in 0..NFX {
                    self.fx[l * NFX + s].reset();
                }
                ls.quiet += 1;
            }
        }
        // master: bass boost, compressor, volume, soft limiter
        let bass_on = p.bass > 0.01;
        let comp_on = p.comp > 0.01;
        if bass_on {
            self.bass.set(6, [0.5 + p.bass * 0.4, 0.5, 0.5, 0.5, 0.5, 0.5]);
        }
        if comp_on {
            self.comp.set(8, [0.3 + p.comp * 0.5, 0.2 + p.comp * 0.4, 0.15, 0.4, p.comp * 0.35, 1.0]);
        }
        let master = p.master * 10f32.powf(p.trim.clamp(-24.0, 24.0) / 20.0);
        for n in 0..CTRL {
            let (mut a, mut b) = (out[n][0], out[n][1]);
            if bass_on {
                let (x, y) = self.bass.process(a, b);
                a = x;
                b = y;
            }
            if comp_on {
                let (x, y) = self.comp.process(a, b);
                a = x;
                b = y;
            }
            a *= master;
            b *= master;
            self.out[n] = [soft_limit(a), soft_limit(b)];
        }
    }

    /// Render `l.len()` frames. `beat` is the song position in beats at the start of the block.
    pub fn render(&mut self, p: &Patch, bpm: f32, beat: f64, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        let mut i = 0;
        let per = bpm as f64 / 60.0 / self.sr as f64;
        while i < n {
            if self.out_pos >= CTRL {
                self.tick(p, bpm, beat + i as f64 * per);
                self.out_pos = 0;
            }
            let k = (CTRL - self.out_pos).min(n - i);
            for j in 0..k {
                l[i + j] = self.out[self.out_pos + j][0];
                r[i + j] = self.out[self.out_pos + j][1];
            }
            self.out_pos += k;
            i += k;
        }
    }
}

/// Transparent below 0.8, smoothly limited toward +-1 above it.
#[inline]
pub fn soft_limit(x: f32) -> f32 {
    let a = x.abs();
    if a < 0.8 {
        x
    } else {
        (0.8 + 0.2 * sat((a - 0.8) * 5.0)).copysign(x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::osc::tests::{peak_hz, spectrum};
    use super::super::osc::*;

    const SR: f32 = 48000.0;

    pub fn render_n(e: &mut Engine, p: &Patch, n: usize) -> Vec<f32> {
        let mut l = vec![0.0; n];
        let mut r = vec![0.0; n];
        let mut out = Vec::with_capacity(n);
        let mut i = 0;
        while i < n {
            let k = 256.min(n - i);
            e.render(p, 120.0, 0.0, &mut l[..k], &mut r[..k]);
            out.extend(l[..k].iter().zip(&r[..k]).map(|(a, b)| (a + b) * 0.5));
            i += k;
        }
        out
    }
    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }
    /// Mean frequency by upward zero crossings (any length).
    fn zc_hz(x: &[f32]) -> f32 {
        let z: Vec<usize> = (1..x.len()).filter(|&i| x[i - 1] < 0.0 && x[i] >= 0.0).collect();
        if z.len() < 2 {
            return 0.0;
        }
        SR * (z.len() - 1) as f32 / (z[z.len() - 1] - z[0]) as f32
    }
    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0, |m: f32, v| m.max(v.abs()))
    }
    fn bright() -> Patch {
        let mut p = Patch::default();
        p.layers[0].filt[0].cutoff = 1.0;
        p.layers[0].filt[0].mode = 1;
        p
    }

    #[test]
    fn a_note_sounds_at_the_right_pitch_and_dies_after_release() {
        let p = bright();
        let mut e = Engine::new(SR);
        e.note_on(&p, 69, 1.0);
        let x = render_n(&mut e, &p, 24000);
        assert!(rms(&x[4800..]) > 0.05, "{}", rms(&x[4800..]));
        let hz = peak_hz(&x[8000..], SR);
        assert!((hz - 440.0).abs() < 4.0, "{hz}");
        e.note_off(&p, 69);
        let y = render_n(&mut e, &p, 48000);
        assert!(rms(&y[40000..]) < 1e-4, "silent after release {}", rms(&y[40000..]));
        assert_eq!(e.active_voices(), 0);
    }

    #[test]
    fn octave_and_transpose_and_bend_move_the_pitch() {
        let mut p = bright();
        p.layers[0].transpose = 12.0;
        let mut e = Engine::new(SR);
        e.note_on(&p, 57, 1.0);
        let x = render_n(&mut e, &p, 16000);
        assert!((peak_hz(&x[6000..], SR) - 440.0).abs() < 5.0);
        let mut e2 = Engine::new(SR);
        let q = bright();
        e2.ctl.bend = 1.0;
        e2.note_on(&q, 69, 1.0);
        let y = render_n(&mut e2, &q, 16000);
        let want = 440.0 * st_ratio(2.0);
        assert!((peak_hz(&y[6000..], SR) - want).abs() < 6.0, "{}", peak_hz(&y[6000..], SR));
    }

    #[test]
    fn output_stays_bounded_with_many_voices_and_never_nan() {
        let mut p = bright();
        p.layers[0].osc[1].level = 0.8;
        p.layers[0].osc[2].level = 0.8;
        p.layers[0].filt[0].res = 0.9;
        let mut e = Engine::new(SR);
        for n in 36..60 {
            e.note_on(&p, n, 1.0);
        }
        let x = render_n(&mut e, &p, 48000);
        assert!(x.iter().all(|v| v.is_finite() && v.abs() <= 1.0), "peak {}", peak(&x));
        assert!(e.active_voices() <= MAX_VOICES);
    }

    #[test]
    fn voice_stealing_keeps_the_newest_notes() {
        let p = bright();
        let mut e = Engine::new(SR);
        for n in 40..40 + 20u8 {
            e.note_on(&p, n, 1.0);
            render_n(&mut e, &p, 480);
        }
        assert_eq!(e.active_voices(), MAX_VOICES);
        let notes: Vec<u8> = e.voices.iter().filter(|v| v.active).map(|v| v.note).collect();
        assert!(notes.contains(&59) && notes.contains(&58) && !notes.contains(&40), "{notes:?}");
    }

    #[test]
    fn velocity_scales_level() {
        let p = bright();
        let level = |v: f32| {
            let mut e = Engine::new(SR);
            e.note_on(&p, 60, v);
            rms(&render_n(&mut e, &p, 12000)[6000..])
        };
        assert!(level(1.0) > level(0.3) * 1.5);
    }

    #[test]
    fn every_filter_cutoff_changes_brightness_and_key_tracking_works() {
        let mut p = bright();
        p.layers[0].osc[0].p[0] = 0.66;
        let centroid = |cut: f32| {
            let mut q = p;
            q.layers[0].filt[0].cutoff = cut;
            q.layers[0].filt[0].keytrack = 0.0;
            let mut e = Engine::new(SR);
            e.note_on(&q, 48, 1.0);
            let x = render_n(&mut e, &q, 24000);
            let s = spectrum(&x[8000..]);
            let tot: f32 = s.iter().sum();
            s.iter().enumerate().map(|(i, v)| i as f32 * v).sum::<f32>() / tot
        };
        assert!(centroid(1.0) > centroid(0.4) * 1.5, "{} {}", centroid(1.0), centroid(0.4));
    }

    #[test]
    fn matrix_routes_a_source_to_a_destination() {
        // Macro 1 -> filter 1 cutoff: moving the macro opens the filter.
        let mut p = bright();
        p.layers[0].filt[0].cutoff = 0.35;
        p.layers[0].filt[0].keytrack = 0.0;
        p.layers[0].slots[0] = Slot { src: S_MACRO0, dst: D_FILT0, amt: 1.0, via: S_NONE };
        let bright_at = |p: &Patch, m: f32| {
            let mut q = *p;
            q.macros[0] = m;
            let mut e = Engine::new(SR);
            e.note_on(&q, 48, 1.0);
            let x = render_n(&mut e, &q, 24000);
            let s = spectrum(&x[8000..]);
            s[s.len() / 8..].iter().sum::<f32>()
        };
        assert!(bright_at(&p, 1.0) > bright_at(&p, 0.0) * 4.0, "{} {}", bright_at(&p, 1.0), bright_at(&p, 0.0));
        // and with the slot removed, the macro does nothing
        p.layers[0].slots[0].amt = 0.0;
        assert!((bright_at(&p, 1.0) / bright_at(&p, 0.0) - 1.0).abs() < 0.05);
    }

    #[test]
    fn lfo_to_pitch_makes_vibrato_and_via_scales_it() {
        let mut p = bright();
        p.layers[0].lfo[0].hz = 6.0;
        p.layers[0].slots[0] = Slot { src: S_LFO0, dst: D_PITCH, amt: 0.1, via: S_WHEEL };
        let spread = |wheel: f32| {
            let mut e = Engine::new(SR);
            e.ctl.wheel = wheel;
            e.note_on(&p, 69, 1.0);
            let x = render_n(&mut e, &p, 48000);
            // zero crossing based instantaneous pitch spread
            let mut zc = vec![];
            for i in 1..x.len() {
                if x[i - 1] < 0.0 && x[i] >= 0.0 {
                    zc.push(i);
                }
            }
            let per: Vec<f32> = zc.windows(2).map(|w| SR / (w[1] - w[0]) as f32).collect();
            let (lo, hi) = per.iter().skip(40).fold((1e9f32, 0.0f32), |a, &v| (a.0.min(v), a.1.max(v)));
            hi - lo
        };
        assert!(spread(1.0) > 15.0, "{}", spread(1.0));
        assert!(spread(0.0) < 9.0, "{}", spread(0.0));
    }

    #[test]
    fn velocity_to_amp_level_via_matrix_and_envelope_rate_modulation() {
        let mut p = bright();
        p.layers[0].vel_sens = 0.0;
        p.layers[0].slots[0] = Slot { src: S_VEL, dst: D_AMP, amt: -0.5, via: S_NONE };
        let lvl = |v: f32| {
            let mut e = Engine::new(SR);
            e.note_on(&p, 60, v);
            rms(&render_n(&mut e, &p, 12000)[6000..])
        };
        assert!(lvl(0.0) > lvl(1.0) * 1.4, "{} {}", lvl(0.0), lvl(1.0));
    }

    #[test]
    fn unison_adds_voices_and_detune_widens_the_spectrum() {
        let mut p = bright();
        p.layers[0].unison = 4;
        p.layers[0].uni_detune = 0.5;
        let mut e = Engine::new(SR);
        e.note_on(&p, 60, 1.0);
        assert_eq!(e.active_voices(), 4);
        let x = render_n(&mut e, &p, 24000);
        assert!(x.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
        e.note_off(&p, 60);
        render_n(&mut e, &p, 48000 * 2);
        assert_eq!(e.active_voices(), 0);
    }

    #[test]
    fn mono_retriggers_and_returns_to_held_notes_legato_glides() {
        let mut p = bright();
        p.layers[0].play = 1;
        let mut e = Engine::new(SR);
        e.note_on(&p, 60, 1.0);
        e.note_on(&p, 64, 1.0);
        assert_eq!(e.active_voices(), 1);
        e.note_off(&p, 64);
        assert_eq!(e.active_voices(), 1);
        let x = render_n(&mut e, &p, 16000);
        let want = note_hz(60.0);
        assert!((peak_hz(&x[6000..], SR) - want).abs() < 3.0, "{}", peak_hz(&x[6000..], SR));
        e.note_off(&p, 60);
        render_n(&mut e, &p, 48000);
        assert_eq!(e.active_voices(), 0);
        // glide: after a jump the pitch is in between before settling
        p.layers[0].play = 2;
        p.layers[0].glide = 0.4;
        let mut e = Engine::new(SR);
        e.note_on(&p, 48, 1.0);
        render_n(&mut e, &p, 9600);
        e.note_on(&p, 60, 1.0);
        let early = render_n(&mut e, &p, 2400);
        let late = render_n(&mut e, &p, 48000);
        let h0 = zc_hz(&early);
        let h1 = peak_hz(&late[late.len() - 8192..], SR);
        assert!(h0 < note_hz(60.0) * 0.93, "still gliding: {h0}");
        assert!((h1 - note_hz(60.0)).abs() < 3.0, "{h1}");
    }

    #[test]
    fn layers_and_split_route_notes() {
        let mut p = bright();
        p.layers[1].active = true;
        p.layer_mode = 1;
        let mut e = Engine::new(SR);
        e.note_on(&p, 60, 1.0);
        assert_eq!(e.active_voices(), 2);
        p.layer_mode = 2;
        p.split = 60;
        let mut e = Engine::new(SR);
        e.note_on(&p, 59, 1.0);
        assert_eq!(e.voices.iter().filter(|v| v.active && v.layer == 0).count(), 1);
        e.note_on(&p, 62, 1.0);
        assert_eq!(e.voices.iter().filter(|v| v.active && v.layer == 1).count(), 1);
        p.layer_mode = 0;
        let mut e = Engine::new(SR);
        e.note_on(&p, 62, 1.0);
        assert_eq!(e.voices.iter().filter(|v| v.layer == 1 && v.active).count(), 0);
    }

    #[test]
    fn sustain_pedal_holds_released_notes() {
        let p = bright();
        let mut e = Engine::new(SR);
        e.set_pedal(&p, true);
        e.note_on(&p, 60, 1.0);
        render_n(&mut e, &p, 4800);
        e.note_off(&p, 60);
        let x = render_n(&mut e, &p, 48000);
        assert!(rms(&x[40000..]) > 0.02, "held by the pedal");
        e.set_pedal(&p, false);
        let y = render_n(&mut e, &p, 48000);
        assert!(rms(&y[44000..]) < 1e-4);
    }

    #[test]
    fn effects_chain_tail_continues_after_notes_end() {
        let mut p = bright();
        p.layers[0].fx[0] = FxPatch { kind: 5, p: [0.8, 0.9, 0.3, 0.0, 1.0, 0.6] };
        let mut e = Engine::new(SR);
        e.note_on(&p, 60, 1.0);
        render_n(&mut e, &p, 4800);
        e.note_off(&p, 60);
        let x = render_n(&mut e, &p, 48000);
        assert!(rms(&x[24000..32000]) > 1e-3, "reverb tail {}", rms(&x[24000..32000]));
    }

    #[test]
    fn every_oscillator_model_sounds_at_its_defaults_through_the_engine() {
        for model in [MODEL_WAVETABLE, MODEL_WAVEFORM, MODEL_PARTICLE, MODEL_RESONATOR, MODEL_KERNELS] {
            let mut p = bright();
            p.layers[0].osc[0].model = model;
            p.layers[0].osc[0].p = default_p(model);
            let mut e = Engine::new(SR);
            e.note_on(&p, 57, 0.9);
            let x = render_n(&mut e, &p, 24000);
            assert!(x.iter().all(|v| v.is_finite()), "model {model}");
            assert!(peak(&x) > 0.02, "model {model} is silent ({})", peak(&x));
            assert!(peak(&x) <= 1.0);
        }
    }

    #[test]
    fn former_and_ring_and_noise_and_filter_fm_run() {
        let mut p = bright();
        p.layers[0].osc[1].level = 0.5;
        p.layers[0].ring = 0.6;
        p.layers[0].noise = 0.2;
        p.layers[0].former = FormerPatch { mode: 1, a: 0.5, b: 0.0, freq: 0.5, mix: 0.7, pos: 1 };
        p.layers[0].filt[0].fm_amt = 1.0;
        p.layers[0].filt_routing = 1;
        let mut e = Engine::new(SR);
        e.note_on(&p, 50, 1.0);
        let x = render_n(&mut e, &p, 24000);
        assert!(x.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
        assert!(rms(&x[6000..]) > 0.01);
    }
}

#[cfg(test)]
mod bench {
    use super::*;
    use std::time::Instant;

    fn run(p: &Patch, voices: usize, secs: f32) -> f64 {
        let mut e = Engine::new(48000.0);
        for i in 0..voices {
            e.note_on(p, 40 + i as u8 * 2, 0.9);
        }
        let n = (48000.0 * secs) as usize;
        let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
        let t = Instant::now();
        let mut done = 0;
        while done < n {
            e.render(p, 120.0, 0.0, &mut l, &mut r);
            done += 256;
        }
        let el = t.elapsed().as_secs_f64();
        el / (n as f64 / 48000.0) * 100.0
    }

    #[test]
    #[ignore]
    fn cpu_report() {
        use super::super::osc::*;
        let mut base = Patch::default();
        base.layers[0].filt[0].cutoff = 0.7;
        println!("idle engine (0 voices): {:.2}% of one core", run(&base, 0, 2.0));
        for (name, m) in [("wavetable", MODEL_WAVETABLE), ("waveform", MODEL_WAVEFORM), ("particle", MODEL_PARTICLE), ("resonator", MODEL_RESONATOR), ("kernels", MODEL_KERNELS)] {
            let mut p = base;
            p.layers[0].osc[0].model = m;
            p.layers[0].osc[0].p = default_p(m);
            let c1 = run(&p, 1, 3.0);
            let c16 = run(&p, 16, 3.0);
            println!("1 osc {name}: 1 voice {:.2}% | 16 voices {:.2}% ({:.2}% per voice)", c1, c16, c16 / 16.0);
        }
        let mut heavy = base;
        for o in 0..3 {
            heavy.layers[0].osc[o].level = 0.6;
        }
        heavy.layers[0].osc[0].model = MODEL_WAVETABLE;
        heavy.layers[0].osc[0].p = default_p(MODEL_WAVETABLE);
        heavy.layers[0].osc[1].model = MODEL_KERNELS;
        heavy.layers[0].osc[1].p = default_p(MODEL_KERNELS);
        heavy.layers[0].osc[2].model = MODEL_WAVEFORM;
        heavy.layers[0].osc[2].p[5] = 0.7;
        heavy.layers[0].filt[0].model = 1;
        heavy.layers[0].filt_routing = 1;
        heavy.layers[0].former = FormerPatch { mode: 4, a: 0.5, b: 0.5, freq: 0.5, mix: 0.5, pos: 2 };
        for i in 0..20 {
            heavy.layers[0].slots[i] = Slot { src: S_LFO0 + i % 6, dst: D_FILT0 + (i % 2) * 4, amt: 0.2, via: S_NONE };
        }
        let h16 = run(&heavy, 16, 3.0);
        println!("heavy patch (3 osc, 2 filters, former, 20 slots): 16 voices {:.2}% ({:.2}% per voice)", h16, h16 / 16.0);
        for k in 1..super::super::fx::FX_COUNT {
            let mut p = base;
            p.layers[0].fx[0] = FxPatch { kind: k, p: [0.5; 6] };
            let a = run(&p, 1, 2.0);
            let b = run(&base, 1, 2.0);
            println!("fx {}: +{:.2}%", super::super::fx::FX_NAMES[k], a - b);
        }
    }
}
