//! Explicit control-side package commands for the simulator and future OS launcher.
use rove_runtime::{
    cartridge_store::{read_package, Store},
    registry::Registry,
    resources,
};
use std::path::Path;

pub const USAGE: &str = "cartridge <list STORE | install STORE PACKAGE | inspect STORE ID RELEASE | capabilities STORE ID RELEASE | remove STORE ID RELEASE>";

pub fn run(registry: &Registry, args: &[String]) -> Result<(), String> {
    let [command, root, rest @ ..] = args else {
        return Err(USAGE.to_owned());
    };
    let store = Store::open(Path::new(root)).map_err(|e| format!("{e:?}"))?;
    match (command.as_str(), rest) {
        ("list", []) => {
            for package in store.list(registry).map_err(|e| format!("{e:?}"))? {
                println!(
                    "{}@{}: {} [{}]",
                    package.id(),
                    package.release(),
                    package.title(),
                    package.engine()
                );
            }
        }
        ("install", [path]) => {
            let package = read_package(registry, Path::new(path)).map_err(|e| format!("{e:?}"))?;
            store
                .install(registry, &package)
                .map_err(|e| format!("{e:?}"))?;
            println!("Installed {}@{}", package.id(), package.release());
        }
        ("inspect", [id, release]) => {
            let release = release.parse().map_err(|_| USAGE.to_owned())?;
            let package = store
                .get(registry, id, release)
                .map_err(|e| format!("{e:?}"))?;
            print!("{}", package.encode());
        }
        ("capabilities", [id, release]) => {
            let release = release.parse().map_err(|_| USAGE.to_owned())?;
            let package = store
                .get(registry, id, release)
                .map_err(|e| format!("{e:?}"))?;
            let c = resources::capabilities(&package).map_err(|e| format!("{e:?}"))?;
            println!(
                "mode {}\naudio-input {}\naudio-output {}\nnote-input {}\nsignal-inputs {}\nsignal-outputs {}\ncontrols {}\nactions {}\nprogram-instructions {}\nfilesystem false\nnetwork false\nprocess false\nnative-code false",
                if c.interpreted {
                    "interpreted"
                } else {
                    "trusted-builtin"
                },
                c.audio_input,
                c.audio_output,
                c.note_input,
                c.signal_inputs,
                c.signal_outputs,
                c.controls,
                c.actions,
                c.program_instructions
            );
        }
        ("remove", [id, release]) => {
            let release = release.parse().map_err(|_| USAGE.to_owned())?;
            store
                .remove(registry, id, release)
                .map_err(|e| format!("{e:?}"))?;
            println!("Removed {id}@{release}");
        }
        _ => return Err(USAGE.to_owned()),
    }
    Ok(())
}
