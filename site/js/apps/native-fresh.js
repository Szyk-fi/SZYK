/* Fresh instrument windows for the native apps. The native frame draws these views in the original pixel
   font; here the same live state (waveforms, levels, grids, particles) is drawn in the site's own style,
   inside the window to the right of the touch column. Nothing is invented: every shape comes from the
   state the compiled engine reports. */
(() => {
  "use strict";
  const R = window.ROVE;
  const BG = "#0c1424", GRID = "#1a2943", LINE = "#2c4264", DIM = "#8d9bc2", INK = "#ecf1ff", ACC = "#6f9fff", ACC2 = "#9bbcff", HOT = "#ff8b7c";
  const clamp = (x, a, b) => Math.max(a, Math.min(b, x));
  // Plaits lights its engine LED green, red or amber by bank; the same colours here and in the touch column
  const PLAITS_BANK = ["#5cf07a", "#ff7a4a", "#ffc24a"];
  const W = 256, H = 276; // the window; callers translate to its top-left

  const text = (g, s, x, y, size = 12, col = INK, align = "left", weight = 400) => {
    g.font = `${weight} ${size}px "Space Grotesk", sans-serif`;
    g.textAlign = align;
    g.textBaseline = "middle";
    g.fillStyle = col;
    g.fillText(String(s), x, y);
  };
  const mono = (g, s, x, y, size = 11, col = DIM, align = "left") => {
    g.font = `${size}px "JetBrains Mono", monospace`;
    g.textAlign = align;
    g.textBaseline = "middle";
    g.fillStyle = col;
    g.fillText(String(s), x, y);
  };
  const rr = (g, x, y, w, h, r, fill, stroke) => {
    g.beginPath();
    g.roundRect(x, y, w, h, r);
    if (fill) { g.fillStyle = fill; g.fill(); }
    if (stroke) { g.strokeStyle = stroke; g.lineWidth = 1; g.stroke(); }
  };
  const head = (g, label, value, sub) => {
    mono(g, label, 14, 20, 10, DIM);
    text(g, value, 14, 42, 19, INK, "left", 600);
    if (sub) mono(g, String(sub).length > 30 ? String(sub).slice(0, 29) + "…" : sub, 14, 62, 10, ACC2);
  };
  const frame = (g, x, y, w, h, grid = true) => {
    rr(g, x, y, w, h, 6, "#0a111f", LINE);
    if (!grid) return;
    g.strokeStyle = GRID;
    g.lineWidth = 1;
    g.beginPath();
    for (let k = 1; k < 4; k++) { g.moveTo(x, y + (h * k) / 4); g.lineTo(x + w, y + (h * k) / 4); }
    for (let k = 1; k < 6; k++) { g.moveTo(x + (w * k) / 6, y); g.lineTo(x + (w * k) / 6, y + h); }
    g.stroke();
  };
  // The engine reports its traces as short line segments; join their midpoints into one clean curve.
  const seg = (g, wf, x, y, w, h, col = ACC2, mode = "center") => {
    const mx = wf?.mid_x, my = wf?.mid_y;
    if (!mx || mx.length < 2) return false;
    let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
    for (let n = 0; n < mx.length; n++) {
      x0 = Math.min(x0, mx[n]); x1 = Math.max(x1, mx[n]);
      y0 = Math.min(y0, my[n]); y1 = Math.max(y1, my[n]);
    }
    const cy = (y0 + y1) / 2, amp = mode === "fit" ? Math.max(1, (y1 - y0) / 2) : Math.max((y1 - y0) / 2, 14);
    g.save();
    g.beginPath();
    g.rect(x, y, w, h);
    g.clip();
    g.strokeStyle = col;
    g.lineWidth = 1.6;
    g.lineJoin = "round";
    g.beginPath();
    for (let n = 0; n < mx.length; n++) {
      const px = x + ((mx[n] - x0) / Math.max(1, x1 - x0)) * w, py = y + h / 2 + ((my[n] - cy) / amp) * (h / 2 - 5) * (mode === "fit" ? 1 : 1);
      n ? g.lineTo(px, py) : g.moveTo(px, py);
    }
    g.stroke();
    g.restore();
    return true;
  };
  const line = (g, arr, x, y, w, h, col = ACC2, lo = -1, hi = 1) => {
    if (!arr || arr.length < 2) return;
    g.strokeStyle = col;
    g.lineWidth = 1.6;
    g.beginPath();
    arr.forEach((v, n) => {
      const px = x + (n * w) / (arr.length - 1), py = y + h - ((clamp(v, lo, hi) - lo) / (hi - lo)) * h;
      n ? g.lineTo(px, py) : g.moveTo(px, py);
    });
    g.stroke();
  };
  const bars = (g, arr, x, y, w, h, col = ACC) => {
    if (!arr || !arr.length) return;
    const bw = w / arr.length;
    arr.forEach((v, n) => {
      const bh = Math.max(1, clamp(v, 0, 1) * h);
      rr(g, x + n * bw + 0.5, y + h - bh, Math.max(1, bw - 1.5), bh, 1.5, col);
    });
  };
  const meter = (g, label, v, x, y, w, col = ACC) => {
    mono(g, label, x, y + 5, 10, DIM);
    rr(g, x + 34, y, w - 34, 9, 4.5, "#16223a");
    if (v > 0.005) rr(g, x + 34, y, Math.max(9, (w - 34) * clamp(v, 0, 1)), 9, 4.5, col);
  };
  const dots = (g, n, on, x, y, gap, r = 4.5) => {
    for (let k = 0; k < n; k++) {
      g.beginPath();
      g.arc(x + k * gap, y, r, 0, Math.PI * 2);
      g.fillStyle = k === on ? ACC : "#22334f";
      g.fill();
    }
  };
  const chip = (g, s, x, y, on, col = ACC) => {
    g.font = '10px "JetBrains Mono", monospace';
    const w = g.measureText(s).width + 14;
    rr(g, x, y, w, 18, 9, on ? col : "#16223a");
    mono(g, s, x + 7, y + 9.5, 10, on ? "#0c1424" : DIM);
    return w + 6;
  };
  const wrap = (g, s, x, y, w, lh, size = 11, col = DIM, max = 3) => {
    g.font = `${size}px "Space Grotesk", sans-serif`;
    let ln = "", yy = y, k = 0;
    for (const word of String(s).split(" ")) {
      const t = ln ? ln + " " + word : word;
      if (g.measureText(t).width > w && ln) {
        text(g, ln, x, yy, size, col);
        ln = word;
        yy += lh;
        if (++k >= max) return;
      } else ln = t;
    }
    if (ln) text(g, ln, x, yy, size, col);
  };

  // The engine's own geometry for these visuals: seven numbers per segment (x1, y1, x2, y2 in 0..1, opacity,
  // palette blend, width). Draw them as lines, tinted along blue, mint and apricot.
  const TINT = [[111, 159, 255], [155, 240, 208], [255, 180, 138]];
  const tint = (t) => {
    const k = clamp(t, 0, 1) * 2, i = Math.min(1, Math.floor(k)), f = k - i, a = TINT[i], b = TINT[i + 1];
    return `rgb(${Math.round(a[0] + (b[0] - a[0]) * f)},${Math.round(a[1] + (b[1] - a[1]) * f)},${Math.round(a[2] + (b[2] - a[2]) * f)})`;
  };
  const segments = (g, L, x, y, w, h) => {
    g.save();
    g.beginPath(); g.rect(x, y, w, h); g.clip();
    g.lineCap = "round";
    for (let n = 0; n + 6 < L.length; n += 7) {
      g.globalAlpha = clamp(L[n + 4], 0.05, 1);
      g.strokeStyle = tint(L[n + 5]);
      g.lineWidth = clamp(L[n + 6] * 0.85, 0.6, 3);
      g.beginPath();
      g.moveTo(x + L[n] * w, y + L[n + 1] * h);
      g.lineTo(x + L[n + 2] * w, y + L[n + 3] * h);
      g.stroke();
    }
    g.restore();
  };

  const collection = (g, s, c, title) => {
    const lines = c.visual_lines && c.visual_lines.length >= 7, vh = lines ? 104 : 74, dy = vh - 74;
    head(g, title, c.instrument || "", c.source && c.source !== "none" ? "SOURCE · " + c.source : "");
    frame(g, 14, 76, W - 28, vh, !lines);
    if (lines) segments(g, c.visual_lines, 14, 76, W - 28, vh);
    else line(g, c.wave, 18, 80, W - 36, 66);
    mono(g, "SPECTRUM", 14, 166 + dy, 10, DIM);
    bars(g, c.spectrum, 14, 174 + dy, W - 28, 36 - (lines ? 12 : 0));
    mono(g, "VOICES", 14, 228 + dy - (lines ? 12 : 0), 10, DIM);
    (c.levels || []).slice(0, 16).forEach((v, n) => {
      const x = 14 + n * 14.6, y = 236 + dy - (lines ? 12 : 0), hh = lines ? 18 : 22;
      rr(g, x, y, 11, hh, 2.5, "#16223a");
      if (v > 0.02) rr(g, x, y + hh * (1 - clamp(v, 0, 1)), 11, hh * clamp(v, 0, 1), 2.5, ACC);
    });
    if (!lines) mono(g, (c.status || "").slice(0, 38), 14, 268, 9, DIM);
  };

  const fresh = {
    plaits(g, s) {
      const p = s.extra.Plaits, col = PLAITS_BANK[p.engine_bank] || ACC;
      head(g, "ENGINE", p.engine_name, `BANK ${p.engine_bank + 1} · ${p.analyzer_name.toUpperCase()}`);
      g.fillStyle = col; g.fillRect(0, 26, 3, 36);
      for (let k = 0; k < 8; k++) {
        g.beginPath(); g.arc(20 + k * 29, 82, 4.5, 0, Math.PI * 2);
        g.fillStyle = k === p.engine_led ? col : "#22334f"; g.fill();
        if (k === p.engine_led) { g.beginPath(); g.arc(20 + k * 29, 82, 8, 0, 7); g.strokeStyle = col; g.globalAlpha = 0.35; g.stroke(); g.globalAlpha = 1; }
      }
      frame(g, 14, 96, W - 28, 112);
      if (p.analyzer_kind === 1 || !p.spectrum.length) seg(g, p.waveform, 14, 96, W - 28, 112, col);
      else bars(g, p.spectrum, 18, 100, W - 36, 104, col);
      meter(g, "RMS", p.rms_level * 3, 14, 224, W - 28, col);
      meter(g, "PEAK", p.peak_level, 14, 244, W - 28, HOT);
      mono(g, p.pitch_name || "—", W - 14, 268, 11, col, "right");
    },
    clouds(g, s) {
      const c = s.extra.Clouds;
      head(g, "PLAYBACK", c.playback_mode_name, c.frozen ? "FROZEN" : "LIVE");
      frame(g, 14, 84, W - 28, 150);
      seg(g, c.waveform, 14, 84, W - 28, 150);
      let x = 14;
      ["Granular", "Pitch shift", "Loop", "Spectral"].forEach((m, n) => { x += chip(g, m.split(" ")[0], x, 248, n === c.playback_mode); });
    },
    "black-hole"(g, s) {
      const b = s.extra.BlackHole;
      head(g, b.category_name.toUpperCase(), b.algorithm_name, b.clip ? "CLIPPING" : "");
      frame(g, 14, 76, W - 28, 100);
      seg(g, b.waveform, 14, 76, W - 28, 100, b.clip ? HOT : ACC2);
      b.param_labels.forEach((l, n) => meter(g, l.slice(0, 5).toUpperCase(), b.param_values[n], 14, 194 + n * 24, W - 28));
    },
    dexed(g, s) {
      const d = s.extra.Studio;
      head(g, d.subtitle, d.title, d.detail);
      frame(g, 14, 78, W - 28, 66);
      line(g, d.wave, 18, 82, W - 36, 58);
      d.labels.forEach((l, n) => {
        const x = 14 + n * 38.5, h = 76 * clamp(d.levels[n], 0, 1);
        rr(g, x, 156, 32, 76, 5, "#16223a");
        rr(g, x, 156 + 76 - h, 32, h, 5, ACC);
        mono(g, l.replace("OP ", "OP"), x + 16, 245, 10, DIM, "center");
        mono(g, d.values[n], x + 16, 262, 10, ACC2, "center");
      });
    },
    nebula(g, s) {
      const n = s.extra.Nebula, cx = W / 2, cy = 150, r = 100;
      head(g, "GRAVITY WELLS", `${n.wells.filter((w) => w[2]).length} active`, `${n.particles.length} particles`);
      g.strokeStyle = LINE; g.lineWidth = 1;
      g.beginPath(); g.arc(cx, cy + 8, r, 0, 7); g.stroke();
      n.wells.forEach(([x, y, on]) => {
        g.beginPath(); g.arc(cx + x * r, cy + 8 + y * r, 10, 0, 7);
        g.strokeStyle = on ? ACC : "#2c4264"; g.lineWidth = 1.5; g.stroke();
      });
      n.particles.forEach(([x, y]) => { g.beginPath(); g.arc(cx + x * r, cy + 8 + y * r, 3, 0, 7); g.fillStyle = ACC2; g.fill(); });
    },
    bloom(g, s) {
      const b = s.extra.Bloom, cx = W / 2, cy = 158, r = 92;
      head(g, "ANEMONE · PATTERN", b.pattern_name, `SHAPE ${b.shape_index + 1} · ${b.running ? "RUNNING" : "STOPPED"}`);
      g.strokeStyle = LINE; g.lineWidth = 1;
      g.beginPath(); g.arc(cx, cy, r, 0, 7); g.stroke();
      b.outer.forEach(([x, y]) => { g.beginPath(); g.moveTo(cx, cy); g.lineTo(cx + x * r, cy + y * r); g.stroke(); });
      b.outer.forEach(([x, y, on]) => { g.beginPath(); g.arc(cx + x * r, cy + y * r, 5, 0, 7); g.fillStyle = on ? ACC : "#2c4264"; g.fill(); });
      // the 4th value is the dot's distance from the centre (not a size); dots are small, the last hit glows
      b.inner.forEach(([x, y, lit, frac]) => {
        g.beginPath(); g.arc(cx + x * r, cy + y * r, lit ? 3.4 : 1.7, 0, 7);
        g.fillStyle = lit ? HOT : frac < 0.5 ? "#84bea1" : ACC2; g.fill();
        if (lit) { g.beginPath(); g.arc(cx + x * r, cy + y * r, 7, 0, 7); g.strokeStyle = "rgba(255,139,124,.45)"; g.lineWidth = 1; g.stroke(); }
      });
    },
    pulsar(g, s) {
      const p = s.extra.Pulsar;
      head(g, p.genre_name.toUpperCase(), `${Math.round(p.bpm)} BPM`, `SLOT ${String.fromCharCode(65 + p.slot)} · BAR ${p.bar + 1}/${p.bars} · ${p.pad_mode}`);
      const gx = 40, gy = 76, cw = (W - 54) / 16, ch = 15;
      p.lane_names.forEach((nm, ln) => {
        mono(g, nm, 14, gy + ln * 18 + 8, 9, p.lane_muted[ln] ? "#4b5b7c" : DIM);
        for (let st = 0; st < 16; st++) {
          const v = p.cell_vel[ln * 16 + st], hit = v > 0, ph = p.playhead === st;
          rr(g, gx + st * cw, gy + ln * 18, cw - 2, ch, 3, hit ? (p.lane_muted[ln] ? "#3a4a6b" : ACC) : st % 4 === 0 ? "#1b2b47" : "#142039", ph ? INK : null);
          if (hit) { g.globalAlpha = 0.35 + 0.65 * v; rr(g, gx + st * cw, gy + ln * 18, cw - 2, ch, 3, ACC); g.globalAlpha = 1; }
        }
      });
      let x = 14;
      p.slot_filled.forEach((f, n) => { x += chip(g, String.fromCharCode(65 + n), x, 232, n === p.slot, ACC) - (f ? 0 : 0); });
      wrap(g, p.status, 14, 266, W - 28, 12, 10, DIM, 1);
    },
    voltage(g, s) {
      const v = s.extra.Voltage;
      head(g, "PRESET", v.preset, `CUTOFF ${Math.round(v.filter_cutoff_frac * 100)}%`);
      [["OSCILLATOR", v.oscillator, "center"], ["FILTER", v.filter, "fit"], ["AMP ENV", v.amp_env, "fit"], ["LFO", v.lfo, "center"]].forEach(([nm, wf, mode], n) => {
        const x = 14 + (n % 2) * 117, y = 76 + Math.floor(n / 2) * 100;
        mono(g, nm, x, y + 6, 9, DIM);
        frame(g, x, y + 16, 108, 72, false);
        seg(g, wf, x + 4, y + 16, 100, 72, n === 1 ? ACC : ACC2, mode);
      });
      g.strokeStyle = HOT; g.lineWidth = 1;
      const fx = 14 + 117 + 4 + clamp(v.filter_cutoff_frac, 0, 1) * 100;
      g.beginPath(); g.moveTo(fx, 92); g.lineTo(fx, 164); g.stroke();
    },
    beads(g, s) {
      const b = s.extra.Beads;
      head(g, "GRANULAR", b.mode_name, b.frozen ? "FROZEN" : b.is_delay_mode ? "DELAY" : "LIVE");
      frame(g, 14, 76, W - 28, 120);
      seg(g, b.waveform, 14, 76, W - 28, 120, ACC2);
      (b.grain_dots || []).forEach(([x, y]) => {
        g.beginPath(); g.arc(14 + clamp(x, 0, 1) * (W - 28), 76 + clamp(y, 0, 1) * 120, 3.5, 0, 7);
        g.fillStyle = HOT; g.fill();
      });
      mono(g, "← 3.5 s", 14, 210, 10, DIM);
      mono(g, "now", W - 14, 210, 10, DIM, "right");
      mono(g, `${(b.grain_dots || []).length} grains in flight`, 14, 236, 11, ACC2);
      wrap(g, "Feed it audio from CONNECT: pick a source, then play seed pads to throw grains.", 14, 256, W - 28, 12, 10, DIM, 2);
    },
    turing_machine(g, s) {
      const t = s.extra.TuringMachine, n = t.active_len || 16;
      head(g, "SHIFT REGISTER", `${n} steps`, t.double_locked ? "LOCKED" : t.keep_probability ? `KEEP ${Math.round(t.keep_probability * 100)}%` : "RANDOM");
      const bw = (W - 28) / 16;
      for (let k = 0; k < 16; k++) {
        const on = t.bits[k], x = 14 + k * bw;
        rr(g, x + 1, 80, bw - 3, 38, 4, on ? ACC : "#16223a", k === t.write_index ? INK : null);
        mono(g, on ? "1" : "0", x + bw / 2 - 1, 99, 10, on ? "#0c1424" : "#4b5b7c", "center");
      }
      meter(g, "CV", t.cv, 14, 140, W - 28);
      meter(g, "VOLTS", t.volts_cv, 14, 162, W - 28, ACC2);
      chip(g, "PULSE", 14, 196, t.pulse);
      chip(g, "GATE", 78, 196, t.exp_gate);
      chip(g, "INVERT", 134, 196, t.inverted_feedback);
      wrap(g, "Lock the register to repeat a melody; loosen it to let the loop drift.", 14, 240, W - 28, 13, 11, DIM, 3);
    },
    vistas(g, s) {
      const v = s.extra.Studio;
      head(g, v.subtitle, v.title, v.detail);
      frame(g, 14, 76, W - 28, 60);
      line(g, v.wave, 18, 80, W - 36, 52);
      v.labels.forEach((l, k) => {
        const y = 150 + k * 25;
        mono(g, l.toUpperCase(), 14, y + 5, 9, DIM);
        rr(g, 86, y, W - 100, 9, 4.5, "#16223a");
        if (v.levels[k] > 0.01) rr(g, 86, y, Math.max(9, (W - 100) * clamp(v.levels[k], 0, 1)), 9, 4.5, ACC);
        mono(g, v.values[k], W - 14, y + 17, 9, ACC2, "right");
      });
    },
    constellation: (g, s) => collection(g, s, s.extra.Collection, "CONSTELLATION"),
    dream: (g, s) => collection(g, s, s.extra.Collection, "DREAM"),
    orbit(g, s) {
      // Sixteen voices on four rings (the pad rows are the ring divisions /1 /4 /7 /10); a voice's angle is its phase.
      const c = s.extra.Collection, cx = W / 2, cy = 176, ph = c.voice_phases || [], lv = c.levels || [];
      const ringR = (row) => 26 + row * 17;
      head(g, "ORBIT", c.instrument || "", c.playing ? "PLAYING" : "STOPPED");
      for (let row = 0; row < 4; row++) {
        const r = ringR(row);
        g.strokeStyle = row === 3 ? LINE : GRID; g.lineWidth = 1;
        g.beginPath(); g.arc(cx, cy, r, 0, 7); g.stroke();
        mono(g, ["/1", "/4", "/7", "/10"][row], cx + 3, cy - r + 8, 8, "#4b5b7c");
      }
      g.beginPath(); g.arc(cx, cy, 6, 0, 7); g.fillStyle = "#2c4264"; g.fill();
      g.beginPath(); g.arc(cx, cy, 2.5, 0, 7); g.fillStyle = ACC2; g.fill();
      for (let n = 0; n < 16; n++) {
        const row = Math.floor(n / 4), r = ringR(row), a = (ph[n] || 0) * Math.PI * 2 - Math.PI / 2;
        const x = cx + Math.cos(a) * r, y = cy + Math.sin(a) * r, on = c.pads && c.pads[n], l = clamp(lv[n] || 0, 0, 1);
        if (on) { g.strokeStyle = "rgba(111,159,255,.25)"; g.beginPath(); g.moveTo(cx, cy); g.lineTo(x, y); g.stroke(); }
        if (l > 0.05) { g.beginPath(); g.arc(x, y, 4 + l * 6, 0, 7); g.fillStyle = `rgba(155,188,255,${0.12 + l * 0.2})`; g.fill(); }
        g.beginPath(); g.arc(x, y, on ? 3.2 : 2, 0, 7); g.fillStyle = on ? (l > 0.3 ? HOT : ACC) : "#42597d"; g.fill();
      }
      mono(g, "VOICES ON FOUR RINGS", 14, 266, 9, DIM);
    },
    radio(g, s) {
      const c = s.extra.Collection;
      head(g, "RADIO", c.instrument || "", c.playing ? "PLAYING" : "IDLE");
      frame(g, 14, 76, W - 28, 80);
      line(g, c.wave, 18, 80, W - 36, 72);
      mono(g, "SPECTRUM", 14, 176, 10, DIM);
      bars(g, c.spectrum, 14, 184, W - 28, 44);
      wrap(g, c.status || "", 14, 244, W - 28, 13, 11, DIM, 3);
    },
  };

  R.fresh = {
    has: (id) => !!fresh[id],
    plaitsColor: (s) => PLAITS_BANK[s?.extra?.Plaits?.engine_bank] || null,
    // g is the 800x480 canvas context already transformed for the 640x360 app picture.
    draw(g, id, s, ox, oy) {
      const f = fresh[id];
      if (!f || !s?.extra) return false;
      g.save();
      g.beginPath();
      g.roundRect(ox, oy, W, H, 8);
      g.clip();
      g.fillStyle = BG;
      g.fillRect(ox, oy, W, H);
      g.translate(ox, oy);
      try { f(g, s); } catch (e) { g.restore(); return false; }
      g.restore();
      g.strokeStyle = LINE; g.lineWidth = 1;
      g.beginPath(); g.roundRect(ox + 0.5, oy + 0.5, W - 1, H - 1, 8); g.stroke();
      return true;
    },
  };
})();
