//! The BENCH's schematic view: a board drawn as symbols and wires, laid out from the netlist with no help from the
//! player. The layout is data (`layout`), so the tests assert it: no two symbols overlap, no wire of one node lies
//! along a wire of another or runs through a symbol, every pin reaches its node.
//!
//! How a board is laid out. Every node that carries signal (the three inputs and the free nodes) is a vertical line,
//! a "bus", in a column of its own; the columns run left to right in the order the signal reaches them from the
//! inputs. V+ is a rail along the top and ground a rail along the bottom. A two-pin part from a node to V+ or to
//! ground stands upright on its node's bus between the bus and the rail; a probe is a flag on top of its node. Every
//! other part has a lane of its own across the middle: a two-pin part between two nodes lies on its lane between
//! their buses; a transistor, a pot, a chip or a switch sits right of its leftmost node and each of its pins runs
//! along the lane to its bus. A pin on a rail that is not reached that way ends in a ground symbol or a rail flag.
use super::discrete::{node_name, Comp, El, Netlist, GND, IN_A, VNEG, VPOS};
use super::ui::Rect;
use crate::apps::pedalboard::canvas::{Canvas, Fnt};

/// The box a symbol is drawn in (and the finger target of a part): 48 px square.
pub const BOX: i32 = 48;
/// The least width of a node's column, and the extra width per upright part beyond the first.
pub const COL_W: i32 = 136;
pub const SLOT_W: i32 = 80;
/// The height of a lane for a two-pin part and for a part with more pins.
pub const LANE_2: i32 = 72;
pub const LANE_N: i32 = 108;
/// Under this scale the sheet's words (16 px type, never drawn smaller) are left out: they would lie on each other.
pub const TEXT_SCALE: f32 = 0.75;
const MARGIN_X: i32 = 44;
const RAIL_Y: i32 = 6;
const UP_ROW: i32 = RAIL_Y + 6 + BOX / 2;
const LABEL_GAP: i32 = 18;

/// How a two-pin symbol is turned: pin 0 at the left, right, top or bottom.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Turn {
    Right,
    Left,
    Down,
    Up,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sym {
    pub comp: usize,
    pub el: El,
    /// the centre of its 48 px box
    pub cx: i32,
    pub cy: i32,
    pub turn: Turn,
    /// where each pin's lead ends
    pub pins: [(i32, i32); 4],
}
impl Sym {
    pub fn rect(&self) -> Rect {
        Rect::new(self.cx - BOX / 2, self.cy - BOX / 2, BOX, BOX)
    }
}
/// A straight piece of wire (always horizontal or vertical) belonging to one node.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wire {
    pub node: u8,
    pub a: (i32, i32),
    pub b: (i32, i32),
}
/// The end of a pin that is on a rail without a wire to it: a ground symbol or a rail flag. `dir` is the way the
/// stub leaves the pin (0 left, 1 right, 2 up, 3 down).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tag {
    pub node: u8,
    pub at: (i32, i32),
    pub dir: u8,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Schem {
    pub syms: Vec<Sym>,
    pub wires: Vec<Wire>,
    pub tags: Vec<Tag>,
    /// the name of each bus and where it is written (the left end of the text)
    pub labels: Vec<(u8, i32, i32)>,
    /// where each part's label (R1, C2 ...) is written: (part, left end of the text, top); probes carry a number instead
    pub names: Vec<(usize, i32, i32)>,
    /// junctions: where a wire ends on a bus
    pub dots: Vec<(i32, i32)>,
    /// each signal node's bus: (node, x, top, bottom)
    pub buses: Vec<(u8, i32, i32, i32)>,
    /// the V+ rail and the ground rail (y), drawn across the whole width
    /// the stacked parts, top to bottom: (part, top y, bottom y) of the lane each has; the parts a hand can move
    pub lanes: Vec<(usize, i32, i32)>,
    pub rail_top: i32,
    pub rail_gnd: i32,
    pub w: i32,
    pub h: i32,
}

