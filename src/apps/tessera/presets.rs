//! Factory programs. Every patch is built from scratch with the helpers below: the names, the
//! settings and the categories are original to this synth.

use super::arp::ArpP;
use super::filter::{MODEL_DIODE, MODEL_FORMANT, MODEL_LADDER, MODEL_SVF};
use super::fx::FX_COUNT;
use super::osc::*;
use super::patch::*;

pub const CATEGORIES: [&str; 23] = ["Bass", "Lead", "Pad", "Keys", "Pluck", "Bells", "Texture", "Rhythm", "FX", "Organic", "Strings", "Brass", "Organ", "Choir", "Drone", "Ambient", "Chiptune", "Cinematic", "Experimental", "Soundscape", "Percussion", "Arp", "Template"];
pub const STRINGS: usize = 10;
pub const BRASS: usize = 11;
pub const ORGAN: usize = 12;
pub const CHOIR: usize = 13;
pub const DRONE: usize = 14;
pub const AMBIENT: usize = 15;
pub const CHIP: usize = 16;
pub const CINEMA: usize = 17;
pub const EXPER: usize = 18;
pub const SCAPE: usize = 19;
pub const PERC: usize = 20;
pub const ARP: usize = 21;
pub const TEMPLATE: usize = 22;
pub const BASS: usize = 0;
pub const LEAD: usize = 1;
pub const PAD: usize = 2;
pub const KEYS: usize = 3;
pub const PLUCK: usize = 4;
pub const BELL: usize = 5;
pub const TEXT: usize = 6;
pub const RHYTHM: usize = 7;
pub const FXC: usize = 8;
pub const ORGANIC: usize = 9;

#[derive(Clone, Copy, Debug)]
pub struct Program {
    pub patch: Patch,
    pub arp: ArpP,
}

impl Default for Program {
    fn default() -> Self {
        Program { patch: Patch::default(), arp: ArpP::default() }
    }
}

pub struct Preset {
    pub name: &'static str,
    pub cat: usize,
    pub build: fn(&mut Program),
}

// ----------------------------------------------------------------- builder helpers
pub(super) fn wt(l: &mut LayerPatch, o: usize, table: usize, pos: f32, level: f32) {
    let op = &mut l.osc[o];
    op.model = MODEL_WAVETABLE;
    op.p = default_p(MODEL_WAVETABLE);
    op.p[0] = table as f32 / 33.0;
    op.p[1] = pos;
    op.level = level;
}
pub(super) fn va(l: &mut LayerPatch, o: usize, shape: f32, level: f32, kernels: usize, detune: f32) {
    let op = &mut l.osc[o];
    op.model = MODEL_WAVEFORM;
    op.p = default_p(MODEL_WAVEFORM);
    op.p[0] = shape;
    op.p[5] = (kernels.clamp(1, 8) - 1) as f32 / 7.0;
    op.p[6] = detune;
    op.level = level;
}
pub(super) fn res(l: &mut LayerPatch, o: usize, structure: usize, exciter: usize, decay: f32, bright: f32, level: f32) {
    let op = &mut l.osc[o];
    op.model = MODEL_RESONATOR;
    op.p = default_p(MODEL_RESONATOR);
    op.p[0] = structure as f32 / 7.0;
    op.p[1] = exciter as f32 / 5.0;
    op.p[3] = decay;
    op.p[5] = bright;
    op.level = level;
}
pub(super) fn part(l: &mut LayerPatch, o: usize, sample: usize, mode: usize, level: f32) {
    let op = &mut l.osc[o];
    op.model = MODEL_PARTICLE;
    op.p = default_p(MODEL_PARTICLE);
    op.p[0] = sample as f32 / 15.0;
    op.p[1] = mode as f32 / 2.0;
    op.level = level;
}
pub(super) fn kern(l: &mut LayerPatch, o: usize, algo: usize, count: usize, level: f32) {
    let op = &mut l.osc[o];
    op.model = MODEL_KERNELS;
    op.p = default_p(MODEL_KERNELS);
    op.p[0] = (count.clamp(1, 6) - 1) as f32 / 5.0;
    op.p[7] = algo as f32 / 7.0;
    op.level = level;
    for k in op.kern.iter_mut() {
        *k = KernelP { level: 0.8, ..KernelP::default() };
    }
}
pub(super) fn flt(l: &mut LayerPatch, f: usize, model: usize, mode: usize, cut: f32, res: f32, env: f32) {
    let fp = &mut l.filt[f];
    fp.model = model;
    fp.mode = mode;
    fp.cutoff = cut;
    fp.res = res;
    fp.env_amt = env;
}
pub(super) fn env(l: &mut LayerPatch, i: usize, a: f32, d: f32, s: f32, r: f32) {
    let e = &mut l.env[i];
    e.attack = a;
    e.decay = d;
    e.sustain = s;
    e.release = r;
}
pub(super) fn lfo(l: &mut LayerPatch, i: usize, shape: usize, hz: f32) {
    l.lfo[i].shape = shape;
    l.lfo[i].hz = hz;
}
pub(super) fn m(l: &mut LayerPatch, slot: usize, src: usize, dst: usize, amt: f32, via: usize) {
    l.slots[slot] = Slot { src, dst, amt, via };
}
pub(super) fn fx(l: &mut LayerPatch, slot: usize, kind: usize, p: [f32; 6]) {
    l.fx[slot] = FxPatch { kind: kind.min(FX_COUNT - 1), p };
}
pub(super) fn dosc(o: usize, k: usize) -> usize {
    D_OSC0 + o * D_OSC_STRIDE + k
}
pub(super) fn dparam(o: usize, k: usize) -> usize {
    D_OSC0 + o * D_OSC_STRIDE + 3 + k
}
pub(super) fn dcut(f: usize) -> usize {
    D_FILT0 + f * 4
}
pub(super) fn a(p: &mut Program) -> &mut LayerPatch {
    &mut p.patch.layers[0]
}

