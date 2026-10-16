//! The grid: one shared monome-style grid that apps play on. It shows on
//! screen (the Grid app, `apps/grid.rs`) and on a real monome grid when one
//! is plugged in, both at once.
//!
//! A grid is keys that light. Each key sends a press and a release, and each
//! key's LED has 16 levels (monome's "varibright", 0 = off, 15 = full). The
//! grid has no behaviour of its own: the app holding it (its *focus*) reads
//! the presses and decides every LED, the way a monome grid is drawn entirely
//! by the script or module running it.
//!
//! Size: 8 rows x 16 columns by default (the size of a grid 128), and
//! anything from 1 x 1 up to 64 rows x 128 columns. An app draws a picture of
//! whatever size it has (Kria's is 16 x 8) and it sits at the top-left; on a
//! bigger grid the rest stays dark, on a smaller one the picture is cropped.
//!
//! Hardware, on the Mac: a real grid is reached the same way norns, Max and
//! everything else on a computer reach one, through monome's serialosc daemon
//! over OSC on UDP (port 12002 for discovery). We ask it for devices, point
//! the first grid at our port with prefix `/portamax`, then read
//! `/portamax/grid/key x y s` and send `/portamax/grid/led/level/map` in 8 x 8
//! quads. If serialosc isn't installed nothing answers and nothing else
//! changes; we ask again every two seconds, so a grid plugged in later is
//! found. The hardware shows an `offset` window of the grid, so a 16 x 8 grid
//! can look at any part of a 64 x 128 one.
//!
//! Without serialosc, a grid plugged straight into the Mac is found and spoken
//! to directly in monome's serial protocol (`mext`, module below) over its USB
//! serial port (`serial`). That is also how the ROVE hardware will talk to
//! a grid on its USB host port: `mext` is plain bytes with no allocation, ready
//! for the firmware. serialosc wins when it's running, since it already has
//! the grid open; the two never both talk to it.
//!
//! Threads: the UI thread (apps, in `tick` / `background_tick`), the
//! serialosc thread and the serial thread share the grid through one mutex. The audio thread never
//! touches it: an app that wants grid presses in its sound reads them on the
//! UI thread and passes them on the way it passes pad presses.

use std::collections::VecDeque;
use std::net::{SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const MAX_ROWS: usize = 64;
pub const MAX_COLS: usize = 128;
pub const DEFAULT_ROWS: usize = 8;
pub const DEFAULT_COLS: usize = 16;
/// Presses waiting for the focused app before the oldest are dropped. A
/// frame is 16 ms; nobody presses 512 keys in one.
const MAX_KEYS: usize = 512;

/// A key going down or up, in grid coordinates (x = column, y = row, both
/// from the top-left, as monome counts them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub x: usize,
    pub y: usize,
    pub down: bool,
}

/// A real grid serialosc told us about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub kind: String,
    pub rows: usize,
    pub cols: usize,
}

/// An app's picture: LED levels 0-15, row-major.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leds {
    pub rows: usize,
    pub cols: usize,
    v: Vec<u8>,
}

impl Leds {
    pub fn new(rows: usize, cols: usize) -> Leds {
        Leds { rows, cols, v: vec![0; rows * cols] }
    }
    pub fn get(&self, x: usize, y: usize) -> u8 {
        if x < self.cols && y < self.rows {
            self.v[y * self.cols + x]
        } else {
            0
        }
    }
    /// Sets a level, clamped to 0-15; keys off the picture are ignored, so
    /// drawing code needn't check its own edges.
    pub fn set(&mut self, x: usize, y: usize, level: i32) {
        if x < self.cols && y < self.rows {
            self.v[y * self.cols + x] = level.clamp(0, 15) as u8;
        }
    }
    /// Brightens (or dims) a key, the way monome code does `buffer[i] += 4`.
    pub fn add(&mut self, x: usize, y: usize, d: i32) {
        let l = self.get(x, y) as i32;
        self.set(x, y, l + d);
    }
    pub fn fill_row(&mut self, y: usize, xs: std::ops::Range<usize>, level: i32) {
        for x in xs {
            self.set(x, y, level);
        }
    }
}

struct State {
    rows: usize,
    cols: usize,
    /// Size follows the plugged-in grid.
    follow: bool,
    leds: Vec<u8>,
    held: Vec<bool>,
    /// Bumped whenever the LEDs or the size change, so the screen and the
    /// hardware only redraw when there's something new.
    gen: u64,
    keys: VecDeque<Key>,
    clients: Vec<String>,
    /// Which installed app (by id) each declared client is, so the app can
    /// be built when the grid is handed to it.
    owners: Vec<(String, String)>,
    /// What each client says about its own use of the grid (shown by the
    /// Grid app under "plays"), e.g. that the scene draws nothing.
    hints: Vec<(String, String)>,
    focus: Option<String>,
    device: Option<Device>,
    /// Where the hardware's top-left key sits on the grid.
    offset: (usize, usize),
}

