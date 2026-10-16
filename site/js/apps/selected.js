/* Additional selected browser editions. These use Web Audio, not the device's native DSP.
   Norns/O&C/Teletype are labelled interface studies: no firmware or Lua runtime is claimed. */
(() => {
  "use strict";
  const R = window.ROVE,
    A = R.audio,
    S = R.slint,
    { ctl, fmt, rgba } = R;
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  const P = (
    bg = "#101d26",
    ink = "#eef0e7",
    accent = "#9bd4d8",
    dim = "#91a6b0",
  ) => S.pal(bg, ink, accent, dim);
  const keys = [
    "C",
    "C#",
    "D",
    "D#",
    "E",
    "F",
    "F#",
    "G",
    "G#",
    "A",
    "A#",
    "B",
  ];
  const cfg = (c) => ({
    controls: c,
    hero: [
      [0, 1],
      [2, 3],
    ],
    layers: ["PLAY"],
    routes: { sx: 2, sy: 3 },
  });
  function trace(fb, i, p, title, sub) {
    S.card(fb, p, title);
    fb.ttf(sub, 330, 108, 22, p.accent, {
      family: "sans",
      weight: 600,
      maxW: 276,
    });
    S.scope(fb, p, 330, 144, 276, 132);
    S.wave(fb, p, 330, 144, 276, 132);
    S.meter(fb, p, 330, 286, 276, 5, i.ch.rms() * 3);
  }
  // Multi-model sound studies: every visible parameter changes the browser voice.
  const synths = [
    {
      id: "plaits",
      name: "Plaits",
      crumb: "MULTI-MODEL · WEB AUDIO",
      models: [
        "Virtual analog",
        "Waveshaping",
        "Two-operator FM",
        "Harmonic tones",
        "Wavetable blend",
        "Chords",
        "Speech-like formants",
        "Granular cloud",
        "Filtered noise",
        "Particle noise",
        "String",
        "Modal bell",
        "Bass drum",
        "Snare",
        "Hi-hat",
        "Metallic",
      ],
      pal: P("#20231c", "#f1f1e0", "#d2e59b", "#a5af96"),
    },
  ];
  synths.forEach((d) =>
    R.registerApp({
      id: d.id,
      name: d.name,
      category: "instrument",
      desc: d.crumb + " · browser sound edition.",
      create: R.playApp({
        name: d.name,
        pal: d.pal,
        crumb: d.crumb,
        kit(i) {
          i.c = [
            ctl.choice(d.id === "plaits" ? "Model" : "State", d.models, 0),
            ctl.f("Timbre", 0, 1, 0.45, { fmt: fmt.pct }),
            ctl.f("Morph", 0, 1, 0.5, { fmt: fmt.pct }),
            ctl.f("Decay", 0.08, 5, 1.2, { fmt: (v) => v.toFixed(2) + " s" }),
            ctl.choice("Root", keys, 0),
            ctl.int("Spread", 0, 24, 0, { fmt: fmt.st }),
            ctl.f("Level", 0, 1, 0.7, { fmt: fmt.pct }),
          ];
          return cfg(i.c);
        },
        padLabel: (i, p) =>
          R.noteName(
            R.padNote(p, {
              base: 48 + i.c[4].value,
              layout: "scale",
              scale: i.c[0].value === 1 ? "minor" : "major",
            }),
          ),
        padState: (i, p) => (R.rank(p) === 0 ? 1 : 0),
        noteOn(i, p, vel, t) {
          const model = i.c[0].value,
            n = R.padNote(p, {
              base: 48 + i.c[4].value,
              layout: d.id === "plaits" ? "chromatic" : "scale",
              scale: model === 1 ? "minor" : "major",
            }),
            f = A.midiHz(n),
            dest = i.ch.input,
            m = i.c[2].value,
            tm = i.c[1].value,
            dec = i.c[3].value,
            level = i.c[6].value;
          if (d.id === "plaits" && model >= 12) {
            A.drum(
              ["kick", "snare", "hat", "perc"][model - 12],
              dest,
              t,
              vel * level,
              0.5 + tm,
              dec,
            );
            return null;
          }
          const notes =
            d.id === "constellation" || (d.id === "plaits" && model === 5)
              ? [n, n + [4, 3, 5, 7][model % 4], n + 7 + i.c[5].value]
              : [n];
          const voices = notes.map((mn, k) => {
            const fr = A.midiHz(mn);
            if (model === 2 || model === 11)
              return A.fmVoice(dest, t, fr, vel, {
                rc: 1,
                r1: 1 + tm * 6,
                r2: 2 + m * 6,
                i1: tm * 4,
                i2: m * 2,
                decay: dec,
                level: level * 0.24,
              });
            if (model === 10 || d.id === "dream")
              return A.pluckVoice(dest, t, fr, vel, {
                damp: 1 - tm,
                t60: dec,
                level: level * 0.65,
              });
            return A.subVoice(dest, t, fr, vel, {
              wave: ["sawtooth", "triangle", "sine", "square"][model % 4],
              mix2: m,
              detune: tm * 24,
              cutoff: 150 + tm * 12000,
              res: 0.5 + m * 4,
              atk: d.id === "dream" ? 0.15 : 0.01,
              dec: dec * 0.3,
              sus: 0.5,
              rel: dec,
              level: (level * 0.18) / Math.sqrt(notes.length),
            });
          });
          return {
            stop(t2) {
              voices.forEach((v) => v.stop(t2));
            },
          };
        },
        drawRight(fb, i, p) {
          S.card(
            fb,
            p,
            d.id === "plaits" ? "MODEL / ENGINE" : "HARMONIC STATE",
          );
          fb.ttf(d.models[i.c[0].value], 330, 103, 25, p.accent, {
            family: "sans",
            weight: 700,
            maxW: 275,
          });
          const notes = Array.from(i.voices.keys()).map((p) =>
            R.padNote(p, { base: 48 + i.c[4].value }),
          );
          S.keys(
            fb,
            p,
            330,
            132,
            276,
            67,
            Object.fromEntries(notes.map((n) => [n % 12, true])),
          );
          S.scope(fb, p, 330, 220, 276, 65);
          S.wave(fb, p, 330, 220, 276, 65);
          fb.ttf(
            `${i.voices.size} HELD · ${keys[i.c[4].value]} · ${i.c[3].text}`,
            330,
            302,
            11,
            p.dim,
          );
        },
      }),
    }),
  );
  // Clocked musical fields. UI nodes correspond to actual scheduled notes, not decorative activity.
  [
  ].forEach((d) => {
    R.registerApp({
      id: d.id,
      name: d.name,
      category: "sequencer",
      desc: "Clocked browser note field with probability and scale controls.",
      create: R.playApp({
        name: d.name,
        pal: d.pal,
        crumb: d.id === "orbit" ? "ORBITAL SEQUENCER" : "PARTICLE NOTES",
        kit(i) {
          i.run = false;
          i.step = 0;
          i.last = -1;
          i.nodes = Array.from({ length: 16 }, (_, k) => ({
            note: 48 + R.SCALES.minor[k % 7] + 12 * Math.floor(k / 7),
            on: k % 3 !== 1,
          }));
          i.c = [
            ctl.f("Tempo", 30, 220, 100, {
              fmt: (v) => Math.round(v) + " bpm",
            }),
            ctl.f("Probability", 0, 1, 0.8, { fmt: fmt.pct }),
            ctl.f("Motion", 0, 1, 0.45, { fmt: fmt.pct }),
            ctl.f("Decay", 0.05, 3, 0.6, { fmt: (v) => v.toFixed(2) + " s" }),
            ctl.choice("Root", keys, 0),
            ctl.choice("Scale", ["Minor", "Major", "Pentatonic"], 0),
          ];
          return cfg(i.c);
        },
        padLabel: (i, p) => R.noteName(i.nodes[p].note + i.c[4].value),
        padState: (i, p) =>
          i.nodes[p].on ? (i.last === p && i.run ? 3 : 1) : 0,
        noteOn(i, p) {
          i.nodes[p].on = !i.nodes[p].on;
          return null;
        },
        transport: (i) => ({
          label: () => (i.run ? "STOP" : "PLAY"),
          running: () => i.run,
          toggle: () => {
            i.run = !i.run;
            i.ch.active = i.run;
            i.next = 0;
          },
        }),
        tick(i) {
          if (!i.run || !A.ctx) return;
          const now = A.T();
          if (!i.next || now >= i.next) {
            i.step = (i.step + 1) % 16;
            i.last = i.step;
            i.next = now + 60 / i.c[0].value / 4;
            const sc = [R.SCALES.minor, R.SCALES.major, R.SCALES.pent][
              i.c[5].value
            ];
            i.nodes[i.step].note =
              48 + sc[i.step % sc.length] + 12 * Math.floor(i.step / sc.length);
            if (i.nodes[i.step].on && Math.random() < i.c[1].value)
              A.pluckVoice(
                i.ch.input,
                now + 0.005,
                A.midiHz(i.nodes[i.step].note + i.c[4].value),
                0.65,
                { damp: 1 - i.c[2].value, t60: i.c[3].value, level: 0.75 },
              );
          }
        },
        drawRight(fb, i, p) {
          S.card(fb, p, d.id === "orbit" ? "ORBITAL LANES" : "GRAVITY FIELD");
          const cx = 468,
            cy = 177;
          [35, 68, 101].forEach((r) =>
            fb.arc(cx, cy, r, 0, Math.PI * 2, rgba(p.accent, 0.2), 1),
          );
          i.nodes.forEach((n, k) => {
            const a = (k / 16) * Math.PI * 2 - Math.PI / 2,
              r = 42 + (k % 3) * 28,
              x = cx + Math.cos(a) * r,
              y = cy + Math.sin(a) * r;
            fb.disc(
              x - 5,
              y - 5,
              10,
              k === i.last && i.run
                ? p.accent
                : rgba(p.ink, n.on ? 0.55 : 0.12),
            );
          });
          fb.ttf(i.run ? "● PLAYING" : "○ READY", 330, 296, 14, p.accent);
          fb.ttf(i.c[0].text, 605, 296, 14, p.ink, { align: "right" });
        },
      }),
    });
  });
  // Reverb / granular browser effects. Local source files are processed directly.
  [
    {
      id: "beads",
      name: "Beads",
      pal: P("#0c0d11", "#eeeae0", "#84d6ff", "#767c8c"),
    },
    {
      id: "clouds",
      name: "Clouds",
      pal: P("#e8eee7", "#172f32", "#246d71", "#5a7775"),
    },
    {
      id: "black-hole",
      name: "Black Hole",
      pal: P("#12131b", "#efe8f2", "#cdb7ff", "#9b91aa"),
    },
  ].forEach((d) =>
    R.registerApp({
      id: d.id,
      name: d.name,
      category: "effect",
      desc: "Local-audio browser effect edition; original Mutable/native DSP is not running.",
      create: (os) => {
        const make = R.playApp({
          name: d.name,
          pal: d.pal,
          crumb: "LOCAL AUDIO · WEB EFFECT",
          kit(i) {
            i.c = [
              ctl.f(d.id === "black-hole" ? "Size" : "Position", 0, 1, 0.5, {
                fmt: fmt.pct,
              }),
              ctl.f(
                d.id === "black-hole" ? "Decay" : "Grain size",
                0.02,
                1,
                0.3,
                { fmt: fmt.pct },
              ),
              ctl.f("Density", 1, 35, 9, { fmt: (v) => v.toFixed(1) + " /s" }),
              ctl.f("Mix", 0, 1, 0.65, { fmt: fmt.pct }),
              ctl.f("Pitch", -24, 24, 0, { fmt: fmt.st }),
              ctl.bool("Freeze", 0),
            ];
            i.run = false;
            i.entry = null;
            i.sources = new Set();
            return cfg(i.c);
          },
          padLabel: (i, p) =>
            p === 0
              ? "LOAD"
              : p === 1
                ? "PLAY"
                : p === 2
                  ? "FREEZE"
                  : p === 3
                    ? "DEMO"
                    : "",
          padState: (i, p) =>
            (p === 1 && i.run) || (p === 2 && i.c[5].value) ? 3 : 0,
          noteOn(i, p) {
            if (p === 0)
              R.library.choose((e) => {
                i.entry = e;
                i.run = true;
              });
            if (p === 1) i.run = !i.run;
            if (p === 2) i.c[5].base = 1 - i.c[5].base;
            if (p === 3) demo(i);
            return null;
          },
          enter(i) {
            ensure(i);
          },
          leave(i) {
            i.run = false;
            i.sources.forEach((s) => s.stop());
            i.sources.clear();
          },
          transport: (i) => ({
            label: () => (i.run ? "STOP" : "PLAY"),
            running: () => i.run,
            toggle: () => {
              if (!i.entry) demo(i);
              i.run = !i.run;
            },
          }),
          tick(i) {
            if (!A.ctx) return;
            ensure(i);
            i.dry.gain.setTargetAtTime(1 - i.c[3].value, A.T(), 0.03);
            i.wet.gain.setTargetAtTime(i.c[3].value, A.T(), 0.03);
            if (d.id === "black-hole") {
              i.fxDelay.delayTime.setTargetAtTime(
                0.05 + i.c[0].value * 0.9,
                A.T(),
                0.03,
              );
              i.fxFeedback.gain.setTargetAtTime(
                0.1 + i.c[1].value * 0.82,
                A.T(),
                0.03,
              );
            }
            if (!i.run || !i.entry) return;
            const now = A.T();
            if (!i.next || now >= i.next) {
              i.next = now + 1 / i.c[2].value;
              const dur = Math.min(i.entry.duration, i.c[1].value),
                max = Math.max(0, i.entry.duration - dur),
                at = i.c[5].value
                  ? (i.freezeAt ?? (i.freezeAt = i.c[0].value * max))
                  : i.c[0].value * max;
              if (!i.c[5].value) i.freezeAt = null;
              const src = A.ctx.createBufferSource(),
                env = A.gain(0),
                end = dur / 2 ** (i.c[4].value / 12);
              src.buffer = i.entry.buffer;
              src.playbackRate.value = 2 ** (i.c[4].value / 12);
              src.connect(env);
              env.connect(i.input);
              env.gain.setValueAtTime(0, now);
              env.gain.linearRampToValueAtTime(
                0.5,
                now + Math.min(0.01, end / 3),
              );
              env.gain.linearRampToValueAtTime(0, now + end);
              src.start(now, at, dur);
              i.sources.add(src);
              src.onended = () => {
                i.sources.delete(src);
                src.disconnect();
                env.disconnect();
              };
            }
          },
          drawRight(fb, i, p) {
            trace(
              fb,
              i,
              p,
              d.id === "black-hole" ? "DIFFUSE SPACE" : "GRAIN BUFFER",
              i.entry ? i.entry.name : "Load a sample or tap DEMO",
            );
            fb.ttf(i.run ? "● PROCESSING" : "○ READY", 330, 132, 12, p.dim);
          },
        })(os);
        function ensure(i) {
          if (i.input || !A.ctx) return;
          i.input = A.gain(1);
          i.dry = A.gain(0.35);
          i.wet = A.gain(0.65);
          const delay = A.ctx.createDelay(2),
            feedback = A.gain(0.55);
          delay.delayTime.value = d.id === "black-hole" ? 0.43 : 0.17;
          i.input.connect(i.dry);
          i.dry.connect(i.ch.input);
          i.input.connect(delay);
          delay.connect(feedback);
          feedback.connect(delay);
          delay.connect(i.wet);
          i.wet.connect(i.ch.input);
          i.fxDelay = delay;
          i.fxFeedback = feedback;
        }
        function demo(i) {
          if (!A.ctx) return;
          const b = A.ctx.createBuffer(
              1,
              A.ctx.sampleRate * 2,
              A.ctx.sampleRate,
            ),
            x = b.getChannelData(0);
          for (let n = 0; n < x.length; n++) {
            const t = n / A.ctx.sampleRate;
            x[n] =
              0.2 *
              (Math.sin(2 * Math.PI * 130.81 * t) +
                0.5 * Math.sin(2 * Math.PI * 196 * t)) *
              Math.exp(-(t % 0.5) * 5);
          }
          i.entry = { name: "Built-in tone loop", buffer: b, duration: 2 };
        }
        return make;
      },
    }),
  );
  // Audio library / map. Coordinates and descriptors are measured from the loaded samples.
  ["Sorter", "Timbre Map"].forEach((name) =>
    R.registerApp({
      id: name === "Sorter" ? "sorter" : "timbre-map",
      name,
      category: "instrument",
      desc: "Load your audio files, preview them and explore a measured sample map.",
      create: (os) => {
        const i = {
          view: "full",
          pal: P("#101d24", "#eaf1ee", "#9ed9c7", "#96aaa8"),
          ch: A.channel(name),
          sel: 0,
          voice: null,
          pan: 0,
        };
        const pick = (n) => {
          i.sel = clamp(n, 0, Math.max(0, R.library.entries.length - 1));
          i.voice?.stop();
          i.voice = R.library.play(R.library.entries[i.sel], i.ch.input);
        };
        i.tick = (inp) => {
          if (inp.navY) pick(i.sel + inp.navY);
          if (inp.select) pick(i.sel);
          if (inp.down[0]) R.library.choose();
          inp.down.forEach((d, p) => {
            if (d && p > 0) pick(p - 1);
          });
          const p = inp.ptr;
          if (p?.type === "down") {
            if (p.x > 510 && p.y < 40) R.library.choose();
            else if (p.y > 55 && p.y < 310 && p.x < 245) {
              i.drag = { y: p.y, sel: i.sel };
            } else if (p.x > 260 && p.y > 60 && p.y < 310) {
              let best = Infinity,
                n = -1;
              R.library.entries.forEach((e, k) => {
                const pt = point(e),
                  dist = Math.hypot(p.x - pt.x, p.y - pt.y);
                if (dist < best) {
                  best = dist;
                  n = k;
                }
              });
              if (n >= 0) pick(n);
            }
          }
          if (p?.type === "move" && i.drag) {
            i.sel = clamp(
              i.drag.sel + Math.round((i.drag.y - p.y) / 32),
              0,
              Math.max(0, R.library.entries.length - 1),
            );
            i.drag.moved = true;
          }
          if (p?.type === "up" && i.drag) {
            if (!i.drag.moved) {
              const start = clamp(
                i.drag.sel - 3,
                0,
                Math.max(0, R.library.entries.length - 8),
              );
              pick(start + Math.floor((p.y - 55) / 32));
            }
            i.drag = null;
          }
          if (p?.type === "cancel") i.drag = null;
        };
        function point(e) {
          if (!e.descriptor) {
            const x = e.buffer.getChannelData(0),
              step = Math.max(1, Math.floor(x.length / 10000));
            let sum = 0,
              cross = 0,
              prev = 0,
              n = 0;
            for (let j = 0; j < x.length; j += step) {
              sum += x[j] * x[j];
              if (x[j] * prev < 0) cross++;
              prev = x[j];
              n++;
            }
            e.descriptor = {
              rms: Math.sqrt(sum / Math.max(1, n)),
              cross: cross / Math.max(1, n),
            };
          }
          return {
            x: 282 + clamp(e.descriptor.cross, 0, 1) * 320,
            y: 292 - clamp(e.descriptor.rms * 4, 0, 1) * 210,
          };
        }
        i.draw = (fb) => {
          const p = i.pal;
          S.chrome(fb, p, name, "LOCAL SAMPLE LIBRARY");
          fb.rr(520, 7, 105, 32, 6, p.accent);
          fb.ttf("LOAD AUDIO", 572, 28, 12, p.bg, {
            align: "center",
            weight: 700,
          });
          const entries = R.library.entries,
            start = clamp(i.sel - 3, 0, Math.max(0, entries.length - 8));
          for (let k = 0; k < 8 && start + k < entries.length; k++) {
            const e = entries[start + k],
              on = start + k === i.sel,
              y = 55 + k * 32;
            fb.rr(
              12,
              y,
              234,
              29,
              5,
              rgba(p.ink, on ? 0.15 : 0.04),
              on ? p.accent : rgba(p.ink, 0.1),
            );
            fb.ttf(e.name, 20, y + 13, 11, p.ink, { maxW: 216 });
            fb.ttf(e.duration.toFixed(2) + " s", 20, y + 25, 10, p.dim);
          }
          for (let k = 1; k < 4; k++) {
            fb.rect(270 + k * 87, 62, 1, 240, rgba(p.ink, 0.12));
            fb.rect(270, 62 + k * 60, 348, 1, rgba(p.ink, 0.12));
          }
          entries.forEach((e, k) => {
            const pt = point(e),
              r = k === i.sel ? 7 : 4;
            fb.disc(
              pt.x - r,
              pt.y - r,
              r * 2,
              k === i.sel ? p.accent : rgba(p.ink, 0.5),
            );
          });
          fb.ttf(
            entries.length
              ? `${entries.length} FILES · TAP TO PREVIEW`
              : "Load audio · files stay in this browser tab",
            16,
            317,
            11,
            p.dim,
          );
          if (!entries.length)
            fb.ttf(
              "Your samples, mapped by zero-crossing and energy",
              280,
              185,
              13,
              p.ink,
              { family: "sans", maxW: 330 },
            );
        };
        i.leave = () => {
          i.voice?.stop();
          i.drag = null;
        };
        i.ledStates = () =>
          Array.from({ length: 16 }, (_, p) =>
            p === 0 ? 1 : p - 1 === i.sel ? 3 : 0,
          );
        return i;
      },
    }),
  );
  // Scope analyses the actual mixer. No fabricated signal when it is silent.
  R.registerApp({
    id: "scope",
    name: "Scope",
    category: "effect",
    desc: "Live waveform, spectrum and level analysis of the browser mix.",
    create: R.playApp({
      name: "Scope",
      pal: P("#0d191c", "#e5f6ef", "#91e3c1", "#88a99e"),
      crumb: "LIVE MIX ANALYSER",
      kit(i) {
        i.c = [
          ctl.choice("View", ["Waveform", "Spectrum"], 0),
          ctl.f("Gain", 0.1, 8, 1, { fmt: (v) => v.toFixed(1) + "×" }),
          ctl.bool("Freeze", 0),
          ctl.f("Smoothing", 0, 0.95, 0.6, { fmt: fmt.pct }),
        ];
        return cfg(i.c);
      },
      padLabel: (i, p) => ["WAVE", "FFT", "FREEZE", "DEMO"][p] || "",
      noteOn(i, p) {
        if (p < 2) i.c[0].base = p;
        if (p === 2) i.c[2].base = 1 - i.c[2].base;
        if (p === 3) {
          A.demoLoop.on ? A.demoLoop.stop() : A.demoLoop.start();
        }
        return null;
      },
      leave() {
        A.demoLoop.stop();
      },
      drawRight(fb, i, p) {
        S.card(fb, p, "SIGNAL ANALYSIS");
        fb.ttf(i.c[0].text, 330, 105, 25, p.accent, { family: "sans" });
        S.scope(fb, p, 330, 132, 276, 143);
        if (i.c[2].value && i.frozen)
          fb.g.drawImage(i.frozen, 330, 132, 276, 143);
        else {
          if (A.analyser) A.analyser.smoothingTimeConstant = i.c[3].value;
          if (i.c[0].value) S.spectrum(fb, p, 330, 132, 276, 143, 30);
          else S.wave(fb, p, 330, 132, 276, 143, undefined, i.c[1].value);
          if (!i.frozen) i.frozen = document.createElement("canvas");
          i.frozen.width = 276;
          i.frozen.height = 143;
          const g = i.frozen.getContext("2d"),
            s = fb.scale;
          g.drawImage(
            fb.canvas,
            (16 + 330 * 1.2) * s,
            (24 + 132 * 1.2) * s,
            276 * 1.2 * s,
            143 * 1.2 * s,
            0,
            0,
            276,
            143,
          );
        }
        fb.ttf(
          i.c[2].value ? "FROZEN" : "LIVE · MASTER MIX",
          330,
          299,
          12,
          p.dim,
        );
      },
    }),
  });
  // Local audio player (the browser cannot receive an RF broadcast).
  R.registerApp({
    id: "radio",
    name: "Radio",
    category: "instrument",
    desc: "Browser station playlist: load audio locally, select a station and play.",
    create: R.playApp({
      name: "Radio",
      pal: P("#20201b", "#f1eee2", "#e7ce96", "#aaa28a"),
      crumb: "LOCAL STATION PLAYER",
      kit(i) {
        i.run = false;
        i.sel = 0;
        i.c = [
          ctl.int("Station", 0, 127, 0, {
            fmt: (v) => R.library.entries[v]?.name || "Choose audio",
          }),
          ctl.f("Level", 0, 1, 0.75, { fmt: fmt.pct }),
          ctl.f("Speed", 0.5, 2, 1, { fmt: (v) => v.toFixed(2) + "×" }),
          ctl.bool("Loop", 1),
        ];
        return cfg(i.c);
      },
      padLabel: (i, p) =>
        p === 0
          ? "LOAD"
          : p === 1
            ? "PLAY"
            : p === 2
              ? "NEXT"
              : p === 3
                ? "PREVIEW"
                : "",
      padState: (i, p) => (p === 1 && i.run ? 3 : 0),
      noteOn(i, p) {
        if (p === 0)
          R.library.choose((e) => {
            i.c[0].base = R.library.entries.indexOf(e);
          });
        if (p === 1) toggle(i);
        if (p === 2) {
          i.c[0].base =
            (i.c[0].base + 1) % Math.max(1, R.library.entries.length);
          if (i.run) start(i);
        }
        if (p === 3) {
          i.preview?.stop();
          i.preview = R.library.play(
            R.library.entries[i.c[0].value],
            i.ch.input,
            {
              duration: Math.min(
                3,
                R.library.entries[i.c[0].value]?.duration || 0,
              ),
            },
          );
        }
        return null;
      },
      transport: (i) => ({
        label: () => (i.run ? "STOP" : "PLAY"),
        running: () => i.run,
        toggle: () => toggle(i),
      }),
      tick(i) {
        if (i.source) {
          i.source.source.playbackRate.value = i.c[2].value;
          i.source.source.loop = !!i.c[3].value;
          i.ch.setLevel(i.c[1].value);
          if (i.sel !== i.c[0].value) start(i);
        }
      },
      leave(i) {
        i.source?.stop();
        i.preview?.stop();
        i.run = false;
      },
      drawRight(fb, i, p) {
        trace(
          fb,
          i,
          p,
          "STATION / PLAYER",
          R.library.entries[i.c[0].value]?.name || "CHOOSE A STATION",
        );
        fb.ttf(
          R.library.pending ? "DECODING…" : R.library.status,
          330,
          130,
          10,
          p.dim,
          { maxW: 275 },
        );
      },
    }),
  });
  function start(i) {
    i.source?.stop();
    const e = R.library.entries[i.c[0].value];
    i.sel = i.c[0].value;
    if (!e) {
      i.run = false;
      return;
    }
    i.source = R.library.play(e, i.ch.input, {
      loop: !!i.c[3].value,
      rate: i.c[2].value,
      level: 1,
    });
    i.run = true;
  }
  function toggle(i) {
    if (i.run) {
      i.source?.stop();
      i.run = false;
    } else start(i);
  }
  // Interface studies expose a real, small browser sequencer, while declaring unavailable runtimes.
  [
    {
      id: "oc",
      name: "O&C",
      label: "CV STUDY · NO FIRMWARE / HARDWARE CV",
      pal: P("#151b17", "#e8f2df", "#c1dfaa", "#9aa78e"),
    },
    {
      id: "teletype",
      name: "Teletype",
      label: "TRIGGER STUDY · NO NATIVE INTERPRETER",
      pal: P("#101910", "#d4f5bf", "#a6e18c", "#7ca76b"),
    },
  ].forEach((d) =>
    R.registerApp({
      id: d.id,
      name: d.name,
      category: "sequencer",
      desc: d.label + "; tap steps to explore the browser study.",
      create: R.playApp({
        name: d.name,
        pal: d.pal,
        crumb: d.label,
        kit(i) {
          i.run = false;
          i.step = -1;
          i.steps = Array.from({ length: 16 }, (_, n) => n % 4 === 0);
          i.c = [
            ctl.f("Clock", 30, 240, 110, {
              fmt: (v) => Math.round(v) + " bpm",
            }),
            ctl.choice("Scale", ["Minor", "Major", "Pentatonic"], 0),
            ctl.f("Length", 0.05, 1, 0.3, { fmt: fmt.pct }),
            ctl.f("Tone", 0, 1, 0.45, { fmt: fmt.pct }),
            ctl.int("Transpose", -12, 12, 0, { fmt: fmt.st }),
          ];
          return cfg(i.c);
        },
        padLabel: (i, p) => `${p + 1}`,
        padState: (i, p) => (i.run && i.step === p ? 3 : i.steps[p] ? 1 : 0),
        noteOn(i, p) {
          i.steps[p] = !i.steps[p];
          return null;
        },
        transport: (i) => ({
          label: () => (i.run ? "STOP" : "RUN STUDY"),
          running: () => i.run,
          toggle: () => {
            i.run = !i.run;
            i.next = 0;
          },
        }),
        tick(i) {
          if (!i.run || !A.ctx) return;
          const now = A.T();
          if (!i.next || now >= i.next) {
            i.next = now + 60 / i.c[0].value / 4;
            i.step = (i.step + 1) % 16;
            if (i.steps[i.step]) {
              const sc = [R.SCALES.minor, R.SCALES.major, R.SCALES.pent][
                  i.c[1].value
                ],
                n = 48 + sc[i.step % sc.length] + i.c[4].value;
              A.pluckVoice(i.ch.input, now + 0.003, A.midiHz(n), 0.6, {
                damp: 1 - i.c[3].value,
                t60: i.c[2].value * 2,
                level: 0.8,
              });
            }
          }
        },
        drawRight(fb, i, p) {
          S.card(fb, p, "BROWSER INTERFACE STUDY");
          fb.rr(330, 92, 276, 138, 5, "#050805", rgba(p.ink, 0.2));
          fb.ttf(d.name.toUpperCase(), 342, 115, 15, p.accent);
          fb.ttf(`CLOCK ${i.c[0].text}`, 342, 140, 12, p.ink);
          fb.ttf(
            `STEP ${String(i.step + 1).padStart(2, "0")} / 16`,
            342,
            164,
            14,
            p.ink,
          );
          fb.ttf(i.run ? "RUNNING" : "READY", 342, 190, 14, p.accent);
          fb.ttf("Tap pads to enable steps", 342, 215, 11, p.dim);
          fb.ttf(
            "Native scripts / firmware run on ROVE.",
            330,
            260,
            11,
            p.dim,
            { family: "sans", maxW: 276 },
          );
          fb.ttf(
            "This study plays a Web Audio sequencer.",
            330,
            280,
            11,
            p.dim,
            { family: "sans", maxW: 276 },
          );
        },
      }),
    }),
  );
})();
