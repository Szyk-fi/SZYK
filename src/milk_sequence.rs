//! Beat-domain visual automation, independent of the renderer and audio thread.
const PPQ:u32=24;
const MAX_EVENTS:usize=4096;
#[derive(Clone,Copy,Debug,PartialEq,Eq,serde::Serialize,serde::Deserialize)]
pub struct Event {pub tick:u32,pub cmd:u32}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Mode {Idle,ArmRecord,Record,ArmPlay,Play}
pub struct Sequence {
 pub events:Vec<Event>,pub mode:Mode,pub bars:usize,
 pub ticks:u32,pub position:u32,
 start:f64,epoch:u64,last_tick:Option<u64>,cursor:usize,
}
impl Default for Sequence {
 fn default()->Self{Self{events:Vec::new(),mode:Mode::Idle,bars:4,ticks:4*4*PPQ,position:0,start:0.,epoch:0,last_tick:None,cursor:0}}
}
// Only reproducible, absolute commands. No toggles, random preset selection or safety actions.
pub fn lane(cmd:u32)->Option<u32>{
 match cmd{
  20..=24=>Some(0),300..=400=>Some(1),
  2000..=2908=>Some(2+(cmd-2000)/101),
  1100..=1107=>Some(11),1600..=1607=>Some(12),
  7300..=7400=>Some(13),7220..=7225=>Some(14),
  8000..=8013=>Some(15+(cmd-8000)/7),10010..=10015=>Some(15+(cmd-10010)/3),8100..=8907=>Some(17+(cmd-8100)/101),
  _=>None,
 }
}
#[derive(serde::Serialize,serde::Deserialize)]
pub struct SavedSequence {pub version:u32,pub bars:usize,pub ticks:u32,pub events:Vec<Event>,pub quantize:bool,#[serde(default)] pub modulation:super::modulation::Matrix}
impl SavedSequence {
 pub fn validate(&self)->bool{
  self.modulation.valid()&&self.version==1&&(1..=8).contains(&self.bars)&&(24..=3072).contains(&self.ticks)&&self.events.len()<=MAX_EVENTS&&self.events.iter().all(|e|e.tick<self.ticks&&lane(e.cmd).is_some())&&self.events.windows(2).all(|p|p[0].tick<=p[1].tick)
 }
}
impl Sequence {
 pub fn snapshot(&self,quantize:bool)->SavedSequence{let mut events=self.events.clone();events.sort_by_key(|e|e.tick);SavedSequence{version:1,bars:self.bars,ticks:self.ticks,events,quantize,modulation:super::modulation::Matrix::default()}}
 pub fn restore(&mut self,s:SavedSequence){self.stop();self.bars=s.bars;self.ticks=s.ticks;self.events=s.events;}
 pub fn label(&self)->&'static str{match self.mode{Mode::Idle=>"IDLE",Mode::ArmRecord=>"ARM REC",Mode::Record=>"RECORD",Mode::ArmPlay=>"ARM PLAY",Mode::Play=>"PLAY"}}
 pub fn stop(&mut self){if self.mode==Mode::Record{self.events.sort_by_key(|e|e.tick);}self.mode=Mode::Idle;self.last_tick=None;self.cursor=0;self.position=0;}
 pub fn clear(&mut self){self.stop();self.events.clear();}
 pub fn arm(&mut self,record:bool){self.stop();self.mode=if record{Mode::ArmRecord}else{Mode::ArmPlay};self.start=f64::NAN;}
 pub fn set_bars(&mut self,bars:usize,bar_beats:f64){
  if self.mode!=Mode::Idle{return;}
  self.bars=bars.clamp(1,8);
  self.ticks=(self.bars as f64*bar_beats.clamp(1.,16.)*PPQ as f64).round() as u32;
  self.events.retain(|e|e.tick<self.ticks);
 }
 pub fn capture(&mut self,cmd:u32,beat:f64){
  if self.mode!=Mode::Record{return;}
  let Some(l)=lane(cmd)else{return;};
  let tick=((beat-self.start).max(0.)*PPQ as f64).floor() as u32;
  // The extrapolated UI clock may briefly step back when a new audio block lands.
  let tick=tick.max(self.events.last().map_or(0,|e|e.tick));
  if tick>=self.ticks{return;}
  if let Some(e)=self.events.iter_mut().rev().take_while(|e|e.tick==tick).find(|e|lane(e.cmd)==Some(l)){e.cmd=cmd;return;}
  if self.events.len()<MAX_EVENTS{self.events.push(Event{tick,cmd});}
 }
 // Arms on the next bar, preserves the recorded beat grid when tempo changes.
 // Returns a bounded batch of due commands; never replay an unbounded backlog.
 pub fn advance(&mut self,beat:f64,running:bool,epoch:u64,bar_beats:f64,baseline:&[u32])->Vec<u32>{
  let mut due=Vec::new();
  if self.mode==Mode::Idle{return due;}
  if matches!(self.mode,Mode::ArmRecord|Mode::ArmPlay){
   if !running{self.start=f64::NAN;return due;}
   let bar=bar_beats.clamp(1.,16.);
   if !self.start.is_finite()||self.epoch!=epoch{self.start=(beat/bar).floor()*bar+bar;self.epoch=epoch;}
   if beat<self.start{return due;}
   if self.mode==Mode::ArmRecord{
    self.ticks=(self.bars as f64*bar*PPQ as f64).round() as u32;
    self.events.clear();self.mode=Mode::Record;
    for &cmd in baseline{if lane(cmd).is_some(){self.events.push(Event{tick:0,cmd});}}
   }else{if self.events.is_empty(){self.stop();return due;}self.mode=Mode::Play;}
   self.last_tick=None;self.cursor=0;
  }
  if !running||epoch!=self.epoch||beat<self.start{self.stop();return due;}
  let elapsed=((beat-self.start)*PPQ as f64).floor() as u64;
  let length=self.ticks.max(1) as u64;
  self.position=(elapsed%length) as u32;
  if self.mode==Mode::Record{
   if elapsed<length{return due;}
   self.events.sort_by_key(|e|e.tick);self.mode=Mode::Play;
   self.last_tick=None;self.cursor=0;
  }
  if self.mode!=Mode::Play{return due;}
  let cycle=elapsed/length;
  if self.last_tick.map_or(true,|prev|prev/length!=cycle||elapsed<prev){self.cursor=0;}
  // Dispatch in chronological order. Excess past events after a stall are
  // skipped rather than blocking the UI/control pipe with a burst.
  while self.cursor<self.events.len()&&self.events[self.cursor].tick<=self.position{
   let e=self.events[self.cursor];self.cursor+=1;
   if due.len()<24{due.push(e.cmd);}
  }
  self.last_tick=Some(elapsed);due
 }
 pub fn cells(&self)->[bool;16]{
  let mut a=[false;16];for e in &self.events{let i=((e.tick as u64*16)/self.ticks.max(1) as u64).min(15) as usize;a[i]=true;}a
 }
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn capture_and_loop(){
  let mut s=Sequence::default();s.set_bars(1,4.);s.arm(true);
  assert!(s.advance(0.,true,1,4.,&[300]).is_empty());s.advance(4.,true,1,4.,&[300]);
  s.capture(340,4.5);s.capture(350,4.5);s.capture(1102,5.);
  assert_eq!(s.events.len(),3);
  assert_eq!(s.advance(8.,true,1,4.,&[]),vec![300]);
  assert_eq!(s.advance(8.5,true,1,4.,&[]),vec![350]);
  assert_eq!(s.advance(9.,true,1,4.,&[]),vec![1102]);
  assert!(s.advance(9.,true,1,4.,&[]).is_empty());
  assert_eq!(s.advance(12.,true,1,4.,&[]),vec![300]);
 }
 #[test]fn arm_waits_and_epoch_change_stops(){
  let mut s=Sequence::default();s.arm(true);
  s.advance(0.,false,1,4.,&[]);assert_eq!(s.mode,Mode::ArmRecord);
  s.advance(0.,true,2,4.,&[300]);s.advance(4.,true,2,4.,&[300]);
  assert_eq!(s.mode,Mode::Record);
  s.capture(350,4.5);s.advance(0.,true,3,4.,&[]);assert_eq!(s.mode,Mode::Idle);
  assert_eq!(s.events.len(),2);
 }
 #[test]fn native_generator_lanes_are_independent(){
  assert_eq!(lane(8001),Some(15));assert_eq!(lane(8008),Some(16));
  assert_eq!(lane(8100),Some(17));assert_eq!(lane(8907),Some(24));assert!(lane(8908).is_none());
  assert!(lane(9000).is_none());assert!(lane(9500).is_none());
 }
 #[test]fn stop_and_unsafe_commands(){
  let mut s=Sequence::default();s.arm(true);s.advance(0.,true,1,4.,&[]);s.advance(4.,true,1,4.,&[]);
  s.capture(4,4.1);s.capture(3000,4.1);assert!(s.events.is_empty());
  s.advance(4.2,false,1,4.,&[]);assert_eq!(s.mode,Mode::Idle);
 }
}
