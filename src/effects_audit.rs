//! Registry-wide effect audit: every effect app is fed a noise burst and a sine, at its default settings and at every
//! factory preset, with a cable from a test source and with none, and must make sound: a peak above a floor, finite
//! samples, no stuck DC, and an output that differs from the one a muted input gives. An effect with no input patched
//! must say so on screen and still be audible (its own source or the test tone), never mysteriously silent.
//! `EFFECTS_AUDIT_PRINT=1 cargo test --release effects_audit -- --nocapture` prints the table the report quotes.

use crate::app::{App, Input};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::instances::tests::TURN;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::registry::manifest_contract_tests::test_context;
use crate::registry::Registry;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

const FRAMES: usize = 512;
const SR: f32 = 48_000.0;
/// An effect's output peak must clear this with a 0.3-peak test signal in.
const AUDIBLE: f32 = 0.002;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Sig { Noise, Sine, Muted }

pub(crate) struct Rig {
    pub(crate) apps: Vec<(String, Box<dyn App>)>,
    pub(crate) ids: Vec<String>,
    procs: Vec<Box<dyn AudioProcessor>>,
    pub(crate) bus: Arc<AudioBus>,
    src: Arc<Mutex<Vec<f32>>>,
    pub(crate) src_index: usize,
    buf: Vec<f32>,
    phase: f32,
    seed: u32,
}

#[derive(Default, Clone, Debug)]
pub(crate) struct Out { pub(crate) peak: f32, pub(crate) dc: f32, pub(crate) finite: bool, pub(crate) energy: f64, pub(crate) sample: Vec<f32> }

impl Rig {
    pub(crate) fn new() -> Self {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| m.id != "oc").collect();
        let ctx = test_context(Arc::new(ModBus::new()));
        let bus = ctx.get::<AudioBus>();
        let _ = ctx.get::<MixerBus>();
        let src = bus.register("Audit Source");
        let src_index = bus.index_of("Audit Source").expect("the test source is on the bus");
        let registry = Rc::new(Registry::new(ctx));
        let mut apps = registry.build(&manifests);
        let procs = apps.iter_mut().map(|(n, a)| a.audio_processor().unwrap_or_else(|| panic!("{n}: no processor"))).collect();
        let ids = manifests.iter().map(|m| m.id.clone()).collect();
        Self { apps, ids, procs, bus, src, src_index, buf: vec![0.0; FRAMES * 2], phase: 0.0, seed: 12345 }
    }

    pub(crate) fn block(&mut self, sig: Sig) {
        let mut v = self.src.lock().unwrap();
        v.clear();
        for _ in 0..FRAMES {
            let s = match sig {
                Sig::Muted => 0.0,
                Sig::Sine => { self.phase = (self.phase + 220.0 / SR).fract(); 0.3 * (self.phase * std::f32::consts::TAU).sin() }
                Sig::Noise => { self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223); 0.3 * ((self.seed >> 8) as f32 / 8_388_608.0 - 1.0) }
            };
            v.push(s);
        }
    }

    /// `n` blocks with `sig` on the test source; app `i` is on screen when `screen`, and gets `input` each 8th block.
    pub(crate) fn run(&mut self, i: usize, n: usize, sig: Sig, screen: bool, input: Option<&Input>) -> Out {
        self.run_with(i, n, sig, n / 2, |b, app| { if let (true, Some(inp), 0) = (screen, input, b % 8) { app.tick(inp); } })
    }

    /// `n` blocks with `sig` on the test source; `act(block, app)` runs before each block (a pad press, a note, a tick), and
    /// the output counts from block `from` on.
    pub(crate) fn run_with(&mut self, i: usize, n: usize, sig: Sig, from: usize, mut act: impl FnMut(usize, &mut dyn App)) -> Out {
        let mut o = Out { finite: true, ..Out::default() };
        let mut count = 0usize;
        for b in 0..n {
            self.block(sig);
            act(b, self.apps[i].1.as_mut());
            for (_, a) in self.apps.iter_mut() { a.background_tick(); }
            for (j, p) in self.procs.iter_mut().enumerate() {
                self.buf.fill(0.0);
                p.process(&mut self.buf, 2, SR);
                if j == i {
                    o.finite &= self.buf.iter().all(|s| s.is_finite());
                    if b >= from {
                        for s in self.buf.iter() {
                            o.peak = o.peak.max(s.abs());
                            o.dc += *s;
                            o.energy += (*s as f64) * (*s as f64);
                            count += 1;
                        }
                        if o.sample.len() < 4096 { o.sample.extend_from_slice(&self.buf[..64]); }
                    }
                }
            }
        }
        o.dc = if count > 0 { o.dc / count as f32 } else { 0.0 };
        o
    }
}

