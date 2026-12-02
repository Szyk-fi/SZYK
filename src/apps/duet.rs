//! DUET: it listens to what you play, and when you stop, it answers.
//!
//! Play or sing a phrase into the audio input (or any app chosen as its source), or play one on the pads or
//! the keys. Duet follows the pitch of what it hears, note by note, and writes the phrase down: when each note
//! began, how long it was, how loud. When you have been quiet for a moment (the Wait setting), it plays an
//! answer made from your phrase with its own voice, then listens again.
//!
//! The answers (the Answer setting):
//! - ECHO: your phrase, as you played it.
//! - THIRD: your phrase a third higher, staying in the key (Root sets the key: a natural minor scale on it).
//! - MIRROR: your phrase upside down: every step up becomes the same step down, from your first note.
//! - REVERSE: your phrase backwards.
//! - VARY: your rhythm and your first and last notes; the notes between move a step up or down in the key.
//!
//! As a ROVE app:
//! - The pads are a keyboard (the same scale as the other synths here), with a plain voice of their own.
//!   What you play on them, on the keys or through the Trig jack is heard as a phrase too.
//! - Play while it is answering and it stops to listen.
//! - A click of the stick: it says its last answer again. L1 + a click: the next audio source.
//! - Settings: Root, Answer, Wait, Octave (where its voice sits against yours), Tone, Space.
//!   Opens with Wait selected. The stick pushes Tone (X) and Space (Y).
//! - V/Oct moves everything it plays. R1 opens the menu.
//!
//! What it does not do: it follows one note at a time (a chord confuses it), between about 50 Hz and 1.5 kHz,
//! and it does not listen while it is answering (through a microphone it would hear itself).

use super::szyk_kit::{capture, draw_menu, fill, note_name, scene, show_percent, small, strip_wave, szyk_host_methods, title, Audio, Host, ParamDef, RoveSynth, PAD_SCALE};
use super::voice_kit::{hardware_input, step_source, SourceReader};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

const NAME: &str = "Duet";
/// The longest phrase it writes down, in notes.
pub const NOTES: usize = 32;
const MODES: [&str; 5] = ["ECHO", "THIRD", "MIRROR", "REVERSE", "VARY"];

const P_ROOT: usize = 0;
const P_ANSWER: usize = 1;
const P_WAIT: usize = 2;
const P_OCTAVE: usize = 3;
const P_TONE: usize = 4;
const P_SPACE: usize = 5;
fn show_answer(v: f32) -> String {
    MODES[(v as usize).min(4)].to_string()
}
fn show_wait(v: f32) -> String {
    format!("{:.2} s", v / 1000.0)
}
fn show_octave(v: f32) -> String {
    format!("{:+.0}", v)
}
static DEFS: [ParamDef; 6] = [
    ParamDef { label: "Root", lo: 36.0, hi: 60.0, default: 45.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Answer", lo: 0.0, hi: 4.0, default: 1.0, step: 1.0, show: show_answer },
    ParamDef { label: "Wait", lo: 200.0, hi: 2000.0, default: 800.0, step: 50.0, show: show_wait },
    ParamDef { label: "Octave", lo: -2.0, hi: 2.0, default: 0.0, step: 1.0, show: show_octave },
    ParamDef { label: "Tone", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Space", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
];

const S_HEARD: usize = 0; // NOTES x (start, length, pitch)
const S_SAID: usize = NOTES * 3; // the same for the answer
const S_COUNTS: usize = NOTES * 6; // heard, said
const S_CLOCK: usize = S_COUNTS + 2; // seconds into your phrase
const S_AT: usize = S_COUNTS + 3; // seconds into its answer
const S_STATE: usize = S_COUNTS + 4; // 0 waiting, 1 listening, 2 answering
const S_IN: usize = S_COUNTS + 5; // the input's level
const S_PITCH: usize = S_COUNTS + 6; // the pitch it hears now (0 = none)
const S_OUT: usize = S_COUNTS + 7; // ..+64
const S_LEVEL: usize = S_OUT + 64;

const BG: Rgb565 = Rgb565::new(2, 4, 5);
const TITLE: Rgb565 = Rgb565::new(18, 50, 28);
const DIM: Rgb565 = Rgb565::new(10, 26, 16);

pub struct DuetApp {
    host: Host,
    bus: Arc<AudioBus>,
    source: Arc<AtomicUsize>,
    own: usize,
    click: bool,
    /// The slide (`slide_kit`, the "Eko" look in `duet_slide.rs`).
    slide: Option<crate::ui_kit::slide_kit::Slide>,
}

impl DuetApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        let source = hardware_input(&bus);
        let host = Host::new(NAME, &DEFS, &[P_TONE, P_SPACE], S_LEVEL + 1, &modbus, &mixer, &bus);
        let own = bus.index_of(NAME).unwrap_or(NO_SOURCE);
        Self { host, bus, source: Arc::new(AtomicUsize::new(source)), own, click: false, slide: Some(crate::ui_kit::slide_kit::Slide::new(&super::duet_slide::SPEC)) }
    }

    /// What the slide's pictures read besides the settings: lanes 0..3 your notes (starts, lengths, pitches), 3..6
    /// its answer's, the clock, state, input and pitch as meters, the source as the status.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let scope = &self.host.scope;
        let (heard, said) = ((scope[S_COUNTS].get() as usize).min(NOTES), (scope[S_COUNTS + 1].get() as usize).min(NOTES));
        let mut lanes = Vec::new();
        for (base, n) in [(S_HEARD, heard), (S_SAID, said)] {
            for k in 0..3 {
                lanes.push((0..n).map(|i| scope[base + i * 3 + k].get()).collect());
            }
        }
        let meters = vec![("Clock".into(), scope[S_CLOCK].get()), ("At".into(), scope[S_AT].get()), ("State".into(), scope[S_STATE].get()), ("In".into(), scope[S_IN].get()), ("Pitch".into(), scope[S_PITCH].get()), ("Level".into(), scope[S_LEVEL].get())];
        let status = format!("LISTENS TO {}", self.bus.source_name(self.source.load(Ordering::Relaxed)).to_uppercase());
        crate::ui_kit::slide_kit::Live { meters, lanes, trace: (0..64).map(|i| scope[S_OUT + i].get()).collect(), status, ..Default::default() }
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn crate::app::play_kit::PlayHost) -> R) -> R {
        f(&mut crate::ui_kit::slide_kit::ParamsHost(&self.host.params))
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }
}

