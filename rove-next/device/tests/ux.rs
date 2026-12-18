//! Touch-screen rules for the 7 inch panel, checked against the shell's
//! source so a later edit cannot quietly break them.
//!
//! The panel is 1920x1080 over about 155 x 87 mm, driven at scale 2: the
//! screen is 960x540 logical px and one px is 0.16 mm. 44 px is 7 mm, the
//! smallest target a finger hits reliably (Apple and Material both land
//! there); 12 px text is 1.9 mm, the smallest that stays readable at arm's
//! length on a device sitting on a desk.
use rove_device::{catalog, space, worker::Command, worker::Options, worker::Worker};

const UI: &str = include_str!("../src/ui.rs");
const MIN_TEXT_PX: u32 = 12;
const TOUCH_PX: u32 = 44;
/// The patch view's width: the screen less the inspector.
const PATCH_VIEW_PX: f32 = 960.0 - 290.0;

fn px_values(key: &str) -> Vec<(usize, u32)> {
    let mut out = Vec::new();
    for (n, line) in UI.lines().enumerate() {
        let mut rest = line;
        while let Some(at) = rest.find(key) {
            rest = &rest[at + key.len()..];
            let digits: String = rest
                .trim_start()
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            if let Ok(v) = digits.parse() {
                out.push((n + 1, v));
            }
        }
    }
    out
}

#[test]
fn the_screen_is_the_panel_at_scale_two() {
    assert!(UI.contains("out property <length> screen-width: 960px;"));
    assert!(UI.contains("out property <length> screen-height: 540px;"));
}

#[test]
fn no_text_is_smaller_than_twelve_px() {
    let mut small = Vec::new();
    let mut seen = 0;
    for (n, line) in UI.lines().enumerate() {
        let mut rest = line;
        while let Some(at) = rest.find("font-size:") {
            rest = &rest[at + "font-size:".len()..];
            // Every size in the value, ternary branches included.
            let value = &rest[..rest.find(';').unwrap_or(rest.len())];
            for word in value.split(|c: char| !c.is_ascii_alphanumeric()) {
                if let Some(v) = word.strip_suffix("px").and_then(|d| d.parse::<u32>().ok()) {
                    seen += 1;
                    if v < MIN_TEXT_PX {
                        small.push((n + 1, v));
                    }
                }
            }
        }
    }
    assert!(seen > 30, "found only {seen} text sizes");
    assert!(
        small.is_empty(),
        "text below {MIN_TEXT_PX} px at lines {small:?}"
    );
}

#[test]
fn buttons_and_fields_are_finger_sized() {
    assert!(UI.contains(&format!("out property <length> touch: {TOUCH_PX}px;")));
    for name in ["component Button", "component Fader", "component Field"] {
        let body = &UI[UI.find(name).expect(name)..];
        let body = &body[..body.find("\n}\n").expect("end")];
        assert!(
            body.contains("min-height: Theme.touch;") || body.contains("height: Theme.touch;"),
            "{name} must be at least {TOUCH_PX} px tall"
        );
    }
    // No button is squeezed below the touch size where it is placed.
    for (n, line) in UI.lines().enumerate() {
        if line.contains("Button {") {
            for (key, _) in [("height:", 0), ("width:", 0)] {
                if let Some(at) = line.find(&format!(" {key} ")) {
                    let v: String = line[at + key.len() + 2..]
                        .chars()
                        .take_while(char::is_ascii_digit)
                        .collect();
                    if let Ok(v) = v.parse::<u32>() {
                        assert!(v >= TOUCH_PX, "line {}: button {key} {v} px", n + 1);
                    }
                }
            }
        }
    }
}

#[test]
fn the_cable_port_and_pads_are_finger_sized() {
    let module = &UI[UI.find("component Module").expect("module")..];
    assert!(module.contains("width: Theme.touch;") && module.contains("height: Theme.touch;"));
    let pads = px_values("width:")
        .into_iter()
        .filter(|(n, _)| {
            UI.lines()
                .nth(n - 1)
                .is_some_and(|l| l.trim() == "width: 86px;")
        })
        .count();
    assert_eq!(pads, 1, "the pad size is set in one place");
}

#[test]
fn every_overlay_closes_with_a_visible_button() {
    // The device has no Escape key: each overlay needs its own way out.
    for overlay in ["if picker-mode != 0:", "if target-to >= 0:", "if saving:"] {
        let at = UI.find(overlay).expect(overlay);
        let body = &UI[at..at + 3000.min(UI.len() - at)];
        assert!(
            body.contains("label: \"Close\"") || body.contains("label: \"Cancel\""),
            "{overlay} has no Close or Cancel button"
        );
    }
    // And a cable in progress can be cancelled on screen.
    assert!(UI.contains("if link-from >= 0: Button { label: \"Cancel\""));
}

#[test]
fn a_new_set_fits_three_columns_beside_the_inspector() {
    let store = std::env::temp_dir().join(format!("rove-ux-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&store);
    let mut w = Worker::new(&Options {
        store,
        seed_from: Some(catalog::bundled_dir()),
        start_apps: vec![("rove_analog".into(), 1)],
    })
    .expect("worker");
    for id in ["stereo_delay", "adsr", "rove_fm_keys"] {
        w.apply(Command::Add {
            id: id.into(),
            release: 1,
        });
    }
    let snap = w.snapshot();
    assert!(snap.error.is_none(), "{:?}", snap.error);
    for m in &snap.modules {
        // Half a touch target of port sticks out of the right edge.
        let right = m.x + space::MODULE_W + TOUCH_PX as f32 / 2.0;
        assert!(right <= PATCH_VIEW_PX, "{} ends at {right} px", m.title);
        assert!(m.x >= 0.0 && m.y >= 0.0);
    }
}

#[test]
fn a_footswitch_is_big_enough_to_stomp() {
    // Played standing up, often by foot on a stand: far above the 7 mm minimum.
    let pedal = &UI[UI.find("component Pedal inherits").expect("pedal")..];
    let switch = &pedal[pedal.find("The footswitch").expect("footswitch")..];
    let height: u32 = switch[switch.find("height: ").expect("height") + 8..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .expect("px");
    assert!(height >= 88, "footswitch is {height} px");
}
