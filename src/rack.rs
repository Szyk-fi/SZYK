//! The Rack: the shared way a host app (Busker first; Studio and DJ later) holds other apps.
//!
//! Nothing here embeds or touches another app. A slot names an installed app and listens to that app's published
//! output on the `AudioBus`, exactly as Synth Host and the effect apps do, so the app keeps its own architecture, can
//! still be opened on its own and still patches to every other app. Reading a source takes it out of the Mixer's direct
//! path (`audio_bus::ReaderScope`, docs/AUDIO_PATHS.md): the host's mix is what you hear, and clearing a slot gives
//! the app its own channel back.
//!
//! Two halves, like the Studio engine: `Rack` lives on the UI thread (which app is in which slot, its role, edits);
//! `RackMix` lives on the audio thread and only reads atomics and `try_lock`s bus buffers, so it never blocks.
//! The mix is mono because the bus is mono; panning belongs to a stereo host.
use crate::audio_bus::{AudioBus, BUS_FRAMES, NO_SOURCE};
use crate::util::AtomicF32;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;

pub const MAX_SLOTS: usize = 8;
/// `dest` bits.
pub const MAIN: u8 = 1;
pub const OUT2: u8 = 2;
pub const OUT3: u8 = 4;
/// The destinations a tap on OUT steps through.
pub const DESTS: [u8; 5] = [MAIN, OUT2, OUT3, MAIN | OUT2, MAIN | OUT3];

fn default_dest() -> u8 {
    MAIN
}

/// Display text of a `dest` mask.
pub fn dest_label(d: u8) -> String {
    let mut v = Vec::new();
    if d & MAIN != 0 {
        v.push("Main");
    }
    if d & OUT2 != 0 {
        v.push("Out 2");
    }
    if d & OUT3 != 0 {
        v.push("Out 3");
    }
    v.join(" + ")
}

/// What a slot is for. It only labels the card and picks its colour; routing does not depend on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Input,
    Synth,
    Drums,
    Backing,
    Loops,
    Fx,
    Seq,
}

impl Role {
    /// The next role in the order the RACK page steps through.
    pub fn next(self) -> Role {
        match self {
            Role::Input => Role::Synth,
            Role::Synth => Role::Drums,
            Role::Drums => Role::Backing,
            Role::Backing => Role::Loops,
            Role::Loops => Role::Fx,
            Role::Fx => Role::Seq,
            Role::Seq => Role::Input,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Role::Input => "INPUT",
            Role::Synth => "SYNTH",
            Role::Drums => "DRUMS",
            Role::Backing => "BACKING",
            Role::Loops => "LOOPS",
            Role::Fx => "FX",
            Role::Seq => "SEQ",
        }
    }
}

/// What the audio thread reads for one slot.
struct SlotRt {
    /// Bus index of the app being listened to, `NO_SOURCE` while the slot is empty.
    source: AtomicUsize,
    level: AtomicF32,
    mute: AtomicBool,
    solo: AtomicBool,
    /// Where the slot is heard, as bits: `MAIN` (the Busker mix), `OUT2`, `OUT3` (device outputs 3-4 and 5-6).
    dest: AtomicU8,
    /// Peak of what the slot put into the mix last block, for the meter.
    peak: AtomicF32,
}

struct Shared {
    slots: [SlotRt; MAX_SLOTS],
}

/// What the UI remembers about a slot. `app` is the installed app's display name (the name its bus output is under).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlotState {
    pub app: String,
    pub role: Role,
    pub level: f32,
    pub mute: bool,
    pub solo: bool,
    #[serde(default = "default_dest")]
    pub dest: u8,
}

/// The whole rack as saved in a scene or setlist entry.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RackState {
    pub slots: Vec<Option<SlotState>>,
}

pub struct Rack {
    shared: Arc<Shared>,
    bus: Arc<AudioBus>,
    info: [Option<(String, Role)>; MAX_SLOTS],
}

impl Rack {
    pub fn new(bus: Arc<AudioBus>) -> Self {
        let slots = std::array::from_fn(|_| SlotRt {
            source: AtomicUsize::new(NO_SOURCE),
            level: AtomicF32::new(0.8),
            mute: AtomicBool::new(false),
            solo: AtomicBool::new(false),
            dest: AtomicU8::new(MAIN),
            peak: AtomicF32::new(0.0),
        });
        Rack { shared: Arc::new(Shared { slots }), bus, info: std::array::from_fn(|_| None) }
    }

