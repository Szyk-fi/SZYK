use super::{error, number, Host};
use rove_runtime::virtual_input;

pub fn command(host: &mut Host, line: &str) -> Result<String, String> {
    let fields: Vec<_> = line.split_ascii_whitespace().collect();
    let ["pads", base, snapshot] = fields.as_slice() else {
        return Err("expected pads BASE SNAPSHOT".into());
    };
    let mut entries = Vec::new();
    if *snapshot != "-" {
        for entry in snapshot.split(',') {
            if entries.len() >= rove_core::device::PADS {
                return Err("too many pads".into());
            }
            let (pad, velocity) = entry.split_once(':').ok_or("invalid pad")?;
            entries.push((number(pad)?, number(velocity)?));
        }
    }
    let notes = virtual_input::snapshot(number(base)?, &entries).map_err(error)?;
    host.performance_notes(notes).map_err(error)?;
    Ok("ok".into())
}
