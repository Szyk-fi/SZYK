//! Streaming inference for Neural Amp Modeler (`.nam`) captures: the WaveNet and LSTM architectures.
//!
//! The format (MIT-licensed, github.com/sdatkinson/NeuralAmpModelerCore) is a JSON file: `architecture`,
//! `config`, a flat `weights` list, optional `sample_rate` and `metadata`. This is a clean-room Rust core written
//! from that published layout, not a port of the C++ code:
//!
//! * WaveNet: layer arrays of dilated causal convolutions. Per array a 1x1 "rechannel" (no bias), then per layer
//!   a dilated convolution with bias, an input mix-in of the condition (the guitar sample itself), the
//!   activation (optionally gated: `act(top) * sigmoid(bottom)`), a 1x1 with bias for the residual path, and a
//!   head accumulation of the activated signal; after the layers a 1x1 head with optional bias. The weights of
//!   a convolution are stored `[out][in][tap]`, tap 0 being the oldest. The last weight of the file is the head
//!   scale. The weight count is checked exactly, so a layout mistake can never load silently.
//! * LSTM: `W` is `[4*hidden][input+hidden]` row-major in the gate order input, forget, cell, output, then the
//!   bias, the initial hidden and cell state, and (after the last layer) the linear head and its bias.
//!
//! Everything the audio thread touches is allocated in `parse`. `tick` allocates and locks nothing. The weights
//! are re-laid out so that every inner loop is an `axpy` over the output channels: no reductions, so the compiler
//! vectorises it without fast-math.
//!
//! Not supported (reported as an error, never faked): ConvNet, Linear, slimmable containers, FiLM, grouped
//! convolutions, a separate condition network, per-layer kernel sizes (the newer A2 format).

use serde_json::Value;

/// NAM's rational tanh approximation (the plugin's "fast tanh"), accurate to about 2e-4 over the useful range.
#[inline(always)]
pub fn fast_tanh(x: f32) -> f32 {
    let ax = x.abs();
    let x2 = x * x;
    x * (2.455_507_5 + 2.455_507_5 * ax + (0.893_229_85 + 0.821_226_7 * ax) * x2) / (2.445_066_3 + (2.445_066_3 + x2) * (x + 0.814_642_73 * x * ax).abs())
}

#[inline(always)]
pub fn fast_sigmoid(x: f32) -> f32 {
    0.5 * (fast_tanh(x * 0.5) + 1.0)
}

#[inline(always)]
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Tanh,
    ReLU,
    LeakyReLU(f32),
    Sigmoid,
    Hardtanh,
    SiLU,
    Softsign,
}

impl Act {
    pub fn parse(v: &Value) -> Result<Act, String> {
        let (name, slope) = match v {
            Value::String(s) => (s.as_str(), None),
            Value::Object(o) => (o.get("type").and_then(|t| t.as_str()).unwrap_or(""), o.get("negative_slope").and_then(|s| s.as_f64())),
            _ => ("", None),
        };
        Ok(match name {
            "Tanh" | "Fasttanh" => Act::Tanh,
            "ReLU" => Act::ReLU,
            "LeakyReLU" => Act::LeakyReLU(slope.unwrap_or(0.01) as f32),
            "Sigmoid" => Act::Sigmoid,
            "Hardtanh" => Act::Hardtanh,
            "SiLU" => Act::SiLU,
            "Softsign" => Act::Softsign,
            other => return Err(format!("activation {other:?} is not supported")),
        })
    }

    #[inline]
    pub fn apply(self, z: &mut [f32], fast: bool) {
        match self {
            Act::Tanh if fast => z.iter_mut().for_each(|v| *v = fast_tanh(*v)),
            Act::Tanh => z.iter_mut().for_each(|v| *v = v.tanh()),
            Act::ReLU => z.iter_mut().for_each(|v| *v = v.max(0.0)),
            Act::LeakyReLU(s) => z.iter_mut().for_each(|v| *v = if *v > 0.0 { *v } else { *v * s }),
            Act::Sigmoid if fast => z.iter_mut().for_each(|v| *v = fast_sigmoid(*v)),
            Act::Sigmoid => z.iter_mut().for_each(|v| *v = sigmoid(*v)),
            Act::Hardtanh => z.iter_mut().for_each(|v| *v = v.clamp(-1.0, 1.0)),
            Act::SiLU => z.iter_mut().for_each(|v| *v = *v * sigmoid(*v)),
            Act::Softsign => z.iter_mut().for_each(|v| *v = *v / (1.0 + v.abs())),
        }
    }
}

