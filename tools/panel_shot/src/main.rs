use slint::{ComponentHandle, ModelRc, VecModel, SharedString, Model};
use std::rc::Rc;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
slint::include_modules!();
#[allow(dead_code)]
#[path="../../../src/apps/dj/wave_render.rs"]
mod wave_render;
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
    let mut state=vec![SharedString::new();250];
    let names=["Midnight Drive - Extended","Solar Flare","","Low Tide"];
    for d in 0..4{ let b=d*14;
        state[b]=names[d].into(); state[b+1]=(if d==0||d==1 {"ON"} else {"OFF"}).into();
        state[b+3]=format!("{}:{:02} / 6:12",1+d,17+d*9).into(); state[b+9]="IN".into(); state[b+12]="grid locked".into(); state[b+13]=(if d%2==0{"A"}else{"B"}).into();
        state[116+d]=["SYNC","","MASTER","" ][d].into();
    }
    state[2*14]="No track".into();
    state[121]="Ready".into();
    // Library rows (state[122..]): sort, filter, summary, reference, then 8 x (label, bpm, key, match)
    state[122]="MATCH".into(); state[123]="ALL".into(); state[124]="214 of 214 tracks · analysing 9".into(); state[125]="Midnight Drive · 124 BPM · 8A".into();
    let lib=[("Nova – Midnight Drive","124","8A",1.0),("Nova – Solar Flare","128","8A",0.93),("Kite – Afterglow","123","9A",0.88),("Aqua – Low Tide","124","8B",0.86),("Mira – Night Signal","126","7A",0.80),("Vega – Static Bloom","122","9A",0.78),("Orion – Long Way Home","131","8A",0.62),("Pale – Quiet Hours","90","3B",0.0),("Rue – Glasshouse","125","8B",0.55),("Ivo – Tidal","120","10A",0.5),("Sable – Lowlight","127","7B",0.41),("Echo Park – Run","132","12A",0.3),("Tarn – Weightless","118","5A",0.2),("Oda – Slow Burn","96","2A",0.1)];
    for (i,(l,b,k,mt)) in lib.iter().enumerate(){ let r=if i<8{126+i*4}else{162+(i-8)*4}; state[r]=(*l).into(); state[r+1]=(*b).into(); state[r+2]=(*k).into(); state[r+3]=format!("{:.0}%",mt*100.0).into(); }

    let mut values=vec![0.0f32;158];
    values[56]=bank_sel(args.get(6));
    values[89]=bank; values[57]=0.5; values[58]=0.8; values[61]=2.0;
    for d in 0..4{ let b=d*14; values[b+2]=[0.42,0.18,0.0,0.77][d]; values[b+4]=0.85; values[b+5]=0.5+0.1*d as f32; for j in 6..=8{values[b+j]=0.7;}
        values[100+d*4]=[124.0,128.0,0.0,122.5][d]; values[103+d*4]=if d==2{0.0}else{1.0}; }
    for i in 72..100{values[i]=0.4;}
    for d in 0..4{ values[100+d*4]=[124.0,128.0,0.0,122.5][d]; values[103+d*4]=if d==2{0.0}else{1.0}; }
    let mut wave=vec![0.0f32;1320+4096];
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
    for i in 0..8 { let mt=[1.0,0.93,0.88,0.86,0.80,0.78,0.62,0.0][i]; wave[1280+i]=mt; wave[1288+i]=[0.6,0.7,0.5,0.4,0.8,0.55,0.9,0.2][i]; }
    wave[1296]=1.0; wave[1297]=0.0; wave[1298]=0.0; wave[1299]=1.0;
    state[158]="Ready · DSP".into(); state[159]="Not separated".into(); state[160]="".into(); state[161]="".into();
    for (j,g) in [1.0,0.0,0.7,1.0].iter().enumerate(){ wave[1300+j]=*g; } wave[1304]=1.0; wave[1305]=1.0; wave[1306]=1.0; wave[1307]=1.0; wave[1308]=1.0;
    // smooth detail block: 128 bins x (low, mid, high, grid, drums, bass, vocals, other) per deck
    for d in 0..4{ if d==2{continue;} for i in 0..128{ let t=i as f32/128.0; let b=1320+d*1024+i*8;
        let kick=(((t*8.0+d as f32*0.3).fract()-0.0)*-6.0).exp();
        wave[b]=(0.25+0.65*kick+0.15*(t*20.0).sin().abs()).min(1.0);
        wave[b+1]=(0.2+0.4*((t*5.0+d as f32).sin()*0.5+0.5)).min(1.0);
        wave[b+2]=(0.1+0.35*(t*33.0+d as f32).sin().abs()).min(1.0);
        wave[b+3]=((i%16==0) as u8) as f32;
        wave[b+4]=(0.9*kick).min(1.0); wave[b+5]=(0.35+0.4*((t*3.0).sin()*0.5+0.5)).min(1.0);
        wave[b+6]=if (t*2.0).fract()<0.6 {0.3+0.4*(t*17.0).sin().abs()} else {0.05};
        wave[b+7]=0.2+0.3*(t*9.0+1.0).cos().abs(); } }
    if std::env::var("STEMS").is_ok(){ wave[1304]=1.0; wave[1309]=1.0; } else { wave[1304]=0.0; wave[1309]=0.0; }
    let cues=(0..32).map(|i| i%8<(2+(i/8)) && i/8!=2).collect::<Vec<bool>>();
    for (i,n) in ["C","Am","F","G"].iter().enumerate(){ state[186+i]=(*n).into(); }
    for (i,n) in ["C","C","Am","Am","F","F","G","G"].iter().enumerate(){ state[218+i]=(*n).into(); }
    ui.set_state(ModelRc::from(Rc::new(VecModel::from(state))));
    ui.set_values(ModelRc::from(Rc::new(VecModel::from(values))));
    wave.resize(1428,0.0); for i in 1344..1428 { wave[i]=0.0; } for i in 1320..1332 { wave[i]=0.0; } for i in 1328..1332 { wave[i]=0.5; } wave[1328]=0.2; wave[1329]=0.5; wave[1344]=1.0; for i in 0..6 { wave[1332+i]=[0.55,0.5,0.41,0.3,0.2,0.1][i]; wave[1338+i]=[0.5,0.6,0.7,0.45,0.35,0.3][i]; } if std::env::var("CHOP").is_ok(){ wave[1320]=1.0/3.0; wave[1322]=2.0/3.0; }

    // chord strip, chop and loop flags for deck A (and chords for deck B)
    let segs=[(0.0,0.30,"C"),(0.30,0.52,"Am"),(0.52,0.78,"F"),(0.78,1.0,"G")];
    for (i,(a,b,_)) in segs.iter().enumerate(){ wave[1364+i*2]=*a; wave[1364+i*2+1]=*b; }
    wave.resize(1440,0.0); for d in 0..4{wave[1428+d]=0.5;wave[1432+d]=0.5;} wave[1429]=0.62; wave[1436]=1.0;
    if std::env::var("CHOP").is_ok() { wave[1348]=0.30; wave[1349]=0.52; }
    if std::env::var("LOOP").is_ok() { wave[1356]=0.58; wave[1357]=0.86; }
    ui.set_waveform(ModelRc::from(Rc::new(VecModel::from(wave))));
    ui.set_cues(ModelRc::from(Rc::new(VecModel::from(cues))));
    // Real bitmap waveforms from a synthetic but musical signal: kick on the beat, bass body, hats, a vocal phrase.
    let mut imgs:Vec<slint::Image>=Vec::new();
    for d in 0..2usize {
        let bpm=if d==0 {124.0f32} else {128.0};
        let rate=48000.0f32; let len=(rate*90.0) as usize; let per=60.0/bpm;
        let sig=|i:usize|->[f32;2]{ let t=i as f32/rate; let ph=(t/per).fract(); let beat=(t/per) as u32;
            let kick=(-ph*7.0).exp()*(t*55.0*std::f32::consts::TAU*(1.0-ph*0.4)).sin();
            let bass=0.35*(t*49.0*std::f32::consts::TAU).sin()*(-((t/per)%2.0)).exp();
            let hat=if ((t/per*2.0).fract())<0.1 {0.25*(((i as u32).wrapping_mul(2654435761)>>16) as f32/32768.0-1.0)} else {0.0};
            let voc=if (t*0.7).sin()>0.1 {0.3*(t*330.0*std::f32::consts::TAU).sin()*(0.6+0.4*(t*5.3).sin())} else {0.0};
            let dens=[0.5,0.8,1.0,0.9][(beat/16) as usize%4];
            let v=(kick*0.8+bass+hat+voc)*dens; [v,v] };
        let table=wave_render::Table::from_frames(len,rate,&sig);
        let look=wave_render::Look{bands:&|t|{let ph=((t as f32)/per).fract();[(-ph*5.0).exp()+0.2,0.35,0.2+if ((t as f32/per*2.0).fract())<0.15 {0.6} else {0.0}]},grid:Some((per as f64,0.0)),stems:false,gain:1.0,chop:if d==0 {Some((30.0,per as f64))} else {None}};
        let span=[3.9f64,15.6][d];
        let px=wave_render::detail(&table,&look,30.0+d as f64*7.0,span,1536,192);
        imgs.push(slint::Image::from_rgba8(slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&px,1536,192)));
        let ov=wave_render::overview(&table,if d==0 {[61.0,214.0,255.0]} else {[255.0,138.0,61.0]},0.33,1536,72);
        imgs.push(slint::Image::from_rgba8(slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&ov,1536,72)));
    }
    ui.set_images(ModelRc::from(Rc::new(VecModel::from(imgs))));
    ui.set_portrait(portrait);
    ui.set_menu(std::env::var("MENU").is_ok()); ui.set_page(std::env::var("PAGE").ok().and_then(|s|s.parse().ok()).unwrap_or(0));
    ui.set_screen(std::env::var("SCREEN").ok().and_then(|s|s.parse().ok()).unwrap_or(0));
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
