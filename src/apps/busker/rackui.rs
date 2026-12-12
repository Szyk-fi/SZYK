//! The Perform screen's model: what the rack cards show and what a touch does.
//!
//! The panel (`examples/slint_common/busker_panel.slint`) holds no state of its own. It shows `RackView` and reports
//! touches as `(code, value)` through `App::slint_pointer_pick`, the same channel the DJ panel uses; `command` is the
//! one place those codes are understood, so a test can press every button the screen has.
use crate::rack::{Rack, Role, MAX_SLOTS};

/// Select slot `k`.
pub const SELECT: i32 = 400;
/// Toggle mute of slot `k`.
pub const MUTE: i32 = 410;
/// Toggle solo of slot `k`.
pub const SOLO: i32 = 420;
/// Set the level of slot `k` to `value` (0..1), as a finger drags the bar.
pub const LEVEL: i32 = 430;
/// Empty slot `k`.
pub const CLEAR: i32 = 440;
/// Open or close the app picker for the selected slot (or the first empty one).
pub const PICKER: i32 = 450;
/// Put picker entry `k` in the picked slot.
pub const PICK: i32 = 460;
/// The footswitch: record, play, overdub, next part (pad 6).
pub const STOMP: i32 = 470;
/// A fill now (pad 16).
pub const FILL: i32 = 471;
/// Go to song part `k` at the next bar (pads 1-5).
pub const PART: i32 = 480;
/// Recall scene `k` (pads 13-15).
pub const SCENE: i32 = 490;
/// Leave the Focus screen.
pub const BACK: i32 = 473;
/// Open the focused app full screen (the shell shows a way back).
pub const OPEN: i32 = 474;
/// Step dial `k` (0..8) of the Focus screen by `value` clicks (a drag turns into whole clicks).
pub const DIAL: i32 = 500;
/// How many dials one Focus page shows.
pub const DIALS: usize = 8;
/// Next (value > 0) or previous page of dials.
pub const PAGE: i32 = 520;
/// Show page `k` of the top row (0 PERFORM, 1 RACK, 2 ROUTE, 3 MIDI, 4 SET).
pub const TAB: i32 = 530;
/// Route row `k` (0..8): row 0 is Busker's own input, the rest are the rack apps' note outputs. A tap steps it on.
pub const ROUTE: i32 = 540;
/// Load song `k` of the setlist (the SET page's rows).
pub const SONG: i32 = 550;
/// Step slot `k`'s output (Main, Out 2, Out 3, Main + Out 2, Main + Out 3).
pub const OUT: i32 = 560;
/// Step slot `k`'s role label (the RACK page's rows).
pub const ROLE: i32 = 570;
/// Route rows one page shows.
pub const ROUTES: usize = 8;
/// The most apps the picker lists at once.
pub const PICK_MAX: usize = 16;

/// A role from the app's name. The manifest category would be better, but Busker is not handed manifests; the guess
/// only labels and colours the card, and routing never reads it.
pub fn guess_role(app: &str) -> Role {
    let n = app.to_ascii_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| n.contains(x));
    if has(&["drum", "beat", "kick", "perc", "foundry"]) {
        Role::Drums
    } else if has(&["sampler", "chop", "stem", "dj", "player", "backing"]) {
        Role::Backing
    } else if has(&["loop"]) {
        Role::Loops
    } else if has(&["seq", "phrase", "arp"]) {
        Role::Seq
    } else if has(&["input", "mic", "guitar"]) {
        Role::Input
    } else if has(&["clouds", "beads", "reverb", "delay", "verb", "echo", "filter", "warps", "rack"]) {
        Role::Fx
    } else {
        Role::Synth
    }
}

#[derive(Default)]
pub struct RackUi {
    pub selected: usize,
    /// The slot the picker is filling, or None while it is closed.
    pub picking: Option<usize>,
    /// Channels the device block has, so a slot sent to an output the device lacks says so.
    pub out_channels: usize,
    /// The big-dials screen for the selected app.
    pub focus: bool,
    /// Name of the app the player asked to open full screen; the shell takes it once.
    pub open_request: Option<String>,
    pub page: usize,
    /// 0 = PERFORM, 1 = RACK, 2 = ROUTE, 3 = MIDI, 4 = SET.
    pub tab: usize,
}

