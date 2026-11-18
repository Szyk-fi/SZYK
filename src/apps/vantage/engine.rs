//! The audio thread's side of Vantage: the link to the screen thread (`Shared`, atomics only), the performance logic
//! (two hands to pitch, level, timbre, space, chords and an arpeggio) and the engine that renders it.
//!
//! Real-time rules: nothing here allocates, locks or blocks after `Engine::new`. The screen thread writes the hands
//! and settings into atomics; the engine reads them once per 64 frames. A watchdog (`STALE_S`) treats the hands as
//! gone when the screen thread stops publishing, so a stalled UI can never leave a note stuck on.

use super::dsp::*;
use super::model::*;
use crate::apps::voice_kit::Table;
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering::Relaxed};

pub const MAXB: usize = 256;
pub const NV: usize = 4;
/// The screen thread must publish at least this often; if it does not, the hands count as gone.
pub const STALE_S: f32 = 0.35;
/// A fresh sensor, never read, never reports a note below this closeness.
pub const NOTE_FLOOR_AMP: f32 = 0.02;

/// What the audio thread tells the screen.
pub struct Out {
    pub level: AtomicF32,
    pub bands: [AtomicF32; 8],
    /// The MIDI note each voice sounds (-1 = none).
    pub notes: [AtomicI32; NV],
    /// Each voice's level 0..1.
    pub amps: [AtomicF32; NV],
    /// The pitch each hand asks for (semitones; for the picture), and whether the hand is present.
    pub semis: [AtomicF32; 2],
    pub hand_v: [AtomicF32; 2],
    pub present: [AtomicBool; 2],
    pub latched: AtomicBool,
    pub stale: AtomicBool,
    pub arp_step: AtomicU32,
    pub bright: AtomicF32,
    pub space: AtomicF32,
}

/// The link between the screen thread and the audio thread.
pub struct Shared {
    pub t: Table<NP>,
    /// The hands as the screen thread publishes them (sensors, mouse hands), 0..1, raw.
    pub hands: [AtomicF32; 2],
    /// Counts the screen thread's ticks: the watchdog's heartbeat.
    pub beat: AtomicU32,
    /// The note of a held pad (-1 = none), and of a held MIDI key.
    pub pad: AtomicI32,
    pub key: AtomicI32,
    pub stick: [AtomicF32; 2],
    pub bend: AtomicF32,
    /// Counts presses of "let go of the latch".
    pub release: AtomicU32,
    /// False while MIDI is disarmed: the hands and pads are not listened to.
    pub armed: AtomicBool,
    /// The Space and Brightness modulation inputs (-1..1), read by the audio callback.
    pub cv: [AtomicF32; 2],
    /// How open the hands are, 0..1 (0.5 when there is no depth data: no effect). Brightens the sound.
    pub open: AtomicF32,
    pub out: Out,
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            t: Table::new(&DEFS),
            hands: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            beat: AtomicU32::new(0),
            pad: AtomicI32::new(-1),
            key: AtomicI32::new(-1),
            stick: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            bend: AtomicF32::new(0.0),
            release: AtomicU32::new(0),
            armed: AtomicBool::new(true),
            cv: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            open: AtomicF32::new(0.5),
            out: Out {
                level: AtomicF32::new(0.0),
                bands: std::array::from_fn(|_| AtomicF32::new(0.0)),
                notes: std::array::from_fn(|_| AtomicI32::new(-1)),
                amps: std::array::from_fn(|_| AtomicF32::new(0.0)),
                semis: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
                hand_v: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
                present: [AtomicBool::new(false), AtomicBool::new(false)],
                latched: AtomicBool::new(false),
                stale: AtomicBool::new(false),
                arp_step: AtomicU32::new(0),
                bright: AtomicF32::new(0.5),
                space: AtomicF32::new(0.0),
            },
        }
    }
    pub fn get(&self, i: usize) -> i32 {
        self.t.get(i)
    }
    pub fn publish_hands(&self, h: [f32; 2]) {
        self.hands[0].set(sane(h[0]));
        self.hands[1].set(sane(h[1]));
    }
    pub fn heartbeat(&self) {
        self.beat.fetch_add(1, Relaxed);
    }
}

