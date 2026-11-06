//! Browser platform adapter: each original O&C firmware has its own Wasm memory.
//! The native App, firmware algorithms, UI and ISR timing are unchanged.
use std::path::{Path, PathBuf};
pub struct Variant {
    pub id: &'static str,
    pub name: &'static str,
}
pub const VARIANTS: [Variant; 3] = [
    Variant {
        id: "stock",
        name: "Ornaments & Crimes",
    },
    Variant {
        id: "hemi",
        name: "Hemisphere Suite",
    },
    Variant {
        id: "phaz",
        name: "Phazerville Suite",
    },
];
#[link(wasm_import_module = "rove_oc")]
unsafe extern "C" {
    fn load(variant: i32) -> i32;
    fn start(h: i32);
    fn stop(h: i32);
    fn timers(h: i32) -> i32;
    fn isrs(h: i32, core: i32, ui: i32);
    fn pin(h: i32, p: i32, v: i32);
    fn cv(h: i32, c: i32, v: i32);
    fn dac(h: i32, c: i32) -> i32;
    fn frame(h: i32, p: *mut u8) -> u64;
    fn read(h: i32, p: *mut u8);
    fn write(h: i32, p: *const u8);
    fn name(h: i32, p: *mut u8) -> usize;
}
pub fn available() -> Vec<usize> {
    vec![0, 1, 2]
}
pub struct Firmware {
    handle: i32,
    path: PathBuf,
}
unsafe impl Send for Firmware {}
unsafe impl Sync for Firmware {}
impl Firmware {
    pub fn load(id: &str) -> Result<Self, String> {
        let v = VARIANTS
            .iter()
            .position(|v| v.id == id)
            .ok_or("Unknown O&C firmware")?;
        let handle = unsafe { load(v as i32) };
        if handle < 0 {
            return Err("Firmware unavailable".into());
        }
        Ok(Self {
            handle,
            path: PathBuf::from(format!("/rove/firmware/{id}")),
        })
    }
    pub fn start(&self) {
        unsafe { start(self.handle) }
    }
    pub fn timers_running(&self) -> bool {
        unsafe { timers(self.handle) != 0 }
    }
    pub fn run_isrs(&self, c: i32, u: i32) {
        unsafe { isrs(self.handle, c, u) }
    }
    pub fn set_pin(&self, p: i32, v: i32) {
        unsafe { pin(self.handle, p, v) }
    }
    pub fn set_cv_millivolts(&self, c: i32, v: i32) {
        unsafe { cv(self.handle, c, v) }
    }
    pub fn dac_millivolts(&self, c: i32) -> i32 {
        unsafe { dac(self.handle, c) }
    }
    pub fn frame(&self, out: &mut [u8; 1024]) -> u64 {
        unsafe { frame(self.handle, out.as_mut_ptr()) }
    }
    pub fn eeprom_read(&self, out: &mut [u8]) {
        assert!(out.len() >= 8192);
        unsafe { read(self.handle, out.as_mut_ptr()) }
    }
    pub fn eeprom_write(&self, data: &[u8]) {
        assert!(data.len() >= 8192);
        unsafe { write(self.handle, data.as_ptr()) }
    }
    pub fn app_name(&self) -> String {
        let mut out = [0u8; 256];
        let n = unsafe { name(self.handle, out.as_mut_ptr()) }.min(256);
        String::from_utf8_lossy(&out[..n]).into_owned()
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
}
impl Drop for Firmware {
    fn drop(&mut self) {
        unsafe { stop(self.handle) }
    }
}
