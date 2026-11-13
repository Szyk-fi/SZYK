//! The audio side of POMPLEMOUSE: shared state the screen reads and writes, and the `Processor` that runs on the audio
//! thread. Per block it reads the controls, turns key edges, arpeggiator steps, pattern steps and pump clocks into
//! sample-timed events, renders the two layers' models between the events, and runs the effect chain: chorus /
//! flanger / phaser, tape echo, reverb, pump, master filter sweep and limiter. No allocation or locking happens here
//! (the bus buffer is written with `try_lock`).

use super::fx::*;
use super::model::*;
use super::params::*;
use super::seq::*;
use super::{m_boom, m_chorus, m_cube, m_duo, m_keys, m_ladder, m_pad, m_piano, m_pocket, m_scream, m_voco};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::clock::Transport;
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const SCRATCH: usize = 1024;
pub const SCOPE_N: usize = 256;
pub const CV_NAMES: [&str; 4] = ["Cutoff", "Sweep", "Echo Mix", "Pump Depth"];
pub const OUT_NAMES: [&str; 5] = ["Pomplemouse: Gate", "Pomplemouse: Pitch", "Pomplemouse: Envelope", "Pomplemouse: Pump", "Pomplemouse: Step"];
pub const OUT_IS_GATE: [bool; 5] = [true, false, false, false, true];

pub fn make_model(m: usize) -> Box<dyn Model> {
    match m {
        0 => Box::new(m_ladder::LadderMono::new()),
        1 => Box::new(m_chorus::ChorusPoly::new()),
        2 => Box::new(m_pad::PadPoly::new()),
        3 => Box::new(m_scream::Screamer::new()),
        4 => Box::new(m_cube::CubeMono::new()),
        5 => Box::new(m_duo::DuoCat::new()),
        6 => Box::new(m_keys::AnalogKeys::new()),
        7 => Box::new(m_voco::Voco::new()),
        8 => Box::new(m_pocket::Pocket::new()),
        9 => Box::new(m_boom::DrumMachine::new(false)),
        10 => Box::new(m_boom::DrumMachine::new(true)),
        _ => Box::new(m_piano::Piano::new()),
    }
}

pub struct Shared {
    pub vals: Vec<AtomicF32>,
    pub cv: Vec<Arc<AtomicF32>>,
    pub key_vel: Vec<AtomicU8>,
    pub bend: AtomicF32,
    pub wheel: AtomicF32,
    pub pedal: AtomicBool,
    pub transport: Arc<Transport>,
    pub mix_level: Arc<AtomicF32>,
    pub ext_mix_level: Arc<AtomicF32>,
    pub output: Arc<Mutex<Vec<f32>>>,
    pub jacks: crate::modbus::ModuleJacks,
    pub audio_in: AtomicUsize,
    // ---- telemetry for the screen
    pub peak: [AtomicF32; 2],
    pub voices: AtomicUsize,
    pub scope: Vec<AtomicU32>,
    pub cut: [AtomicF32; 2],
    pub env: [AtomicF32; 2],
    pub aux: [AtomicF32; 2],
    pub step: AtomicI32,
    pub arp_note: AtomicU8,
    pub reel: AtomicF32,
    pub echo_level: AtomicF32,
    pub duck: AtomicF32,
    pub lim_red: AtomicF32,
    pub lane_flash: [AtomicF32; 8],
    pub in_level: AtomicF32,
    pub flush: AtomicBool,
}

impl Shared {
    pub fn new(mods: &crate::modbus::ModBus, name: &str, output: Arc<Mutex<Vec<f32>>>, mix: (Arc<AtomicF32>, Arc<AtomicF32>), transport: Arc<Transport>) -> Shared {
        let jacks = crate::modbus::ModuleJacks::register(mods, name, crate::modbus::jack::ALL);
        let cv = CV_NAMES.iter().map(|n| mods.register(format!("{name}: {n}"))).collect();
        Shared {
            vals: defs().iter().map(|d| AtomicF32::new(d.def)).collect(),
            cv,
            key_vel: (0..128).map(|_| AtomicU8::new(0)).collect(),
            bend: AtomicF32::new(0.0),
            wheel: AtomicF32::new(0.0),
            pedal: AtomicBool::new(false),
            transport,
            mix_level: mix.0,
            ext_mix_level: mix.1,
            output,
            jacks,
            audio_in: AtomicUsize::new(NO_SOURCE),
            peak: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            voices: AtomicUsize::new(0),
            scope: (0..SCOPE_N).map(|_| AtomicU32::new(0)).collect(),
            cut: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            env: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            aux: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            step: AtomicI32::new(-1),
            arp_note: AtomicU8::new(0),
            reel: AtomicF32::new(0.0),
            echo_level: AtomicF32::new(0.0),
            duck: AtomicF32::new(0.0),
            lim_red: AtomicF32::new(0.0),
            lane_flash: std::array::from_fn(|_| AtomicF32::new(0.0)),
            in_level: AtomicF32::new(0.0),
            flush: AtomicBool::new(false),
        }
    }

