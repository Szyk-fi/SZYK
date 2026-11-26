//! Tiny helpers shared across apps.

use std::sync::{atomic::{AtomicU32, Ordering}, Arc, OnceLock};

/// An f32 readable/writable from multiple threads without a lock — f32 has
/// no native atomic type, so this stores it as raw bits behind an
/// AtomicU32. Used wherever an app's audio processor needs to hand a
/// number back to that app's own `draw()` (a filter's cutoff, a meter's
/// peak level) across the audio/UI thread boundary.
pub struct AtomicF32(AtomicU32, OnceLock<Box<[AtomicU32; 16]>>, AtomicU32);

/// One cable's independent contribution. Dropping it disconnects only that cable.
pub struct AtomicContribution { target: Arc<AtomicF32>, slot: usize }
impl AtomicContribution {
    pub fn set(&self, value:f32) {
        let value=if value.is_finite(){value.clamp(-4.,4.)}else{0.};
        self.target.1.get().unwrap()[self.slot].store(value.to_bits(),Ordering::Relaxed);
    }
}
impl Drop for AtomicContribution {
    fn drop(&mut self) {
        self.set(0.);
        self.target.2.fetch_and(!(1<<self.slot),Ordering::Release);
    }
}

impl AtomicF32 {
    pub fn new(value: f32) -> Self {
        Self(AtomicU32::new(value.to_bits()), OnceLock::new(), AtomicU32::new(0))
    }

    /// Allocate off the audio thread; ordinary parameters allocate no slot storage.
    pub fn contribution(self:&Arc<Self>) -> Option<AtomicContribution> {
        self.1.get_or_init(||Box::new(std::array::from_fn(|_|AtomicU32::new(0))));
        let mut active=self.2.load(Ordering::Acquire);
        loop {
            let slot=(!active & 0xffff).trailing_zeros() as usize;
            if slot>=16{return None;}
            match self.2.compare_exchange_weak(active,active|(1<<slot),Ordering::AcqRel,Ordering::Acquire) {
                Ok(_)=>return Some(AtomicContribution{target:self.clone(),slot}),Err(next)=>active=next,
            }
        }
    }
    /// Allocates the slot storage now (off the audio thread) so that taking a
    /// `contribution` later allocates nothing. Idempotent.
    pub fn prepare_contributions(&self) {
        self.1.get_or_init(||Box::new(std::array::from_fn(|_|AtomicU32::new(0))));
    }
    pub fn set(&self, value: f32) {
        self.0.store(value.to_bits(), Ordering::Relaxed);
    }

    pub fn get(&self) -> f32 {
        let mut value=f32::from_bits(self.0.load(Ordering::Relaxed));
        let mut active=self.2.load(Ordering::Acquire);
        if active!=0 {if let Some(slots)=self.1.get() {while active!=0 {let i=active.trailing_zeros() as usize;value+=f32::from_bits(slots[i].load(Ordering::Relaxed));active&=active-1;}}}
        value
    }
}

/// Turning a knob quickly should change its value by more than turning
/// it slowly by the same number of raw ticks. `delta` (ticks
/// accumulated since the last frame -- see controller.rs) already
/// grows with turning speed, since a faster physical turn packs more
/// MIDI ticks into one frame; raising its magnitude to a power above 1
/// turns that raw correlation into real acceleration -- a single tick
/// still moves by the base amount (`1.0.powf(_) == 1.0`, so slow,
/// precise moves are unchanged), but several ticks in one frame move
/// by much more than proportionally.
///
/// Only for continuous knob edits (bump()-style value changes, BPM,
/// swing, and similar). Discrete/cyclic steppers -- an engine list, a
/// chord type -- deliberately use `delta.signum()` instead, one step
/// per tick regardless of speed; that was a considered fix for a
/// previous bug where a fast burst of ticks flew wildly around a short
/// list, and applying acceleration there would reintroduce it.
const KNOB_ACCEL_EXPONENT: f32 = 1.0;

pub fn accelerate(delta: i32) -> f32 {
    delta.signum() as f32 * (delta.unsigned_abs() as f32).powf(KNOB_ACCEL_EXPONENT)
}

const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// Standard MIDI-style note naming: note 60 = "C4". Used to label grid
/// keys and show what's currently sounding, in both Synth and Plaits.
pub fn note_name(note: i32) -> String {
    let pitch_class = note.rem_euclid(12) as usize;
    let octave = note.div_euclid(12) - 1;
    format!("{}{octave}", NOTE_NAMES[pitch_class])
}

/// Runtime copies of an app ("Plaits 2"). While a copy is being built on the UI thread
/// (`enter`) every name it puts on a shared bus (modulation inputs and outputs, audio
/// sources, Mixer strip, note instrument and sources) is renamed from the app's own name to
/// the copy's, and stamped with the copy's owner id so everything it made can be handed back
/// (`release_owner` on each bus). The app's code is the same code: it still says "Plaits: Harmonics".
/// The audio thread never calls into this module.
pub mod instance {
    use std::borrow::Cow;
    use std::cell::RefCell;
    use std::collections::HashSet;
    use std::sync::{OnceLock, RwLock};

