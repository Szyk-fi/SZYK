//! Native projectM helper host. The audio callback never waits on the helper.
use crate::{app::{App,Input},display::FrameBuffer};
use std::{io::{Write,Read,BufRead,BufReader},path::PathBuf,process::{Child,Command,Stdio},sync::{Arc,Mutex,mpsc::{self,SyncSender,Receiver}},time::Duration};
use std::sync::atomic::{AtomicBool,Ordering};
#[path = "../milk_sequence.rs"] mod sequence;
use sequence::{Sequence,Mode,SavedSequence};
#[path = "../milk_modulation.rs"] mod modulation;
use modulation::{Matrix,DESTS,SOURCES,DEST_NAMES};
#[path = "../milk_demo.rs"] mod demo;
#[path = "../milk_sets.rs"] mod sets;
enum SetOperation {Save(usize),Load(usize,SavedSequence)}
const FRAMES:usize=128;
struct Packet { samples:[f32;FRAMES*2], len:usize, rate:f32 }
pub const THUMB_W:u32=160;
pub const THUMB_H:u32=90;
static THUMBS:Mutex<[Option<Vec<u8>>;3]>=Mutex::new([None,None,None]);
pub fn take_thumbnails()->[Option<Vec<u8>>;3]{let mut t=THUMBS.lock().unwrap();std::mem::take(&mut *t)}
fn receive_thumbnail(line:&str){
 let mut parts=line.splitn(3,'\t');let _=parts.next();
 let Some(d)=parts.next().and_then(|v|v.parse::<usize>().ok()).filter(|&v|v<2) else{return;};
 let Some(hex)=parts.next() else{return;};
 if hex.len()!=(THUMB_W*THUMB_H*6) as usize{return;}
 fn nibble(v:u8)->Option<u8>{match v{b'0'..=b'9'=>Some(v-b'0'),b'a'..=b'f'=>Some(v-b'a'+10),_=>None}}
 let mut pixels=Vec::with_capacity((THUMB_W*THUMB_H*3) as usize);
 for c in hex.as_bytes().chunks_exact(2){let (Some(a),Some(b))=(nibble(c[0]),nibble(c[1]))else{return;};pixels.push(a*16+b);}
 THUMBS.lock().unwrap()[d]=Some(pixels);
}
static ACTIVE:AtomicBool=AtomicBool::new(false);
static TX:Mutex<Option<SyncSender<Packet>>>=Mutex::new(None);
// Final stereo mix, bounded and nonblocking. If the helper falls behind, drop visuals, not audio.
pub fn tap(out:&[f32],channels:usize,sample_rate:f32){
 if !ACTIVE.load(Ordering::Relaxed)||channels==0{return;}
 let Ok(tx)=TX.try_lock() else{return;};let Some(tx)=tx.as_ref() else{return;};
 for block in out.chunks(FRAMES*channels){
  let mut p=Packet{samples:[0.0;FRAMES*2],len:0,rate:sample_rate};
  for f in block.chunks_exact(channels){p.samples[p.len]=f[0];p.samples[p.len+1]=if channels>1{f[1]}else{f[0]};p.len+=2;}
  if p.len>0 && tx.try_send(p).is_err(){break;}
 }
}
pub struct Milk {
 demo:Arc<demo::DemoBank>,
 child:Option<Child>, control:Option<SyncSender<u32>>, feedback:Option<Receiver<String>>, preset:String, preset_b:String, deck:usize, crossfade:usize, dual:bool, preview:bool, status:String, selected:usize,
 held:[bool;16], save:bool, quantize:bool, hard:bool, freeze:bool, blackout:bool,
 transition:usize, pending:Option<(u32,f64,u64)>,
 fx:[usize;9], fx_bypass:bool, fx_reactive:bool, seq:Sequence,
 set_root:PathBuf,set_slots:[String;8],set_selected:usize,set_op:Option<SetOperation>,set_note:String,overwrite_armed:bool,
 matrix:Matrix,mod_input:[f32;6],mod_sources:[f32;15],mod_latest:Option<Arc<Mutex<[i16;DESTS]>>>,mod_at:std::time::Instant,input_at:std::time::Instant,
 native_status:String,
 gen_mode:[usize;2],gen_params:[[usize;4];2],
 video_visible:bool,video_running:bool,video_slot:i32,video_opacity:usize,video_mode:usize,video_status:String,video_names:[String;8],
}
fn generator_command(deck:usize,mode:usize)->u32{if mode<7{8000+deck as u32*7+mode as u32}else{10010+deck as u32*3+(mode-7) as u32}}
const FX_LABELS:[&str;9]=["KALEIDO","MIRROR","PIXELS","RGB SPLIT","WARP","HUE","GLOW","LUMA MIX","FEEDBACK"];
const PAD_LABELS:[&str;16]=["CUE 1","CUE 2","CUE 3","CUE 4","CUE 5","CUE 6","CUE 7","CUE 8","NEXT","PREV","RANDOM","BLACKOUT","FREEZE","HARD CUT","BEAT SYNC","STORE CUE"];
impl Milk {
 fn start(&mut self){
  if self.child.is_some(){return;}
  if ACTIVE.compare_exchange(false,true,Ordering::AcqRel,Ordering::Relaxed).is_err(){self.status="MILK is already running".into();return;}
  let root=PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  let exe=std::env::var_os("ROVE_MILK_HELPER").map(PathBuf::from).unwrap_or_else(||root.join("tools/milk/build/rove-milk"));
  let presets=std::env::var_os("ROVE_MILK_PRESETS").map(PathBuf::from).unwrap_or_else(||root.join("apps/milk/presets"));
  let videos=std::env::var_os("ROVE_MILK_VIDEOS").filter(|p|!p.is_empty()).map(PathBuf::from).unwrap_or_else(||self.set_root.parent().unwrap_or(&self.set_root).join("videos"));
  let _=std::fs::create_dir_all(&videos);
  let mut child=match Command::new(exe).arg(presets).env("ROVE_MILK_VIDEOS",videos).arg("--control-pcm").env("ROVE_MILK_SETS",&self.set_root).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn(){Ok(c)=>c,Err(e)=>{ACTIVE.store(false,Ordering::Release);self.status=format!("Build MILK helper: {e}");return;}};
  let Some(mut stdin)=child.stdin.take() else {let _=child.kill();let _=child.wait();ACTIVE.store(false,Ordering::Release);return;};
  if let Some(stdout)=child.stdout.take(){
   let (state_tx,state_rx)=mpsc::channel::<String>();
   self.feedback=Some(state_rx);
   std::thread::spawn(move||{
    let mut reader=BufReader::new(stdout);
    let mut line=String::new();
    loop{
     line.clear();
     match reader.read_line(&mut line){Ok(0)|Err(_)=>break,_=>{}}
     let line=line.trim_end_matches(['\r','\n']);
     if line.starts_with("MILKRGB\t"){
      let mut fields=line.split('\t');let _=fields.next();
      let Some(d)=fields.next().and_then(|v|v.parse::<usize>().ok()).filter(|&v|v<3) else{break;};
      let Some(n)=fields.next().and_then(|v|v.parse::<usize>().ok()).filter(|&n|n==(THUMB_W*THUMB_H*3) as usize) else{break;};
      let mut pixels=vec![0;n];if reader.read_exact(&mut pixels).is_err(){break;}
      THUMBS.lock().unwrap()[d]=Some(pixels);
     }else if line.starts_with("MILKTHUMB\t"){receive_thumbnail(line);}
     else if line.starts_with("MILKSTATE\t")||line.starts_with("MILKFX\t")||line.starts_with("MILKSET\t")||line.starts_with("MILKVIDEO\t")||line.starts_with("MILKGEN\t")||line.starts_with("MILKCAPS\t"){if state_tx.send(line.to_owned()).is_err(){break;}}
     else{eprintln!("{line}");}
    }
   });
  }
  let (tx,rx)=mpsc::sync_channel::<Packet>(16);
  *TX.lock().unwrap()=Some(tx);
  let (ctl,commands)=mpsc::sync_channel::<u32>(32);
  self.control=Some(ctl);
  let latest=Arc::new(Mutex::new([0i16;DESTS]));self.mod_latest=Some(Arc::clone(&latest));
  std::thread::spawn(move||{
   let mut bytes=[0u8;FRAMES*8];let mut analysis=modulation::Analysis::default();let mut last_audio=std::time::Instant::now();let mut sent=[0i16;DESTS];let mut band_sent=std::time::Instant::now();
   loop{
    while let Ok(cmd)=commands.try_recv(){
     let mut packet=[0u8;8];packet[..4].copy_from_slice(&0x7fc04d4cu32.to_ne_bytes());packet[4..].copy_from_slice(&cmd.to_ne_bytes());
     if stdin.write_all(&packet).is_err(){return;}
    }
    // Manual/cue/blackout commands have their own bounded queue. Continuous
    // modulation is latest-only, so it cannot enqueue ahead of a safety command.
    let values=*latest.lock().unwrap();
    for (i,&v) in values.iter().enumerate(){
     if v==sent[i]{continue;}
     let cmd=match i{0..=9=>5000+i as u32*201,10=>7500,11=>9500,_=>9800}+(v as i32+100) as u32;
     let mut packet=[0u8;8];packet[..4].copy_from_slice(&0x7fc04d4cu32.to_ne_bytes());packet[4..].copy_from_slice(&cmd.to_ne_bytes());
     if stdin.write_all(&packet).is_err(){return;}sent[i]=v;
    }
    if band_sent.elapsed()>=Duration::from_millis(33){
     band_sent=std::time::Instant::now();
     for (i,v) in modulation::bands().into_iter().enumerate(){
      let cmd=9000+i as u32*101+(v.clamp(0.,1.)*100.).round() as u32;
      let mut packet=[0u8;8];packet[..4].copy_from_slice(&0x7fc04d4cu32.to_ne_bytes());packet[4..].copy_from_slice(&cmd.to_ne_bytes());
      if stdin.write_all(&packet).is_err(){return;}
     }
    }
    match rx.recv_timeout(Duration::from_millis(4)){
     Ok(p)=>{last_audio=std::time::Instant::now();analysis.process(&p.samples[..p.len],p.rate);for (i,v) in p.samples[..p.len].iter().enumerate(){bytes[i*4..i*4+4].copy_from_slice(&v.to_ne_bytes());}if stdin.write_all(&bytes[..p.len*4]).is_err(){return;}},
     Err(mpsc::RecvTimeoutError::Timeout)=>{if last_audio.elapsed()>Duration::from_millis(250){modulation::reset_audio();}},
     Err(mpsc::RecvTimeoutError::Disconnected)=>return,
    }
   }
  });
  self.hard=false;self.freeze=false;self.blackout=false;self.save=false;self.pending=None;self.transition=2;self.deck=0;self.crossfade=0;self.dual=false;self.preview=false;self.fx=[0;9];self.fx_bypass=false;self.fx_reactive=true;
  self.native_status="WAITING FOR V10 HELPER".into();self.gen_mode=[0;2];self.gen_params=[[45,50,25,65];2];
  self.video_visible=false;self.video_running=false;self.video_slot=-1;self.video_opacity=100;self.video_mode=0;self.video_status="STOPPED".into();self.video_names=std::array::from_fn(|_|"EMPTY".into());
  self.mod_input=[0.;6];modulation::reset_audio();self.refresh_sets();self.child=Some(child);self.status="LIVE • master mix connected".into();
 }
 fn refresh_sets(&mut self){
  self.set_slots=std::array::from_fn(|i|sets::summary(&self.set_root,i));
 }
 fn save_set(&mut self){
  if self.set_op.is_some(){return;}
  if !self.dual{self.set_note="Start dual-deck output first".into();return;}
  if matches!(self.seq.mode,Mode::Record|Mode::ArmRecord){self.set_note="Finish recording before saving".into();return;}
  let slot=self.set_selected;
  if sets::exists(&self.set_root,slot)&&!self.overwrite_armed{
   self.overwrite_armed=true;self.set_note=format!("Press OVERWRITE again to replace set {}",slot+1);return;
  }
  self.overwrite_armed=false;
  let mut snapshot=self.seq.snapshot(self.quantize);snapshot.modulation=self.matrix;
  if let Err(e)=sets::stage(&self.set_root,slot,&snapshot){self.set_note=format!("Save failed: {e}");return;}
  if self.send_raw(4000+slot as u32){self.set_op=Some(SetOperation::Save(slot));self.set_note=format!("Saving set {}…",slot+1);}
  else{sets::discard_stage(&self.set_root,slot);self.set_note="Could not queue save".into();}
 }
 fn load_set(&mut self){
  if self.set_op.is_some(){return;}
  self.overwrite_armed=false;
  if !self.dual{self.set_note="Start dual-deck output first".into();return;}
  let slot=self.set_selected;
  let snapshot=match sets::read(&self.set_root,slot){Ok(s)=>s,Err(e)=>{self.set_note=format!("Load failed: {e}");return;}};
  // Keep the existing automation data until native preset loading succeeds.
  self.seq.stop();self.pending=None;
  if self.send_raw(4010+slot as u32){self.set_op=Some(SetOperation::Load(slot,snapshot));self.set_note=format!("Loading set {}…",slot+1);}
  else{self.set_note="Could not queue load".into();}
 }
 fn set_reply(&mut self,line:&str){
  let fields:Vec<_>=line.splitn(5,'\t').collect();
  if fields.len()!=5{return;}
  let Ok(slot)=fields[2].parse::<usize>()else{return;};
  let matches=self.set_op.as_ref().is_some_and(|op|match op{SetOperation::Save(i)=>fields[1]=="SAVE"&&*i==slot,SetOperation::Load(i,_)=>fields[1]=="LOAD"&&*i==slot});
  if !matches{return;}
  let Some(op)=self.set_op.take()else{return;};
  let ok=fields[3]=="1";
  match op{
   SetOperation::Save(i)=>{sets::discard_stage(&self.set_root,i);}
   SetOperation::Load(_,s)=>{if ok{self.quantize=s.quantize;self.matrix=s.modulation;self.seq.restore(s);self.pending=None;}}
  }
  self.refresh_sets();
  self.set_note=format!("SET {} • {}",slot+1,fields[4]);
 }
 fn send_raw(&mut self,cmd:u32)->bool{
  let ok=self.control.as_ref().is_some_and(|tx|tx.try_send(cmd).is_ok());
  if !ok{self.status="Control unavailable / queue full".into();}
  ok
 }
 fn send(&mut self,cmd:u32)->bool{
  let ok=self.send_raw(cmd);
  if ok{self.seq.capture(cmd,crate::clock::Clock::shared().beat_now());}
  ok
 }
 fn sequence_tick(&mut self){
  if self.child.is_none(){self.seq.stop();return;}
  if self.seq.mode==Mode::Idle||matches!(self.set_op.as_ref(),Some(SetOperation::Load(..))){return;}
  let clock=crate::clock::Clock::shared();let snap=clock.snap();
  let mut baseline=[0u32;23];baseline[0]=20+self.transition as u32;baseline[1]=300+self.crossfade as u32;
  for i in 0..9{baseline[i+2]=2000+i as u32*101+self.fx[i] as u32;}
  baseline[11]=7300+self.video_opacity as u32;baseline[12]=7220+self.video_mode as u32;
  for d in 0..2{baseline[13+d]=generator_command(d,self.gen_mode[d]);for p in 0..4{baseline[15+d*4+p]=8100+(d*4+p) as u32*101+self.gen_params[d][p] as u32;}}
  let due=self.seq.advance(clock.beat_now(),snap.running,snap.epoch,clock.bar_beats(),&baseline);
  for cmd in due{self.send_raw(cmd);}
 }
 fn modulation_tick(&mut self){
  if self.child.is_none()||!self.dual||matches!(self.set_op.as_ref(),Some(SetOperation::Load(..))){return;}
  if self.mod_at.elapsed()<Duration::from_millis(28){return;}
  self.mod_at=std::time::Instant::now();
  let b=modulation::bands();let clock=crate::clock::Clock::shared();
  let beat=clock.beat_now();let bar=clock.bar_beats().max(1.);
  let wave=|period:f64|if clock.running(){(std::f64::consts::TAU*beat/period).sin() as f32}else{0.};
  let input=if self.input_at.elapsed()<Duration::from_millis(250){self.mod_input}else{[0.;6]};
  self.mod_sources=[0.,b[0],b[1],b[2],b[3],wave(1.),wave(bar),wave(2.*bar),input[0],input[1],input[2],input[3],input[4],input[5],self.matrix.macro_value as f32/100.];
  let offsets=self.matrix.offsets(&self.mod_sources);
  if let Some(latest)=&self.mod_latest{*latest.lock().unwrap()=offsets;}
 }
 fn cue(&mut self,cmd:u32){
  // Bind a queued cue to the deck chosen when the performer pressed it.
  let cmd=1000+self.deck as u32*500+cmd;
  let clock=crate::clock::Clock::shared();let snap=clock.snap();
  if self.quantize&&snap.running{
   self.pending=Some((cmd,clock.beat_now().floor()+1.0,snap.epoch));self.status="Cue queued for next beat".into();
  }else if self.send(cmd){self.status="LIVE • cue sent".into();}
 }
 fn poll(&mut self){
  let messages=self.feedback.as_ref().map(|rx|rx.try_iter().collect::<Vec<_>>()).unwrap_or_default();
  for line in messages{
   if line.starts_with("MILKSET\t"){self.set_reply(&line);continue;}
   if line.starts_with("MILKCAPS\t"){let f=line.splitn(3,'\t').collect::<Vec<_>>();if f.len()==3{self.native_status=format!("V{} • {}",f[1],f[2]);}continue;}
   if line.starts_with("MILKGEN\t"){
    let f=line.split('\t').collect::<Vec<_>>();
    if f.len()==11{if self.native_status=="WAITING FOR V10 HELPER"{self.native_status="V10 • CAPABILITY UNKNOWN".into();}for d in 0..2{self.gen_mode[d]=f[1+d*5].parse::<usize>().unwrap_or(0).min(9);for p in 0..4{self.gen_params[d][p]=f[2+d*5+p].parse::<usize>().unwrap_or(0).min(100);}}}
    continue;
   }
   if line.starts_with("MILKVIDEO\t"){
    let f=line.split('\t').collect::<Vec<_>>();
    if f.len()==15{self.video_visible=f[1]=="1";self.video_running=f[2]=="1";self.video_slot=f[3].parse::<i32>().unwrap_or(-1).clamp(-1,7);self.video_opacity=f[4].parse::<usize>().unwrap_or(100).min(100);self.video_mode=f[5].parse::<usize>().unwrap_or(0).min(5);self.video_status=f[6].into();for i in 0..8{self.video_names[i]=f[7+i].into();}}
    continue;
   }
   if line.starts_with("MILKFX\t"){
    let fields=line.split('\t').collect::<Vec<_>>();
    if fields.len()==12{self.fx_bypass=fields[1]=="1";self.fx_reactive=fields[2]=="1";for i in 0..9{self.fx[i]=fields[i+3].parse::<usize>().unwrap_or(0).min(100);}}
    continue;
   }
   let fields=line.splitn(11,'\t').collect::<Vec<_>>();
   if fields.len()==11{
    self.blackout=fields[1]=="1";self.freeze=fields[2]=="1";self.hard=fields[3]=="1";
    if let Ok(v)=fields[4].parse::<usize>(){self.transition=v.min(4);}
    self.deck=fields[5].parse::<usize>().unwrap_or(0).min(1);
    self.crossfade=fields[6].parse::<usize>().unwrap_or(0).min(100);
    self.dual=fields[7]=="1";self.preview=fields[8]=="1";self.preset=fields[9].into();self.preset_b=fields[10].into();
   }
  }
  if self.child.as_mut().is_some_and(|c|matches!(c.try_wait(),Ok(Some(_)))){
   self.stop();self.status="Output closed — select output to reopen".into();return;
  }
  if let Some((cmd,beat,epoch))=self.pending{
   let clock=crate::clock::Clock::shared();let snap=clock.snap();
   if !snap.running||snap.epoch!=epoch||clock.beat_now()>=beat{
    if self.send(cmd){self.pending=None;self.status="LIVE • cue sent".into();}
   }
  }
  self.sequence_tick();self.modulation_tick();
 }
 fn pad(&mut self,i:usize){
  match i{
   0..=7=>{if self.save{if self.send(1000+self.deck as u32*500+200+i as u32){self.save=false;self.status=format!("Cue {} store sent",i+1);}}else{self.cue(100+i as u32);}},
   8=>self.cue(1),9=>self.cue(2),10=>self.cue(3),
   11=>{if self.send(4){self.blackout=!self.blackout;}},
   12=>{if self.send(5){self.freeze=!self.freeze;}},
   13=>{if self.send(6){self.hard=!self.hard;}},
   14=>{self.quantize=!self.quantize;if !self.quantize{if let Some((cmd,_,_))=self.pending.take(){self.send(cmd);}}},
   15=>self.save=!self.save,_=>{},
  }
 }
 fn stop(&mut self){
  self.demo.stop();
  self.seq.stop();self.overwrite_armed=false;self.mod_input=[0.;6];self.mod_latest=None;modulation::reset_audio();
  let pending_set=self.set_op.take();self.control=None;self.feedback=None;*THUMBS.lock().unwrap()=[None,None,None];self.video_visible=false;self.video_running=false;self.video_status="STOPPED".into();self.native_status="OUTPUT STOPPED".into();self.preset.clear();self.preset_b.clear();self.dual=false;self.preview=false;self.pending=None;self.held=[false;16];
  if let Some(mut child)=self.child.take(){ACTIVE.store(false,Ordering::Release);*TX.lock().unwrap()=None;let _=child.kill();let _=child.wait();}
  if let Some(op)=pending_set{if let SetOperation::Save(i)=op{sets::discard_stage(&self.set_root,i);}self.set_note="Output closed during set operation; check slot".into();self.refresh_sets();}
 }
}
impl Drop for Milk {fn drop(&mut self){self.stop();}}
impl App for Milk {
 fn audio_processor(&mut self)->Option<Box<dyn crate::audio::AudioProcessor>>{Some(Box::new(demo::Demo::new(Arc::clone(&self.demo))))}
 fn on_enter(&mut self){self.start();self.send(13);}
 fn on_exit(&mut self){self.held=[false;16];if self.child.is_some(){self.send(14);}}
 fn on_performance_blur(&mut self){self.mod_input=[0.;6];self.on_exit();}
 fn slint_pointer_pick(&mut self,x:f32,y:f32){
  if self.set_op.is_some()&&!matches!(x as i32,11|26|183){return;}
  match x as i32{
   0..=15=>self.pad(x as usize),
   20=>{if self.send(9){self.deck=0;}},21=>{if self.dual&&self.send(10){self.deck=1;}},
   22=>{if self.dual{self.send(12);}},23=>{if self.dual{let v=(y.round() as i32).clamp(0,100) as usize;if self.send(300+v as u32){self.crossfade=v;}}},
   24=>{if self.dual{self.send(11);}},25=>{self.start();if self.child.is_some(){self.send(13);}},26=>{self.stop();self.status="Output stopped".into();},
   27=>{let v=(y.round() as i32).clamp(0,4) as usize;if self.send(20+v as u32){self.transition=v;}},
   28=>{self.send(13);},29=>{self.send(14);},
   40..=48=>{let i=x as usize-40;let value=(y.round() as i32).clamp(0,100) as usize;if self.dual&&value!=self.fx[i]&&self.send(2000+i as u32*101+value as u32){self.fx[i]=value;}},
   49=>{if self.dual&&self.send(3000){self.fx_bypass=!self.fx_bypass;}},50=>{if self.dual&&self.send(3001){self.fx_reactive=!self.fx_reactive;}},51=>{if self.dual&&self.send(3002){self.fx=[0;9];self.fx_bypass=false;}},
   60=>{if self.dual{self.pending=None;self.seq.arm(true);}},61=>{if self.dual&&!self.seq.events.is_empty(){self.pending=None;self.seq.arm(false);}},62=>{self.seq.stop();self.pending=None;},63=>{if self.seq.mode==Mode::Idle{self.seq.clear();}},64=>{self.seq.set_bars((y.round() as i32).clamp(1,8) as usize,crate::clock::Clock::shared().bar_beats());},65=>{let clock=crate::clock::Clock::shared();if !clock.running(){clock.start();}},
   70=>{self.set_selected=(y.round() as i32).clamp(0,7) as usize;self.overwrite_armed=false;self.set_note=format!("Selected set {}",self.set_selected+1);},71=>self.save_set(),72=>self.load_set(),73=>{self.overwrite_armed=false;self.refresh_sets();self.set_note="Slots refreshed".into();},
   80..=87=>{let i=x as usize-80;self.matrix.routes[i].source=(self.matrix.routes[i].source+1)%SOURCES.len();},
   90..=97=>{let i=x as usize-90;self.matrix.routes[i].dest=(self.matrix.routes[i].dest+1)%DESTS;},
   100..=107=>{self.matrix.routes[x as usize-100].depth=(y.round() as i32).clamp(-100,100) as i16;},
   108=>{self.matrix.enabled=!self.matrix.enabled;},109=>{self.matrix.macro_value=(y.round() as i32).clamp(0,100) as u8;},
   110..=117=>{self.matrix.routes[x as usize-110]=modulation::Route::default();},
   120..=127=>{let i=x as usize-120;self.matrix.routes[i].source=(self.matrix.routes[i].source+SOURCES.len()-1)%SOURCES.len();},
   130..=137=>{let i=x as usize-130;self.matrix.routes[i].dest=(self.matrix.routes[i].dest+DESTS-1)%DESTS;},
   140..=147=>{let i=x as usize-140;if self.dual&&self.video_names[i]!="EMPTY"{self.send(7200+i as u32);}},
   148=>{if self.dual{self.send(7210);}},149=>{if self.dual{self.send(7211);}},
   150=>{if self.dual{let v=(y.round() as i32).clamp(0,100) as usize;if v!=self.video_opacity&&self.send(7300+v as u32){self.video_opacity=v;}}},
   151..=156=>{if self.dual{let mode=x as usize-151;if self.send(7220+mode as u32){self.video_mode=mode;}}},
   160..=169=>{if self.dual{self.send(generator_command(self.deck,x as usize-160));}},
   170..=173=>{if self.dual{let p=x as usize-170;let v=(y.round() as i32).clamp(0,100) as usize;if self.gen_params[self.deck][p]!=v&&self.send(8100+(self.deck*4+p) as u32*101+v as u32){self.gen_params[self.deck][p]=v;}}},
   175=>{if self.dual{self.send_raw(8014);}},
   180..=182=>{self.start();if self.child.is_some(){self.demo.play(x as usize-180);}},183=>self.demo.stop(),184=>{self.demo.volume.store((y.round() as i32).clamp(0,100) as u32,Ordering::Relaxed);},_=>{}
  }
 }
 fn needs_background_audio(&self)->bool{self.child.is_some()}
 fn background_tick(&mut self){self.poll();}
 fn silence(&mut self){self.stop();self.status="Output stopped".into();}
 fn supports_pad_lock(&self)->bool{true}
 fn hint(&self)->String{"PADS 1–8 CUES • 9–16 PERFORMANCE".into()}
 fn tick(&mut self,input:&Input){
  let vel=input.midi_keys.0.iter().copied().max().unwrap_or(0) as f32/127.;
  let pressure=input.pad_pressure.iter().copied().fold(0.0f32,f32::max);
  self.mod_input=if input.performance_off{[0.;6]}else{[input.hands[1],input.mod_wheel,input.aftertouch,input.pitch_bend,vel,pressure]};
  self.input_at=std::time::Instant::now();
  self.poll();
  if self.set_op.is_some(){if input.grid[11]&&!self.held[11]{self.pad(11);}self.held=input.grid;return;}
  self.selected=(self.selected as i32+input.navigation_steps).clamp(0,24) as usize;
  for i in 0..16{if input.grid[i]&&!self.held[i]{self.pad(i);}}
  self.held=input.grid;
  if self.selected==1&&input.knob2!=0{
   let next=(self.transition as i32+input.knob2).clamp(0,4) as usize;
   if next!=self.transition&&self.send(20+next as u32){self.transition=next;}
  }
  if self.selected==22&&input.knob2!=0&&self.dual{
   let next=(self.crossfade as i32+input.knob2*2).clamp(0,100) as usize;
   if next!=self.crossfade&&self.send(300+next as u32){self.crossfade=next;}
  }
  if input.nav_select||input.knob1_press{
   match self.selected{0=>{if self.child.is_none(){self.start();}},1=>{let next=(self.transition+1)%5;if self.send(20+next as u32){self.transition=next;}},2..=17=>self.pad(self.selected-2),18=>{self.stop();self.status="Output stopped".into();},19=>{if self.send(9){self.deck=0;}},20=>{if self.dual&&self.send(10){self.deck=1;}},21=>{if self.dual{self.send(12);}},22=>{if self.dual{let next=if self.crossfade<50{100}else{0};if self.send(300+next as u32){self.crossfade=next;}}},23=>{if self.dual{self.send(11);}},24=>{if self.dual&&self.send(8){self.deck^=1;}},_=>{}}
  }
 }
 fn slint_selected(&self)->usize{self.selected}
 fn slint_rows(&self)->Vec<(String,String,bool)>{
  let mut rows=vec![("MILK / OUTPUT".into(),if self.preset.is_empty(){self.status.clone()}else{format!("{} | {}",self.status,self.preset)},false),("Blend duration".into(),["0.25 s","0.5 s","1 s","2 s","4 s"][self.transition].into(),false)];
  for (i,label) in PAD_LABELS.iter().enumerate(){
   let state=match i{0..=7=>if self.save{"STORE"}else{"RECALL"},11=>if self.blackout{"ON"}else{"OFF"},12=>if self.freeze{"ON"}else{"OFF"},13=>if self.hard{"ON"}else{"OFF"},14=>if self.quantize{"NEXT BEAT"}else{"IMMEDIATE"},15=>if self.save{"ARMED"}else{"OFF"},_=>"TRIGGER"};
   rows.push((format!("{:02}  {}",i+1,label),state.into(),false));
  }
  rows.push(("STOP OUTPUT".into(),"SELECT".into(),false));
  rows.push(("DECK A / SELECT".into(),self.preset.clone(),false));
  rows.push(("DECK B / SELECT".into(),self.preset_b.clone(),false));
  rows.push(("AUTO MIX".into(),"SELECT • transition duration".into(),false));
  rows.push(("CROSSFADER".into(),format!("{}% B",self.crossfade),false));
  rows.push(("CUE PREVIEW".into(),if self.preview{"OPEN"}else{"CLOSED"}.into(),false));
  rows.push(("CONTROL DECK".into(),if self.deck==0{"A"}else{"B"}.into(),false));
  for (i,label) in FX_LABELS.iter().enumerate(){rows.push((label.to_string(),self.fx[i].to_string(),false));}
  rows.push(("FX BYPASS".into(),if self.fx_bypass{"ON"}else{"OFF"}.into(),false));
  rows.push(("FX AUDIO".into(),if self.fx_reactive{"ON"}else{"OFF"}.into(),false));
  rows.push(("FX AVAILABLE".into(),if self.dual{"YES"}else{"NO"}.into(),false));
  rows.push(("SEQ MODE".into(),self.seq.label().into(),false));
  rows.push(("SEQ BARS".into(),self.seq.bars.to_string(),false));
  rows.push(("SEQ EVENTS".into(),self.seq.events.len().to_string(),false));
  let clock=crate::clock::Clock::shared();let beat=self.seq.position as f32/24.0;
  rows.push(("SEQ POSITION".into(),format!("{:.2} / {:.2} beats",beat,self.seq.ticks as f32/24.0),false));
  let cursor=(self.seq.position as u64*16/self.seq.ticks.max(1) as u64).min(15) as usize;
  for (i,filled) in self.seq.cells().into_iter().enumerate(){let v=if i==cursor&&matches!(self.seq.mode,Mode::Record|Mode::Play){"PLAYHEAD"}else if filled{"EVENT"}else{"EMPTY"};rows.push((format!("SEQ CELL {}",i+1),v.into(),false));}
  rows.push(("SEQ CLOCK".into(),format!("{:.1} BPM • {}",clock.bpm(),if clock.running(){"RUNNING"}else{"STOPPED"}),false));
  rows.push(("SET SELECTED".into(),(self.set_selected+1).to_string(),false));
  rows.push(("SET STATUS".into(),self.set_note.clone(),false));
  rows.push(("SET BUSY".into(),if self.set_op.is_some(){"YES"}else{"NO"}.into(),false));
  rows.push(("SET OVERWRITE".into(),if self.overwrite_armed{"YES"}else{"NO"}.into(),false));
  for (i,label) in self.set_slots.iter().enumerate(){rows.push((format!("SET {}",i+1),label.clone(),false));}
  rows.push(("MOD MATRIX".into(),if self.matrix.enabled{"ON"}else{"OFF"}.into(),false));
  rows.push(("MOD MACRO".into(),self.matrix.macro_value.to_string(),false));
  for (i,r) in self.matrix.routes.iter().enumerate(){
   rows.push((format!("MOD {} SOURCE",i+1),SOURCES[r.source].into(),false));
   rows.push((format!("MOD {} DEST",i+1),DEST_NAMES[r.dest].into(),false));
   rows.push((format!("MOD {} DEPTH",i+1),r.depth.to_string(),false));
   rows.push((format!("MOD {} SIGNAL",i+1),format!("{:+.0}%",self.mod_sources[r.source]*100.),false));
  }
  rows.push(("VIDEO VISIBLE".into(),if self.video_visible{"YES"}else{"NO"}.into(),false));
  rows.push(("VIDEO RUNNING".into(),if self.video_running{"YES"}else{"NO"}.into(),false));
  rows.push(("VIDEO SLOT".into(),self.video_slot.to_string(),false));
  rows.push(("VIDEO OPACITY".into(),self.video_opacity.to_string(),false));
  rows.push(("VIDEO MODE".into(),self.video_mode.to_string(),false));
  rows.push(("VIDEO STATUS".into(),self.video_status.clone(),false));
  for (i,name) in self.video_names.iter().enumerate(){rows.push((format!("CLIP {}",i+1),name.clone(),false));}
  rows.push(("GEN MODE A".into(),self.gen_mode[0].to_string(),false));
  rows.push(("GEN MODE B".into(),self.gen_mode[1].to_string(),false));
  for (p,name) in ["SPEED","DETAIL","COLOUR","REACTION"].iter().enumerate(){rows.push((format!("GEN {name}"),self.gen_params[self.deck][p].to_string(),false));}
  rows.push(("DEMO TRACK".into(),self.demo.selected.load(Ordering::Relaxed).to_string(),false));
  rows.push(("DEMO LEVEL".into(),self.demo.volume.load(Ordering::Relaxed).to_string(),false));
  for (i,name) in demo::NAMES.iter().enumerate(){rows.push((format!("DEMO {}",i+1),if self.demo.available(i){name.to_string()}else{"NOT INSTALLED".into()},false));}
  rows.push(("NATIVE STATUS".into(),self.native_status.clone(),false));
  rows
 }
 fn slint_row_shapes(&self)->Vec<crate::app::RowShape>{
  use crate::app::RowShape as S;
  let rows=self.slint_rows();let mut shapes=crate::app::shapes_from_text(&rows);
  for (i,(label,_,_)) in rows.iter().enumerate(){shapes[i]=match label.as_str(){
   "Blend duration"=>S::choice(self.transition,5),
   "CROSSFADER"=>S::slider(self.crossfade as f32,0.,100.),
   "SEQ BARS"=>S::choice(self.seq.bars.saturating_sub(1) as usize,8),
   "SEQ EVENTS"|"SEQ POSITION"|"SEQ CLOCK"|"VIDEO SLOT"|"DEMO TRACK"=>S::Readout,
   "SET SELECTED"=>S::choice(self.set_selected,8),
   "MOD MACRO"=>S::slider(self.matrix.macro_value as f32,0.,100.),
   "VIDEO OPACITY"=>S::slider(self.video_opacity as f32,0.,100.),
   "VIDEO MODE"=>S::choice(self.video_mode,6),
   "GEN MODE A"=>S::choice(self.gen_mode[0],10),
   "GEN MODE B"=>S::choice(self.gen_mode[1],10),
   "DEMO LEVEL"=>S::slider(self.demo.volume.load(Ordering::Relaxed) as f32,0.,100.),
   name if FX_LABELS.contains(&name)=>S::slider(self.fx[FX_LABELS.iter().position(|x|*x==name).unwrap()] as f32,0.,100.),
   name if name.starts_with("MOD ")&&name.ends_with(" DEPTH")=>{
    let k=name.split_whitespace().nth(1).and_then(|n|n.parse::<usize>().ok()).unwrap_or(1)-1;
    S::slider(self.matrix.routes[k].depth as f32,-100.,100.)
   },
   name if ["GEN SPEED","GEN DETAIL","GEN COLOUR","GEN REACTION"].contains(&name)=>{
    let k=["GEN SPEED","GEN DETAIL","GEN COLOUR","GEN REACTION"].iter().position(|x|*x==name).unwrap();
    S::slider(self.gen_params[self.deck][k] as f32,0.,100.)
   },
   _=>shapes[i].clone(),
  };}shapes
 }
 fn grid_led_overlay(&self)->[crate::led_output::PadColor;16]{
  use crate::led_output::PadColor::*;
  let mut pads=[Blue;16];
  for p in &mut pads[8..11]{*p=Green;}
  pads[11]=if self.blackout{Red}else{Yellow};pads[12]=if self.freeze{Red}else{Yellow};
  pads[13]=if self.hard{Red}else{Yellow};pads[14]=if self.quantize{Green}else{Off};pads[15]=if self.save{Red}else{Off};pads
 }
 fn draw(&mut self,fb:&mut FrameBuffer){
  use embedded_graphics::{prelude::*,pixelcolor::Rgb565,mono_font::MonoTextStyle,text::Text};
  let _=fb.clear(Rgb565::BLACK);
  let style=MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12,Rgb565::WHITE);
  let _=Text::new("MILK / projectM",Point::new(10,20),style).draw(fb);
  let _=Text::new(&self.status,Point::new(10,40),style).draw(fb);
 }
}
pub fn create(ctx: &crate::app::AppContext,_id:&str)->Box<dyn App>{let _=ctx;Box::new(Milk{demo:demo::DemoBank::load(),child:None,control:None,feedback:None,preset:String::new(),preset_b:String::new(),deck:0,crossfade:0,dual:false,preview:false,status:"SELECT to open".into(),selected:0,held:[false;16],save:false,quantize:false,hard:false,freeze:false,blackout:false,transition:2,pending:None,fx:[0;9],fx_bypass:false,fx_reactive:true,seq:Sequence::default(),set_root:sets::root(),set_slots:std::array::from_fn(|_|"EMPTY".into()),set_selected:0,set_op:None,set_note:"Select a slot to save or recall".into(),overwrite_armed:false,matrix:Matrix::default(),mod_input:[0.;6],mod_sources:[0.;15],mod_latest:None,mod_at:std::time::Instant::now(),input_at:std::time::Instant::now(),native_status:"OUTPUT STOPPED".into(),gen_mode:[0;2],gen_params:[[45,50,25,65];2],video_visible:false,video_running:false,video_slot:-1,video_opacity:100,video_mode:0,video_status:"STOPPED".into(),video_names:std::array::from_fn(|_|"EMPTY".into())})}
