//! Patch Guide: checks a patch map for mistakes a beginner is likely to make and says what is wrong in plain words.
//!
//! One pure function, [`check`]: it reads the patch (boxes, audio / notes / mod cables, `mixer_cut`) and the installed
//! app manifests, and returns findings. It never touches the audio thread and holds no state. Measured on a desktop:
//! about 0.5 ms for a stress map of 64 boxes and 512 cables (a real patch is under 20 boxes); expect several
//! milliseconds on the device in that worst case. Call it after an edit, on the UI thread, never once per frame.
//!
//! What it knows about an app comes from the manifest (`audio_outputs`, `audio_in`, `notes_in`, `note_outputs`,
//! `mod_outputs`) plus a role: the built-in table below, else the category default. (Request pending with Max: an
//! optional `role = "filter"` manifest line, so a third-party cartridge can say what it is; see the Work log.)
//!
//! The rules were built and tuned off-device (see claude/rove-patch-guide-patchmap.md in the project): the five
//! factory patches produce no errors or warnings, and each rule fires on a deliberately broken variant.

// Nothing in the patch map calls `check` yet (wiring it in is the next step), so silence dead-code until it does.
#![allow(dead_code)]

use crate::manifest::AppManifest;
use crate::patch::{Link, Patch};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Worth knowing, not wrong. Show only when the player asks.
    Tip,
    /// Probably not what was meant.
    Warn,
    /// The cable or box cannot work as patched.
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rule {
    MissingApp,
    NoSuchPort,
    AudioToNoInput,
    NotesNoSource,
    NotesNoInput,
    Inaudible,
    EffectNoInput,
    UnusedOutput,
    StackOver8,
    DuplicateCable,
    SelfCable,
    DryClosed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub rule: Rule,
    pub severity: Severity,
    /// The boxes involved (to mark them on the map).
    pub boxes: Vec<String>,
    /// Plain-words explanation for a beginner.
    pub message: String,
}

/// Most mod sources one dial can take (see PATCH_MANUAL section 3).
pub const MAX_MOD_SOURCES_PER_DIAL: usize = 8;

/// Roles of installed apps that the category alone would get wrong. Checked by hand against what each app is.
const BUILTIN_ROLES: &[(&str, &str)] = &[
    ("Analog Drums", "drum"), ("Mouth Drums", "drum"), ("Chop", "sampler"), ("Slicer", "sampler"), ("SoundFont", "sampler"),
    ("Starlab", "synth voice"), ("Keyboard", "controller"), ("Chordsmith", "sequencer"), ("Theremin", "synth voice"),
    ("Vector Filter", "filter"), ("Ripples", "filter"), ("Blades", "filter"), ("Shelves", "equalizer"),
    ("Natural Gate", "dynamics"), ("Streams", "dynamics"), ("Neural Amp", "distortion"), ("Pedalboard", "effect"),
    ("Master", "master mixer"), ("Umbra", "effect"), ("Looper", "effect"), ("Beads", "effect"), ("Clouds", "effect"),
    ("Warps", "effect"), ("Vocoder", "effect"), ("Singularity", "effect"), ("Marbles", "random"), ("Chance", "random"),
    ("Turing Machine", "sequencer"), ("Tides", "low-frequency oscillator"), ("Tides 1", "low-frequency oscillator"),
    ("Pam's Workout", "clock generator"), ("Tempo", "master clock"), ("ADSR", "envelope generator"),
    ("Scale Snap", "quantizer"), ("CV Out", "audio io"), ("CV Tools", "utility"), ("O&C", "utility"), ("Pads", "controller"),
    ("Veils", "vca"), ("Blinds", "vca"), ("Shades", "mixer"), ("Ears", "envelope generator"), ("Frames", "function generator"),
    ("Kinks", "logic"), ("Links", "multiple"), ("Peaks", "function generator"), ("Stages", "function generator"),
    ("Yarns", "midi"), ("Scope", "display"), ("Retro", "synth voice"), ("Tuner", "utility"), ("Studio", "sampler"),
    ("Projects", "other"), ("Arc", "controller"), ("Arc Knobs", "controller"), ("Grid", "controller"),
];

