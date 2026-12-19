//! Footswitches: any MIDI foot controller (an XSONIC AIRSTEP, say) drives
//! Busker's loops and the pedals' on/off switches.
//!
//! Switches are learned, not assumed: a controller can be set to send a
//! program change, a control change or a note per switch, and the AIRSTEP
//! Kat edition ships set up for a Boss Katana. So the player picks an action,
//! presses a switch, and whatever that switch sends is bound to the action.
//! A control change counts as a press when its value is 64 or more, so a
//! switch in momentary mode (127 down, 0 up) fires once per stomp; every
//! other message must repeat exactly.
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FootAction {
    /// A loop's big button (record, play, overdub).
    Loop(usize),
    /// Undo on the loop pressed last.
    Undo,
    /// Stop every loop.
    StopAll,
    /// A pedal's footswitch, counted along the board from 0.
    Pedal(usize),
}

pub const ACTIONS: [FootAction; 10] = [
    FootAction::Loop(0),
    FootAction::Loop(1),
    FootAction::Loop(2),
    FootAction::Loop(3),
    FootAction::Undo,
    FootAction::StopAll,
    FootAction::Pedal(0),
    FootAction::Pedal(1),
    FootAction::Pedal(2),
    FootAction::Pedal(3),
];

impl FootAction {
    pub fn label(self) -> String {
        match self {
            Self::Loop(n) => format!("Loop {}", n + 1),
            Self::Undo => "Undo last loop".into(),
            Self::StopAll => "Stop all loops".into(),
            Self::Pedal(n) => format!("Pedal {} on/off", n + 1),
        }
    }

    fn key(self) -> String {
        match self {
            Self::Loop(n) => format!("loop{}", n + 1),
            Self::Undo => "undo".into(),
            Self::StopAll => "stopall".into(),
            Self::Pedal(n) => format!("pedal{}", n + 1),
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        ACTIONS.into_iter().find(|a| a.key() == key)
    }
}

/// What a switch sends, as learned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// A control change: channel 0..15 and controller number.
    Cc(u8, u8),
    /// Any other message, matched byte for byte (program change, note on,
    /// a short SysEx).
    Exact(Vec<u8>),
}

/// The longest message learned exactly. Longer SysEx (dumps) is ignored.
const MAX_EXACT: usize = 16;

impl Trigger {
    /// The trigger a press sends, if `message` is one. Releases (note off,
    /// a control change below 64) and clock or sensing bytes are not.
    pub fn from_press(message: &[u8]) -> Option<Self> {
        let (&status, data) = message.split_first()?;
        match status & 0xF0 {
            0xB0 => {
                let (&number, &value) = (data.first()?, data.get(1)?);
                (value >= 64 && number < 120).then_some(Self::Cc(status & 0x0F, number))
            }
            0x90 if data.get(1).is_some_and(|v| *v > 0) => {
                Some(Self::Exact(vec![status, *data.first()?]))
            }
            0xC0 => Some(Self::Exact(vec![status, *data.first()?])),
            0xF0 if status == 0xF0 && message.len() <= MAX_EXACT => {
                Some(Self::Exact(message.to_vec()))
            }
            _ => None,
        }
    }

    /// Short text for the settings list, channels counted from 1.
    pub fn describe(&self) -> String {
        match self {
            Self::Cc(ch, n) => format!("CC {n} · ch {}", ch + 1),
            Self::Exact(bytes) => match bytes.first().map(|s| s & 0xF0) {
                Some(0xC0) => format!(
                    "Program {} · ch {}",
                    bytes.get(1).copied().unwrap_or(0) + 1,
                    (bytes[0] & 0x0F) + 1
                ),
                Some(0x90) => format!(
                    "Note {} · ch {}",
                    bytes.get(1).copied().unwrap_or(0),
                    (bytes[0] & 0x0F) + 1
                ),
                _ => format!("SysEx ({} bytes)", bytes.len()),
            },
        }
    }

    fn encode(&self) -> String {
        match self {
            Self::Cc(ch, n) => format!("cc {ch} {n}"),
            Self::Exact(bytes) => {
                let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
                format!("exact {}", hex.join(" "))
            }
        }
    }

    fn decode(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        match words.next()? {
            "cc" => {
                let ch: u8 = words.next()?.parse().ok()?;
                let n: u8 = words.next()?.parse().ok()?;
                (ch < 16 && n < 120).then_some(Self::Cc(ch, n))
            }
            "exact" => {
                let bytes: Option<Vec<u8>> =
                    words.map(|w| u8::from_str_radix(w, 16).ok()).collect();
                let bytes = bytes?;
                (!bytes.is_empty() && bytes.len() <= MAX_EXACT && bytes[0] >= 0x80)
                    .then_some(Self::Exact(bytes))
            }
            _ => None,
        }
    }
}

/// Learned switches, and the action waiting for a switch while learning.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Footswitches {
    pub bindings: Vec<(FootAction, Trigger)>,
    pub learning: Option<FootAction>,
}

/// What MIDI input should do with one message.
#[derive(Debug, PartialEq, Eq)]
pub enum Heard {
    /// A bound switch was pressed.
    Action(FootAction),
    /// The message was a learned switch's release, or taken for learning:
    /// it must not also play notes.
    Swallowed,
    /// Not a footswitch: play it as usual.
    Pass,
}

impl Footswitches {
    pub fn trigger(&self, action: FootAction) -> Option<&Trigger> {
        self.bindings
            .iter()
            .find(|(a, _)| *a == action)
            .map(|(_, t)| t)
    }

