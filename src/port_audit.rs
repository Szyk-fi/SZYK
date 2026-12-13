//! The port audit: for every installed app, what it declares (manifest), what its code really
//! registers and holds, and what it does when driven. It produces `docs/APP_PORTS.md`
//! (`tools/gen_app_ports.sh`) and the registry-wide rules below, so a manifest port without code
//! behind it, or an instrument without V/Oct + Trig + Level, fails the suite.
//!
//! Statuses used in the table:
//! * `works`: measured. The audit drove the jack/output and saw the app respond.
//! * `wired`: the app's code holds the input's handle (it can read it); the generic audit has no
//!   way to drive that input (an effect needs audio in, a sequencer needs its own transport...).
//! * `unverified`: an output/audio/notes port that exists in code but did not show activity in the
//!   generic scenario (a held C4, the transport started, 400 UI frames).
//! * `declared only`: the manifest lists it but nothing in the code can read/produce it.
//! * `missing`: not there, and the Eurorack rule (see `EXEMPT`) says it should be.
use super::*;
use super::manifest_contract_tests::test_context;
use crate::app::Input;
use crate::audio::AudioProcessor;
use crate::note_bus::{NoteInbox, NoteOut};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub id: String,
    pub name: String,
    pub category: String,
    pub audio_in: bool,
    pub audio_out: Vec<String>,
    pub notes_in: bool,
    pub note_out: Vec<String>,
    pub mod_in: Vec<String>,
    pub mod_out: Vec<String>,
    /// Inputs whose handle nothing in the app keeps.
    pub dead_in: Vec<String>,
    /// Measured responses: input name -> responded.
    pub responds: BTreeMap<String, bool>,
    /// Audio came out when a note was held (None = could not be tried).
    pub sounds: Option<bool>,
    /// Outputs seen moving in the generic scenario.
    pub live_mod_out: Vec<String>,
    pub live_note_out: Vec<String>,
    pub driven: bool,
}

pub fn jack_of(name: &str) -> &str {
    crate::modbus::split_name(name).1
}

