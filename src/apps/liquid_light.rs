use crate::{app::{App,Input},display::FrameBuffer};
use std::{io::{Write,BufRead,BufReader,Read},path::PathBuf,process::{Child,Command,Stdio},sync::{Mutex,mpsc::{self,SyncSender}}};
use std::{cell::RefCell,sync::atomic::{AtomicBool,AtomicU32,Ordering},time::{Instant,Duration}};
static AUDIO_ACTIVE:AtomicBool=AtomicBool::new(false);
static AUDIO_SEQ:AtomicU32=AtomicU32::new(0);
static AUDIO_BANDS:[AtomicU32;4]=[const {AtomicU32::new(0)};4];
thread_local!{static FILTER:RefCell<[f32;7]>=RefCell::new([0.;7]);}
// Lightweight envelope bands on the master mix. No allocation, locks,
// subprocess calls or FFT on the audio thread.
pub fn tap(buffer:&[f32],channels:usize,sample_rate:f32){
 if !AUDIO_ACTIVE.load(Ordering::Relaxed)||channels==0||!sample_rate.is_finite()||sample_rate<8000.{return;}
 let alpha=|hz:f32|1.-(-6.2831853*hz/sample_rate).exp();
 let a=[alpha(75.),alpha(240.),alpha(2500.)];
 FILTER.with(|f|{let mut f=f.borrow_mut();let mut energy=[0.;4];let mut count=0.;
  for frame in buffer.chunks_exact(channels){let x=frame.iter().copied().sum::<f32>()/channels as f32;if !x.is_finite(){continue;}
   for k in 0..3{let old=f[k];f[k]=old+a[k]*(x-old);}
   let bands=[f[0],f[1]-f[0],f[2]-f[1],x-f[2]];
   for k in 0..4{energy[k]+=bands[k]*bands[k];}count+=1.;
  }
  if count>0.{for k in 0..4{let target=((energy[k]/count).sqrt()*[5.,6.,7.,9.][k]).clamp(0.,1.);let rate=if target>f[3+k]{0.7}else{0.18};let old=f[3+k];f[3+k]=old+(target-old)*rate;AUDIO_BANDS[k].store(f[3+k].to_bits(),Ordering::Relaxed);}AUDIO_SEQ.fetch_add(1,Ordering::Release);}
 });
}
pub const THUMB_W:u32=640;pub const THUMB_H:u32=360;
static PREVIEW:Mutex<Option<Vec<u8>>>=Mutex::new(None);
pub fn take_preview()->Option<Vec<u8>>{PREVIEW.lock().ok()?.take()}
// The panel consumes PREVIEW with take_preview(); the 4K viewer and any other reader (DJ visuals)
// look at LATEST instead, which is never taken, so nobody steals a frame from anybody.
static LATEST:Mutex<Option<(u64,std::sync::Arc<Vec<u8>>)>>=Mutex::new(None);
/// Newest projector frame, RGB 8-bit THUMB_W x THUMB_H, with a counter that rises on every new frame.
/// `None` while the projector is stopped or has not produced a picture yet.
pub fn latest_frame()->Option<(u64,std::sync::Arc<Vec<u8>>)>{LATEST.lock().ok()?.clone()}
fn publish_frame(pixels:&[u8]){
 if let Ok(mut l)=LATEST.lock(){let n=l.as_ref().map_or(1,|(n,_)|n+1);*l=Some((n,std::sync::Arc::new(pixels.to_vec())));}
}
fn receive_preview(out:std::process::ChildStdout,feedback:mpsc::Sender<String>){
 let mut reader=BufReader::new(out);
 let mut first_frame=false;
 loop{
  let mut header=String::new();if reader.read_line(&mut header).unwrap_or(0)==0{break;}
  if header.starts_with("LLSTATUS\t")||header.starts_with("LLLOADED\t"){let _=feedback.send(header);continue;}
  let mut f=header.trim_end().split('\t');
  if f.next()!=Some("MILKRGB")||f.next()!=Some("0"){continue;}
  let size=(THUMB_W*THUMB_H*3) as usize;
  if f.next().and_then(|v|v.parse::<usize>().ok())!=Some(size){break;}
  let mut pixels=vec![0;size];if reader.read_exact(&mut pixels).is_err(){break;}
  if !first_frame&&pixels.iter().any(|&v|v!=0){first_frame=true;let _=feedback.send("LLFRAME\n".into());}
  publish_frame(&pixels);if let Ok(mut p)=PREVIEW.lock(){*p=Some(pixels);}
 }
}
struct LiquidLight{
 child:Option<Child>,tx:Option<SyncSender<String>>,selected:usize,held:[bool;16],
 native_bank_mode:bool, bank:usize, focus:usize, chapter_banks:[usize;8],
 speed:i32,viscosity:i32,density:i32,zoom:i32,grain:i32,palette:usize,view:usize,pause:bool,black:bool,agitation:i32,status:String,plate:usize,ripple:i32,wheel:i32,layer:i32,mirror:usize,
 preset:usize,material:[i32;6],optics:[i32;10],macro_mode:usize,dye:usize,drop_size:i32,spread:i32,drop_x:i32,drop_y:i32,physical:bool,merging:i32,tension:i32,carrier:usize,recipe:usize,interaction:[i32;4],target_plate:usize,overlap:usize,gap:i32,mobility:i32,flow:[i32;3],detail:[i32;2],rgb:[i32;3],custom:bool,pressure_solver:bool,viscosity_ratio:i32,injection_pressure:i32,film_look:usize,film_amount:i32,film_finish:[i32;3],lab:[i32;5],mod_amount:i32,video_amount:i32,video_mode:usize,set_slot:usize,surface:usize,meniscus:i32,contact:i32,morphology:i32,rounding:i32,settling:i32,drainage:i32,surface_flow:i32,interference:i32,extension:i32,stretch_angle:i32,stretch_radius:i32,detail_transport:i32,dish_density:i32,last_mod:Instant,gesture:f32,midi:f32,routes:[i32;7],audio_seq:u32,audio_seen:Instant,feedback:Option<mpsc::Receiver<String>>,projector_error:std::sync::Arc<Mutex<Option<String>>>,audio_packet:Option<std::sync::Arc<Mutex<Option<String>>>>
}
// Must agree with LiquidPanel's bank-rows and detail-rows. The original rows are not renumbered.
const CONTROL_BANKS:[&[usize];16]=[&[6,1,2,40,41,80],&[47,106,95,97,51,52],&[64,65,66,71,72,73],&[53,94,15,62,63,74],&[86,87,88,89,90,91,92],&[75,76,77,78,79,69],&[15,81,100,80,95,6],&[5,12,16,21,38,93],&[3,17,18,19,20,44],&[42,43,48,45,46,54],&[22,23,24,25,26,27],&[4,7,28,29,30,13],&[31,32,33,34,35,36,37],&[57,58,67,68,14],&[59,60,61,96,98,99],&[101,102,103,104,105]];
const CHOICE_COUNTS:[usize;3]=[13,7,8];
const BANK_CHAPTER:[usize;19]=[0,2,1,4,7,2,7,3,1,6,4,4,3,2,0,0,6,5,6];
const CHAPTER_DEFAULTS:[usize;8]=[0,8,1,7,3,17,16,4];
const MODES:[&str;3]=["CLASSIC PLATES","FLUORESCENT MACRO","MATERIAL FIELD"];
const CARRIERS:[&str;6]=["OIL DYE","WATER DYE","CLEAR DISPLACER","DENSE ABSORBER","AIR POCKET","HALO DYE"];
const RECIPES:[&str;13]=["COBALT / MAGENTA","AMBER / VIOLET","JADE / CRIMSON","OPEN PLATE","AMBER / PETROL","OXIDISED IRON","DUSTY ROSE / PLUM","SILVER / SAGE","MOLTEN COPPER","CHEMICAL OCEAN","SILVER NITRATE","PSYCHEDELIC REVERSAL","INDIAN INK"];
const INTERACTION:[&str;4]=["diffusion","bleed","materialdepth","materialedge"];
const DYES:[&str;24]=["HOT PINK","CYAN","COBALT","LIME","YELLOW","ORANGE","RED","VIOLET","BLACK","PALE CREAM","JADE","ROSE","BURNT SIENNA","OLD GOLD","OCHRE","PETROL","PRUSSIAN BLUE","OLIVE","OXBLOOD","DUSTY PLUM","FADED VIOLET","TERRACOTTA","SEPIA","AGED CREAM"];
const SURFACES:[&str;5]=["COMBINED","PLATE A","PLATE B","DUAL A / B","TRIPLE A / B / MIX"];
const VIEWS:[&str;3]=["ROUND","FULL FRAME","ROUNDED FRAME"];
const PRESETS:[&str;6]=["CLASSIC WHEEL","HEAVY OIL","PETRI BLOOM","TWIN PROJECTOR","MIRROR WHEEL","STAGE MONSTER"];
const MATERIAL:[&str;6]=["branching","bubbles","wetedge","sediment","hotspot","bloom"];
const OPTICS:[&str;10]=["feather","roundness","vignette","offsetx","offsety","layerscale","layerrotation","layerdensity","layerspeed","layerviscosity"];
const OPTICS_LIMITS:[(i32,i32);10]=[(2,250),(20,480),(0,100),(-30,30),(-30,30),(50,200),(-314,314),(20,200),(0,200),(0,100)];
const PLATES:[&str;3]=["CLASSIC","FAST CURVED","SLOW FLOAT"];
const MIRRORS:[&str;3]=["OFF","FOUR-FOLD","SIX-FOLD"];
const PALETTES:[&str;4]=["BLUE / RED / AMBER","CYAN / MAGENTA / YELLOW","BLUE / ORANGE / GREEN","TURQUOISE / RED / GOLD"];
impl LiquidLight{
 fn send(&mut self,s:String){if let Some(tx)=&self.tx{if tx.try_send(s).is_err(){self.status="Control queue busy".into();}}}
 fn set(&mut self,k:&str,v:f32){self.send(format!("{k} {v}\n"));}
 fn stop(&mut self){AUDIO_ACTIVE.store(false,Ordering::Relaxed);self.feedback=None;self.audio_packet=None;self.tx=None;if let Some(mut c)=self.child.take(){let deadline=Instant::now()+Duration::from_millis(150);while Instant::now()<deadline{if matches!(c.try_wait(),Ok(Some(_))){break;}std::thread::sleep(Duration::from_millis(5));}if !matches!(c.try_wait(),Ok(Some(_))){let _=c.kill();let _=c.wait();}}self.status="Stopped".into();if let Ok(mut p)=PREVIEW.lock(){*p=None;}if let Ok(mut l)=LATEST.lock(){*l=None;}}
 fn start(&mut self){
  if self.child.is_some(){return;}
  let dir=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/liquid-light");
  let exe=std::env::var_os("ROVE_LIQUID_HELPER").map(PathBuf::from).unwrap_or_else(||dir.join("build/rove-liquid-light"));
  let mut c=match Command::new(&exe).arg(dir).arg("--control").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn(){Ok(c)=>c,Err(e)=>{eprintln!("LIQUID LIGHT cannot launch {}: {e}. Build it with tools/liquid-light/build.sh (needs SDL2 and OpenGL), or set ROVE_LIQUID_HELPER.",exe.display());self.status=format!("Projector not built: run tools/liquid-light/build.sh ({e})");return;}};
  self.projector_error=std::sync::Arc::new(Mutex::new(None));
  let errors=self.projector_error.clone();
  if let Some(err)=c.stderr.take(){std::thread::spawn(move||{
   for line in BufReader::new(err).lines().map_while(Result::ok){
    eprintln!("{line}");
    if !line.trim().is_empty(){if let Ok(mut last)=errors.lock(){*last=Some(line.chars().take(240).collect());}}
   }
  });}
  let Some(mut stdin)=c.stdin.take()else{let _=c.kill();let _=c.wait();return;};
  let(tx,rx)=mpsc::sync_channel::<String>(256);
  let audio_packet=std::sync::Arc::new(Mutex::new(None::<String>));let worker_packet=audio_packet.clone();
  self.audio_packet=Some(audio_packet);
  std::thread::spawn(move||{
   loop{
    match rx.recv_timeout(Duration::from_millis(8)){
     Ok(s)=>{if stdin.write_all(s.as_bytes()).is_err(){break;}},
     Err(mpsc::RecvTimeoutError::Disconnected)=>break,
     Err(mpsc::RecvTimeoutError::Timeout)=>{}
    }
    let packet=worker_packet.lock().ok().and_then(|mut p|p.take());
    if let Some(s)=packet{if stdin.write_all(s.as_bytes()).is_err(){break;}}
   }
  });
  let (feedback,rx)=mpsc::channel();if let Some(out)=c.stdout.take(){std::thread::spawn(move||receive_preview(out,feedback));}self.feedback=Some(rx);
  self.child=Some(c);self.tx=Some(tx);AUDIO_ACTIVE.store(true,Ordering::Relaxed);self.status="Starting projector — waiting for image".into();
  self.sync();
 }
 fn sync(&mut self){self.set("speed",self.speed as f32/100.);self.set("viscosity",self.viscosity as f32/100.);self.set("density",self.density as f32/100.);self.set("zoom",self.zoom as f32/100.);self.set("grain",self.grain as f32/1000.);self.set("palette",self.palette as f32);self.set("view",self.view as f32);self.set("pause",self.pause as u8 as f32);self.set("blackout",self.black as u8 as f32);self.set("agitation",self.agitation as f32/100.);self.set("plate",self.plate as f32);self.set("ripple",self.ripple as f32/100.);self.set("wheel",self.wheel as f32/100.);self.set("layer",self.layer as f32/100.);self.set("mirror",self.mirror as f32);
  for i in 0..MATERIAL.len(){self.set(MATERIAL[i],self.material[i] as f32/100.);}
  for i in 0..OPTICS.len(){self.sync_optic(i);}
  self.set("macro",self.macro_mode as f32);self.set("dye",self.dye as f32);if self.custom{self.send_rgb();}self.set("dropsize",self.drop_size as f32/1000.);self.set("spread",self.spread as f32/100.);self.set("physical",self.physical as u8 as f32);self.set("merge",self.merging as f32/100.);self.set("tension",self.tension as f32/100.);self.set("carrier",self.carrier as f32);self.set("recipe",self.recipe as f32);for k in 0..4{self.set(INTERACTION[k],self.interaction[k] as f32/100.);}
  self.set("targetplate",self.target_plate as f32);self.set("overlap",self.overlap as f32);self.set("glassgap",self.gap as f32/100.);self.set("mobility",self.mobility as f32/100.);for k in 0..3{self.set(["fingering","marangoni","filament"][k],self.flow[k] as f32/100.);}
  for k in 0..2{self.set(["micrograin","capillary"][k],self.detail[k] as f32/100.);}
  self.set("solver",self.pressure_solver as u8 as f32);self.set("viscosityratio",self.viscosity_ratio as f32/10.);self.set("injectionpressure",self.injection_pressure as f32/100.);self.set("filmlook",self.film_look as f32);self.set("filmamount",self.film_amount as f32/100.);for k in 0..3{self.set(["halation","filmgrain","lampdrift"][k],self.film_finish[k] as f32/100.);}
  for k in 0..5{self.sync_lab(k);}self.set("modamount",self.mod_amount as f32/100.);self.set("videoamount",self.video_amount as f32/100.);self.set("videomode",self.video_mode as f32);self.set("setslot",self.set_slot as f32);for k in 0..7{self.sync_route(k);}self.set("surface",self.surface as f32);self.set("optics",self.meniscus as f32/100.);self.set("contact",self.contact as f32/100.);self.set("morphology",self.morphology as f32/100.);self.set("rounding",self.rounding as f32/100.);self.set("settling",self.settling as f32/100.);self.set("drainage",self.drainage as f32/100.);self.set("surfaceflow",self.surface_flow as f32/100.);self.set("interference",self.interference as f32/100.);self.set("extension",self.extension as f32/100.);self.set("stretchangle",(self.stretch_angle as f32).to_radians());self.set("stretchradius",self.stretch_radius as f32/100.);self.set("detailtransport",self.detail_transport as f32/100.);self.set("dishdensity",self.dish_density as f32/100.);
 }
 fn sync_route(&mut self,k:usize){self.send(format!("modroute {k} {}\n",self.routes[k] as f32/100.));}
 fn sync_lab(&mut self,k:usize){
  match k{0=>self.set("pour",self.lab[0] as f32/10.),1=>self.set("temperature",self.lab[1] as f32/100.),2=>self.set("surfactant",self.lab[2] as f32/100.),3=>self.set("squeeze2",self.lab[3] as f32/100.),_=>{}}
  if k==4{self.send(format!("tilt {} {}\n",self.lab[4] as f32/100.,0.));}
 }
 fn mod_tick(&mut self){
  if self.child.is_none()||self.mod_amount==0||self.last_mod.elapsed()<Duration::from_millis(33){return;}
  self.last_mod=Instant::now();
  let seq=AUDIO_SEQ.load(Ordering::Acquire);if seq!=self.audio_seq{self.audio_seq=seq;self.audio_seen=Instant::now();}
  let b:[f32;4]=if self.audio_seen.elapsed()<Duration::from_millis(250){std::array::from_fn(|k|f32::from_bits(AUDIO_BANDS[k].load(Ordering::Relaxed)))}else{[0.;4]};
  let bpm=crate::clock::Clock::shared().snap().bpm;
  if let Some(packet)=&self.audio_packet{if let Ok(mut p)=packet.try_lock(){*p=Some(format!("audio {} {} {} {} {} {} {}\n",b[0],b[1],b[2],b[3],bpm,self.gesture,self.midi));}}
 }
 fn send_rgb(&mut self){self.send(format!("rgb {} {} {}\n",self.rgb[0] as f32/255.,self.rgb[1] as f32/255.,self.rgb[2] as f32/255.));}
 fn choose_dye(&mut self,k:usize){self.dye=k%24;self.custom=false;self.rgb=[[255,10,138],[5,217,242],[20,26,255],[38,255,31],[255,217,4],[255,51,5],[219,6,8],[135,10,240],[1,1,1],[250,242,214],[26,140,87],[240,107,201],[188,81,35],[201,143,50],[218,192,132],[43,104,101],[34,66,95],[111,128,56],[139,36,39],[129,65,99],[89,65,120],[175,108,93],[58,39,34],[231,213,174]][self.dye];self.set("dye",self.dye as f32);}
 fn sync_optic(&mut self,i:usize){let scale=if i<2{1000.}else{100.};self.set(OPTICS[i],self.optics[i] as f32/scale);}
 fn apply_preset(&mut self,p:usize){
  let Some(line)=include_str!("../../tools/liquid-light/presets.txt").lines().filter(|l|!l.trim().is_empty()&&!l.starts_with('#')).nth(p)else{return;};
  let a:Vec<i32>=line.split_whitespace().filter_map(|x|x.parse().ok()).collect();if a.len()!=16{return;}
  self.preset=p;self.speed=a[0];self.viscosity=a[1];self.density=a[2];self.palette=a[3].clamp(0,3) as usize;self.agitation=a[4];self.plate=a[5].clamp(0,2) as usize;
  self.ripple=a[6];self.wheel=a[7];self.layer=a[8];self.mirror=a[9].clamp(0,2) as usize;
  self.material.copy_from_slice(&a[10..16]);self.set("preset",p as f32);
 }
 fn add_bubble(&mut self){if self.macro_mode==2||(self.macro_mode==1&&self.physical){self.send(format!("addbubble {} {}\n",self.drop_x as f32/100.,self.drop_y as f32/100.));}}
 fn drip(&mut self){self.send(format!("drip {} {}\n",self.drop_x as f32/100.,self.drop_y as f32/100.));}
 fn poll(&mut self){
  if let Some(exit)=self.child.as_mut().and_then(|c|c.try_wait().ok().flatten()){
   let reason=self.projector_error.lock().ok().and_then(|v|v.clone());self.stop();
   self.status=if exit.success(){"Projector closed".into()}else{format!("Projector failed ({exit}): {}",reason.as_deref().unwrap_or("see terminal"))};return;
  }
  if let Some(rx)=&self.feedback{for line in rx.try_iter(){
   let fields:Vec<&str>=line.trim_end().split('\t').collect();
   if fields.first()==Some(&"LLFRAME"){self.status="Live projector — image received".into();}
   else if fields.first()==Some(&"LLSTATUS"){self.status=fields.get(1).copied().unwrap_or("Checkpoint response").into();}
   else if fields.first()==Some(&"LLLOADED")&&fields.len()==7{
    let vals:Option<Vec<f32>>=fields[1..].iter().map(|x|x.parse::<f32>().ok().filter(|v|v.is_finite())).collect();
    if let Some(v)=vals{self.recipe=(v[0] as usize).min(12);self.film_look=(v[1] as usize).min(6);self.film_amount=(v[2]*100.).round().clamp(0.,100.) as i32;self.layer=(v[3]*100.).round().clamp(0.,100.) as i32;self.view=(v[4] as usize).min(2);self.overlap=(v[5] as usize).min(1);self.status="Plate loaded".into();}
   }
  }}
 }
 fn bank_count(&self)->usize{
  if self.bank<16{CONTROL_BANKS[self.bank].len()}else{CHOICE_COUNTS[self.bank-16]}
 }
 fn set_bank(&mut self,bank:usize){
  let bank=bank.min(18);
  if self.bank==bank{return;}
  self.bank=bank;
  self.chapter_banks[BANK_CHAPTER[bank]]=bank;
  self.focus=match bank{16=>self.recipe,17=>self.film_look,18=>self.set_slot,_=>0};
  self.sync_bank_row();
 }
 fn sync_bank_row(&mut self){
  self.selected=if self.bank<16{CONTROL_BANKS[self.bank][self.focus]}else{[50,70,83][self.bank-16]};
 }
 fn set_focus(&mut self,focus:usize){self.focus=focus.min(self.bank_count()-1);self.sync_bank_row();}
 fn move_focus(&mut self,delta:i32){
  let next=(self.focus as i32+delta.clamp(-20,20)).rem_euclid(self.bank_count() as i32) as usize;
  self.set_focus(next);
 }
 fn activate_focus(&mut self){
  match self.bank{
   16=>self.slint_pointer_pick(244.,self.focus as f32),
   17=>self.slint_pointer_pick((170+self.focus) as f32,0.),
   18=>self.slint_pointer_pick(211.,self.focus as f32),
   _=>self.action(),
  }
 }
 fn edit(&mut self,delta:i32){if delta==0{return;}let d=delta.clamp(-20,20);match self.selected{
  64..=66=>{let k=self.selected-64;self.rgb[k]=(self.rgb[k]+d).clamp(0,255);self.custom=true;self.send_rgb();}
  67=>{if d%2!=0{self.pressure_solver=!self.pressure_solver;self.set("solver",self.pressure_solver as u8 as f32);}}
  68=>{self.viscosity_ratio=(self.viscosity_ratio+d*2).clamp(2,200);self.set("viscosityratio",self.viscosity_ratio as f32/10.);}
  70=>{self.film_look=(self.film_look as i32+d).rem_euclid(7) as usize;self.set("filmlook",self.film_look as f32);}
  93=>{self.surface=(self.surface as i32+d).rem_euclid(5) as usize;self.set("surface",self.surface as f32);}
  94=>{self.meniscus=(self.meniscus+d*2).clamp(0,100);self.set("optics",self.meniscus as f32/100.);}
  95=>{self.contact=(self.contact+d*2).clamp(0,100);self.set("contact",self.contact as f32/100.);}
  96=>{self.morphology=(self.morphology+d*2).clamp(0,100);self.set("morphology",self.morphology as f32/100.);}
  97=>{self.rounding=(self.rounding+d*2).clamp(0,100);self.set("rounding",self.rounding as f32/100.);}
  98=>{self.settling=(self.settling+d*2).clamp(0,100);self.set("settling",self.settling as f32/100.);}
  99=>{self.drainage=(self.drainage+d*2).clamp(0,100);self.set("drainage",self.drainage as f32/100.);}
  100=>{self.surface_flow=(self.surface_flow+d*2).clamp(0,100);self.set("surfaceflow",self.surface_flow as f32/100.);}
  101=>{self.interference=(self.interference+d*2).clamp(0,100);self.set("interference",self.interference as f32/100.);}
  102=>{self.extension=(self.extension+d*2).clamp(-100,100);self.set("extension",self.extension as f32/100.);}
  103=>{self.stretch_angle=(self.stretch_angle+d*5).clamp(-180,180);self.set("stretchangle",(self.stretch_angle as f32).to_radians());}
  104=>{self.stretch_radius=(self.stretch_radius+d).clamp(6,45);self.set("stretchradius",self.stretch_radius as f32/100.);}
  105=>{self.detail_transport=(self.detail_transport+d*2).clamp(0,100);self.set("detailtransport",self.detail_transport as f32/100.);}
  106=>{self.dish_density=(self.dish_density+d*2).clamp(0,100);self.set("dishdensity",self.dish_density as f32/100.);}
  86..=92=>{let k=self.selected-86;self.routes[k]=(self.routes[k]+d*2).clamp(0,100);self.sync_route(k);}
  75..=79=>{let k=self.selected-75;let(lo,hi)=if k==0{(0,120)}else if k>=3{(-100,100)}else{(0,100)};self.lab[k]=(self.lab[k]+d*2).clamp(lo,hi);self.sync_lab(k);}
  80=>{self.mod_amount=(self.mod_amount+d*2).clamp(0,100);self.set("modamount",self.mod_amount as f32/100.);}
  81=>{self.video_amount=(self.video_amount+d*2).clamp(0,100);self.set("videoamount",self.video_amount as f32/100.);}
  82=>{self.video_mode=(self.video_mode as i32+d).rem_euclid(3) as usize;self.set("videomode",self.video_mode as f32);}
  83=>{self.set_slot=(self.set_slot as i32+d).rem_euclid(8) as usize;self.set("setslot",self.set_slot as f32);}
  72..=74=>{let k=self.selected-72;self.film_finish[k]=(self.film_finish[k]+d*2).clamp(0,100);self.set(["halation","filmgrain","lampdrift"][k],self.film_finish[k] as f32/100.);}
  71=>{self.film_amount=(self.film_amount+d*2).clamp(0,100);self.set("filmamount",self.film_amount as f32/100.);}
  69=>{self.injection_pressure=(self.injection_pressure+d*2).clamp(0,300);self.set("injectionpressure",self.injection_pressure as f32/100.);}
  62..=63=>{let k=self.selected-62;self.detail[k]=(self.detail[k]+d*2).clamp(0,100);self.set(["micrograin","capillary"][k],self.detail[k] as f32/100.);}
  59..=61=>{let k=self.selected-59;self.flow[k]=(self.flow[k]+d*2).clamp(0,100);self.set(["fingering","marangoni","filament"][k],self.flow[k] as f32/100.);}
  55=>{self.target_plate=(self.target_plate as i32+d).rem_euclid(2) as usize;self.set("targetplate",self.target_plate as f32);}
  56=>{self.overlap=(self.overlap as i32+d).rem_euclid(2) as usize;self.set("overlap",self.overlap as f32);}
  57=>{self.gap=(self.gap+d*2).clamp(30,200);self.set("glassgap",self.gap as f32/100.);}
  58=>{self.mobility=(self.mobility+d*2).clamp(0,100);self.set("mobility",self.mobility as f32/100.);}
  45=>{if d%2!=0{self.physical=!self.physical;self.set("physical",self.physical as u8 as f32);}}
  46=>{self.merging=(self.merging+d*2).clamp(0,100);self.set("merge",self.merging as f32/100.);}
  47=>{self.tension=(self.tension+d*2).clamp(0,100);self.set("tension",self.tension as f32/100.);}
  38=>{self.macro_mode=(self.macro_mode as i32+d).rem_euclid(3) as usize;self.set("macro",self.macro_mode as f32);}
  49=>{self.carrier=(self.carrier as i32+d).rem_euclid(6) as usize;self.set("carrier",self.carrier as f32);}
  50=>{self.recipe=(self.recipe as i32+d).rem_euclid(13) as usize;self.set("recipe",self.recipe as f32);}
  51..=54=>{let k=self.selected-51;let (min,max)=if k==2{(20,300)}else{(0,100)};self.interaction[k]=(self.interaction[k]+d*2).clamp(min,max);self.set(INTERACTION[k],self.interaction[k] as f32/100.);}
  39=>{self.choose_dye((self.dye as i32+d).rem_euclid(24) as usize); }
  40=>{self.drop_size=(self.drop_size+d*2).clamp(8,160);self.set("dropsize",self.drop_size as f32/1000.);}
  41=>{self.spread=(self.spread+d*2).clamp(0,200);self.set("spread",self.spread as f32/100.);}
  42=>{self.drop_x=(self.drop_x+d*2).clamp(0,100);}
  43=>{self.drop_y=(self.drop_y+d*2).clamp(0,100);}
  8=>{self.view=(self.view as i32+d).rem_euclid(3) as usize;self.set("view",self.view as f32);}
  21=>{self.apply_preset((self.preset as i32+d).rem_euclid(6) as usize);}
  22..=27=>{let i=self.selected-22;self.material[i]=(self.material[i]+d*2).clamp(0,100);self.set(MATERIAL[i],self.material[i] as f32/100.);}
  28..=37=>{let i=self.selected-28;let (min,max)=OPTICS_LIMITS[i];self.optics[i]=(self.optics[i]+d*if i==1||i==6{5}else{2}).clamp(min,max);self.sync_optic(i);}
  1=>{self.speed=(self.speed+d*2).clamp(0,200);self.set("speed",self.speed as f32/100.);}
  2=>{self.viscosity=(self.viscosity+d*2).clamp(0,100);self.set("viscosity",self.viscosity as f32/100.);}
  3=>{self.density=(self.density+d*2).clamp(20,200);self.set("density",self.density as f32/100.);}
  4=>{self.zoom=(self.zoom+d*2).clamp(55,300);self.set("zoom",self.zoom as f32/100.);}
  5=>{self.palette=(self.palette as i32+d).rem_euclid(4) as usize;self.set("palette",self.palette as f32);}
  6=>{self.agitation=(self.agitation+d*2).clamp(0,200);self.set("agitation",self.agitation as f32/100.);}
  7=>{self.grain=(self.grain+d).clamp(0,100);self.set("grain",self.grain as f32/1000.);}
  12=>{self.plate=(self.plate as i32+d).rem_euclid(3) as usize;self.set("plate",self.plate as f32);}
  13=>{self.ripple=(self.ripple+d*2).clamp(0,100);self.set("ripple",self.ripple as f32/100.);}
  14=>{self.wheel=(self.wheel+d*2).clamp(0,100);self.set("wheel",self.wheel as f32/100.);}
  15=>{self.layer=(self.layer+d*2).clamp(0,100);self.set("layer",self.layer as f32/100.);}
  16=>{self.mirror=(self.mirror as i32+d).rem_euclid(3) as usize;self.set("mirror",self.mirror as f32);}
  _=>{}
 }}
 fn action(&mut self){match self.selected{0=>{if self.child.is_some(){self.stop();}else{self.start();}},5=>self.edit(1),8=>self.edit(1),9=>{self.pause=!self.pause;self.set("pause",self.pause as u8 as f32);},10=>{self.black=!self.black;self.set("blackout",self.black as u8 as f32);},11=>self.send("reset\n".into()),12|16|21|38|39|45|49|50|55|56|67|70|82|83|93=>self.edit(1),84=>self.send("save\n".into()),85=>self.send("load\n".into()),44=>self.drip(),48=>self.add_bubble(),17..=20=>self.send(format!("drop {} 0.045\n",self.selected-17)),_=>{}}}
}
impl Drop for LiquidLight{fn drop(&mut self){self.stop();}}
impl App for LiquidLight{
 fn on_enter(&mut self){self.start();self.set("preview",1.);}
 fn on_exit(&mut self){self.native_bank_mode=false;self.held=[false;16];self.gesture=0.;self.midi=0.;self.set("squeeze",0.);self.send("touchrelease\n".into());self.set("preview",0.);}
 fn silence(&mut self){self.stop();}
 fn needs_background_audio(&self)->bool{self.child.is_some()}
 fn background_tick(&mut self){self.poll();self.mod_tick();}
 fn play_surface(&self)->bool{true}
 // Both 4K outputs show the projector picture (for example a wall and a stage screen).
 fn viewer_draw_output(&mut self,_output:usize,frame:&mut crate::viewer::ViewerFrame)->bool{self.viewer_draw(frame)}
 fn viewer_draw(&mut self,frame:&mut crate::viewer::ViewerFrame)->bool{
  match latest_frame(){Some((_,px))=>{crate::viewer_designs::liquid_light::draw(frame,&px,THUMB_W as usize,THUMB_H as usize);true},None=>false}
 }
 fn supports_pad_lock(&self)->bool{true}
 fn hint(&self)->String{if self.macro_mode==2{"9 DRIP • 10 NEXT DYE • 11 NEXT + DRIP • 12 CARRIER • 15 LAYER B • 16 VIEW".into()}else if self.macro_mode==1{"PAD 9 DRIP • 10 NEXT DYE • 11 NEXT + DRIP • 12 BUBBLE • 16 VIEW".into()}else{"PADS 1–4 PALETTES • 9–12 DROPS • 15 LAYER B • 16 VIEW".into()}}
 fn tick(&mut self,input:&Input){
  self.poll();self.gesture=if input.performance_off{0.}else{input.hands[1].clamp(0.,1.)};self.midi=if input.performance_off{0.}else{input.mod_wheel.max(input.aftertouch).clamp(0.,1.)};self.mod_tick();
  if self.native_bank_mode{
   // External K1 and up/down focus; K2 and left/right adjust. K2 click advances the bank.
   // Choice banks only apply on confirm, so scrolling never changes a dish or loads a slot.
   if input.controller_edit{
    if let Some(row)=input.controller_row.filter(|r|*r<107){
     let old=self.selected;self.selected=row;self.edit(input.knob2);self.selected=old;
    }
   }else{
    if input.knob2_press{self.set_bank((self.bank+1)%19);}
    let focus_delta=if input.navigation_steps!=0{input.navigation_steps}else{input.knob1};
    if focus_delta!=0{self.move_focus(focus_delta);}
    if self.bank>=16{if input.knob2!=0{self.move_focus(input.knob2);}}
    else{self.edit(input.knob2);}
    if input.nav_select||input.knob1_press{self.activate_focus();}
   }
  }else{
   self.selected=(self.selected as i32+input.navigation_steps).clamp(0,106) as usize;
   self.edit(input.knob2);if input.nav_select||input.knob1_press{self.action();}
  }
  for k in 0..7{if input.grid[k]&&!self.held[k]{match k{0..=3=>{self.palette=k;self.set("palette",k as f32);},4=>self.send("reset\n".into()),5=>{self.pause=!self.pause;self.set("pause",self.pause as u8 as f32);},6=>{self.black=!self.black;self.set("blackout",self.black as u8 as f32);},_=>{}}}}
  if input.grid[7]!=self.held[7]{self.set("squeeze",if input.grid[7]{1.}else{0.});}
  for k in 8..12{if input.grid[k]&&!self.held[k]{if self.macro_mode>0{if k==8{self.drip();}else if k==11{if self.macro_mode==2{self.carrier=(self.carrier+1)%6;self.set("carrier",self.carrier as f32);}else{self.add_bubble();}}else{self.choose_dye((self.dye/12)*12+(self.dye+1)%12);if k==10{self.drip();}}}else{self.send(format!("drop {} 0.045\n",k-8));}}}
  for k in 12..16{if input.grid[k]&&!self.held[k]{match k{12=>{self.plate=(self.plate+1)%3;self.set("plate",self.plate as f32);},13=>{self.ripple=if self.ripple==0{65}else{0};self.set("ripple",self.ripple as f32/100.);},14=>{self.layer=if self.layer==0{65}else{0};self.set("layer",self.layer as f32/100.);},15=>{self.view=(self.view+1)%3;self.set("view",self.view as f32);},_=>{}}}}
  self.held=input.grid;
 }
 fn slint_pointer_pick(&mut self,x:f32,y:f32){
  if !x.is_finite()||!y.is_finite(){return;}
  if (0.0..=1.0).contains(&y){
   if (0.0..=1.0).contains(&x){self.send(format!("touchdrip {x} {y}\n"));return;}
   // Slint projection gesture ranges are disjoint from integer parameter commands.
   if (2.0..=3.0).contains(&x){self.send(format!("touchpush {} {y}\n",x-2.0));return;}
   if (4.0..=5.0).contains(&x){self.send(format!("touchpull {} {y}\n",x-4.0));return;}
   if x==6.0{self.send("touchrelease\n".into());return;}
  }
  let cmd=x.round() as i32;let v=y.round() as i32;
  match cmd{
   // Native navigation metadata does not change any fluid property.
   600=>self.set_bank(v.clamp(0,18) as usize),
   601=>self.set_focus(v.clamp(0,12) as usize),
   602=>{let enabled=v!=0;if enabled&&!self.native_bank_mode{self.sync_bank_row();}self.native_bank_mode=enabled;},
   603=>{let bank=self.chapter_banks[v.clamp(0,7) as usize];self.set_bank(bank);},
   100..=111=>self.choose_dye((cmd-100) as usize),
   120..=122=>{let k=(cmd-120) as usize;self.rgb[k]=v.clamp(0,255);self.custom=true;self.send_rgb();}
   130..=135=>{self.carrier=(cmd-130) as usize;self.set("carrier",self.carrier as f32);}
   140..=141=>{self.target_plate=(cmd-140) as usize;self.set("targetplate",self.target_plate as f32);}
   150=>{self.drop_size=v.clamp(8,160);self.set("dropsize",self.drop_size as f32/1000.);}
   151=>{self.spread=v.clamp(0,200);self.set("spread",self.spread as f32/100.);}
   152=>{self.speed=v.clamp(0,200);self.set("speed",self.speed as f32/100.);}
   241=>{self.agitation=v.clamp(0,200);self.set("agitation",self.agitation as f32/100.);}
   242=>{self.viscosity=v.clamp(0,100);self.set("viscosity",self.viscosity as f32/100.);}
   243=>{self.tension=v.clamp(0,100);self.set("tension",self.tension as f32/100.);}
   244=>{self.recipe=v.clamp(0,12) as usize;self.set("recipe",self.recipe as f32);}
   245=>{self.film_look=(self.film_look+1)%7;self.set("filmlook",self.film_look as f32);}
   246=>{self.surface_flow=v.clamp(0,100);self.set("surfaceflow",self.surface_flow as f32/100.);}
   247=>{self.interaction[0]=v.clamp(0,100);self.set("diffusion",self.interaction[0] as f32/100.);}
   248=>{self.interaction[1]=v.clamp(0,100);self.set("bleed",self.interaction[1] as f32/100.);}
   153=>{self.layer=v.clamp(0,100);self.set("layer",self.layer as f32/100.);}
   154=>{self.interaction[2]=v.clamp(20,300);self.set("materialdepth",self.interaction[2] as f32/100.);}
   155=>{self.view=(self.view+1)%3;self.set("view",self.view as f32);}
   156=>{self.pause=!self.pause;self.set("pause",self.pause as u8 as f32);}
   157=>{self.black=!self.black;self.set("blackout",self.black as u8 as f32);}
   158=>self.send("reset\n".into()),159=>{self.start();self.set("preview",1.);},160=>self.stop(),
   161=>{self.overlap=1-self.overlap;self.set("overlap",self.overlap as f32);}
   162=>{self.recipe=(self.recipe+1)%13;self.set("recipe",self.recipe as f32);}
   163=>{self.detail[0]=v.clamp(0,100);self.set("micrograin",self.detail[0] as f32/100.);}
   165=>{self.pressure_solver=!self.pressure_solver;self.set("solver",self.pressure_solver as u8 as f32);}
   166=>{self.viscosity_ratio=v.clamp(2,200);self.set("viscosityratio",self.viscosity_ratio as f32/10.);}
   167=>{self.injection_pressure=v.clamp(0,300);self.set("injectionpressure",self.injection_pressure as f32/100.);}
   170..=176=>{self.film_look=(cmd-170) as usize;self.set("filmlook",self.film_look as f32);}
   180..=191=>self.choose_dye((cmd-180+12) as usize),
   227=>{self.surface=(self.surface+1)%5;self.set("surface",self.surface as f32);}
   228=>{self.meniscus=v.clamp(0,100);self.set("optics",self.meniscus as f32/100.);}
   229=>{self.contact=v.clamp(0,100);self.set("contact",self.contact as f32/100.);}
   230=>{self.morphology=v.clamp(0,100);self.set("morphology",self.morphology as f32/100.);}
   231=>{self.rounding=v.clamp(0,100);self.set("rounding",self.rounding as f32/100.);}
   232=>{self.settling=v.clamp(0,100);self.set("settling",self.settling as f32/100.);}
   233=>{self.drainage=v.clamp(0,100);self.set("drainage",self.drainage as f32/100.);}
   234=>{self.surface_flow=v.clamp(0,100);self.set("surfaceflow",self.surface_flow as f32/100.);}
   235=>{self.interference=v.clamp(0,100);self.set("interference",self.interference as f32/100.);}
   236=>{self.extension=v.clamp(-100,100);self.set("extension",self.extension as f32/100.);}
   237=>{self.stretch_angle=v.clamp(-180,180);self.set("stretchangle",(self.stretch_angle as f32).to_radians());}
   238=>{self.stretch_radius=v.clamp(6,45);self.set("stretchradius",self.stretch_radius as f32/100.);}
   239=>{self.detail_transport=v.clamp(0,100);self.set("detailtransport",self.detail_transport as f32/100.);}
   240=>{self.dish_density=v.clamp(0,100);self.set("dishdensity",self.dish_density as f32/100.);}
   220..=226=>{let k=(cmd-220) as usize;self.routes[k]=v.clamp(0,100);self.sync_route(k);}
   200..=204=>{let k=(cmd-200) as usize;let(lo,hi)=if k==0{(0,120)}else if k>=3{(-100,100)}else{(0,100)};self.lab[k]=v.clamp(lo,hi);self.sync_lab(k);}
   205=>{self.mod_amount=v.clamp(0,100);self.set("modamount",self.mod_amount as f32/100.);}
   206=>{self.video_amount=v.clamp(0,100);self.set("videoamount",self.video_amount as f32/100.);}
   207=>{self.video_mode=(self.video_mode+1)%3;self.set("videomode",self.video_mode as f32);}
   208=>{self.set_slot=(self.set_slot+1)%8;self.set("setslot",self.set_slot as f32);}
   211=>{self.set_slot=v.clamp(0,7) as usize;self.set("setslot",self.set_slot as f32);}
   209=>self.send("save\n".into()),210=>self.send("load\n".into()),
   192..=194=>{let k=(cmd-192) as usize;self.film_finish[k]=v.clamp(0,100);self.set(["halation","filmgrain","lampdrift"][k],self.film_finish[k] as f32/100.);}
   177=>{self.film_amount=v.clamp(0,100);self.set("filmamount",self.film_amount as f32/100.);}
   164=>{self.detail[1]=v.clamp(0,100);self.set("capillary",self.detail[1] as f32/100.);}
   // Reuse the physical action handler for former Expert choice and trigger rows.
   305|312|316|321|338|393|317|318|319|320|344|348|345|367=>{
    let old=self.selected;self.selected=(cmd-300) as usize;self.action();self.selected=old;
   }
   // Absolute faders use the original bounds and projector commands.
   403=>{self.density=v.clamp(20,200);self.set("density",self.density as f32/100.);}
   404=>{self.zoom=v.clamp(55,300);self.set("zoom",self.zoom as f32/100.);}
   407=>{self.grain=v.clamp(0,100);self.set("grain",self.grain as f32/1000.);}
   413=>{self.ripple=v.clamp(0,100);self.set("ripple",self.ripple as f32/100.);}
   414=>{self.wheel=v.clamp(0,100);self.set("wheel",self.wheel as f32/100.);}
   422=>{self.material[0]=v.clamp(0,100);self.set(MATERIAL[0],self.material[0] as f32/100.);}
   423=>{self.material[1]=v.clamp(0,100);self.set(MATERIAL[1],self.material[1] as f32/100.);}
   424=>{self.material[2]=v.clamp(0,100);self.set(MATERIAL[2],self.material[2] as f32/100.);}
   425=>{self.material[3]=v.clamp(0,100);self.set(MATERIAL[3],self.material[3] as f32/100.);}
   426=>{self.material[4]=v.clamp(0,100);self.set(MATERIAL[4],self.material[4] as f32/100.);}
   427=>{self.material[5]=v.clamp(0,100);self.set(MATERIAL[5],self.material[5] as f32/100.);}
   428=>{self.optics[0]=v.clamp(2,250);self.sync_optic(0);}
   429=>{self.optics[1]=v.clamp(20,480);self.sync_optic(1);}
   430=>{self.optics[2]=v.clamp(0,100);self.sync_optic(2);}
   431=>{self.optics[3]=v.clamp(-30,30);self.sync_optic(3);}
   432=>{self.optics[4]=v.clamp(-30,30);self.sync_optic(4);}
   433=>{self.optics[5]=v.clamp(50,200);self.sync_optic(5);}
   434=>{self.optics[6]=v.clamp(-314,314);self.sync_optic(6);}
   435=>{self.optics[7]=v.clamp(20,200);self.sync_optic(7);}
   436=>{self.optics[8]=v.clamp(0,200);self.sync_optic(8);}
   437=>{self.optics[9]=v.clamp(0,100);self.sync_optic(9);}
   442=>{self.drop_x=v.clamp(0,100);}
   443=>{self.drop_y=v.clamp(0,100);}
   446=>{self.merging=v.clamp(0,100);self.set("merge",self.merging as f32/100.);}
   454=>{self.interaction[3]=v.clamp(0,100);self.set(INTERACTION[3],self.interaction[3] as f32/100.);}
   457=>{self.gap=v.clamp(30,200);self.set("glassgap",self.gap as f32/100.);}
   458=>{self.mobility=v.clamp(0,100);self.set("mobility",self.mobility as f32/100.);}
   459=>{self.flow[0]=v.clamp(0,100);self.set("fingering",self.flow[0] as f32/100.);}
   460=>{self.flow[1]=v.clamp(0,100);self.set("marangoni",self.flow[1] as f32/100.);}
   461=>{self.flow[2]=v.clamp(0,100);self.set("filament",self.flow[2] as f32/100.);}
   468=>{self.viscosity_ratio=v.clamp(2,200);self.set("viscosityratio",self.viscosity_ratio as f32/10.);}
   496=>{self.morphology=v.clamp(0,100);self.set("morphology",self.morphology as f32/100.);}
   498=>{self.settling=v.clamp(0,100);self.set("settling",self.settling as f32/100.);}
   499=>{self.drainage=v.clamp(0,100);self.set("drainage",self.drainage as f32/100.);}
   501=>{self.interference=v.clamp(0,100);self.set("interference",self.interference as f32/100.);}
   502=>{self.extension=v.clamp(-100,100);self.set("extension",self.extension as f32/100.);}
   503=>{self.stretch_angle=v.clamp(-180,180);self.set("stretchangle",(self.stretch_angle as f32).to_radians());}
   504=>{self.stretch_radius=v.clamp(6,45);self.set("stretchradius",self.stretch_radius as f32/100.);}
   505=>{self.detail_transport=v.clamp(0,100);self.set("detailtransport",self.detail_transport as f32/100.);}
   _=>{}
  }
 }
 fn reset_row(&mut self,row:usize)->bool{
  if row==16{self.mirror=0;self.set("mirror",0.);return true;}
  false
 }
 fn slint_row_shapes(&self)->Vec<crate::app::RowShape>{
  use crate::app::RowShape as S;
  let rows=self.slint_rows();let mut shapes=crate::app::shapes_from_text(&rows);
  for (i,(label,_,_)) in rows.iter().enumerate(){shapes[i]=match label.as_str(){
   "LAYER B ROTATION"=>S::slider(self.optics[6] as f32,-314.,314.),
   "CUSTOM RED"=>S::slider(self.rgb[0] as f32,0.,255.),
   "CUSTOM GREEN"=>S::slider(self.rgb[1] as f32,0.,255.),
   "CUSTOM BLUE"=>S::slider(self.rgb[2] as f32,0.,255.),
   "CHECKPOINT SLOT"=>S::choice(self.set_slot,8),
   "STRETCH ANGLE"=>S::slider(self.stretch_angle as f32,-180.,180.),
   "CONTROL BANK"=>S::choice(self.bank,19),
   "CONTROL FOCUS"=>S::choice(self.focus,self.bank_count()),
   _=>shapes[i].clone(),
  };}shapes
 }
 fn slint_selected(&self)->usize{self.selected}
 fn slint_rows(&self)->Vec<(String,String,bool)>{
  [("PROJECTOR",self.status.clone()),("WHEEL SPEED",format!("{}%",self.speed)),("VISCOSITY",format!("{}%",self.viscosity)),("DYE DENSITY",format!("{}%",self.density)),("LENS ZOOM",format!("{}%",self.zoom)),("DYE SET",PALETTES[self.palette].into()),("AGITATION",format!("{}%",self.agitation)),("FILM GRAIN",format!("{}%",self.grain)),("VIEW MODE",VIEWS[self.view].into()),("FREEZE",if self.pause{"ON"}else{"OFF"}.into()),("BLACKOUT",if self.black{"ON"}else{"OFF"}.into()),("NEW LIQUID PLATE","SELECT".into()),("GLASS PROFILE",PLATES[self.plate].into()),("RIPPLE GLASS",format!("{}%",self.ripple)),("COLOUR WHEEL",format!("{}%",self.wheel)),("SECOND PROJECTOR",format!("{}%",self.layer)),("MIRROR WHEEL",MIRRORS[self.mirror].into()),("ADD DYE A","SELECT".into()),("ADD DYE B","SELECT".into()),("ADD DYE C","SELECT".into()),("ADD CLEAR BUBBLES","SELECT".into()),("PERFORMANCE PRESET",PRESETS[self.preset].into()),
 ("BRANCHING",format!("{}%",self.material[0])),("MICRO BUBBLES",format!("{}%",self.material[1])),("WET EDGE",format!("{}%",self.material[2])),("SEDIMENT",format!("{}%",self.material[3])),("HOTSPOT",format!("{}%",self.material[4])),("OPTICAL BLOOM",format!("{}%",self.material[5])),
 ("EDGE FEATHER",format!("{:.1}%",self.optics[0] as f32/10.)),("FRAME ROUNDNESS",format!("{:.1}%",self.optics[1] as f32/10.)),("VIGNETTE",format!("{}%",self.optics[2])),("LAYER B OFFSET X",format!("{}%",self.optics[3])),("LAYER B OFFSET Y",format!("{}%",self.optics[4])),("LAYER B SCALE",format!("{}%",self.optics[5])),("LAYER B ROTATION",format!("{:.0}°",self.optics[6] as f32/100.*180./std::f32::consts::PI)),("LAYER B DENSITY",format!("{}%",self.optics[7])),("LAYER B SPEED",format!("{}%",self.optics[8])),("LAYER B VISCOSITY",format!("{}%",self.optics[9])),("SIMULATION MODE",MODES[self.macro_mode].into()),("PIPETTE DYE",if self.custom{"CUSTOM RGB"}else{DYES[self.dye]}.into()),("DROP SIZE",format!("{:.1}%",self.drop_size as f32/10.)),("DROP SPREAD",format!("{}%",self.spread)),("PIPETTE X",format!("{}%",self.drop_x)),("PIPETTE Y",format!("{}%",self.drop_y)),("DRIP SELECTED COLOUR","SELECT".into()),("DYNAMIC BUBBLES",if self.physical{"ON"}else{"OFF"}.into()),("COALESCENCE",format!("{}%",self.merging)),("SURFACE TENSION",format!("{}%",self.tension)),("ADD OIL BUBBLE","SELECT".into()),("DRIP CARRIER",CARRIERS[self.carrier].into()),("MATERIAL RECIPE",RECIPES[self.recipe].into()),("SAME-CARRIER DIFFUSION",format!("{}%",self.interaction[0])),("HALO PERMEABILITY",format!("{}%",self.interaction[1])),("OPTICAL DEPTH",format!("{}%",self.interaction[2])),("INTERFACE CONTRAST",format!("{}%",self.interaction[3])),("PIPETTE PLATE",if self.target_plate==0{"A"}else{"B"}.into()),("OPTICAL OVERLAP",if self.overlap==0{"SERIAL FILTERS"}else{"ADDITIVE PROJECTORS"}.into()),("RELATIVE GLASS GAP",format!("{}%",self.gap)),("FILM MOBILITY",format!("{}%",self.mobility)),("VISCOUS FINGERING",format!("{}%",self.flow[0])),("SURFACE ACTIVITY",format!("{}%",self.flow[1])),("FILAMENT DETAIL",format!("{}%",self.flow[2])),("PIGMENT MICROTEXTURE",format!("{}%",self.detail[0])),("CAPILLARY RELAXATION",format!("{}%",self.detail[1])),("CUSTOM RED",self.rgb[0].to_string()),("CUSTOM GREEN",self.rgb[1].to_string()),("CUSTOM BLUE",self.rgb[2].to_string()),("FLOW SOLVER",if self.pressure_solver{"DARCY / MULTIGRID"}else{"LEGACY V10"}.into()),("OIL / WATER VISCOSITY",format!("{:.1}:1",self.viscosity_ratio as f32/10.)),("INJECTION PRESSURE",format!("{}%",self.injection_pressure)),("FILM LOOK",["ORIGINAL","BURNT AMBER","FADED REVERSAL","OXIDISED CRIMSON","TOBACCO MOSS","DUSTY VIOLET","WARM SILVER"][self.film_look].into()),("FILM INTENSITY",format!("{}%",self.film_amount)),("HALATION",format!("{}%",self.film_finish[0])),("FILM GRAIN DETAIL",format!("{}%",self.film_finish[1])),("LAMP DRIFT",format!("{}%",self.film_finish[2])),("POUR RATE",format!("{:.1}",self.lab[0] as f32/10.)),("TEMPERATURE",format!("{}%",self.lab[1])),("SURFACTANT",format!("{}%",self.lab[2])),("SECOND PRESSURE",format!("{}%",self.lab[3])),("GLASS TILT",format!("{}%",self.lab[4])),("LIVE MODULATION",format!("{}%",self.mod_amount)),("VIDEO AMOUNT",format!("{}%",self.video_amount)),("VIDEO MODE",["TRANSMISSION","LIQUID MASK","ADDITIVE"][self.video_mode].into()),("CHECKPOINT SLOT",format!("{}",self.set_slot+1)),("SAVE MATERIAL STATE","SELECT".into()),("LOAD MATERIAL STATE","SELECT".into()),("SUB / PRESSURE",format!("{}%",self.routes[0])),("BASS / FLOW",format!("{}%",self.routes[1])),("MID / DRIP",format!("{}%",self.routes[2])),("HIGH / TEXTURE",format!("{}%",self.routes[3])),("TEMPO / ROTATE",format!("{}%",self.routes[4])),("HAND / PRESSURE",format!("{}%",self.routes[5])),("MIDI / PRESSURE",format!("{}%",self.routes[6])),("PROJECTION SURFACE",SURFACES[self.surface].into()),("MENISCUS OPTICS",format!("{}%",self.meniscus)),("IMMISCIBLE CONTACT",format!("{}%",self.contact)),("NEXT DISH MORPHOLOGY",format!("{}%",self.morphology)),("CAPILLARY ROUNDING",format!("{}%",self.rounding)),("PIGMENT SETTLING EXP",format!("{}%",self.settling)),("FILM DRAINAGE EXP",format!("{}%",self.drainage)),("SURFACE FLOW EXP",format!("{}%",self.surface_flow)),("THIN FILM OPTICS EXP",format!("{}%",self.interference)),("EXTENSION EXP",format!("{}%",self.extension)),("STRETCH ANGLE",format!("{}°",self.stretch_angle)),("STRETCH RADIUS",format!("{}%",self.stretch_radius)),("PIGMENT TRANSPORT DETAIL",format!("{}%",self.detail_transport)),("NEXT DISH LARGE BUBBLES",format!("{}%",self.dish_density)),("CONTROL BANK",self.bank.to_string()),("CONTROL FOCUS",self.focus.to_string())].into_iter().map(|(n,v)|(n.into(),v,false)).collect()
 }
 fn draw(&mut self,fb:&mut FrameBuffer){use embedded_graphics::{prelude::*,pixelcolor::Rgb565,mono_font::MonoTextStyle,text::Text};let _=fb.clear(Rgb565::BLACK);let style=MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12,Rgb565::WHITE);let rows=self.slint_rows();let top=self.selected.saturating_sub(6);for (i,(a,b,_)) in rows.iter().enumerate().skip(top).take(7){let _=Text::new(&format!("{} {}: {}",if i==self.selected{">"}else{" "},a,b),Point::new(8,18+(i-top) as i32*17),style).draw(fb);}}
}
fn new_liquid_light()->LiquidLight{LiquidLight{child:None,tx:None,selected:0,held:[false;16],native_bank_mode:false,bank:0,focus:0,chapter_banks:CHAPTER_DEFAULTS,speed:30,viscosity:70,density:100,zoom:95,grain:28,palette:1,view:0,pause:false,black:false,agitation:55,plate:0,ripple:0,wheel:0,layer:0,mirror:0,preset:0,material:[40,0,0,0,0,0],optics:[20,160,44,7,-4,100,36,100,71,70],macro_mode:2,dye:0,drop_size:55,spread:85,drop_x:50,drop_y:50,physical:true,merging:55,tension:65,carrier:0,recipe:0,interaction:[45,35,120,70],target_plate:0,overlap:0,gap:100,mobility:55,flow:[72,55,80],detail:[65,45],rgb:[255,10,138],custom:false,pressure_solver:true,viscosity_ratio:80,injection_pressure:100,film_look:0,film_amount:100,film_finish:[30,25,20],lab:[0,50,0,0,0],mod_amount:0,video_amount:65,video_mode:0,set_slot:0,surface:0,meniscus:65,contact:75,morphology:80,rounding:85,settling:0,drainage:0,surface_flow:0,interference:0,extension:0,stretch_angle:0,stretch_radius:25,detail_transport:100,dish_density:85,last_mod:Instant::now(),gesture:0.,midi:0.,routes:[100;7],audio_seq:0,audio_seen:Instant::now()-Duration::from_secs(1),feedback:None,projector_error:std::sync::Arc::new(Mutex::new(None)),audio_packet:None,status:"Select to start".into()}}
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let _ = ctx;
    Box::new(new_liquid_light())
}