    /// The audio-thread half. Several can exist; each reads the same atomics.
    pub fn mixer(&self) -> RackMix {
        RackMix { shared: Arc::clone(&self.shared), bus: Arc::clone(&self.bus), pairs: [vec![0.0; BUS_FRAMES], vec![0.0; BUS_FRAMES]], used: [false; 2], frames: 0 }
    }

    /// Puts the app called `app` in `slot`. Fails (and leaves the slot as it was) when the slot is out of range or the
    /// app publishes no audio, so a slot never silently listens to nothing.
    pub fn assign(&mut self, slot: usize, app: &str, role: Role) -> Result<(), String> {
        if slot >= MAX_SLOTS {
            return Err(format!("slot {} does not exist", slot + 1));
        }
        let idx = self.bus.index_of(app).ok_or_else(|| format!("{app} publishes no audio"))?;
        let s = &self.shared.slots[slot];
        s.source.store(idx, Relaxed);
        self.info[slot] = Some((app.to_string(), role));
        Ok(())
    }

    /// Empties the slot; the app's own channel returns to the Mixer.
    pub fn clear(&mut self, slot: usize) {
        if let Some(s) = self.shared.slots.get(slot) {
            s.source.store(NO_SOURCE, Relaxed);
            s.mute.store(false, Relaxed);
            s.solo.store(false, Relaxed);
            s.dest.store(MAIN, Relaxed);
            s.peak.set(0.0);
            self.info[slot] = None;
        }
    }

    pub fn app(&self, slot: usize) -> Option<(&str, Role)> {
        self.info.get(slot)?.as_ref().map(|(a, r)| (a.as_str(), *r))
    }

    pub fn set_level(&self, slot: usize, v: f32) {
        if let Some(s) = self.shared.slots.get(slot) {
            s.level.set(if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 });
        }
    }
    pub fn level(&self, slot: usize) -> f32 {
        self.shared.slots.get(slot).map_or(0.0, |s| s.level.get())
    }
    pub fn set_mute(&self, slot: usize, m: bool) {
        if let Some(s) = self.shared.slots.get(slot) {
            s.mute.store(m, Relaxed);
        }
    }
    pub fn muted(&self, slot: usize) -> bool {
        self.shared.slots.get(slot).is_some_and(|s| s.mute.load(Relaxed))
    }
    pub fn set_solo(&self, slot: usize, m: bool) {
        if let Some(s) = self.shared.slots.get(slot) {
            s.solo.store(m, Relaxed);
        }
    }
    pub fn soloed(&self, slot: usize) -> bool {
        self.shared.slots.get(slot).is_some_and(|s| s.solo.load(Relaxed))
    }
    /// Steps the slot's role (a label and colour only; the roles guessed from names can be wrong).
    pub fn cycle_role(&mut self, slot: usize) {
        if let Some(Some((_, role))) = self.info.get_mut(slot) {
            *role = role.next();
        }
    }
    pub fn dest(&self, slot: usize) -> u8 {
        self.shared.slots.get(slot).map_or(MAIN, |s| s.dest.load(Relaxed))
    }
    pub fn set_dest(&self, slot: usize, d: u8) {
        if let Some(s) = self.shared.slots.get(slot) {
            s.dest.store(if d & (MAIN | OUT2 | OUT3) == 0 { MAIN } else { d & (MAIN | OUT2 | OUT3) }, Relaxed);
        }
    }
    /// Steps the slot to the next destination in `DESTS`.
    pub fn cycle_dest(&self, slot: usize) {
        let i = DESTS.iter().position(|d| *d == self.dest(slot)).unwrap_or(0);
        self.set_dest(slot, DESTS[(i + 1) % DESTS.len()]);
    }
    /// Peak of the slot's contribution to the last block, 0..1.
    pub fn peak(&self, slot: usize) -> f32 {
        self.shared.slots.get(slot).map_or(0.0, |s| s.peak.get())
    }

    pub fn state(&self) -> RackState {
        RackState {
            slots: (0..MAX_SLOTS)
                .map(|i| {
                    self.info[i].as_ref().map(|(app, role)| SlotState {
                        app: app.clone(),
                        role: *role,
                        level: self.level(i),
                        mute: self.muted(i),
                        solo: self.soloed(i),
                        dest: self.dest(i),
                    })
                })
                .collect(),
        }
    }

    /// Makes the rack match `st` (a scene recall). A slot whose app is no longer installed ends up empty, and its
    /// name is returned so the screen can say what is missing instead of playing without it.
    pub fn apply(&mut self, st: &RackState) -> Vec<String> {
        let mut missing = Vec::new();
        for i in 0..MAX_SLOTS {
            match st.slots.get(i).and_then(|s| s.as_ref()) {
                Some(s) => {
                    if self.assign(i, &s.app, s.role).is_ok() {
                        self.set_level(i, s.level);
                        self.set_mute(i, s.mute);
                        self.set_solo(i, s.solo);
                        self.set_dest(i, s.dest);
                    } else {
                        self.clear(i);
                        missing.push(s.app.clone());
                    }
                }
                None => self.clear(i),
            }
        }
        missing
    }
}

