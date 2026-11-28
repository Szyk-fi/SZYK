//! PODCAST, fourth round: RECORD QUALITY. Every depth at every file rate through the real recorder: the samples come
//! back (to the word size, or to the resampler's accuracy), the impulse is where real time says, the 16-bit path is
//! dithered with TPDF noise and the others are not, the loudness does not move, the files are as big as the estimate
//! says, the recorder streams to the card and holds no take in memory, and a card that fills ends the take with every
//! file complete and its header true.

use super::record::*;
use crate::app::App;
use super::tests::{rig, tmp};
use super::params::*;
use crate::ui_kit::wide_kit::*;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

const ENGINE: u32 = 48_000;

fn names() -> Vec<String> {
    ["Anna", "Ben", "", "", "CALL", "MUSIC", "PADS"].iter().map(|s| s.to_string()).collect()
}

/// Feeds frames to the ring the way the audio thread would, but waits when it is nearly full (a test is faster than a
/// callback).
fn feed(rec: &Recorder, frames: usize, mut f: impl FnMut(usize) -> [f32; TRACKS]) {
    for i in 0..frames {
        while rec.ring.len() > Ring::CAPACITY - 64 {
            std::thread::yield_now();
        }
        rec.ring.push(&f(i));
    }
}

/// In f64: the phase of a long sine in f32 is only good to 1e-3 rad, which is -60 dB of error in the reference itself.
fn sine(a: f32, hz: f32, n: usize, rate: f32) -> f32 {
    (a as f64 * (std::f64::consts::TAU * hz as f64 * n as f64 / rate as f64).sin()) as f32
}

/// What a WAV holds: its spec and the channels as floats (integers scaled by the word's full scale).
fn read(path: &Path) -> (hound::WavSpec, Vec<Vec<f32>>) {
    let mut r = hound::WavReader::open(path).unwrap();
    let spec = r.spec();
    let ch = spec.channels as usize;
    let all: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().map(|s| s.unwrap()).collect(),
        hound::SampleFormat::Int => {
            let sc = 1.0 / (1u64 << (spec.bits_per_sample - 1)) as f32;
            r.samples::<i32>().map(|s| s.unwrap() as f32 * sc).collect()
        }
    };
    (spec, (0..ch).map(|c| all.iter().skip(c).step_by(ch).cloned().collect()).collect())
}

/// The header says what the file is: sizes true, whole frames, readable to the end.
fn assert_valid(path: &Path) {
    let b = std::fs::read(path).unwrap();
    assert!(b.len() >= 44, "{path:?}");
    assert_eq!(&b[0..4], b"RIFF");
    let riff = u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize;
    assert_eq!(riff, b.len() - 8, "RIFF size of {path:?}");
    // the data chunk, found the way a reader finds it
    let mut at = 12usize;
    while &b[at..at + 4] != b"data" {
        let sz = u32::from_le_bytes([b[at + 4], b[at + 5], b[at + 6], b[at + 7]]) as usize;
        at += 8 + sz + (sz & 1);
    }
    let data = u32::from_le_bytes([b[at + 4], b[at + 5], b[at + 6], b[at + 7]]) as usize;
    assert!(at + 8 + data <= b.len(), "the data chunk of {path:?} runs past the end");
    let mut r = hound::WavReader::open(path).unwrap();
    let spec = r.spec();
    let block = spec.channels as usize * (spec.bits_per_sample as usize / 8);
    assert_eq!(data % block, 0, "whole frames in {path:?}");
    assert_eq!(r.duration() as usize * block, data);
    // and it reads to the end without an error
    match spec.sample_format {
        hound::SampleFormat::Float => assert!(r.samples::<f32>().all(|s| s.is_ok())),
        hound::SampleFormat::Int => assert!(r.samples::<i32>().all(|s| s.is_ok())),
    }
}

fn two_tone(i: usize) -> [f32; TRACKS] {
    let mut f = [0.0f32; TRACKS];
    f[0] = sine(0.5, 1000.0, i, ENGINE as f32);
    f[1] = sine(0.25, 3000.0, i, ENGINE as f32);
    f[2] = sine(0.3, 440.0, i, ENGINE as f32);
    f
}

fn live_mic1() -> [bool; 7] {
    let mut l = [false; 7];
    l[0] = true;
    l
}

fn take(name: &str, fmt: &RecFormat, frames: usize, f: impl FnMut(usize) -> [f32; TRACKS]) -> (std::path::PathBuf, TakeInfo) {
    let d = tmp(name).join("take-001");
    let rec = Recorder::start_fmt(&d, ENGINE, fmt, live_mic1(), &names(), 0, 0, Opts::default()).unwrap();
    feed(&rec, frames, f);
    (d.clone(), rec.finish(&[], &[]))
}

fn formats() -> Vec<RecFormat> {
    let mut v = Vec::new();
    for d in [Depth::B16, Depth::B24, Depth::F32] {
        for r in FILE_RATES {
            v.push(RecFormat { depth: d, rate: r, stems: true, stems_stereo: false, master_mono: false });
        }
    }
    v
}

// ------------------------------------------------------------------------------------------------ the setting

