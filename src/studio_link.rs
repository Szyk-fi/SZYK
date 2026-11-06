//! The Studio's door into every other app. Any app that makes sound is a
//! Studio track source through the audio bus; this is the small shared
//! state that lets the rest of the device reach the Studio without being
//! on its screen: the Mixer arms an app's track with one tap, and arming
//! asks the registry to build and keep the Studio awake, so the take starts
//! from wherever you are.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

pub struct StudioLink {
    /// App names armed for recording, in arming order (track order).
    armed: Mutex<Vec<String>>,
    /// Set when something outside the Studio wants it running.
    wanted: AtomicBool,
    /// The Studio's transport as it is, for the Mixer's light.
    recording: AtomicBool,
    playing: AtomicBool,
}

pub const MAX_TRACKS: usize = 8;

impl StudioLink {
    pub fn new() -> Self {
        Self { armed: Mutex::new(Vec::new()), wanted: AtomicBool::new(false), recording: AtomicBool::new(false), playing: AtomicBool::new(false) }
    }

    /// Arms (or disarms) `name` for the Studio's next take. Arming wakes the Studio.
    pub fn toggle_arm(&self, name: &str) -> bool {
        let mut armed = self.armed.lock().unwrap();
        if let Some(i) = armed.iter().position(|n| n == name) {
            armed.remove(i);
            false
        } else {
            if armed.len() >= MAX_TRACKS {
                return false;
            }
            armed.push(name.to_string());
            self.wanted.store(true, Ordering::Release);
            true
        }
    }

    pub fn is_armed(&self, name: &str) -> bool {
        self.armed.lock().unwrap().iter().any(|n| n == name)
    }

    pub fn armed(&self) -> Vec<String> {
        self.armed.lock().unwrap().clone()
    }

    pub fn set_armed(&self, names: Vec<String>) {
        *self.armed.lock().unwrap() = names;
    }

    /// Whether something wants the Studio running (an armed track).
    pub fn wanted(&self) -> bool {
        self.wanted.load(Ordering::Acquire) || !self.armed.lock().unwrap().is_empty()
    }

    pub fn set_transport(&self, playing: bool, recording: bool) {
        self.playing.store(playing, Ordering::Relaxed);
        self.recording.store(recording, Ordering::Relaxed);
    }

    pub fn recording(&self) -> bool {
        self.recording.load(Ordering::Relaxed)
    }

    pub fn playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }
}

impl Default for StudioLink {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arming_from_outside_wakes_the_studio_and_keeps_track_order() {
        let link = StudioLink::new();
        assert!(!link.wanted());
        assert!(link.toggle_arm("Plaits"));
        assert!(link.toggle_arm("Rings"));
        assert!(link.wanted());
        assert_eq!(link.armed(), vec!["Plaits".to_string(), "Rings".to_string()]);
        assert!(!link.toggle_arm("Plaits"), "a second tap disarms");
        assert_eq!(link.armed(), vec!["Rings".to_string()]);
        for i in 0..MAX_TRACKS {
            link.toggle_arm(&format!("App {i}"));
        }
        assert_eq!(link.armed().len(), MAX_TRACKS, "no more than the Studio has tracks");
    }
}
