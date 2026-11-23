//! The link between the screen thread, the audio thread and the worker that renders phrases: atomics only, and a tape
//! of 16-bit samples held as atomics too, so nothing here is ever waited for on the audio thread and nothing needs
//! `unsafe`.
//!
//! The protocol for a phrase: whoever wants a new one (the screen, or the audio thread at the end of a re-roll pass)
//! raises `req`. The worker renders it into the bank the audio thread is NOT playing, publishes its length and notes,
//! then sets `done = req`. The audio thread, only while the voice is in the silence of its loop (or has no phrase yet),
//! switches to the new bank and sets `consumed = done`. The worker will not start the next render until the last one
//! was taken, so the bank being played is never written. A render that is late is simply played next time round.

use super::model::*;
use super::record::RecShared;
use crate::apps::voice_kit::Table;
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU16, AtomicU32, AtomicU64, AtomicU8, Ordering::*};
use std::sync::{Arc, Mutex};

/// The tapes: one mono 16-bit bank pair per voice.
pub struct Tape {
    data: Box<[AtomicU16]>,
}

impl Tape {
    pub fn new() -> Tape {
        Tape { data: (0..NV * 2 * MAX_PHRASE).map(|_| AtomicU16::new(0)).collect() }
    }
    #[inline]
    pub fn at(&self, v: usize, bank: usize, i: usize) -> f32 {
        self.data[(v * 2 + bank) * MAX_PHRASE + i.min(MAX_PHRASE - 1)].load(Relaxed) as i16 as f32 * (1.0 / 32768.0)
    }
    #[inline]
    pub fn put(&self, v: usize, bank: usize, i: usize, x: f32) {
        self.data[(v * 2 + bank) * MAX_PHRASE + i.min(MAX_PHRASE - 1)].store((x * 32767.0).clamp(-32767.0, 32767.0) as i16 as u16, Relaxed);
    }
    pub fn bytes() -> usize {
        NV * 2 * MAX_PHRASE * 2
    }
}

/// What the audio thread and the screen know about one voice's phrase handover.
pub struct Link {
    pub req: AtomicU32,
    pub done: AtomicU32,
    pub consumed: AtomicU32,
    pub busy: AtomicBool,
    pub ready_bank: AtomicU8,
    /// The bank being played (255: none yet).
    pub serving: AtomicU8,
    pub len: [AtomicU32; 2],
    pub pcs: [AtomicU16; 2],
    pub nn: [AtomicU32; 2],
    /// Packed notes of each bank: midi << 16 | start (tenths of a second) << 8 | duration (tenths).
    pub notes: [[AtomicU32; super::render::MAX_NOTES]; 2],
    /// The re-roll pass (the phrase seed's counter).
    pub pass: AtomicU32,
    /// The pitch classes of the newest rendered phrase (what the other voices lean towards).
    pub pcs_now: AtomicU16,
    pub renders: AtomicU32,
    pub render_us: AtomicU32,
    pub late: AtomicU32,
}

impl Link {
    fn new() -> Link {
        Link {
            req: AtomicU32::new(0),
            done: AtomicU32::new(0),
            consumed: AtomicU32::new(0),
            busy: AtomicBool::new(false),
            ready_bank: AtomicU8::new(0),
            serving: AtomicU8::new(255),
            len: [AtomicU32::new(0), AtomicU32::new(0)],
            pcs: [AtomicU16::new(0), AtomicU16::new(0)],
            nn: [AtomicU32::new(0), AtomicU32::new(0)],
            notes: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU32::new(0))),
            pass: AtomicU32::new(0),
            pcs_now: AtomicU16::new(0),
            renders: AtomicU32::new(0),
            render_us: AtomicU32::new(0),
            late: AtomicU32::new(0),
        }
    }
}

/// The scene the audio thread follows: lanes and events as atomics behind a sequence counter.
pub struct SceneLink {
    pub seq: AtomicU32,
    pub lane_n: [AtomicU32; LANES],
    pub lane: [[AtomicU32; NODES * 2]; LANES],
    pub ev_n: AtomicU32,
    pub ev: [AtomicU32; EVENTS * 2],
}

