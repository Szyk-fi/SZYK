//! Explicit offline edits, followed by validation and create-only publication.
use rove_runtime::{
    arrangement::Arrangement,
    arrangement_file,
    cartridge_store::Store,
    launcher_view,
    patch::{CvPatch, ModPatch},
    project::Connection,
    rack::Rack,
    registry::Registry,
    stream,
};
use std::path::Path;

pub const USAGE: &str = "arrangement <catalog STORE | build STORE OUTPUT [OP ...] | edit STORE INPUT OUTPUT [OP ...] | describe STORE INPUT | stream STORE INPUT>";

fn fail(value: impl core::fmt::Debug) -> String {
    format!("{value:?}")
}

fn number<T: std::str::FromStr>(value: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("Invalid number: {value}"))
}

fn delay(value: &str) -> Result<bool, String> {
    match value {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err("Delay flag must be 0 or 1".to_owned()),
    }
}

fn apply(a: &mut Arrangement, registry: &Registry, store: &Store, op: &str) -> Result<(), String> {
    let fields: Vec<_> = op.split(':').collect();
    match fields.as_slice() {
        ["add", id, release] => {
            a.add(registry, store, id, number(release)?).map_err(fail)?;
            Ok(())
        }
        ["remove", id] => a.remove(number(id)?).map_err(fail),
        ["out", id] => a.set_output(number(id)?).map_err(fail),
        ["set", id, key, value] => a
            .set_control(number(id)?, key, number(value)?)
            .map_err(fail),
        [kind @ ("audio" | "un-audio"), from, to, delayed] => {
            let edge = Connection {
                from: number(from)?,
                to: number(to)?,
                delayed: delay(delayed)?,
            };
            if *kind == "audio" {
                a.connect_audio(edge)
            } else {
                a.disconnect_audio(edge)
            }
            .map_err(fail)
        }
        [kind @ ("cv" | "un-cv"), from, output, to, input, delayed] => {
            let patch = CvPatch {
                from: number(from)?,
                output: (*output).to_owned(),
                to: number(to)?,
                input: (*input).to_owned(),
                delayed: delay(delayed)?,
            };
            if *kind == "cv" {
                a.connect_cv(patch)
            } else {
                a.disconnect_cv(&patch)
            }
            .map_err(fail)
        }
        [kind @ ("mod" | "un-mod"), from, output, to, control, depth] => {
            let patch = ModPatch {
                from: number(from)?,
                output: (*output).to_owned(),
                to: number(to)?,
                control: (*control).to_owned(),
                depth: number(depth)?,
            };
            if *kind == "mod" {
                a.connect_modulation(patch)
            } else {
                a.disconnect_modulation(&patch)
            }
            .map_err(fail)
        }
        _ => Err(format!("Invalid edit: {op}")),
    }
}

fn describe(a: &Arrangement, registry: &Registry, store: &Store) -> Result<(), String> {
    println!("domain\taudio");
    for (&id, reference) in a.packages() {
        let package = store
            .get(registry, &reference.id, reference.release)
            .map_err(fail)?;
        let state = a.project().state(id).ok_or("Missing module")?;
        println!(
            "module\t{id}\t{}\t{}\t{}",
            reference.id,
            reference.release,
            package.title()
        );
        for c in launcher_view::controls(state) {
            if c.update == rove_sdk::app::Update::Live {
                println!(
                    "control\t{id}.{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}",
                    c.id, c.label, c.unit, c.value, c.normalized, c.min, c.max, c.scale
                );
            }
        }
    }
    for e in a.project().connections() {
        println!("audio\t{}\t{}\t{}", e.from, e.to, u8::from(e.delayed));
    }
    for p in a.project().cv_patches() {
        println!(
            "cv\t{}\t{}\t{}\t{}\t{}",
            p.from,
            p.output,
            p.to,
            p.input,
            u8::from(p.delayed)
        );
    }
    for p in a.project().modulation_patches() {
        println!(
            "mod\t{}\t{}\t{}\t{}\t{}",
            p.from, p.output, p.to, p.control, p.depth
        );
    }
    if let Some(id) = a.project().output() {
        println!("out\t{id}");
    }
    Ok(())
}

pub fn run(registry: &Registry, args: &[String]) -> Result<(), String> {
    let [command, root, rest @ ..] = args else {
        return Err(USAGE.to_owned());
    };
    let store = Store::open(Path::new(root)).map_err(fail)?;
    match (command.as_str(), rest) {
        ("catalog", []) => catalog(registry, &store)?,
        ("build", [output, ops @ ..]) => {
            let mut a = Arrangement::default();
            for op in ops {
                apply(&mut a, registry, &store, op)?;
            }
            arrangement_file::save_new(registry, &store, &a, Path::new(output)).map_err(fail)?;
        }
        ("edit", [input, output, ops @ ..]) => {
            let mut a = arrangement_file::load(registry, &store, Path::new(input)).map_err(fail)?;
            for op in ops {
                apply(&mut a, registry, &store, op)?;
            }
            arrangement_file::save_new(registry, &store, &a, Path::new(output)).map_err(fail)?;
        }
        ("describe", [input]) => {
            let a = arrangement_file::load(registry, &store, Path::new(input)).map_err(fail)?;
            describe(&a, registry, &store)?;
        }
        ("stream", [input]) => {
            let a = arrangement_file::load(registry, &store, Path::new(input)).map_err(fail)?;
            let rack = Rack::from_project(registry, a.project().clone()).map_err(fail)?;
            stream::serve(rack, std::io::stdin().lock(), std::io::stdout().lock()).map_err(fail)?;
        }
        _ => return Err(USAGE.to_owned()),
    }
    Ok(())
}

fn catalog(registry: &Registry, store: &Store) -> Result<(), String> {
    for package in store.list(registry).map_err(fail)? {
        let state = package.launch();
        let descriptor = state.descriptor();
        let signal = state.signal_ports();
        let audio_out = signal.is_none();
        println!(
            "package\t{}\t{}\t{}\t{}\t{}",
            package.id(),
            package.release(),
            package.title(),
            u8::from(audio_out),
            u8::from(descriptor.audio_input)
        );
        if let Some(ports) = signal {
            for (direction, ports) in [("in", ports.inputs), ("out", ports.outputs)] {
                for p in ports {
                    println!(
                        "port\t{}\t{}\t{direction}\t{}\t{:?}",
                        package.id(),
                        package.release(),
                        p.id,
                        p.kind
                    );
                }
            }
        } else {
            // Report opt-in modulation support, not all live controls.
            let processor = registry.instantiate(&state).map_err(fail)?;
            for c in descriptor.controls {
                if c.update == rove_sdk::app::Update::Live
                    && processor.supports_modulation(c.local_id)
                {
                    println!(
                        "mod-target\t{}\t{}\t{}",
                        package.id(),
                        package.release(),
                        c.parameter.id
                    );
                }
            }
        }
    }
    Ok(())
}
