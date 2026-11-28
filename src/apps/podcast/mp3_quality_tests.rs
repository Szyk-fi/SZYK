//! PODCAST, third round: the MP3 export judged by numbers (nobody can listen here). `rusty_mp3`'s output is decoded with
//! Symphonia, and with ffmpeg / ffprobe when they are installed (the test says so and skips that part when not), and
//! compared with the source WAV: error (SNR), alignment, pre-echo on a click train, stereo and mono, loud material,
//! the bit rate and frame sizes at 320 (no bit reservoir), the length and seeking, the tags and chapters read by a second
//! reader, and the memory guard. The same measurements against LAME 4.0 and the 60-minute run are in docs/PODCAST.md
//! ("MP3 quality"); `mp3_sixty_minutes` (ignored: it writes 1 GB) repeats the long run.

use super::extra_tests::{decode, voice, write_wav};
use super::mp3;
use super::mp3::Quality;
use super::tests::tmp;
use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
use std::process::Command;

const R: f32 = 48_000.0;
const QS: [Quality; 5] = [Quality::Cbr(128), Quality::Cbr(192), Quality::Cbr(256), Quality::Cbr(320), Quality::Vbr];

struct Lcg(u32);
impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((self.0 >> 8) as f32 / 8_388_608.0) - 1.0
    }
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| (*v as f64) * (*v as f64)).sum::<f64>() / x.len().max(1) as f64).sqrt() as f32
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-12).log10()
}

/// Voice with sibilants and a room bed: a speech-like spectrum up to 12 kHz.
fn speech(secs: f32) -> Vec<f32> {
    let mut v = voice(R, secs, -22.0);
    let mut r = Lcg(5);
    let mut lp = 0.0f32;
    for (i, s) in v.iter_mut().enumerate() {
        let ph = ((i as f32 / R) % 0.9) / 0.9;
        let env = if ph > 0.55 && ph < 0.68 { (std::f32::consts::PI * (ph - 0.55) / 0.13).sin() } else { 0.0 };
        let n = r.next();
        let hp = n - lp;
        lp += (n - lp) * 0.3;
        *s += 0.06 * env * hp + 0.0008 * r.next();
    }
    v
}

/// Chords, a kick and a hat: stereo music with a wide spectrum, peak 0.6.
fn music(secs: f32) -> [Vec<f32>; 2] {
    let n = (secs * R) as usize;
    let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
    let mut rnd = Lcg(11);
    let chords: [[f32; 4]; 4] = [[110.0, 220.0, 261.63, 329.63], [87.31, 174.61, 220.0, 261.63], [98.0, 196.0, 246.94, 293.66], [82.41, 164.81, 207.65, 246.94]];
    for i in 0..n {
        let t = i as f32 / R;
        let tt = t % 1.5;
        let env = (1.0 - (-tt * 200.0).exp()) * (-tt * 1.4).exp();
        let mut s = 0.0;
        for f in chords[((t / 1.5) as usize) % 4] {
            for h in 1..=10 {
                s += (TAU * f * h as f32 * t).sin() / h as f32 * env * 0.12;
            }
        }
        let kt = t % 0.5;
        let kick = (TAU * (50.0 * kt + (70.0 / 30.0) * (1.0 - (-kt * 30.0).exp()))).sin() * (-kt * 18.0).exp() * 0.5;
        let hat = rnd.next() * (-((t + 0.125) % 0.25) * 90.0).exp() * 0.25;
        l[i] = s + kick + hat * 0.8;
        r[i] = s * 0.9 + kick + hat;
    }
    let pk = l.iter().chain(r.iter()).fold(0.0f32, |a, b| a.max(b.abs()));
    l.iter_mut().for_each(|v| *v *= 0.6 / pk);
    r.iter_mut().for_each(|v| *v *= 0.6 / pk);
    [l, r]
}

fn clicks() -> (Vec<Vec<f32>>, Vec<usize>) {
    let mut x = vec![0.0f32; (5.2 * R) as usize];
    let (mut at, mut r) = (Vec::new(), Lcg(3));
    for k in 0..8 {
        let t0 = (0.7 * R) as usize + (k as f32 * 0.55 * R) as usize + 137 * k;
        at.push(t0);
        for j in 0..96 {
            x[t0 + j] = 0.8 * (-(j as f32) / 14.0).exp() * r.next().signum() * (0.6 + 0.4 * r.next().abs());
        }
    }
    (vec![x.clone(), x], at)
}

