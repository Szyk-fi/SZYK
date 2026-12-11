//! Optional local demo WAVs, decoded outside the audio thread.
use std::{path::PathBuf,sync::{Arc,atomic::{AtomicUsize,AtomicU32,Ordering::Relaxed}}};
pub const NAMES:[&str;3]=["NEON DRIVE / 128 BPM","ACID ORBIT / 140 BPM","AFTERHOURS / 110 BPM"];
const FILES:[&str;3]=["01-neon-drive-128bpm.wav","02-acid-orbit-140bpm.wav","03-afterhours-110bpm.wav"];
pub struct DemoBank {
 tracks:[Vec<[f32;2]>;3],pub selected:AtomicUsize,pub volume:AtomicU32,restart:AtomicU32,
}
impl DemoBank {
 pub fn load()->Arc<Self>{
  let root=std::env::var_os("ROVE_MILK_AUDIO").map(PathBuf::from).unwrap_or_else(||std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join("Developer/milk-demo/audio"));
  let tracks=std::array::from_fn(|i|{
   let path=root.join(FILES[i]);
   if std::fs::metadata(&path).map_or(true,|m|m.len()>16*1024*1024){return Vec::new();}
   let Ok(mut r)=hound::WavReader::open(path)else{return Vec::new();};
   let s=r.spec();
   if s.channels!=2||s.sample_rate!=48000||s.bits_per_sample!=16||s.sample_format!=hound::SampleFormat::Int{return Vec::new();}
   let mut samples=r.samples::<i16>();let mut out=Vec::with_capacity(r_len_hint(&samples));
   while let (Some(Ok(l)),Some(Ok(r)))=(samples.next(),samples.next()){out.push([l as f32/32768.,r as f32/32768.]);}
   out
  });
  Arc::new(Self{tracks,selected:AtomicUsize::new(0),volume:AtomicU32::new(35),restart:AtomicU32::new(0)})
 }
 pub fn available(&self,i:usize)->bool{self.tracks.get(i).is_some_and(|t|!t.is_empty())}
 pub fn play(&self,i:usize){if self.available(i){self.selected.store(i+1,Relaxed);self.restart.fetch_add(1,Relaxed);}}
 pub fn stop(&self){self.selected.store(0,Relaxed);}
}
fn r_len_hint<I:Iterator>(i:&I)->usize{i.size_hint().0/2}
pub struct Demo {bank:Arc<DemoBank>,active:usize,pos:f64,epoch:u32,gain:f32}
impl Demo {pub fn new(bank:Arc<DemoBank>)->Self{Self{bank,active:0,pos:0.,epoch:0,gain:0.}}}
impl crate::audio::AudioProcessor for Demo{
 fn process(&mut self,out:&mut[f32],channels:usize,rate:f32){
  if channels==0||!rate.is_finite()||rate<=0.{out.fill(0.);return;}
  let target=self.bank.selected.load(Relaxed);let epoch=self.bank.restart.load(Relaxed);
  let desired=self.bank.volume.load(Relaxed).min(100) as f32*0.006;
  let step=48000./rate as f64;
  let slew=(1.-(-1./(rate*0.008)).exp()).clamp(0.,1.);
  for frame in out.chunks_mut(channels){
   if self.active!=target||self.epoch!=epoch{
    self.gain+=(0.-self.gain)*slew;
    if self.gain<0.0005{self.active=target;self.epoch=epoch;self.pos=0.;}
   }else{self.gain+=((if target==0{0.}else{desired})-self.gain)*slew;}
   let mut val=[0.;2];
   if let Some(track)=self.active.checked_sub(1).and_then(|i|self.bank.tracks.get(i)).filter(|t|!t.is_empty()){
    let a=self.pos as usize%track.len();let b=(a+1)%track.len();let f=self.pos.fract() as f32;
    for c in 0..2{val[c]=(track[a][c]+(track[b][c]-track[a][c])*f)*self.gain;}
    self.pos=(self.pos+step)%track.len() as f64;
   }
   for (c,v) in frame.iter_mut().enumerate(){*v=if channels==1{(val[0]+val[1])*0.5}else{val[c%2]};}
  }
 }
}
