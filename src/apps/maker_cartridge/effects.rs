//! Fixed-memory mono effect algorithms for data-only Maker cartridges.
//! All delay storage is allocated before the processor reaches the callback.
//! This is an independent cartridge DSP library, not the Atlas synthesis engine.
use serde::{Deserialize,Serialize};
use std::f32::consts::TAU;

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum EffectKind { Lowpass, Highpass, Tremolo, Drive, Delay, Chorus, Flanger, Phaser, Compressor, Bitcrusher, Ringmod, Reverb }
impl EffectKind {
    pub const ALL:[Self;12]=[Self::Lowpass,Self::Highpass,Self::Tremolo,Self::Drive,Self::Delay,Self::Chorus,Self::Flanger,Self::Phaser,Self::Compressor,Self::Bitcrusher,Self::Ringmod,Self::Reverb];
    pub fn key(self)->&'static str{match self{
        Self::Lowpass=>"lowpass",Self::Highpass=>"highpass",Self::Tremolo=>"tremolo",Self::Drive=>"drive",
        Self::Delay=>"delay",Self::Chorus=>"chorus",Self::Flanger=>"flanger",Self::Phaser=>"phaser",
        Self::Compressor=>"compressor",Self::Bitcrusher=>"bitcrusher",Self::Ringmod=>"ringmod",Self::Reverb=>"reverb",
    }}
    pub fn label(self)->&'static str{match self{
        Self::Lowpass=>"Low-pass",Self::Highpass=>"High-pass",Self::Tremolo=>"Tremolo",Self::Drive=>"Soft drive",
        Self::Delay=>"Feedback delay",Self::Chorus=>"Chorus",Self::Flanger=>"Flanger",Self::Phaser=>"Four-stage phaser",
        Self::Compressor=>"Compressor",Self::Bitcrusher=>"Bitcrusher",Self::Ringmod=>"Ring modulator",Self::Reverb=>"Comb/all-pass reverb",
    }}
    pub fn parameter(self)->&'static str{match self{
        Self::Lowpass|Self::Highpass=>"CUTOFF",Self::Tremolo=>"RATE/DEPTH",Self::Drive=>"DRIVE",
        Self::Delay=>"TIME",Self::Chorus|Self::Flanger|Self::Phaser=>"MODULATION",Self::Compressor=>"THRESHOLD",
        Self::Bitcrusher=>"CRUSH",Self::Ringmod=>"FREQUENCY",Self::Reverb=>"DECAY",
    }}
    pub fn parameter_text(self,a:f32)->String{
        let a=a.clamp(0.,1.);
        match self{
            Self::Lowpass=>format!("{:.0} Hz",80.*200_f32.powf(a)),
            Self::Highpass=>format!("{:.0} Hz",20.*200_f32.powf(a)),
            Self::Tremolo=>format!("{:.1} Hz / {:.0}%",0.5+7.5*a,a*100.),
            Self::Drive=>format!("{:.1}x",1.+12.*a),
            Self::Delay=>format!("{:.0} ms",20.+980.*a),
            Self::Chorus=>format!("{:.2} Hz",0.25+1.75*a),
            Self::Flanger=>format!("{:.2} Hz",0.15+1.35*a),
            Self::Phaser=>format!("{:.2} Hz",0.1+1.9*a),
            Self::Compressor=>format!("{:.1} dB",-6.-30.*a),
            Self::Bitcrusher=>format!("{} bit / {}x",(16.-13.*a).round()as u32,(1.+15.*a).round()as u32),
            Self::Ringmod=>format!("{:.0} Hz",20.*100_f32.powf(a)),
            Self::Reverb=>format!("{:.0}% FB",100.*(0.3+0.55*a)),
        }
    }
}

const MAX_RATE:usize=192_000;
pub fn supported_rate(rate:f32)->bool{rate.is_finite()&&(8_000.0..=MAX_RATE as f32).contains(&rate)}

