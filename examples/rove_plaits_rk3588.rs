//! First RK3588S2 simulator app: real PlaitsApp, not a replacement oscillator.
//! cargo run --release --example rove_plaits_rk3588
//! Add -- --panel-only for the 1920 x 1080 display-only preview.
use portamax_sim::{app::{App, Input, SIM_PAD_PRESSURE}, apps::plaits::PlaitsApp,
    audio, audio_bus::AudioBus, audio_devices::AudioHost, mixer_bus::MixerBus,
    modbus::ModBus, util::AtomicF32};
use slint::{ComponentHandle, ModelRc, Timer, TimerMode, VecModel};
use std::{cell::RefCell, rc::Rc, sync::Arc, time::Duration};

const PAGE_SIZE: usize = 6;
const KEYS: &str = "1234qwerasdfzxcv";

slint::slint! {
    import { Button } from "std-widgets.slint";
    export struct SettingRow { name: string, value: string, index: int }
    component PlaitsPanel inherits Rectangle {
        in property <[SettingRow]> rows;
        in property <string> page-text;
        in property <string> audio-text;
        in property <bool> can-prev;
        in property <bool> can-next;
        callback edit(int, int);
        callback page(int);
        callback release-all();
        background: #101316;
        property <length> u: root.height / 1080;
        VerticalLayout {
            padding: 28 * root.u;
            spacing: 12 * root.u;
            HorizontalLayout {
                height: 96 * root.u;
                spacing: 20 * root.u;
                VerticalLayout {
                    Text { text: "ROVE / INSTRUMENT 01"; color: #82a6a0; font-size: 24 * root.u; }
                    Text { text: "PLAITS"; color: #f5f4ed; font-size: 52 * root.u; font-weight: 700; }
                }
                Rectangle { horizontal-stretch: 1; }
                Text { text: root.audio-text; color: #b6c4c0; font-size: 25 * root.u; vertical-alignment: center; overflow: elide; }
                Button { text: "ALL OFF"; clicked => { root.release-all(); } }
            }
            Rectangle { height: 2 * root.u; background: rgb(64, 83, 78); }
            Text { text: "MODEL / VOICE / MODULATION"; font-size: 26 * root.u; color: #a6bcb5; height: 42 * root.u; }
            for row in root.rows : Rectangle {
                height: 109 * root.u;
                background: #1c2326;
                border-radius: 12 * root.u;
                HorizontalLayout {
                    padding: 12 * root.u;
                    spacing: 12 * root.u;
                    Text { text: row.name; color: #e6e9e2; font-size: 32 * root.u; vertical-alignment: center; overflow: elide; horizontal-stretch: 2; }
                    Text { text: row.value; color: #9ce0c7; font-size: 34 * root.u; vertical-alignment: center; horizontal-alignment: right; overflow: elide; horizontal-stretch: 1; }
                    Button { text: "−"; width: 110 * root.u; clicked => { root.edit(row.index, -1); } }
                    Button { text: "+"; width: 110 * root.u; clicked => { root.edit(row.index, 1); } }
                }
            }
            Rectangle { vertical-stretch: 1; }
            HorizontalLayout {
                height: 76 * root.u; spacing: 16 * root.u;
                Button { text: "PREV"; enabled: root.can-prev; clicked => { root.page(-1); } }
                Text { text: root.page-text; color: #b8c5c1; font-size: 28 * root.u; horizontal-alignment: center; vertical-alignment: center; horizontal-stretch: 1; }
                Button { text: "NEXT"; enabled: root.can-next; clicked => { root.page(1); } }
            }
        }
    }
    export component RovePlaitsWindow inherits Window {
        in property <bool> panel-only: false;
        in property <[SettingRow]> rows;
        in property <string> page-text;
        in property <string> audio-text;
        in property <bool> can-prev;
        in property <bool> can-next;
        in property <[bool]> held;
        in-out property <float> hand-right: 0;
        callback edit(int, int);
        callback page(int);
        callback pad(int, bool);
        callback keyboard(string, bool) -> bool;
        callback release-all();
        title: "ROVE | Plaits | RK3588S2 simulator";
        background: #080a0c;
        preferred-width: root.panel-only ? 1920px : 1300px;
        preferred-height: root.panel-only ? 1080px : 500px;
        min-width: 780px;
        min-height: 300px;
        property <length> mm: min(root.width / 260, root.height / 100);
        property <length> panel-w: min(root.width, root.height * 16 / 9);
        init => { keys.focus(); }
        keys := FocusScope {
            key-pressed(event) => { if root.keyboard(event.text, true) { return accept; } reject }
            key-released(event) => { if root.keyboard(event.text, false) { return accept; } reject }
            body := Rectangle {
                x: root.panel-only ? (root.width - root.panel-w) / 2 : (root.width - 260 * root.mm) / 2;
                y: root.panel-only ? (root.height - root.panel-w * 9 / 16) / 2 : (root.height - 100 * root.mm) / 2;
                width: root.panel-only ? root.panel-w : 260 * root.mm;
                height: root.panel-only ? root.panel-w * 9 / 16 : 100 * root.mm;
                border-radius: root.panel-only ? 0px : 2 * root.mm;
                background: #151515;
                // BB/AL nominal module placement; active-area offset remains a study.
                if !root.panel-only : Rectangle {
                    x: 5.5472 * root.mm; y: 5.4328 * root.mm;
                    width: 160.9056 * root.mm; height: 89.1344 * root.mm;
                    background: #030405; border-radius: root.mm;
                }
                PlaitsPanel {
                    x: root.panel-only ? 0px : 8.5472 * root.mm;
                    y: root.panel-only ? 0px : 6.4328 * root.mm;
                    width: root.panel-only ? body.width : 154.9056 * root.mm;
                    height: root.panel-only ? body.height : 87.1344 * root.mm;
                    rows: root.rows; page-text: root.page-text; audio-text: root.audio-text;
                    can-prev: root.can-prev; can-next: root.can-next;
                    edit(i,d) => { root.edit(i,d); }
                    page(d) => { root.page(d); }
                    release-all => { root.release-all(); keys.focus(); }
                }
                for i in 16 : Rectangle {
                    visible: !root.panel-only;
                    property <int> pad-row: Math.floor(i / 4);
                    property <int> pad-col: i - self.pad-row * 4;
                    x: (171 + 21 * self.pad-col) * root.mm;
                    y: (12 + 21 * self.pad-row) * root.mm;
                    width: 20 * root.mm; height: 20 * root.mm;
                    background: root.held[i] ? #9ce0c7 : #363b3e;
                    border-radius: 1.1 * root.mm;
                    border-width: 1px; border-color: #69706f;
                    Text { text: i + 1; color: root.held[i] ? #101316 : #b8c5c1;
                        font-size: 3.2 * root.mm; horizontal-alignment: center; vertical-alignment: center; }
                    TouchArea {
                        enabled: !root.panel-only;
                        pointer-event(e) => {
                            if e.kind == PointerEventKind.down { keys.focus(); root.pad(i,true); }
                            if e.kind == PointerEventKind.up || e.kind == PointerEventKind.cancel { root.pad(i,false); }
                        }
                    }
                }
                if !root.panel-only : Rectangle {
                    x: 247.5 * root.mm; y: 2.5 * root.mm;
                    width: 5 * root.mm; height: 5 * root.mm;
                    border-radius: 2.5 * root.mm; background: root.hand-right > 0 ? #9ce0c7 : #050606;
                    border-width: 1px; border-color: #6b7774;
                }
                // Deliberately larger input hit box than the 5 mm optical aperture.
                if !root.panel-only : TouchArea {
                    x: 233 * root.mm; y: 0px; width: 25 * root.mm; height: 11 * root.mm;
                    pointer-event(e) => {
                        if e.kind == PointerEventKind.down { root.hand-right = 0.5; }
                        if e.kind == PointerEventKind.up || e.kind == PointerEventKind.cancel { root.hand-right = 0; }
                    }
                    moved => { if self.pressed { root.hand-right = max(0.02, min(1, 0.5 + (self.pressed-y - self.mouse-y) / (20 * root.mm))); } }
                }
            }
        }
    }
}

fn new_app() -> PlaitsApp {
    PlaitsApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)),
        Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()))
}
#[derive(Default)]
struct Held {
    mouse: [bool; 16],
    keyboard: [bool; 16],
}
impl Held {
    fn grid(&self) -> [bool; 16] {
        std::array::from_fn(|i| self.mouse[i] || self.keyboard[i])
    }
}
fn input(held: &Held, hand_right: f32) -> Input {
    let grid = held.grid();
    Input { grid, pad_pressure: std::array::from_fn(|i| if grid[i] { SIM_PAD_PRESSURE } else { 0.0 }),
        hands: [0.0, hand_right.clamp(0.0,1.0)], ..Default::default() }
}
fn refresh(ui: &RovePlaitsWindow, app: &PlaitsApp, page: usize) {
    let settings = app.controller_settings().unwrap_or_default();
    let pages = settings.len().div_ceil(PAGE_SIZE).max(1);
    let page = page.min(pages - 1);
    let rows = settings.into_iter().enumerate().skip(page * PAGE_SIZE).take(PAGE_SIZE)
        .map(|(i,s)| SettingRow { name:s.label.into(),value:s.value.into(),index:i as i32 }).collect::<Vec<_>>();
    ui.set_rows(ModelRc::new(VecModel::from(rows)));
    ui.set_page_text(format!("{} / {}",page+1,pages).into());
    ui.set_can_prev(page > 0);
    ui.set_can_next(page + 1 < pages);
}
fn update_pads(ui: &RovePlaitsWindow, held: &Held) {
    ui.set_held(ModelRc::new(VecModel::from(held.grid().to_vec())));
}
fn main() -> Result<(), slint::PlatformError> {
    let ui = RovePlaitsWindow::new()?;
    ui.set_panel_only(std::env::args().any(|a| a == "--panel-only"));
    let app = Rc::new(RefCell::new(new_app()));
    let held = Rc::new(RefCell::new(Held::default()));
    let page = Rc::new(RefCell::new(0usize));
    let engine = audio::new_engine(Arc::new(AtomicF32::new(0.25)));
    app.borrow_mut().on_enter();
    engine.add(app.borrow_mut().audio_processor().expect("Plaits DSP"));
    let (_audio_host, audio_state) = AudioHost::open_resilient(engine);
    ui.set_audio_text(audio_state.current_output().into());
    refresh(&ui,&app.borrow(),0);
    update_pads(&ui,&held.borrow());
    {
        let (a,h,w) = (app.clone(),held.clone(),ui.as_weak());
        ui.on_pad(move |i,down| {
            if let (Ok(i),Some(ui)) = (usize::try_from(i),w.upgrade()) {
                if i < 16 { let mut h=h.borrow_mut(); h.mouse[i]=down;
                    a.borrow_mut().tick(&input(&h,ui.get_hand_right())); update_pads(&ui,&h); }
            }
        });
    }
    {
        let (a,h,w) = (app.clone(),held.clone(),ui.as_weak());
        ui.on_keyboard(move |key,down| {
            let k=key.to_lowercase();
            if k.len()!=1 {return false;}
            let Some(i)=KEYS.find(k.as_str()) else {return false;};
            if let Some(ui)=w.upgrade() {
                let mut h=h.borrow_mut(); h.keyboard[i]=down;
                a.borrow_mut().tick(&input(&h,ui.get_hand_right())); update_pads(&ui,&h);
            }
            true
        });
    }
    {
        let (a,p,w) = (app.clone(),page.clone(),ui.as_weak());
        ui.on_edit(move |i,d| {
            if let (Ok(i),Some(ui))=(usize::try_from(i),w.upgrade()) {
                a.borrow_mut().controller_adjust(i,d.clamp(-1,1));
                refresh(&ui,&a.borrow(),*p.borrow());
            }
        });
    }
    {
        let (a,p,w) = (app.clone(),page.clone(),ui.as_weak());
        ui.on_page(move |d| {
            if let Some(ui)=w.upgrade() {
                let count=a.borrow().controller_settings().unwrap_or_default().len();
                let mut p=p.borrow_mut();
                *p=(*p as i32+d.clamp(-1,1)).clamp(0,count.div_ceil(PAGE_SIZE).max(1) as i32-1) as usize;
                refresh(&ui,&a.borrow(),*p);
            }
        });
    }
    {
        let (a,h,w) = (app.clone(),held.clone(),ui.as_weak());
        ui.on_release_all(move || {
            *h.borrow_mut()=Held::default();
            a.borrow_mut().tick(&Input::default());
            if let Some(ui)=w.upgrade() {ui.set_hand_right(0.0);update_pads(&ui,&h.borrow());}
        });
    }
    let timer=Timer::default();
    {
        let (a,h,w)=(app.clone(),held.clone(),ui.as_weak());
        timer.start(TimerMode::Repeated,Duration::from_millis(16),move || {
            if let Some(ui)=w.upgrade() {a.borrow_mut().tick(&input(&h.borrow(),ui.get_hand_right()));}
        });
    }
    let result=ui.run();
    timer.stop();
    app.borrow_mut().on_exit();
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn held_sources_merge_and_right_hand_only() {
        let mut h=Held::default(); h.mouse[12]=true;h.keyboard[12]=true;h.mouse[12]=false;
        let i=input(&h,0.7);
        assert!(i.grid[12]);assert_eq!(i.hands,[0.0,0.7]);assert!(!i.platter.present);
        h.keyboard[12]=false;assert!(!input(&h,0.0).grid[12]);
    }
    #[test]
    fn actual_plaits_pad_sounds_then_releases() {
        let mut app=new_app();let mut processor=app.audio_processor().unwrap();
        let mut h=Held::default();h.mouse[12]=true;app.tick(&input(&h,0.0));
        let mut buf=[0.0f32;512];
        for _ in 0..20 {buf.fill(0.0);processor.process(&mut buf,1,48000.0);}
        assert!(buf.iter().any(|x|x.abs()>0.01));
        app.tick(&Input::default());
        for _ in 0..400 {buf.fill(0.0);processor.process(&mut buf,1,48000.0);}
        assert!(buf.iter().all(|x|x.abs()<0.001));
    }
}
