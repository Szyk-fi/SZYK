//! Virtual pad input mapping, independent of the desktop keyboard.
use rove_core::device::PADS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Pad,
    Velocity,
    NoteRange,
}

/// Map a complete physical pad snapshot to the shared performance note bus.
/// Zero velocity releases a pad. No partial mutation on invalid input.
pub fn notes(base: u8, pads: [u8; PADS]) -> Result<[u8; 128], Error> {
    let mut result = [0; 128];
    for (index, velocity) in pads.into_iter().enumerate() {
        if velocity > 127 {
            return Err(Error::Velocity);
        }
        let slot = result
            .get_mut(usize::from(base) + index)
            .ok_or(Error::NoteRange)?;
        *slot = velocity;
    }
    Ok(result)
}

pub fn snapshot(base: u8, entries: &[(usize, u8)]) -> Result<[u8; 128], Error> {
    let mut pads = [0; PADS];
    let mut seen = [false; PADS];
    for &(index, velocity) in entries {
        let flag = seen.get_mut(index).ok_or(Error::Pad)?;
        if *flag {
            return Err(Error::Pad);
        }
        *flag = true;
        *pads.get_mut(index).ok_or(Error::Pad)? = velocity;
    }
    notes(base, pads)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_chord_and_release() {
        let chord = snapshot(36, &[(0, 100), (15, 127)]).expect("valid pads");
        assert_eq!(chord[36], 100);
        assert_eq!(chord[51], 127);
        assert_eq!(snapshot(36, &[]), Ok([0; 128]));
    }

    #[test]
    fn invalid_snapshots_are_rejected() {
        assert_eq!(snapshot(36, &[(PADS, 1)]), Err(Error::Pad));
        assert_eq!(snapshot(36, &[(0, 0), (0, 1)]), Err(Error::Pad));
        assert_eq!(snapshot(36, &[(0, 128)]), Err(Error::Velocity));
        assert_eq!(snapshot(113, &[]), Err(Error::NoteRange));
    }
}
