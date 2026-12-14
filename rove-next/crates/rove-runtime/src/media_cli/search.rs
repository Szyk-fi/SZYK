//! Bounded explicit-candidate search, not an automatic full-library scan.
use super::error;
use rove_audio::analysis::{self, characterize::Descriptor};
use rove_runtime::media_store::MediaStore;
use std::{collections::BTreeSet, path::Path};

const MAX_CANDIDATES: usize = 16;

fn descriptor(store: &MediaStore, id: &str, hash: u64) -> Result<Option<Descriptor>, String> {
    let sample = store.resolve(id, hash).map_err(error)?;
    let report = analysis::analyze(&sample).ok_or("analysis unavailable")?;
    Ok(Descriptor::from_report(&report))
}

pub(super) fn run(root: &str, id: &str, hash: &str, candidates: &[String]) -> Result<(), String> {
    if candidates.is_empty()
        || candidates.len() > MAX_CANDIDATES * 2
        || !candidates.len().is_multiple_of(2)
    {
        return Err("expected 1 to 16 candidate ID/checksum pairs".into());
    }
    let hash = u64::from_str_radix(hash, 16).map_err(error)?;
    let store = MediaStore::open(Path::new(root)).map_err(error)?;
    let query = descriptor(&store, id, hash)?.ok_or("query has no usable descriptor")?;
    let mut seen = BTreeSet::new();
    let mut matches = Vec::new();
    let mut skipped = Vec::new();
    for [candidate, checksum] in candidates.as_chunks::<2>().0 {
        let checksum = u64::from_str_radix(checksum, 16).map_err(error)?;
        if candidate == id || !seen.insert(candidate.as_str()) {
            return Err("query or duplicate candidate ID".into());
        }
        if let Some(value) = descriptor(&store, candidate, checksum)? {
            matches.push((query.distance(&value), candidate, checksum));
        } else {
            skipped.push((candidate, checksum));
        }
    }
    matches.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(b.1)));
    println!("similar1\t{id}\t{hash:016x}");
    for (distance, candidate, checksum) in matches {
        println!("match\t{candidate}\t{checksum:016x}\t{distance}");
    }
    for (candidate, checksum) in skipped {
        println!("skip\t{candidate}\t{checksum:016x}\tno-descriptor");
    }
    Ok(())
}
