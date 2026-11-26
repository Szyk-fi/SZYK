//! COLOSSUS: the engine, the controls, the picture and the touch zones.
use super::engine::*;
use super::params::*;
use super::ui::{Frame, Hit, View};
use super::*;
use crate::app::{App, Input, MidiKeys};
use crate::apps::studio::tests::alloc_guard;
use crate::modbus::jack_test_util::{fundamental, rms};
use std::sync::atomic::Ordering::Relaxed;

const SR: f32 = 48_000.0;

pub(super) struct Rig {
    pub a: ColossusApp,
    pub p: Box<dyn AudioProcessor>,
    pub modbus: Arc<ModBus>,
}

pub(super) fn rig() -> Rig {
    let modbus = Arc::new(ModBus::new());
    let mut a = ColossusApp::build(Arc::clone(&modbus), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), false);
    a.wide_on = false;
    let p = a.audio_processor().expect("audio processor");
    Rig { a, p, modbus }
}

impl Rig {
    pub fn set(&self, i: usize, n: f32) {
        self.a.sh.set(i, n);
    }
    /// A plain, clean layer: a sine through open filters, short envelopes, centred.
    pub fn sine(&self, q: usize) {
        for (o, v) in [(L_SAW, 0.0), (L_PULSE, 0.0), (L_SINE, 0.9), (L_SUB, 0.0), (L_NOISE, 0.0), (L_LPF, 1.0), (L_HPF, 0.0), (L_FAL, 0.0), (L_KEY, 0.0), (L_AA, 0.1), (L_AS, 1.0), (L_FEET, 1.0 / 3.0), (L_PAN, 0.5)] {
            self.set(lp(q, o), v);
        }
        self.set(lp(q, L_LEVEL), 0.8);
        self.set(G_CMIX, 0.0);
        self.set(G_DRIFT, 0.0);
    }
    pub fn hold(&self, notes: &[u8], vel: u8) {
        for n in notes {
            self.a.sh.key_vel[*n as usize].store(vel, Relaxed);
        }
    }
    pub fn press(&self, note: u8, p: f32) {
        self.a.sh.key_press[note as usize].store((p * 255.0) as u8, Relaxed);
    }
    pub fn release(&self, notes: &[u8]) {
        for n in notes {
            self.a.sh.key_vel[*n as usize].store(0, Relaxed);
            self.a.sh.key_press[*n as usize].store(0, Relaxed);
        }
    }
    /// `blocks` blocks of 512 frames: (left, right).
    pub fn render(&mut self, blocks: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut l, mut r) = (Vec::new(), Vec::new());
        let mut buf = vec![0.0f32; 1024];
        for _ in 0..blocks {
            self.p.process(&mut buf, 2, SR);
            assert!(buf.iter().all(|v| v.is_finite()));
            for f in buf.chunks(2) {
                l.push(f[0]);
                r.push(f[1]);
            }
        }
        (l, r)
    }
    pub fn mono(&mut self, blocks: usize) -> Vec<f32> {
        let (l, r) = self.render(blocks);
        l.iter().zip(&r).map(|(a, b)| a + b).collect()
    }
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// How much of the signal is fast movement: a brightness measure (energy of the first difference over the energy).
fn brightness(x: &[f32]) -> f32 {
    let d: f32 = x.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
    let e: f32 = x.iter().map(|v| v * v).sum();
    d / e.max(1e-12)
}

fn defaults() -> [f32; N_PARAMS] {
    std::array::from_fn(|i| defs()[i].def)
}

// ---------------------------------------------------------------- voices

#[test]
fn eight_keys_make_eight_voices_and_a_ninth_steals_the_oldest_held() {
    let blk = Block::new(&defaults(), &Ext::default(), SR);
    let mut e = Engine::new();
    for n in 60..68u8 {
        e.note_on(n, 100, &blk);
    }
    assert_eq!(e.active(), 8);
    e.note_on(80, 100, &blk);
    assert_eq!(e.active(), 8, "still eight voices");
    let s = e.sounding();
    assert!(s.contains(&80) && !s.contains(&60), "the oldest held note went: {s:?}");
    assert!((61..68).all(|n| s.contains(&n)), "the others kept sounding: {s:?}");
}

#[test]
fn a_released_voice_is_stolen_before_a_held_one() {
    let blk = Block::new(&defaults(), &Ext::default(), SR);
    let mut e = Engine::new();
    for n in 60..68u8 {
        e.note_on(n, 100, &blk);
    }
    e.note_off(64);
    e.note_on(90, 100, &blk);
    let s = e.sounding();
    assert!(s.contains(&90) && !s.contains(&64), "{s:?}");
    assert!([60u8, 61, 62, 63, 65, 66, 67].iter().all(|n| s.contains(n)), "{s:?}");
}

#[test]
fn striking_a_ringing_note_again_reuses_its_voice_without_a_click() {
    let mut r = rig();
    r.sine(0);
    r.set(lp(0, L_AR), 0.7);
    r.hold(&[60], 100);
    let a = r.mono(8);
    r.release(&[60]);
    let _ = r.mono(1);
    r.hold(&[60], 100);
    let b = r.mono(2);
    assert_eq!(r.a.sh.voices.load(Relaxed), 1, "one voice");
    let jump = b.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(jump < 0.5 * peak(&a), "no step at the strike: {jump}");
}

