use super::{error, number};
use rove_runtime::virtual_device::Device;
use std::fmt::Write as _;

pub fn command(device: &mut Device, line: &str) -> Result<String, String> {
    let fields: Vec<_> = line.split_ascii_whitespace().collect();
    match fields.as_slice() {
        ["device", "hand", "-"] => device.hand(None).map_err(error)?,
        ["device", "hand", mm] => device.hand(Some(number(mm)?)).map_err(error)?,
        ["device", "attach", slot, identity] => device
            .attach(number(slot)?, number(identity)?)
            .map_err(error)?,
        ["device", "detach", slot] => device.detach(number(slot)?).map_err(error)?,
        ["device", "status"] => {
            let hand = device
                .hand_mm()
                .map_or_else(|| "-".to_owned(), |mm| mm.to_string());
            let mut reply = format!("device {hand}");
            for slot in device.slots() {
                let value = slot.map_or_else(|| "-".to_owned(), |id| id.to_string());
                let _ = write!(reply, " {value}");
            }
            return Ok(reply);
        }
        _ => return Err("invalid device command".into()),
    }
    Ok("ok".into())
}
