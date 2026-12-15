//! Trusted multi-cartridge Super Synth workspace.
//! Uses the existing control-plane Host, not a second DSP graph.
use crate::{
    app_host::{snapshot, Error as HostError, Hear, Host, Id, Modulation},
    cartridge_store::Store,
    registry::Registry,
};

pub mod plaits;
pub mod plaits_stream;
pub mod stream;
pub mod view;

const PACKAGES: [(&str, u32, &str); 7] = [
    ("rove_modal", 2, "modal_instrument"),
    ("rove_phase", 1, "phase_instrument"),
    ("rove_string", 1, "string_instrument"),
    ("rove_texture", 1, "texture_effect"),
    ("rove_morph", 1, "morph_effect"),
    ("rove_spectral", 1, "spectral_effect"),
    ("rove_super_envelope", 1, "adsr"),
];
const PATCHES: [(Id, Id); 5] = [(0, 3), (1, 3), (2, 3), (3, 4), (4, 5)];
const MODS: [Modulation; 2] = [
    Modulation {
        from: 6,
        output: "envelope",
        to: 0,
        control: "brightness",
        depth: 0.25,
    },
    Modulation {
        from: 6,
        output: "envelope",
        to: 1,
        control: "fold",
        depth: 0.2,
    },
];

#[derive(Debug)]
pub enum Error {
    Host(HostError),
    Snapshot(snapshot::Error),
    InvalidWorkspace,
    InvalidValue,
    RollbackFailed,
}

