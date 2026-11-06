/* Native collection sequencer logic, adapted from collection.rs::synth/pattern_mask/rhythm_gate.
   Constellation is a clocked chord generator with manual keys, not a held-note-only synth.
   Orbit and Dream use their actual gate/division/state rules. */
(() => {
  "use strict";
  const R = window.ROVE,
    A = R.audio,
    S = R.slint,
    { ctl, fmt, rgba } = R,
    scales = R.data.scales;
  const patterns = ["Up", "Down", "Bounce", "Random", "Random walk", "Chords"],
    rhythms = ["Straight", "Offbeat", "Euclidean 5/8", "Sparse", "Bursts"],
    voices = ["Sine", "FM", "Elements", "Strings", "Organ", "Glass"];
  const mod = (x, n) => ((x % n) + n) % n,
    degree = (scale, n) => {
      const s = scales[scale].notes;
      return s[mod(n, s.length)] + 12 * Math.floor(n / s.length);
    };
  function rhythmGate(r, step) {
    return (
      r === 0 ||
      (r === 1 && step % 4 === 2) ||
      (r === 2 && (step * 5) % 8 < 5) ||
      (r === 3 && [0, 3, 10].includes(step % 16)) ||
      (r === 4 && step % 8 < 3)
    );
  }
  function patternMask(p, step, count, choice, state) {
    count = Math.max(1, Math.min(16, count));
    let n;
    if (p === 0) n = step % count;
    else if (p === 1) n = count - 1 - (step % count);
    else if (p === 2) {
      const v = step % Math.max(1, (count - 1) * 2);
      n = v < count ? v : (count - 1) * 2 - v;
    } else if (p === 3) n = choice % count;
    else if (p === 4) {
      state.walk = mod(
        state.walk + (choice % 3 === 0 ? -1 : choice % 3 === 1 ? 0 : 1),
        count,
      );
      n = state.walk;
    } else n = Math.floor(step / 4) % count;
    return p === 5
      ? (1 << n) | (1 << ((n + 2) % count)) | (1 << ((n + 4) % count))
      : 1 << n;
  }
  R.sequenceMath = { rhythmGate, patternMask, degree };
  const definitions = [
    {
      id: "constellation",
      name: "Constellation",
      palette: ["#172430", "#f0f1e6", "#b5d9ee", "#93a9b6"],
      labels: [
        "Root note",
        "Octave spread",
        "Inversion",
        "Glide",
        "Tension",
        "Voices",
      ],
      defaults: [48, 1, 0, 0.05, 0, 4],
      ranges: [
        [24, 84, 1],
        [0, 3, 1],
        [0, 3, 1],
        [0, 0.5, 0.01],
        [0, 1, 0.05],
        [1, 8, 1],
      ],
      hero: [4, 3, 6, 9],
    },
    {
      id: "orbit",
      name: "Orbit",
      palette: ["#1e1d1a", "#f5eddf", "#e7c68a", "#b5a891"],
      labels: [
        "Tempo",
        "Division spread",
        "Root note",
        "Gate length",
        "Probability",
        "Swing",
      ],
      defaults: [110, 3, 48, 0.3, 1, 0],
      ranges: [
        [30, 240, 1],
        [1, 8, 1],
        [24, 84, 1],
        [0.05, 0.95, 0.05],
        [0, 1, 0.05],
        [0, 0.45, 0.025],
      ],
      hero: [0, 4, 6, 9],
    },
    {
      id: "dream",
      name: "Dream",
      palette: ["#191c2b", "#f0eaf4", "#c1b0e8", "#a89db7"],
      labels: [
        "Tempo",
        "Dwell bars",
        "Transition chance",
        "Complexity",
        "Tension",
        "Note chance",
      ],
      defaults: [100, 4, 0.75, 0.5, 0.3, 0.8],
      ranges: [
        [30, 240, 1],
        [1, 16, 1],
        [0, 1, 0.01],
        [0, 1, 0.01],
        [0, 1, 0.01],
        [0, 1, 0.01],
      ],
      hero: [4, 3, 6, 5],
    },
  ];
  definitions.forEach((d) =>
    R.registerApp({
      id: d.id,
      name: d.name,
      category: "sequencer",
      desc:
        d.id === "constellation"
          ? "Clocked chord generator: pattern, rhythm, inversion, spread and held keys."
          : d.id === "orbit"
            ? "Polyrhythmic gate sequencer with independent lane divisions."
            : "Four evolving musical states with dwell, transition and note probability.",
      create: (os) => {
        const i = {
          run: false,
          step: 0,
          walk: 0,
          state: 0,
          gates: Array(16).fill(false),
          last: Array(16).fill(0),
          events: [],
          clock: null,
          activeNotes: new Map(),
        };
        if (d.id === "orbit") i.gates[0] = true;
        const pal = S.pal(...d.palette);
        const spec = {
          name: d.name,
          pal,
          crumb:
            d.id === "constellation"
              ? "CHORD GENERATOR"
              : d.id === "orbit"
                ? "POLYRHYTHM"
                : "EVOLVING STATES",
          kit(inst) {
            Object.assign(inst, i);
            inst.c = d.labels.map((label, n) => {
              const [lo, hi, step] = d.ranges[n];
              return step === 1
                ? ctl.int(label, lo, hi, d.defaults[n], {
                    fmt: (v) =>
                      (n === 2 && d.id === "orbit") ||
                      (n === 0 && d.id === "constellation")
                        ? R.noteName(v)
                        : String(v),
                  })
                : ctl.f(label, lo, hi, d.defaults[n], {
                    fmt: step === 0.1 ? fmt.d1 : fmt.pct,
                  });
            });
            inst.c.push(
              ctl.f("Colour", 0, 1, 0.5, { fmt: fmt.pct }),
              ctl.f("Attack", 0.001, 1, 0.01, {
                fmt: (v) => Math.round(v * 1000) + " ms",
              }),
              ctl.f("Tail", 0.01, 3, 0.45, { fmt: (v) => v.toFixed(2) + " s" }),
              ctl.f("Motion depth", 0, 1, 0, { fmt: fmt.pct }),
              ctl.choice(
                "Scale",
                scales.map((s) => s.name),
                0,
              ),
              ctl.choice("Pattern", patterns, 0),
              ctl.choice("Rhythm", rhythms, 0),
              ctl.choice("Instrument", voices, 0),
              ctl.int("Octave", -2, 2, 0, { fmt: String }),
              ctl.int("Root note", 24, 84, 48, { fmt: R.noteName }),
              ctl.f("Motion rate", 0.01, 5, 0.1, {
                fmt: (v) => v.toFixed(2) + " Hz",
              }),
            );
            inst.scheduler = new A.Scheduler(
              () => {
                const tempo = d.id === "constellation" ? 110 : inst.c[0].value,
                  swing = d.id === "orbit" ? inst.c[5].value : 0;
                return (
                  (60 / tempo / 4) *
                  (inst.step % 2 === 0 ? 1 + swing : 1 - swing)
                );
              },
              (s, t) => tick(inst, t),
            );
            return {
              controls: inst.c,
              hero: [d.hero.slice(0, 2), d.hero.slice(2)],
              layers:
                d.id === "constellation"
                  ? ["KEYS", "SCENES"]
                  : d.id === "orbit"
                    ? ["GATES", "KEYS"]
                    : ["STATES", "KEYS"],
              routes: {
                sx: d.id === "constellation" ? 4 : 6,
                sy: 6,
                hl: 3,
                hr: 9,
              },
            };
          },
          padLabel: (inst, p) => {
            if (d.id === "orbit" && inst.kit.layerIdx === 0)
              return `${p + 1} ÷${1 + Math.floor(p / 4) * inst.c[1].value}`;
            if (d.id === "dream" && inst.kit.layerIdx === 0)
              return p < 4 ? ["DRIFT", "ANEMONE", "HAZE", "GLOW"][p] : "";
            if (d.id === "constellation" && inst.kit.layerIdx === 1)
              return p < 4
                ? ["OPEN ORGAN", "GLASS 7TH", "WIDE STRINGS", "MINOR ELEMENTS"][p]
                : "";
            return R.noteName(note(inst, p));
          },
          padState: (inst, p) =>
            inst.last[p] > performance.now()
              ? 3
              : d.id === "orbit" && inst.kit.layerIdx === 0 && inst.gates[p]
                ? 1
                : d.id === "dream" &&
                    inst.kit.layerIdx === 0 &&
                    p === inst.state
                  ? 1
                  : 0,
          noteOn(inst, p, vel, t) {
            if (d.id === "orbit" && inst.kit.layerIdx === 0) {
              inst.gates[p] = !inst.gates[p];
              return null;
            }
            if (d.id === "dream" && inst.kit.layerIdx === 0) {
              if (p < 4) inst.state = p;
              return null;
            }
            if (d.id === "constellation" && inst.kit.layerIdx === 1) {
              scene(inst, p % 4);
              return null;
            }
            return play(inst, p, t, true, vel);
          },
          transport: (inst) => ({
            label: () => (inst.run ? "STOP GENERATOR" : "RUN GENERATOR"),
            running: () => inst.run,
            toggle: () => {
              inst.run = !inst.run;
              if (inst.run) {
                inst.scheduler.start();
                inst.ch.active = true;
              } else {
                inst.scheduler.stop();
                inst.activeNotes.forEach((v) => v.stop(A.T()));
                inst.activeNotes.clear();
              }
            },
          }),
          line: (inst) =>
            inst.run
              ? `● RUNNING · STEP ${(inst.step % 16) + 1}`
              : "Generator ready · tap Run",
          drawRight(fb, inst, p) {
            S.card(
              fb,
              p,
              d.id === "constellation"
                ? "CONSTELLATION / HARMONY"
                : d.id === "orbit"
                  ? "POLYRHYTHMIC LANES"
                  : "DREAM STATES",
            );
            fb.ttf(
              inst.run ? "● GENERATOR RUNNING" : "○ GENERATOR STOPPED",
              330,
              99,
              14,
              p.accent,
              { weight: 600 },
            );
            fb.ttf(
              `${patterns[inst.c[11].value]} · ${rhythms[inst.c[12].value]}`,
              330,
              123,
              12,
              p.dim,
              { maxW: 275 },
            );
            if (d.id === "dream") {
              for (let n = 0; n < 4; n++) {
                const x = 330 + (n % 2) * 142,
                  y = 142 + Math.floor(n / 2) * 47;
                fb.rr(
                  x,
                  y,
                  134,
                  40,
                  6,
                  inst.state === n ? rgba(p.accent, 0.22) : rgba(p.ink, 0.04),
                  inst.state === n ? p.accent : rgba(p.ink, 0.15),
                );
                fb.ttf(
                  ["DRIFT", "ANEMONE", "HAZE", "GLOW"][n],
                  x + 67,
                  y + 25,
                  14,
                  p.ink,
                  { align: "center" },
                );
              }
            } else {
              for (let n = 0; n < 16; n++) {
                const x = 336 + (n % 4) * 68,
                  y = 142 + Math.floor(n / 4) * 34,
                  on = inst.last[n] > performance.now();
                fb.rr(
                  x,
                  y,
                  60,
                  28,
                  5,
                  on ? p.accent : rgba(p.ink, 0.04),
                  rgba(p.ink, 0.15),
                );
                fb.ttf(
                  d.id === "orbit" ? `${n + 1}` : R.noteName(note(inst, n)),
                  x + 30,
                  y + 19,
                  12,
                  on ? p.bg : p.ink,
                  { align: "center" },
                );
              }
            }
            fb.ttf(
              `${scales[inst.c[10].value].name} · ${voices[inst.c[13].value]}`,
              330,
              296,
              11,
              p.dim,
              { maxW: 275 },
            );
          },
        };
        function note(inst, n) {
          const c = inst.c,
            root =
              d.id === "constellation"
                ? c[0].value
                : d.id === "orbit"
                  ? c[2].value
                  : c[15].value;
          const deg =
            d.id === "constellation"
              ? (n % 4) * 2 +
                c[2].value +
                (n % 4 === 3 ? Math.round(c[4].value * 2) : 0)
              : d.id === "dream"
                ? (n % (Math.floor(c[3].value * 12) + 1)) +
                  Math.round(inst.state * c[4].value * 3)
                : n;
          return (
            root +
            degree(c[10].value, deg) +
            (d.id === "constellation"
              ? Math.floor(n / 4) * c[1].value * 12
              : 0) +
            c[14].value * 12
          );
        }
        function play(inst, n, t, held = false, vel = 0.8) {
          const previousNote = inst.lastNotes?.[n];
          inst.lastNotes ??= Array(16).fill(null);
          const c = inst.c,
            m = note(inst, n),
            f = A.midiHz(m),
            color = Math.max(
              0,
              Math.min(
                1,
                c[6].value +
                  Math.sin(t * c[16].value * Math.PI * 2) * c[9].value * 0.4,
              ),
            ),
            voice = c[13].value;
          const old = inst.activeNotes.get(n);
          old?.stop(t);
          let v;
          if (voice === 1 || voice === 5)
            v = A.fmVoice(inst.ch.input, t, f, vel, {
              rc: 1,
              r1: 2,
              r2: 3,
              i1: color * 4,
              i2: color * 2,
              decay: c[8].value,
              level: 0.16,
            });
          else
            v = A.subVoice(inst.ch.input, t, f, vel, {
              wave: ["sine", "sine", "square", "sawtooth", "triangle", "sine"][
                voice
              ],
              cutoff: 200 * 2 ** (color * 6),
              res: 0.5,
              atk: c[7].value,
              dec: 0.1,
              sus: 0.8,
              rel: c[8].value,
              level: 0.13,
            });
          if (
            d.id === "constellation" &&
            c[3].value > 0 &&
            previousNote != null &&
            v.sources
          ) {
            v.sources.forEach((o) => {
              if (o.frequency) {
                o.frequency.setValueAtTime(A.midiHz(previousNote), t);
                o.frequency.setTargetAtTime(f, t, Math.max(0.001, c[3].value));
              }
            });
          }
          inst.lastNotes[n] = m;
          inst.activeNotes.set(n, v);
          if (!held)
            v.stop(
              t + (d.id === "orbit" ? (c[3].value * 60) / c[0].value : 0.12),
            );
          inst.last[n] = performance.now() + 180;
          inst.events.push({ step: inst.step, note: m, time: t });
          if (inst.events.length > 256) inst.events.shift();
          return v;
        }
        function tick(inst, t) {
          inst.step++;
          const c = inst.c;
          if (
            d.id === "dream" &&
            inst.step % (c[1].value * 16) === 0 &&
            Math.random() < c[2].value
          )
            inst.state = (inst.state + 1) % 4;
          const count = d.id === "constellation" ? c[5].value : 16;
          if (!rhythmGate(c[12].value, inst.step)) return;
          const mask =
            d.id === "constellation" && c[11].value === 5
              ? (1 << count) - 1
              : patternMask(
                  c[11].value,
                  inst.step,
                  count,
                  Math.floor(Math.random() * 65536),
                  inst,
                );
          for (let n = 0; n < 16; n++) {
            let fire = !!(mask & (1 << n));
            if (d.id === "orbit")
              fire =
                inst.gates[n] &&
                (c[11].value === 0 || fire) &&
                inst.step % (1 + Math.floor(n / 4) * c[1].value) === 0 &&
                Math.random() < c[4].value;
            else if (d.id === "dream")
              fire = fire && Math.random() < c[5].value;
            if (fire) play(inst, n, t);
          }
        }
        function scene(inst, n) {
          const values = d.defaults.slice();
          if (d.id === "constellation") {
            values[1] = [1, 2, 3, 1][n];
            values[2] = n;
            values[4] = n * 0.25;
          } else if (d.id === "orbit") {
            values[0] = [110, 145, 82, 58][n];
            values[1] = [3, 5, 2, 7][n];
            values[4] = [1, 0.75, 0.95, 0.6][n];
          } else {
            values[0] = [100, 135, 65, 88][n];
            values[1] = [4, 2, 8, 6][n];
            values[3] = [0.5, 0.9, 0.25, 0.65][n];
          }
          values.forEach((v, k) => (inst.c[k].base = v));
          inst.c[13].base = (
            d.id === "constellation"
              ? [4, 1, 3, 2]
              : d.id === "orbit"
                ? [3, 1, 5, 3]
                : [1, 5, 3, 2]
          )[n];
          inst.c[6].base = [0.5, 0.85, 0.3, 0.65][n];
          inst.c[9].base = [0, 0.35, 0.15, 0.5][n];
          inst.c[8].base = [0.45, 0.8, 1.5, 0.25][n];
          inst.kit.flash(`Scene ${n + 1}`);
        }

        const inst = R.playApp(spec)(os);
        inst.sequenceTick = (t) => tick(inst, t);
        inst.noteAt = (n) => note(inst, n);
        inst.applyScene = (n) => scene(inst, n);
        return inst;
      },
    }),
  );
})();
