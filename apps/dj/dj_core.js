/* ROVE DJ analysis and arrangement core. No browser dependencies. */
(function(root){
'use strict';
const clamp=(x,a,b)=>Math.max(a,Math.min(b,x));
const wrap=(x,m)=>((x%m)+m)%m;
const palettes={DNA:['#ff655b','#d4fc59','#53dfcf'],Ember:['#ca4934','#e7b662','#f0d7b4'],Ice:['#315fc2','#53dfcf','#eeeeee'],Mono:['#777777','#aaaaaa','#ffffff']};
function analyze(channels,sr,bins=700){
  if(!channels?.length||!Number.isFinite(sr)||sr<=0||!channels[0].length)throw Error('Missing PCM');
  const len=channels[0].length,hop=Math.max(1,Math.floor(sr/12000),Math.ceil(len/12000000)),rate=sr/hop;
  const lows=1-Math.exp(-2*Math.PI*180/rate),mids=1-Math.exp(-2*Math.PI*1800/rate);
  const energies=Array.from({length:bins},()=>[0,0,0]),counts=new Uint32Array(bins),peaks=new Float32Array(bins);
  const env=new Float32Array(Math.min(18000,Math.ceil(len/sr*100))),ecount=new Uint32Array(env.length);
  let l=0,m=0;
  for(let i=0;i<len;i+=hop){
    let x=0,peak=0;for(const c of channels){const v=c[i]||0;x+=v;peak=Math.max(peak,Math.abs(v))}x/=channels.length;
    l+=lows*(x-l);m+=mids*(x-m);
    const b=Math.min(bins-1,Math.floor(i*bins/len)),mid=m-l,high=x-m;
    energies[b][0]+=l*l;energies[b][1]+=mid*mid;energies[b][2]+=high*high;counts[b]++;peaks[b]=Math.max(peaks[b],peak);
    const t=Math.floor(i/sr*100);if(t<env.length){env[t]+=Math.abs(l)*.65+Math.abs(x)*.35;ecount[t]++}
  }
  for(let i=0;i<env.length;i++)env[i]/=Math.max(1,ecount[i]);
  let tonal=energies.map((e,i)=>e.map(v=>Math.sqrt(v/Math.max(1,counts[i]))));
  return {peaks,tonal,tempo:estimateTempo(env),duration:len/sr};
}
function estimateTempo(env){
  if(env.length<400)return {bpm:null,confidence:0,offset:0};
  const onset=Array.from(env,(v,i)=>Math.max(0,v-(env[Math.max(0,i-2)]||0)));
  const mean=onset.reduce((s,v)=>s+v,0)/onset.length;
  let variance=onset.reduce((s,v)=>s+(v-mean)**2,0);
  if(variance<1e-8)return {bpm:null,confidence:0,offset:0};
  let best=-1,lag=0;
  for(let k=33;k<=100;k++){
    let sum=0,a=0,b=0;for(let i=k;i<onset.length;i++){let x=onset[i]-mean,y=onset[i-k]-mean;sum+=x*y;a+=x*x;b+=y*y}
    let score=sum/Math.sqrt(Math.max(1e-12,a*b));
    // prefer the musically useful central tempo only as a weak tie-break
    score-=.025*Math.abs(6000/k-120)/60;
    if(score>best){best=score;lag=k}
  }
  if(best<.19||!lag)return {bpm:null,confidence:clamp(best,0,1),offset:0};
  let phase=0,strength=-1;
  for(let p=0;p<lag;p++){let s=0,n=0;for(let i=p;i<onset.length;i+=lag){s+=onset[i];n++}s/=Math.max(1,n);if(s>strength){strength=s;phase=p}}
  return {bpm:Math.round(60000/lag)/10,confidence:clamp(best,0,1),offset:phase/100};
}
function beatPosition(time,bpm,anchor=0){return bpm>0?(time-anchor)*bpm/60:0}
function alignTime(time,bpm,anchor,refTime,refBpm,refAnchor){
  if(!(bpm>0&&refBpm>0))return time;
  const phase=wrap(beatPosition(refTime,refBpm,refAnchor),1),current=beatPosition(time,bpm,anchor);
  return anchor+(Math.round(current-phase)+phase)*60/bpm;
}
function phraseTime(index,bpm,anchor=0,bars=8){return anchor+index*bars*4*60/bpm}
function faderSide(side,g){return side==='THRU'?1:side==='A'?g[0]:g[1]}
function validateCurve(p){
 if(!Array.isArray(p)||p.length!==2||p.some(a=>!Array.isArray(a)||a.length!==5||a.some(v=>!Number.isFinite(v)||v<0||v>100)))throw Error('Invalid crossfader curve');
 return p.map(a=>a.slice());
}
function customFader(x,p){const a=validateCurve(p),u=clamp(x,0,1)*4,i=Math.min(3,Math.floor(u)),f=u-i;return a.map(r=>(r[i]*(1-f)+r[i+1]*f)/100)}
function validateSession(x){
 if(!x||x.format!=='rove.dj.session'||x.version!==1||!Array.isArray(x.decks)||x.decks.length!==4||!Object.hasOwn(palettes,x.palette)||!['equal','linear','cut','custom'].includes(x.curve)||!Number.isFinite(x.cross)||x.cross<0||x.cross>100||!Number.isFinite(x.master)||x.master<0||x.master>100)throw Error('Invalid session');
 const decks=x.decks.map((d,i)=>{
   if(!d||d.id!=='abcd'[i]||!(d.track===null||typeof d.track==='string'&&d.track.length<=1024)||!Number.isFinite(d.bpm)||d.bpm<0||d.bpm>300||!Number.isFinite(d.anchor)||d.anchor<0||d.anchor>86400||!Number.isFinite(d.rate)||d.rate<.5||d.rate>2||!['A','B','THRU'].includes(d.side)||typeof d.keyLock!=='boolean'||!Array.isArray(d.cues)||d.cues.length!==8||d.cues.some(v=>v!==null&&(!Number.isFinite(v)||v<0||v>86400))||!Number.isFinite(d.gain)||d.gain<0||d.gain>100||!Array.isArray(d.eq)||d.eq.length!==3||d.eq.some(v=>!Number.isFinite(v)||v<-24||v>6))throw Error('Invalid deck session');
   return {id:d.id,track:d.track,bpm:d.bpm,anchor:d.anchor,rate:d.rate,side:d.side,keyLock:d.keyLock,cues:d.cues.slice(),gain:d.gain,eq:d.eq.slice()};
 });
 return {format:x.format,version:1,decks,palette:x.palette,curve:x.curve,cross:x.cross,master:x.master,custom:validateCurve(x.custom),pattern:validatePattern(x.pattern),arrangement:validateArrangement(x.arrangement)};
}
function grain(pcm,sr,position,direction,seconds=.055){
  const n=Math.max(1,Math.round(sr*seconds)),out=new Float32Array(n),start=Math.round(position*sr),sign=direction<0?-1:1;
  for(let i=0;i<n;i++){let idx=start+i*sign;let envelope=Math.min(1,i/Math.max(1,sr*.004),(n-1-i)/Math.max(1,sr*.006));out[i]=(pcm[idx]||0)*Math.max(0,envelope)}
  return out;
}
const actions=['play','pause','cue','seek','gain','rate','cross','master'];
function validateArrangement(x){
  if(!x||x.format!=='rove.dj.arrangement'||x.version!==1||!Array.isArray(x.events)||x.events.length>4096)throw Error('Invalid arrangement');
  const events=x.events.map(e=>{
    if(!e||!Number.isFinite(e.time)||e.time<0||e.time>14400||!actions.includes(e.action)||!['a','b','c','d','master'].includes(e.deck)||!Number.isFinite(e.value))throw Error('Invalid event');
    if(['cross','master'].includes(e.action)?e.deck!=='master':e.deck==='master')throw Error('Invalid target');
    if(e.action==='cue'&&(!Number.isInteger(e.value)||e.value<0||e.value>7))throw Error('Invalid cue');
    if(['gain','cross','master'].includes(e.action)&&(e.value<0||e.value>100))throw Error('Invalid level');
    if(e.action==='rate'&&(e.value<.5||e.value>2))throw Error('Invalid rate');
    if(e.action==='seek'&&(e.value<0||e.value>86400))throw Error('Invalid seek');
    return {time:e.time,deck:e.deck,action:e.action,value:e.value};
  }).sort((a,b)=>a.time-b.time);
  return {format:'rove.dj.arrangement',version:1,events};
}
function validatePattern(x){
  if(!x||x.format!=='rove.dj.pattern'||x.version!==1||!Number.isFinite(x.bpm)||x.bpm<40||x.bpm>240||!Array.isArray(x.steps)||x.steps.length!==8||x.steps.some(r=>!Array.isArray(r)||r.length!==16||r.some(v=>typeof v!=='boolean')))throw Error('Invalid pattern');
  return {format:x.format,version:1,bpm:x.bpm,steps:x.steps.map(r=>r.slice())};
}
const api={palettes,analyze,estimateTempo,beatPosition,alignTime,phraseTime,faderSide,customFader,validateCurve,validateSession,grain,validateArrangement,validatePattern,actions,wrap};
if(typeof module!=='undefined')module.exports=api;else root.RoveDJCore=api;
})(typeof window==='undefined'?this:window);
