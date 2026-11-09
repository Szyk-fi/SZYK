//! Guitar and bass amplifier heads (preamp, tone stack, sagging power amp) and speaker cabinets.
//!
//! The amps are one engine with eight voicings. Every gain stage is an asymmetric soft clipper (a triode's grid
//! conduction on one side, cut-off on the other) with its own coupling high-pass; a three-band tone stack sits where the
//! voicing puts it (after the first stage for the high-gain heads, after the second for the others); a Miller-style
//! low-pass rolls the top; the power section clips against a supply that sags with the playing level, and the presence
//! control is a high shelf in the "feedback" loop after it. The whole chain runs at 4x so the clipping does not alias.
//!
//! The cabinets are 512-tap FIR filters whose impulse responses are *synthesised* here, from a cascade of biquads (the
//! cabinet's low roll-off, its resonance, the cone's breakup dip and "bark" peak, a steep low-pass), a comb for speaker
//! arrays and a few early reflections for the room. Nothing is sampled from a real cabinet or microphone.

use super::defs::*;
use super::dsp::*;
use super::drive::Gate;

/// An asymmetric tube-like stage: soft clipping with different levels per polarity, DC-corrected for its bias.
#[inline]
fn tube(x: f32, vp: f32, vn: f32, bias: f32) -> f32 { knee2(x + bias, vp, vn) - knee2(bias, vp, vn) }

pub struct AmpCfg {
    pub stages: usize,
    /// Total preamp gain (linear) at the gain knob's minimum and maximum.
    pub g_lo: f32,
    pub g_hi: f32,
    pub vp: f32,
    pub vn: f32,
    pub bias: f32,
    /// Coupling high-pass of each stage, in Hz.
    pub hp: [f32; 4],
    /// Miller low-pass, in Hz.
    pub lp: f32,
    /// The tone stack follows this stage (0 = after the first).
    pub ts_after: usize,
    pub lo_f: f32,
    pub mid_f: f32,
    pub hi_f: f32,
    /// Half range of each tone control, in dB.
    pub tone_range: f32,
    pub bright_db: f32,
    /// How far the supply sags at full level (0..1).
    pub sag: f32,
    /// Power-section drive and clip level.
    pub pwr: f32,
    pub pwr_vf: f32,
    pub pres_f: f32,
    pub make_up: f32,
    /// Input noise gate threshold (0 = none).
    pub gate: f32,
}

const fn amp_ctls(g: f32, b: f32, m: f32, t: f32, ms: f32, p: f32, bright: bool) -> [Ctl; 7] {
    [
        knob("GAIN", g, Unit::pct()), knob("BASS", b, Unit::pct()), knob("MID", m, Unit::pct()), knob("TREBLE", t, Unit::pct()),
        knob("MASTER", ms, Unit::pct()), knob("PRESENCE", p, Unit::pct()), dip("BRIGHT", bright),
    ]
}

