use super::*;
use std::f32::consts::TAU;

const SR: f32 = 48_000.0;
const BLOCK: usize = 480;

fn rms(v: &[f32]) -> f32 {
    (v.iter().map(|s| s * s).sum::<f32>() / v.len().max(1) as f32).sqrt()
}

fn bin(x: &[f32], hz: f32) -> f32 {
    let w = TAU as f64 * hz as f64 / SR as f64;
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (i, v) in x.iter().enumerate() {
        re += *v as f64 * (w * i as f64).cos();
        im += *v as f64 * (w * i as f64).sin();
    }
    (2.0 * (re * re + im * im).sqrt() / x.len() as f64) as f32
}

/// A tone mix with weight at every part of the spectrum.
fn mix(n: usize) -> f32 {
    let t = n as f32 / SR;
    0.2 * (TAU * 110.0 * t).sin() + 0.2 * (TAU * 1000.0 * t).sin() + 0.15 * (TAU * 6000.0 * t).sin()
}

struct Rig {
    app: PatinaApp,
    feed: Arc<Mutex<Vec<f32>>>,
    proc: Box<dyn AudioProcessor>,
    modbus: Arc<ModBus>,
    t: usize,
}

fn rig() -> Rig {
    let modbus = Arc::new(ModBus::new());
    let bus = Arc::new(AudioBus::new());
    let feed = bus.register("Test Input");
    let mut app = PatinaApp::new(Arc::clone(&modbus), Arc::new(MixerBus::new()), Arc::clone(&bus));
    assert!(app.set_audio_input(0, bus.index_of("Test Input")));
    let proc = app.audio_processor().unwrap();
    Rig { app, feed, proc, modbus, t: 0 }
}

impl Rig {
    /// `blocks` blocks of the tone mix (or silence); returns the output, the published bus block of each and the input.
    fn run_with(&mut self, blocks: usize, input: &Input, signal: bool) -> (Vec<f32>, Vec<f32>) {
        self.app.tick(input);
        let (mut out, mut inp) = (vec![], vec![]);
        let mut buf = vec![0.0f32; BLOCK * 2];
        for _ in 0..blocks {
            let block: Vec<f32> = (0..BLOCK).map(|i| if signal { mix(self.t + i) } else { 0.0 }).collect();
            *self.feed.lock().unwrap() = block.clone();
            self.t += BLOCK;
            self.proc.process(&mut buf, 2, SR);
            out.extend(buf.chunks(2).map(|f| f[0]));
            inp.extend(block);
        }
        (out, inp)
    }
    fn run(&mut self, blocks: usize) -> (Vec<f32>, Vec<f32>) {
        self.run_with(blocks, &Input::default(), true)
    }
    fn set(&self, param: usize, v: f32) {
        self.app.params.set(param, v);
    }
    fn bus_block(&self) -> Vec<f32> {
        self.app.bus_out.lock().unwrap().clone()
    }
}

fn dpad(steps: i32, change: i32) -> Input {
    Input { navigation_steps: steps, nav_x: change, knob2: change, ..Default::default() }
}

fn pad(i: usize) -> Input {
    Input { grid: std::array::from_fn(|k| k == i), ..Default::default() }
}

#[test]
fn amount_zero_passes_the_input_through_bit_for_bit_for_every_character() {
    for ch in 0..NCH {
        let mut r = rig();
        r.set(P_WEAR, ch as f32);
        r.set(P_AGE, 100.0);
        r.set(P_AMOUNT, 0.0);
        let (out, inp) = r.run(40);
        assert!(out.iter().zip(&inp).all(|(a, b)| a == b), "{} at amount 0 is not the dry signal", CHARS[ch].name);
        let bus = r.bus_block();
        assert!(bus.iter().zip(&inp[inp.len() - BLOCK..]).all(|(a, b)| a == b), "{}: the bus carries the dry signal too", CHARS[ch].name);
    }
}

#[test]
fn amount_one_hundred_changes_the_sound_for_every_character() {
    for ch in 0..NCH {
        let mut r = rig();
        r.set(P_WEAR, ch as f32);
        r.set(P_AGE, 100.0);
        let (out, inp) = r.run(60);
        let n = out.len();
        let d: Vec<f32> = (n / 2..n).map(|i| out[i] - inp[i - BASE_DELAY]).collect();
        assert!(rms(&d) > 0.01, "{} at amount 100 differs from dry by only {}", CHARS[ch].name, rms(&d));
    }
}

