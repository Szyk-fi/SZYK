use rove_runtime::{
    author, builtins,
    cartridge::Cartridge,
    cartridge_art::{Shape, MAX_SHAPES},
};
const PACKAGE: &str = include_str!("../../../cartridges/graphic_poly.roveapp");
const SOURCE: &str = include_str!("../../../app-maker/examples/graphic_poly.rovesrc");

#[test]
fn artwork_is_ordered_canonical_and_preserves_dsp_contract() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(&registry, PACKAGE).expect("package");
    let ui = package.ui().expect("UI");
    assert_eq!(ui.artwork().len(), 6);
    assert_eq!(ui.artwork()[0].encode(), "rect 70 70 860 860 151d24");
    assert_eq!(ui.artwork()[5].encode(), "bar 150 800 700 45 80caff gain");
    let authored = author::compile(&registry, SOURCE).expect("source");
    assert_eq!(authored.encode(), package.encode());
    let restored = Cartridge::decode(&registry, &package.encode()).expect("roundtrip");
    assert_eq!(restored.encode(), package.encode());
    let report = author::test(&registry, &restored).expect("audition");
    assert_eq!(report.action_count, 2);
    assert!(report.peak > 0.01);
}

#[test]
fn artwork_rejects_bad_geometry_resources_bindings_and_versions() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(&registry, PACKAGE).expect("package");
    let descriptor = package.launch().descriptor();
    for invalid in [
        "rect 0 0 0 10 ffffff",
        "rect 990 0 20 10 ffffff",
        "ellipse 0 990 10 20 ffffff",
        "rect -1 0 10 10 ffffff",
        "rect 0 0 65535 1 ffffff",
        "rect 0 0 1.5 10 ffffff",
        "rect 0 0 10 10 #ffffff",
        "rect 0 0 10 10 ffffff gain",
        "line 1 1 1 1 ffffff",
        "line 0 0 1001 10 ffffff",
        "bar 0 0 1000 1000 ffffff missing",
        "bar 0 0 1000 1000 ffffff",
        "image 0 0 10 10 ffffff",
        "shader 0 0 10 10 ffffff",
        "rect 0 0 10 10 ffffff extra",
    ] {
        assert!(Shape::parse(descriptor, invalid).is_none(), "{invalid}");
    }
    assert_eq!(
        Shape::parse(descriptor, "rect 0 0 1000 1000 ABCDEF")
            .expect("boundary")
            .encode(),
        "rect 0 0 1000 1000 abcdef"
    );
    let without_art = PACKAGE
        .lines()
        .filter(|line| !line.starts_with("art "))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(Cartridge::decode(&registry, &without_art).is_err());
    for version in [1, 2, 4] {
        assert!(Cartridge::decode(
            &registry,
            &PACKAGE.replace("ROVE-UI 3", &format!("ROVE-UI {version}"))
        )
        .is_err());
    }
    let full = without_art.replace(
        "ROVE-UI 3\n",
        &format!(
            "ROVE-UI 3\n{}",
            "art rect 0 0 1 1 000000\n".repeat(MAX_SHAPES)
        ),
    );
    assert_eq!(
        Cartridge::decode(&registry, &full)
            .expect("maximum")
            .ui()
            .expect("ui")
            .artwork()
            .len(),
        MAX_SHAPES
    );
    let excess = full.replace("ROVE-UI 3\n", "ROVE-UI 3\nart rect 0 0 1 1 000000\n");
    assert!(Cartridge::decode(&registry, &excess).is_err());
}
