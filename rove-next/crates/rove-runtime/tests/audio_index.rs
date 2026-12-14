use rove_audio::{analysis::characterize::Tag, reference_render::StereoRender};
use rove_runtime::{
    audio_index::{self, Error, Index},
    media_store::MediaStore,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("rove-index-{}", std::process::id()));
        fs::create_dir(&root).expect("directory");
        Self(root)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn install(root: &Path, store: &MediaStore, id: &str, hz: f64, gain: f64) -> u64 {
    let samples: Vec<_> = (0..12000)
        .map(|i| ((core::f64::consts::TAU * hz * f64::from(i) / 48000.0).sin() * gain) as f32)
        .collect();
    let render = StereoRender::from_channels(48000, samples.clone(), samples).expect("render");
    let mut wav = Vec::new();
    render.write_wav(&mut wav).expect("wave");
    let path = root.join(format!("{id}.wav"));
    fs::write(&path, wav).expect("source");
    store.import(id, &path).expect("import").checksum
}

#[test]
fn index_snapshots_rank_and_verify_current_media() {
    let fixture = Fixture::new();
    let media = fixture.0.join("media");
    let store = MediaStore::open(&media).expect("store");
    let a = install(&fixture.0, &store, "query", 440.0, 0.5);
    let b = install(&fixture.0, &store, "near", 440.0, 0.25);
    let c = install(&fixture.0, &store, "far", 1000.0, 0.5);
    let d = install(&fixture.0, &store, "silent", 440.0, 0.0);
    let mut index = Index::default();
    assert_eq!(
        index
            .update(&store, &[("query", a), ("near", b)])
            .expect("update"),
        2
    );
    let before = index.encode().expect("encode");
    assert!(index
        .update(&store, &[("far", c), ("silent", d ^ 1)])
        .is_err());
    assert_eq!(index.encode().expect("encode"), before);
    let first = fixture.0.join("first.idx");
    audio_index::publish(&index, &first).expect("publish");
    assert!(audio_index::publish(&index, &first).is_err());
    let mut index = audio_index::load(&first).expect("load");
    assert_eq!(
        index
            .update(&store, &[("far", c), ("silent", d)])
            .expect("update"),
        2
    );
    let saved = index.encode().expect("encode");
    let decoded = Index::decode(&saved).expect("decode");
    assert_eq!(decoded.encode().expect("roundtrip"), saved);
    assert_eq!(decoded.tagged(Tag::Silent).count(), 1);
    let ranked = decoded.rank("query", a).expect("rank");
    assert_eq!(ranked.len(), 2);
    assert_eq!(ranked[0].entry.id(), "near");
    assert_eq!(ranked[1].entry.id(), "far");
    assert!(matches!(decoded.rank("query", a ^ 1), Err(Error::Identity)));
    let second = fixture.0.join("second.idx");
    audio_index::publish(&decoded, &second).expect("publish");
    assert_eq!(audio_index::load(&first).expect("original").len(), 2);
    let run = |hash: u64| {
        Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
            .args(["media", "index", "search"])
            .arg(&media)
            .arg(&second)
            .args(["query", &format!("{hash:016x}"), "2"])
            .output()
            .expect("command")
    };
    let reply = run(a);
    assert!(reply.status.success());
    let text = String::from_utf8(reply.stdout).expect("output");
    assert!(text.contains("match\tnear\t"));
    assert!(text.contains("checked\t2\t0"));
    fs::remove_file(media.join("near.wav")).expect("remove external asset");
    let reply = run(a);
    assert!(reply.status.success());
    let text = String::from_utf8(reply.stdout).expect("output");
    assert!(!text.contains("match\tnear\t"));
    assert!(text.contains("checked\t1\t1"));
    assert!(!run(a ^ 1).status.success());
    assert!(index.remove("near"));
    assert_eq!(index.len(), 3);
    assert!(Index::decode(&saved.replace("ROVE-AUDIO-INDEX 1 1", "ROVE-AUDIO-INDEX 2 1")).is_err());
    assert!(Index::decode(saved.trim_end_matches("end\n")).is_err());
    let row = saved.lines().nth(1).expect("row");
    assert!(Index::decode(&saved.replace("end\n", &format!("{row}\nend\n"))).is_err());
    assert!(
        Index::decode("ROVE-AUDIO-INDEX 1 1\nx\t0000000000000000\tsilent,short\t-\nend\n").is_err()
    );
}