/// What the 24-bit file holds: the reference.
fn read_wav(path: &Path) -> Vec<Vec<f32>> {
    let mut r = hound::WavReader::open(path).unwrap();
    let ch = r.spec().channels as usize;
    let all: Vec<f32> = r.samples::<i32>().map(|s| s.unwrap() as f32 / 8_388_607.0).collect();
    (0..ch).map(|c| all.iter().skip(c).step_by(ch).cloned().collect()).collect()
}

fn encode(dir: &Path, name: &str, chans: &[Vec<f32>], q: Quality) -> (PathBuf, Vec<Vec<f32>>, u64) {
    let wav = dir.join(format!("{name}.wav"));
    write_wav(&wav, 48_000, chans);
    let out = dir.join(format!("{name}-{q:?}.mp3").replace(['(', ')'], ""));
    let e = mp3::encode_wav(&wav, &out, q, &mp3::Tags { show: "S".into(), title: "T".into(), ..Default::default() }, &[], &mp3::Progress::default()).unwrap();
    (out, read_wav(&wav), e.bytes)
}

fn snr(src: &[f32], dec: &[f32]) -> f32 {
    let (a, b) = (4096, src.len() - 4096);
    let err: Vec<f32> = (a..b).map(|i| dec[i] - src[i]).collect();
    db(rms(&src[a..b])) - db(rms(&err))
}

fn lag_of(x: &[f32], y: &[f32], from: usize, len: usize, range: i32) -> i32 {
    let mut best = (f64::MIN, 0i32);
    for lag in -range..=range {
        let mut s = 0.0f64;
        for n in from..(from + len).min(x.len()) {
            let m = n as i32 + lag;
            if m >= 0 && (m as usize) < y.len() {
                s += x[n] as f64 * y[m as usize] as f64;
            }
        }
        if s > best.0 {
            best = (s, lag);
        }
    }
    best.1
}

fn tool(name: &str) -> Option<String> {
    ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].iter().map(|p| format!("{p}/{name}")).find(|f| Path::new(f).exists())
}

// ------------------------------------------------------------------------------------------------ the numbers

#[test]
fn every_setting_decodes_to_the_source_with_the_error_the_setting_promises() {
    // measured by `docs/PODCAST.md` against LAME 4.0 (14 s of the same signals): speech 20.8 / 24.9 / 28.6 / 31.9 dB and
    // VBR 24.9 dB at 128 / 192 / 256 / 320; the floors are a dB under that
    let dir = tmp("mp3q-snr");
    let s = speech(8.0);
    let m = music(8.0);
    let floors = [19.5, 23.5, 27.5, 30.5, 23.5];
    for (name, ch) in [("speech", vec![s.clone(), s.clone()]), ("music", m.to_vec())] {
        let mut last = 0.0;
        for (i, q) in QS.iter().enumerate() {
            let (out, src, bytes) = encode(&dir, name, &ch, *q);
            let d = decode(&out).0;
            assert_eq!(d.len(), 2);
            assert_eq!(d[0].len(), src[0].len(), "{name} {q:?}: gapless length");
            let lag = lag_of(&src[0], &d[0], 48_000, 96_000, 3000);
            assert_eq!(lag, 0, "{name} {q:?}: the decoded file is {lag} samples from the source");
            let (a, b) = (snr(&src[0], &d[0]), snr(&src[1], &d[1]));
            eprintln!("podcast: mp3 {name} {q:?}: SNR {a:.1} / {b:.1} dB, {:.1} kbps", bytes as f32 * 8.0 / 8.0 / 1000.0);
            assert!(a > floors[i] && b > floors[i] - 1.5, "{name} {q:?}: SNR {a:.1} / {b:.1} dB under {}", floors[i]);
            if i < 4 && i > 0 {
                assert!(a > last + 2.0, "{name} {q:?}: more bits must buy at least 2 dB ({a:.1} after {last:.1})");
            }
            if i < 4 {
                last = a;
            }
        }
    }
}

