/* Gravity/capture integration follows src/apps/nebula.rs sample by sample. */
(() => {
  "use strict";
  const R = window.ROVE,
    A = R.audio,
    S = R.slint,
    { ctl, fmt, rgba } = R,
    pal = S.pal("#151423", "#eee9fa", "#b6a7ee", "#9a91b2");
  class Physics {
    constructor() {
      this.reset();
    }
    reset() {
      this.p = Array.from({ length: 16 }, (_, n) => {
        const r = 0.2 + (0.5 * n) / 16,
          a = n * 2.3999632;
        return {
          x: r * Math.cos(a),
          y: r * Math.sin(a),
          vx: 0,
          vy: 0,
          cool: 0,
        };
      });
      this.wells = Array.from({ length: 3 }, (_, n) => {
        const a = -Math.PI / 2 + (n / 3) * Math.PI * 2;
        return { x: Math.cos(a) * 0.62, y: Math.sin(a) * 0.62 };
      });
    }
    advance(frames, sr, c, onCapture) {
      const dt = 1 / sr,
        gravity = c.gravity * 0.18,
        damping = 0.05 + c.damping * 2.45;
      for (let frame = 0; frame < frames; frame++)
        for (let n = 0; n < c.count; n++) {
          const p = this.p[n];
          p.cool = Math.max(0, p.cool - dt);
          let ax = 0,
            ay = 0,
            well = -1;
          for (let w = 0; w < 3; w++) {
            if (!c.wells[w]) continue;
            const t = this.wells[w],
              dx = t.x - p.x,
              dy = t.y - p.y,
              dist2 = dx * dx + dy * dy,
              dist = Math.max(1e-4, Math.sqrt(dist2));
            if (dist < c.radius && p.cool <= 0) {
              well = w;
              break;
            }
            const force = gravity / Math.max(dist2, c.radius * c.radius * 0.5);
            ax += (force * dx) / dist;
            ay += (force * dy) / dist;
          }
          if (well >= 0) {
            const w = this.wells[well],
              dx = p.x - w.x,
              dy = p.y - w.y,
              dist = Math.max(1e-4, Math.hypot(dx, dy)),
              speed = Math.min(1, Math.hypot(p.vx, p.vy) / 3);
            p.vx = dx / dist;
            p.vy = dy / dist;
            p.cool = 0.12;
            onCapture(well, speed, n);
          } else {
            p.vx += ax * dt;
            p.vy += ay * dt;
          }
          p.vx *= Math.max(0, 1 - damping * dt);
          p.vy *= Math.max(0, 1 - damping * dt);
          const speed = Math.hypot(p.vx, p.vy);
          if (speed > 3) {
            p.vx *= 3 / speed;
            p.vy *= 3 / speed;
          }
          p.x += p.vx * dt;
          p.y += p.vy * dt;
          const r = Math.hypot(p.x, p.y);
          if (r > 1) {
            const nx = p.x / r,
              ny = p.y / r,
              dot = p.vx * nx + p.vy * ny;
            p.vx = (p.vx - 2 * dot * nx) * 0.85;
            p.vy = (p.vy - 2 * dot * ny) * 0.85;
            p.x = nx;
            p.y = ny;
          }
        }
    }
  }
  R.NebulaPhysics = Physics;
  R.registerApp({
    id: "nebula",
    name: "Nebula",
    category: "sequencer",
    desc: "Gravity pulls particles into three fixed wells. Real captures trigger notes; damping, radius and speed shape the rhythm.",
    create: (os) => {
      const spec = {
        name: "Nebula",
        pal,
        crumb: "PARTICLE GRAVITY",
        kit(i) {
          i.physics = new Physics();
          i.run = false;
          i.events = [];
          i.c = [
            ctl.f("Gravity", 0, 1, 0.5, { fmt: fmt.pct }),
            ctl.f("Damping", 0, 1, 0.35, { fmt: fmt.pct }),
            ctl.f("Timbre", 0, 1, 0.5, { fmt: fmt.pct }),
            ctl.f("Decay", 0, 1, 0.4, { fmt: fmt.pct }),
            ctl.int("Particles", 2, 16, 8, { fmt: String }),
            ctl.f("Capture radius", 0.04, 0.3, 0.12, { fmt: fmt.d2 }),
            ctl.choice(
              "Scale",
              R.data.scales.map((s) => s.name),
              0,
            ),
            ctl.choice(
              "Root",
              ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"],
              0,
            ),
            ctl.int("Octave range", 1, 4, 2, { fmt: String }),
            ctl.f("Velocity min", 0, 1, 0.5, { fmt: fmt.pct }),
            ctl.f("Velocity max", 0, 1, 1, { fmt: fmt.pct }),
            ctl.bool("Well 1", 1),
            ctl.bool("Well 2", 1),
            ctl.bool("Well 3", 1),
          ];
          return {
            controls: i.c,
            hero: [
              [0, 1],
              [2, 3],
            ],
            native: false,
            throws: [
              { label: "PULL", control: 0, to: 1 },
              { label: "COAST", control: 1, to: 0 },
              { label: "BRIGHT", control: 2, to: 1 },
              { label: "LONG", control: 3, to: 1 },
            ],
            routes: { sx: 0, sy: 1, hl: 2, hr: 3 },
          };
        },
        noteOn() {
          return null;
        },
        padLabel: () => "",
        transport: (i) => ({
          label: () => (i.run ? "STOP" : "RUN"),
          running: () => i.run,
          toggle: () => (i.run = !i.run),
        }),
        drawRight(fb, i, p) {
          S.card(fb, p, "GRAVITY ARENA");
          const cx = 472,
            cy = 178,
            r = 104;
          fb.arc(cx, cy, r, 0, Math.PI * 2, rgba(p.accent, 0.25), 1);
          i.physics.wells.forEach((w, n) => {
            const x = cx + w.x * r,
              y = cy + w.y * r,
              on = i.c[11 + n].value;
            fb.disc(x - 8, y - 8, 16, on ? p.accent : rgba(p.ink, 0.12));
            fb.ttf(`${n + 1}`, x, y + 4, 10, p.bg, { align: "center" });
          });
          i.physics.p
            .slice(0, i.c[4].value)
            .forEach((t) =>
              fb.disc(cx + t.x * r - 3, cy + t.y * r - 3, 6, p.ink),
            );
          fb.ttf(
            `${i.c[4].value} particles · ${i.events.length} captures`,
            330,
            302,
            12,
            p.dim,
          );
        },
        tick(i, inp) {
          if (inp.ptr?.type === "down") {
            const p = inp.ptr;
            const w = i.physics.wells.findIndex(
              (w) =>
                Math.hypot(p.x - (472 + w.x * 104), p.y - (178 + w.y * 104)) <
                16,
            );
            if (w >= 0) i.c[11 + w].base = 1 - i.c[11 + w].base;
          }
        },
      };
      const inst = R.playApp(spec)(os);
      let time = A.T();
      setInterval(() => {
        const now = A.T(),
          frames = Math.min(
            4800,
            Math.max(0, Math.round((now - time) * 48000)),
          );
        time = now;
        if (!inst.run || !A.ctx) return;
        const c = inst.c;
        inst.physics.advance(
          frames,
          48000,
          {
            gravity: c[0].value,
            damping: c[1].value,
            count: c[4].value,
            radius: c[5].value,
            wells: [c[11].value, c[12].value, c[13].value],
          },
          (well, speed) => {
            const s = R.data.scales[c[6].value].notes,
              total = s.length * c[8].value,
              pos = Math.floor((well / 3) * total) % total,
              note =
                60 +
                c[7].value +
                s[pos % s.length] +
                Math.floor(pos / s.length) * 12 +
                Math.round(speed * 4),
              velocity =
                Math.min(c[9].value, c[10].value) +
                speed * Math.abs(c[10].value - c[9].value);
            A.fmVoice(inst.ch.input, now + 0.003, A.midiHz(note), velocity, {
              rc: 1,
              r1: 2,
              r2: 5,
              i1: c[2].value * 3,
              i2: 0.4,
              decay: 0.05 + c[3].value * 0.95,
              level: 0.12,
            });
            inst.events.push({ well, note, time: now });
            if (inst.events.length > 512) inst.events.shift();
          },
        );
      }, 10);
      inst.stopAll = () => (inst.run = false);
      return inst;
    },
  });
})();