/// Audio-thread side: sums the slots into a mono block. Never allocates, locks for long, or panics.
pub struct RackMix {
    shared: Arc<Shared>,
    bus: Arc<AudioBus>,
    /// What the slots sent to Out 2 and Out 3 sum to (kept between calls, sized once).
    pairs: [Vec<f32>; 2],
    used: [bool; 2],
    frames: usize,
}

impl RackMix {
    /// Overwrites `out` with the sum of every audible slot sent to Main, `out.len()` frames (at most `BUS_FRAMES`);
    /// `pair(0)` and `pair(1)` hold what went to Out 2 and Out 3.
    pub fn render(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        let frames = out.len().min(BUS_FRAMES);
        self.used = [false; 2];
        for p in &mut self.pairs {
            p[..frames].fill(0.0);
        }
        let any_solo = self.shared.slots.iter().any(|s| s.solo.load(Relaxed) && s.source.load(Relaxed) != NO_SOURCE);
        for s in &self.shared.slots {
            let src = s.source.load(Relaxed);
            if src == NO_SOURCE {
                continue;
            }
            let dest = s.dest.load(Relaxed);
            let audible = !s.mute.load(Relaxed) && (!any_solo || s.solo.load(Relaxed));
            let gain = if audible { s.level.get() } else { 0.0 };
            let mut peak = 0.0f32;
            if let Some(buf) = self.bus.get(src) {
                // A busy buffer costs one block of this slot, not a glitch in the rest.
                if let Ok(b) = buf.try_lock() {
                    for (i, x) in b.iter().take(frames).enumerate() {
                        let y = if x.is_finite() { x * gain } else { 0.0 };
                        if dest & MAIN != 0 {
                            out[i] += y;
                        }
                        if dest & OUT2 != 0 {
                            self.pairs[0][i] += y;
                        }
                        if dest & OUT3 != 0 {
                            self.pairs[1][i] += y;
                        }
                        peak = peak.max(y.abs());
                    }
                }
            }
            self.used[0] |= dest & OUT2 != 0;
            self.used[1] |= dest & OUT3 != 0;
            s.peak.set(peak);
        }
        self.frames = frames;
    }

    /// The block for Out 2 (`0`) or Out 3 (`1`) from the last `render`.
    pub fn pair(&self, p: usize) -> &[f32] {
        &self.pairs[p][..self.frames]
    }

