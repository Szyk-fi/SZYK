//! A loaded capture model (NAM or RTNeural), its facts for the screen, and the sample-rate bridge.
//!
//! Why a custom core and not `tract` (used by the camera apps): tract runs a whole ONNX graph per call and
//! allocates per run; an amp model is a recurrent / dilated-convolution network that must be evaluated one sample
//! at a time with its state kept between calls (a block of 64 samples is 64 dependent steps), with no allocation
//! and no lock on the audio thread. A hand-written core with preallocated ring buffers does that in about a tenth
//! of the time tract needs for the same graph, and its whole cost is known up front (`macs` per sample).

use super::nam::{self, NamCore};
use super::rtn::{self, RtNet};
use std::path::Path;

pub enum Core {
    Wave(nam::WaveNet),
    Lstm(nam::Lstm),
    Rtn(RtNet),
}

#[derive(Clone, Debug, Default)]
pub struct Info {
    pub name: String,
    pub file: String,
    pub arch: String,
    pub weights: usize,
    pub macs: u64,
    pub receptive: usize,
    /// The rate the model was trained at, when the file says.
    pub rate: Option<f32>,
    pub loudness: Option<f32>,
    /// The level, in dBu, that 0 dBFS was in the capture session (NAM metadata), when the file says.
    pub input_dbu: Option<f32>,
}

pub struct Loaded {
    pub info: Info,
    core: Core,
}

/// Largest model file read (a standard WaveNet is 0.4 MB).
const MAX_FILE: u64 = 32 * 1024 * 1024;

