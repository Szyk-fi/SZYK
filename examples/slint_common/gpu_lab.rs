//! Prism 3D uses the exact WGPU device and queue already owned by Slint.
//! GPU texture stays on the GPU. No readback and no fake FPS estimate.
use super::LiveHomeScreen;
use portamax_sim::target_profile::TargetProfile;
use slint::{ComponentHandle,GraphicsAPI,RenderingState};
use slint::wgpu_30::wgpu;
use std::{collections::VecDeque,sync::mpsc,time::{Instant,Duration}};

const TIERS:[(u32,u32,u32);3]=[(960,540,48),(1280,720,72),(1920,1080,100)];
struct SceneTexture {
    _texture:wgpu::Texture, binding:wgpu::BindGroup, view:wgpu::TextureView, depth:wgpu::TextureView, width:u32,height:u32,
}
struct GpuLab {
    pipe:wgpu::RenderPipeline, uniform:wgpu::Buffer, target:TargetProfile,
    tex:Option<[SceneTexture;2]>, back:usize, pending:Option<mpsc::Receiver<f64>>,
    history:VecDeque<f64>, elapsed_frames:u64, started:Instant, last:Instant,
    last_report:Instant, scene:i32, tier:usize, active:bool,
    animation:f32, sample_clock:Instant, needs_render:bool, next_frame:Instant,
}
impl GpuLab {
    fn new(device:&wgpu::Device,target:TargetProfile)->Self {
        let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{
 label:Some("Prism raster"),source:wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(r#"struct Params { values: vec4<f32>, audio: vec4<f32>, fx: vec4<f32> };
@group(0) @binding(0) var<uniform> cfg: Params;
struct V { @builtin(position) pos: vec4<f32>, @location(0) world: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) tint: vec3<f32> };
fn rot(p:vec2<f32>,a:f32)->vec2<f32>{return vec2<f32>(cos(a)*p.x-sin(a)*p.y,sin(a)*p.x+cos(a)*p.y);}
fn wave(p:vec2<f32>,t:f32)->f32{return (0.6*sin(p.x*1.7+t)*cos(p.y*1.2-t*0.6)+0.25*sin(p.x*3.0+p.y*2.0+t*1.7))*(1.0+cfg.audio.y*cfg.fx.x*2.0)+cfg.audio.x*cfg.fx.x*0.8*sin(length(p)*4.0-t*7.0);}
@vertex fn vs(@builtin(vertex_index) vi:u32,@builtin(instance_index) inst:u32)->V {
 let t=cfg.values.x;let scene=u32(cfg.values.y);let n=u32(cfg.values.z);
 let corners=array<vec2<u32>,6>(vec2<u32>(0,0),vec2<u32>(1,0),vec2<u32>(0,1),vec2<u32>(0,1),vec2<u32>(1,0),vec2<u32>(1,1));
 let c=corners[vi%6u];let cell=vi/6u;
 let uv=vec2<f32>(vec2<u32>(cell%n,cell/n)+c)/f32(n);
 var p=vec3<f32>(0.0);var normal=vec3<f32>(0,1,0);var tint=vec3<f32>(0.1,0.6,0.9);
 var eye=vec3<f32>(4.5*cos(t*0.22),2.6,4.5*sin(t*0.22));var look=vec3<f32>(0,0,0);
 if scene==0u {
 let a=uv.x*6.283185;let b=uv.y*6.283185;let k=f32(inst);
 let r=0.85+k*0.42+cfg.audio.x*cfg.fx.x*0.25;let w=0.13+0.035*sin(a*5.0+t)+cfg.audio.y*0.13;
 p=vec3<f32>((r+w*cos(b))*cos(a),w*sin(b),(r+w*cos(b))*sin(a));
 normal=vec3<f32>(cos(b)*cos(a),sin(b),cos(b)*sin(a));
 let q=rot(p.xy,k*0.95+t*0.35);p=vec3<f32>(q,p.z);
 let qn=rot(normal.xy,k*0.95+t*0.35);normal=vec3<f32>(qn,normal.z);
 tint=mix(vec3<f32>(0.06,0.68,0.95),vec3<f32>(1.0,0.23,0.09),k*0.5);
 } else if scene==1u {
 let xz=(uv-0.5)*9.0;let h=wave(xz,t);
 p=vec3<f32>(xz.x,h,xz.y);
 normal=normalize(vec3<f32>(wave(xz-vec2<f32>(0.02,0),t)-wave(xz+vec2<f32>(0.02,0),t),0.04,wave(xz-vec2<f32>(0,0.02),t)-wave(xz+vec2<f32>(0,0.02),t)));
 tint=mix(vec3<f32>(0.03,0.15,0.55),vec3<f32>(0.95,0.12,0.55),clamp(h+0.5,0.0,1.0));
 eye=vec3<f32>(6.2,4.8,-7.5);
 } else {
 let face=vi/6u;let f=vec2<f32>(c)-0.5;let g=vec2<f32>(f32(inst%24u),f32(inst/24u))-12.0;
 let h=0.5+2.7*fract(sin(dot(g,vec2<f32>(12.9898,78.233)))*43758.5453);
 switch face {
 case 0u:{p=vec3<f32>(f.x, f.y,0.5);normal=vec3<f32>(0,0,1);}
 case 1u:{p=vec3<f32>(f.x,f.y,-0.5);normal=vec3<f32>(0,0,-1);}
 case 2u:{p=vec3<f32>(0.5,f.y,f.x);normal=vec3<f32>(1,0,0);}
 case 3u:{p=vec3<f32>(-0.5,f.y,f.x);normal=vec3<f32>(-1,0,0);}
 case 4u:{p=vec3<f32>(f.x,0.5,f.y);normal=vec3<f32>(0,1,0);}
 default:{p=vec3<f32>(f.x,-0.5,f.y);normal=vec3<f32>(0,-1,0);}
 }
 p=vec3<f32>(p.x*0.72+g.x*1.4,(p.y+0.5)*h*(1.0+cfg.audio.y*cfg.fx.x*0.7),p.z*0.72+g.y*1.4);
 tint=vec3<f32>(0.08,0.38,0.65)+vec3<f32>(0.12,0.08,0.18)*h;
 eye=vec3<f32>(5.0*sin(t*0.2),5.0,-9.0+3.0*sin(t*0.3));look=vec3<f32>(0,0.8,3);
 }
 let forward=normalize(look-eye);let right=normalize(cross(forward,vec3<f32>(0,1,0)));let up=cross(right,forward);
 let d=p-eye;let z=dot(d,forward);
 var o:V;o.pos=vec4<f32>(dot(d,right)*1.5*9.0/16.0*cfg.fx.y,dot(d,up)*1.5*cfg.fx.y,z*1.001-0.1,z);o.world=p;o.normal=normal;o.tint=tint;return o;
}
@fragment fn fs(v:V)->@location(0) vec4<f32>{
 let n=normalize(v.normal);let l=normalize(vec3<f32>(-0.6,0.9,-0.4));
 let diffuse=max(dot(n,l),0.0);let shine=pow(max(dot(n,normalize(vec3<f32>(-0.3,1.0,0.4))),0.0),24.0);
 var col=v.tint*(0.28+0.85*diffuse)+shine*vec3<f32>(0.9,0.95,1.0);
 if cfg.values.y==1.0 {let grid=abs(fract(v.world.xz*4.0+0.5)-0.5);let aa=max(fwidth(v.world.xz*4.0),vec2<f32>(0.001));let lines=1.0-smoothstep(vec2<f32>(0.025),vec2<f32>(0.025)+aa,grid);let line=max(lines.x,lines.y);col+=line*vec3<f32>(0.15,0.65,0.8);}
 if cfg.values.y==2.0 {let grid=fract(vec2<f32>(v.world.x+v.world.z,v.world.y)*5.0);let lit=step(0.25,grid.x)*step(0.35,grid.y);col+=lit*vec3<f32>(0.08,0.42,0.65)*(1.0-abs(n.y));}
 let hue=cfg.fx.z;let palette=0.55+0.45*cos(vec3<f32>(0.0,2.094,4.188)+hue*6.283+v.world.y*1.4+cfg.audio.z*2.0); col=mix(col,col*palette*1.8,0.65);col+=pow(max(0.0,1.0-abs(n.z)),3.0)*vec3<f32>(0.1,0.3,0.6)*cfg.audio.w*cfg.fx.x; col*=1.0+cfg.audio.x*cfg.fx.x*0.35;return vec4<f32>(pow(col/(1.0+col),vec3<f32>(0.4545)),1.0);
}"#)),
});
let pipe=device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{
 label:Some("Prism raster"),layout:None,
 vertex:wgpu::VertexState{module:&shader,entry_point:Some("vs"),compilation_options:Default::default(),buffers:&[]},
 primitive:Default::default(),
 depth_stencil:Some(wgpu::DepthStencilState{format:wgpu::TextureFormat::Depth32Float,depth_write_enabled:Some(true),depth_compare:Some(wgpu::CompareFunction::Less),stencil:Default::default(),bias:Default::default()}),
 multisample:Default::default(),
 fragment:Some(wgpu::FragmentState{module:&shader,entry_point:Some("fs"),compilation_options:Default::default(),targets:&[Some(wgpu::ColorTargetState{format:wgpu::TextureFormat::Rgba8Unorm,blend:None,write_mask:wgpu::ColorWrites::ALL})]}),
 multiview_mask:None,cache:None,
});
let uniform=device.create_buffer(&wgpu::BufferDescriptor{
            label:Some("Prism uniform"),size:48,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,
            mapped_at_creation:false,
        });
        let now=Instant::now();
        Self{pipe,uniform,target,tex:None,back:0,pending:None,history:VecDeque::with_capacity(120),
            elapsed_frames:0,started:now,last:now,last_report:now,scene:-1,tier:usize::MAX,active:false,
            animation:0.0,sample_clock:now,needs_render:true,next_frame:now}
    }
    fn reset_stats(&mut self){
        let now=Instant::now();self.history.clear();self.elapsed_frames=0;self.started=now;self.last_report=now;
    }
    fn make_texture(&self,device:&wgpu::Device,tier:usize)->Result<SceneTexture,String> {
        let (w,h,_)=TIERS[tier];
        self.target.rgba_bytes(w,h).ok_or("Scene exceeds BB display or texture allocation budget")?;
        if w.max(h)>device.limits().max_texture_dimension_2d {return Err("GPU texture dimension limit".into());}
        let texture=device.create_texture(&wgpu::TextureDescriptor{
            label:Some("Prism scene texture"),size:wgpu::Extent3d{width:w,height:h,depth_or_array_layers:1},
            mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,
            format:wgpu::TextureFormat::Rgba8Unorm,
            usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats:&[],
        });
        let view=texture.create_view(&Default::default());
        let layout=self.pipe.get_bind_group_layout(0);
        let binding=device.create_bind_group(&wgpu::BindGroupDescriptor{
            label:Some("Prism scene bindings"),layout:&layout,
            entries:&[
                wgpu::BindGroupEntry{binding:0,resource:self.uniform.as_entire_binding()},
            ],
        });
        let depth=device.create_texture(&wgpu::TextureDescriptor{label:Some("Prism depth"),size:wgpu::Extent3d{width:w,height:h,depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Depth32Float,usage:wgpu::TextureUsages::RENDER_ATTACHMENT,view_formats:&[]}).create_view(&Default::default());
Ok(SceneTexture{_texture:texture,binding,view,depth,width:w,height:h})
    }
    fn frame(&mut self,device:&wgpu::Device,queue:&wgpu::Queue,ui:&LiveHomeScreen) {
        if !ui.get_gpu_lab_active() {self.active=false;portamax_sim::apps::prism_3d::set_demo(false);return;}
        portamax_sim::apps::prism_3d::set_demo(ui.get_gpu_lab_demo());
        let now=Instant::now();
        let entering=!self.active;
        if entering {self.active=true;self.reset_stats();self.sample_clock=now;self.needs_render=true;self.next_frame=now;}
        let dt=now.duration_since(self.sample_clock).as_secs_f32();
        self.sample_clock=now;
        if !ui.get_gpu_lab_paused() {self.animation+=dt;}
        // Non-blocking polling; never wait for the GPU on an audio callback.
        let _=device.poll(wgpu::PollType::Poll);
        if let Some(rx)=self.pending.as_ref() {
            match rx.try_recv() {
                Ok(ms)=>{
                    self.pending=None;
                    // Publish a different GPU texture only after its rendering completes.
                    // Slint now sees a changed image property for every completed frame.
                    if let Some(pair)=self.tex.as_ref() {
                        match slint::Image::try_from(pair[self.back]._texture.clone()) {
                            Ok(image)=>{ui.set_gpu_lab_image(image);self.back^=1;},
                            Err(e)=>{ui.set_gpu_lab_stats(format!("GPU texture import: {e}").into());return;}
                        }
                    }
                    if !entering {
                    if self.history.len()==120{self.history.pop_front();}
                    self.history.push_back(ms);self.elapsed_frames+=1;
                }},
                Err(mpsc::TryRecvError::Disconnected)=>{self.pending=None;},
                Err(mpsc::TryRecvError::Empty)=>{ui.window().request_redraw();return;}
            }
        }
        let scene=ui.get_gpu_lab_scene().clamp(0,2);
        let tier=ui.get_gpu_lab_quality().clamp(0,2) as usize;
        if self.scene!=scene || self.tier!=tier {
            if self.tier!=tier || self.tex.is_none() {
                match (self.make_texture(device,tier),self.make_texture(device,tier)) {
                    (Ok(a),Ok(b))=>{self.tex=Some([a,b]);self.back=0;},
                    (Err(e),_)|(_,Err(e))=>{ui.set_gpu_lab_stats(e.into());return;}
                }
            }
            self.scene=scene;self.tier=tier;self.reset_stats();self.needs_render=true;self.animation=0.0;
            ui.set_gpu_lab_stats("WGPU30 — measuring real host queue completions...".into());
        }
        if now.duration_since(self.last_report)>=Duration::from_millis(500) && !self.history.is_empty() {
            let mut s=self.history.iter().copied().collect::<Vec<_>>();s.sort_by(f64::total_cmp);
            let p95=s[((s.len() as f64*0.95).ceil() as usize).saturating_sub(1)];
            let budget=self.target.frame_budget_ms();
            let misses=s.iter().filter(|&&ms|ms>budget).count();
            let fps=self.elapsed_frames as f64/now.duration_since(self.started).as_secs_f64().max(0.001);
            let (w,h,steps)=TIERS[tier];
            ui.set_gpu_lab_stats(format!("{w}×{h} / mesh {steps} | HOST {fps:.1} published FPS | queue p95 {p95:.1} ms | {misses}/{} over {budget:.1} ms",s.len()).into());
            self.last_report=now;
        }
        if ui.get_gpu_lab_paused() && !self.needs_render{return;}
        if ui.get_gpu_lab_cap() && !self.needs_render && now + Duration::from_millis(2) < self.next_frame {
            ui.window().request_redraw();return;
        }
        let Some(pair)=self.tex.as_ref() else {return;};
        let tex=&pair[self.back];
        let a=portamax_sim::apps::prism_3d::bands();
        let values=[self.animation,scene as f32,TIERS[tier].2 as f32,tier as f32,a[0],a[1],a[2],a[3],ui.get_gpu_lab_intensity(),ui.get_gpu_lab_zoom(),ui.get_gpu_lab_palette(),0.0];
        let mut bytes=[0u8;48];
        for (i,v) in values.iter().enumerate(){bytes[i*4..i*4+4].copy_from_slice(&v.to_le_bytes());}
        queue.write_buffer(&self.uniform,0,&bytes);
        let mut encoder=device.create_command_encoder(&wgpu::CommandEncoderDescriptor{label:Some("Prism scene frame")});
        {
            let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{
 label:Some("Prism raster frame"),
 color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:&tex.view,depth_slice:None,resolve_target:None,ops:wgpu::Operations{load:wgpu::LoadOp::Clear(wgpu::Color{r:0.008,g:0.015,b:0.035,a:1.0}),store:wgpu::StoreOp::Store}})],
 depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{view:&tex.depth,depth_ops:Some(wgpu::Operations{load:wgpu::LoadOp::Clear(1.0),store:wgpu::StoreOp::Discard}),stencil_ops:None}),
 timestamp_writes:None,occlusion_query_set:None,multiview_mask:None,
});
pass.set_pipeline(&self.pipe);
pass.set_bind_group(0,&tex.binding,&[]);
let n=TIERS[tier].2;
match scene {0=>pass.draw(0..n*n*6,0..3),1=>pass.draw(0..n*n*6,0..1),_=>pass.draw(0..36,0..576)};
        }
        let submitted=Instant::now();
        queue.submit(Some(encoder.finish()));
        let (tx,rx)=mpsc::channel();
        queue.on_submitted_work_done(move||{let _=tx.send(submitted.elapsed().as_secs_f64()*1000.0);});
        self.pending=Some(rx);self.last=now;self.needs_render=false;
        let period=Duration::from_secs_f64(1.0/self.target.target_fps as f64);
        self.next_frame=if now > self.next_frame + period {now+period} else {self.next_frame+period};
        ui.window().request_redraw();
    }
}
pub fn attach(ui:&LiveHomeScreen,target:TargetProfile) {
    let weak=ui.as_weak();
    let mut lab:Option<GpuLab>=None;
    let result=ui.window().set_rendering_notifier(move|state,api|{
        let Some(ui)=weak.upgrade() else{return};
        if matches!(state,RenderingState::RenderingTeardown) {
            portamax_sim::apps::prism_3d::set_demo(false);ui.set_gpu_lab_image(slint::Image::default());lab=None;return;
        }
        if !matches!(state,RenderingState::BeforeRendering) {return;}
        if let GraphicsAPI::WGPU30{device,queue,..}=api {
            if !ui.get_gpu_lab_active() && lab.is_none(){return;}
            if lab.is_none(){lab=Some(GpuLab::new(&device,target.clone()));}
            if let Some(lab)=lab.as_mut(){lab.frame(&device,&queue,&ui);}
        } else if ui.get_gpu_lab_active(){
            ui.set_gpu_lab_stats("No WGPU30 render device. Select a GPU-enabled backend.".into());
        }
    });
    if let Err(e)=result {ui.set_gpu_lab_stats(format!("GPU notifier unavailable: {e:?}").into());}
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn workloads_fit_the_bb_profile() {
        let target=TargetProfile::bb();
        for (w,h,steps) in TIERS{
            assert!(target.rgba_bytes(w,h).is_some());
            assert_eq!(w*9,h*16);assert!(steps<=112);
        }
    }
}
