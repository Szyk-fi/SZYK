//! Track preparation is stored separately from source audio. All I/O is on workers.
use serde::{Deserialize,Serialize};
use std::path::{Path,PathBuf};
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Prep {version:u32,path:PathBuf,duration:f64,pub bpm:f32,pub anchor:f32,pub valid:bool,pub cues:[Option<f64>;8]}
impl Prep {
    pub fn new(path:PathBuf,duration:f64,bpm:f32,anchor:f32,valid:bool,cues:[Option<f64>;8])->Self{Self{version:1,path,duration,bpm,anchor,valid,cues}}
    fn valid_for(&self,path:&Path,duration:f64)->bool{
        self.version==1&&self.path==path&&self.duration.is_finite()&&(self.duration-duration).abs()<0.02&&
        self.bpm.is_finite()&&(60. ..=200.).contains(&self.bpm)&&self.anchor.is_finite()&&(0. ..=1.).contains(&self.anchor)&&
        self.cues.iter().flatten().all(|v|v.is_finite()&&*v>=0.&&*v<=duration)
    }
}
fn file(path:&Path)->PathBuf{
    let mut hash=0xcbf29ce484222325u64;
    for b in path.to_string_lossy().bytes(){hash^=b as u64;hash=hash.wrapping_mul(0x100000001b3);}
    crate::util::saves_dir().join("dj").join("tracks").join(format!("{hash:016x}.json"))
}
pub(super) fn load(path:&Path,duration:f64)->Option<Prep>{
    let f=file(path);if std::fs::metadata(&f).ok()?.len()>16384{return None}
    let p:Prep=serde_json::from_slice(&std::fs::read(f).ok()?).ok()?;
    p.valid_for(path,duration).then_some(p)
}
pub(super) fn save(p:&Prep)->Result<(),String>{
    let f=file(&p.path);let dir=f.parent().ok_or("Missing preparation folder")?;
    std::fs::create_dir_all(dir).map_err(|e|e.to_string())?;
    let tmp=f.with_extension("tmp");
    use std::io::Write;
    let bytes=serde_json::to_vec_pretty(p).map_err(|e|e.to_string())?;
    let mut w=std::fs::File::create(&tmp).map_err(|e|e.to_string())?;
    w.write_all(&bytes).and_then(|_|w.sync_all()).map_err(|e|e.to_string())?;drop(w);
    std::fs::rename(tmp,f).map_err(|e|e.to_string())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn roundtrip_and_validate(){
        let path=PathBuf::from("music/test.wav");
        let p=Prep::new(path.clone(),60.,123.,0.4,true,[Some(5.);8]);
        let q:Prep=serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert!(q.valid_for(&path,60.));assert!(!q.valid_for(&path,61.));assert!(!q.valid_for(Path::new("other.wav"),60.));
    }
}
