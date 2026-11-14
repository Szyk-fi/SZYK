//! The song key: one key for the whole device, so two apps opened together are in tune with each
//! other without anyone choosing a scale.
//!
//! It is a tonic and major or minor, set in Tempo (the "Song key" row) or by changing the key in an
//! app that follows it; it can be switched off, and then every app keeps its own key as before.
//! Apps that follow it:
//!   - the pad instruments built on `szyk_kit` (their pads are a minor pentatonic from Root): Root is
//!     moved to the nearest note that puts that pentatonic inside the song key, so Root becomes the
//!     register and the song key the pitch (`pad_root`);
//!   - Chordsmith: its Key and Mode are the song key, both ways;
//!   - Keyboard and Theremin, through `Link`: their Key / Root is the tonic, and a major or minor
//!     scale (plain or pentatonic) turns into the song key's mode. Any other scale is left alone.
//!
//! The value is one atomic, so the audio thread may read it. It is loaded once by the shell at
//! start (`load`) and saved when it is changed from a control.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key {
    /// Off: every app keeps its own key.
    pub on: bool,
    /// 0 = C .. 11 = B.
    pub tonic: u8,
    pub minor: bool,
}

/// C major, on. Its pentatonic is A minor pentatonic, which is what most of the pad instruments
/// already default to.
pub const DEFAULT: Key = Key { on: true, tonic: 0, minor: false };
/// Off, then major and minor of each of the twelve tonics.
pub const CHOICES: usize = 25;

const fn pack(k: Key) -> u8 {
    ((k.on as u8) << 7) | ((k.minor as u8) << 6) | (k.tonic % 12)
}
fn unpack(v: u8) -> Key {
    Key { on: v & 0x80 != 0, minor: v & 0x40 != 0, tonic: (v & 0x0f) % 12 }
}

#[cfg(not(test))]
static STATE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(pack(DEFAULT));
// Tests run side by side in one process; each test thread has its own song key so one test
// changing it cannot retune another.
#[cfg(test)]
thread_local! {
    static STATE: std::cell::Cell<u8> = const { std::cell::Cell::new(pack(DEFAULT)) };
}

pub fn get() -> Key {
    #[cfg(not(test))]
    return unpack(STATE.load(std::sync::atomic::Ordering::Relaxed));
    #[cfg(test)]
    return unpack(STATE.with(|s| s.get()));
}

pub fn set(k: Key) {
    #[cfg(not(test))]
    STATE.store(pack(k), std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    STATE.with(|s| s.set(pack(k)));
}

/// The key as (tonic, minor) for an app that follows it; None while it is off.
pub fn follow() -> Option<(i32, bool)> {
    let k = get();
    k.on.then_some((k.tonic as i32, k.minor))
}

/// An app that follows the song key had its own key changed: that is the song key now. While the
/// song key is off the app's key stays the app's own.
pub fn adopt(tonic: i32, minor: bool) {
    if get().on {
        set(Key { on: true, tonic: tonic.rem_euclid(12) as u8, minor });
        save();
    }
}

/// Position in the list of choices: 0 = off, then C major, C minor, C# major ...
pub fn index() -> usize {
    let k = get();
    if k.on { 1 + k.tonic as usize * 2 + k.minor as usize } else { 0 }
}

pub fn set_index(i: usize) {
    let i = i % CHOICES;
    let last = get();
    set(if i == 0 { Key { on: false, ..last } } else { Key { on: true, tonic: ((i - 1) / 2) as u8, minor: (i - 1) % 2 == 1 } });
}

pub fn name() -> String {
    let k = get();
    if k.on { format!("{} {}", crate::app::music_scales::ROOT_NAMES[k.tonic as usize % 12], if k.minor { "minor" } else { "major" }) } else { "Off".into() }
}

/// The pitch class a minor pentatonic must start on to sit inside the key: the tonic of a minor
/// key, the sixth of a major one (C major: A).
pub fn pentatonic_class(k: Key) -> u8 {
    if k.minor { k.tonic % 12 } else { (k.tonic + 9) % 12 }
}

/// `root` moved to the nearest note a minor pentatonic can start on in the song key (a tie goes
/// up). Unchanged while the song key is off.
pub fn pad_root(root: u8) -> u8 {
    let k = get();
    if !k.on {
        return root;
    }
    let up = (pentatonic_class(k) as i32 - root as i32).rem_euclid(12);
    let mut note = root as i32 + if up <= 6 { up } else { up - 12 };
    if note < 0 {
        note += 12;
    }
    if note > 127 {
        note -= 12;
    }
    note as u8
}

/// Keeps an app's own key and scale settings in step with the song key, both ways: when the song
/// key changes the app takes it, and when the app's key is changed there that becomes the song key.
pub struct Link {
    seen: usize,
    key: i32,
    scale: i32,
}

impl Link {
    pub const fn new() -> Self {
        Self { seen: usize::MAX, key: 0, scale: 0 }
    }

    /// Call every tick with the app's key (0..11) and scale (index into
    /// `music_scales::SCALE_TYPES`, or -1 for none) as they are now. Returns the key and scale the
    /// app should take, when the song key says so.
    pub fn sync(&mut self, key: i32, scale: i32) -> Option<(i32, i32)> {
        let now = index();
        if now == 0 {
            *self = Self { seen: 0, key, scale };
            return None;
        }
        let k = get();
        if now != self.seen {
            let want = (k.tonic as i32, scale_for(scale, k.minor));
            *self = Self { seen: now, key: want.0, scale: want.1 };
            return (want != (key, scale)).then_some(want);
        }
        if (key, scale) != (self.key, self.scale) {
            adopt(key, minor_of(scale).unwrap_or(k.minor));
            *self = Self { seen: index(), key, scale };
        }
        None
    }
}

/// Major and minor, plain (1, 2) or pentatonic (6, 7), follow the song key's mode.
fn scale_for(scale: i32, minor: bool) -> i32 {
    match scale {
        1 | 2 => if minor { 2 } else { 1 },
        6 | 7 => if minor { 7 } else { 6 },
        other => other,
    }
}

fn minor_of(scale: i32) -> Option<bool> {
    match scale {
        1 | 6 => Some(false),
        2 | 7 => Some(true),
        _ => None,
    }
}

fn path() -> std::path::PathBuf {
    crate::util::saves_dir().join("song_key.txt")
}

fn parse(text: &str) -> Option<Key> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("off") {
        return Some(Key { on: false, ..DEFAULT });
    }
    let (note, mode) = text.split_once(' ')?;
    let tonic = crate::app::music_scales::ROOT_NAMES.iter().position(|n| *n == note)? as u8;
    match mode {
        "major" => Some(Key { on: true, tonic, minor: false }),
        "minor" => Some(Key { on: true, tonic, minor: true }),
        _ => None,
    }
}

