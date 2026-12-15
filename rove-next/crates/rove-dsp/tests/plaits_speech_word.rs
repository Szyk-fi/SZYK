use rove_dsp::plaits::speech::word::{Controls, Player, Word};

fn encoded_word() -> Vec<u8> {
    let mut bits = Vec::new();
    let mut write = |value: u8, width: usize| {
        for i in (0..width).rev() {
            bits.push((value >> i) & 1);
        }
    };
    for _ in 0..8 {
        write(12, 4); // energy
        write(1, 1); // repeat initial zero coefficients
        write(32, 6); // voiced pitch
    }
    write(15, 4); // stop
    let mut packet = vec![0; bits.len().div_ceil(8)];
    for (i, bit) in bits.into_iter().enumerate() {
        packet[i / 8] |= bit << (i % 8);
    }
    packet
}

#[test]
fn words_are_bounded_and_invalid_input_is_rejected() {
    let data = encoded_word();
    assert_eq!(Word::decode(&data).expect("word").frames().len(), 8);
    assert!(Word::decode(&[]).is_err());
    assert!(Word::decode(&[15]).is_err());
    assert!(Word::decode(&data[..data.len() - 1]).is_err());
    let mut trailing = data;
    trailing.push(0);
    assert!(Word::decode(&trailing).is_err());
}

#[test]
fn playback_is_partition_independent_and_restarts_deterministically() {
    let word = Word::decode(&encoded_word()).expect("word");
    for rate in [8_000, 48_000, 192_000] {
        let mut a = Player::new(rate, word).expect("player");
        let mut b = a;
        a.trigger();
        b.trigger();
        let controls = Controls {
            pitch: 7.0,
            formant: -5.0,
            speed: 1.5,
            prosody: 0.75,
        };
        let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
        let (mut x, mut y) = (l, r);
        let mut energy = 0.0;
        for _ in 0..rate.div_ceil(128) {
            a.render(controls, &mut l, &mut r).expect("render");
            for (x, y) in x.chunks_mut(17).zip(y.chunks_mut(17)) {
                b.render(controls, x, y).expect("partition");
            }
            assert_eq!((l, r), (x, y));
            assert!(l.iter().chain(&r).all(|s| s.is_finite()));
            energy += l.iter().map(|s| s * s).sum::<f32>();
        }
        assert!(energy > 0.0 && energy.is_finite());
        assert!(!a.is_playing());
        assert_eq!(l, [0.0; 128]);
        a.trigger();
        let mut fresh = Player::new(rate, word).expect("fresh");
        fresh.trigger();
        a.render(controls, &mut l, &mut r).expect("restart");
        fresh.render(controls, &mut x, &mut y).expect("first");
        assert_eq!((l, r), (x, y));
    }
}
