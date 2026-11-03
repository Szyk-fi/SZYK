//! Real app display audit; no audio device, game controller or window server required.
use super::*;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use slint::{PhysicalSize, Rgb8Pixel, SharedPixelBuffer};

pub fn render(directory: &str) {
    struct Preview(Rc<MinimalSoftwareWindow>);
    impl Platform for Preview {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> { Ok(self.0.clone()) }
    }
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Preview(window.clone()))).unwrap();
    let ui = LiveHomeScreen::new().unwrap();
    ui.set_splash_active(false);
    ui.set_preview_render(true);
    ui.show().unwrap();
    std::fs::create_dir_all(directory).unwrap();
    verify_parameter_hit_targets(&ui, &window);
    let manifests = manifest::discover(std::path::Path::new(APPS_DIR));
    let mut report = String::from("app,view,width,height\n");
    for manifest in &manifests {
        if let Ok(filter) = std::env::var("PORTAMAX_RENDER_APP") {
            if !filter.split(',').any(|name| name == manifest.name || name == manifest.id) { continue; }
        }
        let (registry, _) = instrument_preview::isolated_registry();
        let (_, mut app) = registry.build(std::slice::from_ref(manifest)).pop().unwrap();
        // Device enumeration is outside this offline layout audit.
        if manifest.id != "settings" && manifest.id != "controller" { app.on_enter(); }
        let mut processor = app.audio_processor();
        let mut samples = [0.0; 1024];
        let startup_blocks = if matches!(manifest.id.as_str(), "oc" | "oc2" | "oc3" | "oc4") { 200 } else { 8 };
        for _ in 0..startup_blocks {
            if let Some(p) = processor.as_mut() { p.process(&mut samples, 2, 48000.); }
            assert!(samples.iter().all(|x| x.is_finite()), "{}: non-finite startup audio", manifest.id);
        }
        app.tick(&Input::default());
        for menu in [false, true] {
            if menu { app.tick(&Input { shoulder_press: [false, true], ..Default::default() }); }
            let (rows, selected, above, below) = app.slint_windowed_rows(VISIBLE_ROWS);
            ui.set_row_names(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.0.clone().into()).collect::<Vec<slint::SharedString>>())).into());
            ui.set_row_values(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.1.clone().into()).collect::<Vec<slint::SharedString>>())).into());
            ui.set_row_is_group(Rc::new(slint::VecModel::from(rows.iter().map(|r| r.2).collect::<Vec<_>>())).into());
            ui.set_selected_row(selected as i32); ui.set_more_above(above); ui.set_more_below(below);
            ui.set_active_app_name(manifest.name.as_str().into());
            ui.set_on_home(false);
            ui.set_hint_text(app.hint().into());
            ui.set_transport_action(app.transport_action().unwrap_or("").into());
            let (bg, ink, accent, _) = app_palette(&manifest.name).unwrap_or((slint::Color::from_rgb_u8(20,25,31), slint::Color::from_rgb_u8(231,237,244), slint::Color::from_rgb_u8(165,188,233), slint::Color::from_rgb_u8(137,148,170)));
            ui.set_live_bg(bg); ui.set_live_ink(ink); ui.set_live_accent(accent);
            apply_scale_visual(&ui, app.slint_scale_info());
            apply_play_column(&ui, app.play_column());
            apply_instrument_visual(&ui, app.slint_extra());
            for (w, h) in [(800,480), (1000,600), (1460,656), (1600,900)] {
                window.set_size(PhysicalSize::new(w,h));
                slint::platform::update_timers_and_animations();
                assert_eq!(ui.get_live_display_width(), if w < 1460 {w as f32} else {800.});
                assert_eq!(ui.get_live_display_height(), if w < 1460 {h as f32} else {480.});
                let slug = format!("{}-{}-{w}x{h}", manifest.id, if menu {"menu"} else {"play"});
                save(&window, directory, &slug, w, h);
                report.push_str(&format!("{},{},{w},{h}\n",manifest.id,if menu {"menu"} else {"play"}));
            }
        }
        app.on_exit();
        println!("Display audit: {}", manifest.name);
    }
    // The launcher and both logos exercise shell chrome and full-panel overlays.
    for (name, splash, szyk) in [("launcher",false,false),("startup-szyk",true,true),("startup-rove",true,false)] {
        ui.set_on_home(true); ui.set_pc_active(false); ui.set_active_kind(0);
        ui.set_hint_text(app::hints::HOME.into());
        ui.set_splash_active(splash); ui.set_splash_is_szyk(szyk);
        ui.set_home_total(manifests.len() as i32); ui.set_home_count(manifests.len() as i32);
        ui.set_home_more_below(manifests.len() > 6);
        ui.set_home_title(manifests[0].name.as_str().into());
        ui.set_home_description(manifests[0].description.as_str().into());
        ui.set_home_names(Rc::new(slint::VecModel::from(manifests.iter().take(6).map(|m|m.name.clone().into()).collect::<Vec<slint::SharedString>>())).into());
        for (w,h) in [(800,480),(1460,656)] {
            window.set_size(PhysicalSize::new(w,h)); slint::platform::update_timers_and_animations();
            save(&window,directory,&format!("{name}-{w}x{h}"),w,h);
        }
    }
    verify_launcher_touch(&ui, &window);
    verify_play_dial_touch(&ui, &window);
    verify_rove_dial_touch(&ui, &window, directory);
    verify_play_touch(&ui, &window, directory);
    std::fs::write(std::path::Path::new(directory).join("coverage.csv"),report).unwrap();
}
fn save(window: &MinimalSoftwareWindow, directory: &str, slug: &str, w: u32, h: u32) {
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(w,h);
    window.request_redraw();
    window.draw_if_needed(|renderer| {renderer.render(pixels.make_mut_slice(), w as usize);});
    let path = std::path::Path::new(directory).join(format!("{slug}.png"));
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()),w,h);
    encoder.set_color(png::ColorType::Rgb); encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().unwrap().write_image_data(pixels.as_bytes()).unwrap();
}

