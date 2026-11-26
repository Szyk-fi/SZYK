//! The COLOUR sheet in the shell: the taps of the Slint sheet, the hardware keys and a long press on the app's
//! name become events for `colour_sheet::ColourSheet` (src/colour_sheet.rs, where the rules and the tests are);
//! this file puts the sheet's state back on the screen. docs/THEME.md.
use super::*;
use portamax_sim::colour_sheet::{self, ColourSheet, Ev};

/// How long the app's name is held to open the sheet.
pub(crate) const COLOUR_HOLD: std::time::Duration = std::time::Duration::from_millis(500);

pub(crate) struct ColourUi {
    pub(crate) sheet: Option<ColourSheet>,
    pub(crate) app: Option<usize>,
    pub(crate) pending: Vec<Ev>,
    want_open: bool,
    held_since: Option<std::time::Instant>,
    hold_used: bool,
}

impl ColourUi {
    pub(crate) fn new() -> Self {
        Self { sheet: None, app: None, pending: Vec::new(), want_open: false, held_since: None, hold_used: false }
    }
}

fn colour_of(rgb: u32) -> slint::Color {
    slint::Color::from_rgb_u8(((rgb >> 16) & 0xFF) as u8, ((rgb >> 8) & 0xFF) as u8, (rgb & 0xFF) as u8)
}

/// The highlight an app is drawn with when nothing of the owner's is set: its flavour's, else the shared accent.
pub(crate) fn native_accent(name: &str) -> u32 {
    theme::native_of(name).unwrap_or_else(|| flavour::lookup_by_name(name).map_or_else(theme::global_rgb, |d| d.accent))
}

/// The screen colour under an app's highlight.
pub(crate) fn screen_bg(name: &str, background: &theme::ThemeColor) -> u32 {
    flavour::lookup_by_name(name).map_or_else(|| background.as_hsv().rgb(), |d| d.bg)
}

/// Before the app ticks: a long press on the name, or L1 held with a press of K1, opens the sheet;
/// while it is open the D-pad, the dials and R1 drive it and the app does not also see them.
pub(crate) fn colour_pre(cu: &mut ColourUi, input: &mut Input, idx: usize, l1_raw: bool, title_held: bool, now: std::time::Instant) {
    if cu.sheet.is_some() && cu.app != Some(idx) {
        cu.sheet = None;
    }
    cu.app = Some(idx);
    if title_held {
        let since = *cu.held_since.get_or_insert(now);
        if !cu.hold_used && now.duration_since(since) >= COLOUR_HOLD {
            cu.hold_used = true;
            cu.want_open = true;
        }
    } else {
        cu.held_since = None;
        cu.hold_used = false;
    }
    if cu.sheet.is_none() && l1_raw && input.knob1_press {
        cu.want_open = true;
        input.knob1_press = false;
    }
    if cu.sheet.is_some() {
        let steps = input.navigation_steps.signum();
        if steps != 0 { cu.pending.push(Ev::Row(steps)); }
        let turn = if input.nav_x != 0 { input.nav_x.signum() } else if input.knob2 != 0 { input.knob2.signum() } else { input.knob1.signum() };
        if turn != 0 { cu.pending.push(Ev::Step(turn)); }
        if input.knob2_press { cu.pending.push(Ev::Press); }
        if input.knob1_press || input.shoulder_press[1] { cu.pending.push(Ev::Close); }
        input.navigation_steps = 0; input.nav_x = 0; input.knob1 = 0; input.knob2 = 0; input.knob1_press = false; input.knob2_press = false;
        input.shoulder_press = [false, false]; input.shoulders = [false, false];
    }
}

/// Opens the sheet when asked and runs what was tapped since the last frame.
pub(crate) fn colour_apply(cu: &mut ColourUi, name: &str, background: &theme::ThemeColor) {
    if std::mem::take(&mut cu.want_open) && cu.sheet.is_none() {
        let effective = theme::accent_for(name, native_accent(name));
        cu.sheet = Some(ColourSheet::open(name, effective, screen_bg(name, background)));
    }
    for ev in std::mem::take(&mut cu.pending) {
        let Some(s) = cu.sheet.as_mut() else { break };
        s.handle(ev);
        if s.closed { cu.sheet = None; break; }
    }
}

/// On the home screen there is no sheet.
pub(crate) fn colour_home(ui: &LiveHomeScreen, cu: &mut ColourUi) {
    cu.sheet = None;
    cu.app = None;
    cu.pending.clear();
    cu.want_open = false;
    ui.set_colour_open(false);
}

pub(crate) fn colour_frame(ui: &LiveHomeScreen, cu: &ColourUi) {
    let Some(s) = cu.sheet.as_ref() else {
        ui.set_colour_open(false);
        return;
    };
    let v = s.view();
    ui.set_colour_open(true);
    ui.set_colour_title(v.title.into());
    ui.set_colour_note(v.note.into());
    ui.set_colour_hex(v.hex.into());
    ui.set_colour_following(v.following);
    ui.set_colour_focus(v.focus as i32);
    ui.set_colour_swatch(v.swatch);
    ui.set_colour_hue(v.hue);
    ui.set_colour_bright(v.bright);
    ui.set_colour_now(colour_of(v.colour));
    ui.set_colour_on(colour_of(v.on_colour));
    set_model!(ui, get_colour_swatches, set_colour_swatches, colour_sheet::swatches().iter().map(|c| colour_of(*c)).collect::<Vec<_>>());
    set_model!(ui, get_colour_hue_strip, set_colour_hue_strip, colour_sheet::hue_strip().iter().map(|c| colour_of(*c)).collect::<Vec<_>>());
}
