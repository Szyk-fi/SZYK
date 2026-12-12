//! Native DJ: four real file decks, one shallow performance surface.
//! The historical browser suite remains in apps/dj as a migration reference,
//! but the device never opens it. Decode/overview run off the audio thread.
use crate::app::{App, Input, RowShape};
use crate::apps::collection::{Clip, decode};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, BUS_FRAMES};
use crate::display::{FrameBuffer, WIDTH, HEIGHT};
use crate::util::AtomicF32;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use std::{path::{Path,PathBuf}, sync::{Arc,Mutex,mpsc,atomic::{AtomicUsize,Ordering}}, thread};

#[path="dj/analysis.rs"] mod analysis;
#[path="dj/wave_render.rs"] mod wave_render;
#[path="dj/prep.rs"] mod prep;
#[path="dj/record.rs"] mod record;
#[path="dj/library.rs"] mod library;
#[path="dj/stems.rs"] mod stems;
#[path="dj/keylock.rs"] mod keylock;
const DECKS:usize=4;
const BINS:usize=64;
const VISUAL_PER_DECK:usize=BINS*5;
const STRIDE:usize=14;
const FILE_START:usize=64;
// Fixed per-deck rows come first (shell contract), then the library rows below.
const FIXED_ROWS:usize=122;
const LIB_BASE:usize=FIXED_ROWS;
const LIB_ROWS_PER_TRACK:usize=4;
const STEM_BASE:usize=LIB_BASE+4+8*LIB_ROWS_PER_TRACK;
/// Tracks per library page. Rows 0..8 keep their original model slots; rows 8.. live after everything else
/// (EXTRA_BASE, EXTRA_VISUAL) so the indices the rest of the panel reads never move.
const LIB_PAGE:usize=14;
const EXTRA_BASE:usize=STEM_BASE+DECKS;
/// Chord labels: per deck 8 visible chord segments, then per deck the chord under each of the 8 chop pads.
const CHORD_BASE:usize=EXTRA_BASE+(LIB_PAGE-8)*LIB_ROWS_PER_TRACK;
const MODEL_ROWS:usize=CHORD_BASE+64;
const EXTRA_VISUAL:usize=STEM_VISUAL+20+12;
/// Four key-lock flags sit after the extra library rows.
const KEYLOCK_VISUAL:usize=EXTRA_VISUAL+2*(LIB_PAGE-8);
/// Then, per deck, where the chop start and slice-end lines sit across the waveform picture (0..1, 0 = not shown),
/// where the loop in and out lines sit, and up to 8 chord segments (start, end) in view.
const CHOPVIEW:usize=KEYLOCK_VISUAL+4;
const LOOPVIEW:usize=CHOPVIEW+8;
const CHORDVIEW:usize=LOOPVIEW+8;
/// Trim (4), pitch bend as 0..1 (4) and slip (4), one per deck.
const DECKCTL:usize=CHORDVIEW+64;
const VISUAL_TOTAL:usize=DECKCTL+12;
// slint_visual layout after the four decks: 20 library floats, then each deck's four stem gains.
const STEM_VISUAL:usize=4*VISUAL_PER_DECK+20;
// Command codes for the library (kept clear of the deck ops at 100..=199).
const CMD_LETTER:i32=64;   // 64 = '#', 65..=90 = A..Z
const CMD_SORT:i32=91;     // 91..=97, one per Sort::ALL
const CMD_FILTER:i32=98;
const CMD_MATCH:i32=99;
const CMD_STEM_BANK:i32=39;  // the STEMS bank is index 5; 35..=38 are crossfader curves so it cannot ride on 30+bank
const CMD_TRIM:i32=330;      // 330 + deck: channel trim, 0..1 is -12..+12 dB
const CMD_BEND:i32=334;      // 334 + deck: momentary pitch bend, -1..1 is -8..+8 %
const CMD_SLIP:i32=338;      // 338 + deck: toggle slip (leaving a loop or reverse rejoins where the track would have been)
const BEND_RANGE:f32=0.08;
const CMD_DJFILTER:i32=264;  // 264 + deck: one-knob DJ filter, 0 low-pass .. 0.5 off .. 1 high-pass
const CMD_PADMODE:i32=248;   // 248 + deck*4 + mode: 0 CUE, 1 CHOP, 2 LOOP, 3 ROLL
const CMD_CHOPSET:i32=310;   // 310 + deck*2 + (0 start of the first slice, 1 end of it): drag a flag, value is the position across the picture
const CMD_LOOPSET:i32=318;   // 318 + deck*2 + (0 loop in, 1 loop out)
const CMD_KEYLOCK:i32=302;  // 302 + deck: toggle key lock (tempo changes without changing pitch)
const CMD_PAD:i32=270;       // 270 + deck*8 + pad: a pad press, meaning depends on the deck's pad mode
const CMD_ZOOM:i32=240;      // 240 + deck*2 + (0 zoom out, 1 zoom in): beats across the waveform, halved or doubled
const CMD_STEM:i32=200;      // 200 + deck*10 + op: 0 separate, 1..=4 stem level, 5..=8 mute toggle, 9 solo toggle
const BEAT_LENGTHS:[f64;6]=[0.25,0.5,1.,2.,4.,8.];
const LETTERS:[&str;4]=["A","B","C","D"];