/// A fresh app for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> DuetApp {
    DuetApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()))
}

/// The name of setting `i` (the slide's tests check their indices against it).
#[cfg(test)]
pub fn control_name(i: usize) -> &'static str {
    DEFS[i].label
}

/// The text of setting `i` (the slide's tests).
#[cfg(test)]
pub fn control_text(i: usize, app: &DuetApp) -> String {
    app.host.params.text(i)
}

impl App for DuetApp {
    szyk_host_methods!();

    crate::slide_app_hooks!();

    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        if port != 0 {
            return false;
        }
        self.source.store(source.unwrap_or(NO_SOURCE), Ordering::Relaxed);
        true
    }

    fn tick(&mut self, input: &Input) {
        // L1 + a click of the stick: the next source (never Duet's own output). Here, not on the audio thread:
        // the bus' list is behind a lock.
        let click = input.stick_click && input.shoulders[0] && !self.host.menu;
        if click && !self.click {
            let next = step_source(&self.bus, self.source.load(Ordering::Relaxed), 1, &[self.own]);
            self.source.store(next, Ordering::Relaxed);
        }
        self.click = click;
        if let Some(mut s) = self.slide.take() {
            self.host.tick_slide(input, [P_ANSWER, P_WAIT], &mut s);
            self.slide = Some(s);
            return;
        }
        self.host.tick(input, [P_ANSWER, P_WAIT]);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        if self.host.menu {
            return SlintExtra::None;
        }
        let pads = self.host.surface.controls().pads;
        let scope = &self.host.scope;
        let (heard, said) = (scope[S_COUNTS].get() as usize, scope[S_COUNTS + 1].get() as usize);
        let state = scope[S_STATE].get() as usize;
        let note = |base: usize, i: usize| (scope[base + i * 3].get(), scope[base + i * 3 + 1].get(), scope[base + i * 3 + 2].get());
        // One time axis for both lanes (the phrase's length, at least two seconds) and one pitch axis (every
        // note on the picture, at least an octave).
        let mut span = scope[S_CLOCK].get().max(2.0);
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        for (base, n) in [(S_HEARD, heard), (S_SAID, said)] {
            for i in 0..n.min(NOTES) {
                let (start, len, pitch) = note(base, i);
                span = span.max(start + len);
                low = low.min(pitch);
                high = high.max(pitch);
            }
        }
        if low > high {
            (low, high) = (57.0, 69.0);
        }
        let mid = (low + high) * 0.5;
        let half = ((high - low) * 0.5 + 2.0).max(6.0);
        let x_of = |t: f32| 30.0 + (t / span).clamp(0.0, 1.0) * 460.0;
        // Yours in the top half, its answer in the bottom half.
        let y_of = |pitch: f32, lane: usize| 70.0 + 124.0 * lane as f32 - (pitch - mid) / half * 50.0;
        let mut lines = String::from("M 30 132 L 490 132 ");
        let mut paths = [String::new(), String::new()];
        for (lane, (base, n)) in [(S_HEARD, heard), (S_SAID, said)].into_iter().enumerate() {
            for i in 0..n.min(NOTES) {
                let (start, len, pitch) = note(base, i);
                let (x0, y) = (x_of(start), y_of(pitch, lane));
                paths[lane].push_str(&format!("M {x0:.1} {y:.1} L {:.1} {y:.1} M {x0:.1} {:.1} l 0 6 ", x_of(start + len).max(x0 + 2.0), y - 3.0));
            }
        }
        let mut marks = Vec::new();
        let hears = scope[S_PITCH].get();
        if state == 1 {
            let x = x_of(scope[S_CLOCK].get());
            lines.push_str(&format!("M {x:.1} 14 L {x:.1} 126 "));
            if hears > 0.0 {
                marks.extend([x, y_of(hears, 0), 4.0 + 6.0 * scope[S_IN].get().min(1.0), 2.0]);
            }
        } else if state == 2 {
            let x = x_of(scope[S_AT].get());
            lines.push_str(&format!("M {x:.1} 138 L {x:.1} 250 "));
            marks.extend([x, 194.0, 5.0, 0.0]);
        }
        let out: Vec<f32> = (0..64).map(|i| scope[S_OUT + i].get()).collect();
        let source = self.bus.source_name(self.source.load(Ordering::Relaxed)).to_uppercase();
        let heard_now = if hears > 0.0 { note_name(hears.round().clamp(0.0, 127.0) as u8) } else { "-".to_string() };
        SlintExtra::Szyk(self.host.dress(scene(
            15,
            "DUET",
            &format!("HEARS {source} \u{B7} ANSWERS {} \u{B7} {heard} NOTE{}", self.host.params.text(P_ANSWER), if heard == 1 { "" } else { "S" }),
            ["WAITING", "LISTENING", "ANSWERING"][state.min(2)],
            state > 0,
            scope[S_LEVEL].get(),
            vec![self.host.params.dial(P_ANSWER, true), self.host.params.dial(P_WAIT, false), self.host.params.dial(P_TONE, false), super::szyk_kit::readout("IT HEARS", heard_now, scope[S_IN].get().min(1.0))],
            [lines, std::mem::take(&mut paths[0]), std::mem::take(&mut paths[1]), strip_wave(&out)],
            pads,
            marks,
            "YOU ABOVE \u{B7} DUET BELOW",
            "PLAY or SING, then wait   CLICK again   L1+CLICK source   R1 menu",
        )))
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(DuetProcessor { audio: self.host.audio(), engine: engine::Duet::new(48_000.0), reader: SourceReader::new(Arc::clone(&self.bus)), source: Arc::clone(&self.source), held: [None; 16], rate: 48_000.0 }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        let state = (self.host.scope[S_STATE].get() as usize).min(2);
        small(fb, &format!("{}   hears: {}   Answer {}   Wait {}", ["waiting", "listening", "answering"][state], self.bus.source_name(self.source.load(Ordering::Relaxed)), self.host.params.text(P_ANSWER), self.host.params.text(P_WAIT)), 20, 56, DIM);
        let level = (self.host.scope[S_IN].get().min(1.0) * 400.0) as u32;
        fill(fb, 20, 120, level.max(2), 12, TITLE);
        small(fb, "Play or sing a phrase, then wait: Duet answers.", 20, 328, DIM);
        small(fb, "Stick click: again   L1 + click: next source   R1: menu", 20, 344, DIM);
    }
}

