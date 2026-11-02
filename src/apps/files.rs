//! Files: the whole SD card, folder by folder. WAV files play on the spot. See `sd_browser.rs`.
use super::sd_browser::{Flavor, SdApp};

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(SdApp::new(Flavor::Files, ctx.named("nav_speed")))
}
