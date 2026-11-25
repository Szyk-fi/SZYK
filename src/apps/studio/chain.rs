//! The UI-thread side of the insert chains, the note tracks' taps and the modulators: edits to the project,
//! the commands that carry them to the engine, and the ModBus end of every route.
//!
//! Nothing here touches audio. The audio thread has `Engine` (inserts, modulators, route offsets); this is the
//! half that owns the project, so every edit is undoable and every load, undo or new project sends the whole state
//! again (`sync_all` -> `sync_inputs` / `sync_mods`).

use super::ctl::Studio;
use super::engine::*;
use super::insert::*;
use super::model::*;
use super::modsrc::*;
use crate::modbus::ModCable;
use std::sync::Arc;

/// The ModBus name of built-in modulator `i`: "Studio: LFO 1".
pub fn builtin_source(i: usize) -> String {
    format!("Studio: {}", NAMES[i])
}

/// A LEARN in progress: the next control that moves becomes a route's target.
pub struct Learn {
    /// The route to retarget, or None to add one from `src`.
    pub route: Option<usize>,
    pub src: ModSrc,
    base: Vec<f32>,
    own: [(f32, f32, f32, f32); TRACKS],
}

#[derive(Default)]
pub struct ModUi {
    /// ModBus indices of the five built-in sources.
    pub src_idx: [Option<usize>; N_BUILTIN],
    /// Outside sources in use, by engine slot.
    ext: Vec<(String, Option<usize>)>,
    /// One per route (None unless the route ends on an app input).
    cables: Vec<Option<ModCable>>,
    bound: Vec<(usize, usize)>,
    pub learn: Option<Learn>,
}

impl Studio {
    /// Declares the five modulators as ModBus sources. Called once by `new`.
    pub(super) fn mod_declare(&mut self) {
        if let Some((m, _)) = &self.modbus {
            for i in 0..N_BUILTIN {
                self.mu.src_idx[i] = m.declare_source("studio", &builtin_source(i));
            }
        }
    }

    fn chain_changed(&mut self, t: usize) {
        self.dirty = true;
        self.push(Cmd::Track(t as u8, self.track_rt(t)));
        self.sync_keys(t);
    }

    /// Adds an insert to the end of track `t`'s chain. None when the chain is full.
    pub fn add_insert(&mut self, t: usize, kind: Kind) -> Option<usize> {
        if t >= TRACKS || kind == Kind::Off {
            return None;
        }
        let mut at = None;
        let ok = self.commit_if(|p| {
            let fx = &mut p.tracks[t].fx;
            if fx.len() >= SLOTS {
                return false;
            }
            fx.push(Insert::new(kind));
            at = Some(fx.len() - 1);
            true
        });
        if ok {
            self.chain_changed(t);
            self.status = format!("{} added to T{}", kind.label(), t + 1);
        } else {
            self.status = format!("T{} already has {SLOTS} effects", t + 1);
        }
        at
    }

    pub fn remove_insert(&mut self, t: usize, i: usize) -> bool {
        if t >= TRACKS || i >= self.p.tracks[t].fx.len() {
            return false;
        }
        self.commit_if(|p| {
            p.tracks[t].fx.remove(i);
            // Routes that pointed at the removed insert go with it; the later ones shift down.
            p.modm.routes.retain(|r| !matches!(&r.dst, ModDst::Fx { t: rt, slot, .. } if *rt as usize == t && *slot as usize == i));
            for r in &mut p.modm.routes {
                if let ModDst::Fx { t: rt, slot, .. } = &mut r.dst {
                    if *rt as usize == t && *slot as usize > i {
                        *slot -= 1;
                    }
                }
            }
            true
        });
        self.chain_changed(t);
        self.sync_mods();
        true
    }

    /// Moves an insert one place up (`dir` < 0) or down the chain.
    pub fn move_insert(&mut self, t: usize, i: usize, dir: i32) -> bool {
        let n = self.p.tracks.get(t).map_or(0, |tr| tr.fx.len());
        let j = i as i32 + dir.signum();
        if i >= n || j < 0 || j as usize >= n {
            return false;
        }
        let j = j as usize;
        self.commit_if(|p| {
            p.tracks[t].fx.swap(i, j);
            for r in &mut p.modm.routes {
                if let ModDst::Fx { t: rt, slot, .. } = &mut r.dst {
                    if *rt as usize == t {
                        if *slot as usize == i {
                            *slot = j as u8;
                        } else if *slot as usize == j {
                            *slot = i as u8;
                        }
                    }
                }
            }
            true
        });
        self.chain_changed(t);
        self.sync_mods();
        true
    }

