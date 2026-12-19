//! The studio on a monitor: a second window on the same worker as the
//! 7 inch screen, laid out once at 1920 x 1080 logical px and drawn at
//! scale 1 for a 1080p output or scale 2 for a 4K one.
use super::*;
use crate::ui::{ArpItem, StudioWindow};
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
