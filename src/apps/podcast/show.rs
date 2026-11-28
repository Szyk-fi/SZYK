//! After the take: trim the silence at both ends, bring the master to a loudness target with a true-peak ceiling and write
//! `master-final.wav`, and draw the waveform. All offline and streaming (a two-hour take is read a frame at a time, never
//! held in memory), never on the audio thread.

use super::dsp::{db_to_lin, Limiter, Measure, Measurer};
use std::path::Path;

/// Calls `f(left, right)` for every frame of a WAV file; returns (sample rate, frames). Mono is both channels.
pub fn scan(path: &Path, mut f: impl FnMut(f32, f32)) -> Option<(u32, usize)> {
    let mut rd = hound::WavReader::open(path).ok()?;
    let spec = rd.spec();
    let ch = spec.channels.max(1) as usize;
    let frames = rd.duration() as usize;
    let mut pend = [0.0f32; 2];
    let mut k = 0usize;
    let mut take = |x: f32, f: &mut dyn FnMut(f32, f32)| {
        if k < 2 {
            pend[k] = x;
        }
        k += 1;
        if k == ch {
            f(pend[0], if ch > 1 { pend[1] } else { pend[0] });
            k = 0;
        }
    };
    match spec.sample_format {
        hound::SampleFormat::Float => {
            for s in rd.samples::<f32>().map_while(|s| s.ok()) {
                take(s, &mut f);
            }
        }
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1u64 << (spec.bits_per_sample.clamp(8, 32) - 1)) as f32;
            for s in rd.samples::<i32>().map_while(|s| s.ok()) {
                take(s as f32 * scale, &mut f);
            }
        }
    }
    Some((spec.sample_rate, frames))
}

