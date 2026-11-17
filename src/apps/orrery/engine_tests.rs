//! The sound and the clock of ORRERY, measured: hits land on the sample their step begins, rings realign at the least
//! common multiple, the sounds sit within a few dB of each other and the tuned ones in the key, nothing sticks, the
//! output is finite and bounded for a minute with evolve at full, and nothing on the audio path allocates.

use super::engine::*;
use super::model::*;
use crate::apps::studio::tests::alloc_guard;
use crate::clock::Snap;
use std::sync::atomic::Ordering::Relaxed;

const SR: f32 = 48_000.0;
const B: usize = 128;

/// An engine driven block by block with a hand-made transport (120 BPM unless said), so the beat is exact.
pub(crate) struct Drive {
    pub eng: Box<Engine>,
    pub sh: Shared,
    pub bpm: f32,
    pub beat: f64,
    pub running: bool,
    pub epoch: u64,
    pub out: Vec<f32>,
    l: Vec<f32>,
    r: Vec<f32>,
    pub samples: u64,
}

impl Drive {
    pub fn new() -> Drive {
        let mut eng = Engine::new(SR);
        eng.log_on = true;
        Drive { eng, sh: Shared::new(), bpm: 120.0, beat: 0.0, running: false, epoch: 0, out: Vec::new(), l: vec![0.0; B], r: vec![0.0; B], samples: 0 }
    }
    pub fn block(&mut self, keep: bool) {
        let snap = Snap { beat: self.beat, bpm: self.bpm, running: self.running, epoch: self.epoch };
        self.eng.render(&self.sh, &snap, SR, &mut self.l, &mut self.r);
        if keep {
            for i in 0..B {
                self.out.push(self.l[i]);
                self.out.push(self.r[i]);
            }
        }
        self.samples += B as u64;
        if self.running {
            self.beat += B as f64 * self.bpm as f64 / 60.0 / SR as f64;
        }
    }
    /// Starts the transport the way `Clock` does: epoch bumped, beat 0, from the next block.
    pub fn start(&mut self) {
        self.beat = 0.0;
        self.running = true;
        self.epoch += 1;
    }
    pub fn secs(&mut self, s: f32, keep: bool) {
        for _ in 0..(s * SR / B as f32) as usize {
            self.block(keep);
        }
    }
    pub fn ring(&mut self, k: usize, r: Ring) {
        self.sh.set_ring(k, &r);
    }
}

