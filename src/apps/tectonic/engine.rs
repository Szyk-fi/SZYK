//! Tectonic's sound: up to three note slots of oscillators (a morphing wavetable with a phase-modulation layer, three
//! PolyBLEP saws spread in pitch and across the stereo field, a sine sub an octave down) into a stereo ZDF ladder,
//! an optional formant "growl", an asymmetric drive stage and a DC blocker, then the weight stage: a Linkwitz-Riley
//! crossover that keeps everything below it mono, width only above it, and a limiter that never lets the output reach
//! full scale. The plates (`plates.rs`) move eight destinations; Pressure builds tension while it sounds and a quake
//! lets it go. Everything that changes slowly is worked out every `CTL` samples; the audio path allocates nothing.

use super::dsp::*;
use super::plates::{self, *};
use super::seq;

pub const SLOTS: usize = 3;
/// Samples between control updates (plates, coefficients). The counter runs across blocks, so the result does not
/// depend on how the host slices the audio.
pub const CTL: usize = 32;

pub const MODE_OFF: usize = 0;
pub const MODE_DRONE: usize = 1;
pub const MODE_PULSE: usize = 2;
pub const MODE_ARP: usize = 3;

/// What the engine is told each block, in its own units.
#[derive(Clone, Copy)]
pub struct Settings {
    pub pressure: f32,
    pub drift: f32,
    pub cutoff: f32,
    pub drive: f32,
    pub weight: f32,
    pub wave: f32,
    pub blend: f32,
    pub detune: f32,
    pub fm: f32,
    pub ratio: f32,
    pub reso: f32,
    pub env: f32,
    pub decay_ms: f32,
    pub slope24: bool,
    pub touch: f32,
    pub rate: f32,
    pub chaos: f32,
    pub per_note: bool,
    pub seed: u32,
    pub auto_quake: bool,
    /// Per-destination depths (`plates::D_*`), 0..1.
    pub moves: [f32; ND],
    pub root: f32,
    pub voices: usize,
    pub glide_ms: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub mode: usize,
    pub pattern: u32,
    pub density: f32,
    pub slides: f32,
    pub accents: f32,
    pub div: f32,
    pub bpm: f32,
    pub mono_hz: f32,
    pub width: f32,
    pub growl: f32,
    pub level: f32,
    /// The pad pressure above a light touch, 0..1.
    pub press: f32,
    pub running: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            pressure: 0.3,
            drift: 0.6,
            cutoff: 0.35,
            drive: 0.35,
            weight: 0.6,
            wave: 0.3,
            blend: 0.5,
            detune: 12.0,
            fm: 0.0,
            ratio: 1.0,
            reso: 0.35,
            env: 0.4,
            decay_ms: 400.0,
            slope24: true,
            touch: 0.5,
            rate: 1.0,
            chaos: 0.4,
            per_note: false,
            seed: 1,
            auto_quake: true,
            moves: [0.5; ND],
            root: 33.0,
            voices: 1,
            glide_ms: 60.0,
            attack_ms: 8.0,
            release_ms: 300.0,
            mode: MODE_OFF,
            pattern: 0,
            density: 0.7,
            slides: 0.3,
            accents: 0.3,
            div: 0.25,
            bpm: 120.0,
            mono_hz: 120.0,
            width: 0.6,
            growl: 0.0,
            level: 0.8,
            press: 0.0,
            running: false,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Slot {
    note: Option<f32>,
    pitch: f32,
    lvl: f32,
    wt: Morph,
    saws: [Saw; 3],
    sub: f32,
}

pub struct Engine {
    sr: f32,
    tables: &'static Tables,
    slots: [Slot; SLOTS],
    amp: f32,
    fenv: f32,
    accent: bool,
    gate: bool,
    ladders: [Ladder; 2],
    formant: [Svf; 3],
    fcoef: [SvfCoef; 3],
    xover: Crossover,
    xcoef: SvfCoef,
    x_hz: f32,
    dc: [DcBlock; 2],
    lim: Limiter,
    // control-rate state
    ctl_left: usize,
    g: f32,
    g_step: f32,
    k: f32,
    drive_in: f32,
    drive_post: f32,
    post_norm: f32,
    spread: f32,
    wave: f32,
    index: f32,
    sub_lvl: f32,
    width: f32,
    // evolution
    pub t: f64,
    pub plates: [f32; plates::N],
    pub dests: [f32; ND],
    pub tension: f32,
    pub quake: f32,
    qpitch: f32,
    quakes_seen: u32,
    pub cutoff_hz: f32,
    // the sequencer
    seq_pos: f64,
    pub step: usize,
    seq_note: Option<f32>,
    seq_gate_left: f64,
    seq_slide: bool,
    arp_ix: usize,
    was_running: bool,
    // the notes asked for this block, in the order they were pressed (newest last)
    want: [f32; SLOTS],
    n_want: usize,
    pub peak: f32,
    pub limit_gain: f32,
}

/// Semitones above the root of scale degree `d` (may be negative or past the octave).
pub fn degree(scale: &[i32], d: i32) -> f32 {
    let n = scale.len().max(1) as i32;
    let oct = d.div_euclid(n);
    (oct * 12 + scale[d.rem_euclid(n) as usize]) as f32
}

impl Engine {
    pub fn new(sr: f32) -> Engine {
        plates::warm();
        let tables = tables();
        let mut e = Engine {
            sr,
            tables,
            slots: [Slot::default(); SLOTS],
            amp: 0.0,
            fenv: 0.0,
            accent: false,
            gate: false,
            ladders: [Ladder::default(); 2],
            formant: [Svf::default(); 3],
            fcoef: [SvfCoef::default(); 3],
            xover: Crossover::default(),
            xcoef: SvfCoef::new(120.0, std::f32::consts::FRAC_1_SQRT_2, sr),
            x_hz: 120.0,
            dc: [DcBlock::default(); 2],
            lim: Limiter::default(),
            ctl_left: 0,
            g: 0.1,
            g_step: 0.0,
            k: 0.0,
            drive_in: 1.0,
            drive_post: 1.0,
            post_norm: 1.0,
            spread: 1.0,
            wave: 0.3,
            index: 0.0,
            sub_lvl: 0.5,
            width: 1.0,
            t: 0.0,
            plates: [0.0; plates::N],
            dests: [0.0; ND],
            tension: 0.0,
            quake: 0.0,
            qpitch: 0.0,
            quakes_seen: 0,
            cutoff_hz: 500.0,
            seq_pos: 0.0,
            step: 0,
            seq_note: None,
            seq_gate_left: 0.0,
            seq_slide: false,
            arp_ix: 0,
            was_running: false,
            want: [0.0; SLOTS],
            n_want: 0,
            peak: 0.0,
            limit_gain: 1.0,
        };
        e.plates = plates::at(0.0, 1);
        e
    }

