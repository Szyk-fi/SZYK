//! The four screens: LOOPS, SCENE, SPACE and PLATTER, drawn on the canvas with the baked Barlow faces. Flat tiles on
//! black, no gradients or shadows, nothing under 14 px, every touch target 48 px or more.

use super::control::hand_curve;
use super::horizon::{horizon, Horizon};
use super::*;
use crate::app::music_scales;
use kit::Face;
use std::f32::consts::TAU;

pub type Rect = (i32, i32, i32, i32);

pub const LANE_X0: i32 = 118;
pub const AXIS_W: i32 = 420;
pub const GRAPH_X: i32 = 118;
pub const GRAPH_W: i32 = 662;
pub const SPEED_PAD: f32 = 26.0;
const DARK: u32 = 0x0B0B0B;
const BLOCK: u32 = 0x8F8B83;
const WHITE: u32 = 0xFFFFFF;

pub fn tab_rect(i: usize) -> Rect {
    (12 + i as i32 * 194, 384, 190, 48)
}
pub fn play_rect() -> Rect {
    (586, 0, 100, 40)
}
pub fn menu_rect() -> Rect {
    (688, 0, 100, 40)
}
pub fn voice_rect(v: usize) -> Rect {
    (12, 40 + v as i32 * 50, 580, 48)
}
pub fn horizon_rect() -> Rect {
    (604, 40, 184, 110)
}
pub fn weather_rect() -> Rect {
    (604, 156, 184, 56)
}
pub fn hands_rect() -> Rect {
    (604, 218, 184, 108)
}
pub fn rec_rect() -> Rect {
    (604, 332, 184, 48)
}
pub fn chip_rect(k: usize) -> Rect {
    (12 + k as i32 * 112, 40, 108, 48)
}
pub fn new_rect() -> Rect {
    (460, 40, 72, 48)
}
pub fn page_rect() -> Rect {
    (536, 40, 68, 48)
}
pub fn length_rect() -> Rect {
    (612, 40, 176, 48)
}
pub fn events_rect() -> Rect {
    (GRAPH_X, 94, GRAPH_W, 36)
}
pub fn lane_rect(l: usize) -> Rect {
    (GRAPH_X, 134 + l as i32 * 50, GRAPH_W, 46)
}
pub fn lane_label_rect(l: usize) -> Rect {
    (12, 134 + l as i32 * 50, 100, 46)
}
pub fn space_tile(k: usize) -> Rect {
    (12 + (k as i32 % 2) * 196, 40 + (k as i32 / 2) * 54, 190, 50)
}
pub fn echo_rect(e: usize) -> Rect {
    (12 + e as i32 * 134, 278, 128, 48)
}
pub fn tail_rect(k: usize) -> Rect {
    (12 + k as i32 * 98, 332, 94, 48)
}
pub fn hand_panel(h: usize) -> Rect {
    if h == 0 {
        (412, 40, 182, 340)
    } else {
        (602, 40, 186, 340)
    }
}
pub fn mode_rect(k: usize) -> Rect {
    (304 + (k as i32 % 2) * 244, 40 + (k as i32 / 2) * 66, 238, 60)
}
pub fn speed_rect() -> Rect {
    (304, 176, 484, 82)
}
pub fn hist_rect() -> Rect {
    (304, 264, 484, 62)
}
pub fn pitch_rect(k: usize) -> Rect {
    (304 + k as i32 * 244, 332, if k == 0 { 238 } else { 240 }, 48)
}

/// The LOOPS screen's bottom strip: the PRESET value, a page key, then five of the chosen voice's settings.
pub fn preset_rect() -> Rect {
    (12, 342, 130, 40)
}
pub fn vpage_rect() -> Rect {
    (146, 342, 52, 40)
}
pub fn vparam_rect(k: usize) -> Rect {
    (202 + k as i32 * 79, 342, 74, 40)
}
/// The short words of `VPARAMS`, in its order.
pub const VPARAM_WORDS: [&str; 10] = ["SOURCE", "LENGTH", "PHRASE", "OFFSET", "LEVEL", "PAN", "OCTAVE", "PASS", "AGE", "REST"];

/// m:ss, or h:mm:ss from an hour on.
pub fn clock_text(secs: f32) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub fn note_name(midi: i32) -> String {
    format!("{}{}", music_scales::ROOT_NAMES[midi.rem_euclid(12) as usize], midi.div_euclid(12) - 1)
}

