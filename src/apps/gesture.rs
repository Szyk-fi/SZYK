//! GESTURE: a CV recorder. Record a movement once, and it plays it back as a looping voltage.
//!
//! What it records is the Source: the `Gesture: In` jack, the stick (X or Y), a depth sensor (left or right hand)
//! or the hardest-pressed pad. START (or a gate on `Gesture: Record`) begins a recording; START again (or the
//! gate falling) ends it, and the recording starts to play at once from `Gesture: Out`. Up to 60 seconds, kept
//! 250 times a second and read back with straight lines between the points.
//!
//! - Mode: LOOP (round and round), ONCE (plays once and holds its last value; `Gesture: Reset` plays it again),
//!   BACK AND FORTH.
//! - Speed: a quarter to four times the speed it was recorded at; `Gesture: Speed` adds up to two octaves either way.
//! - Smooth: rounds the playback off (and the jump where a loop joins its start).
//! - `Gesture: End` pulses each time the playback reaches an end.
//! - With nothing recorded, and while recording, the output is the source itself.
//!
//! R1 opens the menu. Knob 1: Speed. Knob 2: Smooth. The recording is not kept when the app is closed.
//! Audio thread: atomics and its own preallocated buffer only.

use super::szyk_kit::{draw_menu, fill, polyline, readout, scene, small, szyk_host_methods, title, trace_push, trace_read, Deck, ParamDef};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::modbus::{GateJack, ModBus};
use crate::util::AtomicF32;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const NAME: &str = "Gesture";
pub const ID: &str = "gesture";
const SOURCES: [&str; 6] = ["JACK", "STICK X", "STICK Y", "LEFT HAND", "RIGHT HAND", "PADS"];
const MODES: [&str; 3] = ["LOOP", "ONCE", "BACK AND FORTH"];
/// Points of the recording published for the picture.
const CURVE: usize = 96;

const P_SOURCE: usize = 0;
const P_SPEED: usize = 1;
const P_SMOOTH: usize = 2;
const P_MODE: usize = 3;
fn show_source(v: f32) -> String {
    SOURCES[(v as usize).min(5)].to_string()
}
fn show_speed(v: f32) -> String {
    match v as i32 {
        -2 => "x 1/4".into(),
        -1 => "x 1/2".into(),
        n => format!("x {}", 1 << n.clamp(0, 2)),
    }
}
fn show_smooth(v: f32) -> String {
    format!("{v:.0}%")
}
fn show_mode(v: f32) -> String {
    MODES[(v as usize).min(2)].to_string()
}
static DEFS: [ParamDef; 4] = [
    ParamDef { label: "Source", lo: 0.0, hi: 5.0, default: 0.0, step: 1.0, show: show_source },
    ParamDef { label: "Speed", lo: -2.0, hi: 2.0, default: 0.0, step: 1.0, show: show_speed },
    ParamDef { label: "Smooth", lo: 0.0, hi: 100.0, default: 10.0, step: 2.0, show: show_smooth },
    ParamDef { label: "Mode", lo: 0.0, hi: 2.0, default: 0.0, step: 1.0, show: show_mode },
];

const S_CURVE: usize = 0; // ..CURVE: the recording
const S_AT: usize = CURVE; // where the playback is, 0..1
const S_SECONDS: usize = CURVE + 1; // the recording's length
const S_STATE: usize = CURVE + 2; // 0 empty, 1 recording, 2 playing, 3 finished (ONCE)
const S_OUT: usize = CURVE + 3;
const S_TRACE: usize = CURVE + 4; // ..+65: the output, one point a block
const S_LEN: usize = S_TRACE + 65;

const BG: Rgb565 = Rgb565::new(3, 3, 6);
const TITLE: Rgb565 = Rgb565::new(28, 40, 31);
const DIM: Rgb565 = Rgb565::new(14, 20, 16);

pub struct GestureApp {
    host: Deck,
    modbus: Arc<ModBus>,
    input: Arc<AtomicF32>,
    speed: Arc<AtomicF32>,
    record: GateJack,
    reset: GateJack,
    src: [usize; 2],
    /// The hand source (stick, depth sensor or pads), written by the UI thread for the audio thread.
    live: Arc<AtomicF32>,
    /// START: recording asked for from the panel.
    armed: Arc<AtomicBool>,
}

