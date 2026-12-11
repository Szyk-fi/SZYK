//! Synth Host: a chooser and mixer for synth apps, with modulation between them.
//!
//! Nothing here makes sound of its own. Each of four slots listens to one published audio output (any synth app: Atlas,
//! Plaits, Braids, Dexed, a cartridge...) the way Warps listens to its carrier: reading a source on the bus takes it
//! out of the Mixer's direct path (see `audio_bus::ReaderScope`), so the host's mix is what you hear, and leaving a slot
//! empty gives the app its own channel back. The host mixes the slots (level, constant-power pan, mute) into the
//! "Synth Host" output.
//!
//! Cross-modulation rides the existing `ModBus`, so it reaches every app in the system and nothing is hardwired:
//! each slot publishes a level follower ("Synth Host: Slot N Env"), the host publishes two LFOs, and four routes each
//! take any modulation source to any modulation input with an amount. Patch a slot's follower into another synth's
//! Timbre and the first synth plays the second. Slot levels are themselves inputs, so any source can duck or swell a slot.
//!
//! Playing: notes still go to each synth through the note bus ("Plays" pickers, pads, MIDI); the host does not
//! re-route notes. Its state is not saved between runs yet.
use crate::app::{App, Input};
use crate::audio::AudioProcessor;
use crate::audio_bus::{cycle_live, AudioBus, NO_SOURCE};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::modbus::{CableOut, ModBus};
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use crate::util::AtomicF32;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const SLOTS: usize = 4;
const LFOS: usize = 2;
const ROUTES: usize = 4;

/// Rows on screen, in order: four per slot, two LFO rates, three per route.
const ROW_COUNT: usize = SLOTS * 4 + LFOS + ROUTES * 3;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    Source(usize),
    Level(usize),
    Pan(usize),
    Mute(usize),
    Lfo(usize),
    From(usize),
    To(usize),
    Amount(usize),
}

fn row(n: usize) -> Row {
    if n < SLOTS * 4 {
        let s = n / 4;
        return [Row::Source(s), Row::Level(s), Row::Pan(s), Row::Mute(s)][n % 4];
    }
    let n = n - SLOTS * 4;
    if n < LFOS {
        return Row::Lfo(n);
    }
    let n = n - LFOS;
    let r = (n / 3).min(ROUTES - 1);
    [Row::From(r), Row::To(r), Row::Amount(r)][n % 3]
}

/// LFO rate from its 0..1 dial: 0.05 Hz to 20 Hz, exponential, because a rate is heard in ratios.
fn lfo_hz(dial: f32) -> f32 {
    0.05 * 400f32.powf(dial.clamp(0.0, 1.0))
}

struct Params {
    source: [AtomicUsize; SLOTS],
    level: [AtomicF32; SLOTS],
    pan: [AtomicF32; SLOTS],
    mute: [AtomicBool; SLOTS],
    /// Modulation arriving on "Synth Host: Slot N Level" (added to the dial).
    ext_level: Vec<Arc<AtomicF32>>,
    lfo: [AtomicF32; LFOS],
    from: [AtomicUsize; ROUTES],
    to: [AtomicUsize; ROUTES],
    amount: [AtomicF32; ROUTES],
    env_out: [Option<usize>; SLOTS],
    lfo_out: [Option<usize>; LFOS],
}

pub struct SynthHost {
    params: Arc<Params>,
    audio_bus: Arc<AudioBus>,
    modbus: Arc<ModBus>,
    own: Arc<Mutex<Vec<f32>>>,
    selected: usize,
}

