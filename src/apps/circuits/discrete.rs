//! PARTS mode, the solver (milestone M5): a board of resistors, capacitors, diodes, transistors, OTAs and op-amps on
//! a real-time nodal solver. Deliberately not SPICE: fixed time step, a bounded number of Newton steps, no allocation
//! after `compile`.
//!
//! How it works. Every node voltage is an unknown; the linear parts (resistors, the companion conductances of the
//! capacitors, the sources behind their source resistances, the linear half of the op-amp model) make one matrix `A`,
//! which is inverted once when the board is compiled and again only when a value changes (a knob, wear, temperature).
//! The nonlinear devices are reduced to a small system: with `u` the voltages that control them and `i = f(u)` their
//! branch currents, `u = z + K f(u)` where `z` is what the linear network alone would put on those ports this sample
//! and `K` is fixed. That is solved by Newton's method, warm-started from the last sample, at most `MAX_IT` steps,
//! with the usual junction voltage limiting. Capacitors use the trapezoidal rule (the op-amp's compensation
//! capacitor uses backward Euler, because its pole is far above the sample rate).
//!
//! What it is not: there is no island splitting (one system per board), no Early effect and no base resistance in
//! the transistors, no gate current in the JFET, and no DC operating-point solve (a board powers up from zero, with
//! the rails rising over a few milliseconds, as a real one does). Wear enters only as part values.
use super::model::part::{kelvin, BOLTZMANN, CHARGE};
use super::model::{Env, Grade, Part, PartKind};

/// Nodes a board may use, ground included (the first six are fixed, see below).
pub const MAX_NODES: usize = 32;
/// Nodes the solver adds itself (one per op-amp or comparator, one per electrolytic for its ESR).
pub const MAX_INTERNAL: usize = 16;
pub const NMAX: usize = MAX_NODES + MAX_INTERNAL;
/// Nonlinear devices per board (the complexity limit of the brief).
pub const MAX_NL: usize = 12;
/// Controlling voltages and branch currents the Newton system may have (an OTA with a bias input and its output
/// clamp uses three of each).
pub const MAX_PORTS: usize = 3 * MAX_NL;
pub const MAX_BRANCHES: usize = 3 * MAX_NL;
pub const MAX_PARTS: usize = 48;
/// Newton steps per sample at most.
pub const MAX_IT: usize = 12;

/// The fixed nodes of every board.
pub const GND: u8 = 0;
pub const VPOS: u8 = 1;
pub const VNEG: u8 = 2;
pub const IN_A: u8 = 3;
pub const IN_B: u8 = 4;
pub const GATE: u8 = 5;
pub const FIRST_FREE: u8 = 6;
/// The rails with a healthy supply, volts, and what stands between them and the board.
pub const RAIL_V: f64 = 15.0;
const RAIL_R: f64 = 1.0;
const INPUT_R: f64 = 100.0;
/// The rails rise over this long at power-up, seconds.
const SOFT_START_S: f64 = 0.005;
const GMIN: f64 = 1e-9;
const X: usize = usize::MAX;

pub fn node_name(n: u8) -> String {
    match n {
        GND => "GND".into(),
        VPOS => "V+".into(),
        VNEG => "V-".into(),
        IN_A => "IN A".into(),
        IN_B => "IN B".into(),
        GATE => "GATE".into(),
        _ => format!("N{}", n - FIRST_FREE + 1),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum El {
    R,
    Pot,
    CFilm,
    CCeramic,
    CElectro,
    DSi,
    DSchottky,
    DGe,
    DLed,
    DZener,
    Npn,
    Pnp,
    Jfet,
    Ota,
    OpAmp,
    Comparator,
    Switch,
    Probe,
}
pub const ELS: [El; 18] = [El::R, El::Pot, El::CFilm, El::CCeramic, El::CElectro, El::DSi, El::DSchottky, El::DGe, El::DLed, El::DZener, El::Npn, El::Pnp, El::Jfet, El::Ota, El::OpAmp, El::Comparator, El::Switch, El::Probe];

impl El {
    pub fn name(self) -> &'static str {
        match self {
            El::R => "RESISTOR",
            El::Pot => "POT",
            El::CFilm => "FILM CAP",
            El::CCeramic => "CERAMIC",
            El::CElectro => "ELECTRO",
            El::DSi => "DIODE",
            El::DSchottky => "SCHOTTKY",
            El::DGe => "GE DIODE",
            El::DLed => "LED",
            El::DZener => "ZENER",
            El::Npn => "NPN",
            El::Pnp => "PNP",
            El::Jfet => "JFET",
            El::Ota => "OTA",
            El::OpAmp => "OP-AMP",
            El::Comparator => "COMPARE",
            El::Switch => "SWITCH",
            El::Probe => "PROBE",
        }
    }
    /// The letter a part of this kind is numbered with (R1, C2, Q3 ...).
    pub fn letter(self) -> &'static str {
        match self {
            El::R => "R",
            El::Pot => "P",
            El::CFilm | El::CCeramic | El::CElectro => "C",
            El::DSi | El::DSchottky | El::DGe | El::DLed | El::DZener => "D",
            El::Npn | El::Pnp | El::Jfet => "Q",
            El::Ota | El::OpAmp | El::Comparator => "U",
            El::Switch => "S",
            El::Probe => "OUT",
        }
    }
    pub fn pins(self) -> &'static [&'static str] {
        match self {
            El::R | El::CFilm | El::CCeramic => &["A", "B"],
            El::CElectro => &["+", "-"],
            El::Pot => &["A", "WIPER", "B"],
            El::DSi | El::DSchottky | El::DGe | El::DLed | El::DZener => &["ANODE", "CATHODE"],
            El::Npn | El::Pnp => &["C", "B", "E"],
            El::Jfet => &["D", "G", "S"],
            El::Ota => &["IN+", "IN-", "OUT", "BIAS"],
            El::OpAmp | El::Comparator => &["IN+", "IN-", "OUT"],
            El::Switch => &["A", "B", "CTRL"],
            El::Probe => &["NODE"],
        }
    }
    /// (default, lowest, highest, unit) of the part's value; parts without one have a zero range.
    pub fn value(self) -> (f32, f32, f32, &'static str) {
        match self {
            El::R | El::Pot => (10e3, 10.0, 10e6, "OHM"),
            El::CFilm | El::CCeramic => (10e-9, 10e-12, 1e-6, "F"),
            El::CElectro => (10e-6, 100e-9, 1000e-6, "F"),
            El::DZener => (5.1, 2.4, 12.0, "V"),
            // an OTA's value is its bias current at full control
            El::Ota => (0.5e-3, 10e-6, 2e-3, "A"),
            _ => (0.0, 0.0, 0.0, ""),
        }
    }
    /// Devices the Newton solver has to bend around (they count against `MAX_NL`).
    pub fn nonlinear(self) -> bool {
        !matches!(self, El::R | El::Pot | El::CFilm | El::CCeramic | El::CElectro | El::Probe)
    }
    fn part_kind(self) -> Option<(PartKind, f32)> {
        Some(match self {
            El::R => (PartKind::ResistorMetal, 0.0),
            El::Pot => (PartKind::Pot, 0.0),
            El::CFilm => (PartKind::CapFilm, 0.0),
            El::CCeramic => (PartKind::CapCeramic, 0.0),
            El::CElectro => (PartKind::CapElectro, 0.0),
            El::DSi | El::DZener => (PartKind::Diode, 0.6),
            El::DSchottky => (PartKind::Diode, 0.3),
            El::DGe => (PartKind::Diode, 0.25),
            El::DLed => (PartKind::Diode, 1.8),
            El::Npn | El::Pnp => (PartKind::Bjt, 1e-14),
            El::Jfet => (PartKind::Jfet, 2e-3),
            El::Ota => (PartKind::Ota, 1.0),
            El::OpAmp | El::Comparator => (PartKind::OpAmp, 4e6),
            El::Switch => (PartKind::ResistorMetal, 100.0),
            El::Probe => return None,
        })
    }
    /// The diode's emission coefficient (how soft its knee is).
    fn ideality(self) -> f64 {
        match self {
            El::DSchottky => 1.05,
            El::DGe => 1.3,
            El::DLed => 2.0,
            _ => 1.8,
        }
    }
}

