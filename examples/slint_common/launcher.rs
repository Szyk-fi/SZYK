//! Launcher metadata and navigation never construct an app or start DSP.
pub const CATEGORIES:[&str;8]=["All apps","Instruments","Effects","Sequencing","Library","Utilities","CV Tools","Recent"];
/// The Recent section, which lists the apps opened last rather than a category.
pub const RECENT:usize=7;
/// The CV Tools section: everything that talks to the modular side.
pub const CV_TOOLS:usize=6;
/// What the installed manifests say about each app (name -> section,
/// description), so a new app files itself in the right section with its
/// own description. The matches below are only the fallback for an app
/// whose manifest says nothing.
fn catalog()->&'static std::sync::Mutex<std::collections::HashMap<String,(usize,String)>>{static C:std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String,(usize,String)>>>=std::sync::OnceLock::new();C.get_or_init(Default::default)}
pub fn install_catalog(entries:impl Iterator<Item=(String,String,String)>){let mut c=catalog().lock().unwrap();for (name,cat,desc) in entries{let idx=match cat.as_str(){"instrument"=>1,"effect"=>2,"sequencer"=>3,"library"=>4,"cv"=>6,"ai"|"kids"=>1,""=>fallback_category(&name),_=>5};c.insert(name,(idx,desc));}}
/// Launcher pictures: app name -> the file its manifest's `icon` names (see `AppManifest::icon_file`).
fn icons()->&'static std::sync::Mutex<std::collections::HashMap<String,std::path::PathBuf>>{static C:std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String,std::path::PathBuf>>>=std::sync::OnceLock::new();C.get_or_init(Default::default)}
pub fn install_icons(entries:impl Iterator<Item=(String,Option<std::path::PathBuf>)>){let mut c=icons().lock().unwrap();for (name,file) in entries{match file{Some(f)=>{c.insert(name,f);}None=>{c.remove(&name);}}}}
/// Launcher previews: app name -> its screenshot (see `AppManifest::preview_file`).
fn previews()->&'static std::sync::Mutex<std::collections::HashMap<String,std::path::PathBuf>>{static C:std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String,std::path::PathBuf>>>=std::sync::OnceLock::new();C.get_or_init(Default::default)}
pub fn install_previews(entries:impl Iterator<Item=(String,Option<std::path::PathBuf>)>){let mut c=previews().lock().unwrap();for (name,file) in entries{match file{Some(f)=>{c.insert(name,f);}None=>{c.remove(&name);}}}}
pub fn preview_file(name:&str)->Option<std::path::PathBuf>{previews().lock().unwrap().get(name).cloned()}
/// The picture file of an app, if its manifest names one that exists.
pub fn icon_file(name:&str)->Option<std::path::PathBuf>{icons().lock().unwrap().get(name).cloned()}
pub fn category(name:&str)->usize {catalog().lock().unwrap().get(name).map(|e|e.0).unwrap_or_else(||fallback_category(name))}
fn fallback_category(name:&str)->usize {match name {
    "Forge"|"Orbit"|"Swarm"|"Mutant"|"Constellation"|"Dream"|"Plaits"|"Synth"|"Cascade"|"Sample Drum"|"Queen of Pentacles"|"Tinkertone"|"Oracle"=>1,
    "Fracture"|"Ghosts"|"Tape Machine"|"Beads"|"Umbra"|"Clouds"|"Magnito"|"Natural Gate"|"Nautilus"|"Prism"|"Rainmaker"|"Singularity"|"Starlab"|"Tonestack"|"Warps"|"Morph"|"Master"|"Vector Filter"=>2,
    "Anemone"|"Madness"|"Nebula"|"Sequencer"|"Turing Machine"|"Pam's Workout"|"Pams Workout"|"Voltage"|"Pulsar"=>3,
    "Reference"|"Vinyl"|"Practice"|"Radio"|"Memories"|"Field"|"Sample Hunter"|"Studio"=>4,
    _=>5,
}}
pub fn description(name:&str)->String {if let Some((_,d))=catalog().lock().unwrap().get(name){if !d.is_empty(){return d.clone();}}fallback_description(name).into()}
fn fallback_description(name:&str)->&'static str {match name {
    "Forge"=>"Turn recorded sounds into playable, editable instruments.",
    "Vector Filter"=>"Sculpt audio in three dimensions: cutoff, resonance and drive.",
    "Portal"=>"Patch audio and modulation between your devices.","Retro"=>"Your cartridge library. Four systems, one console.","Anemone"=>"Create evolving melodies with intersecting orbits.","Reference"|"Vinyl"=>"Listen, browse and compare your audio collection.","Studio"=>"Record, layer and mix eight independent takes.","Settings"=>"Audio, controllers and system preferences.","Controller"=>"Map a PS5, Xbox or any gamepad onto ROVE.","Mixer"=>"Balance every active instrument and effect.","Scope"|"Analyzer"=>"See and measure the signals in your session.","Sample Hunter"=>"Capture a sound and turn it into an instrument.","Constellation"=>"Explore scales, chord voicings and harmonic motion.","Mutant"=>"Breed timbres and play evolving harmonic instruments.",_=>match category(name){1=>"Play an instrument. Shape its voice and musical motion.",2=>"Transform a source with an independent audio processor.",3=>"Generate patterns, triggers and musical movement.",4=>"Record, explore and play your sound library.",_=>"A dedicated tool for your ROVE session."},}}
