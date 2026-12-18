//! Device settings kept between runs: which audio devices to use, which
//! input channels feed the apps, and the learned footswitches.
//!
//! A plain text file beside the store ("ROVE-SETTINGS 1", then one
//! `key value` line each). Unknown lines are skipped so an older build can
//! read a newer file. Empty device names mean "the system default".
use crate::footswitch::Footswitches;
use std::path::{Path, PathBuf};

const HEADER: &str = "ROVE-SETTINGS 1";

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub output: String,
    pub input: String,
    /// "off", "1", "2", "1-2", "3-4"... as printed on the interface.
    pub channels: String,
    pub switches: Footswitches,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            output: String::new(),
            input: String::new(),
            channels: "1".into(),
            switches: Footswitches::default(),
        }
    }
}

/// The settings file for a store folder.
pub fn path(store: &Path) -> PathBuf {
    match store.file_name().and_then(|n| n.to_str()) {
        Some("store") | None => store.with_file_name("settings.txt"),
        Some(name) => store.with_file_name(format!("{name}-settings.txt")),
    }
}

impl Settings {
    pub fn encode(&self) -> String {
        let mut out = format!("{HEADER}\n");
        // Device names are single lines; anything after the key is the name.
        out.push_str(&format!("output {}\n", self.output));
        out.push_str(&format!("input {}\n", self.input));
        out.push_str(&format!("channels {}\n", self.channels));
        out.push_str(&self.switches.encode());
        out
    }

    pub fn decode(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()? != HEADER {
            return None;
        }
        let mut s = Self::default();
        for line in lines {
            if s.switches.decode_line(line) {
                continue;
            }
            let (key, value) = line.split_once(' ').unwrap_or((line, ""));
            match key {
                "output" => s.output = value.to_string(),
                "input" => s.input = value.to_string(),
                "channels" if !value.is_empty() => s.channels = value.to_string(),
                _ => {}
            }
        }
        Some(s)
    }

    /// The saved settings, or defaults when there are none (or they do not
    /// read).
    pub fn load(store: &Path) -> Self {
        std::fs::read_to_string(path(store))
            .ok()
            .and_then(|t| Self::decode(&t))
            .unwrap_or_default()
    }

    pub fn save(&self, store: &Path) -> Result<(), String> {
        let file = path(store);
        let temp = file.with_extension("tmp");
        std::fs::write(&temp, self.encode()).map_err(|e| format!("settings: {e}"))?;
        std::fs::rename(&temp, &file).map_err(|e| format!("settings: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::footswitch::{FootAction, Trigger};

    #[test]
    fn settings_round_trip_and_unknown_lines_are_skipped() {
        let mut s = Settings {
            output: "Scarlett 18i20 USB".into(),
            input: "Scarlett 18i20 USB".into(),
            channels: "3-4".into(),
            ..Settings::default()
        };
        s.switches.bind(FootAction::Loop(0), Trigger::Cc(0, 20));
        let text = s.encode() + "future thing\n";
        assert_eq!(Settings::decode(&text), Some(s));
        assert_eq!(Settings::decode("not settings"), None);
        let d = Settings::decode("ROVE-SETTINGS 1\noutput \n").expect("defaults");
        assert_eq!(d, Settings::default());
    }

    #[test]
    fn the_file_sits_beside_the_store() {
        assert_eq!(
            path(Path::new("/a/store")),
            PathBuf::from("/a/settings.txt")
        );
        assert_eq!(
            path(Path::new("/tmp/dstore")),
            PathBuf::from("/tmp/dstore-settings.txt")
        );
    }
}
