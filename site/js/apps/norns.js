/* Real ROVE Lua scripts and host prelude, with an audio-worklet port of its PolyPerc/softcut engine. */
(() => {
  "use strict";
  const R = window.ROVE,
    A = R.audio,
    S = R.slint,
    pal = S.pal("#10182f", "#ecf1ff", "#6f9fff", "#a9b5d9");
  const FONT5X8 = [
    0, 0, 162, 1, 0, 0, 0, 0, 0, 0, 1, 20, 167, 34, 132, 34, 0, 0, 0, 2, 1, 21,
    250, 42, 132, 65, 36, 64, 0, 2, 1, 20, 167, 17, 4, 65, 24, 64, 0, 4, 1, 1,
    242, 170, 128, 65, 61, 240, 120, 8, 0, 0, 167, 10, 128, 65, 24, 67, 0, 144,
    1, 0, 162, 1, 64, 34, 36, 66, 1, 208, 0, 0, 0, 0, 0, 0, 0, 4, 0, 128, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 33, 25, 226, 121, 158, 99, 0, 1, 1, 4, 83, 36, 70,
    66, 2, 148, 152, 98, 0, 138, 81, 4, 202, 115, 132, 100, 152, 100, 120, 66,
    81, 24, 47, 10, 68, 147, 128, 4, 0, 68, 81, 33, 34, 74, 72, 144, 152, 98,
    120, 128, 35, 188, 194, 49, 136, 99, 24, 65, 1, 4, 0, 0, 0, 0, 0, 0, 0, 128,
    0, 0, 48, 0, 0, 0, 0, 0, 0, 0, 0, 0, 75, 56, 206, 123, 204, 147, 157, 40,
    74, 76, 156, 165, 41, 66, 18, 145, 9, 72, 123, 82, 172, 185, 9, 115, 144,
    241, 9, 136, 123, 210, 175, 165, 9, 66, 22, 145, 9, 72, 74, 210, 148, 165,
    41, 66, 18, 145, 41, 72, 74, 210, 68, 184, 206, 122, 12, 147, 145, 47, 74,
    76, 48, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 227, 56,
    199, 74, 82, 148, 124, 232, 56, 128, 148, 165, 34, 74, 82, 148, 68, 136, 9,
    64, 148, 164, 130, 74, 82, 98, 136, 132, 8, 0, 230, 184, 66, 74, 94, 97, 16,
    130, 8, 0, 133, 165, 34, 73, 158, 145, 32, 129, 8, 0, 131, 36, 194, 49, 146,
    145, 60, 225, 56, 0, 0, 128, 0, 0, 0, 0, 0, 0, 0, 30, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 64, 32, 1, 0, 128, 129, 5, 6, 0, 0, 32, 32, 1, 1, 64, 128, 1, 2, 0,
    0, 3, 184, 103, 49, 12, 227, 5, 34, 107, 140, 4, 164, 137, 91, 146, 145, 5,
    194, 86, 82, 4, 164, 137, 97, 14, 145, 5, 34, 86, 82, 3, 184, 103, 49, 2,
    147, 149, 39, 86, 76, 0, 0, 0, 0, 12, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    96, 96, 0, 0, 0, 4, 0, 0, 0, 0, 130, 17, 68, 0, 0, 4, 0, 0, 0, 0, 66, 34,
    138, 227, 168, 110, 73, 81, 148, 189, 130, 24, 2, 148, 180, 196, 73, 85,
    100, 136, 66, 32, 4, 227, 160, 37, 73, 85, 99, 144, 130, 16, 0, 128, 160,
    194, 56, 138, 148, 188, 98, 96, 4, 128, 128, 0, 0, 0, 3, 0, 0, 0, 0,
  ];
  let dataPromise;
  const data = () =>
    dataPromise ||
    (dataPromise = fetch("assets/norns/scripts.json?v=062d5eafcc49").then(
      (r) => {
        if (!r.ok) throw Error("Script library unavailable");
        return r.json().then(async (d) => {
          for (const f of await R.native.restore()) {
            if (/\.lua$/i.test(f.name)) {
              const name =
                "user/" +
                f.name
                  .split("/")
                  .at(-1)
                  .replace(/\.lua$/i, "");
              d.scripts[name] = new TextDecoder().decode(f.data);
            }
          }
          return d;
        });
      },
    ));
  R.registerApp({
    id: "norns",
    name: "Norns",
    category: "sequencer",
    desc: "Runs the actual bundled Lua scripts, their screens, clocks, encoders, keys, params, PolyPerc and softcut.",
    create(os) {
      const i = {
        view: "full",
        pal,
        ch: A.channel("Norns"),
        mode: "select",
        names: [],
        selected: 0,
        paramSel: 0,
        paramRows: [],
        worker: null,
        node: null,
        started: false,
        status: "Loading script library…",
        frames: 0,
        noteCount: 0,
        regions: [],
        keys: [false, false, false],
        generation: 0,
        grid: Array(128).fill(0),
        arc: Array(256).fill(0),
        gridTouches: new Map(),
      };
      const canvas = document.createElement("canvas");
      canvas.width = 128;
      canvas.height = 64;
      const g = canvas.getContext("2d");
      let x = 0,
        y = 0,
        level = 15,
        path = false;
      function colour() {
        return `rgb(${Math.round(level * 17)},${Math.round(level * 17)},${Math.round(level * 17)})`;
      }
      function render(commands) {
        for (const [n, ...a] of commands) {
          g.fillStyle = g.strokeStyle = colour();
          switch (n) {
            case "clear":
              g.fillStyle = "#000";
              g.fillRect(0, 0, 128, 64);
              g.beginPath();
              path = false;
              break;
            case "level":
              level = Math.max(0, Math.min(15, a[0]));
              break;
            case "line_width":
              g.lineWidth = Math.max(0.5, a[0]);
              break;
            case "move":
              x = a[0];
              y = a[1];
              g.moveTo(x, y);
              path = true;
              break;
            case "move_rel":
              x += a[0];
              y += a[1];
              g.moveTo(x, y);
              path = true;
              break;
            case "line":
              if (!path) g.moveTo(x, y);
              x = a[0];
              y = a[1];
              g.lineTo(x, y);
              path = true;
              break;
            case "line_rel":
              if (!path) g.moveTo(x, y);
              x += a[0];
              y += a[1];
              g.lineTo(x, y);
              path = true;
              break;
            case "rect":
              g.rect(...a);
              x = a[0];
              y = a[1];
              path = true;
              break;
            case "circle":
              g.moveTo(a[0] + a[2], a[1]);
              g.arc(a[0], a[1], Math.max(0, a[2]), 0, Math.PI * 2);
              x = a[0] + a[2];
              y = a[1];
              path = true;
              break;
            case "arc":
              g.arc(a[0], a[1], Math.max(0, a[2]), a[3], a[4]);
              x = a[0] + Math.cos(a[4]) * a[2];
              y = a[1] + Math.sin(a[4]) * a[2];
              path = true;
              break;
            case "curve":
              g.bezierCurveTo(...a);
              x = a[4];
              y = a[5];
              path = true;
              break;
            case "curve_rel":
              g.bezierCurveTo(
                x + a[0],
                y + a[1],
                x + a[2],
                y + a[3],
                x + a[4],
                y + a[5],
              );
              x += a[4];
              y += a[5];
              path = true;
              break;
            case "close":
              g.closePath();
              break;
            case "stroke":
              g.stroke();
              g.beginPath();
              path = false;
              break;
            case "fill":
              g.fill();
              g.beginPath();
              path = false;
              break;
            case "pixel":
              g.rect(Math.floor(a[0]), Math.floor(a[1]), 1, 1);
              path = true;
              break;
            case "text":
            case "text_right":
            case "text_center":
              {
                const text = String(a[0] ?? ""),
                  width = text.length * 5;
                let xx = Math.round(
                  x -
                    (n === "text_right"
                      ? width
                      : n === "text_center"
                        ? width / 2
                        : 0),
                );
                const yy = Math.round(y) - 6;
                for (const ch of text) {
                  const code =
                      Math.max(32, Math.min(127, ch.charCodeAt(0))) - 32,
                    gx = (code % 16) * 5,
                    gy = Math.floor(code / 16) * 8;
                  for (let row = 0; row < 8; row++)
                    for (let col = 0; col < 5; col++) {
                      const at = (gy + row) * 80 + gx + col;
                      if (FONT5X8[Math.floor(at / 8)] & (128 >> (at % 8)))
                        g.fillRect(xx + col, yy + row, 1, 1);
                    }
                  xx += 5;
                }
                if (n === "text") x += width;
              }
              break;
          }
        }
      }
      const send = (m) => i.worker?.postMessage(m);
      const enc = (n, delta) => {
        send({ type: "enc", n, delta });
        i.status = `E${n} ${delta > 0 ? "+" : ""}${delta}`;
      };
      function key(n, z) {
        if (i.keys[n - 1] === !!z) return;
        i.keys[n - 1] = !!z;
        send({ type: "key", n, z });
      }
      function release() {
        for (let n = 1; n <= 3; n++) key(n, 0);
        for (const n of [60, 62, 64, 65, 67, 69, 71, 72])
          send({ type: "midi", data: [0x80, n, 0] });
        i.gridTouches.forEach((p) =>
          send({ type: "gridKey", x: p.x, y: p.y, z: 0 }),
        );
        i.gridTouches.clear();
        i.drag = null;
      }
      function stop() {
        i.generation++;
        release();
        i.worker?.terminate();
        i.worker = null;
        i.node?.port.postMessage([["reset"]]);
        i.started = false;
        i.mode = "select";
        i.status = "Select a script";
      }
      async function load(name = i.names[i.selected]) {
        if (!name) return;
        stop();
        const generation = i.generation;
        i.status = `Starting ${name}…`;
        i.error = null;
        try {
          const d = await data();
          if (!A.ctx) A.init();
          await R.native.start();
          R.native.resume();
          if (generation !== i.generation) return;
          i.node = {
            port: {
              postMessage: (commands) =>
                R.native.worker.postMessage({ type: "norns", commands }),
            },
          };
          i.node.port.postMessage([["reset"]]);
          i.worker = new Worker("js/norns/worker.js");
          i.name = name;
          i.selected = Math.max(0, i.names.indexOf(name));
          i.paramSel = 0;
          level = 15;
          x = y = 0;
          g.lineWidth = 1;
          g.fillStyle = "#000";
          g.fillRect(0, 0, 128, 64);
          g.beginPath();
          path = false;
          i.mode = "play";
          i.frames = i.noteCount = 0;
          i.paramRows = [];
          i.worker.onmessage = ({ data: m }) => {
            if (generation !== i.generation) return;
            if (m.type === "gridFrame") i.grid = m.leds;
            if (m.type === "arcFrame") i.arc = m.leds;
            if (m.type === "commands") i.node.port.postMessage(m.commands);
            if (m.type === "frame") {
              render(m.commands);
              i.frames = m.frames;
              i.noteCount = m.notes;
            }
            if (m.type === "params") i.paramRows = m.rows;
            if (m.type === "ready") {
              i.started = true;
              i.status = `${name} · PolyPerc / softcut · real Lua`;
            }
            if (m.type === "error") {
              i.error = m.message;
              i.status = m.message;
              i.started = false;
              i.node.port.postMessage([["reset"]]);
            }
            if (m.type === "log") i.lastLog = m.message;
          };
          i.worker.onerror = (e) => {
            i.error = e.message;
            i.status = e.message;
            i.started = false;
            i.node.port.postMessage([["reset"]]);
          };
          i.worker.postMessage({ type: "load", name, data: d });
        } catch (e) {
          i.error = e.message;
          i.status = e.message;
          i.started = false;
        }
      }
      data()
        .then((d) => {
          i.names = Object.keys(d.scripts).sort();
          i.status = `${i.names.length} native scripts · tap one to start`;
        })
        .catch((e) => (i.status = e.message));
      window.addEventListener("rove-script-import", ({ detail }) =>
        data().then((d) => {
          d.scripts[detail.name] = detail.code;
          i.names = Object.keys(d.scripts).sort();
        }),
      );
      function params() {
        if (!i.started) return;
        i.mode = i.mode === "params" ? "play" : "params";
        send({ type: "params" });
      }
      function button(fb, label, x, y, w, h, fn, lit = false) {
        fb.rr(
          x,
          y,
          w,
          h,
          6,
          lit ? pal.accent : R.rgba(pal.ink, 0.06),
          R.rgba(pal.ink, 0.2),
        );
        fb.ttf(label, x + w / 2, y + h * 0.65, 12, lit ? pal.bg : pal.ink, {
          align: "center",
          maxW: w - 8,
        });
        i.regions.push({ label, x, y, w, h, fn });
      }
      const hit = (p, r) =>
        p.x >= r.x && p.x < r.x + r.w && p.y >= r.y && p.y < r.y + r.h;
      i.tick = (inp) => {
        if (i.mode === "select") {
          if (inp.navY)
            i.selected = Math.max(
              0,
              Math.min(i.names.length - 1, i.selected + Math.sign(inp.navY)),
            );
          if (inp.select) load();
        } else {
          if (inp.down[10]) params();
          if (inp.down[11]) stop();
          if (i.mode === "params") {
            if (inp.navY)
              i.paramSel = Math.max(
                0,
                Math.min(
                  i.paramRows.length - 1,
                  i.paramSel + Math.sign(inp.navY),
                ),
              );
            if (inp.navX) {
              const row = i.paramRows[i.paramSel];
              if (row)
                send({ type: "param", n: row[3], delta: Math.sign(inp.navX) });
            }
          } else {
            if (inp.navY) enc(inp.held[15] ? 1 : 2, -inp.navY);
            if (inp.navX) enc(inp.held[15] ? 1 : 3, inp.navX);
            if (inp.select) {
              key(2, 1);
              key(2, 0);
            }
            if (inp.selectHold) {
              key(3, 1);
              key(3, 0);
            }
          }
          for (let p = 0; p < 16; p++) {
            if (p < 8 && (inp.down[p] || inp.up[p]))
              send({
                type: "midi",
                data: [
                  inp.down[p] ? 0x90 : 0x80,
                  [60, 62, 64, 65, 67, 69, 71, 72][p],
                  100,
                ],
              });
            if (p >= 12 && p <= 14 && (inp.down[p] || inp.up[p]))
              key(p - 11, inp.down[p] ? 1 : 0);
            if (inp.down[p] && p === 8) enc(1, -1);
            if (inp.down[p] && p === 9) enc(1, 1);
          }
        }
        const p = inp.ptr;
        if (p?.type === "down") {
          const r = i.regions.find((r) => hit(p, r));
          if (r) r.fn();
          else if (i.mode === "select" && p.y >= 78 && p.y < 312)
            i.drag = { kind: "list", y: p.y, selected: i.selected };
          else if (
            i.mode === "play" &&
            p.x >= 12 &&
            p.x < 216 &&
            p.y >= 90 &&
            p.y < 234
          )
            i.drag = {
              kind: "enc",
              n: Math.floor((p.y - 90) / 48) + 1,
              y: p.y,
            };
          else if (i.mode === "grid" && p.x >= 430 && p.y >= 90 && p.y < 282)
            i.drag = {
              kind: "arc",
              n: Math.floor((p.y - 90) / 48) + 1,
              y: p.y,
            };
          else if (i.mode === "params" && p.x < 314 && p.y >= 78 && p.y < 312) {
            const start = Math.max(
              0,
              Math.min(i.paramSel - 3, i.paramRows.length - 7),
            );
            i.paramSel = Math.max(
              0,
              Math.min(
                i.paramRows.length - 1,
                start + Math.floor((p.y - 78) / 33),
              ),
            );
            i.drag = { kind: "param", x: p.x };
          }
        }
        if (p?.type === "move" && i.drag) {
          const d = i.drag;
          if (d.kind === "list") {
            if (Math.abs(p.y - d.y) > 8) d.moved = true;
            i.selected = Math.max(
              0,
              Math.min(
                i.names.length - 1,
                d.selected + Math.round((d.y - p.y) / 33),
              ),
            );
          } else if (d.kind === "enc") {
            const delta = Math.trunc((d.y - p.y) / 7);
            if (delta) {
              enc(d.n, delta);
              d.y = p.y;
            }
          } else if (d.kind === "arc") {
            const delta = Math.trunc((d.y - p.y) / 5);
            if (delta) {
              send({ type: "arcDelta", n: d.n, delta });
              d.moved = true;
              d.y = p.y;
            }
          } else if (d.kind === "param") {
            const delta = Math.trunc((p.x - d.x) / 9),
              row = i.paramRows[i.paramSel];
            if (delta && row) {
              send({ type: "param", n: row[3], delta });
              d.x = p.x;
            }
          }
        }
        if (p && (p.type === "up" || p.type === "cancel")) {
          const d = i.drag;
          if (p.type === "up" && d?.kind === "list" && !d.moved) {
            const start = Math.max(
              0,
              Math.min(d.selected - 3, i.names.length - 7),
            );
            i.selected = Math.min(
              i.names.length - 1,
              start + Math.floor((p.y - 78) / 33),
            );
            load();
          }
          if (p.type === "up" && d?.kind === "arc" && !d.moved) {
            send({ type: "arcKey", n: d.n, z: 1 });
            send({ type: "arcKey", n: d.n, z: 0 });
          }
          i.drag = null;
        }
      };
      i.draw = (fb) => {
        i.regions = [];
        S.chrome(fb, pal, "Norns", i.started ? i.name : "SCRIPT SELECT");
        button(fb, "SCRIPTS", 12, 42, 104, 30, () => {
          i.mode = "select";
        });
        button(
          fb,
          i.mode === "params" ? "PLAY" : "PARAMS",
          124,
          42,
          104,
          30,
          params,
          i.mode === "params",
        );
        button(
          fb,
          i.started ? "STOP SCRIPT" : "START SCRIPT",
          236,
          42,
          152,
          30,
          () => (i.started ? stop() : load()),
          i.started,
        );
        button(
          fb,
          i.mode === "grid" ? "SCREEN" : "GRID / ARC",
          396,
          42,
          120,
          30,
          () => {
            if (i.started) i.mode = i.mode === "grid" ? "play" : "grid";
          },
          i.mode === "grid",
        );
        button(
          fb,
          "CONNECT",
          524,
          42,
          104,
          30,
          () => {
            i.mode = i.mode === "connect" ? "play" : "connect";
            R.native.open(23).catch((e) => (i.status = e.message));
          },
          i.mode === "connect",
        );
        if (i.mode === "connect") {
          const s = R.native.states.get(23)?.state,
            sources = s?.noteSources || [],
            index = sources.findIndex(([name]) => name === "Norns");
          fb.ttf("MIDI NOTES → ANOTHER APP", 18, 115, 19, pal.ink);
          fb.ttf(
            index >= 0 ? sources[index][1] : "Open a script to connect",
            18,
            158,
            24,
            pal.accent,
          );
          button(fb, "PREVIOUS", 18, 184, 180, 40, () =>
            R.native.command("rove_route_step", index, -1),
          );
          button(fb, "NEXT", 214, 184, 180, 40, () =>
            R.native.command("rove_route_step", index, 1),
          );
          fb.ttf(
            "Norns audio is also available as a Source in the other apps.",
            18,
            264,
            14,
            pal.dim,
          );
          button(fb, "IMPORT LUA / AUDIO", 18, 282, 280, 32, () =>
            R.native.chooseFiles(),
          );
          return;
        }
        if (i.mode === "select") {
          const start = Math.max(
            0,
            Math.min(i.selected - 3, i.names.length - 7),
          );
          for (let n = 0; n < 7 && start + n < i.names.length; n++) {
            const k = start + n,
              y = 78 + n * 33,
              on = k === i.selected;
            fb.rr(
              12,
              y,
              606,
              30,
              5,
              on ? R.rgba(pal.accent, 0.22) : R.rgba(pal.ink, 0.035),
              on ? pal.accent : R.rgba(pal.ink, 0.08),
            );
            fb.ttf(i.names[k], 24, y + 21, 15, pal.ink, {
              family: "sans",
              weight: on ? 700 : 400,
            });
            fb.ttf(
              i.name === i.names[k] && i.started ? "● RUNNING" : "TAP TO RUN",
              605,
              y + 20,
              10,
              pal.dim,
              { align: "right" },
            );
          }
          fb.rr(624, 78, 4, 228, 2, R.rgba(pal.ink, 0.12));
          fb.rr(
            624,
            78 + (i.selected / Math.max(1, i.names.length - 1)) * 200,
            4,
            28,
            2,
            pal.accent,
          );
        } else if (i.mode === "grid") {
          for (let row = 0; row < 8; row++)
            for (let col = 0; col < 16; col++) {
              const level = i.grid[row * 16 + col] / 15;
              fb.rr(
                12 + col * 24,
                82 + row * 27,
                21,
                24,
                3,
                R.blend("#16223a", pal.accent, 0.08 + level * 0.92),
                R.rgba(pal.ink, 0.12),
              );
            }
          for (let n = 0; n < 4; n++) {
            const cx = 444,
              cy = 106 + n * 49;
            for (let k = 0; k < 64; k++) {
              const a = (k / 64) * Math.PI * 2 - Math.PI / 2;
              fb.disc(
                cx + Math.cos(a) * 17 - 1,
                cy + Math.sin(a) * 17 - 1,
                2,
                R.blend("#243752", pal.accent, i.arc[n * 64 + k] / 15),
              );
            }
            fb.ttf(`ARC ${n + 1} · DRAG`, 474, cy + 5, 12, pal.ink);
          }
          fb.ttf(
            "Virtual 16 × 8 grid · holds and multiple fingers supported",
            12,
            316,
            11,
            pal.dim,
          );
        } else if (i.mode === "play") {
          for (let n = 1; n <= 3; n++) {
            const y = 90 + (n - 1) * 48;
            fb.rr(
              12,
              y,
              204,
              43,
              6,
              R.rgba(pal.ink, 0.06),
              R.rgba(pal.ink, 0.2),
            );
            fb.ttf(`E${n}`, 24, y + 18, 15, pal.accent, { weight: 700 });
            fb.ttf("DRAG UP / DOWN", 24, y + 34, 10, pal.dim);
            button(fb, "−", 136, y + 5, 34, 32, () => enc(n, -1));
            button(fb, "+", 174, y + 5, 34, 32, () => enc(n, 1));
          }
          for (let n = 1; n <= 3; n++) {
            const x = 12 + (n - 1) * 70;
            fb.rr(
              x,
              246,
              64,
              40,
              6,
              i.keys[n - 1] ? pal.accent : R.rgba(pal.ink, 0.07),
              R.rgba(pal.ink, 0.2),
            );
            fb.ttf(`K${n}`, x + 32, 272, 15, i.keys[n - 1] ? pal.bg : pal.ink, {
              align: "center",
            });
          }
          fb.rr(232, 81, 396, 204, 5, "#030503", R.rgba(pal.ink, 0.2));
          fb.g.imageSmoothingEnabled = false;
          fb.g.drawImage(canvas, 238, 87, 384, 192);
          fb.ttf(
            "Pads 1–8 MIDI · 11 Params · 12 Stop · 13–15 Keys",
            12,
            311,
            11,
            pal.dim,
            { maxW: 610 },
          );
        } else {
          const start = Math.max(
            0,
            Math.min(i.paramSel - 3, i.paramRows.length - 7),
          );
          i.paramRows.slice(start, start + 7).forEach((row, n) => {
            const y = 78 + n * 33,
              on = start + n === i.paramSel;
            fb.rr(
              12,
              y,
              302,
              30,
              5,
              R.rgba(pal.ink, on ? 0.12 : 0.035),
              on ? pal.accent : R.rgba(pal.ink, 0.1),
            );
            fb.ttf(row[1], 22, y + 13, 11, pal.dim, { maxW: 280 });
            fb.ttf(row[2], 304, y + 25, 12, pal.ink, {
              align: "right",
              maxW: 280,
            });
          });
          fb.g.imageSmoothingEnabled = false;
          fb.g.drawImage(canvas, 344, 105, 256, 128);
          fb.ttf("Drag a row left / right to adjust", 330, 272, 11, pal.dim, {
            maxW: 280,
          });
          button(fb, "− VALUE", 330, 283, 136, 28, () => {
            const r = i.paramRows[i.paramSel];
            if (r) send({ type: "param", n: r[3], delta: -1 });
          });
          button(fb, "+ VALUE", 476, 283, 140, 28, () => {
            const r = i.paramRows[i.paramSel];
            if (r) send({ type: "param", n: r[3], delta: 1 });
          });
        }
        if (i.error) {
          fb.rr(12, 78, 616, 92, 6, "#432928");
          fb.ttf(i.error, 24, 112, 12, "#ffd4c8", { maxW: 588 });
          fb.ttf(
            "Choose another script or restart this one.",
            24,
            144,
            12,
            "#ffd4c8",
          );
        }
      };
      i.screenPointerDown = (id, p) => {
        if (
          i.mode !== "grid" ||
          p.x < 12 ||
          p.x >= 396 ||
          p.y < 82 ||
          p.y >= 298
        )
          return false;
        const point = {
          x: Math.floor((p.x - 12) / 24) + 1,
          y: Math.floor((p.y - 82) / 27) + 1,
        };
        i.gridTouches.set(id, point);
        send({ type: "gridKey", ...point, z: 1 });
        return true;
      };
      i.screenPointerUp = (id) => {
        const point = i.gridTouches.get(id);
        if (!point) return false;
        send({ type: "gridKey", ...point, z: 0 });
        i.gridTouches.delete(id);
        return true;
      };
      i.touchPadAt = (p) =>
        i.mode === "play" && p.y >= 246 && p.y < 286 && p.x >= 12 && p.x < 216
          ? 12 + Math.floor((p.x - 12) / 70)
          : null;
      i.enter = () => {
        i.ch.active = true;
      };
      i.leave = () => {
        release();
        R.native.worker?.postMessage({ type: "hide" });
      };
      i.stopAll = stop;
      i.releaseTouch = release;
      i.running = () => i.started;
      i.toggleRunning = () => (i.started ? stop() : load());
      i.f2 = params;
      i.gridModeLabel = () => i.mode.toUpperCase();
      i.transportAction = () => (i.started ? "STOP SCRIPT" : "RUN SCRIPT");
      i.ledStates = () =>
        Array.from({ length: 16 }, (_, p) =>
          p >= 12 && p <= 14 && i.keys[p - 12] ? 3 : p < 8 ? 1 : 0,
        );
      i.speak = () => `Norns. ${i.status}`;
      i.loadScript = load;
      i.stopScript = stop;
      i.send = send;
      i.scriptCanvas = canvas;
      return i;
    },
  });
})();