fn manifests() -> Vec<AppManifest> {
    crate::manifest::discover(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps")))
}

struct Rig {
    app: Box<dyn App>,
    proc: Option<Box<dyn AudioProcessor>>,
    modbus: Arc<ModBus>,
    notes: Arc<NoteBus>,
    key: NoteOut,
    slot: Option<usize>,
    taps: Vec<(String, Arc<NoteInbox>)>,
    srcs: Vec<(String, usize)>,
    seen_src: Vec<f32>,
    view: crate::note_bus::NoteView,
    /// Presses a pad now and then (the baseline scenario), so generators and pad instruments have something to play.
    pads: bool,
    blocks: usize,
    peak: f32,
    audio: Vec<f32>,
    /// The Yarns firmware is one global: while its app is driven, no other test may change its Latch / Run / parts.
    _yarns: Option<(std::sync::MutexGuard<'static, ()>, std::sync::MutexGuard<'static, ()>)>,
}

fn rig(m: &AppManifest) -> Option<Rig> {
    let _yarns = (m.id == "yarns").then(|| (crate::instances::tests::TURN.lock().unwrap_or_else(|e| e.into_inner()), crate::apps::yarns::tests::TURN.lock().unwrap_or_else(|e| e.into_inner())));
    let modbus = Arc::new(ModBus::new());
    let ctx = test_context(Arc::clone(&modbus));
    let notes = ctx.get::<NoteBus>();
    let registry = Registry::new(ctx);
    let make = registry.constructor(m)?;
    registry.declare(m);
    let mut app = make();
    let proc = app.audio_processor();
    let slot = notes.instrument_index(&m.name);
    let key = notes.register_source("port audit keys");
    if let Some(s) = slot {
        key.set_route(s);
    }
    let taps = m.note_outputs.iter().map(|n| (n.clone(), notes.tap(n))).collect();
    let srcs: Vec<(String, usize)> = m.mod_outputs.iter().filter_map(|n| modbus.source_index(n).map(|i| (n.clone(), i))).collect();
    let n = srcs.len();
    app.on_enter();
    Some(Rig { app, proc, modbus, notes, key, slot, taps, srcs, seen_src: vec![0.0; n], view: Default::default(), pads: false, blocks: 0, peak: 0.0, audio: Vec::new(), _yarns })
}

impl Rig {
    fn input(&self, name: &str) -> Option<Arc<crate::util::AtomicF32>> {
        self.modbus.index_of(name).and_then(|i| self.modbus.get(i))
    }
    /// One UI frame and one audio block. `cv` is written into the named inputs first.
    fn step(&mut self, cv: &[(&str, f32)], capture: bool) {
        for (n, v) in cv {
            if let Some(h) = self.input(n) {
                h.set(*v);
            }
        }
        // What the runtime wrapper does: notes sent to this instrument arrive as held keys.
        let mut input = Input::default();
        if let Some(slot) = self.slot {
            self.notes.inbox(slot).unwrap().poll(&mut self.view);
            for (k, v) in input.midi_keys.0.iter_mut().zip(self.view.keys.iter()) {
                *k = *v;
            }
        }
        if self.pads && self.blocks % 25 < 10 {
            // The chord degrees first (pads 9-16 on Chordsmith), then the rest.
            input.grid[(8 + self.blocks / 25) % 16] = true;
        }
        self.blocks += 1;
        self.app.tick(&input);
        self.app.background_tick();
        if let Some(p) = self.proc.as_mut() {
            let mut buf = vec![0.0f32; 512 * 2];
            p.process(&mut buf, 2, 48_000.0);
            assert!(buf.iter().all(|v| v.is_finite()), "NaN out of {}", cv.len());
            self.peak = self.peak.max(buf.iter().fold(0.0, |a, x| a.max(x.abs())));
            if capture {
                self.audio.extend(buf.chunks(2).map(|f| f[0] + f[1]));
            }
        }
        for (k, (_, i)) in self.srcs.iter().enumerate() {
            let v = self.modbus.peek_source(*i).abs().max(self.modbus.take_source_peak(*i));
            self.seen_src[k] = self.seen_src[k].max(v);
        }
        self.key.advance(512);
    }
    fn run(&mut self, cv: &[(&str, f32)], blocks: usize, capture: bool) {
        for _ in 0..blocks {
            self.step(cv, capture);
        }
    }
    fn struck(&self) -> u32 {
        self.taps.iter().map(|(_, t)| t.strike_total()).sum()
    }
}

fn skip_dynamic(m: &AppManifest) -> bool {
    // The O&C apps hold a process-wide firmware slot while entered; their own tests need it.
    m.module() == "oc"
}

/// The transport started (F3), as a player would to hear a generator or a sequencer.
fn new_rig_running(m: &AppManifest) -> Option<Rig> {
    let mut r = rig(m)?;
    if r.app.running() == Some(false) {
        r.app.toggle_running();
    }
    Some(r)
}

/// For the jack measurements: a plain instrument is left stopped (Tinkertone's backing track would play
/// over the measurement); generators, sequencers and the rest are started.
fn new_rig(m: &AppManifest) -> Option<Rig> {
    if m.category == "instrument" && m.note_outputs.is_empty() {
        rig(m)
    } else {
        new_rig_running(m)
    }
}

fn diff(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len());
    let (mut d, mut s) = (0.0f32, 1e-6f32);
    for i in 0..n {
        d += (a[i] - b[i]).abs();
        s += a[i].abs() + b[i].abs();
    }
    d / s
}

