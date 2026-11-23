//! Probe: the toolbox for the I/O cards (Sub-GHz, NFC, LF RFID, infrared, 1-Wire, SDR, Wi-Fi/BLE, hardware probe,
//! CAN FD) and a browser for the SD card.
//!
//! This is the first original version, written for the Rove from the cards' own specifications. It contains no code,
//! protocol tables, icons or names from any other device's firmware, so the app stays under the simulator's own licence.
//! The card tools are screens that say what they need; each becomes live when its card driver exists (the cards
//! belong to `io_cards.rs`, which this app does not touch). The file browser is real: it lists the SD folder, opens
//! folders and goes back up.

use crate::app::{App, Input};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use std::path::PathBuf;

const BG: Rgb565 = Rgb565::new(2, 3, 5);
const TITLE: Rgb565 = Rgb565::new(10, 25, 31);
const TEXT: Rgb565 = Rgb565::new(24, 50, 28);
const DIM: Rgb565 = Rgb565::new(10, 20, 14);
const SEL: Rgb565 = Rgb565::new(4, 14, 24);

/// The tools, with what each one needs. Card tools wait for their card driver.
const TOOLS: [(&str, &str); 13] = [
    ("Sub-GHz", "Needs the Sub-GHz card in slot A or B. Will listen on 315, 433 and 868 MHz and show what it hears."),
    ("NFC", "Needs the NFC card in slot A or B. Will read the type and ID of tags and cards held to the antenna."),
    ("LF RFID", "Needs the 125 kHz RFID card in any slot. Will read EM4100 and EM4305-class tags and show their ID."),
    ("Infrared", "Needs the IR card in slot A or B. Will learn a remote's buttons and send them back."),
    ("1-Wire", "Needs the IR / 1-Wire card in slot A or B. Will read the ID of 1-Wire keys and sensors."),
    ("SDR", "Needs the SDR card in slot A. Will scan 325 MHz to 3.8 GHz, show a spectrum waterfall, and capture and replay wideband signals."),
    ("Wi-Fi / BLE", "Needs the Wi-Fi/BLE test radio card in any slot. Will survey access points and BLE devices and capture handshakes. Transmit stays locked until a region is set and the target is confirmed."),
    ("Pin Finder", "Needs the hardware probe card in any slot. Will try pin combinations on an unknown header and report which ones are JTAG, SWD or UART."),
    ("UART Bridge", "Needs the hardware probe card in any slot. Will auto-detect baud rate and bridge a target's UART to the Rove's console."),
    ("SWD / JTAG", "Needs the hardware probe card in any slot. Will read a target's identity, flash state and readout-protection status."),
    ("Logic Analyzer", "Needs the hardware probe card in any slot. Will capture up to 8 channels and decode SPI, I2C, UART, 1-Wire and CAN."),
    ("CAN FD", "Needs the hardware probe card in any slot. Will sniff and send CAN FD frames for vehicle and industrial testing."),
    ("Files", "Browse the SD card."),
];
const FILES: usize = 12;

#[derive(Clone, PartialEq, Debug)]
enum Screen {
    Home,
    Tool(usize),
    Files,
}

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    name: String,
    dir: bool,
    size: u64,
}

pub struct ProbeApp {
    screen: Screen,
    sel: usize,
    root: PathBuf,
    path: Vec<String>,
    entries: Vec<Entry>,
    fsel: usize,
}

impl ProbeApp {
    pub fn new(root: PathBuf) -> Self {
        Self { screen: Screen::Home, sel: 0, root, path: Vec::new(), entries: Vec::new(), fsel: 0 }
    }

    fn here(&self) -> PathBuf {
        self.path.iter().fold(self.root.clone(), |p, s| p.join(s))
    }