/// One part on a board: what it is, which node each pin is on, its value and (a pot) its position.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Comp {
    pub el: El,
    pub n: [u8; 4],
    pub value: f32,
    pub pos: f32,
}
impl Comp {
    pub fn new(el: El, n: &[u8]) -> Comp {
        let mut pins = [GND; 4];
        pins[..n.len()].copy_from_slice(n);
        Comp { el, n: pins, value: el.value().0, pos: 0.5 }
    }
    pub fn val(mut self, v: f32) -> Comp {
        self.value = v;
        self
    }
    pub fn at(mut self, pos: f32) -> Comp {
        self.pos = pos;
        self
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Netlist {
    pub name: String,
    pub comps: Vec<Comp>,
}
impl Netlist {
    pub fn named(name: &str) -> Netlist {
        Netlist { name: name.to_string(), comps: Vec::new() }
    }
    pub fn add(&mut self, c: Comp) -> usize {
        self.comps.push(c);
        self.comps.len() - 1
    }
    /// The label of part `i`: its letter and its number among the parts with that letter.
    pub fn label(&self, i: usize) -> String {
        let l = self.comps[i].el.letter();
        format!("{l}{}", self.comps[..=i].iter().filter(|c| c.el.letter() == l).count())
    }
    pub fn nonlinear(&self) -> usize {
        self.comps.iter().filter(|c| c.el.nonlinear()).count()
    }
    /// The highest node any pin is on.
    pub fn top_node(&self) -> u8 {
        self.comps.iter().flat_map(|c| c.n[..c.el.pins().len()].iter().copied()).max().unwrap_or(0).max(GATE)
    }
    /// How full the board is, 0..1 and beyond: the larger of its share of the node limit and of the device limit.
    pub fn complexity(&self) -> f32 {
        let internal = self.comps.iter().filter(|c| matches!(c.el, El::OpAmp | El::Comparator | El::CElectro)).count();
        (self.nonlinear() as f32 / MAX_NL as f32).max((self.top_node() as usize + 1) as f32 / MAX_NODES as f32).max(internal as f32 / MAX_INTERNAL as f32).max(self.comps.len() as f32 / MAX_PARTS as f32)
    }
    /// What is wrong with the board, in the order a person would fix it. An empty list means it can run.
    pub fn faults(&self) -> Vec<Fault> {
        let mut f = Vec::new();
        if self.comps.is_empty() {
            return vec![Fault::Empty];
        }
        if self.comps.len() > MAX_PARTS {
            f.push(Fault::TooManyParts(self.comps.len()));
        }
        if self.nonlinear() > MAX_NL {
            f.push(Fault::TooManyNonlinear(self.nonlinear()));
        }
        if self.top_node() as usize >= MAX_NODES || self.comps.iter().filter(|c| matches!(c.el, El::OpAmp | El::Comparator | El::CElectro)).count() > MAX_INTERNAL {
            f.push(Fault::TooManyNodes);
        }
        let pins = |n: u8| self.comps.iter().map(|c| c.n[..c.el.pins().len()].iter().filter(|p| **p == n).count()).sum::<usize>();
        if pins(GND) == 0 {
            f.push(Fault::NoGround);
        }
        for (i, c) in self.comps.iter().enumerate() {
            let p = &c.n[..c.el.pins().len()];
            let same = match c.el {
                El::R | El::CFilm | El::CCeramic | El::CElectro | El::DSi | El::DSchottky | El::DGe | El::DLed | El::DZener | El::Switch => p[0] == p[1],
                El::Pot => p[0] == p[2],
                El::Npn | El::Pnp | El::Jfet => p[0] == p[1] && p[1] == p[2],
                El::Ota | El::OpAmp | El::Comparator | El::Probe => false,
            };
            if same {
                f.push(Fault::Shorted(i));
            }
            // a wire (a resistor of under an ohm) from one rail to the other or to ground
            let rail = |n: u8| n <= VNEG;
            if c.el == El::R && c.value < 1.0 && rail(p[0]) && rail(p[1]) && p[0] != p[1] && !f.contains(&Fault::SupplyShorted) {
                f.push(Fault::SupplyShorted);
            }
        }
        for n in FIRST_FREE..=self.top_node() {
            if pins(n) == 1 {
                f.push(Fault::Floating(n));
            }
        }
        if !self.comps.iter().any(|c| c.el == El::Probe) {
            f.push(Fault::NoProbe);
        }
        f
    }
}

/// What is wrong with a board. `words` says it plainly.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fault {
    Empty,
    TooManyParts(usize),
    TooManyNonlinear(usize),
    TooManyNodes,
    NoGround,
    /// a part with both ends on one node
    Shorted(usize),
    SupplyShorted,
    /// a node with a single pin on it
    Floating(u8),
    NoProbe,
    Singular,
}
impl Fault {
    pub fn words(&self, net: &Netlist) -> String {
        match self {
            Fault::Empty => "THE BOARD IS EMPTY: ADD A PART".into(),
            Fault::TooManyParts(n) => format!("{n} PARTS: A BOARD HOLDS {MAX_PARTS}"),
            Fault::TooManyNonlinear(n) => format!("{n} DIODES, TRANSISTORS AND CHIPS: A BOARD RUNS {MAX_NL}"),
            Fault::TooManyNodes => "TOO MANY NODES FOR ONE BOARD".into(),
            Fault::NoGround => "NO GROUND: NOTHING IS CONNECTED TO GND".into(),
            Fault::Shorted(i) => format!("{} HAS BOTH ENDS ON {}", net.label(*i), node_name(net.comps[*i].n[0])),
            Fault::SupplyShorted => "SUPPLY SHORTED: A WIRE ACROSS THE RAILS".into(),
            Fault::Floating(n) => format!("FLOATING NODE: ONLY ONE PIN IS ON {}", node_name(*n)),
            Fault::NoProbe => "NO OUTPUT: PUT A PROBE ON A NODE".into(),
            Fault::Singular => "THIS CIRCUIT HAS NO SOLUTION (A LOOP OF IDEAL PARTS?)".into(),
        }
    }
    /// A board with only these faults still runs (it is just not useful yet).
    pub fn runs(&self) -> bool {
        matches!(self, Fault::Floating(_) | Fault::NoProbe | Fault::NoGround)
    }
}

#[derive(Clone, Copy, Debug)]
enum DevKind {
    Diode,
    Zener,
    Npn,
    Pnp,
    Jfet,
    Ota,
    OtaCv,
    Amp,
    Switch,
    /// the compliance of a current output: past either rail the node meets 100 ohms
    Rail,
}
#[derive(Clone, Copy, Debug)]
struct Dev {
    kind: DevKind,
    comp: usize,
    /// first port and first branch of this device, and how many of each
    p0: usize,
    np: usize,
    b0: usize,
    nb: usize,
    par: [f64; 6],
}
#[derive(Clone, Copy, Debug)]
struct Cap {
    a: usize,
    b: usize,
    /// companion conductance, and whether it is the backward Euler one
    geq: f64,
    euler: bool,
    v: f64,
    i: f64,
}

#[inline]
fn lexp(x: f64) -> (f64, f64) {
    // exp with a linear continuation, so an overshooting Newton step cannot overflow
    if x < 40.0 {
        let e = x.exp();
        (e, e)
    } else {
        let e = 40f64.exp();
        (e * (1.0 + x - 40.0), e)
    }
}
/// The current a node loses past the rails at +-`vhi`, and its slope: 100 ohms beyond a soft knee 50 mV wide. Kept
/// this gentle on purpose: a stiffer clamp makes the Newton system ill-conditioned and the board runs away.
#[inline]
fn rail_clamp(v: f64, vhi: f64) -> (f64, f64) {
    let (w, gc) = (0.05, 1e-2);
    let soft = |x: f64| {
        if x > 30.0 {
            (x, 1.0)
        } else {
            let e = x.exp();
            ((1.0 + e).ln(), e / (1.0 + e))
        }
    };
    let (hi, dhi) = soft((v - vhi) / w);
    let (lo, dlo) = soft((-vhi - v) / w);
    (gc * w * (hi - lo), gc * (dhi + dlo))
}
fn vt(c: f64) -> f64 {
    BOLTZMANN as f64 * kelvin(c as f32) as f64 / CHARGE as f64
}

/// A compiled board. `compile` allocates everything; `refresh`, `step` and `reset` allocate nothing.
#[derive(Clone)]
pub struct Board {
    pub net: Netlist,
    parts: Vec<Option<Part>>,
    /// unknowns: the nodes above ground, then the internal ones
    n: usize,
    internal: Vec<usize>,
    a: Vec<f64>,
    a_last: Vec<f64>,
    ainv: Vec<f64>,
    work: Vec<f64>,
    /// `s[row * nb + j]`: what one ampere through branch `j` does to node `row`
    s: Vec<f64>,
    /// `k[p * nb + j]`: what it does to port `p`
    k: Vec<f64>,
    src_g: [f64; 5],
    caps: Vec<Cap>,
    cap_of: Vec<usize>,
    devs: Vec<Dev>,
    ports: Vec<(usize, usize)>,
    branches: Vec<(usize, usize)>,
    junction: Vec<bool>,
    /// the reverse knee of the port's junction, volts (a zener), or zero
    knee: Vec<f64>,
    u: Vec<f64>,
    f: Vec<f64>,
    r: Vec<f64>,
    x: Vec<f64>,
    probes: [usize; 2],
    dt: f64,
    rail: f64,
    t_c: f64,
    age_s: f64,
    /// samples in which Newton did not settle, and resets after a non-finite result (both stay at zero on a board
    /// that is a sensible circuit; see `discrete_tests::random_board_report` for boards that are not)
    pub unsettled: u32,
    pub blowups: u32,
    pub last_iterations: u32,
}

fn ix(node: u8) -> usize {
    if node == GND {
        X
    } else {
        node as usize - 1
    }
}

impl Board {
    /// Builds the board for unit `serial`. Fails with the first fault that stops a board from running.
    pub fn compile(net: &Netlist, serial: u32, path: u32) -> Result<Board, Fault> {
        if let Some(f) = net.faults().into_iter().find(|f| !f.runs()) {
            return Err(f);
        }
        let nu = net.top_node() as usize;
        let mut n = nu;
        let mut internal = vec![X; net.comps.len()];
        let mut parts = Vec::with_capacity(net.comps.len());
        let (mut caps, mut cap_of) = (Vec::new(), vec![X; net.comps.len()]);
        let (mut devs, mut ports, mut branches, mut junction) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut probes = [X; 2];
        let mut np = 0;
        for (i, c) in net.comps.iter().enumerate() {
            parts.push(c.el.part_kind().map(|(k, nominal)| Part::new(k, Grade::Standard, if nominal > 0.0 { nominal } else { c.value }, serial, path ^ 0xB0A2_0000u32.wrapping_add(i as u32 * 0x101))));
            let p: [usize; 4] = std::array::from_fn(|j| ix(c.n[j]));
            let mut dev = |kind: DevKind, pp: &[(usize, usize)], bb: &[(usize, usize)], junc: bool, devs: &mut Vec<Dev>| {
                devs.push(Dev { kind, comp: i, p0: ports.len(), np: pp.len(), b0: branches.len(), nb: bb.len(), par: [0.0; 6] });
                ports.extend_from_slice(pp);
                branches.extend_from_slice(bb);
                junction.extend(pp.iter().map(|_| junc));
            };
            match c.el {
                El::R | El::Pot => {}
                El::CFilm | El::CCeramic => {
                    cap_of[i] = caps.len();
                    caps.push(Cap { a: p[0], b: p[1], geq: 0.0, euler: false, v: 0.0, i: 0.0 });
                }
                El::CElectro => {
                    internal[i] = n;
                    n += 1;
                    cap_of[i] = caps.len();
                    caps.push(Cap { a: internal[i], b: p[1], geq: 0.0, euler: false, v: 0.0, i: 0.0 });
                }
                El::DSi | El::DSchottky | El::DGe | El::DLed => dev(DevKind::Diode, &[(p[0], p[1])], &[(p[0], p[1])], true, &mut devs),
                El::DZener => dev(DevKind::Zener, &[(p[0], p[1])], &[(p[0], p[1])], true, &mut devs),
                El::Npn => dev(DevKind::Npn, &[(p[1], p[2]), (p[1], p[0])], &[(p[0], p[2]), (p[1], p[2]), (p[1], p[0])], true, &mut devs),
                El::Pnp => dev(DevKind::Pnp, &[(p[2], p[1]), (p[0], p[1])], &[(p[2], p[0]), (p[2], p[1]), (p[0], p[1])], true, &mut devs),
                El::Jfet => dev(DevKind::Jfet, &[(p[1], p[2]), (p[0], p[2])], &[(p[0], p[2])], false, &mut devs),
                El::Ota => {
                    if c.n[3] == GND {
                        dev(DevKind::Ota, &[(p[0], p[1])], &[(X, p[2])], false, &mut devs);
                    } else {
                        dev(DevKind::OtaCv, &[(p[0], p[1]), (p[3], X)], &[(X, p[2])], false, &mut devs);
                    }
                    // an OTA's output is a current, but it cannot push its node past the rails
                    if p[2] != X {
                        dev(DevKind::Rail, &[(p[2], X)], &[(p[2], X)], false, &mut devs);
                    }
                }
                El::OpAmp | El::Comparator => {
                    internal[i] = n;
                    n += 1;
                    cap_of[i] = caps.len();
                    caps.push(Cap { a: internal[i], b: X, geq: 0.0, euler: true, v: 0.0, i: 0.0 });
                    dev(DevKind::Amp, &[(p[0], p[1]), (internal[i], X)], &[(X, internal[i]), (internal[i], X)], false, &mut devs);
                }
                El::Switch => dev(DevKind::Switch, &[(p[0], p[1]), (p[2], X)], &[(p[0], p[1])], false, &mut devs),
                El::Probe => {
                    if np < 2 {
                        probes[np] = p[0];
                        np += 1;
                    }
                }
            }
        }
        if n > NMAX || ports.len() > MAX_PORTS || branches.len() > MAX_BRANCHES {
            return Err(Fault::TooManyNodes);
        }
        let (m, nb) = (ports.len(), branches.len());
        let mut b = Board {
            net: net.clone(),
            parts,
            n,
            internal,
            a: vec![0.0; n * n],
            a_last: vec![f64::NAN; n * n],
            ainv: vec![0.0; n * n],
            work: vec![0.0; n * 2 * n],
            s: vec![0.0; n * nb],
            k: vec![0.0; m * nb],
            src_g: [0.0; 5],
            caps,
            cap_of,
            devs,
            ports,
            branches,
            knee: vec![0.0; m],
            junction,
            u: vec![0.0; m],
            f: vec![0.0; nb],
            r: vec![0.0; n],
            x: vec![0.0; n],
            probes,
            dt: 1.0 / 48_000.0,
            rail: 1.0,
            t_c: 25.0,
            age_s: 0.0,
            unsettled: 0,
            blowups: 0,
            last_iterations: 0,
        };
        if !b.refresh(&Env::NEW, 0.0, 1.0, 48_000.0) {
            return Err(Fault::Singular);
        }
        Ok(b)
    }

