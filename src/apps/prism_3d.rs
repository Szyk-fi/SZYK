//! Prism 3D is a graphics diagnostic utility. The Slint host renders its
//! real 3D GPU shader (examples/slint_common/gpu_lab.rs). This small app
//! remains usable in legacy/offline builds and never starts a DSP processor.
use crate::app::{App,Input};
use crate::display::{FrameBuffer,WIDTH,HEIGHT};
use crate::spleen_fonts::{SPLEEN_16X32,SPLEEN_6X12};
use embedded_graphics::prelude::*;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::primitives::{Rectangle,PrimitiveStyle};
use embedded_graphics::text::Text;
use embedded_graphics::mono_font::MonoTextStyle;
pub struct Prism3d { selected:usize }
impl App for Prism3d {
    fn tick(&mut self,input:&Input) {
        self.selected=(self.selected as i32+input.navigation_steps).clamp(0,3) as usize;
    }
    fn slint_selected(&self)->usize {self.selected}
    fn slint_rows(&self)->Vec<(String,String,bool)> {
        vec![
            ("Renderer".into(),"WGPU GPU compute".into(),false),
            ("Target".into(),"RK3588S2 / G610".into(),false),
            ("Native panel".into(),"1920 x 1080".into(),false),
            ("Benchmark".into(),"Open native Slint host".into(),false),
        ]
    }
    fn draw(&mut self,fb:&mut FrameBuffer) {
        Rectangle::new(Point::new(0,0),Size::new(WIDTH as u32,HEIGHT as u32))
            .into_styled(PrimitiveStyle::with_fill(Rgb565::new(1,3,5))).draw(fb).ok();
        Text::new("PRISM 3D",Point::new(16,40),MonoTextStyle::new(&SPLEEN_16X32,Rgb565::new(12,59,30))).draw(fb).ok();
        for (i,(a,b,_)) in self.slint_rows().iter().enumerate() {
            let ink=if i==self.selected{Rgb565::new(31,50,5)}else{Rgb565::new(22,45,24)};
            Text::new(&format!("{a}: {b}"),Point::new(16,72+i as i32*24),MonoTextStyle::new(&SPLEEN_6X12,ink)).draw(fb).ok();
        }
    }
}
pub fn create(_ctx:&crate::app::AppContext,_id:&str)->Box<dyn App> {Box::new(Prism3d{selected:0})}