struct DuetProcessor {
    audio: Audio,
    engine: engine::Duet,
    reader: SourceReader,
    source: Arc<AtomicUsize>,
    held: [Option<u8>; 16],
    rate: f32,
}

impl AudioProcessor for DuetProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine.set_rate(sample_rate);
            self.rate = sample_rate;
        }
        let c = self.audio.controls((P_TONE, Some(0)), (P_SPACE, Some(1)));
        let p = &self.audio.params;
        let root = crate::song_key::pad_root(p.get(P_ROOT) as u8);
        self.engine.set(root, p.get(P_ANSWER) as usize, p.get(P_WAIT) / 1000.0, p.get(P_OCTAVE), self.audio.transpose());
        self.engine.set_controls(&c);
        for i in 0..16 {
            match (c.pads[i] > 0.02, self.held[i]) {
                (true, None) => {
                    let note = (root + 12 + PAD_SCALE[crate::pad_order::rank(i)]).min(127);
                    self.engine.note_on(note, c.pads[i]);
                    self.held[i] = Some(note);
                }
                (false, Some(note)) => {
                    self.engine.note_off(note);
                    self.held[i] = None;
                }
                _ => {}
            }
        }
        let engine = &mut self.engine;
        self.audio.key_edges(root, |note, vel| if vel > 0 { engine.note_on(note, vel as f32 / 127.0) } else { engine.note_off(note) });
        self.engine.listen(self.reader.read(self.source.load(Ordering::Relaxed)));
        self.engine.render(buffer, channels);
        let scope = &self.audio.scope;
        self.engine.publish(&scope[..S_OUT]);
        capture(&scope[S_OUT..S_OUT + 64], buffer, channels, 8);
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

pub(crate) mod engine {
    use super::super::szyk_kit::libm;
    use super::super::szyk_kit::math::*;
    use super::super::szyk_kit::{Controls, Room, RoveSynth};
    use super::NOTES;
    use crate::util::AtomicF32;

    const SCALE: [i32; 7] = [0, 2, 3, 5, 7, 8, 10];
    /// The listener works on the input brought down to about 12 kHz: the last RING samples, a pitch every HOP.
    const RING: usize = 512;
    const WINDOW: usize = 256;
    const HOP: usize = 128;
    /// Periods it looks for, in samples at that rate: 1.5 kHz down to 50 Hz.
    const TAU_MIN: usize = 8;
    const TAU_MAX: usize = 240;
    /// The input level under which it hears nothing.
    const GATE: f32 = 0.02;

    #[derive(Clone, Copy, Default, Debug, PartialEq)]
    pub struct Note {
        pub start: f32,
        pub len: f32,
        pub pitch: f32,
        pub level: f32,
    }

    #[derive(Clone, Copy, Default)]
    struct Voice {
        phase: f32,
        note: f32,
        level: f32,
        want: f32,
        /// Samples the note still lasts; a held (played) note is `f32::MAX` until it is let go.
        hold: f32,
    }

    pub struct Duet {
        sr: f32,
        // The listener.
        every: u32,
        sum: f32,
        count: u32,
        ring: [f32; RING],
        write: usize,
        since: usize,
        pub level: f32,
        pub hears: f32,
        candidate: f32,
        steady: u8,
        quiet: u8,
        floor: f32,
        /// The note being written down came from the audio input (not from a pad or a key).
        sung: bool,
        open: bool,
        // The phrase.
        pub phrase: [Note; NOTES],
        pub heard: usize,
        pub clock: f32,
        silent: f32,
        answered: bool,
        // The answer.
        pub answer: [Note; NOTES],
        pub said: usize,
        pub at: f32,
        next: usize,
        pub speaking: bool,
        deaf: f32,
        // Settings.
        key: i32,
        mode: usize,
        wait: f32,
        octave: f32,
        transpose: f32,
        tone: f32,
        space: f32,
        rng: Rng,
        /// 0: your voice (the pads and keys). 1: Duet's.
        voices: [Voice; 2],
        room: Room,
    }

