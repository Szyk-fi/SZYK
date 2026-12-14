use rove_runtime::builtins;
use std::process::ExitCode;

fn main() -> ExitCode {
    let target = rove_sdk::TARGET;
    println!(
        "ROVE Next: {} Hz / {} frames / {:.3} ms deadline",
        target.sample_rate,
        target.max_frames,
        1000.0 * target.max_frames as f64 / target.sample_rate as f64
    );
    let registry = match builtins::registry() {
        Ok(registry) => registry,
        Err(error) => {
            eprintln!("Registry failed: {error:?}");
            return ExitCode::FAILURE;
        }
    };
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