    pub fn n(&self, i: usize) -> f32 {
        self.vals[i].get()
    }
    pub fn set(&self, i: usize, v: f32) {
        self.vals[i].set(v.clamp(0.0, 1.0));
    }
    pub fn models(&self) -> [usize; 2] {
        [pick_of(N_MODELS, self.n(G_MODEL_A)), pick_of(N_MODELS, self.n(G_MODEL_B))]
    }
    pub fn scope_at(&self, i: usize) -> f32 {
        f32::from_bits(self.scope[i % SCOPE_N].load(Ordering::Relaxed))
    }
    pub fn snapshot(&self) -> Vec<f32> {
        self.vals.iter().map(|v| v.get()).collect()
    }
}

pub struct Wiring {
    pub modbus: Arc<crate::modbus::ModBus>,
    pub bus: Arc<AudioBus>,
    pub src: [usize; 5],
}

/// Everything derived from the controls once per process call.
struct Pre {
    layers: usize,
    split: u8,
    models: [usize; 2],
    drum: [bool; 2],
    active: [bool; 2],
    gain: [[f32; 2]; 2],
    octave: i32,
    arp_on: bool,
    arp_mode: ArpMode,
    arp_octs: usize,
    arp_gate: f64,
    arp_spb: f64,
    arp_swing: f64,
    seq_on: bool,
    seq_spb: f64,
    seq_gate: f32,
    seq_swing: f64,
    seq_trans: i32,
    seq_mask: u8,
    pattern: Pattern,
    pump_kick: bool,
    pump_clock: bool,
    pump_depth: f32,
    pump_rel: f32,
    pump_curve: f32,
    pump_spb: f64,
    echo: EchoP,
    modp: ModP,
    rev_mix: f32,
    rev_size: f32,
    rev_damp: f32,
    sweep: f32,
    sweep_res: f32,
    master: f32,
    lim_drive: f32,
    vin: f32,
    bpm: f32,
    running: bool,
}

pub struct Processor {
    sh: Arc<Shared>,
    w: Wiring,
    jacks: crate::modbus::ModuleJacks,
    trig: crate::modbus::TrigNote,
    eng: [Vec<Box<dyn Model>>; 2],
    cur: [usize; 2],
    was_active: [bool; 2],
    arp: Arp,
    g_arp: Grid,
    g_seq: Grid,
    g_pump: Grid,
    q: Queue,
    abs: i64,
    fbeat: f64,
    seen: [u8; 128],
    mapped: [u8; 128],
    arp_was: bool,
    seq_was: bool,
    was_running: bool,
    prev_tied: bool,
    modfx: ModFx,
    echo: TapeEcho,
    rev: Reverb,
    pump: Pump,
    sweep: Sweep,
    lim: Limiter,
    echo_on: bool,
    rev_on: bool,
    buf: [[Vec<f32>; 2]; 2],
    reader: crate::apps::voice_kit::SourceReader,
    inbuf: Vec<f32>,
    #[cfg(test)]
    pub trace: Option<Vec<(i64, Kind)>>,
    sr: f32,
    master_prev: f32,
    ring: Vec<f32>,
    ring_w: usize,
    step_hold: u32,
    last_note: u8,
    gate_hold: u32,
    out_vals: [f32; 5],
}

const RING: usize = 4096;

