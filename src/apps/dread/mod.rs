//! DREAD: an experimental synthesizer for enormous sounds. Stacked oscillator banks with up to sixteen-voice unison,
//! wavetable / FM / sub / noise / choir / metal layers, ladder and formant filtering, long envelopes, a twelve-slot
//! modulation matrix with five macros, and a big hall, a shimmering abyss, spectral freeze and a limiter, all drawn on
//! one monochrome screen whose only colour is the live neon visualiser.
//!
//! `dsp` and `fx` are the building blocks, `voice` one voice, `engine` the synth and its effects on the audio thread,
//! `params` the control list every other piece reads, `ui` and `viz` the picture. This file is the app glue: input,
//! the mixer, the buses and the patch.

pub mod browse;
pub mod dsp;
pub mod engine;
pub mod fx;
pub mod params;
pub mod ui;
pub mod viz;
pub mod voice;
pub mod wide;

#[cfg(test)]
mod dsp_tests;
#[cfg(test)]
mod preset_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod wide_tests;

use crate::app::{App, Input, Param, RowShape, ScreenExtra, SlintExtra};
use crate::apps::pedalboard::canvas::Canvas;
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::Clock;
use crate::display::FrameBuffer;
use crate::mixer_bus::MixerBus;
use crate::modbus::{jack, ModBus, ModuleJacks, NoteEdge, TrigNote};
use crate::note_bus::{NoteBus, NoteInboxRef, NoteView};
use crate::ui_kit::wide_kit::{Out, Phase, WideCore};
use crate::util::AtomicF32;
use engine::*;
use params::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use browse::Browse;
use ui::{Cmd, Frame, Page, Rect, Ui};

/// The modulation inputs, in the order of `Shared::ext`: a cable adds to the cutoff or to a macro.
pub const CV_IN: [&str; N_EXT] = ["Dread: Cutoff", "Dread: Mass", "Dread: Dark", "Dread: Motion", "Dread: Heat", "Dread: Depth"];

pub struct DreadApp {
    pub(crate) sh: Arc<Shared>,
    modbus: Arc<ModBus>,
    out: Arc<Mutex<Vec<f32>>>,
    mix: (Arc<AtomicF32>, Arc<AtomicF32>),
    cv: [Arc<AtomicF32>; N_EXT],
    src: [usize; N_MODS],
    jacks: ModuleJacks,
    inbox: Option<Arc<NoteInboxRef>>,
    view: NoteView,
    view_prev: [u8; 128],
    strikes_prev: [u8; 128],
    pub(crate) ui: Ui,
    pub(crate) browse: Browse,
    list_ver: u32,
    /// notes the app itself holds to let a loaded preset be heard, with the seconds left
    preview: Vec<(u8, f32)>,
    canvas: Canvas,
    clock: Arc<Clock>,
    pad_held: [bool; 16],
    pad_note: [u8; 16],
    keys_prev: [u8; 128],
    touching: bool,
    status: String,
    status_age: f32,
    secs: f32,
    taken: bool,
    /// the wide canvas (true) or the old 800 x 480 picture (false, the Layout setting)
    pub(crate) wide_on: bool,
    core: WideCore,
    /// the panel the rest picture shows
    at: usize,
    wide_tap: Option<(usize, f32)>,
    /// the first row of the browser's list that is on its panel
    pub(crate) bscroll: usize,
    /// the panel K1 press goes back to when it closes the browser
    last_panel: usize,
}

