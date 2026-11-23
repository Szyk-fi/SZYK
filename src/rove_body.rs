//! The Rove's body as the simulator draws it: the numbers from the mechanical master
//! (`ROVE KICAD/Rove_Mainboard/case/v15b/scripts/rove_mech.py`, mech v15o on main board rev B, 17 Nov 2026), in millimetres
//! from the front plate's top-left corner (x right, y down), and the few things the simulator derives from them.
//!
//! `examples/slint_common/device_frame.slint` draws these numbers (it repeats them as literals; the tests below read the
//! file and fail if a number here is missing from it). Nothing here has been checked against a physical unit.

/// Body: width, height, corner radius.
pub const BODY: (f32, f32, f32) = (199.7, 84.0, 5.0);
/// Pixels per millimetre in the enclosure view, chosen so the 108.2 mm wide plate window is the 800 px screen.
pub const PX_PER_MM: f32 = 7.4;
/// The front plate's window (x0, y0, x1, y1); the 800 x 480 screen sits in it.
pub const WINDOW: (f32, f32, f32, f32) = (32.28, 10.04, 140.48, 75.04);
/// Pads: 11.7 mm squares, 12.4 mm pitch, first pad's top-left corner.
pub const PAD_SIZE: f32 = 11.7;
pub const PAD_PITCH: f32 = 12.4;
pub const PAD_ORIGIN: (f32, f32) = (147.53, 17.55);
/// D-pad centre; the four square keys (5.4 mm) sit 6 mm from it, the round centre key is 4.8 mm.
pub const DPAD_CENTRE: (f32, f32) = (15.07, 33.08);
pub const DPAD_KEY: f32 = 5.4;
pub const DPAD_REACH: f32 = 6.0;
pub const DPAD_CENTRE_KEY: f32 = 4.8;
/// Stick: centre, cap diameter, opening diameter (cap + 2 x (1.0 travel + 0.2 clearance); the master's comment still says 18.3, the pre-rev-B value).
pub const STICK_CENTRE: (f32, f32) = (15.07, 59.0);
pub const STICK_CAP: f32 = 14.5;
pub const STICK_HOLE: f32 = 16.9;
/// Top wall: L1 and R1 caps (x0, x1), the power key's centre, the three I/O cards' centres (two jacks 9 mm either side).
pub const L1: (f32, f32) = (5.3, 34.35);
pub const R1: (f32, f32) = (164.0, 194.7);
pub const POWER_X: f32 = 150.0;
pub const CARDS: [f32; 3] = [51.38, 87.38, 123.38];
/// Right wall keys, top to bottom, with their centre y.
pub const SIDE_KEYS: [(&str, f32); 4] = [("Vol+", 20.0), ("Vol-", 26.0), ("Prog 1", 32.0), ("Prog 2", 38.0)];
/// The two depth sensors (x, y of the slot), their hand LEDs, the status LEDs.
pub const TOF: [(f32, f32); 2] = [(17.45, 8.385), (184.85, 8.385)];
pub const HAND_LEDS: [(f32, f32); 2] = [(21.5, 8.385), (180.4, 8.385)];
pub const STATUS_LEDS: [(f32, f32); 2] = [(10.0, 8.4), (12.3, 8.4)];
/// Speaker (centre, length, width).
pub const SPEAKER: ((f32, f32), f32, f32) = ((171.35, 73.12), 30.0, 10.0);

/// Smallest touch box the simulator gives anything clickable, in pixels.
pub const MIN_TOUCH_PX: f32 = 48.0;

/// An axis-aligned box in millimetres (x0, y0, x1, y1).
pub type Rect = (f32, f32, f32, f32);

/// Millimetres to pixels in the enclosure view.
pub fn px(mm: f32) -> f32 {
    mm * PX_PER_MM
}

/// Pad `i` (row-major, 0 to 15) as a box.
pub fn pad(i: usize) -> Rect {
    let (r, c) = ((i / 4) as f32, (i % 4) as f32);
    let (x, y) = (PAD_ORIGIN.0 + c * PAD_PITCH, PAD_ORIGIN.1 + r * PAD_PITCH);
    (x, y, x + PAD_SIZE, y + PAD_SIZE)
}

/// The D-pad's touch boxes (up, right, down, left, centre), each `MIN_TOUCH_PX` square, in millimetres. The four arms are
/// pushed out so they never overlap the centre box.
pub fn dpad_touch() -> [Rect; 5] {
    let h = MIN_TOUCH_PX / PX_PER_MM / 2.0; // half a box
    let (cx, cy) = DPAD_CENTRE;
    let d = 2.0 * h; // arm centre distance: one box from the centre box's centre
    let b = |x: f32, y: f32| (x - h, y - h, x + h, y + h);
    [b(cx, cy - d), b(cx + d, cy), b(cx, cy + d), b(cx - d, cy), b(cx, cy)]
}

