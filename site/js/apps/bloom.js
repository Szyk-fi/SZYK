/* ROVE Bloom: eight independent dot-orbit sequencers. Maths/presets are adapted from
   src/apps/bloom.rs; no sweeping arm and no unrelated drum-ring substitute. */
(() => {
  "use strict";
  const R = window.ROVE,
    A = R.audio,
    S = R.slint,
    { ctl, fmt, rgba } = R,
    pal = S.pal("#d3e0bc", "#26391e", "#79612c", "#65724e"),
    presets = R.data.bloom,
    scales = R.data.scales;
  const mod = (x, n) => ((x % n) + n) % n;
  function speed(d, curve) {
    if (curve === 1)
      return 1 + Math.floor(d / 2) * 0.2 * (d % 2 ? 0.5 * 5 : 0.5);
    if (curve === 2) return 1 + Math.floor(d / 4) * 0.2 * 3;
    return 1 + d * 0.2;
  }
  function crosses(a, b, target) {
    const lo = Math.min(a, b),
      hi = Math.max(a, b);
    if (hi - lo > 3) return true;
    const start = Math.floor(lo - target) - 1;
    for (let k = 0; k < 5; k++) {
      const t = target + start + k;
      if (t > lo && t <= hi) return true;
    }
    return false;
  }
  function display(raw, direction) {
    const p = mod(raw, direction === 2 ? 2 : 1);
    return direction === 2 && p > 1 ? 2 - p : p;
  }
  R.bloomMath = { speed, crosses, display };
  R.registerApp({
    id: "bloom",
    name: "Anemone",
    category: "sequencer",
    desc: "Eight independent shapes: note-carrying dots orbit and fire as they cross enabled outer trigger dots. 50 native patterns.",
    create: (os) => {
      let inst;
      const shapes = [],
        master = ctl.f("Master BPM", 40, 300, 120, {
          fmt: (v) => Math.round(v) + " bpm",
        }),
        focus = ctl.int("Shape", 1, 8, 1, {
          fmt: (v) => `Shape ${v}`,
          onChange: (v) => select(v - 1),
        });
      const reset = (s) => {
        s.phases.fill(0);
        if (s.c[19].value)
          s.phases.forEach((_, n) => (s.phases[n] = Math.random()));
        s.lastDot = s.lastOuter = -1;
      };
      function pattern(s, n) {
        const p = presets.presets[n];
        s.c[8].base = p.dots;
        s.c[9].base = p.outer;
        s.c[3].base = p.dot_angle_offset;
        s.c[7].base = p.ring_rotation_offset;
        s.c[1].base = p.outer_angle_offset;
        s.curve = p.speed_curve;
        s.outer = p.outer_active.slice();
        reset(s);
      }
      function select(n) {
        if (!inst) return;
        inst.kit.releaseThrows();
        inst.selected = n;
        focus.base = n + 1;
        inst.c = shapes[n].c;
        inst.kit.controls = inst.c;
        inst.kit.menuControls = inst.c;
        inst.kit.cfg.controls = inst.c;
        inst.kit.flash(`Shape ${n + 1}`);
      }
      for (let n = 0; n < 8; n++) {
        const s = {
          run: false,
          phases: Array(32).fill(0),
          outer: Array(8).fill(true),
          curve: 0,
          custom: Array(12).fill(false),
          lastDot: -1,
          lastOuter: -1,
          last: 0,
          triggerCount: 0,
        };
        s.c = [
          ctl.f("Speed", 0.02, 4, 0.25, {
            fmt: (v) => v.toFixed(2) + " Hz",
            log: true,
          }),
          ctl.f("Outer angle offset", -1, 1, 0, { fmt: fmt.pct }),
          ctl.f("Probability", 0, 1, 1, { fmt: fmt.pct }),
          ctl.f("Dot angle offset", -1, 1, 0, { fmt: fmt.pct }),
          ctl.f("Timbre", 0, 1, 0.5, { fmt: fmt.pct }),
          ctl.f("Harmonics", 0, 1, 0.5, { fmt: fmt.pct }),
          ctl.f("Decay", 0, 1, 0.4, { fmt: fmt.pct }),
          ctl.f("Ring rotation", -1, 1, 0, { fmt: fmt.pct }),
          ctl.int("Inner dots", 2, 32, 8, {
            fmt: String,
            onChange: () => reset(s),
          }),
          ctl.int("Outer dots", 1, 8, 3, {
            fmt: String,
            onChange: () => reset(s),
          }),
          ctl.choice("Pattern", presets.names, 0, {
            onChange: (v) => pattern(s, v),
          }),
          ctl.choice("Scale", [...scales.map((s) => s.name), "Custom"], 0),
          ctl.choice(
            "Root",
            ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"],
            0,
          ),
          ctl.int("Octave range", 1, 4, 2, { fmt: String }),
          ctl.choice("Direction", ["Forward", "Reverse", "Ping-Pong"], 0),
          focus,
          ctl.bool("Tempo sync", 0),
          ctl.choice(
            "Clock divide",
            ["/8", "/4", "/2", "×1", "×2", "×3", "×4", "×8", "×16"],
            3,
          ),
          master,
          ctl.bool("Random start", 0),
          ctl.f("Level", 0, 1, 0.7, { fmt: fmt.pct }),
          ctl.bool("Retrigger", 0, {
            onChange: () => {
              reset(s);
              s.c[21].base = 0;
            },
          }),
          ctl.int("Lowest note", 0, 127, 0, { fmt: R.noteName }),
          ctl.int("Highest note", 0, 127, 127, { fmt: R.noteName }),
          ctl.choice("Transpose", ["−24", "−12", "0", "+12", "+24"], 2),
          ctl.f("Velocity min", 0, 1, 0.6, { fmt: fmt.pct }),
          ctl.f("Velocity max", 0, 1, 1, { fmt: fmt.pct }),
        ];
        shapes.push(s);
      }
      const spec = {
        name: "Anemone",
        pal,
        crumb: "DOT ORBIT SEQUENCER",
        kit(i) {
          i.shapes = shapes;
          i.selected = 0;
          i.events = [];
          i.c = shapes[0].c;
          i.shapeButtons = [];
          i.outerPoints = [];
          return {
            controls: i.c,
            hero: [
              [0, 1],
              [2, 3],
              [4, 5],
              [6, 7],
            ],
            native: false,
            browse: 10,
            throws: [
              { control: 0, to: 1, label: "FAST" },
              { control: 0, to: 0, label: "CRAWL" },
              { control: 1, to: 0.75, label: "FLIP" },
              { control: 3, to: 0.6, label: "FAN" },
              { control: 7, to: 0.75, label: "MIRROR" },
              { control: 2, to: 0, label: "HUSH" },
              { control: 4, to: 1, label: "BRIGHT" },
              { control: 6, to: 1, label: "LONG" },
            ],
            routes: { sx: 0, sy: 1, hl: 3, hr: 2 },
          };
        },
        noteOn(i, p) {
          const s = shapes[i.selected];
          if (p < 12) {
            s.custom[p] = !s.custom[p];
            s.c[11].base = 16;
          }
          return null;
        },
        padLabel: (i, p) =>
          p < 12
            ? ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"][
                (p + i.c[12].value) % 12
              ]
            : "",
        padState: (i, p) => (shapes[i.selected].custom[p] ? 3 : 0),
        transport: (i) => ({
          label: () => (shapes[i.selected].run ? "STOP SHAPE" : "RUN SHAPE"),
          running: () => shapes[i.selected].run,
          toggle: () => {
            const s = shapes[i.selected];
            s.run = !s.run;
            i.ch.active = shapes.some((s) => s.run);
          },
        }),
        line: (i) =>
          `Shape ${i.selected + 1} · ${shapes[i.selected].triggerCount} notes`,
        tick(i, inp) {
          const p = inp.ptr;
          if (p?.type === "down") {
            const b = i.shapeButtons.find(
              (b) =>
                p.x >= b.x && p.x < b.x + b.w && p.y >= b.y && p.y < b.y + b.h,
            );
            if (b) select(b.n);
            else {
              const o = i.outerPoints.find(
                (o) => Math.hypot(p.x - o.x, p.y - o.y) < 13,
              );
              if (o)
                shapes[i.selected].outer[o.n] = !shapes[i.selected].outer[o.n];
            }
          }
        },
        drawRight(fb, i, p) {
          const s = shapes[i.selected],
            c = s.c;
          i.shapeButtons = [];
          for (let n = 0; n < 8; n++) {
            const x = 324 + (n % 4) * 74,
              y = 48 + Math.floor(n / 4) * 27;
            fb.rr(
              x,
              y,
              69,
              24,
              5,
              n === i.selected ? rgba(p.accent, 0.25) : rgba(p.ink, 0.04),
              n === i.selected ? p.accent : rgba(p.ink, 0.15),
            );
            fb.ttf(
              `${n + 1}${shapes[n].run ? " ●" : ""}`,
              x + 34,
              y + 17,
              12,
              p.ink,
              { align: "center" },
            );
            i.shapeButtons.push({ n, x, y, w: 69, h: 24 });
          }
          fb.ttf(presets.names[c[10].value], 324, 126, 23, p.ink, {
            family: "sans",
            weight: 700,
            maxW: 290,
          });
          const cx = 472,
            cy = 214,
            r = 77;
          i.outerPoints = [];
          for (let d = 0; d < c[8].value; d++) {
            const rad = ((d + 0.5) / c[8].value) * r;
            fb.arc(cx, cy, rad, 0, Math.PI * 2, rgba(p.accent, 0.09), 1);
            const bias = c[3].value * d + (d % 2 ? c[7].value : 0),
              a =
                (display(s.phases[d], c[14].value) + bias) * Math.PI * 2 -
                Math.PI / 2,
              x = cx + Math.cos(a) * rad,
              y = cy + Math.sin(a) * rad,
              hit = d === s.lastDot && performance.now() - s.last < 150;
            fb.disc(
              x - (hit ? 4 : 2),
              y - (hit ? 4 : 2),
              hit ? 8 : 4,
              hit ? "#bd691d" : p.accent,
            );
          }
          fb.arc(cx, cy, r, 0, Math.PI * 2, rgba(p.accent, 0.5), 1);
          for (let o = 0; o < c[9].value; o++) {
            const a = (o / c[9].value + c[1].value) * Math.PI * 2 - Math.PI / 2,
              x = cx + Math.cos(a) * r,
              y = cy + Math.sin(a) * r,
              hit = o === s.lastOuter && performance.now() - s.last < 150;
            fb.disc(
              x - 6,
              y - 6,
              12,
              s.outer[o] ? (hit ? "#e1a834" : p.accent) : rgba(p.ink, 0.15),
            );
            i.outerPoints.push({ n: o, x, y });
          }
          fb.ttf(
            `${c[8].value} NOTES · ${c[9].value} TRIGGERS`,
            324,
            310,
            11,
            p.dim,
          );
          fb.ttf(s.run ? "● RUNNING" : "○ READY", 620, 310, 11, p.accent, {
            align: "right",
          });
        },
      };
      inst = R.playApp(spec)(os);
      inst.kit.layers.push({ kind: "native", label: "SCALE" });
      let lastTime = A.T();
      const timer = setInterval(() => {
        const now = A.T(),
          dt = Math.max(0, Math.min(0.25, now - lastTime));
        lastTime = now;
        advance(dt, now);
      }, 10);
      function advance(dt, now) {
        shapes.forEach((s, n) => {
          if (!s.run || !A.ctx) return;
          const c = s.c,
            speedHz = c[16].value
              ? (master.value / 60) *
                [0.125, 0.25, 0.5, 1, 2, 3, 4, 8, 16][c[17].value]
              : c[0].value;
          for (let d = 0; d < c[8].value; d++) {
            const prev = s.phases[d],
              next =
                prev +
                speedHz *
                  0.35 *
                  speed(d, s.curve) *
                  (c[14].value === 1 ? -1 : 1) *
                  dt;
            s.phases[d] = next;
            const bias = c[3].value * d + (d % 2 ? c[7].value : 0);
            for (let o = 0; o < c[9].value; o++) {
              if (
                !s.outer[o] ||
                !crosses(prev, next, o / c[9].value + c[1].value - bias) ||
                Math.random() >= c[2].value
              )
                continue;
              const ints =
                  c[11].value === 16
                    ? s.custom.flatMap((on, k) => (on ? [k] : []))
                    : scales[c[11].value].notes,
                scale = ints.length ? ints : [0],
                pos = Math.min(
                  scale.length * c[13].value - 1,
                  Math.floor(
                    ((d + 0.5) / c[8].value) * scale.length * c[13].value,
                  ),
                ),
                note = Math.max(
                  c[22].value,
                  Math.min(
                    c[23].value,
                    60 +
                      c[12].value +
                      scale[pos % scale.length] +
                      Math.floor(pos / scale.length) * 12 +
                      [-24, -12, 0, 12, 24][c[24].value],
                  ),
                );
              const velocity =
                  Math.min(c[25].value, c[26].value) +
                  Math.random() * Math.abs(c[25].value - c[26].value),
                v = A.fmVoice(
                  inst.ch.input,
                  now + 0.003,
                  A.midiHz(note),
                  velocity,
                  {
                    rc: 1,
                    r1: 1 + c[5].value * 4,
                    r2: 2,
                    i1: c[4].value * 3,
                    i2: c[5].value,
                    decay: 0.05 + c[6].value * 0.95,
                    level:
                      (c[20].value * 0.13) /
                      Math.sqrt(
                        Math.max(1, shapes.filter((s) => s.run).length),
                      ),
                  },
                );
              s.lastDot = d;
              s.lastOuter = o;
              s.last = performance.now();
              s.triggerCount++;
              inst.events.push({ shape: n, dot: d, outer: o, note, time: now });
              if (inst.events.length > 512) inst.events.shift();
            }
          }
        });
      }
      inst.advance = advance;
      inst.selectShape = select;
      inst.resetShape = (n) => reset(shapes[n]);
      inst.stopAll = () => {
        shapes.forEach((s) => (s.run = false));
      };
      inst.backgroundTimer = timer;
      return inst;
    },
  });
})();
