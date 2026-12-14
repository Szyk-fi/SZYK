//! Trusted operator media catalog and independent bank validation.
use rove_runtime::{
    media_store::{Asset, MediaStore},
    sample_bank::{Bank, MAX_MANIFEST_BYTES},
};
use rove_sdk::TARGET;
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

pub const USAGE: &str =
    "media <import STORE ID INPUT.wav | list STORE | bank-check STORE BANK.rovebank>";

fn report(asset: Asset) {
    println!(
        "asset\t{}\t{:016x}\t{}\t{}\t{}",
        asset.id, asset.checksum, asset.bytes, asset.rate, asset.frames
    );
}

fn error(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}

pub fn run(args: &[String]) -> Result<(), String> {
    match args {
        [cmd, root, id, input] if cmd == "import" => {
            let store = MediaStore::open(Path::new(root)).map_err(error)?;
            report(store.import(id, Path::new(input)).map_err(error)?);
        }
        [cmd, root] if cmd == "list" => {
            let store = MediaStore::open(Path::new(root)).map_err(error)?;
            for asset in store.list().map_err(error)? {
                report(asset);
            }
        }
        [cmd, root, path] if cmd == "bank-check" => {
            if !fs::symlink_metadata(path)
                .map_err(error)?
                .file_type()
                .is_file()
            {
                return Err("not a regular bank manifest".into());
            }
            let mut text = String::new();
            File::open(path)
                .map_err(error)?
                .take(MAX_MANIFEST_BYTES as u64 + 1)
                .read_to_string(&mut text)
                .map_err(error)?;
            let bank = Bank::decode(&text).map_err(error)?;
            let store = MediaStore::open(Path::new(root)).map_err(error)?;
            let _player = bank.prepare(&store, TARGET).map_err(error)?;
            println!("bank-ready");
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