pub fn facts(m: &AppManifest) -> Facts {
    let mut f = Facts {
        id: m.id.clone(),
        name: m.name.clone(),
        category: m.category.clone(),
        audio_in: m.audio_in,
        audio_out: m.audio_outputs.clone(),
        notes_in: m.notes_in,
        note_out: m.note_outputs.clone(),
        mod_in: m.mod_inputs.clone(),
        mod_out: m.mod_outputs.clone(),
        ..Default::default()
    };
    {
        // Holders: build the real app and see who keeps each input's handle.
        let modbus = Arc::new(ModBus::new());
        let ctx = test_context(Arc::clone(&modbus));
        let registry = Registry::new(ctx);
        if let Some(make) = registry.constructor(m) {
            registry.declare(m);
            let _app = make();
            for n in &m.mod_inputs {
                if modbus.handle_holders(n) == Some(0) {
                    f.dead_in.push(n.clone());
                }
            }
        }
    }
    if skip_dynamic(m) {
        return f;
    }
    // Baseline: a held C4 (if it takes notes), transport started, sources watched.
    let Some(mut base) = new_rig_running(m) else { return f };
    f.driven = true;
    base.pads = true;
    if base.slot.is_some() {
        base.key.note_on(60, 100);
    }
    base.run(&[], 160, false);
    if base.proc.is_some() && base.slot.is_some() && base.peak <= 0.003 {
        // Samplers and soundfonts load on a worker thread: give them real time to arrive.
        for _ in 0..60 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            base.run(&[], 10, false);
        }
    }
    if base.proc.is_some() && base.slot.is_some() {
        f.sounds = Some(base.peak > 0.003);
    }
    let base_peak = base.peak;
    for (k, (n, _)) in base.srcs.iter().enumerate() {
        if base.seen_src[k] > 0.0 {
            f.live_mod_out.push(n.clone());
        }
    }
    for (n, t) in &base.taps {
        if t.strike_total() > 0 {
            f.live_note_out.push(n.clone());
        }
    }
    let have = |j: &str| m.mod_inputs.iter().find(|n| jack_of(n) == j).cloned();
    // Level: patched to zero silences the voice.
    if let (Some(level), true) = (have("Level"), base_peak > 0.01 && base.slot.is_some()) {
        if let Some(mut r) = new_rig(m) {
            // Level at zero before the note begins, so the gain ramp from full is over.
            r.run(&[(level.as_str(), 0.0)], 4, false);
            r.peak = 0.0;
            r.key.note_on(60, 100);
            r.run(&[(level.as_str(), 0.0)], 160, false);
            f.responds.insert(level, r.peak < base_peak * 0.25);
        }
    }
    // V/Oct: an octave up changes the waveform; the same CV twice does not (noise control).
    if let (Some(v), true) = (have("V/Oct"), base_peak > 0.01 && base.slot.is_some()) {
        let go = |cv: f32| {
            let mut r = new_rig(m)?;
            r.run(&[(v.as_str(), cv)], 3, false);
            // Struck again every few blocks, so a percussive voice is still sounding when it is measured.
            for k in 0..8 {
                r.key.note_off(60);
                r.run(&[(v.as_str(), cv)], 1, false);
                r.key.note_on(60, 100);
                r.run(&[(v.as_str(), cv)], 5, k >= 4);
            }
            Some(r.audio)
        };
        if let (Some(a), Some(b), Some(c)) = (go(0.0), go(0.2), go(0.0)) {
            let (ab, ac) = (diff(&a, &b), diff(&a, &c));
            let zcr = |x: &[f32]| x.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count().max(1) as f32;
            let (za, zb, zc) = (zcr(&a), zcr(&b), zcr(&c));
            let moved = (zb / za).log2().abs() > 0.3 && (zc / za).log2().abs() < 0.15;
            f.responds.insert(v, (ab > 0.1 && ab > ac * 3.0) || moved);
        }
    }
    // Trig: with no key held, a gate makes sound or notes or moves a source.
    let can_hear = f.sounds != Some(false) || !m.mod_outputs.is_empty() || !m.note_outputs.is_empty();
    if let (Some(t), true) = (have("Trig"), can_hear) {
        // Once with the transport as `new_rig` leaves it, once started (Vistas steps its chords only
        // while running; Tinkertone's backing track would drown the measurement if it were).
        let attempt = |started: bool| {
            let mut r = if started { new_rig_running(m)? } else { new_rig(m)? };
            r.run(&[(t.as_str(), 0.0)], 30, false);
            let (p0, s0) = (r.peak, r.struck());
            let src0 = r.seen_src.clone();
            r.run(&[(t.as_str(), 1.0)], 20, false);
            r.run(&[(t.as_str(), 0.0)], 40, false);
            let moved = r.seen_src.iter().zip(&src0).any(|(a, b)| a > b);
            Some(r.peak > p0 + 0.003 || r.struck() > s0 || moved)
        };
        let ok = attempt(false).unwrap_or(false) || attempt(true).unwrap_or(false);
        // A miss only counts against an app that is known to sound: a sampler with nothing loaded is silent.
        if ok || f.sounds == Some(true) || f.sounds.is_none() {
            f.responds.insert(t, ok);
        }
    }
    f
}