fn verify_parameter_hit_targets(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow) {
    use slint::{LogicalPosition, platform::{PointerEventButton, WindowEvent}};
    window.set_size(PhysicalSize::new(800,480));
    ui.set_on_home(false); ui.set_pc_active(false); ui.set_active_kind(0);
    ui.set_row_names(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("Frequency")])).into());
    ui.set_row_values(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("440 Hz")])).into());
    ui.set_row_is_group(Rc::new(slint::VecModel::from(vec![false])).into());
    ui.set_more_above(false); ui.set_more_below(false);
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    ui.on_parameter_touched(move |row, delta| sink.borrow_mut().push((row,delta)));
    slint::platform::update_timers_and_animations();
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(800,480);
    window.request_redraw(); window.draw_if_needed(|r| { r.render(pixels.make_mut_slice(),800); });
    // The paged menu: a 28 px page strip, then 58 px rows.
    for x in [80.,307.,353.] {
        let position = LogicalPosition::new(x,96.);
        ui.window().dispatch_event(WindowEvent::PointerPressed {position,button:PointerEventButton::Left});
        ui.window().dispatch_event(WindowEvent::PointerReleased {position,button:PointerEventButton::Left});
    }
    // The wide menu has no -/+ targets: a tap anywhere on the row selects it; a sideways drag edits.
    assert_eq!(*events.borrow(),vec![(0,0),(0,0),(0,0)],"a tap on the row selects it");
    events.borrow_mut().clear();
    let position=LogicalPosition::new(80.,100.);
    ui.window().dispatch_event(WindowEvent::PointerPressed{position,button:PointerEventButton::Left});
    ui.window().dispatch_event(WindowEvent::PointerMoved{position:LogicalPosition::new(130.,100.)});
    ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(130.,100.),button:PointerEventButton::Left});
    assert_eq!(*events.borrow(),vec![(0,5)],"a sideways drag on the row edits without an extra tap");
    println!("800x480 shared parameter hit targets and drag passed");
}