/// `y += w * a`, the one kernel everything is built from.
#[inline(always)]
pub fn axpy(y: &mut [f32], w: &[f32], a: f32) {
    for (yi, wi) in y.iter_mut().zip(w) {
        *yi += *wi * a;
    }
}

struct Taker<'a> {
    w: &'a [f32],
    at: usize,
}

impl<'a> Taker<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [f32], String> {
        if self.at + n > self.w.len() {
            return Err(format!("the file has {} weights but the architecture needs more", self.w.len()));
        }
        let s = &self.w[self.at..self.at + n];
        self.at += n;
        Ok(s)
    }
}

/// Row-major `[rows][cols]` into column layout `[cols][rows]`, so that `y[rows] += col * x[c]` is contiguous.
pub fn to_columns(m: &[f32], rows: usize, cols: usize) -> Vec<f32> {
    let mut out = vec![0.0; m.len()];
    for r in 0..rows {
        for c in 0..cols {
            out[c * rows + r] = m[r * cols + c];
        }
    }
    out
}

struct Layer {
    dil: usize,
    /// `[tap][in][out]`: `conv[(tap * ch + in) * zc + out]`.
    conv: Vec<f32>,
    conv_b: Vec<f32>,
    /// `[cond][zc]`
    mix: Vec<f32>,
    /// `[in][out]` of the 1x1 residual path
    w1: Vec<f32>,
    b1: Vec<f32>,
    ring: Vec<f32>,
    mask: usize,
    pos: usize,
}

struct Array {
    in_size: usize,
    ch: usize,
    zc: usize,
    k: usize,
    head_size: usize,
    gated: bool,
    act: Act,
    rechannel: Vec<f32>,
    layers: Vec<Layer>,
    head_w: Vec<f32>,
    head_b: Vec<f32>,
    r: Vec<f32>,
    z: Vec<f32>,
    head_acc: Vec<f32>,
    head_out: Vec<f32>,
}

impl Array {
    #[inline]
    fn step(&mut self, input: &[f32], cond: f32, head_in: Option<&[f32]>, fast: bool) {
        let Array { in_size, ch, zc, k, gated, act, rechannel, layers, head_w, head_b, r, z, head_acc, head_out, .. } = self;
        let (ch, zc, k) = (*ch, *zc, *k);
        r.fill(0.0);
        for i in 0..*in_size {
            axpy(r, &rechannel[i * ch..(i + 1) * ch], input[i]);
        }
        match head_in {
            Some(h) => head_acc.copy_from_slice(h),
            None => head_acc.fill(0.0),
        }
        for l in layers.iter_mut() {
            l.pos = (l.pos + 1) & l.mask;
            l.ring[l.pos * ch..(l.pos + 1) * ch].copy_from_slice(r);
            z.copy_from_slice(&l.conv_b);
            axpy(z, &l.mix[..zc], cond);
            for tap in 0..k {
                let off = (k - 1 - tap) * l.dil;
                let idx = l.pos.wrapping_sub(off) & l.mask;
                let hist = &l.ring[idx * ch..(idx + 1) * ch];
                for i in 0..ch {
                    axpy(z, &l.conv[(tap * ch + i) * zc..(tap * ch + i + 1) * zc], hist[i]);
                }
            }
            if *gated {
                let (a, b) = z.split_at_mut(ch);
                act.apply(a, fast);
                Act::Sigmoid.apply(b, fast);
                for (x, g) in a.iter_mut().zip(b.iter()) {
                    *x *= *g;
                }
            } else {
                act.apply(z, fast);
            }
            for (h, v) in head_acc.iter_mut().zip(z.iter()) {
                *h += *v;
            }
            for (ri, b) in r.iter_mut().zip(&l.b1) {
                *ri += *b;
            }
            for i in 0..ch {
                axpy(r, &l.w1[i * ch..(i + 1) * ch], z[i]);
            }
        }
        head_out.copy_from_slice(head_b);
        let hs = head_out.len();
        for c in 0..ch {
            axpy(head_out, &head_w[c * hs..(c + 1) * hs], head_acc[c]);
        }
    }
}

pub struct WaveNet {
    arrays: Vec<Array>,
    head_scale: f32,
    pub fast: bool,
    carry_r: Vec<f32>,
    carry_head: Vec<f32>,
    pub receptive_field: usize,
    pub macs: u64,
}