// ----------------------------------------------------------------- the programs
fn sub_tide(p: &mut Program) {
    let l = a(p);
    va(l, 0, 0.0, 0.9, 1, 0.0);
    va(l, 1, 0.66, 0.35, 2, 0.1);
    l.osc[1].semi = -12.0;
    flt(l, 0, MODEL_LADDER, 1, 0.3, 0.2, 0.3);
    env(l, 0, 0.003, 0.4, 0.9, 0.12);
    env(l, 1, 0.002, 0.3, 0.2, 0.2);
    l.play = 1;
    l.glide = 0.05;
}
fn rubber_floor(p: &mut Program) {
    let l = a(p);
    va(l, 0, 0.66, 0.8, 3, 0.15);
    va(l, 1, 1.0, 0.5, 1, 0.0);
    l.osc[1].semi = -12.0;
    l.osc[1].p[1] = 0.4;
    flt(l, 0, MODEL_LADDER, 3, 0.18, 0.5, 0.55);
    env(l, 1, 0.001, 0.25, 0.0, 0.15);
    env(l, 0, 0.001, 0.3, 0.6, 0.1);
    l.play = 2;
    l.glide = 0.09;
    fx(l, 0, 7, [0.35, 0.6, 0.0, 0.5, 0.5, 0.4]);
}
fn concrete_pulse(p: &mut Program) {
    let l = a(p);
    va(l, 0, 1.0, 0.9, 1, 0.0);
    l.osc[0].p[1] = 0.35;
    flt(l, 0, MODEL_DIODE, 1, 0.22, 0.35, 0.4);
    env(l, 0, 0.001, 0.2, 0.0, 0.08);
    env(l, 1, 0.001, 0.12, 0.0, 0.1);
    l.play = 1;
}
fn glass_grind(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 13, 0.2, 0.8);
    m(l, 0, S_ENV0 + 1, dparam(0, 1), 0.6, S_NONE);
    flt(l, 0, MODEL_SVF, 3, 0.45, 0.25, 0.0);
    env(l, 0, 0.002, 0.5, 0.7, 0.15);
    env(l, 1, 0.001, 0.4, 0.1, 0.2);
    l.play = 1;
}
fn four_op_growl(p: &mut Program) {
    let l = a(p);
    kern(l, 0, 2, 2, 0.8);
    l.osc[0].kern[0].ratio = 1.0;
    l.osc[0].kern[1].ratio = 0.5;
    l.osc[0].kern[1].mod_amt = 0.0;
    l.osc[0].p[2] = 0.35;
    flt(l, 0, MODEL_LADDER, 1, 0.4, 0.15, 0.0);
    lfo(l, 0, 0, 0.6);
    m(l, 0, S_LFO0, dparam(0, 2), 0.35, S_NONE);
    env(l, 0, 0.002, 0.3, 0.8, 0.12);
    l.play = 1;
}
fn bricklayer(p: &mut Program) {
    let l = a(p);
    va(l, 0, 0.66, 0.6, 5, 0.3);
    va(l, 1, 0.66, 0.6, 5, 0.3);
    l.osc[1].semi = -12.05;
    flt(l, 0, MODEL_LADDER, 3, 0.35, 0.3, 0.35);
    env(l, 0, 0.002, 0.5, 0.85, 0.2);
    env(l, 1, 0.004, 0.6, 0.15, 0.3);
    l.unison = 2;
    l.uni_detune = 0.2;
}
fn velvet_drone(p: &mut Program) {
    let l = a(p);
    va(l, 0, 0.33, 0.7, 4, 0.1);
    wt(l, 1, 31, 0.1, 0.35);
    l.osc[1].semi = -12.0;
    flt(l, 0, MODEL_SVF, 1, 0.3, 0.1, 0.0);
    env(l, 0, 0.5, 0.5, 1.0, 0.8);
    lfo(l, 0, 0, 0.11);
    m(l, 0, S_LFO0, dcut(0), 0.25, S_NONE);
    l.play = 2;
    l.glide = 0.3;
    fx(l, 0, 5, [0.5, 0.5, 0.5, 0.2, 0.7, 0.2]);
}

fn razor_ribbon(p: &mut Program) {
    let l = a(p);
    va(l, 0, 0.66, 0.7, 3, 0.12);
    va(l, 1, 1.0, 0.4, 1, 0.0);
    l.osc[1].p[1] = 0.2;
    l.osc[1].semi = 7.0;
    flt(l, 0, MODEL_SVF, 3, 0.55, 0.3, 0.2);
    env(l, 0, 0.004, 0.3, 0.85, 0.25);
    lfo(l, 0, 0, 5.5);
    l.lfo[0].delay = 0.4;
    l.lfo[0].fade_in = 0.5;
    m(l, 0, S_LFO0, D_PITCH, 0.008, S_NONE);
    m(l, 1, S_WHEEL, D_PITCH, 0.01, S_LFO0);
    l.play = 2;
    l.glide = 0.06;
    fx(l, 0, 4, [0.55, 0.62, 0.35, 0.45, 0.5, 0.25]);
}
fn lantern_solo(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 21, 0.3, 0.85);
    flt(l, 0, MODEL_LADDER, 1, 0.55, 0.15, 0.2);
    env(l, 0, 0.03, 0.4, 0.8, 0.25);
    env(l, 1, 0.05, 0.5, 0.4, 0.3);
    m(l, 0, S_ENV0 + 1, dparam(0, 1), 0.3, S_NONE);
    m(l, 1, S_PRESS, dcut(0), 0.25, S_NONE);
    l.play = 2;
    l.glide = 0.05;
    fx(l, 0, 4, [0.5, 0.58, 0.3, 0.4, 0.5, 0.2]);
    fx(l, 1, 5, [0.4, 0.5, 0.5, 0.1, 0.7, 0.15]);
}
fn sync_flare(p: &mut Program) {
    let l = a(p);
    va(l, 0, 0.66, 0.8, 2, 0.1);
    l.osc[0].p[4] = 1.0;
    l.osc[0].p[3] = 0.2;
    m(l, 0, S_ENV0 + 1, dparam(0, 3), 0.7, S_NONE);
    flt(l, 0, MODEL_SVF, 3, 0.65, 0.2, 0.0);
    env(l, 0, 0.002, 0.3, 0.8, 0.2);
    env(l, 1, 0.001, 0.6, 0.3, 0.3);
    l.play = 1;
}
fn pinwheel(p: &mut Program) {
    let l = a(p);
    kern(l, 0, 3, 3, 0.8);
    l.osc[0].kern[1].ratio = 2.0;
    l.osc[0].kern[2].ratio = 3.0;
    flt(l, 0, MODEL_SVF, 1, 0.8, 0.1, 0.0);
    env(l, 0, 0.002, 0.4, 0.7, 0.2);
    lfo(l, 0, 1, 4.0);
    m(l, 0, S_LFO0, dparam(0, 2), 0.2, S_NONE);
    m(l, 1, S_VEL, dparam(0, 1), 0.4, S_NONE);
}
fn blue_hour(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 4, 0.5, 0.8);
    flt(l, 0, MODEL_FORMANT, 0, 0.5, 0.3, 0.0);
    env(l, 0, 0.05, 0.4, 0.9, 0.35);
    lfo(l, 0, 7, 0.3);
    m(l, 0, S_LFO0, dcut(0), 0.4, S_NONE);
    m(l, 1, S_WHEEL, dcut(0), 0.5, S_NONE);
    l.play = 2;
    l.glide = 0.08;
    fx(l, 0, 5, [0.5, 0.55, 0.5, 0.1, 0.8, 0.2]);
}

