//! Thermal nodes: parts in one block share a node, which rises from ambient toward its self-heating level with its own
//! time constant (the warm-up). Stepping is exact for any step length.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThermalNode {
    /// time constant in seconds (5 to 30 minutes for a case, shorter for a die)
    pub tau_s: f32,
    /// the rise above ambient at steady state, kelvin
    pub final_k: f32,
    rise: f32,
}

impl ThermalNode {
    /// Starts cold (at ambient).
    pub fn new(tau_s: f32, final_k: f32) -> ThermalNode {
        ThermalNode { tau_s: tau_s.max(1e-3), final_k, rise: 0.0 }
    }
    /// COLD START: back to ambient, the warm-up clock restarts.
    pub fn cold(&mut self) {
        self.rise = 0.0;
    }
    /// WARM-UP off: thermal steady state.
    pub fn settle(&mut self) {
        self.rise = self.final_k;
    }
    /// Advances by `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        self.rise += (self.final_k - self.rise) * (1.0 - (-dt.max(0.0) / self.tau_s).exp());
    }
    /// Kelvin above ambient now.
    pub fn rise(&self) -> f32 {
        self.rise
    }
}
