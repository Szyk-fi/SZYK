"""Build the downloadable corresponding-source archive, retaining vendor licences."""
from pathlib import Path
import sys,tarfile,hashlib,json
site=Path(__file__).resolve().parents[1];repo=Path(sys.argv[1]);out=site/'assets/native';tmp=out/'source-build.tar.gz'
with tarfile.open(tmp,'w:gz') as tar:
 def add(path,name):
  def keep(info):
   parts=Path(info.name).parts
   if '.git' in parts or 'target' in parts or '__pycache__' in parts or info.name.endswith('.pyc'):return None
   return info
  tar.add(path,arcname=name,filter=keep)
 add(site/'native','native');add(site/'js','js');add(site/'tools/qa','tools/qa');add(site/'assets/norns','assets/norns');add(site/'assets/native/bundled','assets/native/bundled');add(site/'assets/native/files.json','assets/native/files.json');add(repo/'build.rs','build.rs');add(repo/'LICENSE','LICENSE')
 for dir in ['eurorack/plaits','eurorack/clouds','eurorack/beads','eurorack/stmlib','dexed','o_c','o_c_hemi','o_c_phaz']:
  add(repo/'vendor'/dir,'vendor/'+dir)
 for name in ['plaits_bridge.cc','clouds_bridge.cc','beads_bridge.cc','dexed_bridge.cc','dexed.sources','dexed.includes']:
  add(repo/'vendor/bridge'/name,'vendor/bridge/'+name)
 for p in (repo/'vendor/eurorack').iterdir():
  if p.is_file() and any(x in p.name.lower() for x in ['license','copying','readme']):add(p,'vendor/eurorack/'+p.name)
hash=hashlib.sha256(tmp.read_bytes()).hexdigest();name='rove-source-'+hash[:12]+'.tar.gz';tmp.rename(out/name)
meta=json.loads((out/'meta.json').read_text());meta['source']=name;(out/'meta.json').write_text(json.dumps(meta,indent=2)+'\n')
p=site/'index.html';s=p.read_text();import re;s=re.sub(r'assets/native/rove-source(?:-[0-9a-f]+)?\.tar\.gz','assets/native/'+name,s);p.write_text(s)
print(name,(out/name).stat().st_size,'bytes')
