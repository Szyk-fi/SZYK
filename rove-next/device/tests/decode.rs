//! Every compressed format the DJ library lists decodes to the real tone
//! that went in: right length, right rate, left 440 Hz and right 660 Hz
//! (mono plays on both sides). Fixtures are half-second ffmpeg sine tones.
use rove_device::decode;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Frequency from rising zero crossings over the middle of the tone, away
/// from encoder padding at either end.
fn hz(samples: &[i16], rate: u32) -> f32 {
    let mid = &samples[samples.len() / 4..samples.len() * 3 / 4];
    let rises: Vec<usize> = mid
        .windows(2)
        .enumerate()
        .filter(|(_, w)| w[0] < 0 && w[1] >= 0)
        .map(|(i, _)| i)
        .collect();
    let span = (rises[rises.len() - 1] - rises[0]) as f32;
    (rises.len() - 1) as f32 * rate as f32 / span
}

/// ffmpeg's sine source is 1/8 full scale; the stereo files are mixed at half that.
fn check(name: &str, right_hz: f32, peak_expected: f32) {
    let track = decode::read(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(track.rate(), 44_100, "{name}");
    let seconds = track.seconds() as f32;
    let frames: Vec<[f32; 2]> = (0..track.len() as isize).map(|i| track.frame(i)).collect();
    // Lossy codecs add a frame or two of padding.
    assert!((0.48..0.6).contains(&seconds), "{name}: {seconds} s");
    let left: Vec<i16> = frames.iter().map(|f| (f[0] * 32767.0) as i16).collect();
    let right: Vec<i16> = frames.iter().map(|f| (f[1] * 32767.0) as i16).collect();
    // Middle half only: lossy codecs ring at the cut edges.
    let peak = left[left.len() / 4..left.len() * 3 / 4]
        .iter()
        .map(|s| s.unsigned_abs())
        .max()
        .unwrap_or(0);
    assert!(
        (f32::from(peak) / peak_expected - 1.0).abs() < 0.1,
        "{name}: peak {peak}"
    );
    assert!((hz(&left, 44_100) - 440.0).abs() < 3.0, "{name} left");
    assert!((hz(&right, 44_100) - right_hz).abs() < 3.0, "{name} right");
}

#[test]
fn mp3_decodes() {
    check("tone.mp3", 660.0, 2048.0);
}

#[test]
fn aac_in_m4a_decodes() {
    check("tone.m4a", 660.0, 2048.0);
}

#[test]
fn alac_decodes_mono_to_both_sides() {
    check("alac.m4a", 440.0, 4096.0);
}

#[test]
fn flac_decodes() {
    check("tone.flac", 660.0, 2048.0);
}

#[test]
fn aiff_decodes() {
    check("tone.aiff", 660.0, 2048.0);
}

#[test]
fn ogg_vorbis_decodes() {
    check("tone.ogg", 660.0, 2048.0);
}

#[test]
fn the_library_lists_every_format_and_skips_others() {
    let found = rove_device::dj::library(&fixture(""));
    let names: Vec<&str> = found
        .iter()
        .map(|(_, p)| p.file_name().and_then(|n| n.to_str()).unwrap_or(""))
        .collect();
    for name in [
        "tone.mp3",
        "tone.m4a",
        "alac.m4a",
        "tone.flac",
        "tone.aiff",
        "tone.ogg",
    ] {
        assert!(names.contains(&name), "{name} missing from {names:?}");
    }
    assert!(decode::read(&fixture("missing.mp3")).is_err());
    assert!(!decode::playable(Path::new("notes.txt")));
}