#[test]
fn the_decoders_agree_with_each_other() {
    // Symphonia and ffmpeg decode the same file to the same samples (to float rounding), whatever the setting
    let Some(ffmpeg) = tool("ffmpeg") else {
        eprintln!("podcast: ffmpeg is not installed: the second decoder was skipped");
        return;
    };
    let dir = tmp("mp3q-dec");
    let s = speech(4.0);
    for q in QS {
        let (out, _src, _) = encode(&dir, "dec", &[s.clone(), s.clone()], q);
        let a = decode(&out).0;
        let o = Command::new(&ffmpeg).args(["-v", "error", "-i", out.to_str().unwrap(), "-ac", "2", "-f", "f32le", "-"]).output().unwrap();
        let v: Vec<f32> = o.stdout.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let f: Vec<f32> = v.iter().step_by(2).cloned().collect();
        assert_eq!(f.len(), a[0].len(), "{q:?}: the two decoders give the same length");
        let worst = f.iter().zip(&a[0]).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
        assert!(worst < 2e-3, "{q:?}: the decoders differ by {worst}");
    }
}

#[test]
fn a_click_has_little_pre_echo_at_every_setting() {
    // 96-sample clicks after digital silence: the energy before the attack, over the attack's. Measured (ours / LAME 4.0)
    // in the 12 ms before: -20 / -33 dB at 128, -24 / -34 at 192, -28 / -33 at 256, -33 / -33 at 320; in the 24 to 12 ms
    // before: -64 / -98 at 128, -73 / -111 at 320.
    let dir = tmp("mp3q-click");
    let (ch, at) = clicks();
    let win = |x: &[f32], a: i64, b: i64| rms(&x[a.max(0) as usize..(b as usize).min(x.len())]);
    for q in QS {
        let (out, _, _) = encode(&dir, "click", &ch, q);
        let d = decode(&out).0;
        let lag = lag_of(&ch[0], &d[0], at[1] - 200, 600, 3000);
        assert_eq!(lag, 0);
        let (mut near, mut far, mut atk) = (0.0f32, 0.0f32, 0.0f32);
        for t in &at {
            let t = *t as i64;
            far += win(&d[0], t - 1152, t - 576).powi(2);
            near += win(&d[0], t - 576, t - 24).powi(2);
            atk += win(&d[0], t, t + 96).powi(2);
        }
        let (near, far, atk) = ((near / 8.0).sqrt(), (far / 8.0).sqrt(), (atk / 8.0).sqrt());
        eprintln!("podcast: mp3 pre-echo {q:?}: {:.1} dB under the attack in the last 12 ms, {:.1} dB before that", db(near) - db(atk), db(far) - db(atk));
        assert!(db(near) - db(atk) < -17.0, "{q:?}: pre-echo {:.1} dB under the attack", db(near) - db(atk));
        assert!(db(far) - db(atk) < -55.0, "{q:?}: early pre-echo {:.1} dB under the attack", db(far) - db(atk));
    }
}