/// The role of an installed app: the built-in table, else the category default.
pub fn role_of(m: &AppManifest) -> String {
    if let Some((_, r)) = BUILTIN_ROLES.iter().find(|(n, _)| *n == m.name) {
        return (*r).to_string();
    }
    match m.category.as_str() {
        "instrument" => "synth voice",
        "effect" => "effect",
        "sequencer" => "sequencer",
        "library" => "sampler",
        "cv" | "ai" => "controller",
        "system" => "other",
        _ => "utility",
    }
    .to_string()
}

fn is_sound_role(r: &str) -> bool {
    matches!(r, "synth voice" | "drum" | "sampler")
}
fn is_processor_role(r: &str) -> bool {
    matches!(r, "effect" | "filter" | "dynamics" | "equalizer" | "distortion")
}
fn unused_output_what(r: &str) -> Option<&'static str> {
    Some(match r {
        "sequencer" => "notes or a pattern",
        "random" => "random values",
        "clock generator" => "a clock",
        "low-frequency oscillator" => "a modulation wave",
        "envelope generator" => "an envelope",
        "function generator" => "a modulation shape",
        _ => return None,
    })
}

fn norm(s: &str) -> String {
    s.to_lowercase().replace(['\u{2013}', ' '], "")
}

fn finding(rule: Rule, severity: Severity, boxes: &[&str], message: String) -> Finding {
    Finding { rule, severity, boxes: boxes.iter().map(|s| s.to_string()).collect(), message }
}