/// Read the saved song key. Called once by the shell at start; without a saved one it stays C major.
pub fn load() {
    if let Some(k) = std::fs::read_to_string(path()).ok().and_then(|t| parse(&t)) {
        set(k);
    }
}

/// Keep the song key for the next start. Tests write nothing.
pub fn save() {
    if cfg!(test) {
        return;
    }
    let _ = std::fs::write(path(), name());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pad_instrument_s_root_moves_to_the_nearest_note_that_fits_the_song_key() {
        set(DEFAULT);
        assert_eq!(pad_root(45), 45, "A is already the pentatonic of C major");
        assert_eq!(pad_root(36), 33, "C goes down three to A");
        assert_eq!(pad_root(43), 45, "G goes up two to A");
        assert_eq!(pad_root(51), 57, "a tie goes up");
        assert_eq!(pad_root(2), 9);
        assert_eq!(pad_root(127), 117);
        set(Key { on: true, tonic: 2, minor: true });
        assert_eq!(pad_root(45), 50, "D minor: the pentatonic starts on D");
        set(Key { on: true, tonic: 7, minor: false });
        assert_eq!(pad_root(45), 40, "G major: it starts on E");
        // Every pad of the pentatonic is a note of the key, for all 24 keys.
        for i in 1..CHOICES {
            set_index(i);
            let k = get();
            let scale: &[i32] = if k.minor { &[0, 2, 3, 5, 7, 8, 10] } else { &[0, 2, 4, 5, 7, 9, 11] };
            let root = pad_root(48) as i32;
            for step in [0, 3, 5, 7, 10] {
                assert!(scale.contains(&(root + step - k.tonic as i32).rem_euclid(12)), "{} pad +{step}", name());
            }
        }
        set(Key { on: false, tonic: 2, minor: true });
        assert_eq!(pad_root(36), 36, "off: the app's own root");
    }

    #[test]
    fn a_linked_app_takes_the_song_key_and_gives_its_own_changes_back() {
        set(DEFAULT);
        let mut link = Link::new();
        assert_eq!(link.sync(0, 1), None, "C major already");
        set(Key { on: true, tonic: 9, minor: true });
        assert_eq!(link.sync(0, 1), Some((9, 2)), "major turns minor with the song key");
        assert_eq!(link.sync(9, 2), None);
        // The app's key is changed in the app: that is the song key now.
        assert_eq!(link.sync(4, 2), None);
        assert_eq!(name(), "E minor");
        assert_eq!(link.sync(4, 6), None);
        assert_eq!(name(), "E major", "a major pentatonic in the app is a major song key");
        // A scale that is neither is left alone and keeps the mode.
        set(Key { on: true, tonic: 2, minor: true });
        let mut dorian = Link::new();
        assert_eq!(dorian.sync(0, 3), Some((2, 3)));
        assert_eq!(dorian.sync(2, -1), None, "no scale at all");
        assert_eq!(name(), "D minor");
        // Off: nothing moves either way, and switching it on again reaches the app.
        set_index(0);
        assert_eq!(link.sync(7, 1), None);
        assert_eq!(name(), "Off");
        set_index(1);
        assert_eq!(link.sync(7, 1), Some((0, 1)));
    }

    #[test]
    fn the_choices_go_round_and_the_name_reads_back() {
        set(DEFAULT);
        assert_eq!((index(), name()), (1, "C major".to_string()));
        for i in 0..CHOICES {
            set_index(i);
            assert_eq!(index(), i);
            if i > 0 {
                assert_eq!(parse(&name()), Some(get()), "{}", name());
            } else {
                assert_eq!(parse(&name()).map(|k| k.on), Some(false));
            }
        }
        set_index(4);
        assert_eq!(name(), "C# minor");
        assert_eq!(follow(), Some((1, true)));
        adopt(9, false);
        assert_eq!(name(), "A major");
        set_index(0);
        assert_eq!(follow(), None);
        adopt(3, true);
        assert_eq!(name(), "Off", "an app changing its own key does not switch the song key on");
        assert_eq!(parse("H major"), None);
    }
}
