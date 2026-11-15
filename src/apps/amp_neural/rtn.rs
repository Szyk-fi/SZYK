//! Streaming inference for RTNeural / AIDA-X style `.json` models (LSTM, GRU and Dense stacks).
//!
//! The layout is the one RTNeural's Keras/TensorFlow export writes (BSD-3, github.com/jatinchowdhury18/RTNeural),
//! which is what the AIDA-X trainer produces: `in_shape`, `layers[]` of `{type, shape, weights, activation?}` and
//! `model_data` (`skip`: the input is added to the output). Weights are `[in][out]` matrices:
//!
//! * `dense`: `[kernel (in x out), bias (out)]`
//! * `lstm`: `[kernel (in x 4H), recurrent (H x 4H), bias (4H)]`, gate columns in the order input, forget, cell, output
//! * `gru`: `[kernel (in x 3H), recurrent (H x 3H), bias (2 x 3H)]`, gate columns update, reset, candidate, with the
//!   Keras `reset_after` form: `c = tanh(Wx + b0 + r * (Uh + b1))`, `h = (1 - z) c + z h`
//!
//! Everything is allocated in `parse`; `tick` allocates and locks nothing. Parametrised models (more than one input)
//! and convolution layers are refused with a message rather than approximated.

use super::nam::{axpy, fast_sigmoid, fast_tanh};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Debug)]
enum A {
    None,
    Tanh,
    Relu,
    Sigmoid,
    Elu,
}

fn act_of(name: &str) -> Result<A, String> {
    Ok(match name {
        "" | "linear" => A::None,
        "tanh" => A::Tanh,
        "relu" => A::Relu,
        "sigmoid" => A::Sigmoid,
        "elu" => A::Elu,
        other => return Err(format!("activation {other:?} is not supported")),
    })
}

enum L {
    Dense { n_in: usize, n_out: usize, w: Vec<f32>, b: Vec<f32> },
    Lstm { n_in: usize, h: usize, w: Vec<f32>, u: Vec<f32>, b: Vec<f32>, hs: Vec<f32>, cs: Vec<f32>, g: Vec<f32> },
    Gru { n_in: usize, h: usize, w: Vec<f32>, u: Vec<f32>, b0: Vec<f32>, b1: Vec<f32>, hs: Vec<f32>, gx: Vec<f32>, gh: Vec<f32> },
    Act(A),
}

pub struct RtNet {
    layers: Vec<L>,
    acts: Vec<A>,
    skip: bool,
    a: Vec<f32>,
    b: Vec<f32>,
    pub fast: bool,
    pub macs: u64,
    pub weights: usize,
    pub kind: String,
    pub sample_rate: Option<f32>,
}

#[inline]
fn apply(a: A, v: &mut [f32], fast: bool) {
    match a {
        A::None => {}
        A::Tanh => v.iter_mut().for_each(|x| *x = if fast { fast_tanh(*x) } else { x.tanh() }),
        A::Relu => v.iter_mut().for_each(|x| *x = x.max(0.0)),
        A::Sigmoid => v.iter_mut().for_each(|x| *x = if fast { fast_sigmoid(*x) } else { 1.0 / (1.0 + (-*x).exp()) }),
        A::Elu => v.iter_mut().for_each(|x| *x = if *x > 0.0 { *x } else { x.exp() - 1.0 }),
    }
}

fn matrix(v: &Value, rows: usize, cols: usize, what: &str) -> Result<Vec<f32>, String> {
    let r = v.as_array().ok_or_else(|| format!("{what}: not a matrix"))?;
    if r.len() != rows {
        return Err(format!("{what}: expected {rows} rows, found {}", r.len()));
    }
    let mut out = Vec::with_capacity(rows * cols);
    for row in r {
        let row = row.as_array().ok_or_else(|| format!("{what}: a row is not a list"))?;
        if row.len() != cols {
            return Err(format!("{what}: expected {cols} columns, found {}", row.len()));
        }
        for x in row {
            let f = x.as_f64().ok_or_else(|| format!("{what}: not a number"))? as f32;
            if !f.is_finite() {
                return Err(format!("{what}: NaN or infinity"));
            }
            out.push(f);
        }
    }
    Ok(out)
}

