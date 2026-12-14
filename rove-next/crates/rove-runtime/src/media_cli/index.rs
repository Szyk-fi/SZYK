//! Explicit offline index operations. Results are checked against media bytes.
use super::error;
use rove_runtime::{
    audio_index::{self, Entry, Index, MAX_RESULTS, MAX_UPDATE},
    media_store::MediaStore,
};
use std::path::Path;

pub const USAGE: &str = "media index <build STORE OUTPUT ID CHECKSUM ... | extend STORE INPUT OUTPUT ID CHECKSUM ... | remove INPUT OUTPUT ID | search STORE INDEX ID CHECKSUM LIMIT | tag STORE INDEX TAG LIMIT>";

fn limit(value: &str) -> Result<usize, String> {
    let n: usize = value.parse().map_err(error)?;
    if !(1..=MAX_RESULTS).contains(&n) {
        return Err("result limit must be 1..64".into());
    }
    Ok(n)
}

fn hash(value: &str) -> Result<u64, String> {
    u64::from_str_radix(value, 16).map_err(error)
}

fn pairs(args: &[String]) -> Result<Vec<(&str, u64)>, String> {
    if args.is_empty() || args.len() > MAX_UPDATE * 2 || !args.len().is_multiple_of(2) {
        return Err("expected 1..32 ID/checksum pairs".into());
    }
    args.as_chunks::<2>()
        .0
        .iter()
        .map(|[id, checksum]| Ok((id.as_str(), hash(checksum)?)))
        .collect()
}

fn update(store: &str, mut index: Index, output: &str, args: &[String]) -> Result<(), String> {
    let store = MediaStore::open(Path::new(store)).map_err(error)?;
    let count = index.update(&store, &pairs(args)?).map_err(error)?;
    audio_index::publish(&index, Path::new(output)).map_err(error)?;
    println!("index-ready\t{}\t{count}", index.len());
    Ok(())
}

fn current(store: &MediaStore, entry: &Entry) -> bool {
    store
        .inspect(entry.id())
        .is_ok_and(|asset| asset.checksum == entry.checksum())
}

pub(super) fn run(args: &[String]) -> Result<(), String> {
    match args {
        [cmd, root, output, rest @ ..] if cmd == "build" => {
            update(root, Index::default(), output, rest)?;
        }
        [cmd, root, input, output, rest @ ..] if cmd == "extend" => {
            let index = audio_index::load(Path::new(input)).map_err(error)?;
            update(root, index, output, rest)?;
        }
        [cmd, input, output, id] if cmd == "remove" => {
            let mut index = audio_index::load(Path::new(input)).map_err(error)?;
            if !index.remove(id) {
                return Err("missing index entry".into());
            }
            audio_index::publish(&index, Path::new(output)).map_err(error)?;
            println!("index-ready\t{}\t0", index.len());
        }
        [cmd, root, input, id, checksum, count] if cmd == "search" => {
            let count = limit(count)?;
            let hash = hash(checksum)?;
            let index = audio_index::load(Path::new(input)).map_err(error)?;
            let store = MediaStore::open(Path::new(root)).map_err(error)?;
            let query = index.get(id).ok_or("missing query")?;
            if query.checksum() != hash || !current(&store, query) {
                return Err("stale query identity".into());
            }
            let matches = index.rank(id, hash).map_err(error)?;
            println!("index-search1\t{id}\t{hash:016x}");
            let mut emitted = 0;
            let mut stale = 0;
            for m in matches {
                if emitted >= count {
                    break;
                }
                if !current(&store, m.entry) {
                    stale += 1;
                    continue;
                }
                println!(
                    "match\t{}\t{:016x}\t{}",
                    m.entry.id(),
                    m.entry.checksum(),
                    m.distance
                );
                emitted += 1;
            }
            println!("checked\t{emitted}\t{stale}");
        }
        [cmd, root, input, label, count] if cmd == "tag" => {
            let count = limit(count)?;
            let tag = audio_index::parse_tag(label).ok_or("unknown tag")?;
            let index = audio_index::load(Path::new(input)).map_err(error)?;
            let store = MediaStore::open(Path::new(root)).map_err(error)?;
            println!("index-tag1\t{label}");
            let mut emitted = 0;
            let mut stale = 0;
            for entry in index.tagged(tag) {
                if emitted >= count {
                    break;
                }
                if !current(&store, entry) {
                    stale += 1;
                    continue;
                }
                println!("match\t{}\t{:016x}", entry.id(), entry.checksum());
                emitted += 1;
            }
            println!("checked\t{emitted}\t{stale}");
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