impl WaveNet {
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let n = self.arrays.len();
        let fast = self.fast;
        for i in 0..n {
            let (done, rest) = self.arrays.split_at_mut(i);
            let a = &mut rest[0];
            if i == 0 {
                a.step(&[x], x, None, fast);
            } else {
                let prev = &done[i - 1];
                self.carry_r[..prev.ch].copy_from_slice(&prev.r);
                self.carry_head[..prev.head_size].copy_from_slice(&prev.head_out);
                a.step(&self.carry_r[..prev.ch], x, Some(&self.carry_head[..prev.head_size]), fast);
            }
        }
        let last = &self.arrays[n - 1];
        last.head_out[0] * self.head_scale
    }

    #[cfg(test)]
    pub fn reset(&mut self) {
        for a in &mut self.arrays {
            for l in &mut a.layers {
                l.ring.fill(0.0);
                l.pos = 0;
            }
        }
    }
}

struct LstmLayer {
    i: usize,
    h: usize,
    /// `[(i+h)][4h]`
    w: Vec<f32>,
    b: Vec<f32>,
    h0: Vec<f32>,
    c0: Vec<f32>,
    hs: Vec<f32>,
    cs: Vec<f32>,
    gates: Vec<f32>,
}

pub struct Lstm {
    layers: Vec<LstmLayer>,
    head_w: Vec<f32>,
    head_b: f32,
    pub fast: bool,
    pub macs: u64,
}

impl Lstm {
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let fast = self.fast;
        let input: [f32; 1] = [x];
        let n = self.layers.len();
        for li in 0..n {
            let (before, rest) = self.layers.split_at_mut(li);
            let l = &mut rest[0];
            let inp: &[f32] = if li == 0 { &input } else { &before[li - 1].hs };
            let h = l.h;
            l.gates.copy_from_slice(&l.b);
            for j in 0..l.i {
                axpy(&mut l.gates, &l.w[j * 4 * h..(j + 1) * 4 * h], inp[j]);
            }
            for j in 0..h {
                axpy(&mut l.gates, &l.w[(l.i + j) * 4 * h..(l.i + j + 1) * 4 * h], l.hs[j]);
            }
            for u in 0..h {
                let (gi, gf, gg, go) = (l.gates[u], l.gates[h + u], l.gates[2 * h + u], l.gates[3 * h + u]);
                let (si, sf, so, tg) = if fast { (fast_sigmoid(gi), fast_sigmoid(gf), fast_sigmoid(go), fast_tanh(gg)) } else { (sigmoid(gi), sigmoid(gf), sigmoid(go), gg.tanh()) };
                let c = sf * l.cs[u] + si * tg;
                l.cs[u] = c;
                l.hs[u] = so * if fast { fast_tanh(c) } else { c.tanh() };
            }
        }
        let last = &self.layers[n - 1];
        let mut y = self.head_b;
        for (w, h) in self.head_w.iter().zip(&last.hs) {
            y += *w * *h;
        }
        y
    }

    #[cfg(test)]
    pub fn reset(&mut self) {
        for l in &mut self.layers {
            l.hs.copy_from_slice(&l.h0);
            l.cs.copy_from_slice(&l.c0);
        }
    }
}

pub enum NamCore {
    Wave(WaveNet),
    Lstm(Lstm),
}

pub struct NamMeta {
    pub name: String,
    pub architecture: String,
    pub version: String,
    pub sample_rate: Option<f32>,
    pub loudness: Option<f32>,
    pub input_level_dbu: Option<f32>,
    pub output_level_dbu: Option<f32>,
    pub weights: usize,
    pub receptive_field: usize,
    pub macs: u64,
}

fn num(v: &Value, key: &str) -> Result<usize, String> {
    v.get(key).and_then(|x| x.as_u64()).map(|x| x as usize).ok_or_else(|| format!("config is missing {key}"))
}

