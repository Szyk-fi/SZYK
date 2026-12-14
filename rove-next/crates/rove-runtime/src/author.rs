//! App Maker's bounded source-to-cartridge compiler and independent audition.
use crate::{
    audition::{self, Audition},
    cartridge::{self, Cartridge, Icon, MAX_BYTES},
    cartridge_preset, cartridge_ui,
    registry::{Registry, RegistryError},
};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

const MAGIC: &str = "ROVE-AUTHOR 1";
static TEMP: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub enum Error {
    Format,
    TooLarge,
    Registry(RegistryError),
    Package(cartridge::Error),
    Controls(cartridge_preset::Error),
    Action(cartridge_ui::Error),
    Audition(audition::Error),
    InvalidOutput,
    Io(io::Error),
}

/// Identity, engine, normalized defaults, optional bounded DSP and UI.
/// All omitted defaults come from the trusted engine schema.
pub fn compile(registry: &Registry, source: &str) -> Result<Cartridge, Error> {
    if source.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    let mut lines = source.splitn(7, '\n');
    if lines.next() != Some(MAGIC) {
        return Err(Error::Format);
    }
    let mut field = |key| {
        lines
            .next()
            .and_then(|line| line.strip_prefix(key))
            .ok_or(Error::Format)
    };
    let id = field("id ")?;
    let release = field("release ")?.parse().map_err(|_| Error::Format)?;
    let title = field("title ")?;
    let icon = Icon::parse(field("icon ")?).ok_or(Error::Format)?;
    let engine = field("engine ")?;
    let body = lines.next().ok_or(Error::Format)?;
    let (defaults, ui) = if let Some(ui) = body.strip_prefix("ui\n") {
        ("", Some(ui))
    } else if let Some((defaults, ui)) = body.split_once("\nui\n") {
        (defaults, Some(ui))
    } else {
        (body, None)
    };
    let (defaults, bank) = if let Some(bank) = defaults.strip_prefix("bank\n") {
        ("", Some(bank))
    } else if let Some((defaults, bank)) = defaults.split_once("\nbank\n") {
        (defaults, Some(bank))
    } else {
        (defaults, None)
    };
    let (defaults, program) = if let Some(program) = defaults.strip_prefix("dsp\n") {
        ("", Some(program))
    } else if let Some((defaults, program)) = defaults.split_once("\ndsp\n") {
        (defaults, Some(program))
    } else {
        (defaults, None)
    };
    let mut controls = Vec::new();
    for line in defaults.lines() {
        let (key, value) = line
            .strip_prefix("default ")
            .and_then(|s| s.split_once('='))
            .ok_or(Error::Format)?;
        if controls.len() >= 256 {
            return Err(Error::TooLarge);
        }
        controls.push((key, value.parse::<f32>().map_err(|_| Error::Format)?));
    }
    let mut state = registry.defaults(engine).map_err(Error::Registry)?;
    if let Some(program) = program {
        state = state.with_program(program).map_err(Error::Registry)?;
    }
    if let Some(bank) = bank {
        state = state.with_bank(bank).map_err(Error::Registry)?;
    }
    let seed = Cartridge::new(id, release, title, icon, state).map_err(Error::Package)?;
    let state = cartridge_preset::from_controls(&seed, &controls).map_err(Error::Controls)?;
    let package = Cartridge::new(id, release, title, icon, state).map_err(Error::Package)?;
    let package = if let Some(ui) = ui {
        package.with_ui(ui).map_err(Error::Package)?
    } else {
        package
    };
    // Compile through the exact installer decoder, not a second package schema.
    Cartridge::decode(registry, &package.encode()).map_err(Error::Package)
}

#[derive(Clone, Copy, Debug)]
pub struct Report {
    pub frames: usize,
    pub signal_only: bool,
    pub peak: f32,
    pub rms: f64,
    pub action_count: usize,
}

fn check_output(audition: &Audition) -> Result<(), Error> {
    let (left, right) = audition.audio.channels();
    let metrics = audition.audio.metrics();
    if left.len() != 96000
        || right.len() != left.len()
        || !metrics.peak.is_finite()
        || metrics.peak > 0.95
        || !metrics.rms.is_finite()
        || audition.waveform.len() != audition::POINTS
        || !audition
            .waveform
            .iter()
            .all(|&(lo, hi)| lo.is_finite() && hi.is_finite() && lo <= hi)
        || (audition.signal_only && metrics.peak != 0.0)
    {
        return Err(Error::InvalidOutput);
    }
    Ok(())
}

/// Test a candidate with its own fresh processor. Exercise every declared
/// action on an independent factory-state copy and render its resulting state.
/// No real installation, audio device, or other application is accessed.
/// This checks the protected output, not raw DSP or hardware performance.
pub fn test(registry: &Registry, package: &Cartridge) -> Result<Report, Error> {
    let package = Cartridge::decode(registry, &package.encode()).map_err(Error::Package)?;
    let base = audition::render_package(registry, &package, 69, &[]).map_err(Error::Audition)?;
    check_output(&base)?;
    let mut action_count = 0;
    if let Some(ui) = package.ui() {
        for action in ui.actions() {
            let state = ui
                .execute(&action.id, &package.launch())
                .map_err(Error::Action)?;
            let candidate = Cartridge::new(
                package.id(),
                package.release(),
                package.title(),
                package.icon(),
                state,
            )
            .map_err(Error::Package)?;
            let result =
                audition::render_package(registry, &candidate, 69, &[]).map_err(Error::Audition)?;
            check_output(&result)?;
            action_count += 1;
        }
    }
    let metrics = base.audio.metrics();
    Ok(Report {
        frames: base.audio.channels().0.len(),
        signal_only: base.signal_only,
        peak: metrics.peak,
        rms: metrics.rms,
        action_count,
    })
}

pub fn read_source(path: &Path) -> Result<String, Error> {
    if !fs::symlink_metadata(path)
        .map_err(Error::Io)?
        .file_type()
        .is_file()
    {
        return Err(Error::Format);
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(Error::Io)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(Error::Io)?;
    if bytes.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    String::from_utf8(bytes).map_err(|_| Error::Format)
}

/// Export only after compilation and the independent audition gate pass.
/// Publication is create-only and does not install into any cartridge store.
pub fn export(registry: &Registry, source: &str, path: &Path) -> Result<Report, Error> {
    if path.extension().and_then(|s| s.to_str()) != Some("roveapp") {
        return Err(Error::Format);
    }
    let package = compile(registry, source)?;
    let report = test(registry, &package)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let id = TEMP.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".rove-author-{}-{id}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(Error::Io)?;
    let result = file
        .write_all(package.encode().as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| fs::hard_link(&temp, path));
    let _ = fs::remove_file(temp);
    result.map_err(Error::Io)?;
    Ok(report)
}