impl Processor {
    pub fn new(sh: Arc<Shared>, w: Wiring) -> Processor {
        let jacks = sh.jacks.clone();
        let bus = Arc::clone(&w.bus);
        Processor {
            jacks,
            trig: crate::modbus::TrigNote::new(),
            eng: [(0..N_MODELS).map(make_model).collect(), (0..N_MODELS).map(make_model).collect()],
            cur: [0, 1],
            was_active: [false; 2],
            arp: Arp::new(),
            g_arp: Grid::default(),
            g_seq: Grid::default(),
            g_pump: Grid::default(),
            q: Queue::new(),
            abs: 0,
            fbeat: 0.0,
            seen: [0; 128],
            mapped: [0; 128],
            arp_was: false,
            seq_was: false,
            was_running: false,
            prev_tied: false,
            modfx: ModFx::new(),
            echo: TapeEcho::new(),
            rev: Reverb::new(),
            pump: Pump::new(),
            sweep: Sweep::new(),
            lim: Limiter::new(),
            echo_on: false,
            rev_on: false,
            buf: [[vec![0.0; SCRATCH], vec![0.0; SCRATCH]], [vec![0.0; SCRATCH], vec![0.0; SCRATCH]]],
            reader: crate::apps::voice_kit::SourceReader::new(bus),
            inbuf: Vec::with_capacity(crate::audio_bus::BUS_FRAMES),
            #[cfg(test)]
            trace: None,
            sr: 48_000.0,
            master_prev: 0.0,
            ring: vec![0.0; RING],
            ring_w: 0,
            step_hold: 0,
            last_note: 60,
            gate_hold: 0,
            out_vals: [0.0; 5],
            sh,
            w,
        }
    }

    pub fn model(&self, layer: usize) -> &dyn Model {
        self.eng[layer][self.cur[layer]].as_ref()
    }

    fn silence_all(&mut self) {
        for l in 0..2 {
            for m in self.eng[l].iter_mut() {
                m.all_off();
            }
        }
        self.q.clear();
        self.arp.clear();
        self.seen = [0; 128];
        self.modfx.clear();
        self.echo.clear();
        self.rev.clear();
        self.pump.clear();
        self.sweep.clear();
        self.lim.clear();
        self.prev_tied = false;
    }

    fn pre(&self, n: &[f32], snap_bpm: f32, running: bool, sr: f32) -> Pre {
        let r = |i: usize| real(i, n[i]);
        let layers = r(G_LAYERS) as usize;
        let models = [pick_of(N_MODELS, n[G_MODEL_A]), pick_of(N_MODELS, n[G_MODEL_B])];
        let drum = [MODELS[models[0]].arch == Arch::Drum, MODELS[models[1]].arch == Arch::Drum];
        let active = [true, layers != 0];
        let gain = {
            let mut g = [[0.0; 2]; 2];
            for l in 0..2 {
                let (lv, pn) = if l == 0 { (r(G_LEVEL_A), r(G_PAN_A)) } else { (r(G_LEVEL_B), r(G_PAN_B)) };
                let a = (pn + 1.0) * std::f32::consts::FRAC_PI_4;
                let base = lv * lv * 1.2;
                g[l] = [a.cos() * std::f32::consts::SQRT_2 * base, a.sin() * std::f32::consts::SQRT_2 * base];
            }
            g
        };
        let seq_on = r(S_ON) >= 0.5;
        let arp_mode = ArpMode::from_index(r(A_MODE) as usize);
        let spb_of = |i: usize| RATE_SPB[(r(i) as usize).min(5)];
        let pump_src = r(P_SRC) as usize;
        let sync = r(T_SYNC) as usize;
        let echo_time = if sync == 0 { r(T_TIME) } else { (ECHO_BEATS[sync.min(4)] * 60.0 / snap_bpm.max(30.0) as f64) as f32 };
        let heads = [1u32, 2, 4, 3, 5, 6, 7][(r(T_HEADS) as usize).min(6)];
        let seq_mask = match r(S_TARGET) as usize {
            0 => 1,
            1 => 2,
            _ => 3,
        };
        Pre {
            layers,
            split: r(G_SPLIT) as u8,
            models,
            drum,
            active,
            gain,
            octave: r(G_OCT) as i32 - 2,
            arp_on: arp_mode != ArpMode::Off,
            arp_mode,
            arp_octs: r(A_OCT) as usize + 1,
            arp_gate: r(A_GATE) as f64 / 100.0,
            arp_spb: spb_of(A_RATE),
            arp_swing: r(A_SWING) as f64 / 100.0,
            seq_on,
            seq_spb: spb_of(S_RATE),
            seq_gate: r(S_GATE) / 100.0,
            seq_swing: r(S_SWING) as f64 / 100.0,
            seq_trans: r(S_TRANS) as i32,
            seq_mask,
            pattern: Pattern::from_params(n),
            pump_kick: pump_src == 1 || pump_src == 3,
            pump_clock: pump_src == 2 || pump_src == 3,
            pump_depth: r(P_DEPTH),
            pump_rel: r(P_REL),
            pump_curve: r(P_CURVE),
            pump_spb: 1.0 / PUMP_BEATS[(r(P_DIV) as usize).min(2)],
            echo: EchoP { mix: r(T_MIX), time: echo_time.clamp(0.03, 1.2), fb: r(T_FB), tone: r(T_TONE), wow: r(T_WOW), drive: r(T_DRIVE), heads, sr },
            modp: ModP { kind: r(M_TYPE) as usize, rate: r(M_RATE), depth: r(M_DEPTH), fb: r(M_FB), mix: r(M_MIX), sr },
            rev_mix: r(R_MIX),
            rev_size: r(R_SIZE),
            rev_damp: r(R_DAMP),
            sweep: r(F_SWEEP),
            sweep_res: r(F_RES),
            master: r(G_MASTER),
            lim_drive: r(L_DRIVE),
            vin: r(V_IN),
            bpm: snap_bpm,
            running,
        }
    }

