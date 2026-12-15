use rove_audio::fm_instrument::{editor::Address, factory, sysex};
use rove_runtime::fm_bank_editor::Editor;

#[test]
fn bulk_edit_is_transactional_and_preserves_every_other_patch() {
    let patch = factory::patch(0).expect("factory");
    let bank = sysex::encode_bank(&[patch; 32], 5).expect("bank");
    let mut editor = Editor::from_sysex(&bank).expect("editor");
    assert_eq!(editor.sysex(), Some(bank));
    assert_eq!(editor.voices().count(), 32);
    let algorithm = Address::global("algorithm").expect("algorithm");
    let coarse = Address::operator(0, "coarse").expect("coarse");
    editor
        .edit(3, &[(algorithm, 31), (coarse, 4)])
        .expect("edit");
    editor.rename(3, "ROVE TEST").expect("name");
    assert_eq!(editor.read(3, algorithm), Some(31));
    assert_eq!(editor.read(3, coarse), Some(4));
    assert_eq!(editor.voices().nth(3).expect("voice").name, "ROVE TEST");
    let before = editor.asset().expect("asset");
    assert!(editor.edit(3, &[(algorithm, 5), (coarse, 32)]).is_none());
    assert!(editor.rename(3, "name too long").is_none());
    assert!(editor.copy(32, 0).is_none());
    assert_eq!(editor.asset(), Some(before.clone()));
    let restored = Editor::from_asset(&before).expect("restore");
    let bytes = restored.sysex().expect("export");
    assert_eq!(bytes[2], 5);
    let library = sysex::Library::parse(&bytes).expect("validated bank");
    for i in 0..32 {
        if i != 3 {
            assert_eq!(library.voice(i), Some(patch));
        }
    }
    editor.copy(3, 5).expect("copy");
    assert_eq!(editor.read(5, algorithm), Some(31));
    assert_eq!(editor.voices().nth(5).expect("copied").name, "ROVE TEST");
    let single = sysex::encode_single(&patch, 0).expect("single");
    editor.replace_single(5, &single).expect("replace");
    assert_eq!(editor.read(5, algorithm), algorithm.read(&patch));
    assert!(editor.replace_single(0, &bank).is_none());
    assert!(Editor::from_sysex(&single).is_none());
}