#[test]
fn stereo_stays_stereo_and_mono_stays_mono() {
    let dir = tmp("mp3q-st");
    let n = (4.0 * R) as usize;
    let tone = |f: f32, a: f32| -> Vec<f32> { (0..n).map(|i| a * (TAU * f * i as f32 / R).sin()).collect() };
    let sp = speech(4.0);
    for q in [Quality::Cbr(128), Quality::Cbr(320), Quality::Vbr] {
        // one side only: nothing leaks into the other (joint stereo does not smear a hard-panned voice)
        let (out, _, _) = encode(&dir, "st", &[tone(1000.0, 0.5), vec![0.0; n]], q);
        let d = decode(&out).0;
        assert!(db(rms(&d[1][4096..n - 4096])) < -80.0, "{q:?}: the silent side is at {:.1} dBFS", db(rms(&d[1][4096..n - 4096])));
        assert!(db(rms(&d[0][4096..n - 4096])) > -10.0);
        // two different tones come out as two different tones
        let (out, _, _) = encode(&dir, "st2", &[tone(440.0, 0.4), tone(1200.0, 0.4)], q);
        let d = decode(&out).0;
        let g = |x: &[f32], f: f32| super::extra_tests::goertzel(&x[4096..n - 4096], R, f);
        assert!(g(&d[0], 440.0) > 0.38 && g(&d[0], 1200.0) < 0.004, "{q:?}: left {:.3} / {:.4}", g(&d[0], 440.0), g(&d[0], 1200.0));
        assert!(g(&d[1], 1200.0) > 0.38 && g(&d[1], 440.0) < 0.004, "{q:?}: right");
        // a centred voice stays centred and a voice in antiphase stays in antiphase: no mid / side leakage
        let (out, _, _) = encode(&dir, "dm", &[sp.clone(), sp.clone()], q);
        let d = decode(&out).0;
        let side: Vec<f32> = d[0].iter().zip(&d[1]).map(|(a, b)| a - b).collect();
        assert!(db(rms(&side)) < -90.0, "{q:?}: the side of dual mono is {:.1} dBFS", db(rms(&side)));
        let (out, _, _) = encode(&dir, "ap", &[sp.clone(), sp.iter().map(|v| -v).collect()], q);
        let d = decode(&out).0;
        let mid: Vec<f32> = d[0].iter().zip(&d[1]).map(|(a, b)| a + b).collect();
        assert!(db(rms(&mid)) < -90.0, "{q:?}: the mid of antiphase is {:.1} dBFS", db(rms(&mid)));
        // a mono file is one channel, and at least as clean as the stereo one at the same rate
        let (out, src, _) = encode(&dir, "mo", &[sp.clone()], q);
        let (d, rate) = decode(&out);
        assert_eq!((d.len(), rate), (1, 48_000), "{q:?}");
        let s = snr(&src[0], &d[0]);
        assert!(s > 26.0, "{q:?}: mono SNR {s:.1}");
    }
}

#[test]
fn loud_material_does_not_clip_on_decode() {
    // material at the limiter's ceiling (-1 dBFS) and at -0.1 dBFS, hard driven: the decoded peak stays under full scale
    let dir = tmp("mp3q-loud");
    let m = music(6.0);
    for (name, peak) in [("ceil", 0.891f32), ("hot", 0.989)] {
        let ch: Vec<Vec<f32>> = m
            .iter()
            .map(|c| {
                let v: Vec<f32> = c.iter().map(|x| (x * 3.0).tanh()).collect();
                let pk = v.iter().fold(0.0f32, |a, b| a.max(b.abs()));
                v.iter().map(|x| x / pk * peak).collect()
            })
            .collect();
        for q in QS {
            let (out, _, _) = encode(&dir, name, &ch, q);
            let d = decode(&out).0;
            let pk = d.iter().flatten().fold(0.0f32, |a, b| a.max(b.abs()));
            let over = d.iter().flatten().filter(|v| v.abs() > 1.0).count();
            eprintln!("podcast: mp3 loud {name} {q:?}: decoded peak {pk:.3} ({:.2} dBFS), {over} samples over full scale", db(pk));
            // at the ceiling the decoded peak may grow a little (quantisation noise adds to it) but stays under full scale;
            // at -0.1 dBFS it may touch it: a float decoder keeps the value, a 16-bit one clips it, so the limit is 0.7 dB
            if name == "ceil" {
                assert_eq!(over, 0, "{name} {q:?}: {over} samples clip, peak {pk}");
                assert!(pk < peak + 0.06, "{name} {q:?}: the peak grew from {peak} to {pk}");
            } else {
                assert!(pk < peak * 1.08, "{name} {q:?}: the peak grew from {peak} to {pk}");
            }
        }
    }
}