fn slow_tectonics(p: &mut Program) {
    let l = a(p);
    va(l, 0, 0.66, 0.5, 6, 0.28);
    wt(l, 1, 20, 0.0, 0.6);
    m(l, 0, S_LFO0, dparam(1, 1), 0.5, S_NONE);
    lfo(l, 0, 0, 0.07);
    flt(l, 0, MODEL_SVF, 1, 0.5, 0.1, 0.0);
    env(l, 0, 1.4, 1.0, 1.0, 1.8);
    fx(l, 0, 2, [0.3, 0.5, 0.45, 0.4, 0.8, 0.5]);
    fx(l, 1, 5, [0.8, 0.8, 0.45, 0.2, 1.0, 0.35]);
    l.unison = 2;
    l.uni_spread = 0.8;
}
fn pillow_fort(p: &mut Program) {
    let l = a(p);
    va(l, 0, 0.33, 0.8, 4, 0.2);
    va(l, 1, 0.66, 0.4, 3, 0.25);
    l.osc[1].semi = 12.0;
    flt(l, 0, MODEL_LADDER, 1, 0.38, 0.1, 0.0);
    env(l, 0, 0.7, 0.8, 0.9, 1.2);
    env(l, 1, 1.0, 1.0, 0.6, 1.0);
    m(l, 0, S_ENV0 + 1, dcut(0), 0.25, S_NONE);
    fx(l, 0, 1, [0.2, 0.5, 0.4, 0.5, 0.5, 0.5]);
    fx(l, 1, 5, [0.7, 0.7, 0.5, 0.15, 1.0, 0.3]);
}
fn choir_of_dust(p: &mut Program) {
    let l = a(p);
    part(l, 0, 2, 2, 0.7);
    wt(l, 1, 4, 0.2, 0.4);
    m(l, 0, S_LFO0, dparam(1, 1), 0.6, S_NONE);
    lfo(l, 0, 7, 0.15);
    flt(l, 0, MODEL_SVF, 1, 0.6, 0.1, 0.0);
    env(l, 0, 0.9, 0.8, 1.0, 1.6);
    fx(l, 0, 5, [0.8, 0.85, 0.5, 0.2, 1.0, 0.45]);
}
fn horizon_wash(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 27, 0.0, 0.7);
    wt(l, 1, 32, 0.4, 0.4);
    m(l, 0, S_LFO0, dparam(0, 1), 0.9, S_NONE);
    lfo(l, 0, 1, 0.05);
    flt(l, 0, MODEL_SVF, 1, 0.6, 0.15, 0.0);
    env(l, 0, 1.0, 1.0, 1.0, 2.0);
    fx(l, 0, 3, [0.2, 0.4, 0.4, 0.6, 0.6, 0.4]);
    fx(l, 1, 5, [0.9, 0.9, 0.45, 0.25, 1.0, 0.4]);
}
fn amber_swell(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 20, 0.5, 0.8);
    va(l, 1, 0.66, 0.4, 3, 0.2);
    flt(l, 0, MODEL_DIODE, 1, 0.3, 0.2, 0.35);
    env(l, 0, 0.6, 0.6, 0.9, 0.9);
    env(l, 1, 1.2, 1.0, 0.7, 1.0);
    fx(l, 0, 2, [0.3, 0.6, 0.5, 0.35, 0.8, 0.4]);
    fx(l, 1, 5, [0.6, 0.7, 0.5, 0.1, 1.0, 0.25]);
}
fn ice_cathedral(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 8, 0.3, 0.6);
    wt(l, 1, 7, 0.0, 0.4);
    l.osc[1].semi = 12.0;
    flt(l, 0, MODEL_SVF, 1, 0.9, 0.0, 0.0);
    env(l, 0, 0.8, 1.0, 1.0, 2.5);
    m(l, 0, S_LFO0, dparam(0, 1), 0.7, S_NONE);
    lfo(l, 0, 0, 0.09);
    fx(l, 0, 5, [1.0, 0.95, 0.35, 0.3, 1.0, 0.5]);
}
fn velour_dusk(p: &mut Program) {
    let l = a(p);
    va(l, 0, 0.66, 0.6, 5, 0.35);
    flt(l, 0, MODEL_LADDER, 3, 0.4, 0.2, 0.25);
    l.filt[0].keytrack = 0.7;
    flt(l, 1, MODEL_SVF, 5, 0.1, 0.0, 0.0);
    l.filt_routing = 0;
    env(l, 0, 0.4, 0.6, 0.85, 0.9);
    env(l, 1, 0.8, 1.2, 0.5, 1.0);
    fx(l, 0, 1, [0.15, 0.55, 0.5, 0.4, 0.5, 0.45]);
    fx(l, 1, 5, [0.6, 0.7, 0.6, 0.15, 1.0, 0.3]);
}

