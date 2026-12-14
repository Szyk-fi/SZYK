use rove_runtime::{
    builtins,
    cartridge::Cartridge,
    cartridge_store::Store,
    rack::Rack,
    stream::{Pull, PACKET_BYTES},
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static TEMP: AtomicU64 = AtomicU64::new(0);
struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn store(registry: &rove_runtime::registry::Registry) -> (Dir, Store) {
    let dir = Dir(std::env::temp_dir().join(format!(
        "rove-rack-{}-{}",
        std::process::id(),
        TEMP.fetch_add(1, Ordering::Relaxed)
    )));
    fs::create_dir(&dir.0).expect("directory");
    let store = Store::open(&dir.0).expect("store");
    for text in [
        include_str!("../../../cartridges/reference_poly.roveapp"),
        include_str!("../../../cartridges/adsr.roveapp"),
        include_str!("../../../cartridges/stereo_delay.roveapp"),
        include_str!("../../../cartridges/stereo_reverb.roveapp"),
    ] {
        store
            .install(
                registry,
                &Cartridge::decode(registry, text).expect("package"),
            )
            .expect("install");
    }
    (dir, store)
}

fn peak(packet: &[u8; PACKET_BYTES], lane: usize) -> f32 {
    packet[4..]
        .as_chunks::<12>()
        .0
        .iter()
        .map(|frame| {
            let start = lane * 4;
            f32::from_le_bytes(frame[start..start + 4].try_into().expect("float")).abs()
        })
        .fold(0.0, f32::max)
}

#[test]
fn rack_runs_four_installed_cartridges_and_retains_independent_controls() {
    let registry = builtins::registry().expect("registry");
    let (_dir, store) = store(&registry);
    let mut rack = Rack::new(&registry, &store).expect("rack");
    assert_eq!(rack.project().instances().count(), 4);
    assert_eq!(rack.project().connections().count(), 2);
    assert_eq!(rack.project().modulation_patches().len(), 1);
    let mut pcm = [0; PACKET_BYTES];
    rack.command("block 69:127 1.attack=0 2.mix=0 3.mix=0")
        .expect("command");
    rack.render(&mut pcm).expect("render");
    assert!(peak(&pcm, 0) > 0.01);
    assert!(peak(&pcm, 2) > 0.5);
    rack.command("block 69:127 2.mix=1").expect("change delay");
    rack.render(&mut pcm).expect("render");
    assert_eq!(
        rack.project().state(2).expect("delay").get("mix"),
        Some(1.0)
    );
    assert_eq!(
        rack.project().state(3).expect("reverb").get("mix"),
        Some(0.0)
    );
    // With wet-only delay and a held note, eventually the real delay output arrives.
    let mut audible = false;
    for _ in 0..20 {
        rack.command("block 69:127").expect("held");
        rack.render(&mut pcm).expect("render");
        audible |= peak(&pcm, 0) > 0.01;
    }
    assert!(audible);
    rack.command("block - 3.mix=1").expect("release and reverb");
    rack.render(&mut pcm).expect("render");
    assert_eq!(
        rack.project().state(3).expect("reverb").get("mix"),
        Some(1.0)
    );
    assert_eq!(
        rack.project().state(1).expect("adsr").get("attack"),
        Some(0.0)
    );
}

#[test]
fn rack_rejects_invalid_snapshot_without_committing_prior_fields() {
    let registry = builtins::registry().expect("registry");
    let (_dir, store) = store(&registry);
    let mut rack = Rack::new(&registry, &store).expect("rack");
    for command in [
        "block 69 2.mix=0.1 3.decay_seconds=0.4",
        "block 69 2.mix=0.1 9.mix=0.2",
        "block 69 2.mix=0.1 2.mix=0.2",
        "block 69 2.mix=1.2",
        "block 69 2.mix=NaN",
    ] {
        assert!(rack.command(command).is_err());
        assert_eq!(
            rack.project().state(2).expect("delay").get("mix"),
            Some(0.5)
        );
    }
    let mut pcm = [0; PACKET_BYTES];
    rack.command("block -").expect("valid");
    rack.render(&mut pcm).expect("render");
    assert_eq!(peak(&pcm, 0), 0.0);
    assert_eq!(peak(&pcm, 2), 0.0);
}
