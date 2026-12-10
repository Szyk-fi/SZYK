// PSYCHE harmonic analysis of real, contiguous-window spectral power. No raw audio transport.
window.PsycheHarmony=(function createHarmony(){
  const names=['C','C#','D','D#','E','F','F#','G','G#','A','A#','B'];
  const sources=['Pitch Class','Pitch Height','Pitch Confidence','Chord Root','Chord Minor','Chord Confidence','Harmonic Change','Tonal Focus',...names.map(n=>'Chroma '+n)];
  const clamp=x=>Math.max(0,Math.min(1,x));
  const empty=()=>({pitch:null,chord:null,chroma:Array(12).fill(0),focus:0,change:0,available:false,reason:'Insufficient contiguous audio'});
  const hzToMidi=hz=>69+12*Math.log2(hz/440);
  const pc=m=>((m%12)+12)%12;
  function analyze(q){
    const out=empty(), a=q?.harmonic_power, n=q?.harmonic_fft, length=q?.harmonic_samples, sr=q?.nominal_sample_rate;
    if(!Array.isArray(a)||!Number.isFinite(sr)||sr<=0||n!==4096||!Number.isInteger(length)||length<1024||length>n||a.length!==342||a.some(x=>!Number.isFinite(x)||x<0))return out;
    out.available=true;out.reason='No reliable tonal estimate';
    if(!(q.rms>0.005))return out;
    const bin=sr/n, minHz=Math.max(65,3*sr/length), maxHz=1800;
    let peaks=[],total=0;
    for(let i=1;i<a.length;i++)total+=a[i];
    if(total<1e-12)return out;
    for(let i=2;i<a.length-1;i++){
      if(a[i]<=a[i-1]||a[i]<=a[i+1]||a[i]<total*.008)continue;
      const l=Math.log(Math.max(1e-20,a[i-1])), m=Math.log(a[i]), r=Math.log(Math.max(1e-20,a[i+1]));
      const d=Math.max(-.5,Math.min(.5,.5*(l-r)/(l-2*m+r))), hz=(i+(Number.isFinite(d)?d:0))*bin;
      if(hz<minHz||hz>maxHz)continue;
      // Power within the Hann main lobe, on either side of the peak.
      const radius=Math.max(1,Math.floor(n/length)), lo=Math.max(1,i-radius), hi=Math.min(a.length-1,i+radius);
      let power=0;for(let j=lo;j<=hi;j++)power+=a[j];
      const midi=hzToMidi(hz), note=Math.round(midi);
      if(Math.abs(midi-note)>.42)continue;
      peaks.push({hz,note,power,midi});
    }
    peaks.sort((a,b)=>a.hz-b.hz);
    const strongest=Math.max(0,...peaks.map(p=>p.power));
    if(!strongest)return out;
    // Suppress weak overtone peaks of an already accepted lower note.
    // Conservative heuristic, not general polyphonic source separation.
    const fundamentals=[];
    for(const p of peaks){
      if(p.power<strongest*.065)continue;
      if(fundamentals.some(f=>{const k=Math.round(p.hz/f.hz);return k>=2&&k<=8&&Math.abs(p.hz/f.hz-k)<.025*k&&p.power<f.power*.65}))continue;
      fundamentals.push(p);
    }
    if(!fundamentals.length)return out;
    let sum=0;for(const p of fundamentals){out.chroma[pc(p.note)]+=p.power;sum+=p.power;}
    out.chroma=out.chroma.map(x=>x/sum);
    const tonal=clamp(peaks.reduce((s,p)=>s+p.power,0)/total);
    out.focus=tonal;
    if(tonal<.55){out.chroma.fill(0);return out;}
    const ranked=[...fundamentals].sort((a,b)=>b.power-a.power);
    const lead=ranked[0], dominance=lead.power/sum;
    if(dominance>=.72){
      out.pitch={hz:lead.hz,midi:lead.note,cents:100*(lead.midi-lead.note),name:names[pc(lead.note)]+(Math.floor(lead.note/12)-1),confidence:clamp(tonal*dominance)};
      out.reason='Dominant tonal peak';
    }
    // Chords need actual frequency resolution; zero padding alone does not provide it.
    if(length>=3072){
      const candidates=[];
      for(let root=0;root<12;root++)for(const minor of [false,true]){
        const v=[out.chroma[root],out.chroma[(root+(minor?3:4))%12],out.chroma[(root+7)%12]], coverage=v.reduce((s,x)=>s+x,0);
        if(Math.min(...v)<.13)continue;
        candidates.push({root,minor,coverage});
      }
      candidates.sort((a,b)=>b.coverage-a.coverage);
      const best=candidates[0], next=candidates[1];
      if(best&&best.coverage>=.84&&(!next||best.coverage-next.coverage>=.12)){
        out.chord={root:best.root,minor:best.minor,name:names[best.root]+(best.minor?'m':''),confidence:clamp(tonal*best.coverage)};
        out.reason='Major/minor triad estimate';
      }
    }
    return out;
  }
  let previous=null, stable=null, pending=null, streak=0, change=0, lastKey=null, lastResult=empty();
  function reset(){previous=null;stable=null;pending=null;streak=0;change=0;lastKey=null;lastResult=empty();}
  function update(q){
    if(!q?.connected){reset();return lastResult;}
    const key=q.source+'|'+q.harmonic_serial;
    if(key===lastKey)return lastResult;
    if(previous!==q.source){reset();previous=q.source;}
    lastKey=key;
    const v=analyze(q), id=v.chord?.name||v.pitch?.name||null;
    change*=.70;
    if(id===pending)streak++;else{pending=id;streak=1;}
    if(streak>=2&&stable!==id){if(stable!==null&&id!==null)change=1;stable=id;}
    if(streak<2){v.pitch=null;v.chord=null;}
    v.change=change;lastResult=v;return v;
  }
  function signal(name,h){
    const p=h?.pitch,c=h?.chord;
    if(name==='Pitch Class')return p?pc(p.midi)/11:.5;
    if(name==='Pitch Height')return p?clamp((p.midi-36)/60):.5;
    if(name==='Pitch Confidence')return p?.confidence||0;
    if(name==='Chord Root')return c?c.root/11:.5;
    if(name==='Chord Minor')return c?Number(c.minor):.5;
    if(name==='Chord Confidence')return c?.confidence||0;
    if(name==='Harmonic Change')return h?.change||0;
    if(name==='Tonal Focus')return h?.focus||0;
    if(name.startsWith('Chroma '))return h?.chroma?.[names.indexOf(name.slice(7))]||0;
    return .5;
  }
  // A parallel Web Audio analyser provides a genuinely contiguous window
  // for imported audio, without changing the existing 256-bin modulator.
  let local=null, localSerial=0;
  function attach(source,context,media){
    if(local)local.analyser.disconnect();
    const analyser=context.createAnalyser();
    analyser.fftSize=4096;analyser.smoothingTimeConstant=0;
    source.connect(analyser);
    local={analyser,context,media,db:new Float32Array(2048),time:new Float32Array(4096)};
  }
  function input(live){
    if(!local||local.media.paused||local.media.ended||local.media.readyState<2||local.context.state!=='running')return live;
    const {analyser,context,media,db,time}=local;
    analyser.getFloatFrequencyData(db);analyser.getFloatTimeDomainData(time);
    return {connected:true,source:'Local audio '+media.src,local:true,
      harmonic_serial:++localSerial, harmonic_fft:4096,harmonic_samples:4096,
      nominal_sample_rate:context.sampleRate,
      rms:Math.sqrt(time.reduce((s,v)=>s+v*v,0)/time.length),
      harmonic_power:Array.from(db.subarray(0,342),v=>Number.isFinite(v)?Math.pow(10,v/10):0)};
  }
  let panel=null;
  function display(q,h){
    if(!document.body)return;
    if(!panel){
      panel=document.createElement('details');panel.id='psy-harmony';panel.open=true;
      panel.style.cssText='border:1px solid #444;margin:12px 0;padding:12px;background:#080808;color:#eee;font:12px system-ui';
      const sum=document.createElement('summary');sum.textContent='HARMONIC ANALYSIS';panel.append(sum);
      const status=document.createElement('p');status.id='psy-harmony-status';status.style.cssText='color:#d4fc59;font:13px monospace';panel.append(status);
      const grid=document.createElement('div');grid.style.cssText='display:grid;grid-template-columns:repeat(12,minmax(15px,1fr));gap:4px';
      for(const n of names){const cell=document.createElement('div');cell.style.cssText='text-align:center;font:10px monospace;color:#aaa';const bg=document.createElement('div');bg.style.cssText='height:60px;background:#171717;display:flex;align-items:end';const bar=document.createElement('div');bar.dataset.chroma=n;bar.style.cssText='width:100%;height:0%;background:#53dfcf';bg.append(bar);cell.append(bg,document.createTextNode(n));grid.append(cell);}panel.append(grid);
      const info=document.createElement('p');info.id='psy-harmony-info';info.style.cssText='font:11px monospace;color:#aaa';panel.append(info);
      const anchor=document.getElementById('bars')||document.getElementById('program');
      if(anchor)anchor.insertAdjacentElement('afterend',panel);else document.body.append(panel);
    }
    panel.querySelector('#psy-harmony-status').textContent=q?.connected?`${h.pitch?h.pitch.name+' / '+h.pitch.hz.toFixed(1)+' Hz': 'PITCH —'}  ·  ${h.chord?'CHORD '+h.chord.name:'CHORD —'}`:'NO ROVE AUDIO';
    panel.querySelector('#psy-harmony-info').textContent=q?.connected?`${q.local?'LOCAL AUDIO':'ROVE BUS'} · ${h.reason} · ${q.harmonic_samples||0} samples · ${((q.nominal_sample_rate||48000)/1000).toFixed(1)} kHz${q.local?'':' nominal'} · focus ${Math.round(h.focus*100)}%`:'Select a playing source in the ROVE launcher.';
    panel.querySelectorAll('[data-chroma]').forEach((el,i)=>el.style.height=100*clamp(h.chroma[i]*2)+'%');
  }
  return {sources,analyze,update,signal,display,reset,attach,input};
})();
