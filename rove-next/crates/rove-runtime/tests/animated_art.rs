use rove_runtime::{author, builtins, cartridge::Cartridge, cartridge_art::Shape};

const PACKAGE: &str = include_str!("../../../cartridges/pulse_poly.roveapp");
const SOURCE: &str = include_str!("../../../app-maker/examples/pulse_poly.rovesrc");

#[test]
fn animated_art_roundtrip_and_bounded_period() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(&registry, PACKAGE).expect("package");
    let ui = package.ui().expect("ui");
    assert_eq!(ui.artwork().iter().filter(|s| s.animated()).count(), 2);
    assert_eq!(ui.artwork().iter().filter(|s| s.reactive()).count(), 1);
    assert_eq!(
        author::compile(&registry, SOURCE).expect("source").encode(),
        package.encode()
    );
    let descriptor = package.launch().descriptor();
    for period in ["1000", "10000"] {
        let line = format!("pulse 0 0 1000 1000 ffffff {period}");
        assert!(Shape::parse(descriptor, &line).expect("pulse").animated());
    }
    for period in ["999", "10001", "-1000", "nan", "0", "1.5", "+1000"] {
        let line = format!("pulse 0 0 1000 1000 ffffff {period}");
        assert!(Shape::parse(descriptor, &line).is_none());
    }
    assert!(Cartridge::decode(&registry, &PACKAGE.replace("ROVE-UI 5", "ROVE-UI 4")).is_err());
    let static_only = PACKAGE
        .lines()
        .filter(|line| !line.starts_with("art pulse "))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(Cartridge::decode(&registry, &static_only).is_err());
    assert!(author::test(&registry, &package).expect("render").peak > 0.01);
}
