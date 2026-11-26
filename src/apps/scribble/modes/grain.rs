//! GRAIN: the platter's angle is a place in a sound, and a cloud of grains plays what is there.
//!
//! One turn of the platter is the whole sound. Held still, the cloud stays where it is (a frozen moment that goes on
//! sounding); turned slowly it smears through the sound; the speed of the platter is not the pitch here, as it is in
//! SCRATCH. Grains are short pieces read at the sound's own pitch (or `Grain pitch` semitones from it), each under
//! a Hann window, started `Grain density` times a second, `Grain size` long, at places scattered round the centre by
//! `Grain spread`.
//!
//! It sounds while a hand is on the platter, while a spot's pad is held, or with HOLD on. The eight pads are spots:
//! a pad with no spot remembers the place the platter is at; a pad with one plays there while it is held. L1 + pad,
//! or holding the pad, moves it to where the platter is.

use super::super::engine::{glide, glide_k, Io};
use super::super::shared::Shared;
use super::super::sounds::{self, Rng};
use super::*;
use std::f64::consts::TAU;
use std::sync::atomic::Ordering::Relaxed;

pub const GRAINS: usize = 24;
pub const MOTORS: [&str; 3] = ["OFF", "DRIFT", "TURN"];
/// DRIFT is the slowest the motor goes; TURN is one turn in seven and a half seconds.
const DRIFT_RPM: f32 = 1.0;
const TURN_RPM: f32 = 8.0;
const MOVE_FRAMES: u32 = 18;

#[derive(Clone, Copy, Default)]
struct Grain {
    pos: f64,
    step: f64,
    age: f32,
    len: f32,
    gain: [f32; 2],
    on: bool,
}

pub struct GrainEng {
    g: [Grain; GRAINS],
    wait: f32,
    gate: f32,
    rng: Rng,
    flip: bool,
}

impl GrainEng {
    pub fn new() -> GrainEng {
        GrainEng { g: [Grain::default(); GRAINS], wait: 0.0, gate: 0.0, rng: Rng(0x6A41_1E5D), flip: false }
    }
    pub fn panic(&mut self) {
        for g in self.g.iter_mut() {
            g.on = false;
        }
        self.gate = 0.0;
    }

    pub fn run(&mut self, sh: &Shared, io: &Io, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let s = io.sound;
        let len = s.len() as f64;
        if io.fresh {
            self.panic();
            self.wait = 0.0;
        }
        let spot = sh.grain_spot.load(Relaxed);
        let open = sh.armed.load(Relaxed) && (sh.touched.load(Relaxed) || spot >= 0 || sh.grain_hold.load(Relaxed));
        let size = sh.get(G_SIZE).clamp(10, 500) as f32 * 0.001 * io.sr;
        let dens = sh.get(G_DENS).clamp(1, 60) as f32;
        let spread = sh.get(G_SPREAD) as f64 / 100.0 * 0.25 * len;
        let pitch = 2f64.powf(sh.get(G_PITCH) as f64 / 12.0) * (sounds::RATE / io.sr) as f64;
        let (rev, oct, wide) = (sh.grain_rev.load(Relaxed), sh.grain_oct.load(Relaxed), sh.grain_wide.load(Relaxed));
        // as many grains overlap as density x size: the level is kept about even whatever they are set to
        let level = 0.7 / (dens * size / io.sr).max(1.0).sqrt();
        let k_gate = glide_k(0.03, io.sr);
        let mut centre = 0.0;
        for i in 0..n {
            centre = if spot >= 0 { sh.spots[spot as usize % 8].get().max(0.0) as f64 * len } else { (io.ang[i] / TAU).rem_euclid(1.0) * len };
            let gate = glide(&mut self.gate, if open { 1.0 } else { 0.0 }, k_gate);
            self.wait -= 1.0;
            if open && self.wait <= 0.0 {
                // the next one a little early or late, so the cloud has no pitch of its own
                self.wait += io.sr / dens * (1.0 + 0.3 * self.rng.next());
                if let Some(g) = self.g.iter_mut().find(|g| !g.on) {
                    self.flip = !self.flip;
                    let up = oct && self.flip;
                    let pan = if wide { 0.5 + 0.45 * self.rng.next() } else { 0.5 };
                    *g = Grain {
                        pos: centre + spread * self.rng.next() as f64,
                        step: pitch * if up { 2.0 } else { 1.0 } * if rev { -1.0 } else { 1.0 },
                        age: 0.0,
                        len: size,
                        gain: [(1.0 - pan).sqrt() * std::f32::consts::SQRT_2, pan.sqrt() * std::f32::consts::SQRT_2],
                        on: true,
                    };
                }
            }
            let (mut yl, mut yr) = (0.0, 0.0);
            for g in self.g.iter_mut() {
                if !g.on {
                    continue;
                }
                let w = 0.5 - 0.5 * (std::f32::consts::TAU * g.age / g.len).cos();
                let y = s.read(g.pos, g.step as f32) * w;
                yl += y * g.gain[0];
                yr += y * g.gain[1];
                g.pos += g.step;
                g.age += 1.0;
                if g.age >= g.len {
                    g.on = false;
                }
            }
            if gate < 1e-5 && !open {
                self.gate = 0.0;
            }
            l[i] = (yl * level * self.gate).clamp(-1.0, 1.0);
            r[i] = (yr * level * self.gate).clamp(-1.0, 1.0);
        }
        sh.out.pos.set((centre / len) as f32);
        for (k, g) in self.g.iter().enumerate() {
            sh.grain_at[k].set(if g.on { (g.pos / len).rem_euclid(1.0) as f32 } else { -1.0 });
        }
    }
}

