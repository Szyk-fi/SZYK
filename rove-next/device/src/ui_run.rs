//! Wiring between the Slint shell and the render worker.
use crate::ui::{ActionItem, ControlItem, InsertItem, ShellWindow, SlotItem, TileItem};
use rove_device::worker::{Command, ControlSlot, Snapshot, Tile, WorkerHandle};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::{cell::RefCell, rc::Rc, time::Duration};

/// Computer-keyboard piano for development on the Mac, one octave from C.
const KEYS: [&str; 13] = [
    "a", "w", "s", "e", "d", "f", "t", "g", "y", "h", "u", "j", "k",
];

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

/// Fill the picker from the catalog: groups that have something for the
/// picker's kind (with "All" first) and the rows of the chosen group.
fn refresh_picker(window: &ShellWindow, catalog: &[Tile]) {
    let kind = if window.get_picker_mode() == 3 {
        "effect"
    } else {
        "synth"
    };
    let groups: Vec<&str> = rove_device::category::groups(kind)
        .into_iter()
        .filter(|g| catalog.iter().any(|t| t.kind == kind && t.category == *g))
        .collect();
    let chosen = usize::try_from(window.get_picker_category())
        .ok()
        .and_then(|n| n.checked_sub(1))
        .and_then(|n| groups.get(n).copied());
    window.set_categories(model(
        std::iter::once("All")
            .chain(groups.iter().copied())
            .map(SharedString::from)
            .collect(),
    ));
    window.set_choices(model(
        catalog
            .iter()
            .filter(|t| t.kind == kind && chosen.is_none_or(|g| t.category == g))
            .map(|t| TileItem {
                id: t.id.as_str().into(),
                release: i32::try_from(t.release).unwrap_or(i32::MAX),
                title: t.title.as_str().into(),
                icon: t.icon.as_str().into(),
                kind: t.kind.as_str().into(),
                category: t.category.as_str().into(),
                about: t.about.as_str().into(),
            })
            .collect(),
    ));
}

fn controls(items: &[ControlSlot]) -> ModelRc<ControlItem> {
    model(
        items
            .iter()
            .map(|c| ControlItem {
                label: c.label.as_str().into(),
                value: c.value.as_str().into(),
                normalized: c.normalized,
            })
            .collect(),
    )
}

fn apply(window: &ShellWindow, s: &Snapshot, device: &str) {
    refresh_picker(window, &s.catalog);
    window.set_slots(model(
        s.slots
            .iter()
            .map(|x| SlotItem {
                title: x.title.as_str().into(),
                macros: controls(&x.macros),
                inserts: model(
                    x.inserts
                        .iter()
                        .map(|i| InsertItem {
                            id: i32::try_from(i.id).unwrap_or(i32::MAX),
                            title: i.title.as_str().into(),
                        })
                        .collect(),
                ),
                level: x.level,
                mute: x.mute,
                linked: x.linked,
                selected: x.selected,
                peak: x.peak,
            })
            .collect(),
    ));
    if let Some(i) = s.slots.iter().position(|x| x.selected) {
        window.set_rack_index(i32::try_from(i).unwrap_or(0));
    }
    window.set_master(s.master);
    match &s.app {
        Some(app) => {
            window.set_app_open(true);
            window.set_app_title(app.title.as_str().into());
            window.set_pages(model(
                app.pages
                    .iter()
                    .map(|p| SharedString::from(p.as_str()))
                    .collect(),
            ));
            window.set_page(i32::try_from(app.page).unwrap_or(0));
            window.set_bank(i32::try_from(app.bank).unwrap_or(0));
            window.set_banks(i32::try_from(app.banks).unwrap_or(1));
            window.set_controls(controls(&app.controls));
            window.set_actions(model(
                app.actions
                    .iter()
                    .map(|(id, title)| ActionItem {
                        id: id.as_str().into(),
                        title: title.as_str().into(),
                    })
                    .collect(),
            ));
        }
        None => window.set_app_open(false),
    }
    let mut status = format!(
        "{device} · underruns {} · late {} · worst {} us",
        s.underruns, s.late_blocks, s.worst_render_us
    );
    if let Some(e) = &s.error {
        status.push_str(" · ");
        status.push_str(e);
    }
    window.set_status(status.into());
}

