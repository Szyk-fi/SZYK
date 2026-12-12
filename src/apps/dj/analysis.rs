//! Bounded offline DJ analysis. Never called by the audio callback.
use super::Clip;
const HZ:f64=100.;
#[derive(Clone,Copy,Debug,Default)]
pub(super) struct Band {pub peak:f32,pub low:f32,pub mid:f32,pub high:f32}
/// One stretch of the track with a steady chord. Times are seconds from the start of the file.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) struct Chord {pub start:f32,pub end:f32,pub root:u8,pub minor:bool}
impl Chord {pub fn name(&self)->String{const N:[&str;12]=["C","Db","D","Eb","E","F","F#","G","Ab","A","Bb","B"];format!("{}{}",N[self.root as usize%12],if self.minor{"m"}else{""})}}
pub(super) struct Analysis {pub bpm:f32,pub anchor:f32,pub confidence:f32,pub bands:Vec<Band>,pub hz:f64,pub key:Option<(usize,bool)>,pub chords:Vec<Chord>}
impl Analysis {
    pub fn empty()->Self{Self{bpm:120.,anchor:0.,confidence:0.,bands:Vec::new(),hz:HZ,key:None,chords:Vec::new()}}
    pub fn at(&self,t:f64)->Band{if t<0.{return Band::default()}self.bands.get((t*self.hz) as usize).copied().unwrap_or_default()}
}
pub(super) fn analyze(c:&Clip)->Analysis {
    if !c.rate.is_finite()||c.rate<100.||c.samples.is_empty(){return Analysis::empty()}
    // 10 ms buckets; evaluate band energy at ~12 kHz (full PCM remains untouched).
    let hop=(c.rate as f64/HZ).round().max(1.) as usize;
    let stride=(c.rate/12000.).floor().max(1.) as usize;
    let sr=c.rate/stride as f32;
    let al=1.-(-std::f32::consts::TAU*180./sr).exp();
    let am=1.-(-std::f32::consts::TAU*2200./sr).exp();
    let mut bands=Vec::with_capacity(c.samples.len().div_ceil(hop));
    let(mut low,mut mid)=(0f32,0f32);
    for start in (0..c.samples.len()).step_by(hop){
        let end=(start+hop).min(c.samples.len());
        let(mut e,mut peak,mut n)=([0f32;3],0f32,0f32);
        for i in (start..end).step_by(stride){
            let f=c.samples.at(i);let x=(f[0]+f[1])*0.5;
            low+=al*(x-low);mid+=am*(x-mid);
            let b=[low,mid-low,x-mid];
            for j in 0..3{e[j]+=b[j]*b[j]}
            peak=peak.max(f[0].abs()).max(f[1].abs());n+=1.;
        }
        let rms=e.map(|v|(v/n.max(1.)).sqrt());
        bands.push(Band{peak,low:rms[0],mid:rms[1],high:rms[2]});
    }
    let hz=c.rate as f64/hop as f64;
    let (bpm,anchor,confidence)=estimate(&bands,hz);
    let key=harmonic_key(c);
    Analysis{bpm,anchor,confidence,bands,hz,key,chords:Vec::new()}
}
fn estimate(bands:&[Band],hz:f64)->(f32,f32,f32){
    let n=bands.len().min((hz*180.) as usize);
    if n<(hz*8.) as usize{return (120.,0.,0.)}
    let mut onset=vec![0f64;n];
    for i in 1..n {
        let a=bands[i];let b=bands[i-1];
        onset[i]=((a.low-b.low).max(0.)*1.6+(a.mid-b.mid).max(0.)+(a.high-b.high).max(0.)*0.7) as f64;
    }
    let energy=onset.iter().map(|x|x*x).sum::<f64>();
    if energy<1e-8{return (120.,0.,0.)}
    let min=(hz*60./200.).floor() as usize;let max=(hz*60./60.).ceil() as usize;
    let score=|lag:usize|->f64{
        if lag>=n{return 0.}
        let mut ab=0.;let mut aa=0.;let mut bb=0.;
        for i in lag..n{let a=onset[i];let b=onset[i-lag];ab+=a*b;aa+=a*a;bb+=b*b;}
        ab/(aa*bb).sqrt().max(1e-12)
    };
    let mut best=min;let mut best_score=0.;
    for lag in min..=max{
        let bpm=hz*60./lag as f64;
        // Weak dance-tempo prior breaks exact half/double ties, not the measurement.
        let prior=if (85. ..=165.).contains(&bpm){1.04}else{1.};
        let s=prior*(score(lag)+0.30*score(lag*2));
        if s>best_score{best=lag;best_score=s;}
    }
    let c=score(best);if c<0.12{return (120.,0.,0.)}
    let l=score(best.saturating_sub(1).max(1));let r=score(best+1);
    let denom=l-2.*c+r;
    let delta=if denom.abs()>1e-9{(0.5*(l-r)/denom).clamp(-0.5,0.5)}else{0.};
    let period=best as f64+delta;
    let mut phase=[0f64;128];
    for (i,&v) in onset.iter().enumerate(){let p=((i as f64/period).rem_euclid(1.)*128.) as usize;phase[p.min(127)]+=v;}
    let mut at=0;let mut maxv=0.;
    for i in 0..128{let v=phase[(i+127)%128]+phase[i]+phase[(i+1)%128];if v>maxv{maxv=v;at=i;}}
    ((hz*60./period).clamp(60.,200.) as f32,at as f32/128.,c.clamp(0.,1.) as f32)
}
// Sample up to twelve windows spread across the file. The FFT uses the
// existing RustFFT dependency; no model, service or microphone is needed.
fn harmonic_key(c:&Clip)->Option<(usize,bool)>{
    use rustfft::{FftPlanner,num_complex::Complex};
    const N:usize=8192;
    let stride=(c.rate/11025.).round().max(1.) as usize;
    let sr=c.rate as f64/stride as f64;
    let span=N*stride;
    if c.samples.len()<span{return None}
    let mut fft=FftPlanner::<f32>::new();let plan=fft.plan_fft_forward(N);
    let mut x=vec![Complex::new(0.,0.);N];let mut chroma=[0f64;12];
    for w in 0..12{
        let start=(c.samples.len()-span)*w/11;
        for i in 0..N{let f=c.samples.at(start+i*stride);let window=0.5-0.5*(std::f32::consts::TAU*i as f32/(N-1) as f32).cos();x[i]=Complex::new((f[0]+f[1])*0.5*window,0.);}
        plan.process(&mut x);
        for i in 2..N/2-1{
            let hz=i as f64*sr/N as f64;if !(55. ..=1760.).contains(&hz){continue}
            let mag=x[i].norm_sqr();if mag<=x[i-1].norm_sqr()||mag<x[i+1].norm_sqr(){continue}
            let l=x[i-1].norm_sqr().max(1e-12).ln();let m=mag.max(1e-12).ln();let r=x[i+1].norm_sqr().max(1e-12).ln();
            let den=l-2.*m+r;let off=if den.abs()>1e-6{(0.5*(l-r)/den).clamp(-0.5,0.5)}else{0.};
            let frequency=(i as f64+off as f64)*sr/N as f64;
            let pitch=69.+12.*(frequency/440.).log2();let note=pitch.round();
            if (pitch-note).abs()<0.35{chroma[(note as i32).rem_euclid(12) as usize]+=mag.sqrt() as f64;}
        }
    }
    classify(&chroma)
}
fn classify(chroma:&[f64;12])->Option<(usize,bool)>{
    const MAJOR:[f64;12]=[6.35,2.23,3.48,2.33,4.38,4.09,2.52,5.19,2.39,3.66,2.29,2.88];
    const MINOR:[f64;12]=[6.33,2.68,3.52,5.38,2.60,3.53,2.54,4.75,3.98,2.69,3.34,3.17];
    let mean=chroma.iter().sum::<f64>()/12.;
    let norm=chroma.iter().map(|x|(x-mean).powi(2)).sum::<f64>().sqrt();
    if norm<1e-8{return None}
    let mut best=(-2.,0,false);let mut next=-2.;
    for tonic in 0..12{for minor in [false,true]{
        let p=if minor{MINOR}else{MAJOR};let pm=p.iter().sum::<f64>()/12.;
        let pn=p.iter().map(|x|(x-pm).powi(2)).sum::<f64>().sqrt();
        let score=(0..12).map(|i|(chroma[(tonic+i)%12]-mean)*(p[i]-pm)).sum::<f64>()/(norm*pn);
        if score>best.0{next=best.0;best=(score,tonic,minor);}else if score>next{next=score;}
    }}
    if best.0<0.45||best.0-next<0.04{None}else{Some((best.1,best.2))}
}