/// The four separated stems of a track, kept as 16-bit PCM like the clip itself (a 5 minute track costs ~230 MB as f32).
/// `peaks` is each stem's peak every 2.5 ms (the wave_render grid), so the waveform can draw what every stem is doing.
struct StemSet{parts:[crate::apps::collection::Pcm;4],method:&'static str,peaks:[Vec<u8>;4]}
struct Deck {
    trim:f32, bend:f32, slip:bool, slip_pos:f64,
    stems:Option<Arc<StemSet>>, stem_gain:[f32;4], stem_busy:bool, stem_status:String,
    table:Option<Arc<wave_render::Table>>, zoom:f32, pad_mode:u8, chop_origin:f64, chop_beats:f32, filter:f32, keylock:bool,
    clip:Option<Clip>, pos:f64, playing:bool, gain:f32, rate:f32,
    eq:[f32;3], cues:[Option<f64>;8], loop_range:Option<(f64,f64)>,
    loop_in:Option<f64>, wave:[f32;BINS], side:usize, generation:u64,
    busy:bool, status:String,
    bpm:f32,anchor:f32,loop_beats:usize,reverse:bool,
    analysis:Arc<analysis::Analysis>, grid_valid:bool, sync:Option<usize>, quantize:bool, track_path:Option<PathBuf>,
}
impl Deck {
    fn new(i:usize)->Self{Self{stems:None,stem_gain:[1.;4],stem_busy:false,stem_status:"Not separated".into(),table:None,zoom:8.,pad_mode:0,chop_origin:0.,chop_beats:1.,filter:0.5,trim:0.5,bend:0.,slip:false,slip_pos:0.,keylock:false,clip:None,pos:0.,playing:false,gain:0.85,rate:1.,
        eq:[0.;3],cues:[None;8],loop_range:None,loop_in:None,wave:[0.;BINS],
        side:i%2,generation:0,busy:false,status:"Load a track".into(),bpm:120.,anchor:0.,loop_beats:4,reverse:false,analysis:Arc::new(analysis::Analysis::empty()),grid_valid:false,sync:None,quantize:false,track_path:None}}
    fn seek(&mut self,v:f32){if let Some(c)=&self.clip{self.pos=v.clamp(0.,1.) as f64*c.samples.len().saturating_sub(1) as f64;}}
    fn reset_play(&mut self){self.playing=false;self.pos=0.;self.loop_range=None;self.loop_in=None;self.bend=0.;self.slip_pos=0.;}
    /// Leaving a loop or reverse with slip on jumps to where the track would have reached.
    fn rejoin(&mut self){if self.slip&&self.playing{self.pos=self.slip_pos;}}
    fn duration(&self)->f64{self.clip.as_ref().map_or(0.,|c|c.samples.len() as f64/c.rate as f64)}
    fn position(&self)->f32{self.clip.as_ref().map_or(0.,|c|(self.pos/c.samples.len().max(1) as f64).clamp(0.,1.) as f32)}
    fn seconds(&self)->f64{self.clip.as_ref().map_or(0.,|c|self.pos/c.rate as f64)}
    fn period(&self)->f64{60./self.bpm as f64}
    /// Centre and width, in seconds, of what the detail waveform shows (must match slint_images).
    fn view(&self)->(f64,f64){(self.seconds(),(self.zoom as f64*self.period()).clamp(0.5,300.))}
    /// Where a time sits across the detail picture, 0..1 when it is in view.
    fn frac(&self,t:f64)->f32{let (c,sp)=self.view();((t-c)/sp+0.5) as f32}
    /// The time under a position across the picture, snapped to sixteenth beats when there is a grid.
    fn time_at(&self,v:f32)->f64{let (c,sp)=self.view();let t=c-sp/2.+v.clamp(0.,1.) as f64*sp;
        if self.grid_valid{let p=self.period();(((t/p-self.anchor as f64)*16.).round()/16.+self.anchor as f64)*p}else{t}}
    /// Chord segments in view: (start frac, end frac, name), at most 8.
    fn chords_in_view(&self)->Vec<(f32,f32,String)>{let (c,sp)=self.view();let (lo,hi)=(c-sp/2.,c+sp/2.);
        self.analysis.chords.iter().filter(|h|h.end as f64>lo&&(h.start as f64)<hi).take(8).map(|h|(self.frac(h.start as f64).clamp(0.,1.),self.frac(h.end as f64).clamp(0.,1.),h.name())).collect()}
    fn beat(&self)->f64{self.seconds()/self.period()-self.anchor as f64}
    fn snapped(&self,pos:f64)->f64{
        if !self.quantize||!self.grid_valid{return pos}
        let Some(c)=&self.clip else{return pos};
        let p=self.period()*c.rate as f64;let a=p*self.anchor as f64;
        (((pos-a)/p).round()*p+a).clamp(0.,c.samples.len().saturating_sub(1) as f64)
    }
    fn detail_wave(analysis:&analysis::Analysis,seconds:f64,period:f64,anchor:f64,grid_valid:bool)->Vec<f32>{
        // Eight source beats centred on the playhead. All colours are measured envelopes.
        let mut out=Vec::with_capacity(BINS*4);
        for i in 0..BINS{
            let t=seconds+(i as f64/8.-4.)*period;
            let b=analysis.at(t);
            let scale=|v:f32|(v*2.).sqrt().clamp(0.,1.);
            let grid=if grid_valid&&((t/period-anchor+0.0625).rem_euclid(1.)<0.125){1.}else{0.};
            out.extend([scale(b.low),scale(b.mid),scale(b.high),grid]);
        }
        out
    }
}
type Slot=Arc<Mutex<Deck>>;
enum Work { Library(Vec<library::Track>), Analysed(PathBuf,f32,Option<(u8,bool)>,f32), AnalysisDone, Stems(usize,u64,Result<StemSet,String>), Loaded(usize,Result<(Clip,[f32;BINS],analysis::Analysis,PathBuf,Option<prep::Prep>,Arc<wave_render::Table>),String>), Saved(usize,u64,Result<(),String>) }
enum PrepJob{Save(usize,u64,prep::Prep)}
fn media_root()->PathBuf {std::env::var_os("PORTAMAX_MEDIA_DIR").map(PathBuf::from).unwrap_or_else(||PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("media"))}
fn scan(root:&Path,depth:usize,out:&mut Vec<PathBuf>){
    if depth>4||out.len()>=1024{return}
    if let Ok(entries)=std::fs::read_dir(root){for e in entries.flatten(){let p=e.path();
        if e.file_type().is_ok_and(|t|t.is_dir()){scan(&p,depth+1,out)}
        else if p.is_file()&&decode::supported(&p){out.push(p)}
        if out.len()>=1024{break}
    }}
}
/// 0..1 loudness-weighted brightness from the analysis envelope: how hard the track hits.
fn energy_of(a:&analysis::Analysis)->f32{
    if a.bands.is_empty(){return 0.}
    let sum:f32=a.bands.iter().map(|b|b.low*0.5+b.mid+b.high*1.5).sum();
    (sum/a.bands.len() as f32*3.).clamp(0.,1.)
}
fn timestamp(s:f64)->String{let s=s.max(0.) as u64;format!("{}:{:02}",s/60,s%60)}
fn waveform(c:&Clip)->[f32;BINS]{
    let v=c.samples.overview(BINS);
    std::array::from_fn(|i|v.get(i).copied().unwrap_or(0.).clamp(0.,1.))
}
fn fader(x:f32,side:usize)->f32{let a=x.clamp(0.,1.)*std::f32::consts::FRAC_PI_2;if side==0{a.cos()}else{a.sin()}}
fn curve_gain(x:f32,side:usize,mode:usize,custom:&[f32;10])->f32{
    let x=x.clamp(0.,1.);
    match mode{
        1=>if side==0{1.-x}else{x},
        2=>if side==0{if x>=0.98{0.}else{1.}}else if x<=0.02{0.}else{1.},
        3=>{let pos=x*4.;let i=(pos.floor() as usize).min(3);let f=pos-i as f32;let b=side*5;custom[b+i]*(1.-f)+custom[b+i+1]*f},
        _=>fader(x,side)
    }
}
pub struct DjApp {
    decks:[Slot;DECKS],cross:Arc<AtomicF32>,master:Arc<AtomicF32>,
    curve:Arc<AtomicUsize>,custom:Arc<[AtomicF32;10]>,bank:usize,
    output:Arc<Mutex<Vec<f32>>>,selected:usize,focus:usize,held:[bool;16],
    lib:library::Library,query:library::Query,view:Vec<usize>,analysing:bool,saved_at:usize,page:usize,scanning:bool,tx:mpsc::Sender<Work>,rx:mpsc::Receiver<Work>,status:String, prep_tx:mpsc::Sender<PrepJob>, recorder:Arc<record::Recorder>,
}
impl DjApp {
    fn new(bus:Arc<AudioBus>)->Self{
        let (tx,rx)=mpsc::channel();
        let (prep_tx,prep_rx)=mpsc::channel();
        let reports=tx.clone();
        thread::spawn(move||while let Ok(PrepJob::Save(k,generation,p))=prep_rx.recv(){
            let result=prep::save(&p);let _=reports.send(Work::Saved(k,generation,result));
        });
        Self{decks:std::array::from_fn(|i|Arc::new(Mutex::new(Deck::new(i)))),
            cross:Arc::new(AtomicF32::new(0.5)),master:Arc::new(AtomicF32::new(0.7)),
            curve:Arc::new(AtomicUsize::new(0)),custom:Arc::new(std::array::from_fn(|i|AtomicF32::new(if i<5{1.-i as f32/4.}else{(i-5) as f32/4.}))),bank:0,
            output:bus.register("DJ"),selected:0,focus:0,held:[false;16],lib:library::Library::load(&library::cache_file()),query:library::Query::default(),view:vec![],analysing:false,saved_at:0,page:0,scanning:false,tx,rx,status:"Open LIBRARY to load tracks".into(),prep_tx,recorder:record::Recorder::new()}.with_view()
    }
    fn with_view(mut self)->Self{self.rebuild_view();self}
    fn rebuild_view(&mut self){self.view=self.lib.view(&self.query);let pages=self.view.len().div_ceil(LIB_PAGE).max(1);self.page=self.page.min(pages-1);}
    /// Index of the track on `deck` in the library, so MATCH can rank against it.
    fn deck_track(&self,deck:usize)->Option<usize>{
        let path=self.decks[deck].lock().unwrap().track_path.clone()?;
        self.lib.tracks.iter().position(|t|t.path==path||t.path.canonicalize().ok().as_ref()==Some(&path))
    }
    fn scan(&mut self){if self.scanning{return}self.scanning=true;self.status="Scanning media…".into();let tx=self.tx.clone();
        thread::spawn(move||{let mut files=vec![];scan(&media_root(),0,&mut files);files.sort();
            let tracks=files.iter().map(|p|library::scan_track(p)).collect();let _=tx.send(Work::Library(tracks));});}
    /// One worker analyses unanalysed tracks one at a time (decode is the cost), so BPM/key/energy fill in while you browse.
    fn analyse_pending(&mut self){
        if self.analysing{return}
        let todo:Vec<PathBuf>=self.lib.tracks.iter().filter(|t|!t.analysed).map(|t|t.path.clone()).collect();
        if todo.is_empty(){return}
        self.analysing=true;let tx=self.tx.clone();
        thread::spawn(move||{for path in todo{
            let r=decode::load(&path).ok().map(|c|{let a=analysis::analyze(&c);let e=energy_of(&a);(if a.confidence>=0.12{a.bpm}else{0.},a.key.map(|(k,m)|(k as u8,m)),e)});
            let (bpm,key,energy)=r.unwrap_or((0.,None,0.));
            if tx.send(Work::Analysed(path,bpm,key,energy)).is_err(){return}
        }let _=tx.send(Work::AnalysisDone);});
    }
    /// Jump the list so the first row starts with `letter` (0 = digits and symbols, 1..=26 = A..Z) in the current sort's text.
    fn jump_to_letter(&mut self,letter:usize){
        let first=|t:&library::Track|{let s=if self.query.sort==library::Sort::Artist&&!t.artist.is_empty(){&t.artist}else{&t.title};s.chars().next().map(|c|c.to_ascii_uppercase()).unwrap_or(' ')};
        let want=|c:char|if letter==0{!c.is_ascii_alphabetic()}else{c==(b'A'+letter as u8-1) as char};
        if let Some(pos)=self.view.iter().position(|&i|want(first(&self.lib.tracks[i]))){self.page=pos/LIB_PAGE;}
    }
    fn save_library(&mut self){if let Err(e)=self.lib.save(&library::cache_file()){self.status=format!("Library save failed: {e}")}}
    fn load(&mut self,i:usize){let Some(&idx)=self.view.get(self.page*LIB_PAGE+i)else{return};let Some(path)=self.lib.tracks.get(idx).map(|t|t.path.clone())else{return};let k=self.selected;
        {let mut d=self.decks[k].lock().unwrap();if d.busy{return}d.busy=true;d.playing=false;d.status="Loading…".into();}
        let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0,|d|d.as_secs());
        self.lib.record_play(&path,now);
        let tx=self.tx.clone();thread::spawn(move||{let path=path.canonicalize().unwrap_or(path);let result=decode::load(&path).map(|c|{let w=waveform(&c);let mut a=analysis::analyze(&c);a.chords=analysis::detect_chords(&c,a.bpm,a.anchor,a.confidence>=0.12);let p=prep::load(&path,c.samples.len() as f64/c.rate as f64);let tab=Arc::new(wave_render::Table::from_frames(c.samples.len(),c.rate,|i|c.samples.at(i)));(c,w,a,path,p,tab)});let _=tx.send(Work::Loaded(k,result));});}
    fn poll(&mut self){while let Ok(w)=self.rx.try_recv(){match w{
        Work::Library(f)=>{self.scanning=false;self.lib.merge_scan(f);self.page=0;self.rebuild_view();self.save_library();self.status=if self.lib.tracks.is_empty(){"No audio in media/ (or PORTAMAX_MEDIA_DIR)".into()}else{format!("{} tracks",self.lib.tracks.len())};self.analyse_pending();}
        Work::Analysed(path,bpm,key,energy)=>{self.lib.apply_analysis(&path,bpm,key,energy);self.saved_at+=1;if self.saved_at%12==0{self.save_library();}if self.query.sort!=library::Sort::Title||self.query.filter==library::Filter::New{self.rebuild_view();}}
        Work::AnalysisDone=>{self.analysing=false;self.save_library();self.rebuild_view();}
        Work::Loaded(i,r)=>{let mut d=self.decks[i].lock().unwrap();d.busy=false;match r{
            Ok((c,w,a,path,p,tab))=>{if let Some(tp)=self.lib.tracks.iter().find(|t|t.path.canonicalize().ok().as_ref()==Some(&path)).map(|t|t.path.clone()){self.lib.apply_analysis(&tp,if a.confidence>=0.12{a.bpm}else{0.},a.key.map(|(k,m)|(k as u8,m)),energy_of(&a));}
                d.reset_play();d.cues=[None;8];d.stems=None;d.stem_gain=[1.;4];d.stem_busy=false;d.stem_status="Not separated".into();d.clip=Some(c);d.table=Some(tab);d.wave=w;d.generation=d.generation.wrapping_add(1);d.bpm=a.bpm;d.anchor=a.anchor;d.reverse=false;d.sync=None;d.grid_valid=a.confidence>=0.12;d.status=if d.grid_valid{format!("Auto grid · {:.0}% confidence",a.confidence*100.)}else{"Set BPM / grid".into()};d.analysis=Arc::new(a);d.track_path=Some(path);if let Some(p)=p{d.bpm=p.bpm;d.anchor=p.anchor;d.grid_valid=p.valid;let rate=d.clip.as_ref().unwrap().rate as f64;let last=d.clip.as_ref().unwrap().samples.len().saturating_sub(1) as f64;d.cues=p.cues.map(|v|v.map(|sec|(sec*rate).min(last)));d.status="Saved preparation restored".into();}}
            Err(e)=>d.status=e,
        }}
        Work::Stems(k,generation,r)=>{let mut d=self.decks[k].lock().unwrap();if d.generation==generation{d.stem_busy=false;match r{
            Ok(set)=>{if let Some(t)=d.table.clone(){d.table=Some(Arc::new(wave_render::Table{peak:t.peak.clone(),rms:t.rms.clone(),stem:set.peaks.clone()}));}d.stem_status=format!("Ready · {}",set.method.split(' ').next().unwrap_or(""));d.stems=Some(Arc::new(set));d.stem_gain=[1.;4];}
            Err(e)=>d.stem_status=format!("Failed: {e}"),
        }}}
        Work::Saved(k,generation,result)=>{let mut d=self.decks[k].lock().unwrap();if d.generation==generation{d.status=match result{Ok(())=>"Track preparation saved".into(),Err(e)=>format!("Save failed: {e}")};}}
    }}}
    /// Split the deck's track into stems on a worker. The audio thread keeps playing the untouched track until the set lands.
    fn separate(&mut self,k:usize){
        let (samples,rate,generation)={
            let mut d=self.decks[k].lock().unwrap();
            let Some(c)=d.clip.as_ref()else{return};
            if d.stem_busy||d.stems.is_some(){return}
            let job=(c.samples.clone(),c.rate,d.generation);
            d.stem_busy=true;d.stem_status="Separating…".into();job
        };
        let tx=self.tx.clone();
        thread::spawn(move||{
            let sep=stems::best_separator();let method=sep.name();
            let r=sep.separate(&samples.frames(usize::MAX),rate).map(|s|{
                let peaks=std::array::from_fn(|i|wave_render::Table::from_frames(s.parts[i].len(),rate,|j|s.parts[i][j]).peak);
                let parts=s.parts.map(|v|{let mut p=crate::apps::collection::Pcm::with_capacity(v.len());for f in v{p.push(f)}p});
                StemSet{parts,method,peaks}
            });
            let _=tx.send(Work::Stems(k,generation,r));
        });
    }
    fn stem_command(&mut self,cmd:i32,v:f32){
        let k=((cmd-CMD_STEM)/10) as usize;let op=(cmd-CMD_STEM)%10;
        if k>=DECKS{return}
        if op==0{self.separate(k);return}
        let mut d=self.decks[k].lock().unwrap();
        if d.stems.is_none(){return}
        match op{
            1..=4=>d.stem_gain[(op-1) as usize]=v.clamp(0.,1.),
            5..=8=>{let i=(op-5) as usize;d.stem_gain[i]=if d.stem_gain[i]>0.001{0.}else{1.};}
            // Solo: this stem alone; pressing it again when it is already alone brings everything back.
            _=>{let i=((v.max(0.)) as usize).min(3);let alone=(0..4).all(|j|if j==i{d.stem_gain[j]>0.999}else{d.stem_gain[j]<0.001});
                d.stem_gain=if alone{[1.;4]}else{std::array::from_fn(|j|if j==i{1.}else{0.})};}
        }
    }
    fn save_prep(&mut self){
        let k=self.selected;let mut d=self.decks[k].lock().unwrap();
        let Some(path)=d.track_path.clone()else{return};
        let Some(c)=d.clip.as_ref()else{return};
        let rate=c.rate as f64;
        let p=prep::Prep::new(path,d.duration(),d.bpm,d.anchor,d.grid_valid,d.cues.map(|v|v.map(|frames|frames/rate)));
        d.status=if self.prep_tx.send(PrepJob::Save(k,d.generation,p)).is_ok(){"Saving preparation…".into()}else{"Save worker unavailable".into()};
    }
    fn command(&mut self,cmd:i32,v:f32){
        if !v.is_finite(){return}
        match cmd {
            0..=3=>self.selected=cmd as usize,
            4=>self.scan(),
            5=>self.page=self.page.saturating_sub(1),
            6=>{if (self.page+1)*LIB_PAGE<self.view.len(){self.page+=1}},
            CMD_LETTER..=90=>self.jump_to_letter((cmd-CMD_LETTER) as usize),
            CMD_SORT..=97=>{let s=library::Sort::ALL[(cmd-CMD_SORT) as usize];if self.query.sort==s{self.query.descending=!self.query.descending}else{self.query.sort=s;self.query.descending=false}
                if s==library::Sort::Match{self.query.reference=self.deck_track(self.selected)}self.page=0;self.rebuild_view();},
            CMD_FILTER=>{use library::Filter::*;self.query.filter=match self.query.filter{All=>History,History=>New,New=>All};self.page=0;self.rebuild_view();},
            CMD_STEM_BANK=>{if self.bank!=5{self.bank=5;self.focus=0;}},
            CMD_STEM..=239=>self.stem_command(cmd,v),
            CMD_CHOPSET..=317=>{let k=((cmd-CMD_CHOPSET)/2) as usize;let end=(cmd-CMD_CHOPSET)%2==1;if k<DECKS{let mut d=self.decks[k].lock().unwrap();
                let rate=d.clip.as_ref().map_or(0.,|c|c.rate as f64);
                if d.pad_mode==1&&rate>0.{let t=d.time_at(v).max(0.);
                    if end{let beats=((t-d.chop_origin/rate)/d.period()*16.).round()/16.;d.chop_beats=(beats as f32).clamp(0.0625,8.);}else{d.chop_origin=t*rate;}}}},
            CMD_LOOPSET..=325=>{let k=((cmd-CMD_LOOPSET)/2) as usize;let out=(cmd-CMD_LOOPSET)%2==1;if k<DECKS{let mut d=self.decks[k].lock().unwrap();
                if let (Some((a,b)),Some(c))=(d.loop_range,d.clip.as_ref()){let (rate,len)=(c.rate as f64,c.samples.len() as f64);let t=(d.time_at(v)*rate).clamp(0.,len);
                    d.loop_range=Some(if out{(a,t.max(a+32.).min(len))}else{(t.min(b-32.).max(0.),b)});}}},
            CMD_KEYLOCK..=305=>{let k=(cmd-CMD_KEYLOCK) as usize;if k<DECKS{let mut d=self.decks[k].lock().unwrap();d.keylock=!d.keylock;}},
            CMD_TRIM..=333=>{let k=(cmd-CMD_TRIM) as usize;self.decks[k].lock().unwrap().trim=v.clamp(0.,1.);},
            CMD_BEND..=337=>{let k=(cmd-CMD_BEND) as usize;self.decks[k].lock().unwrap().bend=v.clamp(-1.,1.);},
            CMD_SLIP..=341=>{let k=(cmd-CMD_SLIP) as usize;let mut d=self.decks[k].lock().unwrap();d.slip=!d.slip;d.slip_pos=d.pos;},
            CMD_DJFILTER..=267=>{let k=(cmd-CMD_DJFILTER) as usize;if k<DECKS{self.decks[k].lock().unwrap().filter=v.clamp(0.,1.);}},
            CMD_PADMODE..=263=>{let k=((cmd-CMD_PADMODE)/4) as usize;if k<DECKS{let mut d=self.decks[k].lock().unwrap();d.pad_mode=((cmd-CMD_PADMODE)%4) as u8;
                // Chop slices start from the beat the playhead is on when the mode is entered.
                if d.pad_mode==1{if let Some(c)=d.clip.as_ref(){let pf=d.period()*c.rate as f64;let a=pf*d.anchor as f64;d.chop_origin=(((d.pos-a)/pf).floor()*pf+a).max(0.);}}}},
            CMD_PAD..=301=>{let k=((cmd-CMD_PAD)/8) as usize;let j=((cmd-CMD_PAD)%8) as usize;if k<DECKS{let mut d=self.decks[k].lock().unwrap();
                let Some(c)=d.clip.as_ref()else{return};let (rate,last)=(c.rate as f64,c.samples.len().saturating_sub(1) as f64);
                let pf=d.period()*rate;
                match d.pad_mode{
                    1=>{let start=(d.chop_origin+j as f64*d.chop_beats as f64*pf).clamp(0.,last);d.pos=start;d.playing=true;d.loop_range=None;d.loop_in=None;}
                    2|3=>{const LOOPS:[f64;8]=[0.25,0.5,1.,2.,4.,8.,16.,32.];const ROLLS:[f64;8]=[0.0625,0.125,0.25,0.5,0.75,1.,1.5,2.];
                        let beats=if d.pad_mode==2{LOOPS[j]}else{ROLLS[j]};
                        let a=pf*d.anchor as f64;let start=(((d.pos-a)/pf).floor()*pf+a).max(0.);let end=(start+pf*beats).min(last);
                        // Tapping the pad of the loop that is already running leaves it.
                        if d.loop_range.is_some_and(|(s0,e0)|((e0-s0)-(end-start)).abs()<2.){d.loop_range=None;d.loop_in=None;d.rejoin();}else if end>start+32.{d.loop_range=Some((start,end));d.loop_in=None;d.pos=start;}}
                    _=>{if let Some(p)=d.cues[j]{d.pos=p}else{d.cues[j]=Some(d.snapped(d.pos))}}
                }}},
            CMD_ZOOM..=247=>{let k=((cmd-CMD_ZOOM)/2) as usize;if k<DECKS{let mut d=self.decks[k].lock().unwrap();d.zoom=if (cmd-CMD_ZOOM)%2==1{(d.zoom/2.).max(1.)}else{(d.zoom*2.).min(128.)};}},
            CMD_MATCH=>{if self.query.sort==library::Sort::Match{self.query.sort=library::Sort::Title;self.query.reference=None}else{self.query.sort=library::Sort::Match;self.query.reference=self.deck_track(self.selected)}self.query.descending=false;self.page=0;self.rebuild_view();},
            7=>self.silence(),
            8=>{if self.bank==0{self.focus=0;}self.cross.set(v.clamp(0.,1.));},
            9=>{if self.bank==0{self.focus=1;}self.master.set(v.clamp(0.,1.));},
            10..=23=>self.load((cmd-10) as usize),
            30..=34=>{let bank=(cmd-30) as usize;if self.bank!=bank{self.bank=bank;self.focus=0;}},
            35..=38=>self.curve.store((cmd-35) as usize,Ordering::Relaxed),
            40..=43=>self.sync_to((cmd-40) as usize),
            60=>{let mut d=self.decks[self.selected].lock().unwrap();d.sync=None;d.status="Sync off".into();},
            61=>{let mut d=self.decks[self.selected].lock().unwrap();d.quantize=!d.quantize;},
            62=>self.save_prep(),
            63=>self.recorder.toggle(),
            50..=59=>{self.focus=(cmd-50) as usize;self.custom[(cmd-50) as usize].set(v.clamp(0.,1.));self.curve.store(3,Ordering::Relaxed);},
            100..=199=>{
                let k=((cmd-100)/25) as usize;let op=(cmd-100)%25;
                if self.bank==0&&(2..=6).contains(&op){self.focus=op as usize;}else if self.bank==1&&(19..=20).contains(&op){self.focus=(op-19) as usize;}else if self.bank==2&&op==21{self.focus=0;}
                let mut d=self.decks[k].lock().unwrap();
                match op{
                    0=>{if !d.busy&&d.clip.is_some(){d.playing=!d.playing;if d.playing{if d.reverse&&d.pos<1.{if let Some(c)=d.clip.as_ref(){d.pos=c.samples.len().saturating_sub(1) as f64;}}else if !d.reverse&&d.position()>=0.99999{d.pos=0.;}}}},
                    1=>d.seek(v),
                    2=>d.gain=v.clamp(0.,1.),
                    3=>{d.rate=0.5+1.5*v.clamp(0.,1.);d.sync=None;},
                    4..=6=>d.eq[(op-4) as usize]=v.clamp(0.,1.)*30.-24.,
                    7=>{if d.clip.is_some(){if d.loop_range.is_some(){d.loop_range=None;d.loop_in=None;d.rejoin();}
                        else if let Some(start)=d.loop_in{let end=d.snapped(d.pos);if end>start+32.{d.loop_range=Some((start,end));d.pos=start;}else{d.status="Move forward before LOOP OUT".into();}}
                        else{d.loop_in=Some(d.snapped(d.pos));}}},
                    8=>d.reset_play(),
                    9..=16=>{if d.clip.is_some(){let j=(op-9) as usize;if let Some(p)=d.cues[j]{d.pos=p}else{d.cues[j]=Some(d.snapped(d.pos))}}},
                    17=>d.cues=[None;8],
                    18=>d.side=1-d.side,
                    19=>{d.bpm=60.+v.clamp(0.,1.)*140.;d.grid_valid=true;d.sync=None;},
                    20=>{d.anchor=v.clamp(0.,1.);d.grid_valid=true;d.sync=None;},
                    21=>d.loop_beats=(v.clamp(0.,1.)*5.).round() as usize,
                    22=>{if d.loop_range.is_some(){d.loop_range=None;d.loop_in=None;d.rejoin();}else if let Some(c)=d.clip.as_ref(){let period=d.period()*c.rate as f64;let anchor=period*d.anchor as f64;let start=((d.pos-anchor)/period).floor()*period+anchor;let start=start.max(0.);let end=(start+period*BEAT_LENGTHS[d.loop_beats]).min(c.samples.len() as f64);if end-start>32.{d.loop_range=Some((start,end));d.loop_in=None;d.pos=start;}}},
                    23=>{let next=d.seconds()+(v.clamp(-32.,32.) as f64)*d.period();let dur=d.duration();if dur>0.{d.seek((next/dur) as f32);}},
                    24=>{d.reverse=!d.reverse;d.sync=None;if !d.reverse&&d.loop_range.is_none(){d.rejoin();}if d.reverse&&d.pos<1.{if let Some(c)=d.clip.as_ref(){d.pos=c.samples.len().saturating_sub(1) as f64;}}},
                    _=>{}
                }
            }
            _=>{}
        }
    }
    fn sync_to(&mut self,reference:usize){
        if reference==self.selected{return}
        let (tempo,phase)={
            let d=self.decks[reference].lock().unwrap();
            if d.clip.is_none()||d.reverse||!d.grid_valid{return}
            (d.bpm*d.rate,d.beat().rem_euclid(1.))
        };
        let mut d=self.decks[self.selected].lock().unwrap();
        if d.clip.is_none()||d.reverse||!d.grid_valid{return}
        if !(0.5..=2.).contains(&(tempo/d.bpm)){d.status="Sync rate outside range".into();return}
        d.rate=(tempo/d.bpm).clamp(0.5,2.);
        let delta=(phase-d.beat().rem_euclid(1.)+0.5).rem_euclid(1.)-0.5;
        let next=d.seconds()+delta*d.period();let dur=d.duration();
        if dur>0.{d.seek((next/dur) as f32);}
        d.sync=Some(reference);
        d.status=format!("Sync → {}",LETTERS[reference]);drop(d);
        // Keep a single-hop, acyclic clock graph. A new master cannot itself follow.
        self.decks[reference].lock().unwrap().sync=None;
        for (i,s) in self.decks.iter().enumerate(){if i!=reference&&i!=self.selected{let mut other=s.lock().unwrap();if other.sync==Some(self.selected){other.sync=None;}}}
    }
    fn values(&self)->Vec<(String,String,bool)>{
        let mut r=Vec::with_capacity(FILE_START+8);
        for slot in &self.decks{let d=slot.lock().unwrap();
            let text=|n:&str,v:String|(n.into(),v,false);
            let name=d.clip.as_ref().map_or("No track".into(),|c|c.name.clone());
            let cues=d.cues.iter().enumerate().fold(0u32,|m,(i,c)|m|if c.is_some(){1<<i}else{0});
            let wave=d.wave; let playing=d.playing; let position=d.position(); let seconds=d.seconds(); let duration=d.duration(); let gain=d.gain; let rate=d.rate; let eq=d.eq; let loop_text=if d.loop_range.is_some(){"EXIT"}else if d.loop_in.is_some(){"OUT"}else{"IN"}; let status=d.status.clone(); let side=d.side; let analysis=d.analysis.clone();let period=d.period();let anchor=d.anchor as f64;let grid_valid=d.grid_valid;drop(d);let _=(analysis,period,anchor,grid_valid,wave);
            // The waveform used to ride in this row as ~320 comma-joined numbers, which overflowed the list; it now travels through `slint_visual`.
            let w=format!("{} bins",BINS*5);
            r.extend([
                text("Track",name),text("Play",if playing{"ON"}else{"OFF"}.into()),
                text("Position",format!("{:.3}",position)),
                text("Time",format!("{} / {}",timestamp(seconds),timestamp(duration))),
                text("Gain",format!("{:.3}",gain)),text("Rate",format!("{:.3}",rate)),
                text("Low",format!("{:.1}",eq[0])),text("Mid",format!("{:.1}",eq[1])),text("High",format!("{:.1}",eq[2])),
                text("Loop",loop_text.into()),text("Cues",cues.to_string()),text("Waveform",w),
                text("Status",status),text("Side",LETTERS[side].into()),
            ]);
        }
        r.extend([("Deck".into(),self.selected.to_string(),false),("Crossfader".into(),format!("{:.3}",self.cross.get()),false),
            ("Master".into(),format!("{:.3}",self.master.get()),false),("Library".into(),self.status.clone(),false),
            ("Page".into(),format!("{} / {}",self.page+1,self.view.len().div_ceil(LIB_PAGE).max(1)),false),("Focused slider".into(),self.focus.to_string(),false)]);
        while r.len()<FILE_START{r.push(("Reserved".into(),"—".into(),false));}
        for i in 0..8{let name=self.view.get(self.page*LIB_PAGE+i).map_or(String::new(),|&t|self.lib.tracks[t].label());r.push(("File".into(),name,false));}
        for s in &self.decks{
            let d=s.lock().unwrap();
            r.extend([("BPM".into(),format!("{:.3}",(d.bpm-60.)/140.),false),("Grid".into(),format!("{:.3}",d.anchor),false),
                ("Loop beats".into(),format!("{:.3}",d.loop_beats as f32/5.),false),("Reverse".into(),if d.reverse{"1"}else{"0"}.into(),false)]);
        }
        r.push(("Curve".into(),self.curve.load(Ordering::Relaxed).to_string(),false));
        r.push(("Bank".into(),self.bank.to_string(),false));
        for v in self.custom.iter(){r.push(("Curve point".into(),format!("{:.3}",v.get()),false));}
        for s in &self.decks{let d=s.lock().unwrap();
            r.extend([("Effective BPM".into(),format!("{:.2}",d.bpm*d.rate),false),
                ("Sync".into(),d.sync.map_or("0".into(),|k|(k+1).to_string()),false),
                ("Quantize".into(),if d.quantize{"1"}else{"0"}.into(),false),
                ("Grid valid".into(),if d.grid_valid{"1"}else{"0"}.into(),false)]);
        }
        for s in &self.decks{let d=s.lock().unwrap();r.push(("Musical key".into(),analysis::key_name(d.analysis.key),false));}
        r.push(("Record".into(),if self.recorder.running(){"1"}else{"0"}.into(),false));
        r.push(("Recording status".into(),self.recorder.status(),false));
        debug_assert_eq!(r.len(),LIB_BASE);
        // Library rows: sort, filter, summary, match reference, then 8 visible tracks of (label, BPM, key, match %).
        let q=&self.query;
        r.push(("Sort".into(),format!("{}{}",q.sort.name(),if q.descending{" ▼"}else{""}),false));
        r.push(("Filter".into(),match q.filter{library::Filter::All=>"ALL",library::Filter::History=>"HISTORY",library::Filter::New=>"NEW"}.into(),false));
        let pending=self.lib.tracks.iter().filter(|t|!t.analysed).count();
        r.push(("Summary".into(),format!("{} of {} tracks{}",self.view.len(),self.lib.tracks.len(),if pending>0{format!(" · analysing {pending}")}else{String::new()}),false));
        let reference=q.reference.and_then(|i|self.lib.tracks.get(i));
        r.push(("Mixes with".into(),reference.map_or(String::new(),|t|format!("{} · {} · {}",t.title,if t.bpm>0.{format!("{:.0} BPM",t.bpm)}else{"— BPM".into()},t.camelot())),false));
        let mut extra:Vec<(String,String,bool)>=vec![];
        for i in 0..LIB_PAGE{
            let r=if i<8{&mut r}else{&mut extra};
            match self.view.get(self.page*LIB_PAGE+i).map(|&t|&self.lib.tracks[t]){
                Some(t)=>{
                    r.push(("Track".into(),t.label(),false));
                    r.push(("BPM".into(),if t.bpm>0.{format!("{:.0}",t.bpm)}else{"—".into()},false));
                    r.push(("Key".into(),t.camelot(),false));
                    r.push(("Match".into(),reference.map_or(String::new(),|c|format!("{:.0}%",library::compat(c,t)*100.)),false));
                }
                None=>for _ in 0..LIB_ROWS_PER_TRACK{r.push(("".into(),String::new(),false))},
            }
        }
        for s in &self.decks{r.push(("Stems".into(),s.lock().unwrap().stem_status.clone(),false));}
        r.extend(extra);
        // Chord labels: the segments in view for each deck, then the chord under each chop pad.
        for s in &self.decks{let d=s.lock().unwrap();let v=d.chords_in_view();for i in 0..8{r.push(("Chord".into(),v.get(i).map_or(String::new(),|x|x.2.clone()),false));}}
        for s in &self.decks{let d=s.lock().unwrap();let rate=d.clip.as_ref().map_or(48000.,|c|c.rate as f64);let pf=d.period();
            for j in 0..8{let t=d.chop_origin/rate+j as f64*d.chop_beats as f64*pf;r.push(("Pad chord".into(),if d.pad_mode==1{d.analysis.chord_at(t+0.05).map_or(String::new(),|h|h.name())}else{String::new()},false));}}
        debug_assert_eq!(r.len(),MODEL_ROWS);
        r
    }
}
impl Drop for DjApp{fn drop(&mut self){self.recorder.stop();}}
impl App for DjApp {
    fn on_enter(&mut self){self.scan()}
    fn tick(&mut self,i:&Input){
        self.poll();
        let count:i32=match self.bank{1=>2,2=>1,3=>10,5=>4,_=>7};
        if i.knob1!=0{self.focus=(self.focus as i32+i.knob1).rem_euclid(count) as usize;}
        if i.knob2!=0{
            let k=self.selected;let base=100+k as i32*25;let d=self.decks[k].lock().unwrap();
            let index=self.focus.min(count as usize-1);
            let (cmd,value,scale)=match self.bank{
                1=>if index==0{(base+19,(d.bpm-60.)/140.,1./140.)}else{(base+20,d.anchor,0.01)},
                2=>(base+21,d.loop_beats as f32/5.,0.2),
                3=>(50+index as i32,self.custom[index].get(),0.01),
                5=>(CMD_STEM+k as i32*10+1+index as i32,d.stem_gain[index],0.05),
                _=>{let a=[self.cross.get(),self.master.get(),d.gain,(d.rate-0.5)/1.5,(d.eq[0]+24.)/30.,(d.eq[1]+24.)/30.,(d.eq[2]+24.)/30.];let cmds=[8,9,base+2,base+3,base+4,base+5,base+6];(cmds[index],a[index],0.01)}
            };drop(d);self.command(cmd,value+i.knob2 as f32*scale);
        }
        let edges=std::array::from_fn::<bool,16,_>(|j|i.grid[j]&&!self.held[j]);self.held=i.grid;
        for (j,edge) in edges.into_iter().enumerate(){if !edge{continue}
            let base=100+self.selected as i32*25;
            match j{0..=7=>self.command(base+9+j as i32,0.),8..=11=>self.command((j-8) as i32,0.),12=>self.command(base,0.),13=>self.command(base+7,0.),14=>self.command(base+8,0.),15=>self.silence(),_=>{}}
        }
        if i.nav_select||i.knob1_press{self.command(100+self.selected as i32*25,0.)}
    }
    fn background_tick(&mut self){self.poll()}
    fn slint_pointer_pick(&mut self,x:f32,y:f32){if x.is_finite(){self.command(x as i32,y)}}
    fn slint_rows(&self)->Vec<(String,String,bool)>{self.values()}
    /// Per deck: 64 overview bins, then 64 detail bins of (low, mid, high, beat-grid), 320 floats, decks in order.
    fn slint_visual(&self)->Vec<f32>{
        let mut out=Vec::with_capacity(self.decks.len()*VISUAL_PER_DECK);
        for s in &self.decks{
            let d=s.lock().unwrap();
            let (wave,seconds,period,anchor,grid_valid,analysis)=(d.wave,d.seconds(),d.period(),d.anchor as f64,d.grid_valid,d.analysis.clone());
            drop(d);
            out.extend_from_slice(&wave);
            out.extend(Deck::detail_wave(&analysis,seconds,period,anchor,grid_valid));
        }
        // After the decks: for the 8 visible library rows, match (0..1) then energy (0..1), then 4 flags.
        let reference=self.query.reference.and_then(|i|self.lib.tracks.get(i));
        let rows:Vec<Option<&library::Track>>=(0..LIB_PAGE).map(|i|self.view.get(self.page*LIB_PAGE+i).map(|&t|&self.lib.tracks[t])).collect();
        let matchv:Vec<f32>=rows.iter().map(|t|match(t,reference){(Some(t),Some(c))=>library::compat(c,t),_=>0.}).collect();
        let energy:Vec<f32>=rows.iter().map(|t|t.map_or(0.,|t|t.energy)).collect();
        out.extend_from_slice(&matchv[..8]);out.extend_from_slice(&energy[..8]);
        // Then four panel flags: sort index (0..1), descending, filter index (0..1), has a match reference.
        let sort=library::Sort::ALL.iter().position(|x|*x==self.query.sort).unwrap_or(0) as f32/6.;
        let filter=match self.query.filter{library::Filter::All=>0.,library::Filter::History=>0.5,library::Filter::New=>1.};
        out.extend([sort,if self.query.descending{1.}else{0.},filter,if reference.is_some(){1.}else{0.}]);
        // Then per deck: the four stem levels and a ready flag (1 once the stems exist).
        for s in &self.decks{let d=s.lock().unwrap();out.extend(d.stem_gain);out.push(if d.stems.is_some(){1.}else{0.});}
        // Then per deck: pad mode over 3, and the zoom in beats over 128 (read back by the panel at 1320 + deck*2).
        for s in &self.decks{let d=s.lock().unwrap();out.push(d.pad_mode as f32/3.);out.push(d.zoom/128.);}
        for s in &self.decks{out.push(s.lock().unwrap().filter);}
        debug_assert_eq!(out.len(),EXTRA_VISUAL);
        // Library rows 8.. : match then energy, after everything else.
        out.extend_from_slice(&matchv[8..]);out.extend_from_slice(&energy[8..]);
        debug_assert_eq!(out.len(),KEYLOCK_VISUAL);
        for s in &self.decks{out.push(if s.lock().unwrap().keylock{1.}else{0.});}
        debug_assert_eq!(out.len(),CHOPVIEW);
        let inview=|f:f32|if f>0.002&&f<0.998{f}else{0.};
        for s in &self.decks{let d=s.lock().unwrap();let rate=d.clip.as_ref().map_or(48000.,|c|c.rate as f64);
            if d.pad_mode==1{let a=d.chop_origin/rate;out.push(inview(d.frac(a)));out.push(inview(d.frac(a+d.chop_beats as f64*d.period())));}else{out.push(0.);out.push(0.);}}
        for s in &self.decks{let d=s.lock().unwrap();let rate=d.clip.as_ref().map_or(48000.,|c|c.rate as f64);
            match d.loop_range{Some((a,b))=>{out.push(inview(d.frac(a/rate)));out.push(inview(d.frac(b/rate)));},None=>{out.push(0.);out.push(0.);}}}
        for s in &self.decks{let d=s.lock().unwrap();let v=d.chords_in_view();for i in 0..8{let (a,b)=v.get(i).map_or((0.,0.),|x|(x.0,x.1));out.push(a);out.push(b);}}
        debug_assert_eq!(out.len(),DECKCTL);
        let ctl:[(f32,f32,bool);4]=std::array::from_fn(|k|{let d=self.decks[k].lock().unwrap();(d.trim,d.bend,d.slip)});
        out.extend(ctl.map(|c|c.0));out.extend(ctl.map(|c|(c.1+1.)*0.5));out.extend(ctl.map(|c|if c.2{1.}else{0.}));
        debug_assert_eq!(out.len(),VISUAL_TOTAL);
        out
    }
    /// The waveforms as pictures for the pair in front: detail A, overview A, detail B, overview B (RGBA, opaque).
    /// The detail follows each deck's own zoom (beats across) and shows stems inside the waveform once separated.
    fn slint_images(&self)->Vec<(u32,u32,Vec<u8>)>{
        const DW:usize=1536;const DH:usize=192;const OW:usize=1536;const OH:usize=72;
        let first=if self.selected<2{0}else{2};
        let tints=[[61.,214.,255.],[255.,138.,61.],[183.,131.,255.],[77.,227.,160.]];
        let mut out=Vec::with_capacity(4);
        for k in first..first+2{
            let d=self.decks[k].lock().unwrap();
            let Some(table)=d.table.clone()else{
                out.push((DW as u32,DH as u32,vec![0;DW*DH*4]));out.push((OW as u32,OH as u32,vec![0;OW*OH*4]));continue};
            let (seconds,period,anchor,grid_valid,analysis,zoom,pos)=(d.seconds(),d.period(),d.anchor as f64,d.grid_valid,d.analysis.clone(),d.zoom,d.position());
            let stems=d.stems.is_some();
            let (pad_mode,chop_beats)=(d.pad_mode,d.chop_beats);
            let chop_origin=d.chop_origin/d.clip.as_ref().map_or(48000.,|c|c.rate as f64);
            drop(d);
            let loud=table.peak.iter().copied().max().unwrap_or(0).max(1) as f32/255.;
            let gain=(1./(loud*loud)).clamp(1.,8.);
            let bands=|t:f64|{let b=analysis.at(t);[b.low,b.mid,b.high]};
            let chop=(pad_mode==1).then(||(chop_origin,chop_beats as f64*period));
            let look=wave_render::Look{bands:&bands,grid:if grid_valid{Some((period,anchor*period))}else{None},stems,gain,chop};
            let span=(zoom as f64*period).clamp(0.5,300.);
            out.push((DW as u32,DH as u32,wave_render::detail(&table,&look,seconds,span,DW,DH)));
            out.push((OW as u32,OH as u32,wave_render::overview(&table,tints[k],pos,OW,OH)));
        }
        out
    }
    fn slint_row_shapes(&self)->Vec<RowShape>{
        let mut r=vec![RowShape::Readout;MODEL_ROWS];
        for (i,s) in self.decks.iter().enumerate(){let d=s.lock().unwrap();let b=i*STRIDE;
            r[b+1]=RowShape::Toggle(d.playing);r[b+2]=RowShape::Slider(d.position());r[b+4]=RowShape::Slider(d.gain);
            r[b+5]=RowShape::slider(d.rate,0.5,2.0);
            for j in 0..3{r[b+6+j]=RowShape::slider(d.eq[j],-24.,6.);}
            r[b+13]=RowShape::choice(d.side,2);
        }
        r[56]=RowShape::choice(self.selected,4);r[57]=RowShape::Slider(self.cross.get());r[58]=RowShape::Slider(self.master.get());
        for (i,s) in self.decks.iter().enumerate(){let d=s.lock().unwrap();let b=72+i*4;r[b]=RowShape::slider(d.bpm,60.,200.);r[b+1]=RowShape::Slider(d.anchor);r[b+2]=RowShape::choice(d.loop_beats,6);r[b+3]=RowShape::Toggle(d.reverse);}
        r[88]=RowShape::choice(self.curve.load(Ordering::Relaxed),4);r[89]=RowShape::choice(self.bank,6);for i in 0..10{r[90+i]=RowShape::Slider(self.custom[i].get());}for (i,s) in self.decks.iter().enumerate(){let d=s.lock().unwrap();r[102+i*4]=RowShape::Toggle(d.quantize);}r
    }
    fn adjust_setting(&mut self,index:usize,delta:i32){
        let step=delta as f32*0.01;
        if index==56{self.command((self.selected as i32+delta).rem_euclid(4),0.);return}
        if index==57{self.command(8,self.cross.get()+step);return}
        if index==58{self.command(9,self.master.get()+step);return}
        if (102..=114).contains(&index)&&(index-102)%4==0{let mut d=self.decks[(index-102)/4].lock().unwrap();d.quantize=!d.quantize;return}
        if index>=56{return}
        let k=index/STRIDE;let field=index%STRIDE;
        let d=self.decks[k].lock().unwrap();
        let v=match field{2=>d.position(),4=>d.gain,5=>(d.rate-0.5)/1.5,6..=8=>(d.eq[field-6]+24.)/30.,_=>return};
        drop(d);
        let op=if field==2{1}else{field as i32-2};
        self.command(100+k as i32*25+op,v+step);
    }
    fn supports_pad_lock(&self)->bool{true}
    fn needs_background_audio(&self)->bool{self.recorder.running()||self.decks.iter().any(|d|d.lock().unwrap().playing)}
    fn running(&self)->Option<bool>{Some(self.decks.iter().any(|d|d.lock().unwrap().playing))}
    fn toggle_running(&mut self){if self.decks.iter().any(|d|d.lock().unwrap().playing){self.silence()}else{self.command(100+self.selected as i32*25,0.)}}
    fn silence(&mut self){for d in &self.decks{d.lock().unwrap().playing=false;}}
    fn hint(&self)->String{"Pads 1–8 cue • 9–12 deck • 13 play • 14 loop • 15 stop • 16 all stop".into()}
    fn audio_processor(&mut self)->Option<Box<dyn AudioProcessor>>{Some(Box::new(DjDsp{
        decks:self.decks.clone(),cross:self.cross.clone(),master:self.master.clone(),output:self.output.clone(),curve:self.curve.clone(),custom:self.custom.clone(),recorder:self.recorder.clone(),
        low:[[0.;2];4],mid:[[0.;2];4],flt:[[[0.;2];2];4],kl:std::array::from_fn(|_|keylock::KeyLock::default()),amp:[0.;4],sg:[[1.;4];4],generation:[0;4]}))}
    fn draw(&mut self,fb:&mut FrameBuffer){
        let bg=Rgb565::new(0,0,0);let white=Rgb565::new(30,60,30);let accent=Rgb565::new(26,62,11);
        Rectangle::new(Point::new(0,0),Size::new(WIDTH as u32,HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(bg)).draw(fb).ok();
        Text::new("DJ / NATIVE",Point::new(16,35),MonoTextStyle::new(&SPLEEN_16X32,accent)).draw(fb).ok();
        for (i,s) in self.decks.iter().enumerate(){let d=s.lock().unwrap();let line=format!("{} {} {}",LETTERS[i],if d.playing{"PLAY"}else{"HOLD"},d.clip.as_ref().map_or("No track",|c|c.name.as_str()));let label:String=line.chars().take(78).collect();
            Text::new(&label,Point::new(20,65+i as i32*45),MonoTextStyle::new(&SPLEEN_6X12,if i==self.selected{accent}else{white})).draw(fb).ok();
            for (j,p) in d.wave.iter().enumerate(){let h=(*p*18.) as u32;Rectangle::new(Point::new(20+j as i32*6,85+i as i32*45-h as i32/2),Size::new(4,h.max(1))).into_styled(PrimitiveStyle::with_fill(white)).draw(fb).ok();}
        }
        Text::new("Use Slint performance panel to load media and mix",Point::new(20,HEIGHT as i32-18),MonoTextStyle::new(&SPLEEN_6X12,white)).draw(fb).ok();
    }
}
struct DjDsp{decks:[Slot;4],cross:Arc<AtomicF32>,master:Arc<AtomicF32>,output:Arc<Mutex<Vec<f32>>>,curve:Arc<AtomicUsize>,custom:Arc<[AtomicF32;10]>,recorder:Arc<record::Recorder>,
    low:[[f32;2];4],mid:[[f32;2];4],flt:[[[f32;2];2];4],kl:[keylock::KeyLock;4],amp:[f32;4],sg:[[f32;4];4],generation:[u64;4]}
impl AudioProcessor for DjDsp{
    fn process(&mut self,out:&mut[f32],channels:usize,sr:f32){
        out.fill(0.);if channels==0||!sr.is_finite()||sr<=0.{return}
        let cross=self.cross.get();let master=self.master.get();let curve=self.curve.load(Ordering::Relaxed);let custom=std::array::from_fn(|i|self.custom[i].get());
        let l=1.-(-std::f32::consts::TAU*250./sr).exp();let m=1.-(-std::f32::consts::TAU*2500./sr).exp();
        let smooth=1.-(-1./(sr*0.008)).exp();
        // Capture all clock positions at the same block boundary before any deck advances.
        let clocks:[Option<(f32,f64,bool)>;4]=std::array::from_fn(|i|self.decks[i].try_lock().ok().and_then(|d|if d.clip.is_some()&&d.grid_valid&&!d.reverse{Some((d.bpm*d.rate,d.beat(),d.playing))}else{None}));
        for k in 0..4{
            let Ok(mut d)=self.decks[k].try_lock()else{continue};let d=&mut *d;
            if self.generation[k]!=d.generation{self.generation[k]=d.generation;self.kl[k].reset();self.low[k]=[0.;2];self.mid[k]=[0.;2];self.flt[k]=[[0.;2];2];self.amp[k]=0.;self.sg[k]=[1.;4];}
            if !d.playing{self.amp[k]=0.;continue}
            if let Some(master)=d.sync{if let Some((tempo,beat,true))=clocks[master]{
                let base=tempo/d.bpm;
                let error=(beat-d.beat()+0.5).rem_euclid(1.)-0.5;
                // Gentle bounded phase correction; never seek in the audio callback.
                d.rate=(base*(1.+(error as f32*0.10).clamp(-0.035,0.035))).clamp(0.5,2.);
            }}
            let stems=d.stems.clone();let sg_target=d.stem_gain;let Some(c)=d.clip.as_ref()else{d.playing=false;continue};let len=c.samples.len();
            if len==0{d.playing=false;continue}
            let gain=d.gain*10f32.powf((d.trim-0.5)*24./20.)*curve_gain(cross,d.side,curve,&custom)*master;let eq=d.eq.map(|db|10f32.powf(db/20.));let fwd=c.rate as f64/sr as f64*d.rate as f64;let slipping=d.slip&&(d.loop_range.is_some()||d.reverse);
            let step=fwd*(1.+(d.bend*BEND_RANGE) as f64)*if d.reverse{-1.}else{1.};
            // One-knob DJ filter: left of centre a 12 dB/oct low-pass sweeping 18 kHz down to 200 Hz, right of centre a 12 dB/oct high-pass from 20 Hz up to 4 kHz, dead zone in the middle where it is bypassed.
            let kl_on=d.keylock&&!d.reverse&&(d.rate-1.).abs()>0.002;if !kl_on{self.kl[k].reset();}
            let fk=d.filter;let (f_lp,f_hp)=(fk<0.47,fk>0.53);
            let fc=if f_lp{18000.*(200f32/18000.).powf(1.-fk/0.47)}else if f_hp{20.*(200f32).powf((fk-0.53)/0.47)}else{0.};
            let fa=1.-(-std::f32::consts::TAU*fc.min(sr*0.45)/sr).exp();
            for frame in out.chunks_mut(channels){
                if let Some((a,b))=d.loop_range{if d.pos>=b||d.pos<a{d.pos=a+(d.pos-a).rem_euclid(b-a)}}
                if d.pos>=len as f64||d.pos<0.{d.playing=false;d.pos=0.;break}
                let at=d.pos as usize;let f=(d.pos-at as f64) as f32;let a=c.samples.at(at);let b=c.samples.at((at+1).min(len-1));let mut x=[0.;2];
                self.amp[k]+=(gain-self.amp[k])*smooth;
                // Stems are applied as a correction on the untouched track: with every level at 1 this adds exactly nothing, so an un-muted deck is bit-identical to the file.
                let mut fix=[0.;2];
                if let Some(st)=&stems{for s in 0..4{
                    self.sg[k][s]+=(sg_target[s]-self.sg[k][s])*smooth;
                    let dg=self.sg[k][s]-1.;
                    if dg.abs()>1e-4{let sa=st.parts[s].at(at);let sb=st.parts[s].at((at+1).min(len-1));for ch in 0..2{fix[ch]+=dg*(sa[ch]+(sb[ch]-sa[ch])*f);}}
                }}
                // Key lock: the grain engine supplies the (stem-corrected) sample so tempo changes leave the pitch alone.
                let ys:[f32;2]=if kl_on{let sgk=self.sg[k];let mut rd=|p:f64|{let p=p.clamp(0.,(len-1) as f64);let at=p as usize;let f=(p-at as f64) as f32;let a=c.samples.at(at);let b=c.samples.at((at+1).min(len-1));let mut o=[0.;2];for ch in 0..2{o[ch]=a[ch]+(b[ch]-a[ch])*f;}
                    if let Some(st)=&stems{for s in 0..4{let dg=sgk[s]-1.;if dg.abs()>1e-4{let sa=st.parts[s].at(at);let sb=st.parts[s].at((at+1).min(len-1));for ch in 0..2{o[ch]+=dg*(sa[ch]+(sb[ch]-sa[ch])*f);}}}}o};
                    self.kl[k].frame(d.pos,c.rate as f64/sr as f64,&mut rd)}else{[0.;2]};
                for ch in 0..2{let y=if kl_on{ys[ch]}else{a[ch]+(b[ch]-a[ch])*f+fix[ch]};self.low[k][ch]+=l*(y-self.low[k][ch]);self.mid[k][ch]+=m*(y-self.mid[k][ch]);x[ch]=(self.low[k][ch]*eq[0]+(self.mid[k][ch]-self.low[k][ch])*eq[1]+(y-self.mid[k][ch])*eq[2])*self.amp[k];
                    if f_lp||f_hp{let s0=&mut self.flt[k][0][ch];*s0+=fa*(x[ch]-*s0);let a1=*s0;let s1=&mut self.flt[k][1][ch];*s1+=fa*(a1-*s1);x[ch]=if f_lp{*s1}else{x[ch]-*s1};}}
                if channels==1{frame[0]+=(x[0]+x[1])*0.5}else{for (j,s) in frame.iter_mut().enumerate(){*s+=x[j%2];}}
                d.pos+=step;
                if slipping{d.slip_pos=(d.slip_pos+fwd).min((len-1) as f64);}else{d.slip_pos=d.pos;}
            }
        }
        for x in out.iter_mut(){*x=x.clamp(-1.,1.)}
        self.recorder.capture(out,channels,sr);
        if let Ok(mut b)=self.output.try_lock(){b.clear();let cap=b.capacity().min(BUS_FRAMES);for frame in out.chunks(channels).take(cap){b.push(frame.iter().sum::<f32>()/frame.len() as f32);}}
    }
}
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App>{Box::new(DjApp::new(ctx.get::<AudioBus>()))}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::apps::collection::Pcm;
    fn fixture()->DjApp{let mut a=DjApp::new(Arc::new(AudioBus::new()));let mut pcm=Pcm::with_capacity(4800);for i in 0..4800{let x=(i as f32*0.06).sin()*0.5;pcm.push([x,-x*0.5]);}
        let c=Clip{samples:Arc::new(pcm),rate:48000.,name:"fixture".into(),peak:0.5};let w=waveform(&c);a.decks[0].lock().unwrap().clip=Some(c);a.decks[0].lock().unwrap().wave=w;a}
    #[test]fn library_commands_sort_filter_jump_and_match(){
        let mut a=fixture();
        let mk=|title:&str,bpm:f32,key:(u8,bool)|{let mut t=library::Track::new(PathBuf::from(format!("{title}.wav")),title);t.bpm=bpm;t.key=Some(key);t.analysed=true;t};
        a.lib=library::Library{tracks:vec![mk("Alpha",120.,(9,true)),mk("Bravo",125.,(4,true)),mk("Charlie",90.,(6,false)),mk("Zulu",121.,(9,true))]};
        a.rebuild_view();
        assert_eq!(a.view.len(),4);
        a.command(CMD_LETTER+26,0.);assert_eq!(a.page,0,"one page: jump keeps page 0");
        a.command(CMD_SORT+2,0.);// BPM ascending
        assert_eq!(a.lib.tracks[a.view[0]].title,"Charlie");
        a.command(CMD_SORT+2,0.);// again: descending
        assert_eq!(a.lib.tracks[a.view[0]].title,"Bravo");
        a.command(CMD_FILTER,0.);assert!(a.view.is_empty(),"History is empty until something is played");
        a.command(CMD_FILTER,0.);assert!(a.view.is_empty(),"nothing is un-analysed");
        a.command(CMD_FILTER,0.);assert_eq!(a.view.len(),4);
        // MATCH ranks against the track on the deck
        a.decks[0].lock().unwrap().track_path=Some(PathBuf::from("Alpha.wav"));
        a.command(CMD_MATCH,0.);
        assert_eq!(a.lib.tracks[a.view[0]].title,"Alpha");
        assert_eq!(a.lib.tracks[a.view[1]].title,"Zulu","same key and 1 BPM away is the best next track");
        let rows=a.values();
        assert_eq!(rows.len(),MODEL_ROWS);
        assert!(rows[LIB_BASE+3].1.contains("Alpha"),"reference row names the deck track");
        assert_eq!(rows[LIB_BASE+4+LIB_ROWS_PER_TRACK+1].1,"121","second visible row is Zulu at 121 BPM");
        assert_eq!(rows[LIB_BASE+4+LIB_ROWS_PER_TRACK+2].1,"8A");
        assert!(rows.iter().all(|r|r.1.len()<80),"no row carries a data blob");
        let v=a.slint_visual();
        assert!(v[4*VISUAL_PER_DECK+1]>0.9,"match value for the second row is exported");
    }
    fn pcm_of(c:&Clip,keep:bool)->crate::apps::collection::Pcm{let mut p=crate::apps::collection::Pcm::with_capacity(c.samples.len());for i in 0..c.samples.len(){p.push(if keep{c.samples.at(i)}else{[0.;2]})}p}
    #[test]fn stem_levels_correct_the_track_and_unity_is_exact(){
        let mut a=fixture();
        let render=|a:&mut DjApp|{a.decks[0].lock().unwrap().pos=0.;a.decks[0].lock().unwrap().playing=true;let mut dsp=a.audio_processor().unwrap();let mut out=vec![0.;2048];
            for _ in 0..4{dsp.process(&mut out,2,48000.);}out};
        let plain=render(&mut a);
        // Stem 0 carries the whole signal, the rest nothing: the shape of a perfectly separated drum-only track.
        {let mut d=a.decks[0].lock().unwrap();let c=d.clip.as_ref().unwrap();let parts=[pcm_of(c,true),pcm_of(c,false),pcm_of(c,false),pcm_of(c,false)];d.stems=Some(Arc::new(StemSet{parts,method:"test",peaks:Default::default()}));}
        assert_eq!(render(&mut a),plain,"all stems at unity must not change one sample");
        a.command(CMD_STEM+5,0.);// mute stem 0
        let muted=render(&mut a);
        let tail=muted.iter().rev().take(256).fold(0f32,|m,x|m.max(x.abs()));
        assert!(tail<0.01,"muting the stem that holds everything leaves silence, got {tail}");
        a.command(CMD_STEM+5,0.);// back up
        a.command(CMD_STEM+9,2.);// solo VOCALS (empty): nothing but silence
        assert_eq!(a.decks[0].lock().unwrap().stem_gain,[0.,0.,1.,0.]);
        a.command(CMD_STEM+9,2.);
        assert_eq!(a.decks[0].lock().unwrap().stem_gain,[1.;4],"soloing the same stem again restores the mix");
        let v=a.slint_visual();assert_eq!(v[STEM_VISUAL+4],1.,"deck A reports stems ready");assert_eq!(v[STEM_VISUAL+9],0.,"deck B has none");
    }
    #[test]fn separation_job_runs_on_a_worker_and_lands(){
        let mut a=fixture();
        a.command(CMD_STEM,0.);
        assert!(a.decks[0].lock().unwrap().stem_busy);
        for _ in 0..600{a.poll();if a.decks[0].lock().unwrap().stems.is_some(){break}std::thread::sleep(std::time::Duration::from_millis(50));}
        let d=a.decks[0].lock().unwrap();
        assert!(d.stems.is_some(),"{}",d.stem_status);assert!(d.stem_status.starts_with("Ready"));
        let st=d.stems.as_ref().unwrap();let c=d.clip.as_ref().unwrap();
        for i in (0..c.samples.len()).step_by(97){let o=c.samples.at(i);let sum:[f32;2]=std::array::from_fn(|ch|(0..4).map(|s|st.parts[s].at(i)[ch]).sum());
            for ch in 0..2{assert!((sum[ch]-o[ch]).abs()<0.002,"stems must add back to the track at {i}: {} vs {}",sum[ch],o[ch]);}}
    }
    #[test]fn native_audio_and_stop(){let mut a=fixture();let mut dsp=a.audio_processor().unwrap();let mut out=[0.;512];a.command(100,0.);dsp.process(&mut out,2,48000.);assert!(out.iter().any(|x|x.abs()>0.01));assert!(a.decks[0].lock().unwrap().pos>0.);a.silence();dsp.process(&mut out,2,48000.);assert!(out.iter().all(|x|*x==0.));}
    #[test]fn pad_modes_chop_and_loop_and_zoom(){
        let a0=fixture();let mut a=a0;
        a.command(CMD_ZOOM+1,0.);assert_eq!(a.decks[0].lock().unwrap().zoom,4.,"zoom in halves the beats across");
        a.command(CMD_ZOOM,0.);a.command(CMD_ZOOM,0.);assert_eq!(a.decks[0].lock().unwrap().zoom,16.);
        a.command(CMD_PADMODE+1,0.);assert_eq!(a.decks[0].lock().unwrap().pad_mode,1);
        let (period_frames,origin)={let d=a.decks[0].lock().unwrap();(d.period()*d.clip.as_ref().unwrap().rate as f64,d.chop_origin)};
        a.command(CMD_PAD+3,0.);
        {let d=a.decks[0].lock().unwrap();assert!((d.pos-(origin+3.*period_frames).min(d.clip.as_ref().unwrap().samples.len() as f64-1.)).abs()<1.,"chop pad 4 jumps three beats past the chop origin");assert!(d.playing);}
        a.command(CMD_PADMODE+2,0.);a.command(CMD_PAD+2,0.);
        assert!(a.decks[0].lock().unwrap().loop_range.is_some(),"loop pad sets a loop");
        a.command(CMD_PAD+2,0.);
        assert!(a.decks[0].lock().unwrap().loop_range.is_none(),"the same pad again leaves it");
        let v=a.slint_visual();assert_eq!(v.len(),VISUAL_TOTAL);assert!((v[STEM_VISUAL+20]-2./3.).abs()<1e-6,"pad mode is exported");
        assert_eq!(a.slint_images().len(),4);
    }
    #[test]fn flags_move_the_chop_and_loop_lines_and_chords_label_the_pads(){
        let mut a=DjApp::new(Arc::new(AudioBus::new()));
        let rate=44100.;let mut pcm=Pcm::with_capacity(rate as usize*12);
        for i in 0..rate as usize*12{let t=i as f32/rate;let notes:&[f32]=if t<6.{&[261.63,329.63,392.00]}else{&[220.00,261.63,329.63]};let x:f32=notes.iter().map(|f|(std::f32::consts::TAU*f*t).sin()).sum::<f32>()*0.15;pcm.push([x,x]);}
        let c=Clip{samples:Arc::new(pcm),rate,name:"chords".into(),peak:0.5};let w=waveform(&c);
        let chords=analysis::detect_chords(&c,120.,0.,true);
        {let mut d=a.decks[0].lock().unwrap();d.clip=Some(c);d.wave=w;d.bpm=120.;d.anchor=0.;d.grid_valid=true;d.zoom=16.;d.pos=rate as f64*6.;d.analysis=Arc::new(analysis::Analysis{chords,..analysis::Analysis::empty()});}
        a.command(CMD_PADMODE+1,0.);
        let v=a.slint_visual();assert_eq!(v.len(),VISUAL_TOTAL);
        assert!(v[CHOPVIEW]>0.002&&v[CHOPVIEW]<0.998,"chop start is on screen: {}",v[CHOPVIEW]);
        assert!(v[CHOPVIEW+1]>v[CHOPVIEW],"slice end is to the right of the start");
        // drag the slice end to the middle of the picture: 16 beats across at 120 bpm is 8 s, so the middle is the playhead at 6 s
        a.command(CMD_CHOPSET+1,0.75);let beats=a.decks[0].lock().unwrap().chop_beats;
        assert!(beats>0.5&&beats<8.,"slice length follows the flag: {beats}");
        a.command(CMD_CHOPSET,0.5);let origin=a.decks[0].lock().unwrap().chop_origin/rate as f64;
        assert!((origin-6.).abs()<0.1,"the start flag snaps to the grid near the playhead: {origin}");
        // chords show on the strip and the pads
        let rows=a.values();let seg:Vec<&str>=(0..8).map(|i|rows[CHORD_BASE+i].1.as_str()).collect();
        assert!(seg.iter().any(|x|*x=="C")&&seg.iter().any(|x|*x=="Am"),"chord strip lists both chords: {seg:?}");
        let pads:Vec<&str>=(0..8).map(|i|rows[CHORD_BASE+32+i].1.as_str()).collect();
        assert!(pads.iter().any(|x|*x=="Am"),"a chop pad lands on the A minor part: {pads:?}");
        // loop flags
        {let mut d=a.decks[0].lock().unwrap();d.loop_range=Some((rate as f64*5.,rate as f64*7.));}
        let v=a.slint_visual();assert!(v[LOOPVIEW]>0.002&&v[LOOPVIEW+1]>v[LOOPVIEW]);
        a.command(CMD_LOOPSET+1,0.9);let (lo,hi)=a.decks[0].lock().unwrap().loop_range.unwrap();
        assert!((lo-rate as f64*5.).abs()<1.&&hi>rate as f64*7.,"out flag moves only the end: {lo} {hi}");
    }
    #[test]fn key_lock_holds_pitch_while_tempo_changes(){
        let mut a=DjApp::new(Arc::new(AudioBus::new()));
        let mut pcm=Pcm::with_capacity(48000*6);for i in 0..48000*6{let x=(i as f32*std::f32::consts::TAU*440./48000.).sin()*0.5;pcm.push([x,x]);}
        let c=Clip{samples:Arc::new(pcm),rate:48000.,name:"sine".into(),peak:0.5};let w=waveform(&c);
        {let mut d=a.decks[0].lock().unwrap();d.clip=Some(c);d.wave=w;d.rate=1.25;d.pos=24000.;d.playing=true;}
        let crossings=|v:&[f32]|v.chunks(2).map(|f|f[0]).collect::<Vec<_>>().windows(2).filter(|w|w[0]<=0.&&w[1]>0.).count() as f32;
        let run=|a:&mut DjApp|{let mut dsp=a.audio_processor().unwrap();let mut out=vec![0.;1024];let mut all=Vec::new();for _ in 0..90{dsp.process(&mut out,2,48000.);all.extend_from_slice(&out);}all[8192..].to_vec()};
        let off=run(&mut a);let hz_off=crossings(&off)/(off.len() as f32/2./48000.);
        assert!(hz_off>520.,"without key lock 1.25x raises the pitch to ~550 Hz, got {hz_off}");
        a.command(CMD_KEYLOCK,0.);assert!(a.decks[0].lock().unwrap().keylock);
        a.decks[0].lock().unwrap().pos=24000.;
        let on=run(&mut a);let hz_on=crossings(&on)/(on.len() as f32/2./48000.);
        assert!((hz_on-440.).abs()<15.,"with key lock the pitch stays near 440 Hz, got {hz_on}");
        let v=a.slint_visual();assert!((v[KEYLOCK_VISUAL]-1.).abs()<1e-6,"key lock is exported");
    }
    #[test]fn dj_filter_cuts_the_right_band_and_is_transparent_at_centre(){
        let mut a=fixture();{let mut d=a.decks[0].lock().unwrap();d.playing=true;}
        a.command(CMD_DJFILTER,0.);assert_eq!(a.decks[0].lock().unwrap().filter,0.,"fully low-pass");
        a.command(CMD_DJFILTER,0.5);assert_eq!(a.decks[0].lock().unwrap().filter,0.5);
        let render=|a:&mut DjApp|{a.decks[0].lock().unwrap().pos=0.;a.decks[0].lock().unwrap().playing=true;let mut dsp=a.audio_processor().unwrap();let mut out=vec![0.;2048];let mut all=Vec::new();
            for _ in 0..4{dsp.process(&mut out,2,48000.);all.extend_from_slice(&out);}all};
        let energy=|v:&[f32]|v.iter().map(|x|x*x).sum::<f32>();
        let open=energy(&render(&mut a));
        a.command(CMD_DJFILTER,0.);let lp=energy(&render(&mut a));
        a.command(CMD_DJFILTER,1.);let hp=energy(&render(&mut a));
        assert!(open>0.,"the fixture is audible");
        assert!(lp<open*0.9||hp<open*0.9,"a fully closed filter removes energy from the fixture (open {open}, low-pass {lp}, high-pass {hp})");
        a.command(CMD_DJFILTER,0.5);let v=a.slint_visual();assert!((v[STEM_VISUAL+20+8]-0.5).abs()<1e-6,"deck A filter is exported at the centre");
    }
    #[test]fn controls_and_model(){let mut a=fixture();a.command(101,0.5);a.command(109,0.);a.command(101,0.1);a.command(109,0.);assert!((a.decks[0].lock().unwrap().position()-0.5).abs()<0.001);a.command(103,0.5);assert!((a.decks[0].lock().unwrap().rate-1.25).abs()<0.001);assert_eq!(a.values().len(),MODEL_ROWS);assert_eq!(a.slint_visual().len(),VISUAL_TOTAL);assert!(a.values().iter().all(|r|r.1.len()<96),"no row may carry a data blob");assert!((fader(0.5,0).powi(2)+fader(0.5,1).powi(2)-1.).abs()<1e-6);}
    #[test]fn beat_loop_and_reverse_use_real_pcm(){
        let mut a=fixture();
        a.command(119,1.); // 200 BPM
        a.command(121,0.); // quarter beat
        a.command(122,0.);
        {let d=a.decks[0].lock().unwrap();let (lo,hi)=d.loop_range.unwrap();assert!((hi-lo-3600.).abs()<1.);}
        a.command(122,0.);a.command(101,0.75);a.command(124,0.);a.command(100,0.);
        let before=a.decks[0].lock().unwrap().pos;let mut dsp=a.audio_processor().unwrap();let mut out=[0.;256];dsp.process(&mut out,2,48000.);
        assert!(a.decks[0].lock().unwrap().pos<before);assert!(out.iter().any(|v|v.abs()>0.01));
    }
    #[test]fn quantized_cues_and_clock_follow(){
        let mut a=fixture();
        {let mut d=a.decks[0].lock().unwrap();d.grid_valid=true;d.bpm=120.;d.quantize=true;d.pos=1000.;}
        a.command(109,0.);assert_eq!(a.decks[0].lock().unwrap().cues[0],Some(0.));
        let other=fixture();let c=other.decks[0].lock().unwrap().clip.take().unwrap();
        {let mut d=a.decks[1].lock().unwrap();d.clip=Some(c);d.bpm=100.;d.grid_valid=true;d.playing=true;}
        a.sync_to(1);a.command(100,0.);
        a.decks[1].lock().unwrap().rate=1.2;
        let mut dsp=a.audio_processor().unwrap();let mut out=[0.;128];dsp.process(&mut out,2,48000.);
        assert!((a.decks[0].lock().unwrap().rate-1.).abs()<0.04);
        a.command(103,0.5);assert!(a.decks[0].lock().unwrap().sync.is_none());
    }
    #[test]fn custom_crossfade_changes_gain(){
        let v=[1.,0.9,0.7,0.3,0.,0.,0.3,0.7,0.9,1.];
        assert!((curve_gain(0.5,0,3,&v)-0.7).abs()<1e-6);
        assert!((curve_gain(0.375,0,3,&v)-0.8).abs()<1e-6);
        assert_eq!(curve_gain(0.,1,2,&v),0.);
        assert_eq!(curve_gain(1.,0,1,&v),0.);
    }

    fn run(a:&mut DjApp,frames:usize)->Vec<f32>{let mut dsp=a.audio_processor().unwrap();let mut out=vec![0.;frames*2];dsp.process(&mut out,2,48000.);out}
    fn tail_rms(v:&[f32])->f32{let t=&v[v.len()/2..];(t.iter().map(|x|x*x).sum::<f32>()/t.len() as f32).sqrt()}
    #[test]fn trim_is_plus_minus_twelve_db(){
        let mut a=fixture();a.command(100,0.);let b=tail_rms(&run(&mut a,2048));
        let mut up=fixture();up.command(CMD_TRIM,1.);up.command(100,0.);let r=tail_rms(&run(&mut up,2048))/b;assert!((r-3.98).abs()<0.1,"+12 dB is x3.98, got {r}");
        let mut dn=fixture();dn.command(CMD_TRIM,0.);dn.command(100,0.);let r=tail_rms(&run(&mut dn,2048))/b;assert!((r-0.251).abs()<0.01,"-12 dB is x0.251, got {r}");
    }
    #[test]fn pitch_bend_speeds_up_and_slows_down_by_eight_percent(){
        let pos=|bend:f32|{let mut a=fixture();a.command(CMD_BEND,bend);a.command(100,0.);run(&mut a,1000);let p=a.decks[0].lock().unwrap().pos;p};
        let n=pos(0.);assert!((n-1000.).abs()<1.5,"got {n}");
        assert!((pos(1.)/n-1.08).abs()<0.003);assert!((pos(-1.)/n-0.92).abs()<0.003);
    }
    #[test]fn slip_keeps_the_track_running_underneath_a_loop(){
        let mut a=fixture();{let mut d=a.decks[0].lock().unwrap();d.loop_range=Some((100.,400.));d.pos=100.;}
        a.command(CMD_SLIP,0.);a.command(100,0.);run(&mut a,1000);
        {let d=a.decks[0].lock().unwrap();assert!(d.pos>=100.&&d.pos<400.,"still inside the loop at {}",d.pos);}
        a.command(122,0.);let p=a.decks[0].lock().unwrap().pos;assert!((p-1100.).abs()<2.,"slip rejoins where the track would have been, got {p}");
        let mut b=fixture();{let mut d=b.decks[0].lock().unwrap();d.loop_range=Some((100.,400.));d.pos=100.;}
        b.command(100,0.);run(&mut b,1000);b.command(122,0.);let p=b.decks[0].lock().unwrap().pos;assert!(p<400.,"without slip the loop exit continues from inside the loop, got {p}");
    }
}
