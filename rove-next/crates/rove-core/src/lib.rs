//! Shared validated parameter contract and virtual device target.

/// Fixed ROVE BB simulator target. These are design limits, not measured speed.
pub mod device {
    pub const SOC: &str = "RK3588S2";
    pub const ARCH: &str = "aarch64";
    pub const PERFORMANCE_CORES: u32 = 4;
    pub const EFFICIENCY_CORES: u32 = 4;
    pub const PERFORMANCE_MAX_MHZ: u32 = 2400;
    pub const EFFICIENCY_MAX_MHZ: u32 = 1800;
    pub const GPU: &str = "Mali-G610 MC4";
    pub const RAM_BYTES: u64 = 8 * 1024 * 1024 * 1024;
    pub const WIDTH: u32 = 1920;
    pub const HEIGHT: u32 = 1080;
    pub const FPS: u32 = 60;
    pub const AUDIO_RATE: u32 = 48_000;
    pub const AUDIO_FRAMES: usize = 128;
    pub const PADS: usize = 16;
    pub const EXPANSION_SLOTS: usize = 4;
    pub const GPU_LAB_BYTES: u64 = 64 * 1024 * 1024;
    pub const AUDIO_DEADLINE_NS: u64 = AUDIO_FRAMES as u64 * 1_000_000_000 / AUDIO_RATE as u64;

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn fixed_device_deadline_and_capacity() {
            assert_eq!(AUDIO_DEADLINE_NS, 2_666_666);
            assert_eq!(RAM_BYTES, 8_589_934_592);
            assert_eq!(WIDTH * HEIGHT, 2_073_600);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Linear,
    Logarithmic,
}

#[derive(Clone, Copy, Debug)]
pub struct Parameter {
    pub id: &'static str,
    pub unit: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub scale: Scale,
    pub smoothing_ms: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterError {
    InvalidMetadata,
    InvalidValue,
}

impl Parameter {
    pub fn validate(self) -> Result<Self, ParameterError> {
        if self.id.is_empty()
            || !self.min.is_finite()
            || !self.max.is_finite()
            || self.min >= self.max
            || !self.default.is_finite()
            || !(self.min..=self.max).contains(&self.default)
            || !self.smoothing_ms.is_finite()
            || self.smoothing_ms < 0.0
            || (self.scale == Scale::Logarithmic && self.min <= 0.0)
        {
            return Err(ParameterError::InvalidMetadata);
        }
        Ok(self)
    }
    pub fn from_normalized(self, n: f32) -> Result<f32, ParameterError> {
        let p = self.validate()?;
        if !n.is_finite() {
            return Err(ParameterError::InvalidValue);
        }
        let n = n.clamp(0.0, 1.0) as f64;
        let (lo, hi) = (p.min as f64, p.max as f64);
        Ok(match p.scale {
            Scale::Linear => lo + (hi - lo) * n,
            Scale::Logarithmic => (lo.ln() + (hi.ln() - lo.ln()) * n).exp(),
        } as f32)
    }
    pub fn normalized(self, value: f32) -> Result<f32, ParameterError> {
        let p = self.validate()?;
        if !value.is_finite() {
            return Err(ParameterError::InvalidValue);
        }
        let (lo, hi, v) = (p.min as f64, p.max as f64, value.clamp(p.min, p.max) as f64);
        Ok(match p.scale {
            Scale::Linear => (v - lo) / (hi - lo),
            Scale::Logarithmic => (v.ln() - lo.ln()) / (hi.ln() - lo.ln()),
        } as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CUTOFF: Parameter = Parameter {
        id: "cutoff",
        unit: "Hz",
        min: 20.0,
        max: 20000.0,
        default: 1000.0,
        scale: Scale::Logarithmic,
        smoothing_ms: 10.0,
    };
    #[test]
    fn logarithmic_roundtrip() {
        for i in 0..=100 {
            let n = i as f32 / 100.0;
            let v = CUTOFF.from_normalized(n).expect("valid");
            assert!((CUTOFF.normalized(v).expect("valid") - n).abs() < 1e-6);
        }
    }
    #[test]
    fn invalid_metadata_and_values_are_rejected() {
        assert!(Parameter { min: 0.0, ..CUTOFF }.validate().is_err());
        assert!(Parameter {
            default: f32::NAN,
            ..CUTOFF
        }
        .validate()
        .is_err());
        assert!(CUTOFF.from_normalized(f32::NAN).is_err());
    }
}
