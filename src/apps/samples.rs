//! Samples: the SD card's samples folder. Browse it and audition WAV files. See `sd_browser.rs`.
use super::sd_browser::{Flavor, SdApp};

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(SdApp::new(Flavor::Samples, ctx.named("nav_speed")))
}
