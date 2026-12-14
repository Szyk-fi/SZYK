use rove_runtime::{author, builtins, cartridge::Cartridge, cartridge_art::Shape};

const PACKAGE: &str = include_str!("../../../cartridges/reactive_poly.roveapp");
const SOURCE: &str = include_str!("../../../app-maker/examples/reactive_poly.rovesrc");

#[test]
fn reactive_art_roundtrips_and_uses_existing_audio_engine() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(&registry, PACKAGE).expect("package");
    let art = package.ui().expect("ui").artwork();
    assert_eq!(art.len(), 8);
    assert_eq!(art.iter().filter(|shape| shape.reactive()).count(), 3);
    assert_eq!(
        author::compile(&registry, SOURCE).expect("source").encode(),
        package.encode()
    );
    assert_eq!(
        Cartridge::decode(&registry, &package.encode())
            .expect("restore")
            .encode(),
        package.encode()
    );
    assert!(author::test(&registry, &package).expect("render").peak > 0.01);
}

#[test]
fn reactive_art_rejects_unbounded_or_unauthorized_telemetry() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(&registry, PACKAGE).expect("package");
    let descriptor = package.launch().descriptor();
    for key in ["fft:0", "fft:512", "peak", "rms"] {
        assert!(
            Shape::parse(descriptor, &format!("meter 0 0 1000 1000 ffffff {key}"))
                .expect("valid")
                .reactive()
        );
    }
    for key in [
        "fft:513",
        "fft:-1",
        "fft:NaN",
        "fft:+1",
        "fft:",
        "fft:99999999999999999",
        "other.gain",
        "microphone",
        "time",
    ] {
        assert!(Shape::parse(descriptor, &format!("meter 0 0 1000 1000 ffffff {key}")).is_none());
    }
    for version in [1, 2, 3, 5] {
        assert!(Cartridge::decode(
            &registry,
            &PACKAGE.replace("ROVE-UI 4", &format!("ROVE-UI {version}"))
        )
        .is_err());
    }
    let static_only = PACKAGE
        .lines()
        .filter(|line| !line.starts_with("art meter "))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(Cartridge::decode(&registry, &static_only).is_err());
}
