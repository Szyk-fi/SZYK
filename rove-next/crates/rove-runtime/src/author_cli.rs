//! App Maker interface. No implicit installation or modification of OS state.
use rove_runtime::{author, cartridge_store::{read_package, Store}, registry::Registry};
use std::{fs::OpenOptions, io::Write, path::Path};

pub const USAGE: &str =
    "author <catalog | inspect SOURCE | check SOURCE | export SOURCE OUTPUT.roveapp | test PACKAGE.roveapp | deploy STORE PACKAGE.roveapp | audition SOURCE NOTE OUTPUT.wav>";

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
        [cmd, source] if cmd == "inspect" => {
            let source = author::read_source(Path::new(source)).map_err(|e| format!("{e:?}"))?;
            author::compile(registry, &source).map_err(|e| format!("{e:?}"))?;
            print!("{source}");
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
        [cmd, source, note, output] if cmd == "audition" => {
            let source = author::read_source(Path::new(source)).map_err(|e| format!("{e:?}"))?;
            let package = author::compile(registry, &source).map_err(|e| format!("{e:?}"))?;
            let note = note.parse::<u8>().map_err(|e| format!("{e:?}"))?;
            let rendered = rove_runtime::audition::render_package(registry, &package, note, &[])
                .map_err(|e| format!("{e:?}"))?;
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(output)
                .map_err(|e| e.to_string())?;
            rendered
                .audio
                .write_wav(&mut file)
                .and_then(|()| file.flush())
                .map_err(|e| e.to_string())?;
            println!(
                "domain\t{}",
                if rendered.signal_only { "cv" } else { "audio" }
            );
            for (lo, hi) in rendered.waveform {
                println!("point\t{lo}\t{hi}");
            }
        }
        [cmd, root, path] if cmd == "deploy" => {
            let package =
                read_package(registry, Path::new(path)).map_err(|e| format!("{e:?}"))?;
            let result = author::test(registry, &package).map_err(|e| format!("{e:?}"))?;
            let store = Store::open(Path::new(root)).map_err(|e| format!("{e:?}"))?;
            store
                .install(registry, &package)
                .map_err(|e| format!("{e:?}"))?;
            report(result);
            println!("installed\t{}\t{}", package.id(), package.release());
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
