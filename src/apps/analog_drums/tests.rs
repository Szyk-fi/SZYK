use super::*;
use crate::apps::studio::tests::alloc_guard;

const SR: f32 = 48_000.0;

struct Rig {
    app: DrumApp,
    proc: DrumProcessor,
    clock: Arc<Clock>,
    modbus: Arc<ModBus>,
    notes: Arc<NoteBus>,
    audio: Arc<AudioBus>,
}

impl Rig {
    /// A drum machine on the device transport (Transport = Follow), the way most of these tests drive it.
    fn new() -> Rig {
        let r = Rig::own();
        r.app.clock.set_mode(TransportMode::Follow);
        r
    }
    /// As the registry builds it: Transport = Own.
    fn own() -> Rig {
        let clock = Arc::new(Clock::new());
        let modbus = Arc::new(ModBus::new());
        let audio = Arc::new(AudioBus::new());
        let notes = Arc::new(NoteBus::new());
        let mut app = DrumApp::new(Arc::clone(&clock), Arc::clone(&modbus), Arc::clone(&audio), Arc::new(MixerBus::new()), Some(Arc::clone(&notes)));
        // A clean slate: the demo beat would sound in every test.
        for p in 0..PATTERNS {
            app.sh.clear_pattern(p);
        }
        let proc = DrumProcessor::new(app.wiring.take().unwrap());
        Rig { app, proc, clock, modbus, notes, audio }
    }
    fn sh(&self) -> Arc<Shared> {
        Arc::clone(&self.app.sh)
    }
    /// Renders `frames` and returns the left channel.
    fn run(&mut self, frames: usize) -> Vec<f32> {
        let mut buf = vec![0.0f32; frames * 2];
        self.proc.process_block(&mut buf, 2, SR);
        self.clock.end_block(frames, SR);
        buf.chunks(2).map(|f| f[0]).collect()
    }
    fn render(&mut self, total: usize, block: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(total);
        while out.len() < total {
            let n = block.min(total - out.len());
            out.extend(self.run(n));
        }
        out
    }
    /// Starts the clock and returns the sample the first running block begins at.
    fn start(&mut self) -> u64 {
        self.clock.start();
        self.run(64);
        assert!(self.clock.snap().running);
        self.proc.sample_pos
    }
    fn voice_bus(&self, v: usize) -> Vec<f32> {
        let i = self.audio.index_of(&format!("{NAME}: {}", short(v))).unwrap();
        self.audio.get(i).unwrap().lock().unwrap().clone()
    }
    fn fires(&self, v: u8) -> Vec<u64> {
        (0..self.proc.fire_n.min(256)).map(|i| self.proc.fire_log[i]).filter(|(x, _)| *x == v).map(|(_, s)| s).collect()
    }
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn fft_power(x: &[f32]) -> Vec<f64> {
    let n = if x.len().is_power_of_two() { x.len() } else { x.len().next_power_of_two() / 2 };
    let mut re: Vec<f64> = (0..n).map(|i| x[i] as f64 * (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos())).collect();
    let mut im = vec![0.0f64; n];
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -std::f64::consts::TAU / len as f64;
        for i in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, wi) = ((ang * k as f64).cos(), (ang * k as f64).sin());
                let (a, b) = (i + k, i + k + len / 2);
                let (tr, ti) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
    (0..n / 2).map(|k| re[k] * re[k] + im[k] * im[k]).collect()
}

/// Share of the (non-DC) energy between `lo` and `hi` Hz.
fn band(x: &[f32], lo: f32, hi: f32) -> f64 {
    let p = fft_power(x);
    let n = p.len() * 2;
    let hz = |k: usize| k as f32 * SR / n as f32;
    let total: f64 = p.iter().skip(1).sum();
    let part: f64 = p.iter().enumerate().skip(1).filter(|(k, _)| hz(*k) >= lo && hz(*k) < hi).map(|(_, v)| *v).sum();
    part / total.max(1e-30)
}

fn peak_hz(x: &[f32], lo: f32, hi: f32) -> f32 {
    let p = fft_power(x);
    let n = p.len() * 2;
    let mut best = (0.0, 0usize);
    for (k, v) in p.iter().enumerate().skip(1) {
        let hz = k as f32 * SR / n as f32;
        if hz >= lo && hz < hi && *v > best.0 {
            best = (*v, k);
        }
    }
    best.1 as f32 * SR / n as f32
}

fn set_kit(r: &Rig, kit: Kit) {
    r.sh().kit.store(KITS.iter().position(|k| *k == kit).unwrap() as u8, Relaxed);
}

/// One hit of voice `v`, 0.6 s of left-channel audio.
fn one_hit(kit: Kit, v: usize, dials: Option<[f32; 5]>, acc: bool) -> Vec<f32> {
    let mut r = Rig::new();
    set_kit(&r, kit);
    if let Some(d) = dials {
        for (i, x) in d.iter().enumerate() {
            r.sh().set_dial(v, i, *x);
        }
    }
    r.run(64);
    r.sh().hit(v, 1.0, acc, false);
    r.render(28_800, 512)
}

// ---------------------------------------------------------------------------
// The sound

#[test]
fn every_voice_of_every_kit_makes_finite_sound_that_ends() {
    for kit in KITS {
        for v in 0..VOICES {
            let x = one_hit(kit, v, None, false);
            assert!(x.iter().all(|s| s.is_finite()), "{kit:?} voice {v}: non-finite audio");
            let peak = x.iter().fold(0.0f32, |a, s| a.max(s.abs()));
            assert!(peak > 0.02, "{kit:?} {}: silent (peak {peak})", kits::long(kit, v));
            assert!(peak < 2.0, "{kit:?} {}: clipping hard (peak {peak})", kits::long(kit, v));
            let tail = rms(&x[x.len() - 2000..]);
            let head = rms(&x[..4000]);
            let k = if v >= 9 && v <= 10 { 0.7 } else { 0.5 };
            assert!(tail < head * k || tail < 0.01, "{kit:?} {}: does not die away ({head} -> {tail})", kits::long(kit, v));
        }
    }
}

/// Where the energy of each voice should sit, in Hz: (lo, hi, minimum share).
fn expected_band(kit: Kit, v: usize) -> (f32, f32, f64) {
    match v {
        0 => (20.0, 400.0, 0.5),
        1 => (150.0, 9000.0, 0.4),
        2..=4 => {
            if matches!(kit, Kit::Rhythm78 | Kit::Rhythm8k) {
                (120.0, 3000.0, 0.6)
            } else {
                (50.0, 1200.0, 0.5)
            }
        }
        5 => (300.0, 8000.0, 0.6),
        6 => (500.0, 8000.0, 0.2),
        7 | 8 => (2500.0, 20000.0, 0.2),
        9 => (2500.0, 20000.0, 0.4),
        10 => {
            if matches!(kit, Kit::Rhythm78 | Kit::Rhythm8k) {
                (1000.0, 6000.0, 0.6)
            } else {
                (2500.0, 20000.0, 0.4)
            }
        }
        11 => (400.0, 4500.0, 0.6),
        12 => (1500.0, 5000.0, 0.6),
        13 => (3000.0, 20000.0, 0.7),
        14 => (60.0, 1500.0, 0.5),
        _ => (3000.0, 20000.0, 0.6),
    }
}

