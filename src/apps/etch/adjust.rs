//! The numbers of Etch: the ADJUST screen. Everything a finger can drag on the graph or a dial can set is also a
//! number here, with a minus and a plus 48 px high (hold for it to repeat and speed up, drag along it to run it, the
//! dials step it), a RESET, and the technique's own parameters.
//!
//! Eight pages along the tool row: TECH (the technique's numbers), NODE (the chosen node), GATE (the chosen gate),
//! TEMPO (tempo, swing, bars, the snap grid), SOUND (the sound, where it starts, its pitch, the level and the fader),
//! REC (count-in, click, takes, the reduction), EDIT (quantise strength, stretch factor, shift step) and HUMAN (the six
//! humanise amounts, the seed, REPEAT). Six slots show a page's fields, three to a column; a page with more fields
//! shows five and a MORE tile.
//!
//! A change from here is a hand edit like any other, except that a technique's number regenerates the pattern (and
//! while a pattern is playing a change from here waits for the start of the next loop, so the motor never jumps).

use super::techniques as tq;
use super::*;

/// One field of a page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fld {
    /// Number `i` of the technique attached to the pattern.
    Tech(usize),
    TechReset,
    TechKeep,
    /// With new numbers waiting on an EDITED pattern: replace the edits with the new curve.
    TechRegen,
    /// With new numbers waiting on an EDITED pattern: make the new curve and replay the hand edits on it.
    TechMerge,
    NodeT,
    NodeP,
    NodeShape,
    NodePrev,
    NodeNext,
    NodeDelete,
    GateT0,
    GateT1,
    GateLevel,
    GateAttack,
    GateRelease,
    GateNext,
    PatSwing,
    PatBars,
    PatSound,
    /// A setting of the table.
    Set(usize),
    QuantNow,
    StretchNow,
    SquashNow,
    ReRoll,
    /// A line of words, no control.
    Note(u8),
}

pub const PAGE_NAMES: [&str; 8] = ["TECH", "NODE", "GATE", "TEMPO", "SOUND", "REC", "EDIT", "HUMAN"];
/// A held button repeats after this many frames, then every `HOLD_EVERY`; after 45 frames four steps at a time, after
/// 90 sixteen.
pub const HOLD_FIRST: u32 = 14;
pub const HOLD_EVERY: u32 = 3;
/// A drag along a number moves it one step for this many pixels.
pub const DRAG_PX: f32 = 10.0;
/// The finest step of a time or a position, a 64th.
pub const FINE: f32 = 1.0 / 64.0;

/// A button held down on a slot.
#[derive(Clone, Copy, Debug)]
pub struct AdjHold {
    pub slot: usize,
    pub dir: i32,
    pub frames: u32,
}

/// What a slot stands for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SlotFld {
    Fld(Fld),
    More,
}

fn note_text(n: u8) -> &'static str {
    match n {
        0 => "NO TECHNIQUE ON THIS PATTERN",
        10 => "LOAD ONE FROM THE LIBRARY",
        1 => "NO NODE IS CHOSEN",
        11 => "TOUCH ONE ON THE GRAPH IN DRAW",
        2 => "NO GATE IS CHOSEN",
        12 => "TOUCH ONE ON THE FADER LANE",
        _ => "",
    }
}

fn set_label(i: usize) -> String {
    match i {
        P_TEMPO => "BPM",
        P_TEMPO_FINE => "BPM FINE",
        P_LENGTH => "SCRATCH LENGTH",
        P_SNAP => "SNAP GRID",
        P_GRID => "CUSTOM GRID",
        P_CUE => "SOUND START",
        P_PITCH => "SOUND PITCH",
        P_LEVEL => "LEVEL",
        P_CURVE => "FADER CURVE",
        P_FHOLD => "FADER MODE",
        P_COUNTIN => "COUNT-IN",
        P_CLICK => "CLICK",
        P_CLICKLVL => "CLICK LEVEL",
        P_TAKES => "TAKES",
        P_OVERDUB => "OVERDUB",
        P_SIMPLIFY => "REDUCE LEVEL",
        P_REDUCE => "REDUCE CUSTOM",
        P_QSTR => "QUANTISE STRENGTH",
        P_STRETCH => "STRETCH FACTOR",
        P_SHIFT => "SHIFT STEP",
        H_ON => "HUMANISE",
        H_TIMING => "TIMING",
        H_DRIFT => "DRIFT",
        H_PUSH => "PUSH",
        H_LAG => "FADER LAG",
        H_GHOST => "GHOSTS",
        H_TIRED => "TIRED HAND",
        H_EACH => "REPEAT",
        H_SEED => "SEED",
        _ => return DEFS[i].label.to_uppercase(),
    }
    .to_string()
}