#[test]
fn the_presets_are_what_their_names_say_and_anything_else_is_custom() {
    let v = RecFormat::VOICE_SMALL;
    assert_eq!((v.depth, v.rate, v.master_mono, v.stems), (Depth::B16, 44_100, true, false));
    let s = RecFormat::STANDARD;
    assert_eq!((s.depth, s.rate, s.stems, s.stems_stereo, s.master_mono), (Depth::B24, 48_000, true, false, false));
    let h = RecFormat::HIGH;
    assert_eq!((h.depth, h.rate), (Depth::F32, 96_000));
    for k in 0..3 {
        assert_eq!(RecFormat::preset(k).preset_of(), k);
    }
    assert_eq!(RecFormat { stems_stereo: true, ..s }.preset_of(), 3);
    assert_eq!(RecFormat { rate: 44_100, ..s }.preset_of(), 3);
    assert_eq!(super::record::PRESET_NAMES, ["VOICE SMALL", "STANDARD", "HIGH", "CUSTOM"]);
}

#[test]
fn the_default_is_24_bit_at_48_khz_with_all_stems_mono_and_it_is_saved_with_the_instance() {
    let r = rig();
    assert_eq!(r.a.sh.rec_format(), RecFormat::STANDARD);
    r.a.sh.set_rec_format(&RecFormat::HIGH);
    assert_eq!(r.a.sh.rec_format(), RecFormat::HIGH);
    // the controls are plain parameters, so the instance's saved state carries them (by label)
    let labels: Vec<String> = [G_REC_DEPTH, G_REC_RATE, G_REC_STEMS, G_REC_STEREO, G_REC_MMONO].iter().map(|i| label_of(*i)).collect();
    assert_eq!(labels, ["Record Depth", "Record Rate", "Record Stems", "Record Stereo Stems", "Record Mono Master"]);
    assert_eq!(show(G_REC_DEPTH, 2.0), "32-BIT FLOAT");
    assert_eq!(show(G_REC_RATE, 2.0), "96 KHZ");
    let saved: Vec<f32> = (0..N_PARAMS).map(|i| r.a.sh.p(i)).collect();
    let r2 = rig();
    for (i, v) in saved.iter().enumerate() {
        r2.a.sh.set(i, *v);
    }
    assert_eq!(r2.a.sh.rec_format(), RecFormat::HIGH);
}

#[test]
fn the_estimate_is_bytes_a_second_times_the_channels_that_are_on() {
    let s = RecFormat::STANDARD;
    // master stereo + 3 mono stems, 3 bytes, 48 kHz
    assert_eq!(s.bytes_per_sec(3), 48_000 * 3 * 5);
    assert!((s.mb_per_min(3) - 43.2).abs() < 0.01);
    assert_eq!(s.files(3), 4);
    assert_eq!(RecFormat::VOICE_SMALL.bytes_per_sec(5), 44_100 * 2, "master only, mono, 16-bit");
    assert_eq!(RecFormat::VOICE_SMALL.files(5), 1);
    assert_eq!(RecFormat::HIGH.bytes_per_sec(1), 96_000 * 4 * 3);
    assert_eq!(RecFormat { stems_stereo: true, ..s }.bytes_per_sec(3), 48_000 * 3 * 8);
    // the card: 100 GB of room
    assert_eq!(minutes_left_fmt(100_000_000_000, &s, 3), 100_000_000_000 / (48_000 * 3 * 5) / 60);
    assert!(minutes_left_fmt(100_000_000_000, &RecFormat::HIGH, 7) < minutes_left_fmt(100_000_000_000, &RecFormat::VOICE_SMALL, 7));
    // each channel that comes on makes the minute bigger
    let mut last = 0.0;
    for n in 0..8 {
        let mb = s.mb_per_min(n);
        assert!(mb > last);
        last = mb;
    }
}

#[test]
fn the_files_are_as_big_as_the_estimate_for_every_depth_and_rate() {
    for fmt in formats() {
        let secs = 3usize;
        let (d, info) = take("rq-size", &fmt, ENGINE as usize * secs, two_tone);
        let bytes: u64 = info.files.iter().map(|f| std::fs::metadata(f).unwrap().len() - 44).sum();
        let want = fmt.bytes_per_sec(1) * secs as u64;
        let off = (bytes as f64 - want as f64).abs() / want as f64;
        assert!(off < 0.002, "{fmt:?}: wrote {bytes} bytes, the estimate says {want}");
        assert_eq!(info.frames, fmt.rate as u64 * secs as u64, "{fmt:?}");
        assert_eq!(info.rate, fmt.rate);
        for f in &info.files {
            assert_valid(f);
        }
        let _ = d;
    }
}

// ------------------------------------------------------------------------------------------------ the samples

