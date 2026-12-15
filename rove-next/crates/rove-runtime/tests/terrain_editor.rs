use rove_runtime::terrain_editor::{Editor, SIZE};

#[test]
fn grayscale_import_maps_corners_and_preserves_binary_whitespace() {
    let image = [0, 10, 128, 255];
    let mut pgm = b"P5\n# test\n2 2\n255\n".to_vec();
    pgm.extend_from_slice(&image);
    let editor = Editor::from_pgm(&pgm).expect("image");
    assert_eq!(editor.height(0, 0), Some(-1.0));
    assert_eq!(editor.height(63, 0), Some(-118.0 / 128.0));
    assert_eq!(editor.height(0, 63), Some(0.0));
    assert_eq!(editor.height(63, 63), Some(127.0 / 128.0));
    assert_eq!(
        editor.asset(),
        Editor::from_pgm(&editor.to_pgm()).expect("export").asset()
    );
    assert!(Editor::from_pgm(&pgm[..pgm.len() - 1]).is_none());
    assert!(Editor::from_pgm(b"P5\n3000 2\n255\n").is_none());
    assert!(Editor::from_pgm(b"P5\n1 1\n65535\n00").is_none());
    let single = Editor::from_pgm(b"P5\n1 1\n255\n\n").expect("whitespace pixel");
    assert_eq!(single.height(32, 32), Some(-118.0 / 128.0));
}

#[test]
fn brush_and_smoothing_are_bounded_and_roundtrip() {
    let mut editor = Editor::default();
    editor.brush(32, 32, 8, 1.0).expect("brush");
    assert_eq!(editor.height(32, 32), Some(127.0 / 128.0));
    assert_eq!(editor.height(40, 32), Some(0.0));
    assert_eq!(editor.height(0, 0), Some(0.0));
    editor.smooth();
    assert!(editor.height(32, 32).expect("height") < 127.0 / 128.0);
    assert!(editor.height(40, 32).expect("spread") > 0.0);
    let before = editor.asset().expect("asset");
    assert!(editor.brush(SIZE, 0, 1, 0.5).is_none());
    assert!(editor.brush(0, 0, 0, 0.5).is_none());
    assert!(editor.set_height(0, 0, f32::NAN).is_none());
    assert_eq!(editor.asset(), Some(before.clone()));
    let restored = Editor::from_asset(&before).expect("restore");
    assert_eq!(restored.asset(), Some(before));
}