impl GestureApp {
    pub fn new(modbus: Arc<ModBus>) -> Self {
        let input = modbus.register("Gesture: In");
        let record = GateJack::register(&modbus, "Gesture: Record");
        let reset = GateJack::register(&modbus, "Gesture: Reset");
        let speed = modbus.register("Gesture: Speed");
        let src = [modbus.declare_source(ID, "Gesture: Out").expect("room for Gesture: Out"), modbus.declare_source(ID, "Gesture: End").expect("room for Gesture: End")];
        Self { host: Deck::new(&DEFS, S_LEN), modbus, input, speed, record, reset, src, live: Arc::new(AtomicF32::new(0.0)), armed: Arc::new(AtomicBool::new(false)) }
    }
}

impl App for GestureApp {
    szyk_host_methods!();

    /// START records; START again plays.
    fn running(&self) -> Option<bool> {
        Some(self.armed.load(Ordering::Relaxed))
    }

    fn toggle_running(&mut self) {
        self.armed.fetch_xor(true, Ordering::Relaxed);
    }

    fn tick(&mut self, input: &Input) {
        self.host.tick(input, [P_SPEED, P_SMOOTH]);
        let hands = if input.performance_off { [0.0; 2] } else { input.hands };
        self.live.set(match self.host.params.get(P_SOURCE) as usize {
            1 => input.stick[0],
            2 => input.stick[1],
            3 => hands[0],
            4 => hands[1],
            5 => input.pad_pressure.iter().fold(0.0f32, |m, p| m.max(*p)),
            _ => 0.0,
        }
        .clamp(-1.0, 1.0));
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.host.menu {
            return SlintExtra::None;
        }
        let scope = &self.host.scope;
        let state = (scope[S_STATE].get() as usize).min(3);
        let y_of = |v: f32| 132.0 - v.clamp(-1.0, 1.0) * 110.0;
        // Zero, and the two rails.
        let lines = String::from("M 20 132 L 500 132 M 20 22 L 500 22 M 20 242 L 500 242 ");
        let trace = trace_read(&scope[S_TRACE..S_TRACE + 65]);
        let (curve, mut marks) = if state >= 2 {
            let at = scope[S_AT].get();
            let x = 20.0 + at * 480.0;
            (polyline((0..CURVE).map(|i| (20.0 + i as f32 * 480.0 / (CURVE - 1) as f32, y_of(scope[S_CURVE + i].get())))), vec![x, y_of(scope[S_OUT].get()), 7.0, 0.0])
        } else {
            // Nothing recorded yet, or recording: the source as it comes in.
            (polyline(trace.iter().enumerate().map(|(i, v)| (20.0 + i as f32 * 480.0 / 63.0, y_of(*v)))), Vec::new())
        };
        if state == 1 {
            marks.extend([500.0, y_of(scope[S_OUT].get()), 8.0, 2.0]);
        }
        let out = scope[S_OUT].get();
        SlintExtra::Szyk(self.host.dress(scene(
            16,
            "GESTURE",
            &format!("{} \u{B7} {} \u{B7} {}", self.host.params.text(P_SOURCE), self.host.params.text(P_MODE), if state == 0 { "NOTHING RECORDED".to_string() } else { format!("{:.1} S", scope[S_SECONDS].get()) }),
            ["THRU", "RECORDING", "PLAYING", "FINISHED"][state],
            state == 1 || state == 2,
            out.abs(),
            vec![self.host.params.dial(P_SPEED, true), self.host.params.dial(P_SMOOTH, false), self.host.params.dial(P_MODE, false), readout("OUT", format!("{:+.2}", out), 0.5 + 0.5 * out)],
            [lines, if state == 1 { String::new() } else { curve.clone() }, if state == 1 { curve } else { String::new() }, polyline(trace.iter().enumerate().map(|(i, v)| (i as f32 * 520.0 / 63.0, 26.0 - v.clamp(-1.0, 1.0) * 22.0)))],
            [0.0; 16],
            marks,
            "GESTURE: OUT",
            "START record / play   KNOB 1 press: next pair   R1 menu",
        )))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(GestureProcessor {
            engine: engine::Recorder::new(),
            params: Arc::clone(&self.host.params),
            scope: Arc::clone(&self.host.scope),
            modbus: Arc::clone(&self.modbus),
            input: Arc::clone(&self.input),
            speed: Arc::clone(&self.speed),
            record: self.record.clone(),
            reset: self.reset.clone(),
            src: self.src,
            live: Arc::clone(&self.live),
            armed: Arc::clone(&self.armed),
            was: (false, false),
            end_blocks: 0,
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        let scope = &self.host.scope;
        let state = (scope[S_STATE].get() as usize).min(3);
        small(fb, &format!("{}   {:.1} s   Source {}   Speed {} (knob 1)", ["thru", "RECORDING", "playing", "finished"][state], scope[S_SECONDS].get(), self.host.params.text(P_SOURCE), self.host.params.text(P_SPEED)), 20, 56, DIM);
        let v = scope[S_OUT].get().clamp(-1.0, 1.0);
        fill(fb, 320, 200 - (v * 100.0).max(0.0) as i32, 12, (v.abs() * 100.0).max(2.0) as u32, TITLE);
        small(fb, "START: record, START again: play it back from Gesture: Out   R1: menu", 20, 344, DIM);
    }
}

struct GestureProcessor {
    engine: engine::Recorder,
    params: Arc<super::szyk_kit::Params>,
    scope: Arc<Vec<AtomicF32>>,
    modbus: Arc<ModBus>,
    input: Arc<AtomicF32>,
    speed: Arc<AtomicF32>,
    record: GateJack,
    reset: GateJack,
    src: [usize; 2],
    live: Arc<AtomicF32>,
    armed: Arc<AtomicBool>,
    /// The Record gate and the START button as they were last block.
    was: (bool, bool),
    end_blocks: u32,
}

impl AudioProcessor for GestureProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let dt = (buffer.len() / channels.max(1)).max(1) as f32 / sample_rate.max(1.0);
        let p = &self.params;
        let x = if p.get(P_SOURCE) as usize == 0 { self.input.get() } else { self.live.get() };
        let x = if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 };
        // Recording is on while the gate is high or START has armed it. A gate that falls ends a recording START
        // began, and the other way round: whichever changed last decides.
        self.record.poll();
        let now = (self.record.gate(), self.armed.load(Ordering::Relaxed));
        if now.0 != self.was.0 {
            self.armed.store(now.0, Ordering::Relaxed);
        }
        let record = if now.0 != self.was.0 { now.0 } else { now.1 };
        self.was = (now.0, record);
        let reset = self.reset.poll();
        let speed = libm_pow2(p.get(P_SPEED) + 2.0 * self.speed.get().clamp(-1.0, 1.0));
        let (out, end) = self.engine.step(dt, x, record, reset, speed, p.norm(P_SMOOTH), p.get(P_MODE) as usize);
        if end {
            self.end_blocks = ((0.010 / dt).ceil() as u32).max(2);
        }
        self.modbus.set_source(self.src[0], out);
        self.modbus.set_source(self.src[1], if self.end_blocks > 0 { 1.0 } else { 0.0 });
        self.end_blocks = self.end_blocks.saturating_sub(1);
        let scope = &self.scope;
        if self.engine.take_changed() {
            for i in 0..CURVE {
                scope[S_CURVE + i].set(self.engine.at(i as f32 / (CURVE - 1) as f32));
            }
        }
        scope[S_AT].set(self.engine.place());
        scope[S_SECONDS].set(self.engine.seconds());
        scope[S_STATE].set(self.engine.state() as f32);
        scope[S_OUT].set(out);
        trace_push(&scope[S_TRACE..S_TRACE + 65], out);
    }
}