/// What the screen needs to draw the grid.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub rows: usize,
    pub cols: usize,
    pub leds: Vec<u8>,
    pub held: Vec<bool>,
    pub focus: Option<String>,
    /// What the app holding the grid says about its use of it, if anything.
    pub hint: Option<String>,
    pub device: Option<Device>,
    pub offset: (usize, usize),
}

pub struct Grid {
    s: Mutex<State>,
}

impl Default for Grid {
    fn default() -> Self {
        Grid::new()
    }
}

impl Grid {
    pub fn new() -> Grid {
        let (rows, cols) = (DEFAULT_ROWS, DEFAULT_COLS);
        Grid {
            s: Mutex::new(State {
                rows,
                cols,
                follow: true,
                leds: vec![0; rows * cols],
                held: vec![false; rows * cols],
                gen: 1,
                keys: VecDeque::new(),
                clients: Vec::new(),
                owners: Vec::new(),
                hints: Vec::new(),
                focus: None,
                device: None,
                offset: (0, 0),
            }),
        }
    }

    fn st(&self) -> MutexGuard<'_, State> {
        // A panic elsewhere while holding the lock leaves plain data behind,
        // still fine to use.
        self.s.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// (rows, columns).
    pub fn size(&self) -> (usize, usize) {
        let s = self.st();
        (s.rows, s.cols)
    }

    /// Resizes the grid (clamped to 1x1 .. 64x128). Everything lit or held
    /// is cleared: the focused app redraws on its next frame.
    pub fn set_size(&self, rows: usize, cols: usize) {
        let mut s = self.st();
        Self::resize(&mut s, rows, cols);
    }

    fn resize(s: &mut State, rows: usize, cols: usize) {
        let (rows, cols) = (rows.clamp(1, MAX_ROWS), cols.clamp(1, MAX_COLS));
        if (rows, cols) == (s.rows, s.cols) {
            return;
        }
        s.rows = rows;
        s.cols = cols;
        s.leds = vec![0; rows * cols];
        s.held = vec![false; rows * cols];
        s.keys.clear();
        s.offset = (s.offset.0.min(cols - 1), s.offset.1.min(rows - 1));
        s.gen += 1;
    }

    pub fn follows_device(&self) -> bool {
        self.st().follow
    }

    /// Size follows the plugged-in grid (from now, and whenever one arrives).
    pub fn set_follow(&self, on: bool) {
        let mut s = self.st();
        s.follow = on;
        if let (true, Some(d)) = (on, s.device.clone()) {
            Self::resize(&mut s, d.rows, d.cols);
            s.offset = (0, 0);
        }
    }

    /// An app that can play the grid. The first one to ask gets it.
    pub fn register(&self, name: &str) {
        let mut s = self.st();
        if !s.clients.iter().any(|c| c == name) {
            s.clients.push(name.to_string());
        }
        if s.focus.is_none() {
            s.focus = Some(name.to_string());
        }
    }

    /// An installed app that plays the grid, announced at startup from its
    /// manifest (`grid_client`) so it can be chosen before it has ever been
    /// built; it is built when the grid is handed to it (`focus_owner`).
    /// Declaring never takes the focus.
    pub fn declare(&self, owner: &str, name: &str) {
        let mut s = self.st();
        if !s.clients.iter().any(|c| c == name) {
            s.clients.push(name.to_string());
        }
        if !s.owners.iter().any(|(n, _)| n == name) {
            s.owners.push((name.to_string(), owner.to_string()));
        }
    }

    /// The id of the installed app holding the grid, when it was declared.
    pub fn focus_owner(&self) -> Option<String> {
        let s = self.st();
        let f = s.focus.as_deref()?;
        s.owners.iter().find(|(n, _)| n == f).map(|(_, o)| o.clone())
    }

    /// `name` says something about its use of the grid ("" clears it).
    pub fn set_hint(&self, name: &str, text: &str) {
        let mut s = self.st();
        match s.hints.iter().position(|(n, _)| n == name) {
            Some(i) if text.is_empty() => {
                s.hints.remove(i);
            }
            Some(i) => {
                if s.hints[i].1 != text {
                    s.hints[i].1 = text.to_string();
                }
            }
            None if text.is_empty() => {}
            None => s.hints.push((name.to_string(), text.to_string())),
        }
    }