pub fn parse(root: &Value) -> Result<(NamCore, NamMeta), String> {
    let arch = root.get("architecture").and_then(|a| a.as_str()).ok_or("not a .nam file: no architecture")?.to_string();
    let cfg = root.get("config").ok_or("not a .nam file: no config")?;
    let weights: Vec<f32> = root
        .get("weights")
        .and_then(|w| w.as_array())
        .ok_or("no weights")?
        .iter()
        .map(|v| v.as_f64().map(|f| f as f32).ok_or("a weight is not a number"))
        .collect::<Result<_, _>>()?;
    if weights.iter().any(|w| !w.is_finite()) {
        return Err("the weights contain NaN or infinity".into());
    }
    if weights.len() > 8_000_000 {
        return Err("model too large for this device".into());
    }
    let meta = root.get("metadata");
    let mf = |k: &str| meta.and_then(|m| m.get(k)).and_then(|v| v.as_f64()).map(|v| v as f32);
    let mut info = NamMeta {
        name: meta.and_then(|m| m.get("name")).and_then(|n| n.as_str()).unwrap_or("").to_string(),
        architecture: arch.clone(),
        version: root.get("version").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        sample_rate: root.get("sample_rate").and_then(|v| v.as_f64()).map(|v| v as f32),
        loudness: mf("loudness"),
        input_level_dbu: mf("input_level_dbu"),
        output_level_dbu: mf("output_level_dbu"),
        weights: weights.len(),
        receptive_field: 1,
        macs: 0,
    };
    let core = match arch.as_str() {
        "WaveNet" => {
            let w = parse_wavenet(cfg, &weights)?;
            info.receptive_field = w.receptive_field;
            info.macs = w.macs;
            NamCore::Wave(w)
        }
        "LSTM" => {
            let l = parse_lstm(cfg, &weights)?;
            info.macs = l.macs;
            info.receptive_field = 24_000;
            NamCore::Lstm(l)
        }
        other => return Err(format!("architecture {other} is not supported (WaveNet and LSTM are)")),
    };
    Ok((core, info))
}