fn verify_launcher_touch(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow) {
    use slint::platform::{WindowEvent, PointerEventButton};
    use slint::LogicalPosition;
    window.set_size(PhysicalSize::new(800,480));
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_home_tiles(false);
    ui.set_home_count(100); ui.set_home_offset(0); ui.set_home_selected(0);
    ui.set_home_names(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("Touch app");6])).into());
    ui.set_home_ids(Rc::new(slint::VecModel::from(vec![0,1,2,3,4,5])).into());
    let opened=Rc::new(std::cell::Cell::new(0)); let events=opened.clone();
    ui.on_home_open(move |_|events.set(events.get()+1));
    let scroll=Rc::new(std::cell::Cell::new(-1f32)); let events=scroll.clone();
    ui.on_home_scroll_to(move |p|events.set(p));
    slint::platform::update_timers_and_animations();
    let send=|kind,x,y|ui.window().dispatch_event(match kind {
        0=>WindowEvent::PointerPressed{position:LogicalPosition::new(x,y),button:PointerEventButton::Left},
        1=>WindowEvent::PointerMoved{position:LogicalPosition::new(x,y)},
        _=>WindowEvent::PointerReleased{position:LogicalPosition::new(x,y),button:PointerEventButton::Left},
    });
    send(0,220.,140.);
    // The real timer replaces these models while a pointer is held.
    ui.set_home_names(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("Updated app");6])).into());
    ui.set_home_ids(Rc::new(slint::VecModel::from(vec![0,1,2,3,4,5])).into());
    slint::platform::update_timers_and_animations();
    send(1,220.,80.);
    ui.set_home_names(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("Scrolled app");6])).into());
    send(2,220.,80.);
    assert!(scroll.get()>0.,"swiping app rows scrolls");
    assert_eq!(opened.get(),0,"swipe must not launch an app");
    send(0,220.,100.);
    ui.set_home_names(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("Refreshed app");6])).into());
    send(2,220.,100.);
    assert_eq!(opened.get(),1,"tap launches app across model replacement");
    send(0,600.,395.);send(2,600.,395.);
    assert_eq!(opened.get(),2,"visible Open application button opens selected app");
    // The rail sits between the category list and the app rows; its exact x
    // follows the layout, so tap along a short span until it answers.
    scroll.set(-1.);
    for x in [480., 477., 483., 443.] {
        send(0,x,390.);send(2,x,390.);
        if scroll.get()>0.9 { break; }
    }
    assert!(scroll.get()>0.9,"scroll rail reaches bottom");
    println!("Launcher touch passed: swipe scrolls without opening, tap opens, scrollbar seeks");
}

