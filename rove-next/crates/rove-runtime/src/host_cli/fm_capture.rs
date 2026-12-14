//! Capture a resolved live FM voice into the trusted, create-only library.
use super::error;
use rove_audio::fm_instrument::{editor, sysex};
use rove_runtime::{app_host::Host, fm_app, fm_store::Store, mobile_shell::Shell};
use rove_sdk::app::valid_id;
use std::path::Path;

pub(super) fn capture(
    host: &Host,
    shell: &mut Shell,
    checkpoints: &Path,
    generation: u64,
    id: &str,
) -> Result<String, String> {
    if !valid_id(id) || id.len() > 10 {
        return Err("capture name must be a valid ID of 1-10 ASCII characters".into());
    }
    let view = shell.snapshot(host).map_err(error)?;
    if view.generation != generation {
        return Err("stale focused view".into());
    }
    let state = host.state(view.instance).ok_or("missing instance")?;
    let patch = fm_app::resolved_patch(state).ok_or("not an FM instrument")?;
    let patch = editor::rename(&patch, id).map_err(error)?;
    let bytes = sysex::encode_single(&patch, 0).map_err(error)?;
    // The operator-selected checkpoint directory and cartridge store are
    // siblings of the native patch library. No path is supplied by a package.
    let parent = checkpoints
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let store = Store::open(&parent.join("fm-library")).map_err(error)?;
    let entry = store.install(id, &bytes).map_err(error)?;
    Ok(format!("fm-captured {} {:016x}", entry.id, entry.checksum))
}