pub fn all_facts() -> Vec<Facts> {
    manifests().iter().map(facts).collect()
}

// ------------------------------------------------------------------ the rules

/// A port the Eurorack rule asks for that an app deliberately does not have, and why. Anything
/// else the rule asks for and the app lacks fails `the_eurorack_rule_holds_for_every_app`.
pub const EXEMPT: &[(&str, &str, &str)] = &[
    ("Super Synth", "Gate Out", "four routed note streams carry note-on and note-off to destination voices; there is no independent CV gate generator (covered by four_parts_route_to_real_inboxes_and_release_on_exit)."),
    ("Streams", "Mix", "a dynamics gate: its two channel functions are the whole processing, there is no wet / dry blend to control."),
    ("Keyboard", "V/Oct", "the player surface: it is what plays. The Pads node taps its notes and carries V/Oct, Gate and Trig outputs for them."),
    ("Keyboard", "Trig", "the player surface: it is what plays (see V/Oct)."),
    ("Keyboard", "Level", "the player surface: the Mixer strip is its level."),
    ("Keyboard", "Gate Out", "its notes already leave through the Notes cable and through the Pads node's V/Oct, Gate and Trig outputs."),
    ("Vistas", "V/Oct", "chords are composed from the Root dial; there is no played pitch to transpose."),
    ("Analog Drums", "V/Oct", "unpitched drum voices: every voice has its own Tune input (BD Tune ...) instead, and its own Trig, Level and Gate."),
    ("Orrery", "Gate Out", "each ring has its own gate (Orrery: Ring N Gate) and its own Notes cable (Orrery Ring N); there is no single pitch value to give a CV jack."),
    ("Norns", "Gate Out", "a script decides what it sends; the host only forwards its notes and audio."),
    ("O&C", "Gate Out", "outputs A-D are whatever the running applet makes of them (CV or gate); they are not typed in advance."),
    ("Encore", "V/Oct", "four lanes in one key: a lane's pitch comes from its pads, its kept loop or the Notes input (which plays the current lane); one V/Oct jack would have to pick a lane."),
    ("Encore", "Trig", "what plays a lane is its pads, its kept loop or the Notes input; there is no single voice to trigger."),
    ("Encore", "Gate Out", "each lane has its own Notes cable (Encore Lane 1 to 4); there is no single pitch or gate for the whole band."),
    ("Scribble", "Gate Out", "STEP sends up to eight notes a step on its Notes cable (Scribble Step) and its other modes send none; one gate and pitch pair would have to pick a note."),
    ("Natural Gate", "Mix", "a gate: Decay CV and Ctrl CV are its controls and the Mixer strip is its level."),
];

fn exempt(app: &str, port: &str) -> Option<&'static str> {
    EXEMPT.iter().find(|(a, p, _)| *a == app && *p == port).map(|(_, _, why)| *why)
}

