//! Native procedural image engine for the first PSYCHE performance panel.
//! Original browser shaders remain separate; these are new CPU-native studies,
//! not claims of complete WebGL engine parity. Bounded framebuffer, no audio DSP.
use std::f32::consts::TAU;

pub const MODES:[&str;8]=["Filament","Interference","Moiré","Kaleidoscope","Contours","Woven","Optical rings","Crystal"];
pub const PALETTES:[&str;4]=["Patina","Silver","Acid","Ember"];
pub const LABELS:[&str;6]=["Motion","Scale","Detail","Memory","Color","Audio"];
const COLORS:[[[f32;3];4];4]=[
    [[0.08,0.12,0.15],[0.20,0.52,0.49],[0.72,0.26,0.13],[0.94,0.79,0.55]],
    [[0.02,0.02,0.02],[0.25,0.25,0.25],[0.65,0.65,0.65],[1.,1.,1.]],
    [[0.03,0.02,0.11],[0.22,0.12,0.76],[0.14,0.85,0.66],[0.86,1.,0.22]],
    [[0.10,0.01,0.05],[0.55,0.05,0.20],[0.92,0.25,0.06],[1.,0.82,0.42]],
];
pub fn defaults(mode:usize)->[f32;6]{
    match mode%8{
        0=>[0.34,0.46,0.67,0.32,0.22,0.70],
        1=>[0.28,0.57,0.48,0.15,0.14,0.70],
        2=>[0.23,0.58,0.65,0.12,0.30,0.70],
        3=>[0.38,0.48,0.43,0.44,0.16,0.70],
        4=>[0.21,0.62,0.61,0.25,0.34,0.70],
        5=>[0.29,0.50,0.55,0.22,0.39,0.70],
        6=>[0.32,0.44,0.46,0.30,0.08,0.70],
        _=>[0.24,0.52,0.63,0.20,0.26,0.70],
    }
}
pub fn effective(base:[f32;6],target:usize,level:f32)->[f32;6]{
    let mut p=base;
    if target<5 {p[target]=(p[target]+level.clamp(0.,1.)*p[5]).clamp(0.,1.);}
    p
}
fn ridge(x:f32,width:f32)->f32{(1.-x.sin().abs()/width).clamp(0.,1.)}
pub struct Renderer {
    pub phase:f32, pub center:[f32;2], rgb:Vec<u8>, history:Vec<u8>,
    width:usize,height:usize,
}
impl Renderer{
    pub fn new()->Self{Self{phase:0.,center:[0.5,0.5],rgb:vec![],history:vec![],width:0,height:0}}
    pub fn reset(&mut self){self.phase=0.;self.center=[0.5,0.5];self.rgb.fill(0);self.history.fill(0);}
    pub fn render(&mut self,mode:usize,palette:usize,p:[f32;6],portrait:bool,dt:f32)->(u32,u32,&[u8]){
        let (w,h)=if portrait{(144usize,256usize)}else{(256usize,144usize)};
        if (w,h)!=(self.width,self.height){self.width=w;self.height=h;self.rgb=vec![0;w*h*3];self.history=vec![0;w*h*3];}
        self.phase=(self.phase+dt.clamp(0.,0.1)*p[0]*2.8)% (TAU*60.);
        let t=self.phase;
        let scale=0.6+p[1]*2.8;
        let detail=3.+p[2]*16.;
        let feedback=p[3]*0.88;
        let colors=COLORS[palette%4];
        let aspect=w as f32/h as f32;
        let norm=aspect.min(1.);
        let cx=(self.center[0]-0.5)*aspect*0.65;
        let cy=(self.center[1]-0.5)*0.65;
        let c=t.cos();let s=t.sin();
        for j in 0..h{
            for i in 0..w{
                let u=((i as f32+0.5)/w as f32-0.5)*aspect;
                let v=(j as f32+0.5)/h as f32-0.5;
                let x=(u-cx)*scale/norm;let y=(v-cy)*scale/norm;
                let r=(x*x+y*y).sqrt();let a=y.atan2(x);
                let (light,phase)=match mode%8{
                    0=>{let f=detail.floor().max(3.);let rr=r-0.73-0.19*(a*f+t).cos()-0.12*(a*(f+2.)-t*0.63).sin();let q=rr*(15.+detail*1.7)+a*2.;(ridge(q,0.27)*(-rr.abs()*2.2).exp(),a/TAU+r*0.4+t*0.035)},
                    1=>{let f=detail*2.7;let d1=((x-0.6*c).powi(2)+(y-0.6*s).powi(2)).sqrt();let d2=((x+0.6*c).powi(2)+(y+0.6*s).powi(2)).sqrt();let z=((d1*f-t).sin()+(d2*f+t*0.7).sin())*0.5;(z.abs().powi(3),z*0.35+r*0.15)},
                    2=>{let f=detail*4.;let q=x*f+t;let z=(x*c-y*s)*f*1.03+t*0.7;let a=ridge(q,0.42);let b=ridge(z,0.42);((a*0.55+b*0.45)*(0.4+0.6*((q-z)*0.4).cos().abs()),(q-z)*0.07)},
                    3=>{let fold=(a*detail.floor()).cos();let z=(r*detail*2.-fold*2.+t).sin();(z.abs().powi(4)*(0.5+0.5*fold.abs()),fold*0.4+r*0.25)},
                    4=>{let z=(x*3.+t).sin()+(y*3.-t*0.7).cos()+0.7*((x+y)*3.3+t*0.4).sin();(ridge(z*detail*0.8,0.23),z*0.17)},
                    5=>{let xx=x*detail*2.3;let yy=y*detail*2.3;let q=xx+0.8*(yy*0.5+t).sin();let z=yy+0.8*(xx*0.5-t).sin();let f=ridge(q,0.5);let g=ridge(z,0.5);((f+g*(1.-f))*0.9,((q*0.5).cos()*(z*0.5).sin())*0.55+t*0.03)},
                    6=>{let rr=r+0.18*(a*5.+t).sin();let z=rr*detail*3.-t*1.7;(ridge(z,0.35)/(1.+r*0.32),rr*0.6+a/TAU*0.2)},
                    _=>{let f=detail*1.65;let q=x*f;let z=(0.5*x+0.8660254*y)*f;let k=(-0.5*x+0.8660254*y)*f;let f1=ridge(q+t,0.25);let f2=ridge(z-t*0.55,0.25);let f3=ridge(k+t*0.33,0.25);((f1.max(f2).max(f3))*(0.6+0.4*(q*0.2+z*0.3).cos().abs()),(q.sin()+z.sin()+k.sin())*0.19)}
                };
                let hue=(phase+p[4]).rem_euclid(1.)*3.;
                let ci=hue.floor().min(2.) as usize;let frac=(hue-ci as f32).clamp(0.,1.);
                let lum=light.clamp(0.,1.)*(1./(1.+r*r*0.055));
                // Previous image is gently advected toward the centre; no in-place feedback alias.
                let hx=((i as f32-w as f32*0.5)*0.986+w as f32*0.5) as usize;
                let hy=((j as f32-h as f32*0.5)*0.986+h as f32*0.5) as usize;
                let old=(hy.min(h-1)*w+hx.min(w-1))*3;let at=(j*w+i)*3;
                for ch in 0..3{
                    let val=(colors[ci][ch]*(1.-frac)+colors[ci+1][ch]*frac)*lum*255.;
                    self.rgb[at+ch]=(val.max(self.history[old+ch] as f32*feedback)).clamp(0.,255.) as u8;
                }
            }
        }
        self.history.copy_from_slice(&self.rgb);
        (w as u32,h as u32,&self.rgb)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn all_modes_draw_nonempty_distinct_frames(){let mut frames=vec![];for i in 0..8{let mut r=Renderer::new();let (w,h,img)=r.render(i,0,defaults(i),false,0.04);assert_eq!((w,h),(256,144));assert_eq!(img.len(),w as usize*h as usize*3);assert!(img.iter().any(|&v|v>100));frames.push(img.to_vec());}for i in 0..8{for j in 0..i{assert_ne!(frames[i],frames[j]);}}}
    #[test]fn silence_preserves_base_and_live_modulation_changes_pixels(){let p=defaults(0);assert_eq!(p,effective(p,1,0.));let mut r=Renderer::new();let a=r.render(0,0,p,false,0.).2.to_vec();r.reset();let b=r.render(0,0,effective(p,1,0.8),false,0.).2.to_vec();assert_ne!(a,b);}
    #[test]fn portrait_and_touch(){let mut r=Renderer::new();let a=r.render(3,1,defaults(3),true,0.).2.to_vec();r.reset();r.center=[0.8,0.2];let(w,h,b)=r.render(3,1,defaults(3),true,0.);assert_eq!((w,h),(144,256));assert_ne!(a,b);}
}
