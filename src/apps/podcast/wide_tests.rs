//! PODCAST on the wide canvas: every control is on a panel, the touch map is sound, every panel paints, a finger sets what it
//! touches. Pictures: `PODCAST_PICS=<dir>` writes real 800 x 432 PNGs of every panel.

use super::tests::{rig, sine, Rig};
use super::wide::*;
use super::*;
use crate::ui_kit::wide_kit::{audit, Kind as WKind, Wd};

fn view_of_panel(panel: usize) -> i32 {
    SPEC.rest_offset(panel, 800) as i32
}

fn panel_of(w: &Wd<Act>) -> usize {
    if w.fixed {
        0
    } else {
        ((w.r.x + 48) as f32 / 720.0).floor() as usize
    }
}

fn lit(px: &[u8]) -> usize {
    px.chunks_exact(4).filter(|p| p[0] > 24 || p[1] > 24 || p[2] > 24).count()
}

fn press(r: &mut Rig, w: &Wd<Act>) {
    let view = view_of_panel(panel_of(w)) as f32;
    let (cx, cy) = w.r.center();
    let x = if w.fixed { cx } else { cx - view };
    r.a.pointer_wide(x, cy, view);
    r.a.pointer_wide(-1.0, -1.0, view);
}

fn find(r: &Rig, a: Act) -> Wd<Act> {
    r.a.wide_ws().into_iter().find(|w| w.act == Some(a)).unwrap_or_else(|| panic!("no button for {a:?}"))
}

#[test]
fn the_touch_map_is_sound_on_every_channel() {
    let mut r = rig();
    for ch in 0..=N_CH {
        r.a.sel_ch = ch;
        let bad = audit(&r.a.wide_ws(), SPEC.count());
        assert!(bad.is_empty(), "channel {ch}: {bad:#?}");
    }
    // and the keyboard
    r.a.do_act(Act::NameChan);
    let bad = audit(&r.a.wide_ws(), SPEC.count());
    assert!(bad.is_empty(), "keyboard: {bad:#?}");
}

#[test]
fn every_control_can_be_reached() {
    let mut r = rig();
    let mut seen = vec![false; N_PARAMS];
    for ch in 0..=N_CH {
        r.a.sel_ch = ch;
        for w in r.a.wide_ws() {
            match (&w.kind, w.act) {
                (WKind::Slider { id, .. }, _) => seen[*id] = true,
                (_, Some(Act::Toggle(p))) | (_, Some(Act::Choice(p, _))) => seen[p] = true,
                (WKind::Custom { id, touch: true }, _) => {
                    if let Some((p, _, _)) = PodcastApp::fader_target_for_test(*id) {
                        seen[p] = true;
                    }
                }
                (_, Some(Act::Preset(_))) => seen[cp(ch.min(N_CH - 1), C_PRESET)] = true,
                _ => {}
            }
        }
    }
    let missing: Vec<String> = (0..N_PARAMS).filter(|i| !seen[*i]).map(|i| label_of(i)).collect();
    assert!(missing.is_empty(), "controls on no panel: {missing:?}");
}

#[test]
fn every_panel_paints_and_differs() {
    let mut r = rig();
    let _ = r.a.sh.apply_preset(0, 1);
    let x = sine(300.0, 0.2, 1.0);
    let _ = r.feed(0, &x);
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for p in 0..SPEC.count() {
        let px = r.a.paint_wide(view_of_panel(p));
        assert_eq!(px.len(), 800 * 432 * 4);
        assert!(lit(&px) > 9_000, "panel {p} is nearly empty ({})", lit(&px));
        assert!(!seen.contains(&px), "panel {p} repeats another");
        seen.push(px);
    }
    // the keyboard paints too
    r.a.do_act(Act::NameChan);
    assert!(lit(&r.a.paint_wide(0)) > 5_000);
}