fn rms(v: &[f32]) -> f32 {
    (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt()
}
fn peak(v: &[f32]) -> f32 {
    v.iter().fold(0.0, |m, x| m.max(x.abs()))
}
fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

fn all_steps(sound: Sound, ratio: usize) -> Ring {
    Ring { on: true, lock: false, sound: sound.index() as u8, ratio: ratio as u8, mask: 0xFFFF, accent: 0, chance: 100, mix: 80, degree: 0 }
}

#[test]
fn silent_until_started_even_with_rings_set() {
    let mut d = Drive::new();
    d.ring(0, starter_ring(0));
    d.ring(1, starter_ring(1));
    d.secs(2.0, true);
    assert_eq!(peak(&d.out), 0.0, "rings but no transport: silence");
    assert_eq!(d.eng.voices_on(), 0);
    assert_eq!(d.eng.triggered, 0);
}

#[test]
fn hits_land_on_the_sample_their_step_begins() {
    let mut d = Drive::new();
    d.ring(0, all_steps(Sound::Kick, RATIO_ONE));
    d.block(false); // the ring is noticed while stopped, the way a pad press is
    let start = d.samples;
    d.start();
    d.secs(4.0, false);
    // 120 BPM, 1:1: a step every 6000 samples
    let hits: Vec<&Played> = d.eng.log.iter().filter(|p| p.ring == 0).collect();
    assert!(hits.len() >= 30, "{} hits", hits.len());
    for (k, h) in hits.iter().enumerate() {
        let want = start as i64 + k as i64 * 6000;
        let got = h.at as i64 - 1; // `at` counts samples from 1
        assert!((got - want).abs() <= 1, "hit {k} at {got}, wanted {want}");
        assert_eq!(h.step, k % 16);
    }
}

#[test]
fn a_three_four_ring_steps_three_to_a_beat() {
    let mut d = Drive::new();
    d.ring(0, all_steps(Sound::Clave, 3));
    d.block(false);
    d.start();
    d.secs(4.0, false);
    let hits: Vec<&Played> = d.eng.log.iter().collect();
    for w in hits.windows(2) {
        let gap = w[1].at as i64 - w[0].at as i64;
        assert!((gap - 8000).abs() <= 1, "gap {gap}");
    }
    assert!(hits.len() > 20);
}

#[test]
fn rings_at_different_ratios_realign_exactly_at_the_lcm() {
    let mut d = Drive::new();
    d.ring(0, all_steps(Sound::Clave, RATIO_ONE));
    d.ring(1, all_steps(Sound::Hat, 3));
    d.block(false);
    let start = d.samples;
    d.start();
    d.secs(9.0, false); // 18 beats at 120 BPM: past the 16-beat realignment
    let zeros = |ring: usize| -> Vec<i64> { d.eng.log.iter().filter(|p| p.ring == ring && p.step == 0).map(|p| p.at as i64 - 1 - start as i64).collect() };
    let (a, b) = (zeros(0), zeros(1));
    let together: Vec<i64> = a.iter().copied().filter(|x| b.iter().any(|y| (x - y).abs() <= 1)).collect();
    // beat 0 and beat 16 (384000 samples at 120 BPM), and nowhere between
    assert_eq!(together.len(), 2, "{together:?}");
    assert!(together[0].abs() <= 1);
    assert!((together[1] - 16 * 24_000).abs() <= 2, "{}", together[1]);
}

#[test]
fn changing_a_ratio_while_running_skips_and_doubles_nothing() {
    let mut d = Drive::new();
    d.ring(0, all_steps(Sound::Hat, RATIO_ONE));
    d.block(false);
    d.start();
    d.secs(1.3, false);
    d.sh.edit_cfg(0, |r| r.ratio = 7); // 1:1 to 3:2
    d.secs(2.0, false);
    d.sh.edit_cfg(0, |r| r.ratio = 2);
    d.secs(2.0, false);
    let steps: Vec<usize> = d.eng.log.iter().map(|p| p.step).collect();
    assert!(steps.len() > 20);
    for w in steps.windows(2) {
        assert_eq!((w[0] + 1) % 16, w[1], "{steps:?}");
    }
}

#[test]
fn swing_delays_the_odd_steps_and_leaves_the_even_ones() {
    let mut d = Drive::new();
    d.ring(0, all_steps(Sound::Hat, RATIO_ONE));
    d.sh.swing.store(100, Relaxed);
    d.block(false);
    let start = d.samples;
    d.start();
    d.secs(2.0, false);
    for (k, h) in d.eng.log.iter().enumerate().take(16) {
        let base = start as i64 + k as i64 * 6000;
        let got = h.at as i64 - 1;
        if h.step % 2 == 0 {
            assert!((got - base).abs() <= 1);
        } else {
            let late = (0.33 * 6000.0) as i64;
            assert!((got - base - late).abs() <= 2, "step {k}: {} late", got - base);
        }
    }
}

#[test]
fn chance_leaves_gaps_but_never_in_the_anchors() {
    let mut d = Drive::new();
    let mut r = all_steps(Sound::Kick, RATIO_ONE);
    r.chance = 30;
    d.ring(0, r);
    d.block(false);
    d.start();
    d.secs(20.0, false);
    let n = d.eng.log.len();
    assert!(n > 30 && n < 130, "{n} of 160 steps");
    // the downbeat is an anchor of the kick: always played
    let downbeats = d.eng.log.iter().filter(|p| p.step == 0).count();
    assert!(downbeats >= 9, "{downbeats}");
}

#[test]
fn tuned_voices_are_in_the_key_and_follow_it() {
    for &(key, tonic, minor) in &[(1u32, 0u8, false), (6, 2, true), (20, 9, true), (15, 7, false)] {
        let mut d = Drive::new();
        d.sh.key.store(key, Relaxed);
        for (k, s) in [Sound::Marimba, Sound::Bell, Sound::Bass, Sound::Conga, Sound::Tom, Sound::Log].iter().enumerate() {
            d.ring(k, all_steps(*s, RATIO_ONE));
        }
        d.block(false);
        d.start();
        d.secs(6.0, false);
        let mut notes = std::collections::HashSet::new();
        for p in d.eng.log.iter() {
            let s = Sound::from_index(d.sh.ring(p.ring).sound as usize);
            assert!(s.tuned());
            assert!(in_scale(p.note, tonic, minor), "key {key}: ring {} note {}", p.ring, p.note);
            notes.insert(p.note);
        }
        assert!(notes.len() >= 5, "a tune, not one note: {notes:?}");
    }
}

#[test]
fn every_sound_sounds_and_they_sit_close_in_loudness() {
    let mut levels = Vec::new();
    for s in SOUNDS {
        let mut d = Drive::new();
        d.sh.volume.store(100, Relaxed);
        let mut r = starter_ring(0);
        r.sound = s.index() as u8;
        r.mask = 1;
        r.accent = 1;
        r.mix = 100;
        d.ring(0, r);
        d.block(false);
        d.start();
        d.secs(0.9, true);
        let tail = d.out.clone();
        let win = (0.1 * SR) as usize * 2;
        let loud = (0..tail.len().saturating_sub(win)).step_by(480).map(|i| rms(&tail[i..i + win])).fold(0.0f32, f32::max);
        let pk = peak(&tail);
        assert!(pk > 0.02, "{} is silent ({pk})", s.name());
        assert!(pk <= 1.0 && tail.iter().all(|x| x.is_finite()), "{} out of bounds", s.name());
        levels.push((s.name(), db(loud), db(pk)));
    }
    for (n, l, p) in &levels {
        println!("SOUND {n:10} short-term rms {l:6.1} dB  peak {p:6.1} dB");
    }
    let lo = levels.iter().map(|x| x.1).fold(f32::MAX, f32::min);
    let hi = levels.iter().map(|x| x.1).fold(f32::MIN, f32::max);
    assert!(hi - lo <= 3.0, "sound loudness spread {:.1} dB", hi - lo);
}

#[test]
fn nothing_sticks_every_voice_ends_after_the_transport_stops() {
    let mut d = Drive::new();
    for k in 0..RINGS {
        d.ring(k, all_steps(SOUNDS[(k * 2) % N_SOUNDS], RATIO_ONE + (k % 3)));
    }
    d.block(false);
    d.start();
    d.secs(5.0, false);
    assert!(d.eng.voices_on() > 0);
    d.running = false;
    d.secs(10.0, true);
    assert_eq!(d.eng.voices_on(), 0, "voices left ringing");
    let tail = &d.out[d.out.len() - 4800..];
    assert!(peak(tail) < 1e-4, "the tail did not die: {}", peak(tail));
    // and a kill silences at once
    d.start();
    d.secs(1.0, false);
    d.running = false;
    d.sh.kill.fetch_add(1, Relaxed);
    d.block(false);
    assert_eq!(d.eng.voices_on(), 0);
}

#[test]
fn the_gate_goes_high_for_a_block_or_more_on_each_hit() {
    let mut d = Drive::new();
    d.ring(0, all_steps(Sound::Kick, RATIO_ONE));
    d.block(false);
    d.start();
    let mut high_blocks = 0;
    let mut highs = 0;
    let mut was = false;
    for _ in 0..(3.0 * SR / B as f32) as usize {
        d.block(false);
        let g = d.eng.gate(0);
        if g > 0.0 {
            high_blocks += 1;
            if !was {
                highs += 1;
            }
        }
        was = g > 0.0;
    }
    assert!(highs >= 10, "{highs} gate pulses in 3 s");
    assert!(high_blocks >= highs * 2, "each pulse lasts more than one block ({high_blocks} blocks)");
    assert_eq!(d.eng.gate(3), 0.0, "an empty ring's gate stays low");
}

#[test]
fn sixty_seconds_with_evolve_at_full_is_finite_bounded_and_moves() {
    let mut d = Drive::new();
    d.eng.log_on = false;
    for k in 0..RINGS {
        d.ring(k, starter_ring(k));
    }
    d.sh.evolve.store(100, Relaxed);
    d.sh.swing.store(30, Relaxed);
    d.sh.seed.store(321, Relaxed);
    d.block(false);
    d.start();
    let before: Vec<Ring> = (0..RINGS).map(|k| d.sh.ring(k)).collect();
    let mut pk = 0.0f32;
    let mut sum = 0.0f64;
    let mut n = 0u64;
    for i in 0..(60.0 * SR / B as f32) as usize {
        d.block(true);
        if i % 200 == 199 {
            for k in 0..RINGS {
                let r = d.sh.ring(k);
                assert!(r.mask != 0, "ring {k} went silent");
            }
        }
        for x in d.out.drain(..) {
            assert!(x.is_finite());
            pk = pk.max(x.abs());
            sum += (x * x) as f64;
            n += 1;
        }
    }
    assert!(pk <= 1.0, "peak {pk}");
    assert!(pk > 0.2, "peak {pk}: it is playing");
    assert!((sum / n as f64).sqrt() > 0.02);
    assert!(d.eng.evolved >= 10, "{} evolve events in a minute", d.eng.evolved);
    let after: Vec<Ring> = (0..RINGS).map(|k| d.sh.ring(k)).collect();
    assert_ne!(before, after, "the rings moved");
    for k in 0..RINGS {
        let a = &after[k];
        assert!(a.mask & a.sound().anchors() == before[k].mask & a.sound().anchors(), "ring {k} lost its anchor");
    }
}

#[test]
fn evolve_is_deterministic_in_the_engine_too() {
    let run = || {
        let mut d = Drive::new();
        d.eng.log_on = false;
        for k in 0..4 {
            d.ring(k, starter_ring(k));
        }
        d.sh.evolve.store(80, Relaxed);
        d.sh.seed.store(55, Relaxed);
        d.block(false);
        d.start();
        d.secs(30.0, false);
        (0..RINGS).map(|k| d.sh.ring(k)).collect::<Vec<_>>()
    };
    assert_eq!(run(), run());
}

#[test]
fn a_nan_in_a_voice_is_caught_and_the_output_stays_finite() {
    let mut d = Drive::new();
    d.ring(0, starter_ring(0));
    d.block(false);
    d.start();
    d.secs(0.2, false);
    d.eng.poison();
    d.secs(0.2, true);
    eprintln!("NANDEBUG hits {} on {} out_nonfinite {}", d.eng.nan_hits, d.eng.voices_on(), d.out.iter().filter(|x| !x.is_finite()).count());
    assert!(d.eng.nan_hits >= 1);
    assert!(d.out.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
    d.out.clear();
    d.secs(1.0, true);
    assert!(peak(&d.out) > 0.01, "and it keeps playing");
}

#[test]
fn the_audio_path_does_not_allocate() {
    let mut d = Drive::new();
    d.eng.log_on = false;
    for k in 0..RINGS {
        d.ring(k, starter_ring(k));
    }
    d.sh.evolve.store(100, Relaxed);
    d.sh.swing.store(40, Relaxed);
    d.block(false);
    d.start();
    d.secs(1.0, false);
    let ((), n) = alloc_guard::count(|| {
        for i in 0..(20.0 * SR / B as f32) as usize {
            if i % 300 == 0 {
                d.sh.edit_cfg(i % 6, |r| r.ratio = (r.ratio + 1) % 12);
                d.sh.resync.fetch_add(1, Relaxed);
                d.sh.aud_what.store(3 | 5 << 4, Relaxed);
                d.sh.aud_seq.fetch_add(1, Relaxed);
            }
            d.block(false);
        }
        d.running = false;
        d.secs(0.5, false);
    });
    assert_eq!(n, 0, "render made {n} allocator calls");
}

#[test]
fn the_link_carries_edits_in_and_the_picture_out() {
    let mut d = Drive::new();
    d.ring(2, starter_ring(2));
    let r = d.sh.ring(2);
    assert_eq!(r, starter_ring(2));
    d.sh.edit_pat(2, |m, a| (m ^ 1, a));
    assert_eq!(d.sh.ring(2).mask, starter_ring(2).mask ^ 1);
    d.block(false);
    d.start();
    d.secs(2.0, false);
    let v = d.sh.view();
    assert!(v.running);
    assert!(v.rings[2].hit_n > 0);
    assert!((0.0..=1.0).contains(&v.rings[2].phase));
    let o = d.sh.state(120, false);
    assert_eq!(o.rings[2], d.sh.ring(2));
    let mut o2 = o;
    o2.evolve = 33;
    o2.seed = 12;
    d.sh.load(&o2);
    assert_eq!(d.sh.state(120, false).evolve, 33);
    assert_eq!(d.sh.seed(), 12);
}

#[test]
fn block_cost_on_this_machine() {
    // Not an assertion on speed (machines differ): it measures what one 128-sample block costs with six rings and evolve
    // at full, so the number can be written down and compared on the device later.
    let mut d = Drive::new();
    d.eng.log_on = false;
    for k in 0..RINGS {
        d.ring(k, starter_ring(k));
    }
    d.sh.evolve.store(100, Relaxed);
    d.block(false);
    d.start();
    d.secs(2.0, false);
    let mut t: Vec<f64> = Vec::new();
    for _ in 0..(20.0 * SR / B as f32) as usize {
        let s = std::time::Instant::now();
        d.block(false);
        t.push(s.elapsed().as_secs_f64() * 1e6);
    }
    t.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let (med, p99, max) = (t[t.len() / 2], t[t.len() * 99 / 100], t[t.len() - 1]);
    let budget = B as f64 / SR as f64 * 1e6;
    println!("BLOCKCOST median {med:.1} us  p99 {p99:.1} us  max {max:.1} us  per {B}-sample block ({budget:.0} us available)");
    assert!(med < budget, "the median block costs more than real time here");
}