/// Fractional delay line. A logical reset makes stale samples inaccessible
/// without clearing a large allocation on the audio thread.
struct DelayLine{data:Vec<f32>,write:usize,valid:usize}
impl DelayLine{
    fn new(capacity:usize)->Self{Self{data:vec![0.;capacity.max(4)],write:0,valid:0}}
    fn reset(&mut self){self.write=0;self.valid=0;}
    fn tap(&self,frames:f32)->f32{
        let delay=frames.clamp(1.,(self.data.len()-2)as f32);
        let k=delay.floor()as usize;let frac=delay-k as f32;
        let sample=|age:usize|if age>self.valid{0.}else{self.data[(self.write+self.data.len()-age)%self.data.len()]};
        sample(k)+(sample(k+1)-sample(k))*frac
    }
    fn push(&mut self,v:f32){
        self.data[self.write]=v;
        self.write=(self.write+1)%self.data.len();self.valid=(self.valid+1).min(self.data.len());
    }
}

pub struct Kernel{
    kind:EffectKind,rate:f32,a:f32,wet:f32,alpha:f32,phase:f32,increment:f32,
    delay:DelayLine,combs:[DelayLine;4],diffuser:DelayLine,comb_frames:[f32;4],
    filter:f32,allpass:[f32;4],env:f32,attack:f32,release:f32,threshold:f32,
    drive:f32,drive_norm:f32,feedback:f32,delay_frames:f32,
    quant:f32,hold:u32,remaining:u32,held:f32,
}
impl Kernel{
    pub fn new(kind:EffectKind)->Self{
        let len=match kind{EffectKind::Delay=>MAX_RATE+2,EffectKind::Chorus|EffectKind::Flanger=>MAX_RATE*40/1000+2,_=>4};
        let reverb=kind==EffectKind::Reverb;
        Self{kind,rate:0.,a:0.,wet:0.,alpha:0.,phase:0.,increment:0.,delay:DelayLine::new(len),
            combs:std::array::from_fn(|_|DelayLine::new(if reverb{MAX_RATE*50/1000+2}else{4})),
            diffuser:DelayLine::new(if reverb{MAX_RATE*6/1000+2}else{4}),comb_frames:[1.;4],
            filter:0.,allpass:[0.;4],env:0.,attack:0.,release:0.,threshold:0.,drive:1.,drive_norm:1.,
            feedback:0.,delay_frames:1.,quant:1.,hold:1,remaining:0,held:0.}
    }
    pub fn reset(&mut self){
        self.delay.reset();for c in &mut self.combs{c.reset();}self.diffuser.reset();
        self.filter=0.;self.phase=0.;self.allpass=[0.;4];self.env=0.;self.remaining=0;self.held=0.;
    }
    /// Coefficients and expensive parameter transforms are calculated per block.
    pub fn configure(&mut self,rate:f32,amount:f32,wet:f32)->bool{
        if !supported_rate(rate){return false;}
        if self.rate!=rate{self.reset();self.rate=rate;}
        let a=if amount.is_finite(){amount.clamp(0.,1.)}else{0.};
        self.a=a;self.wet=if wet.is_finite(){wet.clamp(0.,1.)}else{0.};
        use EffectKind::*;
        match self.kind{
            Lowpass|Highpass=>{
                let cutoff=(if self.kind==Lowpass{80.}else{20.})*200_f32.powf(a);
                self.alpha=1.-(-TAU*cutoff.min(rate*0.45)/rate).exp();
            }
            Tremolo=>self.increment=(0.5+7.5*a)/rate,
            Drive=>{self.drive=1.+12.*a;self.drive_norm=1./self.drive.tanh();}
            Delay=>{self.delay_frames=(0.02+0.98*a)*rate;self.feedback=0.35;}
            Chorus=>self.increment=(0.25+1.75*a)/rate,
            Flanger=>{self.increment=(0.15+1.35*a)/rate;self.feedback=0.45;}
            Phaser=>self.increment=(0.1+1.9*a)/rate,
            Compressor=>{self.threshold=10_f32.powf((-6.-30.*a)/20.);self.attack=1.-(-1./(rate*0.005)).exp();self.release=1.-(-1./(rate*0.1)).exp();}
            Bitcrusher=>{let bits=(16.-13.*a).round()as i32;self.quant=2_f32.powi(bits-1);self.hold=(1.+15.*a).round()as u32;self.remaining=self.remaining.min(self.hold);}
            Ringmod=>self.increment=(20.*100_f32.powf(a))/rate,
            Reverb=>{self.feedback=0.3+0.55*a;self.comb_frames=[0.0297*rate,0.0371*rate,0.0411*rate,0.0437*rate];}
        }
        true
    }
    fn lfo(&mut self)->f32{self.phase=(self.phase+self.increment).fract();(TAU*self.phase).sin()}
    pub fn sample(&mut self,x:f32)->f32{
        if self.rate==0.{return 0.;}
        let x=if x.is_finite(){x.clamp(-1.,1.)}else{0.};
        use EffectKind::*;
        let y=match self.kind{
            Lowpass|Highpass=>{self.filter+=self.alpha*(x-self.filter);if self.kind==Lowpass{self.filter}else{x-self.filter}}
            Tremolo=>{let l=self.lfo();x*(1.-self.a*(0.5+0.5*l))}
            Drive=>(x*self.drive).tanh()*self.drive_norm,
            Delay=>{let y=self.delay.tap(self.delay_frames);self.delay.push((x+y*self.feedback).clamp(-1.,1.));y}
            Chorus=>{
                let l=self.lfo();let time=(0.015+(0.0005+0.005*self.a)*l)*self.rate;
                let y=self.delay.tap(time);self.delay.push(x);(x+y)*0.5
            }
            Flanger=>{
                let l=self.lfo();let time=(0.001+0.003*(1.+l))*self.rate;
                let y=self.delay.tap(time);self.delay.push((x+self.feedback*y).clamp(-1.,1.));(x+y)*0.5
            }
            Phaser=>{
                let l=self.lfo();let hz=(550.+(150.+600.*self.a)*l).clamp(80.,1600.).min(self.rate*0.4);
                let tangent=(std::f32::consts::PI*hz/self.rate).tan();let c=(1.-tangent)/(1.+tangent);
                let mut y=x;
                for z in &mut self.allpass{let out=*z-c*y;*z=y+c*out;y=out;}
                (x+y)*0.5
            }
            Compressor=>{
                let mag=x.abs();let coeff=if mag>self.env{self.attack}else{self.release};self.env+=coeff*(mag-self.env);
                let gain=if self.env>self.threshold{(self.threshold/self.env).powf(0.75)}else{1.};x*gain
            }
            Bitcrusher=>{
                if self.remaining==0{self.held=(x*self.quant).round()/self.quant;self.remaining=self.hold;}
                self.remaining=self.remaining.saturating_sub(1);self.held
            }
            Ringmod=>{let l=self.lfo();x*l}
            Reverb=>{
                let mut sum=0.;
                for (line,frames) in self.combs.iter_mut().zip(self.comb_frames){
                    let y=line.tap(frames);line.push((x+y*self.feedback).clamp(-1.,1.));sum+=y*0.25;
                }
                let delayed=self.diffuser.tap(self.rate*0.005);
                let v=sum+0.5*delayed;self.diffuser.push(v.clamp(-1.,1.));delayed-0.5*v
            }
        };
        (x+(y-x)*self.wet).clamp(-1.,1.)
    }
}

