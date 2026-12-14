//! Strict versioned text codec and create-only snapshot publication.
use super::{
    parse_tag, Descriptor, Entry, Error, Index, Tag, DIMENSIONS, FEATURE_VERSION, MAX_ASSETS,
};
use rove_sdk::app::valid_id;
use std::{
    fmt::Write as _,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

pub const MAX_BYTES: usize = 1024 * 1024;
static SERIAL: AtomicU64 = AtomicU64::new(0);

pub(super) fn encode(index: &Index) -> Result<String, Error> {
    let mut text = format!("ROVE-AUDIO-INDEX 1 {FEATURE_VERSION}\n");
    for entry in index.entries() {
        let _ = write!(text, "{}\t{:016x}\t", entry.id, entry.checksum);
        if entry.tags.is_empty() {
            text.push('-');
        } else {
            for (i, tag) in entry.tags.iter().enumerate() {
                if i != 0 {
                    text.push(',');
                }
                text.push_str(tag.label());
            }
        }
        text.push('\t');
        if let Some(descriptor) = entry.descriptor() {
            for (i, value) in descriptor.values().iter().enumerate() {
                if i != 0 {
                    text.push(',');
                }
                // Encode IEEE bits, preserving the descriptor exactly.
                let _ = write!(text, "{:016x}", value.to_bits());
            }
        } else {
            text.push('-');
        }
        text.push('\n');
    }
    text.push_str("end\n");
    if text.len() > MAX_BYTES {
        return Err(Error::Capacity);
    }
    Ok(text)
}

fn hex(text: &str) -> Result<u64, Error> {
    if text.len() != 16 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Format);
    }
    u64::from_str_radix(text, 16).map_err(|_| Error::Format)
}

fn tags(text: &str) -> Result<Vec<Tag>, Error> {
    let mut result = Vec::new();
    if text != "-" {
        for label in text.split(',') {
            let tag = parse_tag(label).ok_or(Error::Format)?;
            if result.contains(&tag) {
                return Err(Error::Format);
            }
            result.push(tag);
        }
    }
    if result.contains(&Tag::Silent) && result.len() != 1 {
        return Err(Error::Format);
    }
    Ok(result)
}

fn descriptor(text: &str) -> Result<Option<Descriptor>, Error> {
    if text == "-" {
        return Ok(None);
    }
    let mut values = [0.0; DIMENSIONS];
    let mut fields = text.split(',');
    for value in &mut values {
        *value = f64::from_bits(hex(fields.next().ok_or(Error::Format)?)?);
    }
    if fields.next().is_some() {
        return Err(Error::Format);
    }
    Descriptor::new(values).map(Some).ok_or(Error::Format)
}

pub(super) fn decode(text: &str) -> Result<Index, Error> {
    if text.len() > MAX_BYTES {
        return Err(Error::Capacity);
    }
    let mut lines = text.lines();
    let header = format!("ROVE-AUDIO-INDEX 1 {FEATURE_VERSION}");
    if lines.next() != Some(header.as_str()) {
        return Err(Error::Format);
    }
    let mut index = Index::default();
    while let Some(line) = lines.next() {
        if line == "end" {
            return if lines.next().is_none() {
                Ok(index)
            } else {
                Err(Error::Format)
            };
        }
        if index.len() >= MAX_ASSETS {
            return Err(Error::Capacity);
        }
        let mut fields = line.split('\t');
        let id = fields.next().ok_or(Error::Format)?;
        if !valid_id(id) || index.get(id).is_some() {
            return Err(Error::Format);
        }
        let checksum = hex(fields.next().ok_or(Error::Format)?)?;
        let tags = tags(fields.next().ok_or(Error::Format)?)?;
        let descriptor = descriptor(fields.next().ok_or(Error::Format)?)?;
        if fields.next().is_some() || (tags.contains(&Tag::Silent) && descriptor.is_some()) {
            return Err(Error::Format);
        }
        index.entries.insert(
            id.to_owned(),
            Entry {
                id: id.to_owned(),
                checksum,
                descriptor,
                tags,
            },
        );
    }
    Err(Error::Format)
}

pub fn load(path: &Path) -> Result<Index, Error> {
    let meta = fs::symlink_metadata(path).map_err(Error::Io)?;
    if !meta.file_type().is_file() {
        return Err(Error::Format);
    }
    if meta.len() > MAX_BYTES as u64 {
        return Err(Error::Capacity);
    }
    let mut text = String::new();
    File::open(path)
        .map_err(Error::Io)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_string(&mut text)
        .map_err(Error::Io)?;
    decode(&text)
}

/// Write a complete immutable snapshot. The caller chooses a new destination
/// for every update; the previous index is not removed or overwritten.
pub fn publish(index: &Index, path: &Path) -> Result<(), Error> {
    let text = encode(index)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".audio-index-{}-{serial}", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(Error::Io)?;
    let result = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| fs::hard_link(&temp, path));
    let _ = fs::remove_file(temp);
    result.map_err(Error::Io)
}
