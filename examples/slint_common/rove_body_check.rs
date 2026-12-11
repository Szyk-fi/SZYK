//! `PORTAMAX_VERIFY=rove_body`: the drawn ROVE body (docs/ROVE_BODY.md) through the real Slint window at 1660 x 820, with real
//! pointer events at the positions `src/rove_body.rs` gives. Checks: every pad fires its own press and release and the web
//! between pads fires nothing; the one depth sensor takes a drag and lets go; the desktop volume keys reach the host.
//! Pictures: `body2-after.png` (at rest) and `body2-pressed.png` (a pad and the hand held).
use super::*;
use slint::{platform::{PointerEventButton, WindowEvent}, LogicalPosition};
use std::{cell::{Cell, RefCell}, rc::Rc};

use portamax_sim::rove_body as body;

const EX: f32 = 24.0; // enclosure origin in a 1660 x 820 window: round((1660 - 1611.4) / 2)
const EY: f32 = 15.0; //                                          round((820 - 619.8 - 170) / 2)

fn at(x_mm: f32, y_mm: f32) -> (f32, f32) { (EX + x_mm * body::PX_PER_MM, EY + y_mm * body::PX_PER_MM) }
fn centre(r: body::Rect) -> (f32, f32) { at((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0) }

fn ev(window: &MinimalSoftwareWindow, e: WindowEvent) { window.dispatch_event(e); slint::platform::update_timers_and_animations(); }
fn mv(window: &MinimalSoftwareWindow, p: (f32, f32)) { ev(window, WindowEvent::PointerMoved { position: LogicalPosition::new(p.0, p.1) }); }
fn down(window: &MinimalSoftwareWindow, p: (f32, f32)) { mv(window, p); ev(window, WindowEvent::PointerPressed { position: LogicalPosition::new(p.0, p.1), button: PointerEventButton::Left }); }
fn up(window: &MinimalSoftwareWindow, p: (f32, f32)) { ev(window, WindowEvent::PointerReleased { position: LogicalPosition::new(p.0, p.1), button: PointerEventButton::Left }); }
fn click(window: &MinimalSoftwareWindow, p: (f32, f32)) { down(window, p); up(window, p); }

fn save(window: &MinimalSoftwareWindow, dir: &str, name: &str) {
    let (w, h) = (1660u32, 820u32);
    let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
    window.request_redraw();
    window.draw_if_needed(|r| { r.render(px.make_mut_slice(), w as usize); });
    let file = std::path::Path::new(dir).join(format!("{name}.png"));
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&file).unwrap()), w, h);
    e.set_color(png::ColorType::Rgb); e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px.as_bytes()).unwrap();
}

pub fn verify(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    window.set_size(PhysicalSize::new(1660, 820));
    ui.set_splash_active(false);
    slint::platform::update_timers_and_animations();
    assert_eq!(ui.get_live_display_width(), 960.0, "the enclosure view keeps the 960 x 540 logical screen (2x on the panel)");
    assert_eq!(ui.get_live_display_height(), 540.0);
    let shots = std::env::var("PORTAMAX_BODY_DIR").unwrap_or_else(|_| directory.to_string());
    let _ = std::fs::create_dir_all(&shots);
    save(window, &shots, "body2-after");

    let pads = Rc::new(RefCell::new(Vec::new()));
    let seen = pads.clone();
    ui.on_pad_toggled(move |i, d| seen.borrow_mut().push((i, d)));
    for i in 0..16 { click(window, centre(body::pad(i))); }
    let want: Vec<(i32, bool)> = (0..16).flat_map(|i| [(i, true), (i, false)]).collect();
    assert_eq!(*pads.borrow(), want, "all 16 pads press and release in row-major order");
    pads.borrow_mut().clear();
    click(window, at((body::pad(0).2 + body::pad(1).0) / 2.0, (body::pad(0).1 + body::pad(0).3) / 2.0));
    click(window, at((body::pad(0).0 + body::pad(0).2) / 2.0, (body::pad(0).3 + body::pad(4).1) / 2.0));
    assert!(pads.borrow().is_empty(), "the plate between pads is not a pad: {:?}", pads.borrow());
    click(window, at(body::pad(5).0 + 0.4, body::pad(5).1 + 0.4));
    assert_eq!(*pads.borrow(), vec![(5, true), (5, false)], "a pad's corner plays it");

    // the one depth sensor: press in its box, drag up to bring the hand closer, release
    let s = at(body::SENSOR_TOUCH.0 + body::SENSOR_TOUCH.1 / 2.0, 3.0);
    assert_eq!(ui.get_live_hand_r(), 0.0);
    down(window, s);
    assert!((ui.get_live_hand_r() - 0.5).abs() < 1e-6, "a press puts the hand at half distance");
    mv(window, (s.0, s.1 - 30.0));
    assert!(ui.get_live_hand_r() > 0.5, "dragging up brings the hand closer: {}", ui.get_live_hand_r());
    save(window, &shots, "body2-pressed");
    up(window, (s.0, s.1 - 30.0));
    assert_eq!(ui.get_live_hand_r(), 0.0, "letting go takes the hand away");
    assert_eq!(ui.get_live_hand_l(), 0.0, "there is no left sensor");

    // desktop test inputs: VOL + and VOL - under the body
    ui.set_volume_delta(0);
    let strip_y = EY + 100.0 * body::PX_PER_MM + 8.0;
    click(window, (EX + 656.0 + 108.0 + 50.0, strip_y + 75.0));
    assert_eq!(ui.get_volume_delta(), 1, "VOL +");
    click(window, (EX + 656.0 + 50.0, strip_y + 75.0));
    assert_eq!(ui.get_volume_delta(), 0, "then VOL -");
}
