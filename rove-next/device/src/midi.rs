//! Hardware MIDI in. Notes on any channel play the pads' apps, the same as
//! the pads; learned footswitches become footswitch commands. Running on
//! midir's own threads; they only forward commands.
use crate::{
    footswitch::{Heard, Shared},
    worker::Command,
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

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

/// How often to look for MIDI devices that appeared or went away: a
/// Bluetooth footswitch (an AIRSTEP) often connects after ROVE starts.
const RESCAN: Duration = Duration::from_secs(2);

/// MIDI input from every connected port, kept up to date on its own thread.
pub struct Inputs {
    names: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Inputs {
    /// Ports connected right now.
    pub fn names(&self) -> Vec<String> {
        self.names.lock().map(|n| n.clone()).unwrap_or_default()
    }
}

impl Drop for Inputs {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Route one message: a learned footswitch, or notes for the pads' apps.
fn route(message: &[u8], switches: &Shared, commands: &Sender<Command>) {
    let heard = switches
        .lock()
        .map(|mut f| f.hear(message))
        .unwrap_or(Heard::Pass);
    let command = match heard {
        Heard::Action(action) => Some(Command::Foot(action)),
        Heard::Swallowed => None,
        Heard::Pass => decode(message),
    };
    if let Some(command) = command {
        let _ = commands.send(command);
    }
}

/// Connect to every input port, and keep connecting ports that appear.
pub fn start(commands: Sender<Command>, switches: Shared) -> Inputs {
    let names = Arc::new(Mutex::new(Vec::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let (shown, stopping) = (Arc::clone(&names), Arc::clone(&stop));
    let thread = thread::Builder::new()
        .name("rove-midi".into())
        .spawn(move || {
            let mut open: Vec<(String, midir::MidiInputConnection<()>)> = Vec::new();
            while !stopping.load(Ordering::Relaxed) {
                let present: Vec<String> = midir::MidiInput::new("rove-device-probe")
                    .map(|probe| {
                        probe
                            .ports()
                            .iter()
                            .filter_map(|p| probe.port_name(p).ok())
                            .collect()
                    })
                    .unwrap_or_default();
                open.retain(|(name, _)| present.contains(name));
                for name in present {
                    if open.iter().any(|(n, _)| *n == name) {
                        continue;
                    }
                    let Ok(input) = midir::MidiInput::new("rove-device") else {
                        continue;
                    };
                    let Some(port) = input
                        .ports()
                        .into_iter()
                        .find(|p| input.port_name(p).is_ok_and(|n| n == name))
                    else {
                        continue;
                    };
                    let (tx, sw) = (commands.clone(), Arc::clone(&switches));
                    let connected = input.connect(
                        &port,
                        "rove-device-in",
                        move |_, message, _| route(message, &sw, &tx),
                        (),
                    );
                    if let Ok(connection) = connected {
                        open.push((name, connection));
                    }
                }
                if let Ok(mut list) = shown.lock() {
                    *list = open.iter().map(|(n, _)| n.clone()).collect();
                }
                let mut waited = Duration::ZERO;
                while waited < RESCAN && !stopping.load(Ordering::Relaxed) {
                    thread::sleep(Duration::from_millis(100));
                    waited += Duration::from_millis(100);
                }
            }
        })
        .ok();
    Inputs {
        names,
        stop,
        thread,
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
