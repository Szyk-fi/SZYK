// Shared by every example that draws flavoured screens (`include!`d: it needs the `Flavour` struct that the
// including file's `slint!` block generated, and `crate::flavour`, the registry from src/flavour/).
//
//   let f = flavour_to_slint(flavour::lookup_by_name("Plaits").unwrap());
//   ui.set_flavour(f);

fn flavour_color(hex: u32) -> slint::Color {
    slint::Color::from_rgb_u8(((hex >> 16) & 0xFF) as u8, ((hex >> 8) & 0xFF) as u8, (hex & 0xFF) as u8)
}

/// The Slint `Flavour` for a registry entry (`on` set).
fn flavour_to_slint(d: &flavour::FlavourDef) -> Flavour {
    Flavour {
        on: true,
        family: d.family as i32,
        bg: flavour_color(d.bg),
        ink: flavour_color(d.ink),
        dim: flavour_color(d.dim),
        panel: flavour_color(d.panel),
        panel_hi: flavour_color(d.panel_hi),
        panel_ink: flavour_color(d.panel_ink),
        panel_dim: flavour_color(d.panel_dim),
        edge: flavour_color(d.edge),
        accent: flavour_color(d.accent),
        accent2: flavour_color(d.accent2),
        signal: flavour_color(d.signal),
        well: flavour_color(d.well),
        trace: flavour_color(d.trace),
        material: flavour_color(d.material),
        chrome: flavour_color(d.chrome),
        backdrop: d.backdrop as i32,
        dial: d.dial as i32,
        header: d.header as i32,
        meter: d.meter as i32,
        scope: d.scope as i32,
        button: d.button as i32,
        anim: d.anim as i32,
        radius: d.radius as f32,
        bevel: d.bevel as f32,
        display_font: d.display_font.into(),
        label_font: d.label_font.into(),
        mono_font: d.mono_font.into(),
    }
}
