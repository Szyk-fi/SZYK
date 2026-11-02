//! Projects: the SD card's projects folder. F3 makes a new project folder. See `sd_browser.rs`.
use super::sd_browser::{Flavor, SdApp};

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(SdApp::new(Flavor::Projects, ctx.named("nav_speed")))
}