#[test]
fn the_dry_and_wet_are_aligned_so_a_half_mix_has_no_comb() {
    // With the gentlest character the 1 kHz tone keeps its level at any mix: no notch from a misaligned dry path.
    for amount in [25.0f32, 50.0, 75.0, 100.0] {
        let mut r = rig();
        r.set(P_WEAR, 0.0);
        r.set(P_AGE, 0.0);
        r.set(P_NOISE, 0.0);
        r.set(P_AMOUNT, amount);
        let (out, inp) = r.run(60);
        let h = out.len() / 2;
        let (a, b) = (bin(&out[h..], 1000.0), bin(&inp[h..], 1000.0));
        assert!((a / b - 1.0).abs() < 0.15, "amount {amount}: 1 kHz at {} of the input", a / b);
    }
}

#[test]
fn it_is_silent_with_nothing_patched_for_every_character_and_loud_enough_with_a_tone() {
    for ch in 0..NCH {
        let mut r = rig();
        r.set(P_WEAR, ch as f32);
        r.set(P_AGE, 100.0);
        r.set(P_NOISE, 200.0);
        let (out, _) = r.run_with(100, &Input::default(), false);
        assert!(out.iter().all(|v| v.abs() < 1.0e-6), "{} plays by itself", CHARS[ch].name);
    }
    // With no source chosen at all, the hardware input (silent here) is what it reads: still silent.
    let modbus = Arc::new(ModBus::new());
    let bus = Arc::new(AudioBus::new());
    let mut app = PatinaApp::new(modbus, Arc::new(MixerBus::new()), bus);
    assert_eq!(app.audio_input_source(0), Some(None), "nothing patched");
    let mut p = app.audio_processor().unwrap();
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..50 {
        p.process(&mut buf, 2, SR);
    }
    assert!(buf.iter().all(|v| *v == 0.0));
    // A tone at the test tone's level (220 Hz, 0.25) comes out loud on every character.
    for ch in 0..NCH {
        let mut r = rig();
        r.set(P_WEAR, ch as f32);
        let mut buf = vec![0.0f32; BLOCK * 2];
        let mut peak = 0.0f32;
        for b in 0..100 {
            *r.feed.lock().unwrap() = (0..BLOCK).map(|i| 0.25 * (TAU * 220.0 * (b * BLOCK + i) as f32 / SR).sin()).collect();
            r.proc.process(&mut buf, 2, SR);
            if b > 50 {
                peak = peak.max(buf.iter().fold(0.0f32, |m, v| m.max(v.abs())));
            }
        }
        assert!(peak > 0.02, "{} on the test tone: peak {peak}", CHARS[ch].name);
    }
}

#[test]
fn pads_pick_the_wear_from_the_bottom_left_up_and_a_page_adds_sixteen() {
    let mut r = rig();
    r.app.tick(&pad(12));
    assert_eq!(r.app.params.get(P_WEAR), 0.0, "bottom-left is the gentlest");
    r.app.tick(&Input::default());
    r.app.tick(&pad(15));
    assert_eq!(r.app.params.get(P_WEAR), 3.0);
    r.app.tick(&Input::default());
    r.app.tick(&pad(8));
    assert_eq!(r.app.params.get(P_WEAR), 4.0, "up a row");
    r.app.tick(&Input::default());
    r.app.tick(&pad(3));
    assert_eq!(r.app.params.get(P_WEAR), 15.0, "top-right of the first page");
    r.app.tick(&Input::default());
    r.set(P_PAGE, 2.0);
    r.app.tick(&pad(12));
    assert_eq!(r.app.params.get(P_WEAR), 16.0);
    r.app.tick(&Input::default());
    r.set(P_PAGE, 3.0);
    r.app.tick(&pad(3));
    assert_eq!(r.app.params.get(P_WEAR), 16.0, "past the fortieth there is nothing to pick");
    r.app.tick(&Input::default());
    r.app.tick(&pad(12));
    assert_eq!(r.app.params.get(P_WEAR), 32.0);
    // L1 and a pad picks the one to morph to; a held pad picks once.
    r.app.tick(&Input::default());
    r.app.tick(&Input { shoulders: [true, false], ..pad(13) });
    assert_eq!(r.app.params.get(P_TO), 33.0);
    assert_eq!(r.app.params.get(P_WEAR), 32.0);
    r.app.params.set(P_WEAR, 5.0);
    r.app.tick(&Input { shoulders: [true, false], ..pad(13) });
    assert_eq!(r.app.params.get(P_WEAR), 5.0, "a pad held down does not pick again");
}