pub struct GrainMode {
    held: [u32; 8],
}

impl GrainMode {
    pub fn new() -> GrainMode {
        GrainMode { held: [0; 8] }
    }
    fn place(angle: f64) -> f32 {
        (angle / TAU).rem_euclid(1.0) as f32
    }
}

impl Mode for GrainMode {
    fn panel(&self, cx: &Cx, p: &Reading) -> Panel {
        let s = cx.sound;
        let mut tiles: [Tile; 8] = Default::default();
        for k in 0..8 {
            let set = cx.sh.spots[k].get() >= 0.0;
            tiles[k] = Tile { text: format!("SPOT {}", k + 1), on: cx.sh.grain_spot.load(Relaxed) == k as i32, dot: set.then_some(CUE_RGB[k % 4]) };
        }
        let motor = cx.sh.get(G_MOTOR).clamp(0, 2) as usize;
        Panel {
            sub: format!("{:.1} S  \u{b7}  {} MS GRAINS  \u{b7}  {} A SECOND", s.seconds(), cx.sh.get(G_SIZE), cx.sh.get(G_DENS)),
            tiles,
            seg_cap: "MOTOR",
            seg: MOTORS.to_vec(),
            seg_on: Some(motor),
            words: ["HOLD", "REV", "OCT", "WIDE"],
            words_on: [cx.sh.grain_hold.load(Relaxed), cx.sh.grain_rev.load(Relaxed), cx.sh.grain_oct.load(Relaxed), cx.sh.grain_wide.load(Relaxed)],
            foot_cap: "SOUND",
            foot: s.name.clone(),
            hint: "PAD = KEEP OR PLAY A SPOT".into(),
            left: if motor > 0 && !cx.running { "START THE MOTOR WITH THE RING".into() } else if p.velocity.abs() < 0.02 { "STILL: A FROZEN MOMENT".into() } else { "TURNING: IT SMEARS".into() },
            right: format!("{:.2} S", cx.sh.out.pos.get() * s.seconds()),
        }
    }

    fn pad(&mut self, cx: &mut Cx, k: usize, down: bool) {
        if !down {
            self.held[k] = 0;
            if cx.sh.grain_spot.load(Relaxed) == k as i32 {
                cx.sh.grain_spot.store(-1, Relaxed);
            }
            return;
        }
        self.held[k] = 1;
        if cx.shift || cx.sh.spots[k].get() < 0.0 {
            cx.sh.spots[k].set(Self::place(cx.angle));
            cx.say(format!("SPOT {} REMEMBERED", k + 1));
        }
        cx.sh.grain_spot.store(k as i32, Relaxed);
    }

    fn seg(&mut self, cx: &mut Cx, k: usize) {
        cx.sh.t.set(G_MOTOR, k as i32);
    }

    fn word(&mut self, cx: &mut Cx, k: usize) {
        let w = [&cx.sh.grain_hold, &cx.sh.grain_rev, &cx.sh.grain_oct, &cx.sh.grain_wide][k.min(3)];
        w.fetch_xor(true, Relaxed);
    }

    fn foot(&mut self, cx: &mut Cx, d: i32) {
        cx.sound_step = d;
    }

