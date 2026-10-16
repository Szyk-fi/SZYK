"""Snapshot native sources with explicit browser-platform adaptations only.
Usage: python3 native/sync_sources.py /path/to/portamax-sim [--verify]
The application algorithms, presets, DSP and control handling stay in Rust/C++.
"""
from pathlib import Path
import sys,json,hashlib,re,shutil
root=Path(__file__).resolve().parent;repo=Path(sys.argv[1]);verify='--verify' in sys.argv
manifest=json.loads((root/'source-hashes.json').read_text());manifest.update({f:hashlib.sha256((repo/'src'/f).read_bytes()).hexdigest() for f in ['display.rs','apps/hum.rs']})
for f,sha in manifest.items():
 p=repo/'src'/f;raw=p.read_text()
 if hashlib.sha256(p.read_bytes()).hexdigest()!=sha:raise SystemExit('Native source changed; review before updating snapshot: '+f)
 dest=root/'src'/('apps/norns_engine.rs' if f=='apps/norns/engine.rs' else f)
 tail=''
 if dest.exists() and '// BROWSER PLATFORM FILE-NOTIFICATION ADAPTER' in dest.read_text():tail='\n// BROWSER PLATFORM FILE-NOTIFICATION ADAPTER'+dest.read_text().split('// BROWSER PLATFORM FILE-NOTIFICATION ADAPTER',1)[1]
 s=raw
 if f=='app.rs':
  s=s.replace('use crate::controller::ControllerState;','').replace('use minifb::{Key, KeyRepeat, Window};','');a=s.index('impl Input {');b=s.index('/// Optional shell services',a);s=s[:a]+s[b:]
  s=s.replace('pub trait App {','pub trait BrowserAny {fn browser_any(&mut self)->&mut dyn std::any::Any;}\nimpl<T:std::any::Any> BrowserAny for T{fn browser_any(&mut self)->&mut dyn std::any::Any{self}}\npub trait App: BrowserAny {')
  s=s.replace('pub struct Setting {','#[derive(serde::Serialize)]\npub struct Setting {')
  a=s.index('pub enum SlintExtra');b=s.index('pub struct AppContext');s=s[:a]+re.sub(r'pub (struct|enum) (\w+)',r'#[derive(serde::Serialize)]\npub \1 \2',s[a:b])+s[b:]
 if f=='display.rs':s=s.replace('use minifb::{Window, WindowOptions};','');s=s[:s.index('pub fn open_window()')]
 if f=='apps/grid_kit.rs':s=s[:s.index('/// Hands this grid to Push 2')]+'''pub fn grid()->Arc<Grid>{static GRID:std::sync::OnceLock<Arc<Grid>>=std::sync::OnceLock::new();GRID.get_or_init(||Arc::new(Grid::new())).clone()}\n'''
 if f=='apps/collection.rs':s=s.replace('std::thread::spawn','crate::platform::spawn')
 if f=='apps/ai_input.rs':
  a=s.index('pub struct Worker {');b=s.index('#[cfg(test)]\nmod tests',a);s=s[:a]+'''pub struct Worker { job:crate::platform::Job }
impl Worker {pub fn spawn(_name:&str,mut step:impl FnMut()+Send+'static)->Worker {Worker{job:crate::platform::repeat(move||{step();true})}}}
'''+s[b:]
 if f=='apps/hum.rs':a=s.index('pub fn ai_header');b=s.index('\npub fn create',a);s='use crate::display::FrameBuffer;use embedded_graphics::pixelcolor::Rgb565;use super::kids_kit::{self as kit,Size2};\n'+s[a:b]
 s=s.replace('env!("CARGO_MANIFEST_DIR")','"/rove"')+tail
 if verify:
  if not dest.exists() or dest.read_text()!=s:raise SystemExit('Snapshot differs from the documented platform transformation: '+str(dest))
 else:dest.parent.mkdir(exist_ok=True,parents=True);dest.write_text(s)
if not verify:
 (root/'source-hashes.json').write_text(json.dumps(manifest,indent=2)+'\n')
 shutil.copytree(repo/'fonts/raw',root/'fonts/raw',dirs_exist_ok=True)
 shutil.copy(repo/'fonts/LICENSE-spleen',root/'fonts/LICENSE-spleen')
print(('Verified' if verify else 'Synchronized'),len(manifest),'native source files')