pub struct Amp {
    cfg: &'static AmpCfg,
    os: Os4,
    hp_in: OnePole,
    hps: [OnePole; 4],
    lp: OnePole,
    ts: [Biquad; 3],
    pres: Biquad,
    bright: Biquad,
    sag_env: OnePole,
    gate: Gate,
    dc: DcBlock,
}
impl Amp {
    pub fn new(sr: f32, cfg: &'static AmpCfg) -> Amp {
        let s4 = sr * 4.0;
        Amp {
            cfg, os: Os4::new(), hp_in: OnePole::lp(30.0, s4), hps: [OnePole::lp(60.0, s4); 4], lp: OnePole::lp(cfg.lp, s4),
            ts: [Biquad::lowshelf(cfg.lo_f, 0.0, s4), Biquad::peak(cfg.mid_f, 0.7, 0.0, s4), Biquad::highshelf(cfg.hi_f, 0.0, s4)],
            pres: Biquad::highshelf(cfg.pres_f, 0.0, s4), bright: Biquad::highshelf(2800.0, 0.0, s4), sag_env: OnePole::lp(6.0, s4), gate: Gate::new(sr), dc: DcBlock::default(),
        }
    }
}
impl Pedal for Amp {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let s4 = c.sr * 4.0;
        let cfg = self.cfg;
        let total = expmap(v[0], cfg.g_lo, cfg.g_hi);
        let per = total.powf(1.0 / cfg.stages as f32);
        let r = cfg.tone_range * 2.0;
        self.ts[0].retune(Biquad::lowshelf(cfg.lo_f, (v[1] - 0.5) * r, s4));
        self.ts[1].retune(Biquad::peak(cfg.mid_f, 0.7, (v[2] - 0.5) * r, s4));
        self.ts[2].retune(Biquad::highshelf(cfg.hi_f, (v[3] - 0.5) * r, s4));
        // Master: the power section is driven harder as it comes up; sag makes the supply give under that load.
        let pg = db(lerp(-20.0, 10.0, v[4])) * cfg.pwr;
        self.pres.retune(Biquad::highshelf(cfg.pres_f, (v[5] - 0.5) * 14.0, s4));
        // The bright cap only matters at low gain: its lift fades as the gain knob comes up.
        self.bright.retune(Biquad::highshelf(2800.0, if v[6] > 0.5 { cfg.bright_db * (1.0 - v[0]) } else { 0.0 }, s4));
        for k in 0..4 { self.hps[k].set(cfg.hp[k], s4); }
        self.lp.set(cfg.lp, s4);
        let gate_thr = cfg.gate;
        let Amp { os, hp_in, hps, lp, ts, pres, bright, sag_env, gate, dc, .. } = self;
        for s in io.iter_mut() {
            let x = if gate_thr > 0.0 { gate.run(*s, gate_thr) } else { *s };
            let y = os.run(x, |u| {
                let mut a = hp_in.highpass(u);
                for i in 0..cfg.stages {
                    a = tube(a * per, cfg.vp, cfg.vn, cfg.bias);
                    a = hps[i].highpass(a);
                    if i == cfg.ts_after.min(cfg.stages - 1) {
                        a = ts[0].run(a); a = ts[1].run(a); a = ts[2].run(a); a = bright.run(a);
                    }
                }
                a = lp.lowpass(a);
                let p = a * pg;
                let e = sag_env.lowpass(p.abs());
                let supply = 1.0 - cfg.sag * 0.5 * (e * 0.7).min(1.0);
                pres.run(knee(p, cfg.pwr_vf * supply))
            });
            *s = dc.run(y) * cfg.make_up;
        }
    }
}

macro_rules! amp_cfg {
    ($name:ident, $make:ident, $ctls:ident, $ctl_vals:expr, $cfg:expr) => {
        static $ctls: [Ctl; 7] = $ctl_vals;
        static $name: AmpCfg = $cfg;
        fn $make(sr: f32) -> Box<dyn Pedal> { Box::new(Amp::new(sr, &$name)) }
    };
}

amp_cfg!(GLASS, make_glass, GLASS_CTLS, amp_ctls(0.35, 0.5, 0.45, 0.55, 0.55, 0.5, true), AmpCfg {
    stages: 2, g_lo: 1.5, g_hi: 9.0, vp: 2.2, vn: 2.0, bias: 0.15, hp: [40.0, 70.0, 0.0, 0.0], lp: 7500.0, ts_after: 1, lo_f: 120.0, mid_f: 500.0, hi_f: 3000.0,
    tone_range: 9.0, bright_db: 7.0, sag: 0.15, pwr: 1.0, pwr_vf: 2.4, pres_f: 4500.0, make_up: 0.55, gate: 0.0 });
amp_cfg!(BRIT, make_brit, BRIT_CTLS, amp_ctls(0.5, 0.5, 0.55, 0.55, 0.5, 0.5, false), AmpCfg {
    stages: 2, g_lo: 3.0, g_hi: 60.0, vp: 1.3, vn: 1.0, bias: 0.2, hp: [60.0, 110.0, 0.0, 0.0], lp: 6500.0, ts_after: 1, lo_f: 110.0, mid_f: 800.0, hi_f: 3200.0,
    tone_range: 9.0, bright_db: 5.0, sag: 0.35, pwr: 1.4, pwr_vf: 1.2, pres_f: 4000.0, make_up: 0.22, gate: 0.0 });
