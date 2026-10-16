/* Chordsmith: play full, voice-led chords from the pads. The bottom two rows are the chords of the key; hold
   pads in the top two rows to change them (7th, sus4, add9, flip, 6th, power, 5 bass, wide). The chord
   theory is ported from the app: the same degrees, names and voice-leading search. */
(() => {
  'use strict';
  const R = window.ROVE, A = R.audio, { c565, blend } = R;
  const NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];
  const MAJOR = [0, 2, 4, 5, 7, 9, 11], MINOR = [0, 2, 3, 5, 7, 8, 10];
  const MODS = ['7th', 'sus4', 'add9', 'flip', '6th', 'power', '5 bass', 'wide'];
  const STYLES = ['Pad', 'Strum', 'Arp up', 'Arp up-down', 'Pulse'], TONES = ['Harp', 'Soft', 'Organ', 'Marimba', 'Glock'];
  const NUM_MAJ = ['I', 'ii', 'iii', 'IV', 'V', 'vi', 'vii°', 'bVII'], NUM_MIN = ['i', 'ii°', 'III', 'iv', 'v', 'VI', 'VII', 'bVII'];
  const LOW = 52, HIGH = 79;
  const sn = (scale, i) => scale[((i % 7) + 7) % 7] + 12 * Math.floor(i / 7);
  const FLATS = ['C', 'Db', 'D', 'Eb', 'E', 'F', 'F#', 'G', 'Ab', 'A', 'Bb', 'B'];
  const pcName = (n) => FLATS[((n % 12) + 12) % 12];
  const padDegree = (p) => (p >= 8 ? (p >= 12 ? p - 12 : p - 4) : null);

  function build(key, minor, degree, mods) {
    const scale = minor ? MINOR : MAJOR; let root, third, fifth;
    if (degree === 7) { root = key + 10; third = 4; fifth = 7; } else { const r = sn(scale, degree); root = key + r; third = sn(scale, degree + 2) - r; fifth = sn(scale, degree + 4) - r; }
    if (mods[3]) { third = third === 4 ? 3 : 4; if (fifth === 6) fifth = 7; }
    const iv = [0];
    if (mods[5]) iv.push(7);
    else {
      iv.push(mods[1] ? 5 : third); iv.push(fifth);
      if (mods[0]) iv.push((degree === 7 ? 10 : sn(scale, degree + 6) - sn(scale, degree) + 120) % 12);
      if (mods[4]) iv.push(9);
      if (mods[2]) iv.push(14);
    }
    return [((root % 12) + 12) % 12, iv];
  }
  function name(root, iv, mods) {
    const r = pcName(root); if (mods[5]) return `${r}5`;
    const third = iv[1] ?? 4, fifth = iv[2] ?? 7; let s = third === 5 ? `${r}sus4` : third === 3 && fifth === 6 ? `${r}dim` : third === 3 ? `${r}m` : r;
    const sev = iv.find((i) => i === 10 || i === 11);
    if (sev != null) { s += sev === 11 ? 'maj7' : '7'; if (third === 3 && sev === 11) s = s.replace('mmaj7', 'm(maj7)'); }
    if (iv.includes(9)) s += '6'; if (iv.includes(14)) s += '(add9)'; return s;
  }
  const movement = (v, prev) => v.reduce((a, x) => a + Math.min(...prev.map((b) => Math.abs(x - b))), 0) + Math.abs(v.length - prev.length) * 2;
  const spread = (v, wide) => { if (wide && v.length >= 3) { v[1] += 12; v.sort((a, b) => a - b); } return v; };
  function voice(pcs, prev, wide) {
    const n = pcs.length;
    if (!prev.length) {
      const d = (((pcs[0] - 60) % 12) + 12) % 12, base = 60 + d - (d > 5 ? 12 : 0), v = []; let last = base - 1;
      pcs.forEach((pc) => { let x = last + 1 + ((((pc - (last + 1)) % 12) + 12) % 12); if (!v.length) x = base; v.push(x); last = x; });
      return spread(v, wide);
    }
    let best = null;
    for (let rot = 0; rot < n; rot++) {
      const order = Array.from({ length: n }, (_, k) => pcs[(rot + k) % n]);
      for (let start = LOW; start <= HIGH; start++) {
        if (((start % 12) + 12) % 12 !== ((order[0] % 12) + 12) % 12) continue;
        const v = [start]; order.slice(1).forEach((pc) => { const last = v[v.length - 1]; v.push(last + 1 + ((((pc - (last + 1)) % 12) + 12) % 12)); });
        if (v[v.length - 1] > HIGH + 4) continue;
        const cost = movement(v, prev); if (!best || cost < best[0]) best = [cost, v];
      }
    }
    return spread(best ? best[1] : [], wide);
  }

  R.registerApp({
    id: 'chordsmith', name: 'Chordsmith', category: 'instrument',
    desc: 'Play full, voice-led chords from the pads: the chords of a key on the bottom rows, modifiers on the top.',
    create(os) {
      const ch = A.channel('Chordsmith');
      const inst = { view: 'full', ch, key: 0, minor: false, row: 0, style: 1, tone: 0, strum: 22, tempo: 100, bass: 1, mods: Array(8).fill(false), prevNotes: [], cur: null, history: [], held: new Set(), touchPad:null, voices: [], flash: 0 };
      const ROWS = ['Plays', 'Sound', 'Key', 'Mode', 'Style', 'Strum', 'Tempo', 'Bass'];
      const value = (r) => ({ Plays: 'Own sound', Sound: TONES[inst.tone], Key: pcName(inst.key), Mode: inst.minor ? 'minor' : 'major', Style: STYLES[inst.style], Strum: `${inst.strum} ms`, Tempo: `${inst.tempo} bpm`, Bass: ['off', 'low', 'lower'][inst.bass] }[r]);
      const change = (d) => {
        const r = ROWS[inst.row];
        if (r === 'Sound') inst.tone = (inst.tone + d + 5) % 5; else if (r === 'Key') inst.key = (inst.key + d + 12) % 12; else if (r === 'Mode') inst.minor = !inst.minor;
        else if (r === 'Style') inst.style = (inst.style + d + 5) % 5; else if (r === 'Strum') inst.strum = Math.max(4, Math.min(120, inst.strum + d * 4)); else if (r === 'Tempo') inst.tempo = Math.max(40, Math.min(220, inst.tempo + d * 2));
        else if (r === 'Bass') inst.bass = (inst.bass + d + 3) % 3;
      };
      const numeral = (d) => (inst.minor ? NUM_MIN : NUM_MAJ)[d];
      const ensure = () => { if (!inst.bus && A.ctx) { inst.bus = A.gain(1); inst.bus.connect(inst.ch.input); inst.ch.setSend(0.28); } };

      function strike(notes, t, vel, hold) {
        const tone = inst.tone, v = [];
        notes.forEach((m, i) => {
          const f = A.midiHz(m), tt = t + (inst.style === 1 ? i * inst.strum / 1000 : 0);
          if (tone === 0) v.push(A.pluckVoice(inst.bus, tt, f, vel * 0.8, { damp: 0.3, t60: 2.4, level: 0.8 }));
          else if (tone === 1) v.push(A.subVoice(inst.bus, tt, f, vel, { wave: 'sawtooth', mix2: 0.8, detune: 12, cutoff: 1400, res: 0.6, atk: 0.25, dec: 0.5, sus: 0.8, rel: 0.6, level: 0.16 }));
          else if (tone === 2) v.push(A.subVoice(inst.bus, tt, f, vel, { wave: 'square', mix2: 0.5, wave2: 'sine', detune: 0, cutoff: 3500, res: 0.4, atk: 0.01, dec: 0.1, sus: 1, rel: 0.08, level: 0.18 }));
          else if (tone === 3) v.push(A.fmVoice(inst.bus, tt, f, vel, { rc: 1, r1: 4, r2: 10, i1: 0.5, i2: 0.2, decay: 0.7, atk: 0.002, level: 0.5 }));
          else v.push(A.fmVoice(inst.bus, tt, f, vel, { rc: 1, r1: 3.5, r2: 7, i1: 1.1, i2: 0.4, decay: 1.8, atk: 0.002, level: 0.4 }));
        });
        return v;
      }
      function play(d) {
        ensure(); const [root, iv] = build(inst.key, inst.minor, d, inst.mods), pcs = iv.map((i) => root + i);
        const notes = voice(pcs, inst.prevNotes, inst.mods[7]); inst.prevNotes = notes;
        const label = name(root, iv, inst.mods); inst.cur = { d, notes, label, bass: inst.bass ? 24 + root + (inst.bass === 2 ? 0 : 12) : null };
        inst.history.unshift(label); inst.history = inst.history.slice(0, 8);
        const all = inst.cur.bass != null ? [inst.cur.bass + 12, ...notes] : notes;
        stopVoices(); const t = A.T() + 0.003;
        if (inst.style === 0 || inst.style === 1) inst.voices = strike(all, t, 0.85, true);
        else {
          let k = 0, dir = 1; inst.voices = [];
          inst.arp = new A.Scheduler(() => 60 / inst.tempo / (inst.style === 4 ? 2 : 4), (s, tt) => {
            if (inst.style === 4) { strike(notes, tt, 0.6); return; }
            const seq = notes; let i; if (inst.style === 2) i = k++ % seq.length; else { i = Math.max(0, Math.min(seq.length - 1, k)); k += dir; if (k >= seq.length - 1) dir = -1; if (k <= 0) dir = 1; }
            strike([seq[i]], tt, 0.7);
          }); inst.arp.start();
          if (inst.cur.bass != null) inst.voices = strike([inst.cur.bass + 12], t, 0.8);
        }
      }
      function stopVoices() { if (inst.arp) { inst.arp.stop(); inst.arp = null; } inst.voices.forEach((v) => v && v.stop && v.stop(A.T())); inst.voices = []; }

      inst.tick = (inp) => {
        if (inp.navY) inst.row = Math.max(0, Math.min(ROWS.length - 1, inst.row + Math.sign(inp.navY)));
        if (inp.navX) change(Math.sign(inp.navX));
        const ptr=inp.ptr;
        if(ptr?.type==='down') {
          if(ptr.x<208&&ptr.y>=42&&ptr.y<298){inst.row=Math.min(7,Math.floor((ptr.y-42)/32));inst.drag={x:ptr.x};}
          else if(ptr.x>=226&&ptr.x<626&&ptr.y>=210&&ptr.y<322) inst.touchPad=Math.floor((ptr.y-210)/28)*4+Math.floor((ptr.x-226)/100);
        }
        if(ptr?.type==='move'&&inst.drag){const d=Math.trunc((ptr.x-inst.drag.x)/12);if(d){change(d);inst.drag.x=ptr.x;}}
        const previous=inst.touchPrev;
        if(ptr&&(ptr.type==='up'||ptr.type==='cancel')) {inst.touchPad=null;inst.drag=null;}
        inp={...inp,held:inp.held.slice(),down:inp.down.slice(),up:inp.up.slice()};
        if(inst.touchPad!=null)inp.held[inst.touchPad]=true;
        if(previous!==inst.touchPad){if(previous!=null)inp.up[previous]=true;if(inst.touchPad!=null)inp.down[inst.touchPad]=true;}inst.touchPrev=inst.touchPad;
        for (let p = 0; p < 8; p++) inst.mods[p] = inp.held[p];
        inp.down.forEach((d, p) => { const deg = padDegree(p); if (d && deg != null && A.ctx) { inst.degHeld = p; play(deg); } });
        inp.up.forEach((u, p) => { if (u && inst.degHeld === p) { stopVoices(); inst.degHeld = null; } });
      };
      inst.draw = (fb) => {
        const S=R.slint,pal=S.pal('#181e2c','#f1ecdf','#f4c77d','#a5aec1');inst.pal=pal;S.chrome(fb,pal,'Chordsmith','HARMONY');
        ROWS.forEach((r,i)=>{const y=42+i*32,on=i===inst.row;fb.rr(12,y,196,29,6,R.rgba(pal.ink,on?0.12:0.035),on?pal.accent:R.rgba(pal.ink,0.12));fb.ttf(r,21,y+12,10,pal.dim);fb.ttf(value(r),198,y+23,12,pal.ink,{align:'right',maxW:135});});
        fb.rr(220,42,410,158,10,R.rgba(pal.ink,0.04),R.rgba(pal.ink,0.14));fb.ttf('CURRENT HARMONY',236,65,11,pal.dim);fb.ttf(inst.degHeld!=null&&inst.cur?inst.cur.label:'Play a chord',236,104,29,pal.accent,{family:'sans',weight:700});
        const notes=inst.degHeld!=null&&inst.cur?inst.cur.notes:[];S.keys(fb,pal,236,125,376,60,Object.fromEntries(notes.map(n=>[n%12,true])));
        for(let p=0;p<16;p++){const x=226+(p%4)*100,y=210+Math.floor(p/4)*28,d=padDegree(p),on=d!=null?inst.degHeld===p:inst.mods[p];let label=MODS[p];if(d!=null){const[r,iv]=build(inst.key,inst.minor,d,Array(8).fill(false));label=`${numeral(d)} ${name(r,iv,Array(8).fill(false))}`;}fb.rr(x,y,96,25,5,on?pal.accent:R.rgba(pal.ink,0.07),R.rgba(pal.ink,0.2));fb.ttf(label,x+48,y+17,11,on?pal.bg:pal.ink,{align:'center',maxW:90});}

      };
      inst.touchPadAt=p=>p.x>=226&&p.x<626&&p.y>=210&&p.y<322?Math.floor((p.y-210)/28)*4+Math.floor((p.x-226)/100):null;
      inst.leave = () => { stopVoices(); inst.touchPad=inst.touchPrev=null;inst.degHeld=null;inst.mods.fill(false); };
      inst.ledStates = () => Array.from({ length: 16 }, (_, p) => { const d = padDegree(p); return d != null ? (inst.cur && inst.cur.d === d && inst.degHeld != null ? 4 : [0, 2, 5].includes(d) ? 3 : [1, 3].includes(d) ? 1 : 2) : (inst.mods[p] ? 4 : 0); });
      inst.speak = () => `Chordsmith. Key ${pcName(inst.key)} ${inst.minor ? 'minor' : 'major'}. ${inst.cur ? `Chord ${inst.cur.label}.` : ''}`;
      return inst;
    },
  });
})();