fn vector(v: &Value, n: usize, what: &str) -> Result<Vec<f32>, String> {
    let r = v.as_array().ok_or_else(|| format!("{what}: not a list"))?;
    if r.len() != n {
        return Err(format!("{what}: expected {n} values, found {}", r.len()));
    }
    r.iter().map(|x| x.as_f64().map(|f| f as f32).filter(|f| f.is_finite()).ok_or_else(|| format!("{what}: not a finite number"))).collect()
}

pub fn parse(root: &Value) -> Result<RtNet, String> {
    let in_shape = root.get("in_shape").and_then(|s| s.as_array()).ok_or("not an RTNeural model: no in_shape")?;
    let n_in0 = in_shape.last().and_then(|v| v.as_u64()).ok_or("in_shape has no size")? as usize;
    if n_in0 != 1 {
        return Err(format!("models with {n_in0} inputs (dial-conditioned) are not supported; only a plain mono input"));
    }
    let layers_j = root.get("layers").and_then(|l| l.as_array()).ok_or("no layers")?;
    if layers_j.is_empty() {
        return Err("no layers".into());
    }
    let md = root.get("model_data");
    let skip = md.and_then(|m| m.get("skip")).map(|s| s.as_bool().unwrap_or_else(|| s.as_f64().unwrap_or(0.0) != 0.0)).unwrap_or(false);
    let sample_rate = md.and_then(|m| m.get("samplerate").or_else(|| m.get("sample_rate"))).and_then(|s| s.as_f64()).map(|s| s as f32);
    if let Some(o) = md.and_then(|m| m.get("output_size")).and_then(|v| v.as_u64()) {
        if o != 1 {
            return Err("only one output is supported".into());
        }
    }
    let mut layers = Vec::new();
    let mut acts = Vec::new();
    let mut cur = n_in0;
    let (mut macs, mut nweights) = (0u64, 0usize);
    let mut kinds: Vec<&str> = Vec::new();
    for l in layers_j {
        let ty = l.get("type").and_then(|t| t.as_str()).ok_or("a layer has no type")?;
        let size = l.get("shape").and_then(|s| s.as_array()).and_then(|s| s.last()).and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        let w = l.get("weights").and_then(|w| w.as_array());
        let act = act_of(l.get("activation").and_then(|a| a.as_str()).unwrap_or(""))?;
        match ty {
            "dense" | "time-distributed-dense" => {
                let w = w.ok_or("dense: no weights")?;
                if w.is_empty() || size == 0 || size > 512 {
                    return Err("dense layer dimensions out of range".into());
                }
                let k = matrix(&w[0], cur, size, "dense kernel")?;
                let b = match w.get(1) {
                    Some(b) => vector(b, size, "dense bias")?,
                    None => vec![0.0; size],
                };
                macs += (cur * size) as u64;
                nweights += k.len() + b.len();
                layers.push(L::Dense { n_in: cur, n_out: size, w: k, b });
                acts.push(act);
                cur = size;
                kinds.push("Dense");
            }
            "lstm" => {
                let w = w.ok_or("lstm: no weights")?;
                if w.len() < 3 || size == 0 || size > 256 {
                    return Err("lstm layer dimensions out of range".into());
                }
                let h = size;
                let kw = matrix(&w[0], cur, 4 * h, "lstm kernel")?;
                let uw = matrix(&w[1], h, 4 * h, "lstm recurrent kernel")?;
                let b = vector(&w[2], 4 * h, "lstm bias")?;
                macs += (4 * h * (cur + h)) as u64;
                nweights += kw.len() + uw.len() + b.len();
                layers.push(L::Lstm { n_in: cur, h, w: kw, u: uw, b, hs: vec![0.0; h], cs: vec![0.0; h], g: vec![0.0; 4 * h] });
                acts.push(A::None);
                cur = h;
                kinds.push("LSTM");
            }
            "gru" => {
                let w = w.ok_or("gru: no weights")?;
                if w.len() < 3 || size == 0 || size > 256 {
                    return Err("gru layer dimensions out of range".into());
                }
                let h = size;
                let kw = matrix(&w[0], cur, 3 * h, "gru kernel")?;
                let uw = matrix(&w[1], h, 3 * h, "gru recurrent kernel")?;
                let bb = matrix(&w[2], 2, 3 * h, "gru bias")?;
                macs += (3 * h * (cur + h)) as u64;
                nweights += kw.len() + uw.len() + bb.len();
                layers.push(L::Gru { n_in: cur, h, w: kw, u: uw, b0: bb[..3 * h].to_vec(), b1: bb[3 * h..].to_vec(), hs: vec![0.0; h], gx: vec![0.0; 3 * h], gh: vec![0.0; 3 * h] });
                acts.push(A::None);
                cur = h;
                kinds.push("GRU");
            }
            "activation" => {
                layers.push(L::Act(act));
                acts.push(A::None);
            }
            other => return Err(format!("layer type {other:?} is not supported (dense, lstm, gru and activation are)")),
        }
    }
    if cur != 1 {
        return Err(format!("the model ends with {cur} outputs, expected 1"));
    }
    let width = layers.iter().map(|l| match l {
        L::Dense { n_out, .. } => *n_out,
        L::Lstm { h, .. } | L::Gru { h, .. } => *h,
        L::Act(_) => 1,
    }).max().unwrap_or(1).max(4);
    if nweights > 8_000_000 {
        return Err("model too large for this device".into());
    }
    let mut kind = kinds.join("+");
    if kind.is_empty() {
        kind = "RTNeural".into();
    }
    Ok(RtNet { layers, acts, skip, a: vec![0.0; width], b: vec![0.0; width], fast: true, macs, weights: nweights, kind: format!("RTNeural {kind}"), sample_rate })
}

