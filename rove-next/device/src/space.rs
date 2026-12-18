//! The open Set: every app running on the device, where it sits on the patch
//! space, and how the apps are linked. Owned by the render worker.
//!
//! The host stays the source of truth for links: audio cables are host audio
//! patches and modulation cables are host modulation routes, so nothing here
//! can disagree with what is actually rendered. This module adds what the
//! host has no notion of: positions on screen, which apps the pads and MIDI
//! play, and per-app level and mute.
//!
//! Monitoring rule: an app is heard directly on the main out exactly when
//! its audio goes nowhere else. Cable a synth into an effect and the synth is
//! heard through the effect only; pull the cable and it is heard directly
//! again. `sync_monitors` re-applies this after every change.
use rove_runtime::{
    app_host::{Hear, Host, Id, MAX_INSTANCES},
    cartridge_store::Store,
    registry::Registry,
};

/// Default depth of a new modulation cable; the cable's own control sets it.
pub const DEFAULT_DEPTH: f32 = 0.5;
/// Size of one module on the patch space, in screen pixels.
/// Three columns of modules fit beside the inspector on the 960 px screen.
pub const MODULE_W: f32 = 180.0;
pub const MODULE_H: f32 = 120.0;
/// The patch space: room for a large patch (the host runs up to 64 apps),
/// panned by dragging empty space. Kept in step with ui.rs.
pub const SPACE_W: f32 = 6000.0;
pub const SPACE_H: f32 = 4000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Makes sound from notes: synths, drums, samplers.
    Sound,
    /// Takes audio in.
    Effect,
    /// Makes control signals only.
    Modulator,
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Sound => "sound",
            Self::Effect => "effect",
            Self::Modulator => "modulator",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Module {
    pub id: Id,
    pub app: String,
    pub release: u32,
    pub x: f32,
    pub y: f32,
    /// Pads and MIDI play this app (a gate, for a modulator with a gate in).
    pub pads: bool,
    pub level: f32,
    pub mute: bool,
}

#[derive(Default)]
pub struct Space {
    modules: Vec<Module>,
    selected: Option<Id>,
}

pub fn kind(host: &Host, id: Id) -> Option<Kind> {
    let state = host.state(id)?;
    Some(if state.signal_ports().is_some() {
        Kind::Modulator
    } else if state.descriptor().audio_input && !state.descriptor().note_input {
        Kind::Effect
    } else {
        Kind::Sound
    })
}

/// A modulator's first control-voltage output, which its cables carry.
/// Every control output of a modulator, in its declared order (a Quad
/// Slope has four).
pub fn mod_outputs(host: &Host, id: Id) -> Vec<&'static str> {
    host.modulation_sources()
        .filter(|&(from, _)| from == id)
        .map(|(_, output)| output)
        .collect()
}

/// A modulator's first output: where a cable goes when none is picked.
pub fn mod_output(host: &Host, id: Id) -> Option<&'static str> {
    host.modulation_sources()
        .find(|&(from, _)| from == id)
        .map(|(_, output)| output)
}

/// A modulator's gate input, which the pads drive when it is on the pads.
pub fn gate_input(host: &Host, id: Id) -> Option<&'static str> {
    host.gate_inputs()
        .find(|&(to, _)| to == id)
        .map(|(_, port)| port)
}

fn err(what: &str, e: impl std::fmt::Debug) -> String {
    format!("{what}: {e:?}")
}

impl Space {
    pub fn modules(&self) -> &[Module] {
        &self.modules
    }

    pub fn selected(&self) -> Option<Id> {
        self.selected
    }

    pub fn module(&self, id: Id) -> Result<&Module, String> {
        self.modules
            .iter()
            .find(|m| m.id == id)
            .ok_or_else(|| "that app is not in the set".to_string())
    }

    fn module_mut(&mut self, id: Id) -> Result<&mut Module, String> {
        self.modules
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or_else(|| "that app is not in the set".to_string())
    }

