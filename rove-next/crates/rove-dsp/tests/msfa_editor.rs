use rove_dsp::msfa::{
    editor::{self, Address},
    factory, sysex,
};

#[test]
fn factory_presets_are_unique_and_losslessly_serializable() {
    let mut names = std::collections::BTreeSet::new();
    for i in 0..factory::COUNT {
        let patch = factory::patch(i).expect("factory");
        assert!(names.insert(*patch.name().expect("name")));
        let packet = sysex::encode_single(&patch, 0).expect("encode");
        assert_eq!(sysex::decode_single(&packet), Ok(patch));
    }
    assert_eq!(names.len(), 8);
    assert!(factory::patch(factory::COUNT).is_err());
}

#[test]
fn edit_validates_every_address_and_is_transactional() {
    let original = factory::patch(0).expect("factory");
    let mut edited = original;
    for i in 0..6 {
        for field in editor::OPERATOR_FIELDS {
            let address = Address::operator(i, field).expect("address");
            let max = address.maximum().expect("maximum");
            edited = editor::edit(&edited, &[(address, max)]).expect("edit");
            assert_eq!(address.read(&edited), Some(max));
            assert!(editor::edit(&edited, &[(address, max + 1)]).is_err());
        }
    }
    for field in editor::GLOBAL_FIELDS {
        let address = Address::global(field).expect("address");
        let max = address.maximum().expect("maximum");
        edited = editor::edit(&edited, &[(address, max)]).expect("edit");
        assert_eq!(address.read(&edited), Some(max));
        assert!(editor::edit(&edited, &[(address, max + 1)]).is_err());
    }
    assert_ne!(original, edited);
    let renamed = editor::rename(&edited, "TEST").expect("rename");
    assert_eq!(renamed.name(), Some(b"TEST      "));
    assert!(editor::rename(&edited, "TOO LONG NAME").is_err());
    assert!(editor::rename(&edited, "line\nbreak").is_err());
    assert!(Address::operator(6, "output").is_none());
    assert!(Address::global("name").is_none());
    assert_eq!(
        sysex::decode_single(&sysex::encode_single(&renamed, 0).expect("encode")),
        Ok(renamed)
    );
}
