//! Podcast's slide, the "Towers" look: the desk as one long slide with no menu to dive into.
//!
//! The sections are the panels of the wide canvas (`wide.rs`: one widget list is picture and touch map), each alone in
//! the window: ON AIR (HOME), MIX, PADS, PROCESS, CLEANUP, SHOW and RECORD. ON AIR is drawn the Towers way: the eight
//! channels as tall segmented towers (the top segments in the accent, a line across the master at the loudness target)
//! take the wide place, and the loudness reading sits beside them. The title, the status, REC and MARK stay put along
//! the top; the bar along the bottom says where you are and what the platter is on. The moon swaps the dark look for a
//! light one (the finished picture's lightness is turned over, the hues kept) and remembers it in `theme.txt`.
//!
//! The platter is Podcast's as before (it rides the focused fader or slider, `ride.rs`). R1 goes to the next section,
//! the D-pad's up and down hop a section.

use super::dsp::lin_to_db;
use super::params::*;
use super::wide::{self, Act, Paint, C_LUFS, C_METERS, P_AIR};
use super::PodcastApp;
use crate::app::Input;
use crate::apps::beads::ui::{Bl, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::{load_theme, save_theme, system_dark, BAR_W, BAR_X};
use crate::ui_kit::wide_kit::{accent, panel_x, Kind, Rect, Wd, DIM, GAP, INK, LINE, PANEL_W, TILE, WHITE};
use crate::ui_kit::{self as kit, text as draw_text, Face};
use std::f32::consts::PI;
use std::path::PathBuf;

const N_: Bl = Bl::Normal;
const W: i32 = 800;
const H: i32 = 432;
pub const N_SEC: usize = 7;
pub const NAMES: [&str; N_SEC] = ["ON AIR", "MIX", "PADS", "PROCESS", "CLEANUP", "SHOW", "RECORD"];
/// Where a section's 704 px of widgets start in its 800 px.
pub const INSET: i32 = (W - PANEL_W) / 2;
/// The bar: ON AIR's last line reaches y 372.
pub const BAR_RULE: i32 = 372;
const READOUT_Y: i32 = 391;
const TRACK_Y: i32 = 401;
const NAME_Y: i32 = 425;
pub const BAR_HIT: i32 = 395;
pub const NAMES_HIT: i32 = 409;
pub const MOON_X: f32 = 776.0;
pub const MOON_Y: f32 = 24.0;
pub const MOON_RECT: Rect = Rect::new(752, 0, 48, 48);
const LIGHT_BG: [i32; 3] = [0xf0, 0xee, 0xe8];

static PANELS: [Panel; N_SEC] = [Panel { name: "ON AIR", width: W }, Panel { name: "MIX", width: W }, Panel { name: "PADS", width: W }, Panel { name: "PROCESS", width: W }, Panel { name: "CLEANUP", width: W }, Panel { name: "SHOW", width: W }, Panel { name: "RECORD", width: W }];
pub static SPEC: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    Bar,
    Nav { x: f32, s: f32 },
}

/// What the slide remembers between frames.
pub struct PcSlide {
    pub scroll: f32,
    pub target: f32,
    pub dark: bool,
    pub dir: PathBuf,
    drag: Option<Drag>,
    down: bool,
    /// The finger that is down belongs to the bar, the moon or the background, not to a widget.
    own: bool,
}

impl PcSlide {
    pub fn new() -> PcSlide {
        PcSlide::at(crate::util::saves_dir().join(crate::util::instance::save_key("podcast")))
    }
    pub fn at(dir: PathBuf) -> PcSlide {
        let dark = load_theme(&dir).unwrap_or_else(system_dark);
        PcSlide { scroll: 0.0, target: 0.0, dark, dir, drag: None, down: false, own: false }
    }
    pub fn snap(&mut self, sc: usize) {
        self.target = (sc.min(N_SEC - 1) as i32 * W) as f32;
        self.scroll = self.target;
    }
    pub fn goto(&mut self, sc: usize) {
        self.target = (sc.min(N_SEC - 1) as i32 * W) as f32;
    }
    pub fn section(&self) -> usize {
        ((self.target / W as f32).round().max(0.0) as usize).min(N_SEC - 1)
    }
    pub fn toggle_theme(&mut self) {
        self.dark = !self.dark;
        let _ = save_theme(&self.dir, self.dark);
    }
}

