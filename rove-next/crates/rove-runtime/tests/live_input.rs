//! The device's audio input reaches the apps switched to it, and only those.
use rove_runtime::{
    app_host::{Error, Host},
    builtins,
    cartridge::Cartridge,
    cartridge_store::Store,
    registry::Registry,
};
use rove_sdk::TARGET;
use std::{fs, path::PathBuf};

struct Fixture {
    path: PathBuf,
    registry: Registry,
    store: Store,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("rove-live-input-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir(&path).expect("directory");
        let registry = builtins::registry().expect("registry");
        let store = Store::open(&path).expect("store");
        for text in [
            include_str!("../../../cartridges/reference_poly.roveapp"),
            include_str!("../../../cartridges/adsr.roveapp"),
            include_str!("../../../cartridges/stereo_delay.roveapp"),
        ] {
            store
                .install(
                    &registry,
                    &Cartridge::decode(&registry, text).expect("package"),
                )
                .expect("install");
        }
        Self {
            path,
            registry,
            store,
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// A 220 Hz tone at -12 dB, as a guitar into the line input might be.
fn tone(block: usize, n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let t = (block * n + i) as f32 / TARGET.sample_rate as f32;
            0.25 * (std::f32::consts::TAU * 220.0 * t).sin()
        })
        .collect()
}

fn peak(host: &mut Host, blocks: usize) -> f32 {
    let n = TARGET.max_frames;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    let mut peak = 0.0f32;
    for b in 0..blocks {
        let input = tone(b, n);
        host.render_with_input(&mut l, &mut r, &input, &input)
            .expect("render");
        peak = l.iter().chain(&r).fold(peak, |p, s| {
            assert!(s.is_finite());
            p.max(s.abs())
        });
    }
    peak
}

#[test]
fn an_effect_on_live_input_plays_the_input_and_one_without_it_stays_silent() {
    let f = Fixture::new("effect");
    let mut host = Host::new().expect("host");
    let delay = host
        .launch(&f.registry, &f.store, "stereo_delay", 1)
        .expect("delay");
    assert!(peak(&mut host, 40) < 1e-6, "no input routed yet");
    host.live_input(delay, true).expect("live input");
    assert_eq!(host.live_inputs().collect::<Vec<_>>(), [delay]);
    assert!(
        peak(&mut host, 40) > 0.05,
        "the input is heard through the effect"
    );
    host.live_input(delay, false).expect("off");
    // Let the delay's tail ring out, then nothing new comes in.
    peak(&mut host, 2000);
    assert!(peak(&mut host, 40) < 1e-4);
}

#[test]
fn only_apps_that_take_audio_accept_the_input() {
    let f = Fixture::new("refuse");
    let mut host = Host::new().expect("host");
    let synth = host
        .launch(&f.registry, &f.store, "reference_poly", 1)
        .expect("synth");
    let env = host.launch(&f.registry, &f.store, "adsr", 1).expect("env");
    assert!(matches!(
        host.live_input(synth, true),
        Err(Error::InvalidPatch)
    ));
    assert!(matches!(
        host.live_input(env, true),
        Err(Error::InvalidPatch)
    ));
    assert!(matches!(
        host.live_input(99, true),
        Err(Error::UnknownInstance)
    ));
    assert_eq!(host.live_inputs().count(), 0);
}

#[test]
fn a_mismatched_or_bad_input_block_is_refused_or_cleaned() {
    let f = Fixture::new("blocks");
    let mut host = Host::new().expect("host");
    let delay = host
        .launch(&f.registry, &f.store, "stereo_delay", 1)
        .expect("delay");
    host.live_input(delay, true).expect("live input");
    let n = TARGET.max_frames;
    let (mut l, mut r) = (vec![1.0; n], vec![1.0; n]);
    let short = vec![0.0; n - 1];
    assert!(matches!(
        host.render_with_input(&mut l, &mut r, &short, &short),
        Err(Error::InvalidBlock)
    ));
    assert!(
        l.iter().chain(&r).all(|s| *s == 0.0),
        "refused block is silent"
    );
    let bad = vec![f32::NAN; n];
    host.render_with_input(&mut l, &mut r, &bad, &bad)
        .expect("render");
    assert!(l.iter().chain(&r).all(|s| s.is_finite()));
}

#[test]
fn a_bypassed_pedal_passes_its_input_through_untouched() {
    let f = Fixture::new("bypass");
    let mut host = Host::new().expect("host");
    let delay = host
        .launch(&f.registry, &f.store, "stereo_delay", 1)
        .expect("delay");
    let synth = host
        .launch(&f.registry, &f.store, "reference_poly", 1)
        .expect("synth");
    host.live_input(delay, true).expect("live input");
    host.bypass(delay, true).expect("bypass");
    assert!(host.bypassed(delay));
    let n = TARGET.max_frames;
    let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
    for b in 0..20 {
        let input = tone(b, n);
        host.render_with_input(&mut l, &mut r, &input, &input)
            .expect("render");
        for (out, inp) in l.iter().zip(&input) {
            assert!(
                (out - inp).abs() < 1e-3,
                "bypass changed the signal: {out} vs {inp}"
            );
        }
    }
    assert!(matches!(host.bypass(synth, true), Err(Error::InvalidPatch)));
    host.bypass(delay, false).expect("engage");
    assert!(!host.bypassed(delay));
}