fn snap64(v: f32) -> f32 {
    (v / FINE).round() * FINE
}

impl EtchApp {
    // ------------------------------------------------------------------ what a page holds

    /// The fields of page `page`.
    pub fn adj_fields(&self, page: usize) -> Vec<Fld> {
        use Fld::*;
        match page {
            0 => match &self.tech {
                None => vec![Note(0), Note(10)],
                Some(t) => {
                    if let Some(p) = self.pending() {
                        // new numbers wait on an edited pattern: the numbers that moved, and the three choices
                        let mut v: Vec<Fld> = (0..library::all()[t.entry].tech.count()).filter(|i| p.vals.get(*i) != t.vals.get(*i)).map(Tech).collect();
                        v.extend([TechKeep, TechRegen, TechMerge]);
                        return v;
                    }
                    let mut v: Vec<Fld> = (0..library::all()[t.entry].tech.count()).map(Tech).collect();
                    v.push(TechReset);
                    v.push(TechKeep);
                    v
                }
            },
            1 => {
                if self.sel_node.is_some() {
                    vec![NodeT, NodeP, NodeShape, NodePrev, NodeNext, NodeDelete]
                } else {
                    vec![Note(1), Note(11)]
                }
            }
            2 => {
                if self.sel_gate.is_some() {
                    vec![GateT0, GateT1, GateLevel, GateAttack, GateRelease, GateNext]
                } else {
                    vec![Note(2), Note(12)]
                }
            }
            3 => vec![Set(P_TEMPO), Set(P_TEMPO_FINE), PatSwing, PatBars, Set(P_SNAP), Set(P_GRID), Set(P_LENGTH)],
            4 => vec![PatSound, Set(P_CUE), Set(P_PITCH), Set(P_LEVEL), Set(P_CURVE), Set(P_FHOLD)],
            5 => vec![Set(P_COUNTIN), Set(P_CLICK), Set(P_CLICKLVL), Set(P_TAKES), Set(P_OVERDUB), Set(P_SIMPLIFY), Set(P_REDUCE)],
            6 => vec![Set(P_QSTR), Set(P_STRETCH), Set(P_SHIFT), QuantNow, StretchNow, SquashNow],
            _ => vec![Set(H_ON), Set(H_TIMING), Set(H_DRIFT), Set(H_PUSH), Set(H_LAG), Set(H_GHOST), Set(H_TIRED), Set(H_EACH), Set(H_SEED), ReRoll],
        }
    }

    pub fn adj_subs(&self) -> usize {
        let n = self.adj_fields(self.adj_page).len();
        if n <= 6 {
            1
        } else {
            n.div_ceil(5)
        }
    }

    /// What each of the six slots stands for now.
    pub fn adj_slot_flds(&self) -> [Option<SlotFld>; 6] {
        let f = self.adj_fields(self.adj_page);
        let mut out = [None; 6];
        if f.len() <= 6 {
            for (i, x) in f.iter().enumerate() {
                out[i] = Some(SlotFld::Fld(*x));
            }
        } else {
            let sub = self.adj_sub % self.adj_subs();
            for i in 0..5 {
                out[i] = f.get(sub * 5 + i).map(|x| SlotFld::Fld(*x));
            }
            out[5] = Some(SlotFld::More);
        }
        out
    }

    fn fld_kind(&self, f: Fld) -> SlotKind {
        use Fld::*;
        match f {
            Tech(_) | NodeT | NodeP | NodeShape | GateT0 | GateT1 | GateLevel | GateAttack | GateRelease | PatSwing | PatBars | PatSound | Set(_) => SlotKind::Num,
            Note(_) => SlotKind::None,
            _ => SlotKind::Tile,
        }
    }

    pub fn adj_kinds(&self) -> [SlotKind; 6] {
        let mut k = [SlotKind::None; 6];
        for (i, s) in self.adj_slot_flds().iter().enumerate() {
            k[i] = match s {
                Some(SlotFld::Fld(f)) => self.fld_kind(*f),
                Some(SlotFld::More) => SlotKind::Tile,
                None => SlotKind::None,
            };
        }
        k
    }

