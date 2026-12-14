use rove_runtime::{
    builtins,
    cartridge::Cartridge,
    cartridge_store::Store,
    stream::{self, FRAMES, PACKET_BYTES},
    stream_analysis::{Analysis, ANALYSIS_BYTES, BINS},
};
use std::{
    fs,
    io::Cursor,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

fn amplitudes(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&b| f32::from_le_bytes(b))
        .collect()
}

#[test]
fn fft_packet_reports_coherent_tone_and_silence() {
    let mut analysis = Analysis::new().expect("FFT");
    let mut pcm = [0; PACKET_BYTES];
    let mut output = [0; ANALYSIS_BYTES];
    let tone_bin = 16;
    for (i, frame) in pcm[4..].as_chunks_mut::<12>().0.iter_mut().enumerate() {
        let v = (0.25 * (std::f64::consts::TAU * i as f64 * tone_bin as f64 / FRAMES as f64).sin())
            as f32;
        frame[..4].copy_from_slice(&v.to_le_bytes());
    }
    analysis.encode(&pcm, &mut output).expect("analysis");
    let bins = amplitudes(&output);
    assert_eq!(bins.len(), BINS);
    assert!((bins[tone_bin] - 0.25).abs() < 1e-6);
    assert!(bins
        .iter()
        .enumerate()
        .all(|(i, v)| i == tone_bin || *v <= 0.125001));
    pcm.fill(0);
    analysis.encode(&pcm, &mut output).expect("silence");
    assert!(amplitudes(&output).iter().all(|&v| v == 0.0));
}

static TEMP: AtomicU64 = AtomicU64::new(0);
struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn mixed_v1_v2_requests_keep_fixed_packet_boundaries() {
    let dir = Dir(std::env::temp_dir().join(format!(
        "rove-spectrum-{}-{}",
        std::process::id(),
        TEMP.fetch_add(1, Ordering::Relaxed)
    )));
    fs::create_dir(&dir.0).expect("directory");
    let registry = builtins::registry().expect("registry");
    let store = Store::open(&dir.0).expect("store");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/reference_poly.roveapp"),
    )
    .expect("package");
    store.install(&registry, &package).expect("install");
    let host = stream::Stream::new(&registry, &store, package.id(), 1).expect("stream");
    let mut output = Vec::new();
    stream::serve(
        host,
        Cursor::new(b"block 69\nblock2 69\nblock -\nquit\n"),
        &mut output,
    )
    .expect("serve");
    assert_eq!(output.len(), PACKET_BYTES * 3 + ANALYSIS_BYTES);
    assert_eq!(&output[..4], b"ROV1");
    assert_eq!(&output[PACKET_BYTES..PACKET_BYTES + 4], b"ROV2");
    let start = 2 * PACKET_BYTES;
    let bins = amplitudes(&output[start..start + ANALYSIS_BYTES]);
    assert!(bins.iter().any(|&v| v > 0.01));
    assert!(bins.iter().all(|v| v.is_finite() && *v >= 0.0));
    assert_eq!(
        &output[start + ANALYSIS_BYTES..start + ANALYSIS_BYTES + 4],
        b"ROV1"
    );
}