/// The settings as one block of plain numbers.
#[derive(Clone, Copy)]
pub struct Cfg {
    pub mode: i32,
    pub voice: i32,
    pub hand: usize,
    pub other: i32,
    pub scale: i32,
    pub root: i32,
    pub low: i32,
    pub range: i32,
    pub glide_s: f32,
    pub hold: bool,
    pub curve_p: Curve,
    pub curve_o: Curve,
    pub win: Window,
    pub bright: f32,
    pub vib: f32,
    pub echo: f32,
    pub space: f32,
    pub chord: i32,
    pub pattern: i32,
    pub rate: i32,
    pub bpm: i32,
    pub offset: i32,
}
impl Cfg {
    pub fn read(sh: &Shared) -> Cfg {
        let g = |i: usize| sh.t.get(i);
        Cfg {
            mode: g(P_MODE),
            voice: g(P_VOICE),
            hand: g(P_HAND).clamp(0, 1) as usize,
            other: g(P_OTHER),
            scale: g(P_SCALE),
            root: g(P_ROOT),
            low: g(P_LOW),
            range: g(P_RANGE),
            glide_s: GLIDES_MS[g(P_GLIDE).clamp(0, 9) as usize] * 0.001,
            hold: g(P_HOLD) != 0,
            curve_p: Curve::from_index(g(P_CURVE_P)),
            curve_o: Curve::from_index(g(P_CURVE_O)),
            win: Window::from_settings(g(P_FAR), g(P_NEAR)),
            bright: g(P_BRIGHT) as f32 / 10.0,
            vib: g(P_VIB) as f32 / 10.0,
            echo: g(P_ECHO) as f32 / 10.0,
            space: g(P_SPACE) as f32 / 10.0,
            chord: g(P_CHORD),
            pattern: g(P_PATTERN),
            rate: g(P_RATE),
            bpm: g(P_BPM),
            offset: g(P_OFFSET),
        }
    }
}

/// What the player is doing, once per control tick, before the mode turns it into voices.
#[derive(Clone, Copy, Default)]
struct Perf {
    on: bool,
    root: f32,
    on2: bool,
    root2: f32,
    amp: f32,
    bright: f32,
    space: f32,
    vib: f32,
    speed: f32,
    spread: bool,
    from_key: bool,
}

pub struct Engine {
    sr: f32,
    hands: [HandTrack; 2],
    held: [Option<i32>; 2],
    voices: [Voice; NV],
    plan: [Plan; NV],
    last_round: [i32; NV],
    mask: ScaleMask,
    mask_key: (i32, i32),
    latch: Option<Perf>,
    last_release: u32,
    latch_off: bool,
    last_beat: u32,
    stale_s: f32,
    // the arpeggio
    arp_left: f32,
    arp_step: u32,
    arp_rng: u32,
    arp_gate: [f32; 2],
    arp_cur: [f32; 2],
    arp_voice: usize,
    arp_root: i32,
    // smoothed controls
    bright: f32,
    space: f32,
    vib_env: f32,
    vib_depth: f32,
    vib_ph: f32,
    echo: Echo,
    rev: Reverb,
    meter: Meter,
    echo_lp: f32,
    // the picture's numbers
    shown_semis: [f32; 2],
    sounding: [Option<(u8, u8)>; NV],
    pub gate_cv: bool,
    pub voct_cv: f32,
    pub hand_cv: [f32; 2],
}

