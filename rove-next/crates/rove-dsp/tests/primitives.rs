use rove_dsp::{
    envelope::{Adsr, AdsrConfig, Stage},
    filter::{StateVariable, SvfCoefficients},
    oscillator::{Oscillator, Waveform},
};

#[test]
fn oscillator_frequency_and_phase_are_exact_for_coherent_increment() {
    let mut osc = Oscillator::new(Waveform::Saw);
    assert!(osc.set_increment(1.0 / 64.0));
    for _ in 0..64 {
        assert!(osc.tick().is_finite());
    }
    assert!(osc.phase().abs() < 1e-12);
    assert!(!osc.set_increment(0.5));
    assert!(!osc.set_increment(f64::NAN));
    assert!(!osc.reset(1.0));
    assert!(!osc.set_width(0.0));
    assert!(osc.set_width(0.25));
    osc.set_waveform(Waveform::Pulse);
    for _ in 0..4096 {
        assert!(osc.tick().abs() <= 1.00001);
    }
}

fn alias_energy(signal: &[f64], fundamental: usize) -> f64 {
    let n = signal.len();
    let mut energy = 0.0;
    for bin in 1..n / 2 {
        if bin % fundamental == 0 {
            continue;
        }
        let mut re = 0.0;
        let mut im = 0.0;
        for (i, sample) in signal.iter().enumerate() {
            let angle = core::f64::consts::TAU * (bin * i) as f64 / n as f64;
            re += sample * angle.cos();
            im += sample * angle.sin();
        }
        energy += re * re + im * im;
    }
    energy / (n * n) as f64
}

#[test]
fn polyblep_reduces_nonharmonic_energy_relative_to_naive_saw() {
    let n = 256;
    let fundamental = 47;
    let increment = fundamental as f64 / n as f64;
    let mut osc = Oscillator::new(Waveform::Saw);
    assert!(osc.set_increment(increment));
    let mut corrected = Vec::new();
    let mut naive = Vec::new();
    for _ in 0..n {
        naive.push(2.0 * osc.phase() - 1.0);
        corrected.push(f64::from(osc.tick()));
    }
    assert!(alias_energy(&corrected, fundamental) < 0.5 * alias_energy(&naive, fundamental));
}

#[test]
fn adsr_reaches_each_stage_at_exact_sample_count() {
    let mut env = Adsr::new(AdsrConfig {
        attack: 4,
        decay: 2,
        sustain: 0.5,
        release: 2,
    })
    .expect("config");
    assert_eq!(env.stage(), Stage::Idle);
    env.note_on();
    let values = core::array::from_fn::<_, 8, _>(|_| env.tick());
    assert_eq!(values, [0.25, 0.5, 0.75, 1.0, 0.75, 0.5, 0.5, 0.5]);
    assert_eq!(env.stage(), Stage::Sustain);
    env.note_off();
    assert!((env.tick() - 0.25).abs() < 1e-7);
    env.note_off();
    assert!(env.tick().abs() < 1e-7);
    assert_eq!(env.stage(), Stage::Idle);
}

#[test]
fn adsr_zero_stages_and_retrigger_are_defined() {
    let config = AdsrConfig {
        attack: 0,
        decay: 0,
        sustain: 0.3,
        release: 0,
    };
    let mut env = Adsr::new(config).expect("config");
    env.note_on();
    assert!((env.tick() - 0.3).abs() < 1e-7);
    env.note_off();
    assert!(env.tick().abs() < 1e-7);
    assert!(Adsr::new(AdsrConfig {
        sustain: f32::NAN,
        ..config
    })
    .is_none());

    let mut env = Adsr::new(AdsrConfig {
        attack: 4,
        release: 4,
        ..config
    })
    .expect("config");
    env.note_on();
    assert!((env.tick() - 0.25).abs() < 1e-7);
    env.note_off();
    let released = env.tick();
    env.note_on();
    let next = env.tick();
    assert!(next > released && next < 0.5);
}

#[test]
fn svf_impulse_matches_analytic_reference_and_dc_response() {
    let c = SvfCoefficients::new(1.0, 1.0).expect("coefficients");
    let mut filter = StateVariable::new(c);
    let first = filter.tick(1.0);
    for v in [first.low, first.band, first.high] {
        assert!((v - 1.0 / 3.0).abs() < 1e-6);
    }
    let second = filter.tick(0.0);
    assert!((second.low - 2.0 / 3.0).abs() < 1e-6);
    assert!(second.band.abs() < 1e-6);
    assert!((second.high + 2.0 / 3.0).abs() < 1e-6);
    filter.reset();
    let mut last = filter.tick(1.0);
    for _ in 0..1024 {
        last = filter.tick(1.0);
    }
    assert!((last.low - 1.0).abs() < 1e-6);
    assert!(last.band.abs() < 1e-6);
    assert!(last.high.abs() < 1e-6);
}

#[test]
fn svf_extreme_coefficients_and_nonfinite_input_remain_finite() {
    assert!(SvfCoefficients::new(f64::NAN, 1.0).is_none());
    assert!(SvfCoefficients::new(1.0, 0.0).is_none());
    for rate in [44100.0_f64, 48000.0, 96000.0] {
        for cutoff in [20.0_f64, 1000.0, 20000.0] {
            let g = (core::f64::consts::PI * cutoff / rate).tan();
            for damping in [0.1, 1.0, 4.0] {
                let mut filter =
                    StateVariable::new(SvfCoefficients::new(g, damping).expect("coefficients"));
                for i in 0..8192 {
                    let x = if i == 0 { 1.0 } else { f32::NAN };
                    let out = filter.tick(x);
                    assert!(out.low.is_finite());
                    assert!(out.band.is_finite());
                    assert!(out.high.is_finite());
                }
            }
        }
    }
}