    /// Which layers a note goes to.
    fn route(&self, p: &Pre, note: u8, src: Src, for_off: bool) -> u8 {
        let mut mask: u8 = match p.layers {
            0 => 1,
            1 => 3,
            _ => {
                if note < p.split { 1 } else { 2 }
            }
        };
        let dm = u8::from(p.drum[0]) | (u8::from(p.drum[1]) << 1);
        match src {
            Src::Keys => {
                // while the pattern plays, the keys (and the arpeggio) go to the layers it does not play, and to a drum layer
                if p.seq_on && !for_off {
                    mask &= ((!p.seq_mask) & 3) | dm;
                }
            }
            Src::Seq => mask = p.seq_mask & !dm & if p.layers == 0 { 1 } else { 3 },
            Src::Drum => mask = p.seq_mask & dm & if p.layers == 0 { 1 } else { 3 },
        }
        mask
    }

    fn note_on(&mut self, p: &Pre, note: u8, vel: f32, legato: bool, accent: bool, src: Src) {
        let mask = self.route(p, note, src, false);
        for l in 0..2 {
            if mask >> l & 1 != 0 && p.active[l] {
                self.eng[l][self.cur[l]].note_on(note, vel, legato, accent);
                if p.drum[l] && m_boom::lane_of(note) == 0 && p.pump_kick {
                    self.pump.trigger();
                }
            }
        }
        if !p.drum[0] || src != Src::Drum {
            self.last_note = note;
        }
        self.gate_hold = 0;
    }

    fn note_off(&mut self, p: &Pre, note: u8, src: Src) {
        let mask = self.route(p, note, src, true);
        for l in 0..2 {
            if mask >> l & 1 != 0 {
                self.eng[l][self.cur[l]].note_off(note);
            }
        }
    }

    /// Key edges from the screen and MIDI: the arpeggiator holds them, or they play straight away.
    fn keys(&mut self, p: &Pre) {
        let sh = Arc::clone(&self.sh);
        let mut shift_low: Option<u8> = None;
        for k in 0..128usize {
            let vel = sh.key_vel[k].load(Ordering::Relaxed);
            if vel > 0 && self.seen[k] == 0 {
                self.trig.played(k as u8);
                let drum_target = p.drum[0] || p.drum[1];
                let mapped = if drum_target && !p.arp_on { k as u8 } else { (k as i32 + 12 * p.octave).clamp(0, 127) as u8 };
                self.mapped[k] = mapped;
                if p.arp_on {
                    self.arp.key_on(mapped);
                } else {
                    let ev = Ev { at: self.abs, kind: Kind::On { note: mapped, vel: vel as f32 / 127.0, legato: false, accent: false, src: Src::Keys } };
                    self.q.push(ev);
                }
            } else if vel == 0 && self.seen[k] > 0 {
                let mapped = self.mapped[k];
                if p.arp_on {
                    self.arp.key_off(mapped);
                } else {
                    self.q.push(Ev { at: self.abs, kind: Kind::Off { note: mapped, src: Src::Keys } });
                }
            }
            self.seen[k] = vel;
            if vel > 0 && shift_low.is_none() {
                shift_low = Some(k as u8);
            }
        }
        let _ = shift_low;
    }

