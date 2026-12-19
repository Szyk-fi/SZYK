//! Saved Sets: the apps of a set, their settings, places and cables, as a
//! small line-based text file (one `.roveset` per set). Plain text so a set
//! can be read, diffed and shared, and so the device needs no new parser.
//!
//! ```text
//! ROVE-SET 1
//! name Night Drive
//! module 0 rove_fm_keys 1 340 40 1 1 0
//! value 0 brightness 0.55
//! audio 0 1
//! mod 2 0 timbre 0.5 out2
//! input 1
//! ```
//! Module lines are `index app release x y pads level mute`; cables name
//! modules by index; a mod cable may end with the modulator's output (the
//! first output when it is left out). Settings are normalized control values.
use crate::space::{Module, Rig, Space};
use rove_runtime::{
    app_host::{Host, Id},
    cartridge_store::Store,
    launcher_view,
    registry::Registry,
};
use std::path::{Path, PathBuf};

const MAGIC: &str = "ROVE-SET 1";
/// A set file is a few kilobytes; refuse anything far bigger before parsing.
const MAX_BYTES: u64 = 256 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetFile {
    pub name: String,
    pub modules: Vec<Module>,
    pub values: Vec<(usize, String, f32)>,
    pub audio: Vec<(usize, usize)>,
    /// (from, to, control, depth, output); an empty output is the first.
    pub mods: Vec<(usize, usize, String, f32, String)>,
    /// Modules that hear the device's audio input.
    pub inputs: Vec<usize>,
    /// Pedals switched off.
    pub bypassed: Vec<usize>,
    pub rigs: Vec<Rig>,
}

/// Where sets live: beside the cartridge store (`.../store` keeps its sets
/// in `.../sets`; any other store folder `x` in `x-sets`, so test stores in
/// one temp folder never share sets).
pub fn dir(store: &Path) -> PathBuf {
    match store.file_name().and_then(|n| n.to_str()) {
        Some("store") | None => store.with_file_name("sets"),
        Some(name) => store.with_file_name(format!("{name}-sets")),
    }
}

fn slug(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let s = s.trim_matches('_').to_string();
    if s.is_empty() {
        "set".into()
    } else {
        s
    }
}

pub fn path(store: &Path, name: &str) -> PathBuf {
    dir(store).join(format!("{}.roveset", slug(name)))
}

/// Capture the open set.
pub fn capture(space: &Space, host: &Host, name: &str) -> SetFile {
    let index = |id: Id| space.modules().iter().position(|m| m.id == id);
    let mut file = SetFile {
        name: name.to_string(),
        modules: space.modules().to_vec(),
        rigs: space.rigs().to_vec(),
        ..SetFile::default()
    };
    for (i, m) in space.modules().iter().enumerate() {
        if let Some(state) = host.state(m.id) {
            for c in launcher_view::controls(state) {
                file.values.push((i, c.id.to_string(), c.normalized));
            }
        }
    }
    file.audio = host
        .audio_patches()
        .filter_map(|(a, b)| Some((index(a)?, index(b)?)))
        .collect();
    file.mods = host
        .modulations()
        .iter()
        .filter_map(|r| {
            Some((
                index(r.from)?,
                index(r.to)?,
                r.control.to_string(),
                r.depth,
                r.output.to_string(),
            ))
        })
        .collect();
    file.inputs = host.live_inputs().filter_map(index).collect();
    file.bypassed = space
        .modules()
        .iter()
        .enumerate()
        .filter(|(_, m)| host.bypassed(m.id))
        .map(|(i, _)| i)
        .collect();
    file
}

pub fn encode(file: &SetFile) -> String {
    let mut out = format!("{MAGIC}\nname {}\n", file.name.replace('\n', " "));
    for r in &file.rigs {
        out += &format!(
            "rig {} {} {} {}\n",
            r.id,
            u8::from(r.patch),
            u8::from(r.single),
            r.name.replace('\n', " ")
        );
    }
    for (i, m) in file.modules.iter().enumerate() {
        out += &format!(
            "module {i} {} {} {:.0} {:.0} {} {:.3} {} {} {}\n",
            m.app,
            m.release,
            m.x,
            m.y,
            u8::from(m.pads),
            m.level,
            u8::from(m.mute),
            u8::from(m.solo),
            m.rig
        );
    }
    for (i, key, v) in &file.values {
        out += &format!("value {i} {key} {v:.4}\n");
    }
    for (a, b) in &file.audio {
        out += &format!("audio {a} {b}\n");
    }
    for (a, b, control, depth, output) in &file.mods {
        out += &format!("mod {a} {b} {control} {depth:.3} {output}\n");
    }
    for i in &file.inputs {
        out += &format!("input {i}\n");
    }
    for i in &file.bypassed {
        out += &format!("bypass {i}\n");
    }
    out
}

