//! A small ZIP reader so a Neo Geo cartridge can sit in the ROM folder as one `.zip`.
//!
//! No new dependency: the central directory is parsed by hand and the deflate streams go through `flate2`, which the
//! project already uses for `.vgz`. Stored and deflated entries are supported; ZIP64, encryption and multi-disk
//! archives are not (a cartridge set is far below 4 GB). Entry names are flattened to their last path component so an
//! archive can never write outside the folder it is unpacked into.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// One file inside an archive.
#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    method: u16,
    csize: u64,
    size: u64,
    offset: u64,
}

fn u16_at(b: &[u8], p: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(p..p + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?))
}

/// Lists the files of an archive by reading only its end and its central directory.
pub fn list(f: &mut File) -> Option<Vec<Entry>> {
    let len = f.seek(SeekFrom::End(0)).ok()?;
    if len < 22 {
        return None;
    }
    let tail_len = len.min(22 + 65_535);
    f.seek(SeekFrom::Start(len - tail_len)).ok()?;
    let mut tail = vec![0u8; tail_len as usize];
    f.read_exact(&mut tail).ok()?;
    let eocd = (0..=tail.len() - 22).rev().find(|&i| tail[i..i + 4] == [0x50, 0x4b, 5, 6])?;
    let count = u16_at(&tail, eocd + 10)? as usize;
    let cd_size = u32_at(&tail, eocd + 12)? as u64;
    let cd_off = u32_at(&tail, eocd + 16)? as u64;
    if cd_off.checked_add(cd_size)? > len || cd_size > 64 << 20 {
        return None;
    }
    f.seek(SeekFrom::Start(cd_off)).ok()?;
    let mut cd = vec![0u8; cd_size as usize];
    f.read_exact(&mut cd).ok()?;
    let mut out = Vec::with_capacity(count);
    let mut p = 0usize;
    while p + 46 <= cd.len() && cd[p..p + 4] == [0x50, 0x4b, 1, 2] {
        let method = u16_at(&cd, p + 10)?;
        let csize = u32_at(&cd, p + 20)? as u64;
        let size = u32_at(&cd, p + 24)? as u64;
        let n = u16_at(&cd, p + 28)? as usize;
        let m = u16_at(&cd, p + 30)? as usize;
        let k = u16_at(&cd, p + 32)? as usize;
        let offset = u32_at(&cd, p + 42)? as u64;
        let name = String::from_utf8_lossy(cd.get(p + 46..p + 46 + n)?).into_owned();
        out.push(Entry { name, method, csize, size, offset });
        p += 46 + n + m + k;
    }
    Some(out)
}

/// True when the archive holds a file whose name ends with `suffix` (case-insensitive).
pub fn has_suffix(path: &Path, suffix: &str) -> bool {
    let Ok(mut f) = File::open(path) else { return false };
    list(&mut f).is_some_and(|v| v.iter().any(|e| e.name.to_ascii_lowercase().ends_with(suffix)))
}

/// The bytes of one entry.
pub fn read_entry(f: &mut File, e: &Entry) -> Option<Vec<u8>> {
    if e.size > 1 << 30 {
        return None;
    }
    f.seek(SeekFrom::Start(e.offset)).ok()?;
    let mut head = [0u8; 30];
    f.read_exact(&mut head).ok()?;
    if head[..4] != [0x50, 0x4b, 3, 4] {
        return None;
    }
    let skip = u16_at(&head, 26)? as u64 + u16_at(&head, 28)? as u64;
    f.seek(SeekFrom::Current(skip as i64)).ok()?;
    let mut raw = vec![0u8; e.csize as usize];
    f.read_exact(&mut raw).ok()?;
    let data = match e.method {
        0 => raw,
        8 => {
            let mut v = Vec::with_capacity(e.size as usize);
            flate2::read::DeflateDecoder::new(&raw[..]).take(e.size + 1).read_to_end(&mut v).ok()?;
            v
        }
        _ => return None,
    };
    (data.len() as u64 == e.size).then_some(data)
}

