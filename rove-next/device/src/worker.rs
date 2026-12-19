//! Render worker: the only owner of the persistent host on the device.
pub use crate::handle::WorkerHandle;
pub use crate::messages::*;
use crate::{afterimage, catalog, BLOCK};
use rove_runtime::{
    app_host::{Host, Id},
    builtins,
    cartridge_store::Store,
    launcher_view::Orientation,
    mobile_shell::Shell,
    registry::Registry,
};
use rove_sdk::midi::NoteEvent;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// 128 frames at 48 kHz.
const DEADLINE: Duration = Duration::from_micros(2_667);

pub struct Options {
    pub store: PathBuf,
    pub seed_from: Option<PathBuf>,
    /// Launched and focused at start, e.g. ("rove_analog", 1).
    pub start_app: Option<(String, u32)>,
}

pub struct Worker {
    registry: Registry,
    store: Store,
    host: Host,
    shell: Shell,
    held: [Option<Id>; 128],
    afterimage: afterimage::Session,
    snapshot: Snapshot,
    error: Option<String>,
}

impl Worker {
    pub fn new(options: &Options) -> Result<Self, String> {
        let registry = builtins::registry().map_err(|e| format!("registry: {e:?}"))?;
        let store = Store::open(&options.store).map_err(|e| format!("store: {e:?}"))?;
        let mut error = None;
        if let Some(from) = &options.seed_from {
            match catalog::seed(&registry, &store, from) {
                Ok(seeded) if !seeded.rejected.is_empty() => {
                    error = Some(format!(
                        "rejected cartridges: {}",
                        seeded.rejected.join(", ")
                    ));
                }
                Ok(_) => {}
                Err(e) => error = Some(format!("cartridges: {e}")),
            }
        }
        let host = Host::new().map_err(|e| format!("host: {e:?}"))?;
        let mut worker = Self {
            registry,
            store,
            host,
            shell: Shell::new(Orientation::Landscape),
            held: [None; 128],
            afterimage: afterimage::Session::new(&options.store.join("afterimage-user"))?,
            snapshot: Snapshot::default(),
            error,
        };
        worker.snapshot.catalog = worker.catalog();
        if let Some((id, release)) = &options.start_app {
            worker.apply(Command::Launch {
                id: id.clone(),
                release: *release,
            });
        }
        Ok(worker)
    }

