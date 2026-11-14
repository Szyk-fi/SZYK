//! The patch (blocks and cables as data), its compile step (topological order, delays on feedback cables, one copy of
//! the voice sub-graph per voice) and the runner that swaps a freshly compiled graph in with a short crossfade.
//!
//! Compile runs off the audio thread and allocates everything. `Graph::render` and `Runner::render` allocate, lock and
//! free nothing: the old graph is handed back to the UI thread through `Handover`.
use super::blocks::*;
use super::model::expconv::Rises;
use super::model::rails::{RailState, Supply, V_REG};
use super::model::{Env, Grade, Part, PartKind, Wear};
use std::sync::{Arc, Mutex};

pub const MAX_BLOCKS: usize = 24;
pub const MAX_CABLES: usize = 64;
pub const MAX_VOICES: usize = 8;
/// The default cost budget in platform units; a voice costs the sum of its blocks, so a dear patch plays fewer notes.
pub const VOICE_BUDGET: f32 = 400.0;
/// The crossfade between two compiled graphs.
pub const FADE_FRAMES: usize = 480;
/// Digital full scale in volts (a single 5 V voice is a quarter of it).
pub const OUT_VOLTS: f32 = 20.0;
/// Supply current drawn per cost unit of a sounding voice (the platform unit of `Spec::cost`), amps.
pub const LOAD_PER_COST: f32 = 0.02;
/// What the unit draws with nothing playing, amps.
pub const IDLE_LOAD_A: f32 = 0.05;
/// Part slots per block that the screen can override (wear, new, replace, redraw); the last block of slots is the supply.
pub const PART_SLOTS: usize = 8;
pub const WEAR_SLOTS: usize = (MAX_BLOCKS + 1) * PART_SLOTS;
/// Mains frequency of the simulated unit (ripple is twice this).
pub const MAINS_HZ: f32 = 50.0;

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: Kind,
    pub knob: [f32; MAXK],
    /// the board of a wrapped BENCH block (`Kind::Board`)
    pub board: Option<Arc<super::discrete::Netlist>>,
}
/// The board a `Kind::Board` node plays: its own, or the first bench starter if it was added without one.
pub fn node_net(n: &Node) -> Option<Arc<super::discrete::Netlist>> {
    (n.kind == Kind::Board).then(|| n.board.clone().unwrap_or_else(|| Arc::new(super::discrete::starters::build(0))))
}
/// Builds the block of a node for unit `serial` (a wrapped board from its netlist, everything else by its kind).
pub fn make_node(n: &Node, serial: u32, path: u32) -> Box<dyn BlockImpl> {
    match node_net(n) {
        Some(net) => Box::new(super::discrete::BoardBlock::new(&net, serial, path)),
        None => make(n.kind, serial, path),
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cable {
    pub from: usize,
    pub out: usize,
    pub to: usize,
    pub inp: usize,
}
#[derive(Clone, Debug, Default)]
pub struct Patch {
    pub nodes: Vec<Node>,
    pub cables: Vec<Cable>,
    /// one voice only (a mono or duo patch costs one copy of the voice graph)
    pub mono: bool,
    /// which block knob each of the eight role controls moves
    pub pins: [Option<(usize, usize)>; 8],
}

impl Patch {
    pub fn add(&mut self, kind: Kind) -> usize {
        let mut knob = [0.5; MAXK];
        for (i, (_, d)) in spec(kind).knobs.iter().enumerate() {
            knob[i] = *d;
        }
        self.nodes.push(Node { kind, knob, board: None });
        self.nodes.len() - 1
    }
    pub fn wire(&mut self, from: usize, out: usize, to: usize, inp: usize) {
        self.cables.push(Cable { from, out, to, inp });
    }
    /// The default connections of inputs nothing is patched into (drawn dotted): the first KEYS block's outputs.
    pub fn normals(&self) -> Vec<Cable> {
        let Some(keys) = self.nodes.iter().position(|n| n.kind == Kind::Keys) else { return Vec::new() };
        let mut v = Vec::new();
        for (to, n) in self.nodes.iter().enumerate() {
            for (inp, j) in spec(n.kind).ins.iter().enumerate() {
                let out = match j.normal {
                    Normal::None => continue,
                    Normal::Pitch => 0,
                    Normal::Gate => 1,
                };
                if !self.cables.iter().any(|c| c.to == to && c.inp == inp) {
                    v.push(Cable { from: keys, out, to, inp });
                }
            }
        }
        v
    }
    /// The cost of one voice in platform units.
    pub fn voice_cost(&self) -> f32 {
        self.nodes.iter().map(|n| spec(n.kind)).filter(|s| !s.global).map(|s| s.cost).sum::<f32>().max(0.1)
    }
    pub fn voices_within(&self, budget: f32) -> usize {
        if self.mono {
            1
        } else {
            ((budget / self.voice_cost()) as usize).clamp(1, MAX_VOICES)
        }
    }
}

#[derive(Clone, Copy)]
struct Edge {
    src: usize,
    so: usize,
    delayed: bool,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Voice {
    pub note: u8,
    pub held: bool,
    pub vel: f32,
    pub age: u32,
    pub active: bool,
    tail: f32,
}

pub struct Render<'a> {
    pub env: &'a Env,
    pub th: &'a Rises,
    pub sr: f32,
    /// the digital level of the whole output
    pub level: f32,
    /// V/Oct input in semitones
    pub voct: f32,
    pub rail: f32,
    /// control updates per second
    pub ctrl_hz: f32,
    /// 0 ECO, 1 NORMAL, 2 HIGH (the level in force after the overload policy)
    pub quality: usize,
}

pub struct Graph {
    nb: usize,
    pub nv: usize,
    kinds: Vec<Kind>,
    global: Vec<bool>,
    ins: Vec<[Vec<Edge>; MAXI]>,
    order: Vec<usize>,
    units: Vec<Option<Box<dyn BlockImpl>>>,
    bufs: Vec<Buf>,
    pub knobs: Vec<[f32; MAXK]>,
    pub voices: Vec<Voice>,
    has_env: bool,
    out_node: Option<usize>,
    stamp: u32,
    ctrl_left: usize,
    voct: f32,
    pub serial: u32,
    trim: bool,
    /// the power supply of the unit: reservoir, regulator, mains
    pub supply: Supply,
    /// the rail as the blocks see it: the smoothed mean over nominal, the ripple on top
    rail_dc: f32,
    ripple_phase: f32,
    pub rail: RailState,
    pub load_a: f32,
    ctrl_dt: f32,
    part_seen: Vec<u32>,
}

const SUPPLY_ID: u32 = 0x5EED_0001;

/// The unit's power supply: a 1000 uF reservoir behind a regulator, on 50 Hz mains.
pub fn make_supply(serial: u32) -> Supply {
    let mut s = Supply::new(Grade::Standard, MAINS_HZ, serial, SUPPLY_ID);
    s.reservoir = Part::new(PartKind::CapElectro, Grade::Standard, 1000e-6, serial, SUPPLY_ID);
    s
}

/// The run order of a patch: every cable (the patched ones first, then the normalled ones), which of them close a loop
/// and so get the one-block delay, and the blocks in the order they run (sources first). The walk is depth-first over
/// each block's sources and starts at the blocks nothing listens to (OUT), so in a loop it is the cable that runs back
/// against the signal's way to the output that is delayed. The PATCH screen draws the same plan.
pub fn plan(patch: &Patch) -> (Vec<Cable>, Vec<bool>, Vec<usize>) {
    let nb = patch.nodes.len();
    let mut all: Vec<Cable> = patch.cables.clone();
    all.extend(patch.normals());
    let ok = |c: &Cable| c.from < nb && c.to < nb;
    let mut state = vec![0u8; nb];
    let mut delayed = vec![false; all.len()];
    let mut order = Vec::with_capacity(nb);
    fn visit(n: usize, all: &[Cable], nb: usize, state: &mut [u8], delayed: &mut [bool], order: &mut Vec<usize>) {
        state[n] = 1;
        for (e, c) in all.iter().enumerate() {
            if c.to != n || c.from >= nb {
                continue;
            }
            if state[c.from] == 1 {
                delayed[e] = true;
            } else if state[c.from] == 0 {
                visit(c.from, all, nb, state, delayed, order);
            }
        }
        state[n] = 2;
        order.push(n);
    }
    let sink = |n: usize| !all.iter().any(|c| ok(c) && c.from == n);
    for n in (0..nb).filter(|n| sink(*n)).chain(0..nb) {
        if state[n] == 0 {
            visit(n, &all, nb, &mut state, &mut delayed, &mut order);
        }
    }
    (all, delayed, order)
}

/// Compiles `patch` for unit `serial`. Everything is allocated here.
pub fn compile(patch: &Patch, serial: u32, budget: f32) -> Result<Box<Graph>, String> {
    let nb = patch.nodes.len();
    if nb > MAX_BLOCKS {
        return Err(format!("{nb} blocks, at most {MAX_BLOCKS}"));
    }
    if patch.cables.len() > MAX_CABLES {
        return Err(format!("{} cables, at most {MAX_CABLES}", patch.cables.len()));
    }
    for c in patch.cables.iter().chain(patch.normals().iter()) {
        if c.from >= nb || c.to >= nb {
            return Err("a cable goes to a block that does not exist".into());
        }
        if c.out >= spec(patch.nodes[c.from].kind).outs.len() || c.inp >= spec(patch.nodes[c.to].kind).ins.len() {
            return Err("a cable goes to a jack that does not exist".into());
        }
    }
    // a wrapped board that cannot run is refused here, in the words the BENCH uses, and never reaches the audio thread
    for n in &patch.nodes {
        if let Some(net) = node_net(n) {
            if let Err(f) = super::discrete::Board::compile(&net, serial, 0) {
                return Err(format!("BOARD: {}", f.words(&net)));
            }
        }
    }
    let (all, delayed, order) = plan(patch);
    let mut ins: Vec<[Vec<Edge>; MAXI]> = (0..nb).map(|_| std::array::from_fn(|_| Vec::new())).collect();
    for (e, c) in all.iter().enumerate() {
        ins[c.to][c.inp].push(Edge { src: c.from, so: c.out, delayed: delayed[e] });
    }
    let nv = patch.voices_within(budget);
    let kinds: Vec<Kind> = patch.nodes.iter().map(|n| n.kind).collect();
    let global: Vec<bool> = kinds.iter().map(|k| spec(*k).global).collect();
    let mut units: Vec<Option<Box<dyn BlockImpl>>> = Vec::with_capacity(nv * nb);
    for v in 0..nv {
        for b in 0..nb {
            units.push(if global[b] && v > 0 { None } else { Some(make_node(&patch.nodes[b], serial, (b as u32) << 8 | v as u32)) });
        }
    }
    Ok(Box::new(Graph {
        nb,
        nv,
        has_env: kinds.contains(&Kind::Adsr),
        out_node: kinds.iter().position(|k| *k == Kind::Out),
        kinds,
        global,
        ins,
        order,
        units,
        bufs: vec![[0.0; CHUNK]; nv * nb * MAXO],
        knobs: patch.nodes.iter().map(|n| n.knob).collect(),
        voices: vec![Voice::default(); nv],
        stamp: 0,
        ctrl_left: 0,
        voct: 0.0,
        serial,
        trim: false,
        supply: make_supply(serial),
        rail_dc: 1.0,
        ripple_phase: 0.0,
        rail: RailState::default(),
        load_a: IDLE_LOAD_A,
        ctrl_dt: 0.0025,
        part_seen: vec![0; WEAR_SLOTS],
    }))
}

impl Graph {
    pub fn blocks(&self) -> usize {
        self.nb
    }
    pub fn kind(&self, b: usize) -> Kind {
        self.kinds[b]
    }
    pub fn set_knob(&mut self, b: usize, k: usize, v: f32) {
        if b < self.nb && k < MAXK && v.is_finite() {
            self.knobs[b][k] = v.clamp(0.0, 1.0);
        }
    }
    /// The unit of block `b` in voice `v` (global blocks live in voice 0).
    pub fn unit(&self, v: usize, b: usize) -> Option<&dyn BlockImpl> {
        let v = if self.global[b] { 0 } else { v };
        self.units.get(v * self.nb + b).and_then(|u| u.as_deref())
    }
    pub fn unit_mut(&mut self, v: usize, b: usize) -> Option<&mut (dyn BlockImpl + '_)> {
        let v = if self.global[b] { 0 } else { v };
        let nb = self.nb;
        match self.units.get_mut(v * nb + b) {
            Some(Some(u)) => Some(&mut **u),
            _ => None,
        }
    }
    /// SERVICE: every block cancels the offset part of its error at the next control step.
    pub fn service(&mut self) {
        self.trim = true;
    }

    pub fn note_on(&mut self, note: u8, vel: f32) {
        self.stamp = self.stamp.wrapping_add(1);
        let i = self
            .voices
            .iter()
            .position(|v| v.held && v.note == note)
            .or_else(|| self.voices.iter().position(|v| !v.active))
            .unwrap_or_else(|| {
                (0..self.nv).filter(|k| !self.voices[*k].held).min_by_key(|k| self.voices[*k].age).unwrap_or_else(|| (0..self.nv).min_by_key(|k| self.voices[*k].age).unwrap_or(0))
            });
        if !self.voices[i].active {
            for b in 0..self.nb {
                if self.global[b] {
                    continue;
                }
                if let Some(u) = self.unit_mut(i, b) {
                    u.reset();
                }
            }
            self.ctrl_left = 0;
        }
        self.voices[i] = Voice { note, held: true, vel: vel.clamp(0.0, 1.0), age: self.stamp, active: true, tail: 0.0 };
    }
    pub fn note_off(&mut self, note: u8) {
        for v in self.voices.iter_mut() {
            if v.held && v.note == note {
                v.held = false;
            }
        }
    }
    /// DRAMA: the most worn capacitor and transistors of voice 0 and the supply's reservoir, as the failure models see them.
    pub fn drama_scan(&self, env: &Env) -> super::drama::Scan {
        use super::drama::{is_cap, Pick, Scan};
        let mut s = Scan::default();
        let key = |b: usize, i: usize| super::model::rng::unit01(super::model::rng::hash(env.serial, 0xD4A3 ^ ((b as u32) << 8) ^ i as u32, 7));
        for b in 0..self.nb {
            let Some(u) = self.unit(0, b) else { continue };
            for i in 0..u.part_count().min(PART_SLOTS) {
                let p = u.part(i);
                let k = p.spec.kind;
                if is_cap(k) || k == PartKind::Bjt {
                    let st = p.state(env, 0.0, V_REG);
                    let pick = Pick { block: b, slot: i, wear: p.wear_eff(env.age), value: st.value, esr: st.aux[0], key: key(b, i) };
                    if k == PartKind::Bjt {
                        s.offer_bjt(pick);
                    } else {
                        s.offer_cap(pick);
                    }
                }
            }
        }
        let r = &self.supply.reservoir;
        let st = r.state(env, 0.0, V_REG);
        s.supply = Some(Pick { block: MAX_BLOCKS, slot: 0, wear: r.wear_eff(env.age), value: st.value, esr: st.aux[0], key: 0.0 });
        s
    }

    pub fn all_off(&mut self) {
        for v in self.voices.iter_mut() {
            *v = Voice::default();
        }
    }
    /// Carries the held notes of the graph being replaced into this one.
    pub fn adopt(&mut self, old: &Graph) {
        for v in old.voices.iter().filter(|v| v.held) {
            self.note_on(v.note, v.vel);
        }
    }

    /// The supply at control rate: the load of the sounding voices sags the rail and lets ripple through.
    fn update_supply(&mut self, p: &Render, dt: f32) {
        let mut cost = 0.0;
        for b in 0..self.nb {
            let c = spec(self.kinds[b]).cost;
            if self.global[b] {
                cost += c;
            } else {
                cost += c * self.voices.iter().filter(|v| v.active).count() as f32;
            }
        }
        self.load_a = IDLE_LOAD_A + LOAD_PER_COST * cost;
        self.rail = self.supply.loaded(p.env, p.th.q1, self.load_a);
        let target = 1.0 - self.rail.sag_v / V_REG;
        // the rail follows its target with the reservoir's time constant, about 10 ms
        let k = 1.0 - (-dt / 0.010).exp();
        self.rail_dc += (target - self.rail_dc) * k;
    }

    fn update_all(&mut self, p: &Render) {
        self.update_supply(p, self.ctrl_dt);
        let upd = Upd { env: p.env, th: p.th, rail: Rail { ratio: p.rail * self.rail_dc }, sr: p.sr };
        let nb = self.nb;
        for v in 0..self.nv {
            if v > 0 && !self.voices[v].active {
                continue;
            }
            for b in 0..nb {
                if self.global[b] && v > 0 {
                    continue;
                }
                let knob = self.knobs[b];
                if let Some(u) = self.units[v * nb + b].as_mut() {
                    if self.trim {
                        u.trim(&upd, &knob);
                    }
                    u.update(&upd, &knob);
                }
            }
        }
        self.trim = false;
    }

    fn gather(&self, node: usize, jack: usize, v: usize, n: usize, dst: &mut Buf) {
        let edges = &self.ins[node][jack];
        if edges.is_empty() {
            dst[..n].fill(spec(self.kinds[node]).ins[jack].def);
            return;
        }
        dst[..n].fill(0.0);
        for e in edges {
            let mut add = |vv: usize| {
                let src = &self.bufs[(vv * self.nb + e.src) * MAXO + e.so];
                for k in 0..n {
                    dst[k] += src[k];
                }
            };
            if self.global[e.src] {
                add(0);
            } else if self.global[node] {
                for vv in 0..self.nv {
                    if self.voices[vv].active {
                        add(vv);
                    }
                }
            } else {
                add(v);
            }
        }
    }

    /// Renders `left.len()` frames (right must be the same length). Allocates nothing.
    pub fn render(&mut self, p: &Render, left: &mut [f32], right: &mut [f32]) {
        self.voct = p.voct;
        let ctrl_every = ((p.sr / p.ctrl_hz.max(1.0)) / CHUNK as f32).round().max(1.0) as usize;
        self.ctrl_dt = (ctrl_every * CHUNK) as f32 / p.sr;
        let mut done = 0;
        while done < left.len() {
            let n = (left.len() - done).min(CHUNK);
            if self.ctrl_left == 0 {
                self.update_all(p);
                self.ctrl_left = ctrl_every;
            }
            self.ctrl_left -= 1;
            self.chunk(n, p, &mut left[done..done + n], &mut right[done..done + n]);
            done += n;
        }
    }

    fn chunk(&mut self, n: usize, p: &Render, l: &mut [f32], r: &mut [f32]) {
        let nb = self.nb;
        // the rail seen by the blocks: its mean, and the regulated ripple riding on it (taken at the middle of the chunk)
        let w = std::f32::consts::TAU * self.rail.ripple_hz / p.sr;
        let ripple_v = 0.5 * self.rail.ripple_pp;
        let mid = self.ripple_phase + 0.5 * n as f32 * w;
        let rail_now = p.rail * self.rail_dc * (1.0 + ripple_v / V_REG * mid.sin());
        for oi in 0..self.order.len() {
            let b = self.order[oi];
            let (lo, hi) = if self.global[b] { (0, 1) } else { (0, self.nv) };
            for v in lo..hi {
                if !self.global[b] && !self.voices[v].active {
                    continue;
                }
                let mut inb: [Buf; MAXI] = [[0.0; CHUNK]; MAXI];
                let sp = spec(self.kinds[b]);
                for j in 0..sp.ins.len() {
                    let mut d = [0.0; CHUNK];
                    self.gather(b, j, v, n, &mut d);
                    inb[j] = d;
                }
                for j in 0..sp.ins.len() {
                    if sp.ins[j].def.is_nan() && self.ins[b][j].is_empty() {
                        inb[j] = inb[0];
                    }
                }
                let vo = self.voices[v];
                let ctx = Ctx { sr: p.sr, rail: rail_now, quality: p.quality, vc: Vc { semis: vo.note as f32 + self.voct, gate: vo.held, vel: vo.vel } };
                let mut outb: [Buf; MAXO] = [[0.0; CHUNK]; MAXO];
                if let Some(u) = self.units[v * nb + b].as_mut() {
                    u.process(&inb, &mut outb, n, &ctx);
                }
                for j in 0..MAXO {
                    self.bufs[(v * nb + b) * MAXO + j] = outb[j];
                }
            }
        }
        // voices that have let go and gone quiet stop costing anything
        let dt = n as f32 / p.sr;
        for v in 0..self.nv {
            if !self.voices[v].active || self.voices[v].held {
                continue;
            }
            let quiet = if self.has_env {
                (0..nb).filter(|b| self.kinds[*b] == Kind::Adsr).all(|b| self.units[v * nb + b].as_ref().is_none_or(|u| u.level() < 1e-3))
            } else {
                self.voices[v].tail += dt;
                self.voices[v].tail > 0.3
            };
            if quiet {
                self.voices[v].active = false;
            }
        }
        let hum_phase_end = self.ripple_phase + n as f32 * w;
        match self.out_node {
            Some(o) => {
                let g = p.level / OUT_VOLTS;
                for k in 0..n {
                    // the output stage rides on the regulated rail: its ripple is added to the signal
                    let hum = ripple_v * (self.ripple_phase + k as f32 * w).sin();
                    l[k] = (self.bufs[o * MAXO][k] + hum) * g;
                    r[k] = (self.bufs[o * MAXO + 1][k] + hum) * g;
                }
            }
            None => {
                l.fill(0.0);
                r.fill(0.0);
            }
        }
        self.ripple_phase = hum_phase_end % std::f32::consts::TAU;
    }
    /// A new unit: every part of every block is drawn again for `serial`, in place (nothing is allocated).
    pub fn reseed(&mut self, serial: u32) {
        self.serial = serial;
        self.part_seen.fill(0);
        self.supply = make_supply(serial);
        for u in self.units.iter_mut().flatten() {
            u.reseed(serial);
        }
        self.ctrl_left = 0;
    }
    /// The per-part overrides of the screen: `wear[s]` below zero is "follow AGE", otherwise a local wear (0 is a new part);
    /// a `redraw[s]` that has grown since the last call draws that part's tolerance again. Slot `b * PART_SLOTS + i` is
    /// part `i` of block `b`; the last block of slots is the supply (slot 0 its reservoir). Nothing is allocated.
    pub fn apply_parts(&mut self, wear: &[f32; WEAR_SLOTS], redraw: &[u32; WEAR_SLOTS]) {
        let (nb, serial) = (self.nb, self.serial);
        let want = |s: usize| if wear[s] < 0.0 || !wear[s].is_finite() { Wear::Inherit } else { Wear::Local(wear[s].min(1.0)) };
        for v in 0..self.nv {
            for b in 0..nb {
                if self.global[b] && v > 0 {
                    continue;
                }
                if let Some(u) = self.units[v * nb + b].as_mut() {
                    for i in 0..u.part_count().min(PART_SLOTS) {
                        let s = b * PART_SLOTS + i;
                        let p = u.part_mut(i);
                        if p.wear != want(s) {
                            p.wear = want(s);
                        }
                        if redraw[s] != self.part_seen[s] {
                            p.redraw(serial, redraw[s]);
                        }
                    }
                }
            }
        }
        let s = MAX_BLOCKS * PART_SLOTS;
        if self.supply.reservoir.wear != want(s) {
            self.supply.reservoir.wear = want(s);
        }
        if redraw[s] != self.part_seen[s] {
            self.supply.reservoir.redraw(serial, redraw[s]);
        }
        self.part_seen.copy_from_slice(redraw);
    }
    /// Overload: drops the quietest voice (a released one first, else the oldest).
    pub fn shed_voice(&mut self) {
        let pick = (0..self.nv).filter(|v| self.voices[*v].active).min_by_key(|v| (self.voices[*v].held, self.voices[*v].age));
        if let Some(v) = pick {
            self.voices[v].active = false;
            self.voices[v].held = false;
        }
    }
    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }
}

/// The slots through which the UI thread gives the audio thread a new graph and gets the old one back to free.
#[derive(Default)]
pub struct Handover {
    pending: Mutex<Option<Box<Graph>>>,
    retired: Mutex<Option<Box<Graph>>>,
}
impl Handover {
    pub fn new() -> Arc<Handover> {
        let h = Handover::default();
        // some platforms allocate a mutex the first time it is locked: do it here, never on the audio thread
        drop(h.pending.lock());
        drop(h.retired.lock());
        Arc::new(h)
    }
    pub fn submit(&self, g: Box<Graph>) {
        if let Ok(mut p) = self.pending.lock() {
            *p = Some(g);
        }
    }
    /// The UI thread frees what the audio thread has finished with.
    pub fn drain_retired(&self) -> Option<Box<Graph>> {
        self.retired.lock().ok().and_then(|mut r| r.take())
    }
}

/// Plays one graph and crossfades to the next one handed over.
pub struct Runner {
    g: Box<Graph>,
    fade: Option<(Box<Graph>, usize)>,
    limbo: Option<Box<Graph>>,
    ho: Arc<Handover>,
}
impl Runner {
    pub fn new(g: Box<Graph>, ho: Arc<Handover>) -> Runner {
        Runner { g, fade: None, limbo: None, ho }
    }
    pub fn graph(&self) -> &Graph {
        &self.g
    }
    pub fn graph_mut(&mut self) -> &mut Graph {
        &mut self.g
    }
    pub fn render(&mut self, p: &Render, left: &mut [f32], right: &mut [f32]) {
        if self.limbo.is_some() {
            if let Ok(mut slot) = self.ho.retired.try_lock() {
                if slot.is_none() {
                    *slot = self.limbo.take();
                }
            }
        }
        if self.fade.is_none() && self.limbo.is_none() {
            if let Ok(mut pend) = self.ho.pending.try_lock() {
                if let Some(mut new) = pend.take() {
                    new.adopt(&self.g);
                    let old = std::mem::replace(&mut self.g, new);
                    self.fade = Some((old, 0));
                }
            }
        }
        let Some((mut old, mut at)) = self.fade.take() else {
            self.g.render(p, left, right);
            return;
        };
        let mut done = 0;
        while done < left.len() {
            let n = (left.len() - done).min(CHUNK);
            let (mut ol, mut or) = ([0.0f32; CHUNK], [0.0f32; CHUNK]);
            self.g.render(p, &mut left[done..done + n], &mut right[done..done + n]);
            old.render(p, &mut ol[..n], &mut or[..n]);
            for k in 0..n {
                let t = ((at + k) as f32 / FADE_FRAMES as f32).min(1.0);
                left[done + k] = left[done + k] * t + ol[k] * (1.0 - t);
                right[done + k] = right[done + k] * t + or[k] * (1.0 - t);
            }
            at += n;
            done += n;
        }
        if at >= FADE_FRAMES {
            self.limbo = Some(old);
        } else {
            self.fade = Some((old, at));
        }
    }
}

/// The starter patches that M2 tests and the later collections build on.
pub mod starters {
    use super::*;
    /// KEYS, SINE, VCA-LIN gated by an ADSR, OUT: the M1 reference voice.
    pub fn reference() -> Patch {
        let mut p = Patch::default();
        let k = p.add(Kind::Keys);
        let o = p.add(Kind::Sine);
        let a = p.add(Kind::Adsr);
        let v = p.add(Kind::VcaLin);
        let out = p.add(Kind::Out);
        p.nodes[a].knob = [0.0, 0.5, 1.0, 0.3, 0.5, 0.5];
        let _ = k;
        p.wire(o, 0, v, 0);
        p.wire(a, 0, v, 1);
        p.wire(v, 0, out, 0);
        p
    }
    /// KEYS, CORE SAW, LADDER-4, VCA-OTA, two ADSRs, OUT: a mono lead.
    pub fn lead() -> Patch {
        let mut p = Patch::default();
        let _k = p.add(Kind::Keys);
        let o = p.add(Kind::CoreSaw);
        let f = p.add(Kind::Ladder4);
        let ef = p.add(Kind::Adsr);
        let ea = p.add(Kind::Adsr);
        let v = p.add(Kind::VcaOta);
        let out = p.add(Kind::Out);
        p.nodes[f].knob[0] = 0.45;
        p.nodes[f].knob[1] = 0.3;
        p.wire(o, 0, f, 0);
        p.wire(ef, 0, f, 1);
        p.wire(f, 0, v, 0);
        p.wire(ea, 0, v, 1);
        p.wire(v, 0, out, 0);
        p
    }
}