fn parse_wavenet(cfg: &Value, weights: &[f32]) -> Result<WaveNet, String> {
    if cfg.get("condition_dsp").map(|c| !c.is_null()).unwrap_or(false) {
        return Err("WaveNet with a condition network is not supported".into());
    }
    if cfg.get("head").map(|h| !h.is_null()).unwrap_or(false) {
        return Err("WaveNet with a post-stack head is not supported".into());
    }
    let layers_cfg = cfg.get("layers").and_then(|l| l.as_array()).ok_or("WaveNet config has no layers")?;
    if layers_cfg.is_empty() {
        return Err("WaveNet has no layers".into());
    }
    let mut t = Taker { w: weights, at: 0 };
    let mut arrays: Vec<Array> = Vec::new();
    let mut macs = 0u64;
    let mut rf = 1usize;
    let mut prev_head: Option<usize> = None;
    let mut prev_ch: Option<usize> = None;
    for lc in layers_cfg {
        for key in ["groups_input", "groups_input_mixin", "head1x1", "conv_pre_film", "conv_post_film", "input_mixin_pre_film", "input_mixin_post_film", "activation_pre_film", "activation_post_film", "layer1x1_post_film", "head1x1_post_film", "kernel_sizes", "slimmable"] {
            if lc.get(key).map(|v| !v.is_null() && v != &Value::Bool(false) && v != &Value::from(1)).unwrap_or(false) {
                if key == "head1x1" && lc[key].get("active") == Some(&Value::Bool(false)) {
                    continue;
                }
                return Err(format!("WaveNet feature {key:?} (newer model format) is not supported"));
            }
        }
        if lc.get("layer1x1").map(|l| l.get("active") == Some(&Value::Bool(false))).unwrap_or(false) {
            return Err("WaveNet without the residual 1x1 is not supported".into());
        }
        if lc.get("bottleneck").and_then(|b| b.as_u64()).map(|b| b as usize != num(lc, "channels").unwrap_or(0)).unwrap_or(false) {
            return Err("WaveNet bottleneck is not supported".into());
        }
        let ch = num(lc, "channels")?;
        let in_size = num(lc, "input_size")?;
        let cond = num(lc, "condition_size")?;
        let k = num(lc, "kernel_size")?;
        let head_size = match lc.get("head").filter(|h| !h.is_null()) {
            Some(_) => return Err("nested head is not supported".into()),
            None => num(lc, "head_size")?,
        };
        let head_bias = lc.get("head_bias").and_then(|b| b.as_bool()).unwrap_or(false);
        let gated = match lc.get("gating_mode").and_then(|g| g.as_str()) {
            Some("gated") => true,
            Some("none") | None => lc.get("gated").and_then(|g| g.as_bool()).unwrap_or(false),
            Some(other) => return Err(format!("gating mode {other:?} is not supported")),
        };
        let act = Act::parse(lc.get("activation").ok_or("layer has no activation")?)?;
        let dils: Vec<usize> = lc.get("dilations").and_then(|d| d.as_array()).ok_or("layer has no dilations")?.iter().map(|d| d.as_u64().unwrap_or(0) as usize).collect();
        if cond != 1 {
            return Err(format!("condition size {cond} is not supported (a plain guitar input has 1)"));
        }
        if ch == 0 || ch > 64 || k == 0 || k > 16 || head_size == 0 || head_size > 64 || dils.is_empty() || dils.iter().any(|d| *d == 0 || *d > 8192) {
            return Err("WaveNet dimensions out of range".into());
        }
        if let Some(p) = prev_ch {
            if in_size != p {
                return Err("layer array input size does not match the previous array".into());
            }
        } else if in_size != 1 {
            return Err("the first layer array must take one input".into());
        }
        if let Some(p) = prev_head {
            if ch != p {
                return Err("layer array channels do not match the previous head size".into());
            }
        }
        let zc = if gated { 2 * ch } else { ch };
        let rech = to_columns(t.take(ch * in_size)?, ch, in_size);
        macs += (ch * in_size) as u64;
        let mut layers = Vec::new();
        for &dil in &dils {
            let cw = t.take(zc * ch * k)?;
            // file order [out][in][tap] -> [tap][in][out]
            let mut conv = vec![0.0; cw.len()];
            for o in 0..zc {
                for i in 0..ch {
                    for tap in 0..k {
                        conv[(tap * ch + i) * zc + o] = cw[(o * ch + i) * k + tap];
                    }
                }
            }
            let conv_b = t.take(zc)?.to_vec();
            let mix = to_columns(t.take(zc * cond)?, zc, cond);
            let w1 = to_columns(t.take(ch * ch)?, ch, ch);
            let b1 = t.take(ch)?.to_vec();
            let hist = (k - 1) * dil + 1;
            let size = hist.next_power_of_two().max(2);
            layers.push(Layer { dil, conv, conv_b, mix, w1, b1, ring: vec![0.0; size * ch], mask: size - 1, pos: 0 });
            macs += (zc * ch * k + zc * cond + ch * ch) as u64;
            rf += (k - 1) * dil;
        }
        let head_w = to_columns(t.take(head_size * ch)?, head_size, ch);
        let head_b = if head_bias { t.take(head_size)?.to_vec() } else { vec![0.0; head_size] };
        macs += (head_size * ch) as u64;
        arrays.push(Array {
            in_size,
            ch,
            zc,
            k,
            head_size,
            gated,
            act,
            rechannel: rech,
            layers,
            head_w,
            head_b,
            r: vec![0.0; ch],
            z: vec![0.0; zc],
            head_acc: vec![0.0; ch],
            head_out: vec![0.0; head_size],
        });
        prev_head = Some(head_size);
        prev_ch = Some(ch);
    }
    let head_scale = t.take(1)?[0];
    if t.at != weights.len() {
        return Err(format!("weight count mismatch: the file has {} weights, the architecture uses {}", weights.len(), t.at));
    }
    if arrays.last().map(|a| a.head_size) != Some(1) {
        return Err("the last layer array must have a head size of 1".into());
    }
    let max_ch = arrays.iter().map(|a| a.ch.max(a.head_size)).max().unwrap_or(1);
    Ok(WaveNet { arrays, head_scale, fast: true, carry_r: vec![0.0; max_ch], carry_head: vec![0.0; max_ch], receptive_field: rf, macs })
}