    pub fn toggle_insert(&mut self, t: usize, i: usize) -> bool {
        if t >= TRACKS || i >= self.p.tracks[t].fx.len() {
            return false;
        }
        self.commit_if(|p| {
            let f = &mut p.tracks[t].fx[i];
            f.on = !f.on;
            true
        });
        self.chain_changed(t);
        true
    }

    /// Sets parameter `k` of insert `i` (0..1). Not an undo step per call: a drag would fill the history.
    pub fn set_insert_param(&mut self, t: usize, i: usize, k: usize, v: f32) {
        let Some(f) = self.p.tracks.get_mut(t).and_then(|tr| tr.fx.get_mut(i)) else { return };
        if k >= NPAR {
            return;
        }
        f.p[k] = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 };
        self.chain_changed(t);
        self.learned(ModDst::Fx { t: t as u8, slot: i as u8, param: k as u8 });
    }

    /// Chooses what a SQUEEZE or GATE listens to.
    pub fn set_insert_key(&mut self, t: usize, i: usize, key: Key) -> bool {
        let Some(f) = self.p.tracks.get(t).and_then(|tr| tr.fx.get(i)) else { return false };
        if !f.kind.takes_key() {
            return false;
        }
        if let Key::Track(k) = key {
            if k as usize >= TRACKS {
                return false;
            }
        }
        self.commit_if(|p| {
            p.tracks[t].fx[i].key = key;
            true
        });
        self.chain_changed(t);
        true
    }

    /// Every app a key can listen to (what is on the AudioBus, the Studio's own output left out).
    pub fn key_sources(&self) -> Vec<String> {
        self.audio_sources()
    }

    /// Sets the app a note track is heard through, for FOLLOW, ENV and keys read from this track.
    pub fn set_track_tap(&mut self, t: usize, app: Option<String>) {
        if t >= TRACKS {
            return;
        }
        self.commit_if(|p| {
            p.tracks[t].tap = app;
            true
        });
        self.sync_inputs(t);
        self.dirty = true;
    }

    /// The audio buffers a track's tap and its inserts' app keys read, sent to the engine.
    pub(super) fn sync_keys(&self, t: usize) {
        let tr = &self.p.tracks[t];
        let tap = tr.tap.as_ref().and_then(|n| self.bus.index_of(n)).and_then(|i| self.bus.peek(i));
        self.push(Cmd::TapIn(t as u8, tap));
        for k in 0..SLOTS {
            let buf = match tr.fx.get(k).map(|f| &f.key) {
                Some(Key::App(name)) => self.bus.index_of(name).and_then(|i| self.bus.peek(i)),
                _ => None,
            };
            self.push(Cmd::FxKey(t as u8, k as u8, buf));
        }
    }

    /// Reading a source is what keeps its app awake: tap and key sources are read on the pump.
    pub(super) fn wake_taps(&self) {
        for tr in &self.p.tracks {
            let names = tr.tap.iter().chain(tr.fx.iter().filter(|f| f.on).filter_map(|f| if let Key::App(n) = &f.key { Some(n) } else { None }));
            for n in names {
                if let Some(i) = self.bus.index_of(n) {
                    let _ = self.bus.get(i);
                }
            }
        }
    }

    // ------------------------------------------------------------ modulators

    pub fn set_mod_cfg(&mut self, f: impl FnOnce(&mut ModCfg)) {
        self.commit_if(|p| {
            f(&mut p.modm.cfg);
            p.modm.cfg.sanitize();
            true
        });
        self.push(Cmd::Mods(self.p.modm.cfg));
    }

    /// Adds a route (None when the table is full or the target does not exist).
    pub fn add_route(&mut self, src: ModSrc, dst: ModDst, depth: f32) -> Option<usize> {
        if !dst.in_range() || self.p.modm.routes.len() >= MAX_ROUTES {
            self.status = "No room for another route".into();
            return None;
        }
        if let ModDst::Fx { t, slot, .. } = &dst {
            if *slot as usize >= self.p.tracks[*t as usize].fx.len() {
                self.status = "That track has no effect there".into();
                return None;
            }
        }
        if let ModSrc::App(_) = &src {
            let n = self.p.modm.routes.iter().filter_map(|r| if let ModSrc::App(n) = &r.src { Some(n.clone()) } else { None }).collect::<std::collections::BTreeSet<_>>();
            if let ModSrc::App(me) = &src {
                if !n.contains(me) && n.len() >= N_EXT {
                    self.status = format!("At most {N_EXT} outside sources");
                    return None;
                }
            }
        }
        let mut at = 0;
        self.commit_if(|p| {
            p.modm.routes.push(Route { src, dst, depth: depth.clamp(-1.0, 1.0) });
            at = p.modm.routes.len() - 1;
            true
        });
        self.sync_mods();
        Some(at)
    }

    pub fn remove_route(&mut self, i: usize) -> bool {
        if i >= self.p.modm.routes.len() {
            return false;
        }
        self.commit_if(|p| {
            p.modm.routes.remove(i);
            true
        });
        self.sync_mods();
        true
    }

    pub fn set_route_depth(&mut self, i: usize, depth: f32) {
        if let Some(r) = self.p.modm.routes.get_mut(i) {
            r.depth = if depth.is_finite() { depth.clamp(-1.0, 1.0) } else { 0.0 };
            self.dirty = true;
            self.sync_mods();
        }
    }

    pub fn set_route_dst(&mut self, i: usize, dst: ModDst) -> bool {
        if i >= self.p.modm.routes.len() || !dst.in_range() {
            return false;
        }
        self.commit_if(|p| {
            p.modm.routes[i].dst = dst;
            true
        });
        self.sync_mods();
        true
    }

    pub fn set_route_src(&mut self, i: usize, src: ModSrc) -> bool {
        if i >= self.p.modm.routes.len() {
            return false;
        }
        self.commit_if(|p| {
            p.modm.routes[i].src = src;
            true
        });
        self.sync_mods();
        true
    }

    /// Every modulation input an app has declared (what a route can end on).
    pub fn mod_inputs(&self) -> Vec<String> {
        self.modbus.as_ref().map(|(m, _)| m.names()).unwrap_or_default()
    }

    /// Outside modulation sources (an app's outputs, the Studio's own left out).
    pub fn mod_outside_sources(&self) -> Vec<String> {
        self.modbus.as_ref().map(|(m, _)| m.source_names().into_iter().filter(|n| !n.starts_with("Studio")).collect()).unwrap_or_default()
    }

    /// Sends the whole modulation setup to the engine and rebuilds the ModBus end of every route.
    pub fn sync_mods(&mut self) {
        self.push(Cmd::Mods(self.p.modm.cfg));
        // Outside sources, by slot.
        let mut ext: Vec<(String, Option<usize>)> = Vec::new();
        for r in &self.p.modm.routes {
            if let ModSrc::App(n) = &r.src {
                if !ext.iter().any(|(e, _)| e == n) && ext.len() < N_EXT {
                    let idx = self.modbus.as_ref().and_then(|(m, _)| m.source_index(n));
                    ext.push((n.clone(), idx));
                }
            }
        }
        let names: Vec<String> = ext.iter().map(|e| e.0.clone()).collect();
        let rts = self.p.modm.runtime_routes(&names);
        self.push(Cmd::Routes(Arc::from(rts)));
        // The ModBus end: a cable per route that ends on an app's input.
        let mut cables = Vec::new();
        let mut bound = Vec::new();
        if let Some((m, _)) = &self.modbus {
            for (s, t) in self.mu.bound.drain(..) {
                m.unbind(s, t);
            }
            for r in &self.p.modm.routes {
                let mut cable = None;
                if let ModDst::Input(name) = &r.dst {
                    if let Some(ti) = m.index_of(name) {
                        cable = m.cable(ti);
                        let si = match &r.src {
                            ModSrc::App(n) => m.source_index(n),
                            s => s.builtin().and_then(|b| self.mu.src_idx[b as usize]),
                        };
                        if let Some(si) = si {
                            m.bind(si, ti);
                            bound.push((si, ti));
                        }
                    }
                }
                cables.push(cable);
            }
        }
        // Dropping the old cables lets go of their inputs.
        self.mu.cables = cables;
        self.mu.bound = bound;
        self.mu.ext = ext;
    }

    fn route_value(&self, src: &ModSrc) -> f32 {
        match src.builtin() {
            Some(b) => self.link.mod_out[b as usize].get(),
            None => match src {
                ModSrc::App(n) => self.mu.ext.iter().position(|(e, _)| e == n).map_or(0.0, |k| self.link.ext[k].get()),
                _ => 0.0,
            },
        }
    }

    /// Each UI tick: the modulators' values onto the ModBus, outside sources into the engine, the routes that end
    /// on apps written to their inputs, and the LEARN watcher.
    pub(super) fn mod_pump(&mut self) {
        let Some((m, _)) = &self.modbus else { return };
        for i in 0..N_BUILTIN {
            if let Some(ix) = self.mu.src_idx[i] {
                m.set_source(ix, self.link.mod_out[i].get());
            }
        }
        for (k, (_, idx)) in self.mu.ext.iter().enumerate() {
            self.link.ext[k].set(idx.map_or(0.0, |i| m.read_source(i)));
        }
        for (i, r) in self.p.modm.routes.iter().enumerate() {
            if let Some(Some(c)) = self.mu.cables.get(i) {
                let src = match &r.src {
                    ModSrc::App(n) => (N_BUILTIN + self.mu.ext.iter().position(|(e, _)| e == n).unwrap_or(0)) as u8,
                    s => s.builtin().unwrap_or(0),
                };
                c.set(amount(src, self.route_value(&r.src), r.depth));
            }
        }
        // LEARN on an app's input: something moved it.
        let mut hit = None;
        if let Some(l) = &self.mu.learn {
            let n = m.len();
            if l.base.len() == n {
                let mine: Vec<&str> = self.p.modm.routes.iter().filter_map(|r| if let ModDst::Input(n) = &r.dst { Some(n.as_str()) } else { None }).collect();
                let names = m.names();
                for (i, name) in names.iter().enumerate() {
                    if name.is_empty() || mine.contains(&name.as_str()) {
                        continue;
                    }
                    if m.peek(i).is_some_and(|v| (v - l.base[i]).abs() > 0.02) {
                        hit = Some(name.clone());
                        break;
                    }
                }
            }
        }
        if let Some(name) = hit {
            self.learned(ModDst::Input(name));
        } else if let (Some(l), Some((m, _))) = (self.mu.learn.as_mut(), &self.modbus) {
            if l.base.len() != m.len() {
                l.base = (0..m.len()).map(|i| m.peek(i).unwrap_or(0.0)).collect();
            }
        }
    }

    /// Starts LEARN: the next control that moves (any Studio fader, pan, send or insert knob, or an app's input
    /// that something moves on the ModBus) becomes the target of a new route from `src`, or of route `route`.
    pub fn learn_start(&mut self, src: ModSrc, route: Option<usize>) {
        let base = self.modbus.as_ref().map(|(m, _)| (0..m.len()).map(|i| m.peek(i).unwrap_or(0.0)).collect()).unwrap_or_default();
        let own = std::array::from_fn(|t| {
            let tr = &self.p.tracks[t];
            (tr.vol, tr.pan, tr.send_a, tr.send_b)
        });
        self.mu.learn = Some(Learn { route, src, base, own });
        self.status = "LEARN: move a control".into();
    }

    pub fn learn_cancel(&mut self) {
        if self.mu.learn.take().is_some() {
            self.status = "LEARN cancelled".into();
        }
    }

    pub fn learning(&self) -> bool {
        self.mu.learn.is_some()
    }

    /// A control moved: if LEARN is waiting, it takes this one.
    pub(super) fn learned(&mut self, dst: ModDst) {
        let Some(l) = self.mu.learn.take() else { return };
        let label = dst.label();
        match l.route {
            Some(i) => {
                self.set_route_dst(i, dst);
            }
            None => {
                self.add_route(l.src, dst, 0.5);
            }
        }
        let _ = l.own;
        self.status = format!("Routed to {label}");
    }
}

#[cfg(test)]
#[path = "chain_tests.rs"]
mod tests;
