//! The studio on a monitor: a second window on the same worker as the
//! 7 inch screen, laid out once at 1920 x 1080 logical px and drawn at
//! scale 1 for a 1080p output or scale 2 for a 4K one.
use super::*;
use crate::ui::{ArpItem, DeviceItem, LaneItem, StudioWindow};
use rove_device::lanes::Owner;
use slint::platform::WindowEvent;

/// The monitor the studio is drawn for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// 1920 x 1080 px.
    Hd,
    /// 3840 x 2160 px.
    Uhd,
}

impl Output {
    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "1080p" | "1080" | "hd" | "fhd" => Some(Self::Hd),
            "4k" | "2160p" | "2160" | "uhd" => Some(Self::Uhd),
            _ => None,
        }
    }

    /// Physical px per logical px: the layout is always 1920 x 1080.
    pub fn scale(self) -> f32 {
        match self {
            Self::Hd => 1.0,
            Self::Uhd => 2.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Hd => "1080P · 1920×1080",
            Self::Uhd => "4K · 3840×2160",
        }
    }
}

/// Open the studio window and wire it to the worker.
pub fn open(worker: &Rc<WorkerHandle>, output: Output) -> Result<StudioWindow, String> {
    let win = StudioWindow::new().map_err(|e| e.to_string())?;
    win.set_output_label(output.label().into());
    macro_rules! send {
        ($name:ident, |$($arg:ident: $ty:ty),*| $cmd:expr) => {{
            let w = Rc::clone(worker);
            win.$name(move |$($arg: $ty),*| w.send($cmd));
        }};
    }
    fn count(i: i32) -> usize {
        usize::try_from(i).unwrap_or(usize::MAX)
    }
    send!(on_tempo, |bpm: f32| Command::Tempo(f64::from(bpm.round())));
    send!(on_bars_set, |b: i32| Command::Bars(
        u32::try_from(b).unwrap_or(0)
    ));
    send!(on_click, |on: bool| Command::Click(on));
    send!(on_launch, |when: i32| Command::Launch(
        u8::try_from(when).unwrap_or(u8::MAX)
    ));
    send!(on_clip_pressed, |src: i32, clip: i32, mode: i32| {
        Command::Clip {
            source: id(src),
            clip: count(clip),
            action: match mode {
                1 => rove_device::studio::ClipAction::Undo,
                2 => rove_device::studio::ClipAction::Clear,
                _ => rove_device::studio::ClipAction::Press,
            },
        }
    });
    send!(on_scene, |n: i32| Command::Scene(usize::try_from(n).ok()));
    send!(on_write, |app: i32, on: bool| Command::Write {
        app: id(app),
        on
    });
    send!(on_clear_write, |app: i32| Command::ClearWrite(id(app)));
    send!(on_mix, |app: i32, level: f32, mute: bool, solo: bool| {
        Command::Mix {
            id: id(app),
            level,
            mute,
            solo,
        }
    });
    send!(on_set_master, |level: f32| Command::Master(level));
    send!(on_play_pads, |app: i32| Command::PlayPads(id(app)));
    send!(on_select, |app: i32| Command::Select(id(app)));
    send!(on_control, |slot: i32, value: f32| Command::Control {
        slot: count(slot),
        value,
    });
    send!(on_add_alone, |app: SharedString, r: i32| {
        Command::AddAlone {
            id: app.to_string(),
            release: u32::try_from(r).unwrap_or(1),
        }
    });
    send!(on_arp_set, |app: i32, a: ArpItem| Command::Arp {
        app: id(app),
        settings: rove_device::arp::Settings {
            on: a.on,
            rate: u8::try_from(a.rate).unwrap_or(u8::MAX),
            mode: u8::try_from(a.mode).unwrap_or(u8::MAX),
            octaves: u8::try_from(a.octaves).unwrap_or(0),
            gate: a.gate,
            hold: a.hold,
        },
    });
    let release = |r: i32| u32::try_from(r).unwrap_or(1);
    send!(on_add_fx, |src: i32, app: SharedString, r: i32| {
        Command::AddTrackFx {
            source: id(src),
            id: app.to_string(),
            release: release(r),
        }
    });
    send!(on_add_mod, |src: i32,
                       app: SharedString,
                       r: i32,
                       to: i32,
                       control: SharedString| {
        Command::AddTrackMod {
            source: id(src),
            id: app.to_string(),
            release: release(r),
            to: id(to),
            control: control.to_string(),
        }
    });
    send!(on_save_set, |name: SharedString| Command::SaveSet(
        name.to_string()
    ));
    send!(on_load_set, |name: SharedString| Command::LoadSet(
        name.to_string()
    ));
    send!(on_add_lane, |src: i32,
                        clip: i32,
                        app: i32,
                        key: SharedString| {
        Command::AddLane {
            source: id(src),
            clip: usize::try_from(clip).ok(),
            app: id(app),
            key: key.to_string(),
        }
    });
    send!(on_draw_lane, |lane: i32,
                         x0: f32,
                         v0: f32,
                         x1: f32,
                         v1: f32| {
        Command::DrawLane {
            lane: u32::try_from(lane).unwrap_or(0),
            from: (x0, v0),
            to: (x1, v1),
        }
    });
    send!(on_erase_lane, |lane: i32, x0: f32, x1: f32| {
        Command::EraseLane {
            lane: u32::try_from(lane).unwrap_or(0),
            from: x0,
            to: x1,
        }
    });
    send!(on_lane_bars, |lane: i32, bars: i32| Command::LaneBars {
        lane: u32::try_from(lane).unwrap_or(0),
        bars: u32::try_from(bars).unwrap_or(0),
    });
    send!(on_remove_lane, |lane: i32| Command::RemoveLane(
        u32::try_from(lane).unwrap_or(0)
    ));
    send!(on_clip_fx, |src: i32, clip: i32, fx: i32, rule: i32| {
        Command::ClipFx {
            source: id(src),
            clip: count(clip),
            fx: id(fx),
            on: match rule {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            },
        }
    });
    send!(on_bypass, |app: i32, on: bool| Command::Bypass {
        id: id(app),
        on
    });
    win.show().map_err(|e| e.to_string())?;
    Ok(win)
}