impl DreadApp {
    pub fn new(modbus: Arc<ModBus>, bus: Arc<AudioBus>, mixer: Arc<MixerBus>, notes: Option<Arc<NoteBus>>, clock: Arc<Clock>) -> Self {
        let out = bus.register(NAME);
        let mix = mixer.register(NAME, &modbus);
        let cv: [Arc<AtomicF32>; N_EXT] = std::array::from_fn(|i| modbus.register(CV_IN[i]));
        let src: [usize; N_MODS] = std::array::from_fn(|i| modbus.declare_source(ID, MOD_NAMES[i]).expect("mod bus has room for Dread"));
        let jacks = ModuleJacks::register(&modbus, NAME, jack::VOCT | jack::TRIG);
        let inbox = notes.and_then(|b| b.register_instrument(ID, NAME));
        let mut app = DreadApp {
            sh: Arc::new(Shared::new()),
            modbus,
            out,
            mix,
            cv,
            src,
            jacks,
            inbox,
            view: NoteView::default(),
            view_prev: [0; 128],
            strikes_prev: [0; 128],
            ui: Ui::new(),
            browse: Browse::new(browse_store()),
            list_ver: u32::MAX,
            preview: Vec::new(),
            canvas: Canvas::new(ui::W as usize, ui::H as usize),
            clock,
            pad_held: [false; 16],
            pad_note: [0; 16],
            keys_prev: [0; 128],
            touching: false,
            status: String::new(),
            status_age: 0.0,
            secs: 0.0,
            taken: false,
            wide_on: false,
            core: WideCore::new(),
            at: 0,
            wide_tap: None,
            bscroll: 0,
            last_panel: 0,
        };
        // the last preset loaded comes back (a patch file restored later overrides it)
        if let Some(i) = app.browse.loaded() {
            let ps = app.browse.load(i);
            app.restore_params(&ps);
        }
        app
    }

    pub fn shared(&self) -> Arc<Shared> {
        Arc::clone(&self.sh)
    }

    fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0.0;
    }

    fn paint(&mut self) {
        self.browse.refresh(&self.sh);
        self.sync_ui();
        let f = Frame { sh: &self.sh, status: &self.status, secs: self.secs, bpm: self.clock.bpm(), pads: self.pad_held, sr: 48_000.0, br: &self.browse };
        self.ui.paint(&mut self.canvas, &f);
    }

    /// Hands the screen the browser's filtered list and the preset on the bar.
    fn sync_ui(&mut self) {
        if self.list_ver != self.browse.ver {
            self.ui.blist = self.browse.list().to_vec();
            self.list_ver = self.browse.ver;
        }
        self.ui.bcur = self.browse.anchor();
    }

    /// Loads preset `i` of the bank and lets it be heard.
    pub(crate) fn load_preset(&mut self, i: usize) {
        let ps = self.browse.load(i);
        self.restore_params(&ps);
        if self.browse.audition() {
            self.audition(i);
        } else {
            self.stop_preview();
        }
    }

    /// Lets go of the notes the app itself holds for an audition.
    fn stop_preview(&mut self) {
        for (n, _) in self.preview.drain(..) {
            self.sh.note_off(n);
        }
    }

    /// A preset loaded by hand is heard at once: a short chord, unless the player is holding notes of their own.
    fn audition(&mut self, i: usize) {
        self.stop_preview();
        if self.pad_held.iter().any(|h| *h) || self.keys_prev.iter().any(|v| *v > 0) {
            return;
        }
        let low = matches!(self.browse.preset_category(i), "Bass" | "Pulse" | "Arp");
        let notes: &[u8] = if low { &[36] } else { &[48, 55] };
        for n in notes {
            self.sh.note_on(*n, 100);
            self.preview.push((*n, 1.6));
        }
    }

    fn preview_tick(&mut self) {
        let sh = Arc::clone(&self.sh);
        self.preview.retain_mut(|(n, left)| {
            *left -= 1.0 / 60.0;
            if *left <= 0.0 {
                sh.note_off(*n);
                false
            } else {
                true
            }
        });
    }

    /// Does what the screen asked for.
    pub(crate) fn exec(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Step(d) => {
                if let Some(i) = self.browse.step(d) {
                    self.load_preset(i);
                }
            }
            Cmd::Load(i) => self.load_preset(i),
            Cmd::Fav(i) => self.browse.toggle_fav(i),
            Cmd::FavCur => {
                if let Some(i) = self.browse.anchor() {
                    self.browse.toggle_fav(i);
                    let on = self.browse.is_fav(i);
                    self.say(if on { "STARRED" } else { "STAR REMOVED" });
                }
            }
            Cmd::Audition => {
                let on = !self.browse.audition();
                self.browse.set_audition(on);
                if !on {
                    self.stop_preview();
                }
                self.say(if on { "AUDITION ON" } else { "AUDITION OFF" });
            }
            Cmd::CatStep(d) => self.browse.step_cat(d),
            Cmd::CatSet(k) => self.browse.set_cat(k),
            Cmd::Init => {
                for (n, _) in self.preview.drain(..) {
                    self.sh.note_off(n);
                }
                let ps = self.browse.init_params();
                self.restore_params(&ps);
                self.say("INIT");
            }
            Cmd::Random => {
                self.browse.seed(self.secs.to_bits() as u64 ^ 0x51);
                if let Some(i) = self.browse.random() {
                    self.load_preset(i);
                }
            }
            Cmd::Sheet => self.ui.preset_req = true,
        }
        self.sync_ui();
        if self.ui.page == Page::Browse {
            if matches!(cmd, Cmd::CatSet(_) | Cmd::CatStep(_)) {
                self.ui.scroll = 0.0;
            }
            if matches!(cmd, Cmd::Step(_) | Cmd::Random | Cmd::CatSet(_) | Cmd::CatStep(_) | Cmd::Init) {
                self.ui.show_current();
            }
        }
        if self.wide_on {
            match cmd {
                Cmd::CatSet(_) | Cmd::CatStep(_) => {
                    self.bscroll = 0;
                    self.wide_show();
                }
                Cmd::Step(_) | Cmd::Random | Cmd::Init => self.wide_show(),
                _ => {}
            }
        }
    }

    // ---- the wide canvas
    pub(crate) fn wide_ws(&self) -> Vec<crate::ui_kit::wide_kit::Wd<wide::Act>> {
        wide::build(&wide::Model { sh: &self.sh, ui: &self.ui, br: &self.browse, bscroll: self.bscroll, status: &self.status })
    }

    pub(crate) fn paint_wide(&mut self, view_x: i32) -> Vec<u8> {
        self.browse.refresh(&self.sh);
        self.sync_ui();
        let f = Frame { sh: &self.sh, status: &self.status, secs: self.secs, bpm: self.clock.bpm(), pads: self.pad_held, sr: 48_000.0, br: &self.browse };
        self.ui.advance(&f);
        let ws = wide::build(&wide::Model { sh: &self.sh, ui: &self.ui, br: &self.browse, bscroll: self.bscroll, status: &self.status });
        let ui = &mut self.ui;
        self.core.paint(&ws, view_x, &mut |c, r, id| wide::paint_custom(c, r, id, ui, &f))
    }

    pub(crate) fn pointer_wide(&mut self, x: f32, y: f32, view_x: f32) -> bool {
        self.sync_ui();
        let ws = self.wide_ws();
        let (hit, out) = self.core.pointer_at(&ws, x, y, view_x);
        self.apply_wide(out);
        hit
    }

    fn apply_wide(&mut self, out: Out<wide::Act>) {
        match out {
            Out::None => {}
            Out::Act(a) => self.wide_act(a),
            Out::Set { id, t, idx, first } => {
                let again = first && self.wide_tap.map(|(p, at)| p == id && self.secs - at < 0.45).unwrap_or(false);
                if first {
                    self.wide_tap = Some((id, self.secs));
                    if let Some(i) = self.ui.layout.cells.iter().position(|c| c.p == id) {
                        self.ui.focus = i;
                    }
                }
                if again {
                    self.sh.set(id, defs()[id].def);
                    self.wide_tap = None;
                } else {
                    let res = wide::res_of(id);
                    let v = if idx >= 0 && res > 1 {
                        if is_pick(id) {
                            pick_norm(id, idx as usize)
                        } else {
                            idx as f32 / (res - 1) as f32
                        }
                    } else {
                        t
                    };
                    self.sh.set(id, v.clamp(0.0, 1.0));
                }
            }
            Out::Touch { id, phase, .. } => {
                if phase == Phase::Down {
                    match id {
                        wide::C_WINDOW => self.core.want_panel(wide::P_VIZ),
                        wide::C_VIZ => self.ui.viz_mode = (self.ui.viz_mode + 1) % viz::MODES.len(),
                        _ => {}
                    }
                }
            }
        }
    }

    fn wide_act(&mut self, a: wide::Act) {
        use wide::Act;
        match a {
            Act::Cmd(c) => self.exec(c),
            Act::Arp => self.ui.toggle_arp(&self.sh),
            Act::Chain(i) => {
                if ui::CHAIN[i].1.is_empty() {
                    self.core.want_panel(wide::P_FILTER);
                } else {
                    self.ui.toggle_chain(&self.sh, i);
                }
            }
            Act::Goto(p) => {
                if p == wide::P_BROWSER {
                    self.sync_ui();
                    self.wide_show();
                }
                self.core.want_panel(p);
            }
            Act::Scroll(d) => {
                let max = self.ui.blist.len().saturating_sub(wide::LIST_ROWS) as i32;
                self.bscroll = (self.bscroll as i32 + d * wide::LIST_ROWS as i32).clamp(0, max) as usize;
            }
            Act::Viz(i) => self.ui.viz_mode = i.min(viz::MODES.len() - 1),
        }
    }

    /// Scrolls the browser's list so the preset on the bar is in it.
    fn wide_show(&mut self) {
        let pos = self.ui.bcur.and_then(|c| self.ui.blist.iter().position(|i| *i == c));
        self.bscroll = pos.map(|p| p.saturating_sub(1)).unwrap_or(0).min(self.ui.blist.len().saturating_sub(wide::LIST_ROWS));
    }

    /// The hardware's view of the panel on screen: the controls of the panel are what the D-pad and K2 work on.
    fn wide_sync(&mut self) {
        let panel = self.core.current_panel(&wide::SPEC);
        let ws = self.wide_ws();
        let ps = wide::focus_params(&ws, panel);
        let same = self.ui.layout.cells.len() == ps.len() && self.ui.layout.cells.iter().zip(&ps).all(|(c, p)| c.p == *p);
        if !same {
            self.ui.layout.cells = ps.into_iter().map(|p| ui::Cell { p, r: Rect::new(0, 0, 0, 0), vert: false, quick: false, cap: "" }).collect();
        }
        if self.ui.focus >= self.ui.layout.cells.len() {
            self.ui.focus = self.ui.layout.cells.len().saturating_sub(1);
        }
    }

    fn tick_wide(&mut self, input: &Input) {
        self.core.tick();
        let panel = self.core.current_panel(&wide::SPEC);
        if panel != wide::P_BROWSER {
            self.last_panel = panel;
        }
        self.wide_sync();
        let (on_viz, on_browse) = (panel == wide::P_VIZ, panel == wide::P_BROWSER);
        if input.shoulder_press[1] {
            self.core.next_panel(&wide::SPEC, true);
        }
        if input.stick_click {
            self.core.want_panel(if on_viz { wide::P_PERFORM } else { wide::P_VIZ });
        }
        // one press of K1 brings the preset browser in from any panel, and takes you back
        if input.knob1_press {
            if on_browse {
                self.core.want_panel(self.last_panel);
            } else {
                self.sync_ui();
                self.wide_show();
                self.core.want_panel(wide::P_BROWSER);
            }
        }
        if input.knob1 != 0 {
            let d = input.knob1.signum();
            if on_browse || (!on_viz && input.shoulders[0]) {
                self.exec(Cmd::Step(d));
            } else if on_viz {
                let n = viz::MODES.len() as i32;
                self.ui.viz_mode = (self.ui.viz_mode as i32 + d).rem_euclid(n) as usize;
            } else {
                self.core.want_hop(d);
            }
        }
        if on_browse {
            if input.knob2 != 0 {
                self.exec(Cmd::CatStep(input.knob2.signum()));
            }
            if input.navigation_steps != 0 {
                self.exec(Cmd::Step(input.navigation_steps.signum()));
            }
            if input.knob2_press {
                self.exec(Cmd::FavCur);
            }
        } else if !on_viz {
            if input.navigation_steps != 0 {
                // the D-pad walks the controls of the panel, and hops to the next panel when it runs off the end
                let n = self.ui.layout.cells.len() as i32;
                let f = self.ui.focus as i32 + input.navigation_steps.signum();
                if f < 0 || f >= n {
                    self.core.want_hop(input.navigation_steps);
                } else {
                    self.ui.focus = f as usize;
                }
            }
            if input.knob2 != 0 {
                self.ui.turn(&self.sh, input.knob2, input.shoulders[0]);
            }
            if input.knob2_press {
                self.ui.reset_focus(&self.sh);
                if let Some(p) = self.ui.focused_param() {
                    self.say(format!("{} RESET", defs()[p].label));
                }
            }
        }
    }

    fn layout_row(&self) -> (String, String, bool) {
        ("Layout".to_string(), if self.wide_on { "Wide".to_string() } else { "Classic".to_string() }, false)
    }

    fn expression(&self, input: &Input) {
        let sh = &self.sh;
        sh.expr[X_STICKX].set(input.stick[0].clamp(-1.0, 1.0));
        sh.expr[X_STICKY].set(input.stick[1].clamp(-1.0, 1.0));
        sh.expr[X_HANDL].set(input.hands[0].clamp(0.0, 1.0));
        sh.expr[X_HANDR].set(input.hands[1].clamp(0.0, 1.0));
        sh.expr[X_WHEEL].set(input.mod_wheel.clamp(0.0, 1.0));
        sh.expr[X_AT].set(input.aftertouch.clamp(0.0, 1.0));
        sh.expr[X_PRESS].set(input.pad_pressure.iter().fold(0.0f32, |a, b| a.max(*b)).clamp(0.0, 1.0));
        sh.expr[X_BEND].set(input.pitch_bend.clamp(-1.0, 1.0));
        sh.tempo.set(self.clock.bpm().clamp(30.0, 300.0));
    }

    fn pads(&mut self, input: &Input) {
        for k in 0..16 {
            let held = input.grid[k];
            if held && !self.pad_held[k] {
                let n = ui::pad_note(&self.sh, k);
                self.pad_note[k] = n;
                let p = input.pad_pressure[k];
                let vel = if p > 0.0 { (50.0 + p * 77.0) as u8 } else { 100 };
                self.sh.note_on(n, vel.clamp(1, 127));
            } else if !held && self.pad_held[k] {
                self.sh.note_off(self.pad_note[k]);
            }
            self.pad_held[k] = held;
        }
    }

    fn keys(&mut self, input: &Input) {
        for n in 0..128 {
            let v = input.midi_keys.0[n];
            let was = self.keys_prev[n];
            if v > 0 && was == 0 {
                self.sh.note_on(n as u8, v);
            } else if v == 0 && was > 0 {
                self.sh.note_off(n as u8);
            }
            self.keys_prev[n] = v;
        }
        // notes another app plays on the bus
        if let Some(inbox) = self.inbox.clone() {
            inbox.poll(&mut self.view);
            for n in 0..128 {
                let (v, was) = (self.view.keys[n], self.view_prev[n]);
                let strike = self.view.strikes[n] != self.strikes_prev[n];
                if was > 0 && (v == 0 || strike) {
                    self.sh.note_off(n as u8);
                }
                if v > 0 && (was == 0 || strike) {
                    self.sh.note_on(n as u8, v);
                }
                self.view_prev[n] = v;
                self.strikes_prev[n] = self.view.strikes[n];
            }
        }
    }

    fn touch(&mut self, x: f32, y: f32) {
        self.sync_ui();
        self.touch_inner(x, y);
        let cmds = std::mem::take(&mut self.ui.cmds);
        for c in cmds {
            self.exec(c);
        }
    }

    fn touch_inner(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            if self.touching {
                self.ui.up(&self.sh);
            }
            self.touching = false;
        } else if !self.touching {
            self.touching = true;
            self.ui.down(&self.sh, x, y);
        } else {
            self.ui.moved(&self.sh, x, y);
        }
    }
}

