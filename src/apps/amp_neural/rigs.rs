//! Rigs: a whole setup of three scenes (A, B, C), the rig-wide settings, and the model and IR files it uses, as a
//! JSON file on the card (`amp/rigs/<name>.json`). Settings are stored by their label, so a file written by an older
//! version still loads (unknown labels are ignored, missing ones keep their default) and can be read by a person.
//! The factory rigs are built from the same structure.

use super::params::*;
use serde_json::{json, Map, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct Rig {
    pub name: String,
    pub scenes: [[i32; SCENE_PARAMS]; 3],
    pub globals: [i32; NP - SCENE_PARAMS],
    /// File names (not paths) of the model and the two IRs; empty = none.
    pub model: String,
    pub ir_a: String,
    pub ir_b: String,
    pub scene: usize,
}

pub fn defaults() -> [i32; NP] {
    std::array::from_fn(|i| DEFS[i].default)
}

impl Rig {
    pub fn new(name: &str) -> Rig {
        let d = defaults();
        let mut s = [0; SCENE_PARAMS];
        s.copy_from_slice(&d[..SCENE_PARAMS]);
        let mut g = [0; NP - SCENE_PARAMS];
        g.copy_from_slice(&d[SCENE_PARAMS..]);
        Rig { name: name.into(), scenes: [s; 3], globals: g, model: String::new(), ir_a: String::new(), ir_b: String::new(), scene: 0 }
    }

    pub fn to_json(&self) -> Value {
        let scene = |s: &[i32]| -> Value {
            let mut m = Map::new();
            for (i, v) in s.iter().enumerate() {
                m.insert(DEFS[i].label.to_string(), json!(v));
            }
            Value::Object(m)
        };
        let mut g = Map::new();
        for (k, v) in self.globals.iter().enumerate() {
            g.insert(DEFS[SCENE_PARAMS + k].label.to_string(), json!(v));
        }
        json!({
            "format": "rove-amp-rig",
            "version": 1,
            "name": self.name,
            "scene": self.scene,
            "scenes": [scene(&self.scenes[0]), scene(&self.scenes[1]), scene(&self.scenes[2])],
            "global": Value::Object(g),
            "model": self.model,
            "ir_a": self.ir_a,
            "ir_b": self.ir_b,
        })
    }

    pub fn from_json(v: &Value) -> Result<Rig, String> {
        if v.get("format").and_then(|f| f.as_str()) != Some("rove-amp-rig") {
            return Err("not a rig file".into());
        }
        let mut r = Rig::new(v.get("name").and_then(|n| n.as_str()).unwrap_or("Rig"));
        let read = |obj: &Value, out: &mut [i32], base: usize| {
            for (k, slot) in out.iter_mut().enumerate() {
                let d = &DEFS[base + k];
                if let Some(n) = obj.get(d.label).and_then(|x| x.as_i64()) {
                    *slot = (n.clamp(d.min as i64, d.max as i64)) as i32;
                }
            }
        };
        let scenes = v.get("scenes").and_then(|s| s.as_array()).ok_or("no scenes")?;
        for (k, s) in scenes.iter().take(3).enumerate() {
            read(s, &mut r.scenes[k], 0);
        }
        if let Some(g) = v.get("global") {
            read(g, &mut r.globals, SCENE_PARAMS);
        }
        let text = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").chars().filter(|c| !c.is_control()).take(120).collect::<String>();
        r.model = text("model");
        r.ir_a = text("ir_a");
        r.ir_b = text("ir_b");
        r.scene = v.get("scene").and_then(|s| s.as_u64()).unwrap_or(0).min(2) as usize;
        Ok(r)
    }

    pub fn load(path: &std::path::Path) -> Result<Rig, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("cannot read: {e}"))?;
        if bytes.len() > 256 * 1024 {
            return Err("file too large".into());
        }
        let v: Value = serde_json::from_slice(&bytes).map_err(|e| format!("not valid JSON: {e}"))?;
        Rig::from_json(&v)
    }

    pub fn save(&self, dir: &std::path::Path) -> Result<std::path::PathBuf, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create folder: {e}"))?;
        let file: String = self.name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
        let path = dir.join(format!("{}.json", file.trim()));
        let text = serde_json::to_string_pretty(&self.to_json()).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| format!("cannot write: {e}"))?;
        Ok(path)
    }
}

fn scene(base: &[(usize, i32)], tweak: &[(usize, i32)]) -> [i32; SCENE_PARAMS] {
    let mut s = Rig::new("").scenes[0];
    for (i, v) in base.iter().chain(tweak) {
        s[*i] = (*v).clamp(DEFS[*i].min, DEFS[*i].max);
    }
    s
}

fn rig(name: &str, base: &[(usize, i32)], a: &[(usize, i32)], b: &[(usize, i32)], c: &[(usize, i32)]) -> Rig {
    let mut r = Rig::new(name);
    r.scenes = [scene(base, a), scene(base, b), scene(base, c)];
    r
}

