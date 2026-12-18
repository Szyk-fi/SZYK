//! Whole-track analysis finds the tempo, bar line and key of synthetic
//! tracks whose answers are known exactly, and refuses audio with no
//! steady pulse.
use rove_audio::analysis::key::Mode;
use rove_audio::dj::analysis::{analyze, camelot};
use rove_sdk::media::{to_i16, Track};

const RATE: u32 = 44_100;

struct Song {
    bpm: f64,
    first_beat: f64,
    seconds: f64,
    /// Pad chord as MIDI notes; empty for drums only.
    chord: &'static [u8],
    hats: bool,
    /// A rolling bass note on every off-beat, as house basslines go.
    offbeat_bass: bool,
}

fn hz(note: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(note) - 69.0) / 12.0)
}

/// Kick on every beat (beat one of each bar louder, with a bass note under
/// it), closed hats on the off-beats, and a quiet sustained pad.
fn render(song: &Song) -> Track {
    let n = (song.seconds * f64::from(RATE)) as usize;
    let mut out = vec![0.0f64; n];
    let period = 60.0 / song.bpm;
    let mut noise = 0x1234_5678u32;
    let mut beat = 0usize;
    loop {
        let t0 = song.first_beat + beat as f64 * period;
        if t0 >= song.seconds {
            break;
        }
        let downbeat = beat.is_multiple_of(4);
        let start = (t0 * f64::from(RATE)) as usize;
        for i in 0..(0.25 * f64::from(RATE)) as usize {
            let Some(s) = out.get_mut(start + i) else {
                break;
            };
            let t = i as f64 / f64::from(RATE);
            // Sine kick sweeping 170 Hz down to 50 Hz, as drum machines make them
            // (the phase is the integral of that frequency).
            let phase =
                std::f64::consts::TAU * (50.0 * t + 120.0 * (1.0 - (-t * 30.0).exp()) / 30.0);
            let level = if downbeat { 0.9 } else { 0.6 };
            *s += level * phase.sin() * (-t * 12.0).exp();
            if downbeat {
                *s += 0.3 * (std::f64::consts::TAU * 55.0 * t).sin() * (-t * 4.0).exp();
            }
        }
        if song.offbeat_bass {
            let at = ((t0 + period / 2.0) * f64::from(RATE)) as usize;
            for i in 0..(period / 2.0 * f64::from(RATE)) as usize {
                let Some(s) = out.get_mut(at + i) else { break };
                let t = i as f64 / f64::from(RATE);
                *s += 0.45 * (std::f64::consts::TAU * 65.0 * t).sin() * (-t * 6.0).exp();
            }
        }
        if song.hats {
            let hat = ((t0 + period / 2.0) * f64::from(RATE)) as usize;
            let mut last = 0.0;
            for i in 0..(0.03 * f64::from(RATE)) as usize {
                let Some(s) = out.get_mut(hat + i) else { break };
                noise ^= noise << 13;
                noise ^= noise >> 17;
                noise ^= noise << 5;
                let white = f64::from(noise) / f64::from(u32::MAX) * 2.0 - 1.0;
                // First difference tilts the noise up into hi-hat range.
                *s += 0.2 * (white - last) * (-(i as f64) / 300.0).exp();
                last = white;
            }
        }
        beat += 1;
    }
    for (i, s) in out.iter_mut().enumerate() {
        let t = i as f64 / f64::from(RATE);
        for &note in song.chord {
            for (harmonic, level) in [(1.0, 0.06), (2.0, 0.03), (3.0, 0.015)] {
                *s += level * (std::f64::consts::TAU * hz(note) * harmonic * t).sin();
            }
        }
    }
    let frames: Vec<[i16; 2]> = out
        .iter()
        .map(|&v| {
            let v = to_i16(v as f32);
            [v, v]
        })
        .collect();
    Track::new(RATE, frames.into_boxed_slice()).expect("track")
}