/// Longest search text the launcher keeps.
pub const QUERY_MAX:usize=18;
#[derive(Default)] pub struct Launcher {pub category:usize,pub recent:Vec<usize>,
    /// The text typed on the FIND letters: while it is not empty the list shows every app that matches it, in every
    /// section (`matches`), best match first.
    pub query:String}
/// How well `query` (words, any case) matches an app: 0 the name starts with it, 1 a word of the name starts with it,
/// 2 the name contains it, 3 its description or section does. None when some word matches nowhere. A query of several words
/// needs every word to match; the rank is the worst of them.
pub fn matches(name:&str,query:&str)->Option<u8>{
    let words:Vec<String>=query.split_whitespace().map(|w|w.to_lowercase()).collect();
    if words.is_empty(){return Some(0);}
    let n=name.to_lowercase();let d=description(name).to_lowercase();let c=CATEGORIES[category(name).min(CATEGORIES.len()-1)].to_lowercase();
    let mut worst=0;
    for w in &words{
        let rank=if n.starts_with(w.as_str()){0}else if n.split(|ch:char|!ch.is_alphanumeric()).any(|t|t.starts_with(w.as_str())){1}else if n.contains(w.as_str()){2}else if d.contains(w.as_str())||c.contains(w.as_str()){3}else{return None};
        worst=worst.max(rank);
    }
    Some(worst)
}
impl Launcher {
    pub fn cycle(&mut self,delta:i32){self.category=(self.category as i32+delta).rem_euclid(CATEGORIES.len() as i32) as usize;}
    pub fn visit(&mut self,index:usize){self.recent.retain(|i|*i!=index);self.recent.insert(0,index);self.recent.truncate(12);}
    /// A copy of an app (or the empty slot where one was) is a box on the Patch map only: never listed.
    pub fn listed(name:&str)->bool{!name.is_empty()&&!crate::util::instance::is_copy(name)}
    /// One key of the FIND letters: "A".."Z" and "0".."9" add a character, "SPACE" a space (never first, never doubled),
    /// "DEL" takes the last one off, "CLEAR" empties the search. Anything else is ignored. Returns whether the query changed.
    pub fn edit_query(&mut self,key:&str)->bool{
        let before=self.query.clone();
        match key{
            "CLEAR"=>self.query.clear(),
            "DEL"=>{self.query.pop();}
            "SPACE"=>{if !self.query.is_empty()&&!self.query.ends_with(' ')&&self.query.chars().count()<QUERY_MAX{self.query.push(' ');}}
            k if k.chars().count()==1&&k.chars().all(|c|c.is_ascii_alphanumeric())=>{if self.query.chars().count()<QUERY_MAX{self.query.push_str(&k.to_lowercase());}}
            _=>{}
        }
        self.query!=before
    }
    pub fn indices(&self,names:&[String])->Vec<usize>{
        if !self.query.trim().is_empty(){
            let mut hits:Vec<(u8,usize)>=names.iter().enumerate().filter(|(_,n)|Self::listed(n)).filter_map(|(i,n)|matches(n,&self.query).map(|r|(r,i))).collect();
            hits.sort();
            return hits.into_iter().map(|(_,i)|i).collect();
        }
        if self.category==RECENT {self.recent.iter().copied().filter(|i|*i<names.len()&&Self::listed(&names[*i])).collect()}else{names.iter().enumerate().filter(|(_,n)|Self::listed(n)&&(self.category==0||category(n)==self.category)).map(|(i,_)|i).collect()}}
}
/// The first-run tour: a few pages, shown once over the home screen, skippable at any moment, and replayable (the TOUR
/// button). Whether it was seen is a flag file in the saves folder, so it never nags twice.
pub mod tour{
    /// (title, text) of each page. Everything said here is something the device does: the Keyboard tile, the Patch map,
    /// the D-pad / R1 / F1 controls, Moments, FIND, Studio and Mixer.
    pub const PAGES:[(&str,&str);6]=[
        ("Welcome to ROVE","A pocket instrument made of apps. The synths, effects and sequencers run real DSP, and they all share one audio engine. This tour takes under a minute. Skip it whenever you like."),
        ("Play right away","Open the Keyboard tile and the 16 pads play any instrument: scales, chords with strum, a tempo-synced arpeggiator and hold. Pick the sound in the instrument list."),
        ("Wire things together","Patch is the map of your rig. Drag a cable from one app to another to play an instrument from a sequencer, send a sound through an effect, or move any dial with a modulation source."),
        ("Your controls","D-pad up and down choose a row, left and right change its value. The two knobs turn the dials on the play screen. R1 opens an app's full menu. F1 always takes you home."),
        ("Find and keep","Apps lists everything installed: tap FIND and spell a name to search. On an instrument's pads, hold a Moments pad to store the whole sound and tap it to bring it back. Patches save the whole rig."),
        ("Record it","Studio records and layers what you play, Mixer balances every app, Projects and Files live on the SD card. Tap TOUR in Apps any time to see this again."),
    ];
    pub fn flag_path()->std::path::PathBuf{
        std::env::var_os("PORTAMAX_SAVES_DIR").map(std::path::PathBuf::from).unwrap_or_else(||std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"),"/saves"))).join("first_run.json")
    }
    /// What a pointer or key did to the tour.
    #[derive(Clone,Copy,Debug,PartialEq,Eq)] pub enum Act{Skip,Back,Next}
    pub struct Tour{pub page:Option<usize>,path:Option<std::path::PathBuf>}
    impl Tour{
        /// The tour for a run: showing page 0 when the flag file says it has never been finished or skipped.
        pub fn first_run(path:std::path::PathBuf)->Tour{
            let seen=std::fs::read_to_string(&path).ok().and_then(|t|serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v|v.get("tour_done").and_then(|b|b.as_bool())).unwrap_or(false);
            Tour{page:if seen{None}else{Some(0)},path:Some(path)}
        }
        /// A tour that never reads or writes anything (previews and tests).
        pub fn memory()->Tour{Tour{page:None,path:None}}
        pub fn active(&self)->bool{self.page.is_some()}
        /// Shows it from the start again (the TOUR button).
        pub fn replay(&mut self){self.page=Some(0);}
        fn finish(&mut self){
            self.page=None;
            if let Some(p)=&self.path{if let Some(d)=p.parent(){let _=std::fs::create_dir_all(d);}let _=std::fs::write(p,"{\"tour_done\": true}\n");}
        }
        pub fn act(&mut self,a:Act){
            let Some(p)=self.page else{return};
            match a{
                Act::Skip=>self.finish(),
                Act::Back=>self.page=Some(p.saturating_sub(1)),
                Act::Next=>if p+1>=PAGES.len(){self.finish()}else{self.page=Some(p+1)},
            }
        }
        /// The D-pad, knobs and OK while the tour is up: right / OK / a knob click go forward, left goes back.
        pub fn keys(&mut self,dx:i32,ok:bool){if ok||dx>0{self.act(Act::Next)}else if dx<0{self.act(Act::Back)}}
        pub fn title(&self)->&'static str{self.page.map(|p|PAGES[p.min(PAGES.len()-1)].0).unwrap_or("")}
        pub fn text(&self)->&'static str{self.page.map(|p|PAGES[p.min(PAGES.len()-1)].1).unwrap_or("")}
        pub fn last(&self)->bool{self.page.is_some_and(|p|p+1>=PAGES.len())}
    }
}
#[cfg(test)] mod tests {use super::*;
    #[test]fn filters_keep_real_indices_and_recent_order(){let names=vec!["Orbit".into(),"Portal".into(),"Vinyl".into()];let mut l=Launcher::default();l.category=4;assert_eq!(l.indices(&names),vec![2]);l.visit(2);l.visit(0);l.visit(2);l.category=RECENT;assert_eq!(l.indices(&names),vec![2,0]);l.cycle(1);assert_eq!(l.category,0);}