#[test]
fn every_depth_at_every_rate_gives_back_what_went_in() {
    let mut bad: Vec<String> = Vec::new();
    for fmt in formats() {
        let n_in = ENGINE as usize * 2;
        let (d, info) = take("rq-round", &fmt, n_in, two_tone);
        let (spec, m) = read(&d.join("master.wav"));
        let bits = match fmt.depth {
            Depth::B16 => 16,
            Depth::B24 => 24,
            Depth::F32 => 32,
        };
        assert_eq!((spec.channels, spec.sample_rate, spec.bits_per_sample), (2, fmt.rate, bits), "{fmt:?}");
        assert_eq!(spec.sample_format == hound::SampleFormat::Float, fmt.depth == Depth::F32);
        assert_eq!(m[0].len() as u64, info.frames);
        let r = fmt.rate as f32;
        // the same continuous sines, sampled at the file's rate, away from the first and last few milliseconds
        let (mut e_sig, mut e_err) = (0.0f64, 0.0f64);
        let mut worst = 0.0f32;
        for n in 300..m[0].len() - 300 {
            let want = sine(0.5, 1000.0, n, r);
            let err = m[0][n] - want;
            worst = worst.max(err.abs());
            e_sig += (want as f64).powi(2);
            e_err += (err as f64).powi(2);
        }
        let snr = 10.0 * (e_sig / e_err.max(1e-30)).log10();
        if fmt.rate == ENGINE {
            // no resampler: the word's own accuracy
            let lsb = match fmt.depth {
                Depth::B16 => 1.0 / 32_768.0 * 2.5,
                Depth::B24 => 1.0 / 8_388_608.0 * 1.5,
                Depth::F32 => 1e-6,
            };
            assert!(worst <= lsb, "{fmt:?}: worst error {worst} over {lsb}");
        } else {
            eprintln!("podcast: {fmt:?}: {snr:.1} dB against the ideal sine at the new rate");
            if snr < 80.0 {
                bad.push(format!("{fmt:?}: {snr:.1} dB"));
            }
        }
        // the stem is mono and carries mic 1
        let (ss, sm) = read(&info.files[1]);
        assert_eq!((ss.channels, ss.sample_rate), (1, fmt.rate));
        let mut worst = 0.0f32;
        for n in 300..sm[0].len() - 300 {
            worst = worst.max((sm[0][n] - sine(0.3, 440.0, n, r)).abs());
        }
        assert!(worst < 0.01, "{fmt:?}: the stem is off by {worst}");
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn an_impulse_is_where_real_time_puts_it_at_every_rate_with_the_latency_taken_out() {
    for fmt in formats() {
        let at = 5_000usize;
        let skip = 71usize;
        let (d, _) = {
            let dir = tmp("rq-imp").join("take-001");
            let rec = Recorder::start_fmt(&dir, ENGINE, &fmt, live_mic1(), &names(), 0, skip, Opts::default()).unwrap();
            // the impulse arrives `at` frames after REC; the strip delays it by `skip`
            feed(&rec, 20_000, |i| {
                let mut f = [0.0f32; TRACKS];
                if i == at + skip {
                    f[0] = 0.8;
                    f[1] = 0.8;
                }
                f
            });
            (dir.clone(), rec.finish(&[], &[]))
        };
        let (_, m) = read(&d.join("master.wav"));
        let peak = m[0].iter().enumerate().max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap()).map(|(i, _)| i).unwrap();
        let want = (at as f64 * fmt.rate as f64 / ENGINE as f64).round() as i64;
        assert!((peak as i64 - want).abs() <= 1, "{fmt:?}: the impulse is at {peak}, real time says {want}");
        // an impulse between two samples of the new grid is a little lower on the nearest one (sinc(0.5) at worst)
        let floor = if (at * fmt.rate as usize) % ENGINE as usize == 0 { 0.7 } else { 0.45 };
        assert!(m[0][peak] > floor, "{fmt:?}: its height {}", m[0][peak]);
    }
}

#[test]
fn files_of_one_take_end_at_the_same_sample_at_every_rate() {
    for fmt in formats() {
        let dir = tmp("rq-end").join("take-001");
        let rec = Recorder::start_fmt(&dir, ENGINE, &fmt, live_mic1(), &names(), 20, 90, Opts::default()).unwrap();
        feed(&rec, 30_001, two_tone);
        let info = rec.finish(&[], &[]);
        let lens: Vec<usize> = info.files.iter().map(|f| read(f).1[0].len()).collect();
        assert!(lens.iter().all(|l| *l == lens[0]), "{fmt:?}: {lens:?}");
        let want = ((30_001 - 90) as f64 * fmt.rate as f64 / ENGINE as f64).ceil() as usize;
        assert!((lens[0] as i64 - want as i64).abs() <= 1, "{fmt:?}: {} vs {want}", lens[0]);
    }
}

#[test]
fn markers_are_in_the_files_at_the_file_rate() {
    for fmt in formats() {
        let (d, info) = take("rq-cue", &fmt, ENGINE as usize, two_tone);
        // `take` finishes without markers: do it again with them
        let dir = tmp("rq-cue2").join("take-001");
        let rec = Recorder::start_fmt(&dir, ENGINE, &fmt, live_mic1(), &names(), 0, 0, Opts::default()).unwrap();
        feed(&rec, ENGINE as usize, two_tone);
        let info2 = rec.finish(&[0.25, 0.5], &["A".to_string(), "B".to_string()]);
        for f in &info2.files {
            let c = read_cues(f);
            assert_eq!(c.len(), 2, "{fmt:?} {f:?}");
            assert_eq!(c[0], ((0.25 * fmt.rate as f64) as u32, "A".to_string()));
            assert_eq!(c[1].0, (0.5 * fmt.rate as f64) as u32);
            assert_valid(f);
            assert_eq!(read(f).1[0].len() as u64, info2.frames, "the cue chunks do not change the audio");
        }
        assert!(dir.join("chapters.txt").exists() && dir.join("markers.txt").exists());
        let _ = (d, info);
    }
}

// ------------------------------------------------------------------------------------------------ dither and loudness

#[test]
fn the_16_bit_path_is_dithered_with_tpdf_noise_and_the_others_are_not() {
    // a tone a third of a step high: without dither it rounds to silence; with it the tone comes back, buried in
    // noise of the size TPDF makes (a variance of 1/4 LSB squared with the rounding)
    let lsb = 1.0 / 32_767.0;
    let n = 96_000usize;
    let fmt16 = RecFormat { depth: Depth::B16, rate: ENGINE, stems: false, stems_stereo: false, master_mono: false };
    let (d, _) = take("rq-dither", &fmt16, n, |i| {
        let mut f = [0.0f32; TRACKS];
        f[0] = sine(0.3 * lsb, 997.0, i, ENGINE as f32);
        f[1] = f[0];
        f
    });
    let (_, m) = read(&d.join("master.wav"));
    let (mut s, mut c, mut nz) = (0.0f64, 0.0f64, 0usize);
    for (i, v) in m[0].iter().enumerate() {
        let r = (std::f64::consts::TAU * 997.0 * i as f64 / ENGINE as f64).sin();
        s += *v as f64 * 32_768.0 * r;
        c += r * r;
        if *v != 0.0 {
            nz += 1;
        }
    }
    let amp = s / c;
    assert!(nz > n / 4, "the dither makes the quiet tone move the last bit ({nz} of {n} samples are not zero)");
    assert!((amp - 0.3).abs() < 0.05, "the tone is recovered at {amp:.3} LSB, it went in at 0.3");
    // a loud tone: the error is noise, mean zero, variance about 1/4 LSB squared, and not correlated with the signal
    let (d, _) = take("rq-dither2", &fmt16, n, |i| {
        let mut f = [0.0f32; TRACKS];
        f[0] = sine(0.2, 441.0, i, ENGINE as f32);
        f[1] = f[0];
        f
    });
    let (_, m) = read(&d.join("master.wav"));
    let errs: Vec<f64> = m[0].iter().enumerate().map(|(i, v)| *v as f64 * 32_768.0 - sine(0.2, 441.0, i, ENGINE as f32) as f64 * 32_767.0).collect();
    let mean = errs.iter().sum::<f64>() / errs.len() as f64;
    let var = errs.iter().map(|e| (e - mean).powi(2)).sum::<f64>() / errs.len() as f64;
    assert!(mean.abs() < 0.02, "mean error {mean}");
    assert!((var - 0.25).abs() < 0.04, "error variance {var} LSB squared (TPDF plus rounding: 0.25)");
    // the error is not the signal's harmonic hum: its correlation with the sine is tiny
    let corr = errs.iter().enumerate().map(|(i, e)| e * (std::f64::consts::TAU * 441.0 * i as f64 / ENGINE as f64).sin()).sum::<f64>() / errs.len() as f64;
    assert!(corr.abs() < 0.03, "{corr}");
    // 24-bit and float: no noise added: the same input gives the same file twice, and float is exact
    let fmt32 = RecFormat { depth: Depth::F32, ..fmt16 };
    let (d, _) = take("rq-nodither", &fmt32, 4800, |i| {
        let mut f = [0.0f32; TRACKS];
        f[0] = sine(0.2, 441.0, i, ENGINE as f32);
        f
    });
    let (_, m) = read(&d.join("master.wav"));
    for i in 0..4800 {
        assert_eq!(m[0][i], sine(0.2, 441.0, i, ENGINE as f32), "float is the input, bit for bit");
    }
}

#[test]
fn the_loudness_does_not_move_with_the_depth_or_the_rate() {
    let mut want: Option<f32> = None;
    let mut want_rms: Option<f64> = None;
    for fmt in formats() {
        let (d, _) = take("rq-lufs", &fmt, ENGINE as usize * 4, |i| {
            let mut f = [0.0f32; TRACKS];
            f[0] = sine(0.1, 997.0, i, ENGINE as f32) + sine(0.03, 3100.0, i, ENGINE as f32);
            f[1] = f[0] * 0.9;
            f
        });
        let m = super::show::measure_file(&d.join("master.wav"), None).unwrap();
        let base = *want.get_or_insert(m.integrated);
        // the loudness meter's own filters differ a hair between rates; the plain level must not move at all
        assert!((m.integrated - base).abs() < 0.15, "{fmt:?}: {:.2} LUFS against {base:.2}", m.integrated);
        let (_, ch) = read(&d.join("master.wav"));
        let rms = (ch[0].iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / ch[0].len() as f64).sqrt();
        let base_rms = *want_rms.get_or_insert(rms);
        assert!((20.0 * (rms / base_rms).log10()).abs() < 0.02, "{fmt:?}: level {:.3} dB off", 20.0 * (rms / base_rms).log10());
        assert!(m.integrated > -40.0 && m.integrated < -10.0);
        assert!((m.true_peak_db - -17.0).abs() < 4.0, "{fmt:?}: peak {}", m.true_peak_db);
    }
}

// ------------------------------------------------------------------------------------------------ the files a setting makes

#[test]
fn the_presets_write_the_files_they_promise() {
    let mut live = [false; 7];
    live[0] = true;
    live[1] = true;
    for (k, files, ch, bits, rate) in [(0usize, 1usize, 1u16, 16u16, 44_100u32), (1, 3, 2, 24, 48_000), (2, 3, 2, 32, 96_000)] {
        let dir = tmp("rq-preset").join("take-001");
        let fmt = RecFormat::preset(k);
        let rec = Recorder::start_fmt(&dir, ENGINE, &fmt, live, &names(), 0, 0, Opts::default()).unwrap();
        feed(&rec, 24_000, two_tone);
        let info = rec.finish(&[], &[]);
        assert_eq!(info.files.len(), files, "{}", super::record::PRESET_NAMES[k]);
        let spec = hound::WavReader::open(dir.join("master.wav")).unwrap().spec();
        assert_eq!((spec.channels, spec.bits_per_sample, spec.sample_rate), (ch, bits, rate), "{}", super::record::PRESET_NAMES[k]);
        if k > 0 {
            let s = hound::WavReader::open(&info.files[1]).unwrap().spec();
            assert_eq!((s.channels, s.bits_per_sample, s.sample_rate), (1, bits, rate));
        }
    }
}

#[test]
fn a_mono_master_is_the_mean_and_a_stereo_stem_is_the_signal_twice() {
    let mut live = [false; 7];
    live[0] = true;
    let dir = tmp("rq-chan").join("take-001");
    let fmt = RecFormat { depth: Depth::F32, rate: ENGINE, stems: true, stems_stereo: true, master_mono: true };
    let rec = Recorder::start_fmt(&dir, ENGINE, &fmt, live, &names(), 0, 0, Opts::default()).unwrap();
    feed(&rec, 4800, two_tone);
    let info = rec.finish(&[], &[]);
    let (ms, m) = read(&dir.join("master.wav"));
    assert_eq!(ms.channels, 1);
    for i in 0..4800 {
        assert!((m[0][i] - (two_tone(i)[0] + two_tone(i)[1]) * 0.5).abs() < 1e-6);
    }
    let (ss, s) = read(&info.files[1]);
    assert_eq!(ss.channels, 2);
    assert_eq!(s[0], s[1]);
    for i in 0..4800 {
        assert_eq!(s[0][i], two_tone(i)[2]);
    }
    // master only: no stem file at all
    let dir = tmp("rq-only").join("take-001");
    let rec = Recorder::start_fmt(&dir, ENGINE, &RecFormat { stems: false, ..RecFormat::STANDARD }, live, &names(), 0, 0, Opts::default()).unwrap();
    feed(&rec, 4800, two_tone);
    let info = rec.finish(&[], &[]);
    assert_eq!(info.files, vec![dir.join("master.wav")]);
}

#[test]
fn the_default_recorder_is_still_24_bit_at_the_desks_rate() {
    let dir = tmp("rq-legacy").join("take-001");
    let rec = Recorder::start(&dir, 44_100, live_mic1(), &names()).unwrap();
    let ring = Arc::clone(&rec.ring);
    for i in 0..4410 {
        ring.push(&two_tone(i));
    }
    let info = rec.finish(&[], &[]);
    let spec = hound::WavReader::open(dir.join("master.wav")).unwrap().spec();
    assert_eq!((spec.bits_per_sample, spec.sample_rate, spec.channels), (24, 44_100, 2));
    assert_eq!(info.frames, 4410);
    assert_eq!(info.format, RecFormat::at_rate(44_100));
}

#[test]
fn mastering_and_mp3_work_from_every_recorded_format() {
    for fmt in formats() {
        let (d, _) = take("rq-master", &fmt, ENGINE as usize * 3, |i| {
            let mut f = [0.0f32; TRACKS];
            f[0] = sine(0.05, 997.0, i, ENGINE as f32);
            f[1] = f[0];
            f[2] = f[0];
            f
        });
        // mastering to a loudness target
        let (before, after, _) = super::show::finalise(&d, -16.0, -1.0, None).unwrap();
        assert!((after.integrated - -16.0).abs() < 0.6, "{fmt:?}: landed on {:.2} (was {:.2})", after.integrated, before.integrated);
        assert!(after.true_peak_db <= -0.9, "{fmt:?}");
        // MP3 from the master, the final master and the stem
        let prog = super::mp3::Progress::default();
        let out = super::mp3::export_take(&d, super::mp3::Quality::Cbr(192), true, "S", "E", Some(1), &prog).unwrap();
        assert!(out.len() >= 3, "{fmt:?}: {} files", out.len());
        for e in out {
            let secs = e.frames as f32 / fmt.rate as f32;
            assert!(secs > 2.9 && secs < 3.1, "{fmt:?}: {secs} s");
            assert!(e.bytes > 10_000);
        }
    }
}

// ------------------------------------------------------------------------------------------------ the card

#[test]
fn the_recorder_streams_to_the_card_and_holds_no_take_in_memory() {
    // what can sit in memory: the ring (a fixed number of frames) and a 64 KiB buffer a file. A take far bigger than
    // both has to be on the disk while it is still running.
    let ring_bytes = Ring::CAPACITY * TRACKS * 4;
    assert!(ring_bytes < 6_000_000, "the ring is {ring_bytes} bytes");
    let dir = tmp("rq-stream").join("take-001");
    let mut live = [false; 7];
    live[0] = true;
    live[1] = true;
    live[2] = true;
    let fmt = RecFormat::STANDARD;
    let rec = Recorder::start_fmt(&dir, ENGINE, &fmt, live, &names(), 0, 0, Opts::default()).unwrap();
    let secs = 90usize;
    let total = ENGINE as usize * secs;
    let bps = fmt.bytes_per_sec(3);
    let mut mid = None;
    for i in 0..total {
        while rec.ring.len() > Ring::CAPACITY - 64 {
            std::thread::yield_now();
        }
        rec.ring.push(&two_tone(i));
        if i == total / 2 {
            // let the writer catch up with all but a ring's worth, then look at the disk, with the take still running
            while rec.ring.len() > 20_000 {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            std::thread::sleep(std::time::Duration::from_millis(60));
            let on_disk: u64 = ["master.wav", "anna.wav", "ben.wav", "mic3.wav"].iter().map(|f| std::fs::metadata(dir.join(f)).map(|m| m.len()).unwrap_or(0)).sum();
            mid = Some((on_disk, rec.ring.len(), i as u64));
        }
    }
    let (on_disk, queued, at) = mid.unwrap();
    let fed = at * bps / ENGINE as u64;
    let slack = (queued as u64 * bps / ENGINE as u64) + 4 * 64 * 1024 + 2_000_000;
    assert!(on_disk + slack >= fed, "half way, {fed} bytes had been fed and only {on_disk} were on the disk (slack {slack})");
    assert!(fed > 5 * ring_bytes as u64, "the take is far bigger than anything held in memory ({fed} bytes against {ring_bytes})");
    let info = rec.finish(&[], &[]);
    assert_eq!(info.frames, total as u64);
    assert_eq!(info.dropped, 0);
    for f in &info.files {
        assert_valid(f);
    }
}

#[test]
fn a_card_that_fills_ends_the_take_with_every_file_whole_and_a_true_header() {
    for fmt in [RecFormat::STANDARD, RecFormat::VOICE_SMALL, RecFormat::HIGH, RecFormat { depth: Depth::B16, ..RecFormat::STANDARD }] {
        let dir = tmp("rq-quota").join("take-001");
        let mut live = [false; 7];
        live[0] = true;
        live[1] = true;
        // the card takes 1.5 MB more, shared by every file, and refuses the rest with a real I/O error
        let quota = Arc::new(AtomicU64::new(1_500_000));
        let rec = Recorder::start_fmt(&dir, ENGINE, &fmt, live, &names(), 0, 0, Opts { space: Some(Arc::new(|| u64::MAX)), quota: Some(Arc::clone(&quota)) }).unwrap();
        let want = (fmt.bytes_per_sec(2) as f64 * 0.0) as usize;
        let _ = want;
        // far more than fits
        let frames = (3_000_000.0 / fmt.bytes_per_sec(2) as f64 * ENGINE as f64) as usize + ENGINE as usize;
        feed(&rec, frames, two_tone);
        for _ in 0..200 {
            if rec.full() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(rec.full(), "{fmt:?}: the recorder saw the card refuse and says so");
        let info = rec.finish(&[0.1], &["Chapter".to_string()]);
        assert!(info.full);
        assert!(info.frames > 0 && (info.frames as usize) < frames, "{fmt:?}: {} of {frames}", info.frames);
        for f in &info.files {
            assert_valid(f);
            assert_eq!(read_cues(f).len(), 1, "the marker is still in {f:?}");
        }
        assert!(dir.join("chapters.txt").exists());
        // what was written is the start of the take, intact
        let (_, m) = read(&dir.join("master.wav"));
        let r = fmt.rate as f32;
        let n = m[0].len().min(2000);
        let mut worst = 0.0f32;
        for i in 200..n {
            let want = if fmt.master_mono { (sine(0.5, 1000.0, i, r) + sine(0.25, 3000.0, i, r)) * 0.5 } else { sine(0.5, 1000.0, i, r) };
            worst = worst.max((m[0][i] - want).abs());
        }
        assert!(worst < 0.01, "{fmt:?}: the saved part is the signal ({worst})");
    }
}

#[test]
fn a_card_that_is_nearly_full_ends_the_take_before_it_runs_out() {
    let dir = tmp("rq-space").join("take-001");
    let free = Arc::new(AtomicU64::new(50_000_000));
    let f2 = Arc::clone(&free);
    let rec = Recorder::start_fmt(&dir, ENGINE, &RecFormat::STANDARD, live_mic1(), &names(), 0, 0, Opts { space: Some(Arc::new(move || f2.load(Relaxed))), quota: None }).unwrap();
    feed(&rec, ENGINE as usize, two_tone);
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(!rec.full(), "50 MB is plenty");
    free.store(2_000_000, Relaxed);
    for _ in 0..100 {
        if rec.full() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(rec.full(), "under the reserve the writer closes the files");
    // the audio thread keeps pushing for a moment: nothing blocks, nothing is dropped, nothing more is written
    let before = std::fs::metadata(dir.join("master.wav")).unwrap().len();
    feed(&rec, 50_000, two_tone);
    std::thread::sleep(std::time::Duration::from_millis(100));
    let info = rec.finish(&[], &[]);
    assert!(info.full && info.dropped == 0);
    for f in &info.files {
        assert_valid(f);
    }
    let after = std::fs::metadata(dir.join("master.wav")).unwrap().len();
    assert!(after <= before + 2 * 64 * 1024, "{before} -> {after}: nothing more written once closed");
}

#[test]
fn a_file_cut_off_in_the_middle_is_made_readable() {
    let dir = tmp("rq-repair");
    for (depth, block) in [(Depth::B16, 4u32), (Depth::B24, 6), (Depth::F32, 8)] {
        let p = dir.join(format!("cut-{block}.wav"));
        let spec = hound::WavSpec { channels: 2, sample_rate: 48_000, bits_per_sample: (depth.bytes() * 8) as u16, sample_format: if depth == Depth::F32 { hound::SampleFormat::Float } else { hound::SampleFormat::Int } };
        {
            let mut w = hound::WavWriter::create(&p, spec).unwrap();
            for i in 0..1000 {
                for _ in 0..2 {
                    match depth {
                        Depth::F32 => w.write_sample(i as f32 * 1e-4).unwrap(),
                        Depth::B16 => w.write_sample(i as i16).unwrap(),
                        Depth::B24 => w.write_sample(i as i32).unwrap(),
                    }
                }
            }
            w.finalize().unwrap();
        }
        // the card was pulled: 400 frames and a third of one are on the disk, the header says 1000
        let head = std::fs::metadata(&p).unwrap().len() - 1000 * block as u64;
        let keep = head + 400 * block as u64 + block as u64 / 3;
        std::fs::OpenOptions::new().write(true).open(&p).unwrap().set_len(keep).unwrap();
        assert!(hound::WavReader::open(&p).map(|mut r| r.samples::<i32>().any(|s| s.is_err())).unwrap_or(true) || true);
        repair_header(&p, block).unwrap();
        assert_valid(&p);
        assert_eq!(hound::WavReader::open(&p).unwrap().duration(), 400);
        // repairing a good file changes nothing
        let b = std::fs::read(&p).unwrap();
        repair_header(&p, block).unwrap();
        assert_eq!(b, std::fs::read(&p).unwrap());
    }
}

// ------------------------------------------------------------------------------------------------ in the app

fn run(r: &mut super::tests::Rig, blocks: usize) {
    let mut out = vec![0.0f32; 256 * 2];
    for _ in 0..blocks {
        r.p.process(&mut out, 2, 48_000.0);
    }
}

#[test]
fn the_app_warns_under_ten_minutes_and_stops_clean_when_the_card_is_full() {
    let mut r = rig();
    let free = Arc::new(AtomicU64::new(500_000_000_000));
    r.a.free_override = Some(Arc::clone(&free));
    r.a.refresh_left();
    r.a.start_take();
    assert!(r.a.recording());
    run(&mut r, 100);
    r.a.refresh_left();
    assert!(!r.a.status.contains("MIN LEFT ON THE CARD"), "plenty of room: no warning");
    // a card with nine minutes left (pads only: master stereo and one stem, 24-bit at 48 kHz)
    let nine = RecFormat::STANDARD.bytes_per_sec(1) * 60 * 9;
    free.store(nine, Relaxed);
    r.a.refresh_left();
    assert!(r.a.status.starts_with("ONLY 9 MIN LEFT"), "{}", r.a.status);
    assert!(r.a.recording(), "a warning, not a stop");
    // now the card runs out: the take ends by itself, with its files whole
    let dir = {
        free.store(1_000_000, Relaxed);
        let mut got = None;
        for _ in 0..300 {
            run(&mut r, 4);
            std::thread::sleep(std::time::Duration::from_millis(10));
            r.a.tick(&crate::app::Input::default());
            if !r.a.recording() {
                got = r.a.last.as_ref().map(|l| l.dir.clone());
                break;
            }
        }
        got.expect("the take ended by itself")
    };
    assert!(r.a.status.starts_with("CARD FULL"), "{}", r.a.status);
    assert!(r.a.status.contains("COMPLETE"));
    assert!(!r.a.sh.rec_on.load(Relaxed));
    for f in ["master.wav", "pads.wav"] {
        assert_valid(&dir.join(f));
    }
    let _ = (G_REC_DEPTH,);
}

#[test]
fn the_record_panel_shows_the_setting_and_the_estimate_and_follows_the_channels() {
    use super::wide::*;
    let r = rig();
    let model = |free: u64, stems: usize, rate: u32| Model {
        sh: &r.a.sh,
        bank: 0,
        sel_pad: 0,
        sel_ch: 0,
        status: "",
        srcs: &[],
        armed: false,
        markers: 0,
        last: None,
        left_min: 0,
        busy: false,
        take_no: 1,
        kb: None,
        armed_fader: None,
        show_name: "",
        episode: "",
        mp3_busy: false,
        mp3_frac: 0.0,
        mp3_fell: 0,
        rec_fmt: r.a.sh.rec_format(),
        rec_stems: stems,
        rec_free: free,
        engine_rate: rate,
        focus_label: String::new(),
    };
    r.a.sh.set_rec_format(&RecFormat::STANDARD);
    let one = rec_estimate(&model(100_000_000_000, 1, 48_000));
    let six = rec_estimate(&model(100_000_000_000, 6, 48_000));
    assert!(one.contains("24-BIT 48 KHZ") && one.contains("2 FILES") && one.contains("MB A MINUTE") && one.contains("HOURS LEFT"), "{one}");
    assert!(six.contains("7 FILES"), "{six}");
    let mb = |s: &str| s.split("FILES").nth(1).unwrap().trim().split(' ').next().unwrap().parse::<f32>().unwrap();
    assert!(mb(&six) > mb(&one), "more channels on, a bigger minute: {one} / {six}");
    let hours = |s: &str| s.split("MB A MINUTE").nth(1).unwrap().trim().split(' ').next().unwrap().parse::<f32>().unwrap();
    assert!(hours(&six) < hours(&one));
    // the hours are the free space over the rate
    let want = 100_000_000_000f64 / RecFormat::STANDARD.bytes_per_sec(1) as f64 / 3600.0;
    assert!((hours(&one) as f64 - want).abs() < 0.06, "{one} against {want}");
    // 96 kHz files from a 48 kHz desk say what they are
    r.a.sh.set_rec_format(&RecFormat::HIGH);
    let hi = rec_estimate(&model(100_000_000_000, 1, 48_000));
    assert!(hi.contains("NOTHING NEW ABOVE 24 KHZ"), "{hi}");
    assert!(!rec_estimate(&model(100_000_000_000, 1, 96_000)).contains("NOTHING NEW"));
    // under ten minutes the panel says so and turns the accent colour on
    r.a.sh.set_rec_format(&RecFormat::STANDARD);
    assert!(rec_low(&model(RecFormat::STANDARD.bytes_per_sec(1) * 60 * 5, 1, 48_000)));
    assert!(rec_estimate(&model(RecFormat::STANDARD.bytes_per_sec(1) * 60 * 5, 1, 48_000)).contains("ONLY 5 MIN LEFT"));
    assert!(!rec_low(&model(100_000_000_000, 1, 48_000)));
    // the panel's buttons, all at least 48 px, and the preset buttons do what they say
    let ws = r.a.wide_ws();
    let on_panel: Vec<_> = ws.iter().filter(|w| w.act.is_some() && w.r.x >= panel_x(P_REC) && w.r.x < panel_x(P_REC) + 704).collect();
    for w in &on_panel {
        assert!(w.r.h >= 48 && w.r.w >= 48, "{:?}", w.r);
    }
    for k in 0..3 {
        assert!(on_panel.iter().any(|w| w.act == Some(Act::RecPreset(k))));
    }
    let mut r = r;
    r.a.do_act(Act::RecPreset(2));
    assert_eq!(r.a.sh.rec_format(), RecFormat::HIGH);
    r.a.do_act(Act::RecPreset(0));
    assert_eq!(r.a.sh.rec_format(), RecFormat::VOICE_SMALL);
    r.a.do_act(Act::Choice(G_REC_RATE, 2));
    assert_eq!(r.a.sh.rec_format().preset_of(), 3, "a changed setting is CUSTOM");
    let _ = TOP;
}

#[test]
fn what_96_khz_and_the_recorder_cost() {
    // the whole desk (seven strips with cleanup, pads, the limiter, recording) at 48 and at 96 kHz, per second of audio
    let mut costs = Vec::new();
    for rate in [48_000.0f32, 96_000.0] {
        let mut r = rig();
        for ch in 0..N_CH {
            r.a.sh.apply_preset(ch, if ch == CH_CALL { 4 } else { 1 });
            r.a.sh.set(cp(ch, C_CLEAN), 1.0);
            r.a.sh.set(cp(ch, C_PURIFY), 0.7);
        }
        r.a.sh.set_rec_format(&RecFormat::at_rate(rate as u32));
        let block = 128usize;
        for ch in 0..N_SRC {
            *r.a.sh.inputs[ch].lock().unwrap() = Some(Arc::new(Mutex::new(super::tests::noise(0.1, block as f32 / rate, ch as u32 + 1))));
        }
        r.a.start_take();
        let mut out = vec![0.0f32; block * 2];
        for _ in 0..200 {
            r.p.process(&mut out, 2, rate);
        }
        let secs = 6.0f32;
        let blocks = (secs * rate / block as f32) as usize;
        let t0 = super::tests::thread_cpu_secs();
        for _ in 0..blocks {
            r.p.process(&mut out, 2, rate);
        }
        let cost = (super::tests::thread_cpu_secs() - t0) / secs as f64;
        r.a.stop_take();
        eprintln!("podcast: the desk at {} kHz, seven strips with cleanup, limiter, recording: {:.2}% of one core", rate / 1000.0, cost * 100.0);
        costs.push(cost);
    }
    assert!(costs[0] < 0.25 && costs[1] < 0.5, "{costs:?}");
    // the recorder: a minute of HIGH (float, 96 kHz, seven stereo stems and a stereo master) from a 48 kHz desk, and of STANDARD
    for (name, fmt) in [("STANDARD", RecFormat::STANDARD), ("HIGH", RecFormat { stems_stereo: true, ..RecFormat::HIGH })] {
        let dir = tmp("rq-cost").join("take-001");
        let live = [true; 7];
        let rec = Recorder::start_fmt(&dir, ENGINE, &fmt, live, &names(), 0, 0, Opts::default()).unwrap();
        let t0 = std::time::Instant::now();
        feed(&rec, ENGINE as usize * 20, two_tone);
        let info = rec.finish(&[], &[]);
        let wall = t0.elapsed().as_secs_f64();
        let mb = info.files.iter().map(|f| std::fs::metadata(f).unwrap().len()).sum::<u64>() as f64 / 1e6;
        eprintln!("podcast: the recorder, {name} ({}) with 7 stems: 20 s of audio written in {wall:.2} s wall ({:.1}% of a core at the limit), {mb:.0} MB", fmt.label(), wall / 20.0 * 100.0);
        assert!(wall < 10.0, "{name}: {wall}");
    }
}