#[test]
fn the_buttons_do_what_they_say() {
    let mut r = rig();
    let b = find(&r, Act::Bank(2));
    press(&mut r, &b);
    assert_eq!(r.a.bank, 2);
    let b = find(&r, Act::Pad(17));
    press(&mut r, &b);
    assert_eq!(r.a.sel_pad, 17);
    let b = find(&r, Act::PadMode);
    press(&mut r, &b);
    assert_eq!(r.a.sh.pad_mode[17].load(Relaxed), pads::M_LOOP);
    let b = find(&r, Act::Toggle(cp(2, C_MUTE)));
    press(&mut r, &b);
    assert!(r.a.sh.on(cp(2, C_MUTE)));
    let b = find(&r, Act::Chan(3));
    press(&mut r, &b);
    assert_eq!(r.a.sel_ch, 3);
    let b = find(&r, Act::Preset(2));
    press(&mut r, &b);
    assert_eq!(r.a.sh.pick(cp(3, C_PRESET)), 2);
    assert!((r.a.sh.p(cp(3, C_HPF)) - 70.0).abs() < 0.01, "a preset sets the strip");
    let b = find(&r, Act::Toggle(cp(3, C_CLEAN)));
    press(&mut r, &b);
    assert!(r.a.sh.on(cp(3, C_CLEAN)));
    let b = find(&r, Act::Learn);
    press(&mut r, &b);
    let _ = r.silence(10);
    assert!(r.a.sh.learn_left[3].get() > 3.0, "learning has started");
    let b = find(&r, Act::Choice(G_TARGET, 3));
    press(&mut r, &b);
    assert_eq!(r.a.sh.pick(G_TARGET), 3);
    let b = find(&r, Act::Mark);
    press(&mut r, &b);
    assert!(r.a.status.contains("TAKE"), "{}", r.a.status);
    let b = find(&r, Act::Rec);
    press(&mut r, &b);
    assert!(r.a.recording());
    r.a.stop_take();
}

#[test]
fn a_finger_on_a_slider_sets_it() {
    let mut r = rig();
    r.a.sel_ch = 0;
    let w = r.a.wide_ws().into_iter().find(|w| matches!(&w.kind, WKind::Slider { id, .. } if *id == cp(0, C_PURIFY))).unwrap();
    let view = view_of_panel(panel_of(&w)) as f32;
    let before = r.a.sh.p(cp(0, C_PURIFY));
    // a tap only selects the slider: the value stays
    r.a.pointer_wide(w.r.x as f32 + w.r.w as f32 * 0.9 - view, w.r.y as f32 + 24.0, view);
    r.a.pointer_wide(-1.0, -1.0, view);
    assert!((r.a.sh.p(cp(0, C_PURIFY)) - before).abs() < 1e-3, "a tap moved it to {}", r.a.sh.p(cp(0, C_PURIFY)));
    // a drag from the left end out to 90% moves it up by about 0.9 of the track (later than a double tap)
    r.a.wide_tap = None;
    r.a.sh.set(cp(0, C_PURIFY), 0.0);
    r.a.pointer_wide(w.r.x as f32 + 1.0 - view, w.r.y as f32 + 24.0, view);
    r.a.pointer_wide(w.r.x as f32 + w.r.w as f32 * 0.9 - view, w.r.y as f32 + 24.0, view);
    r.a.pointer_wide(-1.0, -1.0, view);
    assert!(r.a.sh.p(cp(0, C_PURIFY)) > 0.7, "{}", r.a.sh.p(cp(0, C_PURIFY)));
}

#[test]
fn the_faders_are_big() {
    let r = rig();
    let f = r.a.wide_ws().into_iter().find(|w| matches!(w.kind, WKind::Custom { id, touch: true } if id == C_FADER)).unwrap();
    assert!(f.r.h >= 200 && f.r.w >= 80, "{:?}", f.r);
}

