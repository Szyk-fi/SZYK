//! Transient synthetic hand modulation; never persisted as a base control.
use super::{Error, Host, Id, Modulation, MAX_MODULATIONS};

#[derive(Default)]
pub(super) struct HandRoutes {
    pub(super) routes: Vec<Modulation>,
    distance: Option<u16>,
}

fn proximity(distance: Option<u16>) -> f32 {
    distance.map_or(0.0, |mm| 1.0 - (f32::from(mm) / 2000.0).min(1.0))
}

impl Host {
    pub fn hand_modulations(&self) -> &[Modulation] {
        &self.hand.routes
    }

    pub fn hand_distance(&mut self, distance: Option<u16>) -> Result<(), Error> {
        if distance == Some(0) {
            return Err(Error::InvalidControl);
        }
        self.hand.distance = distance;
        Ok(())
    }

    pub fn connect_hand(&mut self, to: Id, control: &str, depth: f32) -> Result<(), Error> {
        if !(-1.0..=1.0).contains(&depth)
            || self
                .hand
                .routes
                .iter()
                .chain(&self.modulations)
                .any(|r| r.to == to && r.control == control)
        {
            return Err(Error::InvalidPatch);
        }
        if self.hand.routes.len() + self.modulations.len() >= MAX_MODULATIONS {
            return Err(Error::Capacity);
        }
        let (_, control) = self
            .modulation_targets()
            .find(|&(id, name)| id == to && name == control)
            .ok_or(Error::InvalidPatch)?;
        self.hand.routes.push(Modulation {
            from: Id::MAX,
            output: "hand",
            to,
            control,
            depth,
        });
        Ok(())
    }

    pub fn disconnect_hand(&mut self, to: Id, control: &str) -> Result<(), Error> {
        let index = self
            .hand
            .routes
            .iter()
            .position(|r| r.to == to && r.control == control)
            .ok_or(Error::InvalidPatch)?;
        self.set_effective(self.hand.routes[index], 0.0)?;
        self.hand.routes.remove(index);
        Ok(())
    }

    pub(super) fn apply_hand(&mut self) -> Result<(), Error> {
        let cv = proximity(self.hand.distance);
        for index in 0..self.hand.routes.len() {
            self.set_effective(self.hand.routes[index], cv)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracking_loss_is_neutral() {
        assert_eq!(proximity(None), 0.0);
        assert_eq!(proximity(Some(1000)), 0.5);
        assert_eq!(proximity(Some(2000)), 0.0);
        assert_eq!(proximity(Some(u16::MAX)), 0.0);
    }
}