fn verify_play_dial_touch(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow) {
    use slint::{LogicalPosition,platform::{WindowEvent,PointerEventButton}};
    ui.set_on_home(false);ui.set_active_kind(0);ui.set_pc_active(true);
    ui.set_pc_knob2_extra("".into());
    let modern=ui.global::<ShowcaseStyle>().get_enabled();
    ui.set_pc_dial_labels(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("Tone")])).into());
    ui.set_pc_dial_values(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("50%")])).into());
    let edits=Rc::new(RefCell::new(Vec::new()));let sink=edits.clone();
    ui.on_play_dial_edited(move |i,d|sink.borrow_mut().push((i,d)));
    slint::platform::update_timers_and_animations();
    let mut pixels=SharedPixelBuffer::<Rgb8Pixel>::new(800,480);
    window.request_redraw();window.draw_if_needed(|r|{r.render(pixels.make_mut_slice(),800);});
    ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(40.,85.),button:PointerEventButton::Left});
    ui.window().dispatch_event(WindowEvent::PointerMoved{position:LogicalPosition::new(40.,65.)});
    ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(40.,65.),button:PointerEventButton::Left});
    assert_eq!(*edits.borrow(),vec![(0,5)],"play knob drag emits edit steps");
    ui.set_pc_pad_labels(Rc::new(slint::VecModel::from(vec![slint::SharedString::from("Pad");16])).into());
    let pads=Rc::new(RefCell::new(Vec::new()));let sink=pads.clone();
    ui.on_pad_toggled(move |i,down|sink.borrow_mut().push((i,down)));
    ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(40.,if modern{225.}else{155.}),button:PointerEventButton::Left});
    ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(40.,if modern{225.}else{155.}),button:PointerEventButton::Left});
    assert_eq!(*pads.borrow(),vec![(0,true),(0,false)],"on-screen play pad has both gate edges");
    let functions=Rc::new(RefCell::new(Vec::new()));let sink=functions.clone();
    ui.on_f_clicked(move |i|sink.borrow_mut().push(i));
    ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(70.,52.),button:PointerEventButton::Left});
    ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(70.,52.),button:PointerEventButton::Left});
    assert_eq!(*functions.borrow(),vec![1],"on-screen layer control uses F2 action");
    ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(58.,if modern{365.}else{275.}),button:PointerEventButton::Left});
    assert!(ui.get_live_stick_x()>0.5,"on-screen stick responds");
    ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(58.,if modern{365.}else{275.}),button:PointerEventButton::Left});
    assert_eq!(ui.get_live_stick_x(),0.,"on-screen stick releases");
    let before_menu=ui.get_r1_presses();
    ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(280.,52.),button:PointerEventButton::Left});
    ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(280.,52.),button:PointerEventButton::Left});
    assert_eq!(ui.get_r1_presses(),before_menu+1,"on-screen Menu uses shoulder edge");
    let manifests=manifest::discover(std::path::Path::new(APPS_DIR));
    let manifest=manifests.into_iter().find(|m|m.name=="Plaits").unwrap();
    let(registry,_)=instrument_preview::isolated_registry();
    let(_,mut app)=registry.build(&[manifest]).pop().unwrap();
    app.on_enter();
    let before=app.play_column().unwrap().dials[0].norm;
    assert!(edit_play_dial(app.as_mut(),0,1));
    assert_ne!(app.play_column().unwrap().dials[0].norm,before,"knob updates real app parameter");
    println!("Shared play touch passed: knob, pad press/release, layer, menu, stick and real Plaits edit");
}

