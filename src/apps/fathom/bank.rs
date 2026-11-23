//! The factory bank: the sixteen scenes a fresh app holds, and the presets of `assets/presets/fathom.json` (starting
//! points: each sets a few settings over the bank's `init`, which is every setting at its default).
//!
//! The file is written from this table (`PORTAMAX_WRITE_PRESETS=1 cargo test ... fathom::bank`), and a test fails when
//! the file and the table differ, so there is one place to edit.

use super::model::*;

/// The scene slots of a fresh app: DAWN, STORM, ABYSS, EBB and four more ambient arcs, then empty ones to fill.
pub fn slots() -> Vec<Scene> {
    initial_slots()
}

pub struct Preset {
    pub name: &'static str,
    pub category: &'static str,
    pub character: &'static str,
    pub purpose: &'static str,
    pub vals: Vec<(usize, i32)>,
}

fn v(voice: usize, k: usize, x: i32) -> (usize, i32) {
    (vp(voice, k), x)
}

pub fn presets() -> Vec<Preset> {
    let mut out = Vec::new();
    let scene = |name, character, purpose, slot: i32, len: i32, extra: Vec<(usize, i32)>| {
        let mut vals = vec![(G_SCENE, slot), (G_RUNS, 1), (G_LEN, len)];
        vals.extend(extra);
        Preset { name, category: "Scenes", character, purpose, vals }
    };
    out.push(scene("Dawn", "rising", "Thirty minutes: light and density come up, a wash at the middle, a breath near the end.", 0, 30, vec![(G_MODE, 1), (G_KEY, 7), (G_DECAY, 30), (G_SHIMMER, 40)]));
    out.push(scene("Storm", "dark", "Twenty-four minutes: the weather climbs to a squall at about seventy percent, with two hits.", 1, 24, vec![(G_MODE, 2), (G_KEY, 9), (G_DECAY, 45), (G_SIZE, 90), (G_WBED, 100)]));
    out.push(scene("Abyss", "deep", "Forty minutes: depth rises to the end while the light falls. The default scene.", 2, 40, vec![]));
    out.push(scene("Ebb", "fading", "Twenty minutes of an arc that empties out: the weather, light and density all go down.", 3, 20, vec![(G_MODE, 3), (G_DECAY, 60), (G_SWELL, 10)]));
    out.push(scene("Vigil", "still", "Ten minutes held almost level, one breath in the middle. For falling asleep to.", 4, 10, vec![(G_VOICES, 3), (G_MODE, 6), (G_DECAY, 50)]));
    out.push(scene("Thaw", "bright", "Thirty minutes from frozen to open: a hall that grows, then a wash.", 5, 30, vec![(G_MODE, 9), (G_KEY, 5), (G_SHIMMER, 60)]));
    out.push(scene("Hollow", "empty", "Thirty minutes in a very large, nearly empty room, one hit at the middle.", 6, 30, vec![(G_SIZE, 140), (G_DECAY, 90), (G_VOICES, 3), (G_RMIX, 70)]));
    out.push(scene("Solstice", "slow turn", "Forty minutes that change mode twice and breathe once.", 7, 40, vec![(G_KEY, 2)]));
    let p = |name, category, character, purpose, vals: Vec<(usize, i32)>| Preset { name, category, character, purpose, vals };
    out.push(p(
        "Airports",
        "Starting points",
        "plain",
        "Three loops of 23.5, 25.875 and 29.9375 seconds with no drift: they line up again after 27 days.",
        vec![(G_VOICES, 3), (G_RUNS, 0), (G_LDRIFT, 0), (G_DRIFT, 10), (G_KEY, 8), (G_MODE, 1), (G_WEATHER, 10), (G_DECAY, 25), v(0, V_LEN, 47_000), v(1, V_LEN, 51_750), v(2, V_LEN, 59_875), v(0, V_SOURCE, 2), v(1, V_SOURCE, 2), v(2, V_SOURCE, 3)],
    ));
    out.push(p(
        "Glass Room",
        "Starting points",
        "glassy",
        "Four short loops of piano and synth into a small bright room: clear notes, little tail.",
        vec![(G_VOICES, 4), (G_RUNS, 0), (G_MODE, 6), (G_SIZE, 50), (G_DECAY, 9), (G_DAMP, 15), (G_RMIX, 30), (G_EMIX, 20), (G_SHIMMER, 15), v(0, V_SOURCE, 3), v(1, V_SOURCE, 0), v(2, V_SOURCE, 3), v(3, V_SOURCE, 0)],
    ));
    out.push(p(
        "Frozen Cathedral",
        "Starting points",
        "huge",
        "Choir and bowed loops into a hall that is held: the tail never falls, the notes come and go in it.",
        vec![(G_VOICES, 4), (G_RUNS, 0), (G_FREEZE, 1), (G_DECAY, 100), (G_TAIL, 2), (G_SIZE, 120), (G_SHIMMER, 50), (G_RMIX, 65), (G_MODE, 3), v(0, V_SOURCE, 2), v(1, V_SOURCE, 1), v(2, V_SOURCE, 2), v(3, V_SOURCE, 1)],
    ));
    out.push(p(
        "Slow Tide",
        "Starting points",
        "warm",
        "The tape at half speed, an octave down, with the phrases drawn again on every pass.",
        vec![(G_SPEED, 50), (G_RUNS, 0), (G_WEATHER, 40), (G_DECAY, 60), (G_ECROSS, 15), v(0, V_PASS, 1), v(1, V_PASS, 1), v(2, V_PASS, 1), v(0, V_SHIFT, 2), v(1, V_SHIFT, 2), v(2, V_SHIFT, 2)],
    ));
    out.push(p(
        "Night Garden",
        "Starting points",
        "dark",
        "Lydian, sparse, with a long dark tail: two voices a minute apart in length.",
        vec![(G_VOICES, 3), (G_RUNS, 0), (G_MODE, 9), (G_KEY, 3), (G_DAMP, 60), (G_WEATHER, 15), (G_DECAY, 55), v(0, V_REST, 60), v(1, V_REST, 60), v(2, V_REST, 60)],
    ));
    out.push(p(
        "Hand Weather",
        "Starting points",
        "playable",
        "Both hands at full strength over a medium room: the left opens the space, the right brightens it.",
        vec![(G_RUNS, 0), (G_LHAND, 100), (G_RHAND, 100), (G_SLEW, 100), (G_DECAY, 40), (G_RMIX, 40)],
    ));
    out.push(p(
        "Long Take",
        "Starting points",
        "plain",
        "Records the master to the card when you start a take: forty minutes of Abyss, then it fades.",
        vec![(G_SCENE, 2), (G_RUNS, 1), (G_TAKE, 1), (G_END, 0)],
    ));
    out
}