#[test]
fn pictures() {
    let Ok(dir) = std::env::var("PODCAST_PICS") else { return };
    let mut r = rig();
    for (c, p) in [(0, 1), (1, 1), (CH_CALL, 4), (CH_MUSIC, 5)] {
        r.a.sh.apply_preset(c, p);
    }
    r.a.sh.set(cp(0, C_CLEAN), 1.0);
    r.a.sh.set(cp(0, C_PURIFY), 0.7);
    r.a.sh.set(cp(1, C_LEVEL), -4.0);
    r.a.sh.set(cp(2, C_LEVEL), -60.0);
    r.a.sh.set(cp(CH_MUSIC, C_LEVEL), -14.0);
    r.a.sh.set(cp(CH_CALL, C_LEVEL), -3.0);
    {
        let mut ch = r.a.sh.ch_names.lock().unwrap();
        ch[0] = "ANNA".into();
        ch[1] = "BEN".into();
    }
    r.a.sh.pad_names.lock().unwrap()[0] = "THEME".into();
    // some audio: a voice with noise, music under it
    let n = 48_000 * 3;
    let voice: Vec<f32> = (0..n).map(|i| 0.22 * (std::f32::consts::TAU * 190.0 * i as f32 / 48_000.0).sin() * (0.5 + 0.5 * (std::f32::consts::TAU * 3.0 * i as f32 / 48_000.0).sin().abs())).collect();
    let music = sine(330.0, 0.15, 3.0);
    let (vb, mb) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
    *r.a.sh.inputs[0].lock().unwrap() = Some(Arc::clone(&vb));
    *r.a.sh.inputs[CH_MUSIC].lock().unwrap() = Some(Arc::clone(&mb));
    r.a.sh.src[0].store(0, Relaxed);
    r.a.start_take();
    r.a.mark();
    let _ = r.run_with(
        |k| {
            let (mut v, mut m) = (vb.lock().unwrap(), mb.lock().unwrap());
            v.clear();
            v.extend_from_slice(&voice[k * 128..(k + 1) * 128]);
            m.clear();
            m.extend_from_slice(&music[k * 128..(k + 1) * 128]);
        },
        n / 128 - 4,
    );
    r.a.sel_pad = 1;
    r.a.sh.pad_on[2].store(true, Relaxed);
    r.a.say("");
    std::fs::create_dir_all(&dir).unwrap();
    let save = |name: &str, px: &[u8]| {
        let f = std::fs::File::create(std::path::Path::new(&dir).join(name)).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), 800, 432);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(px).unwrap();
    };
    for (i, name) in ["onair", "mix", "pads", "process", "cleanup", "show"].iter().enumerate() {
        r.a.sel_ch = if i == 4 { 0 } else { r.a.sel_ch };
        let px = r.a.paint_wide(view_of_panel(i));
        save(&format!("podcast-{:02}-{name}.png", i + 1), &px);
    }
    r.a.stop_take();
    r.a.sel_ch = 0;
    let px = r.a.paint_wide(view_of_panel(5));
    save("podcast-06-show.png", &px);
    // the second round: both cleanup engines, the SHOW panel part way through an MP3 export, the platter hint on MIX
    r.a.sel_ch = 0;
    r.a.sh.set(cp(0, C_ENGINE), 0.0);
    save("podcast-08-cleanup-classic.png", &r.a.paint_wide(view_of_panel(4)));
    r.a.sh.set(cp(0, C_ENGINE), 1.0);
    save("podcast-09-cleanup-rnnoise.png", &r.a.paint_wide(view_of_panel(4)));
    r.a.show_name = "THE LATE SHOW".into();
    r.a.episode = "EPISODE 12".into();
    r.a.mp3_prog.total.store(1000, Relaxed);
    r.a.mp3_prog.done.store(420, Relaxed);
    r.a.mp3_busy.store(true, Relaxed);
    save("podcast-10-show-mp3.png", &r.a.paint_wide(view_of_panel(5)));
    r.a.mp3_busy.store(false, Relaxed);
    r.a.do_act(Act::Chan(1));
    save("podcast-11-mix-platter.png", &r.a.paint_wide(view_of_panel(1)));
    r.a.do_act(Act::NameChan);
    let px = r.a.paint_wide(0);
    save("podcast-07-name.png", &px);
    // the fourth round: RECORD QUALITY, each preset, and a card with five minutes left
    r.a.do_act(Act::KeyCancel);
    r.a.free_override = Some(Arc::new(std::sync::atomic::AtomicU64::new(64_000_000_000)));
    r.a.refresh_left();
    r.a.do_act(Act::RecPreset(1));
    save("podcast-12-record-standard.png", &r.a.paint_wide(view_of_panel(6)));
    r.a.do_act(Act::RecPreset(2));
    save("podcast-13-record-high.png", &r.a.paint_wide(view_of_panel(6)));
    r.a.do_act(Act::RecPreset(0));
    save("podcast-14-record-voice-small.png", &r.a.paint_wide(view_of_panel(6)));
    r.a.do_act(Act::RecPreset(1));
    r.a.sh.set(G_REC_STEREO, 1.0);
    r.a.sh.set(G_REC_DEPTH, 2.0);
    r.a.free_override.as_ref().unwrap().store(450_000_000, Relaxed);
    r.a.refresh_left();
    save("podcast-15-record-custom-card-low.png", &r.a.paint_wide(view_of_panel(6)));
    save("podcast-16-onair-card-low.png", &r.a.paint_wide(view_of_panel(0)));
    save("podcast-17-show-format.png", &r.a.paint_wide(view_of_panel(5)));
}
