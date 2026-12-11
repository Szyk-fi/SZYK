//! Full-screen designs for the second (4K) viewer, one file per app id.
//! See docs/VIEWER.md. Apps without a design here mirror their normal screen.
pub mod liquid_light;

/// App ids that have their own `viewer_draw` design.
pub const DESIGNED: &[&str] = &["liquid_light"];
