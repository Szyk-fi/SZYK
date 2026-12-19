mod arrangement_cli;
mod asset_cli;
mod audio_probe_cli;
mod author_cli;
mod cartridge_cli;
mod dsp_cli;
mod fm_cli;
mod host_cli;
mod media_cli;
mod patch_cli;
mod preview_cli;
mod sample_cli;
mod super_cli;
use rove_runtime::builtins;
use std::process::ExitCode;

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("device-profile") {
        if std::env::args().len() != 2 {
            eprintln!("Usage: rove-runtime device-profile");
            return ExitCode::FAILURE;
        }
        use rove_core::device as d;
        println!("ROVE-DEVICE 1");
        println!("soc={}", d::SOC);
        println!("arch={}", d::ARCH);
        println!("performance_cores={}", d::PERFORMANCE_CORES);
        println!("efficiency_cores={}", d::EFFICIENCY_CORES);
        println!("performance_max_mhz={}", d::PERFORMANCE_MAX_MHZ);
        println!("efficiency_max_mhz={}", d::EFFICIENCY_MAX_MHZ);
        println!("gpu={}", d::GPU);
        println!("ram_bytes={}", d::RAM_BYTES);
        println!("width={}", d::WIDTH);
        println!("height={}", d::HEIGHT);
        println!("fps={}", d::FPS);
        println!("audio_rate={}", d::AUDIO_RATE);
        println!("audio_frames={}", d::AUDIO_FRAMES);
        println!("audio_deadline_ns={}", d::AUDIO_DEADLINE_NS);
        println!("pads={}", d::PADS);
        println!("expansion_slots={}", d::EXPANSION_SLOTS);
        println!("gpu_lab_bytes={}", d::GPU_LAB_BYTES);
        return ExitCode::SUCCESS;
    }
    let mut registry = match builtins::registry() {
        Ok(registry) => registry,
        Err(error) => {
            eprintln!("Registry failed: {error:?}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(root) = std::env::var_os("ROVE_MEDIA_STORE") {
        let result = rove_runtime::media_store::MediaStore::open(std::path::Path::new(&root))
            .map_err(|e| format!("{e:?}"))
            .and_then(|store| registry.enable_media(store).map_err(|e| format!("{e:?}")));
        if let Err(error) = result {
            eprintln!("Media setup failed: {error}");
            return ExitCode::FAILURE;
        }
    }
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let Some((command, rest)) = args.split_first() {
        let result = match command.as_str() {
            "audio-probe" => audio_probe_cli::run(&registry, rest),
            "author" => author_cli::run(&registry, rest),
            "asset" => asset_cli::run(&registry, rest),
            "cartridge" => cartridge_cli::run(&registry, rest),
            "arrangement" => arrangement_cli::run(&registry, rest),
            "dsp" => dsp_cli::run(rest),
            "fm" => fm_cli::run(rest),
            "patch" => patch_cli::run(&registry, rest),
            "host" => host_cli::run(&registry, rest),
            "preview" => preview_cli::run(&registry, rest),
            "sample" => sample_cli::run(rest),
            "media" => media_cli::run(rest),
            "super" => super_cli::run(&registry, rest),
            _ => Err(format!(
                "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
                cartridge_cli::USAGE,
                preview_cli::USAGE,
                arrangement_cli::USAGE,
                author_cli::USAGE,
                host_cli::USAGE,
                dsp_cli::USAGE,
                audio_probe_cli::USAGE,
                sample_cli::USAGE,
                media_cli::USAGE,
                fm_cli::USAGE,
                super_cli::USAGE,
                asset_cli::USAGE,
                patch_cli::USAGE
            )),
        };
        return match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }
    let target = rove_sdk::TARGET;
    println!(
        "ROVE Next: {} Hz / {} frames / {:.3} ms deadline",
        target.sample_rate,
        target.max_frames,
        1000.0 * target.max_frames as f64 / target.sample_rate as f64
    );
    for descriptor in registry.descriptors() {
        println!(
            "{}: {} ({:?}, {} controls)",
            descriptor.id,
            descriptor.name,
            descriptor.category,
            descriptor.controls.len()
        );
    }
    println!("Headless native registry; hardware, UI and legacy migration pending.");
    ExitCode::SUCCESS
}
