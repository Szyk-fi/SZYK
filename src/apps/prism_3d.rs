//! Prism 3D is a graphics diagnostic utility. The Slint host renders its
//! real 3D GPU shader (examples/slint_common/gpu_lab.rs). This small app
//! remains usable in legacy/offline builds and never starts a DSP processor.
use crate::app::{App,Input};
use crate::display::{FrameBuffer,WIDTH,HEIGHT};
use crate::spleen_fonts::{SPLEEN_16X32,SPLEEN_6X12};
use embedded_graphics::prelude::*;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::primitives::{Rectangle,PrimitiveStyle};
use embedded_graphics::text::Text;
use embedded_graphics::mono_font::MonoTextStyle;
pub struct Prism3d { selected:usize }
impl App for Prism3d {
    fn on_exit(&mut self) { set_demo(false); }
    fn audio_processor(&mut self)->Option<Box<dyn crate::audio::AudioProcessor>> {Some(Box::new(Demo::default()))}
    fn tick(&mut self,input:&Input) {
        self.selected=(self.selected as i32+input.navigation_steps).clamp(0,3) as usize;
    }
    fn slint_selected(&self)->usize {self.selected}
    fn slint_rows(&self)->Vec<(String,String,bool)> {
        vec![
            ("Renderer".into(),"WGPU raster / audio performance".into(),false),
            ("Target".into(),"RK3588S2 / G610".into(),false),
            ("Native panel".into(),"1920 x 1080".into(),false),
            ("Benchmark".into(),"Open native Slint host".into(),false),
        ]
    }
    fn draw(&mut self,fb:&mut FrameBuffer) {
        Rectangle::new(Point::new(0,0),Size::new(WIDTH as u32,HEIGHT as u32))
            .into_styled(PrimitiveStyle::with_fill(Rgb565::new(1,3,5))).draw(fb).ok();
        Text::new("PRISM 3D",Point::new(16,40),MonoTextStyle::new(&SPLEEN_16X32,Rgb565::new(12,59,30))).draw(fb).ok();
        for (i,(a,b,_)) in self.slint_rows().iter().enumerate() {
            let ink=if i==self.selected{Rgb565::new(31,50,5)}else{Rgb565::new(22,45,24)};
            Text::new(&format!("{a}: {b}"),Point::new(16,72+i as i32*24),MonoTextStyle::new(&SPLEEN_6X12,ink)).draw(fb).ok();
        }
    }
}
pub fn create(ctx: &crate::app::AppContext,_id:&str)->Box<dyn App> {Box::new(Prism3d{selected:0})}

use std::sync::atomic::{AtomicBool,AtomicU32,Ordering::Relaxed};
static PLAY:AtomicBool=AtomicBool::new(false);
static BANDS:[AtomicU32;4]=[const {AtomicU32::new(0)};4];
pub fn set_demo(on:bool){PLAY.store(on,Relaxed);if !on {for b in &BANDS {b.store(0,Relaxed);}}}
pub fn bands()->[f32;4]{std::array::from_fn(|i|f32::from_bits(BANDS[i].load(Relaxed)))}
#[derive(Default)]
struct Demo {time:f32, phase:f32, seed:u32, lp:f32, gain:f32}
impl crate::audio::AudioProcessor for Demo {
 fn process(&mut self,out:&mut[f32],channels:usize,rate:f32){
  if channels==0||rate<=0.0{return;}
  let playing=PLAY.load(Relaxed);
  if !playing && self.gain<0.0001 {out.fill(0.0);return;}
  let mut energy=[0.0f32;4];let mut count=0usize;
  for frame in out.chunks_mut(channels){
   self.gain+=(if playing {1.0}else{0.0}-self.gain)*0.004;
   let beat=self.time*128.0/60.0;let step=(beat*4.0).floor() as usize;
   let k=beat.fract()*60.0/128.0;
   let kick= (std::f32::consts::TAU*(48.0*k+2.3*(1.0-(-k*45.0).exp()))).sin()*(-k*12.0).exp();
   let notes=[0.0f32,0.0,12.0,0.0,3.0,0.0,7.0,10.0,0.0,0.0,12.0,7.0,3.0,3.0,10.0,7.0];
   let f=55.0*2.0f32.powf(notes[step%16]/12.0);
   self.phase=(self.phase+f/rate).fract();
   let bass=(self.phase*std::f32::consts::TAU).sin()+0.28*(self.phase*std::f32::consts::TAU*3.0).sin();
   let gate=(-(beat*4.0).fract()*2.2).exp()*(1.0-0.8*(-k*20.0).exp());
   self.seed=self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
   let noise=(self.seed as f32/u32::MAX as f32)*2.0-1.0;
   self.lp+=0.12*(noise-self.lp);
   let hat=(noise-self.lp)*(-(beat*2.0+0.5).fract()*10.0).exp();
   let snare=if (beat.floor() as usize)%4==1||(beat.floor() as usize)%4==3 {noise*(-k*25.0).exp()}else{0.0};
   let arp_freq=220.0*2.0f32.powf(notes[(step/2)%16]/12.0);
   let arp=(self.time*arp_freq*std::f32::consts::TAU).sin()*(-(beat*4.0).fract()*4.0).exp();
   let dry=0.36*kick+0.19*bass*gate+0.07*hat+0.09*snare+0.045*arp;
   let gain=self.gain*0.65;
   for (i,s) in frame.iter_mut().enumerate(){*s=(dry+if i%2==0{0.012*arp}else{-0.012*arp})*gain;}
   energy[0]+=kick*kick*gain*gain;energy[1]+=(bass*gate).powi(2)*gain*gain;
   energy[2]+=(arp+snare).powi(2)*gain*gain;energy[3]+=hat*hat*gain*gain;count+=1;
   self.time+=1.0/rate;if self.time>=480.0 {self.time-=480.0;}
  }
  if playing && count>0 {for (i,b) in BANDS.iter().enumerate(){let v=(energy[i]/count as f32).sqrt();b.store(v.to_bits(),Relaxed);}}
 }
}
