"""Compile the original three O&C firmwares; replace only their desktop thread host.
Asyncify preserves the real firmware's blocking menus rather than rewriting them.
"""
from pathlib import Path
import os,re,json,subprocess
root=Path(__file__).resolve().parent; repo=Path(os.environ['ROVE_NATIVE_REPO']); sdk=Path(os.environ['WASI_SDK_PATH']); opt=Path(os.environ['WASM_OPT']);out=root/'target/oc';out.mkdir(exist_ok=True,parents=True)
build=(repo/'build.rs').read_text();variants=build.split('const O_C_VARIANTS: &[OcVariant] = &[',1)[1].split('];',1)[0]
core=(repo/'vendor/o_c/host/oc_host_core.cpp').read_text();core=core.replace('#include <thread>','').replace('#include <mutex>','').replace('  std::thread thread;','').replace('  std::mutex front_mutex;','');core=re.sub(r'  std::lock_guard<std::mutex> lock\([^;]+;', '',core);core=core.replace('  if (g.stop.load(std::memory_order_relaxed)) throw StopFirmware{};','  oc_yield();');core=core.replace('inline void checkpoint() {','extern "C" void oc_yield();\ninline void checkpoint() {');core=core.replace('  std::this_thread::sleep_for(std::chrono::milliseconds(ms));','');core=re.sub(r'  if \(since < std::chrono::milliseconds\(4\)\) std::this_thread::sleep_for\([^;]+;','',core)
a=core.index('void ocfw_start() {');b=core.index('// Whether the firmware',a);core=core[:a]+'''void ocfw_start() {if(g.started.exchange(true))return;ocfw_main();}
void ocfw_stop() {g.stop=true;}
'''+core[b:];core=core.replace('unsigned long oc_host_millis() {','unsigned long oc_host_millis() {checkpoint();');(out/'core.cpp').write_text(core)
(out/'compat.h').write_text('#include <unistd.h>\n#include <limits.h>\n#undef PAGESIZE\ntypedef unsigned int uint;\n')
for chunk in variants.split('OcVariant {')[1:]:
 get=lambda name:re.search(r'\b'+name+r':\s*"([^"]+)"',chunk).group(1)
 vid=get('id');base=repo/'vendor'/get('dir');std=get('cxx_std');inc=re.search(r'includes:\s*&\[(.*?)\]',chunk,re.S).group(1);sources=re.search(r'sources:\s*&\[(.*?)\]',chunk,re.S).group(1);defs=re.search(r'defines:\s*&\[(.*?)\]',chunk,re.S).group(1)
 flags=['--target=wasm32-wasip1','-O2','-std='+std,'-fno-exceptions','-fno-rtti','-Wno-c++11-narrowing','-Wno-register','-w','-include',str(out/'compat.h'),'-DF_CPU=120000000','-Dtypeof=__typeof__','-I'+str(repo/'vendor/o_c/host')]+['-I'+str(base/x) for x in re.findall(r'"([^"]+)"',inc)]+['-D'+x for x in re.findall(r'\("([^"]+)"',defs)]
 objects=[]
 for n,f in enumerate([str(out/'core.cpp')]+[str(base/x) for x in re.findall(r'"([^"]+)"',sources)]):
  obj=out/f'{vid}-{n}.o';objects.append(str(obj))
  print(vid,Path(f).name,flush=True);subprocess.run([str(sdk/'bin/clang++'),*flags,'-c',f,'-o',str(obj)],check=True)
 raw=out/f'{vid}-raw.wasm';target=root.parent/'assets/native'/f'oc-{vid}.wasm'
 exports=['ocfw_start','ocfw_stop','ocfw_timers_running','ocfw_run_isrs','ocfw_set_pin','ocfw_set_cv_millivolts','ocfw_dac_millivolts','ocfw_frame','ocfw_eeprom_read','ocfw_eeprom_write','ocfw_app_name','malloc','free']
 subprocess.run([str(sdk/'bin/clang++'),'--target=wasm32-wasip1','-mexec-model=reactor',*objects,*['-Wl,--export='+x for x in exports],'-Wl,--allow-undefined','-Wl,-z,stack-size=1048576','-o',str(raw)],check=True)
 subprocess.run([str(opt),str(raw),'--asyncify','--pass-arg=asyncify-imports@env.oc_yield','-O2','-o',str(target)],check=True)
 print('READY',target,flush=True)
