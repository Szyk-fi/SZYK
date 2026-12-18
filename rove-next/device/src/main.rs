//! `rove-device`: the persistent host on a real audio device, with MIDI in and
//! the Slint shell. On a Mac this is the development target; on the RK3588
//! board the same binary runs on ALSA.
use rove_device::{
    catalog,
    worker::{Command, DeviceCounters, Options, Worker},
    RING_SAMPLES,
};
use std::{path::PathBuf, process::ExitCode, sync::Arc};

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
    input: String,
}

fn parse() -> Result<Args, String> {
    let mut args = Args {
        store: catalog::default_store(),
        apps: vec![("rove_analog".into(), 1), ("rove_fm_keys".into(), 1)],
        headless: !cfg!(feature = "ui"),
        screen_only: false,
        seconds: 0,
        no_audio: !cfg!(feature = "hardware"),
        input: "1".into(),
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
            "--input" => args.input = it.next().ok_or("--input needs 1, 1-2 or off")?,
            "--no-audio" => args.no_audio = true,
            "--seconds" => {
                args.seconds = it
                    .next()
                    .and_then(|s| s.parse().ok())
                    .ok_or("--seconds needs a number")?;
            }
            "--help" | "-h" => {
                println!(
                    "rove-device [--app ID[:RELEASE][,ID...]|none] [--store DIR] [--no-audio] [--input 1|1-2|off] [--screen-only] [--headless [--seconds N]]\n\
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
    // Live input (guitar, mic, line) when there is a device to take it from.
    // No input is not an error: the OS runs, apps just hear no input.
    #[allow(unused_mut)]
    let mut input_ring = None;
    #[allow(unused_mut)]
    let mut input_name = String::new();
    #[cfg(feature = "hardware")]
    let _input = if args.no_audio || args.input == "off" {
        None
    } else {
        let channels = rove_device::audio::InputChannels::parse(&args.input)
            .ok_or("--input needs 1, 1-2 (a channel or a pair) or off")?;
        let (input_producer, input_consumer) =
            rtrb::RingBuffer::new(rove_device::INPUT_RING_SAMPLES);
        match rove_device::audio::open_input(input_producer, channels, Arc::clone(&counters)) {
            Ok(input) => {
                input_name = format!("{} (input {})", input.device, args.input);
                input_ring = Some(input_consumer);
                Some(input)
            }
            Err(e) => {
                eprintln!("rove-device: no live input: {e}");
                None
            }
        }
    };
    let worker = Worker::spawn(
        Options {
            store: args.store.clone(),
            seed_from: Some(catalog::bundled_dir()),
            start_apps: args.apps.clone(),
        },
        producer,
        input_ring,
        Arc::clone(&counters),
    )?;
    worker.send(Command::InputDevice(input_name));

    // Either the real device, or a stand-in that keeps real-time pace.
    let mut _null = None;
    let mut device = String::new();
    #[cfg(feature = "hardware")]
    let mut _output = None;
    if args.no_audio {
        _null = Some(rove_device::null_output::NullOutput::start(
            consumer,
            Arc::clone(&counters),
        ));
        device.push_str("no audio device (timed stand-in)");
    } else {
        #[cfg(feature = "hardware")]
        {
            let output = rove_device::audio::open(consumer, Arc::clone(&counters))
                .map_err(|e| format!("{e} (run with --no-audio to test without a device)"))?;
            device = format!("{} ({} ch)", output.device, output.channels);
            _output = Some(output);
        }
    }
    #[cfg(feature = "hardware")]
    let _midi = {
        let midi = rove_device::midi::connect_all(&worker.sender());
        device.push_str(&format!(
            " · MIDI: {}",
            if midi.names.is_empty() {
                "none".to_string()
            } else {
                midi.names.join(", ")
            }
        ));
        midi
    };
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
        ui_run::run(worker, device, !args.screen_only)
    }
    #[cfg(not(feature = "ui"))]
    {
        let _ = device;
        worker.stop();
        Ok(())
    }
}