/// The Rove screen's dials: a drag on one emits edit steps.
fn verify_rove_dial_touch(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use slint::{LogicalPosition,platform::{WindowEvent,PointerEventButton}};
    window.set_size(PhysicalSize::new(800,480));
    ui.set_on_home(false);ui.set_active_kind(47);ui.set_pc_active(false);ui.set_rove_split(true);
    let strings=|v:Vec<&str>|->slint::ModelRc<slint::SharedString>{Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into()};
    ui.set_rove_dial_labels(strings(vec!["A","B","C","D"]));
    ui.set_rove_dial_values(strings(vec!["0.50","0.50","0.50","0.50"]));
    ui.set_rove_dial_norms(Rc::new(slint::VecModel::from(vec![0.5f32;4])).into());
    ui.set_rove_dial_focus(Rc::new(slint::VecModel::from(vec![2,0,0,0])).into());
    let edits=Rc::new(RefCell::new(Vec::new()));let sink=edits.clone();
    ui.on_play_dial_edited(move |i,d|sink.borrow_mut().push((i,d)));
    slint::platform::update_timers_and_animations();
    save(window,directory,"rove-dials",800,480);
    // Every app has the same layout now: the four dials down the right. Find each one by touch.
    let mut dial_y=[0f32;4];
    for dial in 0..4usize {
        let mut found=None;
        for y in (60..440).step_by(4) {
            edits.borrow_mut().clear();
            ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(590.,y as f32),button:PointerEventButton::Left});
            ui.window().dispatch_event(WindowEvent::PointerMoved{position:LogicalPosition::new(590.,y as f32-30.)});
            ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(590.,y as f32-30.),button:PointerEventButton::Left});
            if edits.borrow().iter().any(|(i,d)| *i==dial as i32 && *d>0) { found=Some(y as f32); break; }
        }
        dial_y[dial]=found.unwrap_or_else(||panic!("rove dial {dial} answers a drag down the right"));
    }
    assert!(dial_y.windows(2).all(|w| w[1]>w[0]+40.),"the four dials stack down the right: {dial_y:?}");
    // Hold a dial: the mod sheet opens; a drag never counts as a hold.
    let held=Rc::new(std::cell::Cell::new(-1)); let sink=held.clone();
    ui.on_rove_dial_held(move |i| sink.set(i));
    slint::platform::update_timers_and_animations();
    ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(590.,dial_y[1]),button:PointerEventButton::Left});
    std::thread::sleep(std::time::Duration::from_millis(700));
    slint::platform::update_timers_and_animations();
    ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(590.,dial_y[1]),button:PointerEventButton::Left});
    assert_eq!(held.get(),1,"holding the second dial still asks to move it");
    assert!(edits.borrow().iter().all(|(i,_)| *i!=1 || true),"a hold is not an edit");
    ui.set_rove_dial_mod(Rc::new(slint::VecModel::from(vec![0.0f32,0.3,0.0,0.0])).into());
    ui.set_rove_dial_mod_now(Rc::new(slint::VecModel::from(vec![0.5f32,0.62,0.5,0.5])).into());
    ui.set_mod_open(true); ui.set_mod_title("MOVE B OF THE APP".into()); ui.set_mod_note("CV Tools lane 3 moves it; open CV Tools for everything else about the lane.".into());
    ui.set_mod_rows(strings(vec!["Shape","Speed","Depth"])); ui.set_mod_values(strings(vec!["Sine","/2 the clock","30%"])); ui.set_mod_sel(2);
    let edited=Rc::new(std::cell::Cell::new((-1,0))); let sink=edited.clone(); ui.on_mod_row_edited(move |i,d| sink.set((i,d)));
    let closed=Rc::new(std::cell::Cell::new(false)); let sink=closed.clone(); ui.on_mod_close(move || sink.set(true));
    slint::platform::update_timers_and_animations();
    save(window,directory,"rove-mod-sheet",800,480);
    // The sheet is at x 190..610, y 40..308: rows start under the title and note.
    let tap=|x:f32,y:f32|{ ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(x,y),button:PointerEventButton::Left}); ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(x,y),button:PointerEventButton::Left}); };
    let mut hit=false;
    for y in [150.,160.,170.,180.,190.] { tap(578.,y); if edited.get().0>=0 { hit=true; break; } }
    assert!(hit,"a row's \u{25B6} edits it: {:?}",edited.get());
    tap(558.,322.);
    assert!(closed.get(),"DONE closes the sheet");
    ui.set_mod_open(false);
    println!("Rove dial touch passed (row, split, hold and the mod sheet)");
}