    pub fn part_count(&self) -> usize {
        self.parts.iter().flatten().count()
    }
    fn part_slot(&self, i: usize) -> usize {
        self.parts.iter().enumerate().filter(|(_, p)| p.is_some()).nth(i).map_or(0, |(k, _)| k)
    }
    /// The `i`-th part that wears (probes are not parts), and the component it belongs to.
    pub fn part(&self, i: usize) -> Part {
        self.parts[self.part_slot(i)].expect("a wearing part")
    }
    pub fn part_mut(&mut self, i: usize) -> &mut Part {
        let k = self.part_slot(i);
        self.parts[k].as_mut().expect("a wearing part")
    }
    pub fn part_comp(&self, i: usize) -> usize {
        self.part_slot(i)
    }
    /// Turns the `k`-th pot of the board.
    pub fn set_pot(&mut self, k: usize, pos: f32) {
        if let Some(c) = self.net.comps.iter_mut().filter(|c| c.el == El::Pot).nth(k) {
            c.pos = if pos.is_finite() { pos.clamp(0.0, 1.0) } else { 0.5 };
        }
    }
    pub fn pots(&self) -> usize {
        self.net.comps.iter().filter(|c| c.el == El::Pot).count()
    }
    /// The voltage on a node now.
    pub fn node_v(&self, node: u8) -> f32 {
        match ix(node) {
            X => 0.0,
            i => self.x.get(i).copied().unwrap_or(0.0) as f32,
        }
    }
    /// The voltage across component `i` now (first pin minus last) and the current through a two-pin linear one.
    pub fn across(&self, i: usize) -> f32 {
        let c = &self.net.comps[i];
        self.node_v(c.n[0]) - self.node_v(c.n[c.el.pins().len() - 1])
    }
    /// The solver's work per sample in multiply-adds, roughly: the linear solve and two Newton steps.
    pub fn cost(&self) -> usize {
        let (m, nb) = (self.ports.len(), self.branches.len());
        self.n * self.n + self.n * nb + 2 * (m * m * m / 3 + m * nb + m * m)
    }
    pub fn unknowns(&self) -> usize {
        self.n
    }
    pub fn reset(&mut self) {
        for c in &mut self.caps {
            c.v = 0.0;
            c.i = 0.0;
        }
        self.u.fill(0.0);
        self.x.fill(0.0);
        self.age_s = 0.0;
    }