    pub fn clients(&self) -> Vec<String> {
        self.st().clients.clone()
    }

    pub fn focus(&self) -> Option<String> {
        self.st().focus.clone()
    }

    /// Hands the grid to another app. The old app's picture goes dark and
    /// keys still held are forgotten, so the new app never sees a release
    /// for a press it didn't get.
    pub fn set_focus(&self, name: &str) {
        let mut s = self.st();
        if s.focus.as_deref() == Some(name) || !s.clients.iter().any(|c| c == name) {
            return;
        }
        s.focus = Some(name.to_string());
        s.keys.clear();
        s.held.iter_mut().for_each(|h| *h = false);
        s.leds.iter_mut().for_each(|l| *l = 0);
        s.gen += 1;
    }

    /// A key on the grid went down or up (from the screen, or the hardware
    /// after its offset). A repeat of the state it's already in is ignored.
    pub fn press(&self, x: usize, y: usize, down: bool) {
        let mut s = self.st();
        if x >= s.cols || y >= s.rows {
            return;
        }
        let i = y * s.cols + x;
        if s.held[i] == down {
            return;
        }
        s.held[i] = down;
        if s.keys.len() >= MAX_KEYS {
            s.keys.pop_front();
        }
        s.keys.push_back(Key { x, y, down });
        s.gen += 1;
    }

    /// A key on the hardware, in its own coordinates.
    pub fn device_press(&self, x: usize, y: usize, down: bool) {
        let (ox, oy) = self.st().offset;
        self.press(x + ox, y + oy, down);
    }

    /// The presses waiting for `name`, if it holds the grid; nothing for
    /// anyone else.
    pub fn keys(&self, name: &str) -> Vec<Key> {
        let mut s = self.st();
        if s.focus.as_deref() != Some(name) {
            return Vec::new();
        }
        s.keys.drain(..).collect()
    }

    /// `name`'s picture, if it holds the grid. Returns whether it was shown.
    pub fn show(&self, name: &str, leds: &Leds) -> bool {
        let mut s = self.st();
        if s.focus.as_deref() != Some(name) {
            return false;
        }
        let (rows, cols) = (s.rows, s.cols);
        let mut changed = false;
        for y in 0..rows {
            for x in 0..cols {
                let l = leds.get(x, y);
                let cell = &mut s.leds[y * cols + x];
                if *cell != l {
                    *cell = l;
                    changed = true;
                }
            }
        }
        if changed {
            s.gen += 1;
        }
        true
    }

    pub fn snapshot(&self) -> Snapshot {
        let s = self.st();
        Snapshot {
            rows: s.rows,
            cols: s.cols,
            leds: s.leds.clone(),
            held: s.held.clone(),
            focus: s.focus.clone(),
            hint: s.focus.as_deref().and_then(|f| s.hints.iter().find(|(n, _)| n == f)).map(|(_, t)| t.clone()),
            device: s.device.clone(),
            offset: s.offset,
        }
    }

    pub fn device(&self) -> Option<Device> {
        self.st().device.clone()
    }

    /// A grid arrived (or changed size), or went away.
    pub fn set_device(&self, d: Option<Device>) {
        let mut s = self.st();
        if let (true, Some(d)) = (s.follow, d.as_ref()) {
            Self::resize(&mut s, d.rows, d.cols);
            s.offset = (0, 0);
        }
        s.device = d;
        s.gen += 1;
    }

    pub fn offset(&self) -> (usize, usize) {
        self.st().offset
    }

    /// Moves the hardware's window over the grid (kept on the grid).
    pub fn set_offset(&self, x: usize, y: usize) {
        let mut s = self.st();
        s.offset = (x.min(s.cols - 1), y.min(s.rows - 1));
        s.gen += 1;
    }

    /// The hardware's view: its own size, levels from under its window.
    fn hardware_frame(&self) -> Option<(usize, usize, Vec<u8>, u64)> {
        let s = self.st();
        let d = s.device.as_ref()?;
        let (ox, oy) = s.offset;
        let mut v = vec![0u8; d.rows * d.cols];
        for y in 0..d.rows {
            for x in 0..d.cols {
                let (gx, gy) = (x + ox, y + oy);
                if gx < s.cols && gy < s.rows {
                    v[y * d.cols + x] = s.leds[gy * s.cols + gx];
                }
            }
        }
        Some((d.rows, d.cols, v, s.gen))
    }
}

pub fn grid()->Arc<Grid>{static GRID:std::sync::OnceLock<Arc<Grid>>=std::sync::OnceLock::new();GRID.get_or_init(||Arc::new(Grid::new())).clone()}