/// What one tape speed means for the pitch, in words.
pub fn pitch_words(speed: f32, lock: bool) -> String {
    if lock {
        return "pitch kept".to_string();
    }
    let st = 12.0 * speed.abs().max(0.01).log2();
    for (target, name) in [(-24.0, "two octaves down"), (-12.0, "one octave down"), (0.0, "normal pitch"), (12.0, "one octave up")] {
        if (st - target).abs() < 0.35 {
            return name.to_string();
        }
    }
    format!("{st:+.1} semitones")
}

fn t(c: &mut Canvas, s: &str, x: i32, y: i32, face: Face, rgb: u32, align: i8) -> i32 {
    kit::text(c, s, x, y, face, rgb, align, if face == Face::C24 || face == Face::C46 { 0.5 } else { 0.0 })
}

fn tile(c: &mut Canvas, r: Rect, rgb: u32) {
    kit::tile(c, r.0, r.1, r.2, r.3, 8.0, rgb);
}

fn outline(c: &mut Canvas, r: Rect, rgb: u32) {
    c.rrect_line(r.0, r.1, r.2, r.3, 8.0, 2.0, rgb);
}

impl FathomApp {
    /// The loops that are on, as the horizon sees them.
    pub fn lens(&self) -> Vec<i32> {
        (0..self.nv()).filter(|v| self.sh.vget(*v, V_ON) != 0).map(|v| self.sh.vget(v, V_LEN)).collect()
    }

    pub fn horizon(&self) -> Horizon {
        let lens = self.lens();
        if lens.is_empty() {
            return Horizon { seconds: None, never: false, text: "none".into(), note: "no loop is on".into() };
        }
        horizon(&lens, self.sh.get(G_SPEED), 0)
    }

    fn header(&self, c: &mut Canvas, sub: &str) {
        let w = t(c, "FATHOM", 12, 28, Face::C24, kit::INK, -1);
        let sub = if self.status.is_empty() { sub.to_string() } else { self.status.to_uppercase() };
        t(c, &kit::clip(&sub, Face::R14, 0.0, 560 - w), 12 + w + 14, 27, Face::R14, if self.status.is_empty() { kit::DIM } else { kit::INK }, -1);
        if self.playing() {
            t(c, "STOP", 636, 27, Face::M14, accent(), 0);
        } else {
            t(c, "PLAY", 636, 27, Face::M14, kit::INK, 0);
        }
        t(c, "MENU", 738, 27, Face::M14, kit::INK, 0);
    }

    fn tabs(&self, c: &mut Canvas) {
        for i in 0..4 {
            let r = tab_rect(i);
            let on = i == self.screen;
            tile(c, r, if on { accent() } else { kit::TILE });
            t(c, SCREEN_NAMES[i], r.0 + r.2 / 2, r.1 + 31, Face::M14, if on { WHITE } else { kit::DIM }, 0);
        }
    }

    pub fn paint_screen(&self, c: &mut Canvas) {
        match self.screen {
            S_LOOPS => self.paint_loops(c),
            S_SCENE => self.paint_scene(c),
            S_SPACE => self.paint_space(c),
            _ => self.paint_platter(c),
        }
        self.tabs(c);
    }

    // ------------------------------------------------------------------ LOOPS