impl Engine {
    pub fn new(sr: f32) -> Box<Engine> {
        Box::new(Engine {
            sr,
            hands: [HandTrack::new(); 2],
            held: [None; 2],
            voices: std::array::from_fn(|i| Voice::new(0x1234_5671 + i as u32 * 7919)),
            plan: [Plan::default(); NV],
            last_round: [-1; NV],
            mask: ScaleMask::new(7, 0),
            mask_key: (-1, -1),
            latch: None,
            last_release: 0,
            latch_off: false,
            last_beat: 0,
            stale_s: 0.0,
            arp_left: 0.0,
            arp_step: 0,
            arp_rng: 0x2545_F491,
            arp_gate: [0.0; 2],
            arp_cur: [60.0; 2],
            arp_voice: 0,
            arp_root: -1,
            bright: 0.6,
            space: 0.0,
            vib_env: 0.0,
            vib_depth: 0.0,
            vib_ph: 0.0,
            echo: Echo::new(),
            rev: Reverb::new(sr),
            meter: Meter::new(sr),
            echo_lp: 0.0,
            shown_semis: [0.0; 2],
            sounding: [None; NV],
            gate_cv: false,
            voct_cv: 0.0,
            hand_cv: [0.0; 2],
        })
    }

    pub fn set_rate(&mut self, sr: f32) {
        if (sr - self.sr).abs() < 1.0 || !(8000.0..=200_000.0).contains(&sr) {
            return;
        }
        self.sr = sr;
        self.rev.set_rate(sr);
        self.meter.set_rate(sr);
        self.echo.clear();
    }

    /// Everything off, at once and quietly (STOP, PANIC, leaving the app).
    pub fn silence(&mut self) {
        for v in self.voices.iter_mut() {
            v.clear();
        }
        self.latch = None;
        self.hands = [HandTrack::new(); 2];
        self.plan = [Plan::default(); NV];
        self.arp_gate = [0.0; 2];
        self.echo.clear();
        self.rev.clear();
        self.sounding = [None; NV];
    }

    /// The notes each voice is sounding now, as MIDI note and velocity (for the note bus).
    pub fn sounding(&self) -> &[Option<(u8, u8)>; NV] {
        &self.sounding
    }
    pub fn sample_rate(&self) -> f32 {
        self.sr
    }

    fn refresh_mask(&mut self, cfg: &Cfg) {
        if self.mask_key != (cfg.scale, cfg.root) {
            self.mask = ScaleMask::new(cfg.scale, cfg.root);
            self.mask_key = (cfg.scale, cfg.root);
            self.held = [None; 2];
        }
    }

