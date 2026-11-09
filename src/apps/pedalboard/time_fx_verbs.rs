//! Seven more reverbs on the shared feedback delay network: room, hall, cathedral, glass room, gated, reverse, bloom.
//! One engine (`VerbFx`) with a `kind`; each pedal has its own controls and its own mapping to the network.

use super::defs::*;
use super::dsp::*;
use super::reverb::{Fdn, FdnP};

#[derive(Clone, Copy, PartialEq)]
enum K { Room, Hall, Cathedral, Glass, Gate, Reverse, Bloom }

pub struct VerbFx { k: K, f: Fdn, tone: OnePole, hp: OnePole, env: Env, gate: f32, hold: f32, swell: f32, sh: Option<Shifter>, dc: DcBlock }
impl VerbFx {
    fn mk(k: K, sr: f32) -> Self {
        VerbFx { k, f: Fdn::new(sr), tone: OnePole::lp(6000.0, sr), hp: OnePole::lp(120.0, sr), env: Env::new(0.003, 0.08, sr), gate: 0.0, hold: 0.0, swell: 0.0,
                 sh: if k == K::Reverse { Some(Shifter::new((sr * 0.6) as usize)) } else { None }, dc: DcBlock::default() }
    }
}
fn coef(secs: f32, sr: f32) -> f32 { 1.0 - (-1.0 / (secs.max(0.001) * sr)).exp() }
impl Pedal for VerbFx {
    fn set_right(&mut self, _sr: f32) { self.f.make_right(); }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        // v layout per kind: [0] size/decay-ish, [1], [2] tone, [3] mix, [4..] hidden
        let hz = |t: f32| expmap(t, 1500.0, 14000.0);
        let (size, rt60, damp, mix, pre, mdep, diff) = match self.k {
            K::Room => (0.15 + 0.5 * v[0], v[1], hz(v[2]), v[3], v[4] * 0.05, 1.0, 0.8),
            K::Hall => (0.6 + 0.4 * v[0], v[1], hz(v[2]), v[3], v[4] * 0.12, 2.0 + 8.0 * v[5], 0.9),
            K::Cathedral => (1.0 + 0.4 * v[0], v[1], hz(v[2]), v[3], v[4] * 0.15, 5.0, 0.95),
            K::Glass => (0.3 + 0.4 * v[0], v[1], hz(v[2]) * 1.4, v[3], 0.0, 10.0 * v[4], 0.3 + 0.7 * v[5]),
            K::Gate => (0.4 + 0.5 * v[0], 1.2, hz(v[2]), v[3], 0.0, 1.0, 0.9),
            K::Reverse => (0.5 + 0.4 * v[0], 0.5 + 3.0 * v[4], hz(v[2]), v[3], 0.0, 3.0, 0.9),
            K::Bloom => (0.7 + 0.3 * v[0], 1.0 + 6.0 * v[4], hz(v[2]), v[3], 0.0, 4.0, 0.9),
        };
        self.f.set(&FdnP { size, rt60, damp, moddepth: mdep, predelay: pre, freeze: false, diffusion: diff });
        self.hp.set(if self.k == K::Glass { 220.0 } else { 90.0 }, c.sr);
        let VerbFx { k, f, tone, hp, env, gate, hold, swell, sh, dc } = self;
        let _ = tone;
        for s in io.iter_mut() {
            let x = *s;
            let e = env.run(x);
            let mut inp = x;
            let mut wet_gain = 1.0;
            match *k {
                K::Gate => {
                    let hold_s = v[1] * 1e-3;
                    if e > 0.03 { *hold = hold_s * c.sr; }
                    let open = if *hold > 0.0 { *hold -= 1.0; 1.0 } else { 0.0 };
                    *gate = flush(*gate + (open - *gate) * coef(if open > 0.5 { 0.002 } else { 0.01 + 0.03 * (1.0 - v[4]) }, c.sr));
                    wet_gain = *gate;
                }
                K::Bloom => {
                    let target = if e > 0.01 { 1.0 } else { 0.0 };
                    *swell = flush(*swell + (target - *swell) * coef(if target > 0.5 { v[1] } else { 0.4 }, c.sr));
                    wet_gain = *swell;
                }
                K::Reverse => {
                    if let Some(sh) = sh { sh.set_win(v[1] * c.sr); inp = sh.run(x, -1.0); }
                }
                _ => {}
            }
            let w = f.run(flush(inp));
            let w = hp.highpass(w);
            let w = flush(dc.run(w) * wet_gain);
            *s = x * (1.0 - 0.3 * mix) + w * mix * 2.0;
        }
    }
}
macro_rules! vk { ($f:ident, $k:expr) => { fn $f(sr: f32) -> Box<dyn Pedal> { Box::new(VerbFx::mk($k, sr)) } } }
vk!(make_room, K::Room); vk!(make_hall, K::Hall); vk!(make_cathedral, K::Cathedral); vk!(make_glass, K::Glass);
vk!(make_gate, K::Gate); vk!(make_reverse, K::Reverse); vk!(make_bloom, K::Bloom);