/// The two Vol keys' touch boxes: 48 px square, meeting on the line midway between the keys, reaching 24 px into the
/// body and 24 px out of it (the pad grid ends 24 px from the right edge).
pub fn volume_touch() -> [Rect; 2] {
    let h = MIN_TOUCH_PX / PX_PER_MM;
    let mid = (SIDE_KEYS[0].1 + SIDE_KEYS[1].1) / 2.0 + 0.0;
    let (x1, x0) = (BODY.0 + h / 2.0, BODY.0 - h / 2.0);
    [(x0, mid - h, x1, mid), (x0, mid, x1, mid + h)]
}

/// What Vol+ / Vol- do to the master volume: 2 % a step, held keys repeat (see `HoldRepeat` in the shell).
pub fn volume_after(volume: f32, steps: i32) -> f32 {
    (volume + 0.02 * steps as f32).clamp(0.0, 1.0)
}

#[cfg(test)]
fn overlap(a: Rect, b: Rect) -> bool {
    a.0 < b.2 - 1e-4 && b.0 < a.2 - 1e-4 && a.1 < b.3 - 1e-4 && b.1 < a.3 - 1e-4
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: &str = include_str!("../examples/slint_common/device_frame.slint");

    #[test]
    fn window_is_the_800_by_480_screen() {
        let (w, h) = (px(WINDOW.2 - WINDOW.0), px(WINDOW.3 - WINDOW.1));
        assert!((w - 800.0).abs() < 2.0 && (h - 480.0).abs() < 2.0, "{w} x {h}");
        // the shell puts the 800 x 480 screen 8 px inside a 231 x 66 px wrapper (see device_frame.slint)
        assert!((px(WINDOW.0) - 239.0).abs() < 1.0 && (px(WINDOW.1) - 74.0).abs() < 1.0);
    }

    #[test]
    fn pads_are_a_4_by_4_grid_inside_the_body_with_the_plate_web_between() {
        let (first, last) = (pad(0), pad(15));
        assert!((first.0 - 147.53).abs() < 1e-4 && (last.2 - 196.43).abs() < 0.01, "x {} to {}", first.0, last.2);
        assert!((first.1 - 17.55).abs() < 1e-4 && (last.3 - 66.45).abs() < 0.01, "y {} to {}", first.1, last.3);
        assert!((pad(1).0 - pad(0).2 - 0.7).abs() < 1e-3, "0.7 mm web");
        for i in 0..16 {
            let p = pad(i);
            assert!(p.2 < BODY.0 && p.3 < BODY.1);
            assert!(px(p.2 - p.0) >= MIN_TOUCH_PX && px(p.3 - p.1) >= MIN_TOUCH_PX, "pad {i} is a touch box");
            for j in i + 1..16 {
                assert!(!overlap(p, pad(j)), "pads {i} and {j} overlap");
            }
            assert!(!overlap(p, WINDOW), "pad {i} sits on the screen window");
        }
        // the pads start 0.2 mm + keypad lip clear of the display
        assert!(pad(0).0 > WINDOW.2 + 6.0);
    }

    #[test]
    fn dpad_boxes_are_48_px_and_never_overlap() {
        let b = dpad_touch();
        for (i, r) in b.iter().enumerate() {
            assert!((px(r.2 - r.0) - MIN_TOUCH_PX).abs() < 0.01 && (px(r.3 - r.1) - MIN_TOUCH_PX).abs() < 0.01, "box {i}");
            for (j, s) in b.iter().enumerate().skip(i + 1) {
                assert!(!overlap(*r, *s), "d-pad boxes {i} and {j} overlap");
            }
            assert!(!overlap(*r, pad(0)) && !overlap(*r, WINDOW), "d-pad box {i} reaches the pads or the screen");
        }
        // the drawn keys (5.4 mm, 6 mm from the centre) lie inside their boxes
        let up = (DPAD_CENTRE.0 - DPAD_KEY / 2.0, DPAD_CENTRE.1 - DPAD_REACH - DPAD_KEY / 2.0, DPAD_CENTRE.0 + DPAD_KEY / 2.0, DPAD_CENTRE.1 - DPAD_REACH + DPAD_KEY / 2.0);
        assert!(up.0 >= b[0].0 && up.2 <= b[0].2 && up.1 >= b[0].1 && up.3 <= b[0].3);
        assert!(DPAD_CENTRE_KEY < DPAD_KEY);
    }

    #[test]
    fn stick_opening_is_the_touch_area_and_fits_the_left_column() {
        assert!((STICK_HOLE - (STICK_CAP + 2.0 * (1.0 + 0.2))).abs() < 0.11, "opening = cap + travel + clearance");
        assert!(px(STICK_HOLE) >= MIN_TOUCH_PX);
        let r = STICK_HOLE / 2.0;
        let s = (STICK_CENTRE.0 - r, STICK_CENTRE.1 - r, STICK_CENTRE.0 + r, STICK_CENTRE.1 + r);
        assert!(s.0 > 0.0 && s.2 < WINDOW.0 && s.3 < BODY.1);
        assert!(!overlap(s, dpad_touch()[2]), "stick opening and the D-pad's down box");
    }

    #[test]
    fn rim_keys_are_where_the_master_puts_them() {
        assert!(L1.1 < POWER_X && POWER_X < R1.0, "top wall order: L1, jack cards, power, R1");
        for c in CARDS {
            assert!(c + 14.3 < POWER_X - 2.75 && c - 14.3 > L1.0, "card at {c}");
        }
        assert!(R1.1 <= BODY.0 - BODY.2 + 1e-3, "R1 cap runs to just before the corner radius");
        let ys: Vec<f32> = SIDE_KEYS.iter().map(|k| k.1).collect();
        assert_eq!(ys, vec![20.0, 26.0, 32.0, 38.0]);
        assert_eq!(SIDE_KEYS[0].0, "Vol+");
        assert_eq!(SIDE_KEYS[1].0, "Vol-");
    }

    #[test]
    fn volume_boxes_are_48_px_do_not_overlap_each_other_or_the_pads() {
        let [up, down] = volume_touch();
        for r in [up, down] {
            assert!((px(r.2 - r.0) - MIN_TOUCH_PX).abs() < 0.01 && (px(r.3 - r.1) - MIN_TOUCH_PX).abs() < 0.01);
            assert!(!overlap(r, pad(3)) && !overlap(r, pad(7)), "reaches the pad grid");
        }
        assert!(!overlap(up, down));
        // each box holds its own key's centre
        assert!(SIDE_KEYS[0].1 > up.1 && SIDE_KEYS[0].1 < up.3);
        assert!(SIDE_KEYS[1].1 > down.1 && SIDE_KEYS[1].1 < down.3);
    }

    #[test]
    fn depth_sensor_boxes_are_48_px_tall_and_clear_of_the_shoulders() {
        for (x, y) in TOF {
            let half = MIN_TOUCH_PX / PX_PER_MM / 2.0;
            let b = (x - 5.0, y - half, x + 5.0, y + half);
            assert!(b.1 >= px(0.0) / PX_PER_MM && b.3 < WINDOW.1 + 3.0);
        }
        // L1 / R1 touch boxes end 36 px below the rim, the sensors' start at 8.385 mm - 24 px (about 38 px)
        let l1_end = 36.0 / PX_PER_MM;
        assert!(TOF[0].1 - 24.0 / PX_PER_MM > l1_end);
        assert!(HAND_LEDS[0].0 > TOF[0].0 && HAND_LEDS[1].0 < TOF[1].0, "each LED sits toward the inside");
        assert!(STATUS_LEDS[1].0 < TOF[0].0);
    }

    #[test]
    fn speaker_sits_under_the_pads_in_the_bottom_right() {
        let ((cx, cy), l, w) = SPEAKER;
        assert!(cx - l / 2.0 > WINDOW.2 && cx + l / 2.0 < BODY.0 && cy + w / 2.0 < BODY.1);
        assert!(cy - w / 2.0 > pad(15).3);
    }

    #[test]
    fn volume_steps_clamp() {
        assert!((volume_after(0.5, 1) - 0.52).abs() < 1e-6);
        assert!((volume_after(0.5, -3) - 0.44).abs() < 1e-6);
        assert_eq!(volume_after(0.99, 8), 1.0);
        assert_eq!(volume_after(0.01, -8), 0.0);
    }

    #[test]
    fn the_shell_draws_these_numbers() {
        for needle in [
            "mm: 7.4px", "199.7 * root.mm", "84.0 * root.mm", "147.53", "12.4", "17.55", "11.7 * root.mm", "15.07 * root.mm", "33.08 * root.mm",
            "59.0 * root.mm", "16.9 * root.mm", "14.5 * root.mm", "5.3", "34.35", "164.0", "194.7", "150.0", "51.38, 87.38, 123.38",
            "[14.0, 20.0, 26.0, 32.0, 38.0]", "17.45", "185.65", "21.5", "180.4", "158.85", "8.25", "volume-step", "HoldRepeat",
        ] {
            assert!(FRAME.contains(needle), "device_frame.slint lacks {needle}");
        }
        for old in ["Camera: a small lens", "1420px", "560px", "x: 1022px"] {
            assert!(!FRAME.contains(old), "the old body is still drawn: {old}");
        }
    }

    #[test]
    fn no_text_on_the_body_is_under_14_px() {
        for line in FRAME.lines().filter(|l| l.contains("font-size")) {
            for part in line.split("font-size:").skip(1) {
                let n: String = part.trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
                if let Ok(v) = n.parse::<f32>() {
                    // the screen's own title and chip text is outside the body and not measured here
                    if line.contains("root.mm") || line.contains("HAND") || line.contains("\"PWR\"") || line.contains("\"L1\"") || line.contains("\"R1\"") {
                        assert!(v >= 14.0, "body text {v}px: {line}");
                    }
                }
            }
        }
    }
}
