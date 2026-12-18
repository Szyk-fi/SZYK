//! Bounded serial effect chains. Each stage has its own existing DSP kernel.
//! The audio callback never constructs or replaces a stage.
use super::*;
use std::sync::atomic::AtomicBool;

pub const MAX_STAGES:usize=4;
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stage {pub kind:EffectKind,pub amount:f32,pub mix:f32,pub enabled:bool}
impl Stage {
    pub fn validate(&self)->bool{[self.amount,self.mix].iter().all(|v|v.is_finite()&&(0.0..=1.0).contains(v))}
}
pub fn validate(stages:&[Stage],gain:f32)->bool{
    (1..=MAX_STAGES).contains(&stages.len())&&stages.iter().all(Stage::validate)&&gain.is_finite()&&(0.0..=1.0).contains(&gain)
}
struct LiveStage{kind:EffectKind,amount:AtomicF32,mix:AtomicF32,enabled:AtomicBool}
impl LiveStage{
    fn new(s:&Stage)->Self{Self{kind:s.kind,amount:AtomicF32::new(s.amount),mix:AtomicF32::new(s.mix),enabled:AtomicBool::new(s.enabled)}}
    fn snapshot(&self)->Stage{Stage{kind:self.kind,amount:self.amount.get(),mix:self.mix.get(),enabled:self.enabled.load(Ordering::Relaxed)}}
}
pub(super) struct Chain{
    name:String,panel:Panel,bus:Arc<AudioBus>,own:Arc<Mutex<Vec<f32>>>,source:Arc<AtomicUsize>,
    stages:Arc<Vec<LiveStage>>,gain:Arc<AtomicF32>,selected:usize,list:ParamList,
}
impl Chain{
    pub(super) fn new(name:String,stages:&[Stage],gain:f32,panel:Panel,bus:Arc<AudioBus>,own:Arc<Mutex<Vec<f32>>>,source:usize)->Self{
        Self{name,panel,bus,own,source:Arc::new(AtomicUsize::new(source)),stages:Arc::new(stages.iter().map(LiveStage::new).collect()),gain:Arc::new(AtomicF32::new(gain)),selected:0,list:ParamList::new()}
    }
    pub(super) fn snapshot_reader(&self)->impl Fn()->Template+'static{
        let name=self.name.clone();let stages=self.stages.clone();let gain=self.gain.clone();
        move||Template::EffectChain{name:name.clone(),stages:stages.iter().map(LiveStage::snapshot).collect(),gain:gain.get()}
    }
    fn values(&self)->Vec<Value>{
        let s=&self.stages[self.selected];let a=s.amount.get();let m=s.mix.get();
        vec![val(Control::Source,"SOURCE",self.bus.source_name(self.source.load(Ordering::Relaxed)),None),
            val(Control::Stage,"STAGE",format!("{}/{} {}",self.selected+1,self.stages.len(),s.kind.label()),None),
            val(Control::Amount,s.kind.parameter(),s.kind.parameter_text(a),Some(a)),
            val(Control::Mix,"STAGE MIX",percent(m),Some(m)),
            val(Control::Bypass,"STAGE BYPASS",if s.enabled.load(Ordering::Relaxed){"Active".into()}else{"Bypassed".into()},None),
            val(Control::Level,"OUTPUT",percent(self.gain.get()),Some(self.gain.get()))]
    }
    fn apply(&mut self,edit:Edit){
        let s=&self.stages[self.selected];
        match edit{
            Edit::Step(Control::Source,d)=>{let cur=self.source.load(Ordering::Relaxed);self.source.store(self.bus.cycle_excluding(cur,d,&self.own),Ordering::Relaxed);}
            Edit::Step(Control::Stage,d)=>{self.selected=(self.selected as i32+d).rem_euclid(self.stages.len()as i32)as usize;}
            Edit::Set(Control::Amount,v)=>s.amount.set(v.clamp(0.,1.)),
            Edit::Set(Control::Mix,v)=>s.mix.set(v.clamp(0.,1.)),
            Edit::Set(Control::Level,v)=>self.gain.set(v.clamp(0.,1.)),
            Edit::Press(Control::Bypass)=>{s.enabled.fetch_xor(true,Ordering::Relaxed);}
            _=>{}
        }
    }
    fn subtitle(&self)->String{
        self.stages.iter().enumerate().map(|(i,s)|format!("{}{}{}",if i==self.selected{">"}else{""},s.kind.key(),if s.enabled.load(Ordering::Relaxed){""}else{"(off)"})).collect::<Vec<_>>().join(" / ")
    }
}
impl App for Chain{
    fn tick(&mut self,i:&Input){
        self.list.navigate_input(i,6,1);
        let d=i.knob2;
        let s=&self.stages[self.selected];
        let edit=match self.list.selected{
            0 if d!=0=>Some(Edit::Step(Control::Source,d)),
            1 if d!=0=>Some(Edit::Step(Control::Stage,d)),
            2 if d!=0=>Some(Edit::Set(Control::Amount,s.amount.get()+d as f32*0.02)),
            3 if d!=0=>Some(Edit::Set(Control::Mix,s.mix.get()+d as f32*0.02)),
            4 if i.knob1_press||i.knob2_press=>Some(Edit::Press(Control::Bypass)),
            5 if d!=0=>Some(Edit::Set(Control::Level,self.gain.get()+d as f32*0.02)),
            _=>None,
        };
        if let Some(e)=edit{self.apply(e);}
    }
    fn draw(&mut self,fb:&mut FrameBuffer){let values=self.values();self.panel.draw(fb,&self.name,&self.subtitle(),&values,&[]);}
    fn slint_extra(&mut self)->crate::app::SlintExtra{
        let values=self.values();let subtitle=self.subtitle();
        crate::app::SlintExtra::Screen(self.panel.screen(&self.name,&subtitle,&values,&[]))
    }
    fn slint_pointer_pick(&mut self,x:f32,y:f32){
        let v=self.values();if let Some(e)=self.panel.touch(&v,false,x,y){self.apply(e);}
    }
    fn slint_rows(&self)->Vec<(String,String,bool)>{self.values().into_iter().map(|v|(v.label.into(),v.value,false)).collect()}
    fn slint_selected(&self)->usize{self.list.selected}
    fn audio_input_source(&self,p:usize)->Option<Option<usize>>{(p==0).then(||crate::audio_bus::source_opt(self.source.load(Ordering::Relaxed)))}
    fn set_audio_input(&mut self,p:usize,source:Option<usize>)->bool{
        if p!=0||source.and_then(|i|self.bus.peek(i)).is_some_and(|b|Arc::ptr_eq(&b,&self.own)){return false;}
        self.source.store(source.unwrap_or(NO_SOURCE),Ordering::Relaxed);true
    }
    fn audio_processor(&mut self)->Option<Box<dyn AudioProcessor>>{
        Some(Box::new(ChainDsp{bus:self.bus.clone(),own:self.own.clone(),source:self.source.clone(),stages:self.stages.clone(),gain:self.gain.clone(),render:Render::new(&self.stages.iter().map(LiveStage::snapshot).collect::<Vec<_>>()),last_source:NO_SOURCE}))
    }
}
struct Render{kernels:Vec<Kernel>,enabled:[bool;MAX_STAGES],gain:f32}
impl Render{
    fn new(stages:&[Stage])->Self{Self{kernels:stages.iter().map(|s|Kernel::new(s.kind)).collect(),enabled:[false;MAX_STAGES],gain:1.}}
    fn reset(&mut self){for k in &mut self.kernels{k.reset();}}
    fn configure(&mut self,rate:f32,stages:&[Stage],gain:f32){
        for (i,(k,s)) in self.kernels.iter_mut().zip(stages).enumerate(){
            // Run bypassed kernels too, with their output discarded. Re-enabling
            // a delay does not expose a frozen history from an earlier signal.
            k.configure(rate,s.amount,s.mix);
            self.enabled[i]=s.enabled;
        }
        self.gain=gain.clamp(0.,1.);
    }
    fn sample(&mut self,mut x:f32)->f32{
        x=if x.is_finite(){x.clamp(-1.,1.)}else{0.};
        for (i,k) in self.kernels.iter_mut().enumerate(){let y=k.sample(x);if self.enabled[i]{x=y;}}
        (x*self.gain).clamp(-1.,1.)
    }
}
struct ChainDsp{
    bus:Arc<AudioBus>,own:Arc<Mutex<Vec<f32>>>,source:Arc<AtomicUsize>,stages:Arc<Vec<LiveStage>>,
    gain:Arc<AtomicF32>,render:Render,last_source:usize,
}
impl AudioProcessor for ChainDsp{
    fn process(&mut self,out:&mut[f32],channels:usize,rate:f32){
        out.fill(0.);
        self.render_block(out,channels,rate);
        publish_output(&self.own,out,channels);
    }
}
impl ChainDsp{
    fn render_block(&mut self,out:&mut[f32],channels:usize,rate:f32){
        if channels==0||!effects::supported_rate(rate){return;}
        let index=self.source.load(Ordering::Relaxed);
        if index!=self.last_source{self.render.reset();self.last_source=index;}
        let Some(src)=self.bus.get(index)else{return;};
        if Arc::ptr_eq(&src,&self.own){return;}
        let Ok(src)=src.try_lock()else{return;};
        // Snapshot into a stack array, not an allocated vector.
        let stages:[Stage;MAX_STAGES]=std::array::from_fn(|i|self.stages.get(i).map(LiveStage::snapshot).unwrap_or(Stage{kind:EffectKind::Drive,amount:0.,mix:0.,enabled:false}));
        self.render.configure(rate,&stages[..self.stages.len()],self.gain.get());
        for (i,f) in out.chunks_mut(channels).enumerate(){f.fill(self.render.sample(src.get(i).copied().unwrap_or(0.)));}
    }
}
pub fn smoke_test(stages:&[Stage],gain:f32)->Result<String,String>{
    if !validate(stages,gain){return Err("Invalid chain".into());}
    let mut render=Render::new(stages);render.configure(48000.,stages,gain);
    let mut peak=0_f32;let mut energy=0_f64;let mut tail=0_f32;
    for i in 0..96000{
        let x=if i<48000{0.4*(std::f32::consts::TAU*220.*i as f32/48000.).sin()}else{0.};
        let y=render.sample(x);
        if !y.is_finite()||y.abs()>1.{return Err(format!("Invalid output at frame {i}"));}
        peak=peak.max(y.abs());energy+=y as f64*y as f64;if i>=91200{tail=tail.max(y.abs());}
    }
    let bypass:Vec<_>=stages.iter().cloned().map(|mut s|{s.enabled=false;s}).collect();
    render.configure(48000.,&bypass,1.);
    let mut error=0_f32;
    for i in 0..1000{let x=(i as f32*0.1).sin();error=error.max((render.sample(x)-x).abs());}
    if error>0.000001{return Err("Chain bypass is not transparent".into());}
    Ok(format!("CHAIN SMOKE TEST PASS / {} stages\n48 kHz / 2 s\nPeak {peak:.4} FS | RMS {:.4} FS\nLate tail {tail:.4} FS | Bypass error {error:.8}\nNot a hardware benchmark.",stages.len(),(energy/96000.).sqrt()))
}
#[cfg(test)]
mod tests{
    use super::*;
    fn s(kind:EffectKind,amount:f32)->Stage{Stage{kind,amount,mix:1.,enabled:true}}
    #[test]fn chain_publishes_claimed_output_and_disconnect_silence(){
        let bus=Arc::new(AudioBus::new());
        let src=bus.register("Chain input");
        src.lock().unwrap().extend([0.25,-0.5,0.125]);
        let own=bus.register("Chain output");
        let index=bus.index_of("Chain input").unwrap();
        let stages=[Stage{kind:EffectKind::Drive,amount:0.5,mix:0.,enabled:true}];
        let mut a=Chain::new("Chain".into(),&stages,0.8,Panel::new(UiDesign::example("effect_chain").unwrap()),bus,own.clone(),index);
        let mut dsp=a.audio_processor().unwrap();
        let mut out=[0.;6];dsp.process(&mut out,2,48000.);
        for (x,y) in own.lock().unwrap().iter().zip([0.2,-0.4,0.1]){assert!((x-y).abs()<0.00001);}
        assert_eq!(own.lock().unwrap().len(),3);
        a.set_audio_input(0,None);dsp.process(&mut out,2,48000.);
        assert_eq!(own.lock().unwrap().as_slice(),&[0.;3]);
    }
    #[test]fn chain_order_and_bypass_are_real(){
        let a=[s(EffectKind::Drive,0.8),s(EffectKind::Compressor,0.8)];
        let b=[a[1].clone(),a[0].clone()];let mut r=Render::new(&a);let mut q=Render::new(&b);
        r.configure(48000.,&a,1.);q.configure(48000.,&b,1.);
        for _ in 0..48000{r.sample(0.5);q.sample(0.5);}
        assert!((r.sample(0.5)-q.sample(0.5)).abs()>0.01);
        let off=a.map(|mut s|{s.enabled=false;s});r.configure(48000.,&off,0.5);
        assert_eq!(r.sample(0.8),0.4);
    }
    #[test]fn bounded_chain_and_offline_render(){
        assert!(!validate(&[],1.));let a=vec![s(EffectKind::Delay,0.1);5];assert!(!validate(&a,1.));
        let a=[s(EffectKind::Drive,0.3),s(EffectKind::Delay,0.1),s(EffectKind::Reverb,0.5)];
        assert!(smoke_test(&a,0.8).unwrap().starts_with("CHAIN SMOKE TEST PASS"));
    }
}
