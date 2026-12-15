//! Non-destructive sample suggestions and explicit create-only slice export.
use super::error;
use rove_audio::{
    analysis::{self, beat_grid, slicing},
    reference_render::StereoRender,
};
use rove_runtime::media_store::MediaStore;
use std::{fs::OpenOptions, io::Write, path::Path};

pub(super) fn plan(root: &str, id: &str, hash: &str, minimum: &str) -> Result<(), String> {
    let hash = u64::from_str_radix(hash, 16).map_err(error)?;
    let store = MediaStore::open(Path::new(root)).map_err(error)?;
    let sample = store.resolve(id, hash).map_err(error)?;
    let report = analysis::analyze(&sample).ok_or("analysis unavailable")?;
    let regions =
        slicing::plan(&sample, &report, minimum.parse().map_err(error)?).map_err(error)?;
    println!(
        "slice-plan1\t{id}\t{hash:016x}\t{}\t{}\t{}",
        sample.rate(),
        sample.frames().len(),
        regions.len()
    );
    for (index, region) in regions.iter().enumerate() {
        println!("slice\t{index}\t{}\t{}", region.start, region.end);
        if let Some(root) = region.root {
            println!(
                "slice-root\t{index}\t{}\t{}\t{}",
                root.midi, root.correction_cents, root.periodicity
            );
        }
    }
    if let Some(grid) = beat_grid::estimate(&report) {
        println!(
            "grid\t{}\t{}\t{}\t{}",
            grid.bpm, grid.phase, grid.period_frames, grid.alignment
        );
        for frame in grid.beats {
            println!("beat\t{frame}");
        }
    }
    Ok(())
}

pub(super) fn export(
    root: &str,
    id: &str,
    hash: &str,
    start: &str,
    end: &str,
    output: &str,
) -> Result<(), String> {
    let hash = u64::from_str_radix(hash, 16).map_err(error)?;
    let store = MediaStore::open(Path::new(root)).map_err(error)?;
    let sample = store.resolve(id, hash).map_err(error)?;
    let start: usize = start.parse().map_err(error)?;
    let end: usize = end.parse().map_err(error)?;
    if start >= end || Path::new(output).extension().and_then(|v| v.to_str()) != Some("wav") {
        return Err("invalid slice range or destination extension".into());
    }
    let frames = sample
        .frames()
        .get(start..end)
        .ok_or("slice out of range")?;
    let (left, right) = frames.iter().map(|&[l, r]| (l, r)).unzip();
    let render = StereoRender::from_channels(sample.rate(), left, right).map_err(error)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .map_err(error)?;
    render
        .write_wav(&mut file)
        .and_then(|()| file.flush())
        .map_err(error)?;
    println!("slice-exported\t{id}\t{hash:016x}\t{start}\t{end}");
    Ok(())
}
