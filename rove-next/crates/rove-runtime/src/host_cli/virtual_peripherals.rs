use super::{error, number};
use rove_runtime::{app_host::Host, virtual_device::Device};
use std::fmt::Write as _;

#[derive(Default)]
pub struct Peripherals {
    device: Device,
    routes: Vec<Route>,
}

struct Route {
    slot: usize,
    target: u64,
    port: String,
}

const MAX_ROUTES: usize = 32;

pub fn command(
    peripherals: &mut Peripherals,
    host: &mut Host,
    line: &str,
) -> Result<String, String> {
    let device = &mut peripherals.device;
    let routes = &mut peripherals.routes;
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
        ["device", "hand-disconnect", id, control] => {
            host.disconnect_hand(number(id)?, control).map_err(error)?
        }
        ["device", "attach", slot, identity] => device
            .attach(number(slot)?, number(identity)?)
            .map_err(error)?,
        ["device", "detach", slot] => {
            let slot: usize = number(slot)?;
            // Retain identity and ownership if any live reset is rejected.
            let mut candidate = device.clone();
            candidate.detach(slot).map_err(error)?;
            for route in routes.iter().filter(|r| r.slot == slot) {
                // A closed or suspended target has no live signal to reset.
                if host
                    .instances()
                    .any(|(id, _, running, ..)| id == route.target && running)
                {
                    host.signal(route.target, &route.port, 0.0).map_err(error)?;
                }
            }
            *device = candidate;
            routes.retain(|r| r.slot != slot);
        }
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
            let target = number(target)?;
            routes.retain(|r| host.state(r.target).is_some());
            let owner = routes
                .iter()
                .find(|r| r.target == target && r.port == *port);
            if owner.is_some_and(|r| r.slot != slot) {
                return Err("expansion input already owned".into());
            }
            let new_route = owner.is_none();
            if new_route && routes.len() >= MAX_ROUTES {
                return Err("expansion route capacity".into());
            }
            host.signal(target, port, value).map_err(error)?;
            if new_route {
                routes.push(Route {
                    slot,
                    target,
                    port: (*port).into(),
                });
            }
        }
        ["device", "slot-disconnect", slot, identity, target, port] => {
            let slot: usize = number(slot)?;
            let identity: u32 = number(identity)?;
            let target: u64 = number(target)?;
            if identity == 0 || device.slots().get(slot) != Some(&Some(identity)) {
                return Err("expansion identity mismatch".into());
            }
            let index = routes
                .iter()
                .position(|r| r.slot == slot && r.target == target && r.port == *port)
                .ok_or("unknown expansion route")?;
            if host
                .instances()
                .any(|(id, _, running, ..)| id == target && running)
            {
                host.signal(target, port, 0.0).map_err(error)?;
            }
            routes.remove(index);
        }
        ["device", "routes"] => {
            routes.retain(|route| host.state(route.target).is_some());
            let mut reply = String::from("device-routes");
            for route in host.hand_modulations() {
                let _ = write!(reply, " {}:{}:{}", route.to, route.control, route.depth);
            }
            reply.push_str(" |");
            for route in routes.iter() {
                let _ = write!(reply, " {}:{}:{}", route.slot, route.target, route.port);
            }
            return Ok(reply);
        }
        ["device", "gpu-allocate", id, width, height, buffers] => host
            .gpu_allocate(
                number(id)?,
                number(width)?,
                number(height)?,
                number(buffers)?,
            )
            .map_err(error)?,
        ["device", "gpu-clear", id, byte] => {
            host.gpu_clear(number(id)?, number(byte)?).map_err(error)?
        }
        ["device", "gpu-release", id] => host.gpu_release(number(id)?).map_err(error)?,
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
