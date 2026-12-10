//! Ordered image-processing graph; previous-frame input permits delayed feedback.
pub const OPS:[&str;10]=["Pass","Invert","Luminance","Threshold","Mix","Screen","Multiply","Mask","Blur","Displace"];
#[derive(Clone,Copy,serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node{pub a:usize,pub b:usize,pub op:usize,pub amount:f32,pub modulation:usize,pub depth:f32}
impl Node{pub fn new()->Self{Self{a:2,b:0,op:0,amount:0.5,modulation:0,depth:0.}}}
pub struct Graph{
    pub enabled:bool,pub selected:usize,pub output:usize,pub nodes:[Node;4],pub effective:[f32;4],
    buffers:[Vec<u8>;4],previous:Vec<u8>,frame:Vec<u8>,black:Vec<u8>,size:(u32,u32),
}
fn source<'a>(i:usize,a:&'a[u8],b:&'a[u8],mix:&'a[u8],prev:&'a[u8],nodes:&'a[Vec<u8>])->&'a[u8]{
    match i{0=>a,1=>b,2=>mix,3=>prev,_=>nodes.get(i-4).map_or(mix,|n|n.as_slice())}
}
fn luma(p:&[u8])->f32{(0.2126*p[0] as f32+0.7152*p[1] as f32+0.0722*p[2] as f32)/255.}
fn process(a:&[u8],b:&[u8],out:&mut[u8],w:usize,h:usize,op:usize,t:f32){
    let t=t.clamp(0.,1.);let radius=(t*4.).ceil() as usize;
    for y in 0..h{for x in 0..w{
        let at=(y*w+x)*3;let la=luma(&a[at..at+3]);let lb=luma(&b[at..at+3]);
        let dx=((lb-0.5)*t*24.).round() as isize;
        let displaced=(y*w+(x as isize+dx).clamp(0,w as isize-1) as usize)*3;
        for c in 0..3{
            let av=a[at+c] as f32;let bv=b[at+c] as f32;
            let v=match op{1=>av+(255.-2.*av)*t,2=>av+(la*255.-av)*t,3=>if la>=t{255.}else{0.},
                4=>av+(bv-av)*t,5=>av+(255.-av)*bv/255.*t,6=>av+(av*bv/255.-av)*t,7=>av*(1.-t+t*lb),
                8=>{let l=(y*w+x.saturating_sub(radius))*3+c;let r=(y*w+(x+radius).min(w-1))*3+c;
                    let u=(y.saturating_sub(radius)*w+x)*3+c;let d=((y+radius).min(h-1)*w+x)*3+c;
                    let blur=(av+a[l] as f32+a[r] as f32+a[u] as f32+a[d] as f32)*0.2;av+(blur-av)*t},
                9=>a[displaced+c] as f32,_=>av};
            out[at+c]=v.round().clamp(0.,255.) as u8;
        }
    }}
}
impl Graph{
    pub fn new()->Self{Self{enabled:false,selected:0,output:4,nodes:[Node::new();4],effective:[0.;4],
        buffers:std::array::from_fn(|_|vec![]),previous:vec![],frame:vec![],black:vec![],size:(0,0)}}
    pub fn toggle(&mut self){self.enabled=!self.enabled;self.clear();}
    pub fn clear(&mut self){self.previous.fill(0);}
    pub fn render<'a>(&'a mut self,a:&'a[u8],b:Option<&'a[u8]>,mix:&'a[u8],w:u32,h:u32,mods:&[f32;18],advance:bool)->&'a[u8]{
        if !self.enabled{return mix}
        let len=w as usize*h as usize*3;
        if w==0||h==0||a.len()!=len||mix.len()!=len{return mix}
        if self.size!=(w,h)||self.frame.len()!=len{
            self.size=(w,h);self.previous=vec![0;len];self.black=vec![0;len];self.frame.resize(len,0);
            for b in &mut self.buffers{b.resize(len,0);}
        }
        let b=b.filter(|v|v.len()==len).unwrap_or(&self.black);
        for i in 0..4{
            let n=self.nodes[i];let (before,after)=self.buffers.split_at_mut(i);
            let x=source(n.a.min(i+3),a,b,mix,&self.previous,before);
            let y=source(n.b.min(i+3),a,b,mix,&self.previous,before);
            let t=(n.amount+n.depth*mods.get(n.modulation).copied().unwrap_or(0.)).clamp(0.,1.);
            self.effective[i]=t;process(x,y,&mut after[0],w as usize,h as usize,n.op,t);
        }
        self.frame.copy_from_slice(source(self.output.min(7),a,b,mix,&self.previous,&self.buffers));
        if advance{self.previous.copy_from_slice(&self.frame);}
        &self.frame
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn chain_and_history(){
        let a=[0u8,64,255];let b=[10u8,20,30];let mut g=Graph::new();let mods=[0.;18];
        assert_eq!(g.render(&a,Some(&b),&b,1,1,&mods,true),&b);
        g.toggle();g.nodes[0].a=0;g.nodes[0].op=1;g.nodes[0].amount=1.;
        assert_eq!(g.render(&a,Some(&b),&b,1,1,&mods,true),&[255,191,0]);
        g.nodes[1].a=4;g.nodes[1].op=1;g.nodes[1].amount=1.;g.output=5;
        assert_eq!(g.render(&a,Some(&b),&b,1,1,&mods,true),&a);
        g.output=3;assert_eq!(g.render(&a,None,&b,1,1,&mods,false),&a);
        g.clear();assert_eq!(g.render(&a,None,&b,1,1,&mods,false),&[0;3]);
    }
    #[test]fn raw_b_and_modulation(){
        let a=[0u8,0,0];let b=[200u8,100,50];let mut g=Graph::new();let mut mods=[0.;18];mods[6]=1.;
        g.toggle();g.nodes[0].a=0;g.nodes[0].b=1;g.nodes[0].op=4;g.nodes[0].amount=0.;g.nodes[0].modulation=6;g.nodes[0].depth=1.;
        assert_eq!(g.render(&a,Some(&b),&a,1,1,&mods,true),&b);
        assert_eq!(g.render(&a,None,&a,1,1,&mods,true),&a);
    }
}