    #[derive(Clone, Debug)]
    pub struct Scope {
        /// Names that start with one of these prefixes are renamed: (app's own, copy's).
        pub bases: Vec<(String, String)>,
        /// Owner id stamped on what the copy registers.
        pub owner: String,
        /// The copy's display name and number (2, 3, ...); 1 is the original.
        pub full: String,
        pub n: usize,
        /// Registrations the rename did not touch (they would be shared with the original).
        pub unrenamed: Vec<String>,
    }

    thread_local! { static CUR: RefCell<Option<Scope>> = const { RefCell::new(None) }; }

    /// Restores the scope that was active before `enter` when dropped.
    pub struct Guard(Option<Scope>);
    impl Drop for Guard {
        fn drop(&mut self) {
            let prev = self.0.take();
            CUR.with(|c| *c.borrow_mut() = prev);
        }
    }

    pub fn enter(bases: Vec<(String, String)>, owner: &str, full: &str, n: usize) -> Guard {
        let prev = CUR.with(|c| c.borrow_mut().replace(Scope { bases, owner: owner.into(), full: full.into(), n, unrenamed: Vec::new() }));
        Guard(prev)
    }

    /// Registrations seen in the current scope that kept their original name (clears the list).
    pub fn take_unrenamed() -> Vec<String> {
        CUR.with(|c| c.borrow_mut().as_mut().map(|s| std::mem::take(&mut s.unrenamed)).unwrap_or_default())
    }

    pub fn active() -> bool {
        CUR.with(|c| c.borrow().is_some())
    }

    /// The owner id to stamp (the copy's), or `fallback` outside a scope.
    pub fn owner_or(fallback: &str) -> String {
        CUR.with(|c| c.borrow().as_ref().map_or_else(|| fallback.to_string(), |s| s.owner.clone()))
    }

    pub fn owner() -> Option<String> {
        CUR.with(|c| c.borrow().as_ref().map(|s| s.owner.clone()))
    }

    /// 1 for an original (or outside a scope), else the copy's number.
    pub fn number() -> usize {
        CUR.with(|c| c.borrow().as_ref().map_or(1, |s| s.n))
    }

    /// `name` with `base` swapped for `full`: only when it is `base` itself or `base` followed by
    /// ':' or ' ', or the app's Mixer dial ("Mixer: <base> Level"). Already-renamed names are left alone.
    pub fn rename_with<'a>(bases: &[(String, String)], name: &'a str) -> Cow<'a, str> {
        let boundary = |rest: &str| rest.is_empty() || rest.starts_with(':') || rest.starts_with(' ');
        for (base, full) in bases {
            // Already the copy's own name ("Plaits 2: V/Oct", "Mixer: Plaits 2 Level").
            if let Some(rest) = name.strip_prefix(full.as_str()) {
                if boundary(rest) {
                    return Cow::Borrowed(name);
                }
            }
            if let Some(rest) = name.strip_prefix("Mixer: ").and_then(|r| r.strip_prefix(full.as_str())) {
                if boundary(rest) {
                    return Cow::Borrowed(name);
                }
            }
            if let Some(rest) = name.strip_prefix(base.as_str()) {
                if boundary(rest) {
                    return Cow::Owned(format!("{full}{rest}"));
                }
            }
            if let Some(rest) = name.strip_prefix("Mixer: ").and_then(|r| r.strip_prefix(base.as_str())) {
                if boundary(rest) {
                    return Cow::Owned(format!("Mixer: {full}{rest}"));
                }
            }
        }
        Cow::Borrowed(name)
    }

    /// Whether `name` is already one of the copy's own ("Plaits 2: V/Oct", "Mixer: Plaits 2 Level").
    fn ours(bases: &[(String, String)], name: &str) -> bool {
        let boundary = |rest: &str| rest.is_empty() || rest.starts_with(':') || rest.starts_with(' ');
        bases.iter().any(|(_, full)| {
            name.strip_prefix(full.as_str()).is_some_and(boundary) || name.strip_prefix("Mixer: ").and_then(|r| r.strip_prefix(full.as_str())).is_some_and(boundary)
        })
    }

    /// A lookup name: renamed inside a scope, as it is outside.
    pub fn rename(name: &str) -> String {
        CUR.with(|c| match c.borrow().as_ref() {
            Some(s) => rename_with(&s.bases, name).into_owned(),
            None => name.to_string(),
        })
    }

    /// A name being registered: renamed inside a scope; one the rename did not change is remembered
    /// (`take_unrenamed`), because the copy would then share it with the original.
    pub fn rename_reg(name: &str) -> String {
        CUR.with(|c| match c.borrow_mut().as_mut() {
            Some(s) => {
                let r = rename_with(&s.bases, name).into_owned();
                if r == name && !ours(&s.bases, name) && !s.unrenamed.iter().any(|u| u == name) {
                    s.unrenamed.push(name.to_string());
                }
                r
            }
            None => name.to_string(),
        })
    }

    /// Where an app that keeps files should keep them: `base` for the original, "base-2" for copy 2.
    /// Read once, in the constructor.
    pub fn save_key(base: &str) -> String {
        match number() {
            0 | 1 => base.to_string(),
            n => format!("{base}-{n}"),
        }
    }

    fn live() -> &'static RwLock<HashSet<String>> {
        static L: OnceLock<RwLock<HashSet<String>>> = OnceLock::new();
        L.get_or_init(Default::default)
    }

    /// The names of the copies that exist, so lists that walk every app can leave them out.
    pub fn mark_copy(name: &str, on: bool) {
        if let Ok(mut s) = live().write() {
            if on { s.insert(name.to_string()); } else { s.remove(name); }
        }
    }

    pub fn is_copy(name: &str) -> bool {
        live().read().map(|s| s.contains(name)).unwrap_or(false)
    }

    pub fn copy_count() -> usize {
        live().read().map(|s| s.len()).unwrap_or(0)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn rename_covers_the_ports_the_mixer_dial_and_is_idempotent() {
            let b = vec![("Plaits".to_string(), "Plaits 2".to_string())];
            for (from, to) in [("Plaits", "Plaits 2"), ("Plaits: V/Oct", "Plaits 2: V/Oct"), ("Mixer: Plaits Level", "Mixer: Plaits 2 Level"), ("Plaits (Aux)", "Plaits 2 (Aux)"), ("Hardware input", "Hardware input"), ("Plaitsy", "Plaitsy")] {
                assert_eq!(rename_with(&b, from), to);
                assert_eq!(rename_with(&b, to), to, "renaming twice changes nothing");
            }
        }
    }
}

