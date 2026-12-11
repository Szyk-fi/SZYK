// Renders the Liquid Light panel to a PNG with the software renderer (cloud box friendly).
// The preview is a synthetic test pattern; the real picture comes from the projector.
use slint::{ComponentHandle, ModelRc, VecModel, SharedString};
use std::rc::Rc;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
slint::include_modules!();
struct P(Rc<MinimalSoftwareWindow>);
impl slint::platform::Platform for P {
    fn create_window_adapter(&self)->Result<Rc<dyn slint::platform::WindowAdapter>,slint::PlatformError>{Ok(self.0.clone())}
}
fn main(){
    let a:Vec<String>=std::env::args().collect();
    // out.png  physical-w  physical-h  w|p  bank  [tool-open: 1]
    let (w,h)=(a[2].parse::<u32>().unwrap(),a[3].parse::<u32>().unwrap());
    let portrait=a.get(4).map(|s|s=="p").unwrap_or(false);
    let bank:f32=a.get(5).and_then(|s|s.parse().ok()).unwrap_or(0.0);
    let scale=2.0f32;
    let win=MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(P(win.clone()))).unwrap();
    let ui=Wrap::new().unwrap();
    win.set_size(slint::PhysicalSize::new(w,h));
    ui.window().dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged{scale_factor:scale});
    let mut state=vec![SharedString::new();109];
    for i in 0..109{state[i]="50%".into();}
    state[0]="Live projector — image received".into();state[9]="OFF".into();state[10]="OFF".into();
    state[39]="BURNT SIENNA".into();state[49]="OIL DYE".into();state[50]="MOLTEN COPPER".into();state[55]="A".into();state[56]="OVERLAP".into();state[70]="ORIGINAL".into();state[82]="OFF".into();state[83]="1".into();state[8]="ROUND".into();
    let mut values=vec![0.0f32;148];
    values[0]=188.;values[1]=81.;values[2]=35.;
    for i in 3..146{values[i]=45.0+((i*37)%50) as f32;}
    values[146]=bank;values[147]=1.0;
    // test pattern: dark field with warm swirls
    let (iw,ih)=(320u32,180u32);
    let mut buf=slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(iw,ih);
    for (i,px) in buf.make_mut_slice().iter_mut().enumerate(){
        let x=(i as u32%iw) as f32/iw as f32-0.5;let y=(i as u32/iw) as f32/ih as f32-0.5;
        let r=(x*x*3.2+y*y*3.2).sqrt();let t=(r*18.0+(y.atan2(x))*3.0).sin()*0.5+0.5;
        let v=((1.0-r*1.6).clamp(0.0,1.0)*t).powf(1.6);
        *px=slint::Rgba8Pixel{r:(v*240.) as u8,g:(v*120.) as u8,b:(v*50.+ (1.0-r)*10.) as u8,a:255};
    }
    ui.set_state(ModelRc::from(Rc::new(VecModel::from(state))));
    ui.set_values(ModelRc::from(Rc::new(VecModel::from(values))));
    ui.set_preview(slint::Image::from_rgba8(buf));
    ui.set_portrait(portrait);
    ui.set_rotation_available(true);
    ui.show().unwrap();
    if std::env::var("OPEN").is_ok(){ui.set_sheet_open(true);}
    if std::env::var("HIDE").is_ok(){ui.set_ui_hidden(true);}
    slint::platform::update_timers_and_animations();
    let mut fb=vec![Rgb565Pixel(0);(w*h) as usize];
    win.draw_if_needed(|r|{ r.render(&mut fb,w as usize); });
    let mut rgb=Vec::with_capacity((w*h*3) as usize);
    for p in &fb{ rgb.push((p.0>>11) as u8*8); rgb.push(((p.0>>5)&63) as u8*4); rgb.push((p.0&31) as u8*8);}
    let f=std::fs::File::create(&a[1]).unwrap();
    let mut e=png::Encoder::new(f,w,h); e.set_color(png::ColorType::Rgb); e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&rgb).unwrap();
}