static ROOM_CTLS: [Ctl; 5] = [knob("SIZE", 0.4, Unit::pct()), knob("DECAY", 0.35, Unit::lin(0.2, 1.6, " s", 1)), knob("TONE", 0.55, Unit::pct()), knob("MIX", 0.3, Unit::pct()), hknob("PRE-DELAY", 0.2, Unit::pct())];
static HALL_CTLS: [Ctl; 6] = [knob("SIZE", 0.6, Unit::pct()), knob("DECAY", 0.4, Unit::lin(1.0, 8.0, " s", 1)), knob("TONE", 0.5, Unit::pct()), knob("MIX", 0.3, Unit::pct()), hknob("PRE-DELAY", 0.3, Unit::pct()), hknob("MOTION", 0.4, Unit::pct())];
static CATH_CTLS: [Ctl; 5] = [knob("SIZE", 0.6, Unit::pct()), knob("DECAY", 0.5, Unit::lin(3.0, 14.0, " s", 1)), knob("TONE", 0.45, Unit::pct()), knob("MIX", 0.3, Unit::pct()), hknob("PRE-DELAY", 0.4, Unit::pct())];
static GLASS_CTLS: [Ctl; 6] = [knob("SIZE", 0.4, Unit::pct()), knob("DECAY", 0.4, Unit::lin(0.4, 4.0, " s", 1)), knob("BRIGHT", 0.7, Unit::pct()), knob("MIX", 0.35, Unit::pct()), hknob("SHIMMER", 0.3, Unit::pct()), hknob("DIFFUSION", 0.6, Unit::pct())];
static GATE_CTLS: [Ctl; 5] = [knob("SIZE", 0.6, Unit::pct()), knob("HOLD", 0.4, Unit::lin(50.0, 500.0, " ms", 0)), knob("TONE", 0.6, Unit::pct()), knob("MIX", 0.5, Unit::pct()), hknob("CLOSE", 0.5, Unit::pct())];
static REVERSE_CTLS: [Ctl; 5] = [knob("SIZE", 0.5, Unit::pct()), knob("BUILD", 0.5, Unit::lin(0.1, 0.7, " s", 2)), knob("TONE", 0.6, Unit::pct()), knob("MIX", 0.4, Unit::pct()), hknob("DECAY", 0.4, Unit::pct())];
static BLOOM_CTLS: [Ctl; 5] = [knob("SIZE", 0.7, Unit::pct()), knob("SWELL", 0.5, Unit::lin(0.05, 3.0, " s", 1)), knob("TONE", 0.5, Unit::pct()), knob("MIX", 0.4, Unit::pct()), hknob("DECAY", 0.5, Unit::pct())];
pub static DEFS: [PedalDef; 7] = [
    PedalDef { id: "room_tone", name: "Room Tone", cat: Cat::Reverb, ctls: &ROOM_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0x6B4F3A, 0xF2C078, 0x1C120B, 0xFFE6B8, 0xFFF1D6, 0xFFB347, Case::Compact), make: make_room,
        blurb: "A small wooden room: short, close and flattering, never washy." },
    PedalDef { id: "great_hall", name: "Great Hall", cat: Cat::Reverb, ctls: &HALL_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0x2E3F5C, 0xB8C7E8, 0x0D1424, 0xEAF0FF, 0xF0F4FF, 0x7FA8FF, Case::Wide), make: make_hall,
        blurb: "A big concert hall with slow movement in the tail." },
    PedalDef { id: "cathedral", name: "Cathedral", cat: Cat::Reverb, ctls: &CATH_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0x3B2B52, 0xD6C2F5, 0x140C22, 0xF3EAFF, 0xF6F0FF, 0xB48CFF, Case::Tall), make: make_cathedral,
        blurb: "Vast stone space with a long, dark decay and a late arrival." },
    PedalDef { id: "glass_room", name: "Glass Room", cat: Cat::Reverb, ctls: &GLASS_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0x1F4F55, 0xA6F0F0, 0x08242A, 0xE0FFFF, 0xE8FFFF, 0x5CF2E6, Case::Slab), make: make_glass,
        blurb: "Bright, hard-walled and sparkling: dense highs, thin lows." },
    PedalDef { id: "gate_verb", name: "Gate Verb", cat: Cat::Reverb, ctls: &GATE_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0x5A1E2B, 0xFF9AA8, 0x230810, 0xFFE0E4, 0xFFE9EC, 0xFF4D6A, Case::Rack), make: make_gate,
        blurb: "Big room that slams shut at the end of each note." },
    PedalDef { id: "reverse_verb", name: "Reverse Verb", cat: Cat::Reverb, ctls: &REVERSE_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0x4A2C6B, 0xE6B3FF, 0x1C0F2C, 0xF7E6FF, 0xFBF0FF, 0xD65CFF, Case::Boutique), make: make_reverse,
        blurb: "Each note is washed backwards, swelling into the next." },
    PedalDef { id: "bloom_verb", name: "Bloom Verb", cat: Cat::Reverb, ctls: &BLOOM_CTLS, trails: true, aux: None, ramp_face: false,
        look: look(0x2C5A3A, 0xB5F2C2, 0x0C2414, 0xE4FFEA, 0xEBFFEF, 0x62F28A, Case::Round), make: make_bloom,
        blurb: "Reverb that blooms in slowly after you play and fades away softly." },
];
