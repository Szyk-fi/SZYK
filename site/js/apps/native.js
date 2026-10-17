/* Browser presentation/input adapters for the actual compiled App trait.
   All editing, pad modes, sequencing, audio, sampling and routing live in Rust/C++. */
(() => {
  "use strict";
  const R = window.ROVE,
    N = R.native,
    A = R.audio;
  const P = R.slint.pal("#10182f", "#ecf1ff", "#6f9fff", "#a9b5d9");
  const clamp = (x, a, b) => Math.max(a, Math.min(b, x));
  N.apps.forEach(([id, name, dspOnly], index) => {
    if (dspOnly) return;
    R.replaceApp(id, {
      name,
      desc: "Original ROVE app compiled to WebAssembly, with shared audio, note and modulation routing.",
      create(os) {
        const i = {
          os,
          view: "full",
          pal: P,
          ch: A.channel(name),
          state: null,
          regions: [],
          mode: ["bebot", "teletype", "oc"].includes(id) ? "original" : "play",
          scroll: 0,
          selectedControl: 0,
          library: false,
          status: "Loading original ROVE app…",
          nativeIndex: index,
          prev: Array(16).fill(false),
        };
        const raw = document.createElement("canvas");
        raw.width = 640;
        raw.height = 360;
        const ctx = raw.getContext("2d", { willReadFrequently: true });
        i.raw = raw;
        const call = (fn, ...args) =>
            N.worker?.postMessage({ type: "command", index, fn, args }),
          action = (n, v = 0) => call("rove_touch", n, v);
        // The compiled engine still has the old factory settings, so apps with a new house default are nudged
        // there once, the first time they open, by stepping the same controls a player would.
        const waiters = [];
        const SHAPE_DEFAULTS = (n) => [
          [`Shape ${n} /Dots`, 7], [`Shape ${n} /Outer Dots`, 5], [`Shape ${n} /Outer 3 Active`, "off"], [`Shape ${n} /Dot Angle Offset`, 11],
          [`Shape ${n} /Ring Rotation`, 25], [`Shape ${n} /Outer Angle Offset`, 4], [`Shape ${n} /Main scale`, "Major pentatonic"], [`Shape ${n} /Octave Range`, "3 oct"],
          [`Shape ${n} /Speed`, 0.16], [`Shape ${n} /Probability`, 85], [`Shape ${n} /Vel Min`, 0.4],
          [`Shape ${n} /Voice`, "Modal"], [`Shape ${n} /Timbre`, 0.6], [`Shape ${n} /Decay`, 0.72],
        ];
        // shape 1 last, so the screen is left on it
        // (Anemone's new defaults are now in the engine itself; this stays for any app that needs a nudge)
        const HOUSE_DEFAULTS = {};
        const norm = (t) => String(t).replace(/\s+/g, "");
        const seek = async (label, target) => {
          let last = 0,
            prev = 0,
            sdir = 1;
          for (let n = 0; n < 40; n++) {
            const list = i.state?.controls || [];
            const at = list.findIndex((c) => norm(c.label) === norm(label));
            if (at < 0) return;
            const cur = list[at].value;
            const num = parseFloat(cur);
            if (typeof target === "string" ? cur === target : Math.abs(num - target) <= Math.max(0.011, Math.abs(target) * 0.04)) return;
            const dir = typeof target === "number" && !Number.isNaN(num) ? Math.sign(target - num) : sdir;
            if (last && dir !== last) {
              // stepped past it (the control moves in coarse steps): keep whichever side was closer
              if (typeof target === "number" && Math.abs(prev - target) < Math.abs(num - target)) call("rove_adjust", at, last * -1);
              return;
            }
            prev = num;
            last = dir;
            call("rove_adjust", at, dir);
            // wait for the engine to report the change (a state message may arrive from before the step)
            for (let w = 0; w < 12; w++) {
              await new Promise((res) => { waiters.push(res); setTimeout(res, 60); });
              if ((i.state?.controls || [])[at]?.value !== cur) break;
            }
            // an on/off switch only moves one way per direction: if nothing changed, try the other way
            if (typeof target === "string" && (i.state?.controls || [])[at]?.value === cur) sdir = -sdir;
          }
        };
        const applyHouseDefaults = async () => {
          for (const [label, target] of HOUSE_DEFAULTS[id] || []) await seek(label, target);
        };
        const listen = (m) => {
          if (m.state.id !== id) return;
          i.state = m.state;
          waiters.splice(0).forEach((r) => r());
          if (!i.houseDone && HOUSE_DEFAULTS[id] && m.state.controls?.length) {
            i.houseDone = true;
            applyHouseDefaults();
          }
          i.status = "";
          if (m.image && i.skip > 0) i.skip--;
          else if (m.image) ctx.putImageData(new ImageData(m.image, 640, 360), 0, 0);
        };
        N.listeners.add(listen);
        i.enter = () => {
          window.dispatchEvent(new Event("rove-release-l1"));
          if (id === "chop" || id === "sorter") N.loadSamplePack();
          i.skip = 2; // the worker may still send the previous app's last frame
          ctx.fillStyle = "#0e1628";
          ctx.fillRect(0, 0, 640, 360);
          N.open(index).catch((e) => (i.status = e.message));
          i.ch.active = true;
        };
        i.leave = () => {
          call("rove_leave");
          i.prev.fill(false);
          if (N.selected === index) N.worker?.postMessage({ type: "hide" });
        };
        i.releaseTouch = () => {
          if (id === "chop" || id === "bebot") call("rove_touch", -1, -1);
          i.wispPt = null;
          for (let p = 0; p < 16; p++) if (i.prev[p]) call("rove_pad", p, 0);
          i.prev.fill(false);
        };
        i.running = () => i.state?.running ?? null;
        i.toggleRunning = () => call("rove_control", 7, 0);
        i.transportAction = () => (i.running() ? "STOP" : "PLAY");
        i.gridModeLabel = () => i.state?.layer || "";
        i.f2 = () => call("rove_control", 6, 0);
        i.hint = () => i.state?.hint || "Original native ROVE app";
        i.speak = () => name + ". " + (i.state?.hint || i.status);
        i.ledStates = () =>
          i.state?.leds || i.state?.column?.pad_state || Array(16).fill(0);
        i.stopAll = () => {
          call("rove_stop");
          i.releaseTouch();
        };
        i.touchPadAt = (p) =>
          i.regions.find(
            (r) =>
              r.pad != null &&
              p.x >= r.x &&
              p.x < r.x + r.w &&
              p.y >= r.y &&
              p.y < r.y + r.h,
          )?.pad;
        const listCount = () =>
          i.mode === "menu"
            ? i.state?.rows.length || 0
            : i.mode === "controls"
              ? i.state?.controls.length || 0
              : i.mode === "patch"
                ? i.state?.noteSources.length || 0
                : i.state?.extra?.Chop?.library_files?.length || 0;
        const contains = (r, p) =>
          p.x >= r.x && p.x < r.x + r.w && p.y >= r.y && p.y < r.y + r.h;
        const hit = (p) =>
          i.regions.find((r) => !r.xy && !r.wave && !r.map && contains(r, p)) ||
          i.regions.find((r) => contains(r, p));
        // A fresh Chop opens with a hip-hop kit on the pads and a boom-bap loop as its backing beat, once the sample
        // pack has arrived, so there is something to play straight away.
        const KIT = ["Kick Boom", "Kick Dusty", "Snare Boom Bap", "Snare Dusty", "Hat Closed Crisp", "Hat Open Long", "Clap Classic", "Rim Click",
          "Tom Mid", "Cymbal Crash", "Shaker Short", "Conga Low", "808 Bass F1", "Rhodes Stab Cm7", "Vibes C4", "Brass Stab Bb"];
        const loadKit = async () => {
          i.kitLoading = true;
          const wait = (ms) => new Promise((r) => setTimeout(r, ms));
          const find = (nm) => {
            const c = i.state.extra.Chop;
            const row = c.library_files.findIndex((f) => f.endsWith("/" + nm + ".wav"));
            return row < 0 ? null : (c.library_ids[row] ?? row);
          };
          for (let p = 0; p < 16; p++) {
            const fid = find(KIT[p]);
            if (fid == null) continue;
            call("rove_pad", p, 1);
            await wait(40);
            call("rove_pad", p, 0);
            await wait(120);
            action(2049, fid);
            await wait(120);
            action(2044);
            await wait(250);
          }
          const bid = find("Boom Bap Dusty A 84 BPM");
          if (bid != null) {
            action(2049, bid);
            await wait(150);
            action(2047);
          }
          call("rove_pad", 0, 1);
          await wait(40);
          call("rove_pad", 0, 0);
          i.kitDone = true;
        };
        i.tick = (inp) => {
          if (!i.state) return;
          if (id === "chop" && !i.kitDone && !i.kitLoading && N.packState.total && N.packState.done === N.packState.total) {
            const c = i.state.extra?.Chop,
              n = c?.library_files.length || 0,
              now = performance.now();
            // wait until the engine has finished scanning the new files (the list stops growing)
            if (n !== i.libCount) { i.libCount = n; i.libSince = now; }
            else if (n >= 100 && now - i.libSince > 1500 && !c.loaded.some(Boolean)) loadKit();
          }
          for (let p = 0; p < 16; p++) {
            if (inp.held[p] !== i.prev[p])
              call("rove_pad", p, inp.held[p] ? 1 : 0);
          }
          i.prev = inp.held.slice();
          if (i.mode === "menu" || i.mode === "controls") {
            const all = i.mode === "menu" ? i.state.rows : i.state.controls;
            if (inp.navY) {
              i.selectedControl = clamp(
                i.selectedControl + Math.sign(inp.navY),
                0,
                Math.max(0, all.length - 1),
              );
              i.scroll = clamp(
                i.selectedControl - 2,
                0,
                Math.max(0, all.length - 6),
              );
            }
            if (inp.navX) {
              if (i.mode === "menu")
                call("rove_row", i.selectedControl, inp.navX, 0);
              else call("rove_adjust", i.selectedControl, inp.navX);
            }
            if (inp.select && i.mode === "menu")
              call("rove_row", i.selectedControl, 0, 1);
          } else {
            if (inp.navY) call("rove_control", 8, inp.navY);
            if (inp.navX) call("rove_control", 9, inp.navX);
            if (inp.select) call("rove_control", 2, 0);
            if (inp.selectHold) call("rove_control", 3, 0);
          }
          if (inp.r1Edge) {
            i.mode =
              i.mode === "menu"
                ? id === "bebot"
                  ? "original"
                  : "play"
                : "menu";
            i.scroll = 0;
          }
          const surface = [
            ...inp.stick,
            ...inp.hands,
            inp.l1 ? 1 : 0,
            inp.r1 ? 1 : 0,
          ];
          if (JSON.stringify(surface) !== i.lastSurface) {
            i.lastSurface = JSON.stringify(surface);
            call("rove_surface", ...surface);
          }
          const p = inp.ptr;
          if (p?.type === "down") {
            i.gesture = { start: p, last: p, region: hit(p), dragged: false };
            if (i.gesture.region?.xy) i.gesture.region.xy(p);
            if (i.gesture.region?.wave)
              action(2015, clamp((p.x - 16) / 608, 0, 1));
          }
          if (p?.type === "move" && i.gesture) {
            const g = i.gesture,
              r = g.region;
            if (Math.hypot(p.x - g.start.x, p.y - g.start.y) > 6)
              g.dragged = true;
            if (r?.xy) r.xy(p);
            else if (r?.map) {
              const dx = Math.trunc((p.x - g.last.x) / 11),
                dy = Math.trunc((g.last.y - p.y) / 9);
              if (dx || dy) {
                call("rove_adjust", 0, dx);
                call("rove_adjust", 1, dy);
                g.last = p;
              }
            } else if (r?.wave) action(2015, clamp((p.x - 16) / 608, 0, 1));
            else if (
              r?.row != null &&
              Math.abs(p.x - g.start.x) > Math.abs(p.y - g.start.y)
            ) {
              const n = Math.trunc((p.x - g.last.x) / 7);
              if (n) {
                r.edit(n);
                g.last = p;
              }
            } else if (r?.dial != null) {
              const n = Math.trunc((g.last.y - p.y) / 5);
              if (n) {
                call("rove_dial", r.dial, n);
                g.last = p;
              }
            } else {
              const n = Math.trunc((g.last.y - p.y) / 24);
              if (n) {
                i.scroll = clamp(
                  i.scroll + n,
                  0,
                  Math.max(
                    0,
                    listCount() - (i.mode === "patch" ? 4 : i.library ? 5 : 6),
                  ),
                );
                g.last = p;
              }
            }
          }
          if (p && (p.type === "up" || p.type === "cancel")) {
            const g = i.gesture;
            if (g && !g.dragged && p.type === "up") g.region?.fn?.();
            if (g?.region?.xy && (id === "bebot" || id === "oc")) {
              i.wispPt = null;
              call("rove_touch", -1, -1);
            }
            if (g?.region?.wave) action(2014);
            i.gesture = null;
          }
        };
        i.wheel = (step) => {
          i.scroll = clamp(
            i.scroll + step,
            0,
            Math.max(
              0,
              listCount() - (i.mode === "patch" ? 4 : i.library ? 5 : 6),
            ),
          );
        };
        const text = (fb, s, x, y, size = 14, col = P.ink, align = "left") => {
          const g = fb.g;
          g.font = `${size}px "Space Grotesk", sans-serif`;
          g.textAlign = align;
          g.textBaseline = "middle";
          g.fillStyle = col;
          g.fillText(String(s), x, y);
        };
        function button(fb, label, x, y, w, fn, on = false) {
          fb.roundRect(x, y, w, 29, 5, on ? P.accent : "#22304c");
          text(
            fb,
            label,
            x + w / 2,
            y + 14,
            12,
            on ? "#10182f" : P.ink,
            "center",
          );
          i.regions.push({ x, y, w, h: 29, fn, label });
        }
        function scrollbar(fb, total, visible = 6) {
          if (total <= visible) return;
          fb.rect(630, 66, 3, 250, "#263650");
          const h = Math.max(18, (250 * visible) / total);
          fb.roundRect(
            630,
            66 + ((250 - h) * i.scroll) / Math.max(1, total - visible),
            3,
            h,
            2,
            P.accent,
          );
        }
        function rows(fb, items, native = false) {
          const max = 6;
          i.scroll = clamp(i.scroll, 0, Math.max(0, items.length - max));
          for (let n = 0; n < max; n++) {
            const row = n + i.scroll,
              c = items[row];
            if (!c) break;
            const label = native === true ? c.label : c[0],
              value = native === true ? c.value : c[1],
              y = 66 + n * 42;
            fb.roundRect(
              12,
              y,
              612,
              38,
              5,
              row === i.selectedControl ? "#243b63" : "#192640",
            );
            text(fb, label.slice(0, 50), 23, y + 13, 13, P.dim);
            text(
              fb,
              String(value).slice(0, 23),
              500,
              y + 21,
              15,
              P.ink,
              "right",
            );
            const edit = (delta) =>
              native === true
                ? call("rove_adjust", row, delta)
                : native === "menu"
                  ? call("rove_row", row, delta, 0)
                  : action(2020 + row, delta);
            button(fb, "−", 510, y + 4, 49, () => edit(-1));
            button(fb, "+", 566, y + 4, 49, () => edit(1));
            i.regions.push({
              x: 12,
              y,
              w: 490,
              h: 38,
              row,
              edit,
              fn: () => {
                i.selectedControl = row;
                if (native === true) {
                  call("rove_adjust", row, 0);
                } else if (native === "menu") call("rove_row", row, 0, 1);
                else action(2016, row);
              },
            });
          }
          scrollbar(fb, items.length);
        }
        function library(fb, e) {
          text(
            fb,
            e.backing_name
              ? `BACKING: ${e.backing_name}`
              : "CHOOSE SAMPLE OR BACKING LOOP",
            16,
            80,
            12,
            P.dim,
          );
          const files = e.library_files || [];
          i.scroll = clamp(i.scroll, 0, Math.max(0, files.length - 5));
          for (let n = 0; n < 5; n++) {
            const row = n + i.scroll;
            if (row >= files.length) break;
            const y = 92 + n * 36,
              selected = e.library_selected === (e.library_ids[row] ?? row),
              base = files[row].split("/").pop().replace(/\.[a-z0-9]+$/i, ""),
              bpm = /(\d{2,3}) BPM$/i.exec(base),
              name = base.replace(/ \d{2,3} BPM$/i, "");
            fb.roundRect(12, y, 612, 31, 6, selected ? "#294a78" : "#192640");
            text(fb, name.slice(0, 54), 24, y + 16, 14, selected ? "#ffffff" : P.ink);
            if (bpm) {
              fb.roundRect(556, y + 6, 56, 19, 9, selected ? "#6f9fff" : "#26395c");
              text(fb, `${bpm[1]} BPM`, 584, y + 16, 10, selected ? "#10182f" : P.dim, "center");
            }
            i.regions.push({
              x: 12,
              y,
              w: 612,
              h: 31,
              fn: () => action(2049, e.library_ids[row] ?? row),
            });
          }
          scrollbar(fb, files.length, 5);
          if (!files.length)
            text(
              fb,
              "Import audio to populate the native sample library",
              320,
              150,
              17,
              P.dim,
              "center",
            );
          button(
            fb,
            e.previewing ? "STOP PREVIEW" : "PREVIEW",
            12,
            282,
            142,
            () => action(2007),
            e.previewing,
          );
          button(fb, "LOAD TO PAD", 164, 282, 142, () => {
            action(2044);
            i.library = false;
          });
          button(fb, "SLICE SAMPLE", 316, 282, 142, () => {
            action(2004);
            action(2000, 4);
            i.library = false;
          });
          button(fb, "USE BACKING", 468, 282, 156, () => {
            action(2047);
            i.library = false;
          });
        }
        function chop(fb, e) {
          const tabs = [
            ["PLAY", 0],
            ["SLICE", 4],
            ["EDIT", 1],
            ["SAMPLE", 2],
            ["FX", 3],
            ["LOOP", 5],
          ];
          tabs.forEach(([l, v], n) =>
            button(
              fb,
              l,
              12 + n * 79,
              39,
              73,
              () => {
                action(2000, v);
                i.library = false;
                i.scroll = 0;
              },
              e.view === v && !i.library,
            ),
          );
          button(
            fb,
            "LIBRARY",
            490,
            39,
            134,
            () => {
              i.library = !i.library;
              i.scroll = 0;
              action(2048);
            },
            i.library,
          );
          if (i.library) {
            library(fb, e);
            return;
          }
          if (e.view === 0) {
            // Pads on the left, the selected pad and the transport on the right.
            const g = fb.g,
              PW = 92,
              PH = 52;
            for (let p = 0; p < 16; p++) {
              const x = 12 + (p % 4) * (PW + 6),
                y = 76 + Math.floor(p / 4) * (PH + 6),
                on = e.heads[p] >= 0,
                has = e.loaded[p],
                sel = e.pad === p;
              fb.roundRect(x, y, PW, PH, 8, on ? P.accent : has ? "#22365a" : "#141d33");
              if (sel) {
                g.strokeStyle = on ? "#10182f" : P.accent;
                g.lineWidth = 1.5;
                g.beginPath();
                g.roundRect(x + 1, y + 1, PW - 2, PH - 2, 7);
                g.stroke();
              }
              text(fb, String(e.bank * 16 + p + 1), x + 9, y + 12, 10, on ? "#10182f" : P.dim);
              if (has) {
                const nm = (e.names[p] || "").replace(/ \d+ BPM$/i, ""),
                  words = nm.split(" ");
                let l1 = "",
                  l2 = "";
                for (const w of words) (l1 + " " + w).trim().length <= 12 && !l2 ? (l1 = (l1 + " " + w).trim()) : (l2 = (l2 + " " + w).trim());
                text(fb, l1, x + 9, y + 28, 12, on ? "#10182f" : P.ink);
                if (l2) text(fb, l2.slice(0, 12), x + 9, y + 42, 11, on ? "#10182f" : P.dim);
              } else text(fb, "empty", x + 9, y + 34, 11, "#3d4d6e");
              i.regions.push({ x, y, w: PW, h: PH, pad: p });
            }
            // right column
            const RX = 408,
              RW = 220;
            text(fb, `BANK ${e.bank + 1} / ${e.banks}`, RX, 84, 12, P.dim);
            button(fb, "‹", RX + 78, 70, 30, () => action(2003, -1));
            button(fb, "›", RX + 112, 70, 30, () => action(2003, 1));
            button(fb, "+ BANK", RX + 150, 70, 70, () => action(2040));
            fb.roundRect(RX, 106, RW, 92, 8, "#141d33");
            const nm = e.names[e.pad] || "";
            text(fb, nm ? `PAD ${e.pad + 1}  ${nm.replace(/ \d+ BPM$/i, "")}`.slice(0, 30) : `PAD ${e.pad + 1}  empty`, RX + 10, 119, 12, nm ? P.ink : P.dim);
            const wv = e.wave || [];
            g.strokeStyle = P.accent;
            g.lineWidth = 1;
            g.beginPath();
            wv.forEach((v, n) => {
              const px = RX + 10 + (n * (RW - 20)) / Math.max(1, wv.length - 1);
              g.moveTo(px, 160 - clamp(Math.abs(v), 0, 1) * 32);
              g.lineTo(px, 160 + clamp(Math.abs(v), 0, 1) * 32);
            });
            g.stroke();
            if (!wv.length) text(fb, "Pick a sample in LIBRARY", RX + RW / 2, 158, 11, "#3d4d6e", "center");
            text(fb, `${e.bpm.toFixed(0)} BPM`, RX + RW - 10, 119, 12, P.accent, "right");
            button(fb, e.armed ? "ARMED" : e.recording ? "STOP REC" : "ARM LOOP", RX, 206, 106, () => action(2010), e.armed || e.recording);
            button(fb, e.looping ? "PAUSE LOOP" : "PLAY LOOP", RX + 114, 206, 106, () => action(2011), e.looping);
            button(fb, e.beat ? "STOP BEAT" : "PLAY BEAT", RX, 242, 106, () => action(2041), e.beat);
            button(fb, "BACKING…", RX + 114, 242, 106, () => {
              i.library = true;
              i.scroll = 0;
              action(2048);
            });
            button(fb, "SYNC", RX, 278, 68, () => (i.syncOpen = true), e.sync);
            button(fb, "ERASE…", RX + 76, 278, 68, () => action(2050));
            button(fb, "CLEAR…", RX + 152, 278, 68, () => action(2051));
          } else if (e.view === 4) {
            text(
              fb,
              `${e.filename || "Choose a source in Library"} · ${e.source_seconds.toFixed(2)}s`,
              16,
              83,
              14,
            );
            const x = 16,
              y = 103,
              w = 608,
              h = 88;
            fb.roundRect(x, y, w, h, 7, "#172640");
            const wave = e.zoom_wave || [],
              g = fb.g;
            g.strokeStyle = P.accent;
            g.lineWidth = 1;
            g.beginPath();
            wave.forEach((v, n) => {
              const px = x + (n * w) / Math.max(1, wave.length - 1);
              g.moveTo(px, y + h / 2 - v * h * 0.45);
              g.lineTo(px, y + h / 2 + v * h * 0.45);
            });
            g.stroke();
            for (const m of e.markers) {
              const px = x + (m - e.wave_start) * e.wave_zoom * w;
              if (px >= x && px <= x + w) fb.rect(px, y, 1, h, "#f1d18b");
            }
            i.regions.push({ x, y, w, h, wave: true });
            button(fb, "ZOOM −", 12, 199, 90, () => action(2070, -1));
            button(fb, `${e.wave_zoom}× +`, 109, 199, 90, () =>
              action(2070, 1),
            );
            button(fb, "‹ PAN", 206, 199, 90, () => action(2071, -1));
            button(fb, "PAN ›", 303, 199, 90, () => action(2071, 1));
            button(fb, "− FRAME", 400, 199, 104, () => action(2073, -1));
            button(fb, "+ FRAME", 511, 199, 113, () => action(2073, 1));
            button(fb, "− PAD", 12, 239, 90, () => action(2009, -1));
            text(fb, `${e.count} PADS`, 155, 253, 16, P.ink, "center");
            button(fb, "+ PAD", 206, 239, 90, () => action(2009, 1));
            button(fb, "EQUAL SLICES", 303, 239, 147, () => action(2005));
            button(fb, "AT HITS", 457, 239, 167, () => action(2017));
            button(fb, "MANUAL MARKERS", 12, 279, 192, () => action(2006));
            button(fb, "REMOVE MARKER", 215, 279, 192, () => action(2019));
            button(
              fb,
              "APPLY TO PADS",
              418,
              279,
              206,
              () => action(2018),
              true,
            );
          } else {
            const items = e.rows.map((r, n) => [r, e.values[n]]);
            i.scroll = 0;
            rows(fb, items);
          }
          if (i.syncOpen) {
            i.regions = [];
            fb.roundRect(54, 76, 532, 244, 10, "#223450");
            text(fb, "SYNC TO THE BACKING BEAT", 74, 96, 19);
            button(
              fb,
              e.sync ? "SYNC ON" : "SYNC OFF",
              74,
              116,
              150,
              () => action(2060),
              e.sync,
            );
            button(
              fb,
              ["FREE", "1/16", "1/8", "BEAT"][e.grid],
              238,
              116,
              140,
              () => action(2061),
            );
            button(
              fb,
              e.fit_samples ? "FIT: ON" : "FIT: OFF",
              392,
              116,
              172,
              () => action(2065),
              e.fit_samples,
            );
            text(fb, `TEMPO  ${e.bpm.toFixed(0)} BPM`, 74, 166, 16);
            button(fb, "−", 392, 153, 79, () => action(2042, -1));
            button(fb, "+", 485, 153, 79, () => action(2042, 1));
            text(
              fb,
              `SAMPLE  ${e.sample_beats || "NATURAL"} BEATS`,
              74,
              204,
              15,
            );
            button(fb, "−", 392, 191, 79, () => action(2062, -1));
            button(fb, "+", 485, 191, 79, () => action(2062, 1));
            text(fb, `BACKING  ${e.backing_beats} BEATS`, 74, 242, 15);
            button(fb, "−", 392, 229, 79, () => action(2063, -1));
            button(fb, "+", 485, 229, 79, () => action(2063, 1));
            button(fb, "MATCH BACKING TEMPO", 74, 277, 304, () => action(2064));
            button(fb, "DONE", 392, 277, 172, () => (i.syncOpen = false), true);
          }
          if (e.erase) {
            i.regions = [];
            fb.roundRect(100, 117, 440, 153, 10, "#263852");
            text(fb, e.erase, 320, 145, 18, P.ink, "center");
            text(
              fb,
              "This removes assigned sounds.",
              320,
              176,
              14,
              P.dim,
              "center",
            );
            button(fb, "CANCEL", 120, 211, 188, () => action(2053));
            button(
              fb,
              "CONFIRM ERASE",
              324,
              211,
              196,
              () => action(2052),
              true,
            );
          }
        }
        // native play-view column present? (its "PADS: ..." chip is a solid block at x 16, y 40-54)
        let kitMemo = [0, false];
        const px = (x, y) => Array.from(ctx.getImageData(x, y, 1, 1).data);
        const kitColumn = () => {
          const now = performance.now();
          if (now - kitMemo[0] < 400) return kitMemo[1];
          const a = px(17, 45), b = px(18, 45), bg = px(4, 120);
          const d = (u, v) => Math.abs(u[0] - v[0]) + Math.abs(u[1] - v[1]) + Math.abs(u[2] - v[2]);
          kitMemo = [now, d(a, bg) > 90 && d(a, b) < 40];
          return kitMemo[1];
        };
        // some effects/generators draw nothing in their native instrument window; show the real output level instead
        let blankMemo = [0, false];
        const blankWindow = () => {
          const now = performance.now();
          if (now - blankMemo[0] < 500) return blankMemo[1];
          const d = ctx.getImageData(392, 56, 224, 210).data;
          let n = 0;
          for (let k = 0; k < d.length; k += 148)
            if (Math.abs(d[k] - d[0]) + Math.abs(d[k + 1] - d[1]) + Math.abs(d[k + 2] - d[2]) > 24) n++;
          blankMemo = [now, n < 3];
          return blankMemo[1];
        };
        const bgOf = () => { const b = px(4, 120); return `rgb(${b[0]},${b[1]},${b[2]})`; };
        // Wisp: the engine draws its whole screen in the original pixel font. Keep its header strip (preset, mode,
        // tune and settings are touch targets it handles itself) and draw the playing surface here, from the same
        // controls: one line for each of the 24 pitch columns, brighter where the note lands on the scale.
        const WISP_SCALES = {
          Chromatic: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
          Major: [0, 2, 4, 5, 7, 9, 11],
          Minor: [0, 2, 3, 5, 7, 8, 10],
          Pentatonic: [0, 2, 4, 7, 9],
          Blues: [0, 3, 5, 6, 7, 10],
        };
        const NOTE_NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
        const wispControl = (label) => (i.state.controls.find((c) => c.label === label) || {}).value;
        function wisp(fb) {
          const g = fb.g,
            low = parseFloat(wispControl("Low note")) || 48,
            span = parseFloat(wispControl("Span")) || 24,
            scale = WISP_SCALES[wispControl("Scale")] || WISP_SCALES.Pentatonic,
            root = Math.max(0, NOTE_NAMES.indexOf(wispControl("Root"))),
            free = wispControl("Tune") === "Free";
          g.fillStyle = "#0b1322";
          g.fillRect(0, 0, 640, 360);
          g.drawImage(raw, 0, 0, 640, 40, 0, 0, 640, 40);
          // the surface
          const X = 8,
            Y = 46,
            W = 624,
            H = 262;
          const grad = g.createLinearGradient(0, Y, 0, Y + H);
          grad.addColorStop(0, "#14304a");
          grad.addColorStop(1, "#0d1830");
          fb.roundRect(X, Y, W, H, 10, grad);
          g.save();
          g.beginPath();
          g.roundRect(X, Y, W, H, 10);
          g.clip();
          for (let n = 0; n <= 24; n++) {
            const note = low + (n / 24) * span,
              rel = (((Math.round(note) - root) % 12) + 12) % 12,
              onScale = Math.abs(note - Math.round(note)) < 0.2 && scale.includes(rel),
              x = X + (n / 24) * W;
            g.fillStyle = onScale ? "#2f6f8f" : "#1a2d46";
            g.fillRect(Math.round(x), Y, 1, H);
            if (onScale && !free) text(fb, NOTE_NAMES[((Math.round(note) % 12) + 12) % 12], x + 4, Y + H - 10, 10, "#6fa5c4");
          }
          g.restore();
          text(fb, "WISP", 20, Y + 18, 14, "#5fe0c0");
          text(fb, `${wispControl("Scale")} · ${wispControl("Tune")} · notes ${low}–${low + span}`, 20, Y + 36, 11, P.dim);
          text(fb, "drag: pitch ←→  tone ↑↓", X + W - 12, Y + 18, 11, P.dim, "right");
          const pt = i.wispPt;
          if (pt) {
            const px = clamp(pt.x, X, X + W),
              py = clamp(pt.y, Y, Y + H);
            const glow = g.createRadialGradient(px, py, 0, px, py, 46);
            glow.addColorStop(0, "rgba(95,224,192,.55)");
            glow.addColorStop(1, "rgba(95,224,192,0)");
            g.fillStyle = glow;
            g.fillRect(px - 46, py - 46, 92, 92);
            g.beginPath();
            g.arc(px, py, 9, 0, 7);
            g.fillStyle = "#5fe0c0";
            g.fill();
            g.beginPath();
            g.arc(px, py, 4, 0, 7);
            g.fillStyle = "#0b1322";
            g.fill();
          }
        }
        // Sorter: the map is the engine's picture, but its legend is set in a tiny pixel font. Read the legend's counts
        // back out of that picture (the digits are a fixed 5x7 face) and set the legend again at a readable size.
        const DIGITS5 = ["01110 10001 10001 10001 10001 10001 10001 01110", "00100 01100 00100 00100 00100 00100 00100 01110",
          "01110 10001 00001 00010 00100 01000 10000 11111", "01110 10001 00001 00110 00001 00001 10001 01110",
          "00010 00110 01010 10010 11111 00010 00010 00010", "11111 10000 10000 11110 00001 00001 00001 11110",
          "01110 10000 10000 11110 10001 10001 10001 01110", "11111 10001 00001 00010 00100 00100 00100 00100",
          "01110 10001 10001 01110 10001 10001 10001 01110", "01110 10001 10001 01111 00001 00001 10001 01110"].map((t) => t.split(" ").map((r) => [...r].map(Number)));
        const KINDS = ["kick", "snare", "clap", "closed hat", "open hat", "cymbal", "tom", "rim", "metal", "shaker", "hand perc", "bass", "tonal", "texture", "loops"];
        let legendMemo = [0, []];
        const legend = () => {
          const now = performance.now();
          if (now - legendMemo[0] < 400) return legendMemo[1];
          const RX = 552, RY = 36, RW = 88, RH = 262,
            d = ctx.getImageData(RX, RY, RW, RH).data,
            lum = (x, y) => { const k = (y * RW + x) * 4; return d[k] + d[k + 1] + d[k + 2]; };
          const rows = KINDS.map((name, r) => {
            const y0 = 43 + 17 * r - RY;
            let n = 0,
              seen = false;
            for (const cx of [55, 61, 67]) {
              let best = -1,
                bestScore = 99;
              for (let g = 0; g < 10; g++) {
                let score = 0;
                for (let yy = 0; yy < 8; yy++) for (let xx = 0; xx < 5; xx++) score += (lum(cx + xx, y0 + yy) > 350 ? 1 : 0) !== DIGITS5[g][yy][xx] ? 1 : 0;
                if (score < bestScore) { bestScore = score; best = g; }
              }
              let ink = 0;
              for (let yy = 0; yy < 8; yy++) for (let xx = 0; xx < 5; xx++) ink += lum(cx + xx, y0 + yy) > 350 ? 1 : 0;
              if (ink > 3 && bestScore <= 8) { n = n * 10 + best; seen = true; }
            }
            // the colour of this row's dot: the most saturated pixel in the dot's column
            let col = "#9bbcff",
              sat = 40;
            for (let yy = 0; yy < 8; yy++) for (let xx = 4; xx < 16; xx++) {
              const k = ((y0 + yy) * RW + xx) * 4, mx = Math.max(d[k], d[k + 1], d[k + 2]), mn = Math.min(d[k], d[k + 1], d[k + 2]);
              if (mx - mn > sat) { sat = mx - mn; col = `rgb(${d[k]},${d[k + 1]},${d[k + 2]})`; }
            }
            return { name, n: seen ? n : 0, col };
          });
          legendMemo = [now, rows];
          return rows;
        }
        function sorterView(fb) {
          const g = fb.g;
          g.fillStyle = "#0e1628";
          g.fillRect(0, 34, 640, 286);
          g.save();
          g.beginPath();
          g.roundRect(8, 39, 500, 276, 8);
          g.clip();
          g.drawImage(raw, 8, 40, 510, 274, 8, 39, 500, 276);
          g.restore();
          g.strokeStyle = "#2c4264";
          g.lineWidth = 1;
          g.beginPath();
          g.roundRect(8.5, 39.5, 499, 275, 8);
          g.stroke();
          fb.roundRect(516, 39, 116, 276, 8, "#141d33");
          text(fb, "SOUND KINDS", 528, 52, 10, P.dim);
          legend().forEach((r, k) => {
            const y = 68 + k * 16.6;
            g.beginPath();
            g.arc(530, y, 4, 0, 7);
            g.fillStyle = r.col;
            g.fill();
            text(fb, r.name, 541, y, 12, r.n ? P.ink : "#5b6b8c");
            g.font = '12px "JetBrains Mono", monospace';
            g.textAlign = "right";
            g.fillStyle = r.n ? P.accent : "#3d4d6e";
            g.fillText(String(r.n), 624, y);
          });
        }
        i.draw = (fb) => {
          if (i.mode === "original" && i.state) {
            i.regions = [];
            // Teletype fills the whole 640x360 frame, but the bottom bar covers the last 44 px: scale it to fit
            const FIT = id === "teletype" || id === "oc",
              TS = FIT ? 0.88 : 1,
              TX = FIT ? (640 - 640 * TS) / 2 : 0;
            if (id === "bebot") wisp(fb);
            else if (FIT) {
              fb.g.fillStyle = "#0b1322";
              fb.g.fillRect(0, 0, 640, 360);
              fb.g.imageSmoothingEnabled = true;
              fb.g.imageSmoothingQuality = "high";
              fb.g.drawImage(raw, 0, 0, 640, 360, TX, 0, 640 * TS, 360 * TS);
              fb.g.imageSmoothingEnabled = false;
            } else fb.g.drawImage(raw, 0, 0);
            if (id === "bebot")
              i.regions.push({
                x: 0,
                y: 0,
                w: 640,
                h: 340,
                xy: (p) => {
                  i.wispPt = p;
                  call("rove_touch", p.x, p.y);
                },
              });
            if (id === "teletype") {
              for (let p = 0; p < 16; p++)
                i.regions.push({
                  x: TX + (430 + (p % 4) * 50) * TS,
                  y: (206 + Math.floor(p / 4) * 34) * TS,
                  w: 46 * TS,
                  h: 30 * TS,
                  pad: p,
                });
            }
            if (id === "oc") {
              // four modules on one screen: a tap picks the one that has the controls (the engine maps the point)
              i.regions.push({
                x: 0,
                y: 0,
                w: 640,
                h: 316,
                xy: (p) => call("rove_touch", (p.x - TX) / TS, p.y / TS),
              });
            }
            const openMenu = () => {
              i.mode = "menu";
              i.scroll = 0;
            };
            if (id === "bebot") button(fb, "MENU", 548, 280, 76, openMenu);
            else {
              // a small pill in the corner, clear of the screen's own text
              fb.roundRect(580, 3, 52, 18, 7, "#26395c");
              text(fb, "MENU", 606, 12, 10, P.ink, "center");
              i.regions.push({ x: 576, y: 0, w: 64, h: 26, fn: openMenu });
            }
            return;
          }
          fb.clear("#10182f");
          i.regions = [];
          const s = i.state;
          fb.rect(0, 0, 640, 34, "#14223c");
          text(fb, name, 14, 17, 20);
          text(fb, (R.os.apps.find((a) => a.def.id === id)?.def.category || "app").toUpperCase(), 210, 17, 10, P.dim);
          button(fb, i.mode === "menu" ? "PLAY" : "MENU", 332, 2, 70, () => {
            i.mode =
              i.mode === "menu"
                ? id === "bebot"
                  ? "original"
                  : "play"
                : "menu";
            i.scroll = 0;
          });
          button(fb, "DIALS", 409, 2, 69, () => {
            i.mode = "controls";
            i.scroll = 0;
          });
          button(fb, "CONNECT", 485, 2, 93, () => {
            i.mode = i.mode === "patch" ? "play" : "patch";
            i.scroll = 0;
          });
          button(fb, "FILE", 585, 2, 39, () => N.chooseFiles());
          if (!s) {
            text(fb, i.status || N.status, 320, 160, 16, P.ink, "center");
            return;
          }
          if (i.mode === "controls") rows(fb, s.controls, true);
          else if (i.mode === "menu") rows(fb, s.rows, "menu");
          else if (i.mode === "patch") {
            text(
              fb,
              "APPS SHARE THE NATIVE AUDIO, NOTE AND MODULATION BUSES",
              14,
              52,
              12,
              P.dim,
            );
            button(fb, "AUDIO & MODULATION", 12, 70, 200, () => {
              i.mode = "menu";
              i.scroll = 0;
            });
            button(
              fb,
              N.mic ? "MIC OFF" : "MIC / LINE IN",
              222,
              70,
              192,
              () => N.microphone().catch((e) => (i.status = e.message)),
              !!N.mic,
            );
            button(fb, "DOWNLOAD SAVES", 424, 70, 200, () =>
              N.worker.postMessage({ type: "export" }),
            );
            const sources = s.noteSources || [];
            for (let n = 0; n < 4; n++) {
              const source = sources[n + i.scroll];
              if (!source) break;
              const y = 113 + n * 44;
              text(fb, source[0], 16, y + 15, 14);
              text(fb, source[1], 402, y + 15, 14, P.accent, "right");
              button(fb, "‹", 420, y, 44, () =>
                call("rove_route_step", n + i.scroll, -1),
              );
              button(fb, "›", 472, y, 44, () =>
                call("rove_route_step", n + i.scroll, 1),
              );
            }
            text(
              fb,
              "Audio / CV: choose Source and Output rows in the app MENU.",
              16,
              304,
              12,
              P.dim,
            );
            scrollbar(fb, sources.length, 4);
          } else if (id === "chop") chop(fb, s.extra.Chop);
          else if (id === "scope") {
            // The native Scope only draws its own lines over whatever the previous app left in the shared frame
            // buffer, so it is drawn here from its real state: its parameter rows and the sample buffer it traces.
            const g = fb.g,
              col = s.extra.Collection || {},
              buf = col.buffer || [];
            fb.roundRect(8, 39, 250, 276, 8, "#192640");
            (s.rows || []).slice(0, 8).forEach(([k, v], n) => {
              const y = 52 + n * 32;
              text(fb, k, 20, y + 6, 12, P.dim);
              text(fb, v, 20, y + 21, 15);
            });
            fb.roundRect(266, 39, 366, 276, 8, "#0b1426");
            g.strokeStyle = "#1e2f4d";
            g.lineWidth = 1;
            for (let n = 1; n < 4; n++) {
              g.beginPath();
              g.moveTo(266, 39 + n * 69);
              g.lineTo(632, 39 + n * 69);
              g.stroke();
            }
            g.strokeStyle = P.accent;
            g.lineWidth = 1.5;
            g.beginPath();
            buf.forEach((v, n) => {
              const x = 274 + (n * 350) / Math.max(1, buf.length - 1),
                y = 177 - clamp(v, -1, 1) * 120;
              n ? g.lineTo(x, y) : g.moveTo(x, y);
            });
            g.stroke();
            if (s.rows?.[0]?.[1] === "none")
              text(fb, "No source selected. Open CONNECT and pick one to trace.", 449, 296, 12, P.dim, "center");
          } else if (id === "chordsmith") {
            const e = s.extra.Studio;
            text(fb, `${e.subtitle} · ${e.title}`, 16, 56, 20);
            text(fb, e.detail, 16, 83, 14, P.dim);
            for (let p = 0; p < 16; p++) {
              const x = 12 + (p % 4) * 153,
                y = 105 + Math.floor(p / 4) * 49,
                on = e.levels[p] > 0;
              fb.roundRect(x, y, 146, 43, 7, on ? P.accent : "#243752");
              text(
                fb,
                e.labels[p],
                x + 73,
                y + 21,
                13,
                on ? "#10182f" : P.ink,
                "center",
              );
              i.regions.push({ x, y, w: 146, h: 43, pad: p });
            }
            text(
              fb,
              "Hold a modifier above a chord · MENU changes key, style and destination",
              16,
              314,
              12,
              P.dim,
            );
          } else {
            const c = s.column;
            // The native play view keeps its own pad/dial column at x 16-366 and its instrument panel to the
            // right of it. Keep only the right-hand panel from the native frame, and give the left a touch
            // column that fully replaces the native one, so nothing of it peeks out around the edges.
            const CUT = c && (R.fresh?.has(id) || kitColumn()) ? 376 : 0;
            if (CUT) {
              // Our own play column on the left, and the native instrument view in a framed window on the right:
              // clipped to the frame so none of the original screen's column, header or footer text shows.
              const g = fb.g,
                FX = 376,
                FY = 39,
                FW = 256,
                FH = 276;
              g.fillStyle = "#0e1628";
              g.fillRect(0, 34, 640, 286);
              const done = R.fresh?.draw(g, id, s, FX, FY);
              if (!done) {
              g.save();
              g.beginPath();
              g.roundRect(FX, FY, FW, FH, 8);
              g.clip();
              g.fillStyle = bgOf();
              g.fillRect(FX, FY, FW, FH);
              g.drawImage(raw, FX + 14, 28, FW - 16, FH - 40, FX + 14, FY + 4, FW - 16, FH - 40);
              g.restore();
              g.strokeStyle = "#2c4264";
              g.lineWidth = 1;
              g.beginPath();
              g.roundRect(FX + 0.5, FY + 0.5, FW - 1, FH - 1, 8);
              g.stroke();
              }
              if (!done && blankWindow()) {
                const lvl = Math.min(1, (i.ch?.rms?.() || 0) * 4);
                text(fb, "OUTPUT LEVEL", FX + 16, FY + 22, 11, P.dim);
                fb.roundRect(FX + 16, FY + 34, FW - 32, 10, 5, "#16223a");
                if (lvl > 0.01) fb.roundRect(FX + 16, FY + 34, Math.max(10, (FW - 32) * lvl), 10, 5, P.accent);
              }
            } else if (id === "sorter") sorterView(fb);
            else {
              // Whole-screen native views: show them in the same framed window as the rest, cropped below our header.
              const g = fb.g;
              g.fillStyle = "#0e1628";
              g.fillRect(0, 34, 640, 286);
              g.save();
              g.beginPath();
              g.roundRect(8, 39, 624, 276, 8);
              g.clip();
              g.drawImage(raw, 8, 39, 624, 276, 8, 39, 624, 276);
              g.restore();
              g.strokeStyle = "#2c4264";
              g.lineWidth = 1;
              g.beginPath();
              g.roundRect(8.5, 39.5, 623, 275, 8);
              g.stroke();
            }
            if (c && CUT) {
              const ACCENT = (id === "plaits" && R.fresh?.plaitsColor(s)) || P.accent,
                controls = c.layer === "CONTROLS";
              fb.roundRect(8, 39, 362, 276, 8, "#192640");
              text(fb, c.layer, 20, 55, 14, ACCENT);
              // what the stick answers to, right under the layer name (the same words sit under the stick on the device)
              if (c.stick_label) text(fb, `STICK  ${c.stick_label}`.slice(0, 34), 360, 55, 10, P.dim, "right");
              (c.dials || []).slice(0, 4).forEach((d, n) => {
                const x = 16 + (n % 2) * 176,
                  y = 63 + Math.floor(n / 2) * 54;
                fb.roundRect(x, y, 170, 48, 7, "#243752");
                text(fb, d.label.slice(0, 22), x + 8, y + 13, 12, P.dim);
                text(fb, String(d.value).slice(0, 18), x + 8, y + 34, 16);
                i.regions.push({
                  x,
                  y,
                  w: 170,
                  h: 48,
                  dial: n,
                  fn: () => call("rove_dial", n, 0),
                });
              });
              (c.pad_labels || []).forEach((l, p) => {
                const x = 16 + (p % 4) * 87,
                  y = 174 + Math.floor(p / 4) * 29;
                const lit = c.pad_state[p] >= 3;
                fb.roundRect(x, y, 82, 26, 4, lit ? ACCENT : "#2a3c58");
                text(fb, l.slice(0, 10), x + 41, y + 13, 11, lit ? "#10182f" : P.ink, "center");
                i.regions.push({ x, y, w: 82, h: 26, pad: p });
              });
              // hand sensors: what each one is doing, or how to assign it
              fb.roundRect(16, 293, 346, 18, 5, "#141d33");
              if (controls) text(fb, "Tap a pad to pick a control, then move the stick or a hand to assign it", 24, 302, 10, ACCENT);
              else {
                const hl = c.hand_labels || [];
                text(fb, `L HAND  ${hl[0] || "—"}`.slice(0, 30), 24, 302, 10, P.dim);
                text(fb, `R HAND  ${hl[1] || "—"}`.slice(0, 30), 354, 302, 10, P.dim, "right");
              }
            } else {
              if (id === "chordsmith") {
                for (let p = 0; p < 16; p++)
                  i.regions.push({
                    x: 226 + (p % 4) * 100,
                    y: 218 + Math.floor(p / 4) * 24,
                    w: 96,
                    h: 21,
                    pad: p,
                  });
              }
              if (id === "timbre-map")
                i.regions.push({ x: 8, y: 36, w: 380, h: 280, map: true });
            }
            if (id === "vector_filter") {
              const e = s.extra.VectorFilter,
                [x, y, z] = e.xyz,
                g = fb.g;
              fb.roundRect(376, 39, 256, 276, 8, "#14243b");
              g.save();
              g.translate(380, 52);
              g.scale(0.74, 0.74);
              g.translate(-282, -39);
              const line = (a, b, c = P.accent) => {
                g.strokeStyle = c;
                g.lineWidth = 1;
                g.beginPath();
                g.moveTo(...a);
                g.lineTo(...b);
                g.stroke();
              };
              const front = [
                  [296, 99],
                  [526, 99],
                  [526, 244],
                  [296, 244],
                ],
                back = front.map(([x, y]) => [x + 55, y - 30]);
              for (let n = 0; n < 4; n++) {
                line(front[n], front[(n + 1) % 4]);
                line(back[n], back[(n + 1) % 4], "#456287");
                line(front[n], back[n], "#456287");
              }
              for (let n = 1; n < 4; n++)
                line([296 + n * 57.5, 99], [296 + n * 57.5, 244], "#263e5c");
              const wave = e.wave || [];
              for (let n = 1; n < wave.length; n++)
                line(
                  [
                    296 +
                      ((n - 1) * 230) / Math.max(1, wave.length - 1) +
                      z * 55,
                    172 - wave[n - 1] * 42 - z * 30,
                  ],
                  [
                    296 + (n * 230) / Math.max(1, wave.length - 1) + z * 55,
                    172 - wave[n] * 42 - z * 30,
                  ],
                  "#9bbcff",
                );
              fb.disc(
                296 + x * 230 + z * 55,
                244 - y * 145 - z * 30,
                7,
                P.accent,
              );
              text(fb, "X / CUTOFF · Y / RESONANCE", 296, 263, 11, P.dim);
              text(fb, `Z / DRIVE ${(z * 100).toFixed(0)}%`, 296, 288, 12);
              fb.roundRect(430, 282, 176, 10, 5, "#36516e");
              fb.disc(430 + z * 176, 287, 7, P.accent);
              text(fb, e.source, 296, 308, 11, P.dim);
              g.restore();
              // the panel is drawn at 0.74 scale from (380, 52); map touches back into its own coordinates
              const unmap = (p) => ({ x: (p.x - 380) / 0.74 + 282, y: (p.y - 52) / 0.74 + 39 });
              i.regions.push({
                x: 380,
                y: 59,
                w: 244,
                h: 159,
                xy: (pt) => {
                  const p = unmap(pt);
                  call(
                    "rove_touch",
                    clamp((p.x - 296 - z * 55) / 230, 0, 1),
                    clamp((244 - p.y - z * 30) / 145, 0, 1),
                  );
                },
              });
              i.regions.push({
                x: 480,
                y: 245,
                w: 145,
                h: 24,
                xy: (pt) =>
                  call("rove_touch", 1000 + clamp((unmap(pt).x - 430) / 176, 0, 1), 0),
              });
            }
          }
          text(
            fb,
            (
              i.status ||
              (s.extra?.Chop
                ? (s.extra.Chop.backing_name
                    ? "BACKING: " + s.extra.Chop.backing_name + " · "
                    : "") + s.extra.Chop.status
                : N.status)
            )
              .split("\n")[0]
              .slice(0, 94),
            14,
            330,
            11,
            P.dim,
          );
        };
        return i;
      },
    });
  });
})();