fn tine_and_felt(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 18, 0.3, 0.8);
    m(l, 0, S_VEL, dparam(0, 1), 0.5, S_NONE);
    m(l, 1, S_ENV0 + 1, dparam(0, 1), -0.3, S_NONE);
    flt(l, 0, MODEL_SVF, 1, 0.8, 0.0, 0.0);
    env(l, 0, 0.002, 1.6, 0.0, 0.4);
    env(l, 1, 0.001, 0.5, 0.0, 0.3);
    l.env[0].sustain = 0.0;
    fx(l, 0, 2, [0.25, 0.35, 0.4, 0.3, 0.6, 0.3]);
}
fn wood_roads(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 6, 0.0, 0.8);
    flt(l, 0, MODEL_SVF, 1, 0.9, 0.0, 0.0);
    env(l, 0, 0.003, 0.3, 0.9, 0.1);
    lfo(l, 0, 0, 6.5);
    m(l, 0, S_WHEEL, dosc(0, 1), 0.0, S_NONE);
    fx(l, 0, 1, [0.35, 0.4, 0.4, 0.5, 0.5, 0.3]);
}
fn clav_district(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 19, 0.0, 0.85);
    m(l, 0, S_VEL, dparam(0, 1), 0.6, S_NONE);
    flt(l, 0, MODEL_SVF, 5, 0.3, 0.2, 0.0);
    flt(l, 1, MODEL_SVF, 1, 0.85, 0.0, 0.0);
    env(l, 0, 0.001, 0.35, 0.0, 0.12);
    fx(l, 0, 1, [0.5, 0.7, 0.4, 0.5, 0.5, 0.35]);
}
fn night_shift_keys(p: &mut Program) {
    let l = a(p);
    kern(l, 0, 3, 2, 0.8);
    l.osc[0].kern[1].ratio = 14.0;
    l.osc[0].kern[1].mod_amt = 0.4;
    l.osc[0].kern[1].a = 0.001;
    l.osc[0].kern[1].d = 0.15;
    l.osc[0].kern[1].s = 0.0;
    m(l, 0, S_VEL, dparam(0, 2), 0.4, S_NONE);
    flt(l, 0, MODEL_SVF, 1, 0.8, 0.0, 0.0);
    env(l, 0, 0.002, 1.2, 0.2, 0.5);
    fx(l, 0, 2, [0.2, 0.4, 0.45, 0.3, 0.7, 0.35]);
    fx(l, 1, 5, [0.5, 0.5, 0.5, 0.1, 1.0, 0.2]);
}
fn paper_organ(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 6, 0.4, 0.8);
    part(l, 1, 10, 1, 0.25);
    flt(l, 0, MODEL_SVF, 1, 0.75, 0.0, 0.0);
    env(l, 0, 0.01, 0.1, 1.0, 0.08);
    fx(l, 0, 1, [0.4, 0.6, 0.3, 0.5, 0.5, 0.5]);
}
fn brass_stack(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 21, 0.2, 0.7);
    va(l, 1, 0.66, 0.45, 3, 0.1);
    flt(l, 0, MODEL_LADDER, 1, 0.3, 0.1, 0.5);
    env(l, 0, 0.04, 0.2, 0.9, 0.15);
    env(l, 1, 0.08, 0.3, 0.7, 0.2);
    m(l, 0, S_VEL, dcut(0), 0.4, S_NONE);
    fx(l, 0, 5, [0.3, 0.4, 0.5, 0.0, 0.6, 0.15]);
}
fn hammer_town(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 22, 0.1, 0.75);
    res(l, 1, 6, 3, 0.5, 0.5, 0.4);
    flt(l, 0, MODEL_SVF, 1, 0.85, 0.0, 0.0);
    env(l, 0, 0.001, 1.4, 0.0, 0.5);
    m(l, 0, S_VEL, dparam(0, 1), 0.7, S_NONE);
    fx(l, 0, 5, [0.3, 0.4, 0.5, 0.0, 0.6, 0.15]);
}

fn glass_pluck(p: &mut Program) {
    let l = a(p);
    res(l, 0, 0, 0, 0.45, 0.65, 0.9);
    flt(l, 0, MODEL_SVF, 1, 0.9, 0.0, 0.0);
    env(l, 0, 0.001, 1.0, 0.0, 0.3);
    fx(l, 0, 4, [0.55, 0.65, 0.35, 0.5, 0.6, 0.25]);
}
fn copper_string(p: &mut Program) {
    let l = a(p);
    res(l, 0, 0, 1, 0.6, 0.5, 0.9);
    l.osc[0].p[7] = 0.15;
    flt(l, 0, MODEL_SVF, 1, 0.85, 0.0, 0.0);
    env(l, 0, 0.001, 1.5, 0.0, 0.4);
    fx(l, 0, 5, [0.3, 0.4, 0.4, 0.0, 0.5, 0.15]);
}
fn bamboo_walk(p: &mut Program) {
    let l = a(p);
    res(l, 0, 7, 0, 0.3, 0.55, 0.9);
    flt(l, 0, MODEL_SVF, 1, 0.9, 0.0, 0.0);
    env(l, 0, 0.001, 0.8, 0.0, 0.2);
    fx(l, 0, 4, [0.5, 0.6, 0.3, 0.5, 0.5, 0.2]);
}
fn spark_gap(p: &mut Program) {
    let l = a(p);
    va(l, 0, 0.66, 0.8, 2, 0.1);
    flt(l, 0, MODEL_LADDER, 1, 0.2, 0.3, 0.6);
    env(l, 0, 0.001, 0.25, 0.0, 0.1);
    env(l, 1, 0.001, 0.15, 0.0, 0.1);
    fx(l, 0, 4, [0.5, 0.6, 0.35, 0.5, 0.6, 0.3]);
}
fn drop_of_ink(p: &mut Program) {
    let l = a(p);
    kern(l, 0, 2, 2, 0.9);
    l.osc[0].kern[1].ratio = 3.0;
    l.osc[0].kern[1].d = 0.12;
    l.osc[0].kern[1].s = 0.0;
    l.osc[0].kern[1].mod_amt = 0.7;
    env(l, 0, 0.001, 0.7, 0.0, 0.3);
    flt(l, 0, MODEL_SVF, 1, 0.9, 0.0, 0.0);
    fx(l, 0, 5, [0.4, 0.5, 0.5, 0.05, 0.8, 0.2]);
}
fn pocket_harp(p: &mut Program) {
    let l = a(p);
    res(l, 0, 0, 1, 0.55, 0.45, 0.8);
    wt(l, 1, 18, 0.1, 0.25);
    env(l, 0, 0.001, 1.1, 0.0, 0.4);
    flt(l, 0, MODEL_SVF, 1, 0.9, 0.0, 0.0);
    fx(l, 0, 2, [0.2, 0.3, 0.4, 0.3, 0.8, 0.35]);
}

