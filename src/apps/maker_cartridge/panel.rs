//! Declarative performance panels. A layout can rearrange existing controls,
//! never invent an action, execute source code, or hide a required control.
use crate::{app::ScreenExtra,display::{FrameBuffer,WIDTH,HEIGHT}};
use embedded_graphics::{mono_font::MonoTextStyle,pixelcolor::{Rgb565,RgbColor},prelude::*,primitives::{PrimitiveStyle,Rectangle},text::Text};
use serde::{Deserialize,Serialize};

#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Control { Source, Amount, Mix, Transport, Plays, Bpm, Gate, Level, Stop, Pitch, Velocity, Stage, Bypass }
impl Control {
    pub fn key(self)->&'static str { match self {Self::Source=>"source",Self::Amount=>"amount",Self::Mix=>"mix",Self::Transport=>"transport",Self::Plays=>"plays",Self::Bpm=>"bpm",Self::Gate=>"gate",Self::Level=>"level",Self::Stop=>"stop",Self::Pitch=>"pitch",Self::Velocity=>"velocity",Self::Stage=>"stage",Self::Bypass=>"bypass"} }
}
#[derive(Debug,Clone,Copy,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Layout { Cards, Strips }
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiDesign { pub layout:Layout,pub accent:[u8;3],pub controls:Vec<Control>, #[serde(default)] pub page_size:Option<usize> }
impl UiDesign {
    pub fn allowed(category:&str)->Result<&'static [Control],String> {
        use Control::*;
        match category {"effect"=>Ok(&[Source,Amount,Mix]),"effect_chain"=>Ok(&[Source,Stage,Amount,Mix,Bypass,Level]),"sequencer"=>Ok(&[Transport,Plays,Bpm,Gate,Pitch,Velocity]),"sampler"=>Ok(&[Level,Stop]),_=>Err("Custom performance layout is available for effects, sequencers and samplers".into())}
    }
    pub fn example(category:&str)->Result<Self,String>{
        Ok(Self{layout:Layout::Cards,accent:[95,224,190],controls:Self::allowed(category)?.to_vec(),page_size:Some(2)})
    }
    pub fn validate(&self,category:&str)->Result<(),String>{
        let allowed=Self::allowed(category)?;
        // Old four-control sequencer designs remain readable. New designs include
        // both pitch and velocity so every editing operation has a visible binding.
        let required=if category=="sequencer"&&self.controls.len()==4{&allowed[..4]}else{allowed};
        if self.controls.len()!=required.len()||required.iter().any(|c|self.controls.iter().filter(|v|*v==c).count()!=1){
            return Err("Each required control must appear exactly once; unknown or duplicate bindings are forbidden".into());
        }
        if self.page_size.is_some_and(|n| !(1..=4).contains(&n)){return Err("Page size must be 1–4 controls".into());}
        let [r,g,b]=self.accent;
        if r.max(g).max(b)<100{return Err("Accent must be visible against black".into());}
        Ok(())
    }
    pub fn page_size(&self)->usize{self.page_size.unwrap_or(self.controls.len()).clamp(1,4)}
    pub fn page_count(&self)->usize{self.controls.len().div_ceil(self.page_size()).max(1)}
    pub fn parse(category:&str,text:&str)->Result<Self,String>{
        if text.len()>4096{return Err("Layout exceeds 4 KiB".into());}
        let ui:Self=serde_json::from_str(text).map_err(|e|e.to_string())?;
        ui.validate(category)?;Ok(ui)
    }
    pub fn schema(category:&str)->Result<serde_json::Value,String>{
        let allowed=Self::allowed(category)?;
        Ok(serde_json::json!({"type":"object","additionalProperties":false,
          "properties":{"page_size":{"type":"integer","minimum":1,"maximum":4},"layout":{"type":"string","enum":["cards","strips"]},"accent":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":0,"maximum":255}},
          "controls":{"type":"array","minItems":allowed.len(),"maxItems":allowed.len(),"uniqueItems":true,"items":{"type":"string","enum":allowed.iter().map(|c|c.key()).collect::<Vec<_>>()}}},
          "required":["layout","accent","controls","page_size"]}))
    }
}
pub struct Value { pub id:Control,pub label:&'static str,pub value:String,pub norm:Option<f32> }
pub struct Pad { pub label:String,pub active:bool,pub held:bool }
#[derive(Debug,Clone,Copy,PartialEq)]
pub enum Edit { Step(Control,i32),Set(Control,f32),Press(Control),Pad(usize) }
#[derive(Clone,Copy)]
struct Bounds {x:i32,y:i32,w:i32,h:i32}
impl Bounds {
    fn contains(self,x:f32,y:f32)->bool{x>=self.x as f32&&x<(self.x+self.w)as f32&&y>=self.y as f32&&y<(self.y+self.h)as f32}
    fn norm(self,x:f32)->f32{((x-self.x as f32-8.)/(self.w as f32-16.)).clamp(0.,1.)}
    fn rect(self)->Rectangle{Rectangle::new(Point::new(self.x,self.y),Size::new(self.w as u32,self.h as u32))}
}
pub struct Panel { pub design:UiDesign, capture:Option<Control>, touching:bool,page:usize,paging:bool,fb:Option<FrameBuffer> }
impl Panel {
    pub fn new(design:UiDesign)->Self{Self{design,capture:None,touching:false,page:0,paging:false,fb:None}}
    pub fn set_page(&mut self,page:usize){self.page=page.min(self.design.page_count()-1);self.capture=None;}
    pub fn page(&self)->usize{self.page}
    pub fn shows(&self,id:Control)->bool{self.visible().contains(&id)}
    fn visible(&self)->&[Control]{
        let start=self.page*self.design.page_size();
        let end=(start+self.design.page_size()).min(self.design.controls.len());
        &self.design.controls[start..end]
    }
    fn bounds(&self,i:usize,has_pads:bool)->Bounds{
        let n=self.visible().len().max(1) as i32;
        let area=if has_pads{116}else{252};
        match self.design.layout{
            Layout::Cards=>{let w=(616-(n-1)*8)/n;Bounds{x:12+i as i32*(w+8),y:49,w,h:area}},
            Layout::Strips=>{let h=(area-(n-1)*4)/n;Bounds{x:12,y:49+i as i32*(h+4),w:616,h}},
        }
    }
    fn pad_bounds(i:usize)->Bounds{Bounds{x:12+(i%8)as i32*77,y:179+(i/8)as i32*67,w:70,h:60}}
    fn page_bounds(i:usize,count:usize)->Bounds{
        let start=616*i as i32/count.max(1) as i32;let end=616*(i+1)as i32/count.max(1)as i32;
        Bounds{x:12+start,y:314,w:end-start,h:20}
    }
    fn page_at(&self,x:f32)->usize{
        (((x-12.)/616.).clamp(0.,0.999999)*self.design.page_count()as f32)as usize
    }
    pub fn touch(&mut self,values:&[Value],has_pads:bool,x:f32,y:f32)->Option<Edit>{
        if !x.is_finite()||!y.is_finite()||x<0.||y<0.{self.touching=false;self.capture=None;self.paging=false;return None;}
        if self.touching {
            if self.paging{self.set_page(self.page_at(x));return None;}
            let id=self.capture?;
            let i=self.visible().iter().position(|v|*v==id)?;
            return Some(Edit::Set(id,self.bounds(i,has_pads).norm(x)));
        }
        self.touching=true;
        if self.design.page_count()>1&&(314.0..334.0).contains(&y)&&(12.0..628.0).contains(&x){self.paging=true;self.set_page(self.page_at(x));return None;}
        for (i,id) in self.visible().iter().copied().enumerate(){
            let b=self.bounds(i,has_pads);
            if !b.contains(x,y){continue;}
            let v=values.iter().find(|v|v.id==id)?;
            if v.norm.is_some(){self.capture=Some(id);return Some(Edit::Set(id,b.norm(x)));}
            return Some(match id {Control::Transport|Control::Stop|Control::Bypass=>Edit::Press(id),_=>Edit::Step(id,if x<(b.x+b.w/2)as f32{-1}else{1})});
        }
        if has_pads{for i in 0..16{if Self::pad_bounds(i).contains(x,y){return Some(Edit::Pad(i));}}}
        None
    }
    pub fn draw(&self,fb:&mut FrameBuffer,title:&str,subtitle:&str,values:&[Value],pads:&[Pad]){
        fb.clear(Rgb565::BLACK).ok();
        let [r,g,b]=self.design.accent;
        let accent=Rgb565::new(r>>3,g>>2,b>>3);
        let muted=Rgb565::new(15,30,16);
        let bg=Rgb565::new(2,5,4);
        let font=&crate::spleen_fonts::SPLEEN_8X16;
        let label=|fb:&mut FrameBuffer,s:&str,x:i32,y:i32,color:Rgb565,limit:usize|{let s:String=s.chars().take(limit).collect();Text::new(&s,Point::new(x,y),MonoTextStyle::new(font,color)).draw(fb).ok();};
        Text::new(title,Point::new(12,27),MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_12X24,accent)).draw(fb).ok();
        for (i,id) in self.visible().iter().enumerate(){
            let Some(v)=values.iter().find(|v|v.id==*id)else{continue;};
            let b=self.bounds(i,!pads.is_empty());
            b.rect().into_styled(PrimitiveStyle::with_fill(bg)).draw(fb).ok();
            let limit=((b.w-16)/8).max(1)as usize;
            label(fb,v.label,b.x+8,b.y+16,muted,limit);
            if b.h<45 {
                let x=b.x+b.w/2;
                label(fb,&v.value,x,b.y+16,accent,((b.w/2-8)/8)as usize);
            } else {
                label(fb,&v.value,b.x+8,b.y+36,accent,limit);
            }
            if let Some(n)=v.norm{
                let track=Bounds{x:b.x+8,y:b.y+b.h-7,w:b.w-16,h:4};
                track.rect().into_styled(PrimitiveStyle::with_fill(muted)).draw(fb).ok();
                let w=(track.w as f32*n.clamp(0.,1.))as u32;
                if w>0{Rectangle::new(Point::new(track.x,track.y),Size::new(w,4)).into_styled(PrimitiveStyle::with_fill(accent)).draw(fb).ok();}
            }else if matches!(id,Control::Source|Control::Plays|Control::Stage)&&b.h>=45{
                label(fb,"- / +",b.x+8,b.y+b.h-9,muted,limit);
            }
        }
        for (i,p) in pads.iter().take(16).enumerate(){
            let b=Self::pad_bounds(i);
            let fill=if p.held{accent}else if p.active{Rgb565::new(r>>5,g>>4,b_to_bits(self.design.accent[2]))}else{bg};
            b.rect().into_styled(PrimitiveStyle::with_fill(fill)).draw(fb).ok();
            label(fb,&format!("{:02}",i+1),b.x+6,b.y+17,if p.held{Rgb565::BLACK}else{muted},7);
            label(fb,&p.label,b.x+6,b.y+39,if p.held{Rgb565::BLACK}else{accent},7);
        }
        if self.design.page_count()>1{
            for i in 0..self.design.page_count(){
                let b=Self::page_bounds(i,self.design.page_count());
                b.rect().into_styled(PrimitiveStyle::with_fill(if i==self.page{accent}else{bg})).draw(fb).ok();
                label(fb,&format!("BANK {:02}",i+1),b.x+8,b.y+15,if i==self.page{Rgb565::BLACK}else{muted},((b.w-16)/8)as usize);
            }
            label(fb,subtitle,12,353,muted,76);
        }else{label(fb,subtitle,12,342,muted,76);}
    }
    pub fn screen(&mut self,title:&str,subtitle:&str,values:&[Value],pads:&[Pad])->ScreenExtra{
        // Reuse the raster buffer. Only the transfer image is rebuilt.
        let mut fb=self.fb.take().unwrap_or_else(FrameBuffer::new);
        self.draw(&mut fb,title,subtitle,values,pads);
        let mut rgba=Vec::with_capacity(WIDTH*HEIGHT*4);
        for &c in fb.buffer(){rgba.extend_from_slice(&[(c>>16)as u8,(c>>8)as u8,c as u8,255]);}
        self.fb=Some(fb);
        ScreenExtra{frame_rgba:rgba,width:WIDTH as u32,height:HEIGHT as u32}
    }
}
fn b_to_bits(b:u8)->u8{b>>5}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn rejects_missing_or_duplicate_bindings(){
        let mut d=UiDesign::example("effect").unwrap();d.controls[0]=Control::Mix;assert!(d.validate("effect").is_err());
        assert!(UiDesign::example("visualizer").is_err());
        let d=UiDesign::example("sequencer").unwrap();assert_eq!(d.page_count(),3);assert!(d.validate("sequencer").is_ok());
    }
    #[test]fn old_layouts_and_page_bounds_are_compatible(){
        let d=UiDesign::parse("effect",r#"{"layout":"cards","accent":[95,224,190],"controls":["source","amount","mix"]}"#).unwrap();assert_eq!(d.page_count(),1);
        let old=UiDesign::parse("sequencer",r#"{"layout":"cards","accent":[95,224,190],"controls":["transport","plays","bpm","gate"]}"#).unwrap();assert_eq!(old.page_count(),1);
        let mut d=UiDesign::example("effect").unwrap();d.page_size=Some(0);assert!(d.validate("effect").is_err());d.page_size=Some(1);let mut p=Panel::new(d);
        p.touch(&[],false,620.,320.);assert_eq!(p.page(),2);p.touch(&[],false,15.,320.);assert_eq!(p.page(),0);p.touch(&[],false,-1.,-1.);
        assert_eq!(p.visible(),&[Control::Source]);
    }
    #[test]fn controls_are_reordered_without_changing_their_binding(){
        let mut d=UiDesign::example("effect").unwrap();d.controls.swap(0,2);d.validate("effect").unwrap();
        let mut p=Panel::new(d);
        let values=[Value{id:Control::Mix,label:"Mix",value:"50%".into(),norm:Some(0.5)}];
        assert!(matches!(p.touch(&values,false,100.,100.),Some(Edit::Set(Control::Mix,_))));
        assert!(matches!(p.touch(&values,false,600.,100.),Some(Edit::Set(Control::Mix,1.))));
        p.touch(&values,false,-1.,-1.);
    }
}