/// The jack by its plain name, or per voice ("BD Trig", "BD Level": a drum module).
fn has_jack(f: &Facts, jack: &str) -> bool {
    f.mod_in.iter().any(|n| jack_of(n) == jack || jack_of(n).ends_with(&format!(" {jack}")))
}

fn is_gate_name(n: &str) -> bool {
    let l = n.to_lowercase();
    l.contains("gate") || l.contains("trig") || l.contains("pulse") || l.contains("clock") || (l.len() == 2 && l.starts_with('t') && l.as_bytes()[1].is_ascii_digit())
}

/// What the rule asks of `f`: `(port, present)` for each, exemptions not removed.
pub fn expectations(f: &Facts) -> Vec<(&'static str, bool)> {
    let mut v = Vec::new();
    // Instruments take V/Oct, Trig and Level so an ADSR, LFO or sequencer can play them.
    if f.category == "instrument" && f.notes_in && !f.audio_out.is_empty() {
        for j in ["V/Oct", "Trig", "Level"] {
            v.push((j, has_jack(f, j)));
        }
    }
    // Anything that makes notes also exposes them as a gate and a value, like a keyboard or sequencer.
    if !f.note_out.is_empty() && matches!(f.category.as_str(), "instrument" | "sequencer" | "cv") {
        v.push(("Gate Out", f.mod_out.iter().any(|n| is_gate_name(jack_of(n))) && f.mod_out.iter().any(|n| !is_gate_name(jack_of(n)))));
    }
    // Effects have a level or mix input beyond the Mixer strip.
    if f.category == "effect" && f.audio_in {
        let mixish = |n: &String| {
            let l = jack_of(n).to_lowercase();
            !n.starts_with("Mixer: ") && (l.contains("level") || l.contains("mix") || l.contains("wet") || l.contains("amount"))
        };
        v.push(("Mix", f.mod_in.iter().any(mixish)));
    }
    v
}

// ------------------------------------------------------------------ the table

fn kind_of(name: &str) -> &'static str {
    let j = jack_of(name);
    let l = j.to_lowercase();
    if l.starts_with("v/oct") {
        "V/Oct"
    } else if is_gate_name(j) {
        "gate/trig"
    } else if l.contains("level") || l.contains("mix") || l.contains("wet") {
        "level"
    } else {
        "CV"
    }
}

/// "Pad 1" .. "Pad 16" -> "Pad 1-16 (16)"; names that differ in more than one number keep a `#`.
fn collapse(names: &[String]) -> Vec<(String, Vec<String>)> {
    fn key(s: &str) -> String {
        let mut k = String::new();
        let mut in_digits = false;
        for c in s.chars() {
            if c.is_ascii_digit() {
                if !in_digits {
                    k.push('#');
                }
                in_digits = true;
            } else {
                in_digits = false;
                k.push(c);
            }
        }
        k
    }
    fn runs(s: &str) -> Vec<(usize, usize, u32)> {
        let (mut v, b) = (Vec::new(), s.as_bytes());
        let mut i = 0;
        while i < b.len() {
            if b[i].is_ascii_digit() {
                let st = i;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                v.push((st, i, s[st..i].parse().unwrap_or(0)));
            } else {
                i += 1;
            }
        }
        v
    }
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for n in names {
        let k = key(n);
        match groups.iter_mut().find(|(g, _)| *g == k) {
            Some((_, v)) => v.push(n.clone()),
            None => groups.push((k, vec![n.clone()])),
        }
    }
    groups
        .into_iter()
        .map(|(k, members)| {
            if members.len() == 1 {
                return (members[0].clone(), members);
            }
            let first = runs(&members[0]);
            let varying: Vec<usize> = (0..first.len()).filter(|&r| members.iter().any(|m| runs(m)[r].2 != first[r].2)).collect();
            let label = if varying.len() == 1 {
                let r = varying[0];
                let lo = members.iter().map(|m| runs(m)[r].2).min().unwrap();
                let hi = members.iter().map(|m| runs(m)[r].2).max().unwrap();
                let (a, b, _) = first[r];
                format!("{}{lo}\u{2013}{hi}{} ({})", &members[0][..a], &members[0][b..], members.len())
            } else {
                format!("{k} ({})", members.len())
            };
            (label, members)
        })
        .collect()
}

