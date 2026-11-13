//! Performance scenes: eight stored snapshots of the whole instrument (both layers' models and patches, the arpeggiator,
//! the pattern, the effects). A scene is recalled at once or morphed into over a number of bars: controls that glide
//! do, controls that cannot (a model, a choice, a step) switch at the half-way point.

use super::params::*;

#[derive(Clone, Debug)]
pub struct Scene {
    pub vals: Vec<f32>,
    pub used: bool,
}

pub struct Scenes {
    pub s: Vec<Scene>,
}

/// Controls a scene does not hold: which scene is current and how it is entered.
pub fn in_scene(i: usize) -> bool {
    i != SC_CUR && i != SC_MORPH
}

impl Scenes {
    pub fn new() -> Self {
        let init: Vec<f32> = defs().iter().map(|d| d.def).collect();
        Scenes { s: (0..SCENES).map(|_| Scene { vals: init.clone(), used: false }).collect() }
    }

    pub fn store(&mut self, i: usize, vals: &[f32]) {
        if i < SCENES && vals.len() == N_PARAMS {
            self.s[i].vals.clear();
            self.s[i].vals.extend_from_slice(vals);
            self.s[i].used = true;
        }
    }

    pub fn get(&self, i: usize) -> Option<&Scene> {
        self.s.get(i).filter(|s| s.used)
    }

    pub fn to_json(&self) -> String {
        let v: Vec<serde_json::Value> = self.s.iter().map(|s| serde_json::json!({ "used": s.used, "vals": s.vals })).collect();
        serde_json::Value::Array(v).to_string()
    }

    /// Loads what `to_json` wrote; anything malformed leaves the scenes as they are.
    pub fn from_json(&mut self, text: &str) -> bool {
        let Ok(serde_json::Value::Array(a)) = serde_json::from_str::<serde_json::Value>(text) else { return false };
        let mut loaded = Vec::new();
        for e in a.iter().take(SCENES) {
            let used = e["used"].as_bool().unwrap_or(false);
            let vals: Vec<f32> = e["vals"].as_array().map(|v| v.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect()).unwrap_or_default();
            if vals.len() != N_PARAMS || vals.iter().any(|x| !x.is_finite() || !(0.0..=1.0).contains(x)) {
                return false;
            }
            loaded.push(Scene { vals, used });
        }
        for (i, s) in loaded.into_iter().enumerate() {
            self.s[i] = s;
        }
        true
    }
}

/// The state `t` (0..1) of the way from `from` to `to`, written into `out`.
pub fn blend(from: &[f32], to: &[f32], t: f32, out: &mut [f32]) {
    let t = t.clamp(0.0, 1.0);
    let model = |v: &[f32], g: usize| pick_of(N_MODELS, v[g]);
    let ma = [model(from, G_MODEL_A), model(from, G_MODEL_B)];
    let mb = [model(to, G_MODEL_A), model(to, G_MODEL_B)];
    for i in 0..out.len().min(from.len()).min(to.len()) {
        if !in_scene(i) {
            out[i] = from[i];
            continue;
        }
        let layer = if i >= PANEL_B { Some(1) } else if i >= PANEL_A { Some(0) } else { None };
        let switch = match layer {
            Some(l) => ma[l] != mb[l] || discrete(i, ma),
            None => discrete(i, ma),
        };
        out[i] = if switch {
            if t >= 0.5 { to[i] } else { from[i] }
        } else {
            if t >= 1.0 { to[i] } else { from[i] + (to[i] - from[i]) * t }
        };
    }
}

/// How far a morph advances in `secs` at `bpm` when it lasts `bars` bars of four beats.
pub fn morph_step(secs: f32, bpm: f32, bars: f32) -> f32 {
    if bars <= 0.0 {
        return 1.0;
    }
    secs * bpm / 60.0 / (bars * 4.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init() -> Vec<f32> {
        defs().iter().map(|d| d.def).collect()
    }

    #[test]
    fn a_scene_round_trips_through_json_and_rejects_damage() {
        let mut s = Scenes::new();
        let mut v = init();
        v[G_MASTER] = 0.37;
        v[PAT_NOTE + 3] = 0.5;
        s.store(2, &v);
        let text = s.to_json();
        let mut t = Scenes::new();
        assert!(t.from_json(&text));
        assert!(t.get(2).is_some() && t.get(0).is_none());
        assert_eq!(t.get(2).unwrap().vals, v);
        assert!(!Scenes::new().from_json("[{\"used\":true,\"vals\":[0.5]}]"));
        assert!(!Scenes::new().from_json("garbage"));
    }

    #[test]
    fn morph_glides_continuous_controls_and_switches_discrete_ones_at_half() {
        let a = init();
        let mut b = init();
        b[G_MASTER] = 0.1;
        b[A_MODE] = pick_norm(ARP_MODES.len(), 3);
        b[PAT_NOTE] = 0.9;
        let mut out = init();
        blend(&a, &b, 0.5, &mut out);
        assert!((out[G_MASTER] - (a[G_MASTER] + 0.1) * 0.5).abs() < 1e-6);
        assert_eq!(out[A_MODE], b[A_MODE]);
        blend(&a, &b, 0.49, &mut out);
        assert_eq!(out[A_MODE], a[A_MODE]);
        assert_eq!(out[PAT_NOTE], a[PAT_NOTE]);
        blend(&a, &b, 1.0, &mut out);
        assert_eq!(out[G_MASTER], 0.1);
    }

    #[test]
    fn panels_of_different_models_switch_instead_of_gliding() {
        let a = init();
        let mut b = init();
        b[G_MODEL_A] = pick_norm(N_MODELS, 4);
        b[PANEL_A + 2] = 0.9;
        let mut out = init();
        blend(&a, &b, 0.3, &mut out);
        assert_eq!(out[PANEL_A + 2], a[PANEL_A + 2]);
        blend(&a, &b, 0.7, &mut out);
        assert_eq!(out[PANEL_A + 2], 0.9);
        assert_eq!(out[G_MODEL_A], b[G_MODEL_A]);
    }

    #[test]
    fn morph_time_follows_the_tempo() {
        // two bars at 120 bpm last 4 seconds
        assert!((morph_step(1.0, 120.0, 2.0) - 0.25).abs() < 1e-6);
        assert_eq!(morph_step(0.01, 120.0, 0.0), 1.0);
    }
}