fn libm_pow2(x: f32) -> f32 {
    super::szyk_kit::math::pow2(x.clamp(-4.0, 4.0))
}

pub(crate) mod engine {
    /// Points a second, and the most it keeps (60 seconds).
    pub const RATE: f32 = 250.0;
    pub const MAX: usize = 15_000;

    pub struct Recorder {
        points: Vec<f32>,
        len: usize,
        recording: bool,
        /// `record` as it was last block.
        asked: bool,
        /// Fraction of a point's time gone by since the last one was written.
        due: f32,
        /// The playback's place, in points; its direction; whether a ONCE playback has reached the end.
        pos: f32,
        dir: f32,
        done: bool,
        out: f32,
        changed: bool,
    }

    impl Recorder {
        /// Not for the audio thread: it allocates the 60 seconds.
        pub fn new() -> Self {
            Self { points: vec![0.0; MAX], len: 0, recording: false, asked: false, due: 0.0, pos: 0.0, dir: 1.0, done: false, out: 0.0, changed: false }
        }

        /// 0 nothing recorded, 1 recording, 2 playing, 3 finished (ONCE).
        pub fn state(&self) -> usize {
            if self.recording { 1 } else if self.len < 2 { 0 } else if self.done { 3 } else { 2 }
        }

        pub fn seconds(&self) -> f32 {
            self.len as f32 / RATE
        }

