//! Equaliser pedals: a seven-band graphic, a sweepable parametric, a mid push with a soft clipper, and a tilt balance.
//! All are biquad cascades retuned once per 32-sample block, so a knob turn never clicks and nothing allocates.

use super::defs::*;
use super::dsp::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind { Graphic, Sweep, MidPush, Tilt }

const BANDS: [f32; 7] = [100.0, 200.0, 400.0, 800.0, 1600.0, 3200.0, 6400.0];

pub struct Eq {
    kind: Kind,
    b: [Biquad; 7],
    dc: DcBlock,
}
impl Eq {
    fn new(sr: f32, kind: Kind) -> Eq {
        Eq { kind, b: std::array::from_fn(|i| Biquad::peak(BANDS[i], 1.4, 0.0, sr)), dc: DcBlock::default() }
    }
}
impl Pedal for Eq {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let sr = c.sr;
        let Eq { kind, b, dc } = self;
        match *kind {
            Kind::Graphic => {
                // 100 .. 6400 Hz in octaves, LEVEL
                for i in 0..7 { b[i].retune(Biquad::peak(BANDS[i], 1.4, v[i], sr)); }
                let lg = db(v[7]);
                for s in io.iter_mut() {
                    let mut y = *s;
                    for f in b.iter_mut() { y = f.run(y); }
                    *s = y * lg;
                }
            }
            Kind::Sweep => {
                // LOW, MID, MID FREQ, MID Q, HIGH, LEVEL
                b[0].retune(Biquad::lowshelf(100.0, v[0], sr));
                b[1].retune(Biquad::peak(v[2], v[3], v[1], sr));
                b[2].retune(Biquad::highshelf(6000.0, v[4], sr));
                let lg = db(v[5]);
                for s in io.iter_mut() {
                    let y = b[0].run(*s);
                    let y = b[1].run(y);
                    *s = b[2].run(y) * lg;
                }
            }
            Kind::MidPush => {
                // BOOST, FREQ, WIDTH, LEVEL, CLIP
                b[0].retune(Biquad::peak(v[1], v[2], v[0], sr));
                let lg = db(v[3]);
                let clip = v[4] > 0.5;
                for s in io.iter_mut() {
                    let mut y = b[0].run(*s);
                    if clip { y = knee(y * 1.6, 1.0) * 0.8; }
                    *s = dc.run(y) * lg;
                }
            }
            Kind::Tilt => {
                // TILT, PIVOT, LEVEL, SLOPE
                let q = if v[3] > 0.5 { 1.2 } else { 0.7 };
                let _ = q;
                b[0].retune(Biquad::lowshelf(v[1], -v[0] * 0.5, sr));
                b[1].retune(Biquad::highshelf(v[1], v[0] * 0.5, sr));
                b[2].retune(Biquad::lowshelf(v[1], if v[3] > 0.5 { -v[0] * 0.5 } else { 0.0 }, sr));
                b[3].retune(Biquad::highshelf(v[1], if v[3] > 0.5 { v[0] * 0.5 } else { 0.0 }, sr));
                let lg = db(v[2]);
                for s in io.iter_mut() {
                    let y = b[0].run(*s);
                    let y = b[1].run(y);
                    let y = b[2].run(y);
                    *s = b[3].run(y) * lg;
                }
            }
        }
    }
}
macro_rules! eqm {
    ($make:ident, $kind:expr) => { fn $make(sr: f32) -> Box<dyn Pedal> { Box::new(Eq::new(sr, $kind)) } };
}
eqm!(make_graphic, Kind::Graphic);
eqm!(make_sweep, Kind::Sweep);
eqm!(make_midpush, Kind::MidPush);
eqm!(make_tilt, Kind::Tilt);

static GRAPHIC_CTLS: [Ctl; 8] = [
    knob("100", 0.62, Unit::db(-15.0, 15.0)), knob("200", 0.55, Unit::db(-15.0, 15.0)), knob("400", 0.45, Unit::db(-15.0, 15.0)), knob("800", 0.4, Unit::db(-15.0, 15.0)),
    knob("1.6K", 0.5, Unit::db(-15.0, 15.0)), knob("3.2K", 0.6, Unit::db(-15.0, 15.0)), knob("6.4K", 0.66, Unit::db(-15.0, 15.0)), knob("LEVEL", 0.5, Unit::db(-12.0, 12.0)),
];
static SWEEP_CTLS: [Ctl; 6] = [
    knob("LOW", 0.6, Unit::db(-15.0, 15.0)), knob("MID", 0.65, Unit::db(-15.0, 15.0)), knob("MID FREQ", 0.5, Unit::log(200.0, 5000.0, " Hz")),
    knob("MID Q", 0.4, Unit::lin(0.3, 4.0, "", 1)), knob("HIGH", 0.6, Unit::db(-15.0, 15.0)), knob("LEVEL", 0.5, Unit::db(-12.0, 12.0)),
];
static MIDPUSH_CTLS: [Ctl; 5] = [
    knob("BOOST", 0.45, Unit::db(0.0, 20.0)), knob("FREQ", 0.45, Unit::log(300.0, 3000.0, " Hz")), knob("WIDTH", 0.4, Unit::lin(0.4, 3.0, "", 1)), knob("LEVEL", 0.4, Unit::db(-12.0, 12.0)),
    sw("CLIP", &["OFF", "SOFT"], 0),
];
static TILT_CTLS: [Ctl; 4] = [
    knob("TILT", 0.7, Unit::db(-12.0, 12.0)), knob("PIVOT", 0.5, Unit::log(300.0, 3000.0, " Hz")), knob("LEVEL", 0.5, Unit::db(-12.0, 12.0)), sw("SLOPE", &["GENTLE", "STEEP"], 0),
];

pub static DEFS: [PedalDef; 4] = [
    pdef("seven_band", "Seven Band", Cat::Filter, &GRAPHIC_CTLS, look(0x2B2F38, 0xE9EDF5, 0x0D0F13, 0xF6F8FC, 0xF6F8FC, 0x6AE0FF, Case::Wide), make_graphic,
        "Graphic equaliser: seven bands an octave apart from one hundred hertz up, plus a level."),
    pdef("sweep_eq", "Sweep EQ", Cat::Filter, &SWEEP_CTLS, look(0x3A2F52, 0xE6DEF6, 0x140F1E, 0xF4F0FC, 0xF4F0FC, 0xFFC25A, Case::Compact), make_sweep,
        "Parametric equaliser: a low shelf, a high shelf and one mid band with its own frequency and width."),
    pdef("mid_push", "Mid Push", Cat::Filter, &MIDPUSH_CTLS, look(0xDC7C28, 0x2A1200, 0x1A0C02, 0xFFEBD4, 0x1A0C02, 0xFFFFFF, Case::Slab), make_midpush,
        "Mid boost: up to twenty decibels in a band you choose, with an optional soft clip to thicken the push."),
    pdef("tilt_balance", "Tilt Balance", Cat::Filter, &TILT_CTLS, look(0x1F4F4A, 0xD8F0EC, 0x0A1B19, 0xEEFBF8, 0xEEFBF8, 0xFFB45A, Case::Round), make_tilt,
        "Tilt equaliser: one dial swings the whole spectrum around a pivot, darker one way and brighter the other."),
];