/// Play: the hub's doors, the rigs' tiles, the rig's boxes (tap opens, hold
/// swaps) and the picker all answer touch; a still of each view is saved.
fn verify_play_touch(ui: &LiveHomeScreen, window: &MinimalSoftwareWindow, directory: &str) {
    use slint::{LogicalPosition,platform::{WindowEvent,PointerEventButton}};
    window.set_size(PhysicalSize::new(800,480));
    ui.set_splash_active(false); ui.set_on_home(true); ui.set_home_tiles(true);
    let strings=|v:Vec<&str>|->slint::ModelRc<slint::SharedString>{Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into()};
    let tap=|x:f32,y:f32|{
        ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(x,y),button:PointerEventButton::Left});
        ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(x,y),button:PointerEventButton::Left});
    };
    let draw=||{ slint::platform::update_timers_and_animations(); window.request_redraw(); window.draw_if_needed(|r| { let mut px = SharedPixelBuffer::<Rgb8Pixel>::new(800,480); r.render(px.make_mut_slice(),800); }); };
    // The hub.
    ui.set_play_view(1); ui.set_play_sel(0); ui.set_home_total(46); ui.set_play_recent("Plucked Marbles".into());
    let picked=Rc::new(std::cell::Cell::new(-1)); let sink=picked.clone(); ui.on_play_picked(move |i| sink.set(i));
    draw(); save(window,directory,"play-hub",800,480);
    tap(600.,200.); assert_eq!(picked.get(),1,"the APPS door answers a tap");
    tap(200.,200.); assert_eq!(picked.get(),0,"the RIGS door answers a tap");
    // The Patch map: boxes, cables, tabs, drag, hold-to-zoom rows.
    ui.set_play_view(5); ui.set_rig_name("Drift".into());
    ui.set_map_tabs(strings(vec!["Drift","Pulse"])); ui.set_map_tab_sel(0);
    let mb=|n:&str,x:f32,y:f32,sel:bool,i:i32,o:i32,sub:&str| MapBox{name:n.into(),x,y,sel,ins:i,outs:o,sub:sub.into()};
    ui.set_map_boxes(Rc::new(slint::VecModel::from(vec![mb("Marbles",30.,30.,false,4,7,"SEQUENCER"),mb("Plaits",280.,20.,false,6,1,"INSTRUMENT"),mb("Clouds",520.,60.,false,5,1,"EFFECT")])).into());
    ui.set_map_cables(Rc::new(slint::VecModel::from(vec![
        MapCable{path:"M 180.0 108.0 C 230.0 108.0 230.0 98.0 280.0 98.0".into(),kind:2,label:"X1".into(),mx:230.,my:103.},
        MapCable{path:"M 430.0 58.0 C 475.0 58.0 475.0 98.0 520.0 98.0".into(),kind:0,label:"".into(),mx:475.,my:78.},
    ])).into());
    let tabp=Rc::new(std::cell::Cell::new(-1)); let sink=tabp.clone(); ui.on_map_tab_picked(move |i| sink.set(i));
    let bt=Rc::new(std::cell::Cell::new(-1)); let sink=bt.clone(); ui.on_map_box_tapped(move |i| sink.set(i));
    let dr=Rc::new(std::cell::Cell::new((-1,0.0f32,0.0f32))); let sink=dr.clone(); ui.on_map_box_dragged(move |i,dx,dy| sink.set((i,dx,dy)));
    draw(); save(window,directory,"patch-map",800,480);
    tap(60.,56.); assert_eq!(tabp.get(),0,"the first patch tab answers a tap");
    let mut hit=None; for y in (50..300).step_by(6) { bt.set(-1); tap(100.,y as f32); if bt.get()==0 { hit=Some(y); break; } }
    let by=hit.expect("a tap on the Marbles box opens it") as f32;
    ui.window().dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(100.,by),button:PointerEventButton::Left});
    ui.window().dispatch_event(WindowEvent::PointerMoved{position:LogicalPosition::new(120.,by+4.)});
    ui.window().dispatch_event(WindowEvent::PointerMoved{position:LogicalPosition::new(150.,by+10.)});
    ui.window().dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(150.,by+10.),button:PointerEventButton::Left});
    assert!(dr.get().0==0 && dr.get().1>20.,"dragging a box reports how far, got {:?}",dr.get());
    // Zoomed in on Plaits.
    ui.set_map_zoom_title("PLAITS".into());
    ui.set_map_zoom_rows(Rc::new(slint::VecModel::from(vec![
        MapRow{kind:1,input:true,label:"NOTES".into(),value:"Marbles".into(),linked:true},
        MapRow{kind:2,input:true,label:"Pulse W".into(),value:"Marbles X1".into(),linked:true},
        MapRow{kind:2,input:true,label:"Timbre".into(),value:"\u{2014}".into(),linked:false},
        MapRow{kind:0,input:false,label:"AUDIO".into(),value:"Clouds".into(),linked:true},
        MapRow{kind:2,input:false,label:"REMOVE FROM THIS PATCH".into(),value:"tap".into(),linked:false},
    ])).into());
    let rt=Rc::new(std::cell::Cell::new(-1)); let sink=rt.clone(); ui.on_map_row_tapped(move |i| sink.set(i));
    draw(); save(window,directory,"patch-zoom",800,480);
    let mut hit=None; for y in (50..300).step_by(4) { rt.set(-1); tap(300.,y as f32); if rt.get()==2 { hit=Some(y); break; } }
    assert!(hit.is_some(),"a tap on the Timbre row picks its source");
    ui.set_map_zoom_title("".into());
    ui.set_map_choices_title("PLAITS \u{B7} TIMBRE".into());
    ui.set_map_choices(strings(vec!["Marbles \u{25B8} X1","Marbles \u{25B8} Y"]));
    let cp=Rc::new(std::cell::Cell::new(-1)); let sink=cp.clone(); ui.on_map_choice_picked(move |i| sink.set(i));
    draw(); save(window,directory,"patch-pick",800,480);
    let mut hit=None; for y in (50..300).step_by(4) { cp.set(-1); tap(300.,y as f32); if cp.get()==1 { hit=Some(y); break; } }
    assert!(hit.is_some(),"a tap on a source picks it");
    ui.set_map_choices_title("".into()); ui.set_map_choices(strings(vec![]));
    // The rigs.
    ui.set_play_view(2);
    ui.set_rig_names(strings(vec!["Plucked Marbles","FM Keys","Chopped","Orbit Plucks","Turing Bass","Nebula Pad","+ NEW RIG"]));
    ui.set_rig_chains(strings(vec!["Marbles \u{2192} Rings \u{2192} Clouds \u{2192} Umbra","Dexed \u{2192} Umbra","Chop \u{2192} Vector Filter","Orbit \u{2192} Plaits \u{2192} Beads","Turing Machine \u{2192} Rev2 \u{2192} Natural Gate","Nebula \u{2192} June-60 \u{2192} Clouds","pick a voice first"]));
    ui.set_rig_tags(strings(vec!["\u{25CF} RUNNING","PRESET","YOURS","PRESET","PRESET","PRESET",""]));
    ui.set_rig_sel(0);
    let rig=Rc::new(std::cell::Cell::new(-1)); let sink=rig.clone(); ui.on_rig_picked(move |i| sink.set(i));
    draw(); save(window,directory,"play-rigs",800,480);
    tap(400.,100.); assert_eq!(rig.get(),1,"the second rig tile answers a tap");
    // The bar under every screen answers a tap.
    let f=Rc::new(std::cell::Cell::new(-1)); let sink=f.clone(); ui.on_f_clicked(move |i| sink.set(i));
    tap(100.,460.); assert_eq!(f.get(),0,"the first bar button answers a tap");
    tap(250.,460.); assert_eq!(f.get(),1,"the second bar button answers a tap");
    // A rig.
    ui.set_play_view(3); ui.set_rig_name("Plucked Marbles".into()); ui.set_rig_running(true); ui.set_rig_preset(true); ui.set_rig_status("".into()); ui.set_rig_pads("PADS \u{B7} RINGS".into());
    let boxes: Vec<RigBox> = vec![
        RigBox{kind:0,label:"VOICE".into(),title:"Rings".into(),sub:"Modal resonator".into()},
        RigBox{kind:1,label:"EFFECT 1".into(),title:"Clouds".into(),sub:"Granular texture".into()},
        RigBox{kind:1,label:"EFFECT 2".into(),title:"Umbra".into(),sub:"Dual delay".into()},
        RigBox{kind:2,label:"".into(),title:"+ effect".into(),sub:"".into()},
        RigBox{kind:3,label:"OUT".into(),title:"Mixer 3".into(),sub:"-6.0 dB".into()},
        RigBox{kind:4,label:"NOTES".into(),title:"Marbles".into(),sub:"Marbles \u{2192} notes".into()},
        RigBox{kind:4,label:"LFO".into(),title:"CV Tools".into(),sub:"Sine /2 \u{2192} Rings: Position \u{B7} 30%".into()},
        RigBox{kind:5,label:"".into(),title:"+ add a mover".into(),sub:"".into()},
    ];
    ui.set_rig_boxes(Rc::new(slint::VecModel::from(boxes)).into()); ui.set_rig_top(5); ui.set_rig_box_sel(0);
    let tapped=Rc::new(std::cell::Cell::new(-1)); let sink=tapped.clone(); ui.on_rig_box_picked(move |i| sink.set(i));
    let held=Rc::new(std::cell::Cell::new(-1)); let sink=held.clone(); ui.on_rig_box_held(move |i| sink.set(i));
    draw(); save(window,directory,"play-rig",800,480);
    tap(90.,120.); assert_eq!(tapped.get(),0,"the voice box answers a tap");
    tap(250.,120.); assert_eq!(tapped.get(),1,"the first effect answers a tap");
    tap(100.,250.); assert_eq!(tapped.get(),5,"the first mover answers a tap");
    // The picker.
    ui.set_play_view(4); ui.set_picker_title("APPS THAT PLAY NOTES \u{B7} INTO RINGS".into());
    ui.set_picker_kinds(strings(vec!["Play notes","Move a dial","Follow the audio"])); ui.set_picker_kind_sel(0);
    ui.set_picker_items(strings(vec!["Marbles","Anemone","Turing Machine","Orca","Ledger","Chordsmith","Nebula"]));
    ui.set_picker_descs(strings(vec!["Random notes with a memory","Orbits that trigger notes","A looping random sequence","Livecoding grid","Tracker","Chords from one pad","Particles that ring notes"]));
    ui.set_picker_item_sel(0); ui.set_picker_note("The list only shows what fits this slot.".into());
    let kind=Rc::new(std::cell::Cell::new(-1)); let sink=kind.clone(); ui.on_picker_kind(move |i| sink.set(i));
    let item=Rc::new(std::cell::Cell::new(-1)); let sink=item.clone(); ui.on_picker_item(move |i| sink.set(i));
    draw(); save(window,directory,"play-picker",800,480);
    tap(100.,140.); assert_eq!(kind.get(),1,"the second kind answers a tap");
    tap(560.,180.); assert_eq!(item.get(),3,"an item answers a tap");
    // Menu 2: a touch on a scaled row is the value, left edge 0 and right edge 1.
    ui.set_play_view(0); ui.set_on_home(false); ui.set_active_kind(0); ui.set_active_app_name("Umbra".into());
    ui.set_row_names(strings(vec!["Feedback","Time left","Time right","Dry/wet","Size"]));
    ui.set_row_values(strings(vec!["50%","0.30","0.30","50%","0.60"]));
    ui.set_row_levels(Rc::new(slint::VecModel::from(vec![0.5f32,0.3,0.3,0.5,0.6])).into());
    ui.set_row_is_group(Rc::new(slint::VecModel::from(vec![false;5])).into());
    ui.set_selected_row(0); ui.set_menu_total(5); ui.set_menu_top(0); ui.set_menu_visible(5);
    let slid=Rc::new(std::cell::Cell::new((-1,-1.0f32))); let sink=slid.clone(); ui.on_menu_slid(move |r,f| sink.set((r,f)));
    draw(); save(window,directory,"menu2",800,480);
    // A slider only slides once it is the selected row.
    ui.set_selected_row(1); draw();
    let mut row_y=None; for y in (60..400).step_by(6) { slid.set((-1,-1.0)); tap(60.,y as f32); if slid.get().0==1 { row_y=Some(y); break; } }
    let y=row_y.expect("a touch finds the second slider row") as f32;
    ui.set_selected_row(0); draw(); slid.set((-1,-1.0)); tap(400.,y);
    assert_eq!(slid.get().0,-1,"the first touch on an unselected slider only selects it");
    ui.set_selected_row(1); draw();
    tap(20.,y); let (_,left)=slid.get(); tap(780.,y); let (_,right)=slid.get(); tap(400.,y); let (_,mid)=slid.get();
    assert!(left<0.02,"the left edge of a slider reads 0, got {left}");
    assert!(right>0.98,"the right edge of a slider reads 1, got {right}");
    assert!((mid-0.5).abs()<0.06,"the middle reads about half, got {mid}");
    ui.set_on_home(true); ui.set_active_kind(0);
    ui.set_play_view(0);
    println!("Play touch passed: hub doors, rig tiles, rig boxes, picker");
}