impl SynthHost {
    pub fn new(modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>) -> Self {
        let params = Params {
            source: std::array::from_fn(|_| AtomicUsize::new(NO_SOURCE)),
            level: std::array::from_fn(|_| AtomicF32::new(0.8)),
            pan: std::array::from_fn(|_| AtomicF32::new(0.5)),
            mute: std::array::from_fn(|_| AtomicBool::new(false)),
            ext_level: (0..SLOTS).map(|i| modbus.register(format!("Synth Host: Slot {} Level", i + 1))).collect(),
            lfo: [AtomicF32::new(0.4), AtomicF32::new(0.6)],
            from: std::array::from_fn(|_| AtomicUsize::new(NO_SOURCE)),
            to: std::array::from_fn(|_| AtomicUsize::new(NO_SOURCE)),
            amount: std::array::from_fn(|_| AtomicF32::new(0.5)),
            env_out: std::array::from_fn(|i| modbus.declare_source("", &format!("Synth Host: Slot {} Env", i + 1))),
            lfo_out: std::array::from_fn(|i| modbus.declare_source("", &format!("Synth Host: LFO {}", i + 1))),
        };
        let own = audio_bus.register("Synth Host");
        Self { params: Arc::new(params), audio_bus, modbus, own, selected: 0 }
    }

    fn name_of_target(&self, t: usize) -> String {
        if t == NO_SOURCE {
            return "none".into();
        }
        match self.modbus.names().get(t) {
            Some(n) if !n.is_empty() => n.clone(),
            _ => "none".into(),
        }
    }

    fn name_of_source(&self, s: usize) -> String {
        if s == NO_SOURCE {
            return "none".into();
        }
        match self.modbus.source_names().get(s) {
            Some(n) if !n.is_empty() => n.clone(),
            _ => "none".into(),
        }
    }

    /// (label, value) of every row; the Slint list shows exactly this.
    fn rows(&self) -> Vec<(String, String)> {
        let p = &self.params;
        (0..ROW_COUNT)
            .map(|n| match row(n) {
                Row::Source(s) => (format!("S{} Source", s + 1), self.audio_bus.source_name(p.source[s].load(Ordering::Relaxed))),
                Row::Level(s) => (format!("S{} Level", s + 1), format!("{:.0}%", p.level[s].get() * 100.0)),
                Row::Pan(s) => (format!("S{} Pan", s + 1), pan_text(p.pan[s].get())),
                Row::Mute(s) => (format!("S{} Mute", s + 1), if p.mute[s].load(Ordering::Relaxed) { "MUTED" } else { "ON" }.into()),
                Row::Lfo(l) => (format!("LFO {} Rate", l + 1), format!("{:.2} Hz", lfo_hz(p.lfo[l].get()))),
                Row::From(r) => (format!("R{} From", r + 1), self.name_of_source(p.from[r].load(Ordering::Relaxed))),
                Row::To(r) => (format!("R{} To", r + 1), self.name_of_target(p.to[r].load(Ordering::Relaxed))),
                Row::Amount(r) => (format!("R{} Amount", r + 1), format!("{:+.0}%", p.amount[r].get() * 100.0)),
            })
            .collect()
    }

    fn adjust(&mut self, n: usize, step: i32) {
        let p = &self.params;
        let nudge = |v: &AtomicF32, lo: f32, hi: f32| v.set((v.get() + step as f32 * 0.01).clamp(lo, hi));
        match row(n) {
            Row::Source(s) => {
                let cur = p.source[s].load(Ordering::Relaxed);
                p.source[s].store(self.audio_bus.cycle_excluding(cur, step, &self.own), Ordering::Relaxed);
            }
            Row::Level(s) => nudge(&p.level[s], 0.0, 1.0),
            Row::Pan(s) => nudge(&p.pan[s], 0.0, 1.0),
            // Up is muted, down is on: a direction rather than a flip, so a stepped push can be put back exactly.
            Row::Mute(s) => p.mute[s].store(step > 0, Ordering::Relaxed),
            Row::Lfo(l) => nudge(&p.lfo[l], 0.0, 1.0),
            Row::From(r) => {
                let live: Vec<bool> = self.modbus.source_names().iter().map(|n| !n.is_empty()).collect();
                p.from[r].store(cycle_live(p.from[r].load(Ordering::Relaxed), step, &live), Ordering::Relaxed);
            }
            Row::To(r) => {
                let live: Vec<bool> = self.modbus.names().iter().map(|n| !n.is_empty()).collect();
                p.to[r].store(cycle_live(p.to[r].load(Ordering::Relaxed), step, &live), Ordering::Relaxed);
            }
            Row::Amount(r) => nudge(&p.amount[r], -1.0, 1.0),
        }
    }
}