    /// The six slots as they are drawn.
    pub fn adj_slots(&self) -> Vec<SlotView> {
        let flds = self.adj_fields(self.adj_page);
        let sub = self.adj_sub % self.adj_subs();
        self.adj_slot_flds()
            .iter()
            .enumerate()
            .map(|(i, s)| match s {
                Some(SlotFld::Fld(f)) => {
                    let mut v = self.fld_view(*f);
                    let global = if flds.len() <= 6 { i } else { sub * 5 + i };
                    v.focus = global == self.adj_focus && v.kind != SlotKind::None;
                    v
                }
                Some(SlotFld::More) => SlotView { kind: SlotKind::Tile, label: format!("MORE  {}/{}", sub + 1, self.adj_subs()), value: String::new(), frac: None, centred: false, enabled: true, on: false, focus: false },
                None => SlotView { kind: SlotKind::None, label: String::new(), value: String::new(), frac: None, centred: false, enabled: true, on: false, focus: false },
            })
            .collect()
    }

    fn fld_view(&self, f: Fld) -> SlotView {
        use Fld::*;
        let mk = |kind, label: &str, value: String, frac: Option<f32>, enabled: bool| SlotView { kind, label: label.to_string(), value, frac, centred: false, enabled, on: false, focus: false };
        let num = |label: &str, value: String, frac: f32, enabled: bool| mk(SlotKind::Num, label, value, Some(frac), enabled);
        let tile = |label: &str, on: bool| SlotView { on, ..mk(SlotKind::Tile, label, String::new(), None, true) };
        let node = self.sel_node.and_then(|i| self.pat.nodes.get(i).map(|n| (i, *n)));
        let gate = self.sel_gate.and_then(|i| self.pat.gates.get(i).copied());
        let len = self.pat.len();
        let confirm = |f: Fld| self.adj_confirm.is_some_and(|(g, _)| g == f);
        match f {
            Tech(i) => match &self.tech {
                Some(t) => match library::all()[t.entry].tech.spec(i) {
                    Some((sp, _)) => {
                        // the numbers waiting for a choice are the ones shown while there are any
                        let v = self.pending().and_then(|p| p.vals.get(i)).or(t.vals.get(i)).copied().unwrap_or(sp.min);
                        num(&library::all()[t.entry].tech.label(i), tq::show(sp, v), tq::frac(sp, v), true)
                    }
                    None => mk(SlotKind::None, "", String::new(), None, false),
                },
                None => mk(SlotKind::None, "", String::new(), None, false),
            },
            TechReset => tile(if confirm(TechReset) { "TAP AGAIN: REPLACES YOUR EDITS" } else { "RESET TO DEFAULTS" }, confirm(TechReset)),
            TechRegen => tile(if confirm(TechRegen) { "TAP AGAIN: REPLACES YOUR EDITS" } else { "REGENERATE FROM NUMBERS" }, confirm(TechRegen)),
            TechMerge => tile("MERGE EDITS", false),
            TechKeep if self.pending().is_some() => tile("KEEP AS EDITED", false),
            TechKeep => match &self.tech {
                Some(t) if t.edited => tile(if confirm(TechKeep) { "TAP AGAIN: REPLACES YOUR EDITS" } else { "REGENERATE FROM NUMBERS" }, confirm(TechKeep)),
                _ => tile("KEEP AS EDITED", false),
            },
            NodeT => match node {
                Some((i, n)) => num("NODE TIME", format!("{:.4} BEATS", n.t), n.t / len, i > 0 && i + 1 < self.pat.nodes.len()),
                None => mk(SlotKind::None, "", String::new(), None, false),
            },
            NodeP => match node {
                Some((_, n)) => SlotView { centred: true, ..num("NODE POSITION", format!("{:.4} TURNS", n.p), (n.p - POS_MIN) / (POS_MAX - POS_MIN), true) },
                None => mk(SlotKind::None, "", String::new(), None, false),
            },
            NodeShape => match node {
                Some((i, n)) => mk(SlotKind::Num, "SEGMENT AFTER", if i + 1 >= self.pat.nodes.len() { "LAST NODE".into() } else if n.smooth { "SMOOTH".into() } else { "LINEAR".into() }, None, i + 1 < self.pat.nodes.len()),
                None => mk(SlotKind::None, "", String::new(), None, false),
            },
            NodePrev => tile("PREVIOUS NODE", false),
            NodeNext => tile("NEXT NODE", false),
            NodeDelete => tile("DELETE NODE", false),
            GateT0 => match gate {
                Some(g) => num("GATE START", format!("{:.4} BEATS", g.t0), g.t0 / len, true),
                None => mk(SlotKind::None, "", String::new(), None, false),
            },
            GateT1 => match gate {
                Some(g) => num("GATE END", format!("{:.4} BEATS", g.t1), g.t1 / len, true),
                None => mk(SlotKind::None, "", String::new(), None, false),
            },
            GateLevel => match gate {
                Some(g) => num("GATE LEVEL", format!("{:.0}%", g.level * 100.0), g.level, true),
                None => mk(SlotKind::None, "", String::new(), None, false),
            },
            GateAttack => match gate {
                Some(g) => num("ATTACK", format!("{:.2} BEATS", g.attack), g.attack / MAX_RAMP, true),
                None => mk(SlotKind::None, "", String::new(), None, false),
            },
            GateRelease => match gate {
                Some(g) => num("RELEASE", format!("{:.2} BEATS", g.release), g.release / MAX_RAMP, true),
                None => mk(SlotKind::None, "", String::new(), None, false),
            },
            GateNext => tile("NEXT GATE", false),
            PatSwing => num("SWING", format!("{}%", self.pat.swing), self.pat.swing as f32 / 40.0, true),
            PatBars => num("BARS", format!("{} BAR{}", self.pat.bars, if self.pat.bars == 1 { "" } else { "S" }), (self.pat.bars as f32 - 1.0) / 3.0, true),
            PatSound => num("SOUND", self.sounds.current.name.to_uppercase(), self.sounds.index as f32 / (self.sounds.count().max(2) - 1) as f32, true),
            Set(i) => SlotView { centred: matches!(i, H_PUSH | P_PITCH), ..num(&set_label(i), self.show(i), self.sh.t.norm(i), true) },
            QuantNow => tile("QUANTISE NOW", false),
            StretchNow => tile("STRETCH NOW", false),
            SquashNow => tile("SQUASH NOW", false),
            ReRoll => tile("RE-ROLL THE SEED", false),
            Note(n) => mk(SlotKind::None, note_text(n), String::new(), None, false),
        }
    }

