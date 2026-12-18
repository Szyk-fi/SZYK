//! WAV sample player and audio-reactive display for typed Maker cartridges.
use crate::{app::{App,Input,ScreenExtra,SlintExtra},audio::AudioProcessor,audio_bus::{AudioBus,NO_SOURCE},display::{FrameBuffer,WIDTH,HEIGHT},paramlist::ParamList,util::AtomicF32};
use embedded_graphics::{mono_font::MonoTextStyle,pixelcolor::{Rgb565,RgbColor},prelude::*,primitives::{Line,Rectangle,PrimitiveStyle},text::Text};
use std::{path::Path,sync::{Arc,atomic::{AtomicU32,Ordering}}};

pub struct Sample { frames: Vec<[f32;2]>, rate: u32 }
pub fn load_wav(path:&Path)->Result<Sample,String>{
    let meta=std::fs::metadata(path).map_err(|e|e.to_string())?;
    if !meta.is_file() || meta.len()>32*1024*1024{return Err("Select a WAV file no larger than 32 MiB".into());}
    let mut r=hound::WavReader::open(path).map_err(|e|e.to_string())?;
    let spec=r.spec();
    if !(1..=2).contains(&spec.channels)||!(8000..=192000).contains(&spec.sample_rate)||r.duration()==0||r.duration()>spec.sample_rate*30{return Err("WAV must be mono/stereo, 8–192 kHz, and 0–30 seconds".into());}
    let expected=r.duration() as usize*spec.channels as usize;
    let mut values=Vec::with_capacity(expected);
    match spec.sample_format{
        hound::SampleFormat::Float=>{if spec.bits_per_sample!=32{return Err("Only 32-bit float WAV is supported".into());}for x in r.samples::<f32>().take(expected+1){let x=x.map_err(|e|e.to_string())?;if !x.is_finite(){return Err("Non-finite WAV sample".into());}values.push(x.clamp(-1.,1.));}},
        hound::SampleFormat::Int=>{if !matches!(spec.bits_per_sample,8|16|24|32){return Err("Unsupported WAV bit depth".into());}let scale=2_f32.powi(spec.bits_per_sample as i32-1);for x in r.samples::<i32>().take(expected+1){values.push((x.map_err(|e|e.to_string())? as f32/scale).clamp(-1.,1.));}},
    }
    if values.len()!=expected{return Err("Incomplete WAV data".into());}
    let frames:Vec<_>=values.chunks_exact(spec.channels as usize).map(|v|[v[0],*v.get(1).unwrap_or(&v[0])]).collect();
    if frames.len()!=r.duration() as usize{return Err("Incomplete WAV data".into());}
    Ok(Sample{frames,rate:spec.sample_rate})
}
pub fn wav_info(path:&Path)->Result<String,String>{let s=load_wav(path)?;Ok(format!("{:.2} s, {} Hz",s.frames.len() as f64/s.rate as f64,s.rate))}
pub fn copy_wav(source:&Path,dest:&Path)->Result<(),String>{
    // Validate the actual copied file too, not just the original path.
    let f=std::fs::File::open(source).map_err(|e|e.to_string())?;
    if !f.metadata().map_err(|e|e.to_string())?.is_file(){return Err("Choose a regular WAV file".into());}
    let mut bounded=std::io::Read::take(f,32*1024*1024+1);
    let mut out=std::fs::File::create(dest).map_err(|e|e.to_string())?;
    let n=std::io::copy(&mut bounded,&mut out).map_err(|e|e.to_string())?;
    drop(out);
    if n>32*1024*1024{return Err("WAV exceeds 32 MiB".into());}
    load_wav(dest)?;
    Ok(())
}

