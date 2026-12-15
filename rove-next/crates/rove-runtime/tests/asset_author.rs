use rove_runtime::{asset_author, author, builtins, terrain_editor, wave_editor};

#[test]
fn editor_assets_create_and_replace_validated_sources_without_losing_ui() {
    let registry = builtins::registry().expect("registry");
    let mut wave = wave_editor::Editor::default();
    wave.set_cycle(0, &[-0.5, 0.5]).expect("first");
    wave.set_cycle(63, &[0.5, -0.5]).expect("last");
    wave.interpolate(0, 63).expect("morph");
    let asset = wave.asset().expect("asset");
    let source = asset_author::source(
        &registry,
        "wave_edit",
        1,
        "Wave Edit",
        "plaits_wavetable",
        &asset,
    )
    .expect("source");
    let package = author::compile(&registry, &source).expect("package");
    assert_eq!(package.release(), 1);
    assert_eq!(package.launch().bank_source(), Some(asset.as_str()));
    assert_eq!(package.launch().get("harmonics"), Some(0.5));
    assert!(package.ui().is_some());
    author::test(&registry, &package).expect("isolated audition");
    wave.normalize(0).expect("normalize");
    let next = wave.asset().expect("updated");
    assert!(asset_author::replace(&registry, &source, 1, &next).is_err());
    let updated = asset_author::replace(&registry, &source, 2, &next).expect("replace");
    let replacement = author::compile(&registry, &updated).expect("package");
    assert_eq!(replacement.release(), 2);
    assert_eq!(replacement.id(), package.id());
    assert_eq!(replacement.launch().bank_source(), Some(next.as_str()));
    assert_eq!(
        replacement.ui().expect("ui").encode(),
        package.ui().expect("ui").encode()
    );
    assert_eq!(
        replacement.launch().values().collect::<Vec<_>>(),
        package.launch().values().collect::<Vec<_>>()
    );
    assert_eq!(package.launch().bank_source(), Some(asset.as_str()));
    let terrain = terrain_editor::Editor::default().asset().expect("terrain");
    assert!(asset_author::replace(&registry, &source, 3, &terrain).is_err());
    assert!(
        asset_author::source(&registry, "../bad", 1, "Bad", "plaits_wavetable", &asset).is_err()
    );
}

#[test]
fn source_attachment_preserves_ui_only_original_and_rejects_wrong_assets() {
    let registry = builtins::registry().expect("registry");
    let original = "ROVE-AUTHOR 1\nid terrain_edit\nrelease 1\ntitle Terrain\nicon synth\nengine plaits_terrain\nui\nROVE-UI 1\npage main Main\ncontrol gain\ncontrol harmonics\ncontrol timbre\ncontrol morph\nend\nend-ui\n";
    let mut terrain = terrain_editor::Editor::default();
    terrain.brush(32, 32, 10, 0.8).expect("brush");
    let asset = terrain.asset().expect("asset");
    let next = asset_author::replace(&registry, original, 2, &asset).expect("attach");
    let package = author::compile(&registry, &next).expect("compile");
    assert_eq!(package.launch().bank_source(), Some(asset.as_str()));
    assert_eq!(package.release(), 2);
    assert_eq!(package.ui().expect("ui").pages().len(), 1);
}