    fn catalog(&self) -> Vec<Tile> {
        self.store
            .list(&self.registry)
            .map(|packages| {
                packages
                    .iter()
                    .map(|p| Tile {
                        id: p.id().to_string(),
                        release: p.release(),
                        title: p.title().to_string(),
                        icon: format!("{:?}", p.icon()).to_lowercase(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn release_held(&mut self, only: Option<Id>) {
        for key in 0..128u8 {
            let slot = &mut self.held[usize::from(key)];
            if let Some(id) = *slot {
                if only.is_none_or(|o| o == id) {
                    let _ = self.host.note(id, NoteEvent::Off { channel: 0, key });
                    *slot = None;
                }
            }
        }
    }

    /// Apply one command. Errors are kept for the UI rather than stopping audio.
    pub fn apply(&mut self, command: Command) -> bool {
        let r = &self.registry;
        let result: Result<(), String> = match command {
            Command::Quit => return false,
            Command::Launch { id, release } => self
                .host
                .launch(r, &self.store, &id, release)
                .map(|_| ())
                .map_err(|e| format!("launch {id}: {e:?}")),
            Command::Show(id) => self
                .shell
                .show(&mut self.host, id)
                .map_err(|e| format!("{e:?}")),
            Command::Home => {
                self.shell.home(&mut self.host);
                Ok(())
            }
            Command::Close(id) => {
                self.release_held(Some(id));
                self.host.close(id).map_err(|e| format!("{e:?}"))
            }
            Command::Control { slot, value } => self
                .shell
                .snapshot(&self.host)
                .and_then(|v| {
                    self.shell
                        .control(&mut self.host, r, v.generation, slot, value.clamp(0.0, 1.0))
                })
                .map_err(|e| format!("{e:?}")),
            Command::Page(index) => self
                .shell
                .snapshot(&self.host)
                .and_then(|v| self.shell.page(&self.host, v.generation, index))
                .map_err(|e| format!("{e:?}")),
            Command::Bank(index) => self
                .shell
                .snapshot(&self.host)
                .and_then(|v| self.shell.bank(&self.host, v.generation, index))
                .map_err(|e| format!("{e:?}")),
            Command::Action(action) => self
                .shell
                .snapshot(&self.host)
                .and_then(|v| self.shell.action(&mut self.host, r, v.generation, &action))
                .map_err(|e| format!("{e:?}")),
            Command::Afterimage(command) => self.afterimage.command(&mut self.host, r, command),
            Command::EffectPad { index, pressed } => self.afterimage.pad(&mut self.host, index, pressed),
            Command::MidiCc { channel, number, value, time_us } =>
                self.afterimage.cc(&mut self.host, r, channel, number, value, time_us),
            Command::MidiProgram { channel, program } =>
                self.afterimage.program(&mut self.host, r, channel, program),
            Command::MidiRealtime { status, time_us } =>
                self.afterimage.realtime(&mut self.host, status, time_us),
            Command::NoteOn { key, velocity } => match self.host.focus() {
                Some(id) if self.host.is_afterimage(id) => {
                    if (36..=51).contains(&key) && velocity > 0 {
                        self.afterimage.pad(&mut self.host, key - 36, true)
                    } else {
                        Ok(())
                    }
                }
                Some(id) if key < 128 && velocity > 0 => {
                    // A retrigger on another app releases the old owner first.
                    if let Some(old) = self.held[usize::from(key)].take() {
                        let _ = self.host.note(old, NoteEvent::Off { channel: 0, key });
                    }
                    let event = NoteEvent::On {
                        channel: 0,
                        key,
                        velocity: velocity.min(127),
                    };
                    let outcome = self.host.note(id, event);
                    if outcome.is_ok() {
                        self.held[usize::from(key)] = Some(id);
                    }
                    outcome.map_err(|e| format!("note: {e:?}"))
                }
                _ => Ok(()),
            },
            Command::NoteOff { key } => {
                if key == 48 {
                    let _ = self.afterimage.release_burst(&mut self.host);
                }
                // Release goes to whichever app took the note on, even if
                // focus moved while the pad was held.
                if let Some(id) = self.held.get_mut(usize::from(key)).and_then(Option::take) {
                    let _ = self.host.note(id, NoteEvent::Off { channel: 0, key });
                }
                Ok(())
            }
            Command::AllNotesOff => {
                self.release_held(None);
                self.afterimage.release_burst(&mut self.host)
            }
            Command::Strip {
                id,
                level,
                mute,
                solo,
            } => self
                .host
                .strip(id, level, mute, solo)
                .map_err(|e| format!("{e:?}")),
            Command::Master(level) => self.host.master(level).map_err(|e| format!("{e:?}")),
        };
        if let Err(message) = result {
            self.error = Some(message);
        }
        true
    }

    /// One block from every running app, mixed and protected by the host.
    pub fn render(&mut self, left: &mut [f32; BLOCK], right: &mut [f32; BLOCK]) -> Duration {
        let started = Instant::now();
        if let Err(e) = self.host.render(left, right) {
            left.fill(0.0);
            right.fill(0.0);
            self.error = Some(format!("render: {e:?}"));
        }
        let took = started.elapsed();
        self.snapshot.blocks += 1;
        if took > DEADLINE {
            self.snapshot.late_blocks += 1;
        }
        let us = u64::try_from(took.as_micros()).unwrap_or(u64::MAX);
        self.snapshot.worst_render_us = self.snapshot.worst_render_us.max(us);
        took
    }

    pub fn snapshot(&mut self) -> Snapshot {
        let focus = self.host.focus();
        self.snapshot.strips = self
            .host
            .instances()
            .map(
                |(id, package, running, level, mute, solo, peak)| StripView {
                    id,
                    title: package.title().to_string(),
                    running,
                    level,
                    mute,
                    solo,
                    peak,
                    focused: focus == Some(id),
                },
            )
            .collect();
        self.snapshot.master = self.host.master_level();
        self.snapshot.app = self.shell.snapshot(&self.host).ok().map(|v| {
            let banks = v.bank_count();
            AppView {
                instance: v.instance,
                title: v.tile.title.clone(),
                pages: v.pages.iter().map(|p| p.title.clone()).collect(),
                page: v.page,
                bank: v.bank,
                banks,
                controls: v
                    .visible()
                    .iter()
                    .map(|c| ControlSlot {
                        label: c.label.to_string(),
                        value: format_value(c.value, c.unit),
                        normalized: c.normalized,
                    })
                    .collect(),
                actions: v.actions.clone(),
                afterimage: self.afterimage.view(&self.host, v.instance),
            }
        });
        self.snapshot.error = self.error.clone();
        self.snapshot.clone()
    }
}

fn format_value(value: f32, unit: &str) -> String {
    let number = if value.abs() >= 100.0 {
        format!("{value:.0}")
    } else if value.abs() >= 10.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    };
    match unit {
        "" | "normalized" | "ratio" | "linear" => number,
        unit => format!("{number} {unit}"),
    }
}
