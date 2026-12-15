use rove_dsp::plaits::wave_terrain::{terrain, USER_TERRAIN_SIZE};

#[test]
fn custom_terrain_uses_all_four_corners_and_interpolates_interior() {
    let mut grid = [0_i8; USER_TERRAIN_SIZE];
    grid[0] = -128;
    grid[63] = -64;
    grid[63 * 64] = 64;
    grid[USER_TERRAIN_SIZE - 1] = 127;
    assert_eq!(terrain(-1.0, -1.0, 8, Some(&grid)), Some(-1.0));
    assert_eq!(terrain(1.0, -1.0, 8, Some(&grid)), Some(-0.5));
    assert_eq!(terrain(-1.0, 1.0, 8, Some(&grid)), Some(0.5));
    assert_eq!(terrain(1.0, 1.0, 8, Some(&grid)), Some(127.0 / 128.0));
    assert_eq!(terrain(0.0, 0.0, 8, Some(&grid)), Some(0.0));
    assert!(terrain(1.01, 0.0, 8, Some(&grid)).is_none());
    assert!(terrain(0.0, 0.0, 8, None).is_none());
}

#[test]
fn custom_terrain_linear_ramp_interpolates_across_complete_domain() {
    let mut grid = [0_i8; USER_TERRAIN_SIZE];
    for (index, value) in grid.iter_mut().enumerate() {
        *value = ((index % 64) as i8 - 32) * 2;
    }
    for x in [-1.0, -0.75, -0.1, 0.0, 0.4, 1.0] {
        let expected = ((x + 1.0) * 63.0 - 64.0) / 128.0;
        for y in [-1.0, -0.4, 0.0, 0.75, 1.0] {
            let actual = terrain(x, y, 8, Some(&grid)).expect("terrain");
            assert!((actual - expected).abs() < 0.00001);
        }
    }
}