/// A `Mutex` that has been locked once. On this platform a std `Mutex` boxes its pthread mutex the first time
/// it is locked, which is an allocation; build the ones the audio thread locks with this, so that happens on
/// the thread that builds them and not in the first audio block.
pub fn primed_mutex<T>(v: T) -> std::sync::Mutex<T> {
    let m = std::sync::Mutex::new(v);
    drop(m.lock());
    m
}

/// Where the player's saves live: `PORTAMAX_SAVES_DIR` if it is set (screenshot, demo and test runs point it at a
/// scratch folder so they never touch the player's own saves), else the project's `saves/`. Every app and shell
/// module that keeps files builds its folder on this, then adds its own name (and `instance::save_key` for copies).
pub fn saves_dir() -> std::path::PathBuf {
    std::env::var_os("PORTAMAX_SAVES_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/saves")))
}

#[cfg(test)]
mod saves_dir_tests {
    /// Every saves folder is built on `saves_dir()`. A hand-built manifest-dir path ignores `PORTAMAX_SAVES_DIR`, so a
    /// test, a screenshot run or a second copy of the sim would write into the player's own `saves/`.
    #[test]
    fn no_module_builds_the_saves_folder_by_hand() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = Vec::new();
        for d in ["src", "examples"] {
            walk(&root.join(d), &mut files);
        }
        assert!(files.len() > 100, "found only {} source files", files.len());
        let own = root.join("src").join("util.rs");
        let manifest = ["CARGO_MANIFEST", "_DIR"].concat();
        let saves = ["saves", "\""].concat();
        let slash_saves = ["/", "saves"].concat();
        let mut bad = Vec::new();
        for f in files.into_iter().filter(|f| *f != own) {
            let text = std::fs::read_to_string(&f).unwrap_or_default();
            for (n, l) in text.lines().enumerate() {
                let t = l.trim_start();
                if t.starts_with("//") {
                    continue;
                }
                if l.contains(&manifest) && (l.contains(&slash_saves) || l.contains(&saves)) {
                    bad.push(format!("{}:{}: {}", f.strip_prefix(root).unwrap_or(&f).display(), n + 1, t.chars().take(110).collect::<String>()));
                }
            }
        }
        assert!(bad.is_empty(), "build the saves folder with crate::util::saves_dir():\n{}", bad.join("\n"));
    }
}


/// A timer for the speed tests: it counts the CPU time of the calling thread, not the wall clock. On a busy machine (a
/// full test run, or a build next door) the wall clock also counts the time the thread spent waiting for a core, which
/// says nothing about the cost of the code under test and made those tests fail by chance.
#[cfg(test)]
pub struct CpuTimer(f64);

#[cfg(test)]
impl CpuTimer {
    fn now() -> f64 {
        #[cfg(unix)]
        {
            let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
            // SAFETY: `ts` is a valid timespec and the clock id is a constant the platform defines.
            if unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) } == 0 {
                return ts.tv_sec as f64 + ts.tv_nsec as f64 * 1e-9;
            }
        }
        static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        T0.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
    }
    pub fn start() -> CpuTimer {
        CpuTimer(Self::now())
    }
    /// CPU seconds this thread has used since `start`.
    pub fn secs(&self) -> f64 {
        (Self::now() - self.0).max(0.0)
    }
}