/// Layout handed to the panel by `BuskerApp::slint_panel`: text = 8 slots x 4, clock, 8 dials x (label, value), 8 route rows x (what, where);
/// numbers = 8 slots x 6, part, scene, focus, page, pages, 8 dial places, tab.
/// Everything the panel draws, flat, so a Slint model can take it as it is.
#[derive(Default, Debug, PartialEq)]
pub struct RackView {
    /// Per slot, four strings: app name, role label, detail line, level text. Empty name = empty slot.
    pub text: Vec<String>,
    /// Per slot, six numbers: level 0..1, muted, soloed, peak 0..1, selected, occupied.
    pub num: Vec<f32>,
    /// The picker's entries (bus source names), empty while it is closed.
    pub picker: Vec<String>,
    pub focus: bool,
    /// Focus page shown, and how many pages the app's dials make.
    pub page: usize,
    pub pages: usize,
    /// This page's dials: (label, value text, place on its range), at most `DIALS`.
    pub dials: Vec<(String, String, f32)>,
    pub tab: usize,
    /// The list rows of the ROUTE page (what is routed, where it goes now) or of the SET page (song, its settings).
    pub route: Vec<(String, String)>,
}

impl RackUi {
    /// Applies a touch. `candidates` are the apps that could go in a slot now, in picker order.
    /// Returns a line for the status bar when something was refused.
    pub fn command(&mut self, rack: &mut Rack, candidates: &[String], code: i32, value: f32) -> Option<String> {
        let slot = |base: i32| (code - base) as usize;
        match code {
            c if (SELECT..SELECT + MAX_SLOTS as i32).contains(&c) => {
                let k = slot(SELECT);
                // A second tap on the selected app opens its Focus screen; the first just selects it.
                let again = k == self.selected && rack.app(k).is_some() && !self.focus && self.picking.is_none();
                if k != self.selected {
                    self.page = 0;
                }
                self.selected = k;
                // Tapping an empty card opens the picker for it, so loading an app is one tap.
                self.picking = rack.app(k).is_none().then_some(k);
                self.focus = (again || self.focus) && rack.app(k).is_some();
            }
            c if (MUTE..MUTE + MAX_SLOTS as i32).contains(&c) => rack.set_mute(slot(MUTE), !rack.muted(slot(MUTE))),
            c if (SOLO..SOLO + MAX_SLOTS as i32).contains(&c) => rack.set_solo(slot(SOLO), !rack.soloed(slot(SOLO))),
            c if (LEVEL..LEVEL + MAX_SLOTS as i32).contains(&c) => rack.set_level(slot(LEVEL), value),
            c if (CLEAR..CLEAR + MAX_SLOTS as i32).contains(&c) => {
                rack.clear(slot(CLEAR));
                self.picking = None;
                self.focus = false;
            }
            c if (OUT..OUT + MAX_SLOTS as i32).contains(&c) => rack.cycle_dest(slot(OUT)),
            c if (ROLE..ROLE + MAX_SLOTS as i32).contains(&c) => rack.cycle_role(slot(ROLE)),
            BACK => self.focus = false,
            OPEN => {
                if let Some((name, _)) = rack.app(self.selected) {
                    self.open_request = Some(name.to_string());
                }
            }
            c if (TAB..TAB + 5).contains(&c) => {
                let k = (c - TAB) as usize;
                {
                    self.tab = k;
                    self.picking = None;
                    self.focus = false;
                }
            }
            PICKER => {
                self.picking = match self.picking {
                    Some(_) => None,
                    None => Some(self.selected.min(MAX_SLOTS - 1)),
                };
            }
            c if (PICK..PICK + PICK_MAX as i32).contains(&c) => {
                let (Some(s), Some(app)) = (self.picking, candidates.get(slot(PICK))) else { return None };
                match rack.assign(s, app, guess_role(app)) {
                    Ok(()) => {
                        self.selected = s;
                        self.picking = None;
                    }
                    Err(e) => return Some(e),
                }
            }
            _ => {}
        }
        None
    }

