//! A Patch: a named set of added apps laid out as boxes on a map, and the
//! links between them. Links are the device's own buses -- notes on the
//! NoteBus, audio on the AudioBus (into an effect's input), modulation on
//! the ModBus (a CV Tools "From app" lane) -- so a Patch is the picture of
//! what is wired, and `link` / `unlink` make the picture true. Several
//! patches can be open at once; an app can be in more than one.
//!
//! Patches are JSON in `saves/patches/`.

use crate::app::{App, CvLaneSpec, Param};
use crate::rig::{audio_source, source_gate, Roles, Wiring, CV_TOOLS};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

/// Farthest a box may sit from the origin (map pixels); NaN becomes 0 so a bad
/// coordinate can never reach a saved file (JSON writes NaN as null, which then
/// fails to load and the whole patch is lost).
pub const WORLD_LIMIT: f32 = 20_000.0;
pub const NAME_MAX: usize = 16;
/// Most boxes and cables a patch file may hold (the catalogue has about 70 apps).
pub const MAX_BOXES: usize = 256;
pub const MAX_LINKS: usize = 1024;
/// Most saved parameters of one copy of an app, and the longest label or value kept.
pub const MAX_PARAMS: usize = 64;
const PARAM_TEXT_MAX: usize = 48;

static NEXT_UID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
/// A number no other patch of this run has (a patch's identity; not saved).
pub fn next_uid() -> u64 {
    NEXT_UID.fetch_add(1, Ordering::Relaxed)
}

