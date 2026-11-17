//! ORRERY's MIDI notes out. The audio thread only pushes packed events into `Shared`'s lock-free queue; a small sender
//! thread owns the connection and writes them. It connects to ONE port, the one the player picks on the MIDI PORT row
//! (never to every port, and by default to none, so a controller or a synth never gets notes it was not asked for).
//! The thread also lists the ports now and then, off the screen thread, and ends when the app lets go of `Shared`.

use super::engine::{midi_decode, Shared};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
pub struct MidiLink {
    /// The port names the sender last saw.
    pub ports: Arc<Mutex<Vec<String>>>,
    /// The port the player chose ("" for none).
    pub want: Arc<Mutex<String>>,
    /// True while a connection is open.
    pub open: Arc<std::sync::atomic::AtomicBool>,
}

impl MidiLink {
    pub fn new() -> MidiLink {
        MidiLink { ports: Arc::new(Mutex::new(Vec::new())), want: Arc::new(Mutex::new(String::new())), open: Arc::new(std::sync::atomic::AtomicBool::new(false)) }
    }

    /// Starts the sender thread (the tests do not: they read the queue themselves).
    pub fn spawn(&self, sh: &Arc<Shared>) {
        let (link, weak) = (self.clone(), Arc::downgrade(sh));
        let _ = std::thread::Builder::new().name("orrery-midi".into()).spawn(move || link.run(weak));
    }

    pub fn names(&self) -> Vec<String> {
        self.ports.lock().map(|p| p.clone()).unwrap_or_default()
    }
    pub fn chosen(&self) -> String {
        self.want.lock().map(|w| w.clone()).unwrap_or_default()
    }
    pub fn choose(&self, name: &str) {
        if let Ok(mut w) = self.want.lock() {
            *w = name.to_string();
        }
    }
    /// Steps the choice through NONE and the ports found (a port that has gone stays listed while it is chosen).
    pub fn step(&self, d: i32) {
        let mut all = vec![String::new()];
        all.extend(self.names());
        let cur = self.chosen();
        if !cur.is_empty() && !all.contains(&cur) {
            all.push(cur.clone());
        }
        let at = all.iter().position(|n| *n == cur).unwrap_or(0) as i32;
        let to = (at + d.signum()).rem_euclid(all.len() as i32) as usize;
        self.choose(&all[to]);
    }

    fn run(self, weak: std::sync::Weak<Shared>) {
        use midir::{MidiOutput, MidiOutputConnection};
        let mut conn: Option<(String, MidiOutputConnection)> = None;
        let mut ticks = 0u32;
        loop {
            std::thread::sleep(Duration::from_millis(2));
            let Some(sh) = weak.upgrade() else { break };
            // events first: they are the time-critical part
            while let Some(w) = sh.midi_pop() {
                let (on, _ring, ch, note, vel) = midi_decode(w);
                if let Some((_, c)) = conn.as_mut() {
                    let status = (if on { 0x90 } else { 0x80 }) | (ch.clamp(1, 16) - 1);
                    let _ = c.send(&[status, note & 127, if on { vel.clamp(1, 127) } else { 0 }]);
                }
            }
            drop(sh);
            ticks += 1;
            if ticks % 500 == 1 {
                if let Ok(out) = MidiOutput::new("Portamax ORRERY") {
                    let names: Vec<String> = out.ports().iter().filter_map(|p| out.port_name(p).ok()).collect();
                    if let Ok(mut p) = self.ports.lock() {
                        *p = names;
                    }
                }
            }
            let want = self.chosen();
            let have = conn.as_ref().map(|(n, _)| n.clone()).unwrap_or_default();
            if want != have {
                if let Some((_, c)) = conn.take() {
                    c.close();
                }
                if !want.is_empty() {
                    if let Ok(out) = MidiOutput::new("Portamax ORRERY") {
                        if let Some(p) = out.ports().into_iter().find(|p| out.port_name(p).ok().as_deref() == Some(want.as_str())) {
                            if let Ok(c) = out.connect(&p, "orrery") {
                                conn = Some((want.clone(), c));
                            }
                        }
                    }
                }
                self.open.store(conn.is_some(), std::sync::atomic::Ordering::Relaxed);
            }
        }
        if let Some((_, c)) = conn.take() {
            c.close();
        }
    }
}

impl Default for MidiLink {
    fn default() -> Self {
        MidiLink::new()
    }
}
