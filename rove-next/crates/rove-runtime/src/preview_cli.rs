//! Machine-readable, bounded protocol for the native preview harness.
use rove_runtime::{
    audition, cartridge_preset,
    cartridge_store::Store,
    launcher_view,
    registry::{Registry, State},
    resources,
};
use std::{fs::OpenOptions, io::Write, path::Path};

pub const USAGE: &str = "preview <catalog STORE | catalog-all STORE | describe STORE ID RELEASE | resources STORE ID RELEASE | ui STORE ID RELEASE | action STORE ID RELEASE ACTION [KEY=NORMALIZED ...] | save-preset STORE ID RELEASE PATH [KEY=NORMALIZED ...] | load-preset STORE ID RELEASE PATH | rack-describe STORE | rack-stream STORE | stream STORE ID RELEASE | render STORE ID RELEASE NOTE OUTPUT [KEY=NORMALIZED ...]>";

pub fn run(registry: &Registry, args: &[String]) -> Result<(), String> {
    let [command, root, rest @ ..] = args else {
        return Err(USAGE.to_owned());
    };
    let store = Store::open(Path::new(root)).map_err(|e| format!("{e:?}"))?;
    match (command.as_str(), rest) {
        ("catalog-all", []) => {
            for package in store.list(registry).map_err(|e| format!("{e:?}"))? {
                let tile = launcher_view::Tile::from(&package);
                println!(
                    "tile\t{}\t{}\t{}\t{:?}\t{}",
                    tile.id, tile.release, tile.title, tile.icon, tile.engine
                );
            }
        }
        ("catalog", []) => {
            for tile in launcher_view::home_tiles(&store, registry).map_err(|e| format!("{e:?}"))? {
                println!(
                    "tile\t{}\t{}\t{}\t{:?}\t{}",
                    tile.id, tile.release, tile.title, tile.icon, tile.engine
                );
            }
        }
        ("describe", [id, release]) => {
            let release = release.parse().map_err(|_| USAGE.to_owned())?;
            let cartridge = store
                .get(registry, id, release)
                .map_err(|e| format!("{e:?}"))?;
            let state = cartridge.launch();
            describe(&state);
        }
        ("resources", [id, release]) => {
            let cartridge = store
                .get(registry, id, release.parse().map_err(|_| USAGE.to_owned())?)
                .map_err(|e| format!("{e:?}"))?;
            let state = cartridge.launch();
            let caps = resources::capabilities(&cartridge).map_err(|e| format!("{e:?}"))?;
            let reservation = resources::account([&state]).map_err(|e| format!("{e:?}"))?;
            println!(
                "resources\t1\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                reservation.ram_bytes,
                resources::native_buffer_bytes(&state),
                reservation.instructions_per_frame,
                u8::from(caps.audio_input),
                u8::from(caps.audio_output),
                u8::from(caps.note_input),
                caps.signal_inputs,
                caps.signal_outputs,
                caps.controls,
                caps.actions,
            );
        }
        ("ui", [id, release]) => {
            let cartridge = store
                .get(registry, id, release.parse().map_err(|_| USAGE.to_owned())?)
                .map_err(|e| format!("{e:?}"))?;
            if let Some(ui) = cartridge.ui() {
                if let Some(theme) = ui.theme() {
                    println!("theme\t{}", theme.key());
                }
                for (key, widget) in ui.widgets() {
                    println!("widget\t{key}\t{}", widget.key());
                }
                for shape in ui.artwork() {
                    println!("art\t{}", shape.encode());
                }
                for page in ui.pages() {
                    println!("page\t{}\t{}", page.id, page.title);
                    for key in &page.controls {
                        println!("member\t{}\t{key}", page.id);
                    }
                }
                for action in ui.actions() {
                    println!("action\t{}\t{}", action.id, action.title);
                }
            }
        }
        ("action", [id, release, action, controls @ ..]) => {
            let cartridge = store
                .get(registry, id, release.parse().map_err(|_| USAGE.to_owned())?)
                .map_err(|e| format!("{e:?}"))?;
            let ui = cartridge.ui().ok_or("Cartridge has no actions")?;
            let values = parse_controls(controls)?;
            let state = cartridge_preset::from_controls(&cartridge, &values)
                .map_err(|e| format!("{e:?}"))?;
            let candidate = ui.execute(action, &state).map_err(|e| format!("{e:?}"))?;
            for c in launcher_view::controls(&candidate) {
                if state.get(c.id) != Some(c.value) {
                    println!("change\t{}\t{}", c.id, c.normalized);
                }
            }
        }
        ("save-preset", [id, release, path, controls @ ..]) => {
            let release = release.parse().map_err(|_| USAGE.to_owned())?;
            let cartridge = store
                .get(registry, id, release)
                .map_err(|e| format!("{e:?}"))?;
            let values = parse_controls(controls)?;
            let state = cartridge_preset::from_controls(&cartridge, &values)
                .map_err(|e| format!("{e:?}"))?;
            cartridge_preset::save_new(&cartridge, &state, Path::new(path))
                .map_err(|e| format!("{e:?}"))?;
            println!("saved");
        }
        ("load-preset", [id, release, path]) => {
            let release = release.parse().map_err(|_| USAGE.to_owned())?;
            let cartridge = store
                .get(registry, id, release)
                .map_err(|e| format!("{e:?}"))?;
            let state = cartridge_preset::load(registry, &cartridge, Path::new(path))
                .map_err(|e| format!("{e:?}"))?;
            describe(&state);
        }
        ("rack-describe", []) => {
            let project =
                rove_runtime::rack::project(registry, &store).map_err(|e| format!("{e:?}"))?;
            println!("domain\taudio");
            for (id, state) in project.instances() {
                for c in launcher_view::controls(state) {
                    if c.update == rove_sdk::app::Update::Live {
                        println!(
                            "control\t{id}.{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}",
                            c.id, c.label, c.unit, c.value, c.normalized, c.min, c.max, c.scale
                        );
                    }
                }
            }
        }
        ("rack-stream", []) => {
            let rack =
                rove_runtime::rack::Rack::new(registry, &store).map_err(|e| format!("{e:?}"))?;
            rove_runtime::stream::serve(rack, std::io::stdin().lock(), std::io::stdout().lock())
                .map_err(|e| format!("{e:?}"))?;
        }
        ("stream", [id, release]) => {
            let release = release.parse().map_err(|_| USAGE.to_owned())?;
            let stream = rove_runtime::stream::Stream::new(registry, &store, id, release)
                .map_err(|e| format!("{e:?}"))?;
            rove_runtime::stream::serve(stream, std::io::stdin().lock(), std::io::stdout().lock())
                .map_err(|e| format!("{e:?}"))?;
        }
        ("render", [id, release, note, output, controls @ ..]) => {
            let release = release.parse().map_err(|_| USAGE.to_owned())?;
            let note = note.parse().map_err(|_| USAGE.to_owned())?;
            let values = parse_controls(controls)?;
            let result = audition::render(registry, &store, id, release, note, &values)
                .map_err(|e| format!("{e:?}"))?;
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(output)
                .map_err(|e| e.to_string())?;
            result
                .audio
                .write_wav(&mut file)
                .and_then(|()| file.flush())
                .map_err(|e| e.to_string())?;
            let metrics = result.audio.metrics();
            println!(
                "result\t{}\t{}\t{}",
                if result.signal_only { "cv" } else { "audio" },
                metrics.peak,
                metrics.rms
            );
            for (lo, hi) in result.waveform {
                println!("point\t{lo}\t{hi}");
            }
        }
        _ => return Err(USAGE.to_owned()),
    }
    Ok(())
}

fn describe(state: &State) {
    println!(
        "domain\t{}",
        if state.signal_ports().is_some() {
            "cv"
        } else {
            "audio"
        }
    );
    for c in launcher_view::controls(state) {
        println!(
            "control\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}",
            c.id, c.label, c.unit, c.value, c.normalized, c.min, c.max, c.scale
        );
    }
}

fn parse_controls(controls: &[String]) -> Result<Vec<(&str, f32)>, String> {
    if controls.len() > 256 {
        return Err(USAGE.to_owned());
    }
    controls
        .iter()
        .map(|value| {
            let (key, normalized) = value.split_once('=').ok_or(USAGE.to_owned())?;
            Ok((
                key,
                normalized.parse::<f32>().map_err(|_| USAGE.to_owned())?,
            ))
        })
        .collect()
}
