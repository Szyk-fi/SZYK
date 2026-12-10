//! DJ master capture, independent of the screen recorder. Disk I/O stays on a worker.
use crate::audio::{OutputTap,RecTap};
use std::sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}};
use std::{path::PathBuf,thread,time::{Duration,SystemTime,UNIX_EPOCH}};
pub(super) struct Recorder {
    tap:RecTap, in_flight:AtomicBool, busy:AtomicBool, status:Mutex<String>,
}
impl Recorder {
    pub fn new()->Arc<Self>{Arc::new(Self{tap:RecTap::new(),in_flight:AtomicBool::new(false),busy:AtomicBool::new(false),status:Mutex::new("REC READY".into())})}
    pub fn running(&self)->bool{self.tap.on.load(Ordering::Acquire)}
    pub fn status(&self)->String{self.status.lock().unwrap().clone()}
    fn message(&self,text:String){*self.status.lock().unwrap()=text;}
    pub fn stop(&self){self.tap.on.store(false,Ordering::Release);}
    pub fn toggle(self:&Arc<Self>){
        if self.running(){self.stop();return}
        if self.busy.swap(true,Ordering::AcqRel){return}
        let at=self.tap.position();
        self.message("RECORDING DJ MASTER".into());self.tap.on.store(true,Ordering::Release);
        let rec=Arc::clone(self);
        thread::spawn(move||{
            let result=rec.write(at);
            rec.stop();
            rec.message(match result{Ok(p)=>format!("Saved {}",p.display()),Err(e)=>format!("Recording: {e}")});
            rec.busy.store(false,Ordering::Release);
        });
    }
    pub fn capture(&self,out:&[f32],channels:usize,sr:f32){
        if !self.running(){return}
        self.in_flight.store(true,Ordering::Release);
        self.tap.tap(out,channels,sr);
        self.in_flight.store(false,Ordering::Release);
    }
    fn write(&self,mut at:usize)->Result<PathBuf,String>{
        let dir=crate::util::saves_dir().join("dj").join("recordings");
        std::fs::create_dir_all(&dir).map_err(|e|e.to_string())?;
        let timestamp=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos();
        let final_path=dir.join(format!("DJ-{timestamp}.wav"));let partial=dir.join(format!("DJ-{timestamp}.partial.wav"));
        let mut data=Vec::with_capacity(1<<19);
        let mut writer=None;let mut format=None;
        loop {
            let finished=!self.running()&&!self.in_flight.load(Ordering::Acquire);
            data.clear();let next=self.tap.drain(at,&mut data);
            if next.wrapping_sub(at)!=data.len(){return Err(format!("capture overrun; incomplete file: {}",partial.display()))}
            at=next;
            if !data.is_empty(){
                let (rate,channels)=self.tap.format();
                if let Some(old)=format{if old!=(rate,channels){return Err("audio format changed; partial file retained".into())}}
                else{
                    if channels>u16::MAX as usize||rate==0{return Err("invalid audio format".into())}
                    let spec=hound::WavSpec{channels:channels as u16,sample_rate:rate,bits_per_sample:32,sample_format:hound::SampleFormat::Float};
                    writer=Some(hound::WavWriter::create(&partial,spec).map_err(|e|e.to_string())?);format=Some((rate,channels));
                }
                if let Some(w)=writer.as_mut(){for &s in &data{w.write_sample(s).map_err(|e|e.to_string())?;}}
            }
            if finished{break}
            thread::sleep(Duration::from_millis(20));
        }
        let Some(w)=writer else{return Err("no audio captured".into())};
        w.finalize().map_err(|e|e.to_string())?;
        std::fs::rename(&partial,&final_path).map_err(|e|e.to_string())?;
        Ok(final_path)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn capture_is_real_and_disabled_when_stopped(){
        let r=Recorder::new();let at=r.tap.position();
        r.capture(&[0.3,-0.4],2,48000.);assert_eq!(r.tap.position(),at);
        r.tap.on.store(true,Ordering::Release);
        r.capture(&[0.3,-0.4,0.2,-0.1],2,48000.);r.stop();
        let mut v=vec![];r.tap.drain(at,&mut v);
        assert_eq!(v,vec![0.3,-0.4,0.2,-0.1]);assert_eq!(r.tap.format(),(48000,2));
    }
}