    fn paint_loops(&self, c: &mut Canvas) {
        let sh = &self.sh;
        let len_s = sh.get(G_LEN) as f32 * 60.0;
        let sub = format!(
            "Scene {} \u{b7} {} of {} \u{b7} key {} {} \u{b7} tape x{:.2}",
            self.scene.name,
            clock_text(sh.out.scene_t.get()),
            clock_text(len_s),
            music_scales::ROOT_NAMES[sh.get(G_KEY) as usize % 12],
            music_scales::SCALE_TYPES[sh.mode_now() % 16].0.to_lowercase(),
            sh.out.speed.get()
        );
        self.header(c, &sub);
        let nv = self.nv();
        let longest = (0..nv).map(|v| sh.vget(v, V_LEN)).max().unwrap_or(0) as f32 / UNIT_HZ as f32;
        let axis_max = (longest / 10.0).ceil().max(4.0) * 10.0;
        let pxs = AXIS_W as f32 / axis_max;
        for v in 0..nv {
            let r = voice_rect(v);
            let sel = v == self.sel_voice;
            let on = sh.vget(v, V_ON) != 0 && !sh.mute[v].load(Relaxed);
            tile(c, r, kit::TILE);
            if sel {
                outline(c, r, accent());
            }
            let src = sh.vget(v, V_SOURCE).clamp(0, 4) as usize;
            t(c, &format!("{} {}", v + 1, SOURCE_NAMES[src]), r.0 + 10, r.1 + 22, Face::S14, if on { kit::INK } else { kit::OFF }, -1);
            t(c, &secs_text(sh.vget(v, V_LEN)), r.0 + 10, r.1 + 40, Face::R14, kit::DIM, -1);
            let lens = sh.vget(v, V_LEN) as f32 / UNIT_HZ as f32;
            let lw = ((lens * pxs).round() as i32).max(8);
            c.rrect(LANE_X0, r.1 + 6, lw, 36, 4.0, DARK);
            c.rrect_line(LANE_X0, r.1 + 6, lw, 36, 4.0, 1.0, kit::LINE2);
            let link = &sh.link[v];
            let bank = link.serving.load(Relaxed);
            if bank > 1 {
                t(c, if sh.vget(v, V_ON) != 0 { "RENDERING" } else { "OFF" }, LANE_X0 + 10, r.1 + 29, Face::R14, kit::OFF, -1);
            } else {
                let b = bank as usize;
                let nn = (link.nn[b].load(Relaxed) as usize).min(render::MAX_NOTES);
                let a = sh.out.phrase_a[v].get() * lw as f32;
                let mut first = true;
                let sample = if src == 4 { Some(self.sample_name(sh.vget(v, V_SAMPLE) as usize)) } else { None };
                if src == 4 {
                    // a recording is one block the length of the phrase
                    let bw = ((sh.out.phrase_b[v].get() - sh.out.phrase_a[v].get()) * lw as f32).max(6.0);
                    c.rrect(LANE_X0 + a as i32, r.1 + 13, bw as i32, 22, 3.0, if sel && on { accent() } else { BLOCK });
                    if let Some(n) = &sample {
                        let lab = kit::clip(&n.to_lowercase(), Face::M14, 0.0, bw as i32 - 10);
                        t(c, &lab, LANE_X0 + a as i32 + 6, r.1 + 29, Face::M14, 0x000000, -1);
                    }
                } else {
                    for k in 0..nn {
                        let w = link.notes[b][k].load(Relaxed);
                        let (midi, s, d) = ((w >> 16) as i32, ((w >> 8) & 255) as f32 / 10.0, (w & 255) as f32 / 10.0);
                        let x0 = LANE_X0 as f32 + a + s * pxs;
                        let bw = (d * pxs).max(6.0).min((LANE_X0 + lw) as f32 - x0).max(3.0);
                        c.rrect(x0 as i32, r.1 + 13, bw as i32, 22, 3.0, if sel && on { accent() } else { BLOCK });
                        if first {
                            let nm = note_name(midi);
                            if kit::width(&nm, Face::M14, 0.0) + 10 <= bw as i32 {
                                t(c, &nm, x0 as i32 + 6, r.1 + 29, Face::M14, 0x000000, -1);
                            }
                        }
                        first = false;
                    }
                }
            }
            let px = LANE_X0 as f32 + sh.out.pos[v].get().clamp(0.0, 1.0) * lw as f32;
            c.rect(px as i32 - 1, r.1 + 4, 3, 40, if on { WHITE } else { kit::OFF });
            t(c, &format!("{}%", (sh.out.pos[v].get() * 100.0) as i32), LANE_X0 + lw + 10, r.1 + 29, Face::R14, kit::DIM, -1);
        }
        if nv < NV {
            let r = voice_rect(nv);
            for k in 0..(r.2 / 10) {
                if k % 2 == 0 {
                    c.rect(r.0 + k * 10, r.1, 6, 1, kit::TICK);
                    c.rect(r.0 + k * 10, r.1 + r.3 - 1, 6, 1, kit::TICK);
                }
            }
            for k in 0..(r.3 / 8) {
                if k % 2 == 0 {
                    c.rect(r.0, r.1 + k * 8, 1, 5, kit::TICK);
                    c.rect(r.0 + r.2 - 1, r.1 + k * 8, 1, 5, kit::TICK);
                }
            }
            t(c, "+ ADD VOICE (6 MAX)", r.0 + r.2 / 2, r.1 + 29, Face::M14, kit::SOFT, 0);
        }
        // the bottom strip: PRESET, then the chosen voice's settings (tap one, then the dial turns it; a tap on the
        // chosen one's left or right half steps it down or up)
        let r = preset_rect();
        tile(c, r, if self.preset_focus { accent() } else { kit::TILE });
        let ink = if self.preset_focus { WHITE } else { kit::INK };
        t(c, "PRESET", r.0 + 8, r.1 + 16, Face::R14, if self.preset_focus { WHITE } else { kit::DIM }, -1);
        t(c, &kit::clip(&self.preset_name(), Face::M14, 0.0, r.2 - 16), r.0 + 8, r.1 + 35, Face::M14, ink, -1);
        let page = (self.vparam % VPARAMS.len()) / 5;
        let r = vpage_rect();
        tile(c, r, kit::TILE);
        t(c, &format!("V{}", self.sel_voice + 1), r.0 + r.2 / 2, r.1 + 16, Face::M14, kit::INK, 0);
        t(c, &format!("{}/2", page + 1), r.0 + r.2 / 2, r.1 + 35, Face::R14, kit::DIM, 0);
        for k in 0..5 {
            let p = page * 5 + k;
            let r = vparam_rect(k);
            let on = !self.preset_focus && p == self.vparam % VPARAMS.len();
            tile(c, r, if on { accent() } else { kit::TILE });
            let val = self.show(vp(self.sel_voice, VPARAMS[p]));
            t(c, VPARAM_WORDS[p], r.0 + 6, r.1 + 16, Face::R14, if on { WHITE } else { kit::DIM }, -1);
            t(c, &kit::clip(&val.to_lowercase(), Face::M14, 0.0, r.2 - 12), r.0 + 6, r.1 + 35, Face::M14, if on { WHITE } else { kit::INK }, -1);
        }
        let _ = pxs;
        // the right column
        let h = self.horizon();
        let r = horizon_rect();
        tile(c, r, kit::TILE);
        t(c, "EXACT REPEAT IN", r.0 + 14, r.1 + 24, Face::R14, kit::DIM, -1);
        let face = if kit::width(&h.text, Face::C46, 0.5) <= r.2 - 28 { Face::C46 } else { Face::C24 };
        t(c, &h.text, r.0 + 14, r.1 + if face == Face::C46 { 68 } else { 62 }, face, kit::INK, -1);
        t(c, &kit::clip(&h.note, Face::R14, 0.0, r.2 - 28), r.0 + 14, r.1 + 86, Face::R14, kit::DIM, -1);
        let drifting = sh.get(G_LDRIFT) > 0;
        t(c, if drifting { "Drift ON: never" } else { "Drift OFF: exact" }, r.0 + 14, r.1 + 104, Face::S14, kit::INK, -1);
        let r = weather_rect();
        tile(c, r, accent());
        let w = sh.out.weather.get();
        t(c, "WEATHER", r.0 + 14, r.1 + 21, Face::M14, WHITE, -1);
        t(c, &format!("{w:.2}"), r.0 + r.2 - 14, r.1 + 25, Face::C24, WHITE, 1);
        t(c, WEATHER_WORDS[((w * 2.0 + 0.5) as usize).min(2)].to_lowercase().as_str(), r.0 + 14, r.1 + 40, Face::R14, WHITE, -1);
        c.rect(r.0 + 14, r.1 + 48, r.2 - 28, 2, 0x8F2000);
        c.rect(r.0 + 14, r.1 + 48, ((r.2 - 28) as f32 * w.clamp(0.0, 1.0)) as i32, 2, WHITE);
        let r = hands_rect();
        tile(c, r, kit::TILE);
        t(c, "HANDS + LIGHT", r.0 + 14, r.1 + 22, Face::R14, kit::DIM, -1);
        let hl = self.latched.map_or(self.hand_lag[0], |l| l[0]);
        let hr = self.latched.map_or(self.hand_lag[1], |l| l[1]);
        t(c, &format!("L space {hl:.2}"), r.0 + 14, r.1 + 46, Face::M14, kit::INK, -1);
        t(c, &format!("R bright {hr:.2}"), r.0 + 14, r.1 + 68, Face::M14, kit::INK, -1);
        t(c, &format!("Room light {:.2}", sh.light.get()), r.0 + 14, r.1 + 90, Face::M14, kit::INK, -1);
        if self.latched.is_some() {
            t(c, "LATCHED", r.0 + r.2 - 12, r.1 + 22, Face::M14, accent(), 1);
        }
        let r = rec_rect();
        tile(c, r, kit::TILE);
        if self.taking() {
            let secs = sh.rec.frames.load(Relaxed) as f32 / 48_000.0;
            t(c, &format!("REC to SD {}", clock_text(secs)), r.0 + 14, r.1 + 29, Face::M14, kit::INK, -1);
            c.circle((r.0 + r.2 - 20) as f32, (r.1 + 24) as f32, 6.0, accent());
        } else {
            t(c, &format!("REC to SD: {}", TAKE_NAMES[sh.get(G_TAKE).clamp(0, 3) as usize].to_lowercase()), r.0 + 14, r.1 + 29, Face::M14, kit::DIM, -1);
            c.circle((r.0 + r.2 - 20) as f32, (r.1 + 24) as f32, 6.0, kit::TICK);
        }
    }

