use rove_runtime::{
    builtins,
    cartridge::Cartridge,
    cartridge_ui::{Theme, Widget},
};
const PACKAGE: &str = include_str!("../../../cartridges/amber_envelope.roveapp");

#[test]
fn visual_tokens_roundtrip_without_affecting_engine_defaults() {
    let registry = builtins::registry().expect("registry");
    let package = Cartridge::decode(&registry, PACKAGE).expect("package");
    let ui = package.ui().expect("UI");
    assert_eq!(ui.theme(), Some(Theme::Amber));
    assert_eq!(
        ui.widgets().collect::<Vec<_>>(),
        [
            ("attack", Widget::Knob),
            ("decay", Widget::Knob),
            ("release", Widget::Knob)
        ]
    );
    let restored = Cartridge::decode(&registry, &package.encode()).expect("restore");
    assert_eq!(restored.encode(), package.encode());
    assert_eq!(
        restored.launch().values().collect::<Vec<_>>(),
        package.launch().values().collect::<Vec<_>>()
    );
    assert_eq!(
        ui.execute("snap", &package.launch())
            .expect("action")
            .get("attack"),
        Some(0.0)
    );
}

#[test]
fn invalid_visual_tokens_and_legacy_schema_are_rejected() {
    let registry = builtins::registry().expect("registry");
    for invalid in [
        PACKAGE.replace("theme amber", "theme amber\ntheme ice"),
        PACKAGE.replace("theme amber", "theme image.png"),
        PACKAGE.replace("widget attack knob", "widget attack dial"),
        PACKAGE.replace("widget attack knob", "widget unknown knob"),
        PACKAGE.replace(
            "widget attack knob",
            "widget attack knob\nwidget attack slider",
        ),
        PACKAGE.replace("ROVE-UI 2", "ROVE-UI 1"),
        PACKAGE.replace("ROVE-UI 2", "ROVE-UI 3"),
    ] {
        assert!(Cartridge::decode(&registry, &invalid).is_err());
    }
}
