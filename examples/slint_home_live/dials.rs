//! The play dials and the play column.
use super::*;

pub(crate) fn play_dial_label(app: &mut dyn app::App, dial: i32) -> Option<String> {
    // The dial's label names the setting; an app without a play column
    // (one that builds its Rove screen by hand) is asked for its dials.
    match app.play_column() {
        Some(column) => column.dials.get(dial as usize).map(|d| d.label.clone()),
        None => match app.slint_extra() {
            app::SlintExtra::Rove(r) => r.dials.get(dial as usize).map(|d| d.label.clone()),
            app::SlintExtra::Szyk(x) => x.dials.get(dial as usize).filter(|d| !d.setting.is_empty()).map(|d| d.setting.clone()),
            _ => None,
        },
    }
}

/// A double tap on dial `dial`: the setting it names goes back to the value the app started with.
pub(crate) fn reset_play_dial(app: &mut dyn app::App, dial: i32) -> bool {
    let Some(label) = play_dial_label(app, dial) else { return false; };
    app.reset_setting(&label)
}

/// A single tap on dial `dial` of an app's own panel: the app's knobs go to the setting it names.
pub(crate) fn focus_play_dial(app: &mut dyn app::App, dial: i32) -> bool {
    let Some(label) = play_dial_label(app, dial) else { return false; };
    app.focus_setting(&label)
}

/// Where dial `dial` sits now (0..1), as the app shows it: its play column, or the Rove screen's dials for an app that builds
/// that screen by hand.
pub(crate) fn dial_norm(app: &mut dyn app::App, dial: i32) -> Option<f32> {
    match app.play_column() {
        Some(column) => column.dials.get(dial as usize).map(|d| d.norm),
        None => match app.slint_extra() {
            app::SlintExtra::Rove(r) => r.dials.get(dial as usize).map(|d| d.norm),
            app::SlintExtra::Szyk(x) => x.dials.get(dial as usize).map(|d| d.norm),
            _ => None,
        },
    }
}

thread_local! { pub(crate) static DIAL_DRAG: RefCell<touch_range::DialDrag> = RefCell::new(touch_range::DialDrag::default()); }

/// A finger dragged dial `dial` by `px` pixels (up or right positive): ONE rule for every dial (src/touch_range.rs): 120 px
/// sweep the dial's whole range, linearly, however many steps the setting has; the app's own control is nudged until the
/// dial reads where the finger put it. A dial whose position the app cannot report steps by 1 per 4 px as before.
pub(crate) fn drag_play_dial(app: &mut dyn app::App, dial: i32, px: i32) -> bool {
    let key = ((&*app) as *const _ as *const () as usize, dial);
    let Some(label) = play_dial_label(app, dial) else { return false; };
    let Some(index) = app.instrument_settings().iter().position(|setting| setting.label == label) else { return false; };
    if dial_norm(app, dial).is_none() {
        app.adjust_setting(index, if px.abs() < 4 { px.signum() } else { px / 4 });
        return true;
    }
    let cell = RefCell::new(app);
    let mut read = || dial_norm(&mut **cell.borrow_mut(), dial);
    let mut step = |n: i32| cell.borrow_mut().adjust_setting(index, n);
    DIAL_DRAG.with(|d| d.borrow_mut().drag(key, px, std::time::Instant::now(), touch_range::KNOB_TRAVEL_PX, &mut read, &mut step));
    true
}

pub(crate) fn edit_play_dial(app: &mut dyn app::App, dial: i32, delta: i32) -> bool {
    let Some(label) = play_dial_label(app, dial) else { return false; };
    let Some(index)=app.instrument_settings().iter().position(|setting|setting.label==label) else { return false; };
    app.adjust_setting(index,delta);
    true
}

pub(crate) fn apply_play_column(ui: &LiveHomeScreen, col: Option<app::PlayColumn>) {
    let Some(c) = col else {
        ui.set_pc_active(false);
        return;
    };
    let strings = |v: Vec<String>| -> slint::ModelRc<slint::SharedString> {
        Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into()
    };
    ui.set_pc_active(true);
    ui.set_pc_layer(c.layer.into());
    // A new labels model would rebuild the dials every frame and drop a drag midway.
    let dial_labels: Vec<slint::SharedString> = c.dials.iter().map(|d| d.label.as_str().into()).collect();
    if !model_matches(&ui.get_pc_dial_labels(), &dial_labels) {
        set_model!(ui, get_pc_dial_labels, set_pc_dial_labels, dial_labels);
    }
    ui.set_pc_dial_values(strings(c.dials.iter().map(|d| d.value.clone()).collect()));
    set_model!(ui, get_pc_dial_norms, set_pc_dial_norms, c.dials.iter().map(|d| d.norm).collect::<Vec<_>>());
    set_model!(ui, get_pc_dial_knobs, set_pc_dial_knobs, c.dials.iter().map(|d| d.knob as i32).collect::<Vec<_>>());
    ui.set_pc_knob2_extra(c.knob2_extra.into());
    let pad_labels: Vec<slint::SharedString> = c.pad_labels.iter().map(|l| l.as_str().into()).collect();
    if !model_matches(&ui.get_pc_pad_labels(), &pad_labels) {
        set_model!(ui, get_pc_pad_labels, set_pc_pad_labels, pad_labels);
    }
    set_model!(ui, get_pc_pad_state, set_pc_pad_state, c.pad_state);
    ui.set_pc_stick_x(c.stick[0]);
    ui.set_pc_stick_y(c.stick[1]);
    ui.set_pc_stick_label(c.stick_label.into());
    ui.set_pc_hand_l(c.hands[0]);
    ui.set_pc_hand_r(c.hands[1]);
    let [l, r] = c.hand_labels;
    ui.set_pc_hand_l_label(l.into());
    ui.set_pc_hand_r_label(r.into());
    ui.set_pc_line(c.line.into());
    ui.set_pc_status(c.status.into());
}

