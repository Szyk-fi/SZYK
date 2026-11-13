//! Slint states built from the apps' extras.
use super::*;

/// Vector Filter's menu panel data as Slint structs.
pub(crate) fn vfm_state(x: app::VfMenuExtra) -> VfmState {
    VfmState {
        kicker: x.kicker.into(), title: x.title.into(), level: x.level, level_text: x.level_text.into(), selected: x.selected,
        rows: Rc::new(slint::VecModel::from(x.rows.into_iter().map(|r| VfmRow { label: r.label.into(), value: r.value.into(), kind: r.kind, norm: r.norm, default_norm: r.default_norm, warn: r.warn, choice: r.choice }).collect::<Vec<_>>())).into(),
        help: x.help.into(), hint: x.hint.into(),
    }
}
/// Tessera's panel data as Slint structs.
pub(crate) fn tessera_state(x: app::TesseraExtra) -> TsState {
    let strs = |v: Vec<String>| -> slint::ModelRc<slint::SharedString> { Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into() };
    TsState {
        patch: x.patch.into(), patch_sub: x.patch_sub.into(), edited: x.edited, fav: x.fav, can_fav: x.can_fav, level: x.level, level_text: x.level_text.into(),
        tabs: strs(x.tabs), tab: x.tab, layer: x.layer, layer_text: x.layer_text.into(), chips: strs(x.chips), chip: x.chip, pager: x.pager.into(),
        dials: Rc::new(slint::VecModel::from(x.dials.into_iter().map(|d| TsDial { label: d.label.into(), value: d.value.into(), norm: d.norm, default_norm: d.default_norm, on: d.on, stepped: d.stepped }).collect::<Vec<_>>())).into(),
        pads: x.pads.into(), hint: x.hint.into(), voices: x.voices.into(),
    }
}
/// Membrane, Murmur, Bent and Graft's panel data as Slint structs.
pub(crate) fn szyk_state(x: app::SzykExtra) -> SzState {
    let strs = |v: Vec<String>| -> slint::ModelRc<slint::SharedString> { Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into() };
    let nums = |v: Vec<f32>| -> slint::ModelRc<f32> { Rc::new(slint::VecModel::from(v)).into() };
    SzState {
        title: x.title.into(), kicker: x.kicker.into(), status: x.status.into(), status_on: x.status_on, level: x.level, level_text: x.level_text.into(),
        dials: Rc::new(slint::VecModel::from(x.dials.into_iter().map(|d| SzDial { label: d.label.into(), value: d.value.into(), unit: d.unit.into(), norm: d.norm, lit: d.lit }).collect::<Vec<_>>())).into(),
        paths: strs(x.paths), pads: nums(x.pads), values: nums(x.values), labels: strs(x.labels), hint: x.hint.into(), menu: x.menu,
    }
}
/// Projects' panel data as Slint structs.
pub(crate) fn projects_state(x: app::ProjectsExtra) -> PrjState {
    let strs = |v: Vec<String>| -> slint::ModelRc<slint::SharedString> { Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into() };
    PrjState {
        path: x.path.into(), count: x.count, first: x.first, selected: x.selected, visible: x.visible,
        rows: Rc::new(slint::VecModel::from(x.rows.into_iter().map(|r| PrjRow { name: r.name.into(), kind: r.kind.into(), kind_id: r.kind_id, date: r.date.into(), info: r.info.into(), selected: r.selected }).collect::<Vec<_>>())).into(),
        d_title: x.d_title.into(), d_kind: x.d_kind.into(), d_kind_id: x.d_kind_id, d_labels: strs(x.d_labels), d_values: strs(x.d_values),
        has_sel: x.has_sel, can_open: x.can_open, mode: x.mode, focus: x.focus, note: x.note.into(), session: x.session.into(), can_session: x.can_session,
        kb_title: x.kb_title.into(), kb_text: x.kb_text.into(),
        kb_keys: Rc::new(slint::VecModel::from(x.kb_keys.into_iter().map(|c| KbCell { label: c.label.into(), x: c.x, y: c.y, w: c.w, h: c.h, focus: c.focus, kind: c.kind, on: c.on }).collect::<Vec<_>>())).into(),
    }
}

