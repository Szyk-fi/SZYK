//! Partial Foundry percussion source port.
pub mod kit;
pub mod lanes;
pub mod space;
pub mod texture;
mod voice;
pub use voice::{mode_ratios, Hit, Source, Voice, MAX_SECONDS};
