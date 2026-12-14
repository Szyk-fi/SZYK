//! Trusted library selection, scoped to a suspended focused FM instance.
use super::{error, number};
use rove_runtime::{app_host::Host, fm_app, fm_store::Store, mobile_shell::Shell};
use std::path::Path;

pub(super) fn command(
    host: &mut Host,
    shell: &mut Shell,
    checkpoints: &Path,
    line: &str,
) -> Result<String, String> {
    let fields: Vec<_> = line.split_ascii_whitespace().collect();
    let ["fm-load", generation, source, args @ ..] = fields.as_slice() else {
        return Err("invalid FM load command".into());
    };
    let view = shell.snapshot(host).map_err(error)?;
    if view.generation != number::<u64>(generation)? {
        return Err("stale focused view".into());
    }
    if view.running || view.tile.engine != fm_app::ID {
        return Err("suspend the focused FM instrument before loading".into());
    }
    match (*source, args) {
        ("factory", [index]) => {
            host.load_fm_factory(view.instance, number(index)?)
                .map_err(error)?;
        }
        ("library", [bank, hash, index]) => {
            if hash.len() != 16 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("invalid bank checksum".into());
            }
            let checksum = u64::from_str_radix(hash, 16).map_err(error)?;
            let parent = checkpoints
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let store = Store::open(&parent.join("fm-library")).map_err(error)?;
            let patch = store
                .resolve(bank, checksum, number(index)?)
                .map_err(error)?;
            host.load_fm_patch(view.instance, &patch).map_err(error)?;
        }
        _ => return Err("invalid FM patch source".into()),
    }
    Ok(format!("fm-loaded {}", view.instance))
}
