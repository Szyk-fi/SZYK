//! `PORTAMAX_VERIFY=rove_body`: the drawn Rove body (docs/ROVE_BODY.md) through the real Slint window at 1530 x 664, with real
//! pointer events at the positions `src/rove_body.rs` gives from the mechanical master.
//!
//! Checks: every pad fires its own press and release and the 0.7 mm web between pads fires nothing; the four D-pad keys and the
//! round centre act (at the drawn key and at the edge of its 48 px box); the platter takes a hold and a drag and lets go, a tap on its hub is a stick
//! click; L1 latches, R1 is momentary; Vol+ and Vol- move the volume steps (and meet cleanly on
//! their midline); Prog 1 and Prog 2 change nothing; Power (right wall, y 14) asks the host to restart the simulator and nothing else; a depth sensor takes a drag and lets go. Pictures:
//! `body2-after.png` (the body at rest), `body2-pressed.png` (keys held: a pad, a D-pad key, Vol+, L1, a hand), `body2-hand-l.png` / `body2-hand-r.png` (a sensor dragged: its hint above it, the level bar under it).
use super::*;
use slint::{platform::{PointerEventButton, WindowEvent}, LogicalPosition};
use std::{cell::{Cell, RefCell}, rc::Rc};

use portamax_sim::rove_body as body;

const EX: f32 = 26.0; // enclosure origin in a 1530 x 664 window: round((1530 - 1477.8) / 2)
const EY: f32 = 21.0; //                                          round((664 - 621.6) / 2)

fn at(x_mm: f32, y_mm: f32) -> (f32, f32) { (EX + x_mm * body::PX_PER_MM, EY + y_mm * body::PX_PER_MM) }
fn centre(r: body::Rect) -> (f32, f32) { at((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0) }

fn ev(window: &MinimalSoftwareWindow, e: WindowEvent) { window.dispatch_event(e); slint::platform::update_timers_and_animations(); }
fn mv(window: &MinimalSoftwareWindow, p: (f32, f32)) { ev(window, WindowEvent::PointerMoved { position: LogicalPosition::new(p.0, p.1) }); }
fn down(window: &MinimalSoftwareWindow, p: (f32, f32)) { mv(window, p); ev(window, WindowEvent::PointerPressed { position: LogicalPosition::new(p.0, p.1), button: PointerEventButton::Left }); }
fn up(window: &MinimalSoftwareWindow, p: (f32, f32)) { ev(window, WindowEvent::PointerReleased { position: LogicalPosition::new(p.0, p.1), button: PointerEventButton::Left }); }
fn click(window: &MinimalSoftwareWindow, p: (f32, f32)) { down(window, p); up(window, p); }

fn save(window: &MinimalSoftwareWindow, dir: &str, name: &str) {
    let (w, h) = (1530u32, 664u32);
    let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
    window.request_redraw();
    window.draw_if_needed(|r| { r.render(px.make_mut_slice(), w as usize); });
    let file = std::path::Path::new(dir).join(format!("{name}.png"));
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&file).unwrap()), w, h);
    e.set_color(png::ColorType::Rgb); e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px.as_bytes()).unwrap();
}