    /// Reads the current folder: folders first, then files, each sorted by name.
    fn load(&mut self) {
        let mut entries: Vec<Entry> = std::fs::read_dir(self.here())
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().into_owned();
                        if name.starts_with('.') {
                            return None;
                        }
                        let md = e.metadata().ok()?;
                        Some(Entry { name, dir: md.is_dir(), size: md.len() })
                    })
                    .collect()
            })
            .unwrap_or_default();
        entries.sort_by(|a, b| b.dir.cmp(&a.dir).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        self.entries = entries;
        self.fsel = 0;
    }

    fn step(sel: usize, count: usize, steps: i32) -> usize {
        if count == 0 {
            0
        } else {
            (sel as i64 + steps as i64).rem_euclid(count as i64) as usize
        }
    }

    fn size_text(size: u64) -> String {
        match size {
            s if s < 1024 => format!("{s} B"),
            s if s < 1024 * 1024 => format!("{:.1} KB", s as f64 / 1024.0),
            s => format!("{:.1} MB", s as f64 / 1048576.0),
        }
    }
}

impl App for ProbeApp {
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        TOOLS.iter().map(|(name, _)| (name.to_string(), if *name == "Files" { "SD".into() } else { "needs card".into() }, false)).collect()
    }

    fn hint(&self) -> String {
        match self.screen {
            Screen::Home => "UP/DOWN pick a tool, OK opens it".into(),
            Screen::Tool(_) => "LEFT goes back".into(),
            Screen::Files => "UP/DOWN pick, OK opens a folder, LEFT goes up".into(),
        }
    }

    fn on_enter(&mut self) {
        self.screen = Screen::Home;
    }

    fn tick(&mut self, input: &Input) {
        let select = input.knob1_press || input.knob2_press;
        let back = input.nav_x < 0;
        match self.screen.clone() {
            Screen::Home => {
                self.sel = Self::step(self.sel, TOOLS.len(), input.navigation_steps);
                if select {
                    if self.sel == FILES {
                        self.path.clear();
                        self.load();
                        self.screen = Screen::Files;
                    } else {
                        self.screen = Screen::Tool(self.sel);
                    }
                }
            }
            Screen::Tool(_) => {
                if back || select {
                    self.screen = Screen::Home;
                }
            }
            Screen::Files => {
                self.fsel = Self::step(self.fsel, self.entries.len(), input.navigation_steps);
                if select {
                    if let Some(e) = self.entries.get(self.fsel).filter(|e| e.dir).cloned() {
                        self.path.push(e.name);
                        self.load();
                    }
                } else if back {
                    if self.path.pop().is_some() {
                        self.load();
                    } else {
                        self.screen = Screen::Home;
                    }
                }
            }
        }
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        let title = MonoTextStyle::new(&SPLEEN_16X32, TITLE);
        let text = MonoTextStyle::new(&SPLEEN_6X12, TEXT);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        match &self.screen {
            Screen::Home => {
                Text::new("Probe", Point::new(20, 40), title).draw(fb).ok();
                for (i, (name, _)) in TOOLS.iter().enumerate() {
                    let y = 70 + i as i32 * 34;
                    if i == self.sel {
                        Rectangle::new(Point::new(16, y), Size::new(300, 28)).into_styled(PrimitiveStyle::with_fill(SEL)).draw(fb).ok();
                    }
                    Text::new(name, Point::new(26, y + 18), text).draw(fb).ok();
                }
            }
            Screen::Tool(i) => {
                let (name, about) = TOOLS[*i];
                Text::new(name, Point::new(20, 40), title).draw(fb).ok();
                for (n, line) in wrap(about, 70).iter().enumerate() {
                    Text::new(line, Point::new(20, 80 + n as i32 * 16), text).draw(fb).ok();
                }
                Text::new("No card connected.", Point::new(20, 200), dim).draw(fb).ok();
            }
            Screen::Files => {
                let shown = format!("/{}", self.path.join("/"));
                Text::new("Files", Point::new(20, 40), title).draw(fb).ok();
                Text::new(&shown, Point::new(20, 62), dim).draw(fb).ok();
                if self.entries.is_empty() {
                    Text::new("Empty, or no SD card folder.", Point::new(20, 90), dim).draw(fb).ok();
                }
                let first = self.fsel.saturating_sub(14);
                for (n, e) in self.entries.iter().enumerate().skip(first).take(15) {
                    let y = 80 + (n - first) as i32 * 18;
                    if n == self.fsel {
                        Rectangle::new(Point::new(16, y - 2), Size::new(600, 18)).into_styled(PrimitiveStyle::with_fill(SEL)).draw(fb).ok();
                    }
                    let label = if e.dir { format!("{}/", e.name) } else { e.name.clone() };
                    Text::new(&label, Point::new(24, y + 11), text).draw(fb).ok();
                    if !e.dir {
                        Text::new(&Self::size_text(e.size), Point::new(520, y + 11), dim).draw(fb).ok();
                    }
                }
            }
        }
    }
}

