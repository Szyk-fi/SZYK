//! Native projectM helper host. The audio callback never waits on the helper.
use crate::{app::{App,Input},display::FrameBuffer};
use std::{io::Write,path::PathBuf,process::{Child,Command,Stdio},sync::{Mutex,mpsc::{self,SyncSender}}};
use std::sync::atomic::{AtomicBool,Ordering};
const FRAMES:usize=128;
struct Packet { samples:[f32;FRAMES*2], len:usize }
static ACTIVE:AtomicBool=AtomicBool::new(false);
static TX:Mutex<Option<SyncSender<Packet>>>=Mutex::new(None);
// Final stereo mix, bounded and nonblocking. If the helper falls behind, drop visuals, not audio.
pub fn tap(out:&[f32],channels:usize){
 if !ACTIVE.load(Ordering::Relaxed)||channels==0{return;}
 let Ok(tx)=TX.try_lock() else{return;};let Some(tx)=tx.as_ref() else{return;};
 for block in out.chunks(FRAMES*channels){
  let mut p=Packet{samples:[0.0;FRAMES*2],len:0};
  for f in block.chunks_exact(channels){p.samples[p.len]=f[0];p.samples[p.len+1]=if channels>1{f[1]}else{f[0]};p.len+=2;}
  if p.len>0 && tx.try_send(p).is_err(){break;}
 }
}
pub struct Milk { child:Option<Child>,status:String,selected:usize }
impl Milk {
 fn start(&mut self){
  if self.child.is_some(){return;}
  if ACTIVE.compare_exchange(false,true,Ordering::AcqRel,Ordering::Relaxed).is_err(){self.status="MILK is already running".into();return;}
  let root=PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  let exe=std::env::var_os("ROVE_MILK_HELPER").map(PathBuf::from).unwrap_or_else(||root.join("tools/milk/build/rove-milk"));
  let presets=std::env::var_os("ROVE_MILK_PRESETS").map(PathBuf::from).unwrap_or_else(||root.join("apps/milk/presets"));
  let mut child=match Command::new(exe).arg(presets).stdin(Stdio::piped()).spawn(){Ok(c)=>c,Err(e)=>{ACTIVE.store(false,Ordering::Release);self.status=format!("Build MILK helper: {e}");return;}};
  let Some(mut stdin)=child.stdin.take() else {let _=child.kill();let _=child.wait();ACTIVE.store(false,Ordering::Release);return;};
  let (tx,rx)=mpsc::sync_channel::<Packet>(16);
  *TX.lock().unwrap()=Some(tx);
  std::thread::spawn(move||{let mut bytes=[0u8;FRAMES*8];while let Ok(p)=rx.recv(){for (i,v) in p.samples[..p.len].iter().enumerate(){bytes[i*4..i*4+4].copy_from_slice(&v.to_ne_bytes());}if stdin.write_all(&bytes[..p.len*4]).is_err(){break;}}});
  self.child=Some(child);self.status="Master mix connected — separate GPU window".into();
 }
 fn stop(&mut self){
  if let Some(mut child)=self.child.take(){ACTIVE.store(false,Ordering::Release);*TX.lock().unwrap()=None;let _=child.kill();let _=child.wait();}
 }
}
impl Drop for Milk {fn drop(&mut self){self.stop();}}
impl App for Milk {
 fn on_enter(&mut self){self.start();}
 fn on_exit(&mut self){self.stop();}
 fn tick(&mut self,input:&Input){
  let exited=self.child.as_mut().is_some_and(|c|matches!(c.try_wait(),Ok(Some(_))));
  if exited{self.stop();self.status="Visualizer closed — SELECT to reopen".into();}
  self.selected=(self.selected as i32+input.navigation_steps).clamp(0,2) as usize;
  if input.nav_select||input.knob1_press{self.start();}
 }
 fn slint_selected(&self)->usize{self.selected}
 fn slint_rows(&self)->Vec<(String,String,bool)>{vec![("MILK / projectM".into(),self.status.clone(),false),("Preset".into(),"N/P or left/right • Space hard cut".into(),false),("Display".into(),"F fullscreen • Esc close".into(),false)]}
 fn draw(&mut self,fb:&mut FrameBuffer){
  use embedded_graphics::{prelude::*,pixelcolor::Rgb565,mono_font::MonoTextStyle,text::Text};
  let _=fb.clear(Rgb565::BLACK);
  let style=MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12,Rgb565::WHITE);
  let _=Text::new("MILK / projectM",Point::new(10,20),style).draw(fb);
  let _=Text::new(&self.status,Point::new(10,40),style).draw(fb);
 }
}
pub fn create(ctx: &crate::app::AppContext,_id:&str)->Box<dyn App>{let _=ctx;Box::new(Milk{child:None,status:"SELECT to open".into(),selected:0})}