#[test]
fn the_dpad_picks_changes_and_resets_and_l1_moves_age() {
    let mut r = rig();
    assert_eq!(r.app.slint_rows().len(), ROWS);
    let first = r.app.slint_selected();
    r.app.tick(&dpad(1, 0));
    assert_eq!(r.app.slint_selected(), first + 1);
    r.app.tick(&dpad(-(ROWS as i32), 0));
    assert_eq!(r.app.slint_selected(), first + 1, "it wraps");
    // On Wear: right steps the character; stepping past the end of a page turns the page.
    r.app.row = 1;
    r.app.tick(&dpad(0, 1));
    assert_eq!(r.app.params.get(P_WEAR), 5.0);
    r.app.params.set(P_WEAR, 15.0);
    r.app.tick(&dpad(0, 1));
    assert_eq!((r.app.params.get(P_WEAR), r.app.params.get(P_PAGE)), (16.0, 2.0));
    // SELECT puts it back.
    r.app.tick(&Input { knob1_press: true, ..Default::default() });
    assert_eq!(r.app.params.get(P_WEAR), 4.0);
    // L1 and left / right move AGE whichever row is selected.
    r.app.row = 4;
    let (age, noise) = (r.app.params.get(P_AGE), r.app.params.get(P_NOISE));
    r.app.tick(&Input { shoulders: [true, false], nav_x: 2, knob2: 2, ..Default::default() });
    assert_eq!(r.app.params.get(P_AGE), age + 10.0);
    assert_eq!(r.app.params.get(P_NOISE), noise);
    // R1 opens the menu and the same keys work there; pads do nothing in it.
    r.app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    assert!(matches!(r.app.slint_extra(), SlintExtra::None));
    r.app.params.set(P_WEAR, 4.0);
    r.app.tick(&pad(12));
    assert_eq!(r.app.params.get(P_WEAR), 4.0);
}