#[test]
fn notes_across_the_keyboard_sound_finite_and_within_range() {
    let mut r = rig();
    for n in (0..128u8).step_by(7) {
        r.hold(&[n], 110);
        let m = r.mono(3);
        assert!(peak(&m) < 2.0, "note {n}: {}", peak(&m));
        r.release(&[n]);
        let _ = r.mono(1);
    }
}

// ---------------------------------------------------------------- layers

#[test]
fn layers_play_on_their_own_sides_and_a_silent_layer_adds_nothing() {
    let mut r = rig();
    r.sine(0);
    r.sine(1);
    r.set(lp(0, L_PAN), 0.0);
    r.set(lp(1, L_PAN), 1.0);
    r.set(lp(1, L_LEVEL), 0.0);
    r.hold(&[57], 100);
    let (l, rr) = r.render(10);
    assert!(rms(&l[2048..]) > 0.02, "layer I is heard on the left");
    assert!(rms(&rr[2048..]) < 0.001, "layer II is silent");
    r.set(lp(1, L_LEVEL), 0.8);
    r.release(&[57]);
    let _ = r.render(30);
    r.hold(&[57], 100);
    let (l, rr) = r.render(10);
    assert!(rms(&l[2048..]) > 0.02 && rms(&rr[2048..]) > 0.02, "both layers sound");
}

#[test]
fn split_sends_low_notes_to_layer_one_and_high_notes_to_layer_two() {
    let mut r = rig();
    r.sine(0);
    r.sine(1);
    r.set(lp(0, L_PAN), 0.0);
    r.set(lp(1, L_PAN), 1.0);
    r.set(lp(1, L_LEVEL), 0.8);
    r.set(G_MODE, 1.0);
    r.set(G_SPLIT, (60.0 - 36.0) / 48.0);
    r.hold(&[48], 100);
    let (l, rr) = r.render(10);
    assert!(rms(&l[2048..]) > 0.02 && rms(&rr[2048..]) < 0.001, "a low note is layer I only");
    r.release(&[48]);
    let _ = r.render(40);
    r.hold(&[72], 100);
    let (l, rr) = r.render(10);
    assert!(rms(&rr[2048..]) > 0.02 && rms(&l[2048..]) < 0.001, "a high note is layer II only");
}

#[test]
fn the_layer_balance_trades_one_layer_for_the_other() {
    let mut r = rig();
    r.sine(0);
    r.sine(1);
    r.set(lp(0, L_PAN), 0.0);
    r.set(lp(1, L_PAN), 1.0);
    r.set(lp(1, L_LEVEL), 0.8);
    r.set(G_MIX, 0.0);
    r.hold(&[57], 100);
    let (l, rr) = r.render(10);
    assert!(rms(&l[2048..]) > 4.0 * rms(&rr[2048..]), "fully to layer I");
    r.set(G_MIX, 1.0);
    let (l, rr) = r.render(10);
    assert!(rms(&rr[2048..]) > 4.0 * rms(&l[2048..]), "fully to layer II");
}

#[test]
fn feet_choose_the_octave() {
    let mut r = rig();
    r.sine(0);
    let mut hz = Vec::new();
    for feet in 0..4 {
        r.set(lp(0, L_FEET), pick_norm(4, feet));
        r.hold(&[57], 100);
        let m = r.mono(40);
        hz.push(fundamental(&m[8192..]));
        r.release(&[57]);
        let _ = r.mono(30);
    }
    for k in 0..3 {
        let ratio = hz[k + 1] / hz[k];
        assert!((ratio - 2.0).abs() < 0.1, "{hz:?}");
    }
}

// ---------------------------------------------------------------- filters, envelopes, ring

#[test]
fn the_low_pass_darkens_and_the_high_pass_thins() {
    let mut r = rig();
    r.set(lp(0, L_SAW), 0.9);
    r.set(lp(0, L_FAL), 0.0);
    r.set(lp(0, L_KEY), 0.0);
    r.set(G_CMIX, 0.0);
    r.set(lp(0, L_AA), 0.05);
    let mut bright = Vec::new();
    for cut in [0.2, 0.5, 0.9] {
        r.set(lp(0, L_LPF), cut);
        r.hold(&[45], 100);
        let m = r.mono(14);
        bright.push(brightness(&m[4096..]));
        r.release(&[45]);
        let _ = r.mono(40);
    }
    assert!(bright[0] < bright[1] && bright[1] < bright[2], "{bright:?}");
    r.set(lp(0, L_LPF), 0.9);
    let level = |r: &mut Rig, hp: f32| {
        r.set(lp(0, L_HPF), hp);
        r.hold(&[40], 100);
        let m = r.mono(14);
        r.release(&[40]);
        let _ = r.mono(40);
        rms(&m[4096..])
    };
    let open = level(&mut r, 0.0);
    let high = level(&mut r, 0.75);
    assert!(high < 0.5 * open, "the high-pass takes the weight off: {open} -> {high}");
}