impl SceneLink {
    fn new() -> SceneLink {
        SceneLink {
            seq: AtomicU32::new(0),
            lane_n: std::array::from_fn(|_| AtomicU32::new(0)),
            lane: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU32::new(0))),
            ev_n: AtomicU32::new(0),
            ev: std::array::from_fn(|_| AtomicU32::new(0)),
        }
    }
    /// Puts a scene where the audio thread reads it (screen thread only).
    pub fn put(&self, s: &Scene) {
        self.seq.fetch_add(1, Release);
        for l in 0..LANES {
            let n = s.lanes[l].len().min(NODES);
            self.lane_n[l].store(n as u32, Relaxed);
            for k in 0..n {
                self.lane[l][k * 2].store(s.lanes[l][k].0.to_bits(), Relaxed);
                self.lane[l][k * 2 + 1].store(s.lanes[l][k].1.to_bits(), Relaxed);
            }
        }
        let ne = s.events.len().min(EVENTS);
        self.ev_n.store(ne as u32, Relaxed);
        for k in 0..ne {
            self.ev[k * 2].store(s.events[k].0.to_bits(), Relaxed);
            self.ev[k * 2 + 1].store(s.events[k].1 as u32 | (s.events[k].2 as u32) << 8, Relaxed);
        }
        self.seq.fetch_add(1, Release);
    }
    /// Reads the scene into plain arrays; `false` where the screen was in the middle of writing (try again next block).
    pub fn get(&self, lanes: &mut [[(f32, f32); NODES]; LANES], ln: &mut [usize; LANES], ev: &mut [(f32, u8, u8); EVENTS], en: &mut usize) -> bool {
        let a = self.seq.load(Acquire);
        if a & 1 == 1 {
            return false;
        }
        for l in 0..LANES {
            let n = (self.lane_n[l].load(Relaxed) as usize).min(NODES);
            ln[l] = n;
            for k in 0..n {
                lanes[l][k] = (f32::from_bits(self.lane[l][k * 2].load(Relaxed)), f32::from_bits(self.lane[l][k * 2 + 1].load(Relaxed)));
            }
        }
        let ne = (self.ev_n.load(Relaxed) as usize).min(EVENTS);
        *en = ne;
        for k in 0..ne {
            let w = self.ev[k * 2 + 1].load(Relaxed);
            ev[k] = (f32::from_bits(self.ev[k * 2].load(Relaxed)), (w & 255) as u8, (w >> 8) as u8);
        }
        self.seq.load(Acquire) == a
    }
}

/// What the screen reads back.
pub struct Out {
    pub peak: AtomicF32,
    pub pos: [AtomicF32; NV],
    pub phrase_a: [AtomicF32; NV],
    pub phrase_b: [AtomicF32; NV],
    pub cycles: [AtomicU32; NV],
    pub level: [AtomicF32; NV],
    pub note: [AtomicI32; NV],
    pub age: [AtomicF32; NV],
    pub scene_t: AtomicF32,
    pub scene_frac: AtomicF32,
    pub weather: AtomicF32,
    pub depth: AtomicF32,
    pub light: AtomicF32,
    pub density: AtomicF32,
    pub speed: AtomicF32,
    pub freeze: AtomicBool,
    pub tail: AtomicU32,
    pub ended: AtomicBool,
    pub blocks: AtomicU32,
    pub hits: AtomicU32,
    pub events: AtomicU32,
    pub last_event: AtomicU32,
    pub clock_s: AtomicF32,
    pub rec_frames: AtomicU64,
    pub rec_dropped: AtomicU32,
    pub fade: AtomicF32,
}

impl Out {
    fn new() -> Out {
        let f = || AtomicF32::new(0.0);
        Out {
            peak: f(),
            pos: std::array::from_fn(|_| f()),
            phrase_a: std::array::from_fn(|_| f()),
            phrase_b: std::array::from_fn(|_| f()),
            cycles: std::array::from_fn(|_| AtomicU32::new(0)),
            level: std::array::from_fn(|_| f()),
            note: std::array::from_fn(|_| AtomicI32::new(0)),
            age: std::array::from_fn(|_| f()),
            scene_t: f(),
            scene_frac: f(),
            weather: f(),
            depth: f(),
            light: f(),
            density: AtomicF32::new(1.0),
            speed: AtomicF32::new(1.0),
            freeze: AtomicBool::new(false),
            tail: AtomicU32::new(1),
            ended: AtomicBool::new(false),
            blocks: AtomicU32::new(0),
            hits: AtomicU32::new(0),
            events: AtomicU32::new(0),
            last_event: AtomicU32::new(255),
            clock_s: f(),
            rec_frames: AtomicU64::new(0),
            rec_dropped: AtomicU32::new(0),
            fade: AtomicF32::new(1.0),
        }
    }
}