fn cold_chime(p: &mut Program) {
    let l = a(p);
    res(l, 0, 5, 1, 0.65, 0.75, 0.9);
    env(l, 0, 0.001, 2.0, 0.0, 1.0);
    flt(l, 0, MODEL_SVF, 1, 0.95, 0.0, 0.0);
    fx(l, 0, 5, [0.6, 0.7, 0.4, 0.05, 1.0, 0.3]);
}
fn temple_gong(p: &mut Program) {
    let l = a(p);
    res(l, 0, 4, 0, 0.85, 0.5, 0.9);
    l.osc[0].p[10] = 0.0;
    wt(l, 1, 26, 0.0, 0.25);
    env(l, 0, 0.003, 3.0, 0.0, 2.0);
    flt(l, 0, MODEL_SVF, 1, 0.8, 0.0, 0.0);
    fx(l, 0, 5, [0.7, 0.8, 0.4, 0.05, 1.0, 0.35]);
}
fn music_box_pawn(p: &mut Program) {
    let l = a(p);
    res(l, 0, 7, 1, 0.4, 0.7, 0.9);
    wt(l, 1, 7, 0.1, 0.3);
    env(l, 0, 0.001, 1.0, 0.0, 0.5);
    flt(l, 0, MODEL_SVF, 1, 0.95, 0.0, 0.0);
    fx(l, 0, 4, [0.6, 0.65, 0.35, 0.6, 0.5, 0.2]);
}
fn fm_dewdrop(p: &mut Program) {
    let l = a(p);
    kern(l, 0, 3, 2, 0.9);
    l.osc[0].kern[1].ratio = 3.5;
    l.osc[0].kern[1].mod_amt = 0.6;
    l.osc[0].kern[1].d = 0.5;
    l.osc[0].kern[1].s = 0.0;
    env(l, 0, 0.001, 1.8, 0.0, 0.8);
    flt(l, 0, MODEL_SVF, 1, 0.95, 0.0, 0.0);
    fx(l, 0, 5, [0.5, 0.6, 0.4, 0.05, 1.0, 0.3]);
}
fn silver_thaw(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 8, 0.0, 0.8);
    m(l, 0, S_ENV0 + 1, dparam(0, 1), 0.8, S_NONE);
    env(l, 0, 0.001, 2.0, 0.0, 1.0);
    env(l, 1, 0.001, 1.5, 0.0, 0.5);
    flt(l, 0, MODEL_SVF, 1, 0.95, 0.0, 0.0);
    fx(l, 0, 2, [0.2, 0.4, 0.4, 0.3, 0.8, 0.3]);
    fx(l, 1, 5, [0.6, 0.8, 0.4, 0.1, 1.0, 0.3]);
}

fn static_garden(p: &mut Program) {
    let l = a(p);
    part(l, 0, 15, 2, 0.8);
    wt(l, 1, 24, 0.0, 0.3);
    lfo(l, 0, 6, 0.8);
    m(l, 0, S_LFO0, dcut(0), 0.5, S_NONE);
    flt(l, 0, MODEL_SVF, 7, 0.6, 0.35, 0.0);
    env(l, 0, 1.2, 1.0, 1.0, 1.6);
    fx(l, 0, 1, [0.1, 0.8, 0.5, 0.3, 0.8, 0.5]);
    fx(l, 1, 5, [0.8, 0.8, 0.5, 0.2, 1.0, 0.35]);
}
fn insect_choir(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 23, 0.3, 0.7);
    part(l, 1, 13, 2, 0.4);
    lfo(l, 0, 4, 9.0);
    m(l, 0, S_LFO0, dosc(0, 1), 0.3, S_NONE);
    flt(l, 0, MODEL_FORMANT, 0, 0.5, 0.4, 0.0);
    env(l, 0, 0.6, 0.6, 1.0, 1.0);
    m(l, 1, S_LFO0 + 1, dcut(0), 0.6, S_NONE);
    lfo(l, 1, 7, 0.4);
    fx(l, 0, 5, [0.6, 0.7, 0.5, 0.1, 1.0, 0.3]);
}
fn tidal_machinery(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 9, 0.0, 0.7);
    va(l, 1, 1.0, 0.3, 1, 0.0);
    l.osc[1].semi = -12.0;
    m(l, 0, S_LFO0, dparam(0, 1), 0.9, S_NONE);
    lfo(l, 0, 1, 0.2);
    m(l, 1, S_LFO0 + 1, dcut(0), 0.4, S_NONE);
    lfo(l, 1, 2, 0.4);
    flt(l, 0, MODEL_DIODE, 1, 0.45, 0.45, 0.0);
    env(l, 0, 1.0, 1.0, 1.0, 1.5);
    fx(l, 0, 3, [0.15, 0.6, 0.35, 0.7, 0.5, 0.4]);
}
fn cracked_orchard(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 24, 0.5, 0.6);
    kern(l, 1, 4, 3, 0.4);
    lfo(l, 0, 6, 3.0);
    m(l, 0, S_LFO0, dparam(0, 1), 0.7, S_NONE);
    m(l, 1, S_KOM, dosc(1, 0), 0.0, S_NONE);
    flt(l, 0, MODEL_LADDER, 1, 0.5, 0.2, 0.0);
    env(l, 0, 0.2, 0.5, 0.9, 0.8);
    fx(l, 0, 7, [0.3, 0.6, 0.6, 0.5, 0.5, 0.3]);
    fx(l, 1, 5, [0.5, 0.6, 0.5, 0.1, 1.0, 0.25]);
}