    // ------------------------------------------------------------------ changing a number

    /// Whether holding the button repeats (a continuous number, not a choice).
    pub fn fld_repeats(&self, f: Fld) -> bool {
        use Fld::*;
        match f {
            Tech(i) => self.tech.as_ref().and_then(|t| library::all()[t.entry].tech.spec(i)).is_some_and(|(sp, _)| sp.unit != tq::Unit::Choice),
            NodeT | NodeP | GateT0 | GateT1 | GateLevel | GateAttack | GateRelease | PatSwing => true,
            Set(i) => !is_choice(i) && DEFS[i].max - DEFS[i].min >= 2,
            _ => false,
        }
    }

    /// The first change to a field since the last edit of anything else puts the pattern in the undo list.
    fn begin_edit(&mut self, f: Fld) {
        if self.edit_fld != Some(f) {
            self.push_hist();
            self.edit_fld = Some(f);
        }
    }

    /// A change from this screen is made: the pattern is rebuilt, and while it plays the change waits for the next loop.
    fn adj_changed(&mut self) {
        self.touched_pattern();
        self.defer_gen = self.gen;
    }

    /// Makes the pattern from the technique's numbers (keeping its name, sound, tempo and swing).
    fn tech_apply(&mut self) {
        let Some(t) = self.tech.clone() else { return };
        let Some(e) = library::all().get(t.entry) else { return };
        self.pat = e.make(&self.pat, &t.vals);
        self.sel_node = None;
        self.sel_gate = None;
        self.sel = None;
        self.adj_changed();
        // a curve the motor cannot turn fast enough: say so (the platter will lag and the flag will show it)
        let r = Rendered::plain(&self.pat);
        let bpm = self.sh.get(P_TEMPO) as f32 + self.sh.get(P_TEMPO_FINE) as f32 / 10.0;
        let steps = (self.pat.len() * 64.0) as usize;
        let fastest = (0..steps).map(|k| (r.pos((k + 1) as f32 / 64.0) - r.pos(k as f32 / 64.0)).abs() * 64.0 * bpm).fold(0.0f32, f32::max);
        if fastest > crate::platter::MAX_RPM {
            self.say(&format!("{:.0} RPM: MOTOR TOPS OUT AT {:.0}", fastest, crate::platter::MAX_RPM));
        }
    }