    fn names()->Vec<String>{["Plaits","Clouds","Braids","Rings","Keyboard","Atlas"].iter().map(|s|s.to_string()).collect()}
    #[test]fn an_empty_search_changes_nothing_and_a_search_spans_every_section(){
        let mut l=Launcher::default();l.category=2;let n=names();let by_section=l.indices(&n);
        l.query="bra".into();assert_eq!(l.indices(&n),vec![2],"Braids, found from the Effects section");
        l.query="  ".into();assert_eq!(l.indices(&n),by_section,"blank text is no search");
        l.query.clear();assert_eq!(l.indices(&n),by_section);
    }
    #[test]fn matches_rank_name_start_then_word_then_inside_then_description(){
        assert_eq!(matches("Plaits","pla"),Some(0));assert_eq!(matches("Wave Folder","fol"),Some(1));assert_eq!(matches("Plaits","ait"),Some(2));
        assert_eq!(matches("Plaits","zzz"),None);assert_eq!(matches("Anything",""),Some(0));
        assert!(matches("Wave Folder","wav fol").is_some(),"several words all have to match");assert_eq!(matches("Wave Folder","wav zz"),None);
        let mut l=Launcher::default();let n:Vec<String>=["Wave Folder","Brown Wave","Waves"].iter().map(|s|s.to_string()).collect();l.query="wave".into();
        assert_eq!(l.indices(&n),vec![0,2,1],"name starts first (in list order), then a later word, then...");
    }
    #[test]fn the_find_letters_edit_the_query(){
        let mut l=Launcher::default();
        assert!(!l.edit_query("SPACE"),"no leading space");assert!(!l.edit_query("DEL"),"nothing to delete");
        for k in ["P","L","A"]{assert!(l.edit_query(k));}assert_eq!(l.query,"pla");
        assert!(l.edit_query("SPACE"));assert!(!l.edit_query("SPACE"),"no double space");assert!(l.edit_query("1"));assert_eq!(l.query,"pla 1");
        assert!(l.edit_query("DEL"));assert!(l.edit_query("DEL"));assert_eq!(l.query,"pla");
        assert!(!l.edit_query("DONE"),"other keys do nothing");assert!(!l.edit_query("AB"));
        for _ in 0..40{l.edit_query("X");}assert_eq!(l.query.chars().count(),QUERY_MAX);
        assert!(l.edit_query("CLEAR")&&l.query.is_empty());
    }
    #[test]fn searching_finds_the_real_installed_apps_by_name_or_what_they_do(){
        let manifests=crate::manifest::discover(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"),"/apps")));
        install_catalog(manifests.iter().map(|m|(m.name.clone(),m.category.clone(),m.launcher_description())));
        let n:Vec<String>=manifests.iter().map(|m|m.name.clone()).collect();
        let find=|q:&str|{let mut l=Launcher::default();l.query=q.into();l.indices(&n).into_iter().map(|i|n[i].clone()).collect::<Vec<_>>()};
        assert_eq!(find("plaits").first().map(|s|s.as_str()),Some("Plaits"));
        for name in ["braids","clouds","tides"]{assert!(find(name).iter().any(|s|s.to_lowercase().starts_with(name)),"{name} finds itself: {:?}",find(name));}
        assert!(find("macro oscillator").contains(&"Plaits".to_string())&&find("macro oscillator").contains(&"Braids".to_string()),"{:?}",find("macro oscillator"));
        assert!(find("reverb").len()>=2,"description words find apps: {:?}",find("reverb"));
        assert!(find("envelope").contains(&"Tides".to_string())&&find("envelope").contains(&"Tides 1".to_string()));
        assert!(find("qqqq").is_empty());
        for m in &manifests{if Launcher::listed(&m.name){assert!(find(&m.name.to_lowercase()).contains(&m.name),"{} finds itself",m.name);}}
    }
    #[test]fn the_tour_shows_once_walks_back_and_forth_and_remembers_it_was_seen(){
        let dir=std::env::temp_dir().join(format!("tour_{}",std::process::id()));let _=std::fs::remove_dir_all(&dir);let path=dir.join("first_run.json");
        let mut t=tour::Tour::first_run(path.clone());assert_eq!(t.page,Some(0),"a fresh install shows it");
        t.act(tour::Act::Back);assert_eq!(t.page,Some(0),"back stops at the first page");
        for i in 1..tour::PAGES.len(){t.act(tour::Act::Next);assert_eq!(t.page,Some(i));}
        assert!(t.last()&&!t.title().is_empty()&&!t.text().is_empty());
        t.act(tour::Act::Next);assert!(!t.active(),"next on the last page finishes");
        assert!(tour::Tour::first_run(path.clone()).page.is_none(),"and it is not shown again");
        let mut t=tour::Tour::first_run(path.clone());assert!(!t.active());t.replay();assert_eq!(t.page,Some(0),"the TOUR button replays it");
        t.keys(1,false);assert_eq!(t.page,Some(1));t.keys(-1,false);assert_eq!(t.page,Some(0));t.keys(0,true);assert_eq!(t.page,Some(1));
        t.act(tour::Act::Skip);assert!(!t.active());
        let dir2=std::env::temp_dir().join(format!("tour2_{}",std::process::id()));let _=std::fs::remove_dir_all(&dir2);
        let mut s=tour::Tour::first_run(dir2.join("first_run.json"));s.act(tour::Act::Skip);assert!(!tour::Tour::first_run(dir2.join("first_run.json")).active(),"skipping is remembered too");
        let _=std::fs::remove_dir_all(&dir);let _=std::fs::remove_dir_all(&dir2);
        let mut m=tour::Tour::memory();assert!(!m.active());m.replay();m.act(tour::Act::Skip);assert!(!m.active());
        for (title,text) in tour::PAGES{assert!(title.len()<=24&&text.len()<=230,"{title}: fits the card");}
    }
}