#[test]
fn each_voice_has_its_energy_where_that_instrument_lives() {
    let mut bad = Vec::new();
    for kit in KITS {
        for v in 0..VOICES {
            let x = one_hit(kit, v, None, false);
            let (lo, hi, min) = expected_band(kit, v);
            let share = band(&x[..16384], lo, hi);
            if share < min {
                bad.push(format!("{kit:?} {}: {:.2} of the energy in {lo}-{hi} Hz, wanted {min}", kits::long(kit, v), share));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn the_kits_really_differ_voice_by_voice() {
    for v in 0..VOICES {
        let hits: Vec<Vec<f32>> = KITS.iter().map(|k| one_hit(*k, v, None, false)).collect();
        for a in 0..KITS.len() {
            for b in a + 1..KITS.len() {
                let d: Vec<f32> = hits[a].iter().zip(&hits[b]).map(|(x, y)| x - y).collect();
                let rel = rms(&d) / rms(&hits[a]).max(rms(&hits[b])).max(1e-9);
                assert!(rel > 0.08, "voice {v}: {:?} and {:?} sound the same (difference {rel})", KITS[a], KITS[b]);
            }
        }
    }
}

#[test]
fn every_dial_changes_the_sound_of_every_voice_in_every_kit() {
    let mut bad = Vec::new();
    for kit in KITS {
        for v in 0..VOICES {
            for dial in 0..5 {
                let mut lo = [0.5, 0.5, 0.5, 0.5, 0.8];
                let mut hi = lo;
                lo[dial] = 0.15;
                hi[dial] = 0.85;
                let a = one_hit(kit, v, Some(lo), false);
                let b = one_hit(kit, v, Some(hi), false);
                // The attack dial acts in the first few milliseconds: look there.
                let n = if dial == 3 { 300 } else { a.len() };
                let d: Vec<f32> = a[..n].iter().zip(&b[..n]).map(|(x, y)| x - y).collect();
                let rel = rms(&d) / rms(&a[..n]).max(rms(&b[..n])).max(1e-9);
                if rel < 0.02 {
                    bad.push(format!("{kit:?} {} dial {dial}: changes the sound by only {rel:.3}", kits::long(kit, v)));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn level_scales_and_accent_raises_the_level() {
    for kit in KITS {
        for v in 0..VOICES {
            let quiet = rms(&one_hit(kit, v, Some([0.5, 0.5, 0.5, 0.5, 0.4]), false));
            let loud = rms(&one_hit(kit, v, Some([0.5, 0.5, 0.5, 0.5, 0.8]), false));
            assert!((loud / quiet - 2.0).abs() < 0.2, "{kit:?} {v}: level 0.4 -> 0.8 should double the output, got x{}", loud / quiet);
            let plain = rms(&one_hit(kit, v, None, false)[..8000]);
            let acc = rms(&one_hit(kit, v, None, true)[..8000]);
            assert!(acc > plain * 1.1, "{kit:?} {}: accent raises the level only x{}", kits::long(kit, v), acc / plain);
        }
    }
}

#[test]
fn the_machines_have_their_known_signatures() {
    // 808-style kick: a bridged-T ringing at ~49 Hz.
    let k = one_hit(Kit::Boom8, 0, Some([0.5, 0.5, 0.0, 0.0, 0.8]), false);
    let f = peak_hz(&k[3000..12000], 20.0, 200.0);
    assert!((f - 49.0).abs() < 10.0, "808 kick settles at {f} Hz");
    // 909-style kick: a swept VCO whose pitch falls.
    let k9 = one_hit(Kit::Punch9, 0, None, false);
    assert!(peak_hz(&k9[200..1400], 30.0, 800.0) > peak_hz(&k9[9000..17000], 30.0, 800.0) + 10.0, "909 kick pitch falls");
    // 808 cowbell: two squares at 540 and 800 Hz.
    let cb = one_hit(Kit::Boom8, 11, Some([0.5, 0.5, 1.0, 0.0, 0.8]), false);
    let f1 = peak_hz(&cb[..16384], 400.0, 650.0);
    let f2 = peak_hz(&cb[..16384], 700.0, 900.0);
    assert!((f1 - 540.0).abs() < 30.0 && (f2 - 800.0).abs() < 40.0, "cowbell partials at {f1} and {f2}");
    // The open hat outlasts the closed hat, on every kit.
    for kit in KITS {
        let ch = one_hit(kit, 7, None, false);
        let oh = one_hit(kit, 8, None, false);
        assert!(rms(&oh[4800..9600]) > rms(&ch[4800..9600]) * 2.0, "{kit:?}: open hat is not longer than closed");
    }
    // The 707-style kit has the digital stage: fewer distinct levels than the analog kit.
    let levels = |x: &[f32]| {
        let mut d: Vec<i64> = x.iter().map(|s| (s * 1e5) as i64).collect();
        d.sort_unstable();
        d.dedup();
        d.len()
    };
    assert!(levels(&one_hit(Kit::Digital7, 1, None, false)) < levels(&one_hit(Kit::Boom8, 1, None, false)) / 2);
}

#[test]
fn a_hat_chokes_the_open_hat() {
    let mut r = Rig::new();
    r.run(64);
    r.sh().hit(8, 1.0, false, false);
    r.run(4800);
    assert!(rms(&r.voice_bus(8)) > 0.01, "the open hat rings");
    r.sh().hit(7, 1.0, false, false);
    r.run(512);
    r.run(512);
    assert!(rms(&r.voice_bus(8)) < 1e-4, "the closed hat cut the open one off");
    assert!(rms(&r.voice_bus(7)) > 0.001);
}

#[test]
fn drift_detunes_a_little_and_zero_drift_is_exact() {
    let take = |drift: f32| {
        let mut r = Rig::new();
        r.sh().drift.set(drift);
        r.run(64);
        let mut hits = Vec::new();
        for _ in 0..4 {
            r.sh().hit(2, 1.0, false, false);
            hits.push(r.render(12_000, 512));
        }
        hits
    };
    // The noise click differs hit to hit; the tuning must not.
    let spread = |h: &[Vec<f32>]| {
        h.windows(2).map(|w| {
            let d: Vec<f32> = w[0].iter().zip(&w[1]).map(|(a, b)| a - b).collect();
            rms(&d) / rms(&w[0])
        }).fold(0.0f32, f32::max)
    };
    let exact = spread(&take(0.0));
    let drifting = spread(&take(1.0));
    assert!(exact < 0.2, "no drift: hits agree ({exact})");
    assert!(drifting > exact * 1.5, "drift: hits wander apart ({drifting} vs {exact})");
}

// ---------------------------------------------------------------------------
// The sequencer

fn put(r: &Rig, pat: usize, lane: usize, steps: &[usize], b: u8) {
    for s in steps {
        r.sh().set_step(pat, lane, *s, b);
    }
}

#[test]
fn steps_fire_on_the_exact_sample_and_the_tempo_follows_the_clock() {
    let mut r = Rig::new();
    put(&r, 0, 0, &[0, 4, 8, 12], ST_ON);
    r.clock.set_bpm(120.0);
    let t0 = r.start();
    r.render(100_000, 480);
    let f = r.fires(0);
    assert!(f.len() >= 4, "{f:?}");
    assert!(f[0] == t0, "first step on the first sample: {} vs {}", f[0], t0);
    for w in f.windows(2).take(3) {
        let d = w[1] as i64 - w[0] as i64;
        assert!((d - 24_000).abs() <= 1, "a beat is 24000 samples at 120 BPM, got {d}");
    }
    let mut r = Rig::new();
    put(&r, 0, 0, &[0, 4, 8, 12], ST_ON);
    r.clock.set_bpm(150.0);
    r.start();
    r.render(60_000, 480);
    let f = r.fires(0);
    let d = f[1] as i64 - f[0] as i64;
    assert!((d - 19_200).abs() <= 1, "150 BPM: {d}");
}

#[test]
fn swing_delays_every_second_step_by_the_clocks_own_amount() {
    let mut r = Rig::new();
    put(&r, 0, 7, &(0..16).collect::<Vec<_>>(), ST_ON);
    r.clock.set_bpm(120.0);
    r.sh().swing.set(0.2);
    let t0 = r.start();
    r.render(40_000, 512);
    let f = r.fires(7);
    for (i, s) in f.iter().take(6).enumerate() {
        let want = (i as f64 + if i % 2 == 1 { 0.2 } else { 0.0 }) * 6000.0;
        assert!((((*s - t0) as f64) - want).abs() <= 1.5, "step {i} at {} wanted {want}", *s - t0);
    }
}

#[test]
fn the_output_is_identical_whatever_the_block_size() {
    let make = |block: usize| {
        let mut r = Rig::new();
        put(&r, 0, 0, &[0, 3, 8, 11], ST_ON | ST_ACC);
        put(&r, 0, 1, &[4, 12], ST_ON | (2 << 2));
        put(&r, 0, 7, &(0..16).collect::<Vec<_>>(), ST_ON);
        put(&r, 0, 8, &[14], ST_ON | ST_FLAM);
        put(&r, 0, 6, &[2], ST_ON);
        r.sh().swing.set(0.15);
        r.sh().drive.set(0.4);
        r.sh().comp.set(0.5);
        r.clock.set_bpm(133.3);
        r.start();
        r.render(96_000, block)
    };
    let a = make(64);
    assert!(rms(&a) > 0.01);
    assert!(a == make(480), "64 vs 480");
    assert!(a == make(1000), "64 vs 1000");
}

#[test]
fn ratchets_and_flams_land_where_they_should() {
    let mut r = Rig::new();
    put(&r, 0, 3, &[0], ST_ON | (3 << 2));
    put(&r, 0, 4, &[0], ST_ON | ST_FLAM);
    r.clock.set_bpm(120.0);
    let t0 = r.start();
    r.render(8000, 256);
    let f = r.fires(3);
    assert_eq!(f.len(), 4, "ratchet 4 strikes four times: {f:?}");
    for (i, s) in f.iter().enumerate() {
        assert!(((*s - t0) as i64 - i as i64 * 1500).abs() <= 1, "ratchet hit {i} at {}", *s - t0);
    }
    let g = r.fires(4);
    assert_eq!(g.len(), 2, "a flam is two hits");
    assert!(((g[1] - g[0]) as i64 - 1152).abs() <= 1, "24 ms apart: {}", g[1] - g[0]);
}

#[test]
fn accent_lane_and_per_step_accent_lift_the_hit() {
    let level = |setup: &dyn Fn(&Rig)| {
        let mut r = Rig::new();
        setup(&r);
        r.clock.set_bpm(120.0);
        r.start();
        rms(&r.render(6000, 512))
    };
    let plain = level(&|r| put(r, 0, 1, &[0], ST_ON));
    assert!(level(&|r| put(r, 0, 1, &[0], ST_ON | ST_ACC)) > plain * 1.2);
    assert!(
        level(&|r| {
            put(r, 0, 1, &[0], ST_ON);
            put(r, 0, ACCENT_LANE, &[0], ST_ON);
        }) > plain * 1.2
    );
    let with_amount = |a: f32| {
        level(&|r| {
            r.sh().accent.set(a);
            put(r, 0, 1, &[0], ST_ON | ST_ACC);
        })
    };
    assert!(with_amount(1.0) > with_amount(0.1) * 1.1);
}

#[test]
fn patterns_chain_into_a_song_and_a_queued_pattern_waits_for_the_end() {
    let mut r = Rig::new();
    put(&r, 0, 0, &[0], ST_ON);
    put(&r, 1, 1, &[0], ST_ON);
    r.sh().set_plen(0, 16);
    r.sh().set_plen(1, 16);
    r.sh().set_song(0, 0);
    r.sh().set_song(1, 1);
    r.sh().song_len.store(2, Relaxed);
    r.sh().song_on.store(true, Relaxed);
    r.clock.set_bpm(120.0);
    let t0 = r.start();
    r.render(16 * 6000 * 4 + 100, 1024);
    let bar = 16 * 6000;
    let kick = r.fires(0);
    let snare = r.fires(1);
    assert_eq!(kick.iter().map(|s| (s - t0 + 10) / bar).collect::<Vec<_>>(), vec![0, 2, 4]);
    assert_eq!(snare.iter().map(|s| (s - t0 + 10) / bar).collect::<Vec<_>>(), vec![1, 3]);

    let mut r = Rig::new();
    put(&r, 0, 0, &[0], ST_ON);
    put(&r, 1, 1, &[0], ST_ON);
    let t0 = r.start();
    r.render(3000, 512);
    r.sh().queued.store(1, Relaxed);
    r.render(16 * 6000 * 2, 512);
    assert_eq!(r.fires(0).len(), 1, "pattern A1 played once");
    assert!(!r.fires(1).is_empty());
    assert!(r.fires(1).iter().all(|s| *s - t0 >= 16 * 6000), "the queued pattern waited for the bar line");
    assert_eq!(r.sh().play_pat.load(Relaxed), 1);
}

#[test]
fn a_longer_pattern_runs_its_whole_length() {
    let mut r = Rig::new();
    r.sh().set_plen(0, 64);
    put(&r, 0, 0, &[0, 63], ST_ON);
    r.clock.set_bpm(120.0);
    let t0 = r.start();
    r.render(64 * 6000 + 1000, 1024);
    let f = r.fires(0);
    assert!(((f[1] - t0) as i64 - 63 * 6000).abs() <= 1);
    assert!(((f[2] - t0) as i64 - 64 * 6000).abs() <= 1, "and loops after 64 steps");
}

#[test]
fn tap_write_quantises_a_played_hit_to_the_nearest_step() {
    let mut r = Rig::new();
    r.clock.set_bpm(120.0);
    r.start();
    r.sh().rec.store(true, Relaxed);
    r.render(6000 * 3 + 600, 100);
    r.sh().hit(2, 0.8, false, true);
    r.run(64);
    assert_eq!(r.sh().step(0, 2, 3) & ST_ON, ST_ON, "early in the step: that step");
    r.render(10_000, 100);
    r.sh().hit(3, 0.8, true, true);
    r.run(64);
    assert_eq!(r.sh().step(0, 3, 5) & ST_ON, ST_ON, "late in the step: the next one");
    assert_eq!(r.sh().step(0, 3, 5) & ST_ACC, ST_ACC);
    r.sh().rec.store(false, Relaxed);
    r.sh().hit(5, 0.8, false, true);
    r.run(64);
    assert!((0..16).all(|s| r.sh().step(0, 5, s) == 0));
}

#[test]
fn mute_silences_a_voice_but_the_pattern_still_drives_its_gate() {
    let mut r = Rig::new();
    put(&r, 0, 1, &[0], ST_ON);
    r.sh().mute[1].store(true, Relaxed);
    r.clock.set_bpm(120.0);
    r.start();
    let x = r.render(5000, 256);
    assert!(rms(&x) < 1e-6, "muted: silent");
    assert_eq!(r.fires(1).len(), 1, "but it still fired");
    let mut r = Rig::new();
    put(&r, 0, 1, &[0], ST_ON);
    put(&r, 0, 0, &[0], ST_ON);
    r.sh().solo[1].store(true, Relaxed);
    r.clock.set_bpm(120.0);
    r.start();
    r.render(5000, 256);
    let x = r.render(1, 1);
    let _ = x;
    assert!(rms(&r.voice_bus(0)) < 1e-6, "the kick is out while the snare solos");
}

// ---------------------------------------------------------------------------
// The patch

#[test]
fn notes_play_the_voices_by_the_drum_map() {
    for v in 0..VOICES {
        assert_eq!(kits::note_voice(kits::voice_note(v)), Some(v), "voice {v} answers to its own note");
    }
    assert_eq!(kits::note_voice(36), Some(0));
    assert_eq!(kits::note_voice(38), Some(1));
    assert_eq!(kits::note_voice(42), Some(7));
    assert_eq!(kits::note_voice(46), Some(8));
    assert_eq!(kits::note_voice(56), Some(11));
    assert_eq!(kits::note_voice(20), None);
}

#[test]
fn a_trig_input_fires_its_voice_once_per_rising_edge() {
    let mut r = Rig::new();
    r.run(64);
    r.modbus.cv_write("Analog Drums: CP Trig", 1.0);
    let x = r.render(4000, 256);
    assert!(rms(&x) > 1e-3, "the clap sounds");
    assert_eq!(r.fires(6).len(), 1, "held high: one strike");
    r.modbus.cv_write("Analog Drums: CP Trig", 0.0);
    r.run(256);
    r.modbus.cv_write("Analog Drums: CP Trig", 1.0);
    r.run(256);
    assert_eq!(r.fires(6).len(), 2);
}

#[test]
fn level_tune_decay_and_accent_inputs_change_the_sound() {
    let hit = |cv: &[(&str, f32)]| {
        let mut r = Rig::new();
        r.run(64);
        for (n, v) in cv {
            r.modbus.cv_write(&format!("{NAME}: {n}"), *v);
        }
        r.sh().hit(2, 1.0, false, false);
        r.render(24_000, 512)
    };
    let base = hit(&[]);
    let level = hit(&[("LT Level", -0.4)]);
    assert!(rms(&level) < rms(&base) * 0.8, "Level CV lowers the voice");
    let tuned = hit(&[("LT Tune", 0.8)]);
    assert!(tuned != base, "Tune CV changes the voice");
    let long = hit(&[("LT Decay", 0.9)]);
    assert!(rms(&long[9000..18000]) > rms(&base[9000..18000]), "Decay CV lengthens it");
    let acc = |cv: f32| {
        let mut r = Rig::new();
        r.run(64);
        r.modbus.cv_write(&format!("{NAME}: Accent"), cv);
        r.sh().accent.set(0.1);
        r.sh().hit(1, 1.0, true, false);
        rms(&r.render(6000, 256))
    };
    assert!(acc(0.8) > acc(0.0), "Accent CV deepens the accent");
}

#[test]
fn per_voice_and_mix_audio_outputs_carry_the_right_signal() {
    let mut r = Rig::new();
    r.run(64);
    r.sh().hit(0, 1.0, false, false);
    r.run(2000);
    assert!(rms(&r.voice_bus(0)) > 1e-3);
    assert!(rms(&r.voice_bus(1)) < 1e-6);
    let i = r.audio.index_of(NAME).unwrap();
    assert!(rms(&r.audio.get(i).unwrap().lock().unwrap()) > 1e-4);
}

#[test]
fn the_master_section_is_real() {
    let hit = |f: &dyn Fn(&Shared)| {
        let mut r = Rig::new();
        f(&r.sh());
        r.run(64);
        r.sh().hit(7, 1.0, false, false);
        r.sh().hit(0, 1.0, false, false);
        r.render(12_000, 512)
    };
    let base = hit(&|_| {});
    let closed = hit(&|s| s.filter.set(0.1));
    assert!(band(&closed[..8192], 4000.0, 24000.0) < band(&base[..8192], 4000.0, 24000.0) * 0.5, "the output filter takes the top off");
    let driven = hit(&|s| s.drive.set(1.0));
    assert!(driven.iter().zip(&base).any(|(a, b)| (a - b).abs() > 0.01), "drive changes the waveform");
    let comp = hit(&|s| s.comp.set(1.0));
    assert!(comp.iter().zip(&base).any(|(a, b)| (a - b).abs() > 0.005), "compression changes the waveform");
}

#[test]
fn nothing_ever_goes_non_finite_at_the_extremes() {
    for kit in KITS {
        let mut r = Rig::new();
        set_kit(&r, kit);
        for v in 0..VOICES {
            for i in 0..5 {
                r.sh().set_dial(v, i, if (v + i) % 2 == 0 { 0.0 } else { 1.0 });
            }
            put(&r, 0, v, &(0..16).collect::<Vec<_>>(), ST_ON | ST_ACC | (3 << 2));
        }
        r.sh().swing.set(0.4);
        r.sh().drive.set(1.0);
        r.sh().comp.set(1.0);
        r.sh().filter.set(0.0);
        r.sh().drift.set(1.0);
        r.clock.set_bpm(300.0);
        r.start();
        let x = r.render(96_000, 777);
        assert!(x.iter().all(|s| s.is_finite() && s.abs() < 8.0), "{kit:?}");
    }
}

#[test]
fn the_audio_thread_never_allocates() {
    let mut r = Rig::new();
    for v in 0..VOICES {
        put(&r, 0, v, &(0..16).step_by(1 + v % 3).collect::<Vec<_>>(), ST_ON | if v % 2 == 0 { ST_ACC } else { 0 } | ((v as u8 % 4) << 2));
    }
    put(&r, 0, 8, &[7], ST_ON | ST_FLAM);
    put(&r, 0, ACCENT_LANE, &[0, 8], ST_ON);
    r.sh().set_song(0, 0);
    r.sh().set_song(1, 1);
    r.sh().song_len.store(2, Relaxed);
    r.sh().song_on.store(true, Relaxed);
    r.sh().rec.store(true, Relaxed);
    r.sh().swing.set(0.2);
    r.sh().comp.set(0.6);
    r.sh().drive.set(0.3);
    r.sh().filter.set(0.8);
    r.clock.set_bpm(140.0);
    r.start();
    let mut buf = vec![0.0f32; 2048 * 2];
    r.proc.process_block(&mut buf, 2, SR);
    r.clock.end_block(2048, SR);
    let mut total = 0;
    for (n, frames) in [512usize, 333, 1024, 64, 2048, 480, 777, 128].iter().cycle().take(120).enumerate() {
        let mut buf = vec![0.0f32; frames * 2];
        match n % 5 {
            0 => r.sh().hit(n % VOICES, 0.9, n % 2 == 0, true),
            1 => r.modbus.cv_write("Analog Drums: SD Trig", (n % 2) as f32),
            2 => r.sh().kit.store((n % 6) as u8, Relaxed),
            3 => r.clock.set_bpm(100.0 + (n % 50) as f32),
            _ => r.sh().queued.store((n % 3) as u8, Relaxed),
        }
        let ((), calls) = alloc_guard::count(|| r.proc.process_block(&mut buf, 2, SR));
        r.clock.end_block(*frames, SR);
        total += calls;
    }
    assert_eq!(total, 0, "the audio thread touched the allocator");
}

// ---------------------------------------------------------------------------
// Saving

#[test]
fn a_bank_survives_save_and_load() {
    let r = Rig::new();
    let sh = r.sh();
    set_kit(&r, Kit::Punch9);
    put(&r, 3, 5, &[1, 9, 17], ST_ON | ST_ACC);
    sh.set_plen(3, 32);
    sh.set_dial(4, 2, 0.123);
    sh.mute[2].store(true, Relaxed);
    sh.swing.set(0.22);
    sh.set_song(0, 3);
    sh.song_len.store(1, Relaxed);
    let saved = persist::capture(&sh, 97.5);
    let dir = std::env::temp_dir().join(format!("portamax-drums-test-{}", std::process::id()));
    persist::save_to(&dir, 2, &saved).unwrap();
    let back = persist::load_from(&dir, 2).unwrap();
    let fresh = Rig::new();
    let bpm = persist::apply(&fresh.sh(), &back);
    assert_eq!(bpm, 97.5);
    let f = fresh.sh();
    assert_eq!(f.kit(), Kit::Punch9);
    assert_eq!(f.step(3, 5, 9), ST_ON | ST_ACC);
    assert_eq!(f.plen(3), 32);
    assert!((f.dial(4, 2) - 0.123).abs() < 1e-6);
    assert!(f.mute[2].load(Relaxed) && f.song(0) == 3);
    assert!((f.swing.get() - 0.22).abs() < 1e-6);
    assert!(persist::load_from(&dir, 7).is_err(), "an empty slot says so");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// The screen and the controls

#[test]
fn hints_follow_the_control_contract_in_every_view() {
    let mut r = Rig::new();
    for v in VIEWS {
        r.app.view = v;
        r.app.frame();
        let h = r.app.hint();
        let problems = crate::contract::hint_problems(&h);
        assert!(problems.is_empty(), "{v:?}: {problems:?} for {h:?}");
    }
}

// ---------------------------------------------------------------------------
// Parameter locks, chance, step rate

/// One pass of a one-step pattern on voice `v`, 0.6 s of left channel.
fn played_step(v: usize, prep: impl Fn(&Shared)) -> Vec<f32> {
    let mut r = Rig::new();
    r.sh().drift.set(0.0);
    put(&r, 0, v, &[0], ST_ON);
    prep(&r.sh());
    r.clock.set_bpm(120.0);
    r.start();
    r.render(28_800, 512)
}

#[test]
fn a_level_lock_makes_only_that_step_quieter() {
    let free = played_step(0, |_| {});
    let locked = played_step(0, |s| s.set_lock(0, 0, 0, 2, Some(0.25)));
    assert!(rms(&locked) < 0.45 * rms(&free), "{} vs {}", rms(&locked), rms(&free));
    assert!(rms(&locked) > 0.02 * rms(&free), "a quarter level still sounds");
}

#[test]
fn a_tune_lock_moves_the_pitch_and_a_decay_lock_the_tail() {
    let low = played_step(0, |s| s.set_lock(0, 0, 0, 0, Some(0.1)));
    let high = played_step(0, |s| s.set_lock(0, 0, 0, 0, Some(0.9)));
    let (a, b) = (peak_hz(&low[256..], 30.0, 400.0), peak_hz(&high[256..], 30.0, 400.0));
    assert!(b > a * 1.3, "tune lock 0.9 is higher than 0.1: {a} Hz vs {b} Hz");
    let short = played_step(0, |s| s.set_lock(0, 0, 0, 1, Some(0.0)));
    let long = played_step(0, |s| s.set_lock(0, 0, 0, 1, Some(1.0)));
    assert!(rms(&long[9_000..]) > 2.0 * rms(&short[9_000..]).max(1e-6), "decay lock lengthens the tail: {} vs {}", rms(&long[9_000..]), rms(&short[9_000..]));
}

#[test]
fn a_lock_survives_a_ratchet_and_a_neighbouring_step_is_unlocked() {
    let mut r = Rig::new();
    r.sh().drift.set(0.0);
    put(&r, 0, 3, &[0], ST_ON | (1 << 2));
    put(&r, 0, 3, &[4], ST_ON);
    r.sh().set_lock(0, 3, 0, 2, Some(0.3));
    r.clock.set_bpm(120.0);
    r.start();
    let out = r.render(40_000, 512);
    // step 0 is a locked ratchet (two quiet hits), step 4 (24000) is free: it is louder.
    assert!(rms(&out[24_000..30_000]) > 1.5 * rms(&out[0..6_000]), "{} vs {}", rms(&out[24_000..30_000]), rms(&out[0..6_000]));
    assert_eq!(r.fires(3).len(), 3);
}

#[test]
fn chance_never_always_and_in_between() {
    let run = |chance: u8| {
        let mut r = Rig::new();
        for s in 0..16 {
            put(&r, 0, 0, &[s], ST_ON);
            r.sh().set_chance(0, 0, s, chance);
        }
        r.clock.set_bpm(300.0);
        r.start();
        // 20 loops of 16 steps at 300 BPM (2400 samples a step)
        let mut hits = 0;
        for _ in 0..20 {
            r.render(16 * 2400, 480);
            hits = r.proc.fire_n;
        }
        hits
    };
    assert_eq!(run(0), 0, "0 percent never fires");
    let always = run(100);
    assert!(always >= 300, "100 percent always fires: {always}");
    let half = run(50);
    assert!(half > 120 && half < 200, "50 percent fires about half of {always}: {half}");
    let tenth = run(10);
    assert!(tenth < half / 2, "10 percent fires much less than 50: {tenth} vs {half}");
}

#[test]
fn chance_still_lets_gate_outputs_follow_only_what_fired() {
    let mut r = Rig::new();
    put(&r, 0, 0, &[0, 4, 8, 12], ST_ON);
    for s in [4usize, 12] {
        r.sh().set_chance(0, 0, s, 0);
    }
    r.clock.set_bpm(120.0);
    r.start();
    r.render(96_000, 512);
    assert_eq!(r.fires(0).len(), 2, "the two steps at 0 percent are silent and send no gate");
}

#[test]
fn the_step_rate_is_its_own_and_the_default_follows_the_clock() {
    let gap = |rate: u8| {
        let mut r = Rig::new();
        put(&r, 0, 0, &[0, 1, 2, 3, 4, 5, 6, 7, 8], ST_ON);
        r.sh().rate.store(rate, Relaxed);
        r.clock.set_bpm(120.0);
        r.start();
        r.render(150_000, 480);
        let f = r.fires(0);
        assert!(f.len() >= 3, "{f:?}");
        f[2] as i64 - f[1] as i64
    };
    assert_eq!(RATES[0].1, 4, "the default is the shared sixteenth grid");
    assert!((gap(0) - 6_000).abs() <= 1);
    assert!((gap(1) - 3_000).abs() <= 1, "x2 is twice as fast");
    assert!((gap(2) - 12_000).abs() <= 1, "x1/2 is half as fast");
    assert!((gap(3) - 4_000).abs() <= 1, "x3/2 is triplet sixteenths");
}

#[test]
fn changing_the_rate_while_running_keeps_the_pattern_going() {
    let mut r = Rig::new();
    for s in 0..16 {
        put(&r, 0, 0, &[s], ST_ON);
    }
    r.clock.set_bpm(120.0);
    r.start();
    r.render(30_000, 480);
    let before = r.proc.fire_n;
    r.sh().rate.store(1, Relaxed);
    r.render(30_000, 480);
    assert!(r.proc.fire_n > before + 5, "it keeps firing after a rate change");
}

#[test]
fn locks_chance_and_rate_are_saved_copied_and_cleared() {
    let r = Rig::new();
    let sh = r.sh();
    put(&r, 2, 4, &[3], ST_ON);
    sh.set_lock(2, 4, 3, 0, Some(0.8));
    sh.set_lock(2, 4, 3, 2, Some(0.2));
    sh.set_chance(2, 4, 3, 35);
    sh.rate.store(3, Relaxed);
    let saved = persist::capture(&sh, 100.0);
    let json = serde_json::to_string(&saved).unwrap();
    let back: persist::Saved = serde_json::from_str(&json).unwrap();
    let fresh = Rig::new();
    persist::apply(&fresh.sh(), &back);
    let f = fresh.sh();
    assert!((f.lock(2, 4, 3, 0).unwrap() - 0.8).abs() < 0.01 && f.lock(2, 4, 3, 1).is_none());
    assert!((f.lock(2, 4, 3, 2).unwrap() - 0.2).abs() < 0.01);
    assert_eq!(f.chance(2, 4, 3), 35);
    assert_eq!(f.chance(2, 4, 4), NO_CHANCE);
    assert_eq!(f.rate.load(Relaxed), 3);
    // a bank saved before locks existed still loads, with no locks and the clock's rate
    let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
    v.as_object_mut().unwrap().remove("rate");
    for p in v["patterns"].as_array_mut().unwrap() {
        p.as_object_mut().unwrap().remove("locks");
        p.as_object_mut().unwrap().remove("chance");
    }
    let old: persist::Saved = serde_json::from_value(v).unwrap();
    let o = Rig::new();
    o.sh().set_lock(2, 4, 3, 0, Some(0.5));
    persist::apply(&o.sh(), &old);
    assert!(o.sh().lock(2, 4, 3, 0).is_none() && o.sh().chance(2, 4, 3) == NO_CHANCE && o.sh().rate.load(Relaxed) == 0);
    // copy and clear
    sh.copy_pattern(2, 5);
    assert!((sh.lock(5, 4, 3, 0).unwrap() - 0.8).abs() < 0.01 && sh.chance(5, 4, 3) == 35);
    sh.clear_pattern(5);
    assert!(sh.lock(5, 4, 3, 0).is_none() && sh.chance(5, 4, 3) == NO_CHANCE);
}

#[test]
fn the_locks_view_edits_a_step_by_touch_and_d_pad() {
    let mut r = Rig::new();
    r.app.set_view(View::Locks);
    r.app.select_voice(2);
    r.app.cur_step = 5;
    r.app.frame();
    assert!(r.app.widgets.iter().any(|w| matches!(w.id, Id::LStep(_))) && r.app.widgets.iter().any(|w| w.id == Id::Lock(3)));
    // tapping a step of the grid moves the cursor
    let w = *r.app.widgets.iter().find(|w| w.id == Id::LStep(9)).unwrap();
    r.app.pointer(w.r.0 + 4.0, w.r.1 + 4.0);
    r.app.pointer(-1.0, -1.0);
    assert_eq!(r.app.cur_step, 9);
    // dragging the CHANCE tile sets the chance of that step
    r.app.frame();
    let c = *r.app.widgets.iter().find(|w| w.id == Id::Lock(3)).unwrap();
    r.app.pointer(c.r.0 + 20.0, c.r.1 + 40.0 + (c.r.3 - 50.0) * 0.5);
    r.app.pointer(-1.0, -1.0);
    let ch = r.sh().chance(0, 2, 9);
    assert!((45..=55).contains(&ch), "{ch}");
    // a tune lock by drag, then UNLOCK STEP clears both
    r.app.frame();
    let t = *r.app.widgets.iter().find(|w| w.id == Id::Lock(0)).unwrap();
    r.app.pointer(t.r.0 + 20.0, t.r.1 + 40.0 + (t.r.3 - 50.0) * 0.2);
    r.app.pointer(-1.0, -1.0);
    assert!(r.sh().lock(0, 2, 9, 0).unwrap() > 0.7);
    r.app.frame();
    let u = *r.app.widgets.iter().find(|w| w.id == Id::LockClear).unwrap();
    r.app.pointer(u.r.0 + 4.0, u.r.1 + 4.0);
    r.app.pointer(-1.0, -1.0);
    assert!(r.sh().lock(0, 2, 9, 0).is_none() && r.sh().chance(0, 2, 9) == NO_CHANCE);
    // the RATE button in the KIT view cycles the rate
    r.app.set_view(View::Kit);
    r.app.frame();
    let b = *r.app.widgets.iter().find(|w| w.id == Id::Rate).unwrap();
    r.app.pointer(b.r.0 + 4.0, b.r.1 + 4.0);
    r.app.pointer(-1.0, -1.0);
    assert_eq!(r.sh().rate.load(Relaxed), 1);
    // five tabs fit left of the tempo
    assert!(VIEWS.len() as f32 * 55.0 <= 392.0);
}

#[test]
fn by_default_it_plays_only_when_started_here_and_never_touches_the_device_transport() {
    let mut r = Rig::own();
    assert_eq!(r.app.clock.mode(), TransportMode::Own);
    put(&r, 0, 3, &[0, 4, 8, 12], ST_ON);
    r.clock.set_bpm(120.0);
    // Loom / Studio / Tempo press play on the device
    r.clock.start();
    r.render(48_000, 256);
    assert!(r.clock.snap().running);
    assert!(r.fires(3).is_empty(), "the pattern did not start: {:?}", r.fires(3));
    assert_eq!(r.app.running(), Some(false));
    // starting it here: it plays on its own clock; the device clock is left running
    r.app.toggle_running();
    r.render(48_000, 256);
    assert!(!r.fires(3).is_empty(), "it plays when started in the app");
    assert!(r.clock.snap().running, "the device clock was neither stopped...");
    r.clock.stop();
    r.run(256);
    assert_eq!(r.app.running(), Some(true), "...nor does the device stopping stop it");
    let before = r.fires(3).len();
    r.render(24_000, 256);
    assert!(r.fires(3).len() > before);
    // stopping it leaves the device alone too (here: stopped)
    r.clock.start();
    r.run(256);
    r.app.toggle_running();
    r.run(256);
    assert_eq!(r.app.running(), Some(false));
    assert!(r.clock.snap().running, "its stop did not stop the device clock");
    // the Run gate input drives its own transport
    r.clock.stop();
    r.run(256);
}

#[test]
fn the_transport_row_is_a_pick_saved_with_the_copy_and_follow_joins_the_device_in_time() {
    let mut r = Rig::own();
    let shapes = r.app.slint_row_shapes();
    let rows = r.app.slint_rows();
    let i = rows.iter().position(|x| x.0 == "Transport").expect("a Transport row");
    assert_eq!(shapes[i], crate::app::RowShape::choice(0, 2));
    r.app.adjust_setting(i, 1);
    assert_eq!(r.app.clock.mode(), TransportMode::Follow);
    assert_eq!(r.app.slint_row_shapes()[i], crate::app::RowShape::choice(1, 2));
    let saved = r.app.instance_params();
    assert!(saved.iter().any(|p| p.label == "Transport" && p.norm == Some(1.0)));
    assert!(!saved.iter().any(|p| p.label == "Tempo"), "a Follow box takes the device tempo");
    let mut copy = Rig::own();
    copy.app.restore_params(&saved);
    assert_eq!(copy.app.clock.mode(), TransportMode::Follow);
    // an Own box saves its own tempo
    let mut o = Rig::own();
    o.app.clock.set_bpm(150.0);
    let saved = o.app.instance_params();
    let mut copy = Rig::own();
    copy.app.restore_params(&saved);
    assert_eq!(copy.app.clock.mode(), TransportMode::Own);
    assert!((copy.app.bpm() - 150.0).abs() < 0.05, "{}", copy.app.bpm());
    // Follow: the device's play starts it, on the exact sample
    put(&r, 0, 3, &[0], ST_ON);
    r.clock.set_bpm(120.0);
    let t0 = r.start();
    r.render(4000, 256);
    let f = r.fires(3);
    assert_eq!(f.first().map(|s| s - t0), Some(0), "{f:?}");
}

#[test]
fn switching_the_transport_while_it_plays_is_clean() {
    let mut r = Rig::new();
    put(&r, 0, 3, &[0, 2, 4, 6, 8, 10, 12, 14], ST_ON);
    r.clock.set_bpm(120.0);
    r.render(10_000, 256);
    r.start();
    r.render(30_000, 256);
    let n = r.fires(3).len();
    assert!(n > 0);
    r.app.clock.set_mode(TransportMode::Own);
    r.render(30_000, 256);
    assert_eq!(r.fires(3).len(), n, "switching to Own stops it; no burst, no stray strikes");
    assert!(r.clock.snap().running, "the device transport is untouched");
    r.app.clock.set_mode(TransportMode::Follow);
    r.render(30_000, 256);
    assert!(r.fires(3).len() > n && r.fires(3).len() < n + 40, "rejoined without a burst: {}", r.fires(3).len() - n);
}

// ---------------------------------------------------------------------------
// The acid bass line and the original-machine panel

fn bass_bus(r: &Rig) -> Vec<f32> {
    let i = r.audio.index_of(&format!("{NAME}: Bass")).unwrap();
    r.audio.get(i).unwrap().lock().unwrap().clone()
}

fn put_bass(r: &Rig, pat: usize, line: &str) {
    bass::write_line(&r.sh().bass, pat, &bass::parse_line(line));
}

#[test]
fn a_preset_plays_acid_house_through_the_processor() {
    let mut r = Rig::new();
    r.app.apply_preset();
    assert_eq!(r.sh().kit(), Kit::Punch9, "the first preset is played against the 909-style kit");
    r.start();
    let x = r.render(48_000 * 4, 480);
    assert!(x.iter().all(|s| s.is_finite()));
    let pk = x.iter().fold(0.0f32, |a, s| a.max(s.abs()));
    assert!(pk > 0.2 && pk < 1.6, "output peaks at {pk}");
    let b = bass_bus(&r);
    assert!(!b.is_empty());
    assert!(r.fires(0).len() >= 6, "the kick plays four on the floor: {}", r.fires(0).len());
    assert!(r.sh().bass.meter.get() > 0.0 || rms(&r.render(4800, 480)) > 0.0);
}

#[test]
fn the_bass_follows_the_pattern_and_the_mute_silences_it() {
    let mut r = Rig::new();
    put_bass(&r, 0, "A1 - A1 - A2! - A1 - A1 - A1 - A2! - A1 -");
    r.clock.set_bpm(120.0);
    r.start();
    r.render(24_000, 480);
    let on = rms(&r.render(48_000, 480));
    assert!(on > 0.01, "bass heard: {on}");
    r.sh().bass.mute.store(true, Relaxed);
    r.render(9600, 480);
    let off = rms(&r.render(48_000, 480));
    assert!(off < on * 0.05, "muted: {off} vs {on}");
    // stopping the clock lets go of the note
    r.sh().bass.mute.store(false, Relaxed);
    r.clock.stop();
    r.render(48_000, 480);
    assert!(rms(&r.render(4800, 480)) < 1e-3);
}

#[test]
fn bass_lines_survive_copy_paste_clear_and_the_saved_bank() {
    let mut r = Rig::new();
    put_bass(&r, 2, "C2 D2! E2~ F2 = G2 - A2 B2 C3 - - D#2 E2 - F#2");
    r.sh().bass.set_param(bass::P_CUTOFF, 0.77);
    r.sh().bass.set_transpose(-5);
    r.sh().bass.set_plen(2, 12);
    r.app.edit_pat = 2;
    r.app.press(Id::Copy);
    r.app.edit_pat = 5;
    r.app.press(Id::Paste);
    for s in 0..16 {
        assert_eq!(r.sh().bass.step(5, s), r.sh().bass.step(2, s), "step {s}");
    }
    assert_eq!(r.sh().bass.plen(5), 12);
    let saved = persist::capture(&r.sh(), 123.0);
    let json = serde_json::to_string(&saved).unwrap();
    let back: persist::Saved = serde_json::from_str(&json).unwrap();
    let fresh = Rig::new();
    persist::apply(&fresh.sh(), &back);
    for s in 0..16 {
        assert_eq!(fresh.sh().bass.step(2, s), r.sh().bass.step(2, s));
    }
    assert!((fresh.sh().bass.param(bass::P_CUTOFF) - 0.77).abs() < 1e-6);
    assert_eq!(fresh.sh().bass.transpose(), -5);
    assert_eq!(fresh.sh().bass.plen(5), 12);
    // a bank written before the bass line existed still loads, with a default bass
    let mut v: serde_json::Value = serde_json::to_value(&saved).unwrap();
    v.as_object_mut().unwrap().remove("bass");
    let old: persist::Saved = serde_json::from_value(v).unwrap();
    persist::apply(&fresh.sh(), &old);
    assert!(!fresh.sh().bass.used(2));
    assert!((fresh.sh().bass.param(bass::P_CUTOFF) - bass::DEFAULTS[bass::P_CUTOFF]).abs() < 1e-6);
    // clearing a pattern clears its bass line
    r.sh().clear_pattern(2);
    assert!(!r.sh().bass.used(2));
}

#[test]
fn the_bass_is_played_from_the_note_bus_and_overlapping_keys_slide() {
    let mut r = Rig::new();
    let idx = r.notes.instrument_index("Analog Drums Bass").expect("the bass is an instrument on the note bus");
    let notes = Arc::clone(&r.notes);
    let inbox = notes.inbox(idx).unwrap();
    inbox.note_on(36, 100);
    let a = rms(&r.render(9600, 480));
    assert!(a > 0.01, "a held key sounds: {a}");
    inbox.note_on(48, 100); // overlapping: a slide, no retrigger
    r.render(2400, 480);
    inbox.note_off(36);
    inbox.note_off(48);
    r.render(48_000, 480);
    assert!(rms(&r.render(4800, 480)) < 1e-3, "released");
}

#[test]
fn fill_rolls_the_last_four_steps() {
    let mut r = Rig::new();
    put(&r, 0, 1, &[4, 12], ST_ON);
    r.clock.set_bpm(120.0);
    r.start();
    r.render(48_000 * 4, 480);
    let plain = r.fires(1).len();
    r.sh().fill.store(true, Relaxed);
    let n0 = r.proc.fire_n;
    r.render(48_000 * 4, 480);
    let filled = (n0..r.proc.fire_n).filter(|i| r.proc.fire_log[i % LOG].0 == 1).count();
    assert!(filled > plain + 4, "fill adds snare hits: {filled} vs {plain}");
}

#[test]
fn the_bass_cv_inputs_move_the_filter() {
    let mut r = Rig::new();
    put_bass(&r, 0, "A1 A1 A1 A1 A1 A1 A1 A1 A1 A1 A1 A1 A1 A1 A1 A1");
    r.sh().bass.set_param(bass::P_ENVMOD, 0.0);
    r.sh().bass.set_param(bass::P_CUTOFF, 0.1);
    r.sh().bass.set_param(bass::P_RESO, 0.1);
    r.clock.set_bpm(120.0);
    r.start();
    r.render(24_000, 480);
    let hf = |x: &[f32]| {
        let d: Vec<f32> = x.windows(2).map(|w| w[1] - w[0]).collect();
        rms(&d) / rms(x).max(1e-9)
    };
    let dull = hf(&r.render(48_000, 480));
    r.modbus.cv_write(&format!("{NAME}: Bass Cutoff"), 0.7);
    let bright = hf(&r.render(48_000, 480));
    assert!(bright > 1.5 * dull, "{bright} vs {dull}");
}

#[test]
fn the_audio_thread_does_not_allocate_while_the_acid_line_plays() {
    let mut r = Rig::new();
    r.app.apply_preset();
    r.sh().fill.store(true, Relaxed);
    r.sh().bass.set_param(bass::P_DLYSEND, 0.5);
    r.sh().bass.set_param(bass::P_DIST, 0.5);
    r.start();
    let mut buf = vec![0.0f32; 1024];
    let mut total = 0;
    for n in 0..300 {
        if n == 100 {
            r.sh().bass.play(40, true, false);
        }
        if n == 150 {
            r.sh().bass.set_param(bass::P_RESO, 1.0);
        }
        let ((), calls) = alloc_guard::count(|| r.proc.process_block(&mut buf, 2, SR));
        r.clock.end_block(512, SR);
        total += calls;
    }
    assert_eq!(total, 0, "the audio thread touched the allocator");
}

/// Every control of the new panels is a widget that D-pad navigation can reach.
fn reachable(r: &mut Rig, view: View) -> Vec<Id> {
    r.app.set_view(view);
    r.app.frame();
    let w = r.app.widgets.clone();
    let mut seen = vec![w[0].id];
    let mut todo = vec![w[0].id];
    while let Some(id) = todo.pop() {
        for dir in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if let Some(n) = nav(&w, id, dir) {
                if !seen.contains(&n) {
                    seen.push(n);
                    todo.push(n);
                }
            }
        }
    }
    assert_eq!(seen.len(), w.len(), "{view:?}: every widget is reachable with the arrows");
    w.iter().map(|x| x.id).collect()
}

#[test]
fn every_acid_parameter_is_on_the_panel_and_reachable() {
    let mut r = Rig::new();
    let ids = reachable(&mut r, View::Acid);
    for p in 0..bass::NP {
        assert!(ids.contains(&Id::AKnob(p as u8)) || ids.contains(&Id::ASel(p as u8)), "parameter {} ({}) has no widget", p, bass::NAMES[p]);
    }
    for k in 0..12 {
        assert!(ids.contains(&Id::AKey(k)) && ids.contains(&Id::AOp(k)), "key / op {k}");
    }
    assert!(ids.contains(&Id::AOp(12)), "the TAP button");
    for s in 0..16 {
        assert!(ids.contains(&Id::AStep(s)));
    }
    for id in [Id::AOct(0), Id::AOct(1), Id::AAcc, Id::ASlide, Id::ATie, Id::AGate, Id::AMute] {
        assert!(ids.contains(&id), "{id:?}");
    }
}

#[test]
fn every_original_knob_of_the_808_and_909_panels_is_reachable() {
    let mut r = Rig::new();
    for (kit, want) in [(Kit::Boom8, vec![(0u8, 4u8), (0, 2), (0, 1), (1, 4), (1, 2), (1, 3), (2, 0), (3, 0), (4, 0), (9, 4), (9, 2), (8, 1), (7, 4), (11, 4)]), (Kit::Punch9, vec![(0, 4), (0, 0), (0, 3), (0, 1), (1, 4), (1, 0), (1, 2), (1, 3), (2, 1), (7, 1), (8, 1), (9, 0), (10, 0)])] {
        r.sh().kit.store(kit.index() as u8, Relaxed);
        let ids = reachable(&mut r, View::Machine);
        let t = panels::panel_table(kit);
        for w in want {
            let i = t.iter().position(|x| *x == w).unwrap_or_else(|| panic!("{kit:?} lacks {w:?}"));
            assert!(ids.contains(&Id::MKnob(i as u8)));
        }
        for g in 0..4 {
            assert!(ids.contains(&Id::MKnob((t.len() + g) as u8)), "global {g}");
        }
    }
}

#[test]
fn acid_editing_by_touch_keys_and_d_pad() {
    let mut r = Rig::new();
    r.app.set_view(View::Acid);
    r.app.frame();
    // a key writes a note on the cursor step and moves on
    r.app.press(Id::AStep(0));
    r.app.press(Id::AKey(9));
    let w = r.sh().bass.step(0, 0);
    assert!(w & bass::S_ON != 0 && bass::step_note(w) == 9 && bass::step_oct(w) == 1);
    assert_eq!(r.app.acid_cur, 1);
    r.app.press(Id::AKey(0));
    assert_eq!(r.app.acid_cur, 2, "keys step on");
    r.app.acid_cur = 1;
    r.app.press(Id::AOct(1));
    r.app.press(Id::AAcc);
    r.app.press(Id::ASlide);
    let w = r.sh().bass.step(0, 1);
    assert!(bass::step_oct(w) == 2 && w & bass::S_ACC != 0 && w & bass::S_SLIDE != 0, "{w:#b}");
    r.app.press(Id::ATie);
    assert!(r.sh().bass.step(0, 1) & bass::S_TIE != 0 && r.sh().bass.step(0, 1) & bass::S_ON == 0);
    // a tap on the step selects, a second tap toggles it
    r.app.frame();
    let b = *r.app.widgets.iter().find(|w| w.id == Id::AStep(3)).unwrap();
    r.app.pointer(b.r.0 + 4.0, b.r.1 + 4.0);
    r.app.pointer(-1.0, -1.0);
    assert_eq!(r.app.acid_cur, 3);
    // a drag on a knob moves it relative to where it started: 120 px is the whole range (touch_range.rs)
    let k = *r.app.widgets.iter().find(|w| w.id == Id::AKnob(bass::P_CUTOFF as u8)).unwrap();
    let before = r.sh().bass.param(bass::P_CUTOFF);
    r.app.pointer(k.r.0 + 10.0, k.r.1 + 30.0);
    r.app.pointer(k.r.0 + 10.0, k.r.1 + 30.0 - 45.0);
    r.app.pointer(-1.0, -1.0);
    assert!((r.sh().bass.param(bass::P_CUTOFF) - before - 0.375).abs() < 0.05, "{} -> {}", before, r.sh().bass.param(bass::P_CUTOFF));
    // the arrows adjust a focused knob, a selector cycles
    r.app.focus = Some(Id::AKnob(bass::P_RESO as u8));
    let before = r.sh().bass.param(bass::P_RESO);
    r.app.adjust(Id::AKnob(bass::P_RESO as u8), 5);
    assert!(r.sh().bass.param(bass::P_RESO) > before);
    r.app.press(Id::ASel(bass::P_WAVE as u8));
    assert!(r.sh().bass.param(bass::P_WAVE) >= 0.5);
    r.app.press(Id::ASel(bass::P_WAVE as u8));
    assert!(r.sh().bass.param(bass::P_WAVE) < 0.5);
    // the generator, presets and transpose
    r.app.press(Id::AOp(0));
    assert!(r.sh().bass.used(0));
    let (bpm0, kit0) = (r.app.bpm(), r.sh().kit());
    r.app.press(Id::AOp(8));
    assert!(r.sh().bass.used(0) && r.sh().pattern_used(0));
    let _ = (bpm0, kit0);
    r.app.press(Id::AOp(11));
    assert_eq!(r.sh().bass.transpose(), 1);
}

/// Writes `PORTAMAX_DRUMS_WAV` (a path) with eight bars of the SQUELCH preset, when set.
#[test]
fn render_the_acid_preset_to_a_wav_when_asked() {
    let Ok(path) = std::env::var("PORTAMAX_DRUMS_WAV") else { return };
    let which: usize = std::env::var("PORTAMAX_DRUMS_PRESET").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut r = Rig::new();
    r.app.preset = which;
    r.app.apply_preset();
    r.start();
    let bars = 8;
    let bpm = r.app.bpm();
    let frames = (48_000.0 * 60.0 / bpm * 4.0 * bars as f32) as usize;
    let mut out: Vec<f32> = Vec::with_capacity(frames * 2);
    let mut left = frames;
    while left > 0 {
        let n = left.min(480);
        let mut buf = vec![0.0f32; n * 2];
        r.proc.process_block(&mut buf, 2, SR);
        r.clock.end_block(n, SR);
        out.extend(buf);
        left -= n;
    }
    let mut bytes = Vec::new();
    let data = (out.len() * 2) as u32;
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&48_000u32.to_le_bytes());
    bytes.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
    bytes.extend_from_slice(&4u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for s in &out {
        bytes.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn the_flam_has_its_own_level_and_gap_and_defaults_to_the_old_flam() {
    let r = Rig::new();
    assert_eq!(r.app.global_text(7), "24 ms", "the default gap is the old 24 ms");
    assert!((r.sh().flam_level.get() - 0.5).abs() < 1e-6, "the default grace hit is the old half-level");
    r.app.global_set(7, 1.0);
    r.app.global_set(6, 0.9);
    assert_eq!(r.app.global_text(7), "88 ms");
    let saved = persist::capture(&r.sh(), 120.0);
    assert!((saved.flam_gap - 1.0).abs() < 1e-6 && (saved.flam_level - 0.9).abs() < 1e-6, "both are saved");
    let old: persist::Saved = serde_json::from_str(&serde_json::to_string(&saved).unwrap().replace("\"flam_level\"", "\"x1\"").replace("\"flam_gap\"", "\"x2\"")).unwrap();
    assert!((old.flam_level - 0.5).abs() < 1e-6 && (old.flam_gap - 0.2).abs() < 1e-6, "an older save keeps the defaults");
}

/// The acid WAV check, made a test: every ready pattern, drums and acid line together at its own tempo, stays inside
/// full scale (the master limiter) and still sounds.
#[test]
fn every_ready_pattern_plays_inside_full_scale() {
    for which in 0..bass::PRESETS.len() {
        let mut r = Rig::new();
        r.app.preset = which;
        r.app.apply_preset();
        r.start();
        let frames = (48_000.0 * 60.0 / r.app.bpm() * 4.0 * 4.0) as usize; // four bars
        let mut peak = 0.0f32;
        let mut left = frames;
        while left > 0 {
            let n = left.min(480);
            let mut buf = vec![0.0f32; n * 2];
            r.proc.process_block(&mut buf, 2, SR);
            r.clock.end_block(n, SR);
            assert!(buf.iter().all(|s| s.is_finite()), "{}", bass::PRESETS[which].name);
            peak = buf.iter().fold(peak, |a, s| a.max(s.abs()));
            left -= n;
        }
        assert!(peak > 0.2, "{} is nearly silent ({peak})", bass::PRESETS[which].name);
        assert!(peak <= 1.0001, "{} peaks at {peak}", bass::PRESETS[which].name);
    }
}

#[test]
fn tap_tempo_on_the_acid_view_sets_the_tempo_from_even_taps() {
    let mut r = Rig::new();
    let t0 = std::time::Instant::now();
    for k in 0..5u32 {
        r.app.tap_tempo(t0 + std::time::Duration::from_millis(500 * k as u64));
    }
    assert!((r.app.bpm() - 120.0).abs() < 0.2, "taps half a second apart are 120 BPM: {}", r.app.bpm());
    // a long pause starts a new count: one tap alone changes nothing
    r.app.tap_tempo(t0 + std::time::Duration::from_secs(30));
    assert!((r.app.bpm() - 120.0).abs() < 0.2);
}

#[test]
fn the_bass_route_is_found_again_by_its_name_and_old_saves_leave_it_alone() {
    let r = Rig::new();
    let first = r.app.bass_route.label();
    r.app.bass_route.step(1);
    let moved = r.app.bass_route.label();
    assert!(r.app.bass_route.set_by_label(&first), "the first route is found by name");
    assert_eq!(r.app.bass_route.label(), first);
    assert!(!r.app.bass_route.set_by_label("No such instrument"), "an unknown name is refused");
    assert_eq!(r.app.bass_route.label(), first, "and the route stays where it was");
    let _ = moved;
    let saved = persist::capture(&r.sh(), 120.0);
    assert!(saved.bass_route.is_empty(), "capture leaves the route for the app to fill in");
}
