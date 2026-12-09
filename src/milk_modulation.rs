//! MILK modulation matrix. Base parameters remain independent of live offsets.
use std::sync::atomic::{AtomicU32,Ordering};
pub const ROUTES:usize=8;
pub const DESTS:usize=13;
pub const SOURCES:[&str;15]=["OFF","BASS","MID","TREBLE","MASTER RMS","BEAT LFO","BAR LFO","2 BAR LFO","RIGHT HAND","MOD WHEEL","AFTERTOUCH","PITCH BEND","NOTE VELOCITY","PAD PRESSURE","MACRO"];
pub const DEST_NAMES:[&str;DESTS]=["CROSSFADER","KALEIDO","MIRROR","PIXELS","RGB SPLIT","WARP","HUE","GLOW","LUMA MIX","FEEDBACK","VIDEO OPACITY","GEN DETAIL","GEN COLOUR"];
#[derive(Clone,Copy,Debug,serde::Serialize,serde::Deserialize)]
pub struct Route {pub source:usize,pub dest:usize,pub depth:i16}
impl Default for Route{fn default()->Self{Self{source:0,dest:0,depth:0}}}
#[derive(Clone,Copy,Debug,serde::Serialize,serde::Deserialize)]
pub struct Matrix {pub enabled:bool,pub routes:[Route;ROUTES],pub macro_value:u8}
impl Default for Matrix{fn default()->Self{Self{enabled:true,routes:[Route::default();ROUTES],macro_value:0}}}
impl Matrix {
 pub fn valid(&self)->bool{self.macro_value<=100&&self.routes.iter().all(|r|r.source<SOURCES.len()&&r.dest<DESTS&&(-100..=100).contains(&r.depth))}
 pub fn offsets(&self,src:&[f32;15])->[i16;DESTS]{
  let mut sum=[0.0f32;DESTS];
  if self.enabled{for r in &self.routes{if r.source>0&&r.source<src.len()&&r.dest<DESTS{let v=src[r.source];if v.is_finite(){sum[r.dest]+=v.clamp(-1.,1.)*r.depth as f32;}}}}
  sum.map(|v|v.round().clamp(-100.,100.) as i16)
 }
}
static BANDS:AtomicU32=AtomicU32::new(0);
pub fn reset_audio(){BANDS.store(0,Ordering::Relaxed);}
pub fn bands()->[f32;4]{let n=BANDS.load(Ordering::Relaxed);std::array::from_fn(|i|((n>>(i*8))&255) as f32/255.)}
// Filter bank on the pipe worker, never on the real-time audio callback.
// Stereo channels are filtered independently to preserve anti-phase content.
#[derive(Default)]
pub struct Analysis {low:[f32;2],upper:[f32;2],power:[f32;4],rate:f32,lo:f32,hi:f32,attack:f32,release:f32}
impl Analysis{
 pub fn process(&mut self,pcm:&[f32],rate:f32){
  let rate=if rate.is_finite(){rate.clamp(8000.,384000.)}else{48000.};
  if rate!=self.rate{self.rate=rate;self.lo=1.-(-std::f32::consts::TAU*180./rate).exp();self.hi=1.-(-std::f32::consts::TAU*2400./rate).exp();self.attack=1.-(-1./(rate*0.015)).exp();self.release=1.-(-1./(rate*0.18)).exp();}
  for frame in pcm.chunks_exact(2){
   let mut p=[0.;4];
   for c in 0..2{
    let x=if frame[c].is_finite(){frame[c].clamp(-4.,4.)}else{0.};
    self.low[c]+=self.lo*(x-self.low[c]);self.upper[c]+=self.hi*(x-self.upper[c]);
    let v=[self.low[c],self.upper[c]-self.low[c],x-self.upper[c],x];
    for i in 0..4{p[i]+=v[i]*v[i]*0.5;}
   }
   for i in 0..4{let a=if p[i]>self.power[i]{self.attack}else{self.release};self.power[i]+=a*(p[i]-self.power[i]);}
  }
  let mut packed=0u32;
  for i in 0..4{let v=(self.power[i].max(0.).sqrt()*if i==3{2.5}else{4.0}).clamp(0.,1.);packed|=((v*255.).round() as u32)<<(i*8);}
  BANDS.store(packed,Ordering::Relaxed);
 }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn sums_and_clamps(){let mut m=Matrix::default();m.routes[0]=Route{source:1,dest:2,depth:80};m.routes[1]=Route{source:1,dest:2,depth:60};let mut s=[0.;15];s[1]=1.;assert_eq!(m.offsets(&s)[2],100);m.enabled=false;assert_eq!(m.offsets(&s),[0;DESTS]);}
 #[test]fn negative_and_validation(){let mut m=Matrix::default();m.routes[0]=Route{source:11,dest:0,depth:50};let mut s=[0.;15];s[11]=-0.5;assert_eq!(m.offsets(&s)[0],-25);m.routes[0].source=99;assert!(!m.valid());}
 #[test]fn low_and_high_tones_separate(){let mut a=Analysis::default();let mut b=Analysis::default();let mut low=Vec::new();let mut high=Vec::new();for i in 0..48000{let t=i as f32/48000.;let l=0.25*(std::f32::consts::TAU*60.*t).sin();let h=0.25*(std::f32::consts::TAU*9000.*t).sin();low.extend([l,-l]);high.extend([h,-h]);}a.process(&low,48000.);b.process(&high,48000.);assert!(a.power[0]>a.power[2]*4.);assert!(b.power[2]>b.power[0]*4.);}
}