pub fn write_wav(path: &Path, l: &[f32], r: &[f32], rate: u32) -> bool {
    let spec = hound::WavSpec { channels: 2, sample_rate: rate, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
    let Ok(mut w) = hound::WavWriter::create(path, spec) else { return false };
    for i in 0..l.len().min(r.len()) {
        let _ = w.write_sample((l[i].clamp(-1.0, 1.0) * 8_388_607.0).round() as i32);
        let _ = w.write_sample((r[i].clamp(-1.0, 1.0) * 8_388_607.0).round() as i32);
    }
    w.finalize().is_ok()
}

/// The first and last frame (exclusive) that carry sound: where a 50 ms window is louder than `thresh_db`, widened by
/// `head` and `tail` seconds.
pub fn trim_bounds(path: &Path, thresh_db: f32, head: f32, tail: f32) -> Option<(usize, usize, u32)> {
    let thr2 = db_to_lin(thresh_db).powi(2);
    let mut win = 0usize;
    let (mut e, mut n, mut idx) = (0.0f32, 0usize, 0usize);
    let (mut first, mut last) = (None::<usize>, 0usize);
    let mut rate = 48_000u32;
    // the window length needs the rate: read it first
    if let Ok(r) = hound::WavReader::open(path) {
        rate = r.spec().sample_rate;
    }
    win = win.max(rate as usize / 20).max(1);
    let (_, frames) = scan(path, |l, r| {
        e += l * l + r * r;
        n += 1;
        idx += 1;
        if n == win {
            if e / (2.0 * n as f32) > thr2 {
                if first.is_none() {
                    first = Some(idx - n);
                }
                last = idx;
            }
            e = 0.0;
            n = 0;
        }
    })?;
    let first = first?;
    let s = first.saturating_sub((head * rate as f32) as usize);
    let end = (last + (tail * rate as f32) as usize).min(frames);
    Some((s, end.max(s), rate))
}

/// Loudness, true peak and range of (part of) a file.
pub fn measure_file(path: &Path, range: Option<(usize, usize)>) -> Option<Measure> {
    let rate = hound::WavReader::open(path).ok()?.spec().sample_rate;
    let mut m = Measurer::new(rate as f32);
    let (s, e) = range.unwrap_or((0, usize::MAX));
    let mut i = 0usize;
    scan(path, |l, r| {
        if i >= s && i < e {
            m.push(l, r);
        }
        i += 1;
    })?;
    Some(m.finish())
}

/// One pass of gain and limiter over `range`, measured, and written to `out` when given.
fn pass(path: &Path, range: (usize, usize), rate: u32, gain: f32, ceiling_db: f32, out: Option<&Path>) -> Option<Measure> {
    let mut lim = Limiter::new(rate as f32);
    lim.set_ceiling_db(ceiling_db);
    let lat = lim.latency();
    let mut m = Measurer::new(rate as f32);
    let mut w = match out {
        Some(p) => {
            let spec = hound::WavSpec { channels: 2, sample_rate: rate, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
            Some(hound::WavWriter::create(p, spec).ok()?)
        }
        None => None,
    };
    let (mut i, mut done) = (0usize, 0usize);
    let mut emit = |x: f32, y: f32, done: &mut usize, m: &mut Measurer, w: &mut Option<hound::WavWriter<std::io::BufWriter<std::fs::File>>>| {
        if *done >= lat {
            m.push(x, y);
            if let Some(w) = w.as_mut() {
                let _ = w.write_sample((x.clamp(-1.0, 1.0) * 8_388_607.0).round() as i32);
                let _ = w.write_sample((y.clamp(-1.0, 1.0) * 8_388_607.0).round() as i32);
            }
        }
        *done += 1;
    };
    scan(path, |l, r| {
        if i >= range.0 && i < range.1 {
            let (x, y) = lim.process(l * gain, r * gain);
            emit(x, y, &mut done, &mut m, &mut w);
        }
        i += 1;
    })?;
    for _ in 0..lat {
        let (x, y) = lim.process(0.0, 0.0);
        emit(x, y, &mut done, &mut m, &mut w);
    }
    if let Some(w) = w {
        w.finalize().ok()?;
    }
    Some(m.finish())
}

/// The whole job on a take folder: trim (when asked), bring `master.wav` to `target` LUFS under `ceiling_db`, write
/// `master-final.wav`. Returns (before, after, seconds).
pub fn finalise(dir: &Path, target: f32, ceiling_db: f32, trim: Option<(f32, f32)>) -> Result<(Measure, Measure, f32), String> {
    let src = dir.join("master.wav");
    let rate = hound::WavReader::open(&src).map_err(|_| "NO MASTER.WAV IN THE TAKE".to_string())?.spec().sample_rate;
    let frames = hound::WavReader::open(&src).map(|r| r.duration() as usize).unwrap_or(0);
    if frames == 0 {
        return Err("THE TAKE IS EMPTY".to_string());
    }
    let range = match trim {
        Some((h, t)) => trim_bounds(&src, -50.0, h, t).map(|(s, e, _)| (s, e)).unwrap_or((0, frames)),
        None => (0, frames),
    };
    let before = measure_file(&src, Some(range)).ok_or("COULD NOT READ THE TAKE")?;
    if before.integrated < -90.0 {
        return Err("THE TAKE IS SILENT".to_string());
    }
    let mut want = target - before.integrated;
    // the limiter takes a little loudness off, so aim again until it lands within 0.1 LU
    for _ in 0..4 {
        let m = pass(&src, range, rate, db_to_lin(want), ceiling_db, None).ok_or("COULD NOT READ THE TAKE")?;
        let err = target - m.integrated;
        if err.abs() < 0.1 {
            break;
        }
        want += err;
    }
    let out = dir.join("master-final.wav");
    let mut after = pass(&src, range, rate, db_to_lin(want), ceiling_db, Some(&out)).ok_or("COULD NOT WRITE THE FILE")?;
    let over = after.true_peak_db - ceiling_db;
    if over > 0.0 {
        // a peak between the samples: one more pass with the ceiling lowered by what it overshot
        after = pass(&src, range, rate, db_to_lin(want), ceiling_db - over - 0.05, Some(&out)).ok_or("COULD NOT WRITE THE FILE")?;
    }
    Ok((before, after, (range.1 - range.0) as f32 / rate as f32))
}

/// The waveform of a take for the picture: `bins` (min, max) pairs over the master, the length in seconds and the
/// measurement.
pub fn waveform(dir: &Path, bins: usize) -> Option<(Vec<(f32, f32)>, f32, Measure)> {
    let path = dir.join("master.wav");
    let rd = hound::WavReader::open(&path).ok()?;
    let (rate, n) = (rd.spec().sample_rate, rd.duration() as usize);
    drop(rd);
    if n == 0 || bins == 0 {
        return None;
    }
    let mut out = vec![(0.0f32, 0.0f32); bins];
    let mut m = Measurer::new(rate as f32);
    let mut i = 0usize;
    scan(&path, |l, r| {
        let b = (i * bins / n).min(bins - 1);
        let x = (l + r) * 0.5;
        if x < out[b].0 {
            out[b].0 = x;
        }
        if x > out[b].1 {
            out[b].1 = x;
        }
        m.push(l, r);
        i += 1;
    })?;
    Some((out, n as f32 / rate as f32, m.finish()))
}

pub fn db_str(x: f32) -> String {
    if x <= -99.0 {
        "-INF".to_string()
    } else {
        format!("{x:.1}")
    }
}
