//! Whole-host recovery, on the control plane. No voices or effect tails persist.
use super::{Engine, Hear, Host, Id, Instance, MAX_INSTANCES, TARGET};
use crate::{cartridge, cartridge_preset, cartridge_store::Store, registry::Registry};
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

const MAGIC: &str = "ROVE-HOST 1";
const MAGIC_PATCHES: &str = "ROVE-HOST 2";
const MAGIC_MODULATION: &str = "ROVE-HOST 3";
const MAGIC_MONITOR: &str = "ROVE-HOST 4";
const MAGIC_RHYTHM: &str = "ROVE-HOST 5";
const MAX_BYTES: usize = MAX_INSTANCES * (2 * cartridge::MAX_BYTES + 512)
    + 512
    + super::MAX_AUDIO_PATCHES * 64
    + super::MAX_MODULATIONS * 256
    + MAX_INSTANCES * 64
    + 2048;
static TEMP: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub enum Error {
    Format,
    Capacity,
    Identity,
    Host(super::Error),
    Preset(cartridge_preset::Error),
    Io(std::io::Error),
}

fn number<T: std::str::FromStr>(s: &str) -> Result<T, Error> {
    s.parse().map_err(|_| Error::Format)
}

fn flag(s: &str) -> Result<bool, Error> {
    match s {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(Error::Format),
    }
}

fn line<'a>(text: &mut &'a str) -> Result<&'a str, Error> {
    let (head, tail) = text.split_once('\n').ok_or(Error::Format)?;
    *text = tail;
    Ok(head)
}

fn chunk<'a>(text: &mut &'a str, length: usize) -> Result<&'a str, Error> {
    if length > cartridge::MAX_BYTES {
        return Err(Error::Capacity);
    }
    let head = text.get(..length).ok_or(Error::Format)?;
    *text = text.get(length..).ok_or(Error::Format)?;
    Ok(head)
}

pub fn encode(host: &Host) -> Result<String, Error> {
    use std::fmt::Write as _;
    let focus = host.focus.map_or_else(|| "-".into(), |id| id.to_string());
    let rhythm = host.rhythm_snapshot().map_err(Error::Host)?;
    let magic = if rhythm.is_some() {
        MAGIC_RHYTHM
    } else if host
        .monitors()
        .any(|(_, direct, hear)| !direct || hear != Hear::Processed)
    {
        MAGIC_MONITOR
    } else if !host.modulations().is_empty() {
        MAGIC_MODULATION
    } else if host.audio_patches.is_empty() {
        MAGIC
    } else {
        MAGIC_PATCHES
    };
    let mut text = format!(
        "{magic}\nnext {}\nfocus {focus}\nmaster {}\n",
        host.next_id, host.master
    );
    for (&id, i) in &host.instances {
        let package = i.package.encode();
        let state = cartridge_preset::encode(&i.package, &i.state).map_err(Error::Preset)?;
        let _ = writeln!(
            text,
            "instance {id} {} {} {} {} {} {} {} {}",
            i.package.id(),
            i.package.release(),
            u8::from(i.engine.is_some()),
            i.level,
            u8::from(i.mute),
            u8::from(i.solo),
            package.len(),
            state.len()
        );
        text.push_str(&package);
        text.push_str(&state);
    }
    for (from, to) in host.audio_patches() {
        let _ = writeln!(text, "patch {from} {to}");
    }
    for route in host.modulations() {
        let _ = writeln!(
            text,
            "modulation {} {} {} {} {}",
            route.from, route.output, route.to, route.control, route.depth
        );
    }
    for (id, direct, hear) in host.monitors() {
        if !direct || hear != Hear::Processed {
            let _ = writeln!(text, "monitor {id} {} {}", u8::from(direct), hear.key());
        }
    }
    if let Some(rhythm) = rhythm {
        let _ = writeln!(text, "{rhythm}");
    }
    text.push_str("end\n");
    if text.len() > MAX_BYTES {
        return Err(Error::Capacity);
    }
    Ok(text)
}

