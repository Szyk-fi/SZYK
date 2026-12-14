use rove_runtime::{author, builtins, cartridge::Cartridge, cartridge_art::Shape};

const PACKAGE: &str = include_str!("../../../cartridges/pixel_poly.roveapp");
const SOURCE: &str = include_str!("../../../app-maker/examples/pixel_poly.rovesrc");

#[test]
fn embedded_bitmap_has_bounded_payload_and_roundtrips() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(&registry, PACKAGE).expect("package");
    let ui = package.ui().expect("ui");
    assert_eq!(ui.artwork().len(), 1);
    assert!(ui.artwork()[0].bitmap());
    assert_eq!(
        author::compile(&registry, SOURCE).expect("source").encode(),
        package.encode()
    );
    let descriptor = package.launch().descriptor();
    let line = format!("bitmap 0 0 1000 1000 {}", "ABCDEF".repeat(256));
    assert!(Shape::parse(descriptor, &line).expect("image").bitmap());
    assert!(Shape::parse(descriptor, &format!("{line} extra")).is_none());
    assert!(Shape::parse(descriptor, &line.replace("ABCDEF", "ABCDEZ")).is_none());
    assert!(Shape::parse(descriptor, &line.replace("ABCDEF", "ABCDE")).is_none());
    assert!(Shape::parse(descriptor, &line.replace("1000 1000", "1001 1000")).is_none());
    assert!(Cartridge::decode(&registry, &PACKAGE.replace("ROVE-UI 6", "ROVE-UI 5")).is_err());
    let excess = PACKAGE.replace(
        "page main Main",
        &format!("art {line}\nart {line}\npage main Main"),
    );
    assert!(Cartridge::decode(&registry, &excess).is_err());
}