    // ------------------------------------------------------------------ SCENE

    fn paint_scene(&self, c: &mut Canvas) {
        let sh = &self.sh;
        self.header(c, "Scene arc \u{b7} tap to add a node \u{b7} hold to remove \u{b7} drag to move");
        let cur = sh.get(G_SCENE) as usize % SLOTS;
        let page = cur / 4;
        for k in 0..4 {
            let r = chip_rect(k);
            let on = page * 4 + k == cur;
            tile(c, r, if on { accent() } else { kit::TILE });
            let name = kit::elide(&self.slots[page * 4 + k].name, Face::C24, 0.5, r.2 - 12);
            t(c, &name, r.0 + r.2 / 2, r.1 + 31, Face::C24, if on { WHITE } else { kit::DIM }, 0);
        }
        let r = new_rect();
        tile(c, r, kit::TILE);
        t(c, "+ NEW", r.0 + r.2 / 2, r.1 + 29, Face::M14, kit::SOFT, 0);
        let r = page_rect();
        tile(c, r, kit::TILE);
        t(c, &format!("PG {}/4", page + 1), r.0 + r.2 / 2, r.1 + 29, Face::M14, kit::SOFT, 0);
        let r = length_rect();
        tile(c, r, kit::TILE);
        if self.scene_row == 1 {
            outline(c, r, accent());
        }
        t(c, "LENGTH", r.0 + 14, r.1 + 21, Face::R14, kit::DIM, -1);
        t(c, &format!("{}:00", sh.get(G_LEN)), r.0 + r.2 - 14, r.1 + 34, Face::C24, kit::INK, 1);
        let ev = events_rect();
        t(c, "EVENTS", 12, ev.1 + 24, Face::R14, kit::DIM, -1);
        c.rrect(ev.0, ev.1, ev.2, ev.3, 4.0, DARK);
        c.rrect_line(ev.0, ev.1, ev.2, ev.3, 4.0, 1.0, if self.scene_row == 6 { accent() } else { kit::LINE2 });
        for (k, e) in self.scene.events.iter().enumerate() {
            let name = e.1.name();
            let w = kit::width(name, Face::M14, 1.0) + 20;
            let x = (GRAPH_X as f32 + e.0 * GRAPH_W as f32 - w as f32 / 2.0).clamp(GRAPH_X as f32 + 2.0, (GRAPH_X + GRAPH_W - w - 2) as f32) as i32;
            let sel = self.sel_ev == Some(k);
            c.rrect(x, ev.1 + 5, w, 26, 3.0, if sel { accent() } else { kit::INK });
            t(c, name, x + w / 2, ev.1 + 24, Face::M14, if sel { WHITE } else { 0x000000 }, 0);
        }
        for l in 0..LANES {
            let lr = lane_label_rect(l);
            tile(c, lr, kit::TILE);
            t(c, LANE_NAMES[l], lr.0 + 12, lr.1 + 28, Face::S14, if self.scene_row == 2 + l { kit::INK } else { kit::DIM }, -1);
            if self.scene_row == 2 + l {
                c.rect(lr.0, lr.1 + 8, 3, lr.3 - 16, accent());
            }
            let r = lane_rect(l);
            c.rrect(r.0, r.1, r.2, r.3, 4.0, DARK);
            c.rrect_line(r.0, r.1, r.2, r.3, 4.0, 1.0, if self.scene_row == 2 + l { accent() } else { kit::LINE2 });
            let nodes = &self.scene.lanes[l];
            if nodes.is_empty() {
                continue;
            }
            let (top, hh) = (r.1 as f32 + 6.0, r.3 as f32 - 12.0);
            let mut pts = Vec::new();
            let mut x = 0;
            while x <= GRAPH_W {
                let v = lane_value(nodes, x as f32 / GRAPH_W as f32);
                pts.push(((GRAPH_X + x) as f32, top + (1.0 - v) * hh));
                x += 3;
            }
            kit::trace(c, &pts, 2.0, kit::INK);
            for (k, n) in nodes.iter().enumerate() {
                let (px, py) = (GRAPH_X as f32 + n.0 * GRAPH_W as f32, top + (1.0 - n.1) * hh);
                let sel = self.sel_node == Some(k) && self.scene_row == 2 + l;
                if sel {
                    c.circle(px, py, 9.0, accent());
                }
                c.circle(px, py, if sel { 5.0 } else { 6.0 }, WHITE);
            }
        }
        let frac = sh.out.scene_frac.get();
        let nx = GRAPH_X as f32 + frac * GRAPH_W as f32;
        c.rect(nx as i32 - 1, ev.1, 3, lane_rect(LANES - 1).1 + lane_rect(LANES - 1).3 - ev.1, accent());
        t(c, &format!("{} now", clock_text(sh.out.scene_t.get())), 12, 358, Face::S14, kit::INK, -1);
        let len = sh.get(G_LEN);
        let every = if len > 30 { 20 } else { 10 };
        let mut m = 0;
        while m <= len {
            let x = GRAPH_X + (m as f32 / len as f32 * GRAPH_W as f32) as i32;
            t(c, &format!("{m}:00"), x.clamp(GRAPH_X + 14, GRAPH_X + GRAPH_W - 14), 358, Face::R14, kit::DIM, 0);
            m += every;
        }
        let end = END_NAMES[sh.get(G_END).clamp(0, 2) as usize].to_lowercase();
        let seed = if sh.get(G_SEED) == 0 { "fresh each run".to_string() } else { format!("locked {}", sh.get(G_SEED)) };
        t(c, &format!("End: {end} \u{b7} Drift seed: {seed}"), 780, 378, Face::R14, kit::DIM, 1);
    }