fn signal(n: u8) -> bool {
    n >= IN_A
}
/// Where each pin's lead ends, relative to the centre of the box, for a part with a lane of its own.
pub fn terminals(el: El) -> &'static [(i32, i32)] {
    match el {
        El::Pot => &[(-24, 0), (0, -24), (24, 0)],
        El::Npn | El::Pnp | El::Jfet => &[(12, -24), (-24, 0), (12, 24)],
        El::OpAmp | El::Comparator => &[(-24, 12), (-24, -12), (24, 0)],
        El::Ota => &[(-24, 12), (-24, -12), (24, 0), (0, 24)],
        El::Switch => &[(-24, 0), (24, 0), (0, 24)],
        El::Probe => &[(0, 24)],
        _ => &[(-24, 0), (24, 0)],
    }
}

impl Schem {
    /// The part whose box holds the point (in schematic coordinates).
    pub fn pick(&self, x: i32, y: i32) -> Option<usize> {
        self.syms.iter().find(|s| s.rect().contains(x as f32, y as f32)).map(|s| s.comp)
    }
    pub fn sym(&self, comp: usize) -> Option<&Sym> {
        self.syms.iter().find(|s| s.comp == comp)
    }
}

/// Lays a netlist out as a schematic.
pub fn layout(net: &Netlist) -> Schem {
    layout_keyed(net, &[])
}