amp_cfg!(ROAR, make_roar, ROAR_CTLS, amp_ctls(0.55, 0.5, 0.6, 0.55, 0.55, 0.5, false), AmpCfg {
    stages: 3, g_lo: 8.0, g_hi: 280.0, vp: 1.1, vn: 0.85, bias: 0.15, hp: [70.0, 140.0, 180.0, 0.0], lp: 6000.0, ts_after: 1, lo_f: 100.0, mid_f: 650.0, hi_f: 3000.0,
    tone_range: 10.0, bright_db: 6.0, sag: 0.4, pwr: 1.6, pwr_vf: 1.1, pres_f: 3800.0, make_up: 0.20, gate: 0.0 });
amp_cfg!(TWEED, make_tweed, TWEED_CTLS, amp_ctls(0.45, 0.45, 0.5, 0.5, 0.6, 0.4, false), AmpCfg {
    stages: 2, g_lo: 2.0, g_hi: 30.0, vp: 0.9, vn: 0.7, bias: 0.25, hp: [50.0, 90.0, 0.0, 0.0], lp: 4800.0, ts_after: 1, lo_f: 100.0, mid_f: 450.0, hi_f: 2600.0,
    tone_range: 8.0, bright_db: 4.0, sag: 0.9, pwr: 1.8, pwr_vf: 0.9, pres_f: 3500.0, make_up: 0.24, gate: 0.0 });
amp_cfg!(FURNACE, make_furnace, FURNACE_CTLS, amp_ctls(0.6, 0.5, 0.45, 0.6, 0.5, 0.55, false), AmpCfg {
    stages: 4, g_lo: 20.0, g_hi: 900.0, vp: 1.0, vn: 0.8, bias: 0.1, hp: [90.0, 160.0, 200.0, 240.0], lp: 5200.0, ts_after: 2, lo_f: 100.0, mid_f: 700.0, hi_f: 3200.0,
    tone_range: 10.0, bright_db: 3.0, sag: 0.25, pwr: 1.4, pwr_vf: 1.0, pres_f: 3600.0, make_up: 0.22, gate: 0.002 });
amp_cfg!(IRONGAIN, make_irongain, IRONGAIN_CTLS, amp_ctls(0.6, 0.55, 0.35, 0.6, 0.5, 0.6, false), AmpCfg {
    stages: 4, g_lo: 40.0, g_hi: 2000.0, vp: 0.9, vn: 0.9, bias: 0.05, hp: [130.0, 220.0, 280.0, 300.0], lp: 6500.0, ts_after: 2, lo_f: 90.0, mid_f: 520.0, hi_f: 3600.0,
    tone_range: 12.0, bright_db: 2.0, sag: 0.1, pwr: 1.3, pwr_vf: 0.95, pres_f: 4200.0, make_up: 0.22, gate: 0.004 });
amp_cfg!(BASSDECK, make_bassdeck, BASSDECK_CTLS, amp_ctls(0.4, 0.55, 0.5, 0.5, 0.55, 0.4, false), AmpCfg {
    stages: 2, g_lo: 1.5, g_hi: 14.0, vp: 1.6, vn: 1.3, bias: 0.12, hp: [22.0, 32.0, 0.0, 0.0], lp: 5500.0, ts_after: 1, lo_f: 70.0, mid_f: 400.0, hi_f: 2200.0,
    tone_range: 11.0, bright_db: 5.0, sag: 0.3, pwr: 1.2, pwr_vf: 1.5, pres_f: 3000.0, make_up: 0.6, gate: 0.0 });
amp_cfg!(WOODDI, make_woodi, WOODDI_CTLS, amp_ctls(0.3, 0.5, 0.5, 0.5, 0.6, 0.5, false), AmpCfg {
    stages: 1, g_lo: 1.0, g_hi: 4.0, vp: 3.0, vn: 2.8, bias: 0.05, hp: [30.0, 0.0, 0.0, 0.0], lp: 15000.0, ts_after: 0, lo_f: 100.0, mid_f: 1000.0, hi_f: 5000.0,
    tone_range: 8.0, bright_db: 4.0, sag: 0.0, pwr: 1.0, pwr_vf: 3.0, pres_f: 8000.0, make_up: 0.7, gate: 0.0 });

// ------------------------------------------------------------------------------------------------ cabinets
const CN: usize = 512;