fn parse_lstm(cfg: &Value, weights: &[f32]) -> Result<Lstm, String> {
    let input_size = num(cfg, "input_size")?;
    let hidden = num(cfg, "hidden_size")?;
    let nl = num(cfg, "num_layers")?;
    let in_ch = cfg.get("in_channels").and_then(|v| v.as_u64()).unwrap_or(1);
    let out_ch = cfg.get("out_channels").and_then(|v| v.as_u64()).unwrap_or(1);
    if input_size != 1 || in_ch != 1 || out_ch != 1 {
        return Err("only mono LSTM models (one input, one output) are supported".into());
    }
    if hidden == 0 || hidden > 256 || nl == 0 || nl > 8 {
        return Err("LSTM dimensions out of range".into());
    }
    let mut t = Taker { w: weights, at: 0 };
    let mut layers = Vec::new();
    let mut macs = 0u64;
    for li in 0..nl {
        let i = if li == 0 { input_size } else { hidden };
        let w = t.take(4 * hidden * (i + hidden))?;
        let wc = to_columns(w, 4 * hidden, i + hidden);
        let b = t.take(4 * hidden)?.to_vec();
        let h0 = t.take(hidden)?.to_vec();
        let c0 = t.take(hidden)?.to_vec();
        macs += (4 * hidden * (i + hidden)) as u64;
        layers.push(LstmLayer { i, h: hidden, w: wc, b, hs: h0.clone(), cs: c0.clone(), h0, c0, gates: vec![0.0; 4 * hidden] });
    }
    let head_w = t.take(hidden)?.to_vec();
    let head_b = t.take(1)?[0];
    if t.at != weights.len() {
        return Err(format!("weight count mismatch: the file has {} weights, the architecture uses {}", weights.len(), t.at));
    }
    macs += hidden as u64;
    Ok(Lstm { layers, head_w, head_b, fast: true, macs })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn data(name: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/amp").join(name)
    }

    pub fn read_json(name: &str) -> Value {
        serde_json::from_slice(&std::fs::read(data(name)).unwrap_or_else(|e| panic!("{name}: {e}"))).unwrap()
    }

    pub fn floats(v: &Value) -> Vec<f32> {
        v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect()
    }

    pub fn run(core: &mut NamCore, x: &[f32]) -> Vec<f32> {
        x.iter()
            .map(|s| match core {
                NamCore::Wave(w) => w.tick(*s),
                NamCore::Lstm(l) => l.tick(*s),
            })
            .collect()
    }

    pub fn prewarm(core: &mut NamCore, n: usize) {
        for _ in 0..n {
            match core {
                NamCore::Wave(w) => {
                    w.tick(0.0);
                }
                NamCore::Lstm(l) => {
                    l.tick(0.0);
                }
            }
        }
    }

    fn max_err(a: &[f32], b: &[f32]) -> f32 {
        a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max)
    }

    fn with_exact(core: &mut NamCore) {
        match core {
            NamCore::Wave(w) => w.fast = false,
            NamCore::Lstm(l) => l.fast = false,
        }
    }

    #[test]
    fn the_official_example_wavenets_match_an_independent_numpy_implementation() {
        let input = floats(&read_json("ref_input.json"));
        let refs = read_json("ref_outputs.json");
        for (file, key) in [("wavenet.nam", "wavenet"), ("wavenet_a1_standard.nam", "wavenet_a1_standard")] {
            let (mut core, info) = parse(&read_json(file)).unwrap();
            with_exact(&mut core);
            prewarm(&mut core, info.receptive_field);
            let y = run(&mut core, &input);
            let r = floats(&refs[key]);
            let e = max_err(&y, &r);
            assert!(e < 2e-5, "{file}: max error {e} against the reference");
            let rms = (r.iter().map(|v| v * v).sum::<f32>() / r.len() as f32).sqrt();
            assert!(rms > 0.01, "{file}: the reference is silent, the test would prove nothing");
        }
    }

    #[test]
    fn the_nam_example_lstm_matches_torch_cell_semantics() {
        let input = floats(&read_json("ref_input.json"));
        let r = floats(&read_json("ref_outputs.json")["example_lstm"]);
        let (mut core, _) = parse(&read_json("lstm.nam")).unwrap();
        with_exact(&mut core);
        let y = run(&mut core, &input);
        assert!(max_err(&y, &r) < 2e-5, "error {}", max_err(&y, &r));
    }

    #[test]
    fn a_trained_lstm_in_nam_format_matches_torch_and_is_nonlinear() {
        let input = floats(&read_json("ref_input.json"));
        let r = floats(&read_json("ref_outputs.json")["lstm16"]);
        let (mut core, info) = parse(&read_json("ref_softclip_lstm16.nam")).unwrap();
        assert_eq!(info.architecture, "LSTM");
        with_exact(&mut core);
        let y = run(&mut core, &input);
        assert!(max_err(&y, &r) < 3e-5, "error {}", max_err(&y, &r));
        let quiet: Vec<f32> = (0..2000).map(|i| 0.02 * (i as f32 * 0.07).sin()).collect();
        let loud: Vec<f32> = quiet.iter().map(|v| v * 40.0).collect();
        let mut c1 = parse(&read_json("ref_softclip_lstm16.nam")).unwrap().0;
        let q = run(&mut c1, &quiet);
        let mut c2 = parse(&read_json("ref_softclip_lstm16.nam")).unwrap().0;
        let l = run(&mut c2, &loud);
        let rms = |v: &[f32]| (v[500..].iter().map(|x| x * x).sum::<f32>() / (v.len() - 500) as f32).sqrt();
        assert!(rms(&l) / rms(&q) < 40.0 * 0.5, "output grows {}x for a 40x input: not compressing", rms(&l) / rms(&q));
    }

    #[test]
    fn fast_tanh_stays_close_to_the_exact_model() {
        let input = floats(&read_json("ref_input.json"));
        let (mut a, info) = parse(&read_json("wavenet_a1_standard.nam")).unwrap();
        let (mut b, _) = parse(&read_json("wavenet_a1_standard.nam")).unwrap();
        with_exact(&mut a);
        prewarm(&mut a, info.receptive_field);
        prewarm(&mut b, info.receptive_field);
        let (ya, yb) = (run(&mut a, &input), run(&mut b, &input));
        assert!(max_err(&ya, &yb) < 0.02 * ya.iter().fold(0.0f32, |m, v| m.max(v.abs())), "fast tanh drifted by {}", max_err(&ya, &yb));
    }

    #[test]
    fn a_bad_weight_count_or_an_unsupported_architecture_is_refused_with_a_reason() {
        let mut m = read_json("wavenet.nam");
        m["weights"].as_array_mut().unwrap().pop();
        assert!(parse(&m).err().unwrap().contains("weights"));
        let mut m = read_json("wavenet.nam");
        m["weights"].as_array_mut().unwrap().push(Value::from(0.5));
        assert!(parse(&m).err().unwrap().contains("mismatch"));
        let mut m = read_json("wavenet.nam");
        m["architecture"] = Value::from("ConvNet");
        assert!(parse(&m).err().unwrap().contains("not supported"));
        assert!(parse(&Value::Null).is_err());
    }

    #[test]
    fn a_hand_built_one_layer_wavenet_has_known_outputs() {
        // One array, one layer, channel 1, kernel 2, dilation 1, Hardtanh inside its linear range.
        // rechannel 2.0; conv taps [oldest 0.5, newest 0.25], bias 0.1; mixin 0.0; 1x1 weight 0, bias 0;
        // head weight 1.0 (no head bias); head_scale 1.0.
        let cfg = serde_json::json!({"layers": [{"input_size": 1, "condition_size": 1, "head_size": 1, "channels": 1, "kernel_size": 2, "dilations": [1], "activation": "Hardtanh", "gated": false, "head_bias": false}], "head": null, "head_scale": 1.0});
        let w = vec![2.0, 0.5, 0.25, 0.1, 0.0, 0.0, 0.0, 1.0, 1.0];
        let root = serde_json::json!({"architecture": "WaveNet", "config": cfg, "weights": w, "version": "0.5.4"});
        let (mut core, info) = parse(&root).unwrap();
        assert_eq!(info.weights, 9);
        with_exact(&mut core);
        let x = [0.1f32, 0.2, -0.1, 0.0];
        let y = run(&mut core, &x);
        let r = [0.2f32, 0.4, -0.2, 0.0];
        let want = [0.25 * r[0] + 0.1, 0.5 * r[0] + 0.25 * r[1] + 0.1, 0.5 * r[1] + 0.25 * r[2] + 0.1, 0.5 * r[2] + 0.25 * r[3] + 0.1];
        for (a, b) in y.iter().zip(want) {
            assert!((a - b).abs() < 1e-6, "{a} vs {b}");
        }
    }

    #[test]
    fn the_audio_path_of_a_model_allocates_nothing() {
        use crate::apps::studio::tests::alloc_guard;
        let (mut core, _) = parse(&read_json("wavenet_a1_standard.nam")).unwrap();
        let (mut l, _) = parse(&read_json("ref_softclip_lstm16.nam")).unwrap();
        let n = alloc_guard::count(|| {
            let mut s = 0.0;
            for i in 0..2000 {
                let x = (i as f32 * 0.05).sin() * 0.3;
                if let NamCore::Wave(w) = &mut core {
                    s += w.tick(x);
                }
                if let NamCore::Lstm(m) = &mut l {
                    s += m.tick(x);
                }
            }
            s
        })
        .1;
        assert_eq!(n, 0, "the model allocated {n} times");
    }
}