    impl Duet {
        /// Not for the audio thread: it allocates the room.
        pub fn new(sr: f32) -> Self {
            let mut d = Self { sr, every: 4, sum: 0.0, count: 0, ring: [0.0; RING], write: 0, since: 0, level: 0.0, hears: 0.0, candidate: 0.0, steady: 0, quiet: 0, floor: 0.0, sung: false, open: false, phrase: [Note::default(); NOTES], heard: 0, clock: 0.0, silent: 0.0, answered: false, answer: [Note::default(); NOTES], said: 0, at: 0.0, next: 0, speaking: false, deaf: 0.0, key: 45, mode: 1, wait: 0.8, octave: 0.0, transpose: 0.0, tone: 0.5, space: 0.4, rng: Rng(0x2468_ACE1), voices: [Voice::default(); 2], room: Room::new(sr) };
            d.set_rate(sr);
            d
        }

        pub fn set_rate(&mut self, sr: f32) {
            self.sr = sr;
            self.every = ((sr / 12_000.0 + 0.5) as u32).max(1);
            self.room.set_rate(sr);
            self.ring = [0.0; RING];
        }

        pub fn set(&mut self, key: u8, mode: usize, wait: f32, octave: f32, transpose: f32) {
            self.key = key as i32;
            self.mode = mode.min(4);
            self.wait = wait.clamp(0.1, 5.0);
            self.octave = octave;
            self.transpose = transpose;
        }

        /// 0 waiting, 1 listening (a phrase is being written down), 2 answering.
        pub fn state(&self) -> usize {
            if self.speaking { 2 } else if self.heard > 0 && !self.answered { 1 } else { 0 }
        }

        pub fn publish(&self, out: &[AtomicF32]) {
            for (base, notes) in [(0, &self.phrase), (NOTES * 3, &self.answer)] {
                for (i, n) in notes.iter().enumerate() {
                    out[base + i * 3].set(n.start);
                    out[base + i * 3 + 1].set(n.len);
                    out[base + i * 3 + 2].set(n.pitch);
                }
            }
            let tail = [self.heard as f32, self.said as f32, self.clock, self.at, self.state() as f32, self.level, self.hears];
            for (slot, v) in out[NOTES * 6..].iter().zip(tail) {
                slot.set(v);
            }
        }

        /// The pitch in the ring now, as a note number, or 0 when there is no clear one. The YIN method: for
        /// every period, how different the signal is from itself that much later, each divided by the average
        /// so far; the first period where that dips under 0.15 (else the deepest dip, if under 0.3) is the pitch.
        fn pitch(&self) -> f32 {
            let mut x = [0.0f32; RING];
            for (i, v) in x.iter_mut().enumerate() {
                *v = self.ring[(self.write + i) % RING];
            }
            let mut d = [1.0f32; TAU_MAX + 2];
            let mut running = 0.0;
            for tau in 1..=TAU_MAX + 1 {
                let mut sum = 0.0;
                for j in 0..WINDOW {
                    let e = x[j] - x[j + tau];
                    sum += e * e;
                }
                running += sum;
                d[tau] = if running > 1.0e-12 { sum * tau as f32 / running } else { 1.0 };
            }
            let mut best = 0;
            let mut tau = TAU_MIN;
            while tau <= TAU_MAX {
                if d[tau] < 0.15 {
                    while tau < TAU_MAX && d[tau + 1] < d[tau] {
                        tau += 1;
                    }
                    best = tau;
                    break;
                }
                tau += 1;
            }
            if best == 0 {
                let deepest = (TAU_MIN..=TAU_MAX).fold(TAU_MIN, |b, t| if d[t] < d[b] { t } else { b });
                if d[deepest] >= 0.3 {
                    return 0.0;
                }
                best = deepest;
            }
            // Between the samples: the bottom of the parabola through the dip and its neighbours.
            let (a, b, c) = (d[best - 1], d[best], d[best + 1]);
            let bend = a - 2.0 * b + c;
            let period = best as f32 + if bend > 1.0e-9 { clamp(0.5 * (a - c) / bend, -0.5, 0.5) } else { 0.0 };
            let hz = self.sr / self.every as f32 / period;
            69.0 + 12.0 * libm::logf(hz / 440.0) / core::f32::consts::LN_2
        }

        /// A note of your phrase begins.
        fn begin(&mut self, pitch: f32, level: f32, sung: bool) {
            self.end();
            if self.speaking {
                // You cut in: it stops to listen.
                self.speaking = false;
                self.voices[1].hold = 0.0;
                self.answered = true;
            }
            if self.answered || self.heard == 0 {
                self.heard = 0;
                self.clock = 0.0;
                self.answered = false;
            }
            if self.heard == NOTES {
                return;
            }
            self.phrase[self.heard] = Note { start: self.clock, len: 0.0, pitch, level };
            self.heard += 1;
            self.open = true;
            self.sung = sung;
            self.floor = level;
            self.silent = 0.0;
        }

        /// The note being written down ends (a note shorter than 40 ms is dropped: a click, not a note).
        fn end(&mut self) {
            if !self.open {
                return;
            }
            self.open = false;
            let n = &mut self.phrase[self.heard - 1];
            n.len = self.clock - n.start;
            if n.len < 0.04 {
                self.heard -= 1;
            }
            self.silent = 0.0;
        }