pub struct CabCfg {
    pub hp: f32,
    pub res_f: f32,
    pub res_db: f32,
    pub res_q: f32,
    pub dip_f: f32,
    pub dip_db: f32,
    pub bark_f: f32,
    pub bark_db: f32,
    pub lp: f32,
    /// Speaker array: a second source this many milliseconds away, at this gain (0 = single driver).
    pub comb_ms: f32,
    pub comb_g: f32,
}

/// Synthesise the impulse response (newest tap last, so a plain forward dot product against the history is a convolution).
fn build_ir(cfg: &CabCfg, sr: f32, mic: f32, room: f32, lowcut: f32, highcut: f32, out: &mut [f32]) {
    let fc = (cfg.lp * lerp(1.0, 0.5, mic)).min(highcut).max(1500.0);
    let mut f = [
        Biquad::highpass(cfg.hp.max(lowcut), 0.7, sr),
        Biquad::peak(cfg.res_f, cfg.res_q, cfg.res_db, sr),
        Biquad::peak(cfg.dip_f, 0.8, cfg.dip_db, sr),
        Biquad::peak(cfg.bark_f, 1.1, cfg.bark_db * (1.0 - 0.45 * mic), sr),
        Biquad::lowshelf(180.0, 5.0 * (1.0 - mic), sr),
        Biquad::lowpass(fc, 0.54, sr),
        Biquad::lowpass(fc, 1.31, sr),
    ];
    let mut ir = [0.0f32; CN];
    for (n, slot) in ir.iter_mut().enumerate() {
        let mut y = if n == 0 { 1.0 } else { 0.0 };
        for b in f.iter_mut() { y = b.run(y); }
        *slot = y;
    }
    if cfg.comb_ms > 0.0 {
        let d = ((cfg.comb_ms * 1e-3 * sr) as usize).max(1);
        for n in (d..CN).rev() { ir[n] += cfg.comb_g * ir[n - d]; }
    }
    if room > 0.0 {
        let dry = ir;
        for (ms, a) in [(2.3f32, 0.5f32), (4.1, -0.4), (6.3, 0.35), (9.1, -0.3)] {
            let d = (ms * 1e-3 * sr) as usize;
            for n in (d..CN).rev() { ir[n] += room * a * 0.6 * dry[n - d]; }
        }
    }
    let e = ir.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.1);
    for (n, o) in out.iter_mut().enumerate() { *o = ir[CN - 1 - n] / e; }
}

pub struct Cab {
    cfg: &'static CabCfg,
    sr: f32,
    ir: Box<[f32]>,
    hist: Box<[f32]>,
    w: usize,
    key: [f32; 4],
}
impl Cab {
    pub fn new(sr: f32, cfg: &'static CabCfg) -> Cab {
        Cab { cfg, sr, ir: vec![0.0; CN].into_boxed_slice(), hist: vec![0.0; CN * 2].into_boxed_slice(), w: 0, key: [f32::NAN; 4] }
    }
}
impl Pedal for Cab {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], _c: &Ctx) {
        let key = [v[0], v[1], v[2], v[3]];
        if key.iter().zip(self.key.iter()).any(|(a, b)| !(a - b).abs().le(&(1e-3 * a.abs().max(1.0)))) {
            build_ir(self.cfg, self.sr, v[0], v[1], v[2], v[3], &mut self.ir);
            self.key = key;
        }
        let gain = db(v[4]);
        let Cab { ir, hist, w, .. } = self;
        for s in io.iter_mut() {
            *w = (*w + 1) % CN;
            hist[*w] = *s;
            hist[*w + CN] = *s;
            let win = &hist[*w + 1..=*w + CN];
            let mut acc = 0.0f32;
            for (a, b) in win.iter().zip(ir.iter()) { acc += a * b; }
            *s = acc * gain;
        }
    }
}

