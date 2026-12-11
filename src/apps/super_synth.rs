//! SUPER SYNTH: a four-part performance controller for the real installed
//! ROVE instruments. Each part is a separate NoteBus source, so no synth DSP
//! is copied, and note routing remains visible to Patch. All control work is
//! on the UI thread; the actual instruments render on their own audio threads.
use crate::app::{App, AppContext, Input, RowShape};
use crate::apps::pedalboard::canvas::Canvas;
use crate::audio_bus::AudioBus;
use crate::display::FrameBuffer;
use crate::mixer_bus::MixerBus;
use crate::note_bus::{NoteBus, NoteOut, NONE};
use crate::ui_kit::{self, Face};
use crate::ui_kit::pan::{Panel, WideSpec};
use embedded_graphics::{prelude::*, pixelcolor::Rgb565, mono_font::MonoTextStyle, text::Text};
use std::sync::Arc;

const N: usize = 4;
const NAMES: [&str; N] = ["Super Synth A", "Super Synth B", "Super Synth C", "Super Synth D"];
const COLORS: [u32; N] = [0x62E8CE, 0x9FA8FF, 0xFFB36B, 0xEA92CE];
const INK: u32 = 0xF0F1EE;
const DIM: u32 = 0x858E96;
const LINE: u32 = 0x263039;
const TILE: u32 = 0x11161A;
const PANELS: [Panel; 4] = [
    Panel { name: "LAYERS", width: 704 }, Panel { name: "TONE", width: 704 },
    Panel { name: "MIX", width: 704 }, Panel { name: "PLAY", width: 704 },
];
static SPEC: WideSpec = WideSpec { panels: &PANELS, gap: 16, margin: 48 };

struct Part {
    out: NoteOut,
    target: usize,
    held: [u8; 128],
    enabled: bool,
    transpose: i32,
    low: u8,
    high: u8,
}
impl Part {
    fn new(out: NoteOut) -> Self {
        Self { out, target: NONE, held: [0; 128], enabled: true, transpose: 0, low: 0, high: 127 }
    }
    fn release(&mut self) {
        self.out.all_off();
        self.held = [0; 128];
    }
    fn sync(&mut self, keys: &[u8; 128]) {
        let route = self.out.route();
        if self.target != route {
            self.release();
            self.target = route;
        }
        let mut next = [0u8; 128];
        if self.enabled && self.out.external() {
            for (n, v) in keys.iter().copied().enumerate() {
                let p = n as i32 + self.transpose;
                if v > 0 && n >= self.low as usize && n <= self.high as usize && (0..128).contains(&p) {
                    next[p as usize] = next[p as usize].max(v);
                }
            }
        }
        for n in 0..128 {
            if self.held[n] > 0 && next[n] == 0 { self.out.note_off(n as u8); }
            if self.held[n] == 0 && next[n] > 0 { self.out.note_on(n as u8, next[n]); }
        }
        self.held = next;
    }
}
impl Drop for Part { fn drop(&mut self) { self.release(); } }