        /// Where the playback is, 0..1.
        pub fn place(&self) -> f32 {
            if self.len < 2 { 0.0 } else { (self.pos / (self.len - 1) as f32).clamp(0.0, 1.0) }
        }

        /// True once after the recording changed (the picture's curve is then out of date).
        pub fn take_changed(&mut self) -> bool {
            std::mem::take(&mut self.changed)
        }

        /// The recording at `place` 0..1 (a straight line between its points).
        pub fn at(&self, place: f32) -> f32 {
            if self.len < 2 {
                return 0.0;
            }
            self.read(place.clamp(0.0, 1.0) * (self.len - 1) as f32, false)
        }

        fn read(&self, pos: f32, round: bool) -> f32 {
            let i = (pos as usize).min(self.len - 1);
            let next = if i + 1 < self.len { i + 1 } else if round { 0 } else { i };
            let f = pos - i as f32;
            self.points[i] + (self.points[next] - self.points[i]) * f
        }

        /// One block of `dt` seconds. `x` is the source now. Returns the output and whether the playback reached
        /// an end in this block.
        pub fn step(&mut self, dt: f32, x: f32, record: bool, reset: bool, speed: f32, smooth: f32, mode: usize) -> (f32, bool) {
            // A recording begins when `record` goes high, not while it stays high: a full recording that stopped
            // by itself is not overwritten because START is still lit.
            if record && !self.asked {
                self.recording = true;
                self.len = 0;
                self.due = 1.0;
            }
            self.asked = record;
            if self.recording {
                if record {
                    self.due += dt * RATE;
                    while self.due >= 1.0 && self.len < MAX {
                        self.points[self.len] = x;
                        self.len += 1;
                        self.due -= 1.0;
                    }
                }
                if !record || self.len == MAX {
                    // It plays from this same block on.
                    self.recording = false;
                    self.pos = 0.0;
                    self.dir = 1.0;
                    self.done = false;
                    self.changed = true;
                    self.out = if self.len >= 2 { self.points[0] } else { x };
                } else {
                    self.out = x;
                    return (x, false);
                }
            }
            if self.len < 2 {
                self.out = x;
                return (x, false);
            }
            if reset {
                self.pos = 0.0;
                self.dir = 1.0;
                self.done = false;
            }
            let mut end = false;
            let last = (self.len - 1) as f32;
            if !self.done {
                self.pos += self.dir * speed * dt * RATE;
                match mode {
                    1 => {
                        if self.pos < 0.0 {
                            self.pos = 0.0;
                            self.dir = 1.0;
                        }
                        if self.pos >= last {
                            self.pos = last;
                            self.done = true;
                            end = true;
                        }
                    }
                    2 => {
                        // A long block at a high speed can cross more than one end.
                        for _ in 0..8 {
                            if self.pos > last {
                                self.pos = 2.0 * last - self.pos;
                                self.dir = -1.0;
                                end = true;
                            } else if self.pos < 0.0 {
                                self.pos = -self.pos;
                                self.dir = 1.0;
                                end = true;
                            } else {
                                break;
                            }
                        }
                        self.pos = self.pos.clamp(0.0, last);
                    }
                    _ => {
                        let round = self.len as f32;
                        if self.pos >= round || self.pos < 0.0 {
                            self.pos = self.pos.rem_euclid(round).min(round - 0.001);
                            end = true;
                        }
                    }
                }
            }
            let raw = self.read(self.pos, mode == 0);
            // Smooth: a lag of up to half a second.
            let lag = smooth * smooth * 0.5;
            self.out = if lag > 0.0005 { self.out + (raw - self.out) * (dt / lag).min(1.0) } else { raw };
            (self.out, end)
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(GestureApp::new(ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::engine::{Recorder, MAX, RATE};
    use super::*;

    const DT: f32 = 512.0 / 48_000.0;

    /// Record `seconds` of a rising ramp from -1 to 1.
    fn ramp(r: &mut Recorder, seconds: f32) {
        let blocks = (seconds / DT) as usize;
        for k in 0..blocks {
            r.step(DT, -1.0 + 2.0 * k as f32 / (blocks - 1) as f32, true, false, 1.0, 0.0, 0);
        }
        r.step(DT, 0.0, false, false, 1.0, 0.0, 0);
    }

    #[test]
    fn it_passes_the_source_through_until_something_is_recorded_then_loops_the_recording() {
        let mut r = Recorder::new();
        assert_eq!(r.step(DT, 0.37, false, false, 1.0, 0.0, 0), (0.37, false), "nothing recorded: thru");
        assert_eq!(r.step(DT, -0.5, true, false, 1.0, 0.0, 0), (-0.5, false), "recording: you hear the source");
        r.step(DT, 0.0, false, false, 1.0, 0.0, 0);
        ramp(&mut r, 2.0);
        assert_eq!(r.state(), 2);
        assert!((r.seconds() - 2.0).abs() < 0.03, "two seconds: {}", r.seconds());
        assert!(r.take_changed() && !r.take_changed());
        assert!((r.at(0.0) + 1.0).abs() < 0.02 && r.at(0.5).abs() < 0.03 && (r.at(1.0) - 1.0).abs() < 0.03, "the ramp is in there");
        // Played back at the speed it was recorded, whatever the source does now: one second in is the middle.
        let mut ends = 0;
        let mut out = 0.0;
        for _ in 0..(1.0 / DT) as usize {
            let (o, e) = r.step(DT, 0.9, false, false, 1.0, 0.0, 0);
            out = o;
            ends += e as u32;
        }
        assert!(out.abs() < 0.05 && ends == 0, "a second in: {out}");
        for _ in 0..(1.5 / DT) as usize {
            let (o, e) = r.step(DT, 0.9, false, false, 1.0, 0.0, 0);
            out = o;
            ends += e as u32;
        }
        assert!((out + 0.5).abs() < 0.06 && ends == 1, "2.5 s in it has gone round once: {out}, {ends} end(s)");
    }

    #[test]
    fn speed_modes_reset_and_smooth() {
        let run = |speed: f32, mode: usize, seconds: f32| {
            let mut r = Recorder::new();
            ramp(&mut r, 2.0);
            let (mut out, mut ends) = (0.0, 0);
            for _ in 0..(seconds / DT) as usize {
                let (o, e) = r.step(DT, 0.0, false, false, speed, 0.0, mode);
                out = o;
                ends += e as u32;
            }
            (out, ends, r)
        };
        assert!((run(2.0, 0, 0.5).0 - 0.0).abs() < 0.05, "twice as fast: the middle after half a second");
        assert!((run(0.25, 0, 2.0).0 + 0.5).abs() < 0.05, "a quarter speed: a quarter of the way after two seconds");
        // ONCE: it stops on its last value, one End, and Reset plays it again.
        let (out, ends, mut r) = run(1.0, 1, 3.0);
        assert!((out - 1.0).abs() < 0.03 && ends == 1 && r.state() == 3, "once: {out} {ends}");
        let (o, _) = r.step(DT, 0.0, false, true, 1.0, 0.0, 1);
        assert!(o < -0.9 && r.state() == 2, "reset: from the start again ({o})");
        // BACK AND FORTH: three seconds is two up and one back down, at the middle, heading down.
        let (out, ends, _) = run(1.0, 2, 3.0);
        assert!(out.abs() < 0.06 && ends == 1, "back and forth: {out} {ends}");
        let (out, ends, _) = run(1.0, 2, 4.5);
        assert!((out + 0.5).abs() < 0.07 && ends == 2, "and up again: {out} {ends}");
        // Smooth rounds the loop's jump off: the biggest step in one block is far smaller.
        let jump = |smooth: f32| {
            let mut r = Recorder::new();
            ramp(&mut r, 1.0);
            let (mut last, mut biggest) = (r.step(DT, 0.0, false, false, 1.0, smooth, 0).0, 0.0f32);
            for _ in 0..(3.0 / DT) as usize {
                let (o, _) = r.step(DT, 0.0, false, false, 1.0, smooth, 0);
                biggest = biggest.max((o - last).abs());
                last = o;
            }
            biggest
        };
        assert!(jump(0.0) > 1.5 && jump(0.6) < 0.2, "{} {}", jump(0.0), jump(0.6));
    }

    #[test]
    fn it_stops_by_itself_at_sixty_seconds_and_nothing_goes_wrong_at_the_edges() {
        let mut r = Recorder::new();
        for _ in 0..(61.0 / DT) as usize {
            r.step(DT, 0.25, true, false, 1.0, 0.0, 0);
        }
        assert_eq!((r.state(), r.seconds()), (2, MAX as f32 / RATE), "full: it plays");
        // A recording of a single block is not a recording.
        let mut r = Recorder::new();
        r.step(0.001, 0.5, true, false, 1.0, 0.0, 0);
        r.step(0.001, 0.5, false, false, 1.0, 0.0, 0);
        assert_eq!(r.state(), 0);
        // A storm.
        let mut seed = 9u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        let mut r = Recorder::new();
        for _ in 0..20_000 {
            let (o, _) = r.step(next() * 0.05, next() * 2.0 - 1.0, next() > 0.7, next() > 0.9, 0.06 + next() * 16.0, next(), (next() * 3.0) as usize);
            assert!(o.is_finite() && o.abs() <= 1.0);
        }
    }

    #[test]
    fn the_app_records_the_stick_on_start_and_plays_it_from_its_out_jack() {
        let modbus = Arc::new(ModBus::new());
        let mut app = GestureApp::new(Arc::clone(&modbus));
        let mut p = app.audio_processor().unwrap();
        let mut buf = vec![0.0f32; 1024];
        let out = |m: &ModBus| m.peek_source(m.source_index("Gesture: Out").unwrap());
        // The jack is the source at first, and passes through.
        modbus.get(modbus.index_of("Gesture: In").unwrap()).unwrap().set(0.42);
        app.tick(&Input::default());
        p.process(&mut buf, 2, 48_000.0);
        assert_eq!(out(&modbus), 0.42);
        assert!(buf.iter().all(|s| *s == 0.0), "it makes no sound");
        // Source: STICK X. START, sweep the stick from left to right for a second, START.
        app.adjust_setting(P_SOURCE, 1);
        assert_eq!(app.running(), Some(false));
        app.toggle_running();
        for k in 0..94 {
            app.tick(&Input { stick: [-1.0 + 2.0 * k as f32 / 93.0, 0.0], ..Default::default() });
            p.process(&mut buf, 2, 48_000.0);
        }
        app.toggle_running();
        let mut seen = Vec::new();
        for _ in 0..94 {
            app.tick(&Input::default());
            p.process(&mut buf, 2, 48_000.0);
            seen.push(out(&modbus));
        }
        assert!(seen[2] < -0.8 && seen[46].abs() < 0.15 && seen[88] > 0.7, "the sweep comes back with the stick at rest: {:?}", [seen[2], seen[46], seen[88]]);
        let SlintExtra::Szyk(s) = app.slint_extra() else { panic!("the panel") };
        assert_eq!((s.kind, s.dials.len(), s.status.as_str()), (16, 4, "PLAYING"));
        assert!(s.kicker.contains("STICK X") && s.kicker.contains("1.0 S"), "{}", s.kicker);
        // The Record jack does the same, and End pulses at the loop.
        let gate = modbus.get(modbus.index_of("Gesture: Record").unwrap()).unwrap();
        gate.set(1.0);
        for _ in 0..20 {
            app.tick(&Input { stick: [0.5, 0.0], ..Default::default() });
            p.process(&mut buf, 2, 48_000.0);
        }
        assert_eq!(app.running(), Some(true), "the light follows the jack");
        gate.set(0.0);
        let mut ends = 0;
        for _ in 0..60 {
            app.tick(&Input::default());
            p.process(&mut buf, 2, 48_000.0);
            assert!((out(&modbus) - 0.5).abs() < 0.02);
            ends += (modbus.peek_source(modbus.source_index("Gesture: End").unwrap()) > 0.5) as u32;
        }
        assert!(app.running() == Some(false) && ends >= 4, "{ends} blocks of End");
        // Saved settings come back.
        let saved = app.instance_params();
        let mut again = GestureApp::new(Arc::new(ModBus::new()));
        again.restore_params(&saved);
        assert_eq!(again.host.params.get(P_SOURCE), 1.0);
    }
}