fn frames_of(bytes: &[u8]) -> (Vec<usize>, usize) {
    // (sizes, frames whose main_data_begin is not 0: the bit reservoir is in use)
    let mut p = if &bytes[..3] == b"ID3" { 10 + (((bytes[6] as usize & 0x7F) << 21) | ((bytes[7] as usize & 0x7F) << 14) | ((bytes[8] as usize & 0x7F) << 7) | (bytes[9] as usize & 0x7F)) } else { 0 };
    const BR: [usize; 16] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0];
    const SR: [usize; 4] = [44100, 48000, 32000, 0];
    let (mut sizes, mut res) = (Vec::new(), 0);
    while p + 6 <= bytes.len() {
        if bytes[p] != 0xFF || bytes[p + 1] & 0xE0 != 0xE0 {
            p += 1;
            continue;
        }
        let (br, sr) = (BR[(bytes[p + 2] >> 4) as usize], SR[((bytes[p + 2] >> 2) & 3) as usize]);
        if br == 0 || sr == 0 {
            p += 1;
            continue;
        }
        let len = 144 * br * 1000 / sr + ((bytes[p + 2] >> 1) & 1) as usize;
        let o = p + 4 + if bytes[p + 1] & 1 == 0 { 2 } else { 0 };
        if (((bytes[o] as usize) << 1) | (bytes[o + 1] >> 7) as usize) > 0 {
            res += 1;
        }
        sizes.push(len);
        p += len;
    }
    (sizes, res)
}

#[test]
fn cbr_320_meets_its_bit_rate_without_the_reservoir_and_still_beats_256() {
    let dir = tmp("mp3q-320");
    let m = music(10.0);
    let s = speech(10.0);
    let mut ch = m.to_vec();
    ch[0].extend(&s);
    ch[1].extend(&s);
    let secs = ch[0].len() as f32 / R;
    let mut snrs = Vec::new();
    for q in [Quality::Cbr(256), Quality::Cbr(320)] {
        let (out, src, _) = encode(&dir, "br", &ch, q);
        let bytes = std::fs::read(&out).unwrap();
        let (sizes, res) = frames_of(&bytes);
        let kbps = bytes.len() as f32 * 8.0 / secs / 1000.0;
        let want = if q == Quality::Cbr(320) { 320.0 } else { 256.0 };
        assert!((kbps - want).abs() < want * 0.01, "{q:?}: {kbps:.1} kbps");
        assert!(sizes.windows(2).all(|w| w[0] == w[1]), "{q:?}: constant frame size");
        if q == Quality::Cbr(320) {
            assert_eq!(res, 0, "320 runs without the bit reservoir");
            assert_eq!(sizes[0], 960);
        } else {
            assert!(res > sizes.len() * 9 / 10, "{q:?}: the reservoir is in use ({res} of {})", sizes.len());
        }
        let d = decode(&out).0;
        snrs.push(snr(&src[0], &d[0]));
    }
    eprintln!("podcast: mp3 320 without the reservoir: SNR {:.1} dB against {:.1} dB at 256 with it", snrs[1], snrs[0]);
    assert!(snrs[1] > snrs[0] + 1.5, "320 must beat 256: {snrs:?}");
}

