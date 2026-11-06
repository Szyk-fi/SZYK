// Sample data for examples/flavour_hardware_synth_gallery.rs (`include!`d): what each app's screen is handed in
// the real shell, with the pictures built the way `rove_graph` (slint_home_live.rs) builds them.

fn strs(v: &[&str]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(v.iter().map(|s| SharedString::from(*s)).collect::<Vec<_>>()))
}
fn floats(v: &[f32]) -> ModelRc<f32> {
    ModelRc::new(VecModel::from(v.to_vec()))
}
fn ints(v: &[i32]) -> ModelRc<i32> {
    ModelRc::new(VecModel::from(v.to_vec()))
}
fn colors(v: &[u32]) -> ModelRc<Color> {
    ModelRc::new(VecModel::from(v.iter().map(|c| Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, *c as u8)).collect::<Vec<_>>()))
}

fn wave_path(h: f32, x0: f32, x1: f32, n: usize, f: impl Fn(f32) -> f32) -> String {
    let mut s = String::new();
    for i in 0..n {
        let t = i as f32 / (n - 1) as f32;
        let _ = write!(s, "{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, x0 + t * (x1 - x0), h / 2.0 - f(t).clamp(-1.0, 1.0) * (h / 2.0 - 12.0));
    }
    s
}

fn rect(s: &mut String, x: f32, y: f32, w: f32, h: f32) {
    let _ = write!(s, "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} Z ", x, y, x + w, y, x + w, y + h, x, y + h);
}

fn circle(s: &mut String, cx: f32, cy: f32, r: f32) {
    let _ = write!(s, "M {:.1} {cy:.1} A {r:.1} {r:.1} 0 1 0 {:.1} {cy:.1} A {r:.1} {r:.1} 0 1 0 {:.1} {cy:.1} Z ", cx - r, cx + r, cx - r);
}

/// Dexed: the six operators' levels as columns on the left, the output on the right (graph 50).
fn dexed_picture(h: f32) -> (String, String, String) {
    let (mut fill, mut dim) = (String::new(), String::new());
    let levels = [0.92f32, 0.55, 0.85, 0.7, 0.8, 0.42];
    let colw = 270.0 / 6.0;
    for (i, l) in levels.iter().enumerate() {
        let bh = (l * (h - 40.0)).max(2.0);
        rect(&mut fill, 10.0 + i as f32 * colw + 4.0, h - 14.0 - bh, colw - 8.0, bh);
        let _ = write!(dim, "M {:.1} {:.1} L {:.1} {:.1} ", 10.0 + i as f32 * colw + 4.0, h - 14.0, 10.0 + (i as f32 + 1.0) * colw - 4.0, h - 14.0);
    }
    let stroke = wave_path(h, 300.0, 750.0, 200, |t| (t * 18.0).sin() * 0.55 + (t * 54.0).sin() * 0.25 + (t * 90.0).sin() * 0.1);
    let _ = write!(dim, "M 300 {:.1} L 750 {:.1} ", h / 2.0, h / 2.0);
    (stroke, fill, dim)
}

/// Rev2: the output across the top, two octaves of keys below (graph 55). `held` are key numbers 0..24.
fn keys_picture(h: f32, held: &[usize]) -> (String, String, String, String) {
    let (mut fill, mut dim, mut accent) = (String::new(), String::new(), String::new());
    let (top, mid) = (h - 46.0, (h - 46.0) / 2.0);
    let stroke = wave_path(top, 0.0, 760.0, 240, |t| (t * 30.0).sin() * 0.5 + (t * 90.0).sin() * 0.2);
    let _ = write!(dim, "M 0 {mid:.1} L 760 {mid:.1} ");
    let whites = [0usize, 2, 4, 5, 7, 9, 11, 12, 14, 16, 17, 19, 21, 23];
    let kw = 760.0 / 14.0;
    for (wi, &k) in whites.iter().enumerate() {
        let x = wi as f32 * kw;
        if held.contains(&k) {
            rect(&mut accent, x + 1.0, top + 2.0, kw - 2.0, 40.0);
        } else {
            let _ = write!(dim, "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} Z ", x + 1.0, top + 2.0, x + kw - 1.0, top + 2.0, x + kw - 1.0, top + 42.0, x + 1.0, top + 42.0);
        }
    }
    for k in 0..24usize {
        if whites.contains(&k) {
            continue;
        }
        let before = whites.iter().filter(|&&wk| wk < k).count() as f32;
        let x = before * kw - kw * 0.3;
        if held.contains(&k) {
            rect(&mut accent, x, top + 2.0, kw * 0.6, 24.0);
        } else {
            rect(&mut fill, x, top + 2.0, kw * 0.6, 24.0);
        }
    }
    (stroke, fill, dim, accent)
}

/// Starlab: the tank output, and the LFO ring with a phase star and an energy fill (graph 51).
fn starlab_picture(h: f32, energy: f32, phase: f32, value: f32) -> (String, String, String, String) {
    let (mut fill, mut dim, mut accent) = (String::new(), String::new(), String::new());
    let w = 760.0;
    let stroke = wave_path(h, 0.0, w - 170.0, 220, |t| (t * 22.0).sin() * 0.5 * (1.0 - t * 0.6) + (t * 61.0).sin() * 0.2 * (1.0 - t * 0.8));
    let _ = write!(dim, "M 0 {:.1} L {:.1} {:.1} ", h / 2.0, w - 170.0, h / 2.0);
    let (cx, cy) = (w - 85.0, h / 2.0);
    let rmax = h / 2.0 - 14.0;
    circle(&mut dim, cx, cy, rmax);
    circle(&mut fill, cx, cy, rmax * energy.sqrt());
    let a = phase * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    circle(&mut accent, cx + rmax * a.cos(), cy + rmax * a.sin(), 4.0 + value * 5.0);
    (stroke, fill, dim, accent)
}

struct Sample {
    id: &'static str,
    st: RoveState,
}

fn base_state() -> RoveState {
    RoveState {
        kicker: "".into(), title: "".into(), layer: "NOTES".into(),
        trace_path: "".into(), fill_path: "".into(), dim_path: "".into(), accent_path: "".into(), fill_alpha: 0.85,
        leds: colors(&[]),
        pads: colors(&[0x232323, 0xffa21f, 0x232323, 0x232323, 0x232323, 0x232323, 0xffa21f, 0x232323, 0x232323, 0x232323, 0x232323, 0x232323, 0x232323, 0x232323, 0x232323, 0x232323]),
        led_active: -1,
        tag_left: "".into(), tag_right: "".into(),
        dial_labels: strs(&["", "", "", ""]), dial_values: strs(&["", "", "", ""]), dial_subs: strs(&["", "", "", ""]),
        dial_norms: floats(&[0.5, 0.3, 0.7, 0.4]), dial_focus: ints(&[2, 0, 0, 0]), dial_mod: floats(&[0.0, 0.22, 0.0, 0.0]), dial_mod_now: floats(&[0.0, 0.4, 0.0, 0.0]),
        footer: "".into(), level: 0.6, level_text: "-9.1 dB".into(), picture_height: 160, picture_width: 760, tall: false, split: false,
        screen_shown: false, surface: false,
        hint: "L1 + STICK SETS DIAL \u{B7} \u{25C4}\u{25BA} TURN \u{B7} R1 MENU".into(), action: "".into(),
        ..Default::default()
    }
}

fn samples() -> Vec<Sample> {
    let mut out = Vec::new();
    // Braids: one cycle of a saw-ish shape in the matrix glass, with its spectrum.
    {
        let mut st = base_state();
        st.kicker = "MACRO OSCILLATOR".into();
        st.title = "Csaw".into();
        st.trace_path = wave_path(160.0, 0.0, 760.0, 200, |t| (1.0 - 2.0 * ((t * 2.0).fract())) * 0.8 + 0.18 * (t * 40.0).sin()).into();
        let mut spec = String::new();
        for k in 0..40 {
            let m = (1.0 / (k as f32 * 0.35 + 1.0)).powf(1.3) * 120.0;
            rect(&mut spec, 8.0 + k as f32 * 18.6, 154.0 - m.max(2.0), 10.0, m.max(2.0));
        }
        st.fill_path = spec.into();
        st.fill_alpha = 0.3;
        st.tag_left = "C3 \u{B7} 130.8 HZ".into();
        st.tag_right = "ONE CYCLE \u{B7} SPECTRUM".into();
        st.dial_labels = strs(&["TIMBRE", "COLOR", "SHAPE", "FM"]);
        st.dial_values = strs(&["50%", "50%", "Csaw", "+0"]);
        st.dial_subs = strs(&["", "", "", "st"]);
        st.dial_norms = floats(&[0.5, 0.5, 0.22, 0.5]);
        st.footer = "PITCH C3".into();
        out.push(Sample { id: "braids", st });
    }
    // Elements: the first three standing-wave modes, and their bold sum.
    {
        let mut st = base_state();
        st.kicker = "PHYSICAL MODELING".into();
        st.title = "Bowed String".into();
        st.trace_path = wave_path(160.0, 0.0, 760.0, 240, |t| (t * 6.28 * 2.0).sin() * 0.55 + (t * 6.28 * 4.0).sin() * 0.28 + (t * 6.28 * 6.0).sin() * 0.14).into();
        let mut dim = String::new();
        dim.push_str(&wave_path(160.0, 0.0, 760.0, 160, |t| (t * 6.28 * 2.0).sin() * 0.5));
        dim.push_str(&wave_path(160.0, 0.0, 760.0, 160, |t| (t * 6.28 * 4.0).sin() * 0.3));
        st.dim_path = dim.into();
        let mut acc = String::new();
        circle(&mut acc, 250.0, 80.0, 7.0);
        st.accent_path = acc.into();
        st.tag_left = "MODES 1-3".into();
        st.tag_right = "PICK AT 33%".into();
        st.dial_labels = strs(&["CONTOUR", "POSITION", "DAMPING", "SPACE"]);
        st.dial_values = strs(&["0.62", "33%", "0.40", "0.25"]);
        st.dial_norms = floats(&[0.62, 0.33, 0.4, 0.25]);
        st.footer = "NOTE A2 \u{B7} BOWING".into();
        st.level = 0.7;
        st.level_text = "-6.4 dB".into();
        out.push(Sample { id: "elements", st });
    }
    // June-60: a polysynth patch.
    {
        let mut st = base_state();
        st.kicker = "POLYSYNTH \u{B7} 1982".into();
        st.title = "01 Init Saw".into();
        st.trace_path = wave_path(180.0, 0.0, 760.0, 240, |t| (1.0 - 2.0 * ((t * 5.0).fract())) * 0.7 + 0.12 * (t * 80.0).sin()).into();
        st.tag_left = "OUTPUT".into();
        st.tag_right = "3 VOICES".into();
        st.dial_labels = strs(&["CUTOFF", "RESONANCE", "ENV AMOUNT", "LFO FILTER"]);
        st.dial_values = strs(&["70%", "25%", "50%", "12%"]);
        st.dial_norms = floats(&[0.7, 0.25, 0.5, 0.12]);
        st.dial_mod = floats(&[0.0, 0.0, 0.2, 0.0]);
        st.dial_mod_now = floats(&[0.0, 0.0, 0.45, 0.0]);
        st.footer = "Chorus I".into();
        st.picture_height = 180;
        st.tall = true;
        out.push(Sample { id: "june60", st });
    }
    // Rev2: the output over two octaves of keys, with a chord held.
    {
        let mut st = base_state();
        let (stroke, fill, dim, accent) = keys_picture(180.0, &[0, 4, 7]);
        st.kicker = "REV2 \u{B7} LAYER A".into();
        st.title = "Init Rev2".into();
        st.layer = "OSC".into();
        st.trace_path = stroke.into();
        st.fill_path = fill.into();
        st.dim_path = dim.into();
        st.accent_path = accent.into();
        st.fill_alpha = 1.0;
        st.tag_left = "OSCILLATORS".into();
        st.tag_right = "PAGE 1 / 6".into();
        st.dial_labels = strs(&["OSC 1 FREQUENCY", "OSC 2 FREQUENCY", "OSC 1 FINE", "OSC 2 FINE"]);
        st.dial_values = strs(&["24", "24", "0", "0"]);
        st.dial_subs = strs(&["", "", "cents", "cents"]);
        st.dial_norms = floats(&[0.4, 0.4, 0.5, 0.5]);
        st.footer = "3 held".into();
        st.picture_height = 180;
        st.tall = true;
        st.hint = "PADS PLAY \u{B7} \u{2191}\u{2193} ROW \u{B7} \u{25C4}\u{25BA} VALUE \u{B7} L1 A/B \u{B7} R1 MENU".into();
        out.push(Sample { id: "prophet", st });
    }
    // Dexed: operator levels and the output.
    {
        let mut st = base_state();
        let (stroke, fill, dim) = dexed_picture(180.0);
        st.kicker = "FM SYNTHESIZER".into();
        st.title = "ROVE EP 1".into();
        st.trace_path = stroke.into();
        st.fill_path = fill.into();
        st.dim_path = dim.into();
        st.fill_alpha = 0.85;
        st.tag_left = "ALGORITHM 5".into();
        st.tag_right = "FACTORY ROVE VOICES \u{B7} 1/32 \u{B7} 3 VOICES".into();
        st.dial_labels = strs(&["VOICE", "LEVEL", "BEND", "MOD"]);
        st.dial_values = strs(&["ROVE E\u{2026}", "80%", "+0.0", "0%"]);
        st.dial_subs = strs(&["", "", "st", ""]);
        st.dial_norms = floats(&[0.3, 0.8, 0.5, 0.0]);
        st.footer = "Factory ROVE Voices \u{B7} ROVE EP 1".into();
        st.picture_height = 180;
        st.tall = true;
        out.push(Sample { id: "dexed", st });
    }
    // Hydra: a lead polysynth.
    {
        let mut st = base_state();
        st.kicker = "LEAD \u{B7} POLYSYNTH".into();
        st.title = "Super Saw".into();
        st.trace_path = wave_path(180.0, 0.0, 760.0, 240, |t| (1.0 - 2.0 * ((t * 7.0).fract())) * 0.6 + 0.2 * (t * 53.0).sin()).into();
        st.tag_left = "OUTPUT".into();
        st.tag_right = "4 VOICES".into();
        st.dial_labels = strs(&["CUTOFF", "RESONANCE", "ATTACK", "RELEASE"]);
        st.dial_values = strs(&["62%", "18%", "4 ms", "380 ms"]);
        st.dial_norms = floats(&[0.62, 0.18, 0.05, 0.4]);
        st.footer = "Lead > Super Saw".into();
        st.level = 0.68;
        st.picture_height = 180;
        st.tall = true;
        out.push(Sample { id: "hydra", st });
    }
    // Starlab: the tank and its LFO ring.
    {
        let mut st = base_state();
        let (stroke, fill, dim, accent) = starlab_picture(180.0, 0.62, 0.3, 0.6);
        st.kicker = "REVERB \u{B7} TANK".into();
        st.title = "Starlab \u{B7} Dense".into();
        st.trace_path = stroke.into();
        st.fill_path = fill.into();
        st.dim_path = dim.into();
        st.accent_path = accent.into();
        st.fill_alpha = 0.16;
        st.tag_left = "TANK".into();
        st.tag_right = "ENERGY 62%".into();
        st.dial_labels = strs(&["DECAY", "SIZE/PITCH", "WET", "SHIMMER"]);
        st.dial_values = strs(&["70%", "42%", "60%", "18%"]);
        st.dial_norms = floats(&[0.7, 0.42, 0.6, 0.18]);
        st.footer = "136 ms  tank 62%".into();
        st.picture_height = 180;
        st.tall = true;
        out.push(Sample { id: "starlab", st });
    }
    out
}


fn paint(k: i32, rgb: u32, a: f32) -> DawPaint {
    DawPaint { k, rgb: Color::from_rgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8), a }
}