    /// The numbers waiting for a choice, while they still belong to this pattern (any change to the pattern ends the wait).
    pub fn pending(&self) -> Option<&Pending> {
        let (p, t) = (self.tech_pending.as_ref()?, self.tech.as_ref()?);
        (t.edited && p.entry == t.entry && p.gen == self.gen).then_some(p)
    }

    /// The page's fields changed shape (new numbers waiting, or the wait over): focus and a held button start again.
    fn adj_reshape(&mut self) {
        self.adj_focus = 0;
        self.adj_sub = 0;
        self.adj_hold = None;
        self.adj_confirm = None;
    }

    /// What merging the edited pattern onto the curve `vals` make would do now: (edits that find a place, edits that do not).
    pub fn merge_preview(&self, vals: &[f32]) -> Option<(usize, usize)> {
        let t = self.tech.as_ref()?;
        let e = library::all().get(t.entry)?;
        let (old, new) = (e.make(&self.pat, &t.vals), e.make(&self.pat, vals));
        merge::merge(&old, &self.pat, &new).ok().map(|r| (r.applied, r.dropped.len()))
    }

    /// MERGE EDITS: the curve the waiting numbers make, with every hand edit replayed on it. One undo step; the result is
    /// EDITED, with the new numbers as its base. What could not be replayed is listed on the graph.
    pub fn merge_edits(&mut self) {
        let (Some(p), Some(t)) = (self.pending().cloned(), self.tech.clone()) else { return };
        let Some(e) = library::all().get(t.entry) else { return };
        let (old, new) = (e.make(&self.pat, &t.vals), e.make(&self.pat, &p.vals));
        match merge::merge(&old, &self.pat, &new) {
            Err(why) => self.say(why),
            Ok(r) => {
                self.push_hist();
                let differs = r.pat.nodes != new.nodes || r.pat.gates != new.gates;
                self.pat = r.pat;
                if let Some(t) = self.tech.as_mut() {
                    t.vals = p.vals;
                    t.edited = differs;
                }
                self.tech_pending = None;
                self.sel_node = None;
                self.sel_gate = None;
                self.sel = None;
                self.adj_changed();
                self.adj_reshape();
                let n = r.dropped.len();
                self.say(format!("MERGED: {} EDIT{} APPLIED, {} DROPPED", r.applied, if r.applied == 1 { "" } else { "S" }, n));
                let mut lines = vec![format!("MERGED: {} EDIT{} APPLIED{}", r.applied, if r.applied == 1 { "" } else { "S" }, if n > 0 { format!(", {n} DROPPED:") } else { String::new() })];
                lines.extend(r.dropped);
                self.merge_note = Some((lines, 0));
            }
        }
    }