    fn frame(&mut self, cx: &mut Cx, p: &Reading, _hands: [f32; 2]) -> Motor {
        for k in 0..8 {
            if self.held[k] > 0 {
                self.held[k] += 1;
                if self.held[k] == MOVE_FRAMES {
                    cx.sh.spots[k].set(Self::place(p.angle));
                    cx.say(format!("SPOT {} MOVED HERE", k + 1));
                }
            }
        }
        let torque = torque_of(cx.sh.get(P_TORQUE));
        match cx.sh.get(G_MOTOR) {
            1 if cx.running => Motor::spin(DRIFT_RPM, torque),
            2 if cx.running => Motor::spin(TURN_RPM, torque),
            _ => Motor { torque, drag: 0.05, ..Motor::OFF },
        }
    }

    fn art(&self, c: &mut Canvas, cx: &Cx, p: &Reading) {
        let s = cx.sound;
        let tau = std::f32::consts::TAU;
        let here = cx.sh.out.pos.get();
        kit::halo(c, CX, CY, &[(176.0, 0.03), (160.0, 0.035)], 150.0, accent());
        // the sound stays put round the ring, its start at the top; the platter's place moves round it
        let n = sounds::PEAKS;
        for i in 0..n {
            let a = (i as f32 + 0.5) / n as f32 * tau;
            let (x0, y0) = polar(108.0, a);
            let (x1, y1) = polar(108.0 + 6.0 + s.peaks[i].max(0.1) * 34.0, a);
            c.line(x0, y0, x1, y1, 2.0, kit::OFF);
        }
        c.ring(CX, CY, 92.0, 1.0, kit::LINE2);
        // every grain that is sounding, where it is reading
        for k in 0..GRAINS {
            let at = cx.sh.grain_at[k].get();
            if at >= 0.0 {
                let (x, y) = polar(100.0, at * tau);
                c.circle(x, y, 3.0, accent());
            }
        }
        for k in 0..8 {
            let spot = cx.sh.spots[k].get();
            if spot >= 0.0 {
                let (x, y) = polar(162.0, spot * tau);
                c.circle(x, y, 9.0, CUE_RGB[k % 4]);
                kit::text(c, &format!("{}", k + 1), x as i32, y as i32 + 5, Face::S14, 0x000000, 0, 0.0);
            }
        }
        let (x0, y0) = polar(88.0, here * tau);
        let (x1, y1) = polar(150.0, here * tau);
        c.line(x0, y0, x1, y1, 2.5, kit::INK);
        let _ = p;
    }

    fn disc(&self, cx: &Cx, p: &Reading) -> (String, bool, String, u32) {
        let sounding = cx.sh.touched.load(Relaxed) || cx.sh.grain_spot.load(Relaxed) >= 0 || cx.sh.grain_hold.load(Relaxed);
        let big = if !sounding {
            "TOUCH"
        } else if p.velocity.abs() < 0.02 {
            "FROZEN"
        } else {
            "SMEAR"
        };
        let small = if cx.sh.touched.load(Relaxed) { ("HAND ON".to_string(), accent()) } else { (cx.sound.name.clone(), kit::DIM) };
        (big.into(), false, small.0, small.1)
    }

    fn leave(&mut self, cx: &mut Cx) {
        self.held = [0; 8];
        cx.sh.grain_spot.store(-1, Relaxed);
    }

    fn extras(&self, sh: &Shared) -> Vec<Param> {
        let spots: Vec<String> = (0..8).map(|k| format!("{:.5}", sh.spots[k].get())).collect();
        let w = [&sh.grain_hold, &sh.grain_rev, &sh.grain_oct, &sh.grain_wide].map(|b| (b.load(Relaxed) as u8).to_string());
        vec![Param { label: "Grain spots".into(), value: spots.join(" "), norm: None }, Param { label: "Grain words".into(), value: w.join(" "), norm: None }]
    }

    fn restore(&mut self, sh: &Shared, saved: &[Param]) {
        let find = |what: &str| saved.iter().find(|s| s.norm.is_none() && s.label == what).map(|s| s.value.clone());
        if let Some(t) = find("Grain spots") {
            for (k, v) in t.split_whitespace().take(8).enumerate() {
                if let Ok(f) = v.parse::<f32>() {
                    sh.spots[k].set(if f.is_finite() && f >= 0.0 { f.min(1.0) } else { -1.0 });
                }
            }
        }
        if let Some(t) = find("Grain words") {
            let b: Vec<bool> = t.split_whitespace().map(|v| v == "1").collect();
            if b.len() == 4 {
                for (w, on) in [&sh.grain_hold, &sh.grain_rev, &sh.grain_oct, &sh.grain_wide].iter().zip(b) {
                    w.store(on, Relaxed);
                }
            }
        }
        sh.grain_spot.store(-1, Relaxed);
    }
}