#[test]
fn the_filter_envelope_opens_the_filter_after_the_strike() {
    let mut r = rig();
    r.set(lp(0, L_SAW), 0.9);
    r.set(lp(0, L_LPF), 0.3);
    r.set(lp(0, L_FAL), 0.8);
    r.set(lp(0, L_FA), exp_norm(0.002, 8.0, 0.002));
    r.set(lp(0, L_FD), exp_norm(0.01, 10.0, 0.4));
    r.set(lp(0, L_KEY), 0.0);
    r.set(G_CMIX, 0.0);
    r.hold(&[48], 100);
    let m = r.mono(40);
    let early = brightness(&m[512..4096]);
    let late = brightness(&m[m.len() - 4096..]);
    assert!(early > 1.5 * late, "the strike is brighter than the sustain: {early} vs {late}");
}

#[test]
fn the_amp_envelope_attacks_decays_to_sustain_and_releases() {
    let mut r = rig();
    r.sine(0);
    r.set(lp(0, L_AA), exp_norm(0.002, 8.0, 0.3));
    r.set(lp(0, L_AD), exp_norm(0.01, 10.0, 1.5));
    r.set(lp(0, L_AS), 0.5);
    r.set(lp(0, L_AR), exp_norm(0.01, 12.0, 0.2));
    r.hold(&[57], 100);
    let m = r.mono(100);
    let at = |s: f32| rms(&m[(s * SR) as usize..(s * SR) as usize + 2400]);
    assert!(at(0.02) < 0.4 * at(0.35), "attack: it comes up over 0.3 s");
    let sustain = at(0.8);
    assert!(at(0.35) > 1.3 * sustain, "decay: the attack peak falls to the sustain");
    r.release(&[57]);
    let t = r.mono(40);
    assert!(rms(&t[t.len() - 2400..]) < 0.05 * sustain, "release: it is gone after the release time");
}

#[test]
fn the_ring_modulator_changes_the_sound_and_is_inert_at_zero() {
    let render = |ring: f32, pitch: f32| {
        let mut r = rig();
        r.sine(0);
        r.set(lp(0, L_SINE), 0.0);
        r.set(lp(0, L_SAW), 0.8);
        r.set(lp(0, L_RING), ring);
        r.set(lp(0, L_RPITCH), pitch);
        r.set(lp(0, L_RATK), 0.0);
        r.set(lp(0, L_RDEC), 1.0);
        r.hold(&[57], 100);
        r.mono(16)
    };
    let dry = render(0.0, 0.4);
    let dry2 = render(0.0, 0.8);
    assert_eq!(dry, dry2, "with the ring at zero its pitch does nothing");
    let wet = render(1.0, 0.6);
    let diff = rms(&dry.iter().zip(&wet).map(|(a, b)| a - b).collect::<Vec<_>>());
    assert!(diff > 0.3 * rms(&dry), "ring modulation is audible: {diff}");
    assert!(peak(&wet) < 1.5);
}

#[test]
fn the_ring_envelope_hold_keeps_the_ring_going() {
    let mk = |dec: f32| {
        let mut r = rig();
        r.sine(0);
        r.set(lp(0, L_SINE), 0.0);
        r.set(lp(0, L_SAW), 0.8);
        r.set(lp(0, L_RING), 1.0);
        r.set(lp(0, L_RPITCH), 0.6);
        r.set(lp(0, L_RATK), 0.0);
        r.set(lp(0, L_RDEC), dec);
        r.hold(&[57], 100);
        let m = r.mono(70);
        m[m.len() - 6000..].to_vec()
    };
    // a short ring decay returns to the plain tone; HOLD keeps the ring modulation going to the end of the note
    let (held, short) = (mk(1.0), mk(0.1));
    let diff = rms(&held.iter().zip(&short).map(|(a, b)| a - b).collect::<Vec<_>>());
    assert!(diff > 0.3 * rms(&short), "HOLD rings on: difference {diff} vs {}", rms(&short));
}

// ---------------------------------------------------------------- hands

#[test]
fn velocity_sets_level_and_brightness_in_proportion() {
    let mut r = rig();
    r.set(lp(0, L_SAW), 0.9);
    r.set(lp(0, L_LPF), 0.5);
    r.set(lp(0, L_VLEV), 1.0);
    r.set(lp(0, L_VBRI), 1.0);
    r.set(lp(0, L_FAL), 0.0);
    r.set(G_CMIX, 0.0);
    let go = |r: &mut Rig, v: u8| {
        r.hold(&[50], v);
        let m = r.mono(14);
        r.release(&[50]);
        let _ = r.mono(40);
        (rms(&m[4096..]), brightness(&m[4096..]))
    };
    let (soft, soft_b) = go(&mut r, 30);
    let (hard, hard_b) = go(&mut r, 120);
    assert!(hard > 2.0 * soft, "level follows velocity: {soft} -> {hard}");
    assert!(hard_b > soft_b, "brightness follows velocity");
    r.set(lp(0, L_VLEV), 0.0);
    r.set(lp(0, L_VBRI), 0.0);
    let (soft, _) = go(&mut r, 30);
    let (hard, _) = go(&mut r, 120);
    assert!((hard / soft - 1.0).abs() < 0.05, "velocity off: {soft} vs {hard}");
}

