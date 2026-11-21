//! Macro lines, the way chip trackers use them: a short list of numbers read one step per frame tick, with an optional
//! LOOP point (while the key is held the line cycles from its end back to the loop point) and an optional RELEASE
//! point (the line waits there, or cycles between the loop point and it, until the key lets go, then runs on to the end).
//!
//! A line has no allocation in it: 32 signed bytes, a length and the two markers, so the audio thread copies it by value.

/// The longest macro line.
pub const MLEN: usize = 32;
/// "No marker" for a loop or release point.
pub const NONE: u8 = 255;

/// What a line steers.
pub const M_VOL: usize = 0;
pub const M_ARP: usize = 1;
pub const M_PIT: usize = 2;
pub const M_DUTY: usize = 3;
pub const MACROS: usize = 4;
pub const MACRO_NAMES: [&str; MACROS] = ["VOLUME", "ARP", "PITCH", "DUTY"];
/// Allowed values of each line: volume 0 to 15 (4 bits), arpeggio in semitones, pitch in sixteenths of a semitone,
/// duty one of the four chip duties.
pub const MACRO_MIN: [i8; MACROS] = [0, -24, -64, 0];
pub const MACRO_MAX: [i8; MACROS] = [15, 24, 63, 3];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Macro {
    /// Steps used (0 = the line is not there and the channel uses its default).
    pub len: u8,
    pub loop_at: u8,
    pub rel_at: u8,
    pub v: [i8; MLEN],
}

impl Macro {
    pub const EMPTY: Macro = Macro { len: 0, loop_at: NONE, rel_at: NONE, v: [0; MLEN] };

    /// A line from `vals` (at most 32 of them), with its markers (`NONE` for no marker).
    pub const fn new(vals: &[i8], loop_at: u8, rel_at: u8) -> Macro {
        let mut v = [0i8; MLEN];
        let mut i = 0;
        while i < vals.len() && i < MLEN {
            v[i] = vals[i];
            i += 1;
        }
        let len = if vals.len() > MLEN { MLEN as u8 } else { vals.len() as u8 };
        Macro { len, loop_at, rel_at, v }
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The value at `pos` (the last one when `pos` is past the end), or `default` for an empty line.
    #[inline]
    pub fn at(&self, pos: usize, default: i8) -> i8 {
        if self.len == 0 {
            default
        } else {
            self.v[pos.min(self.len as usize - 1)]
        }
    }

    /// Keeps the markers inside the line and the values inside what line `kind` allows (an edit from the screen or a
    /// saved file can say anything).
    pub fn sanitise(&mut self, kind: usize) {
        self.len = self.len.min(MLEN as u8);
        if self.loop_at != NONE && self.loop_at >= self.len {
            self.loop_at = NONE;
        }
        if self.rel_at != NONE && self.rel_at >= self.len {
            self.rel_at = NONE;
        }
        let (lo, hi) = (MACRO_MIN[kind.min(MACROS - 1)], MACRO_MAX[kind.min(MACROS - 1)]);
        for x in self.v.iter_mut() {
            *x = (*x).clamp(lo, hi);
        }
    }

    /// The line as text: the numbers, `|` before the loop point, `^` before the release point (what a saved patch keeps).
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for i in 0..self.len as usize {
            if i > 0 {
                s.push(' ');
            }
            if self.loop_at as usize == i {
                s.push('|');
            }
            if self.rel_at as usize == i {
                s.push('^');
            }
            s.push_str(&self.v[i].to_string());
        }
        s
    }

    /// The inverse of `to_text`. Anything that is not a number is dropped; the result is sanitised for line `kind`.
    pub fn from_text(text: &str, kind: usize) -> Macro {
        let mut m = Macro::EMPTY;
        for tok in text.split_whitespace() {
            if m.len as usize >= MLEN {
                break;
            }
            let (mut t, mut lp, mut rl) = (tok, false, false);
            loop {
                if let Some(rest) = t.strip_prefix('|') {
                    lp = true;
                    t = rest;
                } else if let Some(rest) = t.strip_prefix('^') {
                    rl = true;
                    t = rest;
                } else {
                    break;
                }
            }
            let Ok(n) = t.parse::<i32>() else { continue };
            if lp {
                m.loop_at = m.len;
            }
            if rl {
                m.rel_at = m.len;
            }
            m.v[m.len as usize] = n.clamp(-128, 127) as i8;
            m.len += 1;
        }
        m.sanitise(kind);
        m
    }
}

