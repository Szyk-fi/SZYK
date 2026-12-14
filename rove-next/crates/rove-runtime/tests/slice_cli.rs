use rove_audio::{reference_render::StereoRender, sample};
use rove_runtime::media_store::MediaStore;
use std::{fs, path::PathBuf, process::Command};

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn slice_cli_is_identity_checked_and_create_only() {
    let fixture = Fixture(std::env::temp_dir().join(format!("rove-slice-{}", std::process::id())));
    fs::create_dir(&fixture.0).expect("directory");
    let root = fixture.0.join("media");
    let source = fixture.0.join("source.wav");
    let output = fixture.0.join("clip.wav");
    let samples: Vec<_> = (0..48000)
        .map(|i| {
            (core::f64::consts::TAU * 440.0 * f64::from(i) / 48000.0).sin() as f32 * 0.5
        })
        .collect();
    let render = StereoRender::from_channels(48000, samples.clone(), samples).expect("render");
    let mut data = Vec::new();
    render.write_wav(&mut data).expect("wave");
    fs::write(&source, &data).expect("source");
    let store = MediaStore::open(&root).expect("store");
    let asset = store.import("tone", &source).expect("import");
    let hash = format!("{:016x}", asset.checksum);
    let plan = Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
        .args(["media", "slice-plan"])
        .arg(&root)
        .args(["tone", &hash, "100"])
        .output()
        .expect("plan");
    assert!(plan.status.success());
    assert!(String::from_utf8_lossy(&plan.stdout).starts_with("slice-plan1\ttone\t"));
    let run = |hash: &str, start: &str, end: &str| {
        Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
            .args(["media", "slice-export"])
            .arg(&root)
            .args(["tone", hash, start, end])
            .arg(&output)
            .output()
            .expect("export")
    };
    assert!(!run("0000000000000000", "100", "500").status.success());
    assert!(!run(&hash, "500", "100").status.success());
    assert!(!output.exists());
    assert!(run(&hash, "100", "500").status.success());
    let saved = fs::read(&output).expect("clip");
    let clip = sample::decode(&saved).expect("decode");
    assert_eq!(clip.rate(), 48000);
    assert_eq!(clip.frames().len(), 400);
    assert!(!run(&hash, "0", "100").status.success());
    assert_eq!(fs::read(&output).expect("unchanged"), saved);
    assert_eq!(fs::read(source).expect("original"), data);
}
