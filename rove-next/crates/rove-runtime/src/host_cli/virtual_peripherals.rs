use super::{error, number};
use rove_runtime::{app_host::Host, virtual_device::Device};
use std::fmt::Write as _;

pub fn command(device: &mut Device, host: &mut Host, line: &str) -> Result<String, String> {
    let fields: Vec<_> = line.split_ascii_whitespace().collect();
    match fields.as_slice() {
        ["device", "hand", "-"] => {
            device.hand(None).map_err(error)?;
            host.hand_distance(None).map_err(error)?;
        }
        ["device", "hand", mm] => {
            let distance = Some(number(mm)?);
            device.hand(distance).map_err(error)?;
            host.hand_distance(distance).map_err(error)?;
        }
        ["device", "hand-connect", id, control, depth] => host
            .connect_hand(number(id)?, control, number(depth)?)
            .map_err(error)?,
        ["device", "hand-disconnect", id, control] => host
            .disconnect_hand(number(id)?, control)
            .map_err(error)?,
        ["device", "attach", slot, identity] => device
            .attach(number(slot)?, number(identity)?)
            .map_err(error)?,
        ["device", "detach", slot] => device.detach(number(slot)?).map_err(error)?,
        ["device", "slot-signal", slot, identity, target, port, value] => {
            let slot: usize = number(slot)?;
            let identity: u32 = number(identity)?;
            if identity == 0 || device.slots().get(slot) != Some(&Some(identity)) {
                return Err("expansion identity mismatch".into());
            }
            let value: f32 = number(value)?;
            if !(-1.0..=1.0).contains(&value) {
                return Err("invalid normalized expansion signal".into());
            }
            host.signal(number(target)?, port, value).map_err(error)?;
        }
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
