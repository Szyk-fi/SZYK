// PSYCHE pinned preview and quick audio modulation. No external dependencies.
window.PsycheQuick=(function createQuick(){
  const sources=['Audio Bass','Audio Mid','Audio Treble','Audio Energy'];
  const bounded=v=>Number.isFinite(v)?Math.max(0,Math.min(1,v)):0;
  function levels(bands,live,local){
    const a=local?bands:live?.connected?[live.bass,live.mid,live.high]:[0,0,0];
    return [0,1,2].map(i=>bounded(a?.[i]));
  }
  function signal(name,bands,live,local){
    const a=levels(bands,live,local),i=sources.indexOf(name);
    return i===3?a.reduce((s,v)=>s+v,0)/3:a[i]||0;
  }
  function delta(r,value){
    return (sources.includes(r.mod)?bounded(value):2*bounded(value)-1)*r.depth;
  }
  function route(n,target,source,depth){
    if(!n||n.type==='delay'||!sources.includes(source)||!Number.isInteger(target)||target<0||target>5||!Number.isFinite(depth)||Math.abs(depth)>100)throw Error('Invalid audio route');
    const slots=[n,...(n.routes||[])];
    let index=slots.findIndex(r=>sources.includes(r.mod)&&r.target===target);
    if(index<0)index=slots.findIndex(r=>r.mod==='Off');
    if(index<0&&slots.length<3)index=slots.length;
    if(index<0)throw Error('All three routes are occupied. Set an existing route to Off first.');
    const values={mod:source,target,depth};
    if(index===0)Object.assign(n,values);
    else{n.routes=n.routes||[];n.routes[index-1]=values;}
    return index;
  }
  function remove(n,target){
    let count=0;
    for(const r of [n,...(n.routes||[])])if(sources.includes(r.mod)&&r.target===target){r.mod='Off';r.depth=0;count++;}
    return count;
  }
  let panel,preview,audioHome,audioControls,api,selection='',target=0,source=sources[0],amount=70,timer,message='';
  const el=id=>document.getElementById(id);
  function node(){return api?.graph.nodes.find(n=>n.id===selection&&n.type!=='delay');}
  function labelsFor(n){
    if(!n)return [];
    return n.type==='fx'?api.labels:api.defs[n.type]?.labels||['Amount'];
  }
  function prefer(n){
    const a=labelsFor(n);
    const i=a.findIndex(v=>/motion|speed|time scale|rotation|phase|frequency|growth|intensity/i.test(v));
    return n?.type==='fx'?1:Math.max(0,i);
  }
  function refresh(){
    if(!panel||!api)return;
    const modular=el('app').classList.contains('graphMode');
    panel.hidden=!modular;
    if(audioControls){
      const host=modular?el('psy-quick-input'):audioHome;
      if(audioControls.parentElement!==host){if(modular)host.prepend(audioControls);else host.insertBefore(audioControls,el('bars'));}
    }
    const nodes=api.graph.nodes.filter(n=>n.type!=='delay');
    const old=selection;
    if(api.selected&&api.selected!==api.lastSelected&&nodes.some(n=>n.id===api.selected))selection=api.selected;
    api.lastSelected=api.selected;
    if(!nodes.some(n=>n.id===selection))selection=nodes[0]?.id||'';
    const n=node();
    if(old!==selection){target=prefer(n);message='';}
    const labels=labelsFor(n);
    if(target>=labels.length)target=0;
    function options(id,list,value){
      const s=el(id);s.replaceChildren();
      for(const [v,t] of list){const o=document.createElement('option');o.value=v;o.textContent=t;s.append(o);}
      s.value=String(value);s.disabled=!list.length;
    }
    options('psy-quick-node',nodes.map(n=>[n.id,api.name(n.id)]),selection);
    options('psy-quick-target',labels.map((l,i)=>[i,l]),target);
    options('psy-quick-source',sources.map(s=>[s,s.replace('Audio ','')]),source);
    el('psy-quick-apply').disabled=!n;
    el('psy-quick-remove').disabled=!n;
    el('psy-quick-amount').value=String(amount);
    el('psy-quick-value').textContent=(amount>0?'+':'')+amount+'%';
    el('psy-quick-message').textContent=message;
    meter();
  }
  function meter(){
    if(!api||!panel||panel.hidden)return;
    let input=api.read();
    const vals=levels(input.bands,input.live,input.local);
    const v=signal(source,input.bands,input.live,input.local);
    el('psy-quick-meter').value=v;el('psy-quick-level').textContent=Math.round(v*100)+'%';
    const title=input.local?'LOCAL AUDIO / PLAYING':input.live?.connected?'ROVE / '+input.live.source:'NO AUDIO — import a track and press Play, or select a playing ROVE source.';
    el('psy-quick-state').textContent=title;
    el('psy-quick-bands').textContent='BASS '+Math.round(vals[0]*100)+' · MID '+Math.round(vals[1]*100)+' · TREBLE '+Math.round(vals[2]*100);
    const n=node();
    if(!n){el('psy-quick-route').textContent='Add a visual module first.';return;}
    const r=[n,...(n.routes||[])].find(r=>sources.includes(r.mod)&&r.target===target);
    let status=n.on?'':' · MODULE BYPASSED';
    if(!api.reachable(n.id))status+=' · NOT CONNECTED TO PROGRAM OUT';
    if(input.paused)status+=' · PREVIEW FROZEN';
    el('psy-quick-route').textContent=(r?`${r.mod.replace('Audio ','')} → ${labelsFor(n)[target]} / ${r.depth>0?'+':''}${r.depth}%`:'No quick audio route on this parameter')+status;
  }
  function mount(graph,selected,name,defs,labels,edit,read,reachable){
    api={graph,selected,name,defs,labels,edit,read,reachable,lastSelected:api?.selected};
    if(!panel){
      const output=el('output'), monitor=output?.closest('.monitor'), mon=monitor?.previousElementSibling, modular=el('modular');
      if(!monitor||!modular)return;
      preview=document.createElement('div');preview.id='psy-pinned-preview';
      monitor.before(preview);if(mon?.classList.contains('mon'))preview.append(mon);preview.append(monitor);
      const style=document.createElement('style');style.textContent=`
#app.graphMode #psy-pinned-preview{position:sticky;top:0;z-index:25;background:#000;padding:8px 0 10px;border-bottom:1px solid #444;max-width:850px;margin:0 auto}
#app.graphMode #psy-pinned-preview #output{width:100%;height:auto;max-height:34vh;object-fit:contain}
#app.graphMode #psy-pinned-preview .monitor{background:#000}
#psy-quick[hidden]{display:none!important}
#psy-quick{max-width:850px;margin:12px auto;padding:12px;border:1px solid #444;background:#090909;color:#eee}
#psy-quick h2{margin:0 0 8px}#psy-quick .qgrid{display:grid;grid-template-columns:repeat(auto-fit,minmax(125px,1fr));gap:8px}
#psy-quick label.qfield{display:flex;flex-direction:column;gap:5px;font:10px monospace;color:#aaa;min-width:0}#psy-quick select{width:100%;min-width:0}
#psy-quick .qrow{display:flex;flex-wrap:wrap;gap:8px;align-items:center;margin:8px 0}
#psy-quick meter{flex:1;min-width:80px;height:12px;accent-color:#d4fc59}#psy-quick meter::-webkit-meter-optimum-value{background:#d4fc59}
#psy-quick-apply{background:#d4fc59;color:#000;font-weight:600}#psy-quick-message{min-height:14px;color:#d4fc59}#psy-quick-route{color:#ddd}
#psy-quick-state{overflow-wrap:anywhere}#psy-quick .audio{margin:8px 0}#psy-quick-amount{min-width:120px;flex:1}#psy-quick .qrow input[type=range]{width:auto}
@media(max-height:500px){#app.graphMode #psy-pinned-preview #output{max-height:28vh}}
`;document.head.append(style);
      panel=document.createElement('section');panel.id='psy-quick';
      panel.innerHTML=`<h2>Audio → image</h2><small id="psy-quick-state" role="status">Waiting for audio</small><div id="psy-quick-input"></div><div class="qrow"><meter id="psy-quick-meter" min="0" max="1" value="0" aria-label="Selected audio signal"></meter><output id="psy-quick-level">0%</output><small id="psy-quick-bands"></small></div><div class="qgrid"><label class="qfield">MODULE<select id="psy-quick-node"></select></label><label class="qfield">PARAMETER<select id="psy-quick-target"></select></label><label class="qfield">AUDIO SIGNAL<select id="psy-quick-source"></select></label></div><div class="qrow"><label for="psy-quick-amount">AMOUNT</label><input id="psy-quick-amount" type="range" min="-100" max="100" step="1" value="70"><output id="psy-quick-value">+70%</output><button id="psy-quick-apply">APPLY AUDIO</button><button id="psy-quick-remove">REMOVE ROUTE</button></div><small id="psy-quick-route"></small><p id="psy-quick-message" role="status"></p><small>Audio adds to the chosen parameter (silence leaves its base value unchanged). Negative amount reverses the response. Existing modulation routes are preserved. Lower the base parameter if the result clips at 100%. The original audio-band selector controls rack audio depth, not these explicit routes.</small>`;
      modular.before(panel);
      audioControls=el('audioFile')?.closest('.audio');audioHome=audioControls?.parentElement;
      el('psy-quick-node').onchange=e=>{selection=e.target.value;target=prefer(node());message='';refresh();};
      el('psy-quick-target').onchange=e=>{target=+e.target.value;message='';refresh();};
      el('psy-quick-source').onchange=e=>{source=e.target.value;meter();};
      el('psy-quick-amount').oninput=e=>{amount=+e.target.value;el('psy-quick-value').textContent=(amount>0?'+':'')+amount+'%';};
      el('psy-quick-apply').onclick=()=>{
        const n=node();if(!n)return;
        try{route(JSON.parse(JSON.stringify(n)),target,source,amount);}catch(e){message=e.message;refresh();return;}
        const id=n.id;const ok=api.edit(g=>route(g.nodes.find(x=>x.id===id),target,source,amount),false);
        message=ok?'Audio route applied. Play audio to see the response.':'Could not apply route.';refresh();
      };
      el('psy-quick-remove').onclick=()=>{const n=node();if(!n)return;const id=n.id;const ok=api.edit(g=>remove(g.nodes.find(x=>x.id===id),target),false);message=ok?'Quick audio route removed.':'Could not remove route.';refresh();};
      timer=setInterval(meter,100);
    }
    refresh();
  }
  return {sources,levels,signal,delta,route,remove,mount};
})();