impl Analysis {
    /// The chord sounding at time `t` seconds, if one was identified there.
    pub fn chord_at(&self,t:f64)->Option<&Chord>{self.chords.iter().find(|c|t>=c.start as f64&&t<c.end as f64)}
}
/// Chord changes, found offline from a chromagram taken once per beat (once per second when there is no grid).
/// Each window is matched against the 24 major and minor triads by cosine similarity; windows with no clear
/// winner are left unlabelled rather than guessed, single-window blips are smoothed away, and equal neighbours
/// are merged. Triads only: seventh and extended chords are reported as the triad they contain.
pub(super) fn detect_chords(c:&Clip,bpm:f32,anchor:f32,grid:bool)->Vec<Chord>{
    use rustfft::{FftPlanner,num_complex::Complex};
    const N:usize=8192;
    if !c.rate.is_finite()||c.rate<4000.{return Vec::new()}
    let stride=(c.rate/11025.).round().max(1.) as usize;
    let sr=c.rate as f64/stride as f64;
    let span=N*stride;
    if c.samples.len()<span{return Vec::new()}
    let seconds=c.samples.len() as f64/c.rate as f64;
    let (mut step,t0)=if grid&&bpm>0.{(60./bpm as f64,(anchor as f64*60./bpm as f64).rem_euclid(60./bpm as f64))}else{(1.,0.)};
    // Bound the work on very long files.
    while seconds/step>1500.{step*=2.;}
    let mut fft=FftPlanner::<f32>::new();let plan=fft.plan_fft_forward(N);
    let mut x=vec![Complex::new(0.,0.);N];
    let window:Vec<f32>=(0..N).map(|i|0.5-0.5*(std::f32::consts::TAU*i as f32/(N-1) as f32).cos()).collect();
    // Triad templates: root, third and fifth, the root a little stronger.
    let tpl=|root:usize,minor:bool|{let mut t=[0f64;12];t[root]=1.;t[(root+if minor{3}else{4})%12]=0.85;t[(root+7)%12]=0.9;t};
    let templates:Vec<[f64;12]>=(0..24).map(|i|tpl(i%12,i>=12)).collect();
    let windows=((seconds-t0)/step).floor().max(0.) as usize;
    let mut chromas:Vec<[f64;12]>=Vec::with_capacity(windows);
    for w in 0..windows{
        let centre=t0+(w as f64+0.5)*step;
        let start=((centre*c.rate as f64) as isize-(span/2) as isize).clamp(0,(c.samples.len()-span) as isize) as usize;
        for i in 0..N{let f=c.samples.at(start+i*stride);x[i]=Complex::new((f[0]+f[1])*0.5*window[i],0.);}
        plan.process(&mut x);
        let mut chroma=[0f64;12];
        for i in 2..N/2-1{
            let hz=i as f64*sr/N as f64;if !(65. ..=2000.).contains(&hz){continue}
            let mag=x[i].norm_sqr();if mag<=x[i-1].norm_sqr()||mag<x[i+1].norm_sqr(){continue}
            let l=x[i-1].norm_sqr().max(1e-12).ln();let m=mag.max(1e-12).ln();let r=x[i+1].norm_sqr().max(1e-12).ln();
            let den=l-2.*m+r;let off=if den.abs()>1e-6{(0.5*(l-r)/den).clamp(-0.5,0.5)}else{0.};
            let pitch=69.+12.*((i as f64+off as f64)*sr/N as f64/440.).log2();let note=pitch.round();
            if (pitch-note).abs()<0.35{chroma[(note as i32).rem_euclid(12) as usize]+=mag.sqrt() as f64;}
        }
        let norm=chroma.iter().map(|v|v*v).sum::<f64>().sqrt();
        chromas.push(if norm<1e-6{[0.;12]}else{chroma.map(|v|v/norm)});
    }
    // Chords last for bars, not for single beats, so average each window with its neighbours before scoring.
    let n=chromas.len();
    let smooth:Vec<[f64;12]>=(0..n).map(|i|{let mut m=[0f64;12];for (d,wt) in [(-1i64,0.25),(0,0.5),(1,0.25)]{let j=(i as i64+d).clamp(0,n as i64-1) as usize;for k in 0..12{m[k]+=chromas[j][k]*wt;}}m}).collect();
    // Score every window against the 24 triads (state 24 = no chord) and pick the best path, not the best window:
    // changing chord costs SWITCH, so a chord has to be clearly better for a while before the label moves.
    const SWITCH:f64=0.35;const NONE_SCORE:f64=0.62;
    let score=|m:&[f64;12],state:usize|->f64{
        if state==24{return NONE_SCORE}
        let norm=m.iter().map(|v|v*v).sum::<f64>().sqrt();if norm<1e-6{return 0.}
        let t=&templates[state];let tn=t.iter().map(|v|v*v).sum::<f64>().sqrt();
        (0..12).map(|j|m[j]*t[j]).sum::<f64>()/(norm*tn)};
    let mut best_prev=[0f64;25];let mut back:Vec<[u8;25]>=Vec::with_capacity(n);
    for (i,m) in smooth.iter().enumerate(){
        let mut cur=[0f64;25];let mut from=[0u8;25];
        let top=(0..25).max_by(|&a,&b|best_prev[a].partial_cmp(&best_prev[b]).unwrap()).unwrap_or(24);
        for st in 0..25{
            let (stay,jump)=(best_prev[st],best_prev[top]-SWITCH);
            let (prev,src)=if i==0{(0.,st)}else if stay>=jump{(stay,st)}else{(jump,top)};
            cur[st]=prev+score(m,st);from[st]=src as u8;
        }
        best_prev=cur;back.push(from);
    }
    let mut label:Vec<Option<usize>>=vec![None;n];
    if n>0{
        let mut st=(0..25).max_by(|&a,&b|best_prev[a].partial_cmp(&best_prev[b]).unwrap()).unwrap_or(24);
        for i in (0..n).rev(){label[i]=if st==24{None}else{Some(st)};st=back[i][st] as usize;}
    }
    let mut out:Vec<Chord>=Vec::new();
    for (i,l) in label.iter().enumerate(){
        let Some(l)=*l else{continue};
        let (a,b)=((t0+i as f64*step) as f32,(t0+(i+1) as f64*step) as f32);
        let (root,minor)=((l%12) as u8,l>=12);
        match out.last_mut(){Some(p) if p.root==root&&p.minor==minor&&(a-p.end).abs()<1e-3=>p.end=b,_=>out.push(Chord{start:a,end:b,root,minor})}
    }
    out
}
pub(super) fn key_name(key:Option<(usize,bool)>)->String{
    const NOTES:[&str;12]=["C","C#","D","Eb","E","F","F#","G","Ab","A","Bb","B"];
    key.map_or("—".into(),|(i,minor)|format!("{} {}",NOTES[i],if minor{"min"}else{"maj"}))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn key_profiles(){
        assert_eq!(classify(&[6.35,2.23,3.48,2.33,4.38,4.09,2.52,5.19,2.39,3.66,2.29,2.88]),Some((0,false)));
        assert_eq!(classify(&[0.;12]),None);
    }
    #[test]fn chords_are_found_and_changes_land_on_time(){
        use crate::apps::collection::Pcm;use std::sync::Arc;
        let rate=44100.;let mut pcm=Pcm::with_capacity(rate as usize*8);
        let chord=|n:usize|->&[f32]{if n==0{&[261.63,329.63,392.00]}else{&[220.00,261.63,329.63]}};
        for i in 0..rate as usize*8{let t=i as f32/rate;let notes=chord(if t<4.{0}else{1});let x:f32=notes.iter().map(|f|(std::f32::consts::TAU*f*t).sin()).sum::<f32>()*0.15;pcm.push([x,x]);}
        let clip=Clip{samples:Arc::new(pcm),rate,name:"chords".into(),peak:0.5};
        let found=detect_chords(&clip,120.,0.,true);
        assert!(found.len()>=2,"two chords expected, got {found:?}");
        assert_eq!((found[0].root,found[0].minor),(0,false),"C major first: {found:?}");
        let last=found.last().unwrap();assert_eq!((last.root,last.minor),(9,true),"A minor last: {found:?}");
        assert!((found.iter().find(|c|c.minor).unwrap().start-4.).abs()<=1.0,"the change is near 4 s: {found:?}");
        assert_eq!(found[0].name(),"C");assert_eq!(last.name(),"Am");
    }
    #[test]fn a_one_beat_blip_does_not_become_a_chord_change(){
        use crate::apps::collection::Pcm;use std::sync::Arc;
        let rate=44100.;let mut pcm=Pcm::with_capacity(rate as usize*10);
        for i in 0..rate as usize*10{let t=i as f32/rate;let notes:&[f32]=if (4.0..4.5).contains(&t){&[349.23,440.0,523.25]}else{&[261.63,329.63,392.00]};let x:f32=notes.iter().map(|f|(std::f32::consts::TAU*f*t).sin()).sum::<f32>()*0.15;pcm.push([x,x]);}
        let clip=Clip{samples:Arc::new(pcm),rate,name:"blip".into(),peak:0.5};
        let found=detect_chords(&clip,120.,0.,true);
        assert!(found.iter().all(|c|c.root==0&&!c.minor),"only C major should survive: {found:?}");
        assert!(!found.is_empty());
    }
    #[test]fn periodic_onsets_and_silence(){
        let mut b=vec![Band::default();3000];
        for i in (13..3000).step_by(50){b[i].low=1.;}
        let (bpm,phase,confidence)=estimate(&b,100.);
        assert!((bpm-120.).abs()<1.);assert!((phase-0.26).abs()<0.04);assert!(confidence>0.8);
        assert_eq!(estimate(&vec![Band::default();3000],100.).2,0.);
    }
}
