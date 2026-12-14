//! Versioned, path-free sample-bank references and prepared player resolution.
use crate::media_store::{self, MediaStore};
use rove_audio::sample_player::{Mode, SamplePlayer, Zone, MAX_BANK_FRAMES, MAX_ZONES};
use rove_sdk::{app::valid_id, AudioConfig, Processor};

pub const MAX_MANIFEST_BYTES: usize = 8192;

#[derive(Debug)]
pub enum Error {
    Format,
    Capacity,
    InvalidBank,
    Media(media_store::Error),
}

#[derive(Clone, Debug)]
struct Binding {
    id: String,
    checksum: u64,
}

pub struct Bank {
    assets: Vec<Binding>,
    zones: Vec<Zone>,
}

fn number<T: std::str::FromStr>(text: &str) -> Result<T, Error> {
    text.parse().map_err(|_| Error::Format)
}

impl Bank {
    /// Text references asset IDs and expected checksums, never paths.
    /// Syntax is deliberately versioned and bounded before decoding.
    pub fn decode(text: &str) -> Result<Self, Error> {
        if text.len() > MAX_MANIFEST_BYTES {
            return Err(Error::Capacity);
        }
        let mut lines = text.lines();
        if lines.next() != Some("ROVE-SAMPLE-BANK 1") {
            return Err(Error::Format);
        }
        let mut assets: Vec<Binding> = Vec::new();
        let mut zones = Vec::new();
        let mut ended = false;
        for row in lines {
            if ended {
                return Err(Error::Format);
            }
            let fields: Vec<_> = row.split_ascii_whitespace().collect();
            match fields.as_slice() {
                ["asset", id, hash] if zones.is_empty() => {
                    if assets.len() >= MAX_ZONES {
                        return Err(Error::Capacity);
                    }
                    if !valid_id(id) || hash.len() != 16 || assets.iter().any(|a| a.id == *id) {
                        return Err(Error::Format);
                    }
                    assets.push(Binding {
                        id: (*id).into(),
                        checksum: u64::from_str_radix(hash, 16).map_err(|_| Error::Format)?,
                    });
                }
                ["zone", asset, root, low, high, vlo, vhi, cents, gain, pan, attack, release, mode, start, end] =>
                {
                    if zones.len() >= MAX_ZONES {
                        return Err(Error::Capacity);
                    }
                    let sample = assets
                        .iter()
                        .position(|a| a.id == *asset)
                        .ok_or(Error::Format)?;
                    let mode = match (*mode, *start, *end) {
                        ("gate", "0", "0") => Mode::Gate,
                        ("oneshot", "0", "0") => Mode::OneShot,
                        ("loop", start, end) => Mode::SustainLoop {
                            start: number(start)?,
                            end: number(end)?,
                        },
                        _ => return Err(Error::Format),
                    };
                    zones.push(Zone {
                        sample,
                        root: number(root)?,
                        low: number(low)?,
                        high: number(high)?,
                        velocity_low: number(vlo)?,
                        velocity_high: number(vhi)?,
                        cents: number(cents)?,
                        gain: number(gain)?,
                        pan: number(pan)?,
                        attack_ms: number(attack)?,
                        release_ms: number(release)?,
                        mode,
                    });
                }
                ["end"] => ended = true,
                _ => return Err(Error::Format),
            }
        }
        if !ended || assets.is_empty() || zones.is_empty() {
            return Err(Error::Format);
        }
        Ok(Self { assets, zones })
    }

    /// Only publish a prepared player if all referenced assets and zones validate.
    pub fn build(&self, store: &MediaStore) -> Result<SamplePlayer, Error> {
        let mut samples = Vec::with_capacity(self.assets.len());
        let mut total = 0;
        for asset in &self.assets {
            let sample = store
                .resolve(&asset.id, asset.checksum)
                .map_err(Error::Media)?;
            total += sample.frames().len();
            if total > MAX_BANK_FRAMES {
                return Err(Error::Capacity);
            }
            samples.push(sample);
        }
        SamplePlayer::new(samples, self.zones.clone()).ok_or(Error::InvalidBank)
    }

    pub fn prepare(&self, store: &MediaStore, config: AudioConfig) -> Result<SamplePlayer, Error> {
        let mut player = self.build(store)?;
        player.prepare(config).map_err(|_| Error::InvalidBank)?;
        Ok(player)
    }
}