#[derive(Clone, Debug)]
pub struct PortRow {
    pub dir: &'static str,
    pub port: String,
    pub kind: &'static str,
    pub status: String,
    pub note: String,
}

fn status_of_input(f: &Facts, n: &str) -> (&'static str, String) {
    if f.dead_in.iter().any(|d| d == n) {
        return ("declared only", "registered, but the app keeps no handle to read it".into());
    }
    match f.responds.get(n) {
        Some(true) => ("works", "measured: driving it changes the sound".into()),
        Some(false) => ("unverified", "no response in the generic scenario".into()),
        None => ("wired", "the app holds the input; the audit cannot drive it generically".into()),
    }
}

pub fn rows(f: &Facts) -> Vec<PortRow> {
    let mut v = Vec::new();
    let mut add = |dir, port: String, kind, status: &str, note: &str| v.push(PortRow { dir, port, kind, status: status.into(), note: note.into() });
    if f.audio_in {
        add("in", "audio".into(), "audio", "wired", "takes another app's audio (contract test)");
    }
    if f.notes_in {
        match f.sounds {
            Some(true) => add("in", "notes".into(), "notes", "works", "a held note makes sound"),
            Some(false) => add("in", "notes".into(), "notes", "wired", "declared instrument; silent in the generic scenario (needs a loaded sample or voice)"),
            None => add("in", "notes".into(), "notes", "wired", "declared instrument"),
        }
    }
    for (label, members) in collapse(&f.mod_in) {
        let sts: Vec<(&str, String)> = members.iter().map(|n| status_of_input(f, n)).collect();
        let mut names: Vec<&str> = sts.iter().map(|s| s.0).collect();
        names.sort();
        names.dedup();
        let note = sts.iter().find(|s| s.0 == names[0]).map(|s| s.1.clone()).unwrap_or_default();
        add("in", label, kind_of(&members[0]), &names.join("/"), &note);
    }
    for n in &f.audio_out {
        let live = f.sounds == Some(true);
        add("out", format!("audio {n}"), "audio", if live { "works" } else { "wired" }, if live { "audible in the audit" } else { "declared on the AudioBus" });
    }
    for (label, members) in collapse(&f.note_out) {
        let live = members.iter().any(|m| f.live_note_out.contains(m));
        add("out", format!("notes {label}"), "notes", if live { "works" } else { "unverified" }, if live { "notes seen in the audit" } else { "declared; the generic scenario did not make it play" });
    }
    for (label, members) in collapse(&f.mod_out) {
        let live = members.iter().filter(|m| f.live_mod_out.contains(m)).count();
        let st = if live == members.len() { "works" } else if live > 0 { "works/unverified" } else { "unverified" };
        add("out", label, kind_of(&members[0]), st, if live > 0 { "moved in the audit" } else { "declared; did not move in the generic scenario" });
    }
    for (port, present) in expectations(f) {
        if !present {
            match exempt(&f.name, port) {
                Some(why) => add("n/a", port.to_string(), "-", "n/a", why),
                None => add("n/a", port.to_string(), "-", "missing", "the Eurorack rule asks for it"),
            }
        }
    }
    v
}