const fn cab_ctls(room: f32, hp: f32, lp: f32) -> [Ctl; 5] {
    [
        knob("MIC", 0.35, Unit::pct()), knob("ROOM", room, Unit::pct()),
        knob("LOW CUT", hp, Unit::log(40.0, 400.0, " Hz")), knob("HIGH CUT", lp, Unit::log(2500.0, 12000.0, " Hz")),
        hknob("LEVEL", 0.29, Unit::db(-12.0, 12.0)),
    ]
}
macro_rules! cab_cfg {
    ($name:ident, $make:ident, $ctls:ident, $ctl_vals:expr, $cfg:expr) => {
        static $ctls: [Ctl; 5] = $ctl_vals;
        static $name: CabCfg = $cfg;
        fn $make(sr: f32) -> Box<dyn Pedal> { Box::new(Cab::new(sr, &$name)) }
    };
}
// Knob positions: LOW CUT 0 = 40 Hz, HIGH CUT 1 = 12 kHz.
cab_cfg!(HOLLOW, make_hollow, HOLLOW_CTLS, cab_ctls(0.15, 0.0, 1.0), CabCfg {
    hp: 95.0, res_f: 115.0, res_db: 3.0, res_q: 1.4, dip_f: 700.0, dip_db: -2.0, bark_f: 3200.0, bark_db: 5.0, lp: 5200.0, comb_ms: 0.0, comb_g: 0.0 });
cab_cfg!(TWIN, make_twin, TWIN_CTLS, cab_ctls(0.15, 0.0, 1.0), CabCfg {
    hp: 80.0, res_f: 100.0, res_db: 4.0, res_q: 1.4, dip_f: 600.0, dip_db: -1.5, bark_f: 2800.0, bark_db: 4.0, lp: 5600.0, comb_ms: 0.18, comb_g: 0.3 });
cab_cfg!(WALL4, make_wall4, WALL4_CTLS, cab_ctls(0.12, 0.0, 1.0), CabCfg {
    hp: 70.0, res_f: 85.0, res_db: 6.0, res_q: 1.6, dip_f: 400.0, dip_db: -2.0, bark_f: 2500.0, bark_db: 6.0, lp: 5000.0, comb_ms: 0.25, comb_g: 0.35 });
cab_cfg!(LOWRISE, make_lowrise, LOWRISE_CTLS, cab_ctls(0.1, 0.0, 0.8), CabCfg {
    hp: 38.0, res_f: 55.0, res_db: 4.0, res_q: 1.2, dip_f: 300.0, dip_db: -2.0, bark_f: 1200.0, bark_db: 4.0, lp: 6000.0, comb_ms: 0.3, comb_g: 0.35 });
cab_cfg!(TINYTEN, make_tinyten, TINYTEN_CTLS, cab_ctls(0.1, 0.05, 0.9), CabCfg {
    hp: 120.0, res_f: 140.0, res_db: 3.0, res_q: 1.5, dip_f: 1500.0, dip_db: -2.0, bark_f: 2200.0, bark_db: 5.0, lp: 4500.0, comb_ms: 0.0, comb_g: 0.0 });
cab_cfg!(ROOMMIC, make_roommic, ROOMMIC_CTLS, cab_ctls(0.65, 0.0, 1.0), CabCfg {
    hp: 78.0, res_f: 105.0, res_db: 4.0, res_q: 1.3, dip_f: 650.0, dip_db: -1.5, bark_f: 3000.0, bark_db: 4.0, lp: 6500.0, comb_ms: 0.2, comb_g: 0.3 });