impl App for DreadApp {
    fn instance_params(&self) -> Vec<Param> {
        let mut v: Vec<Param> = (0..N_PARAMS).map(|i| Param { label: defs()[i].label.to_string(), value: show(i, self.sh.n(i)), norm: Some(self.sh.n(i)) }).collect();
        let l = self.layout_row();
        v.push(Param { label: l.0, value: l.1, norm: None });
        v.extend(self.core.pan_params());
        v
    }
    fn restore_params(&mut self, saved: &[Param]) {
        for p in saved {
            let Some(n) = p.norm.filter(|n| n.is_finite()) else { continue };
            if let Some(i) = index_of(&p.label) {
                self.sh.set(i, n.clamp(0.0, 1.0));
            }
        }
        if let Some(l) = saved.iter().find(|p| p.label == "Layout") {
            self.wide_on = l.value != "Classic";
        }
        self.core.pan_restore(saved);
    }
    fn take_preset_request(&mut self) -> bool {
        std::mem::take(&mut self.ui.preset_req)
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let mut v: Vec<(String, String, bool)> = (0..N_PARAMS).map(|i| (defs()[i].label.to_string(), show(i, self.sh.n(i)), false)).collect();
        v.push(self.layout_row());
        v.extend(self.core.pan.rows().into_iter().map(|(l, val)| (l.to_string(), val, false)));
        v
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let mut v: Vec<RowShape> = (0..N_PARAMS)
            .map(|i| match defs()[i].kind {
                Kind::Pick(l) => RowShape::choice(self.sh.pick(i), l.len()),
                _ => RowShape::Slider(self.sh.n(i)),
            })
            .collect();
        v.push(RowShape::choice(self.wide_on as usize, 2));
        v.extend(self.core.pan_shapes());
        v
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if index < N_PARAMS {
            Ui::nudge(&self.sh, index, delta, false);
        } else if index == N_PARAMS {
            if delta != 0 {
                self.wide_on = !self.wide_on;
            }
        } else {
            self.core.pan_adjust(index - N_PARAMS - 1, delta);
        }
    }
    fn slint_selected(&self) -> usize {
        self.ui.focused_param().unwrap_or(0)
    }
    fn reset_row(&mut self, row: usize) -> bool {
        if row >= N_PARAMS {
            return false;
        }
        self.sh.set(row, defs()[row].def);
        true
    }
    fn hint(&self) -> String {
        if self.wide_on {
            return "SWIPE OR R1 FOR NEXT PANEL - K1 PRESS PRESETS - HOLD A SLIDER FOR FINE - DOUBLE TAP RESETS".to_string();
        }
        "K1 PAGE  L1+K1 PRESET  K1 CLICK PRESETS  K2 VALUE  K2 CLICK RESET  R1 NEXT CARD  STICK VIZ".to_string()
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn wants_fullscreen(&self) -> bool {
        true
    }
    fn needs_background_audio(&self) -> bool {
        self.sh.peak.get() > 0.0005 || self.sh.voices.load(Relaxed) > 0 || self.pad_held.iter().any(|h| *h)
    }
    fn silence(&mut self) {
        self.sh.panic.store(1, Relaxed);
    }
    fn tick(&mut self, input: &Input) {
        self.secs += 1.0 / 60.0;
        self.status_age += 1.0 / 60.0;
        if self.status_age > 4.0 {
            self.status.clear();
        }
        self.expression(input);
        self.pads(input);
        self.keys(input);
        let page = self.ui.page;
        let on_viz = page == Page::Viz;
        let on_browse = page == Page::Browse;
        let overlay = on_viz || on_browse;
        self.preview_tick();
        if self.wide_on {
            self.tick_wide(input);
            return;
        }
        if input.shoulder_press[1] {
            if overlay {
                self.ui.close_overlay();
            } else {
                self.ui.next_card(1);
            }
        }
        if input.stick_click {
            if overlay {
                self.ui.close_overlay();
            } else {
                self.ui.goto(Page::Viz);
            }
        }
        // one press of K1 opens the preset browser from any page, and closes it again
        if input.knob1_press {
            if on_browse {
                self.ui.close_overlay();
            } else {
                self.sync_ui();
                self.ui.open_browser();
            }
        }
        if input.knob1 != 0 {
            let d = input.knob1.signum();
            if on_browse || (!on_viz && input.shoulders[0]) {
                // the preset route: in the browser K1 steps through the list; anywhere else L1 + K1 does
                self.exec(Cmd::Step(d));
            } else if on_viz {
                let n = viz::MODES.len() as i32;
                self.ui.viz_mode = (self.ui.viz_mode as i32 + d).rem_euclid(n) as usize;
            } else {
                self.ui.next_page(d);
            }
        }
        if on_browse {
            if input.knob2 != 0 {
                self.exec(Cmd::CatStep(input.knob2.signum()));
            }
            if input.navigation_steps != 0 {
                self.exec(Cmd::Step(input.navigation_steps.signum()));
            }
            if input.knob2_press {
                self.exec(Cmd::FavCur);
            }
        } else if !on_viz {
            if input.navigation_steps != 0 {
                self.ui.move_focus(input.navigation_steps.signum());
            }
            if input.knob2 != 0 {
                self.ui.turn(&self.sh, input.knob2, input.shoulders[0]);
            }
            if input.knob2_press {
                self.ui.reset_focus(&self.sh);
                if let Some(p) = self.ui.focused_param() {
                    self.say(format!("{} RESET", defs()[p].label));
                }
            }
        }
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        use crate::display::{HEIGHT, WIDTH};
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        self.paint();
        let c = &self.canvas;
        let px = (0..HEIGHT as i32).flat_map(|y| (0..WIDTH as i32).map(move |x| (x, y))).map(|(x, y)| {
            let (sx, sy) = (x * c.w / WIDTH as i32, y * c.h / HEIGHT as i32);
            let i = ((sy * c.w + sx) * 4) as usize;
            Pixel(Point::new(x, y), Rgb565::new(c.px[i] >> 3, c.px[i + 1] >> 2, c.px[i + 2] >> 3))
        });
        let _ = fb.draw_iter(px);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        if self.wide_on {
            if let Some(f) = self.core.take_focus() {
                self.at = f;
            }
            let at = self.at;
            return match crate::ui_kit::pan::rest_picture(self, at) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        self.paint();
        SlintExtra::Screen(ScreenExtra { frame_rgba: self.canvas.px.clone(), width: self.canvas.w as u32, height: self.canvas.h as u32 })
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.touch(x, y);
    }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        self.wide_on.then_some(&wide::SPEC)
    }
    fn paint_window(&mut self, view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        self.paint_wide(view_x)
    }
    fn slint_pointer_wide(&mut self, x: f32, y: f32, view_x: f32) -> bool {
        self.pointer_wide(x, y, view_x)
    }
    fn focus_panel(&mut self) -> Option<usize> {
        self.core.take_focus()
    }
    fn take_panel_hop(&mut self) -> i32 {
        self.core.take_hop()
    }
    fn pan_settings(&self) -> crate::ui_kit::pan::PanSettings {
        self.core.pan
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        if self.taken {
            return None;
        }
        self.taken = true;
        Some(Box::new(Processor {
            sh: Arc::clone(&self.sh),
            engine: Box::new(Engine::new(48_000.0)),
            modbus: Arc::clone(&self.modbus),
            src: self.src,
            jacks: self.jacks.clone(),
            trig: TrigNote::new(),
            cv: self.cv.clone(),
            out: Arc::clone(&self.out),
            mix: (Arc::clone(&self.mix.0), Arc::clone(&self.mix.1)),
            master_prev: 0.0,
            raw_prev: 0.0,
        }))
    }
}

/// The audio thread's half: the engine, the cables in and out, the Mixer fader and the audio bus.
pub struct Processor {
    sh: Arc<Shared>,
    engine: Box<Engine>,
    modbus: Arc<ModBus>,
    src: [usize; N_MODS],
    jacks: ModuleJacks,
    trig: TrigNote,
    cv: [Arc<AtomicF32>; N_EXT],
    out: Arc<Mutex<Vec<f32>>>,
    mix: (Arc<AtomicF32>, Arc<AtomicF32>),
    master_prev: f32,
    raw_prev: f32,
}

impl AudioProcessor for Processor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, rate: f32) {
        buffer.fill(0.0);
        if channels == 0 || !rate.is_finite() || rate < 1000.0 {
            return;
        }
        for i in 0..N_EXT {
            let v = self.cv[i].get();
            self.sh.ext[i].set(if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 });
        }
        // V/Oct bends every voice; a rising edge on Trig plays the last key struck for as long as the gate is high
        self.sh.voct.set(self.jacks.semitones());
        let fired = self.jacks.poll_trig();
        self.trig.played(self.sh.last_note.load(Relaxed) as u8);
        for ev in self.trig.step(&self.jacks, fired, 0.0).into_iter().flatten() {
            match ev {
                NoteEdge::On(n) => self.engine.play(&self.sh, n, 100, true),
                NoteEdge::Off(n) => self.engine.play(&self.sh, n, 0, false),
            }
        }
        self.engine.process(&self.sh, buffer, channels, rate);
        for k in 0..N_MODS {
            self.modbus.set_source(self.src[k], self.sh.mods[k].get());
        }
        // The audio bus carries the voice at its own level with the Mixer fader at unity; only the speaker feed has the fader.
        let frames = buffer.len() / channels;
        let master = (self.mix.0.get() + self.mix.1.get()).clamp(0.0, 2.0);
        let (from, step) = (self.master_prev, (master - self.master_prev) / frames.max(1) as f32);
        self.master_prev = master;
        let mut bus = self.out.try_lock().ok();
        if let Some(b) = bus.as_mut() {
            b.clear();
        }
        for (n, frame) in buffer.chunks_mut(channels).enumerate() {
            if let Some(b) = bus.as_mut() {
                let raw = if channels == 1 { frame[0] } else { (frame[0] + frame[1]) * 0.5 };
                b.push(if raw.is_finite() { raw } else { 0.0 });
            }
            let g = from + step * n as f32;
            for s in frame.iter_mut() {
                *s *= g;
            }
        }
        let _ = self.raw_prev;
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let mut a = DreadApp::new(ctx.get(), ctx.get(), ctx.get(), ctx.try_get(), Clock::shared());
    a.wide_on = true;
    Box::new(a)
}

/// Where favourites and the last preset are kept: the shell's own preset store for this app (not touched by tests).
fn browse_store() -> Option<crate::presets::store::Store> {
    #[cfg(test)]
    {
        None
    }
    #[cfg(not(test))]
    {
        // per copy: the original keeps its folder, copy 2 gets its own, so copies keep their own stars and settings
        Some(crate::presets::store::Store::new(crate::presets::state_dir(&crate::util::instance::save_key(NAME))))
    }
}