pub fn markdown(all: &[Facts]) -> String {
    let mut o = String::new();
    o.push_str("# App ports\n\n");
    o.push_str("Generated by `tools/gen_app_ports.sh` (`registry::port_audit`). Do not edit by hand.\n\n");
    o.push_str("Every row is read from the manifest and then checked against the code and, where it can be driven, against behaviour:\n\n");
    o.push_str("| status | meaning |\n|---|---|\n");
    o.push_str("| works | measured: the audit drove it and saw the app respond (held note makes sound, Level 0 silences, V/Oct an octave changes pitch, Trig fires, an output moved) |\n");
    o.push_str("| wired | the code holds the port (an input's handle, a declared bus entry, the contract tests) but the generic audit has no way to drive it (an effect needs audio in, a sampler needs a loaded sample) |\n");
    o.push_str("| unverified | exists, but did not show activity in the generic scenario (a held C4, transport started, 400 UI frames); an app-specific test may cover it |\n");
    o.push_str("| declared only | listed, but nothing in the app can read it |\n");
    o.push_str("| missing | the Eurorack rule asks for it and the app has none (the registry test fails on this) |\n");
    o.push_str("| n/a | the rule would ask for it; the app deliberately has none (reason given, see `EXEMPT`) |\n\n");
    o.push_str("Units: V/Oct and CV are -1..1 on the ModBus (V/Oct: 1.0 = 5 V = 60 semitones, 0 = middle C), gates and triggers cross 0.5 up / 0.25 down, Level is a 0..1 gain. Every sound app also has `Mixer: <App> Level` (omitted). Numbered runs are collapsed.\n\n");
    let mut tot = [0usize; 6];
    let mut cats: Vec<String> = all.iter().map(|f| f.category.clone()).collect();
    cats.sort();
    cats.dedup();
    for c in &cats {
        o.push_str(&format!("## {c}\n\n"));
        let mut apps: Vec<&Facts> = all.iter().filter(|f| &f.category == c).collect();
        apps.sort_by_key(|f| f.name.to_lowercase());
        for f in apps {
            let rs: Vec<PortRow> = rows(f).into_iter().filter(|r| !(r.port.starts_with("Mixer: ") && r.port.ends_with(" Level"))).collect();
            o.push_str(&format!("### {}\n\n", f.name));
            if rs.is_empty() {
                o.push_str("No ports (a screen-only app).\n\n");
                continue;
            }
            o.push_str("| dir | port | kind | status | note |\n|---|---|---|---|---|\n");
            for r in rs {
                let i = match r.status.split('/').next().unwrap_or("") { "works" => 0, "wired" => 1, "unverified" => 2, "declared only" => 3, "missing" => 4, _ => 5 };
                tot[i] += 1;
                o.push_str(&format!("| {} | {} | {} | {} | {} |\n", r.dir, r.port.replace('|', "/"), r.kind, r.status, r.note));
            }
            o.push('\n');
        }
    }
    o.push_str(&format!("## Totals\n\n{} apps. Port rows: {} works, {} wired, {} unverified, {} declared only, {} missing, {} n/a.\n", all.len(), tot[0], tot[1], tot[2], tot[3], tot[4], tot[5]));
    o
}

// ------------------------------------------------------------------ the tests

fn shared_facts() -> &'static Vec<Facts> {
    static F: std::sync::OnceLock<Vec<Facts>> = std::sync::OnceLock::new();
    F.get_or_init(all_facts)
}

/// Inputs registered for nothing: the manifest lists them and the app drops the handle.
const DROPPED_HANDLE: &[(&str, &str)] = &[("O&C", "Mixer: O&C Level")];

#[test]
fn every_manifest_input_has_code_that_reads_it() {
    let mut bad = Vec::new();
    for f in shared_facts() {
        for n in &f.dead_in {
            if !DROPPED_HANDLE.iter().any(|(a, p)| *a == f.name && p == n) {
                bad.push(format!("{}: {n} is registered but the app keeps no handle to read it", f.name));
            }
        }
    }
    assert!(bad.is_empty(), "declared-only inputs (wire the code or take them out of the app):\n{}", bad.join("\n"));
    // The exemption stays honest: it is still true.
    for (a, p) in DROPPED_HANDLE {
        let f = shared_facts().iter().find(|f| f.name == *a).unwrap();
        assert!(f.dead_in.iter().any(|d| d == p), "{a}: {p} is no longer dropped; remove it from DROPPED_HANDLE");
    }
}

