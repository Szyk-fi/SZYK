//! The effect chain: seven stages (gate, compressor, amp, cabinet, modulation, delay, reverb), each holding one
//! pedal of the Pedalboard app (`pedalboard::defs::Pedal`: the same DSP, not a copy). The interface builds a pedal
//! (that allocates) and hands it over in the stage's mailbox; the audio thread swaps it in with `try_lock` and hands
//! the old one back through a second mailbox for the interface to drop. Knob positions come from the settings each
//! 32-sample block and glide (20 ms) toward where they are set, so a scene change or a turned knob does not zip.
//!
//! The chain is mono, as most street amps are. Changing a stage's pedal (a scene that names another pedal) starts
//! the new pedal from silence: a delay or reverb tail is cut there.

use super::settings::*;
use super::shared::{Shared, StageMsg};
use crate::apps::pedalboard::defs::{Ctx, Pedal, PedalDef, MAXP};

pub const BLOCK: usize = 32;

struct Slot {
    pedal: Option<Box<dyn Pedal>>,
    def: Option<&'static PedalDef>,
    knobs: [usize; 3],
    pos: [f32; MAXP],
    primed: bool,
}

pub struct Chain {
    slots: Vec<Slot>,
}

impl Chain {
    pub fn new() -> Chain {
        Chain { slots: (0..NSTAGE).map(|_| Slot { pedal: None, def: None, knobs: [usize::MAX; 3], pos: [0.0; MAXP], primed: false }).collect() }
    }

    /// Takes any pedal waiting in a mailbox. Never waits and never drops a pedal: the old one goes back to the
    /// interface, and when its mailbox is still full the swap waits for a later block.
    pub fn collect(&mut self, sh: &Shared) {
        for s in 0..NSTAGE {
            let Ok(mut inbox) = sh.inbox[s].try_lock() else { continue };
            if inbox.is_none() {
                continue;
            }
            let Ok(mut back) = sh.retired[s].try_lock() else { continue };
            if back.is_some() {
                continue;
            }
            if let Some(msg) = inbox.take() {
                let slot = &mut self.slots[s];
                let old = StageMsg { pedal: slot.pedal.take(), def: slot.def, knobs: slot.knobs };
                slot.pedal = msg.pedal;
                slot.def = msg.def;
                slot.knobs = msg.knobs;
                slot.primed = false;
                *back = Some(old);
            }
        }
    }

    /// Whether stage `s` holds a pedal now.
    pub fn holds(&self, s: usize) -> bool {
        self.slots[s].pedal.is_some()
    }

    /// One block (at most `BLOCK` samples), in place.
    pub fn run(&mut self, io: &mut [f32], sh: &Shared, ctx: &Ctx) {
        let glide = 1.0 - (-(io.len() as f32) / (0.02 * ctx.sr)).exp();
        for (s, slot) in self.slots.iter_mut().enumerate() {
            let (Some(p), Some(def)) = (slot.pedal.as_mut(), slot.def) else { continue };
            let mut target = def.defaults();
            for (k, ci) in slot.knobs.iter().enumerate() {
                let ctl = STAGE_K[s][k];
                if *ci < MAXP && ctl != usize::MAX {
                    target[*ci] = sh.get(ctl).clamp(0.0, 1.0);
                }
            }
            if !slot.primed {
                slot.pos = target;
                slot.primed = true;
            }
            for i in 0..def.ctls.len().min(MAXP) {
                // switches jump; knobs glide
                if def.ctls[i].is_switch() {
                    slot.pos[i] = target[i];
                } else {
                    slot.pos[i] += (target[i] - slot.pos[i]) * glide;
                }
            }
            let v = def.real_all(&slot.pos);
            p.process(io, &v, ctx);
        }
        for x in io.iter_mut() {
            if !x.is_finite() {
                *x = 0.0;
            }
        }
    }

    pub fn reset(&mut self) {
        for s in self.slots.iter_mut() {
            if let Some(p) = s.pedal.as_mut() {
                p.reset();
            }
        }
    }
}

/// Builds the pedal for stage `s` at type `t` (interface thread). `None` in the message turns the stage off.
pub fn build(s: usize, t: usize, sr: f32) -> StageMsg {
    match stage_def(s, t) {
        Some(def) => StageMsg { pedal: Some((def.make)(sr)), def: Some(def), knobs: face_knobs(def, STAGES[s].knobs) },
        None => StageMsg { pedal: None, def: None, knobs: [usize::MAX; 3] },
    }
}