fn eight_bit_sunrise(p: &mut Program) {
    let l = a(p);
    va(l, 0, 1.0, 0.8, 1, 0.0);
    l.osc[0].p[1] = 0.5;
    flt(l, 0, MODEL_SVF, 1, 0.85, 0.0, 0.0);
    env(l, 0, 0.001, 0.15, 0.4, 0.08);
    p.arp = ArpP { mode: 1, pattern: 2, octaves: 2, div: 5, gate: 0.55, ..ArpP::default() };
}
fn marching_ants(p: &mut Program) {
    let l = a(p);
    va(l, 0, 0.66, 0.7, 2, 0.1);
    flt(l, 0, MODEL_LADDER, 1, 0.25, 0.25, 0.5);
    env(l, 0, 0.001, 0.15, 0.0, 0.06);
    env(l, 1, 0.001, 0.12, 0.0, 0.05);
    fx(l, 0, 4, [0.55, 0.62, 0.4, 0.5, 0.5, 0.25]);
    p.arp = ArpP { mode: 1, pattern: 0, octaves: 1, div: 2, gate: 0.4, rhythm_on: true, rhythm: 3, ..ArpP::default() };
}
fn rain_on_tin(p: &mut Program) {
    let l = a(p);
    res(l, 0, 1, 0, 0.2, 0.6, 0.9);
    flt(l, 0, MODEL_SVF, 1, 0.95, 0.0, 0.0);
    env(l, 0, 0.001, 0.4, 0.0, 0.15);
    fx(l, 0, 5, [0.5, 0.5, 0.5, 0.05, 1.0, 0.3]);
    p.arp = ArpP { mode: 1, pattern: 5, octaves: 3, div: 8, gate: 0.3, ..ArpP::default() };
}
fn step_ladder(p: &mut Program) {
    let l = a(p);
    kern(l, 0, 2, 2, 0.8);
    l.osc[0].kern[1].ratio = 2.0;
    flt(l, 0, MODEL_LADDER, 1, 0.35, 0.3, 0.0);
    m(l, 0, S_STEP0, dcut(0), 0.6, S_NONE);
    m(l, 1, S_STEP0 + 1, dparam(0, 2), 0.4, S_NONE);
    env(l, 0, 0.001, 0.2, 0.0, 0.08);
    let mut ap = ArpP { mode: 2, div: 5, seq_len: 16, gate: 0.5, ..ArpP::default() };
    let pat: [i8; 16] = [0, 0, 12, 0, 7, 0, 10, 12, 0, 0, 12, 0, 5, 7, 3, 0];
    for (i, n) in pat.iter().enumerate() {
        ap.seq[i].note = *n;
        ap.seq[i].on = i % 8 != 5;
        ap.seq[i].vel = if i % 4 == 0 { 0.95 } else { 0.7 };
        ap.seq[i].lane = [(i as f32 / 15.0), if i % 2 == 0 { 1.0 } else { 0.0 }];
        ap.seq[i].gate = 0.45;
    }
    p.arp = ap;
}
fn clockwork_orange(p: &mut Program) {
    let l = a(p);
    va(l, 0, 0.0, 0.8, 1, 0.0);
    va(l, 1, 0.33, 0.3, 1, 0.0);
    l.osc[1].semi = 12.0;
    flt(l, 0, MODEL_DIODE, 1, 0.6, 0.2, 0.0);
    env(l, 0, 0.001, 0.12, 0.0, 0.05);
    let mut ap = ArpP { mode: 2, div: 5, seq_len: 12, gate: 0.4, ..ArpP::default() };
    let pat: [i8; 12] = [0, 7, 12, 7, 0, 5, 12, 5, 0, 3, 10, 3];
    for (i, n) in pat.iter().enumerate() {
        ap.seq[i].note = *n;
        ap.seq[i].gate = 0.35;
    }
    p.arp = ap;
}
fn skipping_stones(p: &mut Program) {
    let l = a(p);
    wt(l, 0, 19, 0.2, 0.8);
    flt(l, 0, MODEL_SVF, 3, 0.45, 0.25, 0.3);
    env(l, 0, 0.001, 0.2, 0.0, 0.08);
    env(l, 1, 0.001, 0.15, 0.0, 0.08);
    p.arp = ArpP { mode: 1, pattern: 3, octaves: 2, div: 5, gate: 0.5, swing: 0.4, rhythm_on: true, rhythm: 13, ..ArpP::default() };
}

fn thunder_sheet(p: &mut Program) {
    let l = a(p);
    part(l, 0, 7, 2, 0.7);
    wt(l, 1, 23, 0.8, 0.4);
    flt(l, 0, MODEL_LADDER, 1, 0.25, 0.4, 0.0);
    env(l, 0, 0.5, 2.0, 0.8, 3.0);
    lfo(l, 0, 7, 0.1);
    m(l, 0, S_LFO0, dcut(0), 0.7, S_NONE);
    fx(l, 0, 5, [1.0, 0.95, 0.3, 0.2, 1.0, 0.5]);
}
fn laser_rain(p: &mut Program) {
    let l = a(p);
    va(l, 0, 0.66, 0.8, 1, 0.0);
    flt(l, 0, MODEL_SVF, 3, 0.7, 0.5, 0.0);
    env(l, 0, 0.001, 0.4, 0.0, 0.2);
    env(l, 1, 0.001, 0.35, 0.0, 0.1);
    m(l, 0, S_ENV0 + 1, D_PITCH, 0.4, S_NONE);
    m(l, 1, S_ENV0 + 1, dcut(0), 0.4, S_NONE);
    fx(l, 0, 4, [0.45, 0.55, 0.5, 0.5, 0.7, 0.35]);
}
fn riser_from_below(p: &mut Program) {
    let l = a(p);
    va(l, 0, 0.66, 0.6, 5, 0.4);
    part(l, 1, 7, 2, 0.35);
    flt(l, 0, MODEL_SVF, 3, 0.1, 0.45, 0.0);
    env(l, 0, 3.0, 0.5, 1.0, 1.0);
    env(l, 1, 3.5, 0.5, 1.0, 1.0);
    m(l, 0, S_ENV0 + 1, dcut(0), 1.0, S_NONE);
    m(l, 1, S_ENV0 + 1, D_PITCH, 0.12, S_NONE);
    fx(l, 0, 3, [0.3, 0.5, 0.4, 0.6, 0.6, 0.3]);
    fx(l, 1, 5, [0.7, 0.7, 0.5, 0.1, 1.0, 0.25]);
}
fn broken_radio(p: &mut Program) {
    let l = a(p);
    part(l, 0, 13, 2, 0.7);
    wt(l, 1, 16, 0.5, 0.3);
    flt(l, 0, MODEL_SVF, 7, 0.55, 0.4, 0.0);
    env(l, 0, 0.1, 0.5, 0.9, 0.5);
    lfo(l, 0, 6, 6.0);
    m(l, 0, S_LFO0, dcut(0), 0.7, S_NONE);
    l.former = FormerPatch { mode: 2, a: 0.6, b: 0.4, freq: 0.5, mix: 0.7, pos: 2 };
    fx(l, 0, 7, [0.5, 0.4, 0.5, 0.5, 0.5, 0.5]);
}
fn gravity_well(p: &mut Program) {
    let l = a(p);
    kern(l, 0, 2, 3, 0.8);
    l.osc[0].kern[1].ratio = 0.5;
    l.osc[0].kern[2].ratio = 1.5;
    m(l, 0, S_ENV0 + 1, D_PITCH, -0.5, S_NONE);
    env(l, 0, 0.001, 1.5, 0.0, 1.0);
    env(l, 1, 0.001, 0.6, 0.0, 0.5);
    flt(l, 0, MODEL_LADDER, 1, 0.4, 0.3, 0.0);
    fx(l, 0, 7, [0.3, 0.4, 0.3, 0.5, 0.5, 0.3]);
    fx(l, 1, 5, [0.8, 0.8, 0.4, 0.1, 1.0, 0.3]);
}

