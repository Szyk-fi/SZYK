use rove_dsp::plaits::speech::word::{Controls, Player, Word, MAX_WORD_FRAMES};

fn word(energy: u8, frames: usize) -> Vec<u8> {
    let mut bits = Vec::new();
    let mut write = |value: u8, width: usize| {
        for i in (0..width).rev() {
            bits.push((value >> i) & 1);
        }
    };
    for _ in 0..frames {
        write(energy, 4);
        write(1, 1);
        write(32, 6);
    }
    write(15, 4);
    let mut packet = vec![0; bits.len().div_ceil(8)];
    for (i, bit) in bits.into_iter().enumerate() {
        packet[i / 8] |= bit << (i % 8);
    }
    packet
}

fn phrase(words: &[(&[u8], u8)]) -> Vec<u8> {
    let mut bytes = vec![words.len() as u8];
    for &(word, gap) in words {
        bytes.push(gap);
        bytes.extend_from_slice(&(word.len() as u16).to_le_bytes());
        bytes.extend_from_slice(word);
    }
    bytes
}

#[test]
fn phrase_frames_preserve_word_order_and_explicit_gaps() {
    let a = word(12, 8);
    let b = word(8, 4);
    let data = phrase(&[(&a, 4), (&b, 0)]);
    let prepared = Word::decode_phrase(&data).expect("phrase");
    let frames = prepared.frames();
    assert_eq!(frames.len(), 16);
    assert_eq!(&frames[..8], Word::decode(&a).expect("first").frames());
    assert!(frames[8..12].iter().all(|f| f.energy == 0));
    assert_eq!(&frames[12..], Word::decode(&b).expect("second").frames());
    assert!(Word::decode_phrase(&data[..data.len() - 1]).is_err());
    let mut trailing = data;
    trailing.push(0);
    assert!(Word::decode_phrase(&trailing).is_err());
    assert!(Word::decode_phrase(&phrase(&[(&a, 1)])).is_err());
    assert!(Word::decode_phrase(&phrase(&[(&a, 33), (&b, 0)])).is_err());
    assert!(Word::decode_phrase(&phrase(&[(a.as_slice(), 0); 17])).is_err());
    let large = word(12, MAX_WORD_FRAMES);
    assert!(Word::decode_phrase(&phrase(&[(&large, 0)])).is_ok());
    assert!(Word::decode_phrase(&phrase(&[(&large, 0), (&b, 0)])).is_err());
}

#[test]
fn phrase_playback_is_deterministic_and_finishes_after_second_word() {
    let a = word(12, 8);
    let b = word(10, 8);
    let data = phrase(&[(&a, 8), (&b, 0)]);
    let word = Word::decode_phrase(&data).expect("phrase");
    let mut player = Player::new(8_000, word).expect("player");
    let mut split = player;
    player.trigger();
    split.trigger();
    let controls = Controls::default();
    let mut energy = [0.0_f32; 3];
    for block in 0..64 {
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        let (mut x, mut y) = (l, r);
        player.render(controls, &mut l, &mut r).expect("render");
        for (x, y) in x.chunks_mut(17).zip(y.chunks_mut(17)) {
            split.render(controls, x, y).expect("split");
        }
        assert_eq!((l, r), (x, y));
        for (i, sample) in l.iter().enumerate() {
            assert!(sample.is_finite());
            let frame = block * 128 + i;
            let index = if (200..1000).contains(&frame) {
                Some(0)
            } else if (2000..2800).contains(&frame) {
                Some(1)
            } else if (3400..4400).contains(&frame) {
                Some(2)
            } else {
                None
            };
            if let Some(i) = index {
                energy[i] += sample * sample;
            }
        }
    }
    assert!(energy[0] > 0.0 && energy[2] > 0.0);
    assert_eq!(energy[1], 0.0);
    assert!(!player.is_playing());
    assert!(!split.is_playing());
}