/// Checks `patch` against the installed `apps`. Findings are ordered worst first, then by box name.
pub fn check(patch: &Patch, apps: &[AppManifest]) -> Vec<Finding> {
    let by_name: HashMap<&str, &AppManifest> = apps.iter().map(|m| (m.name.as_str(), m)).collect();
    let mut out: Vec<Finding> = Vec::new();

    // The installed app behind each box (a copy such as "Peaks 3" is the app it copies).
    let mut manifest_of: HashMap<&str, Option<&AppManifest>> = HashMap::new();
    for b in &patch.boxes {
        let base = b.copy_of.as_deref().unwrap_or(&b.app);
        manifest_of.insert(b.app.as_str(), by_name.get(base).copied().or_else(|| by_name.get(b.app.as_str()).copied()));
    }
    let role_of_box = |name: &str| -> Option<String> { manifest_of.get(name).copied().flatten().map(role_of) };

    for b in &patch.boxes {
        if manifest_of.get(b.app.as_str()).copied().flatten().is_none() {
            out.push(finding(
                Rule::MissingApp,
                Severity::Error,
                &[&b.app],
                format!("{} isn't installed, so its cables do nothing until you install it.", b.app),
            ));
        }
    }

    let mut audio_out: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut audio_in: HashSet<&str> = HashSet::new();
    let mut sends_something: HashSet<String> = HashSet::new();
    let mut seen: HashMap<(u8, String, String), usize> = HashMap::new();
    let mut mod_sources: HashMap<&str, HashSet<&str>> = HashMap::new();

    for l in &patch.links {
        match l {
            Link::Audio { from, to, .. } => {
                *seen.entry((0, from.clone(), to.clone())).or_default() += 1;
                audio_out.entry(from.as_str()).or_default().push(to.as_str());
                audio_in.insert(to.as_str());
                sends_something.insert(from.clone());
                if from == to {
                    out.push(finding(Rule::SelfCable, Severity::Warn, &[from], format!("{from} is patched into itself.")));
                }
                if let Some(m) = manifest_of.get(to.as_str()).copied().flatten() {
                    if !m.audio_in && m.audio_in_ports.is_empty() {
                        out.push(finding(
                            Rule::AudioToNoInput,
                            Severity::Error,
                            &[from, to],
                            format!("{to} has no audio input, so the audio from {from} goes nowhere."),
                        ));
                    }
                }
            }
            Link::Notes { from, to } => {
                *seen.entry((1, from.clone(), to.clone())).or_default() += 1;
                sends_something.insert(from.clone());
                if let Some(m) = manifest_of.get(from.as_str()).copied().flatten() {
                    if m.note_outputs.is_empty() {
                        out.push(finding(
                            Rule::NotesNoSource,
                            Severity::Error,
                            &[from],
                            format!("{from} doesn't send notes, so this cable carries nothing."),
                        ));
                    }
                }
                if let Some(m) = manifest_of.get(to.as_str()).copied().flatten() {
                    if !m.notes_in {
                        out.push(finding(
                            Rule::NotesNoInput,
                            Severity::Error,
                            &[from, to],
                            format!("{to} doesn't take notes, so nothing plays from this cable."),
                        ));
                    }
                }
            }
            Link::Mod { source, target, .. } => {
                *seen.entry((2, source.clone(), target.clone())).or_default() += 1;
                let owner = l.from_app();
                sends_something.insert(owner.clone());
                mod_sources.entry(target.as_str()).or_default().insert(source.as_str());
                if let Some(m) = manifest_of.get(owner.as_str()).copied().flatten() {
                    // Only judge a port when the app lists its outputs; an empty list means "not declared".
                    if !m.mod_outputs.is_empty() {
                        let port = norm(crate::modbus::split_name(source).1);
                        let known = m.mod_outputs.iter().any(|o| norm(crate::modbus::split_name(o).1) == port);
                        if !known {
                            out.push(finding(
                                Rule::NoSuchPort,
                                Severity::Error,
                                &[&owner],
                                format!("{} has no output called '{}'. The cable can't work; reconnect it.", owner, crate::modbus::split_name(source).1),
                            ));
                        }
                    }
                }
            }
        }
    }

    for ((kind, a, b), n) in &seen {
        if *n > 1 {
            let what = if *kind == 2 { "the same dial".to_string() } else { b.clone() };
            out.push(finding(
                Rule::DuplicateCable,
                Severity::Warn,
                &[a],
                format!("There are {n} identical cables from {a} to {what}."),
            ));
        }
    }
    for (target, srcs) in &mod_sources {
        if srcs.len() > MAX_MOD_SOURCES_PER_DIAL {
            out.push(finding(
                Rule::StackOver8,
                Severity::Error,
                &[crate::patch::owner_of(target).as_str()],
                format!("{target} has {} modulation sources; a dial takes at most {MAX_MOD_SOURCES_PER_DIAL}.", srcs.len()),
            ));
        }
    }

    // A source with no cable out reaches the Mixer unless it was cut; a source with audio cables out is an insert
    // (its dry send is closed) and is heard only if something it feeds is heard.
    let cut: HashSet<&str> = patch.mixer_cut.iter().map(|s| s.as_str()).collect();
    let mut memo: HashMap<&str, bool> = HashMap::new();
    fn audible<'a>(
        b: &'a str,
        audio_out: &HashMap<&'a str, Vec<&'a str>>,
        cut: &HashSet<&str>,
        memo: &mut HashMap<&'a str, bool>,
        stack: &mut Vec<&'a str>,
    ) -> bool {
        if let Some(r) = memo.get(b) {
            return *r;
        }
        if stack.contains(&b) {
            return false;
        }
        stack.push(b);
        let r = match audio_out.get(b) {
            None => !cut.contains(b),
            Some(outs) if outs.is_empty() => !cut.contains(b),
            Some(outs) => outs.iter().any(|t| audible(t, audio_out, cut, memo, stack)),
        };
        stack.pop();
        memo.insert(b, r);
        r
    }

    for b in &patch.boxes {
        let name = b.app.as_str();
        let (Some(m), Some(role)) = (manifest_of.get(name).copied().flatten(), role_of_box(name)) else { continue };
        if is_sound_role(&role) && !m.audio_outputs.is_empty() {
            if !audible(name, &audio_out, &cut, &mut memo, &mut Vec::new()) {
                out.push(finding(
                    Rule::Inaudible,
                    Severity::Error,
                    &[name],
                    format!("{name} makes sound but you can't hear it: it isn't sent to the mixer and no cable leads it to something that is."),
                ));
            } else if let Some(first) = audio_out.get(name).and_then(|o| o.first()) {
                if !cut.contains(name) {
                    out.push(finding(
                        Rule::DryClosed,
                        Severity::Tip,
                        &[name, first],
                        format!("{name} is patched into {first}, so you hear {first}, not {name} on its own. To hear {name} dry as well, use SEND TO MIXER on its output."),
                    ));
                }
            }
        }
        if is_processor_role(&role) && (m.audio_in || !m.audio_in_ports.is_empty()) && !audio_in.contains(name) {
            out.push(finding(
                Rule::EffectNoInput,
                Severity::Warn,
                &[name],
                format!("{name} is an effect with nothing patched into its audio input, so it has nothing to process."),
            ));
        }
        if let Some(what) = unused_output_what(&role) {
            // An app with audio of its own that reaches the Mixer is doing its job with no cables (Anemone, Ledger and Orca
            // play their own voices; Tides can be heard as an oscillator), and the master clock drives everything with none.
            let plays_itself = !m.audio_outputs.is_empty() && audible(name, &audio_out, &cut, &mut memo, &mut Vec::new());
            if !sends_something.contains(name) && !plays_itself {
                out.push(finding(
                    Rule::UnusedOutput,
                    Severity::Warn,
                    &[name],
                    format!("{name} makes {what} but nothing uses it. Patch it somewhere or remove the box."),
                ));
            }
        }
    }

    out.sort_by(|a, b| b.severity.cmp(&a.severity).then_with(|| a.boxes.cmp(&b.boxes)).then_with(|| a.message.cmp(&b.message)));
    out
}