fn breath_of_reed(p: &mut Program) {
    let l = a(p);
    res(l, 0, 3, 2, 0.5, 0.5, 0.8);
    l.osc[0].p[10] = 0.5;
    part(l, 1, 8, 2, 0.25);
    flt(l, 0, MODEL_SVF, 1, 0.7, 0.1, 0.0);
    env(l, 0, 0.12, 0.3, 0.9, 0.3);
    lfo(l, 0, 0, 5.0);
    l.lfo[0].delay = 0.5;
    m(l, 0, S_LFO0, D_PITCH, 0.006, S_NONE);
    l.play = 2;
    l.glide = 0.04;
    fx(l, 0, 5, [0.4, 0.5, 0.5, 0.0, 0.7, 0.2]);
}
fn bowed_lake(p: &mut Program) {
    let l = a(p);
    res(l, 0, 0, 5, 0.75, 0.55, 0.9);
    l.osc[0].p[10] = 0.8;
    flt(l, 0, MODEL_SVF, 1, 0.75, 0.0, 0.0);
    env(l, 0, 0.35, 0.4, 1.0, 0.8);
    lfo(l, 0, 0, 5.2);
    l.lfo[0].fade_in = 0.8;
    m(l, 0, S_LFO0, D_PITCH, 0.005, S_NONE);
    fx(l, 0, 5, [0.5, 0.6, 0.5, 0.05, 0.9, 0.25]);
}
fn pan_flute_fog(p: &mut Program) {
    let l = a(p);
    part(l, 0, 8, 1, 0.6);
    res(l, 1, 3, 0, 0.35, 0.5, 0.5);
    l.osc[1].p[10] = 0.4;
    flt(l, 0, MODEL_SVF, 1, 0.6, 0.15, 0.0);
    env(l, 0, 0.1, 0.3, 0.9, 0.4);
    fx(l, 0, 5, [0.6, 0.7, 0.5, 0.1, 1.0, 0.3]);
}
fn rosewood_drift(p: &mut Program) {
    let l = a(p);
    part(l, 0, 6, 0, 0.8);
    res(l, 1, 7, 0, 0.35, 0.5, 0.45);
    flt(l, 0, MODEL_SVF, 1, 0.9, 0.0, 0.0);
    env(l, 0, 0.001, 0.9, 0.0, 0.3);
    fx(l, 0, 5, [0.4, 0.5, 0.5, 0.0, 0.7, 0.15]);
}
fn vox_lumina(p: &mut Program) {
    let l = a(p);
    part(l, 0, 0, 1, 0.8);
    wt(l, 1, 3, 0.5, 0.35);
    flt(l, 0, MODEL_FORMANT, 0, 0.5, 0.25, 0.0);
    env(l, 0, 0.25, 0.4, 1.0, 0.6);
    m(l, 0, S_WHEEL, dparam(1, 1), 0.6, S_NONE);
    m(l, 1, S_LFO0, D_PITCH, 0.006, S_NONE);
    lfo(l, 0, 0, 5.5);
    fx(l, 0, 2, [0.3, 0.4, 0.45, 0.3, 0.7, 0.3]);
    fx(l, 1, 5, [0.6, 0.7, 0.5, 0.1, 1.0, 0.25]);
}