    #[inline]
    fn stamp(a: &mut [f64], n: usize, p: usize, q: usize, g: f64) {
        if p != X {
            a[p * n + p] += g;
        }
        if q != X {
            a[q * n + q] += g;
        }
        if p != X && q != X {
            a[p * n + q] -= g;
            a[q * n + p] -= g;
        }
    }

    /// Control rate: every part's value for this environment, and a new inverse if anything moved. `rise_k` is the
    /// board's own warmth, `rail` the supply over nominal, `rate` the solver's sample rate. Returns false when the
    /// circuit has no solution (the old matrices stay in force). Allocates nothing.
    pub fn refresh(&mut self, env: &Env, rise_k: f32, rail: f32, rate: f32) -> bool {
        let n = self.n;
        self.dt = 1.0 / rate.max(1000.0) as f64;
        self.rail = rail.clamp(0.1, 1.5) as f64;
        self.t_c = (env.t_amb + rise_k) as f64;
        let vth = vt(self.t_c);
        self.a.fill(0.0);
        for i in 0..n {
            self.a[i * n + i] = GMIN;
        }
        self.src_g = [1.0 / RAIL_R, 1.0 / RAIL_R, 1.0 / INPUT_R, 1.0 / INPUT_R, 1.0 / INPUT_R];
        for (k, g) in self.src_g.iter().enumerate() {
            self.a[k * n + k] += g;
        }
        for i in 0..self.net.comps.len() {
            let c = self.net.comps[i];
            let p: [usize; 4] = std::array::from_fn(|j| ix(c.n[j]));
            let st = self.parts[i].map(|pt| {
                // a part's own value follows the netlist (the editor may have changed it)
                let mut pt = pt;
                if c.el.part_kind().is_some_and(|(_, nominal)| nominal == 0.0) {
                    pt.spec.nominal = c.value;
                }
                pt.state(env, rise_k, self.cap_of.get(i).filter(|k| **k != X).map_or(0.0, |k| self.caps[*k].v.abs() as f32))
            });
            let Some(st) = st else { continue };
            match c.el {
                El::R => Board::stamp(&mut self.a, n, p[0], p[1], 1.0 / (st.value as f64).max(1e-3)),
                El::Pot => {
                    // the track is two resistors meeting at the wiper; the ends keep a little resistance
                    let (r, end) = (st.value as f64, st.aux[2] as f64);
                    let pos = c.pos.clamp(0.0, 1.0) as f64;
                    Board::stamp(&mut self.a, n, p[0], p[1], 1.0 / (r * pos + end));
                    Board::stamp(&mut self.a, n, p[1], p[2], 1.0 / (r * (1.0 - pos) + end));
                }
                El::CFilm | El::CCeramic => {
                    let k = self.cap_of[i];
                    self.caps[k].geq = 2.0 * st.value as f64 / self.dt;
                    Board::stamp(&mut self.a, n, p[0], p[1], self.caps[k].geq);
                }
                El::CElectro => {
                    // ESR in series (so it is real), the leakage across the capacitor
                    let (k, mid) = (self.cap_of[i], self.internal[i]);
                    self.caps[k].geq = 2.0 * st.value as f64 / self.dt;
                    Board::stamp(&mut self.a, n, p[0], mid, 1.0 / (st.aux[0] as f64).max(1e-3));
                    Board::stamp(&mut self.a, n, mid, p[1], self.caps[k].geq);
                    let v = self.caps[k].v.abs().max(1.0);
                    let leak = self.parts[i].map_or(0.0, |pt| pt.state(env, rise_k, v as f32).aux[1] as f64) / v;
                    Board::stamp(&mut self.a, n, mid, p[1], leak);
                }
                El::OpAmp | El::Comparator => {
                    // one gain stage into a compensation capacitor, then a buffer with 50 ohms of output resistance
                    let fast = c.el == El::Comparator;
                    let cc = if fast { 3e-12 } else { 30e-12 };
                    let gm = std::f64::consts::TAU * st.value as f64 * cc;
                    let imax = st.aux[2] as f64 * 1e6 * cc * if fast { 10.0 } else { 1.0 };
                    let (g, k) = (self.internal[i], self.cap_of[i]);
                    self.caps[k].geq = cc / self.dt;
                    self.a[g * n + g] += self.caps[k].geq + gm / 1e5;
                    if p[2] != X {
                        self.a[p[2] * n + p[2]] += 1.0 / 50.0;
                        self.a[p[2] * n + g] -= 1.0 / 50.0;
                    }
                    let d = self.devs.iter_mut().find(|d| d.comp == i).expect("an amplifier has a device");
                    d.par = [gm, imax.max(1e-9), st.aux[0] as f64, RAIL_V * self.rail - 1.5, 0.0, 0.0];
                }
                _ => {
                    let d = self.devs.iter_mut().find(|d| d.comp == i).expect("a nonlinear part has a device");
                    d.par = match c.el {
                        El::DSi | El::DSchottky | El::DGe | El::DLed | El::DZener => {
                            if c.el == El::DZener {
                                self.knee[d.p0] = c.value as f64;
                            }
                            // the saturation current that gives the part's forward voltage at 1 mA
                            let nvt = c.el.ideality() * vth;
                            [1e-3 / ((st.value as f64) / nvt).exp(), nvt, c.value as f64, 0.0, 0.0, 0.0]
                        }
                        El::Npn | El::Pnp => [st.value as f64, vth, st.aux[0] as f64, (st.aux[1] as f64).max(5.0), 2.0, 0.0],
                        El::Jfet => [st.value as f64, st.aux[0] as f64, 0.01, 0.0, 0.0, 0.0],
                        El::Ota => [c.value as f64 * st.value as f64, 2.0 * vth, st.aux[0] as f64, 0.0, 0.0, 0.0],
                        _ => [1.0 / (st.value as f64).max(1.0), 1e-9, 2.5, 0.25, 0.0, 0.0],
                    };
                }
            }
        }
        for d in self.devs.iter_mut() {
            if let DevKind::Rail = d.kind {
                d.par[3] = RAIL_V * self.rail - 1.0;
            }
        }
        // a new inverse only when a value moved
        if self.a.iter().zip(&self.a_last).all(|(x, y)| (x - y).abs() <= 1e-12 * x.abs().max(1e-9)) {
            return true;
        }
        if !self.invert() {
            return false;
        }
        self.a_last.copy_from_slice(&self.a);
        let (m, nb) = (self.ports.len(), self.branches.len());
        for j in 0..nb {
            let (from, to) = self.branches[j];
            for row in 0..n {
                self.s[row * nb + j] = if to != X { self.ainv[row * n + to] } else { 0.0 } - if from != X { self.ainv[row * n + from] } else { 0.0 };
            }
        }
        for p in 0..m {
            let (hi, lo) = self.ports[p];
            for j in 0..nb {
                self.k[p * nb + j] = if hi != X { self.s[hi * nb + j] } else { 0.0 } - if lo != X { self.s[lo * nb + j] } else { 0.0 };
            }
        }
        true
    }

