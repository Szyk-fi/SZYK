//! Readback and render commands for the trusted host protocol.
use super::{error, number, Host, VisualMeter};
use rove_runtime::resources::MAX_PROGRAM_INSTRUCTIONS;
use rove_sdk::TARGET;

pub fn command(
    host: &mut Host,
    meter: &mut VisualMeter,
    fields: &[&str],
) -> Result<String, String> {
    match fields {
        ["resource-detail"] => {
            let usage = host.resource_usage().map_err(error)?;
            Ok(format!(
                "resource-detail {} {} {} {} {} {}",
                usage.ram_bytes,
                rove_core::device::RAM_BYTES,
                usage.gpu_bytes,
                rove_core::device::GPU_LAB_BYTES,
                usage.instructions_per_frame,
                MAX_PROGRAM_INSTRUCTIONS
            ))
        }
        ["resources"] => {
            Ok(format!(
                "resources {} {}",
                host.program_usage().map_err(error)?,
                MAX_PROGRAM_INSTRUCTIONS
            ))
        }
        ["audio-timing"] => Ok(meter.timing_reply()),
        ["telemetry"] => meter.reply().ok_or_else(|| "analysis unavailable".into()),
        ["render-pcm"] => {
            rove_runtime::host_transport::pcm_with_meter(host, meter).map_err(error)
        }
        ["render"] => {
            let mut l = [0.0; TARGET.max_frames];
            let mut r = [0.0; TARGET.max_frames];
            host.render(&mut l, &mut r).map_err(error)?;
            let peak = l.iter().chain(&r).fold(0.0_f32, |p, v| p.max(v.abs()));
            Ok(format!("peak {peak}"))
        }
        ["state", id] => {
            use std::fmt::Write as _;
            let state = host.state(number(id)?).ok_or("unknown instance")?;
            let mut result = String::from("state");
            for control in rove_runtime::launcher_view::controls(state) {
                let _ = write!(result, " {}={}", control.id, control.normalized);
            }
            Ok(result)
        }
        ["list"] => {
            use std::fmt::Write as _;
            let mut result = String::new();
            for (id, package, running, level, mute, solo, peak) in host.instances() {
                let _ = write!(
                    result,
                    " {id}:{}:{}:{}:{level}:{}:{}:{peak}",
                    package.id(),
                    package.release(),
                    u8::from(running),
                    u8::from(mute),
                    u8::from(solo)
                );
            }
            Ok(format!(
                "focus {}{result}",
                host.focus()
                    .map_or_else(|| "-".to_owned(), |id| id.to_string())
            ))
        }
        _ => Err("invalid diagnostic command".into()),
    }
}