struct Shared { strikes:[AtomicU32;16], stop:AtomicU32, gain:AtomicF32, active:AtomicU32 }
pub struct Sampler {panel:super::Panel,name:String,sample:Arc<Sample>,root:u8,reverse:bool,shared:Arc<Shared>,held:[bool;16],list:ParamList}
impl Sampler{
    pub fn new(name:String,sample:Sample,root:u8,reverse:bool,gain:f32)->Self{
        Self::with_panel(name,sample,root,reverse,gain,super::Panel::new(super::UiDesign::example("sampler").expect("fixed sampler layout")))
    }
    pub(super) fn with_panel(name:String,sample:Sample,root:u8,reverse:bool,gain:f32,panel:super::Panel)->Self{
        Self{panel,name,sample:Arc::new(sample),root,reverse,shared:Arc::new(Shared{strikes:std::array::from_fn(|_|AtomicU32::new(0)),stop:AtomicU32::new(0),gain:AtomicF32::new(gain),active:AtomicU32::new(0)}),held:[false;16],list:ParamList::new()}
    }
    pub(super) fn gain_reader(&self)->impl Fn()->f32 + 'static{
        let shared=self.shared.clone();move||shared.gain.get()
    }
    fn performance(&self)->(Vec<super::Value>,Vec<super::Pad>){
        let gain=self.shared.gain.get();let active=self.shared.active.load(Ordering::Relaxed);
        (vec![super::val(super::Control::Level,"LEVEL",super::percent(gain),Some(gain)),super::val(super::Control::Stop,"STOP","All voices".into(),None)],
        (0..16).map(|p|super::Pad{label:super::note_name(self.root as i16+p as i16),active:true,held:self.held[p]||(active&(1<<p))!=0}).collect())
    }
    fn rows(&self)->Vec<(String,String)>{vec![("Level".into(),format!("{:.0}%",self.shared.gain.get()*100.)),("Base MIDI note".into(),self.root.to_string()),("Direction".into(),if self.reverse{"Reverse".into()}else{"Forward".into()}),("Length".into(),format!("{:.2} s",self.sample.frames.len() as f32/self.sample.rate as f32))]}
}
impl App for Sampler{
    fn tick(&mut self,i:&Input){
        self.list.navigate_input(i,4,1);
        if self.list.selected==0&&i.knob2!=0{self.shared.gain.set((self.shared.gain.get()+i.knob2 as f32*0.02).clamp(0.,1.));}
        for p in 0..16 {
            let note=self.root as usize+p;
            let down=i.grid[p]||i.midi_keys.0.get(note).is_some_and(|v|*v>0);
            if down&&!self.held[p]{self.shared.strikes[p].fetch_add(1,Ordering::Relaxed);}
            self.held[p]=down;
        }
    }
    fn draw(&mut self,fb:&mut FrameBuffer){let (v,p)=self.performance();self.panel.draw(fb,&self.name,"CHROMATIC ONE-SHOT / TAP PADS",&v,&p);}
    fn slint_extra(&mut self)->SlintExtra{let (v,p)=self.performance();SlintExtra::Screen(self.panel.screen(&self.name,"CHROMATIC ONE-SHOT / TAP PADS",&v,&p))}
    fn slint_pointer_pick(&mut self,x:f32,y:f32){
        let (v,_)=self.performance();
        match self.panel.touch(&v,true,x,y){
            Some(super::Edit::Set(super::Control::Level,n))=>self.shared.gain.set(n),
            Some(super::Edit::Press(super::Control::Stop))=>self.silence(),
            Some(super::Edit::Pad(p))=>{self.shared.strikes[p].fetch_add(1,Ordering::Relaxed);},
            _=>{}
        }
    }
    fn slint_rows(&self)->Vec<(String,String,bool)>{self.rows().into_iter().map(|(a,b)|(a,b,false)).collect()}
    fn slint_selected(&self)->usize{self.list.selected}
    fn supports_pad_lock(&self)->bool{true}
    fn hint(&self)->String{"16 chromatic one-shot pads; turn Level to adjust volume".into()}
    fn silence(&mut self){self.shared.stop.fetch_add(1,Ordering::Relaxed);self.shared.active.store(0,Ordering::Relaxed);}
    fn audio_processor(&mut self)->Option<Box<dyn AudioProcessor>>{
        Some(Box::new(SampleDsp{sample:self.sample.clone(),shared:self.shared.clone(),reverse:self.reverse,seen:[0;16],positions:[None;16],stop:self.shared.stop.load(Ordering::Relaxed)}))
    }
}
struct SampleDsp{sample:Arc<Sample>,shared:Arc<Shared>,reverse:bool,seen:[u32;16],positions:[Option<f64>;16],stop:u32}
impl AudioProcessor for SampleDsp{
    fn process(&mut self,out:&mut[f32],channels:usize,rate:f32){
        out.fill(0.);
        if channels==0||!rate.is_finite()||rate<=0.{return;}
        let epoch=self.shared.stop.load(Ordering::Relaxed);
        if epoch!=self.stop{self.shared.active.store(0,Ordering::Relaxed);self.positions.fill(None);self.stop=epoch;for p in 0..16{self.seen[p]=self.shared.strikes[p].load(Ordering::Relaxed);}return;}
        let len=self.sample.frames.len();
        if len==0{return;}
        let gain=self.shared.gain.get().clamp(0.,1.);
        let steps:[f64;16]=std::array::from_fn(|p|self.sample.rate as f64/rate as f64*2_f64.powf(p as f64/12.));
        for p in 0..16{let n=self.shared.strikes[p].load(Ordering::Relaxed);if n!=self.seen[p]{self.seen[p]=n;self.positions[p]=Some(0.);}}
        for f in out.chunks_mut(channels){
            let mut l=0.;let mut r=0.;
            for p in 0..16{
                let Some(pos)=self.positions[p]else{continue;};
                if pos>=len as f64{self.positions[p]=None;continue;}
                let at=(if self.reverse{(len-1)as f64-pos}else{pos}).clamp(0.,(len-1)as f64);
                let a=at.floor()as usize;let b=(a+1).min(len-1);let t=(at-a as f64)as f32;
                let x=self.sample.frames[a];let y=self.sample.frames[b];
                let fade=(pos/64.).min((len as f64-pos)/64.).clamp(0.,1.)as f32;
                l+=(x[0]+(y[0]-x[0])*t)*fade;r+=(x[1]+(y[1]-x[1])*t)*fade;
                self.positions[p]=Some(pos+steps[p]);
            }
            l=(l*gain*0.5).clamp(-1.,1.);r=(r*gain*0.5).clamp(-1.,1.);
            if f.len()==1{f[0]=(l+r)*0.5;}else{f[0]=l;f[1]=r;}
        }
        let active=self.positions.iter().enumerate().fold(0u32,|mask,(p,pos)|if pos.is_some_and(|x|x<len as f64){mask|(1<<p)}else{mask});
        self.shared.active.store(active,Ordering::Relaxed);
    }
}