#[test]
fn the_panel_shows_four_cards_one_lit_and_says_when_nothing_is_patched() {
    let mut r = rig();
    r.run(10);
    let SlintExtra::Szyk(s) = r.app.slint_extra() else { panic!("the panel") };
    assert_eq!((s.kind, s.dials.len()), (20, 4));
    assert_eq!(s.dials.iter().filter(|d| d.lit).count(), 1);
    assert_eq!(s.labels[1], CHARS[4].name);
    assert!(s.labels[2].contains("BANK 1"), "{}", s.labels[2]);
    assert!(s.kicker.contains("TEST INPUT"), "{}", s.kicker);
    assert!(s.paths.len() == 4 && s.paths.iter().all(|p| !p.is_empty()));
    // Every row can be the lit card.
    for row in 0..ROWS {
        r.app.row = row;
        let SlintExtra::Szyk(s) = r.app.slint_extra() else { panic!("the panel") };
        let lit: Vec<&str> = s.dials.iter().filter(|d| d.lit).map(|d| d.setting.as_str()).collect();
        assert_eq!(lit, [r.app.slint_rows()[row].0.as_str()]);
    }
    let modbus = Arc::new(ModBus::new());
    let mut bare = PatinaApp::new(modbus, Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
    let SlintExtra::Szyk(s) = bare.slint_extra() else { panic!("the panel") };
    assert!(s.labels[2].contains("NO INPUT PATCHED: PICK TEST TONE AS THE SOURCE TO HEAR IT"), "{}", s.labels[2]);
    assert!(s.kicker.contains("PICK TEST TONE"));
    // No word the device has no part for.
    for t in [s.kicker.clone(), s.hint.clone(), bare.hint()].into_iter().chain(s.labels.clone()).chain(s.dials.iter().map(|d| d.label.clone())) {
        assert!(!t.to_lowercase().contains("knob"), "{t}");
    }
}

#[test]
fn the_panel_moves_with_the_sound() {
    let mut r = rig();
    let SlintExtra::Szyk(before) = r.app.slint_extra() else { panic!() };
    r.run(120);
    let SlintExtra::Szyk(after) = r.app.slint_extra() else { panic!() };
    assert!(after.level > 0.05 && after.status_on, "level {} on {}", after.level, after.status_on);
    assert_ne!(before.paths[1], after.paths[1], "the reels turn while it plays");
    assert_ne!(before.paths[2], after.paths[2], "the needle moves");
    assert_ne!(before.paths[3], after.paths[3], "the trace fills");
}

#[test]
fn morph_crossfades_between_two_characters() {
    let level_at = |morph: f32| {
        let mut r = rig();
        r.set(P_WEAR, 10.0); // PHONE: no treble
        r.set(P_TO, 0.0); // STUDIO: all of it
        r.set(P_AGE, 0.0);
        r.set(P_NOISE, 0.0);
        r.set(P_MORPH, morph);
        let (out, _) = r.run(80);
        bin(&out[out.len() / 2..], 6000.0)
    };
    let (a, mid, b) = (level_at(0.0), level_at(50.0), level_at(100.0));
    assert!(a < mid && mid < b, "6 kHz grows as it morphs: {a} {mid} {b}");
    assert!(a < 0.02 && b > 0.12, "the ends are the two characters: {a} {b}");
}

#[test]
fn the_same_settings_give_the_same_sound_and_a_hand_over_the_sensor_ages_it() {
    let go = |hand: f32, age: f32| {
        let mut r = rig();
        r.set(P_WEAR, 8.0);
        r.set(P_AGE, age);
        r.run_with(60, &Input { hands: [hand, 0.0], ..Default::default() }, true).0
    };
    let (a, b) = (go(0.0, 40.0), go(0.0, 40.0));
    assert!(a.iter().zip(&b).all(|(x, y)| x == y), "deterministic");
    let (aged, set) = (go(1.0, 0.0), go(0.0, 100.0));
    assert!(aged.iter().zip(&set).all(|(x, y)| x == y), "a full hand is the same as AGE 100");
    assert!(a.iter().zip(&set).any(|(x, y)| x != y));
}

#[test]
fn the_jacks_move_amount_and_age() {
    let mut r = rig();
    r.set(P_WEAR, 9.0);
    r.app.amount_cv.set(-1.0);
    let (out, inp) = r.run(40);
    assert!(out.iter().zip(&inp).skip(BLOCK * 20).all(|(a, b)| a == b), "a jack that pulls AMOUNT to zero is the dry signal");
    r.app.amount_cv.set(0.0);
    let (out, inp) = r.run(40);
    assert!(out.iter().zip(&inp).skip(BLOCK * 20).any(|(a, b)| (a - b).abs() > 0.01), "and back to wet");
}

#[test]
fn settings_are_saved_and_restored() {
    let mut r = rig();
    r.set(P_WEAR, 22.0);
    r.set(P_AGE, 80.0);
    r.set(P_TO, 31.0);
    r.set(P_MORPH, 45.0);
    let saved = r.app.instance_params();
    let mut other = rig();
    other.app.restore_params(&saved);
    assert_eq!(other.app.slint_rows()[1..], r.app.slint_rows()[1..]);
    assert_eq!(other.app.params.get(P_WEAR), 22.0);
}

#[test]
fn the_output_stays_finite_when_the_source_misbehaves() {
    let mut r = rig();
    r.set(P_WEAR, 39.0);
    r.set(P_AGE, 100.0);
    let mut buf = vec![0.0f32; BLOCK * 2];
    for bad in [f32::NAN, f32::INFINITY, 1.0e30, -1.0e30] {
        *r.feed.lock().unwrap() = vec![bad; BLOCK];
        r.proc.process(&mut buf, 2, SR);
        assert!(buf.iter().all(|v| v.is_finite() && v.abs() <= 6.0));
    }
    r.proc.process(&mut buf, 2, f32::NAN);
    r.proc.process(&mut [], 2, SR);
    r.proc.process(&mut buf[..3], 0, SR);
}

#[test]
fn the_audio_input_row_is_the_only_input_and_only_port_zero_answers() {
    let mut r = rig();
    assert!(!r.app.set_audio_input(1, None));
    assert_eq!(r.app.audio_input_source(1), None);
    assert!(r.app.audio_input_source(0).unwrap().is_some());
    assert!(r.app.needs_background_audio());
    r.app.reset_row(0);
    assert_eq!(r.app.audio_input_source(0), Some(None));
    assert!(!r.app.needs_background_audio());
}
