use rove_dsp::msfa::{unpack, Bank, Error, BANK_BYTES, PACKED_BYTES};

fn packed() -> [u8; PACKED_BYTES] {
    let mut v = [0; PACKED_BYTES];
    let op = [
        99, 80, 60, 40, 99, 60, 40, 0, 48, 30, 20, 9, 59, 22, 97, 13, 51,
    ];
    for dst in v[..102].as_chunks_mut::<17>().0 {
        dst.copy_from_slice(&op);
    }
    v[102..118].copy_from_slice(&[
        99, 80, 60, 40, 50, 50, 50, 50, 31, 15, 25, 30, 35, 40, 123, 24,
    ]);
    v[118..].copy_from_slice(b"ROVE FM 01");
    v
}

fn checksum(packet: &mut [u8; BANK_BYTES]) {
    let sum: u32 = packet[6..BANK_BYTES - 2]
        .iter()
        .map(|&v| u32::from(v))
        .sum();
    packet[BANK_BYTES - 2] = ((128 - (sum & 127)) & 127) as u8;
}

fn bank() -> [u8; BANK_BYTES] {
    let mut packet = [0; BANK_BYTES];
    packet[..6].copy_from_slice(&[0xf0, 0x43, 3, 0x09, 0x20, 0]);
    for dst in packet[6..BANK_BYTES - 2].as_chunks_mut::<PACKED_BYTES>().0 {
        dst.copy_from_slice(&packed());
    }
    packet[BANK_BYTES - 1] = 0xf7;
    checksum(&mut packet);
    packet
}

#[test]
fn operator_bits_and_global_fields_match_msfa_reference_layout() {
    // LFO waveform 5, sync 1, pitch modulation sensitivity 7.
    let mut input = packed();
    input[116] = 0x7b;
    let patch = unpack(&input).expect("voice");
    let expected = [
        99, 80, 60, 40, 99, 60, 40, 0, 48, 30, 20, 1, 2, 3, 2, 5, 97, 1, 6, 51, 7,
    ];
    for i in 0..6 {
        assert_eq!(patch.operator(i), Some(&expected));
    }
    assert!(patch.operator(6).is_none());
    assert_eq!(
        &patch.bytes()[126..145],
        &[99, 80, 60, 40, 50, 50, 50, 50, 31, 7, 1, 25, 30, 35, 40, 1, 5, 7, 24]
    );
    assert_eq!(patch.name(), Some(b"ROVE FM 01"));
    assert_eq!(patch.bytes()[155], 0x3f);
}

#[test]
fn complete_banks_validate_checksum_and_every_voice() {
    let packet = bank();
    let b = Bank::parse(&packet).expect("bank");
    assert_eq!(b.channel(), 3);
    for i in 0..32 {
        assert_eq!(b.voice(i), Some(unpack(&packed()).expect("voice")));
    }
    assert!(b.voice(32).is_none());
    assert!(matches!(Bank::parse(&packet[..100]), Err(Error::Length)));
    let mut corrupt = packet;
    corrupt[100] ^= 1;
    assert!(matches!(Bank::parse(&corrupt), Err(Error::Checksum)));
    let mut invalid = packet;
    invalid[6 + 31 * PACKED_BYTES + 110] = 32;
    checksum(&mut invalid);
    assert!(matches!(Bank::parse(&invalid), Err(Error::Parameter)));
    let mut invalid = packet;
    invalid[2] = 16;
    assert!(matches!(Bank::parse(&invalid), Err(Error::Framing)));
}

#[test]
fn invalid_reserved_fields_and_high_bits_are_rejected() {
    for (index, value) in [
        (0, 100),
        (11, 16),
        (12, 120),
        (13, 32),
        (15, 64),
        (116, 127),
    ] {
        let mut v = packed();
        v[index] = value;
        assert_eq!(unpack(&v), Err(Error::Parameter));
    }
    let mut v = packed();
    v[127] = 128;
    assert_eq!(unpack(&v), Err(Error::Data));
}

#[test]
fn single_and_bulk_roundtrip_without_losing_parameters() {
    use rove_dsp::msfa::sysex::{decode_single, encode_bank, encode_single, pack, Library};

    let original = packed();
    let patch = unpack(&original).expect("voice");
    assert_eq!(pack(&patch), Ok(original));
    let single = encode_single(&patch, 15).expect("single");
    assert_eq!(decode_single(&single), Ok(patch));
    let mut corrupt = single;
    corrupt[161] ^= 1;
    assert_eq!(decode_single(&corrupt), Err(Error::Checksum));
    let mut invalid = single;
    invalid[6 + 13] = 8;
    let sum: u32 = invalid[6..161].iter().map(|&v| u32::from(v)).sum();
    invalid[161] = ((128 - (sum & 127)) & 127) as u8;
    assert_eq!(decode_single(&invalid), Err(Error::Parameter));
    let bank = encode_bank(&[patch; 32], 3).expect("bank");
    let library = Library::parse(&bank).expect("library");
    assert_eq!(library.count(), 32);
    assert_eq!(library.voice(31), Some(patch));
    assert!(library.voice(32).is_none());
    assert_eq!(
        Library::parse(&single).expect("single").voice(0),
        Some(patch)
    );
    assert!(encode_single(&patch, 16).is_err());
}