#[derive(Clone,Copy,Debug,serde::Serialize,serde::Deserialize)]
#[serde(rename_all="snake_case")]
pub enum VisualKind{Waveform,Envelope,Rings}
impl VisualKind{fn label(self)->&'static str{match self{Self::Waveform=>"Waveform",Self::Envelope=>"Amplitude bars",Self::Rings=>"Rings"}}}
pub struct Visualizer{name:String,bus:Arc<AudioBus>,source:usize,kind:VisualKind,color:Rgb565,sensitivity:f32,trace:[f32;128],fb:FrameBuffer}
impl Visualizer{
    pub fn new(name:String,bus:Arc<AudioBus>,kind:VisualKind,rgb:[u8;3],sensitivity:f32)->Self{
        Self{name,bus,source:NO_SOURCE,kind,color:Rgb565::new(rgb[0]>>3,rgb[1]>>2,rgb[2]>>3),sensitivity,trace:[0.;128],fb:FrameBuffer::new()}
    }
    fn sample(&mut self){
        self.trace.fill(0.);
        if let Some(buf)=self.bus.get(self.source){
            if let Ok(b)=buf.try_lock(){if !b.is_empty(){for (i,v) in self.trace.iter_mut().enumerate(){let x=b[i*(b.len()-1)/127];*v=if x.is_finite(){(x*self.sensitivity).clamp(-1.,1.)}else{0.};}}}
        }
    }
    fn paint(&mut self){
        let fb=&mut self.fb;fb.clear(Rgb565::BLACK).ok();
        let style=MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_8X16,Rgb565::WHITE);
        Text::new(&self.name,Point::new(12,20),style).draw(fb).ok();
        Text::new(&format!("{} | Source: {} | Knob 2: source",self.kind.label(),self.bus.source_name(self.source)),Point::new(12,344),style).draw(fb).ok();
        match self.kind{
            VisualKind::Waveform=>{for i in 1..128{let p=|j:usize|Point::new(12+(j as i32*615/127),180-(self.trace[j]*125.)as i32);Line::new(p(i-1),p(i)).into_styled(PrimitiveStyle::with_stroke(self.color,2)).draw(fb).ok();}},
            VisualKind::Envelope=>{for i in 0..32{let p=self.trace[i*4..i*4+4].iter().fold(0_f32,|a,v|a.max(v.abs()));let h=(p*235.)as u32;Rectangle::new(Point::new(15+i as i32*19,305-h as i32),Size::new(14,h.max(1))).into_styled(PrimitiveStyle::with_fill(self.color)).draw(fb).ok();}},
            VisualKind::Rings=>{use embedded_graphics::primitives::Circle;let peak=self.trace.iter().fold(0_f32,|a,v|a.max(v.abs()));for i in 1..=6{let d=(i as f32*(15.+peak*27.))as u32;Circle::new(Point::new(320-d as i32/2,180-d as i32/2),d).into_styled(PrimitiveStyle::with_stroke(self.color,2)).draw(fb).ok();}},
        }
    }
}
impl App for Visualizer{
    fn tick(&mut self,i:&Input){if i.knob2!=0{self.source=self.bus.cycle(self.source,i.knob2);}self.sample();}
    fn draw(&mut self,fb:&mut FrameBuffer){self.paint();let pixels=self.fb.buffer();for y in 0..HEIGHT{for x in 0..WIDTH{let c=pixels[y*WIDTH+x];Pixel(Point::new(x as i32,y as i32),Rgb565::new(((c>>19)&31)as u8,((c>>10)&63)as u8,((c>>3)&31)as u8)).draw(fb).ok();}}}
    fn slint_extra(&mut self)->SlintExtra{self.paint();let mut rgba=Vec::with_capacity(WIDTH*HEIGHT*4);for &c in self.fb.buffer(){rgba.extend_from_slice(&[(c>>16)as u8,(c>>8)as u8,c as u8,255]);}SlintExtra::Screen(ScreenExtra{frame_rgba:rgba,width:WIDTH as u32,height:HEIGHT as u32})}
    fn slint_rows(&self)->Vec<(String,String,bool)>{vec![("Source".into(),self.bus.source_name(self.source),false)]}
    fn hint(&self)->String{"Choose an audio source with knob 2".into()}
    fn set_audio_input(&mut self,port:usize,source:Option<usize>)->bool{if port!=0{return false;}self.source=source.unwrap_or(NO_SOURCE);true}
    fn audio_input_source(&self,port:usize)->Option<Option<usize>>{(port==0).then(||crate::audio_bus::source_opt(self.source))}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn visualizer_reads_real_audio_and_returns_rgba(){
        let bus=Arc::new(AudioBus::new());
        let src=bus.register("Test Signal");
        *src.lock().unwrap()=(0..128).map(|i|(i as f32*0.2).sin()*0.5).collect();
        let mut v=Visualizer::new("Test".into(),bus.clone(),VisualKind::Waveform,[255,128,0],2.);
        assert!(v.set_audio_input(0,bus.index_of("Test Signal")));
        v.tick(&Input::default());
        assert!(v.trace.iter().any(|x|x.abs()>0.5));
        match v.slint_extra(){SlintExtra::Screen(s)=>{assert_eq!(s.frame_rgba.len(),WIDTH*HEIGHT*4);assert!(s.frame_rgba.chunks_exact(4).any(|p|p[0]>100&&p[1]>40&&p[2]==0));},_=>panic!("expected visualizer screen")}
        v.set_audio_input(0,None);v.tick(&Input::default());assert!(v.trace.iter().all(|x|*x==0.));
    }
    #[test]fn wav_playback_is_stereo_and_stops(){
        let path=std::env::temp_dir().join(format!("maker-wav-{}.wav",std::process::id()));
        let mut w=hound::WavWriter::create(&path,hound::WavSpec{channels:2,sample_rate:48000,bits_per_sample:16,sample_format:hound::SampleFormat::Int}).unwrap();
        for _ in 0..512{w.write_sample(12000_i16).unwrap();w.write_sample(-8000_i16).unwrap();}w.finalize().unwrap();
        let mut a=Sampler::new("Test".into(),load_wav(&path).unwrap(),60,false,1.);
        let mut dsp=a.audio_processor().unwrap();let mut i=Input::default();i.grid[0]=true;a.tick(&i);
        let mut buf=[0.;256];dsp.process(&mut buf,2,48000.);
        assert!(buf[160]>0.1&&buf[161]< -0.05);assert_eq!(a.shared.active.load(Ordering::Relaxed),1);a.silence();dsp.process(&mut buf,2,48000.);assert!(buf.iter().all(|v|*v==0.));assert_eq!(a.shared.active.load(Ordering::Relaxed),0);
        std::fs::remove_file(path).unwrap();
    }
}
