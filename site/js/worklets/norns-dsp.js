/* Direct JavaScript adaptation of src/apps/norns/engine.rs: PolyPerc and six-voice softcut.
   Same pulse BLEP, ladder, percussion envelope, buffer lengths, read/write and filter equations. */
const clamp = (v, a, b) => Math.max(a, Math.min(b, v)),
  mod = (v, n) => ((v % n) + n) % n,
  TAU = 2 * Math.PI;
class RoveNornsDSP {
  constructor(sr) {
    this.sr = sr;
    this.buffers = [new Float32Array(sr * 60), new Float32Array(sr * 60)];
    this.reset();
  }
  newCuts() {
    return Array.from({ length: 6 }, () => ({
      enabled: false,
      buffer: 0,
      play: false,
      rec: false,
      looping: true,
      rate: 1,
      rate_target: 1,
      rate_slew: 0,
      level: 1,
      level_target: 1,
      level_slew: 0,
      pan: 0,
      loop_start: 0,
      loop_end: 1,
      fade: 0,
      rec_level: 0,
      pre_level: 0,
      input: [0, 0],
      pos: 0,
      old_pos: 0,
      old_fade: 0,
      filt: [0, 0],
      f_dry: 1,
      f_lp: 0,
      f_hp: 0,
      f_bp: 0,
      f_br: 0,
      f_fc: 12000,
      f_rq: 2,
    }));
  }
  reset() {
    this.p = { pw: 0.5, cutoff: 1000, gain: 2, release: 0.5, amp: 0.3, pan: 0 };
    this.voices = Array.from({ length: 24 }, () => ({ on: false }));
    this.next = 0;
    this.cuts = this.newCuts();
    this.levels = { cut: 1, eng_cut: 0, eng: 1 };
    this.buffers.forEach((b) => b.fill(0));
  }
  command(a) {
    const [type, name, ...args] = a;
    if (type === "reset") {
      this.reset();
      return;
    }
    if (type === "engine") {
      let x = Number(args[0]) || 0;
      if (name === "hz") {
        if (x <= 0) return;
        let n = this.voices.findIndex((v) => !v.on);
        if (n < 0) n = this.next;
        this.next = (n + 1) % 24;
        const p = this.p;
        this.voices[n] = {
          on: true,
          phase: 0,
          inc: Math.min(0.45, x / this.sr),
          t: 0,
          p: {
            ...p,
            g:
              1 -
              Math.exp((-TAU * Math.min(p.cutoff, this.sr * 0.45)) / this.sr),
            k: p.gain,
          },
          s: [0, 0, 0, 0],
        };
      } else {
        const bounds = {
          pw: [0, 1],
          cutoff: [10, 20000],
          gain: [0, 4],
          release: [0.001, 30],
          amp: [0, 4],
          pan: [-1, 1],
        };
        if (bounds[name]) this.p[name] = clamp(x, ...bounds[name]);
      }
      return;
    }
    if (type === "audio") {
      if (name === "level_cut") this.levels.cut = Math.max(0, args[0]);
      if (name === "level_eng_cut") this.levels.eng_cut = Math.max(0, args[0]);
      if (name === "level_eng") this.levels.eng = Math.max(0, args[0]);
      return;
    }
    if (type !== "softcut") return;
    const n = clamp(Math.trunc(args[0] || 1) - 1, 0, 5),
      x = Number(args[1]) || 0,
      c = this.cuts[n];
    if (name === "buffer_clear") {
      this.buffers.forEach((b) => b.fill(0));
      return;
    }
    if (name === "buffer_clear_channel") {
      this.buffers[n]?.fill(0);
      return;
    }
    if (
      name === "buffer_clear_region" ||
      name === "buffer_clear_region_channel"
    ) {
      const ch = name.endsWith("_channel") ? n : null,
        start = ch == null ? args[0] : x,
        dur = ch == null ? x : args[2];
      this.buffers.forEach((b, k) => {
        if (ch == null || ch === k)
          b.fill(
            0,
            clamp(Math.floor(start * this.sr), 0, b.length),
            clamp(Math.floor((start + dur) * this.sr), 0, b.length),
          );
      });
      return;
    }
    if (name === "reset") {
      this.cuts = this.newCuts();
      return;
    }
    if (name === "level_input_cut") {
      this.cuts[clamp(Math.trunc(x) - 1, 0, 5)].input[
        clamp(Math.trunc(args[0]) - 1, 0, 1)
      ] = args[2] || 0;
      return;
    }
    if (["enable", "play", "rec", "loop"].includes(name)) {
      c[{ enable: "enabled", loop: "looping" }[name] || name] = x > 0;
      return;
    }
    if (name === "buffer") {
      c.buffer = clamp(Math.trunc(x) - 1, 0, 1);
      return;
    }
    if (name === "position") {
      c.old_pos = c.pos;
      c.old_fade = c.fade > 0 ? 1 : 0;
      c.pos = clamp(x, 0, 60);
      return;
    }
    const key =
      {
        rate: "rate_target",
        rate_slew_time: "rate_slew",
        level: "level_target",
        level_slew_time: "level_slew",
        fade_time: "fade",
        filter_dry: "f_dry",
        filter_lp: "f_lp",
        filter_hp: "f_hp",
        filter_bp: "f_bp",
        filter_br: "f_br",
        filter_fc: "f_fc",
        filter_rq: "f_rq",
        post_filter_dry: "f_dry",
        post_filter_lp: "f_lp",
        post_filter_hp: "f_hp",
        post_filter_bp: "f_bp",
        post_filter_br: "f_br",
        post_filter_fc: "f_fc",
        post_filter_rq: "f_rq",
      }[name] || name;
    if (key in c) {
      const bounds = {
        rate_target: [-64, 64],
        rate_slew: [0, 60],
        level_target: [0, 4],
        level_slew: [0, 60],
        fade: [0, 60],
        pan: [-1, 1],
        loop_start: [0, 60],
        loop_end: [0, 60],
        f_fc: [10, 20000],
        f_rq: [0.05, 8],
      };
      c[key] = bounds[key] ? clamp(x, ...bounds[key]) : x;
    }
  }
  blep(t, dt) {
    if (t < dt) {
      const x = t / dt;
      return x + x - x * x - 1;
    }
    if (t > 1 - dt) {
      const x = (t - 1) / dt;
      return x * x + x + x + 1;
    }
    return 0;
  }
  read(b, pos) {
    const x = pos * this.sr,
      base = Math.floor(x),
      f = x - base,
      n = b.length,
      k = mod(base, n);
    return b[k] * (1 - f) + b[(k + 1) % n] * f;
  }
  tick(out) {
    const dt = 1 / this.sr;
    let el = 0,
      er = 0;
    for (const v of this.voices) {
      if (!v.on) continue;
      const p = v.p;
      const env =
        v.t < 0.01
          ? v.t / 0.01
          : 1 -
            (1 - Math.exp(-4 * Math.min(1, (v.t - 0.01) / p.release))) /
              (1 - Math.exp(-4));
      v.t += dt;
      if (v.t > 0.01 + p.release) v.on = false;
      const pw = clamp(p.pw, 0.01, 0.99);
      let x =
        (v.phase < pw ? 1 : -1) +
        this.blep(v.phase, v.inc) -
        this.blep(mod(v.phase - pw, 1), v.inc);
      v.phase = mod(v.phase + v.inc, 1);
      const u = Math.tanh(x - p.k * v.s[3]);
      v.s[0] += p.g * (u - v.s[0]);
      v.s[1] += p.g * (v.s[0] - v.s[1]);
      v.s[2] += p.g * (v.s[1] - v.s[2]);
      v.s[3] += p.g * (v.s[2] - v.s[3]);
      const y = v.s[3] * (1 + 0.5 * p.k) * env * p.amp,
        pan = ((p.pan + 1) * Math.PI) / 4;
      el += y * Math.cos(pan);
      er += y * Math.sin(pan);
    }
    let cl = 0,
      cr = 0;
    for (const c of this.cuts) {
      if (!c.enabled) continue;
      c.rate +=
        (c.rate_target - c.rate) *
        (c.rate_slew <= 0 ? 1 : Math.min(1, (dt / c.rate_slew) * 4));
      c.level +=
        (c.level_target - c.level) *
        (c.level_slew <= 0 ? 1 : Math.min(1, (dt / c.level_slew) * 4));
      const b = this.buffers[c.buffer],
        ls = c.loop_start,
        le = Math.max(ls + dt, c.loop_end),
        fadeStep = c.fade > 0 ? dt / c.fade : 1;
      let y = 0;
      if (c.play) {
        y = this.read(b, c.pos) * Math.sqrt(1 - c.old_fade);
        if (c.old_fade > 0)
          y += this.read(b, c.old_pos) * Math.sqrt(c.old_fade);
      }
      if (c.rec) {
        const inp = (el * c.input[0] + er * c.input[1]) * this.levels.eng_cut,
          k = mod(Math.trunc(c.pos * this.sr), b.length),
          w = c.old_fade > 0 ? 1 - c.old_fade : 1;
        b[k] = b[k] * (c.pre_level * w + 1 - w) + inp * c.rec_level * w;
      }
      if (c.play || c.rec) {
        c.pos += c.rate * dt;
        if (c.old_fade > 0) {
          c.old_pos += c.rate * dt;
          c.old_fade = Math.max(0, c.old_fade - fadeStep);
        }
        if ((c.rate >= 0 ? c.pos >= le : c.pos < ls) && le > ls) {
          if (c.looping) {
            c.old_pos = c.pos;
            c.old_fade = c.fade > 0 ? 1 : 0;
            c.pos = c.rate >= 0 ? ls + c.pos - le : le - (ls - c.pos);
          } else {
            c.play = c.rec = false;
          }
        }
        c.pos = mod(c.pos, 60);
      }
      const g = Math.tan(
          (Math.PI * Math.min(c.f_fc, this.sr * 0.45)) / this.sr,
        ),
        k = c.f_rq,
        a1 = 1 / (1 + g * (g + k)),
        v3 = y - c.filt[1],
        v1 = a1 * c.filt[0] + g * a1 * v3,
        v2 = c.filt[1] + g * v1;
      c.filt[0] = 2 * v1 - c.filt[0];
      c.filt[1] = 2 * v2 - c.filt[1];
      const hp = y - k * v1 - v2,
        out =
          (y * c.f_dry +
            v2 * c.f_lp +
            hp * c.f_hp +
            v1 * c.f_bp +
            (v2 + hp) * c.f_br) *
          c.level,
        pan = ((c.pan + 1) * Math.PI) / 4;
      cl += out * Math.cos(pan);
      cr += out * Math.sin(pan);
    }
    out[0] = Math.tanh(el * this.levels.eng + cl * this.levels.cut);
    out[1] = Math.tanh(er * this.levels.eng + cr * this.levels.cut);
  }
}
if (typeof AudioWorkletProcessor !== "undefined") {
  class NornsProcessor extends AudioWorkletProcessor {
    constructor() {
      super();
      this.dsp = new RoveNornsDSP(sampleRate);
      this.frame = [0, 0];
      this.port.onmessage = ({ data }) =>
        data.forEach((c) => this.dsp.command(c));
    }
    process(_input, outputs) {
      const o = outputs[0];
      for (let n = 0; n < o[0].length; n++) {
        this.dsp.tick(this.frame);
        o[0][n] = this.frame[0];
        if (o[1]) o[1][n] = this.frame[1];
      }
      return true;
    }
  }
  registerProcessor("rove-norns", NornsProcessor);
}
if (typeof module !== "undefined") module.exports = RoveNornsDSP;