/// Keep the window at the output's scale and size. The window system makes
/// the window later, at the scale the 7 inch screen uses (2), so this runs
/// on every refresh and corrects it once the window exists; nothing resets
/// it after that (SLINT_SCALE_FACTOR makes Slint ignore the monitor's scale).
pub fn hold_scale(win: &StudioWindow, output: Output) {
    let scale = output.scale();
    let w = win.window();
    if (w.scale_factor() - scale).abs() > f32::EPSILON {
        w.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: scale,
        });
        w.set_size(slint::PhysicalSize::new(
            (1920.0 * scale) as u32,
            (1080.0 * scale) as u32,
        ));
    }
}

/// Fill the studio window from a snapshot.
pub fn apply(win: &StudioWindow, s: &Snapshot) {
    sync!(win, get_tracks, set_tracks, studio(s));
    sync!(
        win,
        get_instruments,
        set_instruments,
        s.catalog
            .iter()
            .filter(|t| t.kind == "synth")
            .map(tile)
            .collect()
    );
    win.set_bpm(s.studio.bpm as f32);
    win.set_bar(i32::try_from(s.studio.bar).unwrap_or(0));
    win.set_beat(i32::try_from(s.studio.beat).unwrap_or(0));
    win.set_bars(i32::try_from(s.studio.bars).unwrap_or(1));
    win.set_click_on(s.studio.click);
    win.set_launch_on(i32::from(s.studio.launch));
    win.set_tempo_locked(s.studio.tempo_locked);
    win.set_master_level(s.master);
    let playing: Vec<&str> = s
        .modules
        .iter()
        .filter(|m| m.pads && m.kind != "effect")
        .map(|m| m.title.as_str())
        .collect();
    win.set_pads_play(if playing.is_empty() {
        "NOTHING".into()
    } else {
        playing.join(" + ").into()
    });
    win.set_status(s.error.clone().unwrap_or_default().into());
    let navigator = |kind: &str| -> Vec<TileItem> {
        s.catalog
            .iter()
            .filter(|t| t.kind == kind)
            .map(tile)
            .collect()
    };
    // The clips recorder and the Busker looper are not effects a track adds.
    let mut effects = navigator("effect");
    effects.retain(|t| t.id != rove_device::studio::RECORDER && t.id != "looper");
    sync!(win, get_effects, set_effects, effects);
    sync!(win, get_modulators, set_modulators, navigator("modulator"));
    sync!(
        win,
        get_sets,
        set_sets,
        s.sets
            .iter()
            .map(|n| SharedString::from(n.as_str()))
            .collect()
    );
    win.set_set_name(s.set_name.as_str().into());
    track(win, s);
    let Some(app) = &s.app else {
        win.set_sel_id(-1);
        return;
    };
    win.set_sel_id(int(app.instance));
    win.set_sel_title(app.title.as_str().into());
    let module = s.modules.iter().find(|m| m.id == app.instance);
    if let Some(m) = module {
        win.set_sel_hue(app_hue(m));
    }
    win.set_sel_sound(module.is_some_and(|m| m.kind == "sound"));
    sync!(
        win,
        get_controls,
        set_controls,
        controls(&app.controls).iter().collect::<Vec<_>>()
    );
    let a = s
        .arps
        .iter()
        .find(|a| a.0 == app.instance)
        .map_or_else(rove_device::arp::Settings::default, |a| a.1);
    win.set_arp(ArpItem {
        on: a.on,
        rate: i32::from(a.rate),
        mode: i32::from(a.mode),
        octaves: i32::from(a.octaves),
        gate: a.gate,
        hold: a.hold,
    });
}