    // ------------------------------------------------------------------ SPACE

    fn tile_value(&self, i: usize) -> String {
        self.show(i).to_lowercase()
    }

    fn paint_space(&self, c: &mut Canvas) {
        let sh = &self.sh;
        let moving = if self.hand_lag[0] > 0.05 { " \u{b7} left hand is moving it" } else if self.hand_lag[1] > 0.05 { " \u{b7} right hand is moving it" } else { "" };
        let sub = format!("Space \u{b7} tail {} s \u{b7} shimmer {}{}", sh.get(G_DECAY), if sh.get(G_SHIMMER) > 0 { "on" } else { "off" }, moving);
        self.header(c, &sub);
        let names = ["SIZE", "DECAY", "PRE-DELAY", "DAMP", "SWELL", "SHIMMER", "FREEZE TAIL", "MIX"];
        for k in 0..8 {
            let r = space_tile(k);
            let item = SPACE_ITEMS[k];
            let frozen = item == G_FREEZE && sh.get(G_FREEZE) != 0;
            tile(c, r, if frozen { accent() } else { kit::TILE });
            if self.space_focus == k && !frozen {
                outline(c, r, accent());
            }
            if item == G_FREEZE {
                t(c, names[k], r.0 + 14, r.1 + 30, Face::M14, if frozen { WHITE } else { kit::DIM }, -1);
                t(c, if frozen { "HOLD" } else { "OFF" }, r.0 + r.2 - 14, r.1 + 32, Face::C24, if frozen { WHITE } else { kit::SOFT }, 1);
            } else {
                t(c, names[k], r.0 + 14, r.1 + 20, Face::R14, kit::DIM, -1);
                t(c, &self.tile_value(item), r.0 + r.2 - 14, r.1 + 26, Face::C24, kit::INK, 1);
                kit::meter(c, r.0 + 14, r.1 + 38, r.2 - 28, self.frac(item), if self.space_focus == k { accent() } else { kit::DIM });
            }
        }
        t(c, "DELAY CHAIN in > echo 1 > echo 2 > echo 3 > reverb", 12, 270, Face::R14, kit::DIM, -1);
        let (times, fbs) = ([G_E1T, G_E2T, G_E3T], [G_E1F, G_E2F, G_E3F]);
        for e in 0..3 {
            let r = echo_rect(e);
            tile(c, r, kit::TILE);
            let (ft, ff) = (self.space_focus == 8 + e * 2, self.space_focus == 9 + e * 2);
            if ft || ff {
                outline(c, r, accent());
            }
            t(c, &format!("ECHO {}", e + 1), r.0 + 10, r.1 + 20, Face::R14, kit::DIM, -1);
            t(c, &format!("fb {:.2}", sh.get(fbs[e]) as f32 / 100.0), r.0 + 10, r.1 + 40, Face::R14, if ff { accent() } else { kit::SOFT }, -1);
            t(c, &format!("{:.1} s", sh.get(times[e]) as f32 / 1000.0), r.0 + r.2 - 10, r.1 + 34, Face::C24, if ft { accent() } else { kit::INK }, 1);
        }
        let tail = sh.get(G_TAIL).clamp(0, 3) as usize;
        for k in 0..4 {
            let r = tail_rect(k);
            tile(c, r, if k == tail { accent() } else { kit::TILE });
            t(c, TAIL_NAMES[k], r.0 + r.2 / 2, r.1 + 29, Face::M14, if k == tail { WHITE } else { kit::INK }, 0);
        }
        for h in 0..2 {
            let r = hand_panel(h);
            tile(c, r, kit::TILE);
            if self.space_focus == 15 + h {
                outline(c, r, accent());
            }
            let lagged = self.latched.map_or(self.hand_lag[h], |l| l[h]);
            t(c, if h == 0 { "LEFT HAND = SPACE" } else { "RIGHT HAND = BRIGHT" }, r.0 + 12, r.1 + 26, Face::S14, kit::INK, -1);
            t(c, if h == 0 { "adds size, decay and mix" } else { "opens tone and shimmer" }, r.0 + 12, r.1 + 46, Face::R14, kit::DIM, -1);
            let bar = (r.0 + 12, r.1 + 58, 30, 124);
            c.rrect(bar.0, bar.1, bar.2, bar.3, 4.0, kit::LINE);
            let fh = (lagged.clamp(0.0, 1.0) * (bar.3 - 4) as f32) as i32;
            if fh > 0 {
                c.rrect(bar.0 + 2, bar.1 + bar.3 - 2 - fh, bar.2 - 4, fh, 3.0, accent());
            }
            t(c, "NEAR", r.0 + 54, r.1 + 74, Face::R14, kit::DIM, -1);
            t(c, &format!("{lagged:.2}"), r.0 + 54, r.1 + 128, Face::C24, kit::INK, -1);
            t(c, "FAR", r.0 + 54, r.1 + 178, Face::R14, kit::DIM, -1);
            let cv = (r.0 + 12, r.1 + 194, 66, 62);
            c.rrect(cv.0, cv.1, cv.2, cv.3, 4.0, kit::LINE);
            let mut pts = Vec::new();
            for k in 0..=24 {
                let x = k as f32 / 24.0;
                pts.push((cv.0 as f32 + 6.0 + x * (cv.2 - 12) as f32, cv.1 as f32 + cv.3 as f32 - 6.0 - hand_curve(h, x) * (cv.3 - 12) as f32));
            }
            kit::trace(c, &pts, 2.0, kit::INK);
            t(c, "curve", r.0 + 90, r.1 + 212, Face::R14, kit::DIM, -1);
            t(c, "slew", r.0 + 90, r.1 + 230, Face::R14, kit::DIM, -1);
            t(c, &format!("{} ms", sh.get(G_SLEW)), r.0 + 90, r.1 + 248, Face::S14, kit::INK, -1);
            let amount = sh.get(if h == 0 { G_LHAND } else { G_RHAND });
            t(c, &format!("amount {amount}%"), r.0 + 12, r.1 + 280, Face::M14, if self.space_focus == 15 + h { accent() } else { kit::SOFT }, -1);
            if h == 0 {
                t(c, "Hand out: your set", r.0 + 12, r.1 + 304, Face::R14, kit::DIM, -1);
                t(c, &format!("values return over {:.0} s", sh.get(G_RETURN) as f32 * 0.5), r.0 + 12, r.1 + 322, Face::R14, kit::DIM, -1);
            } else {
                t(c, "Pad 16 latches a hand", r.0 + 12, r.1 + 304, Face::R14, kit::DIM, -1);
                t(c, &format!("Room light: lift over {} s", sh.get(G_LLAG)), r.0 + 12, r.1 + 322, Face::R14, kit::DIM, -1);
            }
        }
    }