fn pan_text(p: f32) -> String {
    let v = ((p - 0.5) * 200.0).round() as i32;
    match v {
        0 => "C".into(),
        v if v < 0 => format!("L{}", -v),
        v => format!("R{v}"),
    }
}

impl App for SynthHost {
    fn tick(&mut self, input: &Input) {
        if input.navigation_steps != 0 {
            self.selected = (self.selected as i32 + input.navigation_steps).rem_euclid(ROW_COUNT as i32) as usize;
        }
        if input.knob1 != 0 {
            self.selected = (self.selected as i32 + input.knob1).rem_euclid(ROW_COUNT as i32) as usize;
        }
        if input.knob2 != 0 {
            self.adjust(self.selected, input.knob2);
        }
        if input.knob2_press || input.knob1_press {
            if let Row::Mute(s) = row(self.selected) {
                let now = self.params.mute[s].load(Ordering::Relaxed);
                self.params.mute[s].store(!now, Ordering::Relaxed);
            }
        }
    }

    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        use crate::app::RowShape;
        let p = &self.params;
        (0..ROW_COUNT)
            .map(|n| match row(n) {
                Row::Source(_) | Row::From(_) | Row::To(_) => RowShape::Plain,
                Row::Level(s) => RowShape::Slider(p.level[s].get()),
                Row::Pan(s) => RowShape::Slider(p.pan[s].get()),
                Row::Mute(s) => RowShape::Toggle(p.mute[s].load(Ordering::Relaxed)),
                Row::Lfo(l) => RowShape::Slider(p.lfo[l].get()),
                Row::Amount(r) => RowShape::slider(p.amount[r].get(), -1.0, 1.0),
            })
            .collect()
    }

    fn slint_selected(&self) -> usize {
        self.selected
    }

    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows().into_iter().map(|(a, b)| (a, b, false)).collect()
    }

    /// The host keeps running as long as any slot listens to something: that is what keeps the synths awake behind it.
    fn needs_background_audio(&self) -> bool {
        self.params.source.iter().any(|s| s.load(Ordering::Relaxed) != NO_SOURCE)
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(HostDsp {
            params: Arc::clone(&self.params),
            audio_bus: Arc::clone(&self.audio_bus),
            modbus: Arc::clone(&self.modbus),
            own: Arc::clone(&self.own),
            env: [0.0; SLOTS],
            phase: [0.0; LFOS],
            cables: (0..ROUTES).map(|_| CableOut::default()).collect(),
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        let bg = Rgb565::new(0, 0, 0);
        let ink = Rgb565::new(28, 56, 28);
        let dim = Rgb565::new(10, 20, 10);
        let accent = Rgb565::new(7, 52, 31);
        Rectangle::new(Point::zero(), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(bg)).draw(fb).ok();
        Text::new("SYNTH HOST", Point::new(12, 28), MonoTextStyle::new(&SPLEEN_16X32, accent)).draw(fb).ok();
        let rows = self.rows();
        // Show a window of nine rows around the selection: the whole list is 30 long.
        let first = self.selected.saturating_sub(4).min(ROW_COUNT - 9);
        for (i, (label, value)) in rows.iter().enumerate().skip(first).take(9) {
            let y = 62 + (i - first) as i32 * 30;
            let c = if i == self.selected { accent } else { ink };
            if i == self.selected {
                Rectangle::new(Point::new(8, y - 14), Size::new(WIDTH as u32 - 16, 22)).into_styled(PrimitiveStyle::with_stroke(dim, 1)).draw(fb).ok();
            }
            Text::new(label, Point::new(16, y), MonoTextStyle::new(&SPLEEN_6X12, c)).draw(fb).ok();
            let v: String = value.chars().take(44).collect();
            Text::new(&v, Point::new(190, y), MonoTextStyle::new(&SPLEEN_6X12, c)).draw(fb).ok();
        }
    }
}

struct HostDsp {
    params: Arc<Params>,
    audio_bus: Arc<AudioBus>,
    modbus: Arc<ModBus>,
    own: Arc<Mutex<Vec<f32>>>,
    env: [f32; SLOTS],
    phase: [f32; LFOS],
    cables: Vec<CableOut>,
}

impl AudioProcessor for HostDsp {
    fn process(&mut self, out: &mut [f32], channels: usize, sr: f32) {
        out.fill(0.0);
        if channels == 0 || !sr.is_finite() || sr <= 0.0 {
            return;
        }
        let frames = out.len() / channels;
        let p = &self.params;
        let attack = 1.0 - (-1.0 / (0.005 * sr)).exp();
        let release = 1.0 - (-1.0 / (0.120 * sr)).exp();
        for s in 0..SLOTS {
            let src = p.source[s].load(Ordering::Relaxed);
            let level = if p.mute[s].load(Ordering::Relaxed) { 0.0 } else { (p.level[s].get() + p.ext_level[s].get()).clamp(0.0, 1.0) };
            let angle = p.pan[s].get().clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
            let (gl, gr) = (angle.cos() * level, angle.sin() * level);
            let mut env = self.env[s];
            if src != NO_SOURCE {
                if let Some(buf) = self.audio_bus.get(src) {
                    if let Ok(b) = buf.try_lock() {
                        for (f, x) in b.iter().take(frames).enumerate() {
                            let (l, r) = (x * gl, x * gr);
                            let frame = &mut out[f * channels..(f + 1) * channels];
                            if channels == 1 {
                                frame[0] += (l + r) * 0.5;
                            } else {
                                frame[0] += l;
                                frame[1] += r;
                            }
                            // The follower tracks what the slot contributes to the mix, so muting a slot also quiets what it modulates.
                            let a = (l.abs() + r.abs()) * 0.5;
                            env += (a - env) * if a > env { attack } else { release };
                        }
                    }
                }
            } else {
                env += (0.0 - env) * release * frames as f32;
                env = env.max(0.0);
            }
            self.env[s] = env;
            if let Some(i) = p.env_out[s] {
                // A synth's peak is well under 1, so lift the follower to use the modulation range.
                self.modbus.set_source(i, (env * 3.0).clamp(0.0, 1.0));
            }
        }
        for l in 0..LFOS {
            let hz = lfo_hz(p.lfo[l].get());
            self.phase[l] = (self.phase[l] + hz * frames as f32 / sr).fract();
            if let Some(i) = p.lfo_out[l] {
                self.modbus.set_source(i, 0.5 + 0.5 * (self.phase[l] * std::f32::consts::TAU).sin());
            }
        }
        for r in 0..ROUTES {
            let from = p.from[r].load(Ordering::Relaxed);
            let to = p.to[r].load(Ordering::Relaxed);
            if from == NO_SOURCE || to == NO_SOURCE {
                self.cables[r].release();
                continue;
            }
            let v = self.modbus.read_source(from) * p.amount[r].get();
            self.cables[r].write(&self.modbus, to + 1, v);
        }
        for x in out.iter_mut() {
            *x = x.clamp(-1.0, 1.0);
        }
        if let Ok(mut b) = self.own.try_lock() {
            b.clear();
            let cap = b.capacity().min(frames);
            for frame in out.chunks(channels).take(cap) {
                b.push(frame.iter().sum::<f32>() / frame.len() as f32);
            }
        }
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(SynthHost::new(ctx.get(), ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig() -> (SynthHost, Arc<ModBus>, Arc<AudioBus>, Arc<Mutex<Vec<f32>>>, usize) {
        let modbus = Arc::new(ModBus::new());
        let bus = Arc::new(AudioBus::new());
        let voice = bus.register("Test Voice");
        let host = SynthHost::new(Arc::clone(&modbus), Arc::clone(&bus));
        let idx = bus.index_of("Test Voice").unwrap();
        (host, modbus, bus, voice, idx)
    }
    fn feed(voice: &Arc<Mutex<Vec<f32>>>, frames: usize, v: f32) {
        let mut b = voice.lock().unwrap();
        b.clear();
        b.extend(std::iter::repeat(v).take(frames));
    }
    fn run(dsp: &mut Box<dyn AudioProcessor>, voice: &Arc<Mutex<Vec<f32>>>, v: f32, blocks: usize) -> Vec<f32> {
        let mut out = vec![0.0; 256];
        for _ in 0..blocks {
            feed(voice, 128, v);
            dsp.process(&mut out, 2, 48000.0);
        }
        out
    }

    #[test]
    fn a_slot_mixes_its_source_with_level_pan_and_mute() {
        let (mut host, _m, _bus, voice, idx) = rig();
        host.params.source[0].store(idx, Ordering::Relaxed);
        let mut dsp = host.audio_processor().unwrap();
        host.params.level[0].set(1.0);
        host.params.pan[0].set(0.0);
        let out = run(&mut dsp, &voice, 0.5, 2);
        assert!((out[0] - 0.5).abs() < 1e-4 && out[1].abs() < 1e-4, "hard left: {} {}", out[0], out[1]);
        host.params.pan[0].set(0.5);
        let out = run(&mut dsp, &voice, 0.5, 2);
        assert!((out[0] - out[1]).abs() < 1e-4 && (out[0] - 0.5 * std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3, "centre is -3 dB per side");
        host.params.mute[0].store(true, Ordering::Relaxed);
        assert!(run(&mut dsp, &voice, 0.5, 2).iter().all(|x| *x == 0.0));
        assert!(host.needs_background_audio());
    }

    #[test]
    fn an_empty_host_is_silent_and_does_not_keep_the_synths_awake() {
        let (mut host, _m, _b, _v, _i) = rig();
        assert!(!host.needs_background_audio());
        let mut dsp = host.audio_processor().unwrap();
        let mut out = vec![1.0; 256];
        dsp.process(&mut out, 2, 48000.0);
        assert!(out.iter().all(|x| *x == 0.0));
    }

    #[test]
    fn a_slots_follower_modulates_another_apps_input() {
        let (mut host, modbus, _bus, voice, idx) = rig();
        // Another synth's input the follower will drive.
        let target = modbus.register("Other Synth: Timbre");
        let t_idx = modbus.names().iter().position(|n| n == "Other Synth: Timbre").unwrap();
        let env_idx = modbus.source_names().iter().position(|n| n == "Synth Host: Slot 1 Env").unwrap();
        host.params.source[0].store(idx, Ordering::Relaxed);
        host.params.from[0].store(env_idx, Ordering::Relaxed);
        host.params.to[0].store(t_idx, Ordering::Relaxed);
        host.params.amount[0].set(1.0);
        let mut dsp = host.audio_processor().unwrap();
        run(&mut dsp, &voice, 0.0, 4);
        run(&mut dsp, &voice, 0.8, 6);
        let loud = target.get();
        assert!(loud > 0.3, "a loud slot opens the target: {loud}");
        run(&mut dsp, &voice, 0.0, 400);
        assert!(target.get() < loud * 0.2, "and it closes again when the slot falls silent: {}", target.get());
        // A route with no source lets go of the target entirely.
        host.params.from[0].store(NO_SOURCE, Ordering::Relaxed);
        run(&mut dsp, &voice, 0.8, 2);
        assert!(target.get().abs() < 1e-4);
    }

    #[test]
    fn lfos_publish_and_the_rows_are_all_reachable_and_editable() {
        let (mut host, modbus, _bus, _v, _i) = rig();
        let mut dsp = host.audio_processor().unwrap();
        let mut out = vec![0.0; 256];
        let lfo = modbus.source_names().iter().position(|n| n == "Synth Host: LFO 1").unwrap();
        let mut seen = vec![];
        for _ in 0..4000 {
            dsp.process(&mut out, 2, 48000.0);
            seen.push(modbus.peek_source(lfo));
        }
        let (lo, hi) = seen.iter().fold((1f32, 0f32), |(l, h), v| (l.min(*v), h.max(*v)));
        assert!(lo < 0.1 && hi > 0.9, "the LFO swings the whole range: {lo}..{hi}");
        assert_eq!(host.rows().len(), ROW_COUNT);
        for n in 0..ROW_COUNT {
            host.adjust(n, 1);
            host.adjust(n, 1);
        }
        host.params.level[0].set(0.8);
        host.adjust(1, 1);
        assert_eq!(host.rows()[1].1, "81%", "one 1% step up from 80%");
        host.adjust(1, -1);
        assert_eq!(host.rows()[1].1, "80%", "and one step back is exact");
    }
}