/// The worst severity among the findings that involve `box_name`, for the dot drawn on that box.
pub fn worst_for_box(findings: &[Finding], box_name: &str) -> Option<Severity> {
    findings.iter().filter(|f| f.boxes.iter().any(|b| b == box_name)).map(|f| f.severity).max()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::Patch;
    use std::path::PathBuf;

    fn repo() -> PathBuf {
        PathBuf::from(std::env::var("PG_REPO").unwrap_or_else(|_| env!("CARGO_MANIFEST_DIR").to_string()))
    }
    fn apps() -> Vec<AppManifest> {
        crate::manifest::discover_all(&[repo().join("apps").as_path()])
    }
    fn load(name: &str) -> Patch {
        let p = repo().join("assets/factory_patches").join(name);
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    }
    fn rules(f: &[Finding]) -> HashSet<Rule> {
        f.iter().map(|x| x.rule).collect()
    }
    fn audio(from: &str, to: &str) -> Link {
        Link::Audio { from: from.into(), to: to.into(), port: 0, out: 0 }
    }
    fn modl(source: &str, target: &str) -> Link {
        Link::Mod { source: source.into(), target: target.into(), depth: 0.5, lane: 1, invert: false }
    }

    #[test]
    fn factory_patches_have_no_errors_or_warnings() {
        let a = apps();
        assert!(a.len() > 90, "expected the installed apps, found {}", a.len());
        for f in ["acid-line", "beat-factory", "drift-cathedral", "garden", "orchestra-shredder"] {
            let found = check(&load(&format!("{f}.json")), &a);
            let bad: Vec<_> = found.iter().filter(|x| x.severity >= Severity::Warn).collect();
            assert!(bad.is_empty(), "{f}: {bad:?}");
        }
    }

    #[test]
    fn each_rule_fires_on_its_fault() {
        let a = apps();
        let base = || load("acid-line.json");
        let fires = |p: Patch, rule: Rule| {
            let f = check(&p, &a);
            assert!(rules(&f).contains(&rule), "{rule:?} did not fire; got {f:?}");
        };
        let mut p = base();
        p.links.push(audio("Braids 2", "Turing Machine"));
        fires(p, Rule::AudioToNoInput);
        let mut p = base();
        p.links.push(Link::Notes { from: "Turing Machine".into(), to: "Warps 2".into() });
        fires(p, Rule::NotesNoInput);
        let mut p = base();
        p.links.push(Link::Notes { from: "Clouds 3".into(), to: "Braids 2".into() });
        fires(p, Rule::NotesNoSource);
        let mut p = base();
        p.links.push(modl("Chance: Q 9", "Braids 2: Timbre"));
        fires(p, Rule::NoSuchPort);
        let mut p = base();
        p.boxes.push(crate::patch::PBox { app: "Ghost Synth".into(), x: 0.0, y: 0.0, copy_of: None, params: vec![] });
        fires(p, Rule::MissingApp);
        let mut p = base();
        p.mixer_cut.push("Clouds 3".into());
        fires(p, Rule::Inaudible);
        let mut p = base();
        p.links.retain(|l| !matches!(l, Link::Audio { to, .. } if to == "Clouds 3"));
        fires(p, Rule::EffectNoInput);
        let mut p = base();
        p.links.retain(|l| l.from_app() != "Turing Machine");
        fires(p, Rule::UnusedOutput);
        let mut p = base();
        let dup = p.links[1].clone();
        p.links.push(dup);
        fires(p, Rule::DuplicateCable);
        let mut p = base();
        p.links.push(audio("Clouds 3", "Clouds 3"));
        fires(p, Rule::SelfCable);
        let mut p = base();
        for i in 0..9 {
            p.links.push(modl(&format!("Src{i}: X"), "Braids 2: Timbre"));
        }
        fires(p, Rule::StackOver8);
        let p = base();
        fires(p, Rule::DryClosed);
    }

    #[test]
    fn standalone_apps_are_not_flagged_as_unused() {
        let a = apps();
        let mut p = Patch { name: "alone".into(), boxes: vec![], links: vec![], pads_cut: false, mixer_cut: vec![], path: None, uid: 0 };
        for n in ["Tempo", "Master", "Anemone", "Ledger", "Orca", "Retro", "Studio", "Plaits"] {
            p.boxes.push(crate::patch::PBox { app: n.into(), x: 0.0, y: 0.0, copy_of: None, params: vec![] });
        }
        let bad: Vec<_> = check(&p, &a).into_iter().filter(|f| f.severity >= Severity::Warn).collect();
        assert!(bad.is_empty(), "{bad:?}");
        // The same sequencer is flagged once it is cut from the Mixer and sends nothing.
        p.mixer_cut.push("Ledger".into());
        assert!(check(&p, &a).iter().any(|f| f.rule == Rule::UnusedOutput && f.boxes == ["Ledger"]));
    }

    #[test]
    fn roles_cover_every_installed_app() {
        for m in apps() {
            assert!(!role_of(&m).is_empty(), "{} has no role", m.name);
        }
        let known: HashSet<String> = apps().iter().map(|m| m.name.clone()).collect();
        for (n, _) in BUILTIN_ROLES {
            assert!(known.contains(*n), "BUILTIN_ROLES names '{n}', which is not an installed app");
        }
    }

    #[test]
    fn worst_severity_marks_the_box() {
        let a = apps();
        let mut p = load("acid-line.json");
        p.mixer_cut.push("Clouds 3".into());
        let f = check(&p, &a);
        // Cutting the last effect from the Mixer silences the instrument that feeds the chain, so that is the box marked.
        assert_eq!(worst_for_box(&f, "Braids 2"), Some(Severity::Error));
        assert_eq!(worst_for_box(&f, "Chance"), None);
    }
}
