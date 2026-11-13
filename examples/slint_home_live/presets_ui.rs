//! The preset sheet.
use super::*;

/// The preset sheet over the app on screen: the session and list model while it is open, and what was tapped since the last frame.
pub(crate) struct PresetUi {
    pub(crate) open: bool,
    pub(crate) app: usize,
    pub(crate) name: String,
    pub(crate) session: Option<presets::Session>,
    pub(crate) browser: Option<presets::browser::Browser>,
    pub(crate) pending: Vec<PresetEv>,
    pub(crate) note: String,
    pub(crate) seed: u64,
    /// When the F2 key went down, and how long it was held once it came up (a long press opens the sheet).
    pub(crate) f2_down: Option<std::time::Instant>,
    pub(crate) f2_held: Option<std::time::Duration>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum PresetEv { Open(usize), Row(usize), Star(usize), Chip(usize), Btn(i32), Step(i32), Load }

/// How long F2 is held to open the sheet.
pub(crate) const PRESET_HOLD: std::time::Duration = std::time::Duration::from_millis(500);

impl PresetUi {
    pub(crate) fn new() -> Self {
        Self { open: false, app: 0, name: String::new(), session: None, browser: None, pending: Vec::new(), note: String::new(), seed: 1, f2_down: None, f2_held: None }
    }
}

/// Entries, categories, favourites and the loaded one, as the list model wants them.
pub(crate) fn preset_refresh(s: &mut presets::Session, a: &mut dyn app::App, b: &mut presets::browser::Browser) {
    let entries = s.entries(a);
    let cats = s.categories(a);
    let favs: Vec<bool> = entries.iter().enumerate().map(|(i, e)| s.is_favourite(a, i, e)).collect();
    let cur = s.current(a);
    b.replace(entries, cats, favs, cur);
}

pub(crate) fn preset_frame(ui: &LiveHomeScreen, p: &mut PresetUi, apps: &mut [(String, Box<dyn app::App>)], active: Option<usize>) {
    if p.open && active != Some(p.app) { p.open = false; p.session = None; p.browser = None; }
    for e in std::mem::take(&mut p.pending) {
        if let PresetEv::Open(i) = e {
            if p.open { continue; }
            let Some((name, a)) = apps.get_mut(i) else { continue };
            if let Some(mut s) = presets::Session::open(name, a.as_mut()) {
                let mut b = presets::browser::Browser::new(Vec::new(), Vec::new(), Vec::new(), None, s.recents());
                preset_refresh(&mut s, a.as_mut(), &mut b);
                p.open = true; p.app = i; p.name = name.clone(); p.note.clear();
                p.session = Some(s); p.browser = Some(b);
            }
            continue;
        }
        if !p.open { continue; }
        let Some((_, a)) = apps.get_mut(p.app) else { continue };
        let a = a.as_mut();
        let mut close = false;
        {
            let (Some(s), Some(b)) = (p.session.as_mut(), p.browser.as_mut()) else { continue };
            match e {
                PresetEv::Open(_) => {}
                PresetEv::Row(r) => { if let Some(idx) = b.select_row(r) { if s.load(a, idx) { b.set_current(s.current(a)); p.note.clear(); } } }
                PresetEv::Load => { if let Some(idx) = b.selected_entry() { if s.load(a, idx) { b.set_current(s.current(a)); p.note.clear(); } } }
                PresetEv::Star(r) => { if let Some(idx) = b.rows().get(r).map(|x| x.idx) { let now = s.toggle_favourite(a, idx); b.set_fav(idx, now); } }
                PresetEv::Chip(i) => { let first = b.chip_window().1; b.set_chip(first + i); p.note.clear(); }
                PresetEv::Step(d) => { b.step(d); p.note.clear(); }
                PresetEv::Btn(n) => match n {
                    0 => close = true,
                    1 => {
                        // SAVE: the sound on the panel becomes a user preset in the category being browsed.
                        let chips = b.chips().to_vec();
                        let cur_cat = b.current().and_then(|c| b.entries().get(c)).map(|e| e.category.clone());
                        let cat = if b.chip >= presets::browser::RECENT + 1 { chips[b.chip].clone() } else { cur_cat.or_else(|| s.categories(a).first().cloned()).unwrap_or_else(|| "User".into()) };
                        let n = s.entries(a).iter().filter(|e| e.user && e.category == cat).count() + 1;
                        let name = format!("User {n}");
                        match s.save_user(a, &name, &cat) {
                            Ok(_) => { preset_refresh(s, a, b); p.note = format!("SAVED {cat} > {name}"); }
                            Err(e) => p.note = format!("COULD NOT SAVE: {e}"),
                        }
                    }
                    2 => { s.init(a); b.set_current(s.current(a)); p.note = "INIT: the app's starting sound".into(); }
                    3 | 4 => {
                        p.seed = p.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                        if n == 3 { s.randomize(a, p.seed); p.note = "RANDOM: a new sound. SAVE keeps it".into(); } else { s.mutate(a, p.seed); p.note = "MUTATE: a small change. SAVE keeps it".into(); }
                        b.set_current(s.current(a));
                    }
                    5 => { if let Some(idx) = b.selected_entry() { let now = s.toggle_favourite(a, idx); b.set_fav(idx, now); } }
                    6 => b.step_page(-1),
                    7 => b.step_page(1),
                    8 => b.step_letter(-1),
                    9 => b.step_letter(1),
                    10 => b.page_chip(-1),
                    11 => b.page_chip(1),
                    _ => {}
                },
            }
        }
        if close { p.open = false; p.session = None; p.browser = None; }
    }
    ui.set_preset_open(p.open);
    if !p.open { return; }
    let Some(b) = p.browser.as_ref() else { return };
    let rows = b.rows();
    ui.set_preset_title(format!("PRESETS \u{B7} {} \u{B7} {} OF {}", p.name.to_uppercase(), b.len(), b.entries().len()).into());
    let (chips, _first, at) = b.chip_window();
    set_model!(ui, get_preset_chips, set_preset_chips, chips.iter().map(|c| slint::SharedString::from(c.as_str())).collect::<Vec<_>>());
    ui.set_preset_chip_sel(at as i32);
    set_model!(ui, get_preset_names, set_preset_names, rows.iter().map(|r| slint::SharedString::from(r.name.as_str())).collect::<Vec<_>>());
    set_model!(ui, get_preset_cats, set_preset_cats, rows.iter().map(|r| slint::SharedString::from(r.category.as_str())).collect::<Vec<_>>());
    set_model!(ui, get_preset_current, set_preset_current, rows.iter().map(|r| r.current).collect::<Vec<_>>());
    set_model!(ui, get_preset_fav, set_preset_fav, rows.iter().map(|r| r.fav).collect::<Vec<_>>());
    set_model!(ui, get_preset_user, set_preset_user, rows.iter().map(|r| r.user).collect::<Vec<_>>());
    ui.set_preset_selected(rows.iter().position(|r| r.selected).map_or(-1, |x| x as i32));
    ui.set_preset_letter(b.letter_text().into());
    ui.set_preset_page(b.page_text().into());
    ui.set_preset_selected_fav(rows.iter().find(|r| r.selected).map_or(false, |r| r.fav));
    let note = if !p.note.is_empty() {
        p.note.clone()
    } else if let Some(e) = b.selected_entry().and_then(|i| b.entries().get(i)) {
        if e.purpose.is_empty() { format!("{} \u{B7} {}", e.category, e.character) } else { format!("{} \u{B7} {}", e.character, e.purpose) }
    } else {
        "Nothing here. Pick another category, or SAVE the sound on the panel.".into()
    };
    ui.set_preset_note(note.into());
}

// ---------------------------------------------------------------------------------------------------------------
// The ASSIGN sheet (src/assign.rs, docs/ASSIGN.md). The shell owns the sheet's state; the app's router owns the table.
// Each frame: `assign_pre` turns the sheet's taps and the hardware keys into one `Cmd` on this frame's `Input`
// (and swallows the keys the sheet used); the app ticks; `assign_post` reads the app's `assign_view` back into the
// sheet's models.

