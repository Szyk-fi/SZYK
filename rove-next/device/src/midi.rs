//! Hardware MIDI in. Notes on any channel play the selected slots, the same as
//! the pads. Running on midir's own thread; it only forwards commands.
use crate::worker::Command;
use std::sync::mpsc::Sender;

pub struct Inputs {
    _connections: Vec<midir::MidiInputConnection<()>>,
    pub names: Vec<String>,
}

/// Decode one channel-voice message into a worker command.
pub fn decode(message: &[u8]) -> Option<Command> {
    let (&status, data) = message.split_first()?;
    let key = *data.first()?;
    if key > 127 {
        return None;
    }
    match (status & 0xF0, data.get(1).copied()) {
        (0x90, Some(velocity)) if velocity > 0 && velocity <= 127 => {
            Some(Command::NoteOn { key, velocity })
        }
        (0x90, Some(0)) | (0x80, Some(_)) => Some(Command::NoteOff { key }),
        (0xB0, Some(_)) if key == 123 || key == 120 => Some(Command::AllNotesOff),
        _ => None,
    }
}

/// Connect to every input port present now. Hot-plug is not handled yet:
/// a port that appears later needs a restart.
pub fn connect_all(commands: &Sender<Command>) -> Inputs {
    let mut connections = Vec::new();
    let mut names = Vec::new();
    let Ok(probe) = midir::MidiInput::new("rove-device-probe") else {
        return Inputs {
            _connections: connections,
            names,
        };
    };
    for port in probe.ports() {
        let Ok(input) = midir::MidiInput::new("rove-device") else {
            continue;
        };
        let name = input.port_name(&port).unwrap_or_else(|_| "MIDI".into());
        let tx = commands.clone();
        let connected = input.connect(
            &port,
            "rove-device-in",
            move |_, message, _| {
                if let Some(command) = decode(message) {
                    let _ = tx.send(command);
                }
            },
            (),
        );
        if let Ok(connection) = connected {
            names.push(name);
            connections.push(connection);
        }
    }
    Inputs {
        _connections: connections,
        names,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_messages_on_any_channel_become_pad_commands() {
        assert!(matches!(
            decode(&[0x93, 60, 100]),
            Some(Command::NoteOn {
                key: 60,
                velocity: 100
            })
        ));
        assert!(matches!(
            decode(&[0x90, 60, 0]),
            Some(Command::NoteOff { key: 60 })
        ));
        assert!(matches!(
            decode(&[0x8F, 61, 40]),
            Some(Command::NoteOff { key: 61 })
        ));
        assert!(matches!(
            decode(&[0xB0, 123, 0]),
            Some(Command::AllNotesOff)
        ));
        assert!(decode(&[0xB0, 1, 64]).is_none());
        assert!(decode(&[0x90, 200, 10]).is_none());
        assert!(decode(&[0x90]).is_none());
        assert!(decode(&[]).is_none());
    }
}
