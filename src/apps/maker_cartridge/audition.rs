//! Isolated desktop audition. Uses the actual cartridge app and processor, with
//! a deterministic test oscillator or a NoteBus-driven reference instrument.
use super::*;
use crate::{app::{ScreenExtra,SlintExtra},note_bus::NoteView};
use std::sync::atomic::AtomicBool;

const BLOCK:usize=256;
const TEST_LEVEL:f32=0.16;

pub struct AuditionSlot {
    active:Arc<AtomicBool>,
    peak:Arc<AtomicF32>,
    processor:Arc<Mutex<Option<Box<dyn AudioProcessor>>>>,
}
impl Default for AuditionSlot {
    fn default()->Self {Self{active:Arc::new(AtomicBool::new(false)),peak:Arc::new(AtomicF32::new(0.)),processor:Arc::new(Mutex::new(None))}}
}
impl AuditionSlot {
    /// Add this single permanent slot to the desktop mixer, not a new
    /// processor for every preview. Old processors are dropped on the UI thread.
    pub fn audio_processor(&self)->Box<dyn AudioProcessor>{
        Box::new(SlotDsp{active:self.active.clone(),peak:self.peak.clone(),processor:self.processor.clone()})
    }
    pub fn start(&self,dsp:Box<dyn AudioProcessor>){
        self.stop();
        *self.processor.lock().unwrap()=Some(dsp);
        self.active.store(true,Ordering::Release);
    }
    pub fn stop(&self){
        self.active.store(false,Ordering::Release);
        *self.processor.lock().unwrap()=None;
        self.peak.set(0.);
    }
    pub fn peak(&self)->f32{self.peak.get()}
}
struct SlotDsp{active:Arc<AtomicBool>,peak:Arc<AtomicF32>,processor:Arc<Mutex<Option<Box<dyn AudioProcessor>>>>}
impl AudioProcessor for SlotDsp{
    fn is_active(&self)->bool{self.active.load(Ordering::Acquire)}
    fn process(&mut self,out:&mut[f32],channels:usize,rate:f32){
        out.fill(0.);
        if !self.active.load(Ordering::Acquire)||channels==0||!rate.is_finite()||rate<=0.{return;}
        let Ok(mut slot)=self.processor.try_lock()else{return;};
        if let Some(dsp)=slot.as_mut(){dsp.process(out,channels,rate);}
        let mut peak=0_f32;
        for v in out { *v=if v.is_finite(){v.clamp(-0.65,0.65)}else{0.};peak=peak.max(v.abs());}
        self.peak.set(peak);
    }
}