    /// Moves field `f` `mult` steps in direction `dir`.
    pub fn fld_step(&mut self, f: Fld, dir: i32, mult: i32) {
        use Fld::*;
        let (d, m) = (dir.signum(), mult.max(1));
        if d == 0 {
            return;
        }
        let len = self.pat.len();
        match f {
            Tech(i) => {
                let Some(t) = self.tech.clone() else { return };
                let Some((sp, _)) = library::all()[t.entry].tech.spec(i) else { return };
                if t.edited {
                    // a number moved on an edited pattern is a proposal: the pattern is not touched until one of the three
                    // choices is made (KEEP AS EDITED, REGENERATE FROM NUMBERS, MERGE EDITS)
                    let before = self.pending().map(|p| p.vals.clone());
                    let mut vals = before.clone().unwrap_or_else(|| t.vals.clone());
                    let cur = vals.get(i).copied().unwrap_or(sp.min);
                    let nv = tq::nudge(sp, cur, d, m);
                    if nv == cur {
                        return;
                    }
                    vals[i] = nv;
                    let moved = vals.iter().zip(&t.vals).filter(|(a, b)| (**a - **b).abs() > 1e-6).count();
                    if moved > 3 {
                        self.say("THREE NUMBERS AT A TIME: MERGE, REGENERATE OR KEEP FIRST");
                        return;
                    }
                    if moved == 0 {
                        self.tech_pending = None;
                        self.adj_reshape();
                        self.say("THE NUMBERS ARE BACK AS THEY WERE");
                        return;
                    }
                    let (kept, dropped) = self.merge_preview(&vals).unwrap_or((0, 0));
                    self.tech_pending = Some(Pending { entry: t.entry, vals, gen: self.gen, kept, dropped });
                    if before.is_none() {
                        self.adj_reshape();
                    }
                    self.say(format!("MERGE WOULD KEEP {kept} EDIT{} AND DROP {dropped}", if kept == 1 { "" } else { "S" }));
                    return;
                }
                let cur = t.vals.get(i).copied().unwrap_or(sp.min);
                let nv = tq::nudge(sp, cur, d, m);
                if nv == cur {
                    return;
                }
                self.begin_edit(f);
                if let Some(t) = self.tech.as_mut() {
                    t.vals[i] = nv;
                }
                self.tech_apply();
            }
            NodeT | NodeP | NodeShape => {
                let Some(i) = self.sel_node.filter(|i| *i < self.pat.nodes.len()) else { return };
                let n = self.pat.nodes[i];
                let last = self.pat.nodes.len() - 1;
                match f {
                    NodeT => {
                        if i == 0 || i == last {
                            self.say("THE FIRST AND LAST NODES STAY AT THE ENDS");
                            return;
                        }
                        let (lo, hi) = (self.pat.nodes[i - 1].t + MIN_GAP, self.pat.nodes[i + 1].t - MIN_GAP);
                        let nt = snap64(n.t + d as f32 * m as f32 * FINE).clamp(lo.min(hi), hi.max(lo));
                        if (nt - n.t).abs() < 1e-6 {
                            return;
                        }
                        self.begin_edit(f);
                        self.pat.nodes[i].t = nt;
                    }
                    NodeP => {
                        let np = (snap64(n.p) + d as f32 * m as f32 * FINE).clamp(POS_MIN, POS_MAX);
                        if (np - n.p).abs() < 1e-6 {
                            return;
                        }
                        self.begin_edit(f);
                        self.pat.nodes[i].p = np;
                    }
                    _ => {
                        if i == last {
                            return;
                        }
                        self.begin_edit(f);
                        self.pat.nodes[i].smooth = !n.smooth;
                    }
                }
                self.mark_edited();
                self.adj_changed();
            }
            GateT0 | GateT1 | GateLevel | GateAttack | GateRelease => {
                let Some(i) = self.sel_gate.filter(|i| *i < self.pat.gates.len()) else { return };
                let g = self.pat.gates[i];
                let (lo, hi) = (if i > 0 { self.pat.gates[i - 1].t1 } else { 0.0 }, self.pat.gates.get(i + 1).map_or(len, |x| x.t0));
                let ng = match f {
                    GateT0 => Gate { t0: snap64(g.t0 + d as f32 * m as f32 * FINE).clamp(lo, g.t1 - MIN_GATE), ..g },
                    GateT1 => Gate { t1: snap64(g.t1 + d as f32 * m as f32 * FINE).clamp(g.t0 + MIN_GATE, hi), ..g },
                    GateLevel => Gate { level: (((g.level * 100.0).round() + (d * m) as f32).clamp(0.0, 100.0)) / 100.0, ..g },
                    GateAttack => Gate { attack: (((g.attack * 100.0).round() + (d * m) as f32) / 100.0).clamp(0.0, (g.t1 - g.t0 - g.release).min(MAX_RAMP).max(0.0)), ..g },
                    _ => Gate { release: (((g.release * 100.0).round() + (d * m) as f32) / 100.0).clamp(0.0, (g.t1 - g.t0 - g.attack).min(MAX_RAMP).max(0.0)), ..g },
                };
                if ng == g {
                    return;
                }
                self.begin_edit(f);
                let half = (ng.t1 - ng.t0) / 2.0;
                self.pat.gates[i] = if matches!(f, GateT0 | GateT1) { Gate { attack: ng.attack.min(half), release: ng.release.min(half), ..ng } } else { ng };
                self.mark_edited();
                self.adj_changed();
            }
            PatSwing => {
                let ns = (self.pat.swing as i32 + d * m).clamp(0, 40) as u8;
                if ns == self.pat.swing {
                    return;
                }
                self.begin_edit(f);
                self.pat.swing = ns;
                self.adj_changed();
            }
            PatBars => {
                let nb = (self.pat.bars as i32 + d * m).clamp(MIN_BARS as i32, MAX_BARS as i32) as u8;
                if nb == self.pat.bars {
                    return;
                }
                let p = edit::with_bars(&self.pat, nb);
                self.replace(p);
                self.defer_gen = self.gen;
            }
            PatSound => {
                let n = self.sounds.count() as i32;
                let i = (self.sounds.index as i32 + d).rem_euclid(n.max(1)) as usize;
                self.begin_edit(f);
                self.sounds.pick(i, &self.sh);
                self.pat.sound = clean_name(&self.sounds.current.name);
                self.gen += 1;
            }
            Set(i) => {
                for _ in 0..m.min(64) {
                    self.sh.t.nudge(i, d);
                }
            }
            _ => {}
        }
    }