/// The track the bottom panel is about: the one the shown app is on, or
/// the last one while the shown app is on none; its chain, modulators and
/// lanes for the chosen scope.
fn track(win: &StudioWindow, s: &Snapshot) {
    let rows = &s.studio.rows;
    let shown = s.app.as_ref().map(|a| a.instance);
    let kept = Some(id(win.get_track_id()));
    let row = shown
        .and_then(|a| rows.iter().find(|r| r.chain.contains(&a)))
        .or_else(|| {
            shown.and_then(|a| {
                // A modulator shown: the track it modulates.
                let to = s.cables.iter().find(|c| c.kind == "mod" && c.from == a)?.to;
                rows.iter().find(|r| r.chain.contains(&to))
            })
        })
        .or_else(|| rows.iter().find(|r| Some(r.source) == kept))
        .or_else(|| rows.first());
    let Some(row) = row else {
        win.set_track_id(-1);
        return;
    };
    let module = |i: Id| s.modules.iter().find(|m| m.id == i);
    if win.get_track_id() != int(row.source) {
        win.set_scope(-1);
        win.set_lane_sel(-1);
    }
    win.set_track_id(int(row.source));
    if let Some(m) = module(row.source) {
        win.set_track_title(m.title.to_uppercase().into());
        win.set_track_hue(app_hue(m));
    }
    sync!(
        win,
        get_track_clips,
        set_track_clips,
        row.clips
            .iter()
            .map(|c| i32::from(c.status > 0.0))
            .collect()
    );
    let scope = usize::try_from(win.get_scope()).ok();
    let devices = row
        .chain
        .iter()
        .filter_map(|&d| {
            let m = module(d)?;
            let fx = row.fx.contains(&d);
            let rule = scope
                .and_then(|clip| {
                    s.studio
                        .clip_fx
                        .iter()
                        .find(|c| c.source == row.source && c.clip == clip && c.fx == d)
                })
                .map_or(-1, |c| i32::from(c.on));
            let kind = if d == row.source {
                "INSTRUMENT"
            } else if Some(d) == row.recorder {
                "CLIPS"
            } else if fx {
                "TRACK EFFECT"
            } else {
                "EFFECT · RECORDED"
            };
            Some(DeviceItem {
                id: int(d),
                title: m.title.as_str().into(),
                kind: kind.into(),
                hue: app_hue(m),
                bypass: m.bypass,
                fx,
                rule,
                target: SharedString::new(),
            })
        })
        .collect();
    sync!(win, get_devices, set_devices, devices);
    let mods = s
        .cables
        .iter()
        .filter(|c| c.kind == "mod" && row.chain.contains(&c.to))
        .filter_map(|c| {
            let m = module(c.from)?;
            let to = module(c.to)?;
            Some(DeviceItem {
                id: int(c.from),
                title: m.title.as_str().into(),
                kind: "MODULATOR".into(),
                hue: rgb(255, 178, 26),
                bypass: false,
                fx: false,
                rule: -1,
                target: format!("→ {} · {}", to.title, c.label).into(),
            })
        })
        .collect();
    sync!(win, get_mods, set_mods, mods);
    let lanes = s
        .studio
        .lanes
        .iter()
        .filter(|l| match (l.owner, scope) {
            (Owner::Track(src), None) => src == row.source,
            (Owner::Clip { source, clip }, Some(c)) => source == row.source && clip == c,
            _ => false,
        })
        .map(|l| {
            let app = module(l.app);
            let label = app
                .and_then(|m| m.macros.iter().find(|c| c.key == l.key))
                .map(|c| c.label.clone())
                .or_else(|| {
                    s.app
                        .as_ref()
                        .filter(|a| a.instance == l.app)
                        .and_then(|a| a.controls.iter().find(|c| c.key == l.key))
                        .map(|c| c.label.clone())
                })
                .unwrap_or_else(|| l.key.clone());
            LaneItem {
                id: i32::try_from(l.id).unwrap_or(0),
                label: format!("{} · {}", app.map_or("?", |m| m.title.as_str()), label).into(),
                bars: i32::try_from(l.bars).unwrap_or(1),
                curve: curve(&l.points).into(),
                position: l.position.unwrap_or(0.0),
                playing: l.position.is_some(),
            }
        })
        .collect();
    sync!(win, get_lanes, set_lanes, lanes);
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb_u8(r, g, b)
}

/// A lane's written stretches as path commands in a 1000 x 100 box (value
/// 1 at the top); an unwritten point breaks the line.
fn curve(points: &[Option<f32>]) -> String {
    let n = points.len().max(1) as f32;
    let mut out = String::with_capacity(points.len() * 16);
    let mut drawing = false;
    for (i, p) in points.iter().enumerate() {
        match p {
            Some(v) => {
                let (x, y) = (i as f32 * 1000.0 / n, 100.0 - v * 100.0);
                out += &format!("{} {x:.1} {y:.1} ", if drawing { "L" } else { "M" });
                if !drawing {
                    // A lone point still shows: a short flat step.
                    out += &format!("L {:.1} {y:.1} ", x + 1000.0 / n);
                }
                drawing = true;
            }
            None => drawing = false,
        }
    }
    if out.is_empty() {
        // An empty path is not drawn; keep the command list valid.
        out.push_str("M 0 100");
    }
    out
}
