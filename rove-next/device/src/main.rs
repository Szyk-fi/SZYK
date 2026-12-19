//! `rove-device`: the persistent host on a real audio device, with MIDI in and
//! the Slint shell. On a Mac this is the development target; on the RK3588
//! board the same binary runs on ALSA.
use rove_device::{
    catalog,
    control::{DeviceControl, NoDevices},
    footswitch,
    settings::Settings,
    worker::{Command, DeviceCounters, Options, Worker},
    RING_SAMPLES,
};
use std::{
    path::PathBuf,
    process::ExitCode,
    sync::{Arc, Mutex},
};

#[cfg(feature = "ui")]
mod ui;
#[cfg(feature = "ui")]
mod ui_run;

struct Args {
    store: PathBuf,
    apps: Vec<(String, u32)>,
    headless: bool,
    /// The device itself: the screen only, full size; the pads are real.
    screen_only: bool,
    seconds: u64,
    no_audio: bool,
    /// Input channels for live input ("1", "1-2"), or "off".
    /// Input channels from the command line; None = the saved setting.
    input: Option<String>,
    /// Start with a generated session of this many apps.
    session: Option<usize>,
    /// The studio on a monitor: "1080p" or "4k".
    studio: Option<String>,
    /// Only the studio window, no 7 inch screen.
    studio_only: bool,
}

fn parse() -> Result<Args, String> {
    let mut args = Args {
        store: catalog::default_store(),
        apps: vec![("rove_analog".into(), 1), ("rove_fm_keys".into(), 1)],
        headless: !cfg!(feature = "ui"),
        screen_only: false,
        seconds: 0,
        no_audio: !cfg!(feature = "hardware"),
        input: None,
        session: None,
        studio: None,
        studio_only: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--store" => args.store = it.next().ok_or("--store needs a folder")?.into(),
            "--app" => {
                let value = it.next().ok_or("--app needs ID[:RELEASE][,ID...]")?;
                args.apps.clear();
                for item in value.split(',').filter(|v| *v != "none" && !v.is_empty()) {
                    args.apps.push(match item.split_once(':') {
                        Some((id, r)) => (id.into(), r.parse().map_err(|_| "bad release")?),
                        None => (item.into(), 1),
                    });
                }
            }
            "--headless" => args.headless = true,
            "--screen-only" => args.screen_only = true,
            "--input" => {
                let value = it.next().ok_or("--input needs 1, 1-2 or off")?;
                args.input = Some(value);
            }
            "--no-audio" => args.no_audio = true,
            "--studio" | "--studio-only" => {
                args.studio_only = arg == "--studio-only";
                let value = it.next().ok_or("--studio needs 1080p or 4k")?;
                if !matches!(value.to_ascii_lowercase().as_str(), "1080p" | "4k") {
                    return Err("--studio needs 1080p or 4k".into());
                }
                args.studio = Some(value);
            }
            "--session" => {
                let n = it.next().ok_or("--session needs a number of apps")?;
                args.session = Some(n.parse().map_err(|_| "--session needs a number of apps")?);
            }
            "--seconds" => {
                args.seconds = it
                    .next()
                    .and_then(|s| s.parse().ok())
                    .ok_or("--seconds needs a number")?;
            }
            "--help" | "-h" => {
                println!(
                    "rove-device [--app ID[:RELEASE][,ID...]|none] [--store DIR] [--no-audio] [--input 1|1-2|off] [--session N] [--screen-only] [--studio|--studio-only 1080p|4k] [--headless [--seconds N]]\n\
                     Default Rack: rove_analog, rove_fm_keys. Store: {}",
                    catalog::default_store().display()
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(args)
}

fn main() -> ExitCode {
    // The shell is laid out in 960x540 logical px: at scale 2 that is the
    // 7 inch panel's 1920x1080, pixel for pixel, on the device and on any
    // desktop monitor. Set here, before any thread starts; an explicit
    // SLINT_SCALE_FACTOR still wins (1.5 fits a 2560 px wide monitor).
    #[cfg(feature = "ui")]
    if std::env::var_os("SLINT_SCALE_FACTOR").is_none() {
        std::env::set_var("SLINT_SCALE_FACTOR", "2");
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rove-device: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args = parse()?;
    let (producer, consumer) = rtrb::RingBuffer::new(RING_SAMPLES);
    let counters = Arc::new(DeviceCounters::default());
    let mut settings = Settings::load(&args.store);
    if let Some(channels) = &args.input {
        settings.channels = channels.clone();
    }
    let switches: footswitch::Shared = Arc::new(Mutex::new(settings.switches.clone()));
    let worker = Worker::spawn(
        Options {
            store: args.store.clone(),
            seed_from: Some(catalog::bundled_dir()),
            start_apps: args.apps.clone(),
        },
        producer,
        None,
        Arc::clone(&counters),
    )?;
    if let Some(n) = args.session {
        worker.send(rove_device::worker::Command::Session(n));
    }

    // Either the real devices, or a stand-in that keeps real-time pace.
    let mut _null = None;
    let mut device = String::new();
    #[allow(unused_mut)]
    let mut devices: Box<dyn DeviceControl> = Box::new(NoDevices);
    if args.no_audio {
        _null = Some(rove_device::null_output::NullOutput::start(
            consumer,
            Arc::clone(&counters),
        ));
        device.push_str("no audio device (timed stand-in)");
    } else {
        #[cfg(feature = "hardware")]
        {
            drop(consumer);
            let mut hw = rove_device::hardware::Devices::new(
                Arc::clone(&counters),
                worker.swaps(),
                worker.sender(),
            );
            // The saved device first; if it is gone, the system default.
            device = hw
                .set_output(&settings.output)
                .or_else(|e| {
                    eprintln!("rove-device: {e}; using the default output");
                    hw.set_output("")
                })
                .map_err(|e| format!("{e} (run with --no-audio to test without a device)"))?;
            // No input is not an error: the OS runs, apps just hear none.
            if let Err(e) = hw
                .set_input(&settings.input, &settings.channels)
                .or_else(|_| hw.set_input("", &settings.channels))
            {
                eprintln!("rove-device: no live input: {e}");
            }
            hw.midi = Some(rove_device::midi::start(
                worker.sender(),
                Arc::clone(&switches),
            ));
            devices = Box::new(hw);
        }
    }
    eprintln!("rove-device: {device}; store {}", args.store.display());

    if args.headless {
        // Headless: hold middle C for a moment so a board bring-up can hear
        // that audio works, then report the counters.
        worker.send(Command::NoteOn {
            key: 60,
            velocity: 100,
        });
        std::thread::sleep(std::time::Duration::from_millis(800));
        worker.send(Command::NoteOff { key: 60 });
        std::thread::sleep(std::time::Duration::from_secs(args.seconds.max(1)));
        let s = worker.snapshot();
        eprintln!(
            "blocks {} · underruns {} · late renders {} · worst render {} us{}",
            s.blocks,
            s.underruns,
            s.late_blocks,
            s.worst_render_us,
            s.error
                .map(|e| format!(" · last error: {e}"))
                .unwrap_or_default()
        );
        worker.stop();
        return Ok(());
    }

    #[cfg(feature = "ui")]
    {
        ui_run::run(ui_run::Setup {
            worker,
            device,
            show_pads: !args.screen_only,
            devices,
            switches,
            settings,
            store: args.store.clone(),
            studio: args.studio.as_deref().and_then(ui_run::Output::parse),
            studio_only: args.studio_only,
        })
    }
    #[cfg(not(feature = "ui"))]
    {
        let _ = (device, devices, settings, switches);
        worker.stop();
        Ok(())
    }
}
