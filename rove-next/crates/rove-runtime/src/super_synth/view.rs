//! Renderer-neutral Super Synth panel. No separate DSP or engine state.
use super::{normalized, Error, Layer, Macro, MacroValue, SuperSynth, MACROS};
use crate::{
    app_host::Id,
    launcher_view::{controls, ControlView, Orientation},
    mobile_shell::Layout,
};

#[derive(Clone, Debug)]
pub struct LayerView {
    pub layer: Layer,
    pub title: String,
    pub enabled: bool,
    pub gain: f32,
    pub peak: f32,
    pub controls: Vec<ControlView>,
}

#[derive(Clone, Debug)]
pub struct EffectView {
    pub instance: Id,
    pub title: String,
    pub peak: f32,
    pub controls: Vec<ControlView>,
}

#[derive(Clone, Copy, Debug)]
pub struct MacroView {
    pub control: Macro,
    pub name: &'static str,
    pub state: MacroValue,
}

#[derive(Clone, Debug)]
pub struct View {
    pub layout: Layout,
    pub layers: Vec<LayerView>,
    pub effects: Vec<EffectView>,
    pub macros: Vec<MacroView>,
    pub envelope: Vec<ControlView>,
    pub envelope_level: f32,
}

impl SuperSynth {
    /// This view is rebuilt on the control plane, never during audio rendering.
    pub fn view(&self, orientation: Orientation) -> Result<View, Error> {
        let host = self.host();
        let mut layers = Vec::with_capacity(3);
        for layer in [Layer::Modal, Layer::Phase, Layer::String] {
            let id = layer.id();
            let (_, package, _, _, _, _, peak) = host
                .instances()
                .find(|row| row.0 == id)
                .ok_or(Error::InvalidWorkspace)?;
            let state = host.state(id).ok_or(Error::InvalidWorkspace)?;
            layers.push(LayerView {
                layer,
                title: package.title().to_owned(),
                enabled: host
                    .performance_routes()
                    .any(|(target, on)| target == id && on),
                gain: normalized(host, id, "gain")?,
                peak,
                controls: controls(state),
            });
        }
        let mut effects = Vec::with_capacity(3);
        for id in 3..6 {
            let (_, package, _, _, _, _, peak) = host
                .instances()
                .find(|row| row.0 == id)
                .ok_or(Error::InvalidWorkspace)?;
            let state = host.state(id).ok_or(Error::InvalidWorkspace)?;
            effects.push(EffectView {
                instance: id,
                title: package.title().to_owned(),
                peak,
                controls: controls(state),
            });
        }
        let mut macros = Vec::with_capacity(MACROS.len());
        for control in MACROS {
            macros.push(MacroView {
                control,
                name: control.name(),
                state: self.macro_value(control)?,
            });
        }
        Ok(View {
            layout: Layout::new(orientation),
            layers,
            effects,
            macros,
            envelope: controls(host.state(6).ok_or(Error::InvalidWorkspace)?),
            envelope_level: host.modulation_value(6, "envelope")?,
        })
    }
}
