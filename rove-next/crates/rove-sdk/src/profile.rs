//! What an app tells the shell about itself beyond its controls: what kind
//! of thing it is, which of its controls are its macros, which pad layouts it
//! offers, and whether it follows the session tempo.
//!
//! The navigation is app-agnostic: Library facets, the running-app stack, a
//! peek, the mixer and the pad map read these and never an app's id. An app
//! that declares nothing still gets a profile derived from its descriptor
//! (`Profile::derived`), so the contract is opt-in and old apps keep working.
//! Control-plane data only; nothing here is read on the audio thread.
use crate::app::{Category, Descriptor, Update};

/// What an app is, as Library and the stack show it. A shape on screen, so
/// it never competes with the app's own identity colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Makes sound from notes or by itself.
    Sound,
    /// Processes audio it is given.
    Effect,
    /// Produces control signals for other apps.
    Modulator,
    /// Produces notes or triggers for other apps.
    Sequencer,
    /// A whole performance surface (DJ decks, a looper rig).
    Performance,
    /// Inputs, meters, routing helpers.
    Utility,
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Sound => "sound",
            Self::Effect => "effect",
            Self::Modulator => "modulator",
            Self::Sequencer => "sequencer",
            Self::Performance => "performance",
            Self::Utility => "utility",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        [
            Self::Sound,
            Self::Effect,
            Self::Modulator,
            Self::Sequencer,
            Self::Performance,
            Self::Utility,
        ]
        .into_iter()
        .find(|k| k.key() == key)
    }
}

/// One pad layout an app offers to the pad map: a named mode that takes a
/// region of 8 or 16 pads, numbered 1..pads in reading order. What a press
/// does is the app's business, through its own command id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PadMode {
    pub id: &'static str,
    pub name: &'static str,
    pub pads: u8,
}

/// The most macros a peek or a pad-map macro shows.
pub const MAX_MACROS: usize = 8;
pub const MAX_PAD_MODES: usize = 8;
pub const MAX_TAGS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    pub kind: Kind,
    /// Control ids, in the order a peek shows them. Empty: the first
    /// `MAX_MACROS` live controls stand in.
    pub macros: &'static [&'static str],
    pub pad_modes: &'static [PadMode],
    /// Follows the session tempo and transport when it has a clock of its own.
    pub follows_tempo: bool,
    /// Lowercase words for Library search and facets ("granular", "drums").
    pub tags: &'static [&'static str],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileError {
    UnknownMacro,
    DuplicateMacro,
    TooMany,
    InvalidPadMode,
    InvalidTag,
}

impl Profile {
    /// What a profile-less app is taken to be, from its descriptor alone.
    pub const fn derived(descriptor: &Descriptor) -> Self {
        Self {
            kind: match descriptor.category {
                Category::Instrument => Kind::Sound,
                Category::Effect => Kind::Effect,
                Category::Utility => Kind::Utility,
            },
            macros: &[],
            pad_modes: &[],
            follows_tempo: false,
            tags: &[],
        }
    }

    pub fn validate(&self, descriptor: &Descriptor) -> Result<(), ProfileError> {
        if self.macros.len() > MAX_MACROS
            || self.pad_modes.len() > MAX_PAD_MODES
            || self.tags.len() > MAX_TAGS
        {
            return Err(ProfileError::TooMany);
        }
        for (i, id) in self.macros.iter().enumerate() {
            if descriptor.control(id).is_none() {
                return Err(ProfileError::UnknownMacro);
            }
            if self.macros[..i].contains(id) {
                return Err(ProfileError::DuplicateMacro);
            }
        }
        for (i, mode) in self.pad_modes.iter().enumerate() {
            if !crate::app::valid_id(mode.id)
                || mode.name.trim().is_empty()
                || !matches!(mode.pads, 8 | 16)
                || self.pad_modes[..i].iter().any(|m| m.id == mode.id)
            {
                return Err(ProfileError::InvalidPadMode);
            }
        }
        if !self.tags.iter().all(|t| crate::app::valid_id(t)) {
            return Err(ProfileError::InvalidTag);
        }
        Ok(())
    }

    /// The controls a peek shows: the declared macros, or else the first
    /// live controls (a control that rebuilds the processor is no macro).
    pub fn macro_controls<'a>(
        &'a self,
        descriptor: &'a Descriptor,
    ) -> impl Iterator<Item = &'a crate::app::Control> + 'a {
        let declared = self.macros.iter().filter_map(|id| descriptor.control(id));
        let fallback = descriptor
            .controls
            .iter()
            .filter(|c| c.update == Update::Live)
            .take(if self.macros.is_empty() {
                MAX_MACROS
            } else {
                0
            });
        declared.chain(fallback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Control;
    use rove_core::{Parameter, Scale};

    const fn control(local_id: u32, id: &'static str, update: Update) -> Control {
        Control {
            local_id,
            name: id,
            parameter: Parameter {
                id,
                unit: "ratio",
                min: 0.0,
                max: 1.0,
                default: 0.5,
                scale: Scale::Linear,
                smoothing_ms: 0.0,
            },
            update,
        }
    }

    static CONTROLS: [Control; 3] = [
        control(0, "shape", Update::Prepare),
        control(1, "tone", Update::Live),
        control(2, "level", Update::Live),
    ];
    static APP: Descriptor = Descriptor {
        id: "test_app",
        name: "Test",
        version: 1,
        category: Category::Instrument,
        note_input: true,
        audio_input: false,
        controls: &CONTROLS,
    };

    #[test]
    fn an_app_without_a_profile_gets_one_from_its_descriptor() {
        let p = Profile::derived(&APP);
        assert_eq!(p.kind, Kind::Sound);
        let macros: Vec<_> = p.macro_controls(&APP).map(|c| c.parameter.id).collect();
        assert_eq!(macros, ["tone", "level"], "only live controls stand in");
        assert_eq!(p.validate(&APP), Ok(()));
    }

    #[test]
    fn declared_macros_and_pad_modes_are_checked_against_the_app() {
        let mut p = Profile {
            macros: &["level", "shape"],
            pad_modes: &[PadMode {
                id: "hits",
                name: "Hits",
                pads: 16,
            }],
            ..Profile::derived(&APP)
        };
        assert_eq!(p.validate(&APP), Ok(()));
        let shown: Vec<_> = p.macro_controls(&APP).map(|c| c.parameter.id).collect();
        assert_eq!(shown, ["level", "shape"]);
        p.macros = &["nope"];
        assert_eq!(p.validate(&APP), Err(ProfileError::UnknownMacro));
        p.macros = &["level", "level"];
        assert_eq!(p.validate(&APP), Err(ProfileError::DuplicateMacro));
        p.macros = &[];
        p.pad_modes = &[PadMode {
            id: "odd",
            name: "Odd",
            pads: 12,
        }];
        assert_eq!(p.validate(&APP), Err(ProfileError::InvalidPadMode));
        p.pad_modes = &[];
        p.tags = &["Has Space"];
        assert_eq!(p.validate(&APP), Err(ProfileError::InvalidTag));
    }

    #[test]
    fn kinds_round_trip_through_their_keys() {
        for k in [
            Kind::Sound,
            Kind::Effect,
            Kind::Modulator,
            Kind::Sequencer,
            Kind::Performance,
            Kind::Utility,
        ] {
            assert_eq!(Kind::parse(k.key()), Some(k));
        }
        assert_eq!(Kind::parse("synth"), None);
    }
}
