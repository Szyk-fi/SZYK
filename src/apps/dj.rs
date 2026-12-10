//! ROVE DJ desktop companion. Real audio playback lives in the browser;
//! this launcher intentionally exposes no native audio or modulation ports.
use crate::app::{App, Input, RowShape};
use crate::display::{FrameBuffer, WIDTH, HEIGHT};
use crate::paramlist::ParamList;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use std::path::PathBuf;

const PAGE: &str = include_str!("../../apps/dj/ROVE_DJ.html");
const CORE: &str = include_str!("../../apps/dj/dj_core.js");
const PERFORMANCE: &str = include_str!("../../apps/dj/dj_performance.js");
fn companion_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("apps/dj/ROVE_DJ.html")
}
fn launch() -> std::io::Result<()> {
    // The simulator is run from its source checkout. Never execute arbitrary
    // paths or shell strings; pass only the known companion path.
    let path = companion_path();
    if !path.is_file() || !path.with_file_name("dj_core.js").is_file() || !path.with_file_name("dj_performance.js").is_file() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound,
            "DJ performance suite files missing from checkout"));
    }
    #[cfg(target_os="macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(target_os="windows")]
    let mut cmd = std::process::Command::new("explorer.exe");
    #[cfg(not(any(target_os="macos",target_os="windows")))]
    let mut cmd = std::process::Command::new("xdg-open");
    let mut child = cmd.arg(path).spawn()?;
    std::thread::spawn(move || { let _ = child.wait(); });
    Ok(())
}

pub struct DjApp {
    list: ParamList,
    status: String,
}
impl DjApp {
    fn new() -> Self {
        Self { list: ParamList::new(), status: "Select to launch".into() }
    }
}
impl App for DjApp {
    fn tick(&mut self, input: &Input) {
        self.list.navigate_input(input, 3, 1);
        if self.list.selected == 0 && (input.nav_select || input.knob1_press || input.knob2_press) {
            if cfg!(test) {
                self.status = "Test: launch suppressed".into();
                return;
            }
            self.status = match launch() {
                Ok(()) => "Browser launch requested".into(),
                Err(e) => format!("Launch failed: {e}"),
            };
        }
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        vec![
            ("DJ workstation".into(), "Performance 2 / Open browser".into(), false),
            ("Audio output".into(), "Browser / local tracks".into(), false),
            ("Status".into(), self.status.clone(), false),
        ]
    }
    fn slint_selected(&self) -> usize { self.list.selected }
    fn slint_row_shapes(&self) -> Vec<RowShape> { vec![RowShape::Plain; 3] }
    fn hint(&self) -> String { "SELECT to open DJ in the browser".into() }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        let bg = Rgb565::new(0,0,0);
        let accent = Rgb565::new(26,62,11);
        let white = Rgb565::new(30,60,30);
        Rectangle::new(Point::new(0,0),Size::new(WIDTH as u32,HEIGHT as u32))
            .into_styled(PrimitiveStyle::with_fill(bg)).draw(fb).ok();
        Text::new("ROVE / DJ",Point::new(16,35),MonoTextStyle::new(&SPLEEN_16X32,accent)).draw(fb).ok();
        for (i,(name,value,_)) in self.slint_rows().iter().enumerate() {
            let color = if i==self.list.selected {accent} else {white};
            let text: String = format!("{name}: {value}").chars().take(94).collect();
            Text::new(&text,Point::new(20,78+i as i32*36),MonoTextStyle::new(&SPLEEN_6X12,color)).draw(fb).ok();
        }
        Text::new("Four decks / browser audio / no native mixer routing",Point::new(20,HEIGHT as i32-18),MonoTextStyle::new(&SPLEEN_6X12,white)).draw(fb).ok();
    }
}
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let _ = (ctx, PAGE, CORE, PERFORMANCE);
    Box::new(DjApp::new())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn companion_is_bundled_and_launcher_path_exists() {
        assert!(PAGE.contains("createMediaElementSource"));
        assert!(PAGE.contains("function fader("));
        assert!(PAGE.contains("dj_core.js"));
        assert!(PAGE.contains("dj_performance.js"));
        assert!(CORE.contains("validateSession"));
        assert!(PERFORMANCE.contains("performance-2"));
        assert!(companion_path().with_file_name("dj_core.js").is_file());
        assert!(companion_path().with_file_name("dj_performance.js").is_file());
        assert!(companion_path().is_file());
        assert_eq!(DjApp::new().slint_rows().len(),3);
    }
}