impl Default for Macro {
    fn default() -> Macro {
        Macro::EMPTY
    }
}

/// Where a channel is in one line.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MacroRun {
    pub pos: u8,
}

impl MacroRun {
    pub fn start(&mut self) {
        self.pos = 0;
    }

    /// The value now.
    #[inline]
    pub fn value(&self, m: &Macro, default: i8) -> i8 {
        m.at(self.pos as usize, default)
    }

    /// One frame on. `gate`: the key is still held.
    ///
    /// Held: the line runs to its end and then cycles from the loop point (or stays on its last value with no loop);
    /// at the release point it waits there, or cycles between the loop point and it when the loop point is earlier.
    /// Let go: it runs on from where it is to the end and stays on the last value (a loop point no longer applies).
    pub fn step(&mut self, m: &Macro, gate: bool) {
        if m.len == 0 {
            return;
        }
        let last = m.len - 1;
        let mut p = self.pos.min(last);
        if gate {
            if m.rel_at != NONE && p >= m.rel_at {
                if m.loop_at != NONE && m.loop_at < m.rel_at {
                    p = m.loop_at;
                } else {
                    p = m.rel_at;
                }
            } else if p >= last {
                p = if m.loop_at != NONE && m.loop_at <= last { m.loop_at } else { last };
            } else {
                p += 1;
            }
        } else if p < last {
            p += 1;
        }
        self.pos = p;
    }

    /// Frames a released line still needs to reach its end.
    pub fn frames_to_end(&self, m: &Macro) -> u32 {
        if m.len == 0 {
            0
        } else {
            (m.len - 1).saturating_sub(self.pos) as u32
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(m: &Macro, gate_frames: usize, total: usize) -> Vec<i8> {
        let mut r = MacroRun::default();
        let mut out = Vec::new();
        for f in 0..total {
            out.push(r.value(m, 0));
            r.step(m, f < gate_frames);
        }
        out
    }

    #[test]
    fn a_line_with_no_markers_runs_once_and_holds_its_last_value() {
        let m = Macro::new(&[1, 2, 3], NONE, NONE);
        assert_eq!(run(&m, 100, 6), vec![1, 2, 3, 3, 3, 3]);
    }

    #[test]
    fn the_loop_point_cycles_while_the_key_is_held() {
        let m = Macro::new(&[9, 1, 2, 3], 1, NONE);
        assert_eq!(run(&m, 100, 9), vec![9, 1, 2, 3, 1, 2, 3, 1, 2]);
    }

    #[test]
    fn the_release_point_waits_until_the_key_lets_go_then_runs_to_the_end() {
        let m = Macro::new(&[15, 10, 8, 4, 2, 0], NONE, 2);
        // held for 6 frames: stops at index 2, then (let go) plays 4, 2, 0
        let out = run(&m, 6, 11);
        assert_eq!(out, vec![15, 10, 8, 8, 8, 8, 8, 4, 2, 0, 0]);
    }

    #[test]
    fn a_loop_before_the_release_point_cycles_between_them() {
        let m = Macro::new(&[15, 12, 11, 10, 3, 0], 1, 3);
        let out = run(&m, 9, 14);
        assert_eq!(&out[..9], &[15, 12, 11, 10, 12, 11, 10, 12, 11]);
        // let go at frame 9 while on 10 or so: it runs on past the release point to the end and stays there
        assert_eq!(*out.last().unwrap(), 0);
        assert!(out[9..].iter().all(|v| [10, 3, 0, 12, 11].contains(v)));
    }

    #[test]
    fn letting_go_ignores_the_loop_point() {
        let m = Macro::new(&[5, 4, 3, 2], 1, NONE);
        let out = run(&m, 2, 8);
        assert_eq!(out, vec![5, 4, 3, 2, 2, 2, 2, 2]);
    }

    #[test]
    fn text_round_trips_with_markers_and_clamps_rubbish() {
        let m = Macro::new(&[15, 12, 12, 8, 0], 1, 3);
        let t = m.to_text();
        assert_eq!(t, "15 |12 12 ^8 0");
        assert_eq!(Macro::from_text(&t, M_VOL), m);
        let bad = Macro::from_text("999 x -5 |7 ^100 3 nan", M_VOL);
        assert!(bad.v[..bad.len as usize].iter().all(|v| (0..=15).contains(v)), "{:?}", bad);
        let big = Macro::from_text(&"1 ".repeat(100), M_VOL);
        assert_eq!(big.len as usize, MLEN);
    }
}
