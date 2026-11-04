//! The track effect chain. It works on the notes about to sound ("events"),
//! not on the pattern, so it never changes what is stored: a batch of events
//! goes in (everything that fires on one tick of one track) and comes out
//! changed, thinned, multiplied or delayed. No allocation: a batch is a
//! fixed array.

use super::model::*;

pub const BUF: usize = 64;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Ev {
    /// Ticks after the batch's tick (never negative).
    pub off: i32,
    pub key: i32,
    pub vel: i32,
    pub len: i32,
    pub lock: u8,
    pub lockv: u8,
    /// Live notes: the key being held (255 for sequenced notes).
    pub src: u8,
}

pub struct Buf {
    pub ev: [Ev; BUF],
    pub n: usize,
}

impl Buf {
    pub fn new() -> Buf {
        Buf { ev: [Ev::default(); BUF], n: 0 }
    }
    pub fn clear(&mut self) {
        self.n = 0;
    }
    pub fn push(&mut self, e: Ev) -> bool {
        if self.n < BUF {
            self.ev[self.n] = e;
            self.n += 1;
            true
        } else {
            false
        }
    }
    pub fn as_slice(&self) -> &[Ev] {
        &self.ev[..self.n]
    }
}

impl Default for Buf {
    fn default() -> Self {
        Self::new()
    }
}

/// xorshift32: deterministic from a seed, so a pattern with chance plays the
/// same way every run of a test.
#[derive(Clone, Copy)]
pub struct Rng(pub u32);

