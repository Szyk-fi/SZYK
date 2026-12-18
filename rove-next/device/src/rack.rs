//! The Rack: the home screen's model, owned by the render worker.
//!
//! The device is one instrument rather than a launcher of separate apps. The
//! Rack holds up to `SLOTS` slots. Each slot is a sound source (a Synth
//! engine, drums, a sampler...) followed by up to `INSERTS` effects in
//! series. A slot shows `MACROS` controls on the Rack; opening it shows the
//! full app. The Rack also replaces the mixer: each slot has one level and
//! mute, applied at the end of its chain.
//!
//! Wiring uses the host's own audio patches: a source with inserts is taken
//! out of the direct mix and patched into its first effect, and only the
//! last effect of the chain feeds the master bus. The host still owns every
//! instance; this module only remembers which instances form which slot.
use rove_runtime::{
    app_host::{Hear, Host, Id},
    cartridge_store::Store,
    launcher_view::{self, ControlView},
    registry::Registry,
};

pub const SLOTS: usize = 8;
pub const INSERTS: usize = 2;
pub const MACROS: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub source: Id,
    pub inserts: Vec<Id>,
    pub level: f32,
    pub mute: bool,
    /// Linked slots play along with the selected slot, which is how sounds
    /// are layered: select a pad sound, link a bass, and the pads play both.
    pub linked: bool,
}

impl Slot {
    fn new(source: Id) -> Self {
        Self {
            source,
            inserts: Vec::new(),
            level: 1.0,
            mute: false,
            linked: false,
        }
    }

    /// The instance whose output reaches the master bus.
    pub fn tail(&self) -> Id {
        self.inserts.last().copied().unwrap_or(self.source)
    }
}

#[derive(Default)]
pub struct Rack {
    slots: Vec<Slot>,
    selected: Option<usize>,
}

fn launch(
    host: &mut Host,
    registry: &Registry,
    store: &Store,
    app: &str,
    release: u32,
) -> Result<Id, String> {
    host.launch(registry, store, app, release)
        .map_err(|e| format!("launch {app}: {e:?}"))
}

impl Rack {
    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    fn slot(&self, index: usize) -> Result<&Slot, String> {
        self.slots
            .get(index)
            .ok_or_else(|| format!("no slot {}", index + 1))
    }

    /// The selected slot's source, which the full-app screen shows.
    pub fn selected_source(&self) -> Option<Id> {
        self.selected
            .and_then(|i| self.slots.get(i))
            .map(|s| s.source)
    }

