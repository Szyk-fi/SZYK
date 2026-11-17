//! The DX7's 32 algorithms, as a picture.
//!
//! The wiring is read from the engine's own table (`FmCore::algorithms` in `vendor/dexed/msfa/fm_core.cc`, one flag
//! byte per operator, listed from operator 6 down to operator 1): the same flags the audio thread runs. `decode`
//! plays them through the two modulation buses and records, for every operator, which operators feed it, whether it
//! is a carrier (heard) and where the feedback loop runs. Nothing is typed in by hand, so the diagram cannot disagree
//! with what you hear. `layout` then puts the operators in rows: carriers along the bottom, each modulator above what
//! it feeds.

use std::sync::OnceLock;

/// `FmCore::algorithms`: bit 0-1 output bus (0 = the mix), bit 2 add to that bus, bit 4-5 input bus, bit 6 feedback in,
/// bit 7 feedback out.
const FLAGS: [[u8; 6]; 32] = [
    [0xc1, 0x11, 0x11, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0x11, 0x14, 0xc1, 0x14],
    [0xc1, 0x11, 0x14, 0x01, 0x11, 0x14],
    [0xc1, 0x11, 0x94, 0x01, 0x11, 0x14],
    [0xc1, 0x14, 0x01, 0x14, 0x01, 0x14],
    [0xc1, 0x94, 0x01, 0x14, 0x01, 0x14],
    [0xc1, 0x11, 0x05, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0xc5, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0x05, 0x14, 0xc1, 0x14],
    [0x01, 0x05, 0x14, 0xc1, 0x11, 0x14],
    [0xc1, 0x05, 0x14, 0x01, 0x11, 0x14],
    [0x01, 0x05, 0x05, 0x14, 0xc1, 0x14],
    [0xc1, 0x05, 0x05, 0x14, 0x01, 0x14],
    [0xc1, 0x05, 0x11, 0x14, 0x01, 0x14],
    [0x01, 0x05, 0x11, 0x14, 0xc1, 0x14],
    [0xc1, 0x11, 0x02, 0x25, 0x05, 0x14],
    [0x01, 0x11, 0x02, 0x25, 0xc5, 0x14],
    [0x01, 0x11, 0x11, 0xc5, 0x05, 0x14],
    [0xc1, 0x14, 0x14, 0x01, 0x11, 0x14],
    [0x01, 0x05, 0x14, 0xc1, 0x14, 0x14],
    [0x01, 0x14, 0x14, 0xc1, 0x14, 0x14],
    [0xc1, 0x14, 0x14, 0x14, 0x01, 0x14],
    [0xc1, 0x14, 0x14, 0x01, 0x14, 0x04],
    [0xc1, 0x14, 0x14, 0x14, 0x04, 0x04],
    [0xc1, 0x14, 0x14, 0x04, 0x04, 0x04],
    [0xc1, 0x05, 0x14, 0x01, 0x14, 0x04],
    [0x01, 0x05, 0x14, 0xc1, 0x14, 0x04],
    [0x04, 0xc1, 0x11, 0x14, 0x01, 0x14],
    [0xc1, 0x14, 0x01, 0x14, 0x04, 0x04],
    [0x04, 0xc1, 0x11, 0x14, 0x04, 0x04],
    [0xc1, 0x14, 0x04, 0x04, 0x04, 0x04],
    [0xc4, 0x04, 0x04, 0x04, 0x04, 0x04],
];

/// One algorithm's wiring. Operators are numbered 0 to 5 here, for the DX7's operators 1 to 6.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Algo {
    /// `feeds[i]`: bit `j` set when operator `j` modulates operator `i`.
    pub feeds: [u8; 6],
    /// Bit `i` set when operator `i` goes to the output.
    pub carriers: u8,
    /// The feedback loop: the operator whose output is fed back, and the operator it goes into (the same one for a
    /// plain self-feedback).
    pub fb_from: usize,
    pub fb_to: usize,
}