    pub fn view(&self, rack: &Rack, candidates: &[String], dials: &[(String, String, f32)], route: &[(String, String)]) -> RackView {
        let mut v = RackView::default();
        v.tab = self.tab;
        v.route = route.iter().take(ROUTES).cloned().collect();
        v.focus = self.focus && rack.app(self.selected).is_some();
        v.pages = dials.len().div_ceil(DIALS).max(1);
        v.page = self.page.min(v.pages - 1);
        v.dials = dials.iter().skip(v.page * DIALS).take(DIALS).cloned().collect();
        for s in 0..MAX_SLOTS {
            match rack.app(s) {
                Some((app, role)) => {
                    let d = rack.dest(s);
                    let lacking = (d & crate::rack::OUT2 != 0 && crate::out_pairs::OutPairs::reachable(self.out_channels.max(2)) < 1) || (d & crate::rack::OUT3 != 0 && crate::out_pairs::OutPairs::reachable(self.out_channels.max(2)) < 2);
                    let mut detail = crate::rack::dest_label(d);
                    if lacking {
                        detail.push_str(" (no such output)");
                    }
                    if rack.muted(s) {
                        detail.push_str(" \u{b7} muted");
                    } else if rack.soloed(s) {
                        detail.push_str(" \u{b7} solo");
                    }
                    v.text.extend([app.to_string(), role.label().to_string(), detail, format!("{:.0}%", rack.level(s) * 100.0)]);
                    v.num.extend([rack.level(s), rack.muted(s) as u8 as f32, rack.soloed(s) as u8 as f32, rack.peak(s), (s == self.selected) as u8 as f32, 1.0]);
                }
                None => {
                    v.text.extend([String::new(), String::new(), String::new(), String::new()]);
                    v.num.extend([0.0, 0.0, 0.0, 0.0, (s == self.selected) as u8 as f32, 0.0]);
                }
            }
        }
        if self.picking.is_some() {
            v.picker = candidates.iter().take(PICK_MAX).cloned().collect();
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_bus::AudioBus;
    use std::sync::Arc;

    fn setup() -> (Rack, RackUi, Vec<String>) {
        let bus = Arc::new(AudioBus::new());
        bus.register("Analog Drums");
        bus.register("Atlas");
        (Rack::new(bus), RackUi::default(), vec!["Analog Drums".into(), "Atlas".into()])
    }

    #[test]
    fn tapping_an_empty_card_opens_the_picker_and_one_more_tap_loads_the_app() {
        let (mut r, mut ui, c) = setup();
        assert!(ui.command(&mut r, &c, SELECT + 2, 0.0).is_none());
        assert_eq!(ui.picking, Some(2));
        assert_eq!(ui.view(&r, &c, &[], &[]).picker, c);
        assert!(ui.command(&mut r, &c, PICK + 1, 0.0).is_none());
        assert_eq!(r.app(2), Some(("Atlas", Role::Synth)));
        assert_eq!(ui.picking, None);
        assert_eq!(ui.selected, 2);
    }

    #[test]
    fn a_second_tap_focuses_and_back_leaves_and_the_dials_page_by_eight() {
        let (mut r, mut ui, c) = setup();
        ui.command(&mut r, &c, SELECT, 0.0);
        ui.command(&mut r, &c, PICK, 0.0);
        assert!(!ui.focus, "loading an app does not focus it");
        ui.command(&mut r, &c, SELECT, 0.0);
        assert!(ui.focus);
        let dials: Vec<_> = (0..11).map(|i| (format!("D{i}"), "0".to_string(), 0.5)).collect();
        let v = ui.view(&r, &c, &dials, &[]);
        assert!(v.focus && v.pages == 2 && v.dials.len() == 8);
        ui.page = 1;
        assert_eq!(ui.view(&r, &c, &dials, &[]).dials.len(), 3);
        ui.command(&mut r, &c, SELECT + 3, 0.0);
        assert!(!ui.focus && ui.page == 0, "an empty card opens the picker, not focus");
        ui.command(&mut r, &c, SELECT, 0.0);
        ui.command(&mut r, &c, BACK, 0.0);
        assert!(!ui.focus);
    }

    #[test]
    fn open_asks_the_shell_for_the_focused_app_once() {
        let (mut r, mut ui, c) = setup();
        ui.command(&mut r, &c, SELECT, 0.0);
        ui.command(&mut r, &c, PICK, 0.0);
        ui.command(&mut r, &c, OPEN, 0.0);
        assert!(ui.open_request.is_some());
        assert!(ui.open_request.take().is_some() && ui.open_request.is_none());
    }

    #[test]
    fn every_tab_switches_and_leaving_perform_closes_focus_and_the_picker() {
        let (mut r, mut ui, c) = setup();
        ui.command(&mut r, &c, SELECT, 0.0);
        ui.command(&mut r, &c, TAB + 2, 0.0);
        assert_eq!((ui.tab, ui.picking), (2, None));
        ui.command(&mut r, &c, TAB + 1, 0.0);
        assert_eq!(ui.tab, 1);
        ui.command(&mut r, &c, TAB + 4, 0.0);
        assert_eq!(ui.tab, 4);
        ui.command(&mut r, &c, TAB + 2, 0.0);
        let rows = vec![("Busker input".to_string(), "TEST GUITAR".to_string())];
        assert_eq!(ui.view(&r, &c, &[], &rows).route, rows);
        ui.command(&mut r, &c, TAB, 0.0);
        assert_eq!(ui.tab, 0);
    }

    #[test]
    fn mute_solo_level_and_clear_reach_the_rack() {
        let (mut r, mut ui, c) = setup();
        ui.command(&mut r, &c, SELECT, 0.0);
        ui.command(&mut r, &c, PICK, 0.0);
        assert_eq!(r.app(0), Some(("Analog Drums", Role::Drums)));
        ui.command(&mut r, &c, MUTE, 0.0);
        assert!(r.muted(0));
        ui.command(&mut r, &c, MUTE, 0.0);
        assert!(!r.muted(0));
        ui.command(&mut r, &c, SOLO, 0.0);
        assert!(r.soloed(0));
        ui.command(&mut r, &c, LEVEL, 0.25);
        assert_eq!(r.level(0), 0.25);
        let v = ui.view(&r, &c, &[], &[]);
        assert_eq!(v.text[0], "Analog Drums");
        assert_eq!(v.text[3], "25%");
        assert_eq!(v.num[5], 1.0);
        ui.command(&mut r, &c, CLEAR, 0.0);
        assert!(r.app(0).is_none() && !r.soloed(0));
    }

    #[test]
    fn a_pick_with_nothing_open_or_out_of_range_does_nothing() {
        let (mut r, mut ui, c) = setup();
        assert!(ui.command(&mut r, &c, PICK, 0.0).is_none());
        ui.command(&mut r, &c, SELECT + 1, 0.0);
        assert!(ui.command(&mut r, &c, PICK + 9, 0.0).is_none());
        assert!(r.app(1).is_none());
        ui.command(&mut r, &c, 12345, 0.0);
    }

    #[test]
    fn a_missing_app_is_refused_with_a_reason() {
        let (mut r, mut ui, _) = setup();
        let c = vec!["Gone".to_string()];
        ui.command(&mut r, &c, SELECT, 0.0);
        assert!(ui.command(&mut r, &c, PICK, 0.0).unwrap().contains("publishes no audio"));
        assert!(r.app(0).is_none());
        assert_eq!(ui.picking, Some(0), "the picker stays open to try again");
    }

    #[test]
    fn out_steps_the_destination_and_a_missing_output_is_said_on_the_card() {
        let (mut r, mut ui, c) = setup();
        ui.command(&mut r, &c, SELECT, 0.0);
        ui.command(&mut r, &c, PICK, 0.0);
        ui.out_channels = 2;
        assert_eq!(ui.view(&r, &c, &[], &[]).text[2], "Main");
        ui.command(&mut r, &c, OUT, 0.0);
        assert_eq!(r.dest(0), crate::rack::OUT2);
        assert_eq!(ui.view(&r, &c, &[], &[]).text[2], "Out 2 (no such output)");
        ui.out_channels = 6;
        assert_eq!(ui.view(&r, &c, &[], &[]).text[2], "Out 2");
    }

    #[test]
    fn the_rack_page_steps_a_role() {
        let (mut r, mut ui, c) = setup();
        ui.command(&mut r, &c, SELECT, 0.0);
        ui.command(&mut r, &c, PICK, 0.0);
        let was = r.app(0).unwrap().1;
        ui.command(&mut r, &c, ROLE, 0.0);
        assert_eq!(r.app(0).unwrap().1, was.next());
        ui.command(&mut r, &c, ROLE + 5, 0.0);
    }

    #[test]
    fn the_footswitch_row_pushes_the_same_commands_as_the_pads() {
        let mut a = super::super::BuskerApp::bare();
        use crate::app::App;
        a.slint_pointer_pick(STOMP as f32, 0.0);
        a.slint_pointer_pick((PART + 2) as f32, 0.0);
        a.slint_pointer_pick((SCENE + 1) as f32, 0.0);
        a.slint_pointer_pick(FILL as f32, 0.0);
        let mut got = Vec::new();
        while let Some(c) = a.sh.cmds.pop() {
            got.push(c);
        }
        assert!(got.contains(&crate::apps::busker::shared::Cmd::Stomp));
        assert!(got.contains(&crate::apps::busker::shared::Cmd::Part(2)));
        assert!(got.contains(&crate::apps::busker::shared::Cmd::Fill));
        assert_eq!(a.cur_scene, 1);
    }

    #[test]
    fn roles_are_guessed_from_names() {
        assert_eq!(guess_role("Analog Drums"), Role::Drums);
        assert_eq!(guess_role("Clouds"), Role::Fx);
        assert_eq!(guess_role("Sampler"), Role::Backing);
        assert_eq!(guess_role("Atlas"), Role::Synth);
    }
}
