// PSYCHE performance automation. No external dependencies.
window.PsychePerformance=(function createPerformance() {
  const size=64, count=4, maxPage=3;
  const freshLane=()=>({node:'',type:'',mode:null,target:0,values:Array(size).fill(null)});
  const fresh=()=>({version:1,enabled:false,lanes:Array.from({length:count},freshLane)});
  function validate(p) {
    if(p===undefined)return;
    if(!p||p.version!==1||typeof p.enabled!=='boolean'||!Array.isArray(p.lanes)||p.lanes.length!==count)throw Error('Invalid performance lanes');
    for(const l of p.lanes){
      if(!l||typeof l.node!=='string'||(l.node!==''&&!/^n[0-9]{1,6}$/.test(l.node))||typeof l.type!=='string'||l.type.length>40||!(l.mode===null||Number.isInteger(l.mode)&&l.mode>=0&&l.mode<100)||!Number.isInteger(l.target)||l.target<0||l.target>5||!Array.isArray(l.values)||l.values.length!==size||!l.values.every(v=>v===null||Number.isFinite(v)&&v>=0&&v<=100))throw Error('Invalid performance lane');
    }
  }
  function position(fallback, follow, q, received, now) {
    if(!follow)return Number.isFinite(fallback)?Math.max(0,fallback):0;
    if(!q||!Number.isFinite(q.clock_beat)||q.clock_beat<0)return 0;
    // Do not advance indefinitely if the server disappears. No compensation
    // for HTTP round trip or render latency is claimed.
    const delta=q.clock_running&&Number.isFinite(q.clock_bpm)&&Number.isFinite(received)?Math.min(100,Math.max(0,now-received))*Math.max(0,q.clock_bpm)/60000:0;
    return q.clock_beat+delta;
  }
  const step=(beat,n=size)=>((Math.floor(Math.max(0,beat)*4)%n)+n)%n;
  const fraction=(beat)=>((beat%1)+1)%1;
  function locked(p,n,target,beat,base){
    if(!p?.enabled)return base;
    let v=base;
    for(const l of p.lanes){
      if(l.node!==n.id||l.type!==n.type||l.mode!==(n.type==='fx'?n.mode:null)||l.target!==target)continue;
      const x=l.values[step(beat)];if(x!==null)v=x;
    }
    return v;
  }
  let follow=true,page=0,current=null, panel=null, lastIndex=-1;
  const beat=fallback=>position(fallback,follow,window.ROVE_PSY_FEATURES,window.ROVE_PSY_FEATURES_RECEIVED,performance.now());
  function mount(graph, getName, defs, labels, fallback){
    current={graph,getName,defs,labels,fallback};
    if(!panel){
      const anchor=document.getElementById('gSteps');
      if(!anchor)return;
      panel=document.createElement('section');panel.id='psy-performance';
      anchor.parentElement.insertAdjacentElement('afterend',panel);
      const style=document.createElement('style');style.textContent='#psy-performance{border:1px solid #444;padding:12px;margin:12px 0;background:#080808;color:#eee}#psy-performance h3{margin:0;font:600 14px system-ui}#psy-performance .perfbar{display:flex;flex-wrap:wrap;gap:6px;align-items:center;margin:8px 0}#psy-performance .perflane{border-top:1px solid #333;padding:8px 0}#psy-performance .perfsteps{display:grid;grid-template-columns:repeat(16,minmax(26px,1fr));gap:3px;overflow-x:auto}#psy-performance .perfsteps button{min-width:26px;padding:7px 1px;font:10px monospace;border-color:#333}#psy-performance .perfsteps button[data-filled=true]{color:#d4fc59;border-color:#768b35}#psy-performance .perfsteps button.playhead{outline:2px solid #53dfcf;outline-offset:-2px}#psy-performance input[type=number]{width:60px;background:#111;color:#fff;border:1px solid #444;padding:5px}#psy-performance small{color:#999}#psy-performance .perfhead{display:flex;justify-content:space-between;align-items:center;gap:6px}#psy-performance .perfhead output{font:11px monospace;color:#d4fc59}';document.head.appendChild(style);
      const header=document.createElement('div');header.className='perfhead';const h=document.createElement('h3');h.textContent='PERFORMANCE / PARAMETER LOCKS';const status=document.createElement('output');status.id='psy-perf-status';header.append(h,status);panel.append(header);
      const content=document.createElement('div');content.id='psy-perf-content';panel.append(content);
      const info=document.createElement('small');info.textContent='64 sixteenths · four independent lanes · — = original value · tap to cycle; selected value can be entered precisely. Locks apply before modulation; last matching lane wins. Graph saves retain locks.';panel.append(info);
      window.setInterval(updateCursor,40);
    }
    render();
  }
  function updateCursor(){
    if(!panel||!current)return;
    const q=window.ROVE_PSY_FEATURES||{}, b=beat(current.fallback()), index=step(b);
    const status=panel.querySelector('#psy-perf-status');
    status.textContent=follow?(Number.isFinite(q.clock_bpm)?`${q.clock_bpm.toFixed(1)} BPM / ${q.clock_running?'RUN':'HOLD'} / BEAT ${b.toFixed(2)}`:'ROVE CLOCK / WAITING'):`LOCAL / BEAT ${b.toFixed(2)}`;
    if(index!==lastIndex){lastIndex=index;for(const btn of panel.querySelectorAll('[data-perf-step]'))btn.classList.toggle('playhead',+btn.dataset.perfStep===index);}
  }
  function render(){
    const {graph,getName,defs,labels}=current;
    let p=graph.performance||fresh();
    const ensure=()=>graph.performance||(graph.performance=fresh());
    const host=panel.querySelector('#psy-perf-content');host.replaceChildren();
    function btn(label,fn,active=false){const b=document.createElement('button');b.textContent=label;b.classList.toggle('active',active);b.onclick=fn;return b;}
    function select(options,value,fn){const el=document.createElement('select');for(const [v,t] of options){const o=document.createElement('option');o.value=v;o.textContent=t;el.append(o);}el.value=String(value);el.onchange=()=>fn(el.value);return el;}
    const controls=document.createElement('div');controls.className='perfbar';
    controls.append(btn(follow?'ROVE SYNC':'LOCAL TEMPO',()=>{follow=!follow;render();},follow),btn(p.enabled?'LOCKS ON':'LOCKS OFF',()=>{const v=ensure();v.enabled=!v.enabled;render();},p.enabled));
    controls.append(btn('PREV 16',()=>{page=Math.max(0,page-1);render();}),btn('NEXT 16',()=>{page=Math.min(maxPage,page+1);render();}));
    const pg=document.createElement('small');pg.textContent=`PAGE ${page+1}/4 · STEPS ${page*16+1}–${page*16+16}`;controls.append(pg);host.append(controls);
    const nodes=graph.nodes.filter(n=>n.type!=='delay');
    for(let i=0;i<count;i++){
      const l=p.lanes[i],n=nodes.find(x=>x.id===l.node&&x.type===l.type&&(x.type!=='fx'||x.mode===l.mode));
      const row=document.createElement('div');row.className='perflane';
      const bar=document.createElement('div');bar.className='perfbar';
      const title=document.createElement('strong');title.textContent=`L${i+1}`;bar.append(title);
      bar.append(select([['','Unassigned'],...nodes.map(x=>[x.id,getName(x.id)+' / '+x.id])],n?.id||'',v=>{const x=nodes.find(x=>x.id===v), lane=ensure().lanes[i];lane.node=v;lane.type=x?.type||'';lane.mode=x?.type==='fx'?x.mode:null;lane.target=0;lane.values=Array(size).fill(null);render();}));
      const names=n?(n.type==='fx'?labels:defs[n.type]?.labels||['Amount']):['Amount'];
      bar.append(select(names.map((s,k)=>[k,s]),l.target,v=>{const lane=ensure().lanes[i];lane.target=+v;render();}));
      let chosen=page*16;
      const edit=document.createElement('input');edit.type='number';edit.min='0';edit.max='100';edit.step='1';edit.placeholder='—';edit.setAttribute('aria-label',`Lane ${i+1} selected step value`);
      const read=document.createElement('small');
      function chosenUi(){const v=(graph.performance||p).lanes[i].values[chosen];edit.value=v===null?'':String(v);read.textContent='STEP '+(chosen+1);}
      bar.append(read,edit,btn('CLEAR STEP',()=>{ensure().lanes[i].values[chosen]=null;refresh();}),btn('CLEAR LANE',()=>{ensure().lanes[i].values.fill(null);refresh();}));
      const steps=document.createElement('div');steps.className='perfsteps';
      function refresh(){for(const b of steps.children){const v=(graph.performance||p).lanes[i].values[+b.dataset.perfStep];b.textContent=v===null?'—':String(Math.round(v));b.dataset.filled=String(v!==null);b.setAttribute('aria-pressed',String(+b.dataset.perfStep===chosen));}chosenUi();}
      edit.onchange=()=>{const v=edit.value.trim();if(v===''||Number.isFinite(+v)){ensure().lanes[i].values[chosen]=v===''?null:Math.max(0,Math.min(100,+v));refresh();}};
      for(let j=page*16;j<page*16+16;j++){
        const b=btn('—',()=>{chosen=j;const vals=ensure().lanes[i].values, v=vals[j];vals[j]=v===null?0:v>=100?null:Math.min(100,v+25);refresh();});b.dataset.perfStep=j;b.setAttribute('aria-label',`Lane ${i+1} step ${j+1}`);steps.append(b);
      }
      row.append(bar,steps);host.append(row);refresh();
    }
    lastIndex=-1;updateCursor();
  }
  return {fresh,validate,position,step,fraction,locked,beat,mount,following:()=>follow};
})();