    pub fn set_rate(&mut self, sr: f32) {
        self.sr = sr;
        self.x_hz = 0.0;
    }

    /// Lets the built-up tension go: a sudden opening of the filter, a burst of drive and a dive in pitch that all
    /// decay. The bigger the tension, the bigger the quake; tension starts again from nothing.
    pub fn quake_now(&mut self) {
        let m = 0.35 + 0.65 * self.tension;
        self.quake = self.quake.max(m);
        self.qpitch = self.qpitch.max(m);
        self.tension = 0.0;
        self.quakes_seen = self.quakes_seen.wrapping_add(1);
    }

    pub fn quakes(&self) -> u32 {
        self.quakes_seen
    }

    /// Moves the evolution clock (the platter scrubbing it), seconds either way.
    pub fn scrub(&mut self, secs: f64) {
        if secs.is_finite() {
            self.t = (self.t + secs).max(0.0);
        }
    }

    pub fn sounding(&self) -> bool {
        self.gate || self.amp > 1e-4
    }

    /// The pitch of the newest note slot (for the screen), or None.
    pub fn note(&self) -> Option<f32> {
        self.slots.iter().filter_map(|s| s.note.map(|_| s.pitch)).next()
    }

    fn trigger(&mut self, s: &Settings, accent: bool, from_silence: bool) {
        if from_silence && s.per_note {
            self.t = 0.0;
        }
        self.fenv = if accent { 1.5 } else { 1.0 };
        self.accent = accent;
    }