/// Restore only from exact installed package bytes. Build a fresh candidate
/// before publishing any state; missing packages or a corrupt file fail closed.
pub fn decode(registry: &Registry, store: &Store, mut text: &str) -> Result<Host, Error> {
    if text.len() > MAX_BYTES {
        return Err(Error::Capacity);
    }
    let version = match line(&mut text)? {
        MAGIC => 1,
        MAGIC_PATCHES => 2,
        MAGIC_MODULATION => 3,
        MAGIC_MONITOR => 4,
        MAGIC_RHYTHM => 5,
        _ => return Err(Error::Format),
    };
    let next: Id = number(
        line(&mut text)?
            .strip_prefix("next ")
            .ok_or(Error::Format)?,
    )?;
    let focus = line(&mut text)?
        .strip_prefix("focus ")
        .ok_or(Error::Format)?;
    let focus: Option<Id> = if focus == "-" {
        None
    } else {
        Some(number(focus)?)
    };
    let master = number(
        line(&mut text)?
            .strip_prefix("master ")
            .ok_or(Error::Format)?,
    )?;
    let mut host = Host::new().map_err(Error::Host)?;
    host.master(master).map_err(Error::Host)?;
    let mut patch_rows = false;
    let mut monitor_ids = BTreeSet::new();
    loop {
        let row = line(&mut text)?;
        if row == "end" {
            if !text.is_empty() || focus.is_some_and(|id| !host.instances.contains_key(&id)) {
                return Err(Error::Format);
            }
            host.focus = focus;
            host.next_id = next;
            host.rebuild_render_order().map_err(Error::Host)?;
            return Ok(host);
        }
        if let Some(patch) = row.strip_prefix("patch ") {
            if version < 2 {
                return Err(Error::Format);
            }
            patch_rows = true;
            let (from, to) = patch.split_once(' ').ok_or(Error::Format)?;
            host.connect_audio(number(from)?, number(to)?)
                .map_err(Error::Host)?;
            continue;
        }
        if let Some(route) = row.strip_prefix("modulation ") {
            if version < 3 {
                return Err(Error::Format);
            }
            patch_rows = true;
            let fields: Vec<_> = route.split(' ').collect();
            let [from, output, to, control, depth] = fields.as_slice() else {
                return Err(Error::Format);
            };
            host.connect_modulation(number(from)?, output, number(to)?, control, number(depth)?)
                .map_err(Error::Host)?;
            continue;
        }
        if let Some(value) = row.strip_prefix("monitor ") {
            if version < 4 {
                return Err(Error::Format);
            }
            patch_rows = true;
            let fields: Vec<_> = value.split(' ').collect();
            let [id, direct, hear] = fields.as_slice() else {
                return Err(Error::Format);
            };
            let id = number(id)?;
            if !monitor_ids.insert(id) {
                return Err(Error::Format);
            }
            host.monitor(id, flag(direct)?, Hear::parse(hear).ok_or(Error::Format)?)
                .map_err(Error::Host)?;
            continue;
        }
        if let Some(value) = row.strip_prefix("rhythm ") {
            if version < 5 || host.rhythm_status().is_some() {
                return Err(Error::Format);
            }
            patch_rows = true;
            let fields: Vec<_> = value.split(' ').collect();
            let [id, scene, texture] = fields.as_slice() else {
                return Err(Error::Format);
            };
            host.restore_rhythm(number(id)?, scene, texture)
                .map_err(Error::Host)?;
            continue;
        }
        if patch_rows {
            return Err(Error::Format);
        }
        if host.instances.len() >= MAX_INSTANCES {
            return Err(Error::Capacity);
        }
        let fields: Vec<_> = row.split(' ').collect();
        let ["instance", id, package, release, running, level, mute, solo, package_len, state_len] =
            fields.as_slice()
        else {
            return Err(Error::Format);
        };
        let id: Id = number(id)?;
        if id >= next || host.instances.contains_key(&id) {
            return Err(Error::Format);
        }
        let package = store
            .get(registry, package, number(release)?)
            .map_err(|e| Error::Host(super::Error::Store(e)))?;
        let expected = chunk(&mut text, number(package_len)?)?;
        if expected != package.encode() {
            return Err(Error::Identity);
        }
        let state =
            cartridge_preset::decode(registry, &package, chunk(&mut text, number(state_len)?)?)
                .map_err(Error::Preset)?;
        let level: f32 = number(level)?;
        let mute = flag(mute)?;
        let solo = flag(solo)?;
        if !(0.0..=1.5).contains(&level)
            || (state.signal_ports().is_some() && (level != 1.0 || mute || solo))
        {
            return Err(Error::Format);
        }
        let running = flag(running)?;
        if running {
            host.admit(&state).map_err(Error::Host)?;
        }
        let prepared = Engine::prepare(registry, &state, TARGET)
            .map_err(|e| Error::Host(super::Error::Engine(e)))?;
        let modulation_controls = super::modulation::supported_controls(&state, &prepared);
        let engine = running.then_some(prepared);
        host.instances.insert(
            id,
            Instance {
                package,
                state,
                engine,
                level,
                mute,
                solo,
                peak: 0.0,
                performance_enabled: false,
                modulation_controls,
                direct: true,
                hear: Hear::Processed,
                live_input: false,
                bypass: false,
                view: Box::default(),
            },
        );
    }
}

pub fn save_new(host: &Host, path: &Path) -> Result<(), Error> {
    publish(host, path, false)
}

/// Reserved rolling recovery slot; named checkpoints remain create-only.
/// Atomic publication is not a guarantee of persistence through power loss.
pub fn save_recovery(host: &Host, directory: &Path) -> Result<(), Error> {
    let path = directory.join(".rove-recovery");
    match fs::symlink_metadata(&path) {
        Ok(metadata) if !metadata.file_type().is_file() => return Err(Error::Format),
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(Error::Io(e)),
    }
    publish(host, &path, true)
}

pub fn load_recovery(registry: &Registry, store: &Store, directory: &Path) -> Result<Host, Error> {
    load(registry, store, &directory.join(".rove-recovery"))
}

fn publish(host: &Host, path: &Path, replace: bool) -> Result<(), Error> {
    let text = encode(host)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let id = TEMP.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".rove-host-{}-{id}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(Error::Io)?;
    let result = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| {
        if replace {
            fs::rename(&temp, path)
        } else {
            fs::hard_link(&temp, path)
        }
    });
    let _ = fs::remove_file(temp);
    result.map_err(Error::Io)
}

pub fn load(registry: &Registry, store: &Store, path: &Path) -> Result<Host, Error> {
    if !fs::symlink_metadata(path)
        .map_err(Error::Io)?
        .file_type()
        .is_file()
    {
        return Err(Error::Format);
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(Error::Io)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(Error::Io)?;
    if bytes.len() > MAX_BYTES {
        return Err(Error::Capacity);
    }
    decode(
        registry,
        store,
        std::str::from_utf8(&bytes).map_err(|_| Error::Format)?,
    )
}