#[test]
fn house_track_gets_its_tempo_bar_line_and_key() {
    let track = render(&Song {
        bpm: 124.0,
        first_beat: 0.3,
        seconds: 30.0,
        chord: &[57, 60, 64, 69],
        hats: true,
        offbeat_bass: false,
    });
    let a = analyze(&track).expect("analysis");
    let grid = a.grid.expect("grid");
    assert_eq!(grid.bpm, 124.0, "{grid:?}");
    assert!((grid.anchor - 0.3).abs() < 0.003, "{grid:?}");
    let key = a.key.expect("key");
    assert_eq!((key.tonic, key.mode), (9, Mode::Minor), "{key:?}");
    assert_eq!(camelot(&key), "8A");
    assert_eq!(a.bands[0].len(), a.bands[2].len());
    // Kicks dominate the low band at the beat and the hats the high band
    // between beats.
    let at = |t: f64| (t / a.hop_seconds) as usize;
    let beat = 0.3 + 4.0 * 60.0 / 124.0;
    assert!(a.bands[0][at(beat + 0.01)] > 0.5);
    assert!(a.bands[2][at(beat + 30.0 / 124.0 + 0.01)] > a.bands[2][at(beat + 0.12)]);
}

#[test]
fn fractional_tempo_and_a_late_first_beat() {
    let track = render(&Song {
        bpm: 128.4,
        first_beat: 1.37,
        seconds: 40.0,
        chord: &[],
        hats: true,
        offbeat_bass: false,
    });
    let grid = analyze(&track).expect("analysis").grid.expect("grid");
    assert!((grid.bpm - 128.4).abs() < 0.02, "{grid:?}");
    // A bar is 4 * 0.467 = 1.87 s, so the first bar line is 1.37 itself.
    assert!((grid.anchor - 1.37).abs() < 0.003, "{grid:?}");
}

#[test]
fn an_offbeat_bassline_does_not_pull_the_grid_off_the_kick() {
    let track = render(&Song {
        bpm: 122.0,
        first_beat: 0.5,
        seconds: 30.0,
        chord: &[],
        hats: true,
        offbeat_bass: true,
    });
    let grid = analyze(&track).expect("analysis").grid.expect("grid");
    assert_eq!(grid.bpm, 122.0, "{grid:?}");
    assert!((grid.anchor - 0.5).abs() < 0.003, "{grid:?}");
}

#[test]
fn drum_and_bass_reads_at_full_tempo() {
    let track = render(&Song {
        bpm: 174.0,
        first_beat: 0.1,
        seconds: 30.0,
        chord: &[],
        hats: true,
        offbeat_bass: false,
    });
    let grid = analyze(&track).expect("analysis").grid.expect("grid");
    assert_eq!(grid.bpm, 174.0, "{grid:?}");
}

#[test]
fn a_pad_with_no_beat_has_no_grid() {
    let track = render(&Song {
        bpm: 120.0,
        first_beat: 1000.0,
        seconds: 20.0,
        chord: &[48, 60, 62, 64, 67, 71],
        hats: false,
        offbeat_bass: false,
    });
    let a = analyze(&track).expect("analysis");
    assert!(a.grid.is_none(), "{:?}", a.grid);
    let key = a.key.expect("key");
    assert_eq!((key.tonic, key.mode), (0, Mode::Major));
    assert_eq!(camelot(&key), "8B");
}

#[test]
fn hits_at_random_times_have_no_grid() {
    let n = 30 * RATE as usize;
    let mut out = vec![0i16; n];
    let mut x = 0x9e37_79b9u32;
    let mut at = 0usize;
    loop {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        // Gaps of 0.1 to 0.9 s, no two alike.
        at += (0.1 * RATE as f32 + (x % (RATE * 8 / 10)) as f32) as usize;
        if at + 4000 >= n {
            break;
        }
        for i in 0..4000 {
            let t = i as f32 / RATE as f32;
            out[at + i] =
                to_i16(0.8 * (std::f32::consts::TAU * 80.0 * t).sin() * (-t * 20.0).exp());
        }
    }
    let frames: Vec<[i16; 2]> = out.iter().map(|&v| [v, v]).collect();
    let track = Track::new(RATE, frames.into_boxed_slice()).expect("track");
    let a = analyze(&track).expect("analysis");
    assert!(a.grid.is_none(), "{:?}", a.grid);
}
