//! Trusted operator protocol over stdin/stdout, not an untrusted app IPC endpoint.
use rove_runtime::{
    app_host::{snapshot, Hear, Host},
    cartridge_store::Store,
    host_transport::VisualMeter,
    launcher_view::Orientation,
    mobile_shell::Shell,
    registry::Registry,
    resources::MAX_PROGRAM_INSTRUCTIONS,
};
use rove_sdk::{app::valid_id, midi::NoteEvent, TARGET};
use std::{
    io::{self, BufRead, Read, Write},
    path::Path,
};

mod fm_capture;
mod fm_load;
mod modulation_catalog;
mod rhythm_cli;
mod virtual_pads;
mod virtual_peripherals;
use modulation_catalog::modulation_catalog;

pub const USAGE: &str = "host STORE CHECKPOINT_DIR";
const MAX_LINE: u64 = 4096;

fn number<T: std::str::FromStr>(s: &str) -> Result<T, String> {
    s.parse().map_err(|_| "invalid number".to_owned())
}
fn error(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn flag(s: &str) -> Result<bool, String> {
    match s {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err("expected 0 or 1".into()),
    }
}

fn command(
    host: &mut Host,
    shell: &mut Shell,
    registry: &Registry,
    store: &Store,
    checkpoints: &Path,
    meter: &mut VisualMeter,
    line: &str,
) -> Result<String, String> {
    if line.split_ascii_whitespace().next() == Some("pads") {
        return virtual_pads::command(host, line);
    }
    if line.starts_with("rhythm-") {
        return rhythm_cli::command(host, line);
    }
    if line.split_ascii_whitespace().next() == Some("fm-load") {
        return fm_load::command(host, shell, checkpoints, line);
    }
    let fields: Vec<_> = line.split_ascii_whitespace().collect();
    match fields.as_slice() {
        ["launch", package, release] => {
            return Ok(format!(
                "instance {}",
                host.launch(registry, store, package, number(release)?)
                    .map_err(error)?
            ))
        }
        ["show", id] => shell.show(host, number(id)?).map_err(error)?,
        ["home"] => shell.home(host),
        ["suspend", id] => host.suspend(number(id)?).map_err(error)?,
        ["resume", id] => host.resume(registry, number(id)?).map_err(error)?,
        ["close", id] => host.close(number(id)?).map_err(error)?,
        ["set", id, key, value] => host
            .set(registry, number(id)?, key, number(value)?)
            .map_err(error)?,
        ["action", id, action] => host.action(registry, number(id)?, action).map_err(error)?,
        ["note", id, key, velocity] => {
            let key = number(key)?;
            let velocity = number(velocity)?;
            let note = if velocity == 0 {
                NoteEvent::Off { channel: 0, key }
            } else {
                NoteEvent::On {
                    channel: 0,
                    key,
                    velocity,
                }
            };
            host.note(number(id)?, note).map_err(error)?;
        }
        ["performance-target", id, enabled] => host
            .performance_target(number(id)?, flag(enabled)?)
            .map_err(error)?,
        ["performance-notes", snapshot] => {
            let mut notes = [0; 128];
            if *snapshot != "-" {
                for entry in snapshot.split(',') {
                    let (key, velocity) = entry.split_once(':').ok_or("invalid note snapshot")?;
                    let key: usize = number(key)?;
                    let velocity: u8 = number(velocity)?;
                    let slot = notes.get_mut(key).ok_or("invalid note key")?;
                    if *slot != 0 || !(1..=127).contains(&velocity) {
                        return Err("invalid or duplicate note".into());
                    }
                    *slot = velocity;
                }
            }
            host.performance_notes(notes).map_err(error)?;
        }
        ["performance-clear"] => host.performance_clear().map_err(error)?,
        ["performance-routes"] => {
            use std::fmt::Write as _;
            let mut result = String::from("performance-routes");
            for (id, enabled) in host.performance_routes() {
                let _ = write!(result, " {id}:{}", u8::from(enabled));
            }
            return Ok(result);
        }
        ["audio-connect", from, to] => host
            .connect_audio(number(from)?, number(to)?)
            .map_err(error)?,
        ["audio-disconnect", from, to] => host
            .disconnect_audio(number(from)?, number(to)?)
            .map_err(error)?,
        ["audio-patches"] => {
            use std::fmt::Write as _;
            let mut result = String::from("audio-patches");
            for (id, input) in host.audio_endpoints() {
                let _ = write!(result, " {id}:{}", u8::from(input));
            }
            result.push_str(" |");
            for (from, to) in host.audio_patches() {
                let _ = write!(result, " {from}:{to}");
            }
            // Optional extension keeps the existing default reply unchanged.
            if host
                .monitors()
                .any(|(_, direct, hear)| !direct || hear != Hear::Processed)
            {
                result.push_str(" |");
                for (id, direct, hear) in host.monitors() {
                    let _ = write!(result, " {id}:{}:{}", u8::from(direct), hear.key());
                }
            }
            return Ok(result);
        }
        ["monitor", id, direct, hear] => host
            .monitor(
                number(id)?,
                flag(direct)?,
                Hear::parse(hear).ok_or("invalid hear mode")?,
            )
            .map_err(error)?,
        ["mod-connect", from, output, to, control, depth] => host
            .connect_modulation(number(from)?, output, number(to)?, control, number(depth)?)
            .map_err(error)?,
        ["mod-disconnect", to, control] => host
            .disconnect_modulation(number(to)?, control)
            .map_err(error)?,
        ["mod-value", from, output] => {
            return Ok(format!(
                "mod-value {}",
                host.modulation_value(number(from)?, output)
                    .map_err(error)?
            ));
        }
        ["mod-patches"] => return modulation_catalog(host),
        ["signal", id, key, value] => host
            .signal(number(id)?, key, number(value)?)
            .map_err(error)?,
        ["strip", id, level, mute, solo] => host
            .strip(number(id)?, number(level)?, flag(mute)?, flag(solo)?)
            .map_err(error)?,
        ["master", level] => host.master(number(level)?).map_err(error)?,
        ["master-level"] => return Ok(format!("master {}", host.master_level())),
        ["resource-detail"] => {
            let usage = host.resource_usage().map_err(error)?;
            return Ok(format!(
                "resource-detail {} {} {} {} {} {}",
                usage.ram_bytes,
                rove_core::device::RAM_BYTES,
                usage.gpu_bytes,
                rove_core::device::GPU_LAB_BYTES,
                usage.instructions_per_frame,
                MAX_PROGRAM_INSTRUCTIONS
            ));
        }
        ["resources"] => {
            return Ok(format!(
                "resources {} {}",
                host.program_usage().map_err(error)?,
                MAX_PROGRAM_INSTRUCTIONS
            ))
        }
        ["checkpoint", id, label] if valid_id(label) => {
            host.checkpoint(
                number(id)?,
                &checkpoints.join(format!("{label}.rovepreset")),
            )
            .map_err(error)?;
        }
        ["recover", package, release, label] if valid_id(label) => {
            let id = host
                .recover(
                    registry,
                    store,
                    package,
                    number(release)?,
                    &checkpoints.join(format!("{label}.rovepreset")),
                )
                .map_err(error)?;
            return Ok(format!("instance {id}"));
        }
        ["save-session", label] if valid_id(label) => {
            snapshot::save_new(host, &checkpoints.join(format!("{label}.rovehost")))
                .map_err(error)?;
        }
        ["save-recovery"] => snapshot::save_recovery(host, checkpoints).map_err(error)?,
        ["load-recovery"] => {
            if !host.is_pristine() {
                return Err("restart the host before restoring recovery".into());
            }
            let candidate = snapshot::load_recovery(registry, store, checkpoints).map_err(error)?;
            *host = candidate;
            shell.session_replaced();
            meter.reset();
        }
        ["load-session", label] if valid_id(label) => {
            if !host.is_pristine() {
                return Err("restart the host before restoring a session".into());
            }
            let candidate = snapshot::load(
                registry,
                store,
                &checkpoints.join(format!("{label}.rovehost")),
            )
            .map_err(error)?;
            *host = candidate;
            shell.session_replaced();
            meter.reset();
        }
        ["orientation", value] => {
            let orientation = match *value {
                "landscape" => Orientation::Landscape,
                "portrait" => Orientation::Portrait,
                _ => return Err("invalid orientation".into()),
            };
            shell.orient(orientation);
        }
        ["system"] => {
            let view = shell.system(host).map_err(error)?;
            return Ok(format!(
                "system {} {} {} {} {} {} {} {} {}",
                view.generation,
                view.layout.width,
                view.layout.height,
                view.focus
                    .map_or_else(|| "-".to_owned(), |id| id.to_string()),
                view.open.iter().filter(|app| app.running).count(),
                view.open.len(),
                view.instance_limit,
                view.program_usage,
                view.program_limit
            ));
        }
        ["view" | "view-detail"] => {
            let view = shell.snapshot(host).map_err(error)?;
            return Ok(view.wire(fields[0] == "view-detail"));
        }
        ["view-info"] => {
            use std::fmt::Write as _;
            let view = shell.snapshot(host).map_err(error)?;
            let mut result = format!(
                "view-info {} {} {} {}",
                view.generation,
                view.instance,
                view.pages.len(),
                view.bank_count()
            );
            for page in &view.pages {
                let _ = write!(result, " {}", page.id);
            }
            for (id, _) in &view.actions {
                let _ = write!(result, " {id}");
            }
            return Ok(result);
        }
        ["page", generation, index] => shell
            .page(host, number(generation)?, number(index)?)
            .map_err(error)?,
        ["bank", generation, index] => shell
            .bank(host, number(generation)?, number(index)?)
            .map_err(error)?,
        ["encoder", generation, slot, value] => shell
            .control(
                host,
                registry,
                number(generation)?,
                number(slot)?,
                number(value)?,
            )
            .map_err(error)?,
        ["fm-capture", generation, id] => {
            return fm_capture::capture(host, shell, checkpoints, number(generation)?, id);
        }
        ["fm-algorithm", generation, raw] => shell
            .fm_algorithm(host, registry, number(generation)?, number(raw)?)
            .map_err(error)?,
        ["ui-action", generation, action] => shell
            .action(host, registry, number(generation)?, action)
            .map_err(error)?,
        ["visual"] => return shell.visual(host).map_err(error),
        ["audio-timing"] => return Ok(meter.timing_reply()),
        ["telemetry"] => return meter.reply().ok_or_else(|| "analysis unavailable".into()),
        ["render-pcm"] => {
            return rove_runtime::host_transport::pcm_with_meter(host, meter).map_err(error)
        }
        ["render"] => {
            let mut l = [0.0; TARGET.max_frames];
            let mut r = [0.0; TARGET.max_frames];
            host.render(&mut l, &mut r).map_err(error)?;
            let peak = l.iter().chain(&r).fold(0.0_f32, |p, v| p.max(v.abs()));
            return Ok(format!("peak {peak}"));
        }
        ["state", id] => {
            use std::fmt::Write as _;
            let state = host.state(number(id)?).ok_or("unknown instance")?;
            let mut result = String::from("state");
            for control in rove_runtime::launcher_view::controls(state) {
                let _ = write!(result, " {}={}", control.id, control.normalized);
            }
            return Ok(result);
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
            return Ok(format!(
                "focus {}{result}",
                host.focus()
                    .map_or_else(|| "-".to_owned(), |id| id.to_string())
            ));
        }
        _ => return Err("invalid command".into()),
    }
    Ok("ok".into())
}

pub fn run(registry: &Registry, args: &[String]) -> Result<(), String> {
    let [store, checkpoints] = args else {
        return Err(USAGE.into());
    };
    let store = Store::open(Path::new(store)).map_err(error)?;
    let checkpoints = Path::new(checkpoints);
    std::fs::create_dir_all(checkpoints).map_err(error)?;
    if !std::fs::symlink_metadata(checkpoints)
        .map_err(error)?
        .file_type()
        .is_dir()
    {
        return Err("checkpoint directory is not a regular directory".into());
    }
    let mut host = Host::new().map_err(error)?;
    let mut device = rove_runtime::virtual_device::Device::default();
    let mut shell = Shell::new(Orientation::Landscape);
    let mut meter = VisualMeter::new().ok_or("cannot initialize preview analysis")?;
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    loop {
        let mut line = Vec::new();
        if (&mut input)
            .take(MAX_LINE + 1)
            .read_until(b'\n', &mut line)
            .map_err(error)?
            == 0
        {
            return Ok(());
        }
        if line.len() as u64 > MAX_LINE || line.last() != Some(&b'\n') {
            return Err("oversized or truncated request".into());
        }
        let line = std::str::from_utf8(&line)
            .map_err(error)?
            .trim_end_matches('\n');
        if line == "quit" {
            return Ok(());
        }
        let reply = if line.split_ascii_whitespace().next() == Some("device") {
            virtual_peripherals::command(&mut device, &mut host, line)
        } else {
            command(
                &mut host,
                &mut shell,
                registry,
                &store,
                checkpoints,
                &mut meter,
                line,
            )
        };
        match reply {
            Ok(reply) => writeln!(output, "ok {reply}"),
            Err(e) => writeln!(output, "error {}", e.replace(['\n', '\r'], " ")),
        }
        .map_err(error)?;
        output.flush().map_err(error)?;
    }
}
