//! Render worker: the only owner of the persistent host on the device.
pub use crate::handle::WorkerHandle;
pub use crate::messages::*;
use crate::{
    busker::{self, LoopAction},
    catalog,
    footswitch::FootAction,
    sets,
    space::Space,
    BLOCK,
};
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
    /// Apps put in the set at start, e.g. ("rove_analog", 1). The first is
    /// selected.
    pub start_apps: Vec<(String, u32)>,
}

pub struct Worker {
    registry: Registry,
    store: Store,
    host: Host,
    shell: Shell,
    space: Space,
    store_dir: PathBuf,
    set_name: String,
    /// (key, instance) for every note a pad or MIDI key is holding.
    held: Vec<(u8, Id)>,
    /// The loop a button or footswitch touched last: footswitch Undo's loop.
    last_loop: usize,
    snapshot: Snapshot,
    scopes: crate::scope::Scopes,
    decks: crate::dj::Decks,
    /// (key, deck, command, release value) for DJ pads being held.
    dj_held: Vec<(u8, usize, u32, f32)>,
    /// Keys down on DJ pads, for the pad lights.
    dj_lit: Vec<u8>,
    clock: crate::studio::Clock,
    writer: crate::studio::Writer,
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
            space: Space::default(),
            store_dir: options.store.clone(),
            set_name: "New set".into(),
            held: Vec::with_capacity(64),
            last_loop: 0,
            snapshot: Snapshot::default(),
            scopes: crate::scope::Scopes::default(),
            decks: crate::dj::Decks::default(),
            dj_held: Vec::with_capacity(16),
            dj_lit: Vec::with_capacity(16),
            clock: crate::studio::Clock::default(),
            writer: crate::studio::Writer::default(),
            error,
        };
        worker.snapshot.catalog = worker.catalog();
        worker.snapshot.sets = sets::list(&worker.store_dir);
        let mut first = None;
        for (id, release) in &options.start_apps {
            worker.apply(Command::Add {
                id: id.clone(),
                release: *release,
            });
            first = first.or(worker.space.selected());
        }
        if let Some(first) = first {
            worker.apply(Command::Select(first));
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
                if id != Id::MAX {
                    let _ = host.note(id, NoteEvent::Off { channel: 0, key });
                }
                false
            } else {
                true
            }
        });
    }

    /// The full-app screen follows the selected app.
    fn show_selected(&mut self) {
        if let Some(id) = self.space.selected() {
            let _ = self.shell.show(&mut self.host, id);
        } else {
            self.shell.home(&mut self.host);
        }
    }

    /// Modulators on the pads open their gate while any pad is held.
    fn gates(&mut self) {
        let open = if self.held.is_empty() { 0.0 } else { 1.0 };
        for (id, port) in self.space.gated(&self.host) {
            let _ = self.host.signal(id, port, open);
        }
    }

    /// While the DJ screen shows, the pads play the decks, not the set's
    /// instruments: `Some` when the note was a DJ pad.
    fn dj_note(&mut self, key: u8, on: bool) -> Option<Result<(), String>> {
        let pads = self.snapshot.dj_pads?;
        let app = crate::dj::app(&self.host, &self.space)?;
        if !on {
            let at = self.dj_held.iter().position(|h| h.0 == key)?;
            let (_, deck, what, value) = self.dj_held.remove(at);
            return Some(
                self.host
                    .command(app, rove_runtime::dj_app::command(deck as u32, what), value)
                    .map(|_| ())
                    .map_err(|e| format!("dj pad: {e:?}")),
            );
        }
        let action =
            crate::dj_pads::index(key, pads.base).and_then(|i| crate::dj_pads::action(pads, i))?;
        let address = rove_runtime::dj_app::command(action.deck as u32, action.what);
        let result = self.host.command(app, address, action.press);
        if let (Ok(_), Some(release)) = (&result, action.release) {
            self.dj_held.retain(|h| h.0 != key);
            self.dj_held.push((key, action.deck, action.what, release));
        }
        Some(result.map(|_| ()).map_err(|e| format!("dj pad: {e:?}")))
    }

    fn note_on(&mut self, key: u8, velocity: u8) -> Result<(), String> {
        if key >= 128 || velocity == 0 {
            return Ok(());
        }
        if let Some(result) = self.dj_note(key, true) {
            self.dj_lit.push(key);
            return result;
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
        let players: Vec<Id> = self.space.players().collect();
        let mut result = Ok(());
        for id in players {
            if crate::space::kind(&self.host, id) == Some(crate::space::Kind::Modulator) {
                continue;
            }
            match self.host.note(id, event) {
                Ok(()) => self.held.push((key, id)),
                Err(e) => result = Err(format!("note: {e:?}")),
            }
        }
        if self.held.is_empty() {
            // Keep the gate open even when the pads only drive modulators.
            self.held.push((key, Id::MAX));
        }
        self.gates();
        result
    }

    fn set_command(&mut self, command: Command) -> Result<(), String> {
        if matches!(command, Command::LoadSet(_)) {
            self.release_held(None);
        }
        let (host, r, store) = (&mut self.host, &self.registry, &self.store);
        match command {
            Command::Add { id, release } => {
                self.space.add(host, r, store, &id, release)?;
                self.show_selected();
            }
            Command::AddAfter { id, release, after } => {
                let new = self.space.add(host, r, store, &id, release)?;
                if let Err(e) = self.space.link(host, after, new, None, None) {
                    let _ = self.space.remove(host, new);
                    return Err(e);
                }
                self.show_selected();
            }
            Command::Select(id) => {
                self.space.select(id)?;
                self.show_selected();
            }
            Command::Remove(id) => {
                self.release_held(Some(id));
                self.space.remove(&mut self.host, id)?;
                self.show_selected();
            }
            Command::Move { id, x, y } => self.space.move_to(id, x, y)?,
            Command::Link {
                from,
                to,
                control,
                output,
            } => {
                self.space
                    .link(host, from, to, control.as_deref(), output.as_deref())?;
            }
            Command::UnlinkAudio { from, to } => self.space.unlink_audio(host, from, to)?,
            Command::UnlinkMod { to, control } => self.space.unlink_mod(host, to, &control)?,
            Command::Depth { to, control, depth } => {
                self.space.depth(host, to, &control, depth)?;
            }
            Command::LiveInput { id, on } => {
                host.live_input(id, on).map_err(|e| format!("{e:?}"))?
            }
            Command::InputDevice(name) => self.snapshot.input_device = name,
            Command::RemovePedal(id) => {
                let pedals = crate::view::pedals(host, &self.space);
                let at = pedals.iter().position(|p| *p == id).ok_or("not a pedal")?;
                let (before, after) = (
                    at.checked_sub(1).and_then(|i| pedals.get(i)).copied(),
                    pedals
                        .get(at + 1)
                        .copied()
                        .or_else(|| busker::looper(&self.space)),
                );
                self.space.remove(host, id)?;
                match (before, after) {
                    (Some(a), Some(b)) => self.space.link(host, a, b, None, None)?,
                    (None, Some(b)) => host.live_input(b, true).map_err(|e| format!("{e:?}"))?,
                    _ => {}
                }
            }
            Command::Bypass { id, on } => host.bypass(id, on).map_err(|e| format!("{e:?}"))?,
            Command::AddPedal { id, release } => {
                let tail = crate::view::pedals(host, &self.space).last().copied();
                let looper = busker::looper(&self.space);
                let pedal = self.space.add(host, r, store, &id, release)?;
                if let Err(e) = self.wire_pedal(tail, pedal, looper) {
                    let _ = self.space.remove(&mut self.host, pedal);
                    if let Some(looper) = looper {
                        let _ = self.wire_pedal(tail, looper, None);
                    }
                    return Err(format!("{id} cannot be a pedal: {e}"));
                }
            }
            Command::OpenDj => {
                if crate::dj::app(host, &self.space).is_none() {
                    let id = self.space.add(host, r, store, crate::dj::APP, 1)?;
                    // The decks play by themselves; the pads stay where
                    // they were.
                    self.space.set_pads(id, false)?;
                }
                self.snapshot.library = crate::dj::library(&crate::dj::music_dir());
            }
            Command::DjRescan => {
                self.snapshot.library = crate::dj::library(&crate::dj::music_dir());
            }
            Command::DjPads(pads) => {
                // Re-routed pads let go of whatever they were holding first,
                // so a roll or slice never sticks when the mode changes.
                if let Some(app) = crate::dj::app(host, &self.space) {
                    for (_, deck, what, value) in self.dj_held.drain(..) {
                        let _ = host.command(
                            app,
                            rove_runtime::dj_app::command(deck as u32, what),
                            value,
                        );
                    }
                }
                self.dj_held.clear();
                self.dj_lit.clear();
                self.snapshot.dj_pads = pads;
            }
            Command::DjLoad { deck, path } => {
                crate::dj::app(host, &self.space).ok_or("no DJ app in this set")?;
                self.decks.request(deck, path);
            }
            Command::DjCommand { deck, what, value } => {
                let app = crate::dj::app(host, &self.space).ok_or("no DJ app in this set")?;
                host.command(app, rove_runtime::dj_app::command(deck as u32, what), value)
                    .map_err(|e| format!("deck: {e:?}"))?;
            }
            Command::DjControl { key, value } => {
                let app = crate::dj::app(host, &self.space).ok_or("no DJ app in this set")?;
                let normalized = host
                    .state(app)
                    .and_then(|s| s.descriptor().control(&key))
                    .and_then(|c| c.parameter.normalized(value).ok())
                    .ok_or("unknown DJ control")?;
                host.set(r, app, &key, normalized)
                    .map_err(|e| format!("{key}: {e:?}"))?;
            }
            Command::OpenBusker => {
                if busker::looper(&self.space).is_none() {
                    let tail = crate::view::pedals(host, &self.space).last().copied();
                    let looper = self.space.add(host, r, store, busker::APP, 1)?;
                    if let Err(e) = self.wire_pedal(tail, looper, None) {
                        let _ = self.space.remove(&mut self.host, looper);
                        return Err(format!("looper: {e}"));
                    }
                }
            }
            Command::Loop { track, action } => {
                let looper = busker::looper(&self.space).ok_or("no looper in this set")?;
                busker::act(host, r, looper, track, action)?;
                self.last_loop = track;
            }
            Command::Foot(action) => self.foot(action)?,
            Command::LoopLevel { track, level } => {
                let looper = busker::looper(&self.space).ok_or("no looper in this set")?;
                busker::set_level(host, r, looper, track, level)?;
            }
            Command::Pads { id, on } => {
                if !on {
                    self.release_held(Some(id));
                }
                self.space.set_pads(id, on)?;
            }
            Command::Mix {
                id,
                level,
                mute,
                solo,
            } => self.space.mix(host, id, level, mute, solo)?,
            Command::NewRig { name, patch } => {
                self.space.new_rig(&name, patch, false);
            }
            Command::EnterRig(rig) => {
                self.space.enter_rig(rig)?;
                self.show_selected();
            }
            Command::EditRig { rig, name, patch } => {
                self.space.edit_rig(rig, name.as_deref(), patch)?;
            }
            Command::RemoveRig(rig) => {
                self.space.remove_rig(host, rig)?;
                self.release_held(None);
                self.show_selected();
            }
            Command::MixRig { rig, mute, solo } => self.space.mix_rig(host, rig, mute, solo)?,
            Command::AddAlone { id, release } => {
                self.space.enter_rig(None)?;
                self.space.add(host, r, store, &id, release)?;
                self.show_selected();
            }
            Command::Macro { id, index, value } => {
                let control = crate::view::macros(host, id)
                    .get(index)
                    .map(|c| c.id)
                    .ok_or("no such control")?;
                host.set(r, id, control, value.clamp(0.0, 1.0))
                    .map_err(|e| format!("control: {e:?}"))?;
                if let Some(key) = crate::studio::live_key(host, id, index) {
                    self.writer
                        .touch(&self.clock, id, key, value.clamp(0.0, 1.0));
                }
            }
            Command::Tempo(bpm) => {
                if crate::studio::holds_audio(host, &self.space) {
                    return Err("clips hold audio at this tempo: clear them to change it".into());
                }
                if !self.clock.set_bpm(bpm) {
                    return Err("tempo is 40 to 240 BPM".into());
                }
            }
            Command::Bars(bars) => {
                if !crate::studio::LENGTHS.contains(&bars) {
                    return Err("clips are 1, 2, 4 or 8 bars".into());
                }
                self.clock.bars = bars;
            }
            Command::Click(on) => self.clock.click = on,
            Command::Clip {
                source,
                clip,
                action,
            } => {
                let rec = match action {
                    crate::studio::ClipAction::Press => {
                        crate::studio::ensure_recorder(host, r, store, &mut self.space, source)?
                    }
                    _ => crate::studio::recorder(host, &self.space, source)
                        .ok_or("nothing recorded on this instrument")?,
                };
                crate::studio::act(host, r, &self.clock, rec, clip, action)?;
            }
            Command::Scene(clip) => {
                crate::studio::scene(host, r, &self.space, &self.clock, clip)?;
            }
            Command::Write { app, on } => {
                self.space.module(app)?;
                self.writer.set_writing(app, on);
            }
            Command::ClearWrite(app) => self.writer.clear(app),
            Command::SaveSet(name) => {
                let name = if name.trim().is_empty() {
                    self.set_name.clone()
                } else {
                    name.trim().to_string()
                };
                sets::save(&self.store_dir, &sets::capture(&self.space, host, &name))?;
                self.set_name = name;
                self.snapshot.sets = sets::list(&self.store_dir);
            }
            Command::LoadSet(name) => {
                let warning = sets::load(
                    &mut self.space,
                    &mut self.host,
                    r,
                    store,
                    &self.store_dir,
                    &name,
                )?;
                self.set_name = name;
                self.show_selected();
                if let Some(w) = warning {
                    return Err(w);
                }
            }
            Command::NewSet => {
                self.release_held(None);
                self.space.clear(&mut self.host);
                self.set_name = "New set".into();
                self.show_selected();
            }
            Command::Session(n) => {
                self.release_held(None);
                self.space.clear(&mut self.host);
                self.set_name = format!("{n} apps");
                let steps = crate::session_gen::plan(&self.snapshot.catalog, n);
                let (host, r, store) = (&mut self.host, &self.registry, &self.store);
                crate::session_gen::build(&mut self.space, host, r, store, &steps)?;
                self.show_selected();
            }
            _ => {}
        }
        Ok(())
    }

    /// A footswitch press: the same as the button on screen.
    fn foot(&mut self, action: FootAction) -> Result<(), String> {
        let (host, r) = (&mut self.host, &self.registry);
        match action {
            FootAction::Pedal(n) => {
                let pedals = crate::view::pedals(host, &self.space);
                let id = *pedals.get(n).ok_or("no pedal there")?;
                let on = !host.bypassed(id);
                host.bypass(id, on).map_err(|e| format!("{e:?}"))
            }
            FootAction::Loop(track) => {
                let looper = busker::looper(&self.space).ok_or("no looper in this set")?;
                self.last_loop = track;
                busker::act(host, r, looper, track, LoopAction::Press)
            }
            FootAction::Undo => {
                let looper = busker::looper(&self.space).ok_or("no looper in this set")?;
                busker::act(host, r, looper, self.last_loop, LoopAction::Undo)
            }
            FootAction::StopAll => {
                let looper = busker::looper(&self.space).ok_or("no looper in this set")?;
                for track in 0..busker::view(host, looper).len() {
                    busker::act(host, r, looper, track, LoopAction::Stop)?;
                }
                Ok(())
            }
        }
    }

    /// Put `app` on the board after `tail` (or on the input when it is
    /// first), in front of `next` (the looper) when there is one.
    fn wire_pedal(&mut self, tail: Option<Id>, app: Id, next: Option<Id>) -> Result<(), String> {
        let host = &mut self.host;
        if let Some(next) = next {
            match tail {
                Some(tail) => self.space.unlink_audio(host, tail, next)?,
                None => host.live_input(next, false).map_err(|e| format!("{e:?}"))?,
            }
        }
        match tail {
            Some(tail) => self.space.link(host, tail, app, None, None)?,
            None => host.live_input(app, true).map_err(|e| format!("{e:?}"))?,
        }
        if let Some(next) = next {
            self.space.link(&mut self.host, app, next, None, None)?;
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
                self.dj_lit.retain(|&k| k != key);
                let dj = self.dj_note(key, false);
                // Release goes to whichever apps took the note on, even if
                // the pads were re-routed while the pad was held.
                let host = &mut self.host;
                self.held.retain(|&(k, id)| {
                    if k == key && id != Id::MAX {
                        let _ = host.note(id, NoteEvent::Off { channel: 0, key });
                    }
                    k != key
                });
                self.gates();
                dj.unwrap_or(Ok(()))
            }
            Command::AllNotesOff => {
                self.release_held(None);
                self.gates();
                Ok(())
            }
            Command::Master(level) => self.host.master(level).map_err(|e| format!("{e:?}")),
            other => self.set_command(other),
        };
        match result {
            Err(message) => self.error = Some(message),
            Ok(()) => self.error = None,
        }
        true
    }

    /// One block from every running app, mixed and protected by the host.
    pub fn render(&mut self, left: &mut [f32; BLOCK], right: &mut [f32; BLOCK]) -> Duration {
        self.render_input(left, right, None)
    }

    /// Render one block, feeding `input` (one block of the device's audio
    /// input, left and right) to the apps switched to live input.
    pub fn render_input(
        &mut self,
        left: &mut [f32; BLOCK],
        right: &mut [f32; BLOCK],
        input: Option<(&[f32; BLOCK], &[f32; BLOCK])>,
    ) -> Duration {
        let started = Instant::now();
        for (app, key, value) in self.writer.tick(&self.clock) {
            // A written move whose app is gone or whose control changed is
            // dropped; the lane is cleaned up with the app.
            let _ = self.host.set(&self.registry, app, key, value);
        }
        let result = match input {
            Some((l, r)) => {
                let peak = l.iter().chain(r).fold(0.0f32, |p, s| p.max(s.abs()));
                // A meter that falls slowly reads better than the raw block.
                self.snapshot.input_peak = peak.max(self.snapshot.input_peak * 0.9);
                self.host.render_with_input(left, right, l, r)
            }
            None => self.host.render(left, right),
        };
        if let Err(e) = result {
            left.fill(0.0);
            right.fill(0.0);
            self.error = Some(format!("render: {e:?}"));
        }
        self.clock.advance(left, right);
        let took = started.elapsed();
        self.scopes.record(&self.host);
        self.snapshot.blocks += 1;
        if took > DEADLINE {
            self.snapshot.late_blocks += 1;
        }
        let us = u64::try_from(took.as_micros()).unwrap_or(u64::MAX);
        self.snapshot.worst_render_us = self.snapshot.worst_render_us.max(us);
        took
    }

    pub fn snapshot(&mut self) -> Snapshot {
        self.snapshot.modules = crate::view::modules(&self.host, &self.space, &self.scopes);
        for m in &mut self.snapshot.modules {
            m.shape = crate::view::shape(&self.host, &self.registry, m.id, &m.kind);
        }
        self.snapshot.rigs = crate::view::rigs(&self.space, &self.snapshot.modules);
        self.snapshot.current_rig = self.space.current_rig();
        let space = &self.space;
        self.writer.keep(|id| space.module(id).is_ok());
        self.snapshot.studio =
            crate::studio::view(&self.host, &self.space, &self.clock, &self.writer);
        self.snapshot.cables = crate::view::cables(&self.host);
        self.snapshot.chains = crate::view::chains(&self.host, &self.space);
        self.snapshot.pedals = crate::view::pedals(&self.host, &self.space);
        self.snapshot.looper = busker::looper(&self.space);
        self.snapshot.loops = self
            .snapshot
            .looper
            .map(|id| busker::view(&self.host, id))
            .unwrap_or_default();
        self.snapshot.loop_base = self
            .snapshot
            .looper
            .map_or(0.0, |id| busker::base_seconds(&self.host, id));
        self.snapshot.dj = crate::dj::app(&self.host, &self.space);
        if let Some(app) = self.snapshot.dj {
            if let Some(e) = self.decks.poll(&mut self.host, Some(app)) {
                self.error = Some(e);
            }
            self.snapshot.decks = self.decks.view(&self.host, app);
            self.snapshot.crossfader = self
                .host
                .state(app)
                .and_then(|s| s.get("crossfader"))
                .unwrap_or(0.0);
        } else {
            self.snapshot.decks.clear();
        }
        self.snapshot.music_dir = crate::dj::music_dir().display().to_string();
        self.snapshot.set_name = self.set_name.clone();
        let mut held: Vec<u8> = self.held.iter().map(|h| h.0).collect();
        held.extend_from_slice(&self.dj_lit);
        held.sort_unstable();
        held.dedup();
        self.snapshot.held = held;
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
                        live: crate::view::live(&self.host, v.instance, c.id, c.normalized),
                        range: crate::view::range(&self.host, v.instance, c.id, c.normalized),
                    })
                    .collect(),
                actions: v.actions.clone(),
            }
        });
        self.snapshot.error = self.error.clone();
        self.snapshot.clone()
    }
}