impl From<HostError> for Error {
    fn from(value: HostError) -> Self {
        Self::Host(value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Modal,
    Phase,
    String,
}

impl Layer {
    pub fn id(self) -> Id {
        match self {
            Self::Modal => 0,
            Self::Phase => 1,
            Self::String => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Macro {
    Tone,
    Motion,
    Texture,
    Morph,
    Blur,
    Freeze,
    Width,
    Master,
}

pub const MACROS: [Macro; 8] = [
    Macro::Tone,
    Macro::Motion,
    Macro::Texture,
    Macro::Morph,
    Macro::Blur,
    Macro::Freeze,
    Macro::Width,
    Macro::Master,
];

impl Macro {
    pub fn name(self) -> &'static str {
        match self {
            Self::Tone => "Tone",
            Self::Motion => "Motion",
            Self::Texture => "Texture",
            Self::Morph => "Morph",
            Self::Blur => "Blur",
            Self::Freeze => "Freeze",
            Self::Width => "Width",
            Self::Master => "Master",
        }
    }

    pub fn targets(self) -> &'static [(Id, &'static str)] {
        match self {
            Self::Tone => &[(0, "brightness"), (1, "shape")],
            Self::Motion => &[(1, "pm"), (3, "density")],
            Self::Texture => &[(3, "mix")],
            Self::Morph => &[(4, "mix")],
            Self::Blur => &[(5, "blur")],
            Self::Freeze => &[(5, "freeze")],
            Self::Width => &[(0, "spread"), (1, "spread"), (2, "spread")],
            Self::Master => &[],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MacroValue {
    pub value: f32,
    pub mixed: bool,
}

pub struct SuperSynth {
    host: Host,
}

fn normalized(host: &Host, id: Id, key: &str) -> Result<f32, Error> {
    let state = host.state(id).ok_or(Error::InvalidWorkspace)?;
    let parameter = state
        .descriptor()
        .control(key)
        .ok_or(Error::InvalidWorkspace)?
        .parameter;
    parameter
        .normalized(state.get(key).ok_or(Error::InvalidWorkspace)?)
        .map_err(|_| Error::InvalidWorkspace)
}

impl SuperSynth {
    /// Build a separate candidate workspace. A missing or incompatible
    /// cartridge never partially modifies another running host.
    pub fn new(registry: &Registry, store: &Store) -> Result<Self, Error> {
        let mut host = Host::new()?;
        for (index, (id, release, engine)) in PACKAGES.into_iter().enumerate() {
            let instance = host.launch(registry, store, id, release)?;
            if instance != index as Id
                || host.state(instance).map(|s| s.descriptor().id) != Some(engine)
            {
                return Err(Error::InvalidWorkspace);
            }
        }
        for (from, to) in PATCHES {
            host.connect_audio(from, to)?;
        }
        for id in 0..5 {
            host.monitor(id, false, Hear::Processed)?;
        }
        for route in MODS {
            host.connect_modulation(
                route.from,
                route.output,
                route.to,
                route.control,
                route.depth,
            )?;
        }
        // Start with a neutral serial FX chain; spectral latency is retained.
        for id in [3, 4] {
            host.set(registry, id, "mix", 0.0)?;
        }
        host.set(registry, 4, "gain", 1.0)?;
        host.master(0.7)?;
        host.show(0)?;
        let mut result = Self { host };
        result.set_macro(registry, Macro::Tone, 0.5)?;
        result.set_macro(registry, Macro::Motion, 0.15)?;
        result.set_macro(registry, Macro::Width, 0.5)?;
        // Start one layer only. Enable the others explicitly.
        result.set_layer_enabled(Layer::Modal, true)?;
        Ok(result)
    }

    pub fn host(&self) -> &Host {
        &self.host
    }

    /// Hand ownership to the ordinary host UI/session system.
    pub fn into_host(self) -> Host {
        self.host
    }

    pub fn set_layer_enabled(&mut self, layer: Layer, enabled: bool) -> Result<(), Error> {
        self.host.performance_target(layer.id(), enabled)?;
        Ok(())
    }

    pub fn set_layer_gain(
        &mut self,
        registry: &Registry,
        layer: Layer,
        value: f32,
    ) -> Result<(), Error> {
        // Engine gain rather than mixer fader: cable sends are pre-fader.
        self.host.set(registry, layer.id(), "gain", value)?;
        Ok(())
    }

    pub fn set_control(
        &mut self,
        registry: &Registry,
        id: Id,
        key: &str,
        normalized: f32,
    ) -> Result<(), Error> {
        self.host.set(registry, id, key, normalized)?;
        Ok(())
    }

    pub fn macro_value(&self, control: Macro) -> Result<MacroValue, Error> {
        if control == Macro::Master {
            return Ok(MacroValue {
                value: self.host.master_level(),
                mixed: false,
            });
        }
        let targets = control.targets();
        let &(id, key) = targets.first().ok_or(Error::InvalidWorkspace)?;
        let value = normalized(&self.host, id, key)?;
        let mut mixed = false;
        for &(id, key) in targets.iter().skip(1) {
            mixed |= (normalized(&self.host, id, key)? - value).abs() > 0.00001;
        }
        Ok(MacroValue { value, mixed })
    }

    /// Control-plane operation. Validate every target before the first
    /// change, and restore earlier base values if an engine rejects.
    /// Rollback cannot undo DSP time or ramp history.
    pub fn set_macro(
        &mut self,
        registry: &Registry,
        control: Macro,
        value: f32,
    ) -> Result<(), Error> {
        if !(0.0..=1.0).contains(&value) {
            return Err(Error::InvalidValue);
        }
        if control == Macro::Master {
            self.host.master(value)?;
            return Ok(());
        }
        let targets = control.targets();
        let mut old = [0.0; 3];
        for (i, &(id, key)) in targets.iter().enumerate() {
            old[i] = normalized(&self.host, id, key)?;
        }
        for (i, &(id, key)) in targets.iter().enumerate() {
            if let Err(error) = self.host.set(registry, id, key, value) {
                for (j, &(id, key)) in targets[..i].iter().enumerate().rev() {
                    if self.host.set(registry, id, key, old[j]).is_err() {
                        return Err(Error::RollbackFailed);
                    }
                }
                return Err(Error::Host(error));
            }
        }
        Ok(())
    }

    /// One shared performance chord and monophonic envelope gate.
    /// No implicit retrigger when the chord changes but remains held.
    pub fn notes(&mut self, notes: [u8; 128]) -> Result<(), Error> {
        if notes.iter().any(|&v| v > 127) {
            return Err(Error::InvalidValue);
        }
        if let Err(error) = self.host.performance_notes(notes) {
            self.host.performance_clear()?;
            self.host.signal(6, "gate", 0.0)?;
            return Err(Error::Host(error));
        }
        self.host.signal(
            6,
            "gate",
            f32::from(u8::from(notes.iter().any(|&v| v != 0))),
        )?;
        Ok(())
    }

    pub fn clear(&mut self) -> Result<(), Error> {
        self.host.performance_clear()?;
        self.host.signal(6, "gate", 0.0)?;
        Ok(())
    }

    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) -> Result<(), Error> {
        self.host.render(left, right)?;
        Ok(())
    }

    pub fn snapshot(&self) -> Result<String, Error> {
        snapshot::encode(&self.host).map_err(Error::Snapshot)
    }

    /// Restore exact releases and the fixed workspace topology. As with
    /// ordinary host recovery, subscriptions and sounding notes are off.
    /// Reject hidden mixer state which this workspace cannot display or edit.
    pub fn restore(registry: &Registry, store: &Store, text: &str) -> Result<Self, Error> {
        let host = snapshot::decode(registry, store, text).map_err(Error::Snapshot)?;
        if host.instances().count() != PACKAGES.len()
            || !host.instances().zip(PACKAGES).enumerate().all(
                |(index, ((id, p, running, level, mute, solo, _), (name, release, engine)))| {
                    id == index as Id
                        && p.id() == name
                        && p.release() == release
                        && p.engine() == engine
                        && running
                        && level == 1.0
                        && !mute
                        && !solo
                },
            )
            || !host.audio_patches().eq(PATCHES)
            || host.modulations() != MODS
            || !host
                .monitors()
                .all(|(id, direct, hear)| direct == (id == 5) && hear == Hear::Processed)
            || host.rhythm_status().is_some()
            || host.master_level() > 1.0
        {
            return Err(Error::InvalidWorkspace);
        }
        Ok(Self { host })
    }
}