    fn handle(&mut self, p: &Pre, ev: Ev) {
        #[cfg(test)]
        if let Some(t) = self.trace.as_mut() {
            t.push((ev.at, ev.kind));
        }
        match ev.kind {
            Kind::On { note, vel, legato, accent, src } => self.note_on(p, note, vel, legato, accent, src),
            Kind::Off { note, src } => self.note_off(p, note, src),
            Kind::Pump => self.pump.trigger(),
            Kind::Step { idx } => {
                self.sh.step.store(idx as i32, Ordering::Relaxed);
                self.step_hold = (0.012 * self.sr) as u32;
            }
        }
    }

    /// Steps that start in this chunk become events.
    fn schedule(&mut self, p: &Pre, beat0: f64, frames: usize, epoch: u64) {
        let sr = self.sr as f64;
        let bps = p.bpm as f64 / 60.0 / sr;
        let fepoch = epoch;
        if p.arp_on {
            let step_len = sr * 60.0 / p.bpm as f64 / p.arp_spb;
            while let Some((_k, off)) = self.g_arp.poll(fepoch, beat0, bps, frames, p.arp_spb, p.arp_swing) {
                let at = self.abs + off as i64;
                if self.arp.is_empty() {
                    self.arp.reset();
                    continue;
                }
                let notes = self.arp.next(p.arp_mode, p.arp_octs);
                let gate = (step_len * p.arp_gate.clamp(0.05, 1.0)).max(2.0) as i64;
                for x in notes.as_slice() {
                    self.q.push(Ev { at, kind: Kind::On { note: *x, vel: 0.85, legato: false, accent: false, src: Src::Keys } });
                    self.q.push(Ev { at: at + gate, kind: Kind::Off { note: *x, src: Src::Keys } });
                    self.sh.arp_note.store(*x, Ordering::Relaxed);
                }
                self.q.push(Ev { at, kind: Kind::Step { idx: (self.arp.idx_hint() % 16) as u8 } });
            }
        } else {
            self.g_arp.reset();
        }
        if p.seq_on && p.running {
            let step_len = sr * 60.0 / p.bpm as f64 / p.seq_spb;
            let low = (0..128usize).find(|k| self.seen[*k] > 0).map(|k| k as i32 - 60).unwrap_or(0);
            while let Some((k, off)) = self.g_seq.poll(fepoch, beat0, bps, frames, p.seq_spb, p.seq_swing) {
                let at = self.abs + off as i64;
                let mut buf = [(0i64, Kind::Pump); 12];
                let (n, tied) = melodic_events(&p.pattern, k, step_len, p.seq_gate, p.seq_trans + low, self.prev_tied, &mut buf);
                self.prev_tied = tied;
                for (t, kind) in buf[..n].iter() {
                    self.q.push(Ev { at: at + *t, kind: *kind });
                }
                let (hits, nh) = drum_hits(&p.pattern, k);
                let acc_boost = p.pattern.acc;
                let _ = acc_boost;
                for (note, accent) in hits[..nh].iter() {
                    self.q.push(Ev { at, kind: Kind::On { note: *note, vel: if *accent { 1.0 } else { 0.8 }, legato: false, accent: *accent, src: Src::Drum } });
                }
            }
        } else {
            self.g_seq.reset();
        }
        if p.pump_clock && p.pump_depth > 0.0 {
            while let Some((_k, off)) = self.g_pump.poll(fepoch, beat0, bps, frames, p.pump_spb, 0.0) {
                self.q.push(Ev { at: self.abs + off as i64, kind: Kind::Pump });
            }
        } else {
            self.g_pump.reset();
        }
    }

