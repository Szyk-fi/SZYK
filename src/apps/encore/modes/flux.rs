//! FLUX: an XY effects pad. A touch switches the effect in, letting go switches it out (the HOLD chip keeps it in).
//! X and Y are two amounts of the effect pair the PAIR chip steps through: FILTER (cutoff, resonance), ECHO (time,
//! feedback), CRUSH (rate, drive), STUTTER (length, pitch). With a lane in your hands the effect is on that lane, and
//! X and Y are that lane's two hand controls, so the movement is remembered and KEEP keeps it; while the lane stays
//! in FLUX the kept movement plays the effect again. With no lane in your hands the effect is on the whole band's
//! output, live only.

use super::{Ctx, Play, Surface, Touch, AH, AW, AX, AY};
use crate::apps::encore::fx::FLUX_PAIRS;
use crate::apps::encore::draw::{arrow, chevron, halo, text, Face};
use crate::apps::encore::ui::{word, DIM, INK, LINE};
use crate::apps::pedalboard::canvas::Canvas;

/// The chips: (x, y, w, h) from the surface's top-left corner.
pub const PAIR_CHIP: (i32, i32, i32, i32) = (4, 4, 128, 48);
pub const HOLD_CHIP: (i32, i32, i32, i32) = (AW - 100, 4, 96, 48);

pub struct Flux {
    /// X and Y, 0..1, while the effect is in.
    pub xy: Option<(f32, f32)>,
    pub hold: bool,
    touching: bool,
    next_pair: bool,
}

fn inside(r: (i32, i32, i32, i32), x: f32, y: f32) -> bool {
    x >= r.0 as f32 && x < (r.0 + r.2) as f32 && y >= r.1 as f32 && y < (r.1 + r.3) as f32
}

/// X and Y for a touch at (`x`, `y`) pixels: 0..1 across the pad under the chips, Y up.
pub fn xy_at(x: f32, y: f32) -> (f32, f32) {
    ((x / AW as f32).clamp(0.0, 1.0), (1.0 - (y - 56.0) / (AH as f32 - 60.0)).clamp(0.0, 1.0))
}

impl Flux {
    pub fn new() -> Flux {
        Flux { xy: None, hold: false, touching: false, next_pair: false }
    }
}

impl Surface for Flux {
    fn touch(&mut self, t: Touch, _cx: &Ctx) {
        match t {
            Touch::Down(x, y) => {
                if inside(PAIR_CHIP, x, y) {
                    self.next_pair = true;
                } else if inside(HOLD_CHIP, x, y) {
                    self.hold = !self.hold;
                    if !self.hold {
                        self.xy = None;
                    }
                } else {
                    self.touching = true;
                    self.xy = Some(xy_at(x, y));
                }
            }
            Touch::Move(x, y) => {
                if self.touching {
                    self.xy = Some(xy_at(x, y));
                }
            }
            Touch::Up => {
                if self.touching && !self.hold {
                    self.xy = None;
                }
                self.touching = false;
            }
        }
    }
    fn tick(&mut self, _cx: &Ctx, out: &mut Play) {
        if let Some((x, y)) = self.xy {
            out.hands = [Some(x), Some(y)];
        }
        out.next_pair = std::mem::take(&mut self.next_pair);
    }
    fn paint(&self, c: &mut Canvas, cx: &Ctx) {
        let light = cx.light();
        let (name, xn, yn) = FLUX_PAIRS[cx.pair.min(FLUX_PAIRS.len() - 1)];
        // the top row: the pair (a touch steps to the next), what the effect is on, and HOLD
        let w = text(c, name, AX + PAIR_CHIP.0 + 4, AY + 36, Face::C24, INK, -1, 3.0);
        chevron(c, (AX + PAIR_CHIP.0 + 4 + w + 18) as f32, AY as f32 + 28.0, 1.0, DIM);
        text(c, if cx.in_hands { "ON THIS LANE" } else { "ON THE BAND" }, AX + AW / 2 + 14, AY + 33, Face::R14, DIM, 0, 2.0);
        word(c, "HOLD", AX + HOLD_CHIP.0 + HOLD_CHIP.2 / 2, AY + 33, self.hold, true, light);
        c.rect(AX, AY + 52, AW, 1, LINE);
        // the pad
        let (py0, ph) = (AY + 56, AH - 60);
        c.rect_a(AX, py0, AW, ph, INK, 0.03);
        arrow(c, AX as f32 + 15.0, py0 as f32 + 17.0, true, DIM);
        text(c, yn, AX + 28, py0 + 22, Face::R14, DIM, -1, 2.0);
        arrow(c, (AX + AW) as f32 - 15.0, (py0 + ph) as f32 - 17.0, false, DIM);
        text(c, xn, AX + AW - 28, py0 + ph - 12, Face::R14, DIM, 1, 2.0);
        if let Some((x, y)) = self.xy {
            let (px, py) = (AX as f32 + x * AW as f32, py0 as f32 + (1.0 - y) * ph as f32);
            c.rect_a(AX, py as i32, AW, 1, light, 0.5);
            c.rect_a(px as i32, py0, 1, ph, light, 0.5);
            halo(c, px, py, &[(34.0, 0.08), (24.0, 0.12), (15.0, 0.2)], 0.0, light);
            c.circle(px, py, 7.0, INK);
        } else {
            text(c, "TOUCH TO BRING THE EFFECT IN", AX + AW / 2, py0 + ph / 2 + 5, Face::R14, DIM, 0, 2.0);
        }
    }
    fn let_go(&mut self) {
        self.xy = None;
        self.hold = false;
        self.touching = false;
    }
}
