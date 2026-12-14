use rove_audio::fm_instrument::sysex;
use rove_audio::fm_instrument::BANK_BYTES;
use std::{fs, process::Command};

#[test]
fn offline_cli_lists_extracts_and_auditions_without_live_registration() {
    let dir = std::env::temp_dir().join(format!("rove-fm-cli-{}", std::process::id()));
    fs::create_dir(&dir).expect("directory");
    let mut bank = [0_u8; BANK_BYTES];
    bank[..6].copy_from_slice(&[0xf0, 0x43, 0, 9, 0x20, 0]);
    for voice in bank[6..BANK_BYTES - 2].as_chunks_mut::<128>().0 {
        for op in voice[..102].as_chunks_mut::<17>().0 {
            *op = [99, 99, 99, 99, 99, 90, 80, 0, 48, 0, 0, 0, 56, 0, 80, 2, 0];
        }
        voice[102..118]
            .copy_from_slice(&[99, 99, 99, 99, 50, 50, 50, 50, 31, 0, 0, 0, 0, 0, 0, 24]);
        voice[118..].copy_from_slice(b"ROVE FM 01");
    }
    let sum: u32 = bank[6..BANK_BYTES - 2].iter().map(|&b| u32::from(b)).sum();
    bank[BANK_BYTES - 2] = ((128 - (sum & 127)) & 127) as u8;
    bank[BANK_BYTES - 1] = 0xf7;
    let source = dir.join("bank.syx");
    let single = dir.join("voice.syx");
    let wav = dir.join("voice.wav");
    fs::write(&source, bank).expect("bank");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rove-runtime"))
            .arg("fm")
            .args(args)
            .output()
            .expect("cli")
    };
    let input = source.to_str().expect("path");
    let output = single.to_str().expect("path");
    let result = run(&["list", input]);
    assert!(result.status.success());
    assert_eq!(String::from_utf8_lossy(&result.stdout).lines().count(), 32);
    assert!(run(&["extract", input, "31", output]).status.success());
    assert!(!run(&["extract", input, "31", output]).status.success());
    let bytes = fs::read(&single).expect("single");
    assert!(sysex::decode_single(&bytes).is_ok());
    assert!(
        run(&["audition", output, "0", "69", wav.to_str().expect("path")])
            .status
            .success()
    );
    let bytes = fs::read(&wav).expect("wave");
    assert_eq!(&bytes[..4], b"RIFF");
    assert!(bytes[44..].iter().any(|&b| b != 0));
    fs::remove_dir_all(dir).expect("cleanup");
}