/// Unpacks every file of `zip` into `dest` (flattened). Returns how many files were written.
pub fn extract(zip: &Path, dest: &Path) -> std::io::Result<usize> {
    let bad = |m: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, m.to_string());
    let mut f = File::open(zip)?;
    let entries = list(&mut f).ok_or_else(|| bad("not a readable zip archive"))?;
    std::fs::create_dir_all(dest)?;
    let mut n = 0;
    for e in entries.iter().filter(|e| !e.name.ends_with('/')) {
        let base = e.name.rsplit(['/', '\\']).next().unwrap_or("");
        if base.is_empty() || base == "." || base == ".." {
            continue;
        }
        let data = read_entry(&mut f, e).ok_or_else(|| bad("a file in the archive is damaged or uses an unsupported method"))?;
        File::create(dest.join(base))?.write_all(&data)?;
        n += 1;
    }
    Ok(n)
}

/// A cartridge folder for `path`: the path itself when it is a folder, or the folder a `.zip` is unpacked into
/// (`.zipcache/<name>` beside the archive, redone when the archive is newer).
pub fn cartridge_dir(path: &Path) -> PathBuf {
    let is_zip = path.is_file() && path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if !is_zip {
        return path.to_path_buf();
    }
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("cart");
    let cache = path.parent().unwrap_or(Path::new(".")).join(".zipcache").join(stem);
    let stamp = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let fresh = cache.is_dir() && stamp(&cache) >= stamp(path) && std::fs::read_dir(&cache).is_ok_and(|mut d| d.next().is_some());
    if !fresh {
        let _ = std::fs::remove_dir_all(&cache);
        let _ = extract(path, &cache);
    }
    cache
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a zip by hand: one stored file and one deflated file.
    fn make_zip(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut cd = Vec::new();
        for (name, data, deflate) in files {
            let packed = if *deflate {
                let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                e.write_all(data).unwrap();
                e.finish().unwrap()
            } else {
                data.to_vec()
            };
            let method: u16 = if *deflate { 8 } else { 0 };
            let off = out.len() as u32;
            out.extend_from_slice(&[0x50, 0x4b, 3, 4, 20, 0, 0, 0]);
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&[0; 8]); // time, date, crc (not checked)
            out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&[0, 0]);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&packed);
            cd.extend_from_slice(&[0x50, 0x4b, 1, 2, 20, 0, 20, 0, 0, 0]);
            cd.extend_from_slice(&method.to_le_bytes());
            cd.extend_from_slice(&[0; 8]);
            cd.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(name.len() as u16).to_le_bytes());
            cd.extend_from_slice(&[0; 12]);
            cd.extend_from_slice(&off.to_le_bytes());
            cd.extend_from_slice(name.as_bytes());
        }
        let cd_off = out.len() as u32;
        out.extend_from_slice(&cd);
        out.extend_from_slice(&[0x50, 0x4b, 5, 6, 0, 0, 0, 0]);
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(cd.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out
    }

    #[test]
    fn a_zip_unpacks_stored_and_deflated_files_and_never_leaves_its_folder() {
        let dir = std::env::temp_dir().join(format!("portamax_zip_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let big: Vec<u8> = (0..5000u32).map(|i| (i % 7) as u8).collect();
        let zip = make_zip(&[("game/001-p1.rom", &big, true), ("../../evil.rom", b"x", false), ("c1.rom", b"abc", false)]);
        let path = dir.join("game.zip");
        std::fs::write(&path, zip).unwrap();
        assert!(has_suffix(&path, "p1.rom"));
        assert!(!has_suffix(&path, "m1.rom"));
        let cart = cartridge_dir(&path);
        assert_eq!(std::fs::read(cart.join("001-p1.rom")).unwrap(), big);
        assert_eq!(std::fs::read(cart.join("c1.rom")).unwrap(), b"abc");
        assert!(cart.join("evil.rom").exists(), "the name is flattened into the cartridge folder");
        assert!(!dir.parent().unwrap().join("evil.rom").exists());
        assert!(!has_suffix(&dir.join("missing.zip"), "p1.rom"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