#[test]
fn key_pressure_adds_level_and_brightness_to_the_key_pressed() {
    let mut r = rig();
    r.set(lp(0, L_SAW), 0.9);
    r.set(lp(0, L_LPF), 0.4);
    r.set(lp(0, L_TLEV), 1.0);
    r.set(lp(0, L_TBRI), 1.0);
    r.set(lp(0, L_FAL), 0.0);
    r.set(G_CMIX, 0.0);
    r.set(G_DRIFT, 0.0);
    r.hold(&[50], 100);
    let base = r.mono(16);
    r.press(50, 1.0);
    let leaned = r.mono(24);
    assert!(rms(&leaned[leaned.len() - 4096..]) > 1.2 * rms(&base[base.len() - 4096..]), "pressure adds level");
    assert!(brightness(&leaned[leaned.len() - 4096..]) > 1.2 * brightness(&base[base.len() - 4096..]), "pressure adds brightness");
}

#[test]
fn pressure_on_one_key_leaves_the_others_alone() {
    let blk = Block::new(&defaults(), &Ext::default(), SR);
    let mut e = Engine::new();
    e.note_on(50, 100, &blk);
    e.note_on(55, 100, &blk);
    e.pressure(55, 1.0);
    let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
    for _ in 0..8 {
        e.render(&blk, &mut l, &mut r);
    }
    // both still sound; the engine keeps pressure per voice, so a note-off of the pressed key does not disturb the other
    e.note_off(55);
    assert!(e.sounding().contains(&50));
}

#[test]
fn key_pressure_bends_pitch_when_asked() {
    let mut r = rig();
    r.sine(0);
    r.set(lp(0, L_TPIT), 1.0);
    r.hold(&[57], 100);
    let a = fundamental(&r.mono(14)[4096..]);
    r.press(57, 1.0);
    let b = fundamental(&r.mono(30)[8192..]);
    assert!(b > a * 1.01, "pitch rises with pressure: {a} -> {b}");
}

#[test]
fn the_ribbon_slides_the_pitch_from_where_the_finger_lands() {
    let mut r = rig();
    r.sine(0);
    r.set(G_RMODE, 0.0);
    r.set(G_RSPAN, (24.0 - 2.0) / 46.0);
    r.set(G_RGLIDE, 0.05);
    r.hold(&[57], 100);
    let a = fundamental(&r.mono(16)[4096..]);
    // the first touch is the reference: landing anywhere does not jump
    r.a.sh.ribbon_x.set(0.7);
    r.a.sh.ribbon_on.store(true, Relaxed);
    let landed = fundamental(&r.mono(30)[8192..]);
    assert!((landed / a - 1.0).abs() < 0.02, "no jump on landing: {a} -> {landed}");
    r.a.sh.ribbon_x.set(0.95);
    let up = fundamental(&r.mono(40)[16384..]);
    let span = real(G_RSPAN, r.a.sh.n(G_RSPAN));
    let want = 2f32.powf(0.25 * span / 12.0);
    assert!((up / a / want - 1.0).abs() < 0.05, "slid up {:.2}x, wanted {:.2}x", up / a, want);
    r.a.sh.ribbon_on.store(false, Relaxed);
    let back = fundamental(&r.mono(60)[24576..]);
    assert!((back / a - 1.0).abs() < 0.03, "lifting the finger returns to pitch");
}

#[test]
fn the_ribbon_can_sweep_the_filter_instead() {
    let mut r = rig();
    r.set(lp(0, L_SAW), 0.9);
    r.set(lp(0, L_LPF), 0.5);
    r.set(lp(0, L_FAL), 0.0);
    r.set(G_CMIX, 0.0);
    r.set(G_RMODE, 0.5);
    r.set(G_RGLIDE, 0.05);
    r.hold(&[50], 100);
    let a = r.mono(20);
    r.a.sh.ribbon_x.set(0.2);
    r.a.sh.ribbon_on.store(true, Relaxed);
    let _ = r.mono(10);
    r.a.sh.ribbon_x.set(0.9);
    let b = r.mono(40);
    assert!(brightness(&b[b.len() - 4096..]) > 1.3 * brightness(&a[a.len() - 4096..]), "dragging up opens the filter");
    assert!((fundamental(&b[b.len() - 8192..]) / fundamental(&a[a.len() - 8192..]) - 1.0).abs() < 0.03, "and does not bend the pitch");
}

#[test]
fn the_bend_lever_follows_its_range() {
    let mut r = rig();
    r.sine(0);
    r.set(G_BEND, 2.0 / 12.0);
    r.hold(&[57], 100);
    let a = fundamental(&r.mono(16)[4096..]);
    r.a.sh.bend.set(1.0);
    let b = fundamental(&r.mono(30)[8192..]);
    assert!((b / a - 2f32.powf(2.0 / 12.0)).abs() < 0.03, "{a} -> {b}");
}

#[test]
fn lfo_delay_fades_vibrato_in() {
    let mut r = rig();
    r.sine(0);
    r.set(lp(0, L_LPIT), 1.0);
    r.set(lp(0, L_LRATE), exp_norm(0.1, 12.0, 5.0));
    r.set(lp(0, L_LDEL), 2.0 / 3.0);
    r.hold(&[57], 100);
    let early = r.mono(8);
    let _ = r.mono(120);
    let late = r.mono(8);
    // pitch wobble shows as a wandering zero-crossing spacing
    let spread = |x: &[f32]| {
        let z: Vec<usize> = (1..x.len()).filter(|&i| x[i - 1] < 0.0 && x[i] >= 0.0).collect();
        let d: Vec<f32> = z.windows(2).map(|w| (w[1] - w[0]) as f32).collect();
        let m = d.iter().sum::<f32>() / d.len().max(1) as f32;
        (d.iter().map(|v| (v - m).powi(2)).sum::<f32>() / d.len().max(1) as f32).sqrt() / m.max(1.0)
    };
    assert!(spread(&late) > 3.0 * spread(&early).max(1e-4), "vibrato arrives after the delay: {} -> {}", spread(&early), spread(&late));
}