struct SuperSynth {
    notes: Arc<NoteBus>,
    mixer: Option<Arc<MixerBus>>,
    audio: Option<Arc<AudioBus>>,
    parts: [Part; N],
    selected: usize,
    tone_page: usize,
    octave: i32,
    page: usize,
    focus: Option<usize>,
    hop: i32,
    down: bool,
    initialized: bool,
    touch_note: Option<u8>,
    keys: [u8; 128],
    input_keys: [u8; 128],
}
impl SuperSynth {
    fn new(notes: Arc<NoteBus>, mixer: Option<Arc<MixerBus>>, audio: Option<Arc<AudioBus>>) -> Self {
        let parts = std::array::from_fn(|i| Part::new(notes.register_source_routed(NAMES[i], NONE)));
        Self { notes, mixer, audio, parts, selected: 0, tone_page: 0, octave: 0, page: 0,
            focus: None, hop: 0, down: false, initialized: false, touch_note: None, keys: [0;128], input_keys: [0;128] }
    }
    fn name(&self, i: usize) -> String {
        let r = self.parts[i].out.route();
        self.notes.instruments().into_iter().find(|(slot,_,_)| *slot == r)
            .map(|(_,n,_)| n).unwrap_or_else(|| "EMPTY".into())
    }
    fn select(&mut self, i: usize) { self.selected = i; self.tone_page = 0; }
    fn step_engine(&mut self, i: usize, delta: i32) {
        let old = self.parts[i].out.route();
        let route = self.notes.step_route(old, delta, "super_synth", false);
        self.parts[i].out.set_route(route);
        self.select(i);
    }
    fn choose_defaults(&mut self) {
        if self.initialized { return; }
        self.initialized = true;
        if self.parts.iter().any(|p| p.out.external()) { return; }
        if let Some((slot,_,_)) = self.notes.instruments().into_iter().find(|(_,n,_)| n == "Plaits") {
            self.parts[0].out.set_route(slot);
        }
    }
    fn settings(&self) -> Vec<crate::app::Setting> {
        self.notes.instrument_settings(self.parts[self.selected].out.route())
    }
    fn level(&self, i: usize) -> Option<Arc<crate::util::AtomicF32>> {
        let m = self.mixer.as_ref()?;
        let name = self.name(i);
        if name == "EMPTY" { return None; }
        let idx = m.names().iter().position(|n| n == &name)?;
        m.level(idx)
    }
    fn gain(&mut self, i: usize, delta: f32) {
        if let Some(v) = self.level(i) { v.set((v.get() + delta).clamp(0.0, 1.0)); }
    }
    fn release(&mut self) {
        self.keys = [0;128]; self.input_keys = [0;128]; self.touch_note = None;
        for p in &mut self.parts { p.release(); }
    }
    fn send(&mut self) {
        self.keys = self.input_keys;
        if let Some(n) = self.touch_note { self.keys[n as usize] = self.keys[n as usize].max(100); }
        let available = self.notes.instruments();
        for p in &mut self.parts {
            if p.out.external() && !available.iter().any(|(slot,_,_)| *slot == p.out.route()) { p.out.set_route(NONE); }
            p.sync(&self.keys);
        }
    }
    fn tone_edit(&mut self, row: usize, delta: i32) {
        let slot = self.parts[self.selected].out.route();
        let idx = self.tone_page * 4 + row;
        if delta != 0 && idx < self.settings().len() {
            self.notes.adjust_instrument_setting(slot, idx, delta.clamp(-32,32));
        }
    }
    fn tone_step(&mut self, delta: i32) {
        let pages = self.settings().len().div_ceil(4).max(1);
        self.tone_page = (self.tone_page as i32 + delta).clamp(0, pages as i32 - 1) as usize;
    }
    fn paint(&mut self, offset: i32, w: i32, h: i32) -> Vec<u8> {
        let mut c = Canvas::new(w.max(1) as usize, h.max(1) as usize);
        c.fill(0x000000);
        for p in 0..4 {
            let x = SPEC.origin(p) - offset;
            if x + 704 <= 0 || x >= w { continue; }
            let a = COLORS[self.selected];
            c.rect(x+8, 52, 688, 1, LINE);
            let name = self.name(self.selected);
            label(&mut c, &format!("0{}  /  {}", p+1, PANELS[p].name), x+16, 75, Face::M14, DIM, -1);
            label(&mut c, &format!("{}  /  {}", (b'A'+self.selected as u8) as char, name), x+688, 75, Face::M14, a, 1);
            match p {
                0 => {
                    for i in 0..N {
                        let y = 91 + i as i32 * 67;
                        let col = COLORS[i];
                        tile(&mut c,x+16,y,48,59,&format!("{}",(b'A'+i as u8) as char),if self.selected==i {col} else {DIM});
                        tile(&mut c,x+70,y,48,59,"-",DIM);
                        tile(&mut c,x+124,y,352,59,&self.name(i),col);
                        tile(&mut c,x+482,y,48,59,"+",DIM);
                        tile(&mut c,x+536,y,72,59,if self.parts[i].enabled {"ON"} else {"OFF"},if self.parts[i].enabled {col} else {DIM});
                        tile(&mut c,x+614,y,74,59,"TONE",INK);
                    }
                }
                1 => {
                    let settings = self.settings();
                    let shapes = self.notes.instrument_shapes(self.parts[self.selected].out.route());
                    let pages = settings.len().div_ceil(4).max(1);
                    self.tone_page = self.tone_page.min(pages-1);
                    tile(&mut c,x+16,86,52,48,"<",DIM);
                    tile(&mut c,x+636,86,52,48,">",DIM);
                    label(&mut c,&format!("PARAMETERS  {} / {}",self.tone_page+1,pages),x+352,114,Face::M14,INK,0);
                    if settings.is_empty() { label(&mut c,"SELECT AN INSTRUMENT OR WAIT FOR ITS CONTROLS",x+352,190,Face::M14,DIM,0); }
                    for row in 0..4 {
                        let idx = self.tone_page*4+row;
                        let Some(s) = settings.get(idx) else { continue };
                        let y = 140 + row as i32*56;
                        let shape = shapes.get(idx).copied().unwrap_or(RowShape::Plain);
                        c.rect(x+16,y,672,50,TILE);
                        let (_,frac,_) = shape.parts();
                        if frac >= 0.0 { c.rect(x+70,y+45,(558.0*frac.clamp(0.0,1.0)) as i32,3,a); }
                        label(&mut c,&s.label,x+76,y+29,Face::M14,INK,-1);
                        label(&mut c,&s.value,x+626,y+29,Face::M14,a,1);
                        if !matches!(shape,RowShape::Readout|RowShape::Group) {
                            tile(&mut c,x+16,y,48,50,"-",DIM);
                            tile(&mut c,x+640,y,48,50,"+",a);
                        }
                    }
                }
                2 => {
                    for i in 0..N {
                        let xx = x+16+i as i32*170;
                        let col = COLORS[i];
                        let level = self.level(i).map(|v|v.get());
                        c.rect(xx,92,162,265,TILE);
                        label(&mut c,&format!("LAYER {}",(b'A'+i as u8) as char),xx+81,115,Face::M14,col,0);
                        label(&mut c,&self.name(i),xx+81,139,Face::C16,INK,0);
                        if let Some(v) = level {
                            let f = v.clamp(0.0,1.0);
                            c.rect(xx+56,157,50,130,LINE);
                            let ht = (130.0*f) as i32;
                            c.rect(xx+56,287-ht,50,ht,col);
                            label(&mut c,&format!("{:.0}%",v*100.0),xx+81,307,Face::M14,INK,0);
                            tile(&mut c,xx+4,310,75,47,"-",DIM);
                            tile(&mut c,xx+83,310,75,47,"+",col);
                        } else { label(&mut c,"NO MIXER STRIP",xx+81,220,Face::M14,DIM,0); }
                    }
                }
                _ => {
                    let part = &self.parts[self.selected];
                    let items = [("TRANSPOSE",format!("{:+} st",part.transpose)),("LOW KEY",format!("{}",part.low)),("HIGH KEY",format!("{}",part.high)),("PAD OCTAVE",format!("{:+}",self.octave))];
                    for (i,(k,v)) in items.iter().enumerate() {
                        let xx = x+16+i as i32*170;
                        c.rect(xx,90,162,100,TILE);
                        label(&mut c,k,xx+81,111,Face::M14,DIM,0);
                        label(&mut c,v,xx+81,136,Face::C24,a,0);
                        tile(&mut c,xx+4,142,75,48,"-",DIM);
                        tile(&mut c,xx+83,142,75,48,"+",a);
                    }
                    for k in 0..12usize {
                        let xx = x+16+k as i32*56;
                        let n = (60+self.octave*12+k as i32).clamp(0,127) as usize;
                        let held = self.keys[n] > 0;
                        c.rect(xx,205,54,151,if held {a} else {TILE});
                        label(&mut c,KEYS[k],xx+27,343,Face::M14,if held {0x000000} else {INK},0);
                    }
                }
            }
        }
        // Fixed header: real scoped audio from the selected engine, not a decorative waveform.
        c.rect(0,0,w,48,0x000000);
        label(&mut c,"SUPER SYNTH",16,33,Face::C24,INK,-1);
        let x0=220; let x1=(w-145).max(x0+1);
        if let Some(audio)=&self.audio {
            let name=self.name(self.selected);
            if name!="EMPTY" {
                let tap=audio.scope(&name);
                tap.arm();
                let head=tap.head();
                let count=head.min(96);
                if count>0 {
                    for i in 0..count {
                        let (lo,hi)=tap.bin(head.wrapping_sub(count).wrapping_add(i));
                        let x=x0 as f32+(x1-x0) as f32*i as f32/96.0;
                        if lo.is_finite() && hi.is_finite() {
                            c.line(x,24.0-hi.clamp(-1.,1.)*18.0,x,24.0-lo.clamp(-1.,1.)*18.0,1.0,COLORS[self.selected]);
                        }
                    }
                }
            }
        }
        label(&mut c,&format!("{} / 4 PARTS",self.parts.iter().filter(|p|p.enabled && p.out.external()).count()),w-16,32,Face::M14,DIM,1);
        c.px
    }
    fn touch(&mut self, x: f32, y: f32, view: f32) -> bool {
        if x < 0.0 || y < 0.0 { self.down=false; self.touch_note=None; self.send(); return true; }
        let cx=x+view;
        if cx<0.0 { return false; }
        let p=(cx/720.0) as usize;
        if p>=4 { return false; }
        let xx=cx-p as f32*720.0;
        if !(16.0..688.0).contains(&xx) { return false; }
        if p==3 && (205.0..356.0).contains(&y) {
            let k=((xx-16.0)/56.0) as i32;
            self.touch_note=Some((60+self.octave*12+k).clamp(0,127) as u8);
            self.down=true; self.send(); return true;
        }
        if self.down { return true; }
        match p {
            0 if (91.0..359.0).contains(&y) => {
                let i=((y-91.0)/67.0) as usize;
                if i>=N {return false;}
                self.select(i);
                if (70.0..118.0).contains(&xx) { self.step_engine(i,-1); }
                else if (482.0..530.0).contains(&xx) { self.step_engine(i,1); }
                else if (536.0..608.0).contains(&xx) { self.parts[i].enabled=!self.parts[i].enabled; }
                else if (614.0..688.0).contains(&xx) { self.focus=Some(1); }
            }
            1 if (86.0..134.0).contains(&y) => {
                if xx<68.0 {self.tone_step(-1);} else if xx>=636.0 {self.tone_step(1);} else {return false;}
            }
            1 if (140.0..364.0).contains(&y) => {
                let row=((y-140.0)/56.0) as usize;
                if xx<64.0 {self.tone_edit(row,-1);} else if xx>=640.0 {self.tone_edit(row,1);} else {return false;}
            }
            2 if (310.0..358.0).contains(&y) => {
                let i=((xx-16.0)/170.0) as usize;
                if i>=N {return false;}
                self.gain(i,if (xx-16.0)%170.0 < 81.0 {-0.05} else {0.05});
            }
            3 if (142.0..190.0).contains(&y) => {
                let i=((xx-16.0)/170.0) as usize;
                let d=if (xx-16.0)%170.0 < 81.0 {-1} else {1};
                let a=&mut self.parts[self.selected];
                match i {
                    0=>a.transpose=(a.transpose+d).clamp(-24,24),
                    1=>a.low=(a.low as i32+d).clamp(0,a.high as i32) as u8,
                    2=>a.high=(a.high as i32+d).clamp(a.low as i32,127) as u8,
                    3=>self.octave=(self.octave+d).clamp(-3,3),
                    _=>return false,
                }
            }
            _=>return false,
        }
        self.down=true; self.send(); true
    }
}
const KEYS: [&str;12]=["C","C#","D","D#","E","F","F#","G","G#","A","A#","B"];
fn label(c:&mut Canvas,s:&str,x:i32,y:i32,f:Face,col:u32,align:i8) {
    // Limit long instrument/parameter labels so they cannot overwrite neighbours.
    let s:String=s.chars().take(36).collect();
    ui_kit::text(c,&s,x,y,f,col,align,0.0);
}
fn tile(c:&mut Canvas,x:i32,y:i32,w:i32,h:i32,s:&str,col:u32) {
    c.rect(x,y,w,h,TILE); c.rect(x,y+h-1,w,1,LINE);
    label(c,s,x+w/2,y+h/2+5,Face::M14,col,0);
}
impl App for SuperSynth {
    fn on_enter(&mut self) { self.choose_defaults(); }
    fn on_exit(&mut self) { self.release(); self.down=false; }
    fn silence(&mut self) { self.release(); self.down=false; }
    fn play_surface(&self)->bool {true}
    fn wants_fullscreen(&self)->bool {true}
    fn wide(&self)->Option<&'static WideSpec> {Some(&SPEC)}
    fn paint_window(&mut self, view_x:i32,w:i32,h:i32)->Vec<u8> {
        self.page=(((view_x+48) as f32/720.0).round() as i32).clamp(0,3) as usize;
        self.paint(view_x,w,h)
    }
    fn slint_pointer_wide(&mut self,x:f32,y:f32,view_x:f32)->bool {self.touch(x,y,view_x)}
    fn focus_panel(&mut self)->Option<usize>{self.focus.take()}
    fn take_panel_hop(&mut self)->i32{std::mem::take(&mut self.hop)}
    fn slint_rows(&self)->Vec<(String,String,bool)> {
        let mut rows=Vec::new();
        for i in 0..N {
            rows.push((format!("Plays {}",(b'A'+i as u8) as char),self.name(i),false));
            for setting in self.notes.instrument_settings(self.parts[i].out.route()) {
                rows.push((format!("  {}",setting.label),setting.value,false));
            }
        }
        rows
    }
    fn hint(&self)->String {"PADS PLAY / SLIDE TO EDIT / HOME RELEASES NOTES".into()}
    fn tick(&mut self,input:&Input) {
        self.input_keys=input.midi_keys.0;
        for i in 0..16 {
            if input.grid[i] {
                let n=(48+self.octave*12+((3-i/4)*4+i%4) as i32).clamp(0,127) as usize;
                let v=(35.0+92.0*input.pad_pressure[i].clamp(0.0,1.0)).round() as u8;
                self.input_keys[n]=self.input_keys[n].max(v);
            }
        }
        let d=input.navigation_steps+input.knob1;
        if d!=0 {self.select((self.selected as i32+d).rem_euclid(N as i32) as usize);}
        if input.nav_x!=0 { self.hop=input.nav_x.signum(); }
        let edit=input.knob2-input.nav_x;
        if edit!=0 {
            match self.page {0=>self.step_engine(self.selected,edit.signum()),1=>self.tone_edit(0,edit),
                2=>self.gain(self.selected,edit as f32*0.02),_=>self.octave=(self.octave+edit).clamp(-3,3)}
        }
        if input.knob1_press {self.parts[self.selected].enabled=!self.parts[self.selected].enabled;}
        self.send();
    }
    fn draw(&mut self,fb:&mut FrameBuffer) {
        let _=fb.clear(Rgb565::BLACK);
        let title=MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_16X32,Rgb565::WHITE);
        let small=MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_8X16,Rgb565::WHITE);
        let _=Text::new("SUPER SYNTH",Point::new(16,35),title).draw(fb);
        for i in 0..N {
            let line=format!("{} {}   {}  {:+} st",if self.selected==i {">"} else {" "},self.name(i),if self.parts[i].enabled {"ON"}else{"OFF"},self.parts[i].transpose);
            let _=Text::new(&line,Point::new(16,85+i as i32*48),small).draw(fb);
        }
        let _=Text::new("Pads play / select part / turn to pick engine",Point::new(16,325),small).draw(fb);
    }
}
pub fn create(ctx:&crate::app::AppContext,_id:&str)->Box<dyn App> {
    Box::new(SuperSynth::new(ctx.try_get::<NoteBus>().unwrap_or_else(||Arc::new(NoteBus::new())),ctx.try_get(),ctx.try_get()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn four_parts_route_to_real_inboxes_and_release_on_exit() {
        let bus=Arc::new(NoteBus::new());
        let a=bus.declare_instrument("a","A").unwrap();
        let b=bus.declare_instrument("b","B").unwrap();
        let mut app=SuperSynth::new(bus.clone(),None,None);
        app.parts[0].out.set_route(a);
        app.parts[1].out.set_route(b);
        app.parts[1].transpose=12;
        app.input_keys[60]=100;
        app.send();
        let mut va=crate::note_bus::NoteView::default();
        let mut vb=crate::note_bus::NoteView::default();
        bus.inbox(a).unwrap().poll(&mut va);
        bus.inbox(b).unwrap().poll(&mut vb);
        assert_eq!(va.keys[60],100);
        assert_eq!(vb.keys[72],100);
        app.parts[1].enabled=false;
        app.send();
        assert!(!bus.inbox(b).unwrap().any_held());
        app.on_exit();
        assert!(!bus.inbox(a).unwrap().any_held());
    }
    #[test]
    fn changing_route_releases_old_instrument_while_held() {
        let bus=Arc::new(NoteBus::new());
        let a=bus.declare_instrument("a","A").unwrap();
        let b=bus.declare_instrument("b","B").unwrap();
        let mut app=SuperSynth::new(bus.clone(),None,None);
        app.parts[0].out.set_route(a);
        app.input_keys[60]=100; app.send();
        app.parts[0].out.set_route(b); app.send();
        assert!(!bus.inbox(a).unwrap().any_held());
        assert!(bus.inbox(b).unwrap().any_held());
        app.silence(); assert!(!bus.inbox(b).unwrap().any_held());
    }
    #[test]
    fn native_canvas_returns_rgba_for_every_panel() {
        let mut app=SuperSynth::new(Arc::new(NoteBus::new()),None,None);
        for p in 0..4 {assert_eq!(app.paint_window(p*720-48,800,432).len(),800*432*4);}
    }
}