impl Rng {
    pub fn next(&mut self) -> u32 {
        let mut x = self.0.max(1);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    pub fn below(&mut self, n: u32) -> u32 {
        if n == 0 {
            0
        } else {
            self.next() % n
        }
    }
    /// -r..=r
    pub fn spread(&mut self, r: i32) -> i32 {
        if r <= 0 {
            0
        } else {
            self.below(2 * r as u32 + 1) as i32 - r
        }
    }
}

pub struct FxCtx {
    /// Absolute tick of the batch.
    pub now: i64,
    /// Sixteenth index of the batch inside its pattern.
    pub step: i64,
    pub root: u8,
    pub scale: u8,
}

/// Ticks per arpeggiator step.
pub const ARP_RATES: [i32; 7] = [24, 32, 48, 64, 96, 128, 192];
pub const REPEAT_GAPS: [i32; 8] = [12, 24, 36, 48, 72, 96, 144, 192];

pub fn arp_rate(p1: u8) -> i32 {
    ARP_RATES[(p1 as usize * ARP_RATES.len() / 128).min(ARP_RATES.len() - 1)]
}

pub fn repeat_gap(p1: u8) -> i32 {
    REPEAT_GAPS[(p1 as usize * REPEAT_GAPS.len() / 128).min(REPEAT_GAPS.len() - 1)]
}

pub fn gaps_params(p: [u8; 3]) -> (i64, i64, i64) {
    let n = 2 + p[1] as i64 * 14 / 127;
    let k = p[0] as i64 * 16 / 127;
    (k.min(n), n, p[2] as i64 * n / 128)
}

/// A SOLO slot with its second dial up also cuts the sounding note of the track.
pub fn cuts_previous(slots: &[Slot]) -> bool {
    slots.iter().any(|s| s.on && s.kind == 6 && s.p[1] >= 64)
}

pub fn run_chain(slots: &[Slot], buf: &mut Buf, ctx: &FxCtx, rng: &mut Rng) {
    for s in slots {
        if s.on && s.kind != 0 {
            apply(s, buf, ctx, rng);
        }
    }
    for e in &mut buf.ev[..buf.n] {
        e.key = e.key.clamp(0, 127);
        e.vel = e.vel.clamp(1, 127);
        e.len = e.len.max(1);
        e.off = e.off.max(0);
    }
}

pub fn apply(s: &Slot, buf: &mut Buf, ctx: &FxCtx, rng: &mut Rng) {
    if buf.n == 0 {
        return;
    }
    let p = s.p;
    match s.kind {
        1 => arp(p, buf, rng),
        2 => {
            let (count, gap) = (p[0] as i32 / 16 + 1, repeat_gap(p[1]));
            let decay = 0.5 + 0.5 * p[2] as f32 / 127.0;
            let n0 = buf.n;
            for k in 1..=count {
                for i in 0..n0 {
                    let mut e = buf.ev[i];
                    e.off += k * gap;
                    e.vel = (buf.ev[i].vel as f32 * decay.powi(k)) as i32;
                    e.len = e.len.min(gap * 9 / 10).max(1);
                    e.src = 255;
                    if !buf.push(e) {
                        return;
                    }
                }
            }
        }
        3 => {
            let (k, n, rot) = gaps_params(p);
            if !euclid_hit(ctx.step, k, n, rot) {
                buf.clear();
            }
        }
        4 => {
            let prob = p[0] as u32 * 100 / 127;
            let jitter = p[1] as i32 * 40 / 127;
            let mut w = 0;
            for i in 0..buf.n {
                if rng.below(100) < prob {
                    let mut e = buf.ev[i];
                    e.vel += rng.spread(jitter);
                    buf.ev[w] = e;
                    w += 1;
                }
            }
            buf.n = w;
        }
        5 => {
            let n0 = buf.n;
            for i in 0..n0 {
                for v in p {
                    let deg = ((v as i32 - 64) * 14 / 127).clamp(-7, 7);
                    if deg != 0 {
                        let mut e = buf.ev[i];
                        e.key = degree_shift(e.key, ctx.root, ctx.scale, deg);
                        e.vel = e.vel * 85 / 100;
                        e.src = 255;
                        if !buf.push(e) {
                            return;
                        }
                    }
                }
            }
        }
        6 => {
            let pick = match p[0] / 43 {
                0 => buf.n - 1,
                1 => (0..buf.n).min_by_key(|i| buf.ev[*i].key).unwrap_or(0),
                _ => (0..buf.n).max_by_key(|i| buf.ev[*i].key).unwrap_or(0),
            };
            buf.ev[0] = buf.ev[pick];
            buf.n = 1;
        }
        7 => {
            let (pr, vr, tr) = (p[0] as i32 * 12 / 127, p[1] as i32 * 40 / 127, p[2] as i32 * 24 / 127);
            for i in 0..buf.n {
                let e = &mut buf.ev[i];
                e.key += rng.spread(pr);
                e.vel += rng.spread(vr);
                e.off = (e.off + rng.spread(tr)).max(0);
            }
        }
        8 => {
            for e in &mut buf.ev[..buf.n] {
                e.key = snap_to_scale(e.key, ctx.root, ctx.scale, p[0] < 64);
            }
        }
        9 => {
            let delay = p[0] as i32 * 24 / 127;
            for e in &mut buf.ev[..buf.n] {
                if (ctx.now + e.off as i64).div_euclid(STEP) % 2 != 0 {
                    e.off += delay;
                }
            }
        }
        10 => {
            let semis = p[0] as i32 * 48 / 127 - 24;
            let oct = p[1] as i32 * 5 / 128 - 2;
            for e in &mut buf.ev[..buf.n] {
                e.key += semis + 12 * oct;
            }
        }
        11 => {
            let gap = p[0] as i32 / 4;
            let down = match p[1] {
                0..=42 => false,
                43..=85 => true,
                _ => rng.below(2) == 1,
            };
            let n = buf.n;
            buf.ev[..n].sort_by_key(|e| if down { -e.key } else { e.key });
            for (i, e) in buf.ev[..n].iter_mut().enumerate() {
                e.off += i as i32 * gap;
            }
        }
        _ => {}
    }
}

fn arp(p: [u8; 3], buf: &mut Buf, rng: &mut Rng) {
    let pattern = (p[0] as usize / 26).min(4);
    let rate = arp_rate(p[1]);
    let octs = (p[2] as i32 / 32 + 1).min(4);
    let span = buf.as_slice().iter().map(|e| e.len).max().unwrap_or(1);
    let base = buf.as_slice().iter().map(|e| e.off).min().unwrap_or(0);
    let first = buf.ev[0];
    let mut keys = [0i32; 16];
    let mut nk = 0;
    for e in buf.as_slice().iter().take(8) {
        keys[nk] = e.key;
        nk += 1;
    }
    if pattern != 4 {
        keys[..nk].sort_unstable();
    }
    let mut seq = [0i32; 32];
    let mut m = 0;
    for o in 0..octs {
        for k in &keys[..nk] {
            if m < seq.len() {
                seq[m] = k + 12 * o;
                m += 1;
            }
        }
    }
    let steps = ((span / rate).max(1) as usize).min(BUF);
    buf.clear();
    for s in 0..steps {
        let idx = match pattern {
            1 => m - 1 - s % m,
            2 => {
                let cycle = (2 * m).saturating_sub(2).max(1);
                let r = s % cycle;
                if r < m {
                    r
                } else {
                    2 * m - 2 - r
                }
            }
            3 => rng.below(m as u32) as usize,
            _ => s % m,
        };
        buf.push(Ev { off: base + s as i32 * rate, key: seq[idx], vel: first.vel, len: (rate * 4 / 5).max(1), lock: first.lock, lockv: first.lockv, src: 255 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> FxCtx {
        FxCtx { now: 0, step: 0, root: 0, scale: 1 }
    }
    fn ev(key: i32) -> Ev {
        Ev { off: 0, key, vel: 100, len: 192, lock: 0, lockv: 0, src: 255 }
    }
    fn run(kind: u8, p: [u8; 3], evs: &[Ev]) -> Vec<Ev> {
        let mut b = Buf::new();
        for e in evs {
            b.push(*e);
        }
        let mut rng = Rng(7);
        run_chain(&[Slot { kind, on: true, p }], &mut b, &ctx(), &mut rng);
        b.as_slice().to_vec()
    }

    #[test]
    fn arp_walks_the_chord_up_at_its_rate() {
        // rate index 2 = 48 ticks; the note is 192 long = 4 steps.
        let out = run(1, [0, 40, 0], &[ev(60), ev(64), ev(67)]);
        let keys: Vec<i32> = out.iter().map(|e| e.key).collect();
        let offs: Vec<i32> = out.iter().map(|e| e.off).collect();
        assert_eq!(keys, vec![60, 64, 67, 60]);
        assert_eq!(offs, vec![0, 48, 96, 144]);
        let down = run(1, [30, 40, 0], &[ev(60), ev(64), ev(67)]);
        assert_eq!(down.iter().map(|e| e.key).collect::<Vec<_>>(), vec![67, 64, 60, 67]);
        let updown = run(1, [60, 40, 0], &[ev(60), ev(64), ev(67)]);
        assert_eq!(updown.iter().map(|e| e.key).collect::<Vec<_>>(), vec![60, 64, 67, 64]);
        let oct = run(1, [0, 40, 64], &[ev(60), ev(64)]);
        assert_eq!(oct.iter().map(|e| e.key).collect::<Vec<_>>(), vec![60, 64, 72, 76]);
    }

    #[test]
    fn repeat_adds_decaying_copies() {
        let out = run(2, [16, 56, 0], &[ev(60)]);
        assert_eq!(out.len(), 3, "2 repeats + the original");
        assert_eq!((out[1].off, out[2].off), (48, 96), "gap index 56*8/128 = 3 is 48 ticks");
        assert!(out[1].vel < out[0].vel && out[2].vel < out[1].vel);
    }

    #[test]
    fn gaps_masks_by_euclid() {
        // 3 hits over 8: steps 0, 3, 6 pass.
        let (k, n, _) = gaps_params([24, 55, 0]);
        assert_eq!((k, n), (3, 8));
        let mut pass = Vec::new();
        for step in 0..8 {
            let mut b = Buf::new();
            b.push(ev(60));
            let mut rng = Rng(1);
            let c = FxCtx { now: 0, step, root: 0, scale: 0 };
            run_chain(&[Slot { kind: 3, on: true, p: [24, 55, 0] }], &mut b, &c, &mut rng);
            if b.n == 1 {
                pass.push(step);
            }
        }
        assert_eq!(pass, vec![0, 3, 6]);
    }

    #[test]
    fn dice_thins_and_keeps_all_at_full() {
        let evs: Vec<Ev> = (0..20).map(|i| ev(40 + i)).collect();
        assert_eq!(run(4, [127, 0, 0], &evs).len(), 20);
        assert_eq!(run(4, [0, 0, 0], &evs).len(), 0);
        let half = run(4, [64, 0, 0], &evs).len();
        assert!(half > 3 && half < 17, "{half}");
    }

    #[test]
    fn stack_adds_scale_degrees() {
        // +4 degrees up in C major from C is G.
        let out = run(5, [64 + 37, 64, 64], &[ev(60)]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].key, 67);
    }

    #[test]
    fn solo_keeps_one_note() {
        let hi = run(6, [100, 0, 0], &[ev(60), ev(72), ev(64)]);
        assert_eq!(hi.len(), 1);
        assert_eq!(hi[0].key, 72);
        let lo = run(6, [50, 0, 0], &[ev(60), ev(72), ev(64)]);
        assert_eq!(lo[0].key, 60);
    }

    #[test]
    fn snap_shift_lilt_and_rake() {
        assert_eq!(run(8, [100, 0, 0], &[ev(61)])[0].key, 62, "nearest, ties up");
        assert_eq!(run(8, [0, 0, 0], &[ev(61)])[0].key, 60, "round down");
        assert_eq!(run(10, [64 + 6, 64, 0], &[ev(60)])[0].key, 60 + (70 * 48 / 127 - 24));
        assert_eq!(run(10, [64, 127, 0], &[ev(60)])[0].key, 84, "two octaves up");
        let mut odd = ev(60);
        odd.off = 48;
        assert_eq!(run(9, [127, 0, 0], &[odd])[0].off, 48 + 24, "odd sixteenths are delayed");
        assert_eq!(run(9, [127, 0, 0], &[ev(60)])[0].off, 0, "even ones are not");
        let rake = run(11, [40, 0, 0], &[ev(67), ev(60), ev(64)]);
        assert_eq!(rake.iter().map(|e| (e.key, e.off)).collect::<Vec<_>>(), vec![(60, 0), (64, 10), (67, 20)]);
    }

    #[test]
    fn wobble_stays_in_range_and_an_empty_chain_changes_nothing() {
        let out = run(7, [64, 0, 0], &(0..30).map(|_| ev(60)).collect::<Vec<_>>());
        assert!(out.iter().all(|e| (54..=66).contains(&e.key)));
        assert!(out.iter().any(|e| e.key != 60));
        assert_eq!(run(0, [0, 0, 0], &[ev(60)]), vec![ev(60)]);
    }
}
