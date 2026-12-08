//! Prism 3D uses the exact WGPU device and queue already owned by Slint.
//! GPU texture stays on the GPU. No readback and no fake FPS estimate.
use super::LiveHomeScreen;
use portamax_sim::target_profile::TargetProfile;
use slint::{ComponentHandle,GraphicsAPI,RenderingState};
use slint::wgpu_30::wgpu;
use std::{collections::VecDeque,sync::mpsc,time::{Instant,Duration}};

const TIERS:[(u32,u32,u32);3]=[(960,540,48),(1280,720,72),(1920,1080,100)];
struct SceneTexture {
    _texture:wgpu::Texture, binding:wgpu::BindGroup, width:u32,height:u32,
}
struct GpuLab {
    pipe:wgpu::ComputePipeline, uniform:wgpu::Buffer, target:TargetProfile,
    tex:Option<SceneTexture>, pending:Option<mpsc::Receiver<f64>>,
    history:VecDeque<f64>, elapsed_frames:u64, started:Instant, last:Instant,
    last_report:Instant, scene:i32, tier:usize, active:bool,
    animation:f32, sample_clock:Instant, needs_render:bool,
}
impl GpuLab {
    fn new(device:&wgpu::Device,target:TargetProfile)->Self {
        let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{
            label:Some("Prism 3D SDF ray marcher"),
            source:wgpu::ShaderSource::Wgsl(include_str!("gpu_lab.wgsl").into()),
        });
        let pipe=device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor{
            label:Some("Prism 3D"),layout:None,module:&shader,entry_point:Some("main"),
            compilation_options:Default::default(),cache:None,
        });
        let uniform=device.create_buffer(&wgpu::BufferDescriptor{
            label:Some("Prism uniform"),size:16,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,
            mapped_at_creation:false,
        });
        let now=Instant::now();
        Self{pipe,uniform,target,tex:None,pending:None,history:VecDeque::with_capacity(120),
            elapsed_frames:0,started:now,last:now,last_report:now,scene:-1,tier:usize::MAX,active:false,
            animation:0.0,sample_clock:now,needs_render:true}
    }
    fn reset_stats(&mut self){
        let now=Instant::now();self.history.clear();self.elapsed_frames=0;self.started=now;self.last_report=now;
    }
    fn texture(&mut self,device:&wgpu::Device,ui:&LiveHomeScreen,tier:usize)->Result<(),String> {
        let (w,h,_)=TIERS[tier];
        self.target.rgba_bytes(w,h).ok_or("Scene exceeds BB display or texture allocation budget")?;
        if w.max(h)>device.limits().max_texture_dimension_2d {return Err("GPU texture dimension limit".into());}
        let texture=device.create_texture(&wgpu::TextureDescriptor{
            label:Some("Prism scene texture"),size:wgpu::Extent3d{width:w,height:h,depth_or_array_layers:1},
            mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,
            format:wgpu::TextureFormat::Rgba8Unorm,
            usage:wgpu::TextureUsages::STORAGE_BINDING|wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats:&[],
        });
        let view=texture.create_view(&Default::default());
        let layout=self.pipe.get_bind_group_layout(0);
        let binding=device.create_bind_group(&wgpu::BindGroupDescriptor{
            label:Some("Prism scene bindings"),layout:&layout,
            entries:&[
                wgpu::BindGroupEntry{binding:0,resource:self.uniform.as_entire_binding()},
                wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::TextureView(&view)},
            ],
        });
        let image=slint::Image::try_from(texture.clone()).map_err(|e|format!("GPU texture import: {e}"))?;
        ui.set_gpu_lab_image(image);
        self.tex=Some(SceneTexture{_texture:texture,binding,width:w,height:h});Ok(())
    }
    fn frame(&mut self,device:&wgpu::Device,queue:&wgpu::Queue,ui:&LiveHomeScreen) {
        if !ui.get_gpu_lab_active() {self.active=false;return;}
        let now=Instant::now();
        let entering=!self.active;
        if entering {self.active=true;self.reset_stats();self.sample_clock=now;self.needs_render=true;}
        // Non-blocking polling; never wait for the GPU on an audio callback.
        let _=device.poll(wgpu::PollType::Poll);
        if let Some(rx)=self.pending.as_ref() {
            match rx.try_recv() {
                Ok(ms)=>{self.pending=None;if !entering {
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
                if let Err(e)=self.texture(device,ui,tier){ui.set_gpu_lab_stats(e.into());return;}
            }
            self.scene=scene;self.tier=tier;self.reset_stats();self.needs_render=true;self.animation=0.0;
            ui.set_gpu_lab_stats("WGPU30 — measuring real host queue completions...".into());
        }
        let dt=now.duration_since(self.sample_clock).as_secs_f32().min(0.1);
        self.sample_clock=now;
        if !ui.get_gpu_lab_paused() {self.animation+=dt;}
        if now.duration_since(self.last_report)>=Duration::from_millis(500) && !self.history.is_empty() {
            let mut s=self.history.iter().copied().collect::<Vec<_>>();s.sort_by(f64::total_cmp);
            let p95=s[((s.len() as f64*0.95).ceil() as usize).saturating_sub(1)];
            let budget=self.target.frame_budget_ms();
            let misses=s.iter().filter(|&&ms|ms>budget).count();
            let fps=self.elapsed_frames as f64/now.duration_since(self.started).as_secs_f64().max(0.001);
            let (w,h,steps)=TIERS[tier];
            ui.set_gpu_lab_stats(format!("{w}×{h} / {steps} steps | HOST {fps:.1} completed FPS | queue p95 {p95:.1} ms | {misses}/{} over {budget:.1} ms",s.len()).into());
            self.last_report=now;
        }
        if ui.get_gpu_lab_paused() && !self.needs_render{return;}
        if ui.get_gpu_lab_cap() && !self.needs_render && now.duration_since(self.last).as_secs_f64()<1.0/self.target.target_fps as f64 {
            ui.window().request_redraw();return;
        }
        let Some(tex)=self.tex.as_ref() else {return;};
        let values=[self.animation,scene as f32,TIERS[tier].2 as f32,tier as f32];
        let mut bytes=[0u8;16];
        for (i,v) in values.iter().enumerate(){bytes[i*4..i*4+4].copy_from_slice(&v.to_le_bytes());}
        queue.write_buffer(&self.uniform,0,&bytes);
        let mut encoder=device.create_command_encoder(&wgpu::CommandEncoderDescriptor{label:Some("Prism scene frame")});
        {
            let mut pass=encoder.begin_compute_pass(&wgpu::ComputePassDescriptor{label:Some("Prism ray march"),timestamp_writes:None});
            pass.set_pipeline(&self.pipe);
            pass.set_bind_group(0,&tex.binding,&[]);
            pass.dispatch_workgroups(tex.width.div_ceil(8),tex.height.div_ceil(8),1);
        }
        let submitted=Instant::now();
        queue.submit(Some(encoder.finish()));
        let (tx,rx)=mpsc::channel();
        queue.on_submitted_work_done(move||{let _=tx.send(submitted.elapsed().as_secs_f64()*1000.0);});
        self.pending=Some(rx);self.last=now;self.needs_render=false;
        ui.window().request_redraw();
    }
}
pub fn attach(ui:&LiveHomeScreen,target:TargetProfile) {
    let weak=ui.as_weak();
    let mut lab:Option<GpuLab>=None;
    let result=ui.window().set_rendering_notifier(move|state,api|{
        let Some(ui)=weak.upgrade() else{return};
        if matches!(state,RenderingState::RenderingTeardown) {
            ui.set_gpu_lab_image(slint::Image::default());lab=None;return;
        }
        if !matches!(state,RenderingState::BeforeRendering) {return;}
        if let GraphicsAPI::WGPU30{device,queue,..}=api {
            if !ui.get_gpu_lab_active() && lab.is_none(){return;}
            if lab.is_none(){lab=Some(GpuLab::new(device,target.clone()));}
            if let Some(lab)=lab.as_mut(){lab.frame(device,queue,&ui);}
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