impl Algo {
    pub fn is_carrier(&self, op: usize) -> bool {
        self.carriers >> op & 1 == 1
    }
    pub fn n_carriers(&self) -> usize {
        self.carriers.count_ones() as usize
    }
    /// The operators that operator `op` modulates.
    pub fn targets(&self, op: usize) -> impl Iterator<Item = usize> + '_ {
        (0..6).filter(move |&j| self.feeds[j] >> op & 1 == 1)
    }
    /// The operators feeding `op`.
    pub fn sources(&self, op: usize) -> impl Iterator<Item = usize> + '_ {
        let m = self.feeds[op];
        (0..6).filter(move |&j| m >> j & 1 == 1)
    }
}

/// Reads one algorithm (0 to 31) out of the engine's flag table.
pub fn decode(alg: usize) -> Algo {
    let flags = &FLAGS[alg.min(31)];
    let mut bus = [0u8; 3];
    let mut a = Algo { feeds: [0; 6], carriers: 0, fb_from: 5, fb_to: 5 };
    for (i, &f) in flags.iter().enumerate() {
        let op = 5 - i;
        a.feeds[op] = match f >> 4 & 3 {
            0 => 0,
            1 => bus[1],
            _ => bus[2],
        };
        let out = (f & 3) as usize;
        if out == 0 {
            a.carriers |= 1 << op;
        } else if f & 4 != 0 {
            bus[out] |= 1 << op;
        } else {
            bus[out] = 1 << op;
        }
        if f & 0x40 != 0 {
            a.fb_to = op;
        }
        if f & 0x80 != 0 {
            a.fb_from = op;
        }
    }
    a
}

pub fn all() -> &'static [Algo; 32] {
    static ALL: OnceLock<[Algo; 32]> = OnceLock::new();
    ALL.get_or_init(|| std::array::from_fn(decode))
}

/// Where each operator sits: `x` in column units (0 at the left, `cols - 1` at the right), `row` counted from the top
/// (the operators furthest from the output), so the carriers are in the last row.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    pub x: f32,
    pub row: usize,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layout {
    pub at: [Place; 6],
    pub cols: f32,
    pub rows: usize,
}

pub fn layouts() -> &'static [Layout; 32] {
    static L: OnceLock<[Layout; 32]> = OnceLock::new();
    L.get_or_init(|| std::array::from_fn(compute_layout))
}

pub fn layout(alg: usize) -> &'static Layout {
    &layouts()[alg.min(31)]
}