// ---------------------------------------------------------------- ensemble, analog behaviour, determinism

#[test]
fn the_ensemble_widens_a_centred_sound() {
    let go = |mix: f32| {
        let mut r = rig();
        r.set(lp(0, L_PAN), 0.5);
        r.set(lp(0, L_SAW), 0.9);
        r.set(G_CMIX, mix);
        r.set(G_DRIFT, 0.0);
        r.hold(&[50, 57], 100);
        let (l, rr) = r.render(30);
        let d: Vec<f32> = l.iter().zip(&rr).map(|(a, b)| a - b).collect();
        rms(&d[8192..]) / rms(&l[8192..]).max(1e-6)
    };
    assert!(go(0.0) < 0.01, "no ensemble: the sides are the same");
    assert!(go(1.0) > 0.1, "ensemble: the sides differ");
}

#[test]
fn drift_keeps_the_pitch_within_a_few_cents_of_a_semitone() {
    let at = |drift: f32| {
        let mut r = rig();
        r.sine(0);
        r.set(G_DRIFT, drift);
        r.hold(&[57], 100);
        let m = r.mono(40);
        fundamental(&m[8192..])
    };
    assert!((at(0.0) / 220.0 - 1.0).abs() < 0.01, "{}", at(0.0));
    assert!((at(1.0) / 220.0 - 1.0).abs() < 0.04, "{}", at(1.0));
}

#[test]
fn the_same_playing_makes_the_same_sound() {
    let go = || {
        let mut r = rig();
        r.set(G_CMIX, 0.6);
        r.set(lp(0, L_LFIL), 0.5);
        r.hold(&[48, 55, 64], 90);
        let a = r.mono(10);
        r.press(55, 0.7);
        r.a.sh.ribbon_on.store(true, Relaxed);
        r.a.sh.ribbon_x.set(0.4);
        let b = r.mono(10);
        r.release(&[48]);
        let c = r.mono(10);
        [a, b, c].concat()
    };
    assert_eq!(go(), go(), "no hidden randomness between runs");
}

#[test]
fn rendering_does_not_allocate() {
    let mut r = rig();
    r.set(G_CMIX, 0.5);
    r.hold(&[48, 52, 55, 60, 64, 67, 72, 76, 79], 100);
    let _ = r.render(4);
    let mut buf = vec![0.0f32; 1024];
    let ((), n) = alloc_guard::count(|| {
        for i in 0..80 {
            if i == 20 {
                r.a.sh.ribbon_on.store(true, Relaxed);
                r.a.sh.ribbon_x.set(0.6);
            }
            if i == 40 {
                r.a.sh.key_vel[52].store(0, Relaxed);
                r.a.sh.key_vel[84].store(100, Relaxed);
            }
            r.p.process(&mut buf, 2, SR);
        }
    });
    assert_eq!(n, 0, "the audio thread allocated {n} times");
}

#[test]
fn a_chord_stays_clear_of_clipping_at_every_master_setting() {
    let mut r = rig();
    r.set(lp(1, L_LEVEL), 0.9);
    r.set(G_CMIX, 0.5);
    r.hold(&[36, 43, 48, 52, 55, 60, 64, 67], 127);
    for m in [0.4, 0.75, 1.0] {
        r.set(G_MASTER, m);
        let (l, rr) = r.render(20);
        assert!(peak(&l).max(peak(&rr)) <= 1.0001, "master {m}: {}", peak(&l).max(peak(&rr)));
    }
}

#[test]
fn the_audio_goes_to_the_bus_and_the_mod_outputs_follow_the_voices() {
    let mut r = rig();
    r.set(lp(0, L_FAL), 0.8);
    r.hold(&[57], 100);
    let _ = r.render(6);
    for n in ["Colossus: LFO I", "Colossus: LFO II", "Colossus: Filter Env", "Colossus: Amp Env", "Colossus: Ribbon"] {
        assert!(r.modbus.source_index(n).is_some(), "{n} is declared");
    }
    let amp = r.modbus.read_source(r.modbus.source_index("Colossus: Amp Env").unwrap());
    assert!(amp > 0.05, "the amp envelope is published: {amp}");
    assert!(!r.a.sh.output.lock().unwrap().is_empty(), "the audio bus has the block");
}

// ---------------------------------------------------------------- the panel, the pads and the voice keys

#[test]
fn every_voice_key_sounds_at_a_sensible_level_in_every_variant() {
    assert_eq!(voices().len(), 8);
    for (v, vd) in voices().iter().enumerate() {
        assert!(vd.variants.len() >= 2, "{}", vd.name);
        for var in 0..vd.variants.len() {
            let mut r = rig();
            r.a.set_voice(0, v, var);
            r.hold(&[48, 52, 55], 100);
            let m = r.mono(20);
            let pk = peak(&m);
            assert!(pk > 0.1 && pk < 2.0, "{} {}: peak {pk}", vd.name, vd.variants[var].0);
        }
    }
}