pub struct Shared {
    pub t: Table<NP>,
    pub link: [Link; NV],
    pub scene: SceneLink,
    pub out: Out,
    pub playing: AtomicBool,
    /// Raised by the screen to restart the voices and the scene clock.
    pub epoch: AtomicU32,
    /// Seek the scene clock to this many seconds (the bits of an f32) when `seek_gen` moves.
    pub seek: AtomicF32,
    pub seek_gen: AtomicU32,
    pub panic: AtomicU32,
    pub quit: AtomicBool,
    pub seed: AtomicU64,
    /// The tape speed asked for (negative runs it backwards).
    pub speed: AtomicF32,
    pub hold: AtomicBool,
    pub hands: [AtomicF32; 2],
    pub light: AtomicF32,
    /// What the weather dial and mod input add to the scene's weather lane while the scene runs.
    pub nudge: [AtomicF32; LANES],
    pub weather_in: AtomicF32,
    pub fire: [AtomicU32; 8],
    pub cue: [AtomicU32; NV],
    pub mute: [AtomicBool; NV],
    /// The mode a MODE event moved the piece to (-1: the setting's).
    pub eff_mode: AtomicI32,
    pub density: AtomicF32,
    pub rec: Arc<RecShared>,
    pub armed: AtomicBool,
    pub rate_bad: AtomicBool,
    pub cpu_us: AtomicU32,
    pub cpu_worst_us: AtomicU32,
    pub sample_names: Mutex<Vec<String>>,
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            t: Table::new(&DEFS),
            link: std::array::from_fn(|_| Link::new()),
            scene: SceneLink::new(),
            out: Out::new(),
            playing: AtomicBool::new(false),
            epoch: AtomicU32::new(0),
            seek: AtomicF32::new(0.0),
            seek_gen: AtomicU32::new(0),
            panic: AtomicU32::new(0),
            quit: AtomicBool::new(false),
            seed: AtomicU64::new(1),
            speed: AtomicF32::new(1.0),
            hold: AtomicBool::new(false),
            hands: std::array::from_fn(|_| AtomicF32::new(0.0)),
            light: AtomicF32::new(0.0),
            nudge: std::array::from_fn(|_| AtomicF32::new(0.0)),
            weather_in: AtomicF32::new(0.0),
            fire: std::array::from_fn(|_| AtomicU32::new(0)),
            cue: std::array::from_fn(|_| AtomicU32::new(0)),
            mute: std::array::from_fn(|_| AtomicBool::new(false)),
            eff_mode: AtomicI32::new(-1),
            density: AtomicF32::new(1.0),
            rec: Arc::new(RecShared::new()),
            armed: AtomicBool::new(true),
            rate_bad: AtomicBool::new(false),
            cpu_us: AtomicU32::new(0),
            cpu_worst_us: AtomicU32::new(0),
            sample_names: Mutex::new(Vec::new()),
        }
    }
    pub fn get(&self, i: usize) -> i32 {
        self.t.get(i)
    }
    pub fn vget(&self, v: usize, k: usize) -> i32 {
        self.t.get(vp(v, k))
    }
    pub fn mode_now(&self) -> usize {
        let m = self.eff_mode.load(Relaxed);
        if m >= 0 {
            m as usize
        } else {
            self.get(G_MODE) as usize
        }
    }
    /// The voices that are on and within the voice count, in order.
    pub fn active(&self, v: usize) -> bool {
        v < self.get(G_VOICES) as usize && self.vget(v, V_ON) != 0
    }
    /// How many tape samples the loop of voice `v` holds.
    pub fn len_samples(&self, v: usize) -> usize {
        self.vget(v, V_LEN) as usize * TAPE_PER_UNIT
    }
    /// The phrase length asked for, seconds, kept shorter than its loop by the gap.
    pub fn phrase_s(&self, v: usize) -> f32 {
        let want = self.vget(v, V_PHRASE) as f32 * 0.5;
        let room = self.vget(v, V_LEN) as f32 / UNIT_HZ as f32 - MIN_GAP_S;
        want.min(room).clamp(0.5, MAX_PHRASE_S)
    }
    pub fn fire_event(&self, kind: Ev) {
        self.fire[kind as usize].fetch_add(1, Relaxed);
    }
    pub fn request(&self, v: usize) {
        self.link[v].req.fetch_add(1, AcqRel);
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        self.quit.store(true, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_goes_through_the_link_intact() {
        let sc = SceneLink::new();
        let scene = factory_scenes().remove(2);
        sc.put(&scene);
        let mut lanes = [[(0.0, 0.0); NODES]; LANES];
        let mut ln = [0; LANES];
        let mut ev = [(0.0, 0, 0); EVENTS];
        let mut en = 0;
        assert!(sc.get(&mut lanes, &mut ln, &mut ev, &mut en));
        for l in 0..LANES {
            assert_eq!(ln[l], scene.lanes[l].len());
            assert_eq!(lanes[l][0], scene.lanes[l][0]);
        }
        assert_eq!(en, scene.events.len());
        assert_eq!(ev[0].1, Ev::Mode as u8);
        assert_eq!(ev[0].2, 9);
    }

    #[test]
    fn the_tape_holds_sixteen_bit_samples() {
        let t = Tape::new();
        t.put(2, 1, 100, 0.5);
        t.put(2, 1, 101, -1.5);
        assert!((t.at(2, 1, 100) - 0.5).abs() < 1e-4);
        assert!(t.at(2, 1, 101) > -1.0001 && t.at(2, 1, 101) < -0.99);
        assert_eq!(t.at(0, 0, 5), 0.0);
        assert_eq!(Tape::bytes(), 6 * 2 * 512_000 * 2);
    }

    #[test]
    fn the_length_of_a_phrase_is_held_inside_its_loop() {
        let sh = Shared::new();
        sh.t.set(vp(0, V_LEN), MIN_LEN);
        sh.t.set(vp(0, V_PHRASE), 32);
        assert!(sh.phrase_s(0) <= 4.0 - MIN_GAP_S + 1e-4);
        sh.t.set(vp(1, V_LEN), MAX_LEN);
        sh.t.set(vp(1, V_PHRASE), 32);
        assert_eq!(sh.phrase_s(1), 16.0);
    }
}