    /// One control tick of `dt` seconds: the hands in, the plan for each voice out.
    fn control(&mut self, sh: &Shared, cfg: &Cfg, dt: f32) {
        self.refresh_mask(cfg);
        // the watchdog: a screen thread that stopped publishing means no hands
        let beat = sh.beat.load(Relaxed);
        if beat != self.last_beat {
            self.last_beat = beat;
            self.stale_s = 0.0;
        } else {
            self.stale_s = (self.stale_s + dt).min(60.0);
        }
        let stale = self.stale_s > STALE_S;
        let armed = sh.armed.load(Relaxed) && !stale;
        sh.out.stale.store(stale, Relaxed);
        let raw = [if armed { sh.hands[0].get() } else { 0.0 }, if armed { sh.hands[1].get() } else { 0.0 }];
        for i in 0..2 {
            self.hands[i].update(raw[i], dt, &cfg.win);
        }
        let pad = if armed { sh.pad.load(Relaxed) } else { -1 };
        let key = if armed { sh.key.load(Relaxed) } else { -1 };
        let rel = sh.release.load(Relaxed);
        if rel != self.last_release || !armed || !cfg.hold {
            // a release while a hand is still being followed (it is debounced for a moment) must not latch it again
            self.latch_off = rel != self.last_release || self.latch_off;
            self.last_release = rel;
            self.latch = None;
        }
        let bend = if armed { sh.stick[0].get() * 2.0 + sh.bend.get() * 2.0 } else { 0.0 };
        let stick_vib = if armed { sh.stick[1].get().max(0.0) * 0.6 } else { 0.0 };

        let (ph, oh) = (cfg.hand, 1 - cfg.hand);
        let (hp, ho) = (self.hands[ph], self.hands[oh]);
        let mut perf = Perf { amp: 1.0, bright: cfg.bright + sh.cv[1].get() * 0.5 + (sh.open.get().clamp(0.0, 1.0) - 0.5) * 0.5, space: cfg.space + sh.cv[0].get() * 0.5, vib: cfg.vib * 0.5 + stick_vib, speed: 1.0, ..Default::default() };

        // 1. where the pitch comes from: a hand, else a pad, else a MIDI key
        let mut shown = [0.0f32; 2];
        if cfg.mode == 1 {
            // DUET: each hand is its own voice (the left over the range, the right over it too, shifted up by OFFSET)
            for (i, root_out) in [(0usize, 0usize), (1, 1)] {
                let h = self.hands[i];
                let raw_s = pitch_of(h.v, if i == ph { cfg.curve_p } else { cfg.curve_o }, cfg.low, cfg.range) + if i == 1 { cfg.offset as f32 } else { 0.0 };
                shown[i] = raw_s;
                if h.present {
                    let q = if cfg.scale <= 0 { raw_s } else { quantise(&self.mask, raw_s, self.held[i]) as f32 };
                    if cfg.scale > 0 {
                        self.held[i] = Some(q as i32);
                    }
                    if root_out == 0 {
                        perf.on = true;
                        perf.root = q;
                    } else {
                        perf.on2 = true;
                        perf.root2 = q;
                    }
                }
            }
            if !perf.on && !perf.on2 {
                if pad >= 0 {
                    perf.on = true;
                    perf.root = pad as f32;
                    perf.from_key = true;
                } else if key >= 0 {
                    perf.on = true;
                    perf.root = key as f32;
                    perf.from_key = true;
                }
            }
        } else {
            let raw_s = pitch_of(hp.v, cfg.curve_p, cfg.low, cfg.range);
            shown[ph] = raw_s;
            if hp.present {
                let q = if cfg.scale <= 0 { raw_s } else { quantise(&self.mask, raw_s, self.held[0]) as f32 };
                if cfg.scale > 0 {
                    self.held[0] = Some(q as i32);
                }
                perf.on = true;
                perf.root = q;
            } else if pad >= 0 {
                perf.on = true;
                perf.root = pad as f32;
                perf.from_key = true;
                self.held[0] = None;
            } else if key >= 0 {
                perf.on = true;
                perf.root = key as f32;
                perf.from_key = true;
                self.held[0] = None;
            } else {
                self.held[0] = None;
            }
            // 2. what the other hand does
            let o = cfg.curve_o.apply(ho.v);
            let present = ho.present;
            match cfg.other {
                0 => perf.amp = if present { o.powf(1.2).max(0.02) } else if perf.from_key { 1.0 } else { 0.0 },
                1 => {
                    if present {
                        perf.bright = o;
                    }
                }
                2 => {
                    if present {
                        perf.amp = o.powf(1.2).max(0.02);
                        perf.bright = o;
                    } else if !perf.from_key {
                        perf.amp = 0.0;
                    }
                }
                3 => {
                    if present {
                        perf.space = o;
                    }
                }
                _ => {
                    if present {
                        perf.vib += o * 0.8;
                        perf.speed = motion_speed(o);
                        perf.spread = o > 0.5;
                    }
                }
            }
        }
        sh.out.semis[0].set(shown[0]);
        sh.out.semis[1].set(shown[1]);
        sh.out.hand_v[0].set(self.hands[0].v);
        sh.out.hand_v[1].set(self.hands[1].v);
        sh.out.present[0].store(self.hands[0].present, Relaxed);
        sh.out.present[1].store(self.hands[1].present, Relaxed);
        self.hand_cv = [self.hands[0].v, self.hands[1].v];

        // 3. latch: a performance that stays after the hands leave
        if cfg.hold {
            if perf.on || perf.on2 {
                if !self.latch_off {
                    self.latch = Some(perf);
                }
            } else {
                self.latch_off = false;
                if let Some(l) = self.latch {
                    perf = l;
                }
            }
        } else {
            self.latch_off = false;
        }
        sh.out.latched.store(cfg.hold && self.latch.is_some() && !(hp.present || ho.present || pad >= 0 || key >= 0), Relaxed);

        // 4. the voices
        for p in self.plan.iter_mut() {
            p.on = false;
            p.trig = false;
        }
        let amp = perf.amp.clamp(0.0, 1.0);
        match cfg.mode {
            0 => {
                if perf.on && amp > 0.0 {
                    self.plan_voice(0, perf.root + bend, amp, 0.0);
                }
            }
            1 => {
                if perf.on {
                    self.plan_voice(0, perf.root + bend, 0.85, -0.45);
                }
                if perf.on2 {
                    self.plan_voice(1, perf.root2 + bend, 0.85, 0.45);
                }
            }
            2 => {
                if perf.on && amp > 0.0 {
                    let root = perf.root.round() as i32;
                    let mut notes = [0i32; 4];
                    let n = chord_notes(&self.mask, cfg.scale, root, cfg.chord, perf.spread, &mut notes);
                    let comp = 1.0 / (n as f32).sqrt() * 1.15;
                    for (i, note) in notes.iter().take(n).enumerate() {
                        let pan = if n == 1 { 0.0 } else { (i as f32 / (n - 1) as f32 - 0.5) * 0.9 };
                        self.plan_voice(i, *note as f32 + bend, amp * comp, pan);
                    }
                }
            }
            _ => {
                self.plan_arp(cfg, &perf, amp, bend, dt);
            }
        }
        // the gates (percussive voices are struck again when the note changes)
        for i in 0..NV {
            let p = &mut self.plan[i];
            let r = if p.on { p.semis.round() as i32 } else { -1 };
            if p.on && r != self.last_round[i] && cfg.mode != 3 {
                p.trig = true;
            }
            self.last_round[i] = r;
        }

        // 5. the smoothed globals
        let k = 1.0 - (-dt / 0.03).exp();
        self.bright += (perf.bright.clamp(0.0, 1.0) - self.bright) * k;
        self.space += (perf.space.clamp(0.0, 1.0) - self.space) * k;
        let any_on = self.plan.iter().any(|p| p.on);
        let vib_target = if any_on { 1.0 } else { 0.0 };
        self.vib_env += (vib_target - self.vib_env) * (1.0 - (-dt / 0.4).exp());
        self.vib_depth = perf.vib.clamp(0.0, 1.0) * 0.6;
        sh.out.bright.set(self.bright);
        sh.out.space.set(self.space);
    }

