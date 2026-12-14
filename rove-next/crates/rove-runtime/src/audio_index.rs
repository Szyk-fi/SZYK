//! Rebuildable control-plane index. No audio or executable model data.
use crate::media_store::{self, MediaStore, MAX_ASSETS};
use rove_audio::analysis::{
    self,
    characterize::{self, Descriptor, Tag, DIMENSIONS, FEATURE_VERSION},
};
use rove_sdk::app::valid_id;
use std::collections::BTreeMap;

mod codec;

pub use codec::{load, publish, MAX_BYTES};

pub const MAX_UPDATE: usize = 32;
pub const MAX_RESULTS: usize = 64;

#[derive(Debug)]
pub enum Error {
    Format,
    Capacity,
    Identity,
    Missing,
    Media(media_store::Error),
    Io(std::io::Error),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    id: String,
    checksum: u64,
    descriptor: Option<Descriptor>,
    tags: Vec<Tag>,
}

impl Entry {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn checksum(&self) -> u64 {
        self.checksum
    }

    pub fn descriptor(&self) -> Option<&Descriptor> {
        self.descriptor.as_ref()
    }

    pub fn tags(&self) -> &[Tag] {
        &self.tags
    }
}

#[derive(Default)]
pub struct Index {
    entries: BTreeMap<String, Entry>,
}

#[derive(Debug, PartialEq)]
pub struct Match<'a> {
    pub entry: &'a Entry,
    pub distance: f64,
}

impl Index {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.values()
    }

    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.entries.get(id)
    }

    /// Build or refresh up to 32 entries transactionally. Reuse an existing
    /// descriptor only after resolving and validating the exact asset.
    pub fn update(
        &mut self,
        store: &MediaStore,
        requested: &[(&str, u64)],
    ) -> Result<usize, Error> {
        if requested.is_empty() || requested.len() > MAX_UPDATE {
            return Err(Error::Capacity);
        }
        let mut prepared = BTreeMap::new();
        let mut added = 0;
        for &(id, checksum) in requested {
            if !valid_id(id) || prepared.contains_key(id) {
                return Err(Error::Format);
            }
            if self.get(id).is_none() {
                added += 1;
            }
            if self.len() + added > MAX_ASSETS {
                return Err(Error::Capacity);
            }
            let sample = store.resolve(id, checksum).map_err(Error::Media)?;
            let entry = if let Some(old) = self.get(id).filter(|e| e.checksum == checksum) {
                old.clone()
            } else {
                let report = analysis::analyze(&sample).ok_or(Error::Format)?;
                Entry {
                    id: id.into(),
                    checksum,
                    descriptor: Descriptor::from_report(&report),
                    tags: characterize::tags(&report),
                }
            };
            prepared.insert(id.to_owned(), entry);
        }
        let count = prepared.len();
        self.entries.extend(prepared);
        Ok(count)
    }

    /// Remove entries explicitly. No deletion of source audio.
    pub fn remove(&mut self, id: &str) -> bool {
        self.entries.remove(id).is_some()
    }

    /// Rank cached descriptors only. The caller must verify media identities
    /// before presenting results or using a sample.
    pub fn rank(&self, id: &str, checksum: u64) -> Result<Vec<Match<'_>>, Error> {
        let query = self.get(id).ok_or(Error::Missing)?;
        if query.checksum != checksum {
            return Err(Error::Identity);
        }
        let descriptor = query.descriptor().ok_or(Error::Missing)?;
        let mut matches: Vec<_> = self
            .entries()
            .filter(|entry| entry.id != id)
            .filter_map(|entry| {
                Some(Match {
                    entry,
                    distance: descriptor.distance(entry.descriptor()?),
                })
            })
            .collect();
        matches.sort_by(|a, b| {
            a.distance
                .total_cmp(&b.distance)
                .then_with(|| a.entry.id.cmp(&b.entry.id))
        });
        Ok(matches)
    }

    pub fn tagged(&self, tag: Tag) -> impl Iterator<Item = &Entry> {
        self.entries()
            .filter(move |entry| entry.tags.contains(&tag))
    }

    pub fn encode(&self) -> Result<String, Error> {
        codec::encode(self)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        codec::decode(text)
    }
}

/// All tags in canonical serialization order.
const TAGS: [Tag; 9] = [
    Tag::Silent,
    Tag::Short,
    Tag::Sustained,
    Tag::Tonal,
    Tag::NoiseLike,
    Tag::BassHeavy,
    Tag::Bright,
    Tag::TransientRich,
    Tag::RegularPulse,
];

pub fn parse_tag(label: &str) -> Option<Tag> {
    TAGS.into_iter().find(|tag| tag.label() == label)
}