    /// A tile or a toggle is touched.
    pub fn fld_act(&mut self, f: Fld) {
        use Fld::*;
        match f {
            NodeShape | PatSound | PatBars | PatSwing => {}
            TechKeep if self.pending().is_some() => {
                self.tech_pending = None;
                self.adj_reshape();
                self.say("KEPT AS EDITED: THE NUMBERS ARE BACK AS THEY WERE");
            }
            TechRegen => {
                let Some(p) = self.pending().cloned() else { return };
                if self.adj_confirm.map(|c| c.0) != Some(TechRegen) {
                    self.adj_confirm = Some((TechRegen, 90));
                    self.say("TAP AGAIN TO REPLACE WHAT YOU EDITED (UNDO BRINGS IT BACK)");
                    return;
                }
                self.adj_confirm = None;
                self.push_hist();
                if let Some(t) = self.tech.as_mut() {
                    t.vals = p.vals;
                    t.edited = false;
                }
                self.tech_pending = None;
                self.tech_apply();
                self.adj_reshape();
                self.say("REGENERATED FROM THE NEW NUMBERS");
            }
            TechMerge => self.merge_edits(),
            TechReset | TechKeep => {
                let edited = self.tech.as_ref().is_some_and(|t| t.edited);
                if f == TechKeep && !edited {
                    if let Some(t) = self.tech.as_mut() {
                        t.edited = true;
                    }
                    self.edit_fld = None;
                    self.say("KEPT AS EDITED: THE NUMBERS ARE REMEMBERED");
                    return;
                }
                if self.tech.is_none() {
                    return;
                }
                // regenerating over a pattern that was edited by hand loses the edits: ask first (UNDO brings them back)
                if edited && self.adj_confirm.map(|c| c.0) != Some(f) {
                    self.adj_confirm = Some((f, 90));
                    self.say("TAP AGAIN TO REPLACE WHAT YOU EDITED (UNDO BRINGS IT BACK)");
                    return;
                }
                self.adj_confirm = None;
                self.push_hist();
                if let Some(t) = self.tech.as_mut() {
                    if f == TechReset {
                        t.vals = library::all()[t.entry].defaults.clone();
                    }
                    t.edited = false;
                }
                self.tech_apply();
                self.say(if f == TechReset { "NUMBERS BACK TO THEIR DEFAULTS" } else { "REGENERATED FROM THE NUMBERS" });
            }
            NodePrev | NodeNext => {
                let n = self.pat.nodes.len();
                let at = self.sel_node.unwrap_or(0) as i32 + if f == NodeNext { 1 } else { -1 };
                self.sel_node = Some(at.rem_euclid(n as i32) as usize);
                self.sel_gate = None;
            }
            NodeDelete => self.tool(Tool::Delete),
            GateNext => {
                let n = self.pat.gates.len().max(1);
                self.sel_gate = Some((self.sel_gate.unwrap_or(0) + 1) % n);
                self.sel_node = None;
            }
            QuantNow => self.tool(Tool::Quant),
            StretchNow => self.tool(Tool::Stretch),
            SquashNow => self.tool(Tool::Squash),
            ReRoll => self.tool(Tool::NewTake),
            _ => {}
        }
    }