#[test]
fn the_eurorack_rule_holds_for_every_app() {
    let mut bad = Vec::new();
    for f in shared_facts() {
        for (port, present) in expectations(f) {
            match (present, exempt(&f.name, port)) {
                (false, None) => bad.push(format!("{}: has no {port} (add it, or add an EXEMPT line with the reason)", f.name)),
                (true, Some(_)) => bad.push(format!("{}: has {port} now; remove its EXEMPT line", f.name)),
                _ => {}
            }
        }
    }
    for (a, p, _) in EXEMPT {
        assert!(shared_facts().iter().any(|f| f.name == *a), "EXEMPT names {a}, which is not an installed app ({p})");
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Every jack the audit could drive responded. A jack that did not is either broken or listed here.
const NO_RESPONSE_OK: &[(&str, &str)] = &[
    ("Clouds: Trig", "an effect: it fires the granulator, which needs audio in; the audit feeds none (covered by clouds' own test)"),
    ("June-60: Level", "the VCA knob's own CV, added to the knob (kept so saved patches and learned CCs still mean the same); not a 0..1 gain jack"),

];

#[test]
fn every_jack_the_audit_could_drive_responds() {
    let mut bad = Vec::new();
    for f in shared_facts() {
        for (n, ok) in &f.responds {
            if !ok && !NO_RESPONSE_OK.iter().any(|(p, _)| p == n) {
                bad.push(format!("{n}: driving it changed nothing"));
            }
        }
    }
    assert!(bad.is_empty(), "jacks that do nothing:\n{}", bad.join("\n"));
}

/// Apps whose generic scenario cannot make them play (they need a pattern or a script); each has its own test.
const GATE_NEEDS_CONTENT: &[(&str, &str)] = &[
    ("Orca", "follows the shared clock and needs a pattern: orca::tests::its_notes_are_also_v_oct_gate_and_trig_cables"),
    ("Ledger", "follows the shared clock: ledger::tests::its_notes_are_also_v_oct_gate_and_trig_cables"),
];

/// The note CV outputs really follow the notes the app plays, on its own voices.
#[test]
fn generators_publish_their_notes_as_v_oct_gate_and_trig() {
    let mut bad = Vec::new();
    let mut checked = 0;
    for f in shared_facts() {
        let Some(gate) = f.mod_out.iter().find(|n| jack_of(n) == "Gate Out") else { continue };
        checked += 1;
        if !f.live_mod_out.contains(gate) && !GATE_NEEDS_CONTENT.iter().any(|(a, _)| *a == f.name) {
            bad.push(format!("{}: {gate} never went high while the app played notes", f.name));
        }
    }
    assert!(checked >= 7, "only {checked} apps have a Gate Out");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// `docs/APP_PORTS.md` lists every installed app; `tools/gen_app_ports.sh` rewrites it.
#[test]
fn write_app_ports_doc() {
    let text = markdown(shared_facts());
    let path = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/APP_PORTS.md"));
    if std::env::var_os("PORTAMAX_WRITE_PORTS").is_some() {
        std::fs::write(path, &text).unwrap();
    } else {
        let on_disk = std::fs::read_to_string(path).unwrap_or_default();
        let missing: Vec<_> = shared_facts().iter().filter(|f| !on_disk.contains(&format!("### {}\n", f.name))).map(|f| f.name.clone()).collect();
        assert!(missing.is_empty(), "docs/APP_PORTS.md is out of date (missing {missing:?}): run tools/gen_app_ports.sh");
    }
}

#[test]
fn print_port_audit() {
    for f in shared_facts() {
        println!("PORTAUDIT {:<16} cat={:<10} dead={:?} sounds={:?} resp={:?} liveMod={:?} liveNote={:?} expect={:?}", f.name, f.category, f.dead_in, f.sounds, f.responds, f.live_mod_out.len(), f.live_note_out.len(), expectations(f).into_iter().filter(|e| !e.1).collect::<Vec<_>>());
    }
}