    /// Whether any audible-or-not slot was sent to that pair last block (so the host should write it).
    pub fn pair_used(&self, p: usize) -> bool {
        self.used[p]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(buf: &Arc<std::sync::Mutex<Vec<f32>>>, v: f32, n: usize) {
        let mut b = buf.lock().unwrap();
        b.clear();
        b.extend((0..n).map(|i| v * ((i as f32) * 0.3).sin()));
    }
    fn energy(x: &[f32]) -> f32 {
        x.iter().map(|v| v * v).sum()
    }
    fn setup() -> (Rack, Arc<std::sync::Mutex<Vec<f32>>>, Arc<std::sync::Mutex<Vec<f32>>>) {
        let bus = Arc::new(AudioBus::new());
        let a = bus.register("Drums");
        let b = bus.register("Atlas");
        (Rack::new(bus), a, b)
    }

    #[test]
    fn a_slotted_app_is_heard_and_clearing_silences_it() {
        let (mut r, a, _) = setup();
        let mut m = r.mixer();
        r.assign(0, "Drums", Role::Drums).unwrap();
        feed(&a, 0.5, 256);
        let mut out = [0.0f32; 256];
        m.render(&mut out);
        assert!(energy(&out) > 1.0, "slot must pass the app's audio");
        r.clear(0);
        m.render(&mut out);
        assert_eq!(energy(&out), 0.0);
    }

    #[test]
    fn mute_level_and_solo_shape_the_mix() {
        let (mut r, a, b) = setup();
        let mut m = r.mixer();
        r.assign(0, "Drums", Role::Drums).unwrap();
        r.assign(1, "Atlas", Role::Synth).unwrap();
        feed(&a, 0.5, 128);
        feed(&b, 0.5, 128);
        let mut both = [0.0f32; 128];
        m.render(&mut both);
        r.set_mute(0, true);
        let mut one = [0.0f32; 128];
        m.render(&mut one);
        assert!(energy(&one) < energy(&both) * 0.6 && energy(&one) > 0.0);
        r.set_mute(0, false);
        r.set_level(1, 0.0);
        m.render(&mut one);
        assert!(energy(&one) < energy(&both) * 0.6);
        r.set_level(1, 0.8);
        r.set_solo(1, true);
        m.render(&mut one);
        let mut solo_only = [0.0f32; 128];
        r.set_solo(1, false);
        r.set_mute(0, true);
        m.render(&mut solo_only);
        assert!((energy(&one) - energy(&solo_only)).abs() < 1e-3, "solo must equal muting every other slot");
        assert!(r.peak(1) > 0.0);
    }

    #[test]
    fn a_slot_can_go_to_main_out_2_out_3_or_both_and_the_choice_is_saved() {
        let (mut r, a, b) = setup();
        let mut m = r.mixer();
        r.assign(0, "Drums", Role::Drums).unwrap();
        r.assign(1, "Atlas", Role::Synth).unwrap();
        feed(&a, 0.5, 64);
        feed(&b, 0.5, 64);
        r.set_dest(0, OUT2);
        r.set_dest(1, MAIN | OUT3);
        let mut main = [0.0f32; 64];
        m.render(&mut main);
        let (o2, o3) = (energy(m.pair(0)), energy(m.pair(1)));
        assert!(m.pair_used(0) && m.pair_used(1));
        assert!(o2 > 1.0 && o3 > 1.0 && energy(&main) > 1.0);
        assert!((energy(&main) - o3).abs() < 1e-3, "Atlas is on Main and Out 3 equally; Drums is only on Out 2");
        r.set_dest(0, MAIN);
        m.render(&mut main);
        assert!(!m.pair_used(0) && m.pair_used(1));
        assert_eq!(energy(m.pair(0)), 0.0);
        r.set_dest(0, OUT3);
        r.cycle_dest(1);
        assert_eq!(r.dest(1), MAIN, "Main + Out 3 steps on to Main");
        r.cycle_dest(1);
        assert_eq!(r.dest(1), OUT2);
        let st = r.state();
        let back: RackState = serde_json::from_str(&serde_json::to_string(&st).unwrap()).unwrap();
        assert_eq!(back.slots[0].as_ref().unwrap().dest, OUT3);
        assert_eq!(dest_label(MAIN | OUT2), "Main + Out 2");
        r.set_dest(0, 0);
        assert_eq!(r.dest(0), MAIN, "no destination at all is refused");
    }

    #[test]
    fn a_wrong_role_guess_can_be_stepped_through_all_seven_and_back() {
        let (mut r, _, _) = setup();
        r.assign(0, "Drums", Role::Synth).unwrap();
        let start = r.app(0).unwrap().1;
        for _ in 0..7 {
            r.cycle_role(0);
        }
        assert_eq!(r.app(0).unwrap().1, start);
        r.cycle_role(3);
        assert!(r.app(3).is_none(), "an empty slot has no role to step");
    }

    #[test]
    fn an_app_with_no_audio_is_refused_and_bad_samples_are_scrubbed() {
        let (mut r, a, _) = setup();
        assert!(r.assign(0, "Nope", Role::Synth).is_err());
        assert!(r.app(0).is_none());
        assert!(r.assign(MAX_SLOTS, "Drums", Role::Drums).is_err());
        let mut m = r.mixer();
        r.assign(0, "Drums", Role::Drums).unwrap();
        a.lock().unwrap().extend([f32::NAN, f32::INFINITY, 0.25]);
        let mut out = [0.0f32; 3];
        m.render(&mut out);
        assert!(out.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn a_scene_round_trips_and_reports_a_missing_app() {
        let (mut r, _, _) = setup();
        r.assign(0, "Drums", Role::Drums).unwrap();
        r.assign(2, "Atlas", Role::Synth).unwrap();
        r.set_level(2, 0.3);
        r.set_mute(2, true);
        let st = r.state();
        let json = serde_json::to_string(&st).unwrap();
        let back: RackState = serde_json::from_str(&json).unwrap();
        assert_eq!(back, st);
        let mut other = Rack::new(Arc::new(AudioBus::new()));
        let missing = other.apply(&back);
        assert_eq!(missing, vec!["Drums".to_string(), "Atlas".to_string()]);
        assert!(other.app(0).is_none());
        let bus = Arc::new(AudioBus::new());
        bus.register("Drums");
        bus.register("Atlas");
        let mut again = Rack::new(bus);
        assert!(again.apply(&back).is_empty());
        assert_eq!(again.state(), st);
    }
}