        fn degree(&self, note: i32) -> i32 {
            let rel = note - self.key;
            let pc = rel.rem_euclid(12);
            let nearest = (0..7).fold(0, |b, i| if (SCALE[i] - pc).abs() < (SCALE[b] - pc).abs() { i } else { b });
            rel.div_euclid(12) * 7 + nearest as i32
        }

        fn from_degree(&self, degree: i32) -> i32 {
            self.key + 12 * degree.div_euclid(7) + SCALE[degree.rem_euclid(7) as usize]
        }

        /// Make the answer from the phrase and begin to say it.
        pub fn reply(&mut self) {
            self.end();
            self.answered = true;
            if self.heard == 0 {
                return;
            }
            let n = self.heard;
            let last = self.phrase[n - 1];
            let length = last.start + last.len;
            let first = self.phrase[0].pitch.round() as i32;
            for i in 0..n {
                let from = self.phrase[i];
                let note = from.pitch.round() as i32;
                let (mut start, mut pitch) = (from.start, note);
                match self.mode {
                    1 => pitch = self.from_degree(self.degree(note) + 2),
                    2 => pitch = 2 * first - note,
                    3 => start = length - (from.start + from.len),
                    4 if i > 0 && i + 1 < n => {
                        let step = [-1, 1, 0, 1, -1, 2, -2, 0][(self.rng.next_u32() % 8) as usize];
                        pitch = self.from_degree(self.degree(note) + step);
                    }
                    _ => {}
                }
                let at = if self.mode == 3 { n - 1 - i } else { i };
                self.answer[at] = Note { start, len: from.len, pitch: clamp(pitch as f32 + 12.0 * self.octave, 12.0, 120.0), level: from.level };
            }
            self.said = n;
            self.speak();
        }

        /// Say the answer it has (again).
        pub fn speak(&mut self) {
            if self.said == 0 {
                return;
            }
            self.end();
            self.answered = true;
            self.speaking = true;
            self.at = 0.0;
            self.next = 0;
        }

        /// The audio input: a block of it, at the engine's rate. Nothing is heard while it is answering, nor
        /// for a quarter of a second after.
        pub fn listen(&mut self, block: &[f32]) {
            let release = libm::expf(-1.0 / (0.02 * self.sr));
            for x in block {
                self.level = fabs(*x).max(self.level * release);
                self.sum += *x;
                self.count += 1;
                if self.count >= self.every {
                    self.ring[self.write] = self.sum / self.every as f32;
                    self.write = (self.write + 1) % RING;
                    self.sum = 0.0;
                    self.count = 0;
                    self.since += 1;
                    if self.since >= HOP {
                        self.since = 0;
                        self.frame();
                    }
                }
            }
            if block.is_empty() {
                self.level = 0.0;
                self.hears = 0.0;
                if self.open && self.sung {
                    self.end();
                }
            }
        }

        /// One look at the input: is there a note, and is it the one being written down?
        fn frame(&mut self) {
            if self.speaking || self.deaf > 0.0 {
                self.hears = 0.0;
                self.steady = 0;
                return;
            }
            let pitch = if self.level > GATE { self.pitch() } else { 0.0 };
            self.hears = pitch;
            let writing = self.open && self.sung;
            if pitch > 0.0 {
                self.quiet = 0;
                let same = writing && fabs(pitch - self.phrase[self.heard - 1].pitch) < 0.7;
                if same {
                    // The same note still: its pitch is the average of what was heard, its level the loudest.
                    let note = &mut self.phrase[self.heard - 1];
                    note.pitch += (pitch - note.pitch) * 0.15;
                    note.level = note.level.max(self.level);
                    self.steady = 0;
                    // Struck again: the level had fallen and is back up.
                    self.floor = self.floor.min(self.level);
                    if self.level > self.floor * 2.5 && self.clock - note.start > 0.08 {
                        self.begin(pitch, self.level, true);
                    }
                } else {
                    // A new pitch must be heard twice running before it counts.
                    if self.steady > 0 && fabs(pitch - self.candidate) < 0.7 {
                        self.steady += 1;
                    } else {
                        self.candidate = pitch;
                        self.steady = 1;
                    }
                    // Not over a note you are holding on the pads or keys.
                    if self.steady >= 2 && (writing || !self.open) {
                        self.steady = 0;
                        self.begin(pitch, self.level, true);
                    }
                }
            } else {
                self.steady = 0;
                self.quiet = self.quiet.saturating_add(1);
                if self.quiet >= 3 && writing {
                    self.end();
                }
            }
        }

        /// Once a block: time passes; after `wait` seconds of quiet it answers.
        fn tick(&mut self, dt: f32) {
            self.deaf = (self.deaf - dt).max(0.0);
            if self.heard > 0 && !self.answered {
                self.clock += dt;
                if self.open {
                    self.phrase[self.heard - 1].len = self.clock - self.phrase[self.heard - 1].start;
                } else {
                    self.silent += dt;
                }
                if (!self.open && self.silent >= self.wait) || self.clock > 30.0 || (self.heard == NOTES && !self.open) {
                    self.reply();
                }
            }
        }
    }

    impl RoveSynth for Duet {
        /// A pad or a key: your voice plays it, and it is written down as part of your phrase.
        fn note_on(&mut self, note: u8, vel: f32) {
            let level = 0.3 + 0.6 * vel;
            self.begin(note as f32, level * 0.5, false);
            self.voices[0] = Voice { phase: self.voices[0].phase, note: note as f32, level: self.voices[0].level, want: level, hold: f32::MAX };
        }

        fn note_off(&mut self, note: u8) {
            if self.voices[0].hold == f32::MAX && self.voices[0].note == note as f32 {
                self.voices[0].hold = 0.0;
                if self.open && !self.sung {
                    self.end();
                }
            }
        }