/// Breaks `s` into lines of at most `width` characters at spaces.
fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let _ = ctx; // Probe needs no shared service yet; the card drivers will come through here
    let root = std::env::var("PORTAMAX_SD").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("sd"));
    Box::new(ProbeApp::new(root))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(app: &mut ProbeApp, steps: i32, ok: bool, left: bool) {
        app.tick(&Input { navigation_steps: steps, knob1_press: ok, nav_x: if left { -1 } else { 0 }, ..Default::default() });
    }

    fn folder(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("probe_app_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("saves")).unwrap();
        std::fs::write(d.join("notes.txt"), b"hello").unwrap();
        std::fs::write(d.join("saves").join("a.bin"), vec![0u8; 2048]).unwrap();
        d
    }

    #[test]
    fn the_home_list_wraps_and_a_card_tool_opens_and_closes() {
        let mut app = ProbeApp::new(folder("home"));
        press(&mut app, -1, false, false);
        assert_eq!(app.sel, TOOLS.len() - 1, "up from the first row wraps to the last");
        press(&mut app, 1, false, false);
        assert_eq!(app.sel, 0);
        press(&mut app, 0, true, false);
        assert_eq!(app.screen, Screen::Tool(0));
        press(&mut app, 0, false, true);
        assert_eq!(app.screen, Screen::Home);
    }

    #[test]
    fn the_file_browser_lists_folders_first_enters_one_and_goes_back_up() {
        let mut app = ProbeApp::new(folder("files"));
        press(&mut app, FILES as i32, false, false);
        press(&mut app, 0, true, false);
        assert_eq!(app.screen, Screen::Files);
        let names: Vec<_> = app.entries.iter().map(|e| (e.name.as_str(), e.dir)).collect();
        assert_eq!(names, vec![("saves", true), ("notes.txt", false)]);
        press(&mut app, 0, true, false);
        assert_eq!(app.path, vec!["saves".to_string()]);
        assert_eq!(app.entries, vec![Entry { name: "a.bin".into(), dir: false, size: 2048 }]);
        press(&mut app, 0, false, true);
        assert!(app.path.is_empty());
        press(&mut app, 0, false, true);
        assert_eq!(app.screen, Screen::Home, "left from the top folder returns to the tool list");
    }

    #[test]
    fn a_missing_sd_folder_is_an_empty_list_not_a_crash() {
        let mut app = ProbeApp::new(PathBuf::from("/definitely/not/here"));
        app.screen = Screen::Files;
        app.load();
        assert!(app.entries.is_empty());
        app.draw(&mut FrameBuffer::new());
    }

    #[test]
    fn sizes_and_wrapping() {
        assert_eq!(ProbeApp::size_text(900), "900 B");
        assert_eq!(ProbeApp::size_text(2048), "2.0 KB");
        assert!(wrap("one two three four", 8).iter().all(|l| l.len() <= 8));
    }

    #[test]
    fn every_screen_draws() {
        let mut app = ProbeApp::new(folder("draw"));
        let mut fb = FrameBuffer::new();
        app.draw(&mut fb);
        press(&mut app, 0, true, false);
        app.draw(&mut fb);
        app.screen = Screen::Files;
        app.load();
        app.draw(&mut fb);
    }
}