pub fn load_file(path: &Path) -> Result<Box<Loaded>, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("cannot read: {e}"))?;
    if meta.len() > MAX_FILE {
        return Err("file too large".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read: {e}"))?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| format!("not valid JSON: {e}"))?;
    let file = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    let mut m = load_value(&v)?;
    if m.info.name.is_empty() {
        m.info.name = path.file_stem().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    }
    m.info.file = file;
    Ok(m)
}

pub fn load_value(v: &serde_json::Value) -> Result<Box<Loaded>, String> {
    let (core, info) = if v.get("architecture").is_some() {
        let (c, i) = nam::parse(v)?;
        let arch = match &c {
            NamCore::Wave(_) => format!("NAM WaveNet v{}", i.version),
            NamCore::Lstm(_) => format!("NAM LSTM v{}", i.version),
        };
        let core = match c {
            NamCore::Wave(w) => Core::Wave(w),
            NamCore::Lstm(l) => Core::Lstm(l),
        };
        (core, Info { name: i.name, file: String::new(), arch, weights: i.weights, macs: i.macs, receptive: i.receptive_field, rate: i.sample_rate, loudness: i.loudness, input_dbu: i.input_level_dbu })
    } else if v.get("layers").is_some() && v.get("in_shape").is_some() {
        let r = rtn::parse(v)?;
        let info = Info {
            name: v.get("model_data").and_then(|m| m.get("name")).and_then(|n| n.as_str()).unwrap_or("").to_string(),
            file: String::new(),
            arch: r.kind.clone(),
            weights: r.weights,
            macs: r.macs,
            receptive: 8_000,
            rate: r.sample_rate,
            loudness: None,
            input_dbu: None,
        };
        (Core::Rtn(r), info)
    } else {
        return Err("not a .nam or RTNeural/AIDA-X model".into());
    };
    let mut m = Box::new(Loaded { info, core });
    m.prewarm();
    Ok(m)
}

impl Loaded {
    /// What every NAM host does on load: run silence through the model so its state is the state of a quiet input
    /// (biases make that different from all zeros).
    fn prewarm(&mut self) {
        let n = match &self.core {
            Core::Wave(w) => w.receptive_field + 1,
            _ => 24_000,
        };
        let mut sink = 0.0;
        for _ in 0..n {
            sink += self.tick(0.0);
        }
        std::hint::black_box(sink);
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        match &mut self.core {
            Core::Wave(w) => w.tick(x),
            Core::Lstm(l) => l.tick(x),
            Core::Rtn(r) => r.tick(x),
        }
    }

    /// One block at the model's own rate. The match is hoisted out of the sample loop.
    pub fn process(&mut self, x: &[f32], y: &mut [f32]) {
        match &mut self.core {
            Core::Wave(w) => {
                for (o, i) in y.iter_mut().zip(x) {
                    *o = w.tick(*i);
                }
            }
            Core::Lstm(l) => {
                for (o, i) in y.iter_mut().zip(x) {
                    *o = l.tick(*i);
                }
            }
            Core::Rtn(r) => {
                for (o, i) in y.iter_mut().zip(x) {
                    *o = r.tick(*i);
                }
            }
        }
        for v in y.iter_mut() {
            if !v.is_finite() {
                *v = 0.0;
            }
        }
    }

    pub fn set_fast(&mut self, fast: bool) {
        match &mut self.core {
            Core::Wave(w) => w.fast = fast,
            Core::Lstm(l) => l.fast = fast,
            Core::Rtn(r) => r.fast = fast,
        }
    }

    /// Output gain that brings the capture to a common loudness, when the file records one (NAM writes the loudness
    /// of the capture for a reference input; -18 is the usual target).
    pub fn level_match_gain(&self) -> f32 {
        match self.info.loudness {
            Some(l) if l.is_finite() => 10f32.powf(((-18.0 - l) / 20.0).clamp(-0.9, 0.9)),
            _ => 1.0,
        }
    }

    /// Share of one core of the device's processor the model needs at its own rate (see `library::mcu_share`).
    pub fn share(&self) -> f32 {
        super::library::mcu_share(self.info.macs, self.info.rate.filter(|r| r.is_finite() && *r > 4000.0).unwrap_or(48_000.0))
    }

    /// Gain in dB that makes the capture see the input level it was made at (0 when the file does not say).
    pub fn input_gain_db(&self) -> f32 {
        match self.info.input_dbu {
            Some(l) if l.is_finite() => (l - super::library::DEVICE_FS_DBU).clamp(-12.0, 12.0),
            _ => 0.0,
        }
    }

    /// Samples of real input a freshly built model needs to see before its output can be trusted: its receptive field
    /// for a WaveNet, about 100 ms for the recurrent kinds (their state forgets quickly).
    pub fn warm_samples(&self) -> usize {
        match &self.core {
            Core::Wave(w) => (w.receptive_field + 1).min(16_384),
            _ => 4_800,
        }
    }

    /// Share of one core of a `clock_mhz` MCU the model needs at `rate`, counting `macs_per_cycle` multiply-adds a
    /// cycle (the Cortex-M55 with Helium sustains about 2 f32 MACs a cycle in a loop like this).
    pub fn mcu_load(&self, rate: f32, clock_mhz: f32, macs_per_cycle: f32) -> f32 {
        self.info.macs as f32 * rate / (clock_mhz * 1e6 * macs_per_cycle)
    }
}

/// Streaming cubic (Catmull-Rom) resampler for the case where the device rate and the model's training rate differ.
pub struct Resampler {
    step: f64,
    pos: f64,
    h: [f32; 4],
}

impl Resampler {
    /// `step` = input rate / output rate.
    pub fn new(step: f64) -> Self {
        Resampler { step, pos: 0.0, h: [0.0; 4] }
    }

    pub fn set_step(&mut self, step: f64) {
        self.step = step.clamp(0.1, 10.0);
    }

    /// Consumes all of `input`, writes into `out` (as many as fit), returns the count written.
    pub fn process(&mut self, input: &[f32], out: &mut [f32]) -> usize {
        let mut n = 0;
        for &x in input {
            self.h = [self.h[1], self.h[2], self.h[3], x];
            // the fractional position `pos` is measured from h[1] toward h[2]
            while self.pos < 1.0 {
                if n >= out.len() {
                    self.pos -= 1.0;
                    return n;
                }
                let t = self.pos as f32;
                let [p0, p1, p2, p3] = self.h;
                out[n] = p1 + 0.5 * t * (p2 - p0 + t * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + t * (3.0 * (p1 - p2) + p3 - p0)));
                n += 1;
                self.pos += self.step;
            }
            self.pos -= 1.0;
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::super::nam::tests::{data, floats, read_json};
    use super::*;

    #[test]
    fn files_are_recognised_by_content_and_described() {
        let a = load_file(&data("wavenet_a1_standard.nam")).unwrap();
        assert!(a.info.arch.starts_with("NAM WaveNet") && a.info.weights == 13802 && a.info.receptive == 4093, "{:?}", a.info);
        assert_eq!(a.info.file, "wavenet_a1_standard.nam");
        let b = load_file(&data("ref_softclip_lstm16.json")).unwrap();
        assert!(b.info.arch.starts_with("RTNeural"), "{:?}", b.info);
        let c = load_file(&data("ref_softclip_lstm16.nam")).unwrap();
        assert!(c.info.name.contains("soft-clip") && c.level_match_gain() > 1.0 - 1e-6);
        assert!(load_file(&data("ref_input.json")).err().unwrap().contains("not a .nam"));
        assert!(load_file(&data("missing.nam")).is_err());
    }

    #[test]
    fn a_loaded_model_blocks_equal_sample_by_sample_and_survive_hostile_input() {
        let x = floats(&read_json("ref_input.json"));
        let mut a = load_file(&data("wavenet.nam")).unwrap();
        let mut b = load_file(&data("wavenet.nam")).unwrap();
        let mut y = vec![0.0; x.len()];
        for (xc, yc) in x.chunks(64).zip(y.chunks_mut(64)) {
            a.process(xc, yc);
        }
        let z: Vec<f32> = x.iter().map(|v| b.tick(*v)).collect();
        assert_eq!(y, z);
        let mut out = [0.0f32; 4];
        a.process(&[f32::NAN, 1e30, -1e30, f32::INFINITY], &mut out);
        assert!(out.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn the_resampler_keeps_a_tone_at_its_pitch_and_round_trips() {
        let (sa, sb) = (44_100.0f64, 48_000.0f64);
        let f = 1000.0f64;
        let x: Vec<f32> = (0..8000).map(|i| (2.0 * std::f64::consts::PI * f * i as f64 / sa).sin() as f32).collect();
        let mut up = Resampler::new(sa / sb);
        let mut y = vec![0.0f32; 12000];
        let n = up.process(&x, &mut y);
        assert!((n as f64 - 8000.0 * sb / sa).abs() < 4.0, "got {n} samples");
        // zero crossings of the output give the tone's frequency in the new rate
        let mut zc = 0;
        for i in 100..n - 1 {
            if y[i] <= 0.0 && y[i + 1] > 0.0 {
                zc += 1;
            }
        }
        let hz = zc as f64 * sb / (n - 100) as f64;
        assert!((hz - f).abs() < 12.0, "tone moved to {hz} Hz");
        let mut down = Resampler::new(sb / sa);
        let mut z = vec![0.0f32; 12000];
        let m = down.process(&y[..n], &mut z);
        let k = 200;
        let err = (k..m.min(7900)).map(|i| (z[i] - x[i - 2]).abs()).fold(f32::MAX, f32::min);
        assert!(err < 0.2 && m > 7900);
    }

    #[test]
    fn the_wavenet_costs_what_the_standard_architecture_should() {
        let a = load_file(&data("wavenet_a1_standard.nam")).unwrap();
        // 13.8k MACs a sample; on a 600 MHz class MCU core at ~2 MAC/cycle that is a large share of one core.
        assert!((12_000..15_000).contains(&a.info.macs), "{}", a.info.macs);
        assert!(a.mcu_load(48_000.0, 800.0, 2.0) < 0.5 && a.mcu_load(48_000.0, 800.0, 2.0) > 0.1);
    }
}
