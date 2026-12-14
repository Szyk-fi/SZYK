//! Trusted operator media catalog and independent bank validation.
use rove_audio::analysis;
mod index;
mod search;
mod slicing;
use rove_runtime::{
    media_store::{Asset, MediaStore},
    sample_bank::{Bank, MAX_MANIFEST_BYTES},
};
use rove_sdk::TARGET;
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

pub const USAGE: &str =
    "media <import STORE ID INPUT.wav | list STORE | waveform STORE ID CHECKSUM | analyze STORE ID CHECKSUM | similar STORE ID CHECKSUM (ID CHECKSUM)... | index ... | slice-plan STORE ID CHECKSUM MIN_MS | slice-export STORE ID CHECKSUM START END OUTPUT.wav | bank-check STORE BANK.rovebank>";

fn report(asset: Asset) {
    println!(
        "asset\t{}\t{:016x}\t{}\t{}\t{}",
        asset.id, asset.checksum, asset.bytes, asset.rate, asset.frames
    );
}

fn error(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}

pub fn run(args: &[String]) -> Result<(), String> {
    match args {
        [cmd, rest @ ..] if cmd == "index" => index::run(rest)?,
        [cmd, root, id, input] if cmd == "import" => {
            let store = MediaStore::open(Path::new(root)).map_err(error)?;
            report(store.import(id, Path::new(input)).map_err(error)?);
        }
        [cmd, root] if cmd == "list" => {
            let store = MediaStore::open(Path::new(root)).map_err(error)?;
            for asset in store.list().map_err(error)? {
                report(asset);
            }
        }
        [cmd, root, id, hash] if cmd == "waveform" => {
            let store = MediaStore::open(Path::new(root)).map_err(error)?;
            let checksum = u64::from_str_radix(hash, 16).map_err(error)?;
            let sample = store.resolve(id, checksum).map_err(error)?;
            let frames = sample.frames();
            let columns = frames.len().min(256);
            println!("waveform\t{}\t{}\t{}", sample.rate(), frames.len(), columns);
            for index in 0..columns {
                let start = index * frames.len() / columns;
                let end = (index + 1) * frames.len() / columns;
                let (lo, hi) = frames[start..end]
                    .iter()
                    .flatten()
                    .fold((0.0_f32, 0.0_f32), |(lo, hi), &v| (lo.min(v), hi.max(v)));
                println!("point\t{lo}\t{hi}");
            }
        }
        [cmd, root, id, hash] if cmd == "analyze" => {
            let store = MediaStore::open(Path::new(root)).map_err(error)?;
            let checksum = u64::from_str_radix(hash, 16).map_err(error)?;
            let sample = store.resolve(id, checksum).map_err(error)?;
            let report = analysis::analyze(&sample).ok_or("analysis unavailable")?;
            println!(
                "analysis1\t{id}\t{checksum:016x}\t{}\t{}",
                report.rate, report.frames
            );
            let f = report.features;
            println!("levels\t{}\t{}\t{}\t{}", f.peak, f.rms, f.dc[0], f.dc[1]);
            for (key, value) in [
                ("correlation", f.stereo_correlation),
                ("centroid", f.centroid_hz),
                ("bandwidth", f.bandwidth_hz),
                ("rolloff", f.rolloff_hz),
                ("flatness", f.flatness),
            ] {
                if let Some(v) = value {
                    println!("feature\t{key}\t{v}");
                }
            }
            if let Some(p) = report.pitch {
                println!("pitch\t{}\t{}\t{}", p.hz, p.midi, p.periodicity);
            }
            if let Some(t) = report.tempo {
                println!("tempo\t{}\t{}", t.bpm, t.regularity);
            }
            for (i, value) in report.chroma.into_iter().enumerate() {
                println!("chroma\t{i}\t{value}");
            }
            if let Some(key) = analysis::key::estimate(&report.chroma) {
                println!(
                    "key\t{}\t{:?}\t{}\t{}",
                    key.tonic, key.mode, key.score, key.margin
                );
            }
            for tag in analysis::characterize::tags(&report) {
                println!("tag\t{}", tag.label());
            }
            for frame in report.onsets {
                println!("onset\t{frame}");
            }
        }
        [cmd, root, id, hash, minimum] if cmd == "slice-plan" => {
            slicing::plan(root, id, hash, minimum)?;
        }
        [cmd, root, id, hash, start, end, output] if cmd == "slice-export" => {
            slicing::export(root, id, hash, start, end, output)?;
        }
        [cmd, root, id, hash, candidates @ ..] if cmd == "similar" => {
            search::run(root, id, hash, candidates)?;
        }
        [cmd, root, path] if cmd == "bank-check" => {
            if !fs::symlink_metadata(path)
                .map_err(error)?
                .file_type()
                .is_file()
            {
                return Err("not a regular bank manifest".into());
            }
            let mut text = String::new();
            File::open(path)
                .map_err(error)?
                .take(MAX_MANIFEST_BYTES as u64 + 1)
                .read_to_string(&mut text)
                .map_err(error)?;
            let bank = Bank::decode(&text).map_err(error)?;
            let store = MediaStore::open(Path::new(root)).map_err(error)?;
            let _player = bank.prepare(&store, TARGET).map_err(error)?;
            println!("bank-ready");
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