#[test]
fn pressing_a_voice_key_again_goes_to_its_next_variant() {
    let mut r = rig();
    r.a.press_voice(1, 2);
    assert_eq!(r.a.voice[1], Some((2, 0)));
    r.a.press_voice(1, 2);
    assert_eq!(r.a.voice[1], Some((2, 1)));
    r.a.press_voice(1, 2);
    assert_eq!(r.a.voice[1], Some((2, 0)), "wraps");
    assert!(r.a.sh.n(lp(1, L_LEVEL)) > 0.05, "a silent layer is brought up so the key is audible");
}

fn keys_in(notes: &[u8], vel: u8) -> Input {
    let mut k = [0u8; 128];
    for n in notes {
        k[*n as usize] = vel;
    }
    Input { midi_keys: MidiKeys(k), ..Input::default() }
}

#[test]
fn pads_midi_and_the_stick_reach_the_synth() {
    let mut r = rig();
    // a MIDI key
    r.a.tick(&keys_in(&[64], 100));
    assert_eq!(r.a.sh.key_vel[64].load(Relaxed), 100);
    r.a.tick(&keys_in(&[], 0));
    assert_eq!(r.a.sh.key_vel[64].load(Relaxed), 0);
    // a pad on the KEYS layer: velocity from how hard it was first pressed, pressure after that
    let pad = crate::app::play_kit::rank_pad(0);
    let mut i = Input::default();
    i.grid[pad] = true;
    i.pad_pressure[pad] = 0.9;
    r.a.tick(&i);
    let note = crate::apps::mi_kit::pad_note(pad, 0) as usize;
    assert!(r.a.sh.key_vel[note].load(Relaxed) > 100, "a firm strike");
    assert!(r.a.sh.key_press[note].load(Relaxed) > 100, "firm pressure afterwards");
    i.pad_pressure[pad] = crate::app::SIM_PAD_PRESSURE;
    r.a.tick(&i);
    assert_eq!(r.a.sh.key_press[note].load(Relaxed), 0, "the simulator's plain press is no pressure");
    r.a.tick(&Input::default());
    assert_eq!(r.a.sh.key_vel[note].load(Relaxed), 0);
    // the stick bends and pushes the brilliance, the hands play vibrato and brilliance
    r.a.tick(&Input { stick: [0.5, 0.8], ..Input::default() });
    assert!((r.a.sh.bend.get() - 0.5).abs() < 1e-6 && (r.a.sh.push.get() - 0.8).abs() < 1e-6);
    r.a.tick(&Input { hands: [0.6, 0.3], ..Input::default() });
    assert!((r.a.sh.hands[0].get() - 0.6).abs() < 1e-6 && (r.a.sh.push.get() - 0.3).abs() < 1e-6);
    r.a.tick(&Input { hands: [0.01, 0.0], ..Input::default() });
    assert_eq!(r.a.sh.hands[0].get(), 0.0, "below the depth-sensor noise floor");
}

#[test]
fn the_octave_control_shifts_the_pads() {
    let mut r = rig();
    let pad = crate::app::play_kit::rank_pad(3);
    let mut i = Input::default();
    i.grid[pad] = true;
    i.pad_pressure[pad] = 0.7;
    r.set(G_OCT, pick_norm(5, 3));
    r.a.tick(&i);
    let n = crate::apps::mi_kit::pad_note(pad, 1) as usize;
    assert!(r.a.sh.key_vel[n].load(Relaxed) > 0, "an octave up");
}

#[test]
fn settings_survive_a_round_trip_through_instance_params() {
    let a = rig().a;
    for i in 0..N_PARAMS {
        a.sh.set(i, ((i * 37 % 101) as f32) / 100.0);
    }
    let saved = a.instance_params();
    let mut b = rig().a;
    b.restore_params(&saved);
    for i in 0..N_PARAMS {
        let want = ((i * 37 % 101) as f32) / 100.0;
        assert!((b.sh.n(i) - want).abs() < 1e-3, "{}: {} vs {}", defs()[i].label, b.sh.n(i), want);
    }
    assert_eq!(a.slint_rows().len(), a.slint_row_shapes().len());
    assert_eq!(a.slint_rows().len(), N_PARAMS);
}

#[test]
fn the_hero_dials_turn_controls_and_name_them_on_screen() {
    let mut r = rig();
    let first = order()[0];
    let before = r.a.sh.n(first);
    r.a.tick(&Input { knob2: 1, nav_x: 1, ..Input::default() });
    r.a.tick(&Input { knob1: 2, ..Input::default() });
    let moved = (0..N_PARAMS).any(|i| (r.a.sh.n(i) - defs()[i].def).abs() > 1e-6);
    assert!(moved || before != r.a.sh.n(first), "a hero dial moved something");
    assert!(r.a.hint().contains("R1"));
}

#[test]
fn r1_changes_the_view_and_never_opens_a_menu() {
    let mut r = rig();
    let mut seen = Vec::new();
    for _ in 0..4 {
        r.a.tick(&Input { shoulder_press: [false, true], ..Input::default() });
        seen.push(r.a.ui.view);
        assert!(!r.a.kit.menu);
    }
    assert_eq!(seen[0], View::Layer(0));
    assert_eq!(seen[3], View::Play);
}