#[cfg(test)]
mod bank_tests{
 use super::*;
 #[test]
 fn control_bank_focus_wraps_without_changing_values(){
  let mut app=new_liquid_light();
  app.slint_pointer_pick(602.,1.);
  assert_eq!(app.selected,6);
  app.move_focus(-1);
  assert_eq!(app.selected,80);
  app.set_bank(2);
  assert_eq!(app.selected,64);
  let before=app.rgb[0];
  app.edit(-1);
  assert_eq!(app.rgb[0],before-1);
  app.set_bank(16);
  app.set_focus(12);
  assert_eq!(app.recipe,0);
  app.activate_focus();
  assert_eq!(app.recipe,12);
  app.set_bank(17);app.set_focus(6);app.activate_focus();
  assert_eq!(app.film_look,6);
  app.set_bank(18);app.set_focus(7);app.activate_focus();
  assert_eq!(app.set_slot,7);
  assert_eq!(app.slint_rows().len(),109);
 }
 #[test]
 fn chapter_remembers_last_bank_without_changing_recipe(){
  let mut app=new_liquid_light();
  app.set_bank(13);
  app.slint_pointer_pick(603.,0.);
  assert_eq!(app.bank,0);
  app.slint_pointer_pick(603.,2.);
  assert_eq!(app.bank,13);
  app.set_bank(18);
  app.slint_pointer_pick(603.,1.);
  app.slint_pointer_pick(603.,6.);
  assert_eq!(app.bank,18);
  assert_eq!(app.recipe,0);
 }
 #[test]
 fn every_bank_has_valid_focus_and_legacy_rows(){
  let mut app=new_liquid_light();
  for bank in 0..19{
   app.set_bank(bank);
   let count=app.bank_count();
   for i in 0..count{app.set_focus(i);assert!(app.selected<107);}
   app.move_focus(1);assert_eq!(app.focus,0);
  }
 }
}
