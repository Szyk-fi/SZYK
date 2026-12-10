//! Native DJ: four real file decks, one shallow performance surface.
//! The historical browser suite remains in apps/dj as a migration reference,
//! but the device never opens it. Decode/overview run off the audio thread.
use crate::app::{App, Input, RowShape};
use crate::apps::collection::{Clip, decode};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, BUS_FRAMES};
use crate::display::{FrameBuffer, WIDTH, HEIGHT};
use crate::util::AtomicF32;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use std::{path::{Path,PathBuf}, sync::{Arc,Mutex,mpsc}, thread};

const DECKS:usize=4;
const BINS:usize=64;
const STRIDE:usize=14;
const FILE_START:usize=64;
const LETTERS:[&str;4]=["A","B","C","D"];

struct Deck {
    clip:Option<Clip>, pos:f64, playing:bool, gain:f32, rate:f32,
    eq:[f32;3], cues:[Option<f64>;8], loop_range:Option<(f64,f64)>,
    loop_in:Option<f64>, wave:[f32;BINS], side:usize, generation:u64,
    busy:bool, status:String,
}
impl Deck {
    fn new(i:usize)->Self{Self{clip:None,pos:0.,playing:false,gain:0.85,rate:1.,
        eq:[0.;3],cues:[None;8],loop_range:None,loop_in:None,wave:[0.;BINS],
        side:i%2,generation:0,busy:false,status:"Load a track".into()}}
    fn seek(&mut self,v:f32){if let Some(c)=&self.clip{self.pos=v.clamp(0.,1.) as f64*c.samples.len().saturating_sub(1) as f64;}}
    fn reset_play(&mut self){self.playing=false;self.pos=0.;self.loop_range=None;self.loop_in=None;}
    fn duration(&self)->f64{self.clip.as_ref().map_or(0.,|c|c.samples.len() as f64/c.rate as f64)}
    fn position(&self)->f32{self.clip.as_ref().map_or(0.,|c|(self.pos/c.samples.len().max(1) as f64).clamp(0.,1.) as f32)}
    fn seconds(&self)->f64{self.clip.as_ref().map_or(0.,|c|self.pos/c.rate as f64)}
}
type Slot=Arc<Mutex<Deck>>;
enum Work { Library(Vec<PathBuf>), Loaded(usize,Result<(Clip,[f32;BINS]),String>) }
fn media_root()->PathBuf {std::env::var_os("PORTAMAX_MEDIA_DIR").map(PathBuf::from).unwrap_or_else(||PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("media"))}
fn scan(root:&Path,depth:usize,out:&mut Vec<PathBuf>){
    if depth>4||out.len()>=1024{return}
    if let Ok(entries)=std::fs::read_dir(root){for e in entries.flatten(){let p=e.path();
        if e.file_type().is_ok_and(|t|t.is_dir()){scan(&p,depth+1,out)}
        else if p.is_file()&&decode::supported(&p){out.push(p)}
        if out.len()>=1024{break}
    }}
}
fn timestamp(s:f64)->String{let s=s.max(0.) as u64;format!("{}:{:02}",s/60,s%60)}
fn waveform(c:&Clip)->[f32;BINS]{
    let v=c.samples.overview(BINS);
    std::array::from_fn(|i|v.get(i).copied().unwrap_or(0.).clamp(0.,1.))
}
fn fader(x:f32,side:usize)->f32{let a=x.clamp(0.,1.)*std::f32::consts::FRAC_PI_2;if side==0{a.cos()}else{a.sin()}}
pub struct DjApp {
    decks:[Slot;DECKS],cross:Arc<AtomicF32>,master:Arc<AtomicF32>,
    output:Arc<Mutex<Vec<f32>>>,selected:usize,focus:usize,held:[bool;16],
    files:Vec<PathBuf>,page:usize,scanning:bool,tx:mpsc::Sender<Work>,rx:mpsc::Receiver<Work>,status:String,
}
impl DjApp {
    fn new(bus:Arc<AudioBus>)->Self{
        let (tx,rx)=mpsc::channel();
        Self{decks:std::array::from_fn(|i|Arc::new(Mutex::new(Deck::new(i)))),
            cross:Arc::new(AtomicF32::new(0.5)),master:Arc::new(AtomicF32::new(0.7)),
            output:bus.register("DJ"),selected:0,focus:0,held:[false;16],files:vec![],page:0,scanning:false,tx,rx,status:"Open LIBRARY to load tracks".into()}
    }
    fn scan(&mut self){if self.scanning{return}self.scanning=true;self.status="Scanning media…".into();let tx=self.tx.clone();
        thread::spawn(move||{let mut files=vec![];scan(&media_root(),0,&mut files);files.sort();let _=tx.send(Work::Library(files));});}
    fn load(&mut self,i:usize){let Some(path)=self.files.get(self.page*8+i).cloned()else{return};let k=self.selected;
        {let mut d=self.decks[k].lock().unwrap();if d.busy{return}d.busy=true;d.playing=false;d.status="Loading…".into();}
        let tx=self.tx.clone();thread::spawn(move||{let result=decode::load(&path).map(|c|{let w=waveform(&c);(c,w)});let _=tx.send(Work::Loaded(k,result));});}
    fn poll(&mut self){while let Ok(w)=self.rx.try_recv(){match w{
        Work::Library(f)=>{self.scanning=false;self.files=f;self.page=0;self.status=if self.files.is_empty(){"No audio in media/ (or PORTAMAX_MEDIA_DIR)".into()}else{format!("{} tracks",self.files.len())};}
        Work::Loaded(i,r)=>{let mut d=self.decks[i].lock().unwrap();d.busy=false;match r{
            Ok((c,w))=>{d.reset_play();d.cues=[None;8];d.clip=Some(c);d.wave=w;d.generation=d.generation.wrapping_add(1);d.status="Ready".into();}
            Err(e)=>d.status=e,
        }}
    }}}
    fn command(&mut self,cmd:i32,v:f32){
        if !v.is_finite(){return}
        match cmd {
            0..=3=>self.selected=cmd as usize,
            4=>self.scan(),
            5=>self.page=self.page.saturating_sub(1),
            6=>{if (self.page+1)*8<self.files.len(){self.page+=1}},
            7=>self.silence(),
            8=>{self.focus=0;self.cross.set(v.clamp(0.,1.));},
            9=>{self.focus=1;self.master.set(v.clamp(0.,1.));},
            10..=17=>self.load((cmd-10) as usize),
            100..=199=>{
                let k=((cmd-100)/25) as usize;let op=(cmd-100)%25;
                if (2..=6).contains(&op){self.focus=op as usize;}
                let mut d=self.decks[k].lock().unwrap();
                match op{
                    0=>{if !d.busy&&d.clip.is_some(){d.playing=!d.playing;if d.playing&&d.position()>=0.99999{d.pos=0.}}},
                    1=>d.seek(v),
                    2=>d.gain=v.clamp(0.,1.),
                    3=>d.rate=0.5+1.5*v.clamp(0.,1.),
                    4..=6=>d.eq[(op-4) as usize]=v.clamp(0.,1.)*30.-24.,
                    7=>{if d.clip.is_some(){if d.loop_range.is_some(){d.loop_range=None;d.loop_in=None;}
                        else if let Some(start)=d.loop_in{if d.pos>start+32.{d.loop_range=Some((start,d.pos));d.pos=start;}else{d.status="Move forward before LOOP OUT".into();}}
                        else{d.loop_in=Some(d.pos);}}},
                    8=>d.reset_play(),
                    9..=16=>{if d.clip.is_some(){let j=(op-9) as usize;if let Some(p)=d.cues[j]{d.pos=p}else{d.cues[j]=Some(d.pos)}}},
                    17=>d.cues=[None;8],
                    18=>d.side=1-d.side,
                    _=>{}
                }
            }
            _=>{}
        }
    }
    fn values(&self)->Vec<(String,String,bool)>{
        let mut r=Vec::with_capacity(FILE_START+8);
        for slot in &self.decks{let d=slot.lock().unwrap();
            let text=|n:&str,v:String|(n.into(),v,false);
            let name=d.clip.as_ref().map_or("No track".into(),|c|c.name.clone());
            let cues=d.cues.iter().enumerate().fold(0u32,|m,(i,c)|m|if c.is_some(){1<<i}else{0});
            let wave=d.wave; let playing=d.playing; let position=d.position(); let seconds=d.seconds(); let duration=d.duration(); let gain=d.gain; let rate=d.rate; let eq=d.eq; let loop_text=if d.loop_range.is_some(){"EXIT"}else if d.loop_in.is_some(){"OUT"}else{"IN"}; let status=d.status.clone(); let side=d.side; drop(d);
            let w=wave.iter().map(|x|format!("{x:.4}")).collect::<Vec<_>>().join(",");
            r.extend([
                text("Track",name),text("Play",if playing{"ON"}else{"OFF"}.into()),
                text("Position",format!("{:.3}",position)),
                text("Time",format!("{} / {}",timestamp(seconds),timestamp(duration))),
                text("Gain",format!("{:.3}",gain)),text("Rate",format!("{:.3}",rate)),
                text("Low",format!("{:.1}",eq[0])),text("Mid",format!("{:.1}",eq[1])),text("High",format!("{:.1}",eq[2])),
                text("Loop",loop_text.into()),text("Cues",cues.to_string()),text("Waveform",w),
                text("Status",status),text("Side",LETTERS[side].into()),
            ]);
        }
        r.extend([("Deck".into(),self.selected.to_string(),false),("Crossfader".into(),format!("{:.3}",self.cross.get()),false),
            ("Master".into(),format!("{:.3}",self.master.get()),false),("Library".into(),self.status.clone(),false),
            ("Page".into(),format!("{} / {}",self.page+1,self.files.len().div_ceil(8).max(1)),false),("Focused slider".into(),self.focus.to_string(),false)]);
        while r.len()<FILE_START{r.push(("Reserved".into(),"—".into(),false));}
        for i in 0..8{let name=self.files.get(self.page*8+i).and_then(|p|p.file_name()).map_or(String::new(),|n|n.to_string_lossy().into_owned());r.push(("File".into(),name,false));}
        r
    }
}
impl App for DjApp {
    fn on_enter(&mut self){if self.files.is_empty(){self.scan()}}
    fn tick(&mut self,i:&Input){
        self.poll();
        if i.knob1!=0{self.focus=(self.focus as i32+i.knob1).rem_euclid(7) as usize;}
        if i.knob2!=0{let k=self.selected;let d=self.decks[k].lock().unwrap();
            let a=[self.cross.get(),self.master.get(),d.gain,(d.rate-0.5)/1.5,(d.eq[0]+24.)/30.,(d.eq[1]+24.)/30.,(d.eq[2]+24.)/30.];drop(d);
            let cmds=[8,9,102+k as i32*25,103+k as i32*25,104+k as i32*25,105+k as i32*25,106+k as i32*25];
            self.command(cmds[self.focus],a[self.focus]+i.knob2 as f32*0.01);}
        let edges=std::array::from_fn::<bool,16,_>(|j|i.grid[j]&&!self.held[j]);self.held=i.grid;
        for (j,edge) in edges.into_iter().enumerate(){if !edge{continue}
            let base=100+self.selected as i32*25;
            match j{0..=7=>self.command(base+9+j as i32,0.),8..=11=>self.command((j-8) as i32,0.),12=>self.command(base,0.),13=>self.command(base+7,0.),14=>self.command(base+8,0.),15=>self.silence(),_=>{}}
        }
        if i.nav_select||i.knob1_press{self.command(100+self.selected as i32*25,0.)}
    }
    fn background_tick(&mut self){self.poll()}
    fn slint_pointer_pick(&mut self,x:f32,y:f32){if x.is_finite(){self.command(x as i32,y)}}
    fn slint_rows(&self)->Vec<(String,String,bool)>{self.values()}
    fn slint_row_shapes(&self)->Vec<RowShape>{
        let mut r=vec![RowShape::Readout;FILE_START+8];
        for (i,s) in self.decks.iter().enumerate(){let d=s.lock().unwrap();let b=i*STRIDE;
            r[b+1]=RowShape::Toggle(d.playing);r[b+2]=RowShape::Slider(d.position());r[b+4]=RowShape::Slider(d.gain);
            r[b+5]=RowShape::slider(d.rate,0.5,2.0);
            for j in 0..3{r[b+6+j]=RowShape::slider(d.eq[j],-24.,6.);}
            r[b+13]=RowShape::choice(d.side,2);
        }
        r[56]=RowShape::choice(self.selected,4);r[57]=RowShape::Slider(self.cross.get());r[58]=RowShape::Slider(self.master.get());r
    }
    fn adjust_setting(&mut self,index:usize,delta:i32){
        let step=delta as f32*0.01;
        if index==56{self.command((self.selected as i32+delta).rem_euclid(4),0.);return}
        if index==57{self.command(8,self.cross.get()+step);return}
        if index==58{self.command(9,self.master.get()+step);return}
        if index>=56{return}
        let k=index/STRIDE;let field=index%STRIDE;
        let d=self.decks[k].lock().unwrap();
        let v=match field{2=>d.position(),4=>d.gain,5=>(d.rate-0.5)/1.5,6..=8=>(d.eq[field-6]+24.)/30.,_=>return};
        drop(d);
        let op=if field==2{1}else{field as i32-2};
        self.command(100+k as i32*25+op,v+step);
    }
    fn supports_pad_lock(&self)->bool{true}
    fn needs_background_audio(&self)->bool{self.decks.iter().any(|d|d.lock().unwrap().playing)}
    fn running(&self)->Option<bool>{Some(self.needs_background_audio())}
    fn toggle_running(&mut self){if self.needs_background_audio(){self.silence()}else{self.command(100+self.selected as i32*25,0.)}}
    fn silence(&mut self){for d in &self.decks{d.lock().unwrap().playing=false;}}
    fn hint(&self)->String{"Pads 1–8 cue • 9–12 deck • 13 play • 14 loop • 15 stop • 16 all stop".into()}
    fn audio_processor(&mut self)->Option<Box<dyn AudioProcessor>>{Some(Box::new(DjDsp{
        decks:self.decks.clone(),cross:self.cross.clone(),master:self.master.clone(),output:self.output.clone(),
        low:[[0.;2];4],mid:[[0.;2];4],amp:[0.;4],generation:[0;4]}))}
    fn draw(&mut self,fb:&mut FrameBuffer){
        let bg=Rgb565::new(0,0,0);let white=Rgb565::new(30,60,30);let accent=Rgb565::new(26,62,11);
        Rectangle::new(Point::new(0,0),Size::new(WIDTH as u32,HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(bg)).draw(fb).ok();
        Text::new("DJ / NATIVE",Point::new(16,35),MonoTextStyle::new(&SPLEEN_16X32,accent)).draw(fb).ok();
        for (i,s) in self.decks.iter().enumerate(){let d=s.lock().unwrap();let line=format!("{} {} {}",LETTERS[i],if d.playing{"PLAY"}else{"HOLD"},d.clip.as_ref().map_or("No track",|c|c.name.as_str()));let label:String=line.chars().take(78).collect();
            Text::new(&label,Point::new(20,65+i as i32*45),MonoTextStyle::new(&SPLEEN_6X12,if i==self.selected{accent}else{white})).draw(fb).ok();
            for (j,p) in d.wave.iter().enumerate(){let h=(*p*18.) as u32;Rectangle::new(Point::new(20+j as i32*6,85+i as i32*45-h as i32/2),Size::new(4,h.max(1))).into_styled(PrimitiveStyle::with_fill(white)).draw(fb).ok();}
        }
        Text::new("Use Slint performance panel to load media and mix",Point::new(20,HEIGHT as i32-18),MonoTextStyle::new(&SPLEEN_6X12,white)).draw(fb).ok();
    }
}
struct DjDsp{decks:[Slot;4],cross:Arc<AtomicF32>,master:Arc<AtomicF32>,output:Arc<Mutex<Vec<f32>>>,
    low:[[f32;2];4],mid:[[f32;2];4],amp:[f32;4],generation:[u64;4]}
impl AudioProcessor for DjDsp{
    fn process(&mut self,out:&mut[f32],channels:usize,sr:f32){
        out.fill(0.);if channels==0||!sr.is_finite()||sr<=0.{return}
        let cross=self.cross.get();let master=self.master.get();
        let l=1.-(-std::f32::consts::TAU*250./sr).exp();let m=1.-(-std::f32::consts::TAU*2500./sr).exp();
        let smooth=1.-(-1./(sr*0.008)).exp();
        for k in 0..4{
            let Ok(mut d)=self.decks[k].try_lock()else{continue};let d=&mut *d;
            if self.generation[k]!=d.generation{self.generation[k]=d.generation;self.low[k]=[0.;2];self.mid[k]=[0.;2];self.amp[k]=0.;}
            if !d.playing{self.amp[k]=0.;continue}
            let Some(c)=d.clip.as_ref()else{d.playing=false;continue};let len=c.samples.len();
            let gain=d.gain*fader(cross,d.side)*master;let eq=d.eq.map(|db|10f32.powf(db/20.));let step=c.rate as f64/sr as f64*d.rate as f64;
            for frame in out.chunks_mut(channels){
                if let Some((a,b))=d.loop_range{if d.pos>=b{d.pos=a+(d.pos-b)%(b-a)}}
                if d.pos>=len as f64{d.playing=false;d.pos=0.;break}
                let at=d.pos as usize;let f=(d.pos-at as f64) as f32;let a=c.samples.at(at);let b=c.samples.at((at+1).min(len-1));let mut x=[0.;2];
                self.amp[k]+=(gain-self.amp[k])*smooth;
                for ch in 0..2{let y=a[ch]+(b[ch]-a[ch])*f;self.low[k][ch]+=l*(y-self.low[k][ch]);self.mid[k][ch]+=m*(y-self.mid[k][ch]);x[ch]=(self.low[k][ch]*eq[0]+(self.mid[k][ch]-self.low[k][ch])*eq[1]+(y-self.mid[k][ch])*eq[2])*self.amp[k];}
                if channels==1{frame[0]+=(x[0]+x[1])*0.5}else{for (j,s) in frame.iter_mut().enumerate(){*s+=x[j%2];}}
                d.pos+=step;
            }
        }
        for x in out.iter_mut(){*x=x.clamp(-1.,1.)}
        if let Ok(mut b)=self.output.try_lock(){b.clear();let cap=b.capacity().min(BUS_FRAMES);for frame in out.chunks(channels).take(cap){b.push(frame.iter().sum::<f32>()/frame.len() as f32);}}
    }
}
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App>{Box::new(DjApp::new(ctx.get::<AudioBus>()))}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::apps::collection::Pcm;
    fn fixture()->DjApp{let mut a=DjApp::new(Arc::new(AudioBus::new()));let mut pcm=Pcm::with_capacity(4800);for i in 0..4800{let x=(i as f32*0.06).sin()*0.5;pcm.push([x,-x*0.5]);}
        let c=Clip{samples:Arc::new(pcm),rate:48000.,name:"fixture".into(),peak:0.5};let w=waveform(&c);a.decks[0].lock().unwrap().clip=Some(c);a.decks[0].lock().unwrap().wave=w;a}
    #[test]fn native_audio_and_stop(){let mut a=fixture();let mut dsp=a.audio_processor().unwrap();let mut out=[0.;512];a.command(100,0.);dsp.process(&mut out,2,48000.);assert!(out.iter().any(|x|x.abs()>0.01));assert!(a.decks[0].lock().unwrap().pos>0.);a.silence();dsp.process(&mut out,2,48000.);assert!(out.iter().all(|x|*x==0.));}
    #[test]fn controls_and_model(){let mut a=fixture();a.command(101,0.5);a.command(109,0.);a.command(101,0.1);a.command(109,0.);assert!((a.decks[0].lock().unwrap().position()-0.5).abs()<0.001);a.command(103,0.5);assert!((a.decks[0].lock().unwrap().rate-1.25).abs()<0.001);assert_eq!(a.values().len(),72);assert!((fader(0.5,0).powi(2)+fader(0.5,1).powi(2)-1.).abs()<1e-6);}
}
