//! Bounded offline dense classifier for future trained audio feature models.
//! No model parser, callback use, training or hardware backend.
use super::characterize::{Descriptor, DIMENSIONS, FEATURE_VERSION};

pub const MAX_CLASSES: usize = 16;
pub const MAX_HIDDEN: usize = 32;
const MAX_COEFFICIENT: f64 = 64.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Shape,
    Coefficient,
    FeatureVersion,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prediction {
    pub class: usize,
    /// Softmax score, not calibrated confidence.
    pub score: f64,
    pub margin: f64,
}

fn valid(value: &f64) -> bool {
    (-MAX_COEFFICIENT..=MAX_COEFFICIENT).contains(value)
}

/// Fixed two-layer dense network, ReLU then softmax. Weights are prepared
/// on the control plane; every inference uses bounded stack scratch.
pub struct Classifier {
    hidden: Vec<[f64; DIMENSIONS]>,
    hidden_bias: Vec<f64>,
    output: Vec<[f64; MAX_HIDDEN]>,
    output_bias: Vec<f64>,
}

impl Classifier {
    pub fn new(
        version: u32,
        hidden: Vec<[f64; DIMENSIONS]>,
        hidden_bias: Vec<f64>,
        output: Vec<[f64; MAX_HIDDEN]>,
        output_bias: Vec<f64>,
    ) -> Result<Self, Error> {
        if version != FEATURE_VERSION {
            return Err(Error::FeatureVersion);
        }
        if !(1..=MAX_HIDDEN).contains(&hidden.len())
            || !(2..=MAX_CLASSES).contains(&output.len())
            || hidden_bias.len() != hidden.len()
            || output_bias.len() != output.len()
        {
            return Err(Error::Shape);
        }
        if !hidden
            .iter()
            .flatten()
            .chain(&hidden_bias)
            .chain(output.iter().flatten())
            .chain(&output_bias)
            .all(valid)
        {
            return Err(Error::Coefficient);
        }
        // Unused columns must be zero, avoiding ambiguous model semantics.
        if output
            .iter()
            .any(|row| row.iter().skip(hidden.len()).any(|&v| v != 0.0))
        {
            return Err(Error::Shape);
        }
        Ok(Self {
            hidden,
            hidden_bias,
            output,
            output_bias,
        })
    }

    pub fn classes(&self) -> usize {
        self.output.len()
    }

    pub fn predict(&self, input: &Descriptor) -> Option<Prediction> {
        let mut hidden = [0.0; MAX_HIDDEN];
        for ((slot, weights), bias) in hidden.iter_mut().zip(&self.hidden).zip(&self.hidden_bias) {
            *slot = (bias
                + weights
                    .iter()
                    .zip(input.values())
                    .map(|(w, x)| w * x)
                    .sum::<f64>())
            .max(0.0);
        }
        let mut scores = [0.0; MAX_CLASSES];
        let scores = scores.get_mut(..self.classes())?;
        for ((slot, weights), bias) in scores.iter_mut().zip(&self.output).zip(&self.output_bias) {
            *slot = bias + weights.iter().zip(hidden).map(|(w, x)| w * x).sum::<f64>();
        }
        let maximum = scores.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        for value in scores.iter_mut() {
            *value = (*value - maximum).exp();
        }
        let sum = scores.iter().sum::<f64>();
        let mut best = 0;
        let mut first = -1.0_f64;
        let mut second = -1.0_f64;
        for (index, &value) in scores.iter().enumerate() {
            let score = value / sum;
            if score > first {
                second = first;
                first = score;
                best = index;
            } else {
                second = second.max(score);
            }
        }
        Some(Prediction {
            class: best,
            score: first,
            margin: first - second,
        })
    }
}
