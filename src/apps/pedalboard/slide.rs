//! Pedalboard's slide, the "Stompbox" look: the app's own pedals and cables as one long slide with no menu to dive into.
//!
//! The sections are the panels of the wide canvas (`wide.rs`: one widget list is picture and touch map), each alone
//! in the window with nothing of its neighbours showing: BOARD (HOME: the ten pedals and their cables, routing, input,
//! the eight scenes), PEDAL (the enclosure with its dials and footswitch), EDIT (every control with its expression
//! source, direction and other end, four to a section, so the slide grows with the pedal and nothing is paged), ADD,
//! SCENES, SETUP and TUNER. The board's name, MUTE and TAP stay put along the top; the bar along the bottom says where
//! you are and takes you there. The moon swaps the dark look for a light one (the picture's lightness is turned over,
//! the hues kept) and remembers it in `theme.txt`.
//!
//! On PEDAL and EDIT the platter turns the dial touched last (relative, half its range a turn, L1 five times finer);
//! switches are left to a tap and the D-pad. R1 goes to the next section.

use super::canvas::Canvas;
use super::engine::{RAMP, SLOTS};
use super::ui::Ui;
use super::wide::{self, WAct, EDIT_ROWS, P_ADD, P_BOARD, P_EDIT, P_PEDAL, P_SCENES, P_SETUP, P_TUNER};
use super::PedalboardApp;
use crate::app::Input;
use crate::apps::beads::ui::{Bl, Pen};
use crate::apps::podcast::ride::{Ride, Target};
use crate::platter::Motor;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::{load_theme, save_theme, system_dark, BAR_W, BAR_X, H, W};
use crate::ui_kit::wide_kit::{panel_x, Rect, Wd, GAP, PANEL_W};
use crate::ui_kit::{self as kit, Face};
use std::f32::consts::PI;
use std::path::PathBuf;
use std::sync::Arc;

const N_: Bl = Bl::Normal;
const DT: f32 = 1.0 / 60.0;
/// The moon sits at the right end of the row that stays put.
pub const MOON_X: f32 = 776.0;
pub const MOON_Y: f32 = 24.0;
pub const MOON_RECT: Rect = Rect::new(752, 0, 48, 48);
/// Where a section's 704 px of widgets start in its 800 px.
pub const INSET: i32 = (W - PANEL_W) / 2;
/// The light look's ground.
const LIGHT_BG: [i32; 3] = [0xf0, 0xee, 0xe8];
/// The bar: BOARD and PEDAL reach y 372, so it is lower and closer than the shared slide's.
pub const BAR_RULE: i32 = 372;
const READOUT_Y: i32 = 391;
const TRACK_Y: i32 = 401;
const NAME_Y: i32 = 425;
pub const BAR_HIT: i32 = 395;
pub const NAMES_HIT: i32 = 409;

macro_rules! panels {
    ($name:ident, $spec:ident, $n:expr, [$($s:expr),*]) => {
        static $name: [Panel; $n] = [$(Panel { name: $s, width: W }),*];
        static $spec: WideSpec = WideSpec { panels: &$name, gap: 0, margin: 0 };
    };
}
panels!(P7, W7, 7, ["BOARD", "PEDAL", "EDIT", "ADD", "SCENES", "SETUP", "TUNER"]);
panels!(P8, W8, 8, ["BOARD", "PEDAL", "EDIT 1", "EDIT 2", "ADD", "SCENES", "SETUP", "TUNER"]);
panels!(P9, W9, 9, ["BOARD", "PEDAL", "EDIT 1", "EDIT 2", "EDIT 3", "ADD", "SCENES", "SETUP", "TUNER"]);
panels!(P10, W10, 10, ["BOARD", "PEDAL", "EDIT 1", "EDIT 2", "EDIT 3", "EDIT 4", "ADD", "SCENES", "SETUP", "TUNER"]);

