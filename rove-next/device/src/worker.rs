//! Render worker: the only owner of the persistent host on the device.
pub use crate::handle::WorkerHandle;
pub use crate::messages::*;
use crate::{catalog, rack::Rack, BLOCK};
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
    /// Rack slots added at start, e.g. ("rove_analog", 1). The first is
    /// selected.
    pub start_apps: Vec<(String, u32)>,
}

pub struct Worker {
    registry: Registry,
    store: Store,
    host: Host,
    shell: Shell,
    rack: Rack,
    /// (key, instance) for every note a pad or MIDI key is holding.
    held: Vec<(u8, Id)>,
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
            rack: Rack::default(),
            held: Vec::with_capacity(64),
            snapshot: Snapshot::default(),
            error,
        };
        worker.snapshot.catalog = worker.catalog();
        for (id, release) in &options.start_apps {
            worker.apply(Command::AddSlot {
                id: id.clone(),
                release: *release,
            });
        }
        if !options.start_apps.is_empty() {
            worker.apply(Command::Select(0));
        }
        Ok(worker)
    }

    /// Newest release of each installed cartridge, grouped for the picker.
    fn catalog(&self) -> Vec<Tile> {
        let Ok(packages) = self.store.list(&self.registry) else {
            return Vec::new();
        };
        let mut tiles: Vec<Tile> = Vec::new();
        for p in &packages {
            let kind = crate::view::kind(p.icon());
            let tile = Tile {
                id: p.id().to_string(),
                release: p.release(),
                title: crate::category::display_title(p.title()),
                icon: format!("{:?}", p.icon()).to_lowercase(),
                kind: kind.into(),
                category: crate::category::of(p.engine(), kind).into(),
                about: crate::about::describe(p.id()).into(),
            };
            match tiles.iter_mut().find(|t| t.id == tile.id) {
                Some(old) if old.release < tile.release => *old = tile,
                Some(_) => {}
                None => tiles.push(tile),
            }
        }
        let rank = |t: &Tile| {
            crate::category::groups(&t.kind)
                .iter()
                .position(|g| *g == t.category)
                .unwrap_or(usize::MAX)
        };
        tiles.sort_by(|a, b| {
            (a.kind.as_str(), rank(a), a.title.as_str()).cmp(&(
                b.kind.as_str(),
                rank(b),
                b.title.as_str(),
            ))
        });
        tiles
    }

    fn release_held(&mut self, only: Option<Id>) {
        let host = &mut self.host;
        self.held.retain(|&(key, id)| {
            if only.is_none_or(|o| o == id) {
                let _ = host.note(id, NoteEvent::Off { channel: 0, key });
                false
            } else {
                true
            }
        });
    }

    fn release_closed(&mut self, closed: &[Id]) {
        for &id in closed {
            self.release_held(Some(id));
        }
    }

    /// The full-app screen follows the selected slot.
    fn show_selected(&mut self) {
        if let Some(id) = self.rack.selected_source() {
            let _ = self.shell.show(&mut self.host, id);
        } else {
            self.shell.home(&mut self.host);
        }
    }

    fn note_on(&mut self, key: u8, velocity: u8) -> Result<(), String> {
        if key >= 128 || velocity == 0 {
            return Ok(());
        }
        // A retrigger releases the key's previous owners first.
        let stale: Vec<Id> = self
            .held
            .iter()
            .filter(|h| h.0 == key)
            .map(|h| h.1)
            .collect();
        for id in stale {
            let _ = self.host.note(id, NoteEvent::Off { channel: 0, key });
        }
        self.held.retain(|h| h.0 != key);
        let event = NoteEvent::On {
            channel: 0,
            key,
            velocity: velocity.min(127),
        };
        let players: Vec<Id> = self.rack.players().collect();
        let mut result = Ok(());
        for id in players {
            match self.host.note(id, event) {
                Ok(()) => self.held.push((key, id)),
                Err(e) => result = Err(format!("note: {e:?}")),
            }
        }
        result
    }

    fn rack_command(&mut self, command: Command) -> Result<(), String> {
        let (host, r, store) = (&mut self.host, &self.registry, &self.store);
        match command {
            Command::AddSlot { id, release } => {
                self.rack.add(host, r, store, &id, release)?;
                self.show_selected();
            }
            Command::Select(slot) => {
                self.rack.select(slot)?;
                self.show_selected();
            }
            Command::RemoveSlot(slot) => {
                let closed = self.rack.remove(host, slot)?;
                self.release_closed(&closed);
                self.show_selected();
            }
            Command::Swap { slot, id, release } => {
                let old = self.rack.swap(host, r, store, slot, &id, release)?;
                self.release_closed(&[old]);
                self.show_selected();
            }
            Command::AddInsert { slot, id, release } => {
                let result = self.rack.insert(host, r, store, slot, &id, release);
                // Launching moves focus; keep the screen on the slot.
                self.show_selected();
                result?;
            }
            Command::RemoveInsert { slot, position } => {
                self.rack.remove_insert(host, slot, position)?;
                self.show_selected();
            }
            Command::Macro { slot, index, value } => {
                self.rack.set_macro(host, r, slot, index, value)?;
            }
            Command::SlotMix { slot, level, mute } => self.rack.mix(host, slot, level, mute)?,
            Command::Link { slot, linked } => self.rack.link(slot, linked)?,
            _ => {}
        }
        Ok(())
    }

    /// Apply one command. Errors are kept for the UI rather than stopping audio.
    pub fn apply(&mut self, command: Command) -> bool {
        let r = &self.registry;
        let result: Result<(), String> = match command {
            Command::Quit => return false,
            Command::Show(id) => self
                .shell
                .show(&mut self.host, id)
                .map_err(|e| format!("{e:?}")),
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
            Command::NoteOn { key, velocity } => self.note_on(key, velocity),
            Command::NoteOff { key } => {
                // Release goes to whichever apps took the note on, even if
                // the selection moved while the pad was held.
                let host = &mut self.host;
                self.held.retain(|&(k, id)| {
                    if k == key {
                        let _ = host.note(id, NoteEvent::Off { channel: 0, key });
                    }
                    k != key
                });
                Ok(())
            }
            Command::AllNotesOff => {
                self.release_held(None);
                Ok(())
            }
            Command::Master(level) => self.host.master(level).map_err(|e| format!("{e:?}")),
            rack => self.rack_command(rack),
        };
        match result {
            Err(message) => self.error = Some(message),
            Ok(()) => self.error = None,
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
        self.snapshot.slots = crate::view::slots(&self.host, &self.rack);
        self.snapshot.master = self.host.master_level();
        self.snapshot.app = self.shell.snapshot(&self.host).ok().map(|v| {
            let banks = v.bank_count();
            AppView {
                instance: v.instance,
                title: crate::category::display_title(&v.tile.title),
                pages: v.pages.iter().map(|p| p.title.clone()).collect(),
                page: v.page,
                bank: v.bank,
                banks,
                controls: v
                    .visible()
                    .iter()
                    .map(|c| ControlSlot {
                        label: crate::view::label(&self.host, v.instance, c.id, c.label),
                        value: crate::view::format_value(c.value, c.unit),
                        normalized: c.normalized,
                    })
                    .collect(),
                actions: v.actions.clone(),
            }
        });
        self.snapshot.error = self.error.clone();
        self.snapshot.clone()
    }
}