fn compute_layout(alg: usize) -> Layout {
    let a = &all()[alg.min(31)];
    // depth: carriers 0, a modulator one more than the deepest thing it feeds
    let mut depth = [0usize; 6];
    for _ in 0..6 {
        for op in 0..6 {
            depth[op] = if a.is_carrier(op) { 0 } else { a.targets(op).map(|t| depth[t] + 1).max().unwrap_or(0) };
        }
    }
    let rows = depth.iter().copied().max().unwrap_or(0) + 1;
    let mut x = [0f32; 6];
    // carriers first, in operator order
    let mut next = 0.0;
    for op in 0..6 {
        if a.is_carrier(op) {
            x[op] = next;
            next += 1.0;
        }
    }
    for d in 1..rows {
        let mut in_row: Vec<usize> = (0..6).filter(|&op| depth[op] == d).collect();
        for &op in &in_row {
            let t: Vec<f32> = a.targets(op).map(|t| x[t]).collect();
            x[op] = if t.is_empty() { 0.0 } else { t.iter().sum::<f32>() / t.len() as f32 };
        }
        in_row.sort_by(|&p, &q| x[p].partial_cmp(&x[q]).unwrap().then(p.cmp(&q)));
        // one column apart at least, keeping the row centred where it was
        let before: f32 = in_row.iter().map(|&op| x[op]).sum::<f32>() / in_row.len().max(1) as f32;
        let mut cur = f32::NEG_INFINITY;
        for &op in &in_row {
            x[op] = if x[op] < cur + 1.0 { cur + 1.0 } else { x[op] };
            cur = x[op];
        }
        let after: f32 = in_row.iter().map(|&op| x[op]).sum::<f32>() / in_row.len().max(1) as f32;
        for &op in &in_row {
            x[op] += before - after;
        }
    }
    let lo = x.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = x.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut at = [Place { x: 0.0, row: 0 }; 6];
    for op in 0..6 {
        at[op] = Place { x: x[op] - lo, row: rows - 1 - depth[op] };
    }
    Layout { at, cols: hi - lo + 1.0, rows }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The DX7's printed algorithm chart: how many operators are heard in each of the 32.
    const CARRIERS: [usize; 32] = [2, 2, 2, 2, 3, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 3, 3, 4, 4, 4, 5, 5, 3, 3, 3, 4, 4, 5, 6];

    #[test]
    fn every_algorithm_has_the_carriers_the_chart_shows() {
        for i in 0..32 {
            assert_eq!(all()[i].n_carriers(), CARRIERS[i], "algorithm {}", i + 1);
        }
    }

    #[test]
    fn a_few_algorithms_read_the_way_the_chart_does() {
        // 1: 2 > 1 and 6 > 5 > 4 > 3, carriers 1 and 3, feedback on 6
        let a = &all()[0];
        assert_eq!(a.sources(0).collect::<Vec<_>>(), vec![1]);
        assert_eq!(a.sources(2).collect::<Vec<_>>(), vec![3]);
        assert_eq!(a.sources(3).collect::<Vec<_>>(), vec![4]);
        assert_eq!(a.sources(4).collect::<Vec<_>>(), vec![5]);
        assert!(a.is_carrier(0) && a.is_carrier(2) && !a.is_carrier(1));
        assert_eq!((a.fb_from, a.fb_to), (5, 5));
        // 2: the same chains, feedback on 2
        assert_eq!((all()[1].fb_from, all()[1].fb_to), (1, 1));
        // 4: the loop runs from 4 back into 6
        assert_eq!((all()[3].fb_from, all()[3].fb_to), (3, 5));
        // 16 has a single carrier
        assert!(all()[15].is_carrier(0) && all()[15].n_carriers() == 1);
        // 32: six carriers, feedback on 6
        assert_eq!(all()[31].carriers, 0b111111);
        assert_eq!((all()[31].fb_from, all()[31].fb_to), (5, 5));
    }

    #[test]
    fn every_operator_is_either_heard_or_feeds_something() {
        for i in 0..32 {
            let a = &all()[i];
            for op in 0..6 {
                assert!(a.is_carrier(op) || a.targets(op).count() > 0, "algorithm {} operator {} goes nowhere", i + 1, op + 1);
                assert!(!a.is_carrier(op) || a.targets(op).count() == 0, "a carrier does not also modulate");
            }
            assert!(a.fb_from < 6 && a.fb_to < 6);
        }
    }

    #[test]
    fn the_layout_puts_carriers_at_the_bottom_and_nothing_on_top_of_anything() {
        for i in 0..32 {
            let l = layout(i);
            let a = &all()[i];
            for op in 0..6 {
                if a.is_carrier(op) {
                    assert_eq!(l.at[op].row, l.rows - 1, "algorithm {}", i + 1);
                }
                for t in a.targets(op) {
                    assert!(l.at[op].row < l.at[t].row, "a modulator sits above what it feeds (algorithm {})", i + 1);
                }
                for q in 0..op {
                    let (p, r) = (l.at[op], l.at[q]);
                    assert!(p.row != r.row || (p.x - r.x).abs() >= 0.99, "algorithm {}: operators {} and {} overlap", i + 1, q + 1, op + 1);
                }
                assert!(l.at[op].x >= -1e-3 && l.at[op].x <= l.cols - 1.0 + 1e-3);
            }
            assert!(l.rows <= 4 && l.cols <= 6.01, "algorithm {}: {} rows {} cols", i + 1, l.rows, l.cols);
        }
    }
}
