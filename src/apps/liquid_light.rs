use crate::{app::{App,Input},display::FrameBuffer};
use std::{io::Write,path::PathBuf,process::{Child,Command,Stdio},sync::mpsc::{self,SyncSender}};
struct LiquidLight{
 child:Option<Child>,tx:Option<SyncSender<String>>,selected:usize,held:[bool;16],
 speed:i32,viscosity:i32,density:i32,zoom:i32,grain:i32,palette:usize,aperture:bool,pause:bool,black:bool,agitation:i32,status:String
}
const PALETTES:[&str;4]=["BLUE / RED / AMBER","CYAN / MAGENTA / YELLOW","BLUE / ORANGE / GREEN","TURQUOISE / RED / GOLD"];
impl LiquidLight{
 fn send(&mut self,s:String){if let Some(tx)=&self.tx{if tx.try_send(s).is_err(){self.status="Control queue busy".into();}}}
 fn set(&mut self,k:&str,v:f32){self.send(format!("{k} {v}\n"));}
 fn stop(&mut self){self.tx=None;if let Some(mut c)=self.child.take(){let _=c.kill();let _=c.wait();}self.status="Stopped".into();}
 fn start(&mut self){
  if self.child.is_some(){return;}
  let dir=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/liquid-light");
  let exe=std::env::var_os("ROVE_LIQUID_HELPER").map(PathBuf::from).unwrap_or_else(||dir.join("build/rove-liquid-light"));
  let mut c=match Command::new(exe).arg(dir).arg("--control").stdin(Stdio::piped()).spawn(){Ok(c)=>c,Err(e)=>{self.status=format!("Build projector: {e}");return;}};
  let Some(mut stdin)=c.stdin.take()else{let _=c.kill();let _=c.wait();return;};
  let(tx,rx)=mpsc::sync_channel::<String>(64);std::thread::spawn(move||{while let Ok(s)=rx.recv(){if stdin.write_all(s.as_bytes()).is_err(){break;}}});
  self.child=Some(c);self.tx=Some(tx);self.status="Live projector".into();
  self.sync();
 }
 fn sync(&mut self){self.set("speed",self.speed as f32/100.);self.set("viscosity",self.viscosity as f32/100.);self.set("density",self.density as f32/100.);self.set("zoom",self.zoom as f32/100.);self.set("grain",self.grain as f32/1000.);self.set("palette",self.palette as f32);self.set("aperture",self.aperture as u8 as f32);self.set("pause",self.pause as u8 as f32);self.set("blackout",self.black as u8 as f32);self.set("agitation",self.agitation as f32/100.);}
 fn poll(&mut self){if self.child.as_mut().is_some_and(|c|matches!(c.try_wait(),Ok(Some(_)))){self.stop();self.status="Projector closed".into();}}
 fn edit(&mut self,delta:i32){if delta==0{return;}let d=delta.clamp(-20,20);match self.selected{
  1=>{self.speed=(self.speed+d*2).clamp(0,200);self.set("speed",self.speed as f32/100.);}
  2=>{self.viscosity=(self.viscosity+d*2).clamp(0,100);self.set("viscosity",self.viscosity as f32/100.);}
  3=>{self.density=(self.density+d*2).clamp(20,200);self.set("density",self.density as f32/100.);}
  4=>{self.zoom=(self.zoom+d*2).clamp(55,300);self.set("zoom",self.zoom as f32/100.);}
  5=>{self.palette=(self.palette as i32+d).rem_euclid(4) as usize;self.set("palette",self.palette as f32);}
  6=>{self.agitation=(self.agitation+d*2).clamp(0,200);self.set("agitation",self.agitation as f32/100.);}
  7=>{self.grain=(self.grain+d).clamp(0,100);self.set("grain",self.grain as f32/1000.);}
  _=>{}
 }}
 fn action(&mut self){match self.selected{0=>{if self.child.is_some(){self.stop();}else{self.start();}},5=>self.edit(1),8=>{self.aperture=!self.aperture;self.set("aperture",self.aperture as u8 as f32);},9=>{self.pause=!self.pause;self.set("pause",self.pause as u8 as f32);},10=>{self.black=!self.black;self.set("blackout",self.black as u8 as f32);},11=>self.send("reset\n".into()),_=>{}}}
}
impl Drop for LiquidLight{fn drop(&mut self){self.stop();}}
impl App for LiquidLight{
 fn on_enter(&mut self){self.start();}
 fn on_exit(&mut self){self.held=[false;16];self.set("squeeze",0.);}
 fn silence(&mut self){self.stop();}
 fn needs_background_audio(&self)->bool{self.child.is_some()}
 fn background_tick(&mut self){self.poll();}
 fn supports_pad_lock(&self)->bool{true}
 fn hint(&self)->String{"PADS 1–4 DYES • 5 RESET • 6 FREEZE • 7 BLACKOUT • 8 PRESSURE".into()}
 fn tick(&mut self,input:&Input){
  self.poll();self.selected=(self.selected as i32+input.navigation_steps).clamp(0,11) as usize;
  self.edit(input.knob2);if input.nav_select||input.knob1_press{self.action();}
  for k in 0..7{if input.grid[k]&&!self.held[k]{match k{0..=3=>{self.palette=k;self.set("palette",k as f32);},4=>self.send("reset\n".into()),5=>{self.pause=!self.pause;self.set("pause",self.pause as u8 as f32);},6=>{self.black=!self.black;self.set("blackout",self.black as u8 as f32);},_=>{}}}}
  if input.grid[7]!=self.held[7]{self.set("squeeze",if input.grid[7]{1.}else{0.});}
  self.held=input.grid;
 }
 fn slint_selected(&self)->usize{self.selected}
 fn slint_rows(&self)->Vec<(String,String,bool)>{
  [("PROJECTOR",self.status.clone()),("WHEEL SPEED",format!("{}%",self.speed)),("VISCOSITY",format!("{}%",self.viscosity)),("DYE DENSITY",format!("{}%",self.density)),("LENS ZOOM",format!("{}%",self.zoom)),("DYE SET",PALETTES[self.palette].into()),("AGITATION",format!("{}%",self.agitation)),("FILM GRAIN",format!("{}%",self.grain)),("CIRCULAR APERTURE",if self.aperture{"ON"}else{"OFF"}.into()),("FREEZE",if self.pause{"ON"}else{"OFF"}.into()),("BLACKOUT",if self.black{"ON"}else{"OFF"}.into()),("NEW LIQUID PLATE","SELECT".into())].into_iter().map(|(n,v)|(n.into(),v,false)).collect()
 }
 fn draw(&mut self,fb:&mut FrameBuffer){use embedded_graphics::{prelude::*,pixelcolor::Rgb565,mono_font::MonoTextStyle,text::Text};let _=fb.clear(Rgb565::BLACK);let style=MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12,Rgb565::WHITE);for (i,(a,b,_)) in self.slint_rows().iter().enumerate(){let _=Text::new(&format!("{} {}: {}",if i==self.selected{">"}else{" "},a,b),Point::new(8,18+i as i32*17),style).draw(fb);}}
}
pub fn create(ctx: &crate::app::AppContext,_id:&str)->Box<dyn App>{let _=ctx;Box::new(LiquidLight{child:None,tx:None,selected:0,held:[false;16],speed:30,viscosity:70,density:100,zoom:95,grain:28,palette:1,aperture:true,pause:false,black:false,agitation:10,status:"Select to start".into()})}