/// Sorter's panel data as Slint structs. The map picture is only rebuilt when Rust painted a new one.
pub(crate) fn sorter_state(ui: &LiveHomeScreen, x: crate::apps::sorter::SorterExtra) -> SorterState {
    use slint::{ModelRc, SharedString, VecModel};
    static MAP_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);
    let col = |c: u32| slint::Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8);
    let strs = |v: Vec<String>| -> ModelRc<SharedString> { Rc::new(VecModel::from(v.into_iter().map(SharedString::from).collect::<Vec<_>>())).into() };
    let mark = |m: &crate::apps::sorter::Mark| SorterMark { x: m.x, y: m.y, color: col(m.rgb), text: m.text.clone().into(), n: m.n, shown: m.shown };
    let map = match &x.map {
        Some(px) if x.map_size.0 > 0 && px.len() >= (x.map_size.0 * x.map_size.1 * 4) as usize
            && MAP_GEN.swap(x.map_gen, std::sync::atomic::Ordering::Relaxed) != x.map_gen => {
            let mut buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(x.map_size.0, x.map_size.1);
            buf.make_mut_bytes().copy_from_slice(&px[..(x.map_size.0 * x.map_size.1 * 4) as usize]);
            slint::Image::from_rgba8(buf)
        }
        _ => ui.get_srt().map,
    };
    let c = &x.card;
    SorterState {
        view: x.view, menu: x.menu, state: x.state, busy: x.busy, progress: x.progress, count: x.count,
        status: x.status.into(), status2: x.status2.into(), folder: x.folder.into(), engine: x.engine.into(), message: x.message.into(),
        hint_keys: strs(x.hint_keys), hint_texts: strs(x.hint_texts),
        map, zoom_text: x.zoom_text.into(), zoomed: x.zoomed, cursor: mark(&x.cursor),
        marks: Rc::new(VecModel::from(x.marks.iter().map(mark).collect::<Vec<_>>())).into(),
        names: Rc::new(VecModel::from(x.names.iter().map(mark).collect::<Vec<_>>())).into(),
        lines: x.lines.into(),
        chip_focus: x.chip_focus,
        chips: Rc::new(VecModel::from(x.chips.iter().map(|k| SorterChip { id: k.id, name: k.name.clone().into(), count: k.count, color: col(k.rgb), on: k.on, all: k.all }).collect::<Vec<_>>())).into(),
        card: SorterCard {
            has: c.has, name: c.name.clone().into(), folder: c.folder.clone().into(), kind: c.kind.clone().into(), color: col(c.rgb),
            unsure: c.unsure, is_loop: c.is_loop, wave: c.wave.clone().into(), head: c.head, playing: c.playing,
            labels: strs(c.labels.clone()), values: strs(c.values.clone()), level: c.level,
        },
        pads: Rc::new(VecModel::from(x.pads.iter().map(|p| SorterPad { n: p.n, color: col(p.rgb), on: p.on, label: p.label.clone().into(), playing: p.playing }).collect::<Vec<_>>())).into(),
        sort: x.sort, sorts: strs(x.sorts),
        rows: Rc::new(VecModel::from(x.rows.iter().map(|r| SorterRow {
            index: r.index, name: r.name.clone().into(), folder: r.folder.clone().into(), kind: r.kind.clone().into(), color: col(r.rgb),
            secs: r.secs.clone().into(), info: r.info.clone().into(), thumb: r.thumb.clone().into(), level: r.level,
            selected: r.selected, is_loop: r.is_loop, unsure: r.unsure,
        }).collect::<Vec<_>>())).into(),
        row_first: x.row_first, row_total: x.row_total,
        cells: Rc::new(VecModel::from(x.cells.iter().map(|k| SorterCell {
            n: k.n, kind: k.kind.clone().into(), color: col(k.rgb), name: k.name.clone().into(), secs: k.secs.clone().into(),
            info: k.info.clone().into(), thumb: k.thumb.clone().into(), filled: k.filled, locked: k.locked, selected: k.selected, playing: k.playing,
        }).collect::<Vec<_>>())).into(),
        kit_sel: x.kit_sel, kit_seed: x.kit_seed.into(), kit_take: x.kit_take, kit_filled: x.kit_filled, kit_locked: x.kit_locked,
        menu_rows: strs(x.menu_rows), menu_values: strs(x.menu_values), menu_sel: x.menu_sel,
    }
}