// ------------------------------------------------------------------------------------------------ catalogue
pub static DEFS: [PedalDef; 14] = [
    pdef("glass_amp", "Glass Clean", Cat::Amp, &GLASS_CTLS, look(0x1E3A5F, 0xD8C58A, 0x0E1218, 0xFFF3C8, 0xF4F0E6, 0x7FD0FF, Case::Rack), make_glass,
        "Clean combo head: a lot of headroom, a scooped tone stack and a bright cap that fades as the gain comes up."),
    pdef("brit_amp", "Brit Crunch", Cat::Amp, &BRIT_CTLS, look(0x2B2B2E, 0xC9A24A, 0x0A0A0A, 0xFFE9B0, 0xF2EBDD, 0xFF3A2A, Case::Rack), make_brit,
        "Mid-forward British crunch head: two gain stages, a lively power section that sags and chimes when pushed."),
    pdef("roar_amp", "Roar Stack", Cat::Amp, &ROAR_CTLS, look(0x141414, 0xD9B44A, 0x0B0B0B, 0xFFE9A8, 0xF4EEDC, 0xFF3B1E, Case::Rack), make_roar,
        "Three-stage hard rock head with a tight low end and a power amp that compresses as you lean on it."),
    pdef("tweed_amp", "Tweed Sag", Cat::Amp, &TWEED_CTLS, look(0xB98A3C, 0x4A2E12, 0x2A1A0A, 0xFFEFC8, 0x1C1208, 0xFF5A2A, Case::Rack), make_tweed,
        "Small vintage head with little headroom: the supply sags hard, so loud notes bloom and then squash."),
    pdef("furnace_amp", "Lead Furnace", Cat::Amp, &FURNACE_CTLS, look(0x3A0F0F, 0xE0B040, 0x0B0B0B, 0xFFE0A0, 0xF6EBDD, 0xFF2A10, Case::Rack), make_furnace,
        "Four-stage lead head with a noise gate: dense sustain, singing mids and a rolled top."),
    pdef("iron_amp", "Iron Gain", Cat::Amp, &IRONGAIN_CTLS, look(0x0E0E10, 0xC8CCD2, 0x050506, 0xF0F0F0, 0xF2F2F4, 0xFF2030, Case::Rack), make_irongain,
        "Modern ultra-high-gain head: a tight low cut before every stage, scooped mids and a gate."),
    pdef("bass_deck", "Bass Deck", Cat::Amp, &BASSDECK_CTLS, look(0x1E4A3A, 0xD8D8D0, 0x0C1410, 0xF2F2E6, 0xF2F6F0, 0x9DFF8A, Case::Rack), make_bassdeck,
        "Bass head with a deep shelf, a low mid control and a power stage that firms up the low end instead of smearing it."),
    pdef("wood_di", "Wood DI", Cat::Amp, &WOODDI_CTLS, look(0xC7A26B, 0x5A3A1A, 0x2B1B0C, 0xFFF0D0, 0x1B1209, 0xFFB000, Case::Rack), make_woodi,
        "Acoustic and direct-box preamp: clean and open with three tone controls and a touch of tube warmth."),
    pdef("cab_112", "Hollow 1x12", Cat::Amp, &HOLLOW_CTLS, look(0x6B4A2A, 0xE8D8B8, 0x1B120A, 0xFFEBC8, 0xFAF0DC, 0xFFC04A, Case::Slab), make_hollow,
        "Open-back single twelve: airy and a little boxy, with a synthesised impulse response and an adjustable mic."),
    pdef("cab_212", "Twin Twelve", Cat::Amp, &TWIN_CTLS, look(0x253449, 0xC9CED8, 0x0B0E14, 0xE8EEF8, 0xF0F3F8, 0x6AB6FF, Case::Slab), make_twin,
        "Two twelves a little apart: a firm low mid and a slight comb where the two speakers meet."),
    pdef("cab_412", "Wall Four", Cat::Amp, &WALL4_CTLS, look(0x101010, 0x9C9C9C, 0x050505, 0xEDEDED, 0xF2F2F2, 0xFF4040, Case::Slab), make_wall4,
        "Closed-back four by twelve: heavy low end, a tall presence bump and a steep top roll-off."),
    pdef("cab_bass", "Low Rise", Cat::Amp, &LOWRISE_CTLS, look(0x3A2E55, 0xCFC4E8, 0x100C1C, 0xEFE8FF, 0xF4F0FF, 0xB48CFF, Case::Slab), make_lowrise,
        "Tall bass cabinet: extended lows, a mid honk to push through a mix and a gentler top."),
    pdef("cab_tiny", "Tiny Ten", Cat::Amp, &TINYTEN_CTLS, look(0x7A3B2A, 0xE8C8B0, 0x1E0E08, 0xFFE2CC, 0xFFF1E6, 0xFFD060, Case::Slab), make_tinyten,
        "Small vintage ten: thin lows, a honky mid and a short top, good for lo-fi and parlour tones."),
    pdef("cab_room", "Room Mic", Cat::Amp, &ROOMMIC_CTLS, look(0x1F3F3A, 0xBCE0D6, 0x0A1412, 0xE0FFF4, 0xF0FFFA, 0x5CFFC8, Case::Slab), make_roommic,
        "Twelves in a room: the same speaker sound with early reflections you can push for depth and air."),
];