pub(super) const LEGACY: &[Preset] = &[
    Preset { name: "Sub Tide", cat: BASS, build: sub_tide },
    Preset { name: "Rubber Floor", cat: BASS, build: rubber_floor },
    Preset { name: "Concrete Pulse", cat: BASS, build: concrete_pulse },
    Preset { name: "Glass Grind", cat: BASS, build: glass_grind },
    Preset { name: "Four-Op Growl", cat: BASS, build: four_op_growl },
    Preset { name: "Bricklayer", cat: BASS, build: bricklayer },
    Preset { name: "Velvet Drone", cat: BASS, build: velvet_drone },
    Preset { name: "Razor Ribbon", cat: LEAD, build: razor_ribbon },
    Preset { name: "Lantern Solo", cat: LEAD, build: lantern_solo },
    Preset { name: "Sync Flare", cat: LEAD, build: sync_flare },
    Preset { name: "Pinwheel", cat: LEAD, build: pinwheel },
    Preset { name: "Blue Hour", cat: LEAD, build: blue_hour },
    Preset { name: "Slow Tectonics", cat: PAD, build: slow_tectonics },
    Preset { name: "Pillow Fort", cat: PAD, build: pillow_fort },
    Preset { name: "Choir of Dust", cat: PAD, build: choir_of_dust },
    Preset { name: "Horizon Wash", cat: PAD, build: horizon_wash },
    Preset { name: "Amber Swell", cat: PAD, build: amber_swell },
    Preset { name: "Ice Cathedral", cat: PAD, build: ice_cathedral },
    Preset { name: "Velour Dusk", cat: PAD, build: velour_dusk },
    Preset { name: "Tine and Felt", cat: KEYS, build: tine_and_felt },
    Preset { name: "Wood Roads", cat: KEYS, build: wood_roads },
    Preset { name: "Clav District", cat: KEYS, build: clav_district },
    Preset { name: "Night Shift Keys", cat: KEYS, build: night_shift_keys },
    Preset { name: "Paper Organ", cat: KEYS, build: paper_organ },
    Preset { name: "Brass Stack", cat: KEYS, build: brass_stack },
    Preset { name: "Hammer Town", cat: KEYS, build: hammer_town },
    Preset { name: "Glass Pluck", cat: PLUCK, build: glass_pluck },
    Preset { name: "Copper String", cat: PLUCK, build: copper_string },
    Preset { name: "Bamboo Walk", cat: PLUCK, build: bamboo_walk },
    Preset { name: "Spark Gap", cat: PLUCK, build: spark_gap },
    Preset { name: "Drop of Ink", cat: PLUCK, build: drop_of_ink },
    Preset { name: "Pocket Harp", cat: PLUCK, build: pocket_harp },
    Preset { name: "Cold Chime", cat: BELL, build: cold_chime },
    Preset { name: "Temple Gong", cat: BELL, build: temple_gong },
    Preset { name: "Music Box Pawn", cat: BELL, build: music_box_pawn },
    Preset { name: "FM Dewdrop", cat: BELL, build: fm_dewdrop },
    Preset { name: "Silver Thaw", cat: BELL, build: silver_thaw },
    Preset { name: "Static Garden", cat: TEXT, build: static_garden },
    Preset { name: "Insect Choir", cat: TEXT, build: insect_choir },
    Preset { name: "Tidal Machinery", cat: TEXT, build: tidal_machinery },
    Preset { name: "Cracked Orchard", cat: TEXT, build: cracked_orchard },
    Preset { name: "8-Bit Sunrise", cat: RHYTHM, build: eight_bit_sunrise },
    Preset { name: "Marching Ants", cat: RHYTHM, build: marching_ants },
    Preset { name: "Rain on Tin", cat: RHYTHM, build: rain_on_tin },
    Preset { name: "Step Ladder", cat: RHYTHM, build: step_ladder },
    Preset { name: "Clockwork Orange", cat: RHYTHM, build: clockwork_orange },
    Preset { name: "Skipping Stones", cat: RHYTHM, build: skipping_stones },
    Preset { name: "Thunder Sheet", cat: FXC, build: thunder_sheet },
    Preset { name: "Laser Rain", cat: FXC, build: laser_rain },
    Preset { name: "Riser From Below", cat: FXC, build: riser_from_below },
    Preset { name: "Broken Radio", cat: FXC, build: broken_radio },
    Preset { name: "Gravity Well", cat: FXC, build: gravity_well },
    Preset { name: "Breath of Reed", cat: ORGANIC, build: breath_of_reed },
    Preset { name: "Bowed Lake", cat: ORGANIC, build: bowed_lake },
    Preset { name: "Pan Flute Fog", cat: ORGANIC, build: pan_flute_fog },
    Preset { name: "Rosewood Drift", cat: ORGANIC, build: rosewood_drift },
    Preset { name: "Vox Lumina", cat: ORGANIC, build: vox_lumina },
];

pub struct Entry {
    pub name: &'static str,
    pub cat: usize,
    pub program: Program,
}

static BANK: std::sync::OnceLock<Vec<Entry>> = std::sync::OnceLock::new();

/// Every factory program: the original 58 first (their numbers are saved in users' patches, so they never move),
/// then the generated bank (`bank.rs`).
/// The factory list before loudness trims.
pub fn presets_raw() -> Vec<Entry> {
    let mut v: Vec<Entry> = LEGACY
        .iter()
        .map(|p| {
            let mut prog = Program::default();
            (p.build)(&mut prog);
            Entry { name: p.name, cat: p.cat, program: prog }
        })
        .collect();
    v.extend(super::bank::generate());
    v
}

pub fn presets() -> &'static [Entry] {
    BANK.get_or_init(|| {
        let mut v: Vec<Entry> = LEGACY
            .iter()
            .map(|p| {
                let mut prog = Program::default();
                (p.build)(&mut prog);
                Entry { name: p.name, cat: p.cat, program: prog }
            })
            .collect();
        v.extend(super::bank::generate());
        // loudness trims, measured by `bank::tests::tune_gains` (index = position in this list)
        for (e, g) in v.iter_mut().zip(super::bank_gains::GAINS.iter()) {
            super::bank::apply_gain(&mut e.program.patch, *g);
        }
        v
    })
}

pub fn build(i: usize) -> Program {
    let b = presets();
    b[i.min(b.len() - 1)].program
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::engine::*;

    #[test]
    fn names_are_unique_and_categories_valid_and_none_borrow_a_brand() {
        let mut names: Vec<_> = presets().iter().map(|p| p.name.to_lowercase()).collect();
        names.sort();
        let n = names.len();
        names.dedup();
        assert_eq!(names.len(), n, "duplicate names");
        assert!(presets().iter().all(|p| p.cat < CATEGORIES.len()));
        for c in 0..CATEGORIES.len() {
            assert!(presets().iter().any(|p| p.cat == c), "category {} is empty", CATEGORIES[c]);
        }
        for p in presets() {
            let l = p.name.to_lowercase();
            assert!(!l.contains("waldorf") && !l.contains("iridium") && !l.contains("prism"), "{}", p.name);
        }
    }

    #[test]
    fn every_preset_sounds_stays_finite_and_in_range_at_low_and_high_notes() {
        for (i, pr) in presets().iter().enumerate() {
            let prog = build(i);
            for &note in &[36u8, 60, 84] {
                let mut e = Engine::new(48000.0);
                e.note_on(&prog.patch, note, 0.9);
                let mut peak = 0.0f32;
                let (mut l, mut r) = (vec![0.0; 512], vec![0.0; 512]);
                let mut late = 0.0f32;
                for blk in 0..300 {
                    e.render(&prog.patch, 120.0, 0.0, &mut l, &mut r);
                    for k in 0..512 {
                        assert!(l[k].is_finite() && r[k].is_finite(), "{} note {note}", pr.name);
                        let a = l[k].abs().max(r[k].abs());
                        peak = peak.max(a);
                        if blk > 100 {
                            late = late.max(a);
                        }
                    }
                }
                assert!(peak > 0.01, "{} at note {note} is silent ({peak})", pr.name);
                assert!(peak <= 1.0, "{} clips ({peak})", pr.name);
                let _ = late;
            }
        }
    }

    #[test]
    fn at_least_fifty_original_presets_across_all_categories() {
        assert!(presets().len() >= 50, "{}", presets().len());
    }
}