    fn transitions(&mut self, p: &Pre) {
        // switching the arpeggiator on hands the held keys to it; switching it off lets them sound
        if p.arp_on != self.arp_was {
            if p.arp_on {
                for k in 0..128usize {
                    if self.seen[k] > 0 {
                        let m = self.mapped[k];
                        self.q.push(Ev { at: self.abs, kind: Kind::Off { note: m, src: Src::Keys } });
                        self.arp.key_on(m);
                    }
                }
            } else {
                self.arp.clear();
                for k in 0..128usize {
                    if self.seen[k] > 0 {
                        self.q.push(Ev { at: self.abs, kind: Kind::On { note: self.mapped[k], vel: self.seen[k] as f32 / 127.0, legato: false, accent: false, src: Src::Keys } });
                    }
                }
            }
            self.arp_was = p.arp_on;
        }
        self.arp.set_latch(p.arp_on && real(A_LATCH, self.sh.n(A_LATCH)) >= 0.5);
        // stopping the sequencer (or the transport) lets its notes go
        let seq_playing = p.seq_on && p.running;
        if self.seq_was && !seq_playing {
            let mut tmp = [(0u8, Src::Seq); 64];
            let mut n = 0;
            self.q.drain_offs(|note, src| {
                if n < 64 {
                    tmp[n] = (note, src);
                    n += 1;
                }
            });
            // every sequenced note is released, held ones too
            for (note, src) in tmp[..n].iter() {
                self.note_off(p, *note, *src);
            }
            for l in 0..2 {
                if !p.drum[l] {
                    self.eng[l][self.cur[l]].all_off();
                }
            }
            self.prev_tied = false;
        }
        self.seq_was = seq_playing;
    }
}

impl Arp {
    /// A small number for the screen: how far into the cycle the arpeggiator is.
    pub fn idx_hint(&self) -> usize {
        self.position()
    }
}