#[test]
fn the_length_is_exact_and_a_seek_lands_where_the_decoder_says() {
    use symphonia::core::{audio::SampleBuffer, codecs::DecoderOptions, formats::{FormatOptions, SeekMode, SeekTo}, io::MediaSourceStream, meta::MetadataOptions, probe::Hint, units::Time};
    let dir = tmp("mp3q-seek");
    let m = music(12.0);
    for q in [Quality::Cbr(192), Quality::Cbr(320), Quality::Vbr] {
        let (out, src, _) = encode(&dir, "sk", &m.to_vec(), q);
        let total = src[0].len();
        let open = || {
            let mut hint = Hint::new();
            hint.with_extension("mp3");
            let probed = symphonia::default::get_probe().format(&hint, MediaSourceStream::new(Box::new(std::fs::File::open(&out).unwrap()), Default::default()), &FormatOptions { enable_gapless: true, ..Default::default() }, &MetadataOptions::default()).unwrap();
            let format = probed.format;
            let track = format.default_track().unwrap();
            let (id, frames) = (track.id, track.codec_params.n_frames);
            let dec = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).unwrap();
            (format, dec, id, frames)
        };
        let (_, _, _, frames) = open();
        assert_eq!(frames, Some(total as u64), "{q:?}: the Info frame carries the exact length");
        for t in [0.5f64, 3.3, 6.0, 9.7] {
            let (mut format, mut dec, id, _) = open();
            let s = format.seek(SeekMode::Accurate, SeekTo::Time { time: Time::from(t), track_id: Some(id) }).unwrap();
            let want = (t * 48_000.0) as i64;
            assert!(s.actual_ts as i64 <= want && want - (s.actual_ts as i64) < 3 * 1152, "{q:?} at {t}: landed {} samples early", want - s.actual_ts as i64);
            dec.reset();
            let mut got: Vec<f32> = Vec::new();
            while got.len() < 24_000 {
                let Ok(p) = format.next_packet() else { break };
                if p.track_id() != id {
                    continue;
                }
                if let Ok(d) = dec.decode(&p) {
                    let spec = *d.spec();
                    let n = spec.channels.count();
                    let mut sb = SampleBuffer::<f32>::new(d.capacity() as u64, spec);
                    sb.copy_interleaved_ref(d);
                    got.extend(sb.samples().chunks_exact(n).map(|f| f[0]));
                }
            }
            // the samples that come out are the source's from the position the seek reported, to the sample
            let probe = &got[2000..2000 + 12_000];
            let from = s.actual_ts as i64 + 2000;
            let mut best = (f64::MIN, 0i64);
            for off in -40..=40i64 {
                let a = (from + off) as usize;
                let c: f64 = (0..probe.len()).step_by(3).map(|k| probe[k] as f64 * src[0][a + k] as f64).sum();
                if c > best.0 {
                    best = (c, off);
                }
            }
            assert_eq!(best.1, 0, "{q:?} at {t} s: the decoded block is {} samples from where the seek said it was", best.1);
        }
        // a second decoder agrees about the length and about where `-ss` lands
        if let (Some(ffmpeg), Some(ffprobe)) = (tool("ffmpeg"), tool("ffprobe")) {
            let o = Command::new(&ffprobe).args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1", out.to_str().unwrap()]).output().unwrap();
            let dur: f64 = String::from_utf8_lossy(&o.stdout).trim().parse().unwrap();
            assert!((dur - total as f64 / 48_000.0).abs() < 0.001, "{q:?}: ffprobe says {dur} s");
            let o = Command::new(&ffmpeg).args(["-v", "error", "-ss", "6.0", "-i", out.to_str().unwrap(), "-t", "1", "-ac", "1", "-f", "f32le", "-"]).output().unwrap();
            let f: Vec<f32> = o.stdout.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
            assert_eq!(f.len(), 48_000);
            let lag = lag_of(&src[0][288_000..288_000 + 48_000].to_vec(), &f, 4000, 24_000, 400);
            assert!(lag.abs() <= 1, "{q:?}: ffmpeg -ss 6.0 lands {lag} samples off");
        }
    }
}

#[test]
fn a_second_reader_finds_the_same_tags_and_chapters() {
    let Some(ffprobe) = tool("ffprobe") else {
        eprintln!("podcast: ffprobe is not installed: the second reader was skipped");
        return;
    };
    let dir = tmp("mp3q-tags");
    let s = speech(8.0);
    let wav = dir.join("t.wav");
    write_wav(&wav, 48_000, &[s.clone(), s]);
    let out = dir.join("t.mp3");
    let chapters = mp3::chapters_from(&[(1.5, "Welcome".to_string()), (4.25, String::new()), (6.0, "Sponsor: Zürich".to_string())], 8.0);
    let tags = mp3::Tags { show: "My Show".into(), title: "Ep 1 - Äpfel".into(), track: Some(7), date: "2026-11-28".into(), comment: "hello".into() };
    mp3::encode_wav(&wav, &out, Quality::Cbr(128), &tags, &chapters, &mp3::Progress::default()).unwrap();
    let o = Command::new(&ffprobe).args(["-v", "error", "-show_chapters", "-show_format", "-of", "flat", out.to_str().unwrap()]).output().unwrap();
    let t = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(String::from_utf8_lossy(&o.stderr).trim().is_empty(), "ffprobe complained: {}", String::from_utf8_lossy(&o.stderr));
    for (i, c) in chapters.iter().enumerate() {
        assert!(t.contains(&format!("chapters.chapter.{i}.start={}\n", c.start_ms)), "chapter {i} start in {t}");
        assert!(t.contains(&format!("chapters.chapter.{i}.end={}\n", c.end_ms)), "chapter {i} end");
        assert!(t.contains(&format!("chapters.chapter.{i}.tags.title=\"{}\"", c.title)), "chapter {i} title {}", c.title);
    }
    for want in ["format.tags.title=\"Ep 1 - Äpfel\"", "format.tags.artist=\"My Show\"", "format.tags.album=\"My Show\"", "format.tags.track=\"7\"", "format.tags.date=\"2026-11-28\"", "format.tags.genre=\"Podcast\"", "format.tags.comment=\"hello\""] {
        assert!(t.contains(want), "{want} missing in {t}");
    }
}