pub fn wide_for(count: usize) -> &'static WideSpec {
    match count {
        0..=7 => &W7,
        8 => &W8,
        9 => &W9,
        _ => &W10,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sec {
    Board,
    Pedal,
    /// A page of EDIT's rows (0-based).
    Edit(usize),
    Add,
    Scenes,
    Setup,
    Tuner,
}

impl Sec {
    /// The panel of the wide canvas this section shows.
    pub fn panel(self) -> usize {
        match self {
            Sec::Board => P_BOARD,
            Sec::Pedal => P_PEDAL,
            Sec::Edit(_) => P_EDIT,
            Sec::Add => P_ADD,
            Sec::Scenes => P_SCENES,
            Sec::Setup => P_SETUP,
            Sec::Tuner => P_TUNER,
        }
    }
    pub fn name(self, edits: usize) -> String {
        match self {
            Sec::Board => "BOARD".into(),
            Sec::Pedal => "PEDAL".into(),
            Sec::Edit(_) if edits < 2 => "EDIT".into(),
            Sec::Edit(k) => format!("EDIT {}", k + 1),
            Sec::Add => "ADD".into(),
            Sec::Scenes => "SCENES".into(),
            Sec::Setup => "SETUP".into(),
            Sec::Tuner => "TUNER".into(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    Bar,
    Nav { x: f32, s: f32 },
}

/// What the slide remembers between frames.
pub struct PbSlide {
    pub scroll: f32,
    pub target: f32,
    pub dark: bool,
    pub dir: PathBuf,
    pub motor: Motor,
    ride: Ride,
    drag: Option<Drag>,
    down: bool,
    /// The finger that is down belongs to the bar, the moon or the background, not to a widget.
    own: bool,
}

impl PbSlide {
    pub fn at(dir: PathBuf) -> PbSlide {
        let dark = load_theme(&dir).unwrap_or_else(system_dark);
        PbSlide { scroll: 0.0, target: 0.0, dark, dir, motor: Motor::OFF, ride: Ride::new(), drag: None, down: false, own: false }
    }
    pub fn snap(&mut self, sc: usize) {
        self.target = (sc as i32 * W) as f32;
        self.scroll = self.target;
    }
    pub fn toggle_theme(&mut self) {
        self.dark = !self.dark;
        let _ = save_theme(&self.dir, self.dark);
    }
}

fn panel_of_x(x: i32) -> usize {
    (x.max(0) / (PANEL_W + GAP)) as usize
}

fn moved(mut w: Wd<WAct>, panel: usize, sc: usize) -> Wd<WAct> {
    w.r.x = w.r.x - panel_x(panel) + sc as i32 * W + INSET;
    w
}

/// Turns the picture's lightness over and keeps its hues: the light look.
fn lighten(px: &mut [u8]) {
    for p in px.chunks_exact_mut(4) {
        let c = [p[0] as i32, p[1] as i32, p[2] as i32];
        let (mx, mn) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        let shift = 255 - (mx + mn);
        for k in 0..3 {
            p[k] = ((c[k] + shift).clamp(0, 255) * LIGHT_BG[k] / 255) as u8;
        }
    }
}

impl PedalboardApp {
    /// The sections now: EDIT has as many as the pedal on the panel has rows of four.
    pub fn slide_secs(&self) -> Vec<Sec> {
        let edits = self.def(self.ui.slot).map(|d| Ui::edit_rows(d).len().div_ceil(EDIT_ROWS)).unwrap_or(1).clamp(1, 4);
        let mut v = vec![Sec::Board, Sec::Pedal];
        v.extend((0..edits).map(Sec::Edit));
        v.extend([Sec::Add, Sec::Scenes, Sec::Setup, Sec::Tuner]);
        v
    }

    fn slide_edits(secs: &[Sec]) -> usize {
        secs.iter().filter(|s| matches!(s, Sec::Edit(_))).count()
    }

    /// The widgets of every section, on a canvas of 800 px sections (the row along the top stays in window pixels).
    pub(crate) fn slide_ws(&mut self) -> Vec<Wd<WAct>> {
        let secs = self.slide_secs();
        let keep = self.ui.edit_scroll;
        let mut out = Vec::new();
        for w in wide::build(&self.wide_model()) {
            if w.fixed {
                out.push(w);
                continue;
            }
            let p = panel_of_x(w.r.x);
            if p == P_EDIT {
                continue;
            }
            if let Some(sc) = secs.iter().position(|s| s.panel() == p) {
                out.push(moved(w, p, sc));
            }
        }
        for (sc, s) in secs.iter().enumerate() {
            let Sec::Edit(k) = *s else { continue };
            self.ui.edit_scroll = k * EDIT_ROWS;
            for w in wide::build(&self.wide_model()) {
                // the rows are all there, a section each four: nothing to page
                if !w.fixed && panel_of_x(w.r.x) == P_EDIT && !matches!(w.act, Some(WAct::Scroll(_))) {
                    out.push(moved(w, P_EDIT, sc));
                }
            }
        }
        self.ui.edit_scroll = keep;
        out
    }

    /// The control the platter turns: the dial touched last on PEDAL or EDIT, if it is a dial.
    fn slide_ridden(&self, sec: Sec) -> Option<(usize, usize)> {
        if !matches!(sec, Sec::Pedal | Sec::Edit(_)) {
            return None;
        }
        let (slot, ctl) = (self.ui.slot.min(SLOTS - 1), self.ui.ctl);
        let def = self.def(slot)?;
        (ctl != RAMP && Ui::edit_rows(def).contains(&ctl) && Ui::ctl_switch(def, ctl).is_none()).then_some((slot, ctl))
    }

    pub(crate) fn slide_paint(&mut self) -> Vec<u8> {
        if self.board_count == 0 {
            self.refresh_board();
        }
        let Some((scroll, dark)) = self.slide.as_ref().map(|s| (s.scroll, s.dark)) else { return Vec::new() };
        let ws = self.slide_ws();
        let secs = self.slide_secs();
        let n = secs.len();
        let max_scroll = ((n - 1) as i32 * W) as f32;
        let sc = scroll.clamp(0.0, max_scroll);
        let shared = Arc::clone(&self.sh);
        let p = self.wide_paint(&shared);
        let px = self.core.paint(&ws, sc.round() as i32, &mut |c, r, id| wide::paint_custom(c, r, id, &p));
        let mut c = Canvas { px, w: W, h: H };
        let near = ((sc / W as f32).round() as usize).min(n - 1);
        let acc = crate::ui_kit::wide_kit::accent();
        let sw = BAR_W / n as f32;
        {
            let mut pen = Pen::new(&mut c);
            // the moon
            pen.rect(MOON_RECT.x as f32, MOON_RECT.y as f32, MOON_RECT.w as f32, MOON_RECT.h as f32, kit::BG, 1.0, N_);
            pen.ring(MOON_X, MOON_Y, 12.0, 2.0, kit::INK, 1.0, N_);
            let half: Vec<(f32, f32)> = (0..=24)
                .map(|k| {
                    let a = PI / 2.0 + k as f32 / 24.0 * PI;
                    (MOON_X + 12.0 * a.cos(), MOON_Y + 12.0 * a.sin())
                })
                .collect();
            pen.poly(&half, kit::INK, 1.0);
            // the bar: where you are
            pen.rect(0.0, BAR_RULE as f32, 800.0, (H - BAR_RULE) as f32, kit::BG, 1.0, N_);
            pen.rect(0.0, BAR_RULE as f32, 800.0, 1.0, kit::LINE2, 1.0, N_);
            pen.rect(BAR_X, TRACK_Y as f32, BAR_W, 2.0, kit::LINE2, 1.0, N_);
            let f = (sc / max_scroll.max(1.0)).clamp(0.0, 1.0);
            pen.rect(BAR_X + f * (BAR_W - sw), TRACK_Y as f32 - 3.0, sw, 8.0, acc, 1.0, N_);
        }
        let edits = Self::slide_edits(&secs);
        for (i, s) in secs.iter().enumerate() {
            let on = i == near;
            let face = if on { Face::S14 } else { Face::C14 };
            kit::text(&mut c, &kit::elide(&s.name(edits), face, 0.6, sw as i32 - 4), (BAR_X + (i as f32 + 0.5) * sw) as i32, NAME_Y, face, if on { kit::INK } else { kit::DIM }, 0, 0.6);
        }
        let w = kit::text(&mut c, "PLATTER", 24, READOUT_Y, Face::M14, kit::DIM, -1, 1.0);
        let line = match self.slide_ridden(secs[near]) {
            Some((slot, ctl)) => {
                let def = self.def(slot).expect("a ridden control has a pedal");
                format!("{}  {}", Ui::ctl_name(def, ctl).to_uppercase(), Ui::ctl_text(def, ctl, self.sh.slots[slot].pos(ctl)).to_uppercase())
            }
            None if matches!(secs[near], Sec::Pedal | Sec::Edit(_)) => "TOUCH A DIAL, THEN TURN".to_string(),
            None => "RESTS HERE".to_string(),
        };
        kit::text(&mut c, &kit::elide(&line, Face::S14, 0.5, 500), 24 + w + 14, READOUT_Y, Face::S14, kit::INK, -1, 0.5);
        let mut px = c.px;
        if !dark {
            lighten(&mut px);
        }
        px
    }

    pub(crate) fn slide_pointer(&mut self, x: f32, y: f32) -> bool {
        let Some(mut st) = self.slide.take() else { return false };
        let n = self.slide_secs().len();
        let max_scroll = ((n - 1) as i32 * W) as f32;
        let sw = BAR_W / n as f32;
        let bar_scroll = |x: f32| ((x - BAR_X - sw / 2.0) / (BAR_W - sw) * max_scroll).clamp(0.0, max_scroll);
        if x < 0.0 || y < 0.0 {
            if st.own {
                if st.drag.take().is_some() {
                    st.target = (st.scroll / W as f32).round() * W as f32;
                }
            } else if st.down {
                let ws = self.slide_ws();
                let (_, out) = self.core.pointer_at(&ws, -1.0, -1.0, st.scroll);
                self.apply_wide(out);
            }
            st.down = false;
            st.own = false;
        } else if !st.down {
            st.down = true;
            st.own = true;
            st.drag = None;
            if y >= BAR_HIT as f32 {
                if y >= NAMES_HIT as f32 {
                    let k = ((x - BAR_X) / sw).floor().clamp(0.0, (n - 1) as f32) as usize;
                    st.target = (k as i32 * W) as f32;
                } else {
                    st.scroll = bar_scroll(x);
                    st.target = st.scroll;
                    st.drag = Some(Drag::Bar);
                }
            } else if MOON_RECT.contains(x, y) {
                st.toggle_theme();
            } else {
                let ws = self.slide_ws();
                let (hit, out) = self.core.pointer_at(&ws, x, y, st.scroll);
                self.apply_wide(out);
                if hit {
                    st.own = false;
                } else {
                    // nothing there: the finger moves the view, and the widgets' own finger is let go
                    let (_, out) = self.core.pointer_at(&ws, -1.0, -1.0, st.scroll);
                    self.apply_wide(out);
                    st.drag = Some(Drag::Nav { x, s: st.scroll });
                }
            }
        } else if st.own {
            match st.drag {
                Some(Drag::Bar) => {
                    st.scroll = bar_scroll(x);
                    st.target = st.scroll;
                }
                Some(Drag::Nav { x: x0, s }) => {
                    st.scroll = (s - (x - x0)).clamp(0.0, max_scroll);
                    st.target = st.scroll;
                }
                None => {}
            }
        } else {
            let ws = self.slide_ws();
            let (_, out) = self.core.pointer_at(&ws, x, y, st.scroll);
            self.apply_wide(out);
        }
        self.slide = Some(st);
        true
    }

    /// One frame of the slide: the view, the platter on the dial touched last, R1, and the rest of the hardware as the
    /// panel in view has always taken it.
    pub(crate) fn tick_slide(&mut self, input: &Input) {
        self.core.tick();
        let Some(mut st) = self.slide.take() else { return };
        let secs = self.slide_secs();
        let n = secs.len();
        let max_scroll = ((n - 1) as i32 * W) as f32;
        st.target = st.target.min(max_scroll);
        st.scroll = st.scroll.min(max_scroll);
        if st.drag.is_none() {
            if (st.target - st.scroll).abs() > 0.5 {
                st.scroll += (st.target - st.scroll) * 0.22;
            } else {
                st.scroll = st.target;
            }
        }
        let go = |st: &mut PbSlide, secs: &[Sec], panel: usize| {
            // a panel the app asks for: its first section, or stay when the view is already on one of them
            let at = ((st.target / W as f32).round().max(0.0) as usize).min(secs.len() - 1);
            if secs[at].panel() != panel {
                if let Some(sc) = secs.iter().position(|s| s.panel() == panel) {
                    st.target = (sc as i32 * W) as f32;
                }
            }
        };
        if let Some(p) = self.core.take_focus() {
            go(&mut st, &secs, p);
        }
        let sc = ((st.target / W as f32).round().max(0.0) as usize).min(n - 1);
        let sec = secs[sc];
        if let Sec::Edit(k) = sec {
            self.ui.edit_scroll = k * EDIT_ROWS;
        }
        if sec.panel() != self.seen {
            self.seen = sec.panel();
            self.ui.view = wide::view_of(sec.panel());
        }
        st.motor = Motor::OFF;
        if let Some((slot, ctl)) = self.slide_ridden(sec) {
            let fine = input.shoulders[0];
            let t = Target { id: slot * 64 + ctl, min: 0.0, max: 1.0, per_turn: 0.5, detent: None };
            let cur = self.sh.slots[slot].pos(ctl);
            if let Some(v) = st.ride.step(&input.platter, &t, cur, fine, DT) {
                self.set_norm(slot, ctl, v);
            }
            st.motor = st.ride.motor(&input.platter, &t, fine);
        }
        if input.shoulder_press[1] {
            st.target = (((sc + 1) % n) as i32 * W) as f32;
            self.slide = Some(st);
            return;
        }
        let before = self.ui.view;
        self.hardware(input);
        if self.ui.view != before {
            let p = wide::panel_of_view(self.ui.view);
            self.seen = p;
            go(&mut st, &self.slide_secs(), p);
        }
        self.slide = Some(st);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::apps::pedalboard::board_view as bv;
    use crate::apps::pedalboard::ui::View;
    use crate::ui_kit::wide_kit::Kind;
    use crate::audio_bus::AudioBus;
    use crate::mixer_bus::MixerBus;
    use crate::modbus::ModBus;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static M: AtomicUsize = AtomicUsize::new(0);

    fn app() -> PedalboardApp {
        let dir = std::env::temp_dir().join(format!("pedalboard-slide-{}-{}", std::process::id(), M.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        let mut a = PedalboardApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), dir.clone());
        a.sh.demo.store(true, Ordering::Relaxed);
        a.recall(0);
        a.ui.view = View::Board;
        a.wide_on = true;
        a.slide_able = true;
        a.slide = Some(PbSlide::at(dir.join("slide")));
        frames(&mut a, 3);
        a
    }
    fn frames(a: &mut PedalboardApp, n: usize) {
        for _ in 0..n {
            a.tick(&Input::default());
        }
    }
    fn tap(a: &mut PedalboardApp, x: f32, y: f32) {
        a.slint_pointer_wide(x, y, 0.0);
        frames(a, 2);
        a.slint_pointer_wide(-1.0, -1.0, 0.0);
        frames(a, 2);
    }
    fn goto(a: &mut PedalboardApp, sc: usize) {
        a.slide.as_mut().unwrap().snap(sc);
        frames(a, 2);
    }
    fn differing(a: &[u8], b: &[u8]) -> usize {
        a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count()
    }
    fn save(px: &[u8], name: &str) {
        if let Ok(out) = std::env::var("SLIDE_PICS") {
            let _ = std::fs::create_dir_all(&out);
            if let Ok(f) = std::fs::File::create(std::path::Path::new(&out).join(name)) {
                let mut enc = png::Encoder::new(std::io::BufWriter::new(f), 800, 432);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                if let Ok(mut w) = enc.write_header() {
                    let _ = w.write_image_data(px);
                }
            }
        }
    }
    /// Opens the first pedal of the board and comes back with its slot.
    fn open_first(a: &mut PedalboardApp) -> usize {
        let pos = (0..SLOTS).find(|p| a.def(a.slot_at(*p)).is_some()).expect("the first scene has a pedal");
        let s = a.slot_at(pos);
        a.open_slot(s);
        goto(a, 1);
        s
    }

    #[test]
    fn it_is_a_slide_and_every_section_paints_in_both_looks() {
        let mut a = app();
        assert!(a.wide().is_some() && a.wide_modal() && a.wide_own_bar() && a.platter().is_some());
        open_first(&mut a);
        for dark in [true, false] {
            a.slide.as_mut().unwrap().dark = dark;
            let secs = a.slide_secs();
            assert_eq!(a.wide().unwrap().count(), secs.len());
            let edits = PedalboardApp::slide_edits(&secs);
            let mut shots: Vec<Vec<u8>> = Vec::new();
            for (sc, s) in secs.iter().enumerate() {
                goto(&mut a, sc);
                let px = a.paint_window(0, 800, 432);
                assert_eq!(px.len(), 800 * 432 * 4);
                let bg = [px[4 * 5], px[4 * 5 + 1], px[4 * 5 + 2]];
                let ink = px.chunks(4).filter(|p| [p[0], p[1], p[2]] != bg).count();
                assert!(ink > 3000, "{}: {ink} marked pixels", s.name(edits));
                save(&px, &format!("pedalboard-{sc}-{}-{}.png", s.name(edits).to_lowercase().replace(' ', "-"), if dark { "dark" } else { "light" }));
                shots.push(px);
            }
            for i in 0..shots.len() {
                for j in i + 1..shots.len() {
                    assert!(differing(&shots[i], &shots[j]) > 1500, "sections {i} and {j} differ");
                }
            }
        }
        // the light look is light and the dark one dark
        let px = a.paint_window(0, 800, 432);
        assert!(px[4 * (800 * 200 + 2)] > 200, "the light ground");
        a.slide.as_mut().unwrap().dark = true;
        let px = a.paint_window(0, 800, 432);
        assert!(px[4 * (800 * 200 + 2)] < 40, "the dark ground");
        // between two sections it paints too, and only one section's widgets show at rest
        a.slide.as_mut().unwrap().scroll = 400.0;
        assert_eq!(a.paint_window(0, 800, 432).len(), 800 * 432 * 4);
        let ws = a.slide_ws();
        for w in ws.iter().filter(|w| !w.fixed) {
            let sc = w.r.x.div_euclid(W);
            assert!(w.r.x >= sc * W && w.r.x + w.r.w <= (sc + 1) * W, "a widget stays inside its section: {:?}", w.r);
            assert!(w.r.y + w.r.h <= BAR_RULE, "a widget stays above the bar: {:?}", w.r);
        }
    }

    #[test]
    fn edit_grows_with_the_pedal_and_every_row_is_on_a_section() {
        let mut a = app();
        let slot = open_first(&mut a);
        let def = a.def(slot).unwrap();
        let rows = Ui::edit_rows(def);
        let secs = a.slide_secs();
        assert_eq!(PedalboardApp::slide_edits(&secs), rows.len().div_ceil(EDIT_ROWS).clamp(1, 4));
        let ws = a.slide_ws();
        assert!(!ws.iter().any(|w| matches!(w.act, Some(WAct::Scroll(_)))), "nothing pages");
        for i in rows.iter().filter(|i| **i != RAMP) {
            assert!(ws.iter().any(|w| !w.fixed && matches!(w.kind, Kind::Slider { id, .. } if id == *i) && secs[w.r.x.div_euclid(W) as usize].panel() == P_EDIT), "control {i} has a row on an EDIT section");
        }
        // an empty slot has one EDIT section
        let empty = (0..SLOTS).find(|s| a.def(*s).is_none()).expect("an empty slot");
        a.ui.slot = empty;
        assert_eq!(PedalboardApp::slide_edits(&a.slide_secs()), 1);
    }

    #[test]
    fn a_pedal_on_the_board_opens_its_section_and_a_row_far_along_sets_its_control() {
        let mut a = app();
        let pos = (0..SLOTS).find(|p| a.def(a.slot_at(*p)).is_some()).unwrap();
        let (bx, by) = bv::board_rect(pos);
        tap(&mut a, (INSET + bx + 30) as f32, (bv::BOARD_Y + by + 20) as f32);
        frames(&mut a, 90);
        assert_eq!(a.slide.as_ref().unwrap().scroll, 800.0, "the pedal's section came into view");
        let slot = a.ui.slot;
        assert_eq!(slot, a.slot_at(pos));
        // the last EDIT section: a tap on its first slider row only selects it, a drag along it sets it
        let secs = a.slide_secs();
        let last = secs.iter().rposition(|s| matches!(s, Sec::Edit(_))).unwrap();
        goto(&mut a, last);
        let ws = a.slide_ws();
        let (r, id) = ws.iter().find_map(|w| match w.kind {
            Kind::Slider { id, .. } if !w.fixed && w.r.x.div_euclid(W) as usize == last && id < RAMP => Some((w.r, id)),
            _ => None,
        }).expect("a control row on the last EDIT section");
        let view = (last as i32 * W) as f32;
        let y = r.y as f32 + r.h as f32 / 2.0;
        let (left, right) = (r.x as f32 - view + 3.0, r.x as f32 - view + r.w as f32 - 3.0);
        let before = a.sh.slots[slot].pos(id);
        tap(&mut a, right, y);
        assert_eq!(a.sh.slots[slot].pos(id), before, "a tap selects control {id} and leaves it");
        assert_eq!(a.ui.ctl, id, "and the tap selected it");
        let drag = |a: &mut PedalboardApp, from: f32, to: f32| {
            a.wide_tap = None; // later than a double tap
            a.slint_pointer_wide(from, y, 0.0);
            for k in 1..=8 {
                a.slint_pointer_wide(from + (to - from) * k as f32 / 8.0, y, 0.0);
            }
            a.slint_pointer_wide(-1.0, -1.0, 0.0);
            frames(a, 2);
            a.sh.slots[slot].pos(id)
        };
        let lo = drag(&mut a, right, left);
        let hi = drag(&mut a, left, right);
        assert!(hi > lo, "control {id} went from {lo} to {hi} with the finger dragged along it");
    }

    #[test]
    fn the_bar_the_moon_r1_and_a_finger_on_nothing() {
        let mut a = app();
        let n = a.slide_secs().len();
        let was = a.paint_window(0, 800, 432);
        tap(&mut a, MOON_X, MOON_Y);
        assert!(differing(&was, &a.paint_window(0, 800, 432)) > 20000, "the moon swaps the look");
        assert!(load_theme(&a.slide.as_ref().unwrap().dir).is_some(), "and the choice is kept");
        tap(&mut a, BAR_X + 3.5 * BAR_W / n as f32, NAMES_HIT as f32 + 8.0);
        frames(&mut a, 90);
        assert_eq!(a.slide.as_ref().unwrap().scroll, 2400.0, "a name on the bar goes there");
        assert_eq!(a.ui.view, wide::view_of(a.slide_secs()[3].panel()), "and the hardware works on that panel");
        for k in 0..n {
            let mut i = Input::default();
            i.shoulder_press[1] = true;
            a.tick(&i);
            frames(&mut a, 90);
            assert_eq!(a.slide.as_ref().unwrap().scroll, (((4 + k) % n) as i32 * 800) as f32, "R1 number {k}");
        }
        // a finger on nothing drags the view and it settles on a section
        goto(&mut a, 0);
        a.slint_pointer_wide(780.0, 200.0, 0.0);
        a.slint_pointer_wide(300.0, 200.0, 0.0);
        a.slint_pointer_wide(-1.0, -1.0, 0.0);
        frames(&mut a, 90);
        assert_eq!(a.slide.as_ref().unwrap().scroll, 800.0);
        // and the next press is a press again (the widgets' finger was let go)
        goto(&mut a, 0);
        let mute = a.sh.mute.load(Ordering::Relaxed);
        tap(&mut a, 356.0, 24.0);
        assert_ne!(a.sh.mute.load(Ordering::Relaxed), mute, "MUTE along the top answers");
    }

    #[test]
    fn the_platter_turns_the_dial_touched_last() {
        let mut a = app();
        let slot = open_first(&mut a);
        let def = a.def(slot).unwrap();
        let ctl = Ui::edit_rows(def).into_iter().find(|i| *i != RAMP && Ui::ctl_switch(def, *i).is_none()).expect("a dial");
        a.ui.ctl = ctl;
        a.set_norm(slot, ctl, 0.3);
        let before = a.sh.slots[slot].pos(ctl);
        let mut angle = 0.0f64;
        for k in 0..40u64 {
            let mut i = Input::default();
            angle += 0.08;
            i.platter = crate::platter::Reading { angle, velocity: 2.4, touched: true, present: true, stamp_us: k * 33_000 };
            a.tick(&i);
        }
        let after = a.sh.slots[slot].pos(ctl);
        assert!(after > before + 0.1, "half a turn and more took the dial from {before} to {after}");
        // on the board the platter rests
        goto(&mut a, 0);
        let mut i = Input::default();
        i.platter = crate::platter::Reading { angle: angle + 1.0, velocity: 2.4, touched: true, present: true, stamp_us: 41 * 33_000 };
        a.tick(&i);
        assert_eq!(a.sh.slots[slot].pos(ctl), after);
        assert_eq!(a.platter(), Some(Motor::OFF));
    }
}