    /// Bind `trigger` to `action`. A switch drives one action, so it is
    /// taken off any other action first.
    pub fn bind(&mut self, action: FootAction, trigger: Trigger) {
        self.bindings.retain(|(a, t)| *a != action && *t != trigger);
        self.bindings.push((action, trigger));
    }

    pub fn clear(&mut self, action: FootAction) {
        self.bindings.retain(|(a, _)| *a != action);
    }

    /// Route one incoming message.
    pub fn hear(&mut self, message: &[u8]) -> Heard {
        let press = Trigger::from_press(message);
        if let Some(action) = self.learning {
            if let Some(trigger) = press {
                self.bind(action, trigger);
                self.learning = None;
                return Heard::Swallowed;
            }
        }
        if let Some(trigger) = &press {
            if let Some((action, _)) = self.bindings.iter().find(|(_, t)| t == trigger) {
                return Heard::Action(*action);
            }
        }
        // The release half of a bound switch.
        let release = match (message.first().map(|s| s & 0xF0), message.get(1)) {
            (Some(0xB0), Some(&n)) => Some(Trigger::Cc(message[0] & 0x0F, n)),
            (Some(0x80), Some(&n)) | (Some(0x90), Some(&n)) => {
                Some(Trigger::Exact(vec![0x90 | (message[0] & 0x0F), n]))
            }
            _ => None,
        };
        if release.is_some_and(|r| self.bindings.iter().any(|(_, t)| *t == r)) {
            return Heard::Swallowed;
        }
        Heard::Pass
    }

    /// One line per binding, for the settings file.
    pub fn encode(&self) -> String {
        self.bindings
            .iter()
            .map(|(a, t)| format!("switch {} {}\n", a.key(), t.encode()))
            .collect()
    }

    /// Read `switch` lines; anything else is left to the caller.
    pub fn decode_line(&mut self, line: &str) -> bool {
        let Some(rest) = line.strip_prefix("switch ") else {
            return false;
        };
        let Some((key, trigger)) = rest.split_once(' ') else {
            return false;
        };
        match (FootAction::from_key(key), Trigger::decode(trigger)) {
            (Some(a), Some(t)) => {
                self.bind(a, t);
                true
            }
            _ => false,
        }
    }
}

/// Shared between the MIDI thread (which routes messages) and the UI (which
/// shows and edits bindings). Neither is the audio thread.
pub type Shared = Arc<Mutex<Footswitches>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_learned_switch_fires_its_action_and_its_release_is_swallowed() {
        let mut f = Footswitches {
            learning: Some(FootAction::Loop(0)),
            ..Default::default()
        };
        assert_eq!(f.hear(&[0xB0, 20, 127]), Heard::Swallowed);
        assert_eq!(f.learning, None);
        assert_eq!(f.hear(&[0xB0, 20, 0]), Heard::Swallowed);
        assert_eq!(f.hear(&[0xB0, 20, 127]), Heard::Action(FootAction::Loop(0)));
        assert_eq!(f.hear(&[0xB1, 20, 127]), Heard::Pass, "another channel");
        assert_eq!(f.hear(&[0x90, 60, 100]), Heard::Pass, "keys still play");
    }

    #[test]
    fn program_changes_notes_and_short_sysex_are_learned_exactly() {
        let mut f = Footswitches::default();
        for (action, message) in [
            (FootAction::Undo, vec![0xC2, 5]),
            (FootAction::Pedal(0), vec![0x90, 36, 90]),
            (FootAction::StopAll, vec![0xF0, 0x41, 0x10, 0xF7]),
        ] {
            f.learning = Some(action);
            f.hear(&message);
            assert_eq!(f.hear(&message), Heard::Action(action));
        }
        assert_eq!(f.hear(&[0xC2, 6]), Heard::Pass);
        assert_eq!(
            f.hear(&[0x80, 36, 0]),
            Heard::Swallowed,
            "the note's release"
        );
        assert_eq!(
            f.trigger(FootAction::Undo).map(Trigger::describe),
            Some("Program 6 · ch 3".into())
        );
    }

    #[test]
    fn one_switch_drives_one_action() {
        let mut f = Footswitches::default();
        f.bind(FootAction::Loop(0), Trigger::Cc(0, 20));
        f.bind(FootAction::Loop(1), Trigger::Cc(0, 20));
        assert_eq!(f.trigger(FootAction::Loop(0)), None);
        assert_eq!(f.hear(&[0xB0, 20, 127]), Heard::Action(FootAction::Loop(1)));
    }

    #[test]
    fn bindings_round_trip_through_text() {
        let mut f = Footswitches::default();
        f.bind(FootAction::Loop(3), Trigger::Cc(15, 119));
        f.bind(FootAction::Pedal(2), Trigger::Exact(vec![0xC0, 1]));
        let mut back = Footswitches::default();
        for line in f.encode().lines() {
            assert!(back.decode_line(line), "{line}");
        }
        assert_eq!(back.bindings, f.bindings);
        assert!(!back.decode_line("switch loop9 cc 0 1"));
        assert!(!back.decode_line("switch loop1 cc 0 200"));
        assert!(!back.decode_line("switch loop1 exact 12"));
    }

    #[test]
    fn clock_and_releases_are_not_presses() {
        assert_eq!(Trigger::from_press(&[0xF8]), None);
        assert_eq!(Trigger::from_press(&[0xB0, 20, 0]), None);
        assert_eq!(Trigger::from_press(&[0xB0, 123, 127]), None);
        assert_eq!(Trigger::from_press(&[0x90, 60, 0]), None);
        assert_eq!(Trigger::from_press(&[]), None);
    }
}