pub struct Audition {
    app:Box<dyn App>,
    category:&'static str,
    snapshot:Box<dyn Fn()->Template>,
}
impl Audition{
    pub fn prepare(t:&Template,design:Option<&UiDesign>,asset:Option<&Path>)->Result<(Self,Box<dyn AudioProcessor>),String>{
        t.validate()?;
        let make_panel=||->Result<Panel,String>{
            let design=match design{Some(d)=>d.clone(),None=>UiDesign::example(t.category())?};
            design.validate(t.category())?;
            Ok(Panel::new(design))
        };
        let (mut app,source,notes,snapshot):(Box<dyn App>,Option<Arc<Mutex<Vec<f32>>>>,Option<(Arc<NoteBus>,usize)>,Box<dyn Fn()->Template>)=match t{
            Template::Effect{name,kind,amount,mix}=>{
                let bus=Arc::new(AudioBus::new());
                let src=bus.register("Preview tone");let own=bus.register("Preview output");
                let index=bus.index_of("Preview tone").ok_or("Preview source unavailable")?;
                let a=Effect{panel:make_panel()?,name:name.clone(),kind:*kind,bus,own,source:Arc::new(AtomicUsize::new(index)),amount:Arc::new(AtomicF32::new(*amount)),mix:Arc::new(AtomicF32::new(*mix)),list:ParamList::new()};
                let amount=a.amount.clone();let mix=a.mix.clone();let name=name.clone();let kind=*kind;
                let snapshot=Box::new(move||Template::Effect{name:name.clone(),kind,amount:amount.get(),mix:mix.get()});
                (Box::new(a),Some(src),None,snapshot)
            }
            Template::EffectChain{name,stages,gain}=>{
                let bus=Arc::new(AudioBus::new());let src=bus.register("Preview tone");let own=bus.register("Preview output");
                let index=bus.index_of("Preview tone").ok_or("Preview source unavailable")?;
                let a=chain::Chain::new(name.clone(),stages,*gain,make_panel()?,bus,own,index);
                let snapshot=Box::new(a.snapshot_reader());
                (Box::new(a),Some(src),None,snapshot)
            }
            Template::Sequencer{name,bpm,notes,velocity,gate}=>{
                let bus=Arc::new(NoteBus::new());
                let target=bus.declare_instrument("preview_tone","Preview instrument").ok_or("Cannot create preview instrument")?;
                let out=bus.register_source_routed("Preview sequence",target);
                let state=Arc::new(Mutex::new(SeqState{out,running:false,bpm:*bpm,notes:*notes,velocity:*velocity,gate:*gate,step:0,remaining:0.}));
                let a=Sequence{panel:make_panel()?,name:name.clone(),id:"preview_seq".into(),bus:bus.clone(),state,list:ParamList::new(),held:[false;16],edit_step:0};
                let state=a.state.clone();let name=name.clone();
                let snapshot=Box::new(move||{let s=state.lock().unwrap();Template::Sequencer{name:name.clone(),bpm:s.bpm,notes:s.notes,velocity:s.velocity,gate:s.gate}});
                (Box::new(a),None,Some((bus,target)),snapshot)
            }
            Template::Sampler{name,root,gain,reverse}=>{
                let sample=media::load_wav(asset.ok_or("Choose a WAV sample first")?)?;
                let a=media::Sampler::with_panel(name.clone(),sample,*root,*reverse,*gain,make_panel()?);
                let read=a.gain_reader();let name=name.clone();let root=*root;let reverse=*reverse;
                let snapshot=Box::new(move||Template::Sampler{name:name.clone(),root,reverse,gain:read()});
                (Box::new(a),None,None,snapshot)
            }
            Template::Visualizer{name,kind,color,sensitivity}=>{
                let bus=Arc::new(AudioBus::new());let src=bus.register("Preview tone");
                let mut a=media::Visualizer::new(name.clone(),bus.clone(),*kind,*color,*sensitivity);
                a.set_audio_input(0,bus.index_of("Preview tone"));
                let snapshot=t.clone();
                (Box::new(a),Some(src),None,Box::new(move||snapshot.clone()))
            }
        };
        app.on_enter();
        let dsp=app.audio_processor();
        let render=PreviewDsp{inner:dsp,source,notes,phase:0.,lfo:0.,view:NoteView::default(),voice_phase:[0.;128],voice_gain:[0.;128],visual:t.category()=="visualizer"};
        Ok((Self{app,category:t.category(),snapshot},Box::new(render)))
    }
    pub fn snapshot(&self)->Result<Template,String>{let t=(self.snapshot)();t.validate()?;Ok(t)}
    pub fn tick(&mut self){self.app.tick(&Input::default());}
    pub fn touch(&mut self,x:f32,y:f32){self.app.slint_pointer_pick(x,y);}
    pub fn transport(&mut self){if self.category=="sequencer"{self.app.toggle_running();}}
    pub fn silence(&mut self){self.app.silence();}
    pub fn frame(&mut self)->Option<ScreenExtra>{match self.app.slint_extra(){SlintExtra::Screen(s)=>Some(s),_=>None}}
    pub fn description(&self)->&'static str{
        match self.category{
            "effect"|"effect_chain"=>"Actual effect DSP / generated test tone input",
            "sequencer"=>"Actual NoteBus sequencer / reference sine instrument / press Play",
            "sampler"=>"Actual sample DSP / tap the chromatic pads",
            "visualizer"=>"Actual audio-reactive canvas / generated test tone input (silent monitor)",
            _=>""
        }
    }
}
struct PreviewDsp {
    inner:Option<Box<dyn AudioProcessor>>,source:Option<Arc<Mutex<Vec<f32>>>>,
    notes:Option<(Arc<NoteBus>,usize)>,phase:f32,lfo:f32,view:NoteView,
    voice_phase:[f32;128],voice_gain:[f32;128],visual:bool,
}
impl AudioProcessor for PreviewDsp{
    fn process(&mut self,out:&mut[f32],channels:usize,rate:f32){
        out.fill(0.);
        if channels==0||rate<=0.||!rate.is_finite(){return;}
        // Fixed-size subblocks limit the reference voice timing error and
        // avoid resizing the audio source beyond its reserved capacity.
        let chunk=BLOCK.saturating_mul(channels).max(1);
        for block in out.chunks_mut(chunk){
            let frames=block.len()/channels;
            if let Some(src)=&self.source{
                if let Ok(mut b)=src.try_lock(){
                    let n=frames.min(b.capacity());
                    b.resize(n,0.);
                    for v in b.iter_mut(){
                        self.phase=(self.phase+220./rate).fract();
                        self.lfo=(self.lfo+2./rate).fract();
                        let p=self.phase*std::f32::consts::TAU;
                        *v=TEST_LEVEL*(p.sin()+0.3*(p*3.).sin())*(0.6+0.4*(self.lfo*std::f32::consts::TAU).sin());
                    }
                }
            }
            if let Some(inner)=self.inner.as_mut(){inner.process(block,channels,rate);}
            if let Some((bus,slot))=&self.notes{
                if let Some(inbox)=bus.inbox(*slot){inbox.poll(&mut self.view);}
                let alpha=(1.-(-1./(rate*0.005)).exp()).clamp(0.,1.);
                let steps:[f32;128]=std::array::from_fn(|n|440.*2_f32.powf((n as f32-69.)/12.)/rate);
                for frame in block.chunks_mut(channels){
                    let mut sum=0.;
                    for n in 0..128{
                        let target=self.view.keys[n] as f32/127.;
                        self.voice_gain[n]+=alpha*(target-self.voice_gain[n]);
                        if self.voice_gain[n]<0.00001&&target==0.{self.voice_gain[n]=0.;continue;}
                        self.voice_phase[n]=(self.voice_phase[n]+steps[n]).fract();
                        sum+=(self.voice_phase[n]*std::f32::consts::TAU).sin()*self.voice_gain[n]*0.1;
                    }
                    frame.fill(sum.clamp(-0.4,0.4));
                }
            }
            if self.visual{block.fill(0.);}
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn effect_preview_has_real_output_and_stop_clears_slot(){
        let t=Template::example("effect").unwrap();
        let (mut a,dsp)=Audition::prepare(&t,None,None).unwrap();
        let slot=AuditionSlot::default();let mut processor=slot.audio_processor();
        slot.start(dsp);let mut block=[0.;512];processor.process(&mut block,2,48000.);
        assert!(slot.peak()>0.01);assert!(a.frame().is_some());assert!(block.iter().all(|v|v.is_finite()&&v.abs()<=0.65));
        slot.stop();processor.process(&mut block,2,48000.);assert!(block.iter().all(|v|*v==0.));assert!(!processor.is_active());
    }
    #[test]fn every_effect_can_run_through_the_actual_audition_runtime(){
        for kind in EffectKind::ALL{
            let t=Template::Effect{name:"Effect test".into(),kind,amount:0.6,mix:1.};
            let (mut app,mut dsp)=Audition::prepare(&t,None,None).unwrap();
            let mut out=[0.;512];let mut peak=0_f32;
            for _ in 0..240{
                dsp.process(&mut out,2,48000.);
                assert!(out.iter().all(|v|v.is_finite()&&v.abs()<=1.),"{kind:?}");
                peak=peak.max(out.iter().fold(0_f32,|p,v|p.max(v.abs())));
            }
            assert!(peak>0.0001,"{kind:?} produced no audio");
            assert!(app.frame().is_some());
        }
    }
    #[test]fn preview_edits_can_be_applied_to_the_original_config(){
        let t=Template::example("effect").unwrap();let (mut a,_)=Audition::prepare(&t,None,None).unwrap();
        a.touch(620.,320.);a.touch(-1.,-1.);a.touch(620.,100.);a.touch(-1.,-1.);
        match a.snapshot().unwrap(){Template::Effect{mix,..}=>assert!(mix>0.95),_=>panic!("expected effect")}
    }
    #[test]fn sequence_preview_routes_real_notes(){
        let t=Template::example("sequencer").unwrap();let (mut a,mut dsp)=Audition::prepare(&t,None,None).unwrap();
        let mut block=[0.;512];dsp.process(&mut block,2,48000.);assert!(block.iter().all(|v|*v==0.));
        a.transport();dsp.process(&mut block,2,48000.);assert!(block.iter().any(|v|v.abs()>0.001));
        a.silence();for _ in 0..50{dsp.process(&mut block,2,48000.);}assert!(block.iter().all(|v|v.abs()<0.0001));
    }
    #[test]fn sampler_preview_uses_selected_wav_and_retains_gain(){
        let path=std::env::temp_dir().join(format!("maker-audition-{}.wav",std::process::id()));
        let mut writer=hound::WavWriter::create(&path,hound::WavSpec{channels:1,sample_rate:48000,bits_per_sample:16,sample_format:hound::SampleFormat::Int}).unwrap();
        for n in 0..2048{writer.write_sample(((n as f32*0.1).sin()*12000.)as i16).unwrap();}
        writer.finalize().unwrap();
        let (mut a,mut dsp)=Audition::prepare(&Template::example("sampler").unwrap(),None,Some(&path)).unwrap();
        let mut block=[0.;512];dsp.process(&mut block,2,48000.);assert!(block.iter().all(|v|*v==0.));
        a.touch(40.,200.);a.touch(-1.,-1.);
        dsp.process(&mut block,2,48000.);assert!(block.iter().any(|v|v.abs()>0.01));
        a.touch(100.,100.);a.touch(0.,100.);a.touch(-1.,-1.);
        match a.snapshot().unwrap(){Template::Sampler{gain,..}=>assert_eq!(gain,0.),_=>panic!("expected sampler")}
        a.silence();dsp.process(&mut block,2,48000.);assert!(block.iter().all(|v|*v==0.));
        std::fs::remove_file(path).unwrap();
    }
    #[test]fn visualizer_preview_is_silent_and_sample_requires_asset(){
        let (mut a,mut dsp)=Audition::prepare(&Template::example("visualizer").unwrap(),None,None).unwrap();
        let mut block=[0.;512];dsp.process(&mut block,2,48000.);a.tick();assert!(block.iter().all(|v|*v==0.));assert!(a.frame().is_some());
        assert!(Audition::prepare(&Template::example("sampler").unwrap(),None,None).is_err());
    }
}