fn print_on() -> bool { std::env::var("EFFECTS_AUDIT_PRINT").is_ok() }

/// The apps that process another app's audio and say so in their manifest. (Master compares the two mixes on the
/// Mixer's own output and has no input to patch; Duet, Pomplemouse and Tuner listen but are not effects.)
fn is_effect(m: &crate::manifest::AppManifest) -> bool { m.category == "effect" && m.audio_in }

fn manifests() -> Vec<crate::manifest::AppManifest> {
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
    crate::manifest::discover(dir).into_iter().filter(|m| m.id != "oc").collect()
}

/// Patches the test source into every audio input the app has.
fn patch_all(rig: &mut Rig, i: usize) -> usize {
    let idx = rig.src_index;
    (0..4).filter(|p| rig.apps[i].1.set_audio_input(*p, Some(idx))).count()
}

/// Why this output is not a good effect output, if it is not.
fn problem(o: &Out) -> Option<String> {
    if !o.finite { return Some("not finite".into()); }
    if o.peak < AUDIBLE { return Some(format!("silent (peak {:.5})", o.peak)); }
    if o.peak > 8.0 { return Some(format!("runaway (peak {:.2})", o.peak)); }
    if o.dc.abs() > 0.05 { return Some(format!("stuck DC {:.4}", o.dc)); }
    None
}

fn differs(a: &Out, b: &Out) -> bool {
    a.sample.iter().zip(b.sample.iter()).any(|(x, y)| (x - y).abs() > 1e-4) || (a.peak - b.peak).abs() > 1e-3
}

#[test]
fn every_effect_with_a_cable_makes_finite_sound_from_noise_and_a_sine_that_a_muted_input_does_not() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let ms = manifests();
    let mut rig = Rig::new();
    let (mut bad, mut checked) = (Vec::new(), Vec::new());
    for (i, m) in ms.iter().enumerate() {
        if !is_effect(m) { continue; }
        rig.apps[i].1.on_enter();
        let ports = patch_all(&mut rig, i);
        if ports == 0 { bad.push(format!("{}: the manifest says it takes audio but no port answers", m.id)); continue; }
        let hold = Input::default();
        let noise = rig.run(i, 80, Sig::Noise, true, Some(&hold));
        let sine = rig.run(i, 80, Sig::Sine, true, Some(&hold));
        let muted = rig.run(i, 80, Sig::Muted, true, Some(&hold));
        for (what, o) in [("noise", &noise), ("sine", &sine)] {
            if let Some(why) = problem(o) { bad.push(format!("{}: {what} in, {why}", m.id)); }
            if !differs(o, &muted) { bad.push(format!("{}: {what} in sounds the same as a muted input (peak {:.4} / {:.4})", m.id, o.peak, muted.peak)); }
        }
        if print_on() { eprintln!("EFX {:<12} ports {ports} noise {:.4} sine {:.4} muted {:.4} dc {:+.5}", m.id, noise.peak, sine.peak, muted.peak, noise.dc); }
        checked.push(m.id.clone());
        rig.apps[i].1.on_exit();
    }
    assert!(bad.is_empty(), "effects with a cable:\n{}", bad.join("\n"));
    assert!(checked.len() >= 15, "only {} effects checked: {checked:?}", checked.len());
}

