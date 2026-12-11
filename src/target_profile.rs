//! One source of truth for the BB design target and desktop presentation modes.
//! Host execution is native, not a cycle-accurate RK3588 emulator.
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct TargetProfile {
    pub name: String, pub soc: String, pub arch: String,
    pub performance_cores: u32, pub efficiency_cores: u32,
    pub performance_core: String, pub efficiency_core: String,
    pub performance_max_mhz: u32, pub efficiency_max_mhz: u32,
    pub gpu: String, pub gpu_cores: u32, pub npu_tops_int8: u32,
    pub ram_gib: u32, pub ram_type: String,
    pub panel_width: u32, pub panel_height: u32, pub panel_scale: f32,
    pub panel_module: String, pub panel_interface: String,
    pub case_width_mm: u32, pub case_height_mm: u32,
    pub pads: u32, pub pad_mm: u32, pub cartridge_slots: u32,
    pub right_hand_sensor: String, pub left_hand_sensor: bool,
    pub platter: bool, pub shoulder_buttons: bool,
    pub target_fps: u32, pub audio_rate_hz: u32, pub audio_period_frames: u32,
    pub gpu_lab_budget_mib: u32,
}
impl TargetProfile {
    pub fn bb() -> Self {
        toml::from_str(include_str!("../profiles/rove_bb.toml")).expect("BB target profile")
    }
    pub fn frame_budget_ms(&self) -> f64 {1000.0 / self.target_fps as f64}
    pub fn audio_budget_ms(&self) -> f64 {1000.0 * self.audio_period_frames as f64 / self.audio_rate_hz as f64}
    pub fn summary(&self) -> String {
        format!("{} / {} | {}x{} + {}x{} | {} {} GiB {} | {}x{} | {} FPS target",
            self.name,self.soc,self.performance_cores,self.performance_core,self.efficiency_cores,self.efficiency_core,
            self.gpu,self.ram_gib,self.ram_type,self.panel_width,self.panel_height,self.target_fps)
    }
    pub fn host_label() -> String {
        let board = std::fs::read("/proc/device-tree/compatible").ok()
            .map(|s|String::from_utf8_lossy(&s).replace('\0'," "));
        format!("{} {} | {} logical CPUs{}",std::env::consts::OS,std::env::consts::ARCH,
            std::thread::available_parallelism().map(|n|n.get()).unwrap_or(1),
            board.map(|b|format!(" | {b}")).unwrap_or_default())
    }
    pub fn rgba_bytes(&self,width:u32,height:u32)->Option<u64> {
        if width == 0 || height == 0 || width > self.panel_width || height > self.panel_height { return None; }
        let bytes = u64::from(width)*u64::from(height)*4;
        (bytes <= u64::from(self.gpu_lab_budget_mib)*1024*1024).then_some(bytes)
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum ViewMode { Compact, Large, PixelPerfect, Fullscreen, Device }
impl ViewMode {
    pub fn parse(s:&str)->Option<Self> { Some(match s {
        "compact"=>Self::Compact,"large"=>Self::Large,"pixel-perfect"|"pixel"=>Self::PixelPerfect,
        "fullscreen"|"full"=>Self::Fullscreen,"device"|"enclosure"=>Self::Device,_=>return None,
    }) }
    pub fn name(self)->&'static str { match self {Self::Compact=>"compact",Self::Large=>"large",Self::PixelPerfect=>"pixel-perfect",Self::Fullscreen=>"fullscreen",Self::Device=>"device"} }
    pub fn panel(self)->bool { self != Self::Device }
    pub fn scale(self,target:&TargetProfile)->Option<f32> { match self {
        Self::Compact=>Some(1.0),Self::Large=>Some(1.5),
        Self::PixelPerfect|Self::Fullscreen=>Some(target.panel_scale),Self::Device=>None,
    }}
    pub fn size(self,target:&TargetProfile)->Option<(u32,u32)> {
        let factor=match self {Self::Compact=>0.5,Self::Large=>0.75,Self::PixelPerfect=>1.0,_=>return None};
        Some(((target.panel_width as f32*factor).round() as u32,(target.panel_height as f32*factor).round() as u32))
    }
    pub fn from_args(args:&[String])->Result<Option<Self>,String> {
        let mut mode=None;
        for (i,arg) in args.iter().enumerate() {
            if let Some(value)=arg.strip_prefix("--view=").or_else(|| if arg=="--view" {args.get(i+1).map(String::as_str)} else {None}) {
                mode=Some(Self::parse(value).ok_or_else(||format!("Unknown view {value}. compact | large | pixel-perfect | fullscreen | device"))?);
            } else if arg=="--view" {return Err("--view requires a mode".into());}
        }
        Ok(mode.or_else(||if args.iter().any(|a|a=="--rk3588-panel"){Some(Self::PixelPerfect)}
            else if args.iter().any(|a|a=="--rk3588"){Some(Self::Device)}else{None}))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn target_geometry_and_budgets() {
        let p=TargetProfile::bb();
        assert_eq!((p.panel_width,p.panel_height,p.pads,p.cartridge_slots),(1920,1080,16,4));
        assert_eq!(p.performance_cores+p.efficiency_cores,8);
        assert_eq!(p.rgba_bytes(1920,1080),Some(8_294_400));
        assert_eq!(p.rgba_bytes(3840,2160),None);
        assert!((p.frame_budget_ms()-16.6666667).abs()<0.001);
    }
    #[test] fn panel_modes_share_logical_size() {
        let p=TargetProfile::bb();
        for m in [ViewMode::Compact,ViewMode::Large,ViewMode::PixelPerfect] {
            let (w,h)=m.size(&p).unwrap();let s=m.scale(&p).unwrap();
            assert_eq!((w as f32/s,h as f32/s),(960.0,540.0));
        }
    }
}