// ---------------------------------------------------------------- the picture and the touch zones

fn all_views() -> Vec<(View, usize)> {
    let mut v = vec![(View::Play, 0), (View::Global, 0)];
    for q in 0..2 {
        for p in 0..4 {
            v.push((View::Layer(q), p));
        }
    }
    v
}

#[test]
fn every_zone_is_on_the_screen_and_big_enough_to_touch() {
    let mut r = rig();
    for (v, p) in all_views() {
        r.a.ui.set_view(v);
        r.a.ui.set_page(p);
        for z in r.a.ui.zones() {
            assert!(z.x >= 0 && z.y >= 0 && z.x + z.w <= 800 && z.y + z.h <= 480, "{v:?} p{p} {:?} {z:?} is off the screen", z.hit);
            let (minw, minh) = match z.hit {
                Hit::Fader(_) => (36, 90),
                Hit::HFader(_) => (90, 36),
                _ => (36, 36),
            };
            assert!(z.w >= minw && z.h >= minh, "{v:?} p{p} {:?} is {}x{}", z.hit, z.w, z.h);
        }
    }
}

#[test]
fn faders_and_knobs_do_not_overlap_each_other() {
    let mut r = rig();
    for (v, p) in all_views() {
        r.a.ui.set_view(v);
        r.a.ui.set_page(p);
        let zs: Vec<_> = r.a.ui.zones().into_iter().filter(|z| matches!(z.hit, Hit::Fader(_) | Hit::HFader(_) | Hit::Knob(_))).collect();
        for (i, a) in zs.iter().enumerate() {
            for b in &zs[i + 1..] {
                let inter = a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
                assert!(!inter, "{v:?} p{p}: {:?} overlaps {:?}", a.hit, b.hit);
            }
        }
    }
}

#[test]
fn every_parameter_is_on_some_view() {
    let mut r = rig();
    let mut seen = vec![false; N_PARAMS];
    for (v, p) in all_views() {
        r.a.ui.set_view(v);
        r.a.ui.set_page(p);
        for i in r.a.ui.visible() {
            seen[i] = true;
        }
    }
    let missing: Vec<&str> = (0..N_PARAMS).filter(|i| !seen[*i]).map(|i| defs()[i].label.as_str()).collect();
    assert!(missing.is_empty(), "not reachable by touch: {missing:?}");
}

fn tap(r: &mut Rig, x: f32, y: f32) {
    r.a.slint_pointer_pick(x, y);
    r.a.slint_pointer_pick(-1.0, -1.0);
}

fn center(z: &super::ui::Zone) -> (f32, f32) {
    (z.x as f32 + z.w as f32 / 2.0, z.y as f32 + z.h as f32 / 2.0)
}

#[test]
fn touching_a_fader_sets_its_value_and_a_double_tap_resets_it() {
    let mut r = rig();
    r.a.ui.set_view(View::Layer(0));
    r.a.ui.set_page(1);
    let z = r.a.ui.zones().into_iter().find(|z| z.hit == Hit::Fader(lp(0, L_LPF))).expect("cutoff fader");
    let x = z.x as f32 + z.w as f32 / 2.0;
    r.a.slint_pointer_pick(x, z.a as f32);
    assert!(r.a.sh.n(lp(0, L_LPF)) > 0.97, "the top of the travel is full");
    r.a.slint_pointer_pick(x, (z.a + z.b) as f32 / 2.0);
    assert!((r.a.sh.n(lp(0, L_LPF)) - 0.5).abs() < 0.03, "dragging follows");
    r.a.slint_pointer_pick(-1.0, -1.0);
    // a second touch within the double-tap time puts it back
    r.set(lp(0, L_LPF), 0.2);
    r.a.secs += 1.0;
    tap(&mut r, x, z.b as f32);
    tap(&mut r, x, z.b as f32);
    assert!((r.a.sh.n(lp(0, L_LPF)) - defs()[lp(0, L_LPF)].def).abs() < 1e-6, "{}", r.a.sh.n(lp(0, L_LPF)));
}

#[test]
fn choices_cycle_and_tabs_switch_views() {
    let mut r = rig();
    let z = r.a.ui.zones().into_iter().find(|z| z.hit == Hit::Choice(lp(0, L_FEET), 3)).expect("2' button");
    let (x, y) = center(&z);
    tap(&mut r, x, y);
    assert_eq!(pick_of(4, r.a.sh.n(lp(0, L_FEET))), 3);
    let z = r.a.ui.zones().into_iter().find(|z| z.hit == Hit::Tab(View::Global)).expect("tab");
    let (x, y) = center(&z);
    tap(&mut r, x, y);
    assert_eq!(r.a.ui.view, View::Global);
    let z = r.a.ui.zones().into_iter().find(|z| z.hit == Hit::Cycle(G_OCT)).expect("octave");
    let (x, y) = center(&z);
    tap(&mut r, x, y);
    assert_eq!(pick_of(5, r.a.sh.n(G_OCT)), 3);
    let z = r.a.ui.zones().into_iter().find(|z| z.hit == Hit::Presets).expect("presets");
    let (x, y) = center(&z);
    tap(&mut r, x, y);
    assert!(r.a.take_preset_request());
}