fn world(v: f32) -> f32 {
    if v.is_nan() { 0.0 } else { v.clamp(-WORLD_LIMIT, WORLD_LIMIT) }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PBox {
    pub app: String,
    pub x: f32,
    pub y: f32,
    /// Set for a runtime copy ("Plaits 2"): the installed app it is a copy of (see `instances.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_of: Option<String>,
    /// A copy's parameters (an installed app keeps its own).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
}

impl PBox {
    pub fn plain(app: &str, x: f32, y: f32) -> PBox {
        PBox { app: app.into(), x, y, copy_of: None, params: Vec::new() }
    }
}

static OWNERS: std::sync::OnceLock<std::sync::RwLock<std::collections::HashMap<String, String>>> = std::sync::OnceLock::new();

/// Remembers which app declares each modulation name, from the manifests. A name's
/// prefix is not always its app: every app has a "Mixer: <App> Level" dial (its Mixer
/// strip) and Loom's tracks are "Loom T1: Gate"; a cable into either belongs to the
/// app that declared it, or it would name an app that is not on the map (an invisible
/// cable that removing the app does not take away).
pub fn register_owners(manifests: &[crate::manifest::AppManifest]) {
    let lock = OWNERS.get_or_init(Default::default);
    let Ok(mut map) = lock.write() else { return };
    for m in manifests {
        for n in m.mod_inputs.iter().chain(m.mod_outputs.iter()) {
            if crate::modbus::split_name(n).0 != m.name {
                map.insert(n.clone(), m.name.clone());
            }
        }
    }
}

/// The app a modulation name ("Plaits: Pulse W", "Mixer: Plaits Level") belongs to.
pub fn owner_of(name: &str) -> String {
    if let Some(Ok(map)) = OWNERS.get().map(|l| l.read()) {
        if let Some(o) = map.get(name) {
            return o.clone();
        }
    }
    crate::modbus::split_name(name).0.to_string()
}

/// One cable. Notes and audio name the two apps; a mod link names the
/// output and the dial ("Marbles: X1" -> "Plaits: Pulse W").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Link {
    Notes { from: String, to: String },
    /// `port` is the input of `to` it enters (0 unless the app has several: Warps 0 carrier, 1 modulator).
    /// `out` is the output of `from` the cable leaves: its place in the app's manifest `audio_outputs` (0 = the first,
    /// the main output; old files have none and mean 0).
    Audio { from: String, to: String, #[serde(default, skip_serializing_if = "is_zero")] port: usize, #[serde(default, skip_serializing_if = "is_zero")] out: usize },
    /// Several `Mod` links may share one `target`: they stack (the dial moves by
    /// their sum), each with its own depth and its own direction (`invert`).
    Mod { source: String, target: String, depth: f32, #[serde(default)] lane: usize, #[serde(default)] invert: bool },
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl Link {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Link::Notes { .. } => "NOTES",
            Link::Audio { .. } => "AUDIO",
            Link::Mod { .. } => "MOD",
        }
    }
    /// The app the cable leaves.
    pub fn from_app(&self) -> String {
        match self {
            Link::Notes { from, .. } | Link::Audio { from, .. } => from.clone(),
            Link::Mod { source, .. } => owner_of(source),
        }
    }
    /// The app the cable enters.
    pub fn to_app(&self) -> String {
        match self {
            Link::Notes { to, .. } | Link::Audio { to, .. } => to.clone(),
            Link::Mod { target, .. } => owner_of(target),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    pub name: String,
    #[serde(default)]
    pub boxes: Vec<PBox>,
    #[serde(default)]
    pub links: Vec<Link>,
    /// The Pads node's default Notes cable (it follows the screen) was cut on
    /// this patch, so opening the patch leaves the pads unrouted again.
    #[serde(default)]
    pub pads_cut: bool,
    /// Apps whose audio was cut from the Mixer on this patch (their Mixer
    /// channel is muted); every other app with audio reaches the Mixer.
    #[serde(default)]
    pub mixer_cut: Vec<String>,
    #[serde(skip)]
    pub path: Option<PathBuf>,
    /// This patch's identity for the run (the live copies of an app belong to one patch at a time).
    #[serde(skip, default = "next_uid")]
    pub uid: u64,
}

impl Patch {
    pub fn new(name: &str) -> Self {
        Self { name: name.into(), boxes: Vec::new(), links: Vec::new(), pads_cut: false, mixer_cut: Vec::new(), path: None, uid: next_uid() }
    }

    /// The copies of apps this patch holds, as (name, installed app it copies).
    pub fn instances(&self) -> Vec<(String, String)> {
        self.boxes.iter().filter_map(|b| b.copy_of.as_ref().map(|base| (b.app.clone(), base.clone()))).collect()
    }

    /// Puts a copy of `base` on the map under `name` (see `instances::next_name`), with the parameters it
    /// starts with. Nothing happens if the name is on the map.
    pub fn add_copy(&mut self, base: &str, name: &str, x: f32, y: f32, params: Vec<Param>) {
        if self.has(name) {
            return;
        }
        self.boxes.push(PBox { app: name.into(), x: world(x), y: world(y), copy_of: Some(base.into()), params });
    }

    fn touches(l: &Link, names: &[String]) -> bool {
        names.iter().any(|n| *n == l.from_app() || *n == l.to_app())
    }

    /// Lets go on the device of every cable that touches the named apps (they are going away) but keeps
    /// the records, so `relink` can make them again when the apps are back.
    pub fn suspend(&mut self, names: &[String], apps: &mut [(String, Box<dyn App>)], w: &Wiring) {
        let others: Vec<Link> = self.links.iter().filter(|l| !Self::touches(l, names)).cloned().collect();
        for l in self.links.iter_mut().rev() {
            if Self::touches(l, names) {
                release_link(l, &others, apps, w);
                // The CV lane it held is free now (and may be someone else's): never clear it again.
                if let Link::Mod { lane, .. } = l {
                    *lane = usize::MAX;
                }
            }
        }
    }

    /// Makes the recorded cables that touch the named apps true again (they were rebuilt), and their
    /// Mixer cut. Returns what could not be done.
    pub fn relink(&mut self, names: &[String], apps: &mut [(String, Box<dyn App>)], roles: &Roles, w: &Wiring) -> Vec<String> {
        let (mine, rest): (Vec<Link>, Vec<Link>) = std::mem::take(&mut self.links).into_iter().partition(|l| Self::touches(l, names));
        self.links = rest;
        let mut problems = Vec::new();
        for l in mine {
            if let Err(e) = self.link(l, apps, roles, w) {
                problems.push(e);
            }
        }
        for a in self.mixer_cut.clone() {
            if !names.contains(&a) {
                continue;
            }
            if let Some(x) = apps.iter_mut().find(|(n, _)| *n == a) {
                x.1.on_enter();
                x.1.on_exit();
            }
            set_dry(w, &a, false);
        }
        problems
    }

    /// Cuts the Pads node's default cable (the pads follow the screen) from
    /// the map: the pads then reach no instrument until a cable is made.
    pub fn cut_default_notes(&mut self, w: &Wiring) {
        self.pads_cut = true;
        // An explicit Pads cable is the same cable: cutting the pads cuts it, or the map would keep showing a dead one.
        self.links.retain(|l| !matches!(l, Link::Notes { from, .. } if from == crate::apps::pads::NAME));
        release_link(&Link::Notes { from: crate::apps::pads::NAME.into(), to: String::new() }, &self.links, &mut [], w);
    }

    pub fn has(&self, app: &str) -> bool {
        self.boxes.iter().any(|b| b.app == app)
    }

    /// Adds an app on the map at the next free spot (a loose grid). Adding
    /// one that is already there does nothing.
    pub fn add(&mut self, app: &str) {
        if self.has(app) {
            return;
        }
        let n = self.boxes.len();
        self.boxes.push(PBox::plain(app, 30.0 + (n % 4) as f32 * 190.0, 30.0 + (n / 4) as f32 * 150.0));
    }

    /// Adds an app with its top-left at (x, y) (nothing happens if it is already there).
    pub fn add_at(&mut self, app: &str, x: f32, y: f32) {
        if self.has(app) {
            return;
        }
        self.boxes.push(PBox::plain(app, world(x), world(y)));
    }

    /// Sends the app's audio to the Mixer (its channel opens) or cuts it
    /// (the channel is muted). The patch remembers a cut.
    pub fn set_in_mixer(&mut self, app: &str, on: bool, apps: &mut [(String, Box<dyn App>)], w: &Wiring) {
        self.mixer_cut.retain(|a| a != app);
        if !on {
            self.mixer_cut.push(app.to_string());
        }
        // An app that was never opened has no Mixer channel until it is built.
        if let Some(a) = apps.iter_mut().find(|(n, _)| n == app) {
            a.1.on_enter();
            a.1.on_exit();
        }
        set_dry(w, app, on);
    }

    /// Takes an app off the map and returns the cables that went with it
    /// (the caller lets go of them on the buses with `release_link`).
    pub fn remove(&mut self, app: &str) -> Vec<Link> {
        self.boxes.retain(|b| b.app != app);
        let (gone, kept): (Vec<Link>, Vec<Link>) = self.links.drain(..).partition(|l| l.from_app() == app || l.to_app() == app);
        self.links = kept;
        gone
    }

    pub fn move_box(&mut self, app: &str, x: f32, y: f32) {
        if let Some(b) = self.boxes.iter_mut().find(|b| b.app == app) {
            b.x = world(x);
            b.y = world(y);
        }
    }

    /// Cables in and out of one app, for its zoomed view.
    pub fn links_of(&self, app: &str) -> Vec<&Link> {
        self.links.iter().filter(|l| l.from_app() == app || l.to_app() == app).collect()
    }

    /// Makes `link` true on the device and records it. Returns what went
    /// wrong, in words, if it could not be done (nothing is recorded then).
    pub fn link(&mut self, mut link: Link, apps: &mut [(String, Box<dyn App>)], roles: &Roles, w: &Wiring) -> Result<(), String> {
        let names: Vec<String> = apps.iter().map(|(n, _)| n.clone()).collect();
        let index = |name: &str| names.iter().position(|n| n == name);
        // A cable joins two boxes of this map. (A sheet left open while the box went, or while
        // another patch was shown, would otherwise wire the device with a cable nobody can see.)
        for app in [link.from_app(), link.to_app()] {
            if !self.has(&app) {
                return Err(format!("{app} is not on this map"));
            }
        }
        match &mut link {
            Link::Notes { from, to } => {
                // `to` is an app, a copy, or a device on the note bus (a "MIDI Out: ..." port): anything with an inbox.
                let Some(f) = index(from) else { return Err("an app is not on this device".into()) };
                let Some(slot) = w.notes.instrument_index(to) else {
                    return Err(if index(to).is_some() { format!("{to} does not take notes") } else { "an app is not on this device".into() });
                };
                let to_is_app = index(to).is_some();
                let is_pads = from == crate::apps::pads::NAME;
                // Build first: a source without its own voices resets its route the first time it is built.
                apps[f].1.on_enter();
                apps[f].1.on_exit();
                let id = roles.id_of(from).unwrap_or("");
                let mut routed = false;
                for (name, owner, route) in w.notes.sources() {
                    if owner == id || name == *from || name.starts_with(&format!("{from} ")) {
                        if is_pads {
                            // The pads play several instruments: the first app is the route (its pad layout, as
                            // before); every other cable (a second copy, a MIDI Out) is fanned out.
                            let cur = route.load(Ordering::Relaxed);
                            let fan = w.notes.fan_of(&name);
                            if cur == slot {
                            } else if (cur == crate::note_bus::INTERNAL || cur == crate::note_bus::NONE) && to_is_app {
                                route.store(slot, Ordering::Relaxed);
                                if let Some(fan) = &fan {
                                    fan.remove(slot);
                                }
                            } else if !fan.is_some_and(|f| f.add(slot)) {
                                return Err(format!("{from} already plays {} instruments", crate::note_bus::FAN_MAX + 1));
                            }
                        } else {
                            route.store(slot, Ordering::Relaxed);
                        }
                        routed = true;
                    }
                }
                if !routed {
                    return Err(format!("{from} has no note output"));
                }
                if apps[f].1.running() == Some(false) {
                    apps[f].1.toggle_running();
                }
            }
            Link::Audio { from, to, port, out } => {
                let (Some(f), Some(t)) = (index(from), index(to)) else { return Err("an app is not on this device".into()) };
                // Build the source first: a source that was never opened has no Mixer channel to mute yet,
                // and would then play twice (in the Mixer and through the effect).
                apps[f].1.on_enter();
                apps[f].1.on_exit();
                let src = audio_source(&w.audio, roles, from, *out).ok_or_else(|| format!("{from} has no audio output {}", *out + 1))?;
                apps[t].1.on_enter();
                apps[t].1.on_exit();
                if !apps[t].1.set_audio_input(*port, Some(src)) {
                    return Err(format!("{to} cannot take an input"));
                }
                // The effect is an insert: the source's DRY sound leaves the Mixer (its dry send closes). The cable
                // carries the source's raw output, before the Mixer, so neither the fader nor the dry send touches it.
                if let Some(g) = source_gate(&w.audio, from) {
                    // Counted from the record, so re-making every cable (apply) never double counts.
                    let others = self.links.iter().filter(|l| matches!(l, Link::Audio { from: f, .. } if f == from)).count() as u32;
                    if others == 0 {
                        g.set_dry(0.0);
                    }
                    g.set_feeds(others + 1);
                }
            }
            Link::Mod { source, target, depth, lane, invert } => {
                *depth = if depth.is_nan() { 0.5 } else { depth.clamp(0.0, 1.0) };
                if self.links.iter().any(|l| matches!(l, Link::Mod { source: s, target: t, .. } if s == source && t == target)) {
                    return Err(format!("{source} already moves {target}"));
                }
                if self.links.iter().filter(|l| matches!(l, Link::Mod { target: t, .. } if t == target)).count() >= crate::modbus::MAX_STACK {
                    return Err(format!("{target} already has {} sources", crate::modbus::MAX_STACK));
                }
                let cv = index(CV_TOOLS).ok_or("CV Tools is not on this device")?;
                let src = w.modbus.source_index(source).ok_or_else(|| format!("{source} is not a modulation output"))?;
                // A source that has never been opened is not built, and a stopped one (Tides, Stages) publishes
                // nothing, so the cable would carry a flat line: build it and start it, as a note cable does.
                if let Some(o) = index(&owner_of(source)) {
                    apps[o].1.on_enter();
                    apps[o].1.on_exit();
                    if apps[o].1.running() == Some(false) {
                        apps[o].1.toggle_running();
                    }
                }
                let t = w.modbus.index_of(target).ok_or_else(|| format!("{target} is not a dial"))?;
                apps[cv].1.on_enter();
                apps[cv].1.on_exit();
                let free = apps[cv].1.free_cv_lane().ok_or("no free CV lane")?;
                *lane = free;
                let spec = CvLaneSpec { shape: "From app".into(), clock: "x1".into(), target: t, level: *depth, follow: None, from: Some(src), invert: *invert };
                if !apps[cv].1.set_cv_lane(free, &spec) {
                    return Err("no free CV lane".into());
                }
                w.modbus.bind(src, t);
            }
        }
        if matches!(&link, Link::Notes { from, .. } if from == crate::apps::pads::NAME) {
            self.pads_cut = false;
        }
        // The buses hold one route per note source and one input per effect, so a new
        // cable replaces the one it took over (the device already did; the map must say so).
        let clash: Vec<usize> = self.links.iter().enumerate().filter(|(_, o)| match (&link, &**o) {
            // One route per source, except the Pads node: it plays every instrument it is cabled to.
            (Link::Notes { from, to }, Link::Notes { from: f, to: t }) => from == f && (from != crate::apps::pads::NAME || to == t),
            (Link::Audio { to, port, .. }, Link::Audio { to: t, port: q, .. }) => to == t && port == q,
            _ => false,
        }).map(|(i, _)| i).collect();
        for i in clash.into_iter().rev() {
            if let Link::Audio { from, .. } = self.links.remove(i) {
                let still = self.links.iter().chain(std::iter::once(&link)).any(|l| matches!(l, Link::Audio { from: f, .. } if *f == from));
                if let Some(g) = source_gate(&w.audio, &from) {
                    g.set_feeds(g.feeds().saturating_sub(1));
                }
                if !still {
                    self.mixer_cut.retain(|a| *a != from);
                    set_dry(w, &from, true);
                }
            }
        }
        self.links.push(link);
        Ok(())
    }

    /// The modulation cables stacked on `target` ("Plaits: Pulse W"), as indices into `links`.
    pub fn mods_into(&self, target: &str) -> Vec<usize> {
        self.links.iter().enumerate().filter(|(_, l)| matches!(l, Link::Mod { target: t, .. } if t == target)).map(|(i, _)| i).collect()
    }

    /// Changes the depth (0..1) and direction of modulation cable `i` while it
    /// runs (its CV Tools lane is rewritten in place; the other cables on the
    /// dial are untouched).
    pub fn set_mod(&mut self, i: usize, depth: f32, invert: bool, apps: &mut [(String, Box<dyn App>)], w: &Wiring) -> Result<(), String> {
        let Some(Link::Mod { source, target, depth: d, lane, invert: inv }) = self.links.get_mut(i) else { return Err("that is not a modulation cable".into()) };
        let cv = apps.iter().position(|(n, _)| n == CV_TOOLS).ok_or("CV Tools is not on this device")?;
        let src = w.modbus.source_index(source).ok_or_else(|| format!("{source} is not a modulation output"))?;
        let t = w.modbus.index_of(target).ok_or_else(|| format!("{target} is not a dial"))?;
        let depth = if depth.is_nan() { *d } else { depth.clamp(0.0, 1.0) };
        let spec = CvLaneSpec { shape: "From app".into(), clock: "x1".into(), target: t, level: depth, follow: None, from: Some(src), invert };
        if !apps[cv].1.set_cv_lane(*lane, &spec) {
            return Err("that cable's CV lane is gone".into());
        }
        *d = depth;
        *inv = invert;
        Ok(())
    }

    /// Breaks cable `i` on the device and forgets it.
    pub fn unlink(&mut self, i: usize, apps: &mut [(String, Box<dyn App>)], w: &Wiring) {
        if i >= self.links.len() {
            return;
        }
        let link = self.links.remove(i);
        release_link(&link, &self.links, apps, w);
        // Taking the effect away hands the source back to the Mixer.
        if let Link::Audio { from, .. } = &link {
            self.mixer_cut.retain(|a| a != from);
        }
        // A removed Pads cable leaves the pads unrouted, and that is kept with the patch.
        if matches!(&link, Link::Notes { from, .. } if from == crate::apps::pads::NAME) {
            self.pads_cut = true;
        }
    }

    /// Re-makes every cable (after load, or when the patch is opened).
    pub fn apply(&mut self, apps: &mut [(String, Box<dyn App>)], roles: &Roles, w: &Wiring) -> Vec<String> {
        let links = std::mem::take(&mut self.links);
        let mut problems = Vec::new();
        // A cable to a copy of an app that is not built (its patch is not the open one) waits for it: the
        // record stays, `relink` makes it when the copy is back.
        let built: std::collections::HashSet<String> = apps.iter().map(|(n, _)| n.clone()).collect();
        let waiting = |l: &Link, boxes: &[PBox]| [l.from_app(), l.to_app()].iter().any(|a| boxes.iter().any(|b| b.copy_of.is_some() && b.app == *a) && !built.contains(a));
        let mut deferred = Vec::new();
        for mut l in links {
            if waiting(&l, &self.boxes) {
                deferred.push(l);
                continue;
            }
            // A cable that names an app this device does not have (uninstalled, or from another build) is DORMANT:
            // it stays in the patch (greyed on the map, written back on save) and is made true the next time
            // the app is here. Dropping it would lose it for good with the next save.
            if Self::dormant_in(&l, &built, w) {
                if let Link::Mod { lane, .. } = &mut l {
                    *lane = usize::MAX;
                }
                deferred.push(l);
                continue;
            }
            if let Err(e) = self.link(l, apps, roles, w) {
                problems.push(e);
            }
        }
        self.links.extend(deferred);
        for a in self.mixer_cut.clone() {
            if let Some(x) = apps.iter_mut().find(|(n, _)| *n == a) {
                x.1.on_enter();
                x.1.on_exit();
            }
            set_dry(w, &a, false);
        }
        for m in self.missing_apps(apps, w) {
            problems.push(format!("{m} is not installed: its cables wait for it"));
        }
        if self.pads_cut && !self.links.iter().any(|l| matches!(l, Link::Notes { from, .. } if from == crate::apps::pads::NAME)) {
            release_link(&Link::Notes { from: crate::apps::pads::NAME.into(), to: String::new() }, &self.links, apps, w);
        }
        problems
    }

    /// True when the cable names an app that is not among `built` (the apps this device has).
    pub fn dormant_in(l: &Link, built: &std::collections::HashSet<String>, w: &Wiring) -> bool {
        let present = |n: &str| built.contains(n) || w.notes.instrument_index(n).is_some();
        !present(&l.from_app()) || !present(&l.to_app())
    }

    /// The apps a box of this patch names that this device does not have (shown as "missing app").
    pub fn missing_apps(&self, apps: &[(String, Box<dyn App>)], w: &Wiring) -> Vec<String> {
        self.boxes.iter().filter(|b| b.copy_of.is_none() && !apps.iter().any(|(n, _)| *n == b.app) && w.notes.instrument_index(&b.app).is_none()).map(|b| b.app.clone()).collect()
    }

    /// True for a patch that is only what an older build made on its own and
    /// nobody touched: the auto-named empty tabs ("Echo", "Pulse", ...), the same
    /// with just the Pads node on it, and the three-box "Drift" fixture the map's
    /// pointer test used to write into the real saves. Such a file is ignored when
    /// the patches load (it is left on disk); a patch you named, or put anything
    /// else on, or cabled, is never one.
    pub fn is_old_sample(&self) -> bool {
        const OLD_NAMES: [&str; 24] = ["Drift", "Pulse", "Bloom", "Tide", "Ember", "Haze", "Echo", "Moss", "Dusk", "Flint", "Orbit", "Reed", "Slate", "Fern", "Glow", "Wisp", "Cinder", "Lumen", "Marsh", "Prism", "Quill", "Rift", "Sable", "Thorn"];
        if !OLD_NAMES.contains(&self.name.as_str()) || !self.links.is_empty() || !self.mixer_cut.is_empty() {
            return false;
        }
        let at = |i: usize, app: &str, x: f32, y: f32| self.boxes.get(i).is_some_and(|b| b.app == app && b.x == x && b.y == y);
        match self.boxes.len() {
            0 => true,
            1 => self.boxes[0].app == crate::apps::pads::NAME,
            3 => self.name == "Drift" && at(0, "Gust", 30.0, 30.0) && at(1, "Oasis", 280.0, 20.0) && at(2, "Hail", 520.0, 60.0),
            _ => false,
        }
    }

    /// Makes a patch read from disk safe to use: the name fits the keyboard (16
    /// characters), coordinates are finite and inside the world, an app is on the map
    /// once, cables that name an app that is not on the map or repeat another are
    /// dropped, mod depths are 0..1 and no dial carries more than `MAX_STACK` sources.
    /// Applies the saved settings of the installed (non-copy) boxes to the running apps. Copies
    /// are restored by `Host::sync`; this is the same thing for the apps every rig has.
    pub fn apply_params(&self, apps: &mut [(String, Box<dyn App>)]) {
        for b in self.boxes.iter().filter(|b| b.copy_of.is_none() && !b.params.is_empty()) {
            if let Some((_, app)) = apps.iter_mut().find(|(n, _)| *n == b.app) {
                app.restore_params(&b.params);
            }
        }
    }

    pub fn sanitize(&mut self) {
        self.name = self.name.chars().filter(|c| !c.is_control()).take(NAME_MAX).collect::<String>().trim().to_string();
        if self.name.is_empty() {
            self.name = "Patch".into();
        }
        let mut seen = std::collections::HashSet::new();
        self.boxes.retain(|b| seen.insert(b.app.clone()));
        // A copy is "<app> <n>" of an app, with a short list of short parameters; there are only so many.
        let (mut per_app, mut total) = (std::collections::HashMap::<String, usize>::new(), 0usize);
        self.boxes.retain_mut(|b| {
            let Some(base) = b.copy_of.clone() else {
                // An installed app has no instance name to rebuild, but the patch may still carry
                // the few settings it wants (a Marbles jitter, a Pam's tempo): applied on open.
                b.params.truncate(MAX_PARAMS);
                for p in b.params.iter_mut() {
                    p.label = p.label.chars().take(PARAM_TEXT_MAX).collect();
                    p.value = p.value.chars().take(PARAM_TEXT_MAX).collect();
                    p.norm = p.norm.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0));
                }
                return true;
            };
            let ok = crate::instances::number_of(&base, &b.app).is_some() && total < crate::instances::MAX_TOTAL && {
                let n = per_app.entry(base).or_default();
                *n += 1;
                *n <= crate::instances::MAX_PER_APP
            };
            total += ok as usize;
            b.params.truncate(MAX_PARAMS);
            for p in b.params.iter_mut() {
                p.label = p.label.chars().take(PARAM_TEXT_MAX).collect();
                p.value = p.value.chars().take(PARAM_TEXT_MAX).collect();
                p.norm = p.norm.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0));
            }
            ok
        });
        self.boxes.truncate(MAX_BOXES);
        let seen: std::collections::HashSet<String> = self.boxes.iter().map(|b| b.app.clone()).collect();
        for b in self.boxes.iter_mut() {
            b.x = world(b.x);
            b.y = world(b.y);
        }
        let mut kept: Vec<Link> = Vec::new();
        // Hashed, so a hostile file with tens of thousands of cables is still cleaned in linear time.
        let mut keys = std::collections::HashSet::new();
        let mut stacked: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for mut l in std::mem::take(&mut self.links) {
            if kept.len() >= MAX_LINKS || !seen.contains(&l.from_app()) || !seen.contains(&l.to_app()) {
                continue;
            }
            if let Link::Mod { depth, .. } = &mut l {
                *depth = if depth.is_nan() { 0.5 } else { depth.clamp(0.0, 1.0) };
            }
            let key = match &l {
                Link::Mod { source, target, .. } => ("mod", source.clone(), target.clone()),
                Link::Notes { from, to } => ("notes", from.clone(), to.clone()),
                Link::Audio { from, to, port, out } => ("audio", format!("{from}#{out}"), format!("{to}#{port}")),
            };
            if !keys.insert(key) {
                continue;
            }
            if let Link::Mod { target, .. } = &l {
                let n = stacked.entry(target.clone()).or_default();
                if *n >= crate::modbus::MAX_STACK {
                    continue;
                }
                *n += 1;
            }
            kept.push(l);
        }
        self.links = kept;
        let mut once = std::collections::HashSet::new();
        self.mixer_cut.retain(|a| once.insert(a.clone()));
    }

    /// Lets go of every cable this patch holds and gives its Mixer channels back (the
    /// patch is closed or deleted).
    pub fn release_all(&self, apps: &mut [(String, Box<dyn App>)], w: &Wiring) {
        for l in self.links.iter().rev() {
            release_link(l, &[], apps, w);
        }
        for a in &self.mixer_cut {
            set_dry(w, a, true);
        }
    }

    pub fn slug(&self) -> String {
        let s: String = self.name.chars().take(48).map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
        let s = s.trim_matches('-').to_string();
        if s.is_empty() { "patch".into() } else { s }
    }
}