pub fn run(worker: WorkerHandle, device: String) -> Result<(), String> {
    let window = ShellWindow::new().map_err(|e| e.to_string())?;
    let worker = Rc::new(worker);

    macro_rules! send {
        ($name:ident, |$($arg:ident: $ty:ty),*| $cmd:expr) => {{
            let w = Rc::clone(&worker);
            window.$name(move |$($arg: $ty),*| w.send($cmd));
        }};
    }
    fn index(i: i32) -> usize {
        usize::try_from(i).unwrap_or(usize::MAX)
    }
    fn release(r: i32) -> u32 {
        u32::try_from(r).unwrap_or(1)
    }
    send!(on_add_slot, |id: SharedString, r: i32| Command::AddSlot {
        id: id.to_string(),
        release: release(r),
    });
    send!(on_select_slot, |i: i32| Command::Select(index(i)));
    send!(on_remove_slot, |i: i32| Command::RemoveSlot(index(i)));
    send!(on_swap, |i: i32, id: SharedString, r: i32| Command::Swap {
        slot: index(i),
        id: id.to_string(),
        release: release(r),
    });
    send!(on_add_insert, |i: i32, id: SharedString, r: i32| {
        Command::AddInsert {
            slot: index(i),
            id: id.to_string(),
            release: release(r),
        }
    });
    send!(on_remove_insert, |i: i32, n: i32| Command::RemoveInsert {
        slot: index(i),
        position: index(n),
    });
    send!(on_slot_macro, |i: i32, n: i32, value: f32| Command::Macro {
        slot: index(i),
        index: index(n),
        value,
    });
    send!(on_slot_mix, |i: i32, level: f32, mute: bool| {
        Command::SlotMix {
            slot: index(i),
            level,
            mute,
        }
    });
    send!(on_link, |i: i32, linked: bool| Command::Link {
        slot: index(i),
        linked,
    });
    send!(on_show, |id: i32| Command::Show(
        u64::try_from(id).unwrap_or(u64::MAX)
    ));
    send!(on_control, |slot: i32, value: f32| Command::Control {
        slot: usize::try_from(slot).unwrap_or(usize::MAX),
        value,
    });
    send!(on_page_selected, |i: i32| Command::Page(
        usize::try_from(i).unwrap_or(0)
    ));
    send!(on_bank_selected, |i: i32| Command::Bank(
        usize::try_from(i).unwrap_or(0)
    ));
    send!(on_action, |id: SharedString| Command::Action(
        id.to_string()
    ));
    send!(on_master_level, |level: f32| Command::Master(level));
    {
        let w = Rc::clone(&worker);
        window.on_all_off(move || w.send(Command::AllNotesOff));
    }
    {
        let (w, weak) = (Rc::clone(&worker), window.as_weak());
        window.on_filter(move || {
            if let Some(win) = weak.upgrade() {
                refresh_picker(&win, &w.snapshot().catalog);
            }
        });
    }
    let held_keys = Rc::new(RefCell::new([None::<u8>; 13]));
    {
        let (w, weak, held) = (Rc::clone(&worker), window.as_weak(), Rc::clone(&held_keys));
        window.on_key_down(move |text| {
            let text = text.to_lowercase();
            let Some(win) = weak.upgrade() else { return };
            match text.as_str() {
                "z" => {
                    w.send(Command::AllNotesOff);
                    win.set_octave((win.get_octave() - 1).max(-3));
                }
                "x" => {
                    w.send(Command::AllNotesOff);
                    win.set_octave((win.get_octave() + 1).min(3));
                }
                _ => {
                    if let Some(i) = KEYS.iter().position(|k| *k == text) {
                        let note = win.get_base_note()
                            + win.get_octave() * 12
                            + i32::try_from(i).unwrap_or(0);
                        if let Ok(key) = u8::try_from(note) {
                            if let Some(cell) = held.borrow_mut().get_mut(i) {
                                *cell = Some(key);
                            }
                            w.send(Command::NoteOn { key, velocity: 100 });
                        }
                    }
                }
            }
        });
    }
    {
        let (w, held) = (Rc::clone(&worker), Rc::clone(&held_keys));
        window.on_key_up(move |text| {
            let text = text.to_lowercase();
            if let Some(i) = KEYS.iter().position(|k| *k == text) {
                if let Some(key) = held.borrow_mut().get_mut(i).and_then(Option::take) {
                    w.send(Command::NoteOff { key });
                }
            }
        });
    }

    let timer = slint::Timer::default();
    {
        let (w, weak) = (Rc::clone(&worker), window.as_weak());
        let last = RefCell::new(Snapshot::default());
        timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(33),
            move || {
                let snap = w.snapshot();
                if *last.borrow() != snap {
                    if let Some(win) = weak.upgrade() {
                        apply(&win, &snap, &device);
                    }
                    *last.borrow_mut() = snap;
                }
            },
        );
    }
    window.run().map_err(|e| e.to_string())?;
    drop(timer);
    worker.send(Command::AllNotesOff);
    Ok(())
}