        fn set_controls(&mut self, c: &Controls) {
            self.tone = 0.5 + 0.5 * c.joy_x;
            self.space = 0.5 + 0.5 * c.joy_y;
            if c.r1 && !c.l1 {
                self.speak();
            }
        }

        fn render(&mut self, out: &mut [f32], channels: usize) {
            let channels = channels.max(1);
            self.tick((out.len() / channels) as f32 / self.sr);
            // Your voice is plain; Duet's is brighter with Tone.
            let tilt = [2.2, 2.6 - 1.6 * self.tone];
            let partials: [[f32; 5]; 2] = core::array::from_fn(|v| core::array::from_fn(|h| 1.0 / libm::powf((h + 1) as f32, tilt[v])));
            let (rise, fall) = (1.0 - libm::expf(-1.0 / (0.006 * self.sr)), libm::expf(-1.0 / (0.09 * self.sr)));
            self.room.set_tail(0.6 + 3.0 * self.space);
            let wet = 0.08 + 0.4 * self.space;
            let step = 1.0 / self.sr;
            for frame in out.chunks_mut(channels) {
                if self.speaking {
                    while self.next < self.said && self.answer[self.next].start <= self.at {
                        let n = self.answer[self.next];
                        self.voices[1] = Voice { phase: self.voices[1].phase, note: n.pitch, level: self.voices[1].level, want: clamp(0.25 + 1.5 * n.level, 0.25, 0.85), hold: n.len * self.sr };
                        self.next += 1;
                    }
                    self.at += step;
                    if self.next >= self.said && self.voices[1].hold <= 0.0 {
                        self.speaking = false;
                        self.deaf = 0.25;
                    }
                }
                let (mut l, mut r) = (0.0, 0.0);
                for (i, v) in self.voices.iter_mut().enumerate() {
                    if v.hold > 0.0 {
                        v.level += (v.want - v.level) * rise;
                        if v.hold != f32::MAX {
                            v.hold -= 1.0;
                        }
                    } else {
                        v.level *= fall;
                        if v.level < 0.0002 {
                            v.level = 0.0;
                            continue;
                        }
                    }
                    let hz = mtof(v.note + self.transpose).min(self.sr * 0.09);
                    v.phase = wrap01(v.phase + hz / self.sr);
                    let mut s = 0.0;
                    for (h, a) in partials[i].iter().enumerate() {
                        s += a * sin01(v.phase * (h + 1) as f32);
                    }
                    let s = s * v.level * 0.6;
                    let pan = if i == 0 { 0.36 } else { 0.64 };
                    l += s * (1.0 - pan);
                    r += s * pan;
                }
                let (wl, wr) = self.room.step(l, r);
                let (l, r) = (sat(l + wl * wet), sat(r + wr * wet));
                if channels == 1 {
                    frame[0] = (l + r) * 0.5;
                } else {
                    for (ch, o) in frame.iter_mut().enumerate() {
                        *o = if ch % 2 == 0 { l } else { r };
                    }
                }
            }
            for v in self.voices.iter_mut() {
                if !(v.level.is_finite() && v.phase.is_finite() && v.note.is_finite()) {
                    *v = Voice::default();
                }
            }
            if !(self.level.is_finite() && self.clock.is_finite()) {
                self.level = 0.0;
                self.clock = 0.0;
                self.heard = 0;
                self.open = false;
            }
        }
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(DuetApp::new(ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::engine::Duet;
    use super::*;
    use super::super::szyk_kit::Controls;

    /// A voice-like tone (five partials) for `seconds` at `note`, appended to `to`, with 10 ms fades.
    fn sing(to: &mut Vec<f32>, sr: f32, note: f32, seconds: f32, level: f32) {
        let hz = 440.0 * 2f32.powf((note - 69.0) / 12.0);
        let n = (seconds * sr) as usize;
        for i in 0..n {
            let t = i as f32 / sr;
            let fade = (i as f32 / (0.01 * sr)).min(1.0).min((n - i) as f32 / (0.01 * sr));
            let s: f32 = (1..=5).map(|h| (std::f32::consts::TAU * hz * h as f32 * t).sin() / h as f32).sum();
            to.push(s * 0.5 * level * fade);
        }
    }

    fn rest(to: &mut Vec<f32>, sr: f32, seconds: f32) {
        to.extend(std::iter::repeat(0.0).take((seconds * sr) as usize));
    }

    /// Let it hear `input` (then silence) for `seconds`; returns what it played (one channel).
    fn run(d: &mut Duet, sr: f32, input: &[f32], seconds: f32) -> Vec<f32> {
        let mut out = Vec::new();
        let mut b = vec![0.0f32; 480];
        let quiet = [0.0f32; 480];
        for k in 0..(seconds * sr / 480.0) as usize {
            let chunk = input.get(k * 480..(k + 1) * 480).unwrap_or(&quiet);
            d.set_controls(&Controls::default());
            d.listen(chunk);
            d.render(&mut b, 1);
            out.extend_from_slice(&b);
        }
        out
    }

    fn rms(b: &[f32]) -> f32 {
        (b.iter().map(|s| s * s).sum::<f32>() / b.len().max(1) as f32).sqrt()
    }

    /// A3, C4, E4 then a short D4: sung with gaps and one slur.
    fn phrase(sr: f32) -> Vec<f32> {
        let mut x = Vec::new();
        rest(&mut x, sr, 0.2);
        sing(&mut x, sr, 57.0, 0.4, 0.8);
        rest(&mut x, sr, 0.1);
        sing(&mut x, sr, 60.0, 0.4, 0.8);
        sing(&mut x, sr, 64.0, 0.4, 0.6);
        rest(&mut x, sr, 0.15);
        sing(&mut x, sr, 62.0, 0.25, 0.8);
        x
    }

    #[test]
    fn it_finds_the_pitch_of_a_voice_from_low_e_to_high_b_at_any_rate() {
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            for note in [40.0f32, 45.0, 57.3, 69.0, 76.0, 83.0] {
                let mut d = Duet::new(sr);
                let mut x = Vec::new();
                sing(&mut x, sr, note, 0.3, 0.7);
                run(&mut d, sr, &x, 0.25);
                assert!((d.hears - note).abs() < 0.25, "{note} at {sr}: heard {}", d.hears);
            }
        }
        // Noise and silence are not a pitch.
        let mut d = Duet::new(48_000.0);
        let mut seed = 5u32;
        let noise: Vec<f32> = (0..24_000).map(|_| { seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (seed >> 8) as f32 / 8_388_608.0 - 1.0 }).collect();
        run(&mut d, 48_000.0, &noise, 0.4);
        assert_eq!((d.heard, d.hears), (0, 0.0), "noise is not a note");
    }

    #[test]
    fn it_writes_down_a_sung_phrase_and_answers_a_third_higher_in_the_key() {
        let sr = 48_000.0;
        let mut d = Duet::new(sr);
        d.set(45, 1, 0.6, 0.0, 0.0);
        let x = phrase(sr);
        let during = run(&mut d, sr, &x, x.len() as f32 / sr + 0.3);
        assert!(rms(&during) < 1.0e-4, "it is silent while you sing");
        assert_eq!(d.heard, 4, "four notes: {:?}", &d.phrase[..d.heard]);
        let pitches: Vec<i32> = d.phrase[..4].iter().map(|n| n.pitch.round() as i32).collect();
        assert_eq!(pitches, [57, 60, 64, 62]);
        let starts: Vec<f32> = d.phrase[..4].iter().map(|n| n.start).collect();
        for (got, want) in starts.iter().zip([0.0, 0.5, 0.9, 1.45]) {
            assert!((got - want).abs() < 0.06, "the notes begin where you began them: {starts:?}");
        }
        assert!((d.phrase[0].len - 0.4).abs() < 0.07 && (d.phrase[3].len - 0.25).abs() < 0.07, "and last as long: {:?}", &d.phrase[..4]);
        assert_eq!(d.state(), 1, "it is still listening");
        // 0.6 s of quiet: the answer, a third up in A minor.
        let answer = run(&mut d, sr, &[], 0.6);
        assert_eq!(d.state(), 2, "now it answers");
        let said: Vec<i32> = d.answer[..d.said].iter().map(|n| n.pitch as i32).collect();
        assert_eq!(said, [60, 64, 67, 65], "A C E D becomes C E G F");
        assert!(rms(&answer[14_400..]) > 0.02, "and it sounds: {}", rms(&answer[14_400..]));
        // It says it, then waits again; it did not hear itself.
        let tail = run(&mut d, sr, &[], 4.0);
        assert_eq!((d.state(), d.heard), (0, 4), "waiting again");
        assert!(rms(&tail[tail.len() - 24_000..]) < 0.002, "and quiet");
    }

    #[test]
    fn the_five_answers() {
        let sr = 48_000.0;
        let said = |mode: usize, octave: f32| {
            let mut d = Duet::new(sr);
            d.set(45, mode, 0.3, octave, 0.0);
            let x = phrase(sr);
            run(&mut d, sr, &x, x.len() as f32 / sr + 0.5);
            assert!(d.said == 4 && d.speaking, "mode {mode}");
            (d.answer, d.phrase)
        };
        let pitches = |a: &[engine::Note; NOTES]| a[..4].iter().map(|n| n.pitch as i32).collect::<Vec<_>>();
        let (echo, phrase) = said(0, 0.0);
        assert_eq!(pitches(&echo), [57, 60, 64, 62]);
        assert!(echo[..4].iter().zip(&phrase[..4]).all(|(a, p)| a.start == p.start && a.len == p.len), "an echo keeps your timing");
        assert_eq!(pitches(&said(0, 1.0).0), [69, 72, 76, 74], "Octave moves its voice");
        assert_eq!(pitches(&said(2, 0.0).0), [57, 54, 50, 52], "mirrored about the first note");
        let (back, _) = said(3, 0.0);
        assert_eq!(pitches(&back), [62, 64, 60, 57], "backwards");
        assert!(back[0].start.abs() < 1.0e-3 && back[..4].windows(2).all(|w| w[0].start < w[1].start), "and in time order: {:?}", &back[..4]);
        let vary = pitches(&said(4, 0.0).0);
        assert_eq!((vary[0], vary[3]), (57, 62), "a variation keeps the ends");
        assert!(vary.iter().all(|p| [0, 2, 3, 5, 7, 8, 10].contains(&(p - 45).rem_euclid(12))), "and stays in the key: {vary:?}");
    }

    #[test]
    fn played_notes_are_a_phrase_too_and_playing_over_the_answer_stops_it() {
        let sr = 48_000.0;
        let mut d = Duet::new(sr);
        d.set(45, 0, 0.4, 1.0, 0.0);
        d.note_on(57, 0.8);
        let own = run(&mut d, sr, &[], 0.3);
        assert!(rms(&own) > 0.02, "your own voice sounds");
        d.note_off(57);
        run(&mut d, sr, &[], 0.1);
        d.note_on(64, 0.8);
        run(&mut d, sr, &[], 0.3);
        d.note_off(64);
        assert_eq!((d.heard, d.phrase[1].pitch, d.state()), (2, 64.0, 1));
        assert!((d.phrase[1].start - 0.4).abs() < 0.02 && (d.phrase[0].len - 0.3).abs() < 0.02);
        run(&mut d, sr, &[], 0.5);
        assert!(d.speaking && d.answer[0].pitch == 69.0, "it answers an octave up");
        // You cut in.
        d.note_on(60, 0.8);
        assert!(!d.speaking && d.heard == 1, "it stops and listens to the new phrase");
        run(&mut d, sr, &[], 0.2);
        d.note_off(60);
        run(&mut d, sr, &[], 1.5);
        assert_eq!(d.answer[0].pitch, 72.0);
        run(&mut d, sr, &[], 2.0);
        // A click of the stick: again.
        d.set_controls(&Controls { r1: true, ..Default::default() });
        assert!(d.speaking, "again");
    }

    #[test]
    fn the_app_is_silent_when_opened_hears_its_source_and_a_note_sounds() {
        let bus = Arc::new(AudioBus::new());
        let input = bus.register("Hardware input");
        let mut app = DuetApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::clone(&bus));
        app.slide = None; // these tests drive the menu and its panel; the slide has its own tests
        assert_eq!(app.source.load(Ordering::Relaxed), 0, "it listens to the audio input by default");
        let mut p = app.audio_processor().unwrap();
        let mut b = vec![0.0f32; 960];
        let x = phrase(48_000.0);
        let mut peak = 0.0f32;
        for k in 0..400 {
            {
                let mut block = input.lock().unwrap();
                block.clear();
                block.extend_from_slice(x.get(k * 480..(k + 1) * 480).unwrap_or(&[0.0; 480]));
            }
            app.tick(&Input::default());
            p.process(&mut b, 2, 48_000.0);
            assert!(b.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
            if k < 170 {
                assert!(b.iter().all(|s| s.abs() < 1.0e-4), "silent until it answers (block {k})");
            }
            peak = peak.max(b.iter().fold(0.0, |m, s| m.max(s.abs())));
        }
        assert!(peak > 0.05, "it answered what came in on the bus: {peak}");
        let SlintExtra::Szyk(s) = app.slint_extra() else { panic!("the panel") };
        assert_eq!((s.kind, s.dials.len(), s.paths.len()), (15, 4, 4));
        assert!(s.kicker.contains("HARDWARE INPUT") && s.kicker.contains("THIRD") && s.kicker.contains("4 NOTES"), "{}", s.kicker);
        assert!(s.paths[1].matches('M').count() == 8 && s.paths[2].matches('M').count() == 8, "four notes above, four below");
        // L1 + click steps the source, never to its own output; a rig can set it.
        let other = bus.register("Other");
        drop(other);
        let own = bus.index_of("Duet").unwrap();
        for _ in 0..6 {
            app.tick(&Input { stick_click: true, shoulders: [true, false], ..Default::default() });
            app.tick(&Input::default());
            assert_ne!(app.source.load(Ordering::Relaxed), own);
        }
        assert!(app.set_audio_input(0, Some(2)) && !app.set_audio_input(1, None));
        assert_eq!(app.source.load(Ordering::Relaxed), 2);
        // A routed note sounds at once.
        let mut keys = crate::app::MidiKeys::default();
        keys.0[60] = 100;
        let mut app = DuetApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
        app.slide = None; // these tests drive the menu and its panel; the slide has its own tests
        let mut p = app.audio_processor().unwrap();
        app.tick(&Input::default());
        p.process(&mut b, 2, 48_000.0);
        assert!(b.iter().all(|s| *s == 0.0), "opened: nothing");
        app.tick(&Input { midi_keys: keys, ..Default::default() });
        p.process(&mut b, 2, 48_000.0);
        p.process(&mut b, 2, 48_000.0);
        assert!(b.iter().any(|s| s.abs() > 0.05), "a note sounds");
    }

    #[test]
    fn a_storm_of_input_and_controls_stays_finite_at_any_rate() {
        let mut d = Duet::new(48_000.0);
        let mut seed = 77u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        let mut out = vec![0.0f32; 512];
        let mut input = vec![0.0f32; 256];
        let mut phase = 0.0f32;
        for i in 0..3000 {
            if i % 600 == 0 {
                d.set_rate([22_050.0, 44_100.0, 96_000.0, 192_000.0, 48_000.0][i / 600]);
            }
            let (hz, loud) = (40.0 + next() * 3000.0, if next() > 0.3 { next() * 4.0 } else { 0.0 });
            for x in input.iter_mut() {
                phase = (phase + hz / 48_000.0).fract();
                *x = if next() > 0.999 { f32::MAX } else { (phase * std::f32::consts::TAU).sin() * loud };
            }
            d.set((next() * 127.0) as u8, (next() * 6.0) as usize, next() * 3.0, next() * 4.0 - 2.0, next() * 48.0 - 24.0);
            d.set_controls(&Controls { joy_x: next() * 2.0 - 1.0, joy_y: next() * 2.0 - 1.0, r1: next() > 0.9, ..Default::default() });
            if next() > 0.8 {
                d.note_on((next() * 127.0) as u8, next());
            }
            if next() > 0.8 {
                d.note_off((next() * 127.0) as u8);
            }
            d.listen(if next() > 0.1 { &input } else { &[] });
            d.render(&mut out, 2);
            assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "block {i}");
            assert!(d.heard <= NOTES && d.said <= NOTES);
        }
    }
}