    /// Hands the wanted notes to the slots: mono glides one slot, paraphonic keeps a note where it already sounds.
    fn assign(&mut self, s: &Settings, notes: &[f32]) {
        let v = s.voices.clamp(1, SLOTS);
        let n = notes.len().min(v);
        let notes = &notes[notes.len() - n..];
        if v == 1 {
            match notes.last() {
                Some(&p) => {
                    let sl = &mut self.slots[0];
                    // from silence the note starts on its pitch; from another note it glides (legato)
                    if (sl.note.is_none() && sl.lvl < 1e-3) || s.glide_ms <= 0.0 {
                        sl.pitch = p;
                    }
                    sl.note = Some(p);
                }
                None => self.slots[0].note = None,
            }
            for sl in self.slots[1..].iter_mut() {
                sl.note = None;
            }
        } else {
            for sl in self.slots.iter_mut() {
                if let Some(p) = sl.note {
                    if !notes.iter().any(|q| (q - p).abs() < 1e-3) {
                        sl.note = None;
                    }
                }
            }
            for &p in notes {
                if self.slots.iter().any(|sl| sl.note.map_or(false, |q| (q - p).abs() < 1e-3)) {
                    continue;
                }
                if let Some(sl) = self.slots.iter_mut().find(|sl| sl.note.is_none()) {
                    sl.note = Some(p);
                    sl.pitch = p;
                }
            }
        }
        self.gate = !notes.is_empty();
    }

    /// The notes held (pads and routed notes, oldest first) for this block. A new note re-strikes the envelopes only
    /// when nothing was sounding: legato otherwise.
    pub fn notes(&mut self, held: &[f32]) {
        let n = held.len().min(SLOTS);
        self.n_want = n;
        self.want[..n].copy_from_slice(&held[held.len() - n..]);
    }

    fn step_len(&self, s: &Settings) -> f64 {
        (60.0 / s.bpm.clamp(20.0, 300.0) as f64) * s.div as f64 * self.sr as f64
    }

    /// The sequencer's per-sample clock: a new step plays its gate, slide and accent.
    fn seq_tick(&mut self, s: &Settings, scale: &[i32]) {
        let len = self.step_len(s);
        if self.seq_pos <= 0.0 {
            let st = seq::step(s.pattern, self.step, s.density, s.slides, s.accents, scale.len());
            if st.gate {
                let note = if s.mode == MODE_ARP {
                    if self.n_want == 0 {
                        None
                    } else {
                        let mut sorted = self.want;
                        sorted[..self.n_want].sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                        let p = sorted[self.arp_ix % self.n_want];
                        self.arp_ix = self.arp_ix.wrapping_add(1);
                        Some(p)
                    }
                } else {
                    let base = if self.n_want > 0 { self.want[self.n_want - 1] } else { s.root };
                    Some(base + degree(scale, st.degree))
                };
                if let Some(p) = note {
                    let tied = self.seq_slide && self.seq_note.is_some() && self.seq_gate_left > 0.0;
                    self.seq_note = Some(p);
                    if !tied {
                        let quiet = !self.gate && self.amp < 1e-3;
                        self.trigger(s, st.accent, quiet);
                        self.slots[0].pitch = p;
                    } else if st.accent {
                        self.fenv = self.fenv.max(1.2);
                    }
                    self.seq_gate_left = len * if st.slide { 1.05 } else { 0.55 };
                    self.seq_slide = st.slide;
                }
            }
            self.seq_pos += len;
            self.step = (self.step + 1) % seq::STEPS;
        }
        self.seq_pos -= 1.0;
        if self.seq_gate_left > 0.0 {
            self.seq_gate_left -= 1.0;
            if self.seq_gate_left <= 0.0 {
                self.seq_note = None;
            }
        }
    }