impl Default for PcSlide {
    fn default() -> Self {
        PcSlide::new()
    }
}

fn panel_of_x(x: i32) -> usize {
    (x.max(0) / (PANEL_W + GAP)) as usize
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

/// The segments of a tower: how many, and how many of them a level in dB lights (the range is -60 to 0).
pub const SEGS: i32 = 12;
pub fn lit_segs(db: f32) -> i32 {
    (((db + 60.0) / 60.0).clamp(0.0, 1.0) * SEGS as f32).ceil() as i32
}

/// The eight towers: seven channels and the master, each a stack of segments lit to its level, the top two in the
/// accent, the gain reduction as a thin strip down from the top, a white line across the master at the loudness target.
fn towers(c: &mut Canvas, r: Rect, p: &Paint) {
    kit::tile(c, r.x, r.y, r.w, r.h, 8.0, TILE);
    let n = N_CH + 1;
    let (x0, y0, h) = (r.x + 14, r.y + 12, r.h - 42);
    let w = (r.w - 28) / n as i32;
    let pitch = h / SEGS;
    for k in 0..n {
        let x = x0 + k as i32 * w;
        let db = lin_to_db(p.sh.peak[k].get());
        let lit = if db > -60.0 { lit_segs(db) } else { 0 };
        for j in 0..SEGS {
            let y = y0 + h - (j + 1) * pitch;
            let col = if j >= lit { LINE } else if j >= SEGS - 2 { accent() } else { INK };
            c.rect(x + 6, y + 1, w - 12, pitch - 3, col);
        }
        if k < N_CH {
            let gr = p.sh.comp_red[k].get().min(20.0) / 20.0;
            if gr > 0.01 {
                c.rect(x + 1, y0, 3, (gr * h as f32) as i32, accent());
            }
        } else {
            let target = TARGETS[p.sh.pick(G_TARGET).min(3)];
            let ty = y0 + h - (((target + 60.0) / 60.0).clamp(0.0, 1.0) * h as f32) as i32;
            c.rect(x + 2, ty - 1, w - 4, 3, WHITE);
        }
        let tag: String = if k < N_CH { p.names.get(k).map(|n| n.chars().take(5).collect::<String>().to_uppercase()).unwrap_or_default() } else { "MAST".to_string() };
        draw_text(c, &tag, x + w / 2, r.y + r.h - 12, Face::S14, if k == p.sel_ch { accent() } else { DIM }, 0, 0.0);
    }
}

/// The loudness beside the towers: the short-term number large, the target, a bar from -40 to -6, and the three other
/// readings on one line.
fn loudness(c: &mut Canvas, r: Rect, p: &Paint) {
    kit::tile(c, r.x, r.y, r.w, r.h, 8.0, TILE);
    let sh = p.sh;
    let st = sh.short_term.get();
    let target = TARGETS[sh.pick(G_TARGET).min(3)];
    let near = st > -90.0 && (st - target).abs() <= 1.5;
    let col = if near { accent() } else { INK };
    draw_text(c, "SHORT TERM", r.x + 14, r.y + 24, Face::S14, DIM, -1, 1.0);
    draw_text(c, &format!("TARGET {target:.0}"), r.x + r.w - 14, r.y + 24, Face::S14, DIM, 1, 1.0);
    let txt = if st > -90.0 { format!("{st:.1}") } else { "--.-".to_string() };
    draw_text(c, &txt, r.x + r.w / 2, r.y + 72, Face::C46, col, 0, 0.0);
    let (bx, bw, by) = (r.x + 14, r.w - 28, r.y + 84);
    c.rect(bx, by, bw, 12, LINE);
    let pos = |v: f32| bx + (((v + 40.0) / 34.0).clamp(0.0, 1.0) * bw as f32) as i32;
    if st > -90.0 {
        c.rect(bx, by, (pos(st) - bx).max(1), 12, col);
    }
    c.rect(pos(target) - 1, by - 4, 3, 20, WHITE);
    for (k, (name, v)) in [("M", sh.momentary.get()), ("I", sh.integrated.get()), ("TP", sh.true_peak.get())].iter().enumerate() {
        let x = r.x + 14 + k as i32 * ((r.w - 28) / 3);
        let s = if *v > -90.0 { format!("{name} {v:.1}") } else { format!("{name} --") };
        draw_text(c, &s, x, r.y + r.h - 14, Face::M14, if k == 2 && *v > -1.0 { accent() } else { INK }, -1, 0.0);
    }
}

impl PodcastApp {
    /// The widgets of every section, on a canvas of 800 px sections (the row along the top stays in window pixels).
    /// While a name is being typed the keyboard is all there is, as on the wide canvas.
    pub(crate) fn slide_ws(&self) -> Vec<Wd<Act>> {
        let mut ws = self.wide_ws();
        if self.kb.is_some() {
            return ws;
        }
        for w in ws.iter_mut() {
            if w.fixed {
                // MARK gives the moon its corner
                if w.act == Some(Act::Mark) {
                    w.r.w = w.r.w.min(96);
                }
                continue;
            }
            let p = panel_of_x(w.r.x);
            let local = w.r.x - panel_x(p);
            w.r.x = p as i32 * W + INSET + local;
            if p == P_AIR {
                // the towers take the wide place, the loudness the narrow one
                match w.kind {
                    Kind::Custom { id, .. } if id == C_METERS => {
                        w.r.x = INSET;
                        w.r.w = 420;
                    }
                    Kind::Custom { id, .. } if id == C_LUFS => {
                        w.r.x = INSET + 436;
                        w.r.w = 268;
                    }
                    _ => {}
                }
            }
        }
        ws
    }

    pub(crate) fn slide_paint(&mut self) -> Vec<u8> {
        let Some((scroll, dark)) = self.slide.as_ref().map(|s| (s.scroll, s.dark)) else { return Vec::new() };
        let ws = self.slide_ws();
        let typing = self.kb.is_some();
        let max_scroll = ((N_SEC - 1) as i32 * W) as f32;
        let sc = scroll.clamp(0.0, max_scroll);
        let names: Vec<String> = (0..N_CH).map(|c| self.sh.ch_name(c)).collect();
        let pc = Paint { sh: &self.sh, sel_ch: self.sel_ch.min(N_CH), last: self.last.as_ref(), secs: self.secs, armed: self.ft.filter(|f| f.armed).map(|f| f.ch), lock: self.sh.on(G_FADER_LOCK), names: &names, mp3: self.mp3_busy.load(std::sync::atomic::Ordering::Relaxed).then(|| self.mp3_prog.fraction()) };
        let px = self.core.paint(&ws, if typing { 0 } else { sc.round() as i32 }, &mut |c, r, id| match id {
            C_METERS => towers(c, r, &pc),
            C_LUFS => loudness(c, r, &pc),
            _ => wide::paint_custom(c, r, id, &pc),
        });
        let mut c = Canvas { px, w: W, h: H };
        if !typing {
            let near = ((sc / W as f32).round() as usize).min(N_SEC - 1);
            let sw = BAR_W / N_SEC as f32;
            {
                let mut pen = Pen::new(&mut c);
                pen.rect(MOON_RECT.x as f32, MOON_RECT.y as f32, MOON_RECT.w as f32, MOON_RECT.h as f32, kit::BG, 1.0, N_);
                pen.ring(MOON_X, MOON_Y, 12.0, 2.0, kit::INK, 1.0, N_);
                let half: Vec<(f32, f32)> = (0..=24)
                    .map(|k| {
                        let a = PI / 2.0 + k as f32 / 24.0 * PI;
                        (MOON_X + 12.0 * a.cos(), MOON_Y + 12.0 * a.sin())
                    })
                    .collect();
                pen.poly(&half, kit::INK, 1.0);
                pen.rect(0.0, BAR_RULE as f32, 800.0, (H - BAR_RULE) as f32, kit::BG, 1.0, N_);
                pen.rect(0.0, BAR_RULE as f32, 800.0, 1.0, kit::LINE2, 1.0, N_);
                pen.rect(BAR_X, TRACK_Y as f32, BAR_W, 2.0, kit::LINE2, 1.0, N_);
                let f = (sc / max_scroll.max(1.0)).clamp(0.0, 1.0);
                pen.rect(BAR_X + f * (BAR_W - sw), TRACK_Y as f32 - 3.0, sw, 8.0, accent(), 1.0, N_);
            }
            for (i, name) in NAMES.iter().enumerate() {
                let on = i == near;
                let face = if on { Face::S14 } else { Face::C14 };
                kit::text(&mut c, name, (BAR_X + (i as f32 + 0.5) * sw) as i32, NAME_Y, face, if on { kit::INK } else { kit::DIM }, 0, 0.6);
            }
            let w = kit::text(&mut c, "PLATTER", 24, READOUT_Y, Face::M14, kit::DIM, -1, 1.0);
            let line = match self.focus_target() {
                Some((t, label)) => format!("{label}  {}", show(t.id, self.sh.p(t.id)).to_uppercase()),
                None => "RESTS: TOUCH A FADER OR A SLIDER".to_string(),
            };
            kit::text(&mut c, &kit::elide(&line, Face::S14, 0.5, 560), 24 + w + 14, READOUT_Y, Face::S14, kit::INK, -1, 0.5);
        }
        let mut px = c.px;
        if !dark {
            lighten(&mut px);
        }
        px
    }

    pub(crate) fn slide_pointer(&mut self, x: f32, y: f32) -> bool {
        let Some(mut st) = self.slide.take() else { return false };
        let max_scroll = ((N_SEC - 1) as i32 * W) as f32;
        let sw = BAR_W / N_SEC as f32;
        let bar_scroll = |x: f32| ((x - BAR_X - sw / 2.0) / (BAR_W - sw) * max_scroll).clamp(0.0, max_scroll);
        let typing = self.kb.is_some();
        let view = if typing { 0.0 } else { st.scroll };
        if x < 0.0 || y < 0.0 {
            if st.own {
                if st.drag.take().is_some() {
                    st.target = (st.scroll / W as f32).round() * W as f32;
                }
            } else if st.down {
                let ws = self.slide_ws();
                let (_, out) = self.core.pointer_at(&ws, -1.0, -1.0, view);
                self.apply_wide(out);
            }
            st.down = false;
            st.own = false;
        } else if !st.down {
            st.down = true;
            st.own = !typing;
            st.drag = None;
            if typing {
                let ws = self.slide_ws();
                let (_, out) = self.core.pointer_at(&ws, x, y, 0.0);
                self.apply_wide(out);
            } else if y >= BAR_HIT as f32 {
                if y >= NAMES_HIT as f32 {
                    st.goto(((x - BAR_X) / sw).floor().clamp(0.0, (N_SEC - 1) as f32) as usize);
                } else {
                    st.scroll = bar_scroll(x);
                    st.target = st.scroll;
                    st.drag = Some(Drag::Bar);
                }
            } else if MOON_RECT.contains(x, y) {
                st.toggle_theme();
            } else {
                let ws = self.slide_ws();
                let (hit, out) = self.core.pointer_at(&ws, x, y, view);
                self.apply_wide(out);
                if hit {
                    st.own = false;
                } else {
                    // nothing there: the finger moves the view, and the widgets' own finger is let go
                    let (_, out) = self.core.pointer_at(&ws, -1.0, -1.0, view);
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
            let (_, out) = self.core.pointer_at(&ws, x, y, view);
            self.apply_wide(out);
        }
        self.slide = Some(st);
        true
    }

    /// One frame of the slide: the view, R1 and the D-pad's hop. Gives back the input the desk's own frame sees, with
    /// what the slide used taken out.
    pub(crate) fn slide_tick(&mut self, input: &Input) -> Input {
        let mut i2 = input.clone();
        let Some(mut st) = self.slide.take() else { return i2 };
        if st.drag.is_none() {
            if (st.target - st.scroll).abs() > 0.5 {
                st.scroll += (st.target - st.scroll) * 0.22;
            } else {
                st.scroll = st.target;
            }
        }
        if self.kb.is_none() {
            let sc = st.section();
            if input.shoulder_press[1] {
                st.goto((sc + 1) % N_SEC);
            }
            if input.navigation_steps != 0 {
                st.goto((sc as i32 + input.navigation_steps.signum()).clamp(0, N_SEC as i32 - 1) as usize);
            }
        }
        i2.shoulder_press[1] = false;
        i2.navigation_steps = 0;
        self.slide = Some(st);
        i2
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{rig, Rig};
    use super::*;
    use crate::app::App;
    use std::sync::atomic::Ordering::Relaxed;

    fn slide_rig(tag: &str) -> Rig {
        let mut r = rig();
        let dir = r.dir.join(format!("slide-{tag}"));
        let _ = std::fs::remove_dir_all(&dir);
        r.a.slide = Some(PcSlide::at(dir));
        frames(&mut r, 3);
        r
    }
    fn frames(r: &mut Rig, n: usize) {
        for _ in 0..n {
            r.a.tick(&Input::default());
        }
    }
    fn tap(r: &mut Rig, x: f32, y: f32) {
        r.a.slint_pointer_wide(x, y, 0.0);
        frames(r, 2);
        r.a.slint_pointer_wide(-1.0, -1.0, 0.0);
        frames(r, 2);
    }
    fn goto(r: &mut Rig, sc: usize) {
        r.a.slide.as_mut().unwrap().snap(sc);
        frames(r, 2);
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

    #[test]
    fn it_is_a_slide_and_every_section_paints_in_both_looks() {
        let mut r = slide_rig("paint");
        assert!(r.a.wide().is_some() && r.a.wide_modal() && r.a.wide_own_bar() && r.a.platter().is_some());
        assert_eq!(r.a.wide().unwrap().count(), N_SEC);
        // something on the towers: levels on three channels and the master
        for (k, v) in [(0usize, 0.5f32), (1, 0.9), (5, 0.1), (N_CH, 0.6)] {
            r.a.sh.peak[k].set(v);
        }
        for dark in [true, false] {
            r.a.slide.as_mut().unwrap().dark = dark;
            let mut shots: Vec<Vec<u8>> = Vec::new();
            for sc in 0..N_SEC {
                r.a.slide.as_mut().unwrap().snap(sc);
                let px = r.a.paint_window(0, 800, 432);
                assert_eq!(px.len(), 800 * 432 * 4);
                let bg = [px[4 * 2], px[4 * 2 + 1], px[4 * 2 + 2]];
                let ink = px.chunks(4).filter(|p| [p[0], p[1], p[2]] != bg).count();
                assert!(ink > 3000, "{}: {ink} marked pixels", NAMES[sc]);
                save(&px, &format!("podcast-{sc}-{}-{}.png", NAMES[sc].to_lowercase().replace(' ', "-"), if dark { "dark" } else { "light" }));
                shots.push(px);
            }
            for i in 0..shots.len() {
                for j in i + 1..shots.len() {
                    assert!(differing(&shots[i], &shots[j]) > 1500, "sections {i} and {j} differ");
                }
            }
        }
        assert!(r.a.paint_window(0, 800, 432)[4 * (800 * 200 + 2)] > 200, "the light ground");
        // every widget stays inside its section and above the bar; the towers have the wide place on ON AIR
        let ws = r.a.slide_ws();
        for w in ws.iter().filter(|w| !w.fixed) {
            let sc = w.r.x.div_euclid(W);
            assert!(w.r.x >= sc * W && w.r.x + w.r.w <= (sc + 1) * W, "a widget stays inside its section: {:?}", w.r);
            assert!(w.r.y + w.r.h <= BAR_RULE, "a widget stays above the bar: {:?}", w.r);
        }
        let tw = ws.iter().find(|w| matches!(w.kind, Kind::Custom { id, .. } if id == C_METERS)).unwrap();
        let lu = ws.iter().find(|w| matches!(w.kind, Kind::Custom { id, .. } if id == C_LUFS)).unwrap();
        assert!(tw.r.w > lu.r.w && tw.r.x + tw.r.w <= lu.r.x && !tw.r.overlaps(&lu.r));
    }

    #[test]
    fn a_tower_lights_by_its_level() {
        assert_eq!(lit_segs(-60.0), 0);
        assert_eq!(lit_segs(0.0), SEGS);
        assert_eq!(lit_segs(6.0), SEGS);
        assert!(lit_segs(-30.0) == SEGS / 2);
        assert!(lit_segs(-59.0) >= 1, "anything above the floor lights the first segment");
        // a louder channel paints more of its tower
        let mut r = slide_rig("towers");
        r.a.slide.as_mut().unwrap().dark = true;
        let quiet = r.a.paint_window(0, 800, 432);
        r.a.sh.peak[2].set(1.0);
        let loud = r.a.paint_window(0, 800, 432);
        assert!(differing(&quiet, &loud) > 800, "MIC 3's tower filled");
    }

    #[test]
    fn the_desk_still_answers_and_the_bar_the_moon_and_r1_move_the_view() {
        let mut r = slide_rig("touch");
        // REC along the top (the first press arms nothing here: it starts a take)
        assert!(!r.a.sh.rec_on.load(Relaxed));
        tap(&mut r, 520.0, 24.0);
        assert!(r.a.sh.rec_on.load(Relaxed), "REC started a take");
        // a button of a later section, found in the list and pressed where it is drawn
        goto(&mut r, 2);
        let ws = r.a.slide_ws();
        let w = ws.iter().find(|w| w.act == Some(Act::Bank(2))).expect("the third pad bank's button");
        let (cx, cy) = w.r.center();
        tap(&mut r, cx - 1600.0, cy);
        assert_eq!(r.a.bank, 2, "the bank button on PADS answers");
        // the moon, the bar, R1, the D-pad
        let was = r.a.paint_window(0, 800, 432);
        tap(&mut r, MOON_X, MOON_Y);
        assert!(differing(&was, &r.a.paint_window(0, 800, 432)) > 20000, "the moon swaps the look");
        assert!(load_theme(&r.a.slide.as_ref().unwrap().dir).is_some());
        tap(&mut r, BAR_X + 4.5 * BAR_W / N_SEC as f32, NAMES_HIT as f32 + 8.0);
        frames(&mut r, 90);
        assert_eq!(r.a.slide.as_ref().unwrap().scroll, 3200.0, "a name on the bar goes there");
        for k in 0..N_SEC {
            let mut i = Input::default();
            i.shoulder_press[1] = true;
            r.a.tick(&i);
            frames(&mut r, 90);
            assert_eq!(r.a.slide.as_ref().unwrap().scroll, (((5 + k) % N_SEC) as i32 * 800) as f32, "R1 number {k}");
        }
        let mut i = Input::default();
        i.navigation_steps = 1;
        r.a.tick(&i);
        frames(&mut r, 90);
        assert_eq!(r.a.slide.as_ref().unwrap().scroll, 4000.0, "the D-pad hops a section");
        // a finger on nothing drags the view
        goto(&mut r, 0);
        r.a.slint_pointer_wide(790.0, 300.0, 0.0);
        r.a.slint_pointer_wide(300.0, 300.0, 0.0);
        r.a.slint_pointer_wide(-1.0, -1.0, 0.0);
        frames(&mut r, 90);
        assert_eq!(r.a.slide.as_ref().unwrap().scroll, 800.0);
        // stop the take so nothing is left writing
        r.a.stop_take();
    }
}
