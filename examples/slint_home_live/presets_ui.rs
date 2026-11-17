//! The preset sheet. What a tap, a button or a key does lives in `src/presets/sheet.rs` (the tests drive the same code);
//! this file forwards the events and puts the sheet's state on the screen.
use super::*;

/// The preset sheet over the app on screen: the sheet (session, list model, note, keyboard) while it is open, and what was
/// tapped since the last frame.
pub(crate) struct PresetUi {
    pub(crate) open: bool,
    pub(crate) app: usize,
    pub(crate) name: String,
    pub(crate) sheet: Option<presets::sheet::Sheet>,
    pub(crate) pending: Vec<PresetEv>,
    /// The pads as they were last frame: only a new press counts (src/presets/keys.rs).
    pub(crate) pads: [bool; 16],
    /// The on-screen keyboard of RENAME is up on the screen (so the sheet clears it, and nobody else's).
    pub(crate) kb_up: bool,
    /// When the F2 key went down, and how long it was held once it came up (a long press opens the sheet).
    pub(crate) f2_down: Option<std::time::Instant>,
    pub(crate) f2_held: Option<std::time::Duration>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum PresetEv { Open(usize), Row(usize), Star(usize), Chip(usize), Btn(i32), Step(i32), Load, Kb(usize), KbKeys(i32, i32, bool, bool) }

impl From<presets::keys::Cmd> for PresetEv {
    fn from(c: presets::keys::Cmd) -> Self {
        use presets::keys::Cmd;
        match c { Cmd::Step(d) => PresetEv::Step(d), Cmd::Btn(n) => PresetEv::Btn(n), Cmd::Load => PresetEv::Load, Cmd::Chip(s) => PresetEv::Chip(s), Cmd::Row(r) => PresetEv::Row(r) }
    }
}

fn sheet_ev(e: PresetEv) -> Option<presets::sheet::Ev> {
    use presets::sheet::Ev;
    Some(match e {
        PresetEv::Open(_) => return None,
        PresetEv::Row(r) => Ev::Row(r),
        PresetEv::Star(r) => Ev::Star(r),
        PresetEv::Chip(s) => Ev::Chip(s),
        PresetEv::Btn(n) => Ev::Btn(n),
        PresetEv::Step(d) => Ev::Step(d),
        PresetEv::Load => Ev::Load,
        PresetEv::Kb(i) => Ev::KbTap(i),
        PresetEv::KbKeys(x, y, p, c) => Ev::KbKeys(x, y, p, c),
    })
}

/// How long F2 is held to open the sheet.
pub(crate) const PRESET_HOLD: std::time::Duration = std::time::Duration::from_millis(500);

impl PresetUi {
    pub(crate) fn new() -> Self {
        Self { open: false, app: 0, name: String::new(), sheet: None, pending: Vec::new(), pads: [false; 16], kb_up: false, f2_down: None, f2_held: None }
    }
    pub(crate) fn browser(&self) -> Option<&presets::browser::Browser> {
        self.sheet.as_ref().map(|s| &s.browser)
    }
    pub(crate) fn browser_mut(&mut self) -> Option<&mut presets::browser::Browser> {
        self.sheet.as_mut().map(|s| &mut s.browser)
    }
}

pub(crate) fn preset_frame(ui: &LiveHomeScreen, p: &mut PresetUi, apps: &mut [(String, Box<dyn app::App>)], active: Option<usize>) {
    if p.open && active != Some(p.app) { p.open = false; p.sheet = None; }
    for e in std::mem::take(&mut p.pending) {
        if let PresetEv::Open(i) = e {
            if p.open { continue; }
            let Some((name, a)) = apps.get_mut(i) else { continue };
            if let Some(s) = presets::sheet::Sheet::open(name, a.as_mut()) {
                p.open = true; p.app = i; p.name = name.clone(); p.pads = [false; 16];
                p.sheet = Some(s);
            }
            continue;
        }
        if !p.open { continue; }
        let Some((_, a)) = apps.get_mut(p.app) else { continue };
        let (Some(s), Some(ev)) = (p.sheet.as_mut(), sheet_ev(e)) else { continue };
        s.handle(a.as_mut(), ev);
        if s.closed { p.open = false; p.sheet = None; break; }
    }
    ui.set_preset_open(p.open);
    if !p.open {
        if p.kb_up { ui.set_kb_open(false); p.kb_up = false; }
        return;
    }
    let (app_ix, Some(sh)) = (p.app, p.sheet.as_mut()) else { return };
    let can_manage = apps.get_mut(app_ix).is_some_and(|(_, a)| sh.can_manage(a.as_mut()));
    let b = &sh.browser;
    let rows = b.rows();
    ui.set_preset_title(sh.title().into());
    let view = b.chip_view();
    set_model!(ui, get_preset_chips, set_preset_chips, view.iter().map(|(c, _)| slint::SharedString::from(c.as_str())).collect::<Vec<_>>());
    ui.set_preset_chip_sel(b.chip_slot_of_chosen().map_or(-1, |x| x as i32));
    set_model!(ui, get_preset_names, set_preset_names, rows.iter().map(|r| slint::SharedString::from(r.name.as_str())).collect::<Vec<_>>());
    set_model!(ui, get_preset_cats, set_preset_cats, rows.iter().map(|r| slint::SharedString::from(r.category.as_str())).collect::<Vec<_>>());
    set_model!(ui, get_preset_current, set_preset_current, rows.iter().map(|r| r.current).collect::<Vec<_>>());
    set_model!(ui, get_preset_fav, set_preset_fav, rows.iter().map(|r| r.fav).collect::<Vec<_>>());
    set_model!(ui, get_preset_user, set_preset_user, rows.iter().map(|r| r.user).collect::<Vec<_>>());
    set_model!(ui, get_preset_broken, set_preset_broken, rows.iter().map(|r| r.broken.is_some()).collect::<Vec<_>>());
    ui.set_preset_selected(rows.iter().position(|r| r.selected).map_or(-1, |x| x as i32));
    ui.set_preset_letter(b.letter_text().into());
    ui.set_preset_page(b.page_text().into());
    ui.set_preset_selected_fav(rows.iter().find(|r| r.selected).map_or(false, |r| r.fav));
    ui.set_preset_can_manage(can_manage);
    ui.set_preset_confirm(sh.confirm.is_some() && sh.confirm == b.selected_entry());
    ui.set_preset_note(sh.note_text().into());
    // RENAME: the name keyboard the map's NAME button uses, over the sheet.
    match sh.kb.as_ref() {
        Some((kb, _)) => {
            ui.set_kb_title(kb.title.as_str().into());
            ui.set_kb_text(kb.text().into());
            let cells: Vec<KbCell> = kb.cells().into_iter().map(|c| KbCell { label: c.label.into(), x: c.x, y: c.y, w: c.w, h: c.h, focus: c.focus, kind: c.kind, on: c.on }).collect();
            set_model!(ui, get_kb_keys, set_kb_keys, cells);
            ui.set_kb_open(true);
            p.kb_up = true;
        }
        None => { if p.kb_up { ui.set_kb_open(false); p.kb_up = false; } }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The ASSIGN sheet (src/assign.rs, docs/ASSIGN.md). The shell owns the sheet's state; the app's router owns the table.
// Each frame: `assign_pre` turns the sheet's taps and the hardware keys into one `Cmd` on this frame's `Input`
// (and swallows the keys the sheet used); the app ticks; `assign_post` reads the app's `assign_view` back into the
// sheet's models.