    fn control(&mut self, s: &Settings) {
        let sr = self.sr;
        self.t += s.rate as f64 * CTL as f64 / sr as f64;
        self.plates = plates::at(self.t, s.seed);
        self.dests = plates::destinations(&self.plates, s.chaos);
        let depth = s.drift * (1.0 + 0.5 * self.tension);
        let m = |d: usize, e: &Engine| e.dests[d] * s.moves[d] * depth;
        let tn = self.tension;
        let q = self.quake;
        // tension builds while it sounds
        if self.sounding() {
            self.tension = (self.tension + s.pressure * CTL as f32 / (20.0 * sr)).min(1.0);
            if s.auto_quake && self.tension >= 1.0 && s.pressure > 0.0 {
                self.quake_now();
            }
        }
        let qdec = (-(CTL as f32) / (1.5 * sr)).exp();
        let pdec = (-(CTL as f32) / (0.35 * sr)).exp();
        self.quake *= qdec;
        self.qpitch *= pdec;

        let pitch = self.note().unwrap_or(s.root);
        let oct = s.cutoff * 8.06 + 0.5 * (pitch - 36.0) / 12.0 + self.fenv * s.env * 5.0 + m(D_CUTOFF, self) * 3.0 + tn * 1.5 + q * 4.0 + s.press * s.touch * 2.0;
        let hz = (30.0 * 2f32.powf(oct)).clamp(20.0, 0.42 * sr);
        self.cutoff_hz = hz;
        let g_target = (std::f32::consts::PI * hz / sr).tan();
        self.g_step = (g_target - self.g) / CTL as f32;
        self.k = 4.0 * (s.reso + m(D_RESO, self) * 0.3 + tn * 0.15).clamp(0.0, 0.97);
        let drive_db = (s.drive * 24.0 + m(D_DRIVE, self) * 12.0 + tn * 9.0 + q * 12.0 + s.press * s.touch * 6.0).clamp(0.0, 36.0);
        self.drive_in = db(drive_db * 0.5);
        self.drive_post = db(drive_db * 0.5);
        self.post_norm = 1.0 / soft(0.6 * self.drive_post).max(0.3);
        self.spread = 2f32.powf((s.detune * (1.0 + m(D_SPREAD, self)) + tn * 10.0).max(0.0) / 1200.0);
        self.wave = (s.wave + m(D_WAVE, self) * 0.5).clamp(0.0, 1.0);
        self.index = s.fm * 3.0;
        self.sub_lvl = (s.weight * 0.8 + m(D_SUB, self) * 0.4 + q * 0.3).clamp(0.0, 1.0);
        self.width = ((s.width + m(D_WIDTH, self) * 0.5).clamp(0.0, 1.0)) * 2.0;
        if (s.mono_hz - self.x_hz).abs() > 0.5 {
            self.x_hz = s.mono_hz;
            self.xcoef = SvfCoef::new(s.mono_hz, std::f32::consts::FRAC_1_SQRT_2, sr);
        }
        if s.growl > 0.0 {
            // vowels from "u" through "o" to "a" (Peterson & Barney male averages, rounded)
            let v = (0.5 + 0.5 * (self.dests[D_VOWEL] * s.moves[D_VOWEL].max(0.3) * s.drift.max(0.3) + q)).clamp(0.0, 1.0);
            let f1 = 300.0 + 430.0 * v;
            let f2 = 870.0 + 220.0 * v;
            let f3 = 2240.0 + 300.0 * v;
            self.fcoef = [SvfCoef::new(f1, 8.0, sr), SvfCoef::new(f2, 9.0, sr), SvfCoef::new(f3, 10.0, sr)];
        }
    }