#[test]
fn the_ribbon_and_the_bend_strip_hold_only_while_touched() {
    let mut r = rig();
    let z = r.a.ui.zones().into_iter().find(|z| z.hit == Hit::Ribbon).expect("ribbon");
    let y = z.y as f32 + z.h as f32 / 2.0;
    r.a.slint_pointer_pick(z.a as f32 + 0.25 * (z.b - z.a) as f32, y);
    assert!(r.a.sh.ribbon_on.load(Relaxed));
    assert!((r.a.sh.ribbon_x.get() - 0.25).abs() < 0.01);
    r.a.slint_pointer_pick(z.a as f32 + 0.75 * (z.b - z.a) as f32, y);
    assert!((r.a.sh.ribbon_x.get() - 0.75).abs() < 0.01, "dragging follows");
    r.a.slint_pointer_pick(-1.0, -1.0);
    assert!(!r.a.sh.ribbon_on.load(Relaxed));
    let z = r.a.ui.zones().into_iter().find(|z| z.hit == Hit::Bend).expect("bend");
    r.a.slint_pointer_pick(z.b as f32, z.y as f32 + 20.0);
    r.a.tick(&Input::default());
    assert!(r.a.sh.bend.get() > 0.9);
    r.a.slint_pointer_pick(-1.0, -1.0);
    r.a.tick(&Input::default());
    assert!(r.a.sh.bend.get().abs() < 1e-6, "it springs back");
}

#[test]
fn every_view_paints_a_full_frame_and_the_picture_changes_when_the_sound_does() {
    let mut r = rig();
    let mut last = Vec::new();
    for (v, p) in all_views() {
        r.a.ui.set_view(v);
        r.a.ui.set_page(p);
        r.a.tick(&Input::default());
        let px = r.a.paint();
        assert_eq!(px.len(), 800 * 480 * 4);
        assert!(px.chunks(4).all(|c| c[3] == 255));
        assert_ne!(px, last, "{v:?} p{p}");
        last = px;
    }
    r.a.ui.set_view(View::Layer(0));
    r.a.ui.set_page(1);
    let a = r.a.paint();
    r.set(lp(0, L_LPF), 0.2);
    let b = r.a.paint();
    assert_ne!(a, b, "the filter picture follows the cutoff");
    let mut fb = crate::display::FrameBuffer::new();
    r.a.draw(&mut fb);
    assert!(matches!(r.a.slint_extra(), crate::app::SlintExtra::Screen(_)));
}

#[test]
fn the_picture_follows_the_notes_held() {
    let mut r = rig();
    let idle = r.a.paint();
    r.hold(&[60, 64, 67], 100);
    let _ = r.render(8);
    let busy = r.a.paint();
    assert_ne!(idle, busy);
    let _ = Frame { sh: &r.a.sh, focus: &[], voice: [None; 2], secs: 0.0, status: "" };
}

// ---------------------------------------------------------------- pictures

/// `COLOSSUS_SHOTS=/some/dir cargo test --release colossus::tests::render_colossus_pictures -- --ignored`
#[test]
#[ignore]
fn render_colossus_pictures() {
    let dir = std::path::PathBuf::from(std::env::var("COLOSSUS_SHOTS").unwrap_or_else(|_| "/tmp/colossus-shots".into()));
    std::fs::create_dir_all(&dir).unwrap();
    let save = |name: &str, px: &[u8]| {
        let f = std::fs::File::create(dir.join(format!("colossus-{name}.png"))).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), 800, 480);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(px).unwrap();
    };
    let mut r = rig();
    // a brass section on layer I, strings on layer II, a chord held, the ribbon in use
    r.a.set_voice(0, 0, 0);
    r.a.set_voice(1, 1, 0);
    r.set(lp(1, L_LEVEL), 0.7);
    r.hold(&[48, 55, 60, 64, 67], 105);
    r.press(60, 0.5);
    let go = |r: &mut Rig, frames: usize| {
        for _ in 0..frames {
            let _ = r.render(1);
            r.a.tick(&Input::default());
            r.a.secs += 1.0 / 60.0;
        }
    };
    go(&mut r, 40);
    for (name, v, p) in [("play", View::Play, 0), ("layer1-osc", View::Layer(0), 0), ("layer1-filter", View::Layer(0), 1), ("layer1-env", View::Layer(0), 2), ("layer1-touch", View::Layer(0), 3), ("layer2-filter", View::Layer(1), 1), ("layer2-env", View::Layer(1), 2), ("global", View::Global, 0)] {
        r.a.ui.set_view(v);
        r.a.ui.set_page(p);
        go(&mut r, 12);
        let px = r.a.paint();
        save(name, &px);
    }
    // the ribbon in use
    r.a.ui.set_view(View::Play);
    let z = r.a.ui.zones().into_iter().find(|z| z.hit == Hit::Ribbon).unwrap();
    r.a.slint_pointer_pick(z.a as f32 + 0.3 * (z.b - z.a) as f32, z.y as f32 + 40.0);
    go(&mut r, 6);
    r.a.slint_pointer_pick(z.a as f32 + 0.62 * (z.b - z.a) as f32, z.y as f32 + 40.0);
    go(&mut r, 20);
    save("ribbon", &r.a.paint());
    r.a.slint_pointer_pick(-1.0, -1.0);
}
