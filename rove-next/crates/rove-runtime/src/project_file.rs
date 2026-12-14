//! Versioned project codec and control-side file storage.
use crate::{
    patch::{CvPatch, ModPatch},
    preset::{self, PresetError},
    project::{Connection, InstanceId, Project, ProjectError},
    registry::Registry,
};
use std::{
    fmt::Write as _,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

const MAGIC: &str = "ROVE-PROJECT 1";
const MAGIC_CV: &str = "ROVE-PROJECT 2";
const MAGIC_PROGRAM: &str = "ROVE-PROJECT 3";
pub const MAX_BYTES: usize = 9 * 1024 * 1024;
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub enum FileError {
    Format,
    TooLarge,
    Preset(PresetError),
    Project(ProjectError),
    Io(io::Error),
}

fn endpoint(id: Option<InstanceId>) -> String {
    id.map_or_else(|| "-".to_owned(), |id| id.to_string())
}

pub fn encode(project: &Project) -> Result<String, FileError> {
    let magic = if project
        .instances()
        .any(|(_, s)| s.program_source().is_some())
    {
        MAGIC_PROGRAM
    } else if project.instances().any(|(_, s)| s.signal_ports().is_some()) {
        MAGIC_CV
    } else {
        MAGIC
    };
    let mut text = format!(
        "{magic}\nnext {}\ninput {}\noutput {}\n",
        project.next_id(),
        endpoint(project.input()),
        endpoint(project.output())
    );
    for (id, state) in project.instances() {
        let _ = writeln!(text, "instance {id}");
        text.push_str(&preset::encode(state));
        text.push_str("end\n");
    }
    for edge in project.connections() {
        let delay = u8::from(edge.delayed);
        let _ = writeln!(text, "edge {} {} {delay}", edge.from, edge.to);
    }
    for patch in project.cv_patches() {
        let _ = writeln!(
            text,
            "cv {} {} {} {} {}",
            patch.from,
            patch.output,
            patch.to,
            patch.input,
            u8::from(patch.delayed)
        );
    }
    for patch in project.modulation_patches() {
        let _ = writeln!(
            text,
            "mod {} {} {} {} {}",
            patch.from, patch.output, patch.to, patch.control, patch.depth
        );
    }
    if text.len() > MAX_BYTES {
        return Err(FileError::TooLarge);
    }
    Ok(text)
}

fn number(text: &str) -> Result<InstanceId, FileError> {
    text.parse().map_err(|_| FileError::Format)
}

fn optional_id(text: &str) -> Result<Option<InstanceId>, FileError> {
    if text == "-" {
        Ok(None)
    } else {
        number(text).map(Some)
    }
}

/// Decode into a new project only. No caller-owned state is mutated.
pub fn decode(registry: &Registry, text: &str) -> Result<Project, FileError> {
    if text.len() > MAX_BYTES {
        return Err(FileError::TooLarge);
    }
    let mut lines = text.lines();
    let version = match lines.next() {
        Some(MAGIC) => 1,
        Some(MAGIC_CV) => 2,
        Some(MAGIC_PROGRAM) => 3,
        _ => return Err(FileError::Format),
    };
    let cv_version = version >= 2;
    let next = number(
        lines
            .next()
            .and_then(|l| l.strip_prefix("next "))
            .ok_or(FileError::Format)?,
    )?;
    let input = optional_id(
        lines
            .next()
            .and_then(|l| l.strip_prefix("input "))
            .ok_or(FileError::Format)?,
    )?;
    let output = optional_id(
        lines
            .next()
            .and_then(|l| l.strip_prefix("output "))
            .ok_or(FileError::Format)?,
    )?;
    let mut project = Project::restore_empty(next);
    let mut edges_started = false;
    while let Some(line) = lines.next() {
        if let Some(id) = line.strip_prefix("instance ") {
            if edges_started {
                return Err(FileError::Format);
            }
            let mut encoded = String::new();
            loop {
                let line = lines.next().ok_or(FileError::Format)?;
                if line == "end" {
                    break;
                }
                encoded.push_str(line);
                encoded.push('\n');
                if encoded.len() > 32768 {
                    return Err(FileError::TooLarge);
                }
            }
            let state = preset::decode(registry, &encoded).map_err(FileError::Preset)?;
            if (!cv_version && state.signal_ports().is_some())
                || (version < 3 && state.program_source().is_some())
            {
                return Err(FileError::Format);
            }
            project
                .restore_instance(number(id)?, state)
                .map_err(FileError::Project)?;
        } else if let Some(edge) = line.strip_prefix("edge ") {
            edges_started = true;
            let mut fields = edge.split(' ');
            let from = number(fields.next().ok_or(FileError::Format)?)?;
            let to = number(fields.next().ok_or(FileError::Format)?)?;
            let delayed = match fields.next() {
                Some("0") => false,
                Some("1") => true,
                _ => return Err(FileError::Format),
            };
            if fields.next().is_some() {
                return Err(FileError::Format);
            }
            project
                .connect(Connection { from, to, delayed })
                .map_err(FileError::Project)?;
        } else if cv_version && (line.starts_with("cv ") || line.starts_with("mod ")) {
            edges_started = true;
            parse_patch(&mut project, line)?;
        } else {
            return Err(FileError::Format);
        }
    }
    if version == 3
        && !project
            .instances()
            .any(|(_, s)| s.program_source().is_some())
    {
        return Err(FileError::Format);
    }
    project.set_input(input).map_err(FileError::Project)?;
    project.set_output(output).map_err(FileError::Project)?;
    Ok(project)
}

fn parse_patch(project: &mut Project, line: &str) -> Result<(), FileError> {
    let fields: Vec<_> = line.split(' ').collect();
    let [kind, from, output, to, target, value] = fields.as_slice() else {
        return Err(FileError::Format);
    };
    let from = number(from)?;
    let to = number(to)?;
    match *kind {
        "cv" => project.connect_cv(CvPatch {
            from,
            output: (*output).to_owned(),
            to,
            input: (*target).to_owned(),
            delayed: match *value {
                "0" => false,
                "1" => true,
                _ => return Err(FileError::Format),
            },
        }),
        "mod" => project.connect_modulation(ModPatch {
            from,
            output: (*output).to_owned(),
            to,
            control: (*target).to_owned(),
            depth: value.parse().map_err(|_| FileError::Format)?,
        }),
        _ => return Err(FileError::Format),
    }
    .map_err(FileError::Project)
}

/// Read at most MAX_BYTES + 1 bytes, even when the file is larger than advertised.
pub fn load(registry: &Registry, path: &Path) -> Result<Project, FileError> {
    let file = File::open(path).map_err(FileError::Io)?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(FileError::Io)?;
    if bytes.len() > MAX_BYTES {
        return Err(FileError::TooLarge);
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| FileError::Format)?;
    decode(registry, text)
}

/// Explicit save/replace of a chosen path. Write, flush and sync a unique file
/// in the same directory, then rename it over the destination. On Linux/macOS
/// the rename is atomic. Directory fsync/power-loss durability is not promised.
pub fn save_atomic(project: &Project, path: &Path) -> Result<(), FileError> {
    let text = encode(project)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".rove-project-{}-{id}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(FileError::Io)?;
    let result = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(FileError::Io)
}