    /// Gauss-Jordan with partial pivoting of `a` into `ainv`, in the preallocated work area.
    fn invert(&mut self) -> bool {
        let n = self.n;
        let w = 2 * n;
        for r in 0..n {
            for c in 0..n {
                self.work[r * w + c] = self.a[r * n + c];
                self.work[r * w + n + c] = if r == c { 1.0 } else { 0.0 };
            }
        }
        for col in 0..n {
            let mut best = col;
            for r in col + 1..n {
                if self.work[r * w + col].abs() > self.work[best * w + col].abs() {
                    best = r;
                }
            }
            let pivot = self.work[best * w + col];
            if !pivot.is_finite() || pivot.abs() < 1e-18 {
                return false;
            }
            if best != col {
                for c in 0..w {
                    self.work.swap(col * w + c, best * w + c);
                }
            }
            for c in 0..w {
                self.work[col * w + c] /= pivot;
            }
            for r in 0..n {
                let f = self.work[r * w + col];
                if r != col && f != 0.0 {
                    for c in 0..w {
                        self.work[r * w + c] -= f * self.work[col * w + c];
                    }
                }
            }
        }
        for r in 0..n {
            for c in 0..n {
                self.ainv[r * n + c] = self.work[r * w + n + c];
            }
        }
        self.ainv.iter().all(|v| v.is_finite())
    }

