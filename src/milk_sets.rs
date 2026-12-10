//! Persistent MILK slots. The native renderer commits the complete staging file.
use super::sequence::SavedSequence;
use std::{fs,io::{self,BufRead,BufReader,Read,Write},path::{Path,PathBuf}};
pub const SLOTS:usize=8;
const MAX_HEADER:u64=524288;
const MAX_FILE:u64=1048576;
pub fn root()->PathBuf{
 if let Some(p)=std::env::var_os("ROVE_MILK_SETS").filter(|p|!p.is_empty()){return PathBuf::from(p);}
 if let Some(p)=std::env::var_os("XDG_DATA_HOME").filter(|p|!p.is_empty()){return PathBuf::from(p).join("rove/milk/sets");}
 if let Some(p)=std::env::var_os("HOME").filter(|p|!p.is_empty()){return PathBuf::from(p).join(".local/share/rove/milk/sets");}
 PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("user-data/milk/sets")
}
fn path(root:&Path,slot:usize,pending:bool)->PathBuf{
 root.join(format!("set-{}.{}",slot+1,if pending{"pending"}else{"milkset"}))
}
fn invalid()->io::Error{io::Error::new(io::ErrorKind::InvalidData,"Invalid MILK set")}
pub fn stage(root:&Path,slot:usize,s:&SavedSequence)->io::Result<()>{
 if slot>=SLOTS||!s.validate(){return Err(invalid());}
 fs::create_dir_all(root)?;
 let data=serde_json::to_vec(s).map_err(|_|invalid())?;
 if data.len() as u64>=MAX_HEADER{return Err(invalid());}
 let mut f=fs::File::create(path(root,slot,true))?;
 f.write_all(&data)?;f.write_all(b"\n")?;f.sync_all()
}
pub fn read(root:&Path,slot:usize)->io::Result<SavedSequence>{
 if slot>=SLOTS{return Err(invalid());}
 let f=fs::File::open(path(root,slot,false))?;
 if f.metadata()?.len()>MAX_FILE{return Err(invalid());}
 let mut reader=BufReader::new(f);
 let mut header=String::new();
 reader.by_ref().take(MAX_HEADER+1).read_line(&mut header)?;
 if header.len() as u64>MAX_HEADER||!header.ends_with('\n'){return Err(invalid());}
 let mut magic=String::new();
 reader.read_line(&mut magic)?;
 if magic.trim_end()!="MILK_NATIVE_1"{return Err(invalid());}
 let s:SavedSequence=serde_json::from_str(&header).map_err(|_|invalid())?;
 if !s.validate(){return Err(invalid());}
 Ok(s)
}
pub fn exists(root:&Path,slot:usize)->bool{slot<SLOTS&&path(root,slot,false).is_file()}
pub fn summary(root:&Path,slot:usize)->String{
 match read(root,slot){Ok(s)=>format!("{} BAR • {} EVENTS",s.bars,s.events.len()),Err(_) if exists(root,slot)=>"INVALID SET".into(),Err(_)=>"EMPTY".into()}
}
pub fn discard_stage(root:&Path,slot:usize){if slot<SLOTS{let _=fs::remove_file(path(root,slot,true));}}
#[cfg(test)]
mod tests{
 use super::*;
 use super::super::sequence::{Sequence,Event};
 #[test]fn stages_and_reads_versioned_snapshot(){
  let root=std::env::temp_dir().join(format!("rove-milk-test-{}",std::process::id()));
  let _=fs::remove_dir_all(&root);
  let mut seq=Sequence::default();seq.events.push(Event{tick:12,cmd:350});
  let mut s=seq.snapshot(true);s.modulation.routes[0]=super::super::modulation::Route{source:1,dest:5,depth:-40};stage(&root,0,&s).unwrap();
  assert!(!exists(&root,0));
  let mut f=fs::OpenOptions::new().append(true).open(path(&root,0,true)).unwrap();
  f.write_all(b"MILK_NATIVE_1\n").unwrap();drop(f);
  fs::rename(path(&root,0,true),path(&root,0,false)).unwrap();
  let restored=read(&root,0).unwrap();assert!(restored.quantize);assert_eq!(restored.events,seq.events);assert_eq!(restored.modulation.routes[0].depth,-40);assert_eq!(restored.modulation.routes[0].dest,5);
  fs::remove_dir_all(root).unwrap();
 }
 #[test]fn old_set_has_default_modulation(){
  let json=r#"{"version":1,"bars":4,"ticks":384,"events":[],"quantize":true}"#;
  let s:SavedSequence=serde_json::from_str(json).unwrap();assert!(s.validate());assert!(s.modulation.routes.iter().all(|r|r.source==0));
 }
 #[test]fn rejects_bad_automation(){
  let mut s=Sequence::default().snapshot(false);s.events.push(Event{tick:0,cmd:4});assert!(!s.validate());
 }
}