    #[inline]
    fn plan_voice(&mut self, i: usize, semis: f32, amp: f32, pan: f32) {
        let p = &mut self.plan[i];
        p.on = true;
        p.semis = semis.clamp(0.0, 127.0);
        p.amp = amp;
        p.pan = pan;
    }

    fn plan_arp(&mut self, cfg: &Cfg, perf: &Perf, amp: f32, bend: f32, dt: f32) {
        let sr = self.sr;
        let m = dt * sr;
        if !perf.on || amp <= 0.0 {
            self.arp_left = 0.0;
            self.arp_gate = [0.0; 2];
            self.arp_step = 0;
            self.arp_root = -1;
            return;
        }
        let root = perf.root.round() as i32;
        let mut notes = [0i32; 8];
        let n = arp_notes(&self.mask, cfg.scale, root, cfg.chord, &mut notes);
        let step_s = arp_step_samples(cfg.bpm, cfg.rate, sr, perf.speed);
        if root != self.arp_root {
            // a new root: the pattern starts from its first note at once
            self.arp_root = root;
            self.arp_left = 0.0;
            self.arp_step = 0;
        }
        let mut struck = [false; 2];
        self.arp_left -= m;
        if self.arp_left <= 0.0 {
            self.arp_left = (self.arp_left + step_s).max(1.0);
            let idx = arp_index(cfg.pattern, self.arp_step, n, &mut self.arp_rng);
            self.arp_step = self.arp_step.wrapping_add(1);
            self.arp_voice = (self.arp_voice + 1) % 2;
            let v = self.arp_voice;
            self.arp_cur[v] = notes[idx] as f32;
            self.arp_gate[v] = step_s * 0.62;
            struck[v] = true;
        }
        for v in 0..2 {
            if self.arp_gate[v] > 0.0 {
                self.plan_voice(v, self.arp_cur[v] + bend, amp, if v == 0 { -0.25 } else { 0.25 });
                self.plan[v].trig = struck[v];
                self.arp_gate[v] -= m;
            }
        }
    }

