//! Validated channel-voice note messages. Device I/O is outside this crate.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteEvent {
    On { channel: u8, key: u8, velocity: u8 },
    Off { channel: u8, key: u8 },
    AllNotesOff { channel: u8 },
}

impl NoteEvent {
    pub fn valid(self) -> bool {
        match self {
            Self::On {
                channel,
                key,
                velocity,
            } => channel < 16 && key < 128 && (1..=127).contains(&velocity),
            Self::Off { channel, key } => channel < 16 && key < 128,
            Self::AllNotesOff { channel } => channel < 16,
        }
    }

    /// Parse a complete three-byte MIDI 1.0 note or CC123 message.
    /// Note-on with velocity zero is normalized to note-off.
    pub fn from_midi(bytes: [u8; 3]) -> Option<Self> {
        let [status, a, b] = bytes;
        if a >= 128 || b >= 128 {
            return None;
        }
        let channel = status & 15;
        match status & 0xf0 {
            0x80 => Some(Self::Off { channel, key: a }),
            0x90 if b == 0 => Some(Self::Off { channel, key: a }),
            0x90 => Some(Self::On {
                channel,
                key: a,
                velocity: b,
            }),
            0xb0 if a == 123 => Some(Self::AllNotesOff { channel }),
            _ => None,
        }
    }
}