#[test]
fn the_memory_budget_is_512_mb_and_only_the_reservoir_rates_have_a_limit() {
    assert_eq!(mp3::MEMORY_BUDGET_MB, 512.0);
    // CBR 128 / 192 / 256 bank the whole file (3.2 / 5.2 / 6.1 MB a minute, stereo); 320 and VBR do not
    assert!((mp3::max_minutes(Quality::Cbr(128), 2).unwrap() - 160.0).abs() < 1.0);
    assert!((mp3::max_minutes(Quality::Cbr(192), 2).unwrap() - 98.0).abs() < 1.0);
    assert!((mp3::max_minutes(Quality::Cbr(256), 2).unwrap() - 84.0).abs() < 1.0);
    assert!(mp3::max_minutes(Quality::Cbr(256), 1).unwrap() > 160.0, "a mono stem needs half");
    assert_eq!(mp3::max_minutes(Quality::Cbr(320), 2), None);
    assert_eq!(mp3::max_minutes(Quality::Vbr, 2), None);
    let b = mp3::MEMORY_BUDGET_MB;
    assert_eq!(mp3::fit_quality(Quality::Cbr(128), 2, 200.0, b), Quality::Cbr(320));
    assert_eq!(mp3::fit_quality(Quality::Cbr(128), 2, 100.0, b), Quality::Cbr(128));
    assert_eq!(mp3::fit_quality(Quality::Cbr(320), 2, 900.0, b), Quality::Cbr(320));
    assert_eq!(mp3::fit_quality(Quality::Vbr, 2, 900.0, b), Quality::Vbr);
    assert_eq!(mp3::fallback_note(Quality::Cbr(128), Quality::Cbr(320)).as_deref(), Some("128 KBPS TOO LONG FOR RAM - USING 320"));
    assert_eq!(mp3::fallback_note(Quality::Cbr(128), Quality::Cbr(128)), None);
}

#[test]
fn a_file_too_long_for_its_rate_goes_out_at_320_and_says_so_and_the_others_are_untouched() {
    let dir = tmp("mp3q-long");
    let s = speech(8.0);
    let wav = dir.join("long.wav");
    write_wav(&wav, 48_000, &[s.clone(), s]);
    let tags = mp3::Tags::default();
    // 128 kbps banks about 0.43 MB for 8 s: a 0.2 MB budget makes it too long
    let prog = mp3::Progress::default();
    let out = dir.join("long.mp3");
    let e = mp3::encode_wav_in(&wav, &out, Quality::Cbr(128), &tags, &[], &prog, 0.2).unwrap();
    assert_eq!(prog.fell_back.load(std::sync::atomic::Ordering::Relaxed), 128);
    let bytes = std::fs::read(&out).unwrap();
    let frames = frames_of(&bytes).0;
    assert!(frames.len() > 100 && frames.iter().all(|&n| n == 960), "every frame is a 320 kbps frame: {:?}", &frames[..5.min(frames.len())]);
    assert_eq!(e.frames, 8 * 48_000);
    // a file that fits keeps its rate and sets nothing
    let prog = mp3::Progress::default();
    mp3::encode_wav_in(&wav, &out, Quality::Cbr(128), &tags, &[], &prog, 512.0).unwrap();
    assert_eq!(prog.fell_back.load(std::sync::atomic::Ordering::Relaxed), 0);
    assert!(frames_of(&std::fs::read(&out).unwrap()).0.iter().any(|&n| n == 384));
    // 320 and VBR have no limit: nothing falls back whatever the budget
    for q in [Quality::Cbr(320), Quality::Vbr] {
        let prog = mp3::Progress::default();
        mp3::encode_wav_in(&wav, &out, q, &tags, &[], &prog, 0.0).unwrap();
        assert_eq!(prog.fell_back.load(std::sync::atomic::Ordering::Relaxed), 0);
    }
}