pub fn verify(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    window.set_size(PhysicalSize::new(1530, 664));
    ui.set_splash_active(false);
    slint::platform::update_timers_and_animations();
    assert_eq!(ui.get_live_display_width(), 800.0, "the enclosure view keeps the 800 x 480 screen");
    assert_eq!(ui.get_live_display_height(), 480.0);
    let shots = std::env::var("PORTAMAX_BODY_DIR").unwrap_or_else(|_| directory.to_string());
    let _ = std::fs::create_dir_all(&shots);
    save(window, &shots, "body2-after");

    // pads
    let pads = Rc::new(RefCell::new(Vec::new()));
    let seen = pads.clone();
    ui.on_pad_toggled(move |i, d| seen.borrow_mut().push((i, d)));
    for i in 0..16 { click(window, centre(body::pad(i))); }
    let want: Vec<(i32, bool)> = (0..16).flat_map(|i| [(i, true), (i, false)]).collect();
    assert_eq!(*pads.borrow(), want, "all 16 pads press and release in row-major order");
    pads.borrow_mut().clear();
    // the 0.7 mm web between pad 0 and pad 1, and between pad 0 and pad 4, is plate
    click(window, at((body::pad(0).2 + body::pad(1).0) / 2.0, (body::pad(0).1 + body::pad(0).3) / 2.0));
    click(window, at((body::pad(0).0 + body::pad(0).2) / 2.0, (body::pad(0).3 + body::pad(4).1) / 2.0));
    assert!(pads.borrow().is_empty(), "the plate between pads is not a pad: {:?}", pads.borrow());
    // a pad's corner still plays it
    click(window, at(body::pad(5).0 + 0.4, body::pad(5).1 + 0.4));
    assert_eq!(*pads.borrow(), vec![(5, true), (5, false)], "a pad's corner plays it");

    // D-pad: the four arm boxes and the centre
    let selects = Rc::new(Cell::new(0));
    let s = selects.clone();
    ui.on_knob1_clicked(move || s.set(s.get() + 1));
    let boxes = body::dpad_touch();
    let (cx, cy) = body::DPAD_CENTRE;
    let drawn = [(cx, cy - body::DPAD_REACH), (cx + body::DPAD_REACH, cy), (cx, cy + body::DPAD_REACH), (cx - body::DPAD_REACH, cy)];
    for (n, (name, nav, edit)) in [("up", -1, 0.0), ("right", 0, 1.0), ("down", 1, 0.0), ("left", 0, -1.0)].into_iter().enumerate() {
        for (how, p) in [("box centre", centre(boxes[n])), ("drawn key", at(drawn[n].0, drawn[n].1))] {
            ui.set_navigation_delta(0); ui.set_knob2_delta(0.0);
            click(window, p);
            assert_eq!((ui.get_navigation_delta(), ui.get_knob2_delta()), (nav, edit), "D-pad {name} at its {how}");
        }
    }
    ui.set_navigation_delta(0); ui.set_knob2_delta(0.0);
    click(window, centre(boxes[4]));
    assert_eq!(selects.get(), 1, "the round centre key selects");
    assert_eq!((ui.get_navigation_delta(), ui.get_knob2_delta()), (0, 0.0), "the centre key moves nothing else");

    // platter (it replaced the stick on 21 Nov): a touch holds it and the grip follows the finger, letting go releases it,
    // a tap on its hub is a stick click
    let sc = at(body::STICK_CENTRE.0, body::STICK_CENTRE.1);
    ui.set_live_stick_clicks(0);
    ui.set_live_platter_held(false);
    down(window, (sc.0 + 40.0, sc.1));
    assert!(ui.get_live_platter_held(), "a touch on the platter holds it");
    mv(window, (sc.0, sc.1 - 40.0));
    assert!(ui.get_live_platter_py() < -0.3 && ui.get_live_platter_px().abs() < 0.1, "the grip follows the finger: {} {}", ui.get_live_platter_px(), ui.get_live_platter_py());
    up(window, (sc.0, sc.1 - 40.0));
    assert!(!ui.get_live_platter_held(), "letting go releases the platter");
    assert_eq!(ui.get_live_stick_clicks(), 0, "a drag is not a click");
    click(window, sc);
    assert_eq!(ui.get_live_stick_clicks(), 1, "a tap on the hub is a stick click");
    click(window, (sc.0 + body::px(body::STICK_HOLE) / 2.0 + 6.0, sc.1));
    assert_eq!(ui.get_live_stick_clicks(), 1, "outside the opening is plate");

    // L1 / R1
    ui.set_live_l1_held(false); ui.set_live_r1_held(false);
    let l1 = at((body::L1.0 + body::L1.1) / 2.0, 0.0);
    click(window, (l1.0, l1.1 - 8.0));
    assert!(ui.get_live_l1_held(), "L1 latches on (a tap on the raised cap)");
    click(window, (l1.0, l1.1 + 30.0));
    assert!(!ui.get_live_l1_held(), "and off (a tap 30 px inside the rim)");
    let r1 = at((body::R1.0 + body::R1.1) / 2.0, 0.0);
    down(window, (r1.0, r1.1 + 4.0));
    assert!(ui.get_live_r1_held(), "R1 is held while pressed");
    up(window, (r1.0, r1.1 + 4.0));
    assert!(!ui.get_live_r1_held(), "and let go");

    // Vol+ / Vol-
    ui.set_volume_delta(0);
    let (vx, mid) = (EX + body::BODY.0 * body::PX_PER_MM, EY + 23.0 * body::PX_PER_MM);
    click(window, (vx, mid - 24.0));
    assert_eq!(ui.get_volume_delta(), 1, "Vol+");
    click(window, (vx, mid + 24.0));
    assert_eq!(ui.get_volume_delta(), 0, "Vol- undoes it");
    click(window, (vx - 22.0, mid - 1.0));
    assert_eq!(ui.get_volume_delta(), 1, "Vol+ box reaches 22 px into the body and meets Vol- on the midline");
    click(window, (vx + 22.0, mid + 1.0));
    assert_eq!(ui.get_volume_delta(), 0);
    ui.set_volume_delta(0);
    click(window, (vx - 30.0, mid - 24.0));
    assert_eq!(ui.get_volume_delta(), 0, "30 px inside the body is the pad column, not a key");

    // Prog 1, Prog 2: drawn, no action; Power asks for a restart
    ui.set_navigation_delta(0); ui.set_knob2_delta(0.0);
    let selects_before = selects.get();
    let f = Rc::new(Cell::new(0));
    let ff = f.clone();
    ui.on_f_clicked(move |_| ff.set(ff.get() + 1));
    ui.set_power_requested(false);
    for (_, y) in body::SIDE_KEYS.iter().skip(2) { click(window, (vx + 6.0, EY + y * body::PX_PER_MM)); }
    click(window, at(body::POWER_X, -0.7));
    assert_eq!((ui.get_navigation_delta(), ui.get_knob2_delta(), ui.get_volume_delta(), f.get(), selects.get()), (0, 0.0, 0, 0, selects_before),
        "Prog 1, Prog 2 and the top wall at x 150 do nothing in the simulator");
    assert!(!ui.get_power_requested(), "only the Power key on the right wall asks for a restart");
    assert!(!ui.get_live_l1_held() && !ui.get_live_r1_held());
    // Power: the cap at y 14 on the right wall, at its centre, at the cap's top and bottom edge, and 4 px clear of Vol+'s box
    for (what, dy) in [("centre", 0.0), ("top edge", -2.2 * body::PX_PER_MM), ("bottom edge", 2.2 * body::PX_PER_MM)] {
        ui.set_power_requested(false);
        click(window, (vx + 6.0, EY + 14.0 * body::PX_PER_MM + dy));
        assert!(ui.get_power_requested(), "Power at its {what}");
        assert_eq!((ui.get_navigation_delta(), ui.get_knob2_delta(), ui.get_volume_delta(), f.get(), selects.get()), (0, 0.0, 0, 0, selects_before), "Power at its {what} moves nothing else");
    }
    ui.set_power_requested(false);
    click(window, (vx + 6.0, EY + 20.0 * body::PX_PER_MM));
    assert!(!ui.get_power_requested(), "Vol+ is not Power");
    assert_eq!(ui.get_volume_delta(), 1);
    ui.set_volume_delta(0);

    // depth sensors: a drag up brings the hand closer, letting go removes it
    for side in 0..2 {
        let c = at(if side == 0 { 20.0 } else { 182.1 }, body::TOF[side].1);
        down(window, c);
        let hand = |u: &LiveHomeScreen| if side == 0 { u.get_live_hand_l() } else { u.get_live_hand_r() };
        assert!((hand(ui) - 0.5).abs() < 1e-3, "sensor {side}: a press brings a hand to half");
        mv(window, (c.0, c.1 - 30.0));
        assert!(hand(ui) > 0.8, "sensor {side}: dragging up brings it closer");
        save(window, &shots, if side == 0 { "body2-hand-l" } else { "body2-hand-r" });
        up(window, (c.0, c.1 - 30.0));
        assert_eq!(hand(ui), 0.0, "sensor {side}: letting go removes the hand");
    }

    // picture with keys held
    down(window, centre(body::pad(6)));
    ui.set_live_l1_held(true);
    ui.set_live_hand_r(0.6);
    save(window, &shots, "body2-pressed");
    up(window, centre(body::pad(6)));
    ui.set_live_l1_held(false);
    ui.set_live_hand_r(0.0);
    // the line the host puts on the shell's top bar after a Vol key (`VOLUME nn%`, the same toast STOP and PANIC use)
    ui.set_notice("VOLUME 55%".into());
    save(window, &shots, "body2-volume-toast");
    ui.set_notice("".into());
    println!("Rove body checks passed: 16 pads, D-pad, stick, L1/R1, Vol+/Vol-, inert Prog/Power, both depth sensors; pictures body2-*.png in {shots}");
}