pub fn decode(text: &str) -> Result<SetFile, String> {
    let mut lines = text.lines();
    if lines.next() != Some(MAGIC) {
        return Err("not a ROVE set".into());
    }
    let mut file = SetFile::default();
    let bad = |line: &str| format!("bad set line: {line}");
    for line in lines {
        let f: Vec<&str> = line.split_whitespace().collect();
        let num = |i: usize| {
            f.get(i)
                .and_then(|v| v.parse::<f32>().ok())
                .ok_or_else(|| bad(line))
        };
        let idx = |i: usize| {
            f.get(i)
                .and_then(|v| v.parse::<usize>().ok())
                .ok_or_else(|| bad(line))
        };
        match f.first().copied() {
            Some("name") => file.name = line.get(5..).unwrap_or("").trim().to_string(),
            // Sets saved before rigs have 9 fields: their apps share one rig.
            Some("module") if f.len() == 9 || f.len() == 11 => file.modules.push(Module {
                id: 0,
                app: f[2].to_string(),
                release: f[3].parse().map_err(|_| bad(line))?,
                x: num(4)?,
                y: num(5)?,
                pads: f[6] == "1",
                level: num(7)?,
                mute: f[8] == "1",
                solo: f.get(9) == Some(&"1"),
                rig: if f.len() == 11 {
                    f[10].parse().map_err(|_| bad(line))?
                } else {
                    0
                },
            }),
            Some("rig") if f.len() >= 5 => {
                let name = f[4..].join(" ");
                file.rigs.push(Rig {
                    id: f[1].parse().map_err(|_| bad(line))?,
                    patch: f[2] == "1",
                    single: f[3] == "1",
                    name,
                });
            }
            Some("value") if f.len() == 4 => file.values.push((idx(1)?, f[2].to_string(), num(3)?)),
            Some("audio") if f.len() == 3 => file.audio.push((idx(1)?, idx(2)?)),
            Some("mod") if f.len() == 5 || f.len() == 6 => file.mods.push((
                idx(1)?,
                idx(2)?,
                f[3].to_string(),
                num(4)?,
                f.get(5).map_or(String::new(), |o| (*o).to_string()),
            )),
            Some("input") if f.len() == 2 => file.inputs.push(idx(1)?),
            Some("bypass") if f.len() == 2 => file.bypassed.push(idx(1)?),
            None => {}
            _ => return Err(bad(line)),
        }
    }
    Ok(file)
}

pub fn save(store: &Path, file: &SetFile) -> Result<PathBuf, String> {
    let path = path(store, &file.name);
    std::fs::create_dir_all(dir(store)).map_err(|e| format!("sets folder: {e}"))?;
    std::fs::write(&path, encode(file)).map_err(|e| format!("save set: {e}"))?;
    Ok(path)
}

/// Every saved set's name, sorted.
pub fn list(store: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir(store)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "roveset"))
        .filter_map(|p| read(&p).ok().map(|f| f.name))
        .collect();
    names.sort();
    names
}

fn read(path: &Path) -> Result<SetFile, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err("set file too large".into());
    }
    decode(&std::fs::read_to_string(path).map_err(|e| e.to_string())?)
}

/// Replace the open set with a saved one. Apps that fail to launch (not
/// installed any more) are skipped and named in the returned warning.
pub fn load(
    space: &mut Space,
    host: &mut Host,
    registry: &Registry,
    store: &Store,
    store_dir: &Path,
    name: &str,
) -> Result<(Option<String>, Vec<Option<Id>>), String> {
    let file = read(&path(store_dir, name))?;
    space.clear(host);
    // A set saved before rigs: all its apps in one rig named after the set.
    let rigs = if file.rigs.is_empty() {
        vec![Rig {
            id: 0,
            name: if file.name.is_empty() {
                "Rig 1".into()
            } else {
                file.name.clone()
            },
            patch: false,
            single: false,
        }]
    } else {
        file.rigs.clone()
    };
    let first = rigs[0].id;
    space.set_rigs(rigs);
    // Launch into a rig that exists, so no app makes a rig of its own;
    // `restore` then puts each app back in its saved rig.
    space.enter_rig(Some(first))?;
    let mut ids: Vec<Option<Id>> = Vec::with_capacity(file.modules.len());
    let mut missing = Vec::new();
    for m in &file.modules {
        match space.add(host, registry, store, &m.app, m.release) {
            Ok(id) => ids.push(Some(id)),
            Err(_) => {
                missing.push(m.app.clone());
                ids.push(None);
            }
        }
    }
    let id = |i: usize| ids.get(i).copied().flatten();
    // Adding a sound takes the pads, so places and pads are restored only
    // once every app is in.
    for (i, m) in file.modules.iter().enumerate() {
        if let Some(id) = id(i) {
            space.restore(host, id, m)?;
        }
    }
    for (i, key, v) in &file.values {
        if let Some(id) = id(*i) {
            let _ = host.set(registry, id, key, *v);
        }
    }
    for &(a, b) in &file.audio {
        if let (Some(a), Some(b)) = (id(a), id(b)) {
            let _ = space.link(host, a, b, None, None);
        }
    }
    for (a, b, control, depth, output) in &file.mods {
        if let (Some(a), Some(b)) = (id(*a), id(*b)) {
            let output = (!output.is_empty()).then_some(output.as_str());
            if space.link(host, a, b, Some(control), output).is_ok() {
                let _ = space.depth(host, b, control, *depth);
            }
        }
    }
    for &i in &file.inputs {
        if let Some(id) = id(i) {
            let _ = host.live_input(id, true);
        }
    }
    for &i in &file.bypassed {
        if let Some(id) = id(i) {
            let _ = host.bypass(id, true);
        }
    }
    let skipped = crate::clip_audio::load(host, &crate::clip_audio::folder(store_dir, name), id);
    space.enter_rig(None)?;
    let mut warnings = Vec::new();
    if !missing.is_empty() {
        warnings.push(format!("not installed: {}", missing.join(", ")));
    }
    if !skipped.is_empty() {
        warnings.push(format!("clips not loaded: {}", skipped.join(", ")));
    }
    Ok(((!warnings.is_empty()).then(|| warnings.join("; ")), ids))
}
