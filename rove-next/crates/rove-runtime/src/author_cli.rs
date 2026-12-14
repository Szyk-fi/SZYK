//! App Maker interface. No implicit installation or modification of OS state.
use rove_runtime::{author, cartridge_store::read_package, registry::Registry};
use std::path::Path;

pub const USAGE: &str =
    "author <catalog | check SOURCE | export SOURCE OUTPUT.roveapp | test PACKAGE.roveapp>";

fn report(r: author::Report) {
    println!(
        "tested\t{}\t{}\t{}\t{}\t{}",
        r.frames,
        if r.signal_only { "cv" } else { "audio" },
        r.peak,
        r.rms,
        r.action_count
    );
}

pub fn run(registry: &Registry, args: &[String]) -> Result<(), String> {
    match args {
        [cmd] if cmd == "catalog" => {
            for descriptor in registry.descriptors() {
                println!(
                    "engine\t{}\t{}\t{}",
                    descriptor.id, descriptor.version, descriptor.name
                );
                for c in descriptor.controls {
                    let p = c.parameter;
                    let normalized = p.normalized(p.default).map_err(|e| format!("{e:?}"))?;
                    println!(
                        "parameter\t{}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{:?}",
                        descriptor.id, p.id, c.name, c.update, normalized, p.min, p.max, p.scale
                    );
                }
            }
        }
        [cmd, source] if cmd == "check" => {
            let source = author::read_source(Path::new(source)).map_err(|e| format!("{e:?}"))?;
            let package = author::compile(registry, &source).map_err(|e| format!("{e:?}"))?;
            report(author::test(registry, &package).map_err(|e| format!("{e:?}"))?);
        }
        [cmd, source, output] if cmd == "export" => {
            let source = author::read_source(Path::new(source)).map_err(|e| format!("{e:?}"))?;
            report(
                author::export(registry, &source, Path::new(output))
                    .map_err(|e| format!("{e:?}"))?,
            );
        }
        [cmd, package] if cmd == "test" => {
            let package =
                read_package(registry, Path::new(package)).map_err(|e| format!("{e:?}"))?;
            report(author::test(registry, &package).map_err(|e| format!("{e:?}"))?);
        }
        _ => return Err(USAGE.to_owned()),
    }
    Ok(())
}