/// Offline deterministic two-second render. This measures the selected
/// algorithm, not host callback latency, hardware performance or subjective quality.
pub fn smoke_test(kind:EffectKind,amount:f32,mix:f32)->Result<String,String>{
    const RATE:f32=48000.;
    const FRAMES:usize=48000;
    let mut kernel=Kernel::new(kind);
    let mut dry=Kernel::new(kind);
    if !kernel.configure(RATE,amount,mix)||!dry.configure(RATE,amount,0.){return Err("Unsupported render rate".into());}
    let mut peak=0_f32;let mut late_peak=0_f32;let mut energy=0_f64;let mut dry_error=0_f32;
    for i in 0..FRAMES*2{
        let x=if i<FRAMES{
            let t=i as f32/RATE;
            0.4*(TAU*220.*t).sin()+0.1*(TAU*1760.*t).sin()
        }else{0.};
        let y=kernel.sample(x);let d=dry.sample(x);
        if !y.is_finite()||!d.is_finite()||y.abs()>1.{return Err(format!("DSP output invalid at frame {i}"));}
        peak=peak.max(y.abs());energy+=(y as f64)*(y as f64);
        dry_error=dry_error.max((d-x).abs());
        if i>=FRAMES*2-4800{late_peak=late_peak.max(y.abs());}
    }
    if dry_error>0.000001{return Err(format!("Dry bypass error: {dry_error:.8}"));}
    let rms=(energy/(FRAMES*2)as f64).sqrt();
    Ok(format!("DSP SMOKE TEST PASS / {}\n48 kHz: 1 s two-tone input + 1 s silence\nPeak: {peak:.4} FS | RMS: {rms:.4} FS\nLast 100 ms peak: {late_peak:.4} FS\nDry bypass error: {dry_error:.8}\nFinite, bounded samples.{}\nNot a hardware performance test.",kind.label(),if peak<0.0001{" Warning: nearly silent output."}else{""}))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn every_algorithm_is_finite_and_dry_mix_is_identity(){
        for kind in EffectKind::ALL{
            let mut k=Kernel::new(kind);
            assert!(k.configure(48000.,0.8,1.));
            for i in 0..96000{let x=(i as f32*0.07).sin();let y=k.sample(x);assert!(y.is_finite()&&y.abs()<=1.,"{kind:?}");}
            k.configure(48000.,0.8,0.);
            for i in 0..1000{let x=(i as f32*0.07).sin();assert_eq!(k.sample(x),x,"{kind:?}");}
        }
    }
    #[test]fn delay_impulse_and_feedback_have_correct_time(){
        let mut k=Kernel::new(EffectKind::Delay);k.configure(48000.,0.,1.);
        let y:Vec<_>=(0..2000).map(|i|k.sample(if i==0{0.8}else{0.})).collect();
        assert!(y[..959].iter().all(|v|v.abs()<0.0001));
        assert!((y[960]-0.8).abs()<0.001);assert!((y[1920]-0.28).abs()<0.001);
        k.reset();assert!((0..2000).all(|_|k.sample(0.)==0.));
    }
    #[test]fn highpass_removes_dc_and_compressor_reduces_loud_signal(){
        let mut hp=Kernel::new(EffectKind::Highpass);hp.configure(48000.,0.5,1.);
        for _ in 0..24000{hp.sample(0.5);}assert!(hp.sample(0.5).abs()<0.001);
        let mut c=Kernel::new(EffectKind::Compressor);c.configure(48000.,0.8,1.);
        for _ in 0..24000{c.sample(0.8);}assert!(c.sample(0.8).abs()<0.4);
    }
    #[test]fn bitcrusher_holds_samples_and_reverb_has_a_tail(){
        let mut k=Kernel::new(EffectKind::Bitcrusher);k.configure(48000.,1.,1.);
        let first=k.sample(0.6);assert_eq!(first,0.5);
        for _ in 1..16{assert_eq!(k.sample(-0.4),first);}
        assert_ne!(k.sample(-0.4),first);
        let mut r=Kernel::new(EffectKind::Reverb);r.configure(48000.,0.8,1.);
        r.sample(0.8);let mut tail=0_f32;for _ in 0..48000{tail=tail.max(r.sample(0.).abs());}assert!(tail>0.01);
        r.reset();assert!((0..48000).all(|_|r.sample(0.)==0.));
    }
    #[test]fn smoke_test_reports_every_effect(){
        for kind in EffectKind::ALL{let report=smoke_test(kind,0.6,0.8).unwrap();assert!(report.starts_with("DSP SMOKE TEST PASS"));}
    }
    #[test]fn supported_rates_and_schema_keys(){
        assert!(!supported_rate(f32::NAN));assert!(!supported_rate(384000.));
        for kind in EffectKind::ALL{assert_eq!(serde_json::to_value(kind).unwrap(),kind.key());let mut k=Kernel::new(kind);assert!(k.configure(192000.,1.,1.));assert!(k.sample(1.).is_finite());}
    }
}
