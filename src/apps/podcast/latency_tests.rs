//! PODCAST, third round: the cleanup's delay is taken out of the recording (stems and master land on real time, with
//! either engine and with cleanup off), the monitoring latency is one reported value, and the RNNoise state is built off
//! the audio thread (the classic engine is heard until it arrives, the audio callback never allocates or waits).

use super::clean::*;
use super::dsp::Limiter;
use super::engine::*;
use super::extra_tests::voice;
use super::params::*;
use super::tests::{rig, Rig};
use super::*;
use crate::apps::studio::tests::alloc_guard;
use std::f32::consts::TAU;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};

const BLOCK: usize = 128;

fn bed(amp: f32, n: usize, seed: u32) -> Vec<f32> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            amp * (((s >> 8) as f32 / 8_388_608.0) - 1.0)
        })
        .collect()
}

fn read_wav(path: &Path) -> Vec<Vec<f32>> {
    let mut r = hound::WavReader::open(path).unwrap();
    let ch = r.spec().channels as usize;
    let all: Vec<f32> = r.samples::<i32>().map(|s| s.unwrap() as f32 / 8_388_607.0).collect();
    (0..ch).map(|c| all.iter().skip(c).step_by(ch).cloned().collect()).collect()
}

fn argmax(x: &[f32]) -> usize {
    x.iter().enumerate().max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap()).map(|a| a.0).unwrap_or(0)
}

/// The lag (in samples) at which `y` best matches `x`: positive when `y` is later.
fn lag_of(x: &[f32], y: &[f32], from: usize, len: usize) -> i32 {
    let mut best = (f32::MIN, 0i32);
    for lag in -300i32..=300 {
        let mut s = 0.0f32;
        for n in from..from + len {
            let m = n as i32 + lag;
            if m >= 0 && (m as usize) < y.len() {
                s += x[n] * y[m as usize];
            }
        }
        if s > best.0 {
            best = (s, lag);
        }
    }
    best.1
}

/// One process call of 128 frames at `rate`, `x` into mic 1; the stereo output.
fn block(r: &mut Rig, rate: f32, buf: &Arc<Mutex<Vec<f32>>>, x: &[f32]) -> Vec<f32> {
    {
        let mut b = buf.lock().unwrap();
        b.clear();
        b.extend_from_slice(x);
        b.resize(BLOCK, 0.0);
    }
    let mut out = vec![0.0f32; BLOCK * 2];
    r.p.process(&mut out, 2, rate);
    out
}

