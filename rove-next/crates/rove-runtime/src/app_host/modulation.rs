//! Preview block-rate CV modulation. The stored base parameter never changes.
use super::{Engine, Error, Host, Id};
use crate::registry::State;
use rove_sdk::{app::Update, signal::Kind};

pub const MAX_MODULATIONS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Modulation {
    pub from: Id,
    pub output: &'static str,
    pub to: Id,
    pub control: &'static str,
    pub depth: f32,
}

pub(super) fn supported_controls(state: &State, engine: &Engine) -> Vec<&'static str> {
    state
        .descriptor()
        .controls
        .iter()
        .filter(|c| c.update == Update::Live && engine.supports_modulation(c.local_id))
        .map(|c| c.parameter.id)
        .collect()
}

impl Host {
    pub fn modulation_sources(&self) -> impl Iterator<Item = (Id, &'static str)> + '_ {
        self.instances.iter().flat_map(|(&id, i)| {
            i.state.signal_ports().into_iter().flat_map(move |ports| {
                ports
                    .outputs
                    .iter()
                    .filter(|p| p.kind == Kind::Cv)
                    .map(move |p| (id, p.id))
            })
        })
    }

    pub fn modulation_targets(&self) -> impl Iterator<Item = (Id, &'static str)> + '_ {
        self.instances
            .iter()
            .flat_map(|(&id, i)| i.modulation_controls.iter().map(move |&key| (id, key)))
    }

    pub fn gate_inputs(&self) -> impl Iterator<Item = (Id, &'static str)> + '_ {
        self.instances
            .iter()
            .filter(|(_, i)| i.engine.is_some())
            .flat_map(|(&id, i)| {
                i.state.signal_ports().into_iter().flat_map(move |ports| {
                    ports
                        .inputs
                        .iter()
                        .filter(|p| p.kind == Kind::Gate)
                        .map(move |p| (id, p.id))
                })
            })
    }

    pub fn modulations(&self) -> &[Modulation] {
        &self.modulations
    }

    pub fn connect_modulation(
        &mut self,
        from: Id,
        output: &str,
        to: Id,
        control: &str,
        depth: f32,
    ) -> Result<(), Error> {
        if self
            .hand
            .routes
            .iter()
            .any(|r| r.to == to && r.control == control)
            || !(-1.0..=1.0).contains(&depth)
            || self
                .modulations
                .iter()
                .any(|m| m.to == to && m.control == control)
        {
            return Err(Error::InvalidPatch);
        }
        if self.modulations.len() + self.hand.routes.len() >= MAX_MODULATIONS {
            return Err(Error::Capacity);
        }
        let (_, output) = self
            .modulation_sources()
            .find(|&(id, name)| id == from && name == output)
            .ok_or(Error::InvalidPatch)?;
        let (_, control) = self
            .modulation_targets()
            .find(|&(id, name)| id == to && name == control)
            .ok_or(Error::InvalidPatch)?;
        self.modulations.push(Modulation {
            from,
            output,
            to,
            control,
            depth,
        });
        Ok(())
    }

    pub(super) fn set_effective(&mut self, route: Modulation, cv: f32) -> Result<(), Error> {
        let target = self
            .instances
            .get_mut(&route.to)
            .ok_or(Error::UnknownInstance)?;
        let Some(engine) = &mut target.engine else {
            return Ok(());
        };
        let control = target
            .state
            .descriptor()
            .control(route.control)
            .ok_or(Error::InvalidControl)?;
        engine
            .modulation(control.local_id, route.depth * Kind::Cv.sanitize(cv))
            .map_err(Error::Engine)
    }

    pub fn disconnect_modulation(&mut self, to: Id, control: &str) -> Result<(), Error> {
        let index = self
            .modulations
            .iter()
            .position(|m| m.to == to && m.control == control)
            .ok_or(Error::InvalidPatch)?;
        self.set_effective(self.modulations[index], 0.0)?;
        self.modulations.remove(index);
        Ok(())
    }

    pub(super) fn remove_modulations(&mut self, id: Id) -> Result<(), Error> {
        if !self.instances.contains_key(&id) {
            return Err(Error::UnknownInstance);
        }
        for index in 0..self.modulations.len() {
            let route = self.modulations[index];
            if route.from == id {
                self.set_effective(route, 0.0)?;
            }
        }
        self.modulations.retain(|m| m.from != id && m.to != id);
        Ok(())
    }

    pub fn modulation_value(&self, from: Id, output: &str) -> Result<f32, Error> {
        let source = self.instances.get(&from).ok_or(Error::UnknownInstance)?;
        if !source.state.signal_ports().is_some_and(|ports| {
            ports
                .outputs
                .iter()
                .any(|p| p.id == output && p.kind == Kind::Cv)
        }) {
            return Err(Error::InvalidPatch);
        }
        source.engine.as_ref().map_or(Ok(0.0), |engine| {
            engine.output(output).map_err(Error::Engine)
        })
    }

    /// Apply the previous rendered block's final CV sample. No allocation,
    /// graph rebuild, or state mutation of the saved base controls.
    pub(super) fn apply_modulations(&mut self) -> Result<(), Error> {
        for index in 0..self.modulations.len() {
            let route = self.modulations[index];
            let cv = self.modulation_value(route.from, route.output)?;
            self.set_effective(route, cv)?;
        }
        self.apply_hand()?;
        Ok(())
    }
}
