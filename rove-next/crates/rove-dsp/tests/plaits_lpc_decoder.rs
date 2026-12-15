use rove_dsp::plaits::speech::{
    decoder::{decode_word, Decoded, Error},
    lpc::Frame,
};

#[test]
fn silent_word_and_repeat_frame() {
    let mut frames = [Frame::default(); 2];
    assert_eq!(
        decode_word(&[0xf0], &mut frames),
        Ok(Decoded {
            frames: 1,
            bytes: 1
        })
    );
    assert_eq!(frames[0], Frame::default());
    assert_eq!(
        decode_word(&[0x18, 0x78], &mut frames),
        Ok(Decoded {
            frames: 1,
            bytes: 2
        })
    );
    assert_eq!(frames[0].energy, 2);
    assert_eq!(frames[0].period, 0);
    assert_eq!(frames[0].coefficients, [0; 10]);
}

#[test]
fn truncated_and_capacity_fail_closed() {
    let mut frames = [Frame::default(); 2];
    assert_eq!(decode_word(&[], &mut frames), Err(Error::Truncated));
    assert_eq!(decode_word(&[0], &mut frames), Err(Error::Truncated));
    assert_eq!(decode_word(&[0xf0], &mut []), Err(Error::Capacity));
    assert_eq!(
        decode_word(&[0x0f], &mut []),
        Ok(Decoded {
            frames: 0,
            bytes: 1
        })
    );
}
