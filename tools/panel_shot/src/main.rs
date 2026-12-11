use slint::{ComponentHandle, ModelRc, VecModel, SharedString, Model};
use std::rc::Rc;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
slint::include_modules!();
struct P(Rc<MinimalSoftwareWindow>);
impl slint::platform::Platform for P {
    fn create_window_adapter(&self)->Result<Rc<dyn slint::platform::WindowAdapter>,slint::PlatformError>{Ok(self.0.clone())}
}
fn main(){
    let args:Vec<String>=std::env::args().collect();
    let (w,h)=(args[2].parse::<u32>().unwrap(),args[3].parse::<u32>().unwrap());
    let portrait=args.get(4).map(|s|s=="p").unwrap_or(false);
    let bank:f32=args.get(5).and_then(|s|s.parse().ok()).unwrap_or(0.0);
    let win=MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(P(win.clone()))).unwrap();
    let ui=Wrap::new().unwrap();
    win.set_size(slint::PhysicalSize::new(w,h));
    ui.window().set_size(slint::LogicalSize::new(w as f32,h as f32));
    let mut state=vec![SharedString::new();122];
    let names=["Midnight Drive - Extended","Solar Flare","","Low Tide"];
    for d in 0..4{ let b=d*14;
        state[b]=names[d].into(); state[b+1]=(if d==0||d==1 {"ON"} else {"OFF"}).into();
        state[b+3]=format!("{}:{:02} / 6:12",1+d,17+d*9).into(); state[b+9]="IN".into(); state[b+12]="grid locked".into(); state[b+13]=(if d%2==0{"A"}else{"B"}).into();
        state[116+d]=["SYNC","","MASTER","" ][d].into();
    }
    state[2*14]="No track".into();
    state[121]="Ready".into();
    let mut values=vec![0.0f32;122];
    values[56]=bank_sel(args.get(6));
    values[89]=bank; values[57]=0.5; values[58]=0.8; values[61]=2.0;
    for d in 0..4{ let b=d*14; values[b+2]=[0.42,0.18,0.0,0.77][d]; values[b+4]=0.85; values[b+5]=0.5+0.1*d as f32; for j in 6..=8{values[b+j]=0.7;}
        values[100+d*4]=[124.0,128.0,0.0,122.5][d]; values[103+d*4]=if d==2{0.0}else{1.0}; }
    for i in 72..100{values[i]=0.4;}
    for d in 0..4{ values[100+d*4]=[124.0,128.0,0.0,122.5][d]; values[103+d*4]=if d==2{0.0}else{1.0}; }
    let mut wave=vec![0.0f32;1280];
    for d in 0..4{ if d==2{continue;} for i in 0..64{
        let t=i as f32/64.0;
        wave[d*320+i]=(0.3+0.6*((t*9.0+d as f32).sin().abs())*(0.5+0.5*(t*3.0).cos())).clamp(0.0,1.0);
        let beat=(i%8==0) as u8 as f32;
        let e=((i as f32*0.7+d as f32).sin()*0.5+0.5).powf(1.5);
        wave[d*320+64+i*4]=(0.35+0.6*e).min(1.0);
        wave[d*320+64+i*4+1]=(0.2+0.5*((i as f32*0.4).cos()*0.5+0.5)).min(1.0);
        wave[d*320+64+i*4+2]=(0.1+0.45*((i as f32*1.3+d as f32).sin()*0.5+0.5)).min(1.0);
        wave[d*320+64+i*4+3]=beat; } }
    values[89]=bank;
    let cues=(0..32).map(|i| i%8<(2+(i/8)) && i/8!=2).collect::<Vec<bool>>();
    ui.set_state(ModelRc::from(Rc::new(VecModel::from(state))));
    ui.set_values(ModelRc::from(Rc::new(VecModel::from(values))));
    ui.set_waveform(ModelRc::from(Rc::new(VecModel::from(wave))));
    ui.set_cues(ModelRc::from(Rc::new(VecModel::from(cues))));
    ui.set_portrait(portrait);
    ui.show().unwrap();
    slint::platform::update_timers_and_animations();
    let mut buf=vec![Rgb565Pixel(0);(w*h) as usize];
    win.draw_if_needed(|r|{ r.render(&mut buf,w as usize); });
    let mut rgb=Vec::with_capacity((w*h*3) as usize);
    for p in &buf{ rgb.push((p.0>>11) as u8*8); rgb.push(((p.0>>5)&63) as u8*4); rgb.push((p.0&31) as u8*8);}
    let f=std::fs::File::create(&args[1]).unwrap();
    let mut e=png::Encoder::new(f,w,h); e.set_color(png::ColorType::Rgb); e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&rgb).unwrap();
    let _=Model::row_count(&ui.get_state());
}
fn bank_sel(a:Option<&String>)->f32{ a.and_then(|s|s.parse().ok()).unwrap_or(0.0) }