/// The same with the parts' places set by hand: the parts that have a lane of their own are stacked in the order of
/// `keys` (one number per part, the smaller first, equal keys in the board's order). Keys that do not match the
/// board (a part was added or removed since) are ignored.
pub fn layout_keyed(net: &Netlist, keys: &[f32]) -> Schem {
    let mut s = Schem::default();
    let pins = |c: &Comp| c.n[..c.el.pins().len()].to_vec();
    // the signal nodes, in the order the signal reaches them: breadth-first from the inputs through the parts
    let mut used: Vec<u8> = net.comps.iter().flat_map(|c| pins(c)).filter(|n| signal(*n)).collect();
    used.sort_unstable();
    used.dedup();
    let mut order: Vec<u8> = used.iter().copied().filter(|n| *n < super::discrete::FIRST_FREE).collect();
    let mut at = 0;
    while order.len() < used.len() {
        if at == order.len() {
            // nothing more to reach: the lowest node not yet placed starts again
            order.push(*used.iter().find(|n| !order.contains(n)).expect("a node is left"));
        }
        let n = order[at];
        at += 1;
        for c in &net.comps {
            let p = pins(c);
            if p.contains(&n) {
                for m in p {
                    if signal(m) && !order.contains(&m) {
                        order.push(m);
                    }
                }
            }
        }
    }
    // what kind of place each part gets
    #[derive(Clone, Copy, PartialEq)]
    enum Place {
        Up(u8),
        Down(u8),
        Lane,
    }
    let place = |c: &Comp| -> Place {
        let p = pins(c);
        match c.el {
            El::Probe if signal(p[0]) => Place::Up(p[0]),
            El::R | El::CFilm | El::CCeramic | El::CElectro | El::DSi | El::DSchottky | El::DGe | El::DLed | El::DZener => match (p[0], p[1]) {
                (a, VPOS) | (VPOS, a) if signal(a) => Place::Up(a),
                (a, GND) | (GND, a) if signal(a) => Place::Down(a),
                _ => Place::Lane,
            },
            _ => Place::Lane,
        }
    };
    let places: Vec<Place> = net.comps.iter().map(place).collect();
    // columns: wide enough for the upright parts that stand on the node
    let count = |n: u8, up: bool| places.iter().filter(|p| **p == if up { Place::Up(n) } else { Place::Down(n) }).count() as i32;
    let mut bus_x = std::collections::BTreeMap::new();
    let mut x = MARGIN_X;
    for n in &order {
        bus_x.insert(*n, x);
        x += COL_W.max(COL_W - SLOT_W + SLOT_W * count(*n, true).max(count(*n, false)));
    }
    // a last column for parts that touch no signal node at all
    let spare_x = x;
    // rows
    let lanes_top = UP_ROW + BOX / 2 + LABEL_GAP;
    let mut lane_y = Vec::new();
    let mut y = lanes_top;
    let key = |i: usize| if keys.len() == net.comps.len() { keys[i] } else { i as f32 };
    let mut stack: Vec<usize> = (0..net.comps.len()).filter(|i| places[*i] == Place::Lane).collect();
    stack.sort_by(|a, b| key(*a).total_cmp(&key(*b)));
    for i in stack {
        let c = &net.comps[i];
        // (a two-pin part with both ends on one node needs the room of a part with more pins for its way round)
        let h = if c.el.pins().len() == 2 && c.n[0] != c.n[1] { LANE_2 } else { LANE_N };
        lane_y.push((i, y + h / 2));
        s.lanes.push((i, y, y + h));
        y += h;
    }
    let down_row = y.max(lanes_top + LANE_2) + 6 + BOX / 2;
    s.rail_top = RAIL_Y;
    s.rail_gnd = down_row + BOX / 2 + 6;
    s.h = s.rail_gnd + 22;
    let mut ends: Vec<(u8, i32)> = Vec::new();
    let touch = |node: u8, y: i32, ends: &mut Vec<(u8, i32)>| ends.push((node, y));
    // upright parts and probes
    let mut slot_up = std::collections::BTreeMap::new();
    let mut slot_down = std::collections::BTreeMap::new();
    for (i, c) in net.comps.iter().enumerate() {
        let (node, up) = match places[i] {
            Place::Up(n) => (n, true),
            Place::Down(n) => (n, false),
            Place::Lane => continue,
        };
        let slot = {
            let m = if up { &mut slot_up } else { &mut slot_down };
            let k = m.entry(node).or_insert(0);
            *k += 1;
            *k - 1
        };
        let bx = bus_x[&node];
        let (cx, cy) = (bx + slot * SLOT_W, if up { UP_ROW } else { down_row });
        // the end on the node is the one nearer the lanes
        let (near, far) = if up { (cy + BOX / 2, cy - BOX / 2) } else { (cy - BOX / 2, cy + BOX / 2) };
        let node_first = c.el == El::Probe || c.n[0] == node;
        let turn = match (up, node_first) {
            (true, true) => Turn::Up,
            (true, false) => Turn::Down,
            (false, true) => Turn::Down,
            (false, false) => Turn::Up,
        };
        let mut pins = [(cx, near); 4];
        if c.el != El::Probe {
            pins[if node_first { 1 } else { 0 }] = (cx, far);
            let rail = if up { VPOS } else { GND };
            s.wires.push(Wire { node: rail, a: (cx, far), b: (cx, if up { s.rail_top } else { s.rail_gnd }) });
        }
        s.syms.push(Sym { comp: i, el: c.el, cx, cy, turn, pins });
        if c.el != El::Probe {
            s.names.push((i, cx + BOX / 2 + 2, cy - 8));
        }
        if slot > 0 {
            // a jog from the bus to the part, just clear of the box
            let jy = if up { near + 8 } else { near - 8 };
            s.wires.push(Wire { node, a: (bx, jy), b: (cx, jy) });
            s.wires.push(Wire { node, a: (cx, jy), b: (cx, near) });
            touch(node, jy, &mut ends);
            s.dots.push((bx, jy));
        } else {
            touch(node, near, &mut ends);
        }
    }
    // parts with a lane
    for (i, cy) in lane_y {
        let c = &net.comps[i];
        let p = pins(c);
        let two = c.el.pins().len() == 2 && c.el != El::Probe;
        let left = p.iter().copied().filter(|n| signal(*n)).map(|n| bus_x[&n]).min();
        let cx = left.unwrap_or(spare_x) + SLOT_W;
        // a two-pin part lies with its first pin toward the bus further left
        let flip = two && signal(p[1]) && (!signal(p[0]) || bus_x[&p[1]] < bus_x[&p[0]]);
        let term = terminals(c.el);
        let mut sym = Sym { comp: i, el: c.el, cx, cy, turn: if flip { Turn::Left } else { Turn::Right }, pins: [(cx, cy); 4] };
        for (k, t) in term.iter().enumerate() {
            let (dx, dy) = if flip { (-t.0, t.1) } else { *t };
            let (tx, ty) = (cx + dx, cy + dy);
            sym.pins[k] = (tx, ty);
            let node = p[k];
            // which way the lead leaves the box
            let dir: u8 = if dy <= -BOX / 2 {
                2
            } else if dy >= BOX / 2 {
                3
            } else if dx < 0 {
                0
            } else {
                1
            };
            if !signal(node) {
                let at = match dir {
                    0 => (tx - 10, ty),
                    1 => (tx + 10, ty),
                    2 => (tx, ty - 10),
                    _ => (tx, ty + 10),
                };
                s.wires.push(Wire { node, a: (tx, ty), b: at });
                s.tags.push(Tag { node, at, dir });
                continue;
            }
            let bx = bus_x[&node];
            // a track of its own above or below the box, for a lead that cannot run straight to its bus
            // (leads from the sides go over the top, which keeps the room under the box's right for its label)
            let track = if dy <= 0 { cy - BOX / 2 - 8 - 6 * k as i32 } else { cy + BOX / 2 + 8 + 6 * k as i32 };
            let straight = (dir == 0 && bx < tx) || (dir == 1 && bx > tx);
            if straight {
                s.wires.push(Wire { node, a: (tx, ty), b: (bx, ty) });
                touch(node, ty, &mut ends);
                s.dots.push((bx, ty));
            } else {
                // out of the box, along its own track, to the bus
                let out = match dir {
                    0 => (tx - 8 - 4 * k as i32, ty),
                    1 => (tx + 8 + 4 * k as i32, ty),
                    _ => (tx, ty),
                };
                if out != (tx, ty) {
                    s.wires.push(Wire { node, a: (tx, ty), b: out });
                }
                s.wires.push(Wire { node, a: out, b: (out.0, track) });
                s.wires.push(Wire { node, a: (out.0, track), b: (bx, track) });
                touch(node, track, &mut ends);
                s.dots.push((bx, track));
            }
        }
        s.syms.push(sym);
        if c.el != El::Probe {
            let len = net.label(i).len() as i32;
            s.names.push(if two { (i, cx - 4 * len, cy - BOX / 2 - 20) } else { (i, cx + 28, cy + 10) });
        }
    }
    // the buses: from the highest to the lowest thing that touches them, and a name beside the top
    for n in &order {
        let ys: Vec<i32> = ends.iter().filter(|(m, _)| m == n).map(|(_, y)| *y).collect();
        let (top, bot) = (ys.iter().copied().min().unwrap_or(lanes_top), ys.iter().copied().max().unwrap_or(lanes_top));
        let bx = bus_x[n];
        s.buses.push((*n, bx, top, bot));
        if bot > top {
            s.wires.push(Wire { node: *n, a: (bx, top), b: (bx, bot) });
        }
        let name = node_name(*n);
        s.labels.push((*n, bx - 6 - 8 * name.len() as i32, lanes_top - LABEL_GAP + 1));
    }
    // a dot only where something joins a bus part-way along it
    let buses = s.buses.clone();
    s.dots.retain(|d| buses.iter().any(|(_, x, top, bot)| *x == d.0 && d.1 > *top && d.1 < *bot));
    s.w = spare_x + COL_W;
    s.syms.sort_by_key(|y| y.comp);
    s
}