    /// One block, interleaved by `channels`. `scale` is the scale's semitones; `held` the notes in press order.
    pub fn render(&mut self, out: &mut [f32], channels: usize, s: &Settings, scale: &[i32]) {
        let sr = self.sr;
        let ch = channels.max(1);
        // what plays: the pads and keys, or the drone, the pattern or the arpeggio while running
        let seq_on = s.running && (s.mode == MODE_PULSE || s.mode == MODE_ARP);
        if s.running && !self.was_running && seq_on {
            self.seq_pos = 0.0;
            self.step = 0;
        }
        if !seq_on {
            self.seq_note = None;
            self.seq_gate_left = 0.0;
        }
        self.was_running = s.running;
        if !seq_on {
            let mut notes = [0.0f32; SLOTS];
            let mut n = self.n_want;
            notes[..n].copy_from_slice(&self.want[..n]);
            if n == 0 && s.running && s.mode == MODE_DRONE {
                notes[0] = s.root;
                n = 1;
            }
            let was = self.gate;
            let quiet = !was && self.amp < 1e-3;
            self.assign(s, &notes[..n]);
            if self.gate && !was {
                self.trigger(s, false, quiet);
            }
        }
        let att = 1.0 / (s.attack_ms.max(0.5) * 0.001 * sr);
        let rel = (-1.0 / (s.release_ms.max(1.0) * 0.001 * sr)).exp();
        let fdec = (-1.0 / (s.decay_ms.max(5.0) * 0.001 * sr * if self.accent { 0.6 } else { 1.0 })).exp();
        let glide = if s.glide_ms > 0.0 { 1.0 - (-1.0 / (s.glide_ms * 0.001 * sr)).exp() } else { 1.0 };
        let slide_glide = 1.0 - (-1.0 / (0.06 * sr)).exp();
        let lvl_c = 1.0 - (-1.0 / (0.004 * sr)).exp();
        let dcr = 1.0 - 2.0 * std::f32::consts::PI * 10.0 / sr;
        let lim_rel = (-1.0 / (0.12 * sr)).exp();
        let mut peak = 0.0f32;
        for frame in out.chunks_mut(ch) {
            if seq_on {
                self.seq_tick(s, scale);
                // the pattern is monophonic; the step itself struck the envelopes and set the pitch
                self.slots[0].note = self.seq_note;
                for sl in self.slots[1..].iter_mut() {
                    sl.note = None;
                }
                self.gate = self.seq_note.is_some();
            }
            if self.ctl_left == 0 {
                self.control(s);
                self.ctl_left = CTL;
            }
            self.ctl_left -= 1;
            self.g += self.g_step;

            // the envelopes
            if self.gate {
                self.amp = (self.amp + att).min(1.0);
            } else {
                self.amp *= rel;
            }
            self.fenv *= fdec;
            let gl = if seq_on { if self.seq_slide { slide_glide } else { 1.0 } } else { glide };

            // the oscillators
            let (mut l, mut r, mut sub) = (0.0f32, 0.0f32, 0.0f32);
            let qp = -12.0 * self.qpitch;
            let active = self.slots.iter().filter(|x| x.note.is_some()).count().max(1) as f32;
            let norm = 1.0 / active.sqrt();
            for sl in self.slots.iter_mut() {
                let target_lvl = if sl.note.is_some() { 1.0 } else { 0.0 };
                sl.lvl += (target_lvl - sl.lvl) * lvl_c;
                if sl.lvl < 1e-5 && sl.note.is_none() {
                    continue;
                }
                if let Some(p) = sl.note {
                    sl.pitch += (p - sl.pitch) * gl;
                }
                let f = 440.0 * 2f32.powf((sl.pitch + qp - 69.0) / 12.0);
                let dt = (f / sr).min(0.45);
                let w = sl.wt.tick(self.tables, dt, self.wave, self.index, s.ratio);
                let c = sl.saws[0].tick(dt);
                let up = sl.saws[1].tick(dt * self.spread);
                let dn = sl.saws[2].tick(dt / self.spread);
                let b = s.blend;
                let k = sl.lvl * norm;
                l += k * ((1.0 - b) * w + b * (0.45 * c + 0.55 * up));
                r += k * ((1.0 - b) * w + b * (0.45 * c + 0.55 * dn));
                sub += k * (sl.sub * std::f32::consts::TAU).sin();
                sl.sub += dt * 0.5;
                sl.sub -= sl.sub.floor();
            }

            // the ladder, stereo, one set of coefficients
            let (a12, a24) = self.ladders[0].tick(l * 0.5, self.g, self.k, self.drive_in);
            let (b12, b24) = self.ladders[1].tick(r * 0.5, self.g, self.k, self.drive_in);
            let (mut yl, mut yr) = if s.slope24 { (a24, b24) } else { (a12, b12) };
            if s.growl > 0.0 {
                let m = 0.5 * (yl + yr);
                let g = 0.6 * self.formant[0].tick(m, &self.fcoef[0]).1 + 0.45 * self.formant[1].tick(m, &self.fcoef[1]).1 + 0.25 * self.formant[2].tick(m, &self.fcoef[2]).1;
                yl += s.growl * 2.5 * g;
                yr += s.growl * 2.5 * g;
            }
            // asymmetric drive, then the DC it makes taken away
            let bias = 0.15;
            let sb = soft(bias);
            yl = (soft(yl * self.drive_post + bias) - sb) * self.post_norm;
            yr = (soft(yr * self.drive_post + bias) - sb) * self.post_norm;
            yl = self.dc[0].tick(yl, dcr);
            yr = self.dc[1].tick(yr, dcr);
            // the sub joins clean, after the filter and the drive
            let sv = sub * self.sub_lvl * 0.7;
            let amp = self.amp * if self.accent { 1.0 + 0.3 * (self.fenv / 1.5).min(1.0) } else { 1.0 };
            yl = (yl + sv) * amp;
            yr = (yr + sv) * amp;
            // weight: mono below the crossover, width above it
            let (low, hl, hr) = self.xover.tick(yl, yr, &self.xcoef);
            let mh = 0.5 * (hl + hr);
            let sh = 0.5 * (hl - hr) * self.width;
            let (ol, or, g) = self.lim.tick((low + mh + sh) * s.level, (low + mh - sh) * s.level, lim_rel);
            self.limit_gain = g;
            peak = peak.max(ol.abs()).max(or.abs());
            frame[0] = ol;
            if ch > 1 {
                frame[1] = or;
                for x in frame[2..].iter_mut() {
                    *x = 0.5 * (ol + or);
                }
            }
        }
        self.peak = peak;
    }
}
