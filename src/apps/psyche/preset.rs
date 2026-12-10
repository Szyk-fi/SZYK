//! Native patch files intentionally exclude runtime clocks, frame buffers and transport.
use super::{PsycheApp,PatchNode,native,image_graph,NO_SOURCE,Ordering};
use std::io::{Read,Write};
use std::path::Path;
use serde::{Deserialize,Serialize};
pub const SLOTS:usize=8;
pub const FACTORY:[&str;4]=["Patina filament","Ember interference","Prismatic vortex","Silver interference"];
#[derive(Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset{
    version:u32,mode:usize,palette:usize,params:[f32;6],optics:[f32;6],center:[f32;2],
    source:Option<String>,route:usize,routes:[(usize,usize,f32);3],
    patch_enabled:bool,patch_selected:usize,patch_nodes:[PatchNode;4],macros:[f32;8],
    layer_enabled:bool,layer_mode:usize,layer_palette:usize,blend:usize,layer_controls:[f32;7],
    graph_enabled:bool,graph_selected:usize,graph_output:usize,graph_nodes:[image_graph::Node;4],
}
fn unit(v:f32)->bool{v.is_finite()&&(0.0..=1.0).contains(&v)}
impl Preset{
    pub fn capture(a:&PsycheApp)->Self{
        let mut routes=a.routes;routes[a.route]=(a.signal,a.target,a.params[5]);
        let idx=a.source.load(Ordering::Relaxed);
        Self{version:1,mode:a.mode,palette:a.palette,params:a.params,optics:a.renderer.optics,center:a.renderer.center,
            source:if idx==NO_SOURCE{None}else{Some(a.bus.source_name(idx))},route:a.route,routes,
            patch_enabled:a.patch.enabled,patch_selected:a.patch.selected,patch_nodes:a.patch.nodes,macros:a.patch.macros,
            layer_enabled:a.layers.enabled,layer_mode:a.layers.mode,layer_palette:a.layers.palette,blend:a.layers.blend,layer_controls:a.layers.controls,
            graph_enabled:a.graph.enabled,graph_selected:a.graph.selected,graph_output:a.graph.output,graph_nodes:a.graph.nodes}
    }
    pub fn validate(&self)->Result<(),String>{
        if self.version!=1{return Err(format!("Unsupported patch version {}",self.version))}
        let valid=self.mode<16&&self.palette<4&&self.route<3&&self.patch_selected<4&&self.layer_mode<16&&self.layer_palette<4
            &&self.blend<5&&self.graph_selected<4&&self.graph_output<8
            &&self.params.iter().chain(&self.optics).chain(&self.center).chain(&self.macros).chain(&self.layer_controls).copied().all(unit)
            &&self.routes.iter().all(|&(s,t,v)|s<5&&t<5&&unit(v))
            &&self.patch_nodes.iter().enumerate().all(|(i,n)|n.a<=13+i&&n.b<=13+i&&n.op<5&&n.target<6&&unit(n.depth))
            &&self.graph_nodes.iter().enumerate().all(|(i,n)|n.a<=3+i&&n.b<=3+i&&n.op<10&&n.modulation<18&&unit(n.amount)&&unit(n.depth))
            &&self.source.as_ref().map_or(true,|s|s.len()<=256);
        if valid{Ok(())}else{Err("Invalid patch parameter or connection".into())}
    }
    pub fn apply(self,a:&mut PsycheApp)->Result<(),String>{
        self.validate()?;
        let source=self.source.as_ref().and_then(|s|a.bus.index_of(s)).unwrap_or(NO_SOURCE);
        let missing=self.source.is_some()&&source==NO_SOURCE;
        a.mode=self.mode;a.palette=self.palette;a.params=self.params;
        a.renderer.reset();a.renderer.optics=self.optics;a.renderer.center=self.center;
        a.source.store(source,Ordering::Relaxed);a.analyzer.reset();a.connected=false;a.features=Default::default();
        a.route=self.route;a.routes=self.routes;let(s,t,v)=a.routes[a.route];a.signal=s;a.target=t;a.params[5]=v;
        a.patch.enabled=self.patch_enabled;a.patch.selected=self.patch_selected;a.patch.nodes=self.patch_nodes;
        a.patch.macros=self.macros;a.patch.phase=0.;a.patch.outputs.fill(0.);
        a.layers.set_enabled(self.layer_enabled);a.layers.set_mode(self.layer_mode);a.layers.palette=self.layer_palette;
        a.layers.blend=self.blend;a.layers.controls=self.layer_controls;a.layers.reset_history();
        a.graph.enabled=self.graph_enabled;a.graph.selected=self.graph_selected;a.graph.output=self.graph_output;
        a.graph.nodes=self.graph_nodes;a.graph.clear();a.graph.effective.fill(0.);
        a.dirty=true;a.effective=a.params;
        if missing{a.preset_status="Loaded / audio source unavailable".into();}
        Ok(())
    }
    pub fn factory(a:&PsycheApp,i:usize)->Self{
        let mut p=Self::capture(a);
        p.mode=[0,1,12,2][i.min(3)];p.palette=[0,3,2,1][i.min(3)];p.params=native::defaults(p.mode);
        p.optics=native::OPTICS_DEFAULT;p.center=[0.5;2];p.route=0;p.routes=[(0,1,0.35),(1,2,0.),(2,4,0.)];
        p.patch_enabled=false;p.patch_selected=0;p.patch_nodes=[PatchNode::new();4];p.macros=[0.;8];
        p.layer_enabled=i!=0;p.layer_mode=[1,0,10,1][i.min(3)];p.layer_palette=[0,3,2,1][i.min(3)];p.blend=1;
        p.layer_controls=[0.5,0.2,0.35,0.55,0.55,0.25,0.2];
        p.graph_enabled=false;p.graph_selected=0;p.graph_output=4;p.graph_nodes=[image_graph::Node::new();4];
        p
    }
}
pub fn path(dir:&Path,slot:usize)->std::path::PathBuf{dir.join(format!("slot-{:02}.json",slot+1))}
pub fn save(dir:&Path,slot:usize,p:&Preset)->Result<(),String>{
    p.validate()?;if slot>=SLOTS{return Err("Invalid slot".into())}
    std::fs::create_dir_all(dir).map_err(|e|e.to_string())?;
    let dst=path(dir,slot);let tmp=dst.with_extension("tmp");
    let bytes=serde_json::to_vec_pretty(p).map_err(|e|e.to_string())?;
    let mut f=std::fs::File::create(&tmp).map_err(|e|e.to_string())?;
    f.write_all(&bytes).and_then(|_|f.sync_all()).map_err(|e|e.to_string())?;
    std::fs::rename(&tmp,&dst).map_err(|e|e.to_string())
}
pub fn load(dir:&Path,slot:usize)->Result<Preset,String>{
    if slot>=SLOTS{return Err("Invalid slot".into())}
    let f=std::fs::File::open(path(dir,slot)).map_err(|e|e.to_string())?;
    let mut bytes=Vec::new();f.take(65_537).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.len()>65_536{return Err("Patch file too large".into())}
    let p:Preset=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;
    p.validate()?;Ok(p)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn complete_snapshot_roundtrip_and_invalid_rejected(){
        let mut a=PsycheApp::new(std::sync::Arc::new(crate::audio_bus::AudioBus::new()));
        a.command(125,0.);a.command(160,0.75);a.command(170,0.);a.command(194,0.);a.command(198,9.);a.command(199,0.42);
        let p=Preset::capture(&a);let bytes=serde_json::to_vec(&p).unwrap();let restored:Preset=serde_json::from_slice(&bytes).unwrap();
        let mut b=PsycheApp::new(std::sync::Arc::new(crate::audio_bus::AudioBus::new()));
        restored.apply(&mut b).unwrap();assert_eq!(b.mode,15);assert_eq!(b.patch.macros[0],0.75);assert!(b.layers.enabled&&b.graph.enabled);
        assert_eq!(b.graph.nodes[0].op,9);assert_eq!(b.graph.nodes[0].amount,0.42);
        let mut bad=p;bad.graph_nodes[0].a=7;assert!(bad.apply(&mut b).is_err());assert_eq!(b.mode,15);
    }
}