// ---- drawing ----

/// A line clipped to `clip` (Liang-Barsky); nothing of the schematic is drawn outside its window.
pub fn line_in(c: &mut Canvas, clip: Rect, a: (f32, f32), b: (f32, f32), t: f32, col: u32) {
    // (the line has a width and round ends: its middle stays that far inside)
    let m = t * 0.5 + 1.0;
    let (x0, y0, x1, y1) = (clip.x as f32 + m, clip.y as f32 + m, (clip.x + clip.w) as f32 - m, (clip.y + clip.h) as f32 - m);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for (p, q) in [(-dx, a.0 - x0), (dx, x1 - a.0), (-dy, a.1 - y0), (dy, y1 - a.1)] {
        if p == 0.0 {
            if q < 0.0 {
                return;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                lo = lo.max(r);
            } else {
                hi = hi.min(r);
            }
        }
    }
    if lo < hi {
        c.line(a.0 + lo * dx, a.1 + lo * dy, a.0 + hi * dx, a.1 + hi * dy, t, col);
    }
}

/// Draws the symbol of a part with its box centred on (cx, cy) on the screen.
pub fn draw_symbol(c: &mut Canvas, clip: Rect, el: El, at: (f32, f32), k: f32, turn: Turn, col: u32, number: usize) {
    let (cx, cy) = at;
    // symbols are drawn lying down with pin 0 at the left; `turn` maps that onto the screen
    let map = |u: f32, v: f32| -> (f32, f32) {
        match turn {
            Turn::Right => (cx + k * u, cy + k * v),
            Turn::Left => (cx - k * u, cy + k * v),
            Turn::Down => (cx + k * v, cy + k * u),
            Turn::Up => (cx + k * v, cy - k * u),
        }
    };
    let mut poly = |pts: &[(f32, f32)]| {
        for w in pts.windows(2) {
            line_in(c, clip, map(w[0].0, w[0].1), map(w[1].0, w[1].1), 2.0, col);
        }
    };
    let zig: [(f32, f32); 9] = [(-24.0, 0.0), (-15.0, 0.0), (-11.0, -7.0), (-5.0, 7.0), (0.0, -7.0), (5.0, 7.0), (11.0, -7.0), (15.0, 0.0), (24.0, 0.0)];
    let diode = |poly: &mut dyn FnMut(&[(f32, f32)])| {
        poly(&[(-24.0, 0.0), (-8.0, 0.0)]);
        poly(&[(-8.0, -9.0), (-8.0, 9.0), (8.0, 0.0), (-8.0, -9.0)]);
        poly(&[(8.0, -9.0), (8.0, 9.0)]);
        poly(&[(8.0, 0.0), (24.0, 0.0)]);
    };
    match el {
        El::R => poly(&zig),
        El::Pot => {
            poly(&zig);
            poly(&[(0.0, -24.0), (0.0, -9.0)]);
            poly(&[(-4.0, -14.0), (0.0, -9.0), (4.0, -14.0)]);
        }
        El::CFilm | El::CCeramic | El::CElectro => {
            poly(&[(-24.0, 0.0), (-4.0, 0.0)]);
            poly(&[(-4.0, -12.0), (-4.0, 12.0)]);
            poly(&[(4.0, 0.0), (24.0, 0.0)]);
            if el == El::CElectro {
                // the curved plate and a plus beside the other
                poly(&[(8.0, -12.0), (4.0, -6.0), (4.0, 6.0), (8.0, 12.0)]);
                poly(&[(-16.0, -10.0), (-10.0, -10.0)]);
                poly(&[(-13.0, -13.0), (-13.0, -7.0)]);
            } else {
                poly(&[(4.0, -12.0), (4.0, 12.0)]);
                if el == El::CCeramic {
                    poly(&[(-1.0, -12.0), (-1.0, 12.0)]);
                }
            }
        }
        El::DSi => diode(&mut poly),
        El::DGe => {
            // (germanium: the same symbol with a second bar)
            diode(&mut poly);
            poly(&[(12.0, -9.0), (12.0, 9.0)]);
        }
        El::DSchottky => {
            diode(&mut poly);
            poly(&[(8.0, -9.0), (12.0, -9.0), (12.0, -5.0)]);
            poly(&[(8.0, 9.0), (4.0, 9.0), (4.0, 5.0)]);
        }
        El::DZener => {
            diode(&mut poly);
            poly(&[(8.0, -9.0), (12.0, -13.0)]);
            poly(&[(8.0, 9.0), (4.0, 13.0)]);
        }
        El::DLed => {
            diode(&mut poly);
            poly(&[(0.0, -12.0), (6.0, -20.0), (2.0, -19.0)]);
            poly(&[(7.0, -10.0), (13.0, -18.0), (9.0, -17.0)]);
        }
        El::Npn | El::Pnp => {
            poly(&[(-24.0, 0.0), (-6.0, 0.0)]);
            poly(&[(-6.0, -11.0), (-6.0, 11.0)]);
            poly(&[(-6.0, -5.0), (12.0, -15.0), (12.0, -24.0)]);
            poly(&[(-6.0, 5.0), (12.0, 15.0), (12.0, 24.0)]);
            if el == El::Npn {
                poly(&[(4.0, 15.0), (12.0, 15.0), (8.0, 8.0)]);
            } else {
                poly(&[(2.0, 5.0), (-6.0, 5.0), (-1.0, 12.0)]);
            }
        }
        El::Jfet => {
            poly(&[(-24.0, 0.0), (-4.0, 0.0)]);
            poly(&[(-10.0, -4.0), (-4.0, 0.0), (-10.0, 4.0)]);
            poly(&[(-4.0, -13.0), (-4.0, 13.0)]);
            poly(&[(-4.0, -9.0), (12.0, -9.0), (12.0, -24.0)]);
            poly(&[(-4.0, 9.0), (12.0, 9.0), (12.0, 24.0)]);
        }
        El::OpAmp | El::Comparator | El::Ota => {
            let tip = if el == El::Ota { 12.0 } else { 18.0 };
            if el == El::Ota {
                poly(&[(-16.0, -21.0), (-16.0, 21.0), (tip, 9.0), (tip, -9.0), (-16.0, -21.0)]);
                poly(&[(0.0, 24.0), (0.0, 15.0)]);
            } else {
                poly(&[(-16.0, -21.0), (-16.0, 21.0), (tip, 0.0), (-16.0, -21.0)]);
            }
            poly(&[(-24.0, -12.0), (-16.0, -12.0)]);
            poly(&[(-24.0, 12.0), (-16.0, 12.0)]);
            poly(&[(tip, 0.0), (24.0, 0.0)]);
            // minus at the top input, plus at the bottom one
            poly(&[(-13.0, -12.0), (-7.0, -12.0)]);
            poly(&[(-13.0, 12.0), (-7.0, 12.0)]);
            poly(&[(-10.0, 9.0), (-10.0, 15.0)]);
            if el == El::Comparator {
                poly(&[(-3.0, 4.0), (2.0, 4.0), (2.0, -4.0), (7.0, -4.0)]);
            }
        }
        El::Switch => {
            poly(&[(-24.0, 0.0), (-10.0, 0.0), (9.0, -11.0)]);
            poly(&[(10.0, 0.0), (24.0, 0.0)]);
            poly(&[(0.0, 24.0), (0.0, 18.0)]);
            poly(&[(0.0, 13.0), (0.0, 7.0)]);
            poly(&[(0.0, 2.0), (0.0, -4.0)]);
        }
        El::Probe => {
            // a flag on its node: a ring with the probe's number
            poly(&[(-24.0, 0.0), (-8.0, 0.0)]);
            let (px, py) = map(4.0, 0.0);
            let half = (13.0 * k).ceil() as i32;
            let r = Rect::new(px as i32 - half, py as i32 - half, 2 * half, 2 * half);
            if r.x >= clip.x && r.y >= clip.y && r.x + r.w <= clip.x + clip.w && r.y + r.h <= clip.y + clip.h {
                c.ring(px, py, 12.0 * k, 2.0, col);
                // (the number is 16 px type: it is left out when the ring is too small to hold it)
                if k >= TEXT_SCALE {
                    c.text(&format!("{number}"), px as i32, py as i32 - 8, Fnt::M, 1, col, 0);
                }
            }
        }
    }
}