impl RtNet {
    #[cfg(test)]
    pub fn reset(&mut self) {
        for l in &mut self.layers {
            match l {
                L::Lstm { hs, cs, .. } => {
                    hs.fill(0.0);
                    cs.fill(0.0);
                }
                L::Gru { hs, .. } => hs.fill(0.0),
                _ => {}
            }
        }
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let fast = self.fast;
        let RtNet { layers, acts, a, b, skip, .. } = self;
        a[0] = x;
        let mut len = 1usize;
        for (l, act) in layers.iter_mut().zip(acts.iter()) {
            match l {
                L::Dense { n_in, n_out, w, b: bias } => {
                    b[..*n_out].copy_from_slice(bias);
                    for i in 0..*n_in {
                        axpy(&mut b[..*n_out], &w[i * *n_out..(i + 1) * *n_out], a[i]);
                    }
                    apply(*act, &mut b[..*n_out], fast);
                    len = *n_out;
                    std::mem::swap(a, b);
                }
                L::Lstm { n_in, h, w, u, b: bias, hs, cs, g } => {
                    let h = *h;
                    g.copy_from_slice(bias);
                    for i in 0..*n_in {
                        axpy(g, &w[i * 4 * h..(i + 1) * 4 * h], a[i]);
                    }
                    for j in 0..h {
                        axpy(g, &u[j * 4 * h..(j + 1) * 4 * h], hs[j]);
                    }
                    for k in 0..h {
                        let (gi, gf, gc, go) = (g[k], g[h + k], g[2 * h + k], g[3 * h + k]);
                        let sg = |v: f32| if fast { fast_sigmoid(v) } else { 1.0 / (1.0 + (-v).exp()) };
                        let th = |v: f32| if fast { fast_tanh(v) } else { v.tanh() };
                        let c = sg(gf) * cs[k] + sg(gi) * th(gc);
                        cs[k] = c;
                        hs[k] = sg(go) * th(c);
                    }
                    a[..h].copy_from_slice(hs);
                    len = h;
                }
                L::Gru { n_in, h, w, u, b0, b1, hs, gx, gh } => {
                    let h = *h;
                    gx.copy_from_slice(b0);
                    for i in 0..*n_in {
                        axpy(gx, &w[i * 3 * h..(i + 1) * 3 * h], a[i]);
                    }
                    gh.copy_from_slice(b1);
                    for j in 0..h {
                        axpy(gh, &u[j * 3 * h..(j + 1) * 3 * h], hs[j]);
                    }
                    for k in 0..h {
                        let sg = |v: f32| if fast { fast_sigmoid(v) } else { 1.0 / (1.0 + (-v).exp()) };
                        let z = sg(gx[k] + gh[k]);
                        let r = sg(gx[h + k] + gh[h + k]);
                        let c = if fast { fast_tanh(gx[2 * h + k] + r * gh[2 * h + k]) } else { (gx[2 * h + k] + r * gh[2 * h + k]).tanh() };
                        hs[k] = (1.0 - z) * c + z * hs[k];
                    }
                    a[..h].copy_from_slice(hs);
                    len = h;
                }
                L::Act(kind) => apply(*kind, &mut a[..len], fast),
            }
        }
        if *skip {
            a[0] + x
        } else {
            a[0]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::nam::tests::{floats, read_json};
    use super::*;

    fn run(n: &mut RtNet, x: &[f32]) -> Vec<f32> {
        x.iter().map(|v| n.tick(*v)).collect()
    }

    fn err(a: &[f32], b: &[f32]) -> f32 {
        a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn a_trained_keras_style_lstm_matches_torch() {
        let x = floats(&read_json("ref_input.json"));
        let r = floats(&read_json("ref_outputs.json")["lstm16"]);
        let mut n = parse(&read_json("ref_softclip_lstm16.json")).unwrap();
        n.fast = false;
        assert!(n.kind.contains("LSTM") && n.kind.contains("Dense"));
        let y = run(&mut n, &x);
        assert!(err(&y, &r) < 3e-5, "error {}", err(&y, &r));
    }

    #[test]
    fn a_trained_gru_with_a_skip_connection_matches_torch() {
        let x = floats(&read_json("ref_input.json"));
        let r = floats(&read_json("ref_outputs.json")["gru8_skip"]);
        let mut n = parse(&read_json("ref_softclip_gru8_skip.json")).unwrap();
        n.fast = false;
        let y = run(&mut n, &x);
        assert!(err(&y, &r) < 3e-5, "error {}", err(&y, &r));
        // and the skip is really in the output: without it the result differs by the input
        let mut m = read_json("ref_softclip_gru8_skip.json");
        m["model_data"]["skip"] = Value::from(0);
        let mut n2 = parse(&m).unwrap();
        n2.fast = false;
        let y2 = run(&mut n2, &x);
        let d = y.iter().zip(&y2).zip(&x).map(|((a, b), x)| ((a - b) - x).abs()).fold(0.0, f32::max);
        assert!(d < 1e-6, "skip is not input + body: {d}");
    }

    #[test]
    fn a_hand_built_dense_stack_has_known_outputs_and_bad_files_are_refused() {
        // y = relu(2x - 0.5), then * 3
        let m = serde_json::json!({"in_shape": [null, null, 1], "layers": [
            {"type": "dense", "activation": "relu", "shape": [null, null, 1], "weights": [[[2.0]], [-0.5]]},
            {"type": "dense", "activation": "", "shape": [null, null, 1], "weights": [[[3.0]], [0.0]]}]});
        let mut n = parse(&m).unwrap();
        n.fast = false;
        let y = run(&mut n, &[0.0, 0.25, 0.5, 1.0]);
        for (a, w) in y.iter().zip([0.0, 0.0, 1.5, 4.5]) {
            assert!((a - w).abs() < 1e-6, "{a} vs {w}");
        }
        let two_in = serde_json::json!({"in_shape": [null, null, 2], "layers": []});
        assert!(parse(&two_in).err().unwrap().contains("inputs"));
        let conv = serde_json::json!({"in_shape": [null, null, 1], "layers": [{"type": "conv1d", "shape": [null, null, 1], "weights": []}]});
        assert!(parse(&conv).err().unwrap().contains("not supported"));
        let mut bad = read_json("ref_softclip_lstm16.json");
        bad["layers"][0]["weights"][2] = Value::from(vec![0.0f64; 3]);
        assert!(parse(&bad).is_err());
    }

    #[test]
    fn rtneural_inference_allocates_nothing() {
        use crate::apps::studio::tests::alloc_guard;
        let mut a = parse(&read_json("ref_softclip_lstm16.json")).unwrap();
        let mut g = parse(&read_json("ref_softclip_gru8_skip.json")).unwrap();
        let n = alloc_guard::count(|| {
            let mut s = 0.0;
            for i in 0..2000 {
                s += a.tick((i as f32 * 0.04).sin() * 0.3) + g.tick((i as f32 * 0.03).sin() * 0.3);
            }
            s
        })
        .1;
        assert_eq!(n, 0);
    }
}