impl AudioProcessor for Processor {
    fn process(&mut self, out: &mut [f32], channels: usize, rate: f32) {
        out.fill(0.0);
        if channels == 0 || !rate.is_finite() || rate < 1000.0 {
            return;
        }
        self.sr = rate;
        let sh = Arc::clone(&self.sh);
        if sh.flush.swap(false, Ordering::Relaxed) {
            self.silence_all();
        }
        let frames = out.len() / channels;
        let snap = sh.transport.snap();
        let bpm = if snap.bpm.is_finite() { snap.bpm.clamp(30.0, 300.0) } else { 120.0 };
        let running = snap.running;
        // ---- controls, with the patched modulation added
        let mut n = [0.0f32; N_PARAMS];
        for (i, v) in n.iter_mut().enumerate() {
            *v = sh.vals[i].get();
        }
        let models = [pick_of(N_MODELS, n[G_MODEL_A]), pick_of(N_MODELS, n[G_MODEL_B])];
        for l in 0..2 {
            let slot = panel(l, MODELS[models[l]].cutoff);
            n[slot] = (n[slot] + sh.cv[0].get() * 0.5).clamp(0.0, 1.0);
        }
        n[F_SWEEP] = (n[F_SWEEP] + sh.cv[1].get() * 0.5).clamp(0.0, 1.0);
        n[T_MIX] = (n[T_MIX] + sh.cv[2].get() * 0.5).clamp(0.0, 1.0);
        n[P_DEPTH] = (n[P_DEPTH] + sh.cv[3].get() * 0.5).clamp(0.0, 1.0);
        let p = self.pre(&n, bpm, running, rate);
        // ---- models follow the picks
        for l in 0..2 {
            if models[l] != self.cur[l] {
                self.eng[l][self.cur[l]].all_off();
                self.cur[l] = models[l];
            }
            if !p.active[l] && self.was_active[l] {
                self.eng[l][self.cur[l]].all_off();
            }
            self.was_active[l] = p.active[l];
        }
        let bps = bpm as f64 / 60.0 / rate as f64;
        // the tempo grid: the transport's beat when it runs, a free-running one otherwise (the arpeggiator still plays)
        if !running && self.was_running {
            self.fbeat = 0.0;
        }
        self.was_running = running;
        let epoch = snap.epoch * 2 + u64::from(running);
        let bend = (sh.bend.get() + self.jacks.semitones() / 12.0 * 0.0).clamp(-1.0, 1.0);
        let bend_st = bend * 2.0 + self.jacks.semitones();
        // V/Oct and trig jacks
        let fired = self.jacks.poll_trig();
        for ev in self.trig.step(&self.jacks, fired, 0.0).into_iter().flatten() {
            match ev {
                crate::modbus::NoteEdge::On(nn) => self.q.push(Ev { at: self.abs, kind: Kind::On { note: nn, vel: 0.8, legato: false, accent: false, src: Src::Keys } }),
                crate::modbus::NoteEdge::Off(nn) => self.q.push(Ev { at: self.abs, kind: Kind::Off { note: nn, src: Src::Keys } }),
            };
        }
        self.keys(&p);
        self.transitions(&p);
        let pedal = sh.pedal.load(Ordering::Relaxed);
        for l in 0..2 {
            self.eng[l][self.cur[l]].pedal(pedal);
        }
        let (g0, g1) = self.jacks.level_span();
        let master = (sh.mix_level.get() + sh.ext_mix_level.get()).clamp(0.0, 2.0);
        let m_from = self.master_prev;
        self.master_prev = master;
        let ain = sh.audio_in.load(Ordering::Relaxed);
        let mut inb = std::mem::take(&mut self.inbuf);
        inb.clear();
        if ain != NO_SOURCE {
            inb.extend_from_slice(self.reader.read(ain));
        }
        let mut bus = sh.output.try_lock().ok();
        if let Some(b) = bus.as_mut() {
            b.clear();
        }
        let mut peak = [0.0f32; 2];
        let mut off = 0usize;
        let pump_on = p.pump_depth > 0.0 && (p.pump_kick || p.pump_clock);
        let master_gain = p.master * p.master * 2.0;
        let lim_gain = 1.0 + p.lim_drive * 2.5;
        let rev_ok = p.rev_mix > 0.0005;
        let echo_ok = p.echo.mix > 0.0005;
        if !rev_ok && self.rev_on {
            self.rev.clear();
        }
        if !echo_ok && self.echo_on {
            self.echo.clear();
        }
        self.rev_on = rev_ok;
        self.echo_on = echo_ok;
        self.rev.set_rate(rate);
        let mut in_peak = 0.0f32;
        while off < frames {
            let m = (frames - off).min(SCRATCH);
            // the voice input for this chunk (the bus block, read once)
            let inblock: &[f32] = &inb;
            let in_len = inblock.len();
            let in_copy_start = off.min(in_len);
            let _ = in_copy_start;
            // models get their controls and context for the chunk
            let beat0 = if running { snap.beat + off as f64 * bps } else { self.fbeat };
            let ctx = Ctx { sr: rate, bpm, bend_st, wheel: sh.wheel.get(), beat: beat0, running };
            for l in 0..2 {
                if p.active[l] {
                    let base = if l == 0 { PANEL_A } else { PANEL_B };
                    self.eng[l][self.cur[l]].set(&n[base..base + NP], &ctx);
                }
            }
            self.schedule(&p, beat0, m, epoch);
            let mut done = 0usize;
            while done < m {
                while let Some(ev) = self.q.pop_before(self.abs + done as i64 + 1) {
                    self.handle(&p, ev);
                }
                let next = self.q.next_at().map(|t| (t - self.abs).max(done as i64 + 1) as usize).unwrap_or(m).min(m);
                let until = next.max(done + 1).min(m);
                let seg = until - done;
                for l in 0..2 {
                    if p.active[l] {
                        let (bl, br) = {
                            let [a, b] = &mut self.buf[l];
                            (&mut a[done..until], &mut b[done..until])
                        };
                        let iseg: &[f32] = if in_len >= off + until { &inblock[off + done..off + until] } else { &[] };
                        self.eng[l][self.cur[l]].render(bl, br, iseg);
                    }
                }
                for i in 0..seg {
                    let gi = done + i;
                    let (mut a, mut b) = (0.0f32, 0.0f32);
                    for l in 0..2 {
                        if p.active[l] {
                            let (sl, sr_) = (self.buf[l][0][gi], self.buf[l][1][gi]);
                            a += sl * p.gain[l][0];
                            b += sr_ * p.gain[l][1];
                        }
                    }
                    let vi = if in_len > 0 { inblock[(off + gi).min(in_len - 1)] } else { 0.0 };
                    in_peak = in_peak.max(vi.abs());
                    let v = vi * p.vin * 2.0;
                    a += v;
                    b += v;
                    if p.modp.kind != 0 {
                        (a, b) = self.modfx.process(&p.modp, a, b);
                    }
                    if echo_ok {
                        let (el, er) = self.echo.process(&p.echo, a, b);
                        a += el;
                        b += er;
                    }
                    if rev_ok {
                        let (rl, rr) = self.rev.process(p.rev_size, p.rev_damp, a, b);
                        a += rl * p.rev_mix * 2.2;
                        b += rr * p.rev_mix * 2.2;
                    }
                    if pump_on {
                        let g = self.pump.gain(p.pump_depth, p.pump_rel, p.pump_curve, rate);
                        a *= g;
                        b *= g;
                    }
                    (a, b) = self.sweep.process(p.sweep, p.sweep_res, rate, a, b);
                    let t = (off + gi + 1) as f32 / frames as f32;
                    let jack = g0 + (g1 - g0) * t;
                    let mg = (m_from + (master - m_from) * t) * jack;
                    let (a, b) = self.lim.process(0.97, a * master_gain * lim_gain, b * master_gain * lim_gain);
                    let (a, b) = (if a.is_finite() { a } else { 0.0 }, if b.is_finite() { b } else { 0.0 });
                    let (oa, ob) = (a * mg, b * mg);
                    peak[0] = peak[0].max(oa.abs());
                    peak[1] = peak[1].max(ob.abs());
                    let frame = &mut out[(off + gi) * channels..(off + gi + 1) * channels];
                    if channels == 1 {
                        frame[0] = (oa + ob) * 0.5;
                    } else {
                        frame[0] = oa;
                        frame[1] = ob;
                    }
                    if let Some(bu) = bus.as_mut() {
                        bu.push((a + b) * 0.5 * jack);
                    }
                    self.ring[self.ring_w] = (a + b) * 0.5;
                    self.ring_w = (self.ring_w + 1) % RING;
                }
                done = until;
            }
            self.abs += m as i64;
            if !running {
                self.fbeat += m as f64 * bps;
            }
            off += m;
        }
        self.inbuf = inb;
        // ---- telemetry
        sh.peak[0].set(peak[0]);
        sh.peak[1].set(peak[1]);
        sh.in_level.set(in_peak);
        let mut voices = 0;
        for l in 0..2 {
            if p.active[l] {
                let m = self.eng[l][self.cur[l]].as_ref();
                voices += m.voices();
                let t = m.tel();
                sh.cut[l].set(t.cut);
                sh.env[l].set(t.env);
                sh.aux[l].set(t.aux);
            } else {
                sh.env[l].set(0.0);
            }
        }
        sh.voices.store(voices, Ordering::Relaxed);
        sh.reel.set(self.echo.reel);
        sh.echo_level.set(self.echo.level);
        sh.duck.set(self.pump.duck);
        sh.lim_red.set(self.lim.reduction);
        for l in 0..2 {
            if p.drum[l] && p.active[l] {
                // the drum model reports hit flashes through its aux (kick) only; the lanes are lit by the pattern
                sh.lane_flash[0].set(sh.aux[l].get());
            }
        }
        // a rising-edge aligned copy of the newest part of the output for the scope
        let start = (self.ring_w + RING - 1400) % RING;
        let mut best = 0usize;
        for k in 0..600usize {
            let a = self.ring[(start + k) % RING];
            let b = self.ring[(start + k + 1) % RING];
            if a <= 0.0 && b > 0.0 {
                best = k;
                break;
            }
        }
        for i in 0..SCOPE_N {
            let v = self.ring[(start + best + i * 4) % RING];
            sh.scope[i].store(v.to_bits(), Ordering::Relaxed);
        }
        // modulation outputs
        let holds = ((0.012 * rate) / frames.max(1) as f32).ceil().max(1.0) as u32;
        if self.step_hold > 0 {
            self.step_hold = self.step_hold.saturating_sub(frames as u32);
        }
        let any = voices > 0;
        if any {
            self.gate_hold = holds;
        } else {
            self.gate_hold = self.gate_hold.saturating_sub(1);
        }
        let env = sh.env[0].get().max(sh.env[1].get());
        self.out_vals = [if self.gate_hold > 0 { 1.0 } else { 0.0 }, ((self.last_note as f32 - 60.0) / 60.0).clamp(-1.0, 1.0), env.clamp(0.0, 1.0), self.pump.duck.clamp(0.0, 1.0), if self.step_hold > 0 { 1.0 } else { 0.0 }];
        for (i, v) in self.out_vals.iter().enumerate() {
            self.w.modbus.set_source(self.w.src[i], *v);
        }
        sh.transport.end_block(frames, rate);
    }
}