/// Draws a ground symbol or a rail flag at the end of a stub.
pub fn draw_tag(c: &mut Canvas, clip: Rect, t: &Tag, at: (f32, f32), k: f32, col: u32) {
    let (x, y) = at;
    if t.node == GND {
        // three bars, across the way the stub runs
        for (k, half) in [(0.0f32, 8.0f32 * k), (4.0 * k, 5.0 * k), (8.0 * k, 2.0 * k)] {
            let (a, b) = match t.dir {
                0 => ((x - k, y - half), (x - k, y + half)),
                1 => ((x + k, y - half), (x + k, y + half)),
                2 => ((x - half, y - k), (x + half, y - k)),
                _ => ((x - half, y + k), (x + half, y + k)),
            };
            line_in(c, clip, a, b, 2.0, col);
        }
    } else {
        // a rail flag: a bar and the rail's sign
        let (a, b) = if t.dir < 2 { ((x, y - 7.0 * k), (x, y + 7.0 * k)) } else { ((x - 7.0 * k, y), (x + 7.0 * k, y)) };
        line_in(c, clip, a, b, 2.0, col);
        let (tx, ty) = match t.dir {
            0 => (x as i32 - 12, y as i32 - 8),
            1 => (x as i32 + 4, y as i32 - 8),
            2 => (x as i32 - 4, y as i32 - 18),
            _ => (x as i32 - 4, y as i32 + 3),
        };
        if k >= TEXT_SCALE && tx >= clip.x && ty >= clip.y && tx + 8 <= clip.x + clip.w && ty + 16 <= clip.y + clip.h {
            c.text(if t.node == VPOS { "+" } else { "-" }, tx, ty, Fnt::M, 1, col, -1);
        }
    }
}

/// The names the rails carry at their left end.
pub fn rail_name(node: u8) -> &'static str {
    if node == VPOS {
        "V+"
    } else if node == VNEG {
        "V-"
    } else {
        "GND"
    }
}
