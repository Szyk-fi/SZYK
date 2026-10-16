/* Chop browser edition: local audio, exclusive one-shots, arbitrary slice counts,
   banks, manual markers, waveform zoom/pan, armed performance looping and backing beats.
   Rate Sync intentionally reports its pitch change; native pitch-preserving Sync is device-only. */
(() => {
  "use strict";
  const R = window.ROVE,
    A = R.audio,
    S = R.slint,
    { rgba } = R;
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  const P = S.pal("#10182f", "#ecf1ff", "#6f9fff", "#a9b5d9");
  const TABS = ["PLAY", "SLICE", "BANKS", "LOOP", "DRUMS", "LIBRARY"];
  R.registerApp({
    id: "chop",
    name: "Chop",
    category: "instrument",
    desc: "Load audio locally, slice it into pads, build banks and loop your playing.",
    create(os) {
      const i = {
        view: "full",
        pal: P,
        ch: A.channel("Chop"),
        tab: 0,
        entry: null,
        markers: [],
        banks: [{ name: "Bank 1", pads: Array(16).fill(null) }],
        bank: 0,
        bankSerial: 1,
        page: 0,
        count: 16,
        manual: false,
        selected: 0,
        zoom: 1,
        pan: 0,
        voice: null,
        preview: null,
        events: [],
        armed: false,
        recording: false,
        looping: false,
        drums: false,
        backing: null,
        backVoice: null,
        fit: null,
        backFit: null,
        fitPending: null,
        backFitPending: null,
        playRequest: 0,
        backRequest: 0,
        backingBpm: 120,
        beatPattern: 0,
        backingBars: 2,
        drumLevel: 0.55,
        libraryTarget: "sample",
        lastBank: 0,
        bpm: 100,
        sourceBpm: 100,
        bars: 2,
        sync: false,
        status: "Load a drum loop or sample",
        confirm: null,
        hits: [],
        prev: Array(16).fill(false),
        regions: [],
        libSel: 0,
        libScroll: 0,
        editTarget: "sample",
        sliceVersion: 0,
      };
      const fitCache=new WeakMap();let stopEpoch=0;
      const button = (fb, label, x, y, w, h, fn, lit = false) => {
        fb.rr(
          x,
          y,
          w,
          h,
          6,
          lit ? P.accent : rgba(P.ink, 0.065),
          lit ? P.accent : rgba(P.ink, 0.19),
        );
        fb.ttf(label, x + w / 2, y + h * 0.64, 12, lit ? P.bg : P.ink, {
          align: "center",
          weight: 600,
          maxW: w - 8,
        });
        i.regions.push({ label, x, y, w, h, fn });
      };
      const fmt = (t) =>
        t < 1 ? `${Math.round(t * 1000)} ms` : `${t.toFixed(2)} s`;
      function saveEditor() {
        i.banks[i.bank].editor = {
          entry: i.entry,
          markers: i.markers.slice(),
          count: i.count,
          zoom: i.zoom,
          pan: i.pan,
          selected: i.selected,
          sourceBpm: i.sourceBpm,
        };
      }
      function restoreEditor() {
        const e = i.banks[i.bank].editor;
        i.entry = e?.entry || null;
        i.markers = e?.markers.slice() || [];
        i.count = e?.count || 16;
        i.zoom = e?.zoom || 1;
        i.pan = e?.pan || 0;
        i.selected = e?.selected || 0;
        i.sourceBpm = e?.sourceBpm || 100;
      }
      function chooseBacking(e) {
        i.backRequest++;
        i.backFit = null;
        i.backFitPending = null;
        i.backing = e || null;
        i.backVoice?.stop();
        i.backVoice = null;
        if (e) {
          i.backingBpm = (240 * i.backingBars) / e.duration;
          i.status = `Backing: ${e.name}`;
        } else i.status = "Built-in backing beat selected";
      }
      function files(target) {
        i.libraryTarget = target;
        i.tab = 5;
        const current = target === "backing" ? i.backing : i.entry;
        const n = R.library.entries.indexOf(current);
        if (n >= 0) {
          i.libSel = n;
          i.libScroll = Math.max(0, n - 2);
        }
        i.status =
          target === "backing"
            ? "Select a file, then Use backing"
            : "Select a file, then Use sample";
      }
      function auditionFile() {
        const e = R.library.entries[i.libSel];
        i.preview?.stop();
        if (e) {
          i.preview = R.library.play(e, i.ch.input, {
            duration: Math.min(4, e.duration),
          });
          i.status = `Previewing ${e.name}`;
        }
      }
      function load(e) {
        i.playRequest++;
        i.fit = null;
        i.fitPending = null;
        i.entry = e;
        const hint = e.name.match(/(\d{2,3}(?:\.\d+)?)\s*bpm/i);
        if (hint) i.sourceBpm = Number(hint[1]);
        else {
          const expected = (e.duration * i.bpm) / 60,
            beats = [1, 2, 4, 8, 16, 32, 64, 128].reduce((a, b) =>
              Math.abs(a - expected) < Math.abs(b - expected) ? a : b,
            );
          i.sourceBpm = clamp((60 * beats) / e.duration, 30, 240);
        }
        i.zoom = 1;
        i.pan = 0;
        i.selected = 0;
        auto();
        i.status = `${e.name} · ${fmt(e.duration)}`;
      }
      function auto() {
        if (!i.entry) return;
        i.markers = Array.from(
          { length: i.count + 1 },
          (_, n) => (n / i.count) * i.entry.duration,
        );
        i.selected = 0;
        i.sliceVersion++;
        saveEditor();
      }
      function apply() {
        if (!i.entry) return;
        i.voice?.stop();
        const markers = [...new Set(i.markers)].sort((a, b) => a - b);
        if (markers.length < 2) return;
        const n = markers.length - 1;
        i.banks[i.bank].pads = Array.from({ length: n }, (_, p) => ({
          entry: i.entry,sourceBpm:i.sourceBpm,
          start: markers[p],
          end: markers[p + 1],
        }));
        i.count = n;
        saveEditor();
        i.page = 0;
        i.status = `${n} slices assigned to ${i.banks[i.bank].name}`;
        i.tab = 0;
      }
      function oneShot(p,when=A.T(),record=true,override=null,bank=i.bank){
        const pad=override||i.banks[bank]?.pads[p];if(!pad||!A.ctx){i.status='Empty pad · choose a sample and Apply slices';return;}
        const rate=i.sync?i.bpm/(pad.sourceBpm||i.banks[bank]?.editor?.sourceBpm||i.sourceBpm):1,key=rate.toFixed(5);let fit=null;
        if(i.sync&&Math.abs(rate-1)>.0001){fit=fitCache.get(pad.entry)?.get(key);if(!fit){const epoch=stopEpoch,request=record?++i.playRequest:0;i.status='Preparing pitch-preserving tempo match…';R.tempoFit(pad.entry,rate).then(value=>{let cache=fitCache.get(pad.entry);if(!cache){cache=new Map();fitCache.set(pad.entry,cache);}cache.set(key,value);if(stopEpoch!==epoch||(record&&request!==i.playRequest))return;i.status='Tempo match ready · pitch preserved';oneShot(p,Math.max(A.T(),when),record,pad,bank);}).catch(e=>i.status=e.message);return;}}
        i.preview?.stop();i.preview=null;
        if (i.sync && record) {
          const step = 60 / i.bpm / 4;
          i.gridOrigin ??= when;
          when =
            i.gridOrigin +
            Math.ceil((when - i.gridOrigin) / step - 1e-6) * step;
        }
        if (i.armed) {
          i.armed = false;
          i.recording = true;
          i.looping = false;
          i.events = [];
          i.started = when;
          i.status = "● Recording";
        }
        if (i.voice) {
          try {
            i.voice.stop(when);
          } catch (_) {}
        }
        const src = A.ctx.createBufferSource(),
          env = A.gain(0.85),
          factor = fit?.factor||1;
        src.buffer = fit?.entry.buffer||pad.entry.buffer;
        src.playbackRate.value = 1;
        src.connect(env);
        env.connect(i.ch.input);
        const dur = pad.end - pad.start;
        src.start(Math.max(A.T(), when), pad.start * factor, dur * factor);
        src.onended = () => {
          env.disconnect();
          src.disconnect();
        };
        i.voice = src;
        i.lastPad = p;
        i.lastBank = bank;
        i.flashUntil = performance.now() + 120;
        if (record && i.recording)
          i.events.push({
            bank,clip:{...pad},
            pad: p,
            beat: ((when - i.started) * i.bpm) / 60,
          });
      }
      function preview() {
        i.preview?.stop();
        if (!i.entry) return;
        const k = clamp(i.selected, 0, i.markers.length - 2),
          a = i.markers[k],
          b = i.markers[k + 1];
        i.preview = R.library.play(i.entry, i.ch.input, {
          start: a,
          duration: Math.max(0.001, b - a),
        });
      }
      function stop() {stopEpoch++;
        i.playRequest++;
        i.backRequest++;
        i.fitPending = i.backFitPending = null;
        i.voice?.stop();
        i.preview?.stop();
        i.backVoice?.stop();
        i.voice = i.preview = i.backVoice = null;
        i.recording = i.armed = i.looping = i.drums = false;
      }
      function arm() {
        if (i.recording) {
          i.recording = false;
          i.status = `${i.events.length} hits recorded`;
          return;
        }
        i.armed = !i.armed;
        i.status = i.armed
          ? "ARMED · first pad starts recording"
          : "Record cancelled";
      }
      function playLoop() {
        if (i.recording) i.recording = false;
        if (!i.events.length) {
          i.status = "Arm recording, then play your pads";
          return;
        }
        i.looping = !i.looping;if(!i.looping)stopEpoch++;
        i.loopStart = A.T() + 0.04;
        i.loopCycle = 0;
        i.loopEvent = 0;
        if (!i.looping) i.voice?.stop();
        i.status = i.looping ? "● Looping" : "Loop stopped";
      }
      function changeBank(d) {i.playRequest++;
        saveEditor();
        i.bank = clamp(i.bank + d, 0, i.banks.length - 1);
        restoreEditor();
        i.page = 0;
      }
      function demo() {
        if (!A.ctx) return;
        const cached = R.library.entries.find(
          (e) => e.id === "rove-demo-drum-loop",
        );
        if (cached) {
          load(cached);
          i.sourceBpm = 120;
          apply();
          return;
        }
        const sr = A.ctx.sampleRate,
          b = A.ctx.createBuffer(1, sr * 4, sr),
          x = b.getChannelData(0);
        for (let n = 0; n < x.length; n++) {
          const t = n / sr,
            phase = t % 0.5,
            k = Math.floor(t / 0.5),
            f = 48 + 100 * Math.exp(-phase * 35);
          x[n] =
            0.55 * Math.sin(2 * Math.PI * f * phase) * Math.exp(-phase * 18) +
            (k % 2 ? 0.2 : 0) * (Math.random() * 2 - 1) * Math.exp(-phase * 35);
        }
        const entry = {
          id: "rove-demo-drum-loop",
          name: "Demo · Drum loop · 120 BPM.wav",
          buffer: b,
          duration: 4,
        };
        R.library.entries.push(entry);
        R.library.version++;
        load(entry);
        i.sourceBpm = i.bpm = 120;
        apply();
      }
      function requestClear(kind) {
        i.confirm = kind;
      }
      function confirm() {
        if (i.confirm === "delete") {
          if (i.banks.length === 1) i.banks[0].pads = Array(16).fill(null);
          else {
            const deleted = i.bank;
            i.banks.splice(deleted, 1);
            i.events = i.events
              .filter((e) => e.bank !== deleted)
              .map((e) => ({
                ...e,
                bank: e.bank > deleted ? e.bank - 1 : e.bank,
              }));
            i.looping = false;
            i.bank = Math.min(deleted, i.banks.length - 1);
          }
          i.page = 0;
        } else if (i.confirm === "clear") {
          i.banks[i.bank].pads.fill(null);
          i.events = i.events.filter((e) => e.bank !== i.bank);
          i.looping = false;
        } else if (i.confirm === "loop") i.events = [];
        i.voice?.stop();
        restoreEditor();
        i.confirm = null;
        i.status = "Cleared";
      }
      function wave(fb, x, y, w, h, a, b, markers = true) {
        fb.rr(x, y, w, h, 6, rgba(P.ink, 0.025), rgba(P.ink, 0.12));
        if (!i.entry) return;
        const data = i.entry.buffer.getChannelData(0),
          sr = i.entry.buffer.sampleRate,
          g = fb.g;
        g.save();
        g.beginPath();
        g.rect(x, y, w, h);
        g.clip();
        g.strokeStyle = "#b6a5ff";
        g.lineWidth = 1;
        g.beginPath();
        for (let px = 0; px < w; px++) {
          let lo = 1,
            hi = -1;
          const st = clamp(
              Math.floor((a + ((b - a) * px) / w) * sr),
              0,
              data.length - 1,
            ),
            end = clamp(
              Math.ceil((a + ((b - a) * (px + 1)) / w) * sr),
              st + 1,
              data.length,
            ),
            step = Math.max(1, Math.floor((end - st) / 24));
          for (let q = st; q < end; q += step) {
            lo = Math.min(lo, data[q]);
            hi = Math.max(hi, data[q]);
          }
          g.moveTo(x + px, y + h * 0.5 - hi * h * 0.44);
          g.lineTo(x + px, y + h * 0.5 - lo * h * 0.44);
        }
        g.stroke();
        if (markers)
          i.markers.forEach((t, n) => {
            if (t < a || t > b) return;
            const xx = x + ((t - a) / (b - a)) * w;
            fb.rect(
              xx,
              y,
              1,
              h,
              n === i.selected ? P.ink : rgba(P.accent, 0.6),
            );
            if (n < i.markers.length - 1)
              fb.ttf(
                String(n + 1),
                xx + 3,
                y + 12,
                9,
                n === i.selected ? P.ink : P.dim,
              );
          });
        g.restore();
      }
      function waveBounds() {
        const duration = i.entry?.duration || 1,
          span = duration / i.zoom;
        return { a: clamp(i.pan, 0, Math.max(0, duration - span)), span };
      }
      function adjustMarker(delta) {
        if (!i.entry || i.selected === 0 || i.selected >= i.markers.length - 1)
          return;
        const s = 1 / i.entry.buffer.sampleRate;
        i.markers[i.selected] = clamp(
          i.markers[i.selected] + delta,
          i.markers[i.selected - 1] + s,
          i.markers[i.selected + 1] - s,
        );
        i.sliceVersion++;
        saveEditor();
      }
      i.tick = (inp) => {
        if (inp.navY) i.tab = clamp(i.tab + Math.sign(inp.navY), 0, 5);
        if (inp.navX && i.tab === 0) changeBank(Math.sign(inp.navX));
        const p = inp.ptr;
        if (p?.type === "down") {
          if (i.confirm) {
            const r = i.regions.find(
              (r) =>
                p.x >= r.x && p.x < r.x + r.w && p.y >= r.y && p.y < r.y + r.h,
            );
            r?.fn();
          } else if (
            i.tab === 0 &&
            p.x >= 12 &&
            p.x < 628 &&
            p.y >= 190 &&
            p.y < 318
          ) {
            i.touchPad =
              i.page * 16 +
              Math.floor((p.y - 190) / 32) * 4 +
              Math.floor((p.x - 12) / 154);
            oneShot(i.touchPad);
          } else if (
            i.tab === 0 &&
            i.entry &&
            p.x >= 12 &&
            p.x < 628 &&
            p.y >= 114 &&
            p.y < 178
          ) {
            const t = ((p.x - 12) / 616) * i.entry.duration;
            i.selected = Math.max(
              0,
              i.markers.findIndex(
                (m, n) =>
                  n < i.markers.length - 1 && t >= m && t < i.markers[n + 1],
              ),
            );
            preview();
          } else if (
            i.tab === 1 &&
            i.entry &&
            p.x >= 12 &&
            p.x <= 628 &&
            p.y >= 112 &&
            p.y < 226
          ) {
            const b = waveBounds(),
              t = b.a + ((p.x - 12) / 616) * b.span,
              nearest = i.markers.reduce(
                (best, v, n) =>
                  Math.abs(v - t) < Math.abs(i.markers[best] - t) ? n : best,
                0,
              );
            if (i.manual) {
              if (i.markers.length < 129) {
                i.markers.push(clamp(t, 0, i.entry.duration));
                i.markers.sort((a, b) => a - b);
                i.count = i.markers.length - 1;
                i.selected = i.markers.indexOf(t);
                i.sliceVersion++;
              }
            } else if ((Math.abs(i.markers[nearest] - t) / b.span) * 616 < 14) {
              i.selected = nearest;
              i.drag = { kind: "marker" };
            } else i.drag = { kind: "pan", x: p.x, pan: i.pan };
          } else if (i.tab === 1 && i.entry && p.y >= 77 && p.y < 103) {
            const span = waveBounds().span;
            i.pan = clamp(
              ((p.x - 12) / 616) * i.entry.duration - span / 2,
              0,
              i.entry.duration - span,
            );
            i.drag = { kind: "overview" };
          } else if (i.tab === 5 && p.x < 420 && p.y >= 112 && p.y < 304)
            i.libDrag = { y: p.y, scroll: i.libScroll };
          else {
            const r = i.regions.find(
              (r) =>
                p.x >= r.x && p.x < r.x + r.w && p.y >= r.y && p.y < r.y + r.h,
            );
            r?.fn();
          }
        }
        if (p?.type === "move") {
          if (i.drag && i.entry) {
            const b = waveBounds();
            if (i.drag.kind === "marker") {
              const target = b.a + ((p.x - 12) / 616) * b.span;
              adjustMarker(target - i.markers[i.selected]);
            } else if (i.drag.kind === "pan")
              i.pan = clamp(
                i.drag.pan - ((p.x - i.drag.x) / 616) * b.span,
                0,
                i.entry.duration - b.span,
              );
            else
              i.pan = clamp(
                ((p.x - 12) / 616) * i.entry.duration - b.span / 2,
                0,
                i.entry.duration - b.span,
              );
          }
          if (i.libDrag) {
            i.libScroll = clamp(
              i.libDrag.scroll + Math.round((i.libDrag.y - p.y) / 38),
              0,
              Math.max(0, R.library.entries.length - 5),
            );
            if (Math.abs(p.y - i.libDrag.y) > 8) i.libDrag.moved = true;
          }
        }
        if (p && (p.type === "up" || p.type === "cancel")) {
          if (p.type === "up" && i.libDrag && !i.libDrag.moved) {
            i.libSel = clamp(
              i.libScroll + Math.floor((p.y - 112) / 38),
              0,
              R.library.entries.length - 1,
            );
            i.status = R.library.entries[i.libSel]?.name || "No file selected";
          }
          i.touchPad = null;
          i.drag = i.libDrag = null;
        }
        inp.down.forEach((d, n) => {
          if (d && !i.confirm) oneShot(i.page * 16 + n);
        });
        const now = A.T(),
          len = (i.bars * 4 * 60) / i.bpm;
        if (i.recording && now - i.started >= len) {
          i.recording = false;
          i.looping = true;
          i.loopStart = i.started + len;
          i.loopCycle = 0;
          i.loopEvent = 0;
          i.status = "● Recording complete · looping";
        }
        if (i.looping && i.events.length) {
          let guard = 0;
          while (guard++ < 64) {
            const e = i.events[i.loopEvent],
              when = i.loopStart + i.loopCycle * len + (e.beat * 60) / i.bpm;
            if (when > now + 0.035) break;
            if (when >= now - 0.06) {
              oneShot(e.pad,Math.max(now,when),false,e.clip,e.bank);
            }
            i.loopEvent++;
            if (i.loopEvent >= i.events.length) {
              i.loopEvent = 0;
              i.loopCycle++;
            }
          }
        }
        if (i.drums && A.ctx) {
          if (i.backing) {
            const rate = i.sync ? i.bpm / i.backingBpm : 1,
              key = rate.toFixed(5);
            if (i.backVoice && i.backVoiceKey !== key) {
              i.backVoice.stop();
              i.backVoice = null;
            }
            if (!i.backVoice && !i.backFitPending) {
              const request = ++i.backRequest,
                entry = i.backing;
              i.backFitPending = key;
              i.status = "Preparing backing loop…";
              R.tempoFit(entry, rate)
                .then((fit) => {
                  if (
                    request !== i.backRequest ||
                    !i.drums ||
                    i.backing !== entry
                  )
                    return;
                  i.backFitPending = null;
                  i.backVoiceKey = key;
                  const now = A.T() + 0.025,
                    bar = 240 / i.bpm;
                  i.gridOrigin ??= now;
                  const when =
                    i.gridOrigin +
                    Math.max(0, Math.ceil((now - i.gridOrigin) / bar - 1e-6)) *
                      bar;
                  i.backVoice = R.library.play(fit.entry, i.ch.input, {
                    loop: true,
                    rate: 1,
                    level: i.drumLevel,
                    when,
                  });
                  i.status = `Backing: ${entry.name} · pitch preserved`;
                })
                .catch((e) => {
                  i.drums = false;
                  i.backFitPending = null;
                  i.status = e.message;
                });
            }
            i.backVoice?.setLevel?.(i.drumLevel);
          } else {
            const step = 60 / i.bpm / 4;
            if (!i.nextDrum) {
              i.gridOrigin ??= now + 0.025;
              const k = Math.max(
                0,
                Math.ceil((now + 0.025 - i.gridOrigin) / step - 1e-6),
              );
              i.nextDrum = i.gridOrigin + k * step;
              i.drumStep = k % 16;
            }
            while (i.nextDrum < now + 0.08) {
              const k = i.drumStep,
                pattern = i.beatPattern,
                when = Math.max(now + 0.003, i.nextDrum);
              if (
                pattern === 2 ? [0, 3, 8, 10].includes(k) : k === 0 || k === 8
              )
                A.drum("kick", i.ch.input, when, i.drumLevel);
              if (pattern === 1 ? k === 8 : k === 4 || k === 12)
                A.drum("snare", i.ch.input, when, i.drumLevel * 0.72);
              if (pattern === 2 || k % 2 === 0)
                A.drum("chat", i.ch.input, when, i.drumLevel * 0.4);
              i.drumStep = (k + 1) % 16;
              i.nextDrum += step;
            }
          }
        }
      };
      i.draw = (fb) => {
        i.regions = [];
        S.chrome(
          fb,
          P,
          "Chop",
          i.tab === 1 && i.entry
            ? `MARKER ${i.selected + 1} · ${(i.markers[i.selected] || 0).toFixed(4)} s · ${i.zoom}×`
            : i.status,
        );
        TABS.forEach((t, n) =>
          button(
            fb,
            t,
            12 + n * 104,
            42,
            99,
            29,
            () => {
              i.tab = n;
            },
            i.tab === n,
          ),
        );
        if (i.tab === 0) {
          button(fb, "‹", 12, 78, 32, 28, () => changeBank(-1));
          button(fb, i.banks[i.bank].name, 48, 78, 146, 28, () => (i.tab = 2));
          button(fb, "›", 198, 78, 32, 28, () => changeBank(1));
          button(
            fb,
            "− PAGE",
            240,
            78,
            80,
            28,
            () => (i.page = Math.max(0, i.page - 1)),
          );
          button(
            fb,
            `${i.page + 1}/${Math.max(1, Math.ceil(i.banks[i.bank].pads.length / 16))}`,
            324,
            78,
            58,
            28,
            () => {},
          );
          button(
            fb,
            "+ PAGE",
            386,
            78,
            80,
            28,
            () =>
              (i.page = Math.min(
                Math.ceil(i.banks[i.bank].pads.length / 16) - 1,
                i.page + 1,
              )),
          );
          button(
            fb,
            i.armed ? "ARMED" : i.recording ? "STOP REC" : "RECORD",
            476,
            78,
            152,
            28,
            arm,
            i.armed || i.recording,
          );
          wave(fb, 12, 114, 616, 64, 0, i.entry?.duration || 1);
          for (let n = 0; n < 16; n++) {
            const k = i.page * 16 + n,
              pad = i.banks[i.bank].pads[k],
              x = 12 + (n % 4) * 154,
              y = 190 + Math.floor(n / 4) * 32,
              on =
                i.lastBank === i.bank &&
                i.lastPad === k &&
                performance.now() < i.flashUntil;
            fb.rr(
              x,
              y,
              148,
              28,
              5,
              on ? P.accent : rgba(P.accent, pad ? 0.15 : 0.025),
              rgba(P.ink, 0.2),
            );
            fb.ttf(
              `${k + 1} ${pad ? fmt(pad.end - pad.start) : "EMPTY"}`,
              x + 8,
              y + 19,
              12,
              on ? P.bg : pad ? P.ink : P.dim,
              { maxW: 136 },
            );
          }
        } else if (i.tab === 1) {
          const b = waveBounds();
          wave(fb, 12, 77, 616, 26, 0, i.entry?.duration || 1, false);
          if (i.entry)
            fb.rr(
              12 + (b.a / i.entry.duration) * 616,
              77,
              (b.span / i.entry.duration) * 616,
              26,
              3,
              rgba(P.accent, 0.18),
              P.accent,
            );
          wave(fb, 12, 112, 616, 114, b.a, b.a + b.span);
          button(fb, "ZOOM −", 12, 234, 90, 30, () => {
            i.zoom = Math.max(1, i.zoom / 2);
            i.pan = waveBounds().a;
          });
          button(fb, `${i.zoom}×`, 106, 234, 64, 30, () => {
            i.zoom = 1;
            i.pan = 0;
          });
          button(fb, "ZOOM +", 174, 234, 90, 30, () => {
            i.zoom = Math.min(256, i.zoom * 2);
            i.pan = waveBounds().a;
          });
          button(fb, "− FRAME", 274, 234, 90, 30, () =>
            adjustMarker(-1 / (i.entry?.buffer.sampleRate || 48000)),
          );
          button(fb, "+ FRAME", 368, 234, 90, 30, () =>
            adjustMarker(1 / (i.entry?.buffer.sampleRate || 48000)),
          );
          button(fb, "PREVIEW", 468, 234, 160, 30, preview);
          button(fb, "−", 12, 274, 30, 32, () => {
            i.count = Math.max(1, i.count - 1);
            auto();
          });
          button(fb, `${i.count} PADS`, 46, 274, 88, 32, () => {
            i.count = i.count === 16 ? 32 : 16;
            auto();
          });
          button(fb, "+", 138, 274, 30, 32, () => {
            i.count = Math.min(128, i.count + 1);
            auto();
          });
          button(
            fb,
            i.manual ? "MANUAL ●" : "AUTO GRID",
            178,
            274,
            126,
            32,
            () => {
              i.manual = !i.manual;
            },
            i.manual,
          );
          button(fb, "RESET GRID", 314, 274, 114, 32, auto);
          button(fb, "REMOVE MARK", 438, 274, 112, 32, () => {
            if (i.selected > 0 && i.selected < i.markers.length - 1) {
              i.markers.splice(i.selected, 1);
              i.count = i.markers.length - 1;
              i.selected = Math.max(0, i.selected - 1);
              i.sliceVersion++;
            }
          });
          button(fb, "APPLY", 560, 274, 68, 32, apply, true);
        } else if (i.tab === 2) {
          fb.ttf(`${i.banks.length} BANKS`, 18, 101, 18, P.ink, {
            weight: 600,
          });
          button(fb, "+ ADD BANK", 440, 78, 188, 32, () => {
            if (i.banks.length >= 32) {
              i.status = "32 banks maximum";
              return;
            }
            i.banks.push({
              name: `Bank ${++i.bankSerial}`,
              pads: Array(16).fill(null),
            });
            saveEditor();
            i.bank = i.banks.length - 1;
            restoreEditor();
            i.page = 0;
          });
          const start = clamp(i.bank - 2, 0, Math.max(0, i.banks.length - 4));
          for (let n = start; n < Math.min(start + 4, i.banks.length); n++) {
            const y = 120 + (n - start) * 38;
            button(
              fb,
              `${i.banks[n].name} · ${i.banks[n].pads.filter(Boolean).length} assigned`,
              12,
              y,
              616,
              32,
              () => {
                saveEditor();
                i.bank = n;
                restoreEditor();
                i.page = 0;
              },
              n === i.bank,
            );
          }
          button(fb, "‹ PREVIOUS", 12, 280, 140, 30, () => changeBank(-1));
          button(fb, "NEXT ›", 160, 280, 140, 30, () => changeBank(1));
          button(fb, "CLEAR PADS…", 320, 280, 144, 30, () =>
            requestClear("clear"),
          );
          button(fb, "DELETE BANK…", 474, 280, 154, 30, () =>
            requestClear("delete"),
          );
        } else if (i.tab === 3) {
          fb.ttf(
            i.armed
              ? "ARMED · first pad starts recording"
              : i.recording
                ? "● RECORDING"
                : i.looping
                  ? "● PLAYING YOUR LOOP"
                  : "Record a performance",
            18,
            108,
            22,
            P.accent,
            { family: "sans", weight: 700 },
          );
          fb.ttf(
            `${i.events.length} pad hits · ${i.bars} bars · ${i.bpm} bpm`,
            18,
            141,
            15,
            P.ink,
          );
          i.events.forEach((e) => {
            const x = 18 + (e.beat / (i.bars * 4)) * 600;
            fb.rect(x, 162 + (e.pad % 4) * 14, 3, 10, P.accent);
          });
          button(
            fb,
            i.recording ? "STOP RECORD" : i.armed ? "CANCEL ARM" : "ARM RECORD",
            12,
            238,
            198,
            36,
            arm,
            i.recording || i.armed,
          );
          button(
            fb,
            i.looping ? "STOP LOOP" : "PLAY LOOP",
            220,
            238,
            198,
            36,
            playLoop,
            i.looping,
          );
          button(fb, "CLEAR LOOP…", 428, 238, 200, 36, () =>
            requestClear("loop"),
          );
          button(
            fb,
            "TEMPO −",
            12,
            282,
            120,
            30,
            () => (i.bpm = Math.max(30, i.bpm - 1)),
          );
          button(fb, `${i.bpm} BPM`, 142, 282, 130, 30, () => {});
          button(
            fb,
            "TEMPO +",
            282,
            282,
            120,
            30,
            () => (i.bpm = Math.min(240, i.bpm + 1)),
          );
          button(
            fb,
            `${i.bars} BARS`,
            412,
            282,
            216,
            30,
            () => (i.bars = i.bars >= 8 ? 1 : i.bars * 2),
          );
        } else if (i.tab === 4) {
          fb.ttf("CURRENT BACKING LOOP", 18, 94, 11, P.dim);
          fb.ttf(
            i.backing ? i.backing.name : "Built-in drum beat",
            18,
            121,
            23,
            P.ink,
            { family: "sans", weight: 700, maxW: 600 },
          );
          button(
            fb,
            i.drums ? "STOP BEAT" : "PLAY BEAT",
            12,
            136,
            196,
            36,
            () => {
              i.drums = !i.drums;
              i.nextDrum = 0;
              if (!i.drums) {
                i.backRequest++;
                i.backFitPending = null;
                i.backVoice?.stop();
                i.backVoice = null;
              }
            },
            i.drums,
          );
          button(fb, "CHOOSE LOOP", 220, 136, 196, 36, () => files("backing"));
          button(
            fb,
            "BUILT-IN BEAT",
            428,
            136,
            200,
            36,
            () => chooseBacking(null),
            !i.backing,
          );
          fb.ttf(
            i.backing
              ? `${fmt(i.backing.duration)} · ${i.backingBars} bars · source ${i.backingBpm.toFixed(1)} bpm`
              : "Kick, snare and hats follow the project tempo",
            18,
            196,
            13,
            P.dim,
            { maxW: 600 },
          );
          button(
            fb,
            i.backing
              ? `${i.backingBars} SOURCE BARS`
              : ["STRAIGHT", "HALF-TIME", "BREAKBEAT"][i.beatPattern],
            12,
            210,
            196,
            32,
            () => {
              if (i.backing) {
                i.backingBars = i.backingBars >= 64 ? 1 : i.backingBars * 2;
                i.backingBpm = (240 * i.backingBars) / i.backing.duration;
              } else {
                i.beatPattern = (i.beatPattern + 1) % 3;
              }
            },
          );
          button(
            fb,
            "BEAT LEVEL −",
            220,
            210,
            128,
            32,
            () => (i.drumLevel = Math.max(0, i.drumLevel - 0.05)),
          );
          button(
            fb,
            `${Math.round(i.drumLevel * 100)}%`,
            354,
            210,
            86,
            32,
            () => {},
          );
          button(
            fb,
            "BEAT LEVEL +",
            446,
            210,
            182,
            32,
            () => (i.drumLevel = Math.min(1, i.drumLevel + 0.05)),
          );
          button(
            fb,
            i.sync ? "TEMPO MATCH ON" : "TEMPO MATCH OFF",
            12,
            254,
            300,
            32,
            () => {
              i.sync = !i.sync;
              i.fit = null;
              i.backRequest++;
              i.backFitPending = null;
              i.backVoice?.stop();
              i.backVoice = null;
            },
            i.sync,
          );
          button(
            fb,
            "PROJECT BPM −",
            322,
            254,
            146,
            32,
            () => (i.bpm = Math.max(30, i.bpm - 1)),
          );
          button(
            fb,
            `${i.bpm} +`,
            478,
            254,
            150,
            32,
            () => (i.bpm = Math.min(240, i.bpm + 1)),
          );
          fb.ttf(
            `SAMPLE SOURCE ${i.sourceBpm.toFixed(1)} BPM · pitch preserved`,
            18,
            311,
            11,
            P.dim,
            { maxW: 360 },
          );
          button(fb, "SAMPLE BPM −", 374, 294, 120, 26, () => {
            i.sourceBpm = Math.max(30, i.sourceBpm - 1);i.banks[i.bank].pads.forEach(p=>{if(p?.entry===i.entry)p.sourceBpm=i.sourceBpm;});saveEditor();
            i.fit = null;
          });
          button(fb, "BPM +", 504, 294, 124, 26, () => {
            i.sourceBpm = Math.min(240, i.sourceBpm + 1);i.banks[i.bank].pads.forEach(p=>{if(p?.entry===i.entry)p.sourceBpm=i.sourceBpm;});saveEditor();
            i.fit = null;
          });
        } else {
          button(
            fb,
            R.library.pending ? "IMPORTING…" : "IMPORT AUDIO",
            12,
            78,
            140,
            30,
            () =>
              R.library.choose((e) => {
                i.libSel = R.library.entries.indexOf(e);
                i.libScroll = Math.max(0, i.libSel - 2);
              }),
          );
          button(fb, "DEMO LOOP", 162, 78, 120, 30, demo);
          button(fb, "PREVIEW", 292, 78, 106, 30, auditionFile);
          button(fb, "STOP", 408, 78, 76, 30, () => i.preview?.stop());
          button(
            fb,
            i.libraryTarget === "backing" ? "USE BACKING" : "USE SAMPLE",
            494,
            78,
            134,
            30,
            () => {
              const e = R.library.entries[i.libSel];
              if (!e) {
                i.status = "Import or select a file first";
                return;
              }
              i.preview?.stop();
              if (i.libraryTarget === "backing") {
                chooseBacking(e);
                i.tab = 4;
              } else {
                load(e);
                i.tab = 1;
              }
            },
            true,
          );
          for (
            let n = 0;
            n < 5 && i.libScroll + n < R.library.entries.length;
            n++
          ) {
            const k = i.libScroll + n,
              e = R.library.entries[k],
              y = 112 + n * 38,
              on = k === i.libSel;
            fb.rr(
              12,
              y,
              402,
              34,
              5,
              rgba(P.ink, on ? 0.12 : 0.04),
              on ? P.accent : rgba(P.ink, 0.1),
            );
            fb.ttf(e.name, 20, y + 15, 12, P.ink, { maxW: 386 });
            fb.ttf(
              `${fmt(e.duration)}${e === i.backing ? " · BACKING LOOP" : ""}${e === i.entry ? " · SAMPLE" : ""}`,
              20,
              y + 29,
              10,
              P.dim,
            );
          }
          fb.rr(416, 112, 4, 186, 2, rgba(P.ink, 0.12));
          const thumb = Math.min(
            186,
            Math.max(24, (186 * 5) / Math.max(1, R.library.entries.length)),
          );
          fb.rr(
            416,
            112 +
              ((186 - thumb) * i.libScroll) /
                Math.max(1, R.library.entries.length - 5),
            4,
            thumb,
            2,
            P.accent,
          );
          fb.ttf("ASSIGN SELECTED FILE", 434, 132, 10, P.dim);
          button(
            fb,
            "AS SAMPLE",
            430,
            144,
            198,
            34,
            () => (i.libraryTarget = "sample"),
            i.libraryTarget === "sample",
          );
          button(
            fb,
            "AS BACKING",
            430,
            190,
            198,
            34,
            () => (i.libraryTarget = "backing"),
            i.libraryTarget === "backing",
          );
          fb.ttf("Tap selects. Preview listens.", 434, 248, 11, P.dim, {
            family: "sans",
          });
          fb.ttf("Swipe the list to scroll.", 434, 268, 11, P.dim, {
            family: "sans",
          });
          fb.ttf(
            R.library.entries.length
              ? R.library.status
              : "Import audio from your device to begin.",
            18,
            318,
            11,
            P.dim,
            { maxW: 610 },
          );
        }
        if (i.tab !== 5 && i.status && !i.confirm && i.tab !== 0) {
        } // Status also appears in accessible announcement below.
        if (!i.entry && i.tab === 0) {
          fb.rr(70, 120, 500, 50, 8, P.bg, P.accent);
          button(fb, "TRY DEMO LOOP", 86, 127, 216, 36, demo, true);
          button(fb, "CHOOSE YOUR SAMPLE", 318, 127, 236, 36, () =>
            files("sample"),
          );
        }
        if (i.confirm) {
          i.regions = [];
          fb.rect(0, 42, 640, 282, "#10182ff0");
          fb.rr(105, 88, 430, 190, 12, "#1b2849", P.accent);
          fb.ttf(
            i.confirm === "delete"
              ? "Delete this bank?"
              : i.confirm === "clear"
                ? "Clear every pad in this bank?"
                : "Erase the recorded loop?",
            320,
            131,
            22,
            P.ink,
            { align: "center", family: "sans", maxW: 400 },
          );
          fb.ttf("This cannot be undone.", 320, 163, 14, P.dim, {
            align: "center",
          });
          button(fb, "CANCEL", 127, 211, 178, 42, () => (i.confirm = null));
          button(fb, "YES, ERASE", 329, 211, 178, 42, confirm, true);
        }
      };
      i.touchPadAt = (p) =>
        !i.confirm &&
        i.tab === 0 &&
        p.x >= 12 &&
        p.x < 628 &&
        p.y >= 190 &&
        p.y < 318
          ? Math.floor((p.y - 190) / 32) * 4 + Math.floor((p.x - 12) / 154)
          : null;
      i.enter = () => {
        i.ch.active = true;
      };
      i.leave = () => {
        stop();
        i.drag = i.libDrag = null;
        i.touchPad = null;
        i.confirm = null;
      };
      i.running = () => i.looping || i.recording || i.armed;
      i.toggleRunning = () => (i.recording ? arm() : playLoop());
      i.transportAction = () =>
        i.recording ? "STOP REC" : i.looping ? "STOP LOOP" : "PLAY LOOP";
      i.f2 = () => (i.tab = (i.tab + 1) % 6);
      i.gridModeLabel = () => TABS[i.tab];
      i.ledStates = () =>
        Array.from({ length: 16 }, (_, p) =>
          i.lastPad === i.page * 16 + p && performance.now() < i.flashUntil
            ? 3
            : i.banks[i.bank].pads[i.page * 16 + p]
              ? 1
              : 0,
        );
      i.speak = () => `Chop. ${TABS[i.tab]}. ${i.status}`;
      // Stable state/actions are exposed to the browser QA harness, not persisted or uploaded.
      i.wheel = (step, zoom) => {
        if (i.tab === 5)
          i.libScroll = clamp(
            i.libScroll + step,
            0,
            Math.max(0, R.library.entries.length - 5),
          );
        else if (i.tab === 1) {
          if (zoom) i.zoom = clamp(i.zoom * (step > 0 ? 0.5 : 2), 1, 256);
          else
            i.pan = clamp(
              i.pan + step * waveBounds().span * 0.1,
              0,
              Math.max(0, (i.entry?.duration || 0) - waveBounds().span),
            );
        }
      };
      i.loadSample = load;
      i.chooseBacking = chooseBacking;
      i.openFiles = files;
      i.changeBank = changeBank;
      i.auditionFile = auditionFile;
      i.applySlices = apply;
      i.triggerPad = oneShot;
      i.armRecord = arm;
      i.stopAll = stop;
      i.loadDemo = demo;
      return i;
    },
  });
})();