fn norm(i: usize, raw: i32) -> f64 {
    let d = &DEFS[i];
    ((raw.clamp(d.min, d.max) - d.min) as f64 / (d.max - d.min).max(1) as f64 * 1e6).round() / 1e6
}

/// The bank as JSON text.
pub fn json() -> String {
    let mut s = String::from("{\n  \"app\": \"fathom\",\n  \"categories\": [\n    \"Scenes\",\n    \"Starting points\"\n  ],\n  \"init\": {\n");
    let init: Vec<String> = (0..NP).filter(|i| *i != G_LEVEL).map(|i| format!("    \"{}\": {}", DEFS[i].label, num(norm(i, DEFS[i].default)))).collect();
    s.push_str(&init.join(",\n"));
    s.push_str("\n  },\n  \"presets\": [\n");
    let ps: Vec<String> = presets()
        .iter()
        .map(|p| {
            let vals: Vec<String> = p.vals.iter().map(|(i, r)| format!("        \"{}\": {}", DEFS[*i].label, num(norm(*i, *r)))).collect();
            format!(
                "    {{\n      \"category\": \"{}\",\n      \"character\": \"{}\",\n      \"name\": \"{}\",\n      \"purpose\": \"{}\",\n      \"values\": {{\n{}\n      }}\n    }}",
                p.category,
                p.character,
                p.name,
                p.purpose,
                vals.join(",\n")
            )
        })
        .collect();
    s.push_str(&ps.join(",\n"));
    s.push_str("\n  ]\n}\n");
    s
}

fn num(x: f64) -> String {
    let t = format!("{x:.6}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t.is_empty() || t == "-0" {
        "0.0".to_string()
    } else if t.contains('.') {
        t.to_string()
    } else {
        format!("{t}.0")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_what_the_table_says() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/presets/fathom.json");
        let want = json();
        if std::env::var("PORTAMAX_WRITE_PRESETS").is_ok() {
            std::fs::write(path, &want).unwrap();
        }
        let have = std::fs::read_to_string(path).unwrap();
        assert_eq!(have, want, "assets/presets/fathom.json is out of date: run with PORTAMAX_WRITE_PRESETS=1");
    }

    #[test]
    fn the_bank_parses_and_every_label_is_a_setting() {
        let b = crate::presets::bank::Bank::parse(&json()).unwrap();
        assert!(b.presets.len() >= 12, "four arcs and at least four more starting points: {}", b.presets.len());
        let labels: std::collections::HashSet<&str> = DEFS.iter().map(|d| d.label).collect();
        for k in b.init.iter().map(|(k, _)| k) {
            assert!(labels.contains(k.as_str()), "{k} is not a setting");
        }
        for p in &b.presets {
            for k in p.values.iter().map(|(k, _)| k) {
                assert!(labels.contains(k.as_str()), "{}: {k} is not a setting", p.name);
            }
        }
        assert_eq!(b.init.len(), NP - 1, "the init holds every setting but the level");
    }

    #[test]
    fn a_preset_that_names_a_length_keeps_it_on_the_grid() {
        for p in presets() {
            for (i, r) in &p.vals {
                if *i >= G_COUNT && (*i - G_COUNT) % V_COUNT == V_LEN {
                    assert_eq!(r % GRID_UNITS, 0, "{}: a loop length is on the 1/16 s grid", p.name);
                }
            }
        }
    }
}
