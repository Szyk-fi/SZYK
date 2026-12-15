use super::{asset, parse, publish, read, write};
use rove_audio::fm_instrument::{
    editor::{Address, GLOBAL_FIELDS, OPERATOR_FIELDS},
    BANK_BYTES,
};
use rove_runtime::fm_bank_editor::Editor;

const USAGE: &str = "asset fm <import SYX OUTPUT | sysex ASSET OUTPUT.syx | list ASSET | fields ASSET INDEX | set ASSET INDEX FIELD VALUE OUTPUT | rename ASSET INDEX NAME OUTPUT | copy ASSET FROM TO OUTPUT | replace ASSET INDEX SINGLE.syx OUTPUT>";

fn load(path: &str) -> Result<Editor, String> {
    Editor::from_asset(&asset(path)?).ok_or("invalid FM bank".into())
}

fn address(text: &str) -> Option<Address> {
    if let Some((operator, field)) = text.split_once('.') {
        let operator = operator.strip_prefix("op")?.parse::<usize>().ok()?;
        Address::operator(6_usize.checked_sub(operator)?, field)
    } else {
        Address::global(text)
    }
}

pub(super) fn run(args: &[String]) -> Result<(), String> {
    match args {
        [cmd, input, output] if cmd == "import" => {
            let editor = Editor::from_sysex(&read(input, BANK_BYTES)?).ok_or("invalid bank")?;
            publish(output, editor.asset())
        }
        [cmd, input, output] if cmd == "sysex" => {
            let data = load(input)?.sysex().ok_or("invalid bank")?;
            write(output, &data)
        }
        [cmd, input] if cmd == "list" => {
            for voice in load(input)?.voices() {
                println!(
                    "voice\t{}\t{}\t{}",
                    voice.index, voice.name, voice.algorithm
                );
            }
            Ok(())
        }
        [cmd, input, index] if cmd == "fields" => {
            let editor = load(input)?;
            let index = parse(index)?;
            for op in 1..=6 {
                for field in OPERATOR_FIELDS {
                    let key = format!("op{op}.{field}");
                    let address = address(&key).ok_or("invalid field")?;
                    let value = editor.read(index, address).ok_or("invalid voice")?;
                    let max = address.maximum().ok_or("invalid field")?;
                    println!("field\t{key}\t{value}\t{max}");
                }
            }
            for field in GLOBAL_FIELDS {
                let address = address(field).ok_or("invalid field")?;
                let value = editor.read(index, address).ok_or("invalid voice")?;
                let max = address.maximum().ok_or("invalid field")?;
                println!("field\t{field}\t{value}\t{max}");
            }
            Ok(())
        }
        [cmd, input, index, field, value, output] if cmd == "set" => {
            let mut editor = load(input)?;
            let address = address(field).ok_or("invalid field")?;
            editor
                .edit(parse(index)?, &[(address, parse(value)?)])
                .ok_or("invalid edit")?;
            publish(output, editor.asset())
        }
        [cmd, input, index, name, output] if cmd == "rename" => {
            let mut editor = load(input)?;
            editor
                .rename(parse(index)?, name)
                .ok_or("invalid name or voice")?;
            publish(output, editor.asset())
        }
        [cmd, input, from, to, output] if cmd == "copy" => {
            let mut editor = load(input)?;
            editor
                .copy(parse(from)?, parse(to)?)
                .ok_or("invalid voice")?;
            publish(output, editor.asset())
        }
        [cmd, input, index, voice, output] if cmd == "replace" => {
            let mut editor = load(input)?;
            editor
                .replace_single(parse(index)?, &read(voice, BANK_BYTES)?)
                .ok_or("invalid single voice")?;
            publish(output, editor.asset())
        }
        _ => Err(USAGE.into()),
    }
}
