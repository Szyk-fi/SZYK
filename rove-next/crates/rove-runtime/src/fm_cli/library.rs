//! Offline commands. Edits produce new files, never replace imported banks.
use super::{audition, error, export_cartridge, output, patch};
use rove_audio::fm_instrument::{editor, factory, sysex, FmPatch};
use rove_runtime::fm_store::{name, Store};
use std::{io::Write, path::Path};

const USAGE: &str = "fm library <import STORE ID FILE | list STORE | search STORE QUERY | audition STORE ID CHECKSUM INDEX NOTE OUTPUT.wav | cartridge STORE ID CHECKSUM INDEX APP_ID OUTPUT.roveapp>; fm factory <list | export INDEX OUTPUT.syx | cartridge INDEX APP_ID OUTPUT.roveapp>; fm edit INPUT.syx INDEX OUTPUT.syx <name VALUE | global FIELD VALUE | operator INDEX FIELD VALUE>";

fn export(voice: &FmPatch, path: &str) -> Result<(), String> {
    let bytes = sysex::encode_single(voice, 0).map_err(error)?;
    let mut file = output(path, "syx")?;
    file.write_all(&bytes)
        .and_then(|()| file.flush())
        .map_err(error)
}

pub(super) fn run(command: &str, args: &[String]) -> Result<(), String> {
    match (command, args) {
        ("library", [cmd, root, id, file]) if cmd == "import" => {
            let store = Store::open(Path::new(root)).map_err(error)?;
            let entry = store.import(id, Path::new(file)).map_err(error)?;
            println!(
                "bank\t{}\t{:016x}\t{}",
                entry.id, entry.checksum, entry.voices
            );
        }
        ("library", [cmd, root]) if cmd == "list" => {
            let store = Store::open(Path::new(root)).map_err(error)?;
            for entry in store.list().map_err(error)? {
                println!(
                    "bank\t{}\t{:016x}\t{}",
                    entry.id, entry.checksum, entry.voices
                );
            }
        }
        ("library", [cmd, root, query]) if cmd == "search" => {
            let store = Store::open(Path::new(root)).map_err(error)?;
            for voice in store.search(query).map_err(error)? {
                println!(
                    "patch\t{}\t{:016x}\t{}\t{}\t{}",
                    voice.id,
                    voice.checksum,
                    voice.index,
                    voice.algorithm + 1,
                    voice.name
                );
            }
        }
        ("library", [cmd, root, id, hash, index, note, path]) if cmd == "audition" => {
            let store = Store::open(Path::new(root)).map_err(error)?;
            let hash = u64::from_str_radix(hash, 16).map_err(error)?;
            let voice = store
                .resolve(id, hash, index.parse().map_err(error)?)
                .map_err(error)?;
            audition(voice, note.parse().map_err(error)?, path)?;
        }
        ("library", [cmd, root, id, hash, index, app_id, path]) if cmd == "cartridge" => {
            let store = Store::open(Path::new(root)).map_err(error)?;
            let hash = u64::from_str_radix(hash, 16).map_err(error)?;
            let voice = store
                .resolve(id, hash, index.parse().map_err(error)?)
                .map_err(error)?;
            export_cartridge(&voice, app_id, path)?;
        }
        ("factory", [cmd, index, app_id, path]) if cmd == "cartridge" => {
            let voice = factory::patch(index.parse().map_err(error)?).map_err(error)?;
            export_cartridge(&voice, app_id, path)?;
        }
        ("factory", [cmd]) if cmd == "list" => {
            for i in 0..factory::COUNT {
                let voice = factory::patch(i).map_err(error)?;
                println!("factory\t{i}\t{}", name(&voice));
            }
        }
        ("factory", [cmd, index, path]) if cmd == "export" => {
            export(
                &factory::patch(index.parse().map_err(error)?).map_err(error)?,
                path,
            )?;
        }
        ("edit", [input, index, path, mode, rest @ ..]) => {
            let voice = patch(input, index)?;
            let edited = match (mode.as_str(), rest) {
                ("name", [value]) => editor::rename(&voice, value).map_err(error)?,
                ("global", [field, value]) => {
                    let address = editor::Address::global(field).ok_or("unknown global field")?;
                    editor::edit(&voice, &[(address, value.parse().map_err(error)?)])
                        .map_err(error)?
                }
                ("operator", [index, field, value]) => {
                    let address = editor::Address::operator(index.parse().map_err(error)?, field)
                        .ok_or("unknown operator field")?;
                    editor::edit(&voice, &[(address, value.parse().map_err(error)?)])
                        .map_err(error)?
                }
                _ => return Err(USAGE.into()),
            };
            export(&edited, path)?;
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
