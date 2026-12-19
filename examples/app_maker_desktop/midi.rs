//! MIDI input for auditioning: an Ableton Push 2 (or any MIDI keyboard) plays App Maker's 16 pads.
//!
//! The Push's bottom-left 4x4 pads are ROVE's pad grid, the same notes the simulator uses
//! (`controller::GRID_NOTES`, pad 1 top-left), and they light up so you can see where to play.
//! Any other input plays the pads from note 36 (C2) upward, one pad per semitone.
//! midir callbacks run on midir's own thread; they only flip atomics the UI timer reads.
use portamax_sim::controller::GRID_NOTES;
use std::sync::{atomic::{AtomicBool, Ordering}, Arc};

pub struct Midi {
    pub held: Arc<[AtomicBool; 16]>,
    _inputs: Vec<midir::MidiInputConnection<()>>,
    push_out: Option<midir::MidiOutputConnection>,
    lit: [bool; 16],
    pub ports: Vec<String>,
}

fn is_push(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("push 2") || n.contains("push2")
}

/// Which pad a note plays: Push pads by ROVE's grid, other devices from C2 up.
pub fn pad_for(note: u8, push: bool) -> Option<usize> {
    if push { GRID_NOTES.iter().position(|n| *n == note) } else { note.checked_sub(36).map(usize::from).filter(|p| *p < 16) }
}

// Push 2's default palette: 125 is blue, 122 white (Ableton push-interface docs, "Default color palette").
const IDLE: u8 = 125;
const LIT: u8 = 122;

impl Midi {
    pub fn start() -> Self {
        let held: Arc<[AtomicBool; 16]> = Arc::new(std::array::from_fn(|_| AtomicBool::new(false)));
        let mut inputs = Vec::new();
        let mut ports = Vec::new();
        if let Ok(probe) = midir::MidiInput::new("App Maker probe") {
            for port in probe.ports() {
                let Ok(name) = probe.port_name(&port) else { continue };
                // The Push's User port repeats its pads; one port per device is enough.
                if is_push(&name) && name.to_lowercase().contains("user") { continue; }
                let push = is_push(&name);
                let Ok(input) = midir::MidiInput::new("App Maker") else { continue };
                let h = held.clone();
                let conn = input.connect(&port, "app-maker-in", move |_, msg, _| {
                    if msg.len() < 3 { return; }
                    let on = msg[0] & 0xf0 == 0x90 && msg[2] > 0;
                    let off = msg[0] & 0xf0 == 0x80 || (msg[0] & 0xf0 == 0x90 && msg[2] == 0);
                    if let (true, Some(p)) = (on || off, pad_for(msg[1], push)) { h[p].store(on, Ordering::Relaxed); }
                }, ());
                if let Ok(c) = conn { ports.push(name); inputs.push(c); }
            }
        }
        let push_out = midir::MidiOutput::new("App Maker").ok().and_then(|out| {
            let port = out.ports().into_iter().find(|p| out.port_name(p).map(|n| is_push(&n) && !n.to_lowercase().contains("user")).unwrap_or(false))?;
            out.connect(&port, "app-maker-leds").ok()
        });
        let mut m = Midi { held, _inputs: inputs, push_out, lit: [true; 16], ports };
        m.show([false; 16]);
        m
    }

    /// Light the 16 audition pads on the Push: blue, white while held. Only changed pads are sent.
    pub fn show(&mut self, down: [bool; 16]) {
        let Some(out) = self.push_out.as_mut() else { return };
        for (i, d) in down.iter().enumerate() {
            if self.lit[i] != *d {
                let _ = out.send(&[0x90, GRID_NOTES[i], if *d { LIT } else { IDLE }]);
                self.lit[i] = *d;
            }
        }
    }

    pub fn pads(&self) -> [bool; 16] { std::array::from_fn(|i| self.held[i].load(Ordering::Relaxed)) }
}

impl Drop for Midi {
    fn drop(&mut self) {
        if let Some(out) = self.push_out.as_mut() { for n in GRID_NOTES { let _ = out.send(&[0x90, n, 0]); } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn push_pads_follow_the_rove_grid_and_keyboards_start_at_c2() {
        assert_eq!(pad_for(60, true), Some(0), "Push note 60 is ROVE pad 1, top-left");
        assert_eq!(pad_for(39, true), Some(15));
        assert_eq!(pad_for(64, true), None, "outside the 4x4 block");
        assert_eq!(pad_for(36, false), Some(0));
        assert_eq!(pad_for(51, false), Some(15));
        assert_eq!(pad_for(52, false), None);
    }
}