    /// The branch currents of device `d` at port voltages `u`, and their derivatives `g[branch][port]`.
    #[inline]
    fn eval(d: &Dev, u: &[f64], f: &mut [f64], g: &mut [[f64; 2]; 3]) {
        let p = &d.par;
        *g = [[0.0; 2]; 3];
        match d.kind {
            DevKind::Diode | DevKind::Zener => {
                let (e, de) = lexp(u[0] / p[1]);
                f[0] = p[0] * (e - 1.0) + 1e-12 * u[0];
                g[0][0] = p[0] * de / p[1] + 1e-12;
                if let DevKind::Zener = d.kind {
                    // the reverse knee: the same exponential, the other way, starting at the zener voltage
                    let (z, dz) = lexp((-u[0] - p[2]) / p[1]);
                    f[0] -= 1e-3 * z;
                    g[0][0] += 1e-3 * dz / p[1];
                }
            }
            DevKind::Npn | DevKind::Pnp => {
                // Ebers-Moll, transport form. For the PNP the ports are already turned round.
                let (is, vt, bf, br) = (p[0], p[1], p[3], p[4]);
                let (ef, def) = lexp((u[0] - p[2]) / vt);
                let (er, der) = lexp(u[1] / vt);
                let (i_f, i_r, gf, gr) = (is * (ef - 1.0), is * (er - 1.0), is * def / vt, is * der / vt);
                f[0] = i_f - i_r;
                g[0] = [gf, -gr];
                f[1] = i_f / bf + 1e-12 * u[0];
                g[1] = [gf / bf + 1e-12, 0.0];
                f[2] = i_r / br + 1e-12 * u[1];
                g[2] = [0.0, gr / br + 1e-12];
            }
            DevKind::Jfet => {
                // Shichman-Hodges, n-channel; with the drain below the source the two ends swap
                let (idss, vp, lambda) = (p[0], p[1], p[2]);
                let beta = idss / (vp * vp);
                let core = |vgs: f64, vds: f64| -> (f64, f64, f64) {
                    let v = vgs - vp;
                    if v <= 0.0 {
                        (0.0, 0.0, 0.0)
                    } else if vds < v {
                        let k = 1.0 + lambda * vds;
                        (beta * (2.0 * v * vds - vds * vds) * k, beta * 2.0 * vds * k, beta * (2.0 * v - 2.0 * vds) * k + beta * (2.0 * v * vds - vds * vds) * lambda)
                    } else {
                        let k = 1.0 + lambda * vds;
                        (beta * v * v * k, 2.0 * beta * v * k, beta * v * v * lambda)
                    }
                };
                if u[1] >= 0.0 {
                    let (i, a, b) = core(u[0], u[1]);
                    f[0] = i;
                    g[0] = [a, b];
                } else {
                    let (i, a, b) = core(u[0] - u[1], -u[1]);
                    f[0] = -i;
                    g[0] = [-a, a + b];
                }
            }
            DevKind::Ota | DevKind::OtaCv => {
                let t = ((u[0] + p[2]) / p[1]).tanh();
                let (bias, dbias) = match d.kind {
                    DevKind::OtaCv => {
                        let c = (u[1] / 10.0).clamp(0.0, 1.2);
                        (p[0] * c, if u[1] > 0.0 && u[1] < 12.0 { p[0] / 10.0 } else { 0.0 })
                    }
                    _ => (p[0], 0.0),
                };
                f[0] = bias * t;
                g[0] = [bias * (1.0 - t * t) / p[1], dbias * t];
            }
            DevKind::Amp => {
                // the input stage: a transconductance that runs out of current (which is the slew rate)
                let (gm, imax, vos, vhi) = (p[0], p[1], p[2], p[3]);
                let t = (gm * (u[0] + vos) / imax).tanh();
                f[0] = imax * t;
                g[0] = [gm * (1.0 - t * t), 0.0];
                // the rails: the stage's node cannot go past them
                let (i, di) = rail_clamp(u[1], vhi);
                f[1] = i;
                g[1] = [0.0, di];
            }
            DevKind::Rail => {
                let (i, di) = rail_clamp(u[0], p[3]);
                f[0] = i;
                g[0] = [di, 0.0];
            }
            DevKind::Switch => {
                let s = 1.0 / (1.0 + (-(u[1] - p[2]) / p[3]).exp());
                let gsw = p[1] + (p[0] - p[1]) * s;
                f[0] = u[0] * gsw;
                g[0] = [gsw, u[0] * (p[0] - p[1]) * s * (1.0 - s) / p[3]];
            }
        }
    }