    /// Every source the pads play: the selected slot and all linked slots.
    pub fn players(&self) -> impl Iterator<Item = Id> + '_ {
        self.slots
            .iter()
            .enumerate()
            .filter(|(i, s)| s.linked || Some(*i) == self.selected)
            .map(|(_, s)| s.source)
    }

    /// Add a sound source in a new slot and select it.
    pub fn add(
        &mut self,
        host: &mut Host,
        registry: &Registry,
        store: &Store,
        app: &str,
        release: u32,
    ) -> Result<usize, String> {
        if self.slots.len() >= SLOTS {
            return Err(format!("the Rack holds {SLOTS} slots"));
        }
        let source = launch(host, registry, store, app, release)?;
        if host
            .state(source)
            .is_some_and(|s| s.signal_ports().is_some())
        {
            let _ = host.close(source);
            return Err(format!("{app} makes no sound on its own"));
        }
        self.slots.push(Slot::new(source));
        let index = self.slots.len() - 1;
        self.selected = Some(index);
        Ok(index)
    }

    pub fn select(&mut self, index: usize) -> Result<Id, String> {
        let source = self.slot(index)?.source;
        self.selected = Some(index);
        Ok(source)
    }

    /// Close a slot and everything in it. Returns the closed instances so
    /// the caller can release notes they still hold.
    pub fn remove(&mut self, host: &mut Host, index: usize) -> Result<Vec<Id>, String> {
        self.slot(index)?;
        let slot = self.slots.remove(index);
        let closed: Vec<Id> = slot.inserts.iter().copied().chain([slot.source]).collect();
        for &id in &closed {
            let _ = host.close(id);
        }
        self.selected = match self.selected {
            _ if self.slots.is_empty() => None,
            Some(s) if s > index => Some(s - 1),
            Some(s) => Some(s.min(self.slots.len() - 1)),
            None => None,
        };
        Ok(closed)
    }

    /// Replace a slot's source with another engine, keeping its effects,
    /// level, mute and link. Returns the old source, which is closed.
    pub fn swap(
        &mut self,
        host: &mut Host,
        registry: &Registry,
        store: &Store,
        index: usize,
        app: &str,
        release: u32,
    ) -> Result<Id, String> {
        let first = self.slot(index)?.inserts.first().copied();
        let new = launch(host, registry, store, app, release)?;
        if let Some(first) = first {
            let wired = host
                .connect_audio(new, first)
                .and_then(|()| host.monitor(new, false, Hear::Processed));
            if let Err(e) = wired {
                let _ = host.close(new);
                return Err(format!("{app} cannot feed this slot's effects: {e:?}"));
            }
        }
        let slot = &mut self.slots[index];
        let old = std::mem::replace(&mut slot.source, new);
        let _ = host.close(old);
        self.apply_mix(host, index)?;
        Ok(old)
    }

    /// Add an effect at the end of a slot's chain.
    pub fn insert(
        &mut self,
        host: &mut Host,
        registry: &Registry,
        store: &Store,
        index: usize,
        app: &str,
        release: u32,
    ) -> Result<Id, String> {
        let slot = self.slot(index)?;
        if slot.inserts.len() >= INSERTS {
            return Err(format!("a slot holds {INSERTS} effects"));
        }
        let tail = slot.tail();
        let fx = launch(host, registry, store, app, release)?;
        let wired = host
            .connect_audio(tail, fx)
            .and_then(|()| host.monitor(tail, false, Hear::Processed));
        if let Err(e) = wired {
            let _ = host.close(fx);
            return Err(format!("{app} is not an effect: {e:?}"));
        }
        self.slots[index].inserts.push(fx);
        self.apply_mix(host, index)?;
        Ok(fx)
    }

    /// Take one effect out and close the gap in the chain.
    pub fn remove_insert(
        &mut self,
        host: &mut Host,
        index: usize,
        position: usize,
    ) -> Result<Id, String> {
        let slot = self.slot(index)?;
        if position >= slot.inserts.len() {
            return Err("no such effect".into());
        }
        let slot = &mut self.slots[index];
        let fx = slot.inserts.remove(position);
        let before = position
            .checked_sub(1)
            .map_or(slot.source, |p| slot.inserts[p]);
        let after = slot.inserts.get(position).copied();
        let _ = host.close(fx);
        let wired = match after {
            Some(after) => host.connect_audio(before, after),
            None => host.monitor(before, true, Hear::Processed),
        };
        wired.map_err(|e| format!("rewire: {e:?}"))?;
        self.apply_mix(host, index)?;
        Ok(fx)
    }

    pub fn mix(
        &mut self,
        host: &mut Host,
        index: usize,
        level: f32,
        mute: bool,
    ) -> Result<(), String> {
        self.slot(index)?;
        let slot = &mut self.slots[index];
        slot.level = level.clamp(0.0, 1.5);
        slot.mute = mute;
        self.apply_mix(host, index)
    }

    pub fn link(&mut self, index: usize, linked: bool) -> Result<(), String> {
        self.slot(index)?;
        self.slots[index].linked = linked;
        Ok(())
    }

    /// Level and mute live on the tail, the only instance in the direct mix.
    fn apply_mix(&self, host: &mut Host, index: usize) -> Result<(), String> {
        let slot = self.slot(index)?;
        host.strip(slot.tail(), slot.level, slot.mute, false)
            .map_err(|e| format!("mix: {e:?}"))
    }

    /// Set one of a slot's macro controls, normalized 0..1.
    pub fn set_macro(
        &self,
        host: &mut Host,
        registry: &Registry,
        index: usize,
        n: usize,
        value: f32,
    ) -> Result<(), String> {
        let source = self.slot(index)?.source;
        let control = macros(host, source)
            .get(n)
            .map(|c| c.id)
            .ok_or("no such macro")?;
        host.set(registry, source, control, value.clamp(0.0, 1.0))
            .map_err(|e| format!("macro: {e:?}"))
    }
}

/// A slot's macros: the first controls of the app's first page, which is
/// where every cartridge puts its most important controls. Apps without a
/// page layout use their first controls in declaration order.
pub fn macros(host: &Host, id: Id) -> Vec<ControlView> {
    let Some(state) = host.state(id) else {
        return Vec::new();
    };
    let all = launcher_view::controls(state);
    let first_page = host
        .instances()
        .find(|i| i.0 == id)
        .and_then(|(_, package, ..)| package.ui())
        .and_then(|ui| ui.pages().first());
    match first_page {
        Some(page) => page
            .controls
            .iter()
            .filter_map(|cid| all.iter().find(|c| c.id == cid).copied())
            .take(MACROS)
            .collect(),
        None => all.into_iter().take(MACROS).collect(),
    }
}
