//! Trusted CLI bridge for desktop asset editors. All output is create-only.
use rove_runtime::{asset_author, author, registry::Registry};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

mod fm;
mod terrain;
mod wave;

static NEXT: AtomicU64 = AtomicU64::new(0);

pub const USAGE: &str = "asset <wave ... | terrain ... | fm ... | speech OUTPUT WORD GAP [WORD GAP ...] | source ENGINE ID RELEASE TITLE ASSET OUTPUT | replace SOURCE RELEASE ASSET OUTPUT | export SOURCE OUTPUT.roveapp>";

fn error(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}

fn parse<T: std::str::FromStr>(text: &str) -> Result<T, String> {
    text.parse().map_err(|_| format!("invalid number: {text}"))
}

fn read(path: &str, max: usize) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path).map_err(error)?;
    if !meta.file_type().is_file() || meta.len() > max as u64 {
        return Err("invalid or oversized input file".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(error)?
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(error)?;
    if bytes.len() > max {
        return Err("oversized input".into());
    }
    Ok(bytes)
}

fn asset(path: &str) -> Result<String, String> {
    author::read_source(Path::new(path)).map_err(error)
}

fn write(path: &str, data: &[u8]) -> Result<(), String> {
    let path = Path::new(path);
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".rove-asset-{}-{serial}", std::process::id()));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)
        .map_err(error)?;
    let result = file.write_all(data).and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| fs::hard_link(&temp, path));
    let _ = fs::remove_file(temp);
    result.map_err(error)
}

fn publish(path: &str, text: Option<String>) -> Result<(), String> {
    let text = text.ok_or("invalid asset")?;
    write(path, text.as_bytes())
}

fn speech(output: &str, args: &[String]) -> Result<(), String> {
    if args.is_empty() || args.len() > 32 || !args.len().is_multiple_of(2) {
        return Err(USAGE.into());
    }
    let mut words = Vec::new();
    for pair in args.as_chunks::<2>().0 {
        words.push((read(&pair[0], 2048)?, parse::<u8>(&pair[1])?));
    }
    let refs: Vec<_> = words
        .iter()
        .map(|(bytes, gap)| (bytes.as_slice(), *gap))
        .collect();
    publish(output, rove_runtime::speech_word::encode_phrase(&refs))
}

pub fn run(registry: &Registry, args: &[String]) -> Result<(), String> {
    match args {
        [cmd, rest @ ..] if cmd == "wave" => wave::run(rest),
        [cmd, rest @ ..] if cmd == "terrain" => terrain::run(rest),
        [cmd, rest @ ..] if cmd == "fm" => fm::run(rest),
        [cmd, output, rest @ ..] if cmd == "speech" => speech(output, rest),
        [cmd, engine, id, release, title, input, output] if cmd == "source" => {
            let source =
                asset_author::source(registry, id, parse(release)?, title, engine, &asset(input)?)
                    .map_err(error)?;
            write(output, source.as_bytes())
        }
        [cmd, input, release, bank, output] if cmd == "replace" => {
            let source =
                asset_author::replace(registry, &asset(input)?, parse(release)?, &asset(bank)?)
                    .map_err(error)?;
            write(output, source.as_bytes())
        }
        [cmd, input, output] if cmd == "export" => {
            let report =
                author::export(registry, &asset(input)?, Path::new(output)).map_err(error)?;
            println!("tested\t{}\t{}\t{}", report.frames, report.peak, report.rms);
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}