fn dcell(x: f32, y: f32, w: f32, h: f32, fill: DawPaint, line: DawPaint, text: &str, ink: DawPaint, size: f32, align: i32, radius: f32) -> DawCell {
    DawCell { x, y, w, h, fill, line, text: text.into(), ink, size, align, radius, pic: Default::default() }
}

/// Stand-ins for the cells the two apps really send (same roles, same geometry rules), so the skins can be
/// iterated without the audio apps; the real shell render is the final check.
fn cell_samples() -> Vec<(&'static str, i32, Vec<DawCell>)> {
    let none = || paint(0, 0, 0.0);
    let ink = |a| paint(1, 0, a);
    let acc = |a| paint(2, 0, a);
    let pap = |a| paint(3, 0, a);
    let mut d = Vec::new();
    // Analog Drums: voice buttons down the left, 16 step keys in four groups, transport above.
    for (k, label) in ["PLAY", "KIT", "PATTERN", "SWING"].iter().enumerate() {
        d.push(dcell(4.0 + k as f32 * 100.0, 6.0, 94.0, 40.0, if k == 0 { acc(1.0) } else { ink(0.12) }, if k == 0 { acc(1.0) } else { ink(0.35) }, label, if k == 0 { pap(1.0) } else { ink(1.0) }, 14.0, 1, 5.0));
    }
    d.push(dcell(420.0, 10.0, 360.0, 30.0, none(), none(), "KICK  \u{B7}  PATTERN A  \u{B7}  120 BPM", ink(0.8), 13.0, 2, 0.0));
    for (v, name) in ["KICK", "SNARE", "CLAP", "HAT", "OPEN", "TOM", "RIDE", "PERC"].iter().enumerate() {
        let y = 58.0 + v as f32 * 37.0;
        d.push(dcell(4.0, y, 66.0, 33.0, if v == 0 { paint(4, 0xE8574A, 0.85) } else { ink(0.1) }, if v == 0 { paint(4, 0xE8574A, 1.0) } else { ink(0.3) }, name, if v == 0 { pap(1.0) } else { ink(1.0) }, 11.0, 1, 4.0));
        for k in 0..16 {
            let on = (v == 0 && k % 4 == 0) || (v == 1 && k % 8 == 4) || (v == 3 && k % 2 == 0) || (v == 2 && k == 12);
            let x = 75.0 + k as f32 * 42.5;
            d.push(dcell(x, y, 40.0, 33.0, if on { paint(4, 0xE8574A, 0.9) } else { ink(0.06) }, if on { paint(4, 0xE8574A, 1.0) } else { ink(0.25) }, "", none(), 0.0, 0, 3.0));
        }
    }
    d.push(dcell(75.0 + 5.0 * 42.5 - 2.0, 56.0, 44.0, 301.0, none(), acc(1.0), "", none(), 0.0, 0, 5.0));
    d.push(dcell(4.0, 360.0 - 30.0, 300.0, 24.0, none(), none(), "STEP 6  \u{B7}  VEL 100", ink(0.8), 12.0, 0, 0.0));
    // Vocoder: bands, markers, meters.
    let mut v = Vec::new();
    v.push(dcell(16.0, 8.0, 200.0, 28.0, none(), none(), "VOCODER", ink(1.0), 20.0, 0, 0.0));
    v.push(dcell(300.0, 12.0, 468.0, 21.0, none(), none(), "VOCODE  /  16 bands  /  formant +2", ink(0.62), 13.0, 2, 0.0));
    v.push(dcell(16.0, 44.0, 380.0, 21.0, none(), none(), "MODULATOR  Mic In", ink(1.0), 13.0, 0, 0.0));
    v.push(dcell(16.0, 66.0, 380.0, 21.0, none(), none(), "CARRIER  Keys", acc(1.0), 13.0, 0, 0.0));
    v.push(dcell(400.0, 54.0, 368.0, 21.0, none(), none(), "C3 E3 G3", ink(1.0), 13.0, 2, 0.0));
    let nb = 16;
    let w = 704.0 / nb as f32;
    for k in 0..nb {
        let lvl = (0.15 + 0.85 * ((k as f32 * 0.7).sin().abs() * (1.0 - k as f32 / 24.0))).clamp(0.0, 1.0);
        v.push(dcell(40.0 + k as f32 * w + 1.0, 110.0, w - 3.0, 170.0, acc(lvl), none(), "", none(), 0.0, 10, 2.0));
        v.push(dcell(40.0 + (k as f32 + 1.5) * w + 1.0, 98.0, w - 3.0, 5.0, acc(1.0), none(), "", none(), 0.0, 11, 2.0));
    }
    for (k, (label, lv)) in [("IN", 0.55f32), ("OUT", 0.4)].iter().enumerate() {
        let y = 298.0 + k as f32 * 24.0;
        v.push(dcell(16.0, y - 6.0, 60.0, 20.0, none(), none(), label, ink(0.62), 12.0, 0, 0.0));
        v.push(dcell(80.0, y, 664.0, 10.0, none(), none(), "", none(), 0.0, 12, 2.0));
        v.push(dcell(80.0, y, 664.0 * lv, 10.0, acc(1.0), none(), "", none(), 0.0, 13 + k as i32, 2.0));
    }
    vec![("analog_drums", 1, d), ("vocoder", 1, v), ("retro", 2, Vec::new())]
}
