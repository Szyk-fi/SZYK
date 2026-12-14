use rove_runtime::{audition, builtins, cartridge::Cartridge, cartridge_store::Store};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static TEMP: AtomicU64 = AtomicU64::new(0);
struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "rove-audition-{}-{}",
            std::process::id(),
            TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).expect("directory");
        Self(p)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn actual_cartridge_auditions_produce_audio_or_cv_not_both() {
    let dir = Dir::new();
    let registry = builtins::registry().expect("registry");
    let store = Store::open(&dir.0).expect("store");
    for text in [
        include_str!("../../../cartridges/reference_poly.roveapp"),
        include_str!("../../../cartridges/adsr.roveapp"),
        include_str!("../../../cartridges/stereo_delay.roveapp"),
        include_str!("../../../cartridges/stereo_reverb.roveapp"),
    ] {
        let cartridge = Cartridge::decode(&registry, text).expect("package");
        store.install(&registry, &cartridge).expect("install");
        let preview =
            audition::render(&registry, &store, cartridge.id(), 1, 69, &[]).expect("preview");
        assert_eq!(preview.audio.channels().0.len(), 96000);
        assert_eq!(preview.waveform.len(), audition::POINTS);
        assert!(preview
            .waveform
            .iter()
            .all(|&(a, b)| a.is_finite() && b.is_finite() && a <= b));
        if cartridge.id() == "adsr" {
            assert!(preview.signal_only);
            assert_eq!(preview.audio.metrics().peak, 0.0);
            assert!(preview.waveform.iter().any(|&(_, hi)| hi > 0.5));
        } else {
            assert!(!preview.signal_only);
            assert!(preview.audio.metrics().peak > 0.01);
            assert!(preview.audio.metrics().peak <= 0.95);
        }
    }
    let silent = audition::render(&registry, &store, "reference_poly", 1, 69, &[("gain", 0.0)])
        .expect("preview");
    assert_eq!(silent.audio.metrics().peak, 0.0);
    assert!(audition::render(
        &registry,
        &store,
        "reference_poly",
        1,
        69,
        &[("gain", f32::NAN)]
    )
    .is_err());
    assert!(audition::render(
        &registry,
        &store,
        "reference_poly",
        1,
        69,
        &[("gain", 0.0), ("gain", 1.0)]
    )
    .is_err());
}

#[test]
fn native_preview_cli_protocol_is_clean_and_wav_is_create_only() {
    let dir = Dir::new();
    let registry = builtins::registry().expect("registry");
    let store = Store::open(&dir.0).expect("store");
    let package = Cartridge::decode(
        &registry,
        include_str!("../../../cartridges/reference_poly.roveapp"),
    )
    .expect("package");
    store.install(&registry, &package).expect("install");
    let root = dir.0.to_str().expect("path");
    let exe = env!("CARGO_BIN_EXE_rove-runtime");
    let run = |args: &[&str]| {
        std::process::Command::new(exe)
            .args(args)
            .output()
            .expect("command")
    };
    let result = run(&["preview", "catalog", root]);
    assert!(result.status.success());
    assert_eq!(
        String::from_utf8_lossy(&result.stdout),
        "tile\treference_poly\t1\tReference Poly\tSynth\treference_poly\n"
    );
    let result = run(&["preview", "describe", root, "reference_poly", "1"]);
    assert!(result.status.success());
    assert!(String::from_utf8_lossy(&result.stdout).starts_with("domain\taudio\ncontrol\tgain\t"));
    let wav = dir.0.join("preview.wav");
    let args = [
        "preview",
        "render",
        root,
        "reference_poly",
        "1",
        "69",
        wav.to_str().expect("path"),
        "gain=0.5",
    ];
    let result = run(&args);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stdout).starts_with("result\taudio\t"));
    let bytes = fs::read(&wav).expect("WAV");
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(bytes.len(), 44 + 96000 * 4);
    assert!(!run(&args).status.success());
    assert_eq!(fs::read(wav).expect("preserved"), bytes);
}
