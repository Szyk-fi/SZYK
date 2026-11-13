//! The starter patches ("collections"): ordinary patches of 4 to 8 blocks with sensible knobs and a one-line lesson.
//! The first is the reference voice of M1 (a sine through a VCA), so the wear model can be heard on its own.
//! Each collection also says which of its knobs the eight role controls (Cutoff, Resonance, ...) move.
use super::blocks::Kind;
use super::graph::Patch;

/// The role controls, in the order of their parameters.
pub const ROLES: [&str; 8] = ["Cutoff", "Resonance", "Attack", "Release", "Shape", "Detune", "Rate", "Depth"];
pub const NAMES: [&str; 27] = ["REFERENCE", "MONO LEAD", "DUO PAD", "PLUCK", "BASS", "BRASS", "NOISE PERC", "STRINGS", "ECHO LEAD", "CHORUS PAD", "FOLD BELL", "BENCH DRIVE", "DRUM KIT", "ENSEMBLE", "WEST COAST", "SEQUENCE", "HAND WAVE", "RHYTHM BOX", "CHAOS RACK", "THRU ZERO", "ROTARY ORGAN", "TRAP SOLO", "TUBE AMP", "RIBBON LEAD", "VOICE BOX", "TOUCH PAD", "FILTER PAIR"];
pub const LESSONS: [&str; 27] = [
    "One sine core: AGE and TEMP move its pitch, see BLOCK",
    "Saw, ladder, two envelopes: warm-up drift in the first minute",
    "Two cores into a state variable filter: detune comes from the parts",
    "Pulse and a snap envelope: wear changes the snap",
    "Saw and ladder: the low end shows supply sag at AGE 1",
    "Pulse and saw through a slow ladder: a recap changes the swell",
    "Noise through a filter: hiss and crackle grow with age",
    "Two detuned saws, a filter and a slow vibrato",
    "A lead into a bucket delay: a worn chip dulls and whines",
    "Twin core, OTA filter, two bucket lines: one to each side",
    "A sine folded by its own envelope: diode match sets the tone",
    "A board from the BENCH in the patch: an op-amp driven to its rails",
    "Hold a key: a clock plays five drum voices, each unit its own kit",
    "One master, dividers, three swept bucket lines: a string machine",
    "A folded triangle through a lamp-and-cell gate into two springs",
    "Hold a key: eight steps strike a lamp-and-cell gate, accents stack",
    "Two hands set pitch and loudness: ASSIGN them to Detune and Depth",
    "A clock, dividers and logic play a kick, a tom and a cowbell",
    "Random voltages, a shift register and a comparator drive a filter",
    "Thru-zero FM into a subharmonic mixer and a pole-mix filter",
    "Divider organ, photocell vibrato, a cabinet whose speed ramps",
    "A looping trapezoid sweeps a frequency shift under the key",
    "A saw with sliding copies through a tube stage and a swing amp",
    "Ribbon: pitch; pressure: vibrato depth; a swing amp voices it",
    "Noise talks through a vocoder, a resonant EQ and a fixed bank",
    "A touch plate dials a grit filter's cutoff under the key's note",
    "Two filters in a row: the multi-input, then the pole mix",
];

struct B {
    p: Patch,
}
impl B {
    fn new(mono: bool) -> B {
        let mut p = Patch { mono, ..Patch::default() };
        p.add(Kind::Keys);
        B { p }
    }
    fn add(&mut self, k: Kind, knob: &[f32]) -> usize {
        let i = self.p.add(k);
        for (j, v) in knob.iter().enumerate() {
            self.p.nodes[i].knob[j] = *v;
        }
        i
    }
    fn w(&mut self, from: usize, out: usize, to: usize, inp: usize) {
        self.p.wire(from, out, to, inp);
    }
}

pub fn count() -> usize {
    NAMES.len()
}

