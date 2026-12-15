//! Native preview entry points for the trusted Super Synth workspace.
use rove_runtime::{
    cartridge_store::Store,
    registry::Registry,
    stream,
    super_synth::{stream::Stream, Macro, MACROS},
};
use std::path::Path;

pub const USAGE: &str = "super <describe|stream> STORE | super slots | super <plaits-describe|plaits-stream> STORE SLOTS";

pub fn run(registry: &Registry, args: &[String]) -> Result<(), String> {
    use rove_runtime::super_synth::{plaits, plaits_stream};
    if matches!(args, [cmd] if cmd == "slots") {
        for (index, slot) in plaits::SLOTS.iter().enumerate() {
            let state = registry
                .defaults(slot.engine)
                .map_err(|e| format!("{e:?}"))?;
            println!(
                "slot\t{index}\t{}\t{}",
                slot.package,
                state.descriptor().name
            );
        }
        return Ok(());
    }
    if let [command, root, selection] = args {
        let store = Store::open(Path::new(root)).map_err(|e| format!("{e:?}"))?;
        let slots = plaits_stream::parse_slots(selection).map_err(|e| format!("{e:?}"))?;
        let session =
            plaits_stream::Session::new(registry, &store, &slots).map_err(|e| format!("{e:?}"))?;
        return match command.as_str() {
            "plaits-describe" => session.describe().map_err(|e| format!("{e:?}")),
            "plaits-stream" => {
                stream::serve(session, std::io::stdin().lock(), std::io::stdout().lock())
                    .map_err(|e| format!("{e:?}"))
            }
            _ => Err(USAGE.into()),
        };
    }
    let [command, root] = args else {
        return Err(USAGE.into());
    };
    let store = Store::open(Path::new(root)).map_err(|e| format!("{e:?}"))?;
    let session = Stream::new(registry, &store).map_err(|e| format!("{e:?}"))?;
    match command.as_str() {
        "describe" => {
            println!("domain\taudio");
            for input in session.inputs() {
                println!(
                    "control\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    input.id,
                    input.label,
                    input.unit,
                    input.value,
                    input.normalized,
                    input.min,
                    input.max,
                    if input.logarithmic {
                        "Logarithmic"
                    } else {
                        "Linear"
                    }
                );
            }
            for (index, control) in MACROS.into_iter().enumerate() {
                let key = format!("macro.{index}");
                let value = session
                    .workspace()
                    .macro_value(control)
                    .map_err(|e| format!("{e:?}"))?;
                println!(
                    "control\t{key}\t{}\tlinear\t{}\t{}\t0\t1\tLinear",
                    control.name(),
                    value.value,
                    value.value
                );
                if control == Macro::Master {
                    println!("macro-target\t{key}\tmaster.level");
                } else {
                    for &(id, target) in control.targets() {
                        println!("macro-target\t{key}\t{id}.{target}");
                    }
                }
            }
        }
        "stream" => stream::serve(session, std::io::stdin().lock(), std::io::stdout().lock())
            .map_err(|e| format!("{e:?}"))?,
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