/// The rigs that ship with the app. Nothing here names a real amplifier.
pub fn factory() -> Vec<Rig> {
    vec![
        rig(
            "Clean Sparkle",
            &[(P_AMP, 0), (P_GAIN, 22), (P_BASS, 45), (P_MID, 50), (P_TREBLE, 62), (P_PRES, 55), (P_MASTER, 55), (P_CAB, 0), (P_MIC, 30), (P_REV_ON, 1), (P_REV_MIX, 20), (P_GATE, -90)],
            &[],
            &[(P_DLY_ON, 1), (P_DLY_TIME, 360), (P_DLY_FB, 32), (P_DLY_MIX, 24)],
            &[(P_BOOST_ON, 1), (P_BOOST_LVL, 40), (P_GAIN, 45), (P_DLY_ON, 1), (P_DLY_MIX, 30)],
        ),
        rig(
            "British Crunch Rhythm",
            &[(P_AMP, 1), (P_GAIN, 48), (P_BASS, 50), (P_MID, 62), (P_TREBLE, 58), (P_PRES, 52), (P_MASTER, 52), (P_CAB, 2), (P_MIC, 40), (P_GATE, -66), (P_REV_ON, 1), (P_REV_MIX, 10)],
            &[],
            &[(P_GAIN, 66), (P_MID, 66)],
            &[(P_BOOST_ON, 1), (P_BOOST_LVL, 50), (P_GAIN, 72), (P_DLY_ON, 1), (P_DLY_TIME, 420), (P_DLY_MIX, 26)],
        ),
        rig(
            "Modern Metal",
            &[(P_AMP, 2), (P_GAIN, 62), (P_BASS, 52), (P_MID, 38), (P_TREBLE, 60), (P_PRES, 58), (P_MASTER, 50), (P_CAB, 3), (P_MIC, 45), (P_GATE, -58), (P_GATE_REL, 70), (P_BOOST_ON, 1), (P_BOOST_TIGHT, 55), (P_BOOST_LVL, 30), (P_REV_ON, 0)],
            &[],
            &[(P_GAIN, 76), (P_MID, 30)],
            &[(P_GAIN, 70), (P_MID, 55), (P_DLY_ON, 1), (P_DLY_TIME, 330), (P_DLY_MIX, 28), (P_REV_ON, 1), (P_REV_MIX, 14)],
        ),
        rig(
            "Bass Drive",
            &[(P_AMP, 3), (P_GAIN, 36), (P_BASS, 56), (P_MID, 48), (P_TREBLE, 50), (P_PRES, 45), (P_MASTER, 52), (P_CAB, 4), (P_MIC, 25), (P_GATE, -90), (P_REV_ON, 0), (P_LOW_CUT, 5)],
            &[],
            &[(P_GAIN, 58)],
            &[(P_GAIN, 20), (P_TREBLE, 62)],
        ),
        {
            let mut r = rig(
                "Neural Capture",
                &[(P_AMP, 4), (P_GAIN, 50), (P_BASS, 50), (P_MID, 50), (P_TREBLE, 50), (P_PRES, 50), (P_MASTER, 50), (P_CAB, 2), (P_MIC, 35), (P_GATE, -66), (P_EQPOS, 2), (P_REV_ON, 1), (P_REV_MIX, 12)],
                &[],
                &[(P_GAIN, 62)],
                &[(P_GAIN, 62), (P_DLY_ON, 1), (P_DLY_MIX, 25)],
            );
            r.model = "ref_softclip_lstm16.nam".into();
            r
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rig_survives_a_round_trip_through_json() {
        let mut r = Rig::new("Test rig");
        r.scenes[1][P_GAIN] = 77;
        r.scenes[2][P_DLY_TIME] = 620;
        r.globals[P_REF - SCENE_PARAMS] = 442;
        r.model = "x.nam".into();
        r.ir_a = "a.wav".into();
        r.scene = 2;
        let back = Rig::from_json(&r.to_json()).unwrap();
        assert_eq!(back, r);
    }

    #[test]
    fn a_file_with_unknown_missing_or_out_of_range_entries_still_loads() {
        let v = json!({"format": "rove-amp-rig", "name": "Old", "scenes": [{"Gain": 900, "Nonsense": 3}, {}, {"Bass": -5}], "model": "a\nb"});
        let r = Rig::from_json(&v).unwrap();
        assert_eq!(r.scenes[0][P_GAIN], 100, "clamped");
        assert_eq!(r.scenes[0][P_BASS], DEFS[P_BASS].default, "missing keeps its default");
        assert_eq!(r.scenes[2][P_BASS], 0);
        assert!(!r.model.contains('\n'));
        assert!(Rig::from_json(&json!({"format": "other"})).is_err());
        assert!(Rig::from_json(&json!({"format": "rove-amp-rig"})).is_err());
    }

    #[test]
    fn rigs_are_written_and_read_back_from_a_folder() {
        let dir = std::env::temp_dir().join(format!("rove-amp-rigs-{}", std::process::id()));
        let r = factory().remove(1);
        let path = r.save(&dir).unwrap();
        assert_eq!(Rig::load(&path).unwrap(), r);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_factory_rigs_are_distinct_and_use_generic_names() {
        let f = factory();
        assert!(f.len() >= 5);
        for r in &f {
            assert!(r.scenes[0] != r.scenes[1] || r.scenes[1] != r.scenes[2], "{} has three identical scenes", r.name);
            for s in &r.scenes {
                for (i, v) in s.iter().enumerate() {
                    assert!((DEFS[i].min..=DEFS[i].max).contains(v), "{} {}", r.name, DEFS[i].label);
                }
            }
        }
    }
}