    /// Everything the pads and MIDI play.
    pub fn players(&self) -> impl Iterator<Item = Id> + '_ {
        self.modules.iter().filter(|m| m.pads).map(|m| m.id)
    }

    /// A free spot in the kind's column: modulators left, sounds in the
    /// middle, effects right, so a fresh set already reads left to right.
    fn place(&self, kind: Kind) -> (f32, f32) {
        let x = match kind {
            Kind::Modulator => 16.0,
            Kind::Sound => 240.0,
            Kind::Effect => 464.0,
        };
        let mut y = 16.0;
        while self
            .modules
            .iter()
            .any(|m| (m.x - x).abs() < MODULE_W && (m.y - y).abs() < MODULE_H)
        {
            y += MODULE_H + 24.0;
        }
        (x, y)
    }

    /// Launch an app into the set and select it. A new sound takes over the
    /// pads, so what you just added is what you hear; layer more with the
    /// pads cable.
    pub fn add(
        &mut self,
        host: &mut Host,
        registry: &Registry,
        store: &Store,
        app: &str,
        release: u32,
    ) -> Result<Id, String> {
        if self.modules.len() >= MAX_INSTANCES {
            return Err(format!("a set holds {MAX_INSTANCES} apps"));
        }
        let id = host
            .launch(registry, store, app, release)
            .map_err(|e| err(&format!("launch {app}"), e))?;
        let kind = kind(host, id).unwrap_or(Kind::Sound);
        let (x, y) = self.place(kind);
        if kind == Kind::Sound {
            self.modules.iter_mut().for_each(|m| m.pads = false);
        }
        self.modules.push(Module {
            id,
            app: app.to_string(),
            release,
            x,
            y,
            pads: kind == Kind::Sound,
            level: 1.0,
            mute: false,
        });
        self.selected = Some(id);
        self.sync_monitors(host);
        Ok(id)
    }

    /// Close an app and every cable touching it.
    pub fn remove(&mut self, host: &mut Host, id: Id) -> Result<(), String> {
        self.module(id)?;
        host.close(id).map_err(|e| err("close", e))?;
        self.modules.retain(|m| m.id != id);
        if self.selected == Some(id) {
            self.selected = self.modules.last().map(|m| m.id);
        }
        self.sync_monitors(host);
        Ok(())
    }

    /// Close everything, for loading another set.
    pub fn clear(&mut self, host: &mut Host) {
        for m in self.modules.drain(..) {
            let _ = host.close(m.id);
        }
        self.selected = None;
    }

    pub fn select(&mut self, id: Id) -> Result<(), String> {
        self.module(id)?;
        self.selected = Some(id);
        Ok(())
    }

    pub fn move_to(&mut self, id: Id, x: f32, y: f32) -> Result<(), String> {
        let m = self.module_mut(id)?;
        m.x = x.clamp(0.0, SPACE_W - MODULE_W);
        m.y = y.clamp(0.0, SPACE_H - MODULE_H);
        Ok(())
    }

    pub fn set_pads(&mut self, id: Id, on: bool) -> Result<(), String> {
        self.module_mut(id)?.pads = on;
        Ok(())
    }

    pub fn mix(&mut self, host: &mut Host, id: Id, level: f32, mute: bool) -> Result<(), String> {
        let m = self.module_mut(id)?;
        m.level = level.clamp(0.0, 1.5);
        m.mute = mute;
        let (level, mute) = (m.level, m.mute);
        if kind(host, id) == Some(Kind::Modulator) {
            return Ok(());
        }
        host.strip(id, level, mute, false)
            .map_err(|e| err("mix", e))
    }

    /// One cable from `from` to `to`. Audio when `from` makes sound;
    /// modulation from `output` (the first when None) into `control` when
    /// `from` is a modulator.
    pub fn link(
        &mut self,
        host: &mut Host,
        from: Id,
        to: Id,
        control: Option<&str>,
        output: Option<&str>,
    ) -> Result<(), String> {
        self.module(from)?;
        self.module(to)?;
        if kind(host, from) == Some(Kind::Modulator) {
            let output = match output {
                Some(o) => mod_outputs(host, from)
                    .into_iter()
                    .find(|p| *p == o)
                    .ok_or("this modulator has no such output")?,
                None => mod_output(host, from).ok_or("this modulator has no output")?,
            };
            let control = control.ok_or("choose which control to modulate")?;
            host.connect_modulation(from, output, to, control, DEFAULT_DEPTH)
                .map_err(|e| err("modulation", e))?;
        } else {
            host.connect_audio(from, to).map_err(|e| err("cable", e))?;
            self.sync_monitors(host);
        }
        Ok(())
    }

    pub fn unlink_audio(&mut self, host: &mut Host, from: Id, to: Id) -> Result<(), String> {
        host.disconnect_audio(from, to)
            .map_err(|e| err("cable", e))?;
        self.sync_monitors(host);
        Ok(())
    }

    pub fn depth(
        &mut self,
        host: &mut Host,
        to: Id,
        control: &str,
        depth: f32,
    ) -> Result<(), String> {
        let route = host
            .modulations()
            .iter()
            .find(|m| m.to == to && m.control == control)
            .copied()
            .ok_or("no such modulation")?;
        host.disconnect_modulation(to, control)
            .and_then(|()| {
                host.connect_modulation(
                    route.from,
                    route.output,
                    to,
                    route.control,
                    depth.clamp(-1.0, 1.0),
                )
            })
            .map_err(|e| err("modulation", e))
    }

    pub fn unlink_mod(&mut self, host: &mut Host, to: Id, control: &str) -> Result<(), String> {
        host.disconnect_modulation(to, control)
            .map_err(|e| err("modulation", e))
    }

    fn sync_monitors(&self, host: &mut Host) {
        let feeding: Vec<Id> = host.audio_patches().map(|(from, _)| from).collect();
        for m in &self.modules {
            if kind(host, m.id) != Some(Kind::Modulator) {
                let _ = host.monitor(m.id, !feeding.contains(&m.id), Hear::Processed);
            }
        }
    }

    /// Modulators on the pads whose gate input the pads drive.
    pub fn gated(&self, host: &Host) -> Vec<(Id, &'static str)> {
        self.modules
            .iter()
            .filter(|m| m.pads)
            .filter_map(|m| gate_input(host, m.id).map(|port| (m.id, port)))
            .collect()
    }

    /// Restore a module's place and mix after loading a saved set.
    pub fn restore(&mut self, host: &mut Host, id: Id, saved: &Module) -> Result<(), String> {
        let m = self.module_mut(id)?;
        m.x = saved.x;
        m.y = saved.y;
        m.pads = saved.pads;
        self.mix(host, id, saved.level, saved.mute)
    }
}