/// Puts an app's dry sound into the Mixer (`on`) or takes it out. Only the dry send moves: the Mixer fader and the
/// app's cables are not touched (an effect cabled to the app hears its raw output either way).
fn set_dry(w: &Wiring, app: &str, on: bool) {
    if let Some(g) = source_gate(&w.audio, app) {
        g.set_dry(if on { 1.0 } else { 0.0 });
    }
}

/// Lets go of what `link` held. `others` are the cables that remain, so a
/// source still feeding an effect is not un-muted by mistake.
pub fn release_link(link: &Link, others: &[Link], apps: &mut [(String, Box<dyn App>)], w: &Wiring) {
    match link {
        Link::Audio { from, to, port, .. } => {
            if let Some(i) = apps.iter().position(|(n, _)| n == to) {
                apps[i].1.set_audio_input(*port, None);
            }
            let feeds = others.iter().filter(|l| matches!(l, Link::Audio { from: f, .. } if f == from)).count() as u32;
            if let Some(g) = source_gate(&w.audio, from) {
                g.set_feeds(feeds);
                // The last cable gone: the dry sound is back in the Mixer.
                if feeds == 0 {
                    g.set_dry(1.0);
                }
            }
        }
        Link::Mod { target, lane, source, .. } => {
            if let Some(cv) = apps.iter().position(|(n, _)| n == CV_TOOLS) {
                apps[cv].1.clear_cv_lane(*lane);
            }
            // Only this cable's binding goes: other sources stacked on the dial, and
            // this source's other dials, stay bound.
            if let (Some(s), Some(t)) = (w.modbus.source_index(source), w.modbus.index_of(target)) {
                w.modbus.unbind(s, t);
            }
            let _ = others;
        }
        Link::Notes { from, to } => {
            let slot = w.notes.instrument_index(to);
            for (name, _owner, route) in w.notes.sources() {
                if name == *from || name.starts_with(&format!("{from} ")) {
                    if *from == crate::apps::pads::NAME && !to.is_empty() {
                        // One cable of several: only the instrument it named lets go.
                        if let Some(slot) = slot {
                            if route.load(Ordering::Relaxed) == slot {
                                route.store(crate::note_bus::NONE, Ordering::Relaxed);
                            }
                            if let Some(fan) = w.notes.fan_of(&name) {
                                fan.remove(slot);
                            }
                        }
                    } else {
                        route.store(crate::note_bus::NONE, Ordering::Relaxed);
                        if *from == crate::apps::pads::NAME {
                            if let Some(fan) = w.notes.fan_of(&name) {
                                fan.clear();
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The apps that began as eurorack-module firmware were renamed (docs/MI_RENAME.md). Ids never changed, but patches,
/// mixer and note routes, Studio projects and copies ("Plaits 2") save an app by its DISPLAY name and its ports
/// ("Plaits: Harmonics", "Mixer: Plaits Level"), so files written before the rename name apps that no longer exist.
/// This reads them once and writes the new names; the old file is kept beside it as `<file>.pre-rename`.
/// "Plaits" was renamed "Fount", then "Spring", then "Oasis"; all three old names map to "Oasis". A folder already
/// migrated to the Fount names (marker `.names_v1`) gets a second pass (marker `.names_v2`, backup `<file>.pre-rename2`),
/// and a folder at the Spring names (`.names_v2`) a third (marker `.names_v3`, backup `<file>.pre-rename3`); a folder
/// with no marker goes from any of them to Oasis in one pass.
pub mod legacy_names {
    use std::path::{Path, PathBuf};

    /// Old display name -> new display name. "Tides 1" must be tried before "Tides".
    pub const LEGACY: &[(&str, &str)] = &[
        ("Tides 1", "Eddy"), ("Plaits", "Oasis"), ("Fount", "Oasis"), ("Spring", "Oasis"), ("Braids", "Ore"), ("Elements", "Reed"), ("Rings", "Cove"), ("Clouds", "Hail"),
        ("Beads", "Mote"), ("Warps", "Shear"), ("Marbles", "Gust"), ("Streams", "Sluice"), ("Stages", "Tier"), ("Peaks", "Ridge"),
        ("Tides", "Spate"), ("Frames", "Trek"), ("Yarns", "Ford"), ("Veils", "Mist"), ("Blinds", "Lake"), ("Shades", "Ebb"),
        ("Kinks", "Shale"), ("Links", "Fork"), ("Ripples", "Strait"), ("Shelves", "Terrace"), ("Blades", "Ravine"), ("Ears", "Owl"),
    ];

    /// True when `rest` (what follows an app's name) is one of the shapes an app name has in a save: nothing, a port
    /// (": Out"), a copy number ("2", "2: Out", "2 Level"), "(Aux)", "Level", or a multiply sign.
    fn rest_ok(rest: &str) -> bool {
        if rest.is_empty() || rest.starts_with(':') || rest.starts_with(" (") || rest == " Level" || rest.starts_with(" \u{d7}") {
            return true;
        }
        match rest.strip_prefix(' ') {
            Some(r) => {
                let digits = r.chars().take_while(|c| c.is_ascii_digit()).count();
                digits > 0 && { let after = &r[digits..]; after.is_empty() || after.starts_with(':') || after.starts_with(" (") || after == " Level" }
            }
            None => false,
        }
    }

    /// The new spelling of one saved string, or None when it is not an old app name (or one of its ports).
    pub fn migrate_str(s: &str) -> Option<String> {
        for prefix in ["", "Mixer: "] {
            let Some(body) = s.strip_prefix(prefix) else { continue };
            for (old, new) in LEGACY {
                if let Some(rest) = body.strip_prefix(old) {
                    if rest_ok(rest) {
                        return Some(format!("{prefix}{new}{rest}"));
                    }
                }
            }
        }
        None
    }

    /// Rewrites every old name in a JSON value, in string values and in object keys. True when something changed.
    pub fn migrate_json(v: &mut serde_json::Value) -> bool {
        match v {
            serde_json::Value::String(s) => match migrate_str(s) { Some(n) => { *s = n; true } None => false },
            serde_json::Value::Array(a) => a.iter_mut().fold(false, |c, x| migrate_json(x) | c),
            serde_json::Value::Object(m) => {
                let mut changed = false;
                let old: Vec<String> = m.keys().cloned().collect();
                let mut out = serde_json::Map::new();
                for k in old {
                    let mut val = m.remove(&k).unwrap();
                    changed |= migrate_json(&mut val);
                    let key = match migrate_str(&k) { Some(n) => { changed = true; n } None => k };
                    out.insert(key, val);
                }
                *m = out;
                changed
            }
            _ => false,
        }
    }

    fn walk(dir: &Path, depth: usize, files: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth < 4 { walk(&p, depth + 1, files); }
            } else if p.extension().and_then(|x| x.to_str()) == Some("json") {
                files.push(p);
            }
        }
    }

    /// Migrates every `*.json` under a saves folder (patches, rigs, routes, Studio projects, copies). Runs once per
    /// folder (`.names_v3` is the marker; `.names_v1` and `.names_v2` are the earlier passes'. A folder that has `.names_v2` keeps its older backups and gets `.pre-rename3` ones, one with only `.names_v1` gets `.pre-rename2` ones); a file that is not valid JSON is left alone. Returns the files rewritten.
    pub fn migrate_root(root: &Path) -> usize {
        let (m1, m2, m3) = (root.join(".names_v1"), root.join(".names_v2"), root.join(".names_v3"));
        if m3.exists() || !root.is_dir() { return 0; }
        // A folder already migrated by an earlier pass keeps that pass's backup; this pass saves what it found
        // (the Fount-era file as `.pre-rename2`, the Spring-era file as `.pre-rename3`).
        let suffix = if m2.exists() { ".pre-rename3" } else if m1.exists() { ".pre-rename2" } else { ".pre-rename" };
        let mut files = Vec::new();
        walk(root, 0, &mut files);
        let mut n = 0;
        for f in files {
            let Ok(text) = std::fs::read_to_string(&f) else { continue };
            let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
            if !migrate_json(&mut v) { continue; }
            let mut backup = f.clone().into_os_string();
            backup.push(suffix);
            let backup = PathBuf::from(backup);
            if !backup.exists() { let _ = std::fs::copy(&f, &backup); }
            if let Ok(out) = serde_json::to_string_pretty(&v) {
                let tmp = f.with_extension("json.tmp");
                if std::fs::write(&tmp, out).is_ok() && std::fs::rename(&tmp, &f).is_ok() { n += 1; }
            }
        }
        let _ = std::fs::write(&m1, "1\n");
        let _ = std::fs::write(&m2, "1\n");
        let _ = std::fs::write(&m3, "1\n");
        n
    }

    /// The look-alike rename (docs/NAMING_AND_LICENCES.md), the fourth step of the chain Plaits -> Fount -> Spring -> Oasis -> this: apps that carried a product name, or something close to one.
    /// Longer names first ("Arc Knobs" before "Arc"). The third field is true for a name that is also an ordinary
    /// word in saved text ("Grid", "Arc", "Orca", "Ledger", "Hydra", "SoundFont"): it moves bare only where the file
    /// says "this is an app" (`APP_FIELDS`, or a `mixer_cut` entry); with a port, a copy number or a Level suffix it
    /// always moves. "Black Hole" is the name "Umbra" replaced, so a very old file lands on the new one too.
    pub const LEGACY_V4: &[(&str, &str, bool)] = &[
        ("Pam's Workout", "Rill", false), ("Queen of Pentacles", "Squall", false),
        ("Turing Machine", "Oxbow", false), ("Natural Gate", "Weir", false),
        ("June-60", "Heath", false), ("Rev2", "Butte", false), ("StarLab", "Vale", false),
        ("Starlab", "Vale", false), ("Black Hole", "Sinkhole", false), ("Umbra", "Sinkhole", false),
        ("Tinkertone", "Hearth", false), ("Hydra", "Basin", true), ("Singularity", "Quicksand", false),
        ("Orca", "Lichen", true), ("Ledger", "Furrow", true), ("Teletype", "Rune", false),
        ("Kria", "Sedge", false), ("Rainmaker", "Backwater", false), ("SoundFont", "Quarry", true),
        // Norns, Grid, Arc, Arc Knobs, Dexed and O&C were renamed on the naming-pass branch and then KEPT by the owner
        // (docs/NAMING_AND_LICENCES.md). They are not in this table; a folder a build of that branch already moved to
        // their interim names gets them back:
        ("Tarn Dials", "Arc Knobs", false), ("Tarn", "Arc", true), ("Plot", "Grid", true), ("Outcrop", "O&C", false),
        ("Burrow", "Norns", false), ("Fjord", "Dexed", false),
    ];

    /// Keys whose string value is an app's display name (a box, the ends of a cable, a copy's origin, a rig voice).
    const APP_FIELDS: &[&str] = &["app", "from", "to", "copy_of", "voice", "instrument"];

    /// `rest_ok`, plus the two other shapes a name has in a save: a note route ("Ledger T3", "Ledger T3: Gate") and a
    /// channel ("Natural Gate Ch2", "Mixer: Natural Gate Ch2 Level").
    fn rest_ok_v4(rest: &str) -> bool {
        if rest_ok(rest) {
            return true;
        }
        for tag in [" T", " Ch"] {
            if let Some(r) = rest.strip_prefix(tag) {
                let d = r.chars().take_while(|c| c.is_ascii_digit()).count();
                if d > 0 {
                    let after = &r[d..];
                    return after.is_empty() || after.starts_with(':') || after == " Level";
                }
            }
        }
        false
    }

    /// The new spelling of one saved string under the look-alike rename, or None. `app_field` says the string is the
    /// value of an app field, which is the only place a bare ordinary-word name ("Grid") is read as an app.
    pub fn migrate_str_v4(s: &str, app_field: bool) -> Option<String> {
        for prefix in ["", "Mixer: "] {
            let Some(body) = s.strip_prefix(prefix) else { continue };
            for (old, new, ordinary) in LEGACY_V4 {
                if let Some(rest) = body.strip_prefix(old) {
                    if !rest_ok_v4(rest) || (*ordinary && rest.is_empty() && !(app_field && prefix.is_empty())) {
                        continue;
                    }
                    return Some(format!("{prefix}{new}{rest}"));
                }
            }
        }
        None
    }

    /// `migrate_json` for the look-alike rename. `key` is the object key the value sits under ("mixer_cut" for the entries
    /// of that array), which is what separates the app "Grid" from a setting whose value is the word "Grid".
    pub fn migrate_json_v4(v: &mut serde_json::Value, key: Option<&str>) -> bool {
        match v {
            serde_json::Value::String(s) => {
                let app_field = key.is_some_and(|k| APP_FIELDS.contains(&k) || k == "mixer_cut");
                match migrate_str_v4(s, app_field) { Some(n) => { *s = n; true } None => false }
            }
            serde_json::Value::Array(a) => a.iter_mut().fold(false, |c, x| migrate_json_v4(x, key) | c),
            serde_json::Value::Object(m) => {
                let mut changed = false;
                let old: Vec<String> = m.keys().cloned().collect();
                let mut out = serde_json::Map::new();
                for k in old {
                    let mut val = m.remove(&k).unwrap();
                    changed |= migrate_json_v4(&mut val, Some(&k));
                    let nk = match migrate_str_v4(&k, false) { Some(n) => { changed = true; n } None => k };
                    out.insert(nk, val);
                }
                *m = out;
                changed
            }
            _ => false,
        }
    }

    /// The fourth pass over a saves folder: once (`.names_v4` is the marker), every `*.json` under it, the original of
    /// each file it changes kept as `<file>.pre-rename4` (when `migrate_root` rewrote the file in the same run, that is the Oasis-era text; the true original is its `.pre-rename*` backup). Run it after `migrate_root`, so a folder
    /// from the Plaits era goes all the way (`migrate_default` does). Returns the files rewritten.
    pub fn migrate_root_v4(root: &Path) -> usize {
        let marker = root.join(".names_v4");
        if marker.exists() || !root.is_dir() { return 0; }
        let mut files = Vec::new();
        walk(root, 0, &mut files);
        let mut n = 0;
        for f in files {
            let Ok(text) = std::fs::read_to_string(&f) else { continue };
            let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
            if !migrate_json_v4(&mut v, None) { continue; }
            let mut backup = f.clone().into_os_string();
            backup.push(".pre-rename4");
            let backup = PathBuf::from(backup);
            if !backup.exists() { let _ = std::fs::copy(&f, &backup); }
            if let Ok(out) = serde_json::to_string_pretty(&v) {
                let tmp = f.with_extension("json.tmp");
                if std::fs::write(&tmp, out).is_ok() && std::fs::rename(&tmp, &f).is_ok() { n += 1; }
            }
        }
        let _ = std::fs::write(&marker, "1\n");
        n
    }

    /// Both passes, in order: `migrate_root` (markers v1..v3, Plaits -> Fount -> Spring -> Oasis) then `migrate_root_v4` (marker v4, the look-alike apps).
    pub fn migrate_all(root: &Path) -> usize {
        migrate_root(root) + migrate_root_v4(root)
    }

    /// The player's own saves folder (`PORTAMAX_SAVES_DIR` or the project's `saves/`), migrated once per process.
    pub fn migrate_default() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let root = std::env::var_os("PORTAMAX_SAVES_DIR").map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/saves")));
            let n = migrate_all(&root);
            if n > 0 { eprintln!("saves: {n} file(s) moved to the new app names (originals kept as *.pre-rename)"); }
        });
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn old_names_and_their_ports_map_and_other_text_does_not() {
            for (from, to) in [
                ("Plaits", "Oasis"), ("Plaits: Harmonics", "Oasis: Harmonics"), ("Plaits 2", "Oasis 2"), ("Plaits 2: V/Oct", "Oasis 2: V/Oct"),
                ("Mixer: Plaits Level", "Mixer: Oasis Level"), ("Mixer: Plaits 2 Level", "Mixer: Oasis 2 Level"), ("Plaits (Aux)", "Oasis (Aux)"),
                ("Tides 1", "Eddy"), ("Tides 1: Clock", "Eddy: Clock"), ("Tides", "Spate"), ("Tides: Out 1", "Spate: Out 1"),
                ("Tides 2", "Spate 2"), ("Mixer: Tides 1 Level", "Mixer: Eddy Level"), ("Warps (Aux)", "Shear (Aux)"), ("Ears", "Owl"),
            ] {
                assert_eq!(migrate_str(from).as_deref(), Some(to), "{from}");
                assert_eq!(migrate_str(to), None, "{to}: a second run changes nothing");
            }
            for (from, to) in [("Spring", "Oasis"), ("Spring: Harmonics", "Oasis: Harmonics"), ("Spring 2", "Oasis 2"), ("Spring 2: V/Oct", "Oasis 2: V/Oct"),
                ("Mixer: Spring Level", "Mixer: Oasis Level"), ("Mixer: Spring 2 Level", "Mixer: Oasis 2 Level"), ("Spring (Aux)", "Oasis (Aux)"), ("Spring: Level", "Oasis: Level")] {
                assert_eq!(migrate_str(from).as_deref(), Some(to), "{from}");
            }
            for (from, to) in [("Fount", "Oasis"), ("Fount: Harmonics", "Oasis: Harmonics"), ("Fount 2", "Oasis 2"), ("Fount 2: V/Oct", "Oasis 2: V/Oct"),
                ("Mixer: Fount Level", "Mixer: Oasis Level"), ("Mixer: Fount 2 Level", "Mixer: Oasis 2 Level"), ("Fount (Aux)", "Oasis (Aux)"), ("Fount: Level", "Oasis: Level")] {
                assert_eq!(migrate_str(from).as_deref(), Some(to), "{from}");
            }
            for keep in ["Fountain", "My Fount riff", "Spring reverb", "Springs", "Plaitsy", "My Plaits riff", "Frames per second", "Links and nodes", "Ear", "plaits", "Rings of Saturn", "Peaks and valleys"] {
                assert_eq!(migrate_str(keep), None, "{keep}");
            }
        }

        #[test]
        fn a_patch_file_written_before_the_rename_loads_under_the_new_names() {
            let dir = std::env::temp_dir().join(format!("portamax-legacy-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("patches")).unwrap();
            let old = r#"{"name":"Plaits and Clouds","boxes":[{"app":"Plaits","x":1.0,"y":2.0},{"app":"Clouds","x":3.0,"y":4.0}],
                "links":[{"Audio":{"from":"Plaits","to":"Clouds","out":0}},{"Mod":{"src":"Tides: Out 1","dst":"Plaits: Morph","amount":0.6}}],"pads_cut":false}"#;
            std::fs::write(dir.join("patches/old.json"), old).unwrap();
            std::fs::write(dir.join("patches/notjson.json"), "not json at all").unwrap();
            assert_eq!(migrate_root(&dir), 1);
            let new = std::fs::read_to_string(dir.join("patches/old.json")).unwrap();
            assert!(new.contains("\"app\": \"Oasis\"") && new.contains("\"Oasis: Morph\"") && new.contains("\"Spate: Out 1\"") && new.contains("\"to\": \"Hail\""), "{new}");
            assert!(new.contains("Plaits and Clouds"), "a patch's own name is the player's text and stays");
            assert_eq!(std::fs::read_to_string(dir.join("patches/old.json.pre-rename")).unwrap(), old, "the original is kept");
            assert_eq!(std::fs::read_to_string(dir.join("patches/notjson.json")).unwrap(), "not json at all");
            assert_eq!(migrate_root(&dir), 0, "runs once");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn the_look_alike_rename_moves_product_names_and_leaves_ordinary_words() {
            for (from, to) in [
                ("Pam's Workout", "Rill"), ("Pam's Workout: Ch 3", "Rill: Ch 3"), ("Mixer: Pam's Workout Level", "Mixer: Rill Level"),
                ("Turing Machine: Locks CV", "Oxbow: Locks CV"), ("Natural Gate Ch2", "Weir Ch2"), ("Mixer: Natural Gate Ch1 Level", "Mixer: Weir Ch1 Level"),
                ("Ledger T3", "Furrow T3"), ("Ledger T3: Gate", "Furrow T3: Gate"), ("Rev2: A Cutoff", "Butte: A Cutoff"),
                ("Starlab", "Vale"), ("StarLab", "Vale"), ("Umbra", "Sinkhole"), ("Black Hole", "Sinkhole"),
                ("Hydra: Cutoff", "Basin: Cutoff"), ("Orca 2", "Lichen 2"), ("SoundFont (Aux)", "Quarry (Aux)"),
                ("Singularity: Feedback", "Quicksand: Feedback"), ("Teletype", "Rune"), ("Kria: Gate", "Sedge: Gate"),
            ] {
                assert_eq!(migrate_str_v4(from, true).as_deref(), Some(to), "{from}");
                assert_eq!(migrate_str_v4(to, true), None, "{to}: a second run changes nothing");
            }
            // ordinary words that are not apps stay: as a setting value, in a sentence, as another word
            for keep in ["Grid", "Arc", "Orca", "Ledger", "Hydra", "SoundFont", "Grid view", "Arcade", "Orcas", "Hydrangea", "Ledgers", "Grid Edit", "My Ledger riff", "Plot", "Rill"] {
                assert_eq!(migrate_str_v4(keep, false), None, "{keep}");
            }
            // Norns, Grid, Arc, Arc Knobs, Dexed and O&C keep their names, in an app field too
            for kept in ["Norns", "Norns: Out", "Grid", "Grid: Key", "Arc", "Arc Knobs", "Arc 2", "O&C", "O&C: CV 1", "Mixer: O&C 2 Level", "Dexed", "Dexed: Mod", "Mixer: Dexed Level"] {
                assert_eq!(migrate_str_v4(kept, true), None, "{kept} is kept");
            }
            // a folder a build of the naming-pass branch had already moved to the interim names gets them back
            for (from, to) in [("Plot", "Grid"), ("Plot: Key", "Grid: Key"), ("Tarn", "Arc"), ("Tarn Dials", "Arc Knobs"), ("Outcrop: CV 1", "O&C: CV 1"),
                ("Mixer: Outcrop 2 Level", "Mixer: O&C 2 Level"), ("Burrow", "Norns"), ("Burrow T1", "Norns T1"), ("Fjord: Mod", "Dexed: Mod")] {
                assert_eq!(migrate_str_v4(from, true).as_deref(), Some(to), "{from}");
            }
            // the bare ordinary words are an app only in an app field
            assert_eq!(migrate_str_v4("Plot", false), None);
            assert_eq!(migrate_str_v4("Tarn", false), None);
            assert_eq!(migrate_str_v4("Mixer: Plot", true), None, "a bare mixer entry is not an app field");
        }

        #[test]
        fn a_folder_from_before_the_look_alike_rename_is_migrated_once_with_its_own_backup() {
            let dir = std::env::temp_dir().join(format!("portamax-lookalike-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("rigs")).unwrap();
            let old = r#"{"name":"Norns Grid","voice":"Oasis","view":"Grid","boxes":[{"app":"Norns"},{"app":"Grid"},{"app":"Ledger 2","copy_of":"Ledger"}],
                "links":[{"kind":"notes","from":"Norns","to":"Ledger"},{"kind":"mod","source":"Pam's Workout: Ch 1","target":"Oasis: Morph"}],"mixer_cut":["Hydra","Orca"]}"#;
            std::fs::write(dir.join("rigs/a.json"), old).unwrap();
            std::fs::write(dir.join("rigs/untouched.json"), r#"{"view":"Grid","note":"Arc"}"#).unwrap();
            // a folder the Plaits -> Fount -> Spring -> Oasis passes already handled
            for m in [".names_v1", ".names_v2", ".names_v3"] { std::fs::write(dir.join(m), "1\n").unwrap(); }
            assert_eq!(migrate_all(&dir), 1);
            let new = std::fs::read_to_string(dir.join("rigs/a.json")).unwrap();
            for want in ["\"app\": \"Norns\"", "\"app\": \"Grid\"", "\"app\": \"Furrow 2\"", "\"copy_of\": \"Furrow\"", "\"from\": \"Norns\"", "\"to\": \"Furrow\"",
                "\"Rill: Ch 1\"", "\"Basin\"", "\"Lichen\"", "\"voice\": \"Oasis\"", "\"view\": \"Grid\"", "Norns Grid"] {
                assert!(new.contains(want), "{want} in {new}");
            }
            assert_eq!(std::fs::read_to_string(dir.join("rigs/a.json.pre-rename4")).unwrap(), old, "the original is kept");
            assert!(!dir.join("rigs/untouched.json.pre-rename4").exists(), "a file with nothing to change is not touched");
            assert!(dir.join(".names_v4").exists());
            assert_eq!(migrate_all(&dir), 0, "runs once");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn a_folder_already_moved_to_fount_moves_on_to_oasis_with_its_own_backup() {
            let dir = std::env::temp_dir().join(format!("portamax-legacy2-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("patches")).unwrap();
            // As the first pass left it: Fount names, marker v1, the Plaits-era original beside it.
            let fount = r#"{"name":"Fount pad","boxes":[{"app":"Fount"},{"app":"Fount 2"}],"links":[{"Mod":{"src":"Gust: X1","dst":"Fount: Morph"}},{"Mixer":"Mixer: Fount Level"}]}"#;
            std::fs::write(dir.join("patches/a.json"), fount).unwrap();
            std::fs::write(dir.join("patches/a.json.pre-rename"), "plaits-era original").unwrap();
            std::fs::write(dir.join(".names_v1"), "1\n").unwrap();
            assert_eq!(migrate_root(&dir), 1);
            let new = std::fs::read_to_string(dir.join("patches/a.json")).unwrap();
            assert!(new.contains("\"app\": \"Oasis\"") && new.contains("\"app\": \"Oasis 2\"") && new.contains("\"Oasis: Morph\"") && new.contains("Mixer: Oasis Level"), "{new}");
            assert!(new.contains("Fount pad"), "a patch's own name is the player's text and stays");
            assert_eq!(std::fs::read_to_string(dir.join("patches/a.json.pre-rename")).unwrap(), "plaits-era original", "the first backup is untouched");
            assert_eq!(std::fs::read_to_string(dir.join("patches/a.json.pre-rename2")).unwrap(), fount, "the Fount-era file is kept");
            assert!(dir.join(".names_v2").exists());
            assert_eq!(migrate_root(&dir), 0, "runs once");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn a_plaits_era_folder_goes_straight_to_oasis() {
            let dir = std::env::temp_dir().join(format!("portamax-legacy3-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("x.json"), r#"{"a":"Plaits: Harmonics","b":"Mixer: Plaits Level","c":"Fount (Aux)"}"#).unwrap();
            assert_eq!(migrate_root(&dir), 1);
            let new = std::fs::read_to_string(dir.join("x.json")).unwrap();
            assert!(new.contains("Oasis: Harmonics") && new.contains("Mixer: Oasis Level") && new.contains("Oasis (Aux)") && !new.contains("Plaits") && !new.contains("Fount"), "{new}");
            assert!(dir.join("x.json.pre-rename").exists() && !dir.join("x.json.pre-rename2").exists());
            assert!(dir.join(".names_v1").exists() && dir.join(".names_v2").exists() && dir.join(".names_v3").exists());
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn a_folder_at_the_spring_names_moves_on_to_oasis_with_its_own_backup() {
            let dir = std::env::temp_dir().join(format!("portamax-legacy4-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("patches")).unwrap();
            // As the second pass left it: Spring names, markers v1 and v2, the Fount-era and Plaits-era backups beside it.
            let spring = r#"{"name":"Spring pad","boxes":[{"app":"Spring"},{"app":"Spring 2","copy_of":"Spring"}],"links":[{"Mod":{"src":"Gust: X1","dst":"Spring: Morph"}},{"Mixer":"Mixer: Spring Level"},{"Note":"Spring reverb"}]}"#;
            std::fs::write(dir.join("patches/a.json"), spring).unwrap();
            std::fs::write(dir.join("patches/a.json.pre-rename"), "plaits-era original").unwrap();
            std::fs::write(dir.join("patches/a.json.pre-rename2"), "fount-era original").unwrap();
            std::fs::write(dir.join(".names_v1"), "1\n").unwrap();
            std::fs::write(dir.join(".names_v2"), "1\n").unwrap();
            assert_eq!(migrate_root(&dir), 1);
            let new = std::fs::read_to_string(dir.join("patches/a.json")).unwrap();
            assert!(new.contains("\"app\": \"Oasis\"") && new.contains("\"app\": \"Oasis 2\"") && new.contains("\"copy_of\": \"Oasis\"") && new.contains("\"Oasis: Morph\"") && new.contains("Mixer: Oasis Level"), "{new}");
            assert!(new.contains("Spring pad") && new.contains("Spring reverb"), "a patch's own name and other Spring text stay");
            assert_eq!(std::fs::read_to_string(dir.join("patches/a.json.pre-rename")).unwrap(), "plaits-era original", "older backups are untouched");
            assert_eq!(std::fs::read_to_string(dir.join("patches/a.json.pre-rename2")).unwrap(), "fount-era original");
            assert_eq!(std::fs::read_to_string(dir.join("patches/a.json.pre-rename3")).unwrap(), spring, "the Spring-era file is kept");
            assert!(dir.join(".names_v3").exists());
            assert_eq!(migrate_root(&dir), 0, "runs once");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn a_fount_era_folder_reaches_oasis_in_one_go() {
            let dir = std::env::temp_dir().join(format!("portamax-legacy5-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(".names_v1"), "1\n").unwrap();
            std::fs::write(dir.join("x.json"), r#"{"a":"Fount: Morph","b":"Mixer: Fount Level","c":"Plaits 2","d":"Spring (Aux)"}"#).unwrap();
            assert_eq!(migrate_root(&dir), 1);
            let new = std::fs::read_to_string(dir.join("x.json")).unwrap();
            assert!(new.contains("Oasis: Morph") && new.contains("Mixer: Oasis Level") && new.contains("Oasis 2") && new.contains("Oasis (Aux)") && !new.contains("Fount") && !new.contains("Plaits") && !new.contains("Spring"), "{new}");
            assert!(dir.join("x.json.pre-rename2").exists() && !dir.join("x.json.pre-rename3").exists());
            assert!(dir.join(".names_v2").exists() && dir.join(".names_v3").exists());
            let _ = std::fs::remove_dir_all(&dir);
        }

        /// One saves folder per stage of the chain Plaits -> Fount -> Spring -> Oasis -> look-alikes: every one ends
        /// on the current names in a single `migrate_all`, with all four markers, and a second run changes nothing.
        fn chain_folder(tag: &str, markers: &[&str], file: &str) -> std::path::PathBuf {
            let dir = std::env::temp_dir().join(format!("portamax-chain-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("rigs")).unwrap();
            for m in markers { std::fs::write(dir.join(m), "1\n").unwrap(); }
            std::fs::write(dir.join("rigs/a.json"), file).unwrap();
            dir
        }

        fn assert_chain_end(dir: &std::path::Path) {
            let new = std::fs::read_to_string(dir.join("rigs/a.json")).unwrap();
            for want in ["\"app\": \"Oasis\"", "\"Oasis: Morph\"", "\"app\": \"Norns\"", "\"app\": \"Grid\"", "\"Rill: Ch 1\"", "Mixer: Oasis Level", "Mixer: Furrow Level", "\"view\": \"Grid\""] {
                assert!(new.contains(want), "{want} in {new}");
            }
            for gone in ["Plaits", "Fount", "\"Spring\"", "Spring:", "Burrow", "Plot", "Pam's"] {
                assert!(!new.contains(gone), "{gone} still in {new}");
            }
            for m in [".names_v1", ".names_v2", ".names_v3", ".names_v4"] { assert!(dir.join(m).exists(), "{m}"); }
            assert_eq!(migrate_all(dir), 0, "a second run changes nothing");
            assert_eq!(std::fs::read_to_string(dir.join("rigs/a.json")).unwrap(), new);
            let _ = std::fs::remove_dir_all(dir);
        }

        #[test]
        fn an_unmarked_plaits_era_folder_reaches_the_current_names_in_one_run() {
            let dir = chain_folder("none", &[], r#"{"view":"Grid","boxes":[{"app":"Plaits"},{"app":"Norns"},{"app":"Grid"}],"links":[{"source":"Pam's Workout: Ch 1","target":"Plaits: Morph"},"Mixer: Plaits Level","Mixer: Ledger Level"]}"#);
            assert_eq!(migrate_all(&dir), 2, "both passes rewrite the file");
            assert!(dir.join("rigs/a.json.pre-rename").exists(), "the true original is the first backup");
            assert_chain_end(&dir);
        }

        #[test]
        fn a_fount_era_folder_reaches_the_current_names_in_one_run() {
            let dir = chain_folder("v1", &[".names_v1"], r#"{"view":"Grid","boxes":[{"app":"Fount"},{"app":"Norns"},{"app":"Grid"}],"links":[{"source":"Pam's Workout: Ch 1","target":"Fount: Morph"},"Mixer: Fount Level","Mixer: Ledger Level"]}"#);
            assert_eq!(migrate_all(&dir), 2, "both passes rewrite the file");
            assert!(dir.join("rigs/a.json.pre-rename2").exists() && !dir.join("rigs/a.json.pre-rename3").exists());
            assert_chain_end(&dir);
        }

        #[test]
        fn a_spring_era_folder_reaches_the_current_names_in_one_run() {
            let dir = chain_folder("v2", &[".names_v1", ".names_v2"], r#"{"view":"Grid","boxes":[{"app":"Spring"},{"app":"Norns"},{"app":"Grid"}],"links":[{"source":"Pam's Workout: Ch 1","target":"Spring: Morph"},"Mixer: Spring Level","Mixer: Ledger Level"]}"#);
            assert_eq!(migrate_all(&dir), 2, "both passes rewrite the file");
            assert!(dir.join("rigs/a.json.pre-rename3").exists());
            assert_chain_end(&dir);
        }

        #[test]
        fn a_folder_a_naming_pass_build_already_renamed_gets_the_kept_names_back() {
            let dir = chain_folder("kept", &[".names_v1", ".names_v2", ".names_v3"], r#"{"view":"Grid","note":"Plot","boxes":[{"app":"Oasis"},{"app":"Burrow"},{"app":"Plot"},{"app":"Tarn"},{"app":"Tarn Dials"},{"app":"Outcrop 2"},{"app":"Fjord"},{"app":"Furrow"}],"links":[{"source":"Rill: Ch 1","target":"Oasis: Morph"},"Mixer: Oasis Level","Mixer: Furrow Level","Outcrop 2: CV 1"]}"#);
            assert_eq!(migrate_all(&dir), 1);
            let new = std::fs::read_to_string(dir.join("rigs/a.json")).unwrap();
            for want in ["\"app\": \"Norns\"", "\"app\": \"Grid\"", "\"app\": \"Arc\"", "\"app\": \"Arc Knobs\"", "\"app\": \"O&C 2\"", "\"app\": \"Dexed\"", "\"O&C 2: CV 1\"", "\"note\": \"Plot\"", "\"app\": \"Furrow\"", "\"app\": \"Oasis\""] {
                assert!(new.contains(want), "{want} in {new}");
            }
            assert!(dir.join("rigs/a.json.pre-rename4").exists());
            assert_eq!(migrate_all(&dir), 0);
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn an_oasis_era_folder_gets_only_the_look_alike_names() {
            let dir = chain_folder("v3", &[".names_v1", ".names_v2", ".names_v3"], r#"{"view":"Grid","boxes":[{"app":"Oasis"},{"app":"Norns"},{"app":"Grid"}],"links":[{"source":"Pam's Workout: Ch 1","target":"Oasis: Morph"},"Mixer: Oasis Level","Mixer: Ledger Level"]}"#);
            assert_eq!(migrate_all(&dir), 1);
            assert!(dir.join("rigs/a.json.pre-rename4").exists() && !dir.join("rigs/a.json.pre-rename3").exists());
            assert_chain_end(&dir);
        }

        #[test]
        fn object_keys_are_migrated_too() {
            let mut v: serde_json::Value = serde_json::from_str(r#"{"Plaits: Harmonics":{"target":"Marbles"}}"#).unwrap();
            assert!(migrate_json(&mut v));
            assert_eq!(v["Oasis: Harmonics"]["target"], "Gust");
            let mut w: serde_json::Value = serde_json::from_str(r#"{"Fount: Harmonics":{"target":"Marbles"}}"#).unwrap();
            assert!(migrate_json(&mut w));
            assert_eq!(w["Oasis: Harmonics"]["target"], "Gust");
        }
    }
}

pub fn saves_dir() -> PathBuf {
    legacy_names::migrate_default();
    std::env::var_os("PORTAMAX_SAVES_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/saves")))
        .join("patches")
}

/// The patches that ship with the device (the Rove patch book, `docs/PATCH_BOOK.md`): id and file text.
/// They are built by `factory_patches::regenerate` with the real Patch model and checked by its tests.
pub const FACTORY: [(&str, &str); 5] = [
    ("garden", include_str!("../assets/factory_patches/garden.json")),
    ("acid-line", include_str!("../assets/factory_patches/acid-line.json")),
    ("beat-factory", include_str!("../assets/factory_patches/beat-factory.json")),
    ("drift-cathedral", include_str!("../assets/factory_patches/drift-cathedral.json")),
    ("orchestra-shredder", include_str!("../assets/factory_patches/orchestra-shredder.json")),
];

/// Remembers which bundled patches were already put in this folder (one id per line). It is what keeps a
/// patch you deleted deleted: a bundled patch is written once, never again.
pub const FACTORY_MARK: &str = ".factory-seeded";

/// Writes each bundled patch into `dir` as an ordinary patch file (yours to rename, edit or delete) the
/// first time this folder sees it, and records that in `FACTORY_MARK`. Returns how many were written.
/// A name or file that exists is never overwritten (`save_in` picks a free file name).
pub fn seed_factory(dir: &std::path::Path) -> usize {
    let mark = dir.join(FACTORY_MARK);
    let seen: std::collections::HashSet<String> = std::fs::read_to_string(&mark).map(|t| t.lines().map(|l| l.trim().to_string()).collect()).unwrap_or_default();
    let mut book = PatchBook { patches: Vec::new() };
    let mut ids = Vec::new();
    for (id, text) in FACTORY {
        if seen.contains(id) {
            continue;
        }
        if let Ok(mut p) = serde_json::from_str::<Patch>(text) {
            p.sanitize();
            book.patches.push(p);
            ids.push(id);
        }
    }
    let mut written = Vec::new();
    for i in 0..book.patches.len() {
        if book.save_in(i, dir).is_ok() {
            written.push(i);
        }
    }
    if written.is_empty() {
        return 0;
    }
    let mut text: String = seen.iter().map(|s| format!("{s}\n")).collect();
    for &i in &written {
        text.push_str(ids[i]);
        text.push('\n');
    }
    if std::fs::write(&mark, text).is_err() {
        // Without the record the next start would write them again: take these back.
        for &i in &written {
            if let Some(path) = &book.patches[i].path {
                let _ = std::fs::remove_file(path);
            }
        }
        return 0;
    }
    written.len()
}

/// Largest patch file that is read (bytes).
pub const MAX_FILE: u64 = 4 * 1024 * 1024;

/// Every patch the device has, in file order.
pub struct PatchBook {
    pub patches: Vec<Patch>,
}

impl PatchBook {
    pub fn load() -> Self {
        let dir = saves_dir();
        // The bundled patches are put in the device's own saves folder (not in a scratch folder a
        // test or the audit points `PORTAMAX_SAVES_DIR` at, which stays as the test made it).
        if std::env::var_os("PORTAMAX_SAVES_DIR").is_none() {
            seed_factory(&dir);
        }
        Self::load_from(&dir)
    }

    pub fn load_from(dir: &std::path::Path) -> Self {
        let mut patches = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
            paths.sort();
            for path in paths {
                // A patch file is a few KB; anything huge is not one.
                if std::fs::metadata(&path).map_or(true, |m| m.len() > MAX_FILE) {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else { continue };
                if let Ok(mut p) = serde_json::from_str::<Patch>(&text) {
                    if p.is_old_sample() {
                        continue;
                    }
                    p.sanitize();
                    p.path = Some(path);
                    patches.push(p);
                }
            }
        }
        Self { patches }
    }

    pub fn save(&mut self, i: usize) -> std::io::Result<()> {
        self.save_in(i, &saves_dir())
    }

    /// Writes patch `i` to disk (a new one gets a file named for it).
    pub fn save_in(&mut self, i: usize, dir: &std::path::Path) -> std::io::Result<()> {
        let Some(p) = self.patches.get_mut(i) else { return Ok(()) };
        std::fs::create_dir_all(dir)?;
        let path = match p.path.clone() {
            Some(path) => path,
            None => {
                // A new patch never takes over a file another patch owns ("Drift!" and "Drift?" share a slug).
                let slug = p.slug();
                let mut path = dir.join(format!("{slug}.json"));
                let mut n = 2;
                while path.exists() {
                    path = dir.join(format!("{slug}-{n}.json"));
                    n += 1;
                }
                path
            }
        };
        // Written aside and renamed in, so a full disk or a crash leaves the old file whole.
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(&*p)?;
        if let Err(e) = std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &path)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        p.path = Some(path);
        Ok(())
    }

    pub fn delete(&mut self, i: usize) {
        if i < self.patches.len() {
            let p = self.patches.remove(i);
            if let Some(path) = p.path {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_twice_keeps_one_box_and_removing_takes_its_cables() {
        let mut p = Patch::new("Drift");
        p.add("Oasis");
        p.add("Oasis");
        p.add("Gust");
        assert_eq!(p.boxes.len(), 2);
        p.links.push(Link::Mod { source: "Gust: X1".into(), target: "Oasis: Pulse W".into(), depth: 0.5, lane: 0, invert: false });
        p.links.push(Link::Audio { from: "Oasis".into(), to: "Hail".into(), port: 0, out: 0 });
        let gone = p.remove("Gust");
        assert_eq!(gone.len(), 1);
        assert_eq!(p.links.len(), 1);
        assert_eq!(p.boxes.len(), 1);
    }

    #[test]
    fn a_patch_survives_a_trip_through_disk_and_boxes_keep_their_places() {
        let dir = std::env::temp_dir().join(format!("portamax-patch-test-{}", std::process::id()));
        let mut book = PatchBook { patches: vec![Patch::new("Bass Machine")] };
        book.patches[0].add("Ridge");
        book.patches[0].add("Gust");
        book.patches[0].add("Oasis");
        book.patches[0].move_box("Ridge", 321.0, 77.0);
        book.patches[0].links.push(Link::Notes { from: "Gust".into(), to: "Oasis".into() });
        book.save_in(0, &dir).unwrap();
        let loaded = PatchBook::load_from(&dir);
        assert_eq!(loaded.patches.len(), 1);
        assert_eq!(loaded.patches[0].boxes[0].x, 321.0);
        assert_eq!(loaded.patches[0].links[0].kind_name(), "NOTES");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn old_auto_made_patches_are_ignored_but_yours_are_not() {
        let mut empty = Patch::new("Echo");
        assert!(empty.is_old_sample(), "an untouched auto-named tab is a sample");
        empty.add(crate::apps::pads::NAME);
        assert!(empty.is_old_sample(), "just the Pads node is still untouched");
        empty.add("Oasis");
        assert!(!empty.is_old_sample(), "anything else on it makes it yours");
        assert!(!Patch::new("My bass").is_old_sample(), "a name you chose is yours");
        let mut cabled = Patch::new("Haze");
        cabled.links.push(Link::Notes { from: "Gust".into(), to: "Oasis".into() });
        assert!(!cabled.is_old_sample());
        let dir = std::env::temp_dir().join(format!("portamax-sample-test-{}", std::process::id()));
        let mut book = PatchBook { patches: vec![Patch::new("Pulse"), Patch::new("Mine")] };
        book.save_in(0, &dir).unwrap();
        book.save_in(1, &dir).unwrap();
        let loaded = PatchBook::load_from(&dir);
        assert_eq!(loaded.patches.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), vec!["Mine"]);
        assert!(dir.join("pulse.json").exists(), "the old file is not deleted");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn mod_links_stack_and_old_files_without_invert_still_load() {
        let old = r#"{"name":"Old","boxes":[],"links":[{"kind":"mod","source":"Gust: X1","target":"Oasis: Pulse W","depth":0.5,"lane":2}]}"#;
        let p: Patch = serde_json::from_str(old).unwrap();
        assert!(matches!(&p.links[0], Link::Mod { invert: false, lane: 2, .. }));
        let mut q = p.clone();
        q.links.push(Link::Mod { source: "Gust: Y".into(), target: "Oasis: Pulse W".into(), depth: 0.2, lane: 3, invert: true });
        q.links.push(Link::Mod { source: "Gust: Y".into(), target: "Oasis: Timbre".into(), depth: 0.2, lane: 4, invert: false });
        assert_eq!(q.mods_into("Oasis: Pulse W"), vec![0, 1]);
        let again: Patch = serde_json::from_str(&serde_json::to_string(&q).unwrap()).unwrap();
        assert_eq!(again.links, q.links);
    }

    #[test]
    fn links_name_the_apps_they_join() {
        let l = Link::Mod { source: "Gust: X1".into(), target: "Oasis: Pulse W".into(), depth: 0.3, lane: 0, invert: false };
        assert_eq!((l.from_app().as_str(), l.to_app().as_str()), ("Gust", "Oasis"));
    }

    #[test]
    fn a_cut_pads_cable_is_remembered_by_the_patch_and_old_files_still_load() {
        let mut p = Patch::new("t");
        assert!(!p.pads_cut);
        p.pads_cut = true;
        let text = serde_json::to_string(&p).unwrap();
        assert!(serde_json::from_str::<Patch>(&text).unwrap().pads_cut);
        let old = r#"{"name":"Old","boxes":[],"links":[]}"#;
        assert!(!serde_json::from_str::<Patch>(old).unwrap().pads_cut, "files from before the Pads node load as not cut");
    }
}
