//! Control-plane simulated peripherals. No physical bus or sensor driver.
use rove_core::device::EXPANSION_SLOTS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Sensor,
    Slot,
    Occupied,
    Empty,
    Identity,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
    hand_mm: Option<u16>,
    slots: [Option<u32>; EXPANSION_SLOTS],
}

impl Device {
    /// Synthetic distance in millimetres, not a calibrated TMF8829 range.
    pub fn hand(&mut self, distance: Option<u16>) -> Result<(), Error> {
        if distance == Some(0) {
            return Err(Error::Sensor);
        }
        self.hand_mm = distance;
        Ok(())
    }

    pub fn attach(&mut self, slot: usize, identity: u32) -> Result<(), Error> {
        if identity == 0 {
            return Err(Error::Identity);
        }
        let target = self.slots.get_mut(slot).ok_or(Error::Slot)?;
        if target.is_some() {
            return Err(Error::Occupied);
        }
        *target = Some(identity);
        Ok(())
    }

    pub fn detach(&mut self, slot: usize) -> Result<(), Error> {
        let target = self.slots.get_mut(slot).ok_or(Error::Slot)?;
        if target.is_none() {
            return Err(Error::Empty);
        }
        *target = None;
        Ok(())
    }

    pub fn hand_mm(&self) -> Option<u16> {
        self.hand_mm
    }

    pub fn slots(&self) -> &[Option<u32>; EXPANSION_SLOTS] {
        &self.slots
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulated_hotplug_is_transactional() {
        let mut device = Device::default();
        for slot in 0..EXPANSION_SLOTS {
            device.attach(slot, 1).expect("free slot");
        }
        let before = device.clone();
        assert_eq!(device.attach(0, 2), Err(Error::Occupied));
        assert_eq!(device.detach(EXPANSION_SLOTS), Err(Error::Slot));
        assert_eq!(device, before);
        device.detach(0).expect("occupied");
        assert_eq!(device.detach(0), Err(Error::Empty));
        assert_eq!(device.attach(0, 0), Err(Error::Identity));
        device.attach(0, 2).expect("replacement");
        assert_eq!(device.slots()[0], Some(2));
    }

    #[test]
    fn hand_loss_and_invalid_reading() {
        let mut device = Device::default();
        device.hand(Some(250)).expect("synthetic reading");
        assert_eq!(device.hand(Some(0)), Err(Error::Sensor));
        assert_eq!(device.hand_mm(), Some(250));
        device.hand(None).expect("lost target");
        assert_eq!(device.hand_mm(), None);
    }
}