    /// One sample: the three inputs in volts in, the two probes' voltages out. Allocates nothing; the Newton loop
    /// runs `MAX_IT` times at most.
    pub fn step(&mut self, ins: [f32; 3]) -> [f32; 2] {
        let (n, m, nb) = (self.n, self.ports.len(), self.branches.len());
        self.age_s += self.dt;
        let rails = RAIL_V * self.rail * (self.age_s / SOFT_START_S).min(1.0);
        // sources and the capacitors' memory
        self.r.fill(0.0);
        let src = [rails, -rails, ins[0] as f64, ins[1] as f64, ins[2] as f64];
        for k in 0..5 {
            self.r[k] = if src[k].is_finite() { src[k] } else { 0.0 } * self.src_g[k];
        }
        for c in &self.caps {
            let ieq = if c.euler { c.geq * c.v } else { c.geq * c.v + c.i };
            if c.a != X {
                self.r[c.a] += ieq;
            }
            if c.b != X {
                self.r[c.b] -= ieq;
            }
        }
        // what the linear network alone would do
        for row in 0..n {
            let mut acc = 0.0;
            for c in 0..n {
                acc += self.ainv[row * n + c] * self.r[c];
            }
            self.x[row] = acc;
        }
        if m > 0 {
            let mut z = [0.0f64; MAX_PORTS];
            for p in 0..m {
                let (hi, lo) = self.ports[p];
                z[p] = if hi != X { self.x[hi] } else { 0.0 } - if lo != X { self.x[lo] } else { 0.0 };
            }
            // the last sample's solution: where Newton starts, and what is kept if it does not settle
            let mut held = [0.0f64; MAX_PORTS];
            held[..m].copy_from_slice(&self.u);
            let mut settled = false;
            let mut it = 0;
            while it < MAX_IT {
                it += 1;
                // F(u) = u - z - K f(u), J = I - K df/du
                let mut jac = [[0.0f64; MAX_PORTS]; MAX_PORTS];
                let mut res = [0.0f64; MAX_PORTS];
                for p in 0..m {
                    jac[p][p] = 1.0;
                    res[p] = self.u[p] - z[p];
                }
                for d in &self.devs {
                    let mut g = [[0.0; 2]; 3];
                    Board::eval(d, &self.u[d.p0..d.p0 + d.np], &mut self.f[d.b0..d.b0 + d.nb], &mut g);
                    for p in 0..m {
                        for b in 0..d.nb {
                            let k = self.k[p * nb + d.b0 + b];
                            res[p] -= k * self.f[d.b0 + b];
                            for q in 0..d.np {
                                jac[p][d.p0 + q] -= k * g[b][q];
                            }
                        }
                    }
                }
                // solve J du = -F by elimination with partial pivoting
                let mut ok = true;
                for col in 0..m {
                    let mut best = col;
                    for r in col + 1..m {
                        if jac[r][col].abs() > jac[best][col].abs() {
                            best = r;
                        }
                    }
                    if jac[best][col].abs() < 1e-30 || !jac[best][col].is_finite() {
                        ok = false;
                        break;
                    }
                    jac.swap(col, best);
                    res.swap(col, best);
                    for r in col + 1..m {
                        let fct = jac[r][col] / jac[col][col];
                        if fct != 0.0 {
                            for c in col..m {
                                jac[r][c] -= fct * jac[col][c];
                            }
                            res[r] -= fct * res[col];
                        }
                    }
                }
                if !ok {
                    break;
                }
                let mut worst = 0.0f64;
                for p in (0..m).rev() {
                    let mut acc = -res[p];
                    for c in p + 1..m {
                        acc -= jac[p][c] * res[c];
                    }
                    // `res` now holds the step for the rows already solved
                    res[p] = acc / jac[p][p];
                }
                let vth = vt(self.t_c);
                // a board with two stable states (a comparator fed back on itself) can make Newton step from one
                // to the other and back for ever: after half the allowance the steps are halved, which ends that
                let damp = if it > MAX_IT / 2 { 0.5 } else { 1.0 };
                for p in 0..m {
                    let old = self.u[p];
                    let mut new = old + damp * res[p];
                    if self.junction[p] && new > 0.5 && (new - old).abs() > 2.0 * vth {
                        // the usual junction limiting: an exponential must be approached, not jumped onto
                        new = if old > 0.0 { old + vth * (1.0 + (new - old) / vth).max(1e-9).ln() } else { vth * (new / vth).ln() };
                    }
                    let knee = self.knee[p];
                    if knee > 0.0 && -new - knee > 0.5 && (new - old).abs() > 2.0 * vth {
                        // the same for a zener's reverse knee, measured from the zener voltage
                        let (o, n) = (-old - knee, -new - knee);
                        let lim = if o > 0.0 { o + vth * (1.0 + (n - o) / vth).max(1e-9).ln() } else { vth * (n / vth).ln() };
                        new = -lim - knee;
                    }
                    if !new.is_finite() {
                        new = 0.0;
                    }
                    worst = worst.max((new - old).abs());
                    self.u[p] = new.clamp(-200.0, 200.0);
                }
                if worst < 1e-6 {
                    settled = true;
                    break;
                }
            }
            self.last_iterations = it as u32;
            // the currents at the voltages found
            for d in &self.devs {
                let mut g = [[0.0; 2]; 3];
                Board::eval(d, &self.u[d.p0..d.p0 + d.np], &mut self.f[d.b0..d.b0 + d.nb], &mut g);
            }
            if !settled {
                self.unsettled = self.unsettled.saturating_add(1);
                // no answer this sample. The unfinished step is kept as the next sample's start (it is usually on
                // its way), unless it asks for absurd currents: then the devices keep the voltages they had
                if self.f.iter().any(|i| !i.is_finite() || i.abs() > 10.0) {
                    self.u.copy_from_slice(&held[..m]);
                    for d in &self.devs {
                        let mut g = [[0.0; 2]; 3];
                        Board::eval(d, &self.u[d.p0..d.p0 + d.np], &mut self.f[d.b0..d.b0 + d.nb], &mut g);
                    }
                }
            }
            // their effect on every node
            for row in 0..n {
                let mut acc = 0.0;
                for j in 0..nb {
                    acc += self.s[row * nb + j] * self.f[j];
                }
                self.x[row] += acc;
            }
        }
        // never hand on a non-finite or runaway result: clear the board's memory instead
        if self.x.iter().any(|v| !v.is_finite()) {
            self.blowups = self.blowups.saturating_add(1);
            let age = self.age_s;
            self.reset();
            self.age_s = age;
            return [0.0; 2];
        }
        // a node nothing holds (an unsettled sample pushing a current into a floating node) is kept within a
        // kilovolt, so the capacitors never remember an absurd voltage
        for v in self.x.iter_mut() {
            *v = v.clamp(-1e3, 1e3);
        }
        for c in &mut self.caps {
            let v = if c.a != X { self.x[c.a] } else { 0.0 } - if c.b != X { self.x[c.b] } else { 0.0 };
            c.i = if c.euler { c.geq * (v - c.v) } else { c.geq * (v - c.v) - c.i };
            c.v = v;
        }
        std::array::from_fn(|k| if self.probes[k] != X { (self.x[self.probes[k]] as f32).clamp(-100.0, 100.0) } else { 0.0 })
    }
}

/// The boards the BENCH starts from. Original textbook circuits with generic names.
pub mod starters {
    use super::*;
    pub const NAMES: [&str; 6] = ["RC LOWPASS", "CLIPPER", "TAIL PAIR", "OP GAIN", "OTA VCA", "BARE BOARD"];
    pub const LESSONS: [&str; 6] = [
        "Wear the capacitor and the corner moves",
        "Two unlike diodes: each knee is its own part",
        "The tanh every transistor filter is made of",
        "Gain is a ratio of two resistors",
        "GATE opens the OTA cell",
        "Ground, rails, three inputs and nothing else",
    ];
    const N1: u8 = FIRST_FREE;
    const N2: u8 = FIRST_FREE + 1;
    const N3: u8 = FIRST_FREE + 2;
    const N4: u8 = FIRST_FREE + 3;
    /// A resistor from IN A to the output node and a capacitor from there to ground: the corner is 1 / (2 pi R C).
    pub fn rc(r: f32, c: f32, electro: bool) -> Netlist {
        let mut n = Netlist::named(NAMES[0]);
        n.add(Comp::new(El::R, &[IN_A, N1]).val(r));
        n.add(Comp::new(if electro { El::CElectro } else { El::CFilm }, &[N1, GND]).val(c));
        n.add(Comp::new(El::Probe, &[N1]));
        n
    }
    /// A resistor into a silicon diode one way and a germanium one the other: lopsided, so every harmonic is there.
    pub fn clipper() -> Netlist {
        let mut n = Netlist::named(NAMES[1]);
        n.add(Comp::new(El::R, &[IN_A, N1]).val(10e3));
        n.add(Comp::new(El::DSi, &[N1, GND]));
        n.add(Comp::new(El::DGe, &[GND, N1]));
        n.add(Comp::new(El::Probe, &[N1]));
        n
    }
    /// Two transistors sharing a tail resistor: IN A on one base, ground on the other, the output across the
    /// collector resistors (probe 1 on the first collector, probe 2 on the second).
    pub fn pair() -> Netlist {
        let mut n = Netlist::named(NAMES[2]);
        n.add(Comp::new(El::Npn, &[N1, IN_A, N3]));
        n.add(Comp::new(El::Npn, &[N2, GND, N3]));
        n.add(Comp::new(El::R, &[VPOS, N1]).val(10e3));
        n.add(Comp::new(El::R, &[VPOS, N2]).val(10e3));
        n.add(Comp::new(El::R, &[N3, VNEG]).val(143e3));
        n.add(Comp::new(El::Probe, &[N1]));
        n.add(Comp::new(El::Probe, &[N2]));
        n
    }
    /// An inverting amplifier: gain = -R2 / R1 (here -4.7).
    pub fn gain() -> Netlist {
        let mut n = Netlist::named(NAMES[3]);
        n.add(Comp::new(El::R, &[IN_A, N1]).val(10e3));
        n.add(Comp::new(El::R, &[N1, N2]).val(47e3));
        n.add(Comp::new(El::OpAmp, &[GND, N1, N2]));
        n.add(Comp::new(El::Probe, &[N2]));
        n
    }
    /// An OTA with its input divided down and its bias from GATE, into a load resistor and an op-amp buffer.
    pub fn vca() -> Netlist {
        let mut n = Netlist::named(NAMES[4]);
        n.add(Comp::new(El::R, &[IN_A, N1]).val(100e3));
        n.add(Comp::new(El::R, &[N1, GND]).val(220.0));
        n.add(Comp::new(El::Ota, &[N1, GND, N2, GATE]));
        n.add(Comp::new(El::R, &[N2, GND]).val(47e3));
        n.add(Comp::new(El::OpAmp, &[N2, N3, N3]));
        n.add(Comp::new(El::Probe, &[N3]));
        let _ = N4;
        n
    }
    pub fn build(i: usize) -> Netlist {
        match i {
            0 => rc(10e3, 10e-9, false),
            1 => clipper(),
            2 => pair(),
            3 => gain(),
            4 => vca(),
            _ => Netlist::named(NAMES[5]),
        }
    }
}

impl Board {
    /// A new unit: every part is drawn again for `serial`, in place (nothing is allocated).
    pub fn reseed(&mut self, serial: u32, path: u32) {
        for (i, p) in self.parts.iter_mut().enumerate() {
            if let Some(p) = p {
                *p = Part::from_spec(p.spec, serial, path ^ 0xB0A2_0000u32.wrapping_add(i as u32 * 0x101));
            }
        }
        self.a_last.fill(f64::NAN);
    }
}

// ---- a board wrapped as a block: the BENCH's work, playable on the PATCH page ----
use super::blocks::{BlockImpl, Buf, Ctx, Upd, MAXI, MAXK, MAXO};

/// How many of a board's pots the block's knobs turn, and how many of its parts the WEAR page can reach.
pub const BOARD_KNOBS: usize = 4;

#[derive(Clone)]
pub struct BoardBlock {
    path: u32,
    board: Option<Board>,
    os: usize,
    last: [f32; 3],
}
impl BoardBlock {
    /// Compiles `net` for unit `serial`. A board that cannot run makes a block that is silent (the patch compiler
    /// refuses such a board before it gets here, with the fault in plain words).
    pub fn new(net: &Netlist, serial: u32, path: u32) -> BoardBlock {
        BoardBlock { path, board: Board::compile(net, serial, path).ok(), os: 1, last: [0.0; 3] }
    }
    pub fn board(&self) -> Option<&Board> {
        self.board.as_ref()
    }
}
impl BlockImpl for BoardBlock {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        self.board.as_ref().map_or(0, |b| b.part_count().min(super::graph::PART_SLOTS))
    }
    fn part(&self, i: usize) -> Part {
        self.board.as_ref().expect("a block without a board has no parts").part(i)
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        self.board.as_mut().expect("a block without a board has no parts").part_mut(i)
    }
    fn reseed(&mut self, serial: u32) {
        if let Some(b) = self.board.as_mut() {
            b.reseed(serial, self.path);
        }
    }
    fn update(&mut self, u: &Upd, knob: &[f32; MAXK]) {
        if let Some(b) = self.board.as_mut() {
            for k in 0..BOARD_KNOBS {
                b.set_pot(k, knob[k]);
            }
            // a board that has lost its solution (a pot at a dead end) keeps its last good matrices
            let _ = b.refresh(u.env, u.th.res, u.rail.ratio, u.sr * self.os as f32);
        }
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        // HIGH runs the board twice per sample; the new rate takes effect at the next control update
        self.os = if c.quality >= 2 { 2 } else { 1 };
        let Some(b) = self.board.as_mut() else {
            o[0][..n].fill(0.0);
            o[1][..n].fill(0.0);
            return;
        };
        let twice = (b.dt * c.sr as f64) < 0.75;
        for s in 0..n {
            let x = [i[0][s], i[1][s], i[2][s]];
            let y = if twice {
                let mid = b.step([0.5 * (self.last[0] + x[0]), 0.5 * (self.last[1] + x[1]), 0.5 * (self.last[2] + x[2])]);
                let end = b.step(x);
                [0.5 * (mid[0] + end[0]), 0.5 * (mid[1] + end[1])]
            } else {
                b.step(x)
            };
            self.last = x;
            o[0][s] = y[0];
            o[1][s] = y[1];
        }
    }
}