    /// Renders `l.len()` frames (at most `MAXB`) of the sound the hands ask for, replacing the contents of `l` and `r`.
    pub fn run_block(&mut self, sh: &Shared, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        l[..n].fill(0.0);
        r[..n].fill(0.0);
        let cfg = Cfg::read(sh);
        let kind = Kind::from_index(cfg.voice);
        let sr = self.sr;
        let mut done = 0;
        let mut sl = [0.0f32; SUB];
        let mut sr_ = [0.0f32; SUB];
        let delay = ((60.0 / cfg.bpm.clamp(30, 300) as f32) * 0.75 * sr) as usize;
        let echo_mix = cfg.echo * 0.62;
        let rev_mix = (self.space * 0.9 + 0.0).clamp(0.0, 1.0);
        let lpk = (1.0 - (-TAU_F * 3200.0 / sr).exp()).clamp(0.001, 0.9);
        while done < n {
            let m = (n - done).min(SUB);
            self.control(sh, &cfg, m as f32 / sr);
            sl[..m].fill(0.0);
            sr_[..m].fill(0.0);
            let params = Params {
                sr,
                bright: self.bright,
                vib: self.vib_depth * self.vib_env,
                vib_ph: self.vib_ph,
                vib_step: 5.2 / sr,
                glide: cfg.glide_s,
            };
            for v in 0..NV {
                let plan = self.plan[v];
                self.voices[v].render(kind, &plan, &params, m, &mut sl[..m], &mut sr_[..m]);
            }
            self.vib_ph = (self.vib_ph + params.vib_step * m as f32).fract();
            for i in 0..m {
                let (dl, dr) = (sl[i], sr_[i]);
                let (el, er) = if echo_mix > 0.001 { self.echo.run(dl * 0.7, dr * 0.7, delay, 0.42, lpk) } else { self.echo.run(0.0, 0.0, delay, 0.0, lpk) };
                let (rl, rr) = if rev_mix > 0.002 { self.rev.run((dl + dr) * 0.5) } else { (0.0, 0.0) };
                let ol = dl + el * echo_mix + rl * rev_mix * 2.2;
                let or = dr + er * echo_mix + rr * rev_mix * 2.2;
                // the last stop: a soft clip so no setting can go past full scale
                let (ol, or) = (soft(ol), soft(or));
                l[done + i] = ol;
                r[done + i] = or;
                self.meter.run((ol + or) * 0.5);
            }
            done += m;
        }
        // numbers for the picture and the note bus
        for v in 0..NV {
            let vo = &self.voices[v];
            let live = vo.gate && vo.amp > NOTE_FLOOR_AMP;
            sh.out.notes[v].store(if live { vo.pitch.round().clamp(0.0, 127.0) as i32 } else { -1 }, Relaxed);
            sh.out.amps[v].set(vo.amp);
            self.sounding[v] = if live { Some((vo.pitch.round().clamp(0.0, 127.0) as u8, (40.0 + 87.0 * vo.amp.min(1.0)) as u8)) } else { None };
        }
        for i in 0..8 {
            sh.out.bands[i].set(self.meter.band[i]);
        }
        sh.out.level.set(self.meter.level);
        let live0 = self.voices[0].gate && self.voices[0].amp > NOTE_FLOOR_AMP;
        self.gate_cv = self.sounding.iter().any(|s| s.is_some());
        if live0 {
            self.voct_cv = ((self.voices[0].pitch - 60.0) / crate::modbus::VOCT_SEMITONES_PER_UNIT).clamp(-1.0, 1.0);
        }
        sh.out.arp_step.store(self.arp_step, Relaxed);
    }
}

const TAU_F: f32 = std::f32::consts::TAU;

/// A soft clip that is the identity near zero and holds the output under 1.
#[inline]
fn soft(x: f32) -> f32 {
    if x.abs() < 0.6 {
        x
    } else {
        let s = x.signum();
        let a = x.abs();
        s * (0.6 + 0.4 * ((a - 0.6) / 0.4).tanh())
    }
}