pub fn build(i: usize) -> Patch {
    let i = i.min(NAMES.len() - 1);
    match i {
        0 => {
            let mut b = B::new(false);
            let o = b.add(Kind::Sine, &[]);
            let a = b.add(Kind::Adsr, &[0.1, 0.5, 1.0, 0.45]);
            let v = b.add(Kind::VcaLin, &[]);
            let out = b.add(Kind::Out, &[0.25]);
            b.w(o, 0, v, 0);
            b.w(a, 0, v, 1);
            b.w(v, 0, out, 0);
            b.p.pins = [None, None, Some((a, 0)), Some((a, 3)), None, Some((o, 1)), None, None];
            b.p
        }
        1 => {
            let mut b = B::new(true);
            let o = b.add(Kind::CoreSaw, &[0.5, 0.5, 0.004]);
            let f = b.add(Kind::Ladder4, &[0.74, 0.35, 0.15]);
            let ef = b.add(Kind::Adsr, &[0.05, 0.45, 0.35, 0.4]);
            let ea = b.add(Kind::Adsr, &[0.05, 0.5, 0.8, 0.45]);
            let v = b.add(Kind::VcaOta, &[]);
            let l = b.add(Kind::LfoTri, &[0.45, 0.5]);
            let out = b.add(Kind::Out, &[0.9]);
            b.w(o, 0, f, 0);
            b.w(ef, 0, f, 1);
            b.w(f, 0, v, 0);
            b.w(ea, 0, v, 1);
            b.w(l, 0, o, 1);
            b.w(v, 0, out, 0);
            b.p.pins = [Some((f, 0)), Some((f, 1)), Some((ea, 0)), Some((ea, 3)), Some((f, 2)), Some((o, 1)), Some((l, 0)), Some((l, 1))];
            b.p
        }
        2 => {
            let mut b = B::new(false);
            let o1 = b.add(Kind::CoreSaw, &[0.5, 0.52]);
            let o2 = b.add(Kind::CorePulse, &[0.5, 0.48, 0.0, 0.45]);
            let m = b.add(Kind::MixOpamp, &[0.5, 0.5]);
            let f = b.add(Kind::Svf, &[0.55, 0.25, 0.1]);
            let ef = b.add(Kind::Adsr, &[0.45, 0.5, 0.6, 0.6]);
            let ea = b.add(Kind::Adsr, &[0.4, 0.5, 0.9, 0.6]);
            let v = b.add(Kind::VcaOta, &[]);
            let out = b.add(Kind::Out, &[0.4]);
            b.w(o1, 0, m, 0);
            b.w(o2, 0, m, 1);
            b.w(m, 0, f, 0);
            b.w(ef, 0, f, 1);
            b.w(f, 0, v, 0);
            b.w(ea, 0, v, 1);
            b.w(v, 0, out, 0);
            b.p.pins = [Some((f, 0)), Some((f, 1)), Some((ea, 0)), Some((ea, 3)), Some((o2, 3)), Some((o2, 1)), None, None];
            b.p
        }
        3 => {
            let mut b = B::new(false);
            let o = b.add(Kind::CorePulse, &[0.5, 0.5, 0.0, 0.4]);
            let f = b.add(Kind::Svf, &[0.45, 0.4, 0.2]);
            let e = b.add(Kind::Ad, &[0.0, 0.32]);
            let v = b.add(Kind::VcaLin, &[]);
            let out = b.add(Kind::Out, &[0.9]);
            b.w(o, 0, f, 0);
            b.w(e, 0, f, 1);
            b.w(f, 0, v, 0);
            b.w(e, 0, v, 1);
            b.w(v, 0, out, 0);
            b.p.pins = [Some((f, 0)), Some((f, 1)), Some((e, 0)), Some((e, 1)), Some((o, 3)), Some((o, 1)), None, None];
            b.p
        }
        4 => {
            let mut b = B::new(true);
            let o = b.add(Kind::CoreSaw, &[0.3, 0.5]);
            let f = b.add(Kind::Ladder4, &[0.66, 0.4, 0.12]);
            let ef = b.add(Kind::Adsr, &[0.0, 0.4, 0.2, 0.3]);
            let ea = b.add(Kind::Adsr, &[0.0, 0.5, 0.9, 0.35]);
            let v = b.add(Kind::VcaOta, &[]);
            let out = b.add(Kind::Out, &[0.9]);
            b.w(o, 0, f, 0);
            b.w(ef, 0, f, 1);
            b.w(f, 0, v, 0);
            b.w(ea, 0, v, 1);
            b.w(v, 0, out, 0);
            b.p.pins = [Some((f, 0)), Some((f, 1)), Some((ea, 0)), Some((ea, 3)), Some((f, 2)), Some((o, 1)), None, None];
            b.p
        }
        5 => {
            let mut b = B::new(false);
            let o1 = b.add(Kind::CorePulse, &[0.5, 0.5, 0.0, 0.5]);
            let o2 = b.add(Kind::CoreSaw, &[0.5, 0.53]);
            let m = b.add(Kind::MixOpamp, &[0.5, 0.5]);
            let f = b.add(Kind::Ladder4, &[0.7, 0.25, 0.14]);
            let ef = b.add(Kind::Adsr, &[0.5, 0.5, 0.6, 0.5]);
            let ea = b.add(Kind::Adsr, &[0.45, 0.5, 0.9, 0.5]);
            let v = b.add(Kind::VcaOta, &[]);
            let out = b.add(Kind::Out, &[0.9]);
            b.w(o1, 0, m, 0);
            b.w(o2, 0, m, 1);
            b.w(m, 0, f, 0);
            b.w(ef, 0, f, 1);
            b.w(f, 0, v, 0);
            b.w(ea, 0, v, 1);
            b.w(v, 0, out, 0);
            b.p.pins = [Some((f, 0)), Some((f, 1)), Some((ea, 0)), Some((ea, 3)), Some((o1, 3)), Some((o2, 1)), None, None];
            b.p
        }
        6 => {
            let mut b = B::new(false);
            let n = b.add(Kind::Noise, &[1.0]);
            let f = b.add(Kind::Svf, &[0.92, 0.2, 0.2]);
            let e = b.add(Kind::Ad, &[0.0, 0.3]);
            let v = b.add(Kind::VcaLin, &[]);
            let out = b.add(Kind::Out, &[1.0]);
            b.w(n, 0, f, 0);
            b.w(e, 0, f, 1);
            b.w(f, 0, v, 0);
            b.w(e, 0, v, 1);
            b.w(v, 0, out, 0);
            b.p.pins = [Some((f, 0)), Some((f, 1)), Some((e, 0)), Some((e, 1)), Some((n, 0)), None, None, None];
            b.p
        }
        8 => {
            let mut b = B::new(true);
            let o = b.add(Kind::CoreSaw, &[0.5, 0.5]);
            let f = b.add(Kind::Ladder4, &[0.78, 0.25, 0.15]);
            let ef = b.add(Kind::Adsr, &[0.05, 0.45, 0.3, 0.35]);
            let ea = b.add(Kind::Adsr, &[0.02, 0.5, 0.7, 0.35]);
            let v = b.add(Kind::VcaOta, &[]);
            let d = b.add(Kind::DelayBbd, &[0.75, 0.3, 0.35]);
            let out = b.add(Kind::Out, &[1.0]);
            b.w(o, 0, f, 0);
            b.w(ef, 0, f, 1);
            b.w(f, 0, v, 0);
            b.w(ea, 0, v, 1);
            b.w(v, 0, d, 0);
            b.w(d, 0, out, 0);
            b.p.pins = [Some((f, 0)), Some((f, 1)), Some((ea, 0)), Some((ea, 3)), Some((d, 2)), Some((o, 1)), Some((d, 0)), Some((d, 1))];
            b.p
        }
        9 => {
            let mut b = B::new(false);
            let t = b.add(Kind::TwinCore, &[0.5, 0.5, 0.0, 0.56, 0.0, 0.5]);
            let f = b.add(Kind::Ota2, &[0.6, 0.25, 0.1]);
            let ef = b.add(Kind::Adsr, &[0.45, 0.5, 0.6, 0.6]);
            let ea = b.add(Kind::Adsr, &[0.4, 0.5, 0.9, 0.6]);
            let v = b.add(Kind::VcaOta, &[]);
            let c = b.add(Kind::ChorusBbd, &[0.3, 0.5, 0.5]);
            let out = b.add(Kind::Out, &[0.4]);
            b.w(t, 2, f, 0);
            b.w(ef, 0, f, 1);
            b.w(f, 0, v, 0);
            b.w(ea, 0, v, 1);
            b.w(v, 0, c, 0);
            b.w(c, 0, out, 0);
            b.w(c, 1, out, 1);
            b.p.pins = [Some((f, 0)), Some((f, 1)), Some((ea, 0)), Some((ea, 3)), Some((t, 5)), Some((t, 3)), Some((c, 0)), Some((c, 1))];
            b.p
        }
        10 => {
            let mut b = B::new(false);
            let o = b.add(Kind::Sine, &[0.5, 0.5]);
            let w = b.add(Kind::Wavefold, &[0.45, 0.5, 0.6]);
            let e = b.add(Kind::Ad, &[0.0, 0.62]);
            // (a linear VCA: under an exponential one a decay this short is over in a few milliseconds)
            let v = b.add(Kind::VcaLin, &[]);
            let out = b.add(Kind::Out, &[0.3]);
            b.w(o, 0, w, 0);
            b.w(e, 0, w, 1);
            b.w(w, 0, v, 0);
            b.w(e, 0, v, 1);
            b.w(v, 0, out, 0);
            b.p.pins = [None, None, Some((e, 0)), Some((e, 1)), Some((w, 0)), Some((o, 1)), None, Some((w, 2))];
            b.p
        }
        11 => {
            // the fourth BENCH starter (an inverting op-amp stage, gain 4.7) wrapped as a block: a 5 V saw does not
            // fit between its rails
            let mut b = B::new(true);
            let o = b.add(Kind::CoreSaw, &[0.5, 0.5]);
            let bd = b.add(Kind::Board, &[]);
            b.p.nodes[bd].board = Some(std::sync::Arc::new(super::discrete::starters::gain()));
            let f = b.add(Kind::Svf, &[0.6, 0.3, 0.1]);
            let ea = b.add(Kind::Adsr, &[0.02, 0.5, 0.8, 0.4]);
            let v = b.add(Kind::VcaLin, &[]);
            let out = b.add(Kind::Out, &[0.1]);
            b.w(o, 0, bd, 0);
            b.w(bd, 0, f, 0);
            b.w(f, 0, v, 0);
            b.w(ea, 0, v, 1);
            b.w(v, 0, out, 0);
            b.p.pins = [Some((f, 0)), Some((f, 1)), Some((ea, 0)), Some((ea, 3)), None, Some((o, 1)), None, None];
            b.p
        }
        12 => {
            // the clock runs while a key is held. Every beat pings the kick and steps a row of two: its STEP1
            // output is the backbeat, for the snare and the clap. The clock's X2 output closes the hat
            let mut b = B::new(false);
            let c = b.add(Kind::Clock, &[0.6131, 0.0, 0.5]);
            let q = b.add(Kind::Seq8, &[0.5, 0.5, 0.5, 0.5, 0.5, 1.0 / 7.0]);
            let k = b.add(Kind::KickT, &[0.4, 0.5, 0.5]);
            let sn = b.add(Kind::Snare2T, &[0.5, 0.6, 0.5]);
            let m = b.add(Kind::Metal6, &[0.5, 0.5, 0.5]);
            let h = b.add(Kind::HiHat, &[0.5, 0.6, 1.0]);
            let cl = b.add(Kind::Clap4, &[0.5, 0.4, 0.5]);
            let mix = b.add(Kind::MixOpamp, &[0.8, 0.6, 0.45]);
            let out = b.add(Kind::Out, &[0.6]);
            b.w(c, 0, k, 0);
            b.w(c, 0, q, 0);
            b.w(c, 1, h, 1);
            b.w(q, 2, sn, 0);
            b.w(q, 2, cl, 0);
            b.w(m, 1, h, 0);
            b.w(k, 0, mix, 0);
            b.w(sn, 0, mix, 1);
            b.w(h, 0, mix, 2);
            b.w(mix, 0, out, 0);
            // (the clap goes straight to the output: three voices are a column of the canvas)
            b.w(cl, 0, out, 0);
            b.p.pins = [Some((h, 1)), Some((m, 2)), None, Some((k, 1)), Some((sn, 1)), Some((k, 2)), Some((c, 0)), Some((c, 1))];
            b.p
        }
        13 => {
            let mut b = B::new(false);
            let d = b.add(Kind::DivideDown, &[0.5, 0.3, 0.0]);
            let f = b.add(Kind::Formant, &[0.5, 0.6, 0.15, 0.25]);
            let ea = b.add(Kind::Adsr, &[0.45, 0.5, 0.9, 0.6]);
            let v = b.add(Kind::VcaOta, &[]);
            let e = b.add(Kind::Ensemble, &[0.5, 0.5, 0.5, 0.7]);
            let out = b.add(Kind::Out, &[0.6]);
            b.w(d, 1, f, 0);
            b.w(f, 0, v, 0);
            b.w(ea, 0, v, 1);
            b.w(v, 0, e, 0);
            b.w(e, 0, out, 0);
            b.w(e, 1, out, 1);
            b.p.pins = [Some((f, 0)), Some((f, 2)), Some((ea, 0)), Some((ea, 3)), Some((d, 1)), None, Some((e, 1)), Some((e, 0))];
            b.p
        }
        14 => {
            // the function generator is the envelope: it lights the gate's lamp and opens the folder at once
            let mut b = B::new(false);
            let o = b.add(Kind::TriCore, &[0.5, 0.0, 0.5]);
            let w = b.add(Kind::Wavefold, &[0.35, 0.5, 0.5]);
            let fg = b.add(Kind::FuncGen, &[0.0, 0.55, 0.7, 0.0]);
            let g = b.add(Kind::LpGate, &[0.0, 1.0, 0.1]);
            let sp = b.add(Kind::Spring, &[0.4, 0.5, 0.5, 0.3]);
            let out = b.add(Kind::Out, &[0.7]);
            b.w(o, 0, w, 0);
            b.w(fg, 0, w, 1);
            b.w(w, 0, g, 0);
            b.w(fg, 0, g, 1);
            b.w(g, 0, sp, 0);
            b.w(sp, 1, out, 0);
            b.p.pins = [Some((g, 0)), Some((g, 2)), Some((fg, 0)), Some((fg, 1)), Some((w, 0)), Some((o, 0)), None, Some((sp, 3))];
            b.p
        }
        15 => {
            // the row's voltage is added to the key's: hold a key and the pattern plays from that note. Every step
            // strikes the lamp-and-cell gate; the first step of every round is accented and opens it further
            let mut b = B::new(true);
            let c = b.add(Kind::Clock, &[0.6131, 0.3, 0.4]);
            let q = b.add(Kind::Seq8, &[0.5, 0.5625, 0.6458, 0.7083, 0.75, 1.0]);
            let o = b.add(Kind::DcoRamp, &[0.25, 0.5, 0.5]);
            let a = b.add(Kind::Accent, &[0.7, 0.5, 0.3]);
            let g = b.add(Kind::LpGate, &[0.0, 1.0, 0.25]);
            let out = b.add(Kind::Out, &[0.6]);
            b.w(c, 1, q, 0);
            b.w(0, 0, o, 0);
            b.w(q, 0, o, 0);
            b.w(q, 1, a, 0);
            b.w(q, 2, a, 1);
            b.w(o, 0, g, 0);
            b.w(a, 0, g, 1);
            b.w(q, 1, g, 2);
            b.w(g, 0, out, 0);
            b.p.pins = [Some((g, 0)), Some((g, 2)), None, Some((a, 1)), Some((a, 0)), Some((q, 4)), Some((c, 0)), Some((c, 1))];
            b.p
        }
        16 => {
            // the role controls Detune and Depth are the two hands: the ASSIGN sheet routes the hand sensors to
            // them. Hand A bends the note up to an octave (linear FM from a steady voltage), hand B is the loudness
            let mut b = B::new(true);
            let px = b.add(Kind::Proximity, &[0.5, 0.7, 0.75, 0.6, 0.6]);
            let o = b.add(Kind::TriCore, &[0.5, 0.5, 0.5]);
            let v = b.add(Kind::VcaLin, &[]);
            let t = b.add(Kind::TapeEcho, &[0.6, 0.4, 0.4, 0.33]);
            let out = b.add(Kind::Out, &[0.7]);
            b.w(px, 0, o, 1);
            b.w(o, 1, v, 0);
            b.w(px, 1, v, 1);
            b.w(v, 0, t, 0);
            b.w(t, 0, out, 0);
            b.p.pins = [None, Some((t, 1)), None, None, Some((px, 3)), Some((px, 0)), Some((t, 0)), Some((px, 1))];
            b.p
        }
        17 => {
            // the clock runs while a key is held. The dividers' first two outputs meet in the logic block: its XOR
            // is the tom's pattern, the third divider is the cowbell. The three voices go straight to OUT
            let mut b = B::new(false);
            let c = b.add(Kind::Clock, &[0.6131, 0.0, 0.5]);
            let d = b.add(Kind::ClockDiv, &[0.0, 0.0, 0.0]);
            let lg = b.add(Kind::Logic, &[0.5, 0.0]);
            let k = b.add(Kind::KickVco, &[0.4, 0.5, 0.3, 0.5]);
            let t = b.add(Kind::TomT, &[0.45, 0.5, 0.2]);
            let cb = b.add(Kind::Cowbell2, &[0.5, 0.5, 0.5]);
            let out = b.add(Kind::Out, &[0.5]);
            b.w(c, 0, d, 0);
            b.w(c, 0, k, 0);
            b.w(d, 0, lg, 0);
            b.w(d, 1, lg, 1);
            b.w(lg, 2, t, 0);
            b.w(d, 2, cb, 0);
            b.w(k, 0, out, 0);
            b.w(t, 0, out, 0);
            b.w(cb, 0, out, 0);
            b.p.pins = [None, None, Some((k, 2)), Some((k, 3)), Some((k, 1)), Some((k, 0)), Some((c, 0)), Some((cb, 2))];
            b.p
        }
        18 => {
            // random voltages step down a shift register; the three taps meet in the min-max block, which sets the
            // cutoff the sine is filtered at. A comparator of the random voltage against the chaos register adds a gate
            let mut b = B::new(true);
            let rv = b.add(Kind::RandVolt, &[0.5, 1.0, 0.0]);
            let cr = b.add(Kind::ChaosReg, &[0.62, 0.37, 0.3]);
            let o = b.add(Kind::TriCore, &[0.5, 0.0, 0.5]);
            let ea = b.add(Kind::Adsr, &[0.05, 0.5, 0.9, 0.4]);
            let v = b.add(Kind::VcaOta, &[]);
            let cp = b.add(Kind::Comparator, &[0.5, 0.05, 0.2]);
            let sr = b.add(Kind::ShiftReg, &[0.0, 0.0]);
            let mm = b.add(Kind::MinMax, &[0.5]);
            let f = b.add(Kind::CmosSvf, &[0.5, 0.3, 0.5]);
            let out = b.add(Kind::Out, &[0.6]);
            b.w(rv, 0, cp, 0);
            b.w(cr, 0, cp, 1);
            b.w(rv, 1, sr, 0);
            b.w(rv, 2, sr, 1);
            b.w(sr, 0, mm, 0);
            b.w(sr, 1, mm, 1);
            b.w(cp, 0, mm, 2);
            b.w(o, 1, v, 0);
            b.w(ea, 0, v, 1);
            b.w(v, 0, f, 0);
            b.w(mm, 0, f, 1);
            b.w(f, 0, out, 0);
            b.p.pins = [Some((f, 0)), Some((f, 1)), Some((ea, 0)), Some((ea, 3)), Some((f, 2)), Some((o, 0)), Some((rv, 0)), Some((cr, 2))];
            b.p
        }
        19 => {
            // a saw pushes a thru-zero oscillator through zero; its square is divided by the subharmonic block
            let mut b = B::new(true);
            let m = b.add(Kind::CoreSaw, &[0.5, 0.5, 0.0]);
            let tz = b.add(Kind::ThruZero, &[0.5, 0.45, 0.5]);
            let sh = b.add(Kind::Subharm, &[0.6]);
            let ea = b.add(Kind::Adsr, &[0.05, 0.5, 0.8, 0.45]);
            let v = b.add(Kind::VcaOta, &[]);
            let out = b.add(Kind::Out, &[0.6]);
            b.w(m, 0, tz, 1);
            b.w(tz, 2, sh, 0);
            b.w(sh, 0, v, 0);
            b.w(ea, 0, v, 1);
            b.w(v, 0, out, 0);
            b.p.pins = [Some((sh, 0)), None, Some((ea, 0)), Some((ea, 3)), Some((tz, 2)), Some((m, 1)), None, Some((tz, 1))];
            b.p
        }
        20 => {
            // the divider organ goes through a photocell vibrato and a rotary cabinet. The cabinet's SPEED follows
            // how loud the vibrato's output is: play harder and the horn ramps up in about a second, the drum in four
            let mut b = B::new(false);
            let d = b.add(Kind::DivideDown, &[0.5, 0.0, 0.0]);
            let vb = b.add(Kind::Vibe4, &[0.4, 0.5, 0.0]);
            let ef = b.add(Kind::EnvFollow, &[0.5, 0.3, 0.4, 0.1]);
            let ea = b.add(Kind::Adsr, &[0.02, 0.5, 0.9, 0.3]);
            let v = b.add(Kind::VcaOta, &[]);
            let r = b.add(Kind::Rotary, &[0.0, 0.5, 0.4, 0.3]);
            let out = b.add(Kind::Out, &[0.6]);
            b.w(d, 1, vb, 0);
            b.w(vb, 0, v, 0);
            b.w(ea, 0, v, 1);
            b.w(vb, 0, ef, 0);
            b.w(ef, 0, r, 1);
            b.w(v, 0, r, 0);
            b.w(r, 0, out, 0);
            b.w(r, 1, out, 1);
            b.p.pins = [None, None, Some((ea, 0)), Some((ea, 3)), Some((r, 2)), Some((vb, 1)), Some((vb, 0)), Some((r, 3))];
            b.p
        }
        21 => {
            // the trapezoid loops by itself and sweeps the frequency shift, over and over; the key's envelope is the voice
            let mut b = B::new(true);
            let o = b.add(Kind::CoreSaw, &[0.5, 0.5, 0.003]);
            let tp = b.add(Kind::Trapezoid, &[0.25, 0.2, 0.4, 0.35]);
            let ea = b.add(Kind::Adsr, &[0.05, 0.5, 0.9, 0.45]);
            let fs = b.add(Kind::FreqShift, &[0.55, 0.0, 0.6]);
            let v = b.add(Kind::VcaLin, &[]);
            let oc = b.add(Kind::OptoComp, &[0.5, 0.5, 0.0]);
            let out = b.add(Kind::Out, &[0.6]);
            b.w(o, 0, fs, 0);
            b.w(tp, 0, fs, 1);
            b.w(fs, 0, v, 0);
            b.w(ea, 0, v, 1);
            b.w(v, 0, oc, 0);
            b.w(oc, 0, out, 0);
            b.p.pins = [None, None, Some((ea, 0)), Some((ea, 3)), Some((fs, 0)), Some((o, 1)), Some((tp, 3)), Some((tp, 2))];
            b.p
        }
        22 => {
            // a saw with copies that slide, a tube stage, then the lamp-free swing amplifier under the key's envelope
            let mut b = B::new(true);
            let o = b.add(Kind::CoreSaw, &[0.5, 0.5, 0.003]);
            let an = b.add(Kind::Animator, &[1.0, 0.4, 0.5]);
            let tr = b.add(Kind::Triode, &[0.6, 0.5, 0.5]);
            let ea = b.add(Kind::Adsr, &[0.05, 0.5, 0.8, 0.45]);
            let sv = b.add(Kind::SwingVca, &[0.7, 0.3]);
            let out = b.add(Kind::Out, &[0.5]);
            b.w(o, 0, an, 0);
            b.w(an, 0, tr, 0);
            b.w(tr, 0, sv, 0);
            b.w(ea, 0, sv, 1);
            b.w(sv, 0, out, 0);
            b.p.pins = [None, None, Some((ea, 0)), Some((ea, 3)), Some((tr, 0)), Some((o, 1)), Some((an, 1)), Some((an, 2))];
            b.p
        }
        23 => {
            // the ribbon is the pitch, the pad's pressure the depth of a quadrature vibrato whose rate follows the
            // key; the key's gate opens the swing amplifier
            let mut b = B::new(false);
            let rb = b.add(Kind::Ribbon, &[0.5, 1.0, 0.25, 0.0, 0.3]);
            let pr = b.add(Kind::Pressure, &[0.4, 0.5, 0.5, 0.3]);
            let q = b.add(Kind::Quadrature, &[0.72, 0.0, 0.03]);
            let vl = b.add(Kind::VcaLin, &[]);
            let o = b.add(Kind::TriCore, &[0.5, 0.2, 0.5]);
            let ea = b.add(Kind::Adsr, &[0.05, 0.5, 0.8, 0.4]);
            let sv = b.add(Kind::SwingVca, &[0.7, 0.3]);
            let out = b.add(Kind::Out, &[0.5]);
            b.w(rb, 0, o, 0);
            b.w(0, 0, q, 0);
            b.w(q, 0, vl, 0);
            b.w(pr, 0, vl, 1);
            b.w(vl, 0, o, 1);
            b.w(o, 1, sv, 0);
            b.w(ea, 0, sv, 1);
            b.w(sv, 0, out, 0);
            b.p.pins = [None, None, Some((ea, 0)), Some((ea, 3)), Some((sv, 1)), Some((rb, 0)), Some((q, 0)), Some((pr, 0))];
            b.p
        }
        24 => {
            // noise through an envelope speaks; the vocoder's carrier is the saw, the key's note, under the same envelope
            let mut b = B::new(true);
            let o = b.add(Kind::CoreSaw, &[0.5, 0.5, 0.003]);
            let n = b.add(Kind::NoiseLfsr, &[0.7516, 1.0]);
            let ea = b.add(Kind::Adsr, &[0.05, 0.5, 0.8, 0.4]);
            let v = b.add(Kind::VcaOta, &[]);
            let vc = b.add(Kind::VcaOta, &[]);
            let voc = b.add(Kind::Vocoder10, &[0.4, 0.5, 0.3, 1.0]);
            let re = b.add(Kind::ResEq, &[0.5, 0.6, 0.5, 0.4, 0.5, 0.0]);
            let out = b.add(Kind::Out, &[0.5]);
            b.w(n, 0, v, 0);
            b.w(ea, 0, v, 1);
            b.w(o, 0, vc, 0);
            b.w(ea, 0, vc, 1);
            b.w(v, 0, voc, 0);
            b.w(vc, 0, voc, 1);
            b.w(voc, 0, re, 0);
            b.w(re, 0, out, 0);
            b.p.pins = [Some((re, 1)), Some((re, 3)), Some((ea, 0)), Some((ea, 3)), Some((voc, 1)), Some((o, 1)), Some((voc, 0)), Some((voc, 2))];
            b.p
        }
        25 => {
            // a touch plate dials the grit filter's cutoff under the key's note; the key's envelope is the voice
            let mut b = B::new(false);
            let tp = b.add(Kind::TouchPlate, &[0.8, 0.0, 0.3, 0.6, 0.5]);
            let o = b.add(Kind::TriCore, &[0.5, 0.0, 0.5]);
            let gr = b.add(Kind::Grit12, &[0.6, 0.3, 0.5]);
            let ea = b.add(Kind::Adsr, &[0.05, 0.5, 0.8, 0.4]);
            let v = b.add(Kind::VcaOta, &[]);
            let out = b.add(Kind::Out, &[0.5]);
            b.w(o, 0, gr, 0);
            b.w(tp, 0, gr, 1);
            b.w(gr, 0, v, 0);
            b.w(ea, 0, v, 1);
            b.w(v, 0, out, 0);
            b.p.pins = [Some((gr, 0)), Some((gr, 1)), Some((ea, 0)), Some((ea, 3)), Some((gr, 2)), Some((o, 0)), Some((tp, 2)), Some((tp, 3))];
            b.p
        }
        26 => {
            // the multi-input filter, then the pole-mix filter: two ways to shape one saw
            let mut b = B::new(true);
            let o = b.add(Kind::CoreSaw, &[0.5, 0.5, 0.003]);
            let mi = b.add(Kind::MultiIn, &[0.7, 0.2, 0.0]);
            let pm = b.add(Kind::PoleMix, &[0.6, 0.2, 0.0, 0.5]);
            let ea = b.add(Kind::Adsr, &[0.05, 0.5, 0.8, 0.45]);
            let v = b.add(Kind::VcaOta, &[]);
            let out = b.add(Kind::Out, &[0.6]);
            b.w(o, 0, mi, 0);
            b.w(mi, 0, pm, 0);
            b.w(pm, 0, v, 0);
            b.w(ea, 0, v, 1);
            b.w(v, 0, out, 0);
            b.p.pins = [Some((mi, 0)), Some((mi, 1)), Some((ea, 0)), Some((ea, 3)), Some((pm, 2)), Some((o, 1)), None, Some((pm, 1))];
            b.p
        }
        _ => {
            let mut b = B::new(false);
            let o1 = b.add(Kind::CoreSaw, &[0.5, 0.46, 0.003]);
            let o2 = b.add(Kind::CoreSaw, &[0.5, 0.54, 0.003]);
            let m = b.add(Kind::MixOpamp, &[0.5, 0.5]);
            let f = b.add(Kind::Svf, &[0.62, 0.2, 0.05]);
            let ea = b.add(Kind::Adsr, &[0.5, 0.5, 0.9, 0.55]);
            let v = b.add(Kind::VcaOta, &[]);
            let l = b.add(Kind::LfoTri, &[0.4, 0.5]);
            let out = b.add(Kind::Out, &[0.5]);
            b.w(l, 0, o1, 1);
            b.w(l, 0, o2, 1);
            b.w(o1, 0, m, 0);
            b.w(o2, 0, m, 1);
            b.w(m, 0, f, 0);
            b.w(f, 0, v, 0);
            b.w(ea, 0, v, 1);
            b.w(v, 0, out, 0);
            b.p.pins = [Some((f, 0)), Some((f, 1)), Some((ea, 0)), Some((ea, 3)), None, Some((o2, 1)), Some((l, 0)), Some((l, 1))];
            b.p
        }
    }
}