#[test]
fn the_panel_says_when_a_rate_is_too_long_and_when_the_master_is_over_the_mp3_ceiling() {
    use crate::apps::podcast::wide;
    let r = crate::apps::podcast::tests::rig();
    let sh = &r.a.sh;
    let meas = |tp: f32| crate::apps::podcast::dsp::Measure { integrated: -16.0, true_peak_db: tp, range: 5.0, sample_peak_db: tp };
    let last = |secs: f32, tp: f32| wide::LastTake { dir: std::path::PathBuf::new(), name: "take-001".into(), secs, wave: vec![], markers: vec![], measure: Some(meas(tp)), after: Some(meas(tp)), final_secs: secs, format: String::new() };
    fn model<'a>(sh: &'a crate::apps::podcast::engine::Shared, l: &'a wide::LastTake, fell: u32) -> wide::Model<'a> {
        wide::Model { sh, bank: 0, sel_pad: 0, sel_ch: 0, status: "", srcs: &[], armed: false, markers: 0, last: Some(l), left_min: 0, busy: false, take_no: 1, kb: None, armed_fader: None, show_name: "", episode: "", mp3_busy: false, mp3_frac: 0.0, mp3_fell: fell, rec_fmt: crate::apps::podcast::record::RecFormat::STANDARD, rec_stems: 0, rec_free: 0, engine_rate: 48_000, focus_label: String::new() }
    }
    sh.set(crate::apps::podcast::params::G_MP3_RATE, 0.0);
    assert_eq!(wide::mp3_note(&model(sh, &last(200.0 * 60.0, -1.5), 0)), "128 KBPS TOO LONG FOR RAM - USING 320");
    assert_eq!(wide::mp3_note(&model(sh, &last(30.0 * 60.0, -1.5), 0)), "");
    let n = wide::mp3_note(&model(sh, &last(30.0 * 60.0, -0.2), 0));
    assert!(n.contains("ABOVE -1.0") && n.contains("MAY CLIP"), "{n}");
    // after an export that fell back the note stays
    assert!(wide::mp3_note(&model(sh, &last(30.0 * 60.0, -1.5), 192)).contains("192 KBPS TOO LONG"));
    // the limiter's ceiling default is the MP3 ceiling
    assert_eq!(sh.p(crate::apps::podcast::params::G_CEIL), wide::MP3_CEILING_DB);
}

#[test]
fn the_air_panel_says_how_late_the_monitor_is_and_the_way_round_it() {
    let r = crate::apps::podcast::tests::rig();
    let t = crate::apps::podcast::wide::latency_note(&r.a.sh);
    assert!(t.contains("MS LATE") && t.contains("DIRECT MONITORING FOR ZERO LATENCY"), "{t}");
}

#[test]
#[ignore = "writes a 1 GB WAV and encodes 60 minutes: run by hand with --ignored --nocapture"]
fn mp3_sixty_minutes() {
    let dir = tmp("mp3q-hour");
    let wav = dir.join("hour.wav");
    let spec = hound::WavSpec { channels: 2, sample_rate: 48_000, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
    let s = speech(30.0);
    let m = music(30.0);
    let mut w = hound::WavWriter::create(&wav, spec).unwrap();
    for blk in 0..120 {
        for i in 0..s.len() {
            let (l, r) = if blk % 2 == 0 { (s[i], s[i]) } else { (m[0][i], m[1][i]) };
            w.write_sample((l.clamp(-1.0, 1.0) * 8_388_607.0) as i32).unwrap();
            w.write_sample((r.clamp(-1.0, 1.0) * 8_388_607.0) as i32).unwrap();
        }
    }
    w.finalize().unwrap();
    for q in [Quality::Vbr, Quality::Cbr(320), Quality::Cbr(128)] {
        let out = dir.join("hour.mp3");
        let t0 = std::time::Instant::now();
        let e = mp3::encode_wav(&wav, &out, q, &mp3::Tags::default(), &[], &mp3::Progress::default()).unwrap();
        eprintln!("podcast: 60 minutes {q:?}: {:.1} s, {:.1} MB, {} frames", t0.elapsed().as_secs_f32(), e.bytes as f32 / 1e6, e.frames);
        assert_eq!(e.frames, 172_800_000);
    }
}
