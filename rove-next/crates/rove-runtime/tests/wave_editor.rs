use rove_runtime::wave_editor::{Channel, Editor, POINTS};

fn wav(frames: &[[i16; 2]]) -> Vec<u8> {
    let len = (frames.len() * 4) as u32;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend_from_slice(&(36 + len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&48_000_u32.to_le_bytes());
    bytes.extend_from_slice(&192_000_u32.to_le_bytes());
    bytes.extend_from_slice(&4_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&len.to_le_bytes());
    for frame in frames {
        for sample in frame {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
    }
    bytes
}

#[test]
fn wav_cycles_are_explicit_and_channel_selection_is_preserved() {
    let bytes = wav(&[[16384, -16384], [0, 0], [-16384, 16384], [0, 0]]);
    let left = Editor::from_wav(&bytes, 4, Channel::Left).expect("left");
    let right = Editor::from_wav(&bytes, 4, Channel::Right).expect("right");
    let mix = Editor::from_wav(&bytes, 4, Channel::Mix).expect("mix");
    let cycle = left.cycle(0).expect("cycle");
    assert_eq!(cycle[0], 0.5);
    assert_eq!(cycle[64], -0.5);
    assert_eq!(cycle[112], 0.25);
    assert_eq!(left.cycle(63), Some(cycle));
    assert_eq!(right.cycle(0), Some(cycle.map(|v| -v)));
    assert_eq!(mix.cycle(0), Some([0.0; POINTS]));
    assert!(Editor::from_wav(&bytes, 3, Channel::Left).is_none());
    assert!(Editor::from_wav(&bytes[..bytes.len() - 1], 4, Channel::Left).is_none());
}

#[test]
fn edited_points_morph_normalize_and_roundtrip_without_touching_other_cycles() {
    let mut editor = Editor::default();
    editor.draw(0, 0, 127, -0.5, 0.5).expect("draw");
    editor.set_cycle(2, &[0.5; 2]).expect("cycle");
    editor.interpolate(0, 2).expect("morph");
    assert_eq!(editor.cycle(1).expect("middle")[0], 0.0);
    assert_eq!(editor.cycle(1).expect("middle")[127], 0.5);
    assert_eq!(editor.cycle(3), Some([0.0; POINTS]));
    editor.normalize(0).expect("normalize");
    let normalized = editor.cycle(0).expect("normalized");
    assert_eq!(normalized[0], -1.0);
    assert_eq!(normalized[127], 127.0 / 128.0);
    let before = editor.asset().expect("asset");
    assert!(editor.draw(0, 0, 128, 0.0, 1.0).is_none());
    assert!(editor.set_cycle(0, &[0.0, f32::NAN]).is_none());
    assert!(editor.interpolate(9, 8).is_none());
    assert_eq!(editor.asset(), Some(before.clone()));
    let restored = Editor::from_asset(&before).expect("restore");
    assert_eq!(restored.asset(), Some(before));
    assert_eq!(restored.cycle(0), Some(normalized));
}

#[test]
fn sixty_four_cycle_wav_preserves_order() {
    let frames: Vec<_> = (0..64)
        .flat_map(|i| {
            let v = i * 256;
            [[v, v], [-v, -v]]
        })
        .collect();
    let editor = Editor::from_wav(&wav(&frames), 2, Channel::Left).expect("bank");
    for i in 0..64 {
        assert_eq!(editor.cycle(i).expect("cycle")[0], i as f32 / 128.0);
    }
}