/// Runs blocks (a millisecond apart, like a callback) until every channel asking for RNNoise has its state installed.
fn wait_rnn(r: &mut Rig, rate: f32, buf: &Arc<Mutex<Vec<f32>>>) {
    for _ in 0..2000 {
        r.a.prepare_rnn();
        let _ = block(r, rate, buf, &[]);
        if (0..N_CH).all(|c| r.a.sh.pick(cp(c, C_ENGINE)) != 1 || r.a.sh.rnn_stage[c].load(Relaxed) == RNN_INSTALLED) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("the RNNoise state was never delivered");
}

#[derive(Clone, Copy, Debug)]
struct Case {
    rate: f32,
    clean: Option<(Engine, f32)>,
    limiter: bool,
}

struct Taken {
    stem: Vec<f32>,
    master: Vec<Vec<f32>>,
    cue: Option<u32>,
    pushed: usize,
}

/// A take through the app: half a second of a quiet bed first (so every engine has settled and is heard), then REC,
/// then `x` on mic 1, a marker pressed in the block where `mark_at` falls, and STOP.
fn record(case: Case, x: &[f32], mark_at: Option<usize>) -> Taken {
    let mut r = rig();
    // the files at the desk's own rate: the tests below count samples in the desk's time
    r.a.sh.set_rec_format(&super::record::RecFormat::at_rate(case.rate as u32));
    r.a.sh.apply_preset(0, 0);
    r.a.sh.set(cp(0, C_LEVEL), 0.0);
    r.a.sh.src[0].store(0, Relaxed);
    r.a.sh.set(G_LIMIT, if case.limiter { 1.0 } else { 0.0 });
    if let Some((e, purify)) = case.clean {
        r.a.sh.set(cp(0, C_CLEAN), 1.0);
        r.a.sh.set(cp(0, C_ENGINE), if e == Engine::Rnn { 1.0 } else { 0.0 });
        r.a.sh.set(cp(0, C_PURIFY), purify);
        r.a.sh.set(cp(0, C_DEREV), 0.0);
        r.a.sh.set(cp(0, C_DEPLO), 0.0);
    }
    let buf = Arc::new(Mutex::new(Vec::new()));
    *r.a.sh.inputs[0].lock().unwrap() = Some(Arc::clone(&buf));
    let noise = bed(1e-4, (case.rate * 3.0) as usize + x.len() + 4096, 7);
    let mut at = 0usize;
    let warm = (case.rate * 0.5) as usize / BLOCK;
    for _ in 0..warm {
        let _ = block(&mut r, case.rate, &buf, &noise[at..at + BLOCK]);
        at += BLOCK;
    }
    wait_rnn(&mut r, case.rate, &buf);
    for _ in 0..warm {
        let _ = block(&mut r, case.rate, &buf, &noise[at..at + BLOCK]);
        at += BLOCK;
    }
    r.a.start_take();
    let blocks = x.len().div_ceil(BLOCK) + 4;
    for k in 0..blocks {
        if mark_at.map(|m| m / BLOCK == k).unwrap_or(false) {
            r.a.mark();
        }
        let from = (k * BLOCK).min(x.len());
        let to = ((k + 1) * BLOCK).min(x.len());
        let mixed: Vec<f32> = (0..BLOCK).map(|i| noise[at + i] + x.get(from + i).filter(|_| from + i < to).copied().unwrap_or(0.0)).collect();
        let _ = block(&mut r, case.rate, &buf, &mixed);
        at += BLOCK;
    }
    r.a.stop_take();
    let dir = r.a.last.as_ref().unwrap().dir.clone();
    let stem = read_wav(&dir.join("mic-1.wav")).remove(0);
    let master = read_wav(&dir.join("master.wav"));
    let cue = super::record::read_cues(&dir.join("master.wav")).first().map(|c| c.0);
    Taken { stem, master, cue, pushed: blocks * BLOCK }
}

fn impulse_signal(at: usize, n: usize) -> Vec<f32> {
    let mut x = vec![0.0; n];
    x[at] = 0.5;
    x
}

// ------------------------------------------------------------------------------------------------ the recording

#[test]
fn the_latency_is_one_reported_value() {
    // the cleanup delay, the limiter's look-ahead and their sum, for the rates the desk runs at
    for rate in [48_000.0f32, 44_100.0, 96_000.0] {
        let l = path_latency(rate);
        assert_eq!(l.stem, Cleaner::latency_at(rate));
        assert_eq!(l.master, l.stem + Limiter::latency_at(rate));
        assert_eq!(Cleaner::new(rate).latency(), l.stem);
        assert_eq!(Limiter::new(rate).latency(), Limiter::latency_at(rate));
    }
    let l = path_latency(48_000.0);
    assert_eq!((l.stem, l.master), (960, 1031), "20.0 ms to the stems, 21.5 ms to the master at 48 kHz");
    // the audio thread publishes it, and republishes it at another host rate
    let mut r = rig();
    assert_eq!(r.a.sh.lat_stem.load(Relaxed), 960);
    let buf = Arc::new(Mutex::new(Vec::new()));
    let _ = block(&mut r, 44_100.0, &buf, &[]);
    let l = path_latency(44_100.0);
    assert_eq!((r.a.sh.lat_stem.load(Relaxed) as usize, r.a.sh.lat_master.load(Relaxed) as usize), (l.stem, l.master));
    assert!(l.stem < 960, "44.1 kHz: {} frames", l.stem);
}

#[test]
fn an_impulse_is_at_the_same_sample_in_the_stem_and_the_master_with_cleanup_off_and_with_either_engine() {
    let at = 6000;
    let x = impulse_signal(at, 12_000);
    for rate in [48_000.0f32, 44_100.0] {
        for limiter in [true, false] {
            // off; classic and RNNoise with PURIFY at 0 (a transparent engine: the impulse itself, not a smeared copy)
            for clean in [None, Some((Engine::Classic, 0.0)), Some((Engine::Rnn, 0.0))] {
                let case = Case { rate, clean, limiter };
                let t = record(case, &x, None);
                let s = argmax(&t.stem);
                let m = argmax(&t.master[0]);
                assert!((s as i64 - at as i64).abs() <= 1, "{case:?}: the stem's impulse is at {s}, not {at}");
                assert!((m as i64 - at as i64).abs() <= 1, "{case:?}: the master's impulse is at {m}, not {at}");
                assert!((t.stem[s] - 0.5).abs() < 0.02 && (t.master[0][m] - 0.5).abs() < 0.02, "{case:?}: the level survives ({} {})", t.stem[s], t.master[0][m]);
                // the files end together: the stem is as long as the master, and both are the take minus the latency
                assert_eq!(t.stem.len(), t.master[0].len(), "{case:?}");
                assert_eq!(t.stem.len(), t.pushed - path_latency(rate).master, "{case:?}");
            }
        }
    }
}

#[test]
fn a_voice_through_the_cleanup_lines_up_with_the_input_with_either_engine() {
    // the engines at work (PURIFY half way) shape the waveform, so the match is by cross-correlation against the same
    // voice recorded with cleanup off. Transparent settings are held to one sample of the real time by the impulse test.
    for rate in [48_000.0f32, 44_100.0] {
        let v = voice(rate, 1.0, -20.0);
        let mut x = vec![0.0; 4000];
        x.extend(&v);
        x.extend(vec![0.0; 4000]);
        // the reference: cleanup off. With cleanup on the voice goes through the de-plosive's Linkwitz-Riley split, an
        // all-pass whose phase at 110 Hz moves the correlation peak by about four samples (0.08 ms) without delaying the
        // signal (an impulse stays on its sample, see above), so the cleaned stem is held to within six of the uncleaned
        let off = record(Case { rate, clean: None, limiter: true }, &x, None);
        let lag_off = lag_of(&x, &off.stem, 4000, v.len());
        for engine in [Engine::Classic, Engine::Rnn] {
            let case = Case { rate, clean: Some((engine, 0.5)), limiter: true };
            let t = record(case, &x, None);
            let lag = lag_of(&x, &t.stem, 4000, v.len());
            let lag_m = lag_of(&x, &t.master[0], 4000, v.len());
            eprintln!("podcast: {engine:?} at {rate}: the cleaned stem is {lag:+} samples from the input, the master {lag_m:+} (cleanup off: {lag_off:+})");
            assert!((lag - lag_off).abs() <= 6, "{case:?}: the cleaned stem is {lag}, the uncleaned {lag_off}");
            assert!((lag_m - lag_off).abs() <= 6, "{case:?}: the master is {lag_m}, the uncleaned stem {lag_off}");
        }
    }
}

#[test]
fn a_marker_pressed_at_the_impulse_lands_on_it_in_every_file() {
    let at = 6016; // the start of a block
    let x = impulse_signal(at, 12_000);
    let t = record(Case { rate: 48_000.0, clean: Some((Engine::Classic, 0.0)), limiter: true }, &x, Some(at));
    let cue = t.cue.expect("a cue") as i64;
    assert!((cue - at as i64).abs() <= BLOCK as i64, "the cue is at {cue}, the impulse at {at}");
}

#[test]
fn the_monitoring_output_is_late_by_the_reported_latency_and_never_by_more_or_less() {
    // what is heard ("Podcast", the mix) lags the input by the master's latency whether the limiter is on or off, and the
    // cleanup is on or off, so it is one number to state: 1031 frames, 21.5 ms at 48 kHz
    for (limiter, clean) in [(true, false), (false, false), (true, true), (false, true)] {
        let mut r = rig();
        r.a.sh.apply_preset(0, 0);
        r.a.sh.set(cp(0, C_LEVEL), 0.0);
        r.a.sh.set(G_LIMIT, if limiter { 1.0 } else { 0.0 });
        r.a.sh.set(cp(0, C_CLEAN), if clean { 1.0 } else { 0.0 });
        r.a.sh.set(cp(0, C_PURIFY), 0.0);
        let buf = Arc::new(Mutex::new(Vec::new()));
        *r.a.sh.inputs[0].lock().unwrap() = Some(Arc::clone(&buf));
        let x = impulse_signal(6000, 12_000);
        let mut out = Vec::new();
        for k in 0..(x.len() / BLOCK) {
            out.extend(block(&mut r, 48_000.0, &buf, &x[k * BLOCK..(k + 1) * BLOCK]).chunks(2).map(|f| f[0]));
        }
        let heard = argmax(&out);
        let want = 6000 + path_latency(48_000.0).master;
        assert!((heard as i64 - want as i64).abs() <= 1, "limiter {limiter} cleanup {clean}: heard at {heard}, expected {want}");
    }
}

// ------------------------------------------------------------------------------------------------ RNNoise off the audio thread

#[test]
fn the_rnnoise_state_is_built_on_a_worker_and_the_audio_callback_stays_short_and_allocation_free() {
    let mut r = rig();
    for ch in 0..N_CH {
        r.a.sh.apply_preset(ch, 0);
        r.a.sh.set(cp(ch, C_CLEAN), 1.0);
        r.a.sh.set(cp(ch, C_PURIFY), 0.6);
    }
    for ch in 0..N_SRC {
        *r.a.sh.inputs[ch].lock().unwrap() = Some(Arc::new(Mutex::new(Vec::new())));
    }
    // a loud tone on every mic, so that any click is a step much bigger than the tone's own
    let tone: Vec<f32> = (0..BLOCK * 4000).map(|i| 0.25 * (TAU * 300.0 * i as f32 / 48_000.0).sin()).collect();
    let feed = |r: &mut Rig, k: usize| {
        for ch in 0..N_SRC {
            let b = r.a.sh.inputs[ch].lock().unwrap().clone().unwrap();
            let mut b = b.lock().unwrap();
            b.clear();
            b.extend_from_slice(&tone[(k * BLOCK) % (tone.len() - BLOCK)..][..BLOCK]);
        }
    };
    let mut times = Vec::new();
    let mut allocs = 0usize;
    let mut out_l: Vec<f32> = Vec::new();
    let mut k = 0usize;
    let mut run = |r: &mut Rig, k: &mut usize, out_l: &mut Vec<f32>, times: &mut Vec<f64>, allocs: &mut usize| {
        feed(r, *k);
        let mut out = vec![0.0f32; BLOCK * 2];
        let t0 = std::time::Instant::now();
        let ((), n) = alloc_guard::count(|| r.p.process(&mut out, 2, 48_000.0));
        times.push(t0.elapsed().as_secs_f64() * 1000.0);
        *allocs += n;
        if n > 0 {
            eprintln!("podcast: block {} made {n} allocator calls, took {:.3} ms", *k, t0.elapsed().as_secs_f64() * 1000.0);
        }
        out_l.extend(out.chunks(2).map(|f| f[0]));
        *k += 1;
    };
    // settle on the classic engine first (the first blocks may size their buffers)
    for _ in 0..300 {
        run(&mut r, &mut k, &mut out_l, &mut times, &mut allocs);
    }
    times.clear();
    allocs = 0;
    out_l.clear();
    // switch every channel to RNNoise at once: the first use of the engine on all seven strips
    for ch in 0..N_CH {
        r.a.sh.set(cp(ch, C_ENGINE), 1.0);
    }
    assert!(r.a.sh.rnn_stage.iter().all(|s| s.load(Relaxed) == RNN_NONE));
    r.a.prepare_rnn();
    let switched_at = k;
    let mut first_installed = None;
    let mut heard_before = false;
    for _ in 0..4000 {
        run(&mut r, &mut k, &mut out_l, &mut times, &mut allocs);
        std::thread::sleep(std::time::Duration::from_micros(800));
        let done = r.a.sh.rnn_stage.iter().all(|s| s.load(Relaxed) == RNN_INSTALLED);
        if first_installed.is_none() {
            if done {
                first_installed = Some(k);
            } else if r.a.sh.rnn_heard.iter().any(|h| h.load(Relaxed)) {
                heard_before = true;
            }
        }
        if let Some(f) = first_installed {
            if k > f + 120 {
                break;
            }
        }
    }
    let installed = first_installed.expect("every state arrives");
    assert!(!heard_before, "RNNoise was heard before its state was installed");
    assert!(r.a.sh.rnn_heard.iter().all(|h| h.load(Relaxed)), "once installed and warm, RNNoise is what is heard");
    let worst = times.iter().cloned().fold(0.0f64, f64::max);
    let mut sorted = times.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median = sorted[sorted.len() / 2];
    let t0 = std::time::Instant::now();
    let _ = Cleaner::new(48_000.0);
    let build_ms = t0.elapsed().as_secs_f64() * 1000.0;
    eprintln!(
        "podcast: engine switched on all 7 strips: {} blocks until installed; callback worst {worst:.3} ms, median {median:.3} ms (a 128-frame block is 2.67 ms; building one state on this thread takes {build_ms:.2} ms); {allocs} allocator calls on the audio thread",
        installed - switched_at
    );
    assert_eq!(allocs, 0, "the audio callback allocated or freed");
    assert!(worst < 2.0, "the worst callback took {worst:.3} ms");
    // nothing clicked: the loudest step of the output is the tone's own (300 Hz at 0.25 on seven strips, panned: 7 x 0.0098)
    let own = tone.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let worst_step = out_l[400..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let steady = out_l[out_l.len() - 2000..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    eprintln!("podcast: the switch: largest output step {worst_step:.4}, steady state {steady:.4} (one tone's own {own:.4})");
    assert!(worst_step < steady * 1.6 + 0.01, "a click of {worst_step} against {steady}");
}

#[test]
fn until_the_state_arrives_a_channel_that_asks_for_rnnoise_is_the_classic_engine_exactly() {
    // two cleaners, the same input: one is classic, the other asks for RNNoise and has no state yet. Bit for bit the same.
    let v = voice(SR_T, 2.0, -20.0);
    let x: Vec<f32> = v.iter().zip(bed(0.01, v.len(), 3)).map(|(a, b)| a + b).collect();
    let set = |engine| CleanSet { on: true, purify: 0.7, derev: 0.2, deplo: 0.2, wet: 1.0, ab: false, engine };
    let mut classic = Cleaner::new(SR_T);
    classic.apply(set(Engine::Classic));
    let mut waiting = Cleaner::new_lazy(SR_T);
    waiting.apply(set(Engine::Rnn));
    assert!(!waiting.rnn_ready() && classic.rnn_ready());
    let cut = 48_000;
    for (i, s) in x[..cut].iter().enumerate() {
        assert_eq!(classic.process(*s), waiting.process(*s), "sample {i}");
    }
    assert_eq!(waiting.heard(), Engine::Classic);
    assert_eq!(waiting.selected_engine(), Engine::Rnn, "the setting is kept: it is what the panel shows");
    assert!(waiting.removed_db > 0.1, "the classic engine's NOISE REMOVED meter works while waiting ({})", waiting.removed_db);
    // the state arrives: moving it costs no allocation, and the sound cross-fades without a step
    let prepared = PreparedRnn::build(SR_T);
    assert!(waiting.accepts_rnn(&prepared));
    assert!(!Cleaner::new_lazy(44_100.0).accepts_rnn(&prepared), "a state of another rate is refused");
    let (ok, n) = alloc_guard::count(|| waiting.install_rnn(prepared));
    assert!(ok);
    assert_eq!(n, 0, "installing the state allocates or frees");
    assert!(waiting.rnn_ready() && !waiting.accepts_rnn(&PreparedRnn::build(SR_T)));
    let mut y = Vec::new();
    let mut heard_at = None;
    for (i, s) in x[cut..].iter().enumerate() {
        y.push(waiting.process(*s));
        if heard_at.is_none() && waiting.heard() == Engine::Rnn {
            heard_at = Some(i);
        }
    }
    let at = heard_at.expect("RNNoise becomes the engine heard");
    let secs = at as f32 / SR_T;
    assert!((0.1..0.2).contains(&secs), "RNNoise took over after {secs} s (100 ms warm-up and a 30 ms cross-fade)");
    let step = y.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let own = x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(step < own * 1.6 + 0.01, "a step of {step} (the input's own {own})");
    assert_eq!(waiting.rnn_underruns(), 0);
}

const SR_T: f32 = 48_000.0;

#[test]
fn the_panel_says_so_while_rnnoise_is_loading_and_stops_saying_it_when_it_is_there() {
    let mut r = rig();
    r.a.sh.set(cp(0, C_CLEAN), 1.0);
    r.a.sh.set(cp(0, C_ENGINE), 1.0);
    let text = super::wide::cleanup_status(&r.a.sh, 0);
    assert!(text.contains("LOADING") && text.contains("CLASSIC"), "{text}");
    let buf = Arc::new(Mutex::new(Vec::new()));
    *r.a.sh.inputs[0].lock().unwrap() = Some(Arc::clone(&buf));
    wait_rnn(&mut r, 48_000.0, &buf);
    let text = super::wide::cleanup_status(&r.a.sh, 0);
    assert!(!text.contains("LOADING") && text.contains("CLASSIC ENGINE ONLY"), "{text}");
    // the classic selection never says it
    r.a.sh.set(cp(0, C_ENGINE), 0.0);
    assert!(!super::wide::cleanup_status(&r.a.sh, 0).contains("LOADING"));
}

#[test]
fn a_state_for_another_rate_is_not_installed_and_a_rate_change_asks_for_a_new_one() {
    let mut r = rig();
    r.a.sh.set(cp(1, C_CLEAN), 1.0);
    r.a.sh.set(cp(1, C_ENGINE), 1.0);
    let buf = Arc::new(Mutex::new(Vec::new()));
    *r.a.sh.inputs[1].lock().unwrap() = Some(Arc::clone(&buf));
    wait_rnn(&mut r, 48_000.0, &buf);
    assert_eq!(r.a.sh.rnn_stage[1].load(Relaxed), RNN_INSTALLED);
    // the host moves to 44.1 kHz: the strips are rebuilt without the state, and a new one is built for the new rate
    let _ = block(&mut r, 44_100.0, &buf, &[]);
    assert_eq!(r.a.sh.rnn_stage[1].load(Relaxed), RNN_NONE);
    wait_rnn(&mut r, 44_100.0, &buf);
    assert_eq!(r.a.sh.rnn_stage[1].load(Relaxed), RNN_INSTALLED);
}

#[test]
fn the_audio_threads_one_time_set_up_happens_in_the_first_callback_not_when_the_engine_is_chosen() {
    let mut r = rig();
    let mut out = vec![0.0f32; BLOCK * 2];
    let t0 = std::time::Instant::now();
    r.p.process(&mut out, 2, 48_000.0);
    let first = t0.elapsed().as_secs_f64() * 1000.0;
    let t0 = std::time::Instant::now();
    r.p.process(&mut out, 2, 48_000.0);
    let second = t0.elapsed().as_secs_f64() * 1000.0;
    eprintln!("podcast: first callback {first:.2} ms (the thread's FFT caches), second {second:.3} ms");
    // from the second callback on, nothing allocates, even while the first RNNoise state is installed and first used
    r.a.sh.set(cp(0, C_CLEAN), 1.0);
    r.a.sh.set(cp(0, C_ENGINE), 1.0);
    r.a.prepare_rnn();
    for _ in 0..600 {
        let ((), n) = alloc_guard::count(|| r.p.process(&mut out, 2, 48_000.0));
        assert_eq!(n, 0, "an allocator call in a callback after the first");
        std::thread::sleep(std::time::Duration::from_micros(500));
    }
    assert_eq!(r.a.sh.rnn_stage[0].load(Relaxed), RNN_INSTALLED);
}