#[test]
fn an_effect_opened_with_nothing_patched_says_so_and_the_test_tone_makes_it_sound() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let ms = manifests();
    let mut rig = Rig::new();
    let tone = rig.bus.index_of(crate::audio_bus::TEST_TONE).expect("the test tone is a source on the bus");
    let (mut bad, mut checked) = (Vec::new(), Vec::new());
    for (i, m) in ms.iter().enumerate() {
        if !is_effect(m) { continue; }
        // Opening it: nothing patched, so the screen says so (and, as the rule for every app says, it does not play by itself).
        rig.apps[i].1.on_enter();
        let toast = rig.bus.sound().toast().unwrap_or_default();
        if !toast.to_uppercase().contains("NO INPUT") { bad.push(format!("{}: opened with nothing patched and the screen does not say so (toast {toast:?})", m.id)); }
        let ports: Vec<Option<usize>> = (0..4).map_while(|p| rig.apps[i].1.audio_input_source(p)).collect();
        if ports.is_empty() || ports.iter().any(|p| p.is_some()) { bad.push(format!("{}: before any cable its inputs read {ports:?}", m.id)); }
        // Picking the test tone as the source (the source row of the app, or a cable on the Patch map) makes it sound.
        for p in 0..ports.len() { rig.apps[i].1.set_audio_input(p, Some(tone)); }
        let after: Vec<Option<usize>> = (0..4).map_while(|p| rig.apps[i].1.audio_input_source(p)).collect();
        if after.iter().any(|p| *p != Some(tone)) { bad.push(format!("{}: after picking the test tone its inputs read {after:?}", m.id)); }
        let o = rig.run(i, 80, Sig::Muted, true, Some(&Input::default()));
        if let Some(why) = problem(&o) { bad.push(format!("{}: on the test tone, {why}", m.id)); }
        if print_on() { eprintln!("EFX {:<12} test tone peak {:.4} dc {:+.5}", m.id, o.peak, o.dc); }
        rig.apps[i].1.on_exit();
        checked.push(m.id.clone());
    }
    assert!(bad.is_empty(), "effects with nothing patched:\n{}", bad.join("\n"));
    assert!(checked.len() >= 15, "only {} effects checked: {checked:?}", checked.len());
}

#[test]
fn stop_still_means_silence_for_an_effect_on_the_test_tone() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let ms = manifests();
    let mut rig = Rig::new();
    let mut bad = Vec::new();
    for (i, m) in ms.iter().enumerate() {
        if !is_effect(m) { continue; }
        rig.apps[i].1.on_enter();
        let tone = rig.bus.index_of(crate::audio_bus::TEST_TONE).expect("the test tone is on the bus");
        for p in 0..4 { rig.apps[i].1.set_audio_input(p, Some(tone)); }
        let before = rig.run(i, 60, Sig::Muted, true, Some(&Input::default()));
        rig.apps[i].1.stop_sound();
        let after = rig.run(i, 80, Sig::Muted, true, None);
        if after.peak > 1e-6 { bad.push(format!("{}: {:.6} still sounding after STOP (was {:.4})", m.id, after.peak, before.peak)); }
        rig.apps[i].1.on_exit();
    }
    assert!(bad.is_empty(), "STOP:\n{}", bad.join("\n"));
}

#[test]
fn every_factory_preset_of_every_effect_makes_sound_from_noise() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("PORTAMAX_SAVES_DIR", std::env::temp_dir().join(format!("portamax-effects-{}", std::process::id())));
    let ms = manifests();
    let mut rig = Rig::new();
    let (mut bad, mut presets, mut apps) = (Vec::new(), 0usize, 0usize);
    for (i, m) in ms.iter().enumerate() {
        if !is_effect(m) { continue; }
        rig.apps[i].1.on_enter();
        patch_all(&mut rig, i);
        let Some(mut session) = crate::presets::Session::open(&m.name, rig.apps[i].1.as_mut()) else { rig.apps[i].1.on_exit(); continue };
        let entries = session.entries(rig.apps[i].1.as_mut());
        apps += 1;
        for (n, e) in entries.iter().enumerate() {
            if !session.load(rig.apps[i].1.as_mut(), n) { continue; }
            patch_all(&mut rig, i);
            let o = rig.run(i, 60, Sig::Noise, true, Some(&Input::default()));
            presets += 1;
            if let Some(why) = problem(&o) { bad.push(format!("{} / {} / {}: {why}", m.id, e.category, e.name)); }
        }
        rig.apps[i].1.on_exit();
    }
    eprintln!("EFFECT PRESETS: {presets} presets of {apps} effects, {} problems", bad.len());
    assert!(bad.is_empty(), "presets:\n{}", bad.join("\n"));
    assert!(apps >= 4 && presets >= 20, "{presets} presets of {apps} effects");
}
