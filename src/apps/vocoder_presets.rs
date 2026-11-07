//! Vocoder presets: the factory sounds, the Default and four user slots.
//!
//! A preset is the 13 shaping rows of the Vocoder (Mode ... Level, in the order of `DEFS` after the Preset row itself)
//! plus a source rule per role. The rule is `Keep` for every factory preset: choosing a preset never changes which
//! app or mic is the Modulator or the Carrier, only how the vocoder shapes them (the "keep sources" rule). A preset
//! could say `Builtin` to put the demo voice / built-in synth back; none of the shipped ones does.
//!
//! Every factory preset was tuned by measurement, see `vocoder_preset_tests.rs` and docs/VOCODER_PRESETS.md.

/// Number of shaping values a preset sets: Mode, Bands, Formant, Release, Sibilance, Hold, Carrier wave, Breath,
/// Octave, Width, Mix, Mod gain, Level.
pub const NV: usize = 13;
/// Four user slots after the Default and the factory presets.
pub const USER_SLOTS: usize = 4;

/// What a preset does to a source row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Src {
    /// Leave whatever the player chose (mic, Plaits, ...).
    Keep,
    /// Put the built-in demo voice / synth back.
    Builtin,
}

pub struct Preset {
    pub name: &'static str,
    /// One plain line: what it is for.
    pub note: &'static str,
    /// Mode (0 Classic, 1 Modern), Bands (index 0..6 = 6, 8, 12, 16, 20, 24, 32), Formant st, Release (x5 ms), Sibilance %,
    /// Hold, Carrier wave (0 Saw, 1 Pulse, 2 Super saw, 3 Noise), Breath %, Octave, Width %, Mix %, Mod gain dB, Level dB.
    pub v: [i32; NV],
    pub modulator: Src,
    pub carrier: Src,
}

/// The Default: the values of `DEFS`. Kept here as a preset so that the Preset row can step back to it.
pub const DEFAULT: Preset = Preset {
    name: "Default",
    note: "The values the Vocoder starts with.",
    v: [1, 3, 0, 8, 50, 0, 2, 10, 0, 40, 100, 12, 0],
    modulator: Src::Keep,
    carrier: Src::Keep,
};

pub const FACTORY: [Preset; 12] = [
    Preset { name: "Classic Robot", note: "The 1970s sound: 16 narrow bands, buzzy saw, quick release.", v: [0, 3, 0, 4, 35, 0, 0, 10, 0, 40, 100, 12, 9], modulator: Src::Keep, carrier: Src::Keep },
    Preset { name: "Clear Speech", note: "Words you can follow: 20 bands, strong s and t, short release.", v: [1, 4, 0, 3, 80, 0, 0, 5, 0, 20, 100, 12, 0], modulator: Src::Keep, carrier: Src::Keep },
    Preset { name: "Choir", note: "Wide, thick and breathy: a choir singing your words.", v: [1, 3, 0, 14, 40, 0, 2, 25, 0, 90, 100, 12, 0], modulator: Src::Keep, carrier: Src::Keep },
    Preset { name: "Whisper", note: "Noise carrier and lots of breath: a whisper that follows your lips.", v: [1, 4, 0, 5, 70, 0, 3, 80, 0, 50, 100, 12, 0], modulator: Src::Keep, carrier: Src::Keep },
    Preset { name: "Deep Giant", note: "Vowels pulled down, an octave lower: a big slow voice.", v: [1, 3, -7, 10, 30, 0, 0, 10, -1, 40, 100, 12, 0], modulator: Src::Keep, carrier: Src::Keep },
    Preset { name: "Chipmunk", note: "Vowels pushed up, an octave higher: a tiny fast voice.", v: [1, 3, 7, 4, 60, 0, 0, 10, 1, 40, 100, 12, 0], modulator: Src::Keep, carrier: Src::Keep },
    Preset { name: "Talk Box", note: "Few bands and a hollow pulse: the guitar talk-box vowel.", v: [0, 1, 0, 6, 20, 0, 1, 0, 0, 20, 100, 12, 3], modulator: Src::Keep, carrier: Src::Keep },
    Preset { name: "Pad Talker", note: "Long release, wide: a pad (Plaits, a string sound) that mumbles your words.", v: [1, 4, 0, 16, 50, 0, 2, 10, 0, 80, 100, 12, 0], modulator: Src::Keep, carrier: Src::Keep },
    Preset { name: "Plaits Voice", note: "For Plaits or another harmonic app as the carrier: crisp consonants, mic-friendly gain.", v: [1, 5, 0, 4, 85, 0, 0, 5, 0, 30, 100, 18, 0], modulator: Src::Keep, carrier: Src::Keep },
    Preset { name: "Gated Rhythm", note: "Tight release: the carrier chops with every syllable.", v: [1, 2, 0, 1, 60, 0, 0, 10, 0, 20, 100, 12, 0], modulator: Src::Keep, carrier: Src::Keep },
    Preset { name: "Ghost", note: "Few bands, long release, blended with the dry voice.", v: [1, 2, -2, 11, 20, 0, 2, 40, 0, 100, 70, 12, 5], modulator: Src::Keep, carrier: Src::Keep },
    Preset { name: "Subtle Double", note: "A vocoded layer behind your own voice (Mix 40%).", v: [1, 4, 0, 5, 50, 0, 0, 10, 0, 50, 40, 12, 12], modulator: Src::Keep, carrier: Src::Keep },
];

/// Number of entries the Preset row steps through, empty user slots included: Default, 12 factory, 4 user.
pub const COUNT: usize = 1 + FACTORY.len() + USER_SLOTS;

/// The first user slot's index in the Preset row.
pub const FIRST_USER: usize = 1 + FACTORY.len();

/// The factory entry (Default or factory) for a Preset-row index.
pub fn factory(idx: usize) -> Option<&'static Preset> {
    match idx {
        0 => Some(&DEFAULT),
        i if i <= FACTORY.len() => Some(&FACTORY[i - 1]),
        _ => None,
    }
}