    /// The field back to what it was at the start (a number of a technique, a setting).
    pub fn fld_reset(&mut self, f: Fld) {
        use Fld::*;
        match f {
            Tech(i) => {
                let Some(t) = self.tech.clone() else { return };
                if t.edited {
                    self.say("EDITED BY HAND: REGENERATE TO USE THE NUMBERS AGAIN");
                    return;
                }
                let def = library::all()[t.entry].defaults.get(i).copied();
                if let Some(v) = def.filter(|v| t.vals.get(i) != Some(v)) {
                    self.begin_edit(f);
                    if let Some(t) = self.tech.as_mut() {
                        t.vals[i] = v;
                    }
                    self.tech_apply();
                }
            }
            Set(i) => self.sh.t.reset(i),
            PatSwing => {
                self.begin_edit(f);
                self.pat.swing = 0;
                self.adj_changed();
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ touch and dial

    pub fn adj_select_page(&mut self, k: usize) {
        self.adj_page = k.min(PAGE_NAMES.len() - 1);
        self.adj_sub = 0;
        self.adj_focus = 0;
        self.adj_hold = None;
        self.adj_confirm = None;
        self.edit_fld = None;
    }

    /// The field in slot `s`.
    fn slot_fld(&self, s: usize) -> Option<SlotFld> {
        self.adj_slot_flds().get(s).copied().flatten()
    }

    /// A press on slot `s`'s minus (`dir` -1) or plus (1) button.
    pub fn adj_press_step(&mut self, s: usize, dir: i32) {
        let Some(SlotFld::Fld(f)) = self.slot_fld(s) else { return };
        self.adj_focus_slot(s);
        match f {
            Fld::NodeShape => self.fld_step(f, dir, 1),
            _ => self.fld_step(f, dir, 1),
        }
        if self.fld_repeats(f) {
            self.adj_hold = Some(AdjHold { slot: s, dir, frames: 0 });
        }
    }

    pub fn adj_focus_slot(&mut self, s: usize) {
        let flds = self.adj_fields(self.adj_page);
        let g = if flds.len() <= 6 { s } else { (self.adj_sub % self.adj_subs()) * 5 + s };
        self.adj_focus = g.min(flds.len().saturating_sub(1));
    }

    /// A press on tile `s`.
    pub fn adj_press_tile(&mut self, s: usize) {
        match self.slot_fld(s) {
            Some(SlotFld::More) => {
                self.adj_sub = (self.adj_sub + 1) % self.adj_subs();
                self.adj_focus = self.adj_sub * 5;
            }
            Some(SlotFld::Fld(f)) => {
                self.adj_focus_slot(s);
                self.fld_act(f);
            }
            None => {}
        }
    }

    /// Called every frame: a button held down repeats, and speeds up the longer it is held.
    pub fn adj_hold_tick(&mut self) {
        let Some(mut h) = self.adj_hold else { return };
        if !self.down {
            self.adj_hold = None;
            return;
        }
        h.frames += 1;
        self.adj_hold = Some(h);
        if h.frames >= HOLD_FIRST && (h.frames - HOLD_FIRST) % HOLD_EVERY == 0 {
            let mult = if h.frames > 90 { 16 } else if h.frames > 45 { 4 } else { 1 };
            if let Some(SlotFld::Fld(f)) = self.slot_fld(h.slot) {
                self.fld_step(f, h.dir, mult);
            }
        }
    }

    /// The dials and the arrow keys while the adjust screen is open: up and down choose a field, the first dial moves
    /// it by five steps, the second by one.
    pub fn adj_nav(&mut self, nav: i32, coarse: i32, fine: i32) {
        let flds = self.adj_fields(self.adj_page);
        let usable: Vec<usize> = (0..flds.len()).filter(|i| !matches!(flds[*i], Fld::Note(_))).collect();
        if usable.is_empty() {
            return;
        }
        if nav != 0 {
            let at = usable.iter().position(|i| *i >= self.adj_focus).unwrap_or(0) as i32;
            let n = (at - nav.signum()).rem_euclid(usable.len() as i32) as usize;
            self.adj_focus = usable[n];
            if flds.len() > 6 {
                self.adj_sub = self.adj_focus / 5;
            }
        }
        let f = flds[self.adj_focus.min(flds.len() - 1)];
        if coarse != 0 {
            self.fld_step(f, coarse, if self.fld_repeats(f) { 5 } else { 1 });
        }
        if fine != 0 {
            self.fld_step(f, fine, 1);
        }
    }

    /// The field under focus is reset (the dial's push).
    pub fn adj_reset_focus(&mut self) {
        let flds = self.adj_fields(self.adj_page);
        if let Some(f) = flds.get(self.adj_focus).copied() {
            self.fld_reset(f);
        }
    }

    /// A drag along the value of slot `s`: `steps` steps (signed).
    pub fn adj_drag_steps(&mut self, s: usize, steps: i32) {
        if steps == 0 {
            return;
        }
        if let Some(SlotFld::Fld(f)) = self.slot_fld(s) {
            if self.fld_repeats(f) {
                self.fld_step(f, steps.signum(), steps.abs());
            }
        }
    }
}
