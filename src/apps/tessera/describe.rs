//! What a factory program is, said from the program itself: a one-word-ish character and one plain purpose line.
//! Nothing here is stored text per program: both come from the category and from the values the program sets (its amp
//! envelope, filter, modulation slots, effects, layers, arpeggiator and macro assignments), so a change to a program
//! changes its description and no program can be described as something it is not.
use super::arp::ArpP;
use super::patch::*;
use super::presets::{build, presets, CATEGORIES};

/// What a category is for, in the player's terms.
fn use_of(cat: &str) -> &'static str {
    match cat {
        "Bass" => "bass lines and low-end weight",
        "Lead" => "solo and melody lines",
        "Pad" => "sustained chords and beds",
        "Keys" => "chords and comping",
        "Pluck" => "short melodic and rhythmic lines",
        "Bells" => "bright, ringing accents",
        "Texture" => "moving background layers",
        "Rhythm" => "clocked, rhythmic patterns",
        "FX" => "risers, hits and transitions",
        "Organic" => "natural, acoustic-leaning tones",
        "Strings" => "ensemble string parts",
        "Brass" => "brass stabs and swells",
        "Organ" => "organ chords and runs",
        "Choir" => "vocal pads and choral swells",
        "Drone" => "held tones under other parts",
        "Ambient" => "slow, open atmospheres",
        "Chiptune" => "square-wave game-style parts",
        "Cinematic" => "scoring, hits and tension",
        "Experimental" => "unusual timbres to build on",
        "Soundscape" => "evolving environments",
        "Percussion" => "pitched and unpitched hits",
        "Arp" => "playing with the arpeggiator running",
        _ => "a clean starting point to build from",
    }
}

fn is_macro(src: usize) -> Option<usize> {
    (S_MACRO0..S_MACRO0 + NMACRO).contains(&src).then(|| src - S_MACRO0)
}

/// How many matrix slots (both layers) move something from a free-running modulator.
fn motion(p: &Patch) -> usize {
    p.layers.iter().filter(|l| l.active).flat_map(|l| l.slots.iter()).filter(|s| s.dst != D_NONE && s.amt.abs() > 0.08 && ((S_LFO0..S_LFO0 + NLFO).contains(&s.src) || s.src == S_KOM || s.src == S_RAND)).count()
}

/// The first destination each macro moves, by name.
fn macro_targets(p: &Patch) -> [Option<String>; NMACRO] {
    let names = dest_names();
    let mut out: [Option<String>; NMACRO] = Default::default();
    for l in p.layers.iter().filter(|l| l.active) {
        for s in l.slots.iter().filter(|s| s.dst != D_NONE && s.amt.abs() > 0.05) {
            if let Some(m) = is_macro(s.src) {
                if out[m].is_none() {
                    out[m] = names.get(s.dst).cloned();
                }
            }
        }
    }
    out
}

/// A word for the player from the first layer's amp envelope, filter and the program's movement and space.
pub fn character(p: &Patch, a: &ArpP) -> String {
    let l = &p.layers[0];
    let env = &l.env[0];
    let mut w: Vec<&str> = Vec::new();
    w.push(if env.attack < 0.12 { "snappy" } else if env.attack < 0.45 { "soft" } else { "slow" });
    let cut = l.filt[0].cutoff;
    w.push(if cut > 0.82 { "bright" } else if cut < 0.5 { "dark" } else { "warm" });
    if motion(p) >= 2 {
        w.push("moving");
    }
    let fx = p.layers.iter().filter(|l| l.active).flat_map(|l| l.fx.iter()).filter(|f| f.kind != 0).count();
    if fx >= 3 {
        w.push("spacious");
    }
    if p.layer_mode == 1 {
        w.push("layered");
    } else if p.layer_mode == 2 {
        w.push("split");
    }
    if a.mode == 1 {
        w.push("arp");
    } else if a.mode == 2 {
        w.push("sequenced");
    }
    w.join(" ")
}

/// What the sound is built from, in the panel's own words: the audible oscillator models, the first filter's model and mode,
/// and the effects in order.
fn built_from(p: &Patch) -> String {
    use super::fx::FX_NAMES;
    use super::params::{names, Names};
    let l = &p.layers[0];
    let mut osc: Vec<String> = Vec::new();
    for o in l.osc.iter().filter(|o| o.level > 0.05) {
        let n = names(Names::OscModel).get(o.model).cloned().unwrap_or_default();
        if !osc.contains(&n) {
            osc.push(n);
        }
    }
    if l.noise > 0.05 {
        osc.push("Noise".into());
    }
    let filt = names(Names::FiltModel).get(l.filt[0].model).cloned().unwrap_or_default();
    let fx: Vec<&str> = l.fx.iter().filter(|f| f.kind != 0).map(|f| FX_NAMES[f.kind.min(FX_NAMES.len() - 1)]).collect();
    let mut s = osc.join("+");
    if !filt.is_empty() {
        s.push_str(&format!(", {filt}"));
    }
    if !fx.is_empty() {
        s.push_str(&format!(", {}", fx.join("/")));
    }
    s
}

/// One plain line: what the sound is for, what it is built from, and what the first macros do.
pub fn purpose(cat: &str, p: &Patch, a: &ArpP) -> String {
    let mut s = format!("{}: {}. {}.", cat, use_of(cat), built_from(p));
    let mt = macro_targets(p);
    let parts: Vec<String> = mt.iter().enumerate().filter_map(|(i, t)| t.as_ref().map(|t| format!("M{} {}", i + 1, t.to_lowercase()))).take(2).collect();
    if !parts.is_empty() {
        s.push(' ');
        s.push_str(&parts.join(", "));
        s.push('.');
    }
    if a.mode != 0 {
        s.push_str(if a.mode == 1 { " Arp runs." } else { " Sequence runs." });
    }
    s
}

/// (character, purpose) of factory program `i`.
pub fn of(i: usize) -> (String, String) {
    let pr = build(i);
    let cat = CATEGORIES[presets()[i.min(presets().len() - 1)].cat];
    (character(&pr.patch, &pr.arp), purpose(cat, &pr.patch, &pr.arp))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_program_has_a_character_and_a_purpose_that_agree_with_its_category() {
        let mut distinct = std::collections::HashSet::new();
        for i in 0..presets().len() {
            let (c, p) = of(i);
            let cat = CATEGORIES[presets()[i].cat];
            assert!(!c.is_empty() && p.starts_with(cat) && p.len() < 170, "{i}: {c} / {p}");
            distinct.insert(p);
        }
        assert!(distinct.len() > presets().len() / 3, "purposes must differ by what the programs do, not just by category");
    }

    #[test]
    fn a_program_with_an_arpeggiator_is_described_as_one() {
        let i = (0..presets().len()).find(|&i| build(i).arp.mode == 1).expect("some program runs the arp");
        assert!(of(i).0.contains("arp") && of(i).1.contains("Arp runs"));
    }
}