    // ------------------------------------------------------------------ PLATTER

    fn paint_platter(&self, c: &mut Canvas) {
        let sh = &self.sh;
        self.header(c, &format!("Platter is the tape \u{b7} all {} loops share one transport", self.lens().len()));
        let (cx, cy) = (143.0f32, 208.0f32);
        c.ring(cx, cy, 128.0, 3.0, 0x3A3A3A);
        for k in 0..12 {
            let a = k as f32 / 12.0 * TAU;
            let (s, co) = (a.sin(), a.cos());
            c.line(cx + s * 110.0, cy - co * 110.0, cx + s * 124.0, cy - co * 124.0, 2.0, kit::TICK);
        }
        c.circle(cx, cy, 48.0, kit::TILE);
        let speed = sh.out.speed.get();
        t(c, &format!("x{:.2}", speed.abs()), cx as i32, cy as i32 + 9, Face::C24, kit::INK, 0);
        let a = self.reading.angle as f32;
        c.circle(cx + a.sin() * 98.0, cy - a.cos() * 98.0, 11.0, accent());
        t(c, &format!("{:.2} turns \u{b7} {:.1} rpm", self.reading.angle / std::f64::consts::TAU, self.reading.rpm().abs()), cx as i32, 362, Face::S14, kit::INK, 0);
        t(c, "33.3 rpm = normal speed", cx as i32, 380, Face::R14, kit::DIM, 0);
        let mode = sh.get(G_PLATTER).clamp(0, 3) as usize;
        let subs = ["Motor sets the speed", "Hand slows it, lets go", "Angle is the playhead", "Freeze the tape"];
        for k in 0..4 {
            let r = mode_rect(k);
            let on = k == mode;
            tile(c, r, if on { accent() } else { kit::TILE });
            t(c, PLATTER_NAMES[k], r.0 + 14, r.1 + 26, Face::C24, WHITE, -1);
            t(c, subs[k], r.0 + 14, r.1 + 48, Face::R14, if on { WHITE } else { kit::DIM }, -1);
        }
        let r = speed_rect();
        tile(c, r, kit::TILE);
        t(c, "TAPE SPEED", r.0 + 14, r.1 + 24, Face::R14, kit::DIM, -1);
        let base = self.base_speed();
        let lock = sh.get(G_PITCH) == 1;
        t(c, &format!("x{:.2} = {}", base, pitch_words(base, lock)), r.0 + r.2 - 14, r.1 + 24, Face::S14, kit::INK, 1);
        let (x0, x1) = (r.0 as f32 + SPEED_PAD, (r.0 + r.2) as f32 - SPEED_PAD);
        c.rect(x0 as i32, r.1 + 44, (x1 - x0) as i32, 4, 0x3A3A3A);
        for (s, name) in [(0.25f32, "x0.25"), (0.5, "x0.5"), (1.0, "x1"), (2.0, "x2")] {
            let x = x0 + ((s.log2() + 2.0) / 3.0) * (x1 - x0);
            c.rect(x as i32, r.1 + 40, 2, 12, kit::TICK);
            t(c, name, x as i32, r.1 + 74, Face::R14, kit::DIM, 0);
        }
        let mx = x0 + ((base.max(0.25).log2() + 2.0) / 3.0) * (x1 - x0);
        c.rrect(mx as i32 - 7, r.1 + 32, 14, 28, 3.0, accent());
        let r = hist_rect();
        tile(c, r, kit::TILE);
        t(c, "last 60 s", r.0 + 14, r.1 + 22, Face::R14, kit::DIM, -1);
        let (hx0, hx1) = ((r.0 + 90) as f32, (r.0 + r.2 - 14) as f32);
        let mut pts = Vec::new();
        let n = self.speed_hist.len();
        for (k, s) in self.speed_hist.iter().enumerate() {
            let u = ((s.abs().max(0.25).log2() + 2.0) / 3.0).clamp(0.0, 1.0);
            pts.push((hx0 + k as f32 / (n - 1).max(1) as f32 * (hx1 - hx0), (r.1 + r.3 - 10) as f32 - u * (r.3 - 20) as f32));
        }
        kit::trace(c, &pts, 2.0, kit::INK);
        for k in 0..2 {
            let rr = pitch_rect(k);
            let on = (sh.get(G_PITCH) as usize) == k;
            tile(c, rr, if on { accent() } else { kit::TILE });
            let (a, b) = if k == 0 { ("VARISPEED", "pitch follows") } else { ("STRETCH LOCK", "pitch kept") };
            let w = t(c, a, rr.0 + 18, rr.1 + 29, Face::S14, if on { WHITE } else { kit::SOFT }, -1);
            t(c, b, rr.0 + 18 + w + 8, rr.1 + 29, Face::R14, if on { WHITE } else { kit::DIM }, -1);
        }
    }
}
