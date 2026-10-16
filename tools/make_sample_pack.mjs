// Generates the "ROVE Pack": about a hundred original, royalty-free samples (drum shots, boom-bap break loops,
// Italian-cinema-style library loops, instrument shots, textures) for Chop and Sorter.
//
// Everything is synthesised here from scratch, so there is nothing to license: no recordings, no third-party
// material. Run it with:  node tools/make_sample_pack.mjs [outDir]
// The default output is samples/Samples/ROVE Pack (user-local, gitignored, scanned by Chop and Sorter) and
// site/assets/samples (bundled by the browser demo).
import fs from "node:fs";
import path from "node:path";

const SR = 44100;
const root = path.resolve(new URL("..", import.meta.url).pathname);
const outDirs = process.argv[2] ? [path.resolve(process.argv[2])] : [path.join(root, "samples/Samples/ROVE Pack"), path.join(root, "site/assets/samples")];

// ---- tiny deterministic RNG so the pack is reproducible ----
function rng(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
let R = rng(1);
const noise = () => R() * 2 - 1;
const mtof = (m) => 440 * Math.pow(2, (m - 69) / 12);
const buf = (sec) => new Float32Array(Math.max(1, Math.round(sec * SR)));
const TAU = Math.PI * 2;

// ---- filters (RBJ biquads) ----
function biquad(type, f, q = 0.707) {
  const w = (TAU * Math.min(f, SR * 0.45)) / SR, c = Math.cos(w), s = Math.sin(w), al = s / (2 * q);
  let b0, b1, b2, a0 = 1 + al, a1 = -2 * c, a2 = 1 - al;
  if (type === "lp") { b0 = (1 - c) / 2; b1 = 1 - c; b2 = (1 - c) / 2; }
  else if (type === "hp") { b0 = (1 + c) / 2; b1 = -(1 + c); b2 = (1 + c) / 2; }
  else { b0 = al; b1 = 0; b2 = -al; } // bp (constant peak gain)
  const k = { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0, x1: 0, x2: 0, y1: 0, y2: 0 };
  return (x) => {
    const y = k.b0 * x + k.b1 * k.x1 + k.b2 * k.x2 - k.a1 * k.y1 - k.a2 * k.y2;
    k.x2 = k.x1; k.x1 = x; k.y2 = k.y1; k.y1 = y;
    return y;
  };
}
const filt = (b, type, f, q) => { const fn = biquad(type, f, q); for (let i = 0; i < b.length; i++) b[i] = fn(b[i]); return b; };
const sat = (b, drive) => { const n = Math.tanh(drive); for (let i = 0; i < b.length; i++) b[i] = Math.tanh(b[i] * drive) / n; return b; };
const gain = (b, g) => { for (let i = 0; i < b.length; i++) b[i] *= g; return b; };
const norm = (b, peak = 0.9) => { let m = 0; for (const v of b) m = Math.max(m, Math.abs(v)); if (m > 0) gain(b, peak / m); return b; };
const fade = (b, ms = 4) => { const n = Math.min(b.length >> 1, Math.round((ms / 1000) * SR)); for (let i = 0; i < n; i++) { const g = i / n; b[i] *= g; b[b.length - 1 - i] *= g; } return b; };
const mix = (dst, src, at = 0, g = 1) => { const o = Math.round(at * SR); for (let i = 0; i < src.length; i++) { const j = o + i; if (j >= 0 && j < dst.length) dst[j] += src[i] * g; } return dst; };
const exp = (t, d) => Math.exp((-t * 6.9) / d); // 60 dB fall in d seconds

// a small Schroeder reverb for room/spring air
function reverb(b, wet = 0.25, size = 1) {
  const taps = [0.0297, 0.0371, 0.0411, 0.0437].map((t) => Math.round(t * size * SR));
  const lines = taps.map((n) => ({ d: new Float32Array(n), i: 0, lp: 0 }));
  const out = new Float32Array(b.length);
  for (let i = 0; i < b.length; i++) {
    let s = 0;
    for (const l of lines) { const y = l.d[l.i]; l.lp += 0.45 * (y - l.lp); s += l.lp; l.d[l.i] = b[i] * 0.5 + l.lp * 0.82; l.i = (l.i + 1) % l.d.length; }
    out[i] = s * 0.25;
  }
  let ap = [0.005, 0.0017].map((t) => ({ d: new Float32Array(Math.round(t * SR)), i: 0 }));
  for (const a of ap) for (let i = 0; i < out.length; i++) { const y = a.d[a.i]; const x = out[i] + y * 0.6; a.d[a.i] = x; a.i = (a.i + 1) % a.d.length; out[i] = y - x * 0.6; }
  const r = new Float32Array(b.length);
  for (let i = 0; i < b.length; i++) r[i] = b[i] * (1 - wet * 0.5) + out[i] * wet * 2.2;
  return r;
}

// ---- voices; each returns a Float32Array ----
const V = {};
V.kick = (f0 = 120, f1 = 45, decay = 0.35, click = 0.4, drive = 1.6) => {
  const b = buf(decay + 0.05); let ph = 0;
  for (let i = 0; i < b.length; i++) {
    const t = i / SR, f = f1 + (f0 - f1) * Math.exp(-t * 38);
    ph += (TAU * f) / SR;
    b[i] = Math.sin(ph) * exp(t, decay) + click * noise() * Math.exp(-t * 900);
  }
  return fade(norm(sat(b, drive)), 2);
};
V.sub808 = (m = 36, decay = 1.1) => {
  const b = buf(decay + 0.05); let ph = 0; const f1 = mtof(m);
  for (let i = 0; i < b.length; i++) {
    const t = i / SR, f = f1 * (1 + 2.2 * Math.exp(-t * 55));
    ph += (TAU * f) / SR;
    b[i] = Math.sin(ph) * (t < 0.003 ? t / 0.003 : 1) * exp(t, decay);
  }
  return fade(norm(sat(b, 1.4)), 3);
};
V.snare = (tone = 190, noiseAmt = 0.8, decay = 0.22, snap = 0.5, hp = 1500) => {
  const b = buf(decay + 0.08), n = buf(decay + 0.08); let ph = 0;
  for (let i = 0; i < n.length; i++) n[i] = noise();
  filt(n, "hp", hp, 0.7);
  for (let i = 0; i < b.length; i++) {
    const t = i / SR; ph += (TAU * (tone + 60 * Math.exp(-t * 60))) / SR;
    b[i] = Math.sin(ph) * 0.8 * exp(t, 0.12) + n[i] * noiseAmt * exp(t, decay) + snap * noise() * Math.exp(-t * 700);
  }
  return fade(norm(sat(b, 1.3)), 2);
};
V.clap = (decay = 0.28) => {
  const b = buf(decay + 0.1), n = buf(decay + 0.1);
  for (let i = 0; i < n.length; i++) n[i] = noise();
  filt(n, "bp", 1500, 1.4);
  const bursts = [0, 0.011, 0.023, 0.036];
  for (let i = 0; i < b.length; i++) {
    const t = i / SR; let e = 0;
    for (const o of bursts) if (t >= o) e += Math.exp(-(t - o) * 260) * (o === bursts[3] ? 1 : 0.7);
    e += Math.exp(-(t - 0.036) * 14) * 0.35 * (t > 0.036 ? 1 : 0);
    b[i] = n[i] * e;
  }
  return fade(norm(reverb(b, 0.08)), 2);
};
V.hat = (decay = 0.06, bright = 7000) => {
  const b = buf(decay + 0.02), fr = [205, 304, 369, 522, 540, 800].map((f) => f * 2.6);
  for (let i = 0; i < b.length; i++) { const t = i / SR; let s = 0; for (const f of fr) s += Math.sign(Math.sin(TAU * f * t)); b[i] = s * exp(t, decay) * 0.2 + noise() * exp(t, decay) * 0.35; }
  filt(b, "hp", bright * 0.7, 0.8); filt(b, "bp", bright, 0.55);
  return fade(norm(b), 1);
};
V.ohat = (decay = 0.45) => V.hat(decay, 6500);
V.rim = () => { const b = buf(0.08); for (let i = 0; i < b.length; i++) { const t = i / SR; b[i] = (Math.sin(TAU * 1700 * t) * 0.6 + Math.sin(TAU * 480 * t) * 0.7) * exp(t, 0.05) + noise() * 0.3 * Math.exp(-t * 800); } return fade(norm(sat(b, 1.8)), 1); };
V.tom = (f = 110, decay = 0.4) => { const b = buf(decay + 0.05); let ph = 0; for (let i = 0; i < b.length; i++) { const t = i / SR; ph += (TAU * f * (1 + 0.5 * Math.exp(-t * 20))) / SR; b[i] = Math.sin(ph) * exp(t, decay) + noise() * 0.1 * Math.exp(-t * 300); } return fade(norm(sat(b, 1.3)), 2); };
V.shaker = (decay = 0.12) => { const b = buf(decay + 0.05); for (let i = 0; i < b.length; i++) { const t = i / SR; b[i] = noise() * Math.sin((Math.PI * Math.min(1, t / (decay * 0.5)))) * exp(t, decay + 0.05); } filt(b, "bp", 7500, 0.8); return fade(norm(b), 2); };
V.conga = (f = 330, decay = 0.28) => { const b = buf(decay + 0.05); let ph = 0; for (let i = 0; i < b.length; i++) { const t = i / SR; ph += (TAU * f * (1 + 0.12 * Math.exp(-t * 40))) / SR; b[i] = (Math.sin(ph) + 0.35 * Math.sin(ph * 2.3)) * exp(t, decay) + noise() * 0.15 * Math.exp(-t * 500); } return fade(norm(b), 1); };
V.cymbal = (decay = 1.6) => { const b = buf(decay), fr = [263, 341, 410, 578, 693, 931, 1130, 1480].map((f) => f * 3.1); for (let i = 0; i < b.length; i++) { const t = i / SR; let s = 0; for (const f of fr) s += Math.sign(Math.sin(TAU * f * t + f)); b[i] = s * 0.09 * exp(t, decay) + noise() * 0.5 * exp(t, decay * 0.7); } filt(b, "hp", 4500, 0.7); return fade(norm(b), 3); };

// plucked string / Karplus-Strong with damping and optional brightness filter
V.pluck = (f, dur, bright = 0.5, damp = 0.996) => {
  const b = buf(dur), n = Math.max(2, Math.round(SR / f)), d = new Float32Array(n); let lp = 0;
  for (let i = 0; i < n; i++) d[i] = noise() * (0.4 + bright * 0.6);
  let k = 0;
  for (let i = 0; i < b.length; i++) { const y = d[k]; lp += (0.2 + 0.6 * bright) * (y - lp); d[k] = lp * damp; b[i] = y; k = (k + 1) % n; }
  return fade(b, 2);
};
V.rhodes = (m, dur = 1.5, trem = 5) => { const f = mtof(m), b = buf(dur); for (let i = 0; i < b.length; i++) { const t = i / SR, idx = 2.2 * Math.exp(-t * 4) + 0.35, mod = Math.sin(TAU * f * t * 1) * idx; const bark = Math.sin(TAU * f * 14 * t) * 0.05 * Math.exp(-t * 40); b[i] = (Math.sin(TAU * f * t + mod) * exp(t, dur) * (1 + 0.18 * Math.sin(TAU * trem * t)) + bark) * (t < 0.004 ? t / 0.004 : 1); } return fade(sat(b, 1.2), 4); };
V.vibes = (m, dur = 2.2) => { const f = mtof(m), b = buf(dur); for (let i = 0; i < b.length; i++) { const t = i / SR; b[i] = (Math.sin(TAU * f * t) * exp(t, dur) + Math.sin(TAU * f * 3.99 * t) * 0.25 * exp(t, dur * 0.25) + Math.sin(TAU * f * 10.1 * t) * 0.07 * exp(t, 0.12)) * (1 + 0.25 * Math.sin(TAU * 5.2 * t)); } return fade(b, 3); };
V.organ = (m, dur = 1, leslie = 6.2) => { const f = mtof(m), b = buf(dur), dw = [1, 1, 0.8, 0.55, 0.4, 0.3, 0.2, 0.15, 0.1], hr = [0.5, 1, 1.5, 2, 3, 4, 5, 6, 8]; for (let i = 0; i < b.length; i++) { const t = i / SR; let s = 0; for (let h = 0; h < hr.length; h++) s += Math.sin(TAU * f * hr[h] * t + 0.4 * Math.sin(TAU * leslie * t) * 0.15) * dw[h] * (h < 3 ? 1 : 0.7); const env = Math.min(1, t / 0.008) * Math.min(1, (dur - t) / 0.05); b[i] = (s * 0.18 + noise() * 0.04 * Math.exp(-t * 60)) * env; } return sat(b, 1.5); };
V.saw = (f, t, ph0 = 0) => { const x = (f * t + ph0) % 1; return 2 * x - 1; };
V.strings = (m, dur = 2) => { const f = mtof(m), b = buf(dur), det = [0.996, 1, 1.004, 1.0075]; for (let i = 0; i < b.length; i++) { const t = i / SR; let s = 0; for (const d of det) s += V.saw(f * d * (1 + 0.003 * Math.sin(TAU * 5.1 * t)), t); b[i] = s * 0.25 * Math.min(1, t / 0.18) * Math.min(1, (dur - t) / 0.4); } return fade(filt(filt(b, "lp", 2400, 0.6), "hp", 140, 0.7), 5); };
V.pizz = (m, dur = 0.6) => fade(filt(V.pluck(mtof(m), dur, 0.75, 0.985), "lp", 3200, 0.7), 2);
V.flute = (m, dur = 1.2) => { const f = mtof(m), b = buf(dur); for (let i = 0; i < b.length; i++) { const t = i / SR, vib = 1 + 0.006 * Math.sin(TAU * 5.4 * t) * Math.min(1, t / 0.4); b[i] = (Math.sin(TAU * f * vib * t) + 0.12 * Math.sin(TAU * f * 2 * t) + 0.18 * noise() * Math.exp(-t * 3)) * Math.min(1, t / 0.07) * Math.min(1, (dur - t) / 0.12); } return fade(filt(b, "lp", 4800, 0.7), 5); };
V.whistle = (m, dur = 1.2, glideFrom = 0) => { const f = mtof(m), b = buf(dur); let ph = 0; for (let i = 0; i < b.length; i++) { const t = i / SR, fr = (glideFrom ? mtof(glideFrom) + (f - mtof(glideFrom)) * (1 - Math.exp(-t * 14)) : f) * (1 + 0.012 * Math.sin(TAU * 5.7 * t) * Math.min(1, t / 0.35)); ph += (TAU * fr) / SR; b[i] = (Math.sin(ph) + 0.05 * Math.sin(ph * 2)) * Math.min(1, t / 0.05) * Math.min(1, (dur - t) / 0.18) + 0.05 * noise(); } return fade(filt(b, "bp", f * 1.05, 4), 5); };
V.choir = (m, dur = 3, vowel = "ah") => { const f = mtof(m), b = buf(dur), F = { ah: [800, 1150, 2900], oh: [450, 800, 2830], oo: [325, 700, 2530] }[vowel]; const src = buf(dur); for (let i = 0; i < src.length; i++) { const t = i / SR; let s = 0; for (const d of [0.994, 1, 1.006]) s += V.saw(f * d * (1 + 0.004 * Math.sin(TAU * 5 * t)), t); src[i] = s * 0.3; } const parts = F.map((fc, k) => filt(Float32Array.from(src), "bp", fc, 6 + k)); for (let i = 0; i < b.length; i++) { const t = i / SR; b[i] = (parts[0][i] * 1 + parts[1][i] * 0.7 + parts[2][i] * 0.35) * Math.min(1, t / 0.35) * Math.min(1, (dur - t) / 0.6); } return fade(reverb(b, 0.3, 1.4), 8);};
V.accordion = (m, dur = 1) => { const f = mtof(m), b = buf(dur); for (let i = 0; i < b.length; i++) { const t = i / SR; let s = 0; for (const d of [0.997, 1.003, 2.003]) s += Math.sign(Math.sin(TAU * f * d * t)) * (d > 2 ? 0.4 : 0.6); b[i] = s * 0.3 * Math.min(1, t / 0.04) * Math.min(1, (dur - t) / 0.06) * (1 + 0.1 * Math.sin(TAU * 6 * t)); } return fade(filt(filt(b, "bp", 1800, 0.5), "lp", 4000, 0.7), 4); };
V.harpsi = (m, dur = 0.9) => fade(sat(filt(V.pluck(mtof(m), dur, 1, 0.992), "hp", 300, 0.7), 1.8), 2);
V.twang = (m, dur = 1.6) => { const b = reverb(sat(V.pluck(mtof(m), dur, 0.8, 0.9985), 1.6), 0.35, 1.2); return fade(filt(b, "hp", 120, 0.7), 4); };
V.fuzz = (m, dur = 0.6) => fade(sat(filt(V.pluck(mtof(m), dur, 0.9, 0.9985), "lp", 3000, 0.7), 9), 3);
V.bass = (m, dur = 0.7) => fade(filt(sat(V.pluck(mtof(m), dur, 0.35, 0.9975), 2), "lp", 900, 0.7), 3);
V.upright = (m, dur = 0.8) => { const b = V.pluck(mtof(m), dur, 0.25, 0.997); const t = buf(dur); for (let i = 0; i < t.length; i++) t[i] = Math.sin(TAU * mtof(m) * i / SR) * exp(i / SR, 0.5) * 0.5; mix(b, t, 0, 1); filt(b, "lp", 1100, 0.7); for (let i = 0; i < Math.min(b.length, 400); i++) b[i] += noise() * 0.2 * Math.exp(-i / 60); return fade(b, 3); };
V.clav = (m, dur = 0.3) => fade(filt(sat(V.pluck(mtof(m), dur, 1, 0.97), 2.5), "bp", 2400, 0.9), 1);
V.brass = (m, dur = 0.5) => { const f = mtof(m), b = buf(dur); for (let i = 0; i < b.length; i++) { const t = i / SR; let s = 0; for (const d of [0.996, 1.004]) s += V.saw(f * d, t); b[i] = s * 0.4 * Math.min(1, t / 0.03) * Math.min(1, (dur - t) / 0.08) * (0.7 + 0.5 * Math.exp(-t * 12)); } const lpf = biquad("lp", 900, 1.2); const hf = biquad("lp", 2600, 0.8); for (let i = 0; i < b.length; i++) { const w = Math.exp(-i / SR * 10); b[i] = lpf(b[i]) * (1 - w) * 0.6 + hf(b[i]) * w * 1.4 + lpf(b[i]) * 0.6 * w; } return fade(sat(b, 1.4), 3); };
V.crackle = (dur, density = 18, level = 0.5) => { const b = buf(dur); for (let i = 0; i < b.length; i++) { if (R() < density / SR) { const a = (R() ** 3) * level, len = 8 + Math.floor(R() * 60); for (let k = 0; k < len && i + k < b.length; k++) b[i + k] += a * (R() * 2 - 1) * Math.exp(-k / (len / 4)); } b[i] += noise() * 0.004; } return filt(b, "hp", 900, 0.7); };
V.hiss = (dur) => { const b = buf(dur); for (let i = 0; i < b.length; i++) b[i] = noise() * 0.3; return fade(filt(filt(b, "hp", 2500, 0.7), "lp", 9000, 0.7), 20); };
V.riser = (dur = 3) => { const b = buf(dur); for (let i = 0; i < b.length; i++) b[i] = noise(); const n = b.length; const fn = (t) => 200 + 7000 * Math.pow(t / dur, 2.4); let lp = 0, hp = 0; for (let i = 0; i < n; i++) { const t = i / SR, a = Math.min(0.99, (TAU * fn(t)) / SR); lp += a * (b[i] - lp); b[i] = lp * (t / dur); } return fade(norm(b), 30); };
V.vinylStop = (dur = 1.4) => { const src = V.rhodes(57, 2.2); const b = buf(dur); let pos = 0; for (let i = 0; i < b.length; i++) { const t = i / SR, rate = Math.max(0, 1 - Math.pow(t / dur, 1.5)); pos += rate; const k = Math.floor(pos); if (k + 1 >= src.length) break; const fr = pos - k; b[i] = src[k] * (1 - fr) + src[k + 1] * fr; } return fade(b, 4); };

// ---- sequencing helpers ----
const beat = (bpm) => 60 / bpm;
function lofi(b, { crackle = 0.5, lp = 9000, bits = 0, wobble = 0 } = {}) {
  filt(b, "lp", lp, 0.7);
  if (bits) { const q = Math.pow(2, bits - 1); for (let i = 0; i < b.length; i++) b[i] = Math.round(b[i] * q) / q; }
  if (wobble) { const src = Float32Array.from(b); for (let i = 0; i < b.length; i++) { const d = wobble * SR * 0.003 * Math.sin(TAU * 0.6 * i / SR) + wobble * SR * 0.0012 * Math.sin(TAU * 3.1 * i / SR); const p = i + d, k = Math.floor(p), f = p - k; b[i] = k >= 0 && k + 1 < src.length ? src[k] * (1 - f) + src[k + 1] * f : 0; } }
  if (crackle) mix(b, V.crackle(b.length / SR, 14, 0.18 * crackle), 0, 1);
  return b;
}
const out = [];
// every sample is DC-blocked and peak-normalised on the way out, so nothing clicks on a loop point or pops a pad
const save = (folder, name, data, bpm) => {
  const d = Float32Array.from(data); filt(d, "hp", 20, 0.7);
  out.push({ folder, name: bpm ? `${name} ${bpm} BPM` : name, data: norm(d, folder === "Textures" ? 0.7 : 0.9) });
};

// ====== 1. drum one-shots ======
R = rng(11);
const kicks = [
  ["Kick Boom", V.kick(110, 48, 0.42, 0.25, 1.8)], ["Kick Dusty", lofi(V.kick(95, 50, 0.3, 0.15, 1.4), { lp: 5500, bits: 11, crackle: 0 })],
  ["Kick Punch", V.kick(150, 55, 0.22, 0.6, 2.4)], ["Kick Thump", V.kick(85, 42, 0.5, 0.1, 1.3)], ["Kick Tight", V.kick(130, 58, 0.16, 0.5, 2.2)],
  ["Kick Vinyl", lofi(V.kick(100, 46, 0.34, 0.2, 1.6), { lp: 7000, bits: 12, crackle: 0.2 })], ["Kick Sub", V.sub808(33, 1.4)], ["Kick 808 Short", V.sub808(38, 0.5)],
];
kicks.forEach(([n, d]) => save("Drum Shots", n, d));
R = rng(12);
[["Snare Crack", V.snare(200, 0.85, 0.2, 0.6, 1800)], ["Snare Fat", V.snare(170, 0.7, 0.3, 0.4, 1200)], ["Snare Dusty", lofi(V.snare(185, 0.8, 0.22, 0.4, 1400), { lp: 6000, bits: 11, crackle: 0 })],
 ["Snare Tight", V.snare(220, 0.7, 0.12, 0.7, 2200)], ["Snare Rimshot", V.snare(250, 0.55, 0.14, 1, 2500)], ["Snare Boom Bap", V.snare(175, 0.9, 0.26, 0.5, 1500)],
 ["Snare Gated", V.snare(190, 0.8, 0.1, 0.5, 1700)], ["Snare Vinyl", lofi(V.snare(195, 0.75, 0.24, 0.45, 1600), { lp: 7000, bits: 12, crackle: 0.3 })]].forEach(([n, d]) => save("Drum Shots", n, d));
[["Clap Classic", V.clap(0.28)], ["Clap Tight", V.clap(0.15)], ["Clap Room", reverb(V.clap(0.3), 0.3, 1.6)]].forEach(([n, d]) => save("Drum Shots", n, d));
[["Hat Closed Crisp", V.hat(0.05, 8200)], ["Hat Closed Tight", V.hat(0.035, 9000)], ["Hat Closed Dusty", lofi(V.hat(0.06, 6500), { lp: 6000, crackle: 0 })], ["Hat Closed Loose", V.hat(0.09, 7000)], ["Hat Pedal", V.hat(0.12, 5500)],
 ["Hat Open Long", V.ohat(0.55)], ["Hat Open Short", V.ohat(0.28)], ["Hat Open Dusty", lofi(V.ohat(0.4), { lp: 6500, crackle: 0 })]].forEach(([n, d]) => save("Drum Shots", n, d));
[["Rim Click", V.rim()], ["Rim Wood", filt(V.rim(), "lp", 3000, 0.7)]].forEach(([n, d]) => save("Drum Shots", n, d));
[["Tom Low", V.tom(78, 0.5)], ["Tom Mid", V.tom(112, 0.4)], ["Tom High", V.tom(160, 0.32)]].forEach(([n, d]) => save("Drum Shots", n, d));
[["Shaker Short", V.shaker(0.09)], ["Shaker Long", V.shaker(0.22)]].forEach(([n, d]) => save("Drum Shots", n, d));
[["Conga Low", V.conga(210, 0.34)], ["Conga High", V.conga(330, 0.26)], ["Bongo", V.conga(430, 0.18)]].forEach(([n, d]) => save("Drum Shots", n, d));
[["Cymbal Crash", V.cymbal(2.2)], ["Cymbal Ride", V.cymbal(1.2)]].forEach(([n, d]) => save("Drum Shots", n, d));

// ====== 2. hip-hop break loops (4 beats x 2 bars, swung, dusty) ======
function drumLoop(bpm, swing, pat, kit, bars = 2, seed = 1) {
  R = rng(seed); const sp = beat(bpm) / 4, total = sp * 16 * bars, b = buf(total + 0.4);
  for (let bar = 0; bar < bars; bar++) for (let s = 0; s < 16; s++) {
    const t = (bar * 16 + s) * sp + (s % 2 ? swing * sp : 0); const v = pat(bar, s);
    for (const [inst, vel] of v) { const shot = kit[inst]; if (shot) mix(b, shot, t + (R() - 0.5) * 0.004, vel * (0.9 + R() * 0.15)); }
  }
  const outb = new Float32Array(Math.round(total * SR)); for (let i = 0; i < outb.length; i++) outb[i] = b[i] + (i < b.length - outb.length ? 0 : 0);
  // wrap the tail so the loop closes without a click
  for (let i = outb.length; i < b.length; i++) outb[i - outb.length] += b[i];
  return outb;
}
const kitDusty = { k: kicks[1][1], k2: kicks[5][1], s: V.snare(185, 0.8, 0.22, 0.4, 1400), g: gain(V.snare(185, 0.5, 0.08, 0.1, 2000), 0.4), h: V.hat(0.05, 7000), oh: V.ohat(0.3), c: V.clap(0.2) };
R = rng(20); kitDusty.s = lofi(kitDusty.s, { lp: 6500, crackle: 0, bits: 12 }); kitDusty.h = lofi(kitDusty.h, { lp: 8000, crackle: 0 });
const kitPunch = { k: kicks[2][1], k2: kicks[4][1], s: V.snare(205, 0.85, 0.2, 0.6, 1800), g: gain(V.snare(205, 0.4, 0.07, 0.2, 2200), 0.35), h: V.hat(0.04, 8200), oh: V.ohat(0.35), c: V.clap(0.25) };
const kitBoom = { k: kicks[0][1], k2: kicks[3][1], s: V.snare(170, 0.7, 0.3, 0.4, 1200), g: gain(V.snare(170, 0.4, 0.09, 0.1, 1800), 0.4), h: V.hat(0.07, 6500), oh: V.ohat(0.4), c: V.clap(0.3) };
const pats = {
  classic: (bar, s) => { const o = []; if ([0, 10].includes(s) || (bar % 2 && s === 7)) o.push(["k", 1]); if (s === 4 || s === 12) o.push(["s", 1]); if (s % 2 === 0) o.push(["h", s % 4 === 0 ? 0.8 : 0.5]); if (s === 14 && bar % 2) o.push(["oh", 0.6]); if (s === 15) o.push(["g", 0.5]); return o; },
  bounce: (bar, s) => { const o = []; if ([0, 3, 8, 11].includes(s)) o.push(["k", 1]); if (s === 4 || s === 12) o.push(["s", 1]); if (s % 2 === 0) o.push(["h", 0.6]); if (s === 6 || s === 14) o.push(["oh", 0.45]); if (s === 9) o.push(["g", 0.4]); return o; },
  lazy: (bar, s) => { const o = []; if (s === 0 || (s === 9 && bar % 2) || s === 10) o.push(["k2", 1]); if (s === 4 || s === 12) o.push(["s", 0.95]); if (s === 12) o.push(["c", 0.5]); if (s % 2 === 0) o.push(["h", 0.55]); if (s === 15 && bar % 2) o.push(["g", 0.5]); return o; },
  triplet: (bar, s) => { const o = []; if ([0, 6, 8].includes(s)) o.push(["k", 1]); if (s === 4 || s === 12) o.push(["s", 1]); o.push(["h", s % 4 === 0 ? 0.7 : s % 2 ? 0.3 : 0.5]); if (s === 15) o.push(["oh", 0.5]); return o; },
  half: (bar, s) => { const o = []; if (s === 0 || s === 7 || (bar % 2 && s === 11)) o.push(["k", 1]); if (s === 8) o.push(["s", 1]); if (s % 2 === 0) o.push(["h", 0.5]); if (s === 12) o.push(["g", 0.5]); if (s === 15) o.push(["oh", 0.5]); return o; },
};
[[84, 0.28, "classic", kitDusty, "Boom Bap Dusty A"], [88, 0.22, "bounce", kitPunch, "Boom Bap Punch"], [90, 0.3, "classic", kitBoom, "Boom Bap Heavy"], [92, 0.25, "lazy", kitDusty, "Lazy Pocket"],
 [86, 0.32, "triplet", kitDusty, "Swung Shuffle"], [94, 0.2, "bounce", kitBoom, "NY Bounce"], [82, 0.3, "half", kitDusty, "Half Time Haze"], [96, 0.18, "classic", kitPunch, "Golden Era Break"],
 [89, 0.26, "lazy", kitBoom, "Rainy Day Beat"], [91, 0.24, "half", kitPunch, "Late Night Knock"]].forEach(([bpm, sw, p, kit, name], idx) => {
  let b = drumLoop(bpm, sw, pats[p], kit, 2, 30 + idx); b = lofi(b, { lp: idx % 2 ? 9500 : 7500, bits: idx % 3 === 0 ? 12 : 0, crackle: 0.5 }); save("Hip Hop Loops", name, fade(norm(sat(b, 1.3)), 6), bpm);
});

// ====== 3. Italian cinema library loops ======
// A tiny score language: [startBeat, midi, beats, voiceName, velocity]
function score(bpm, bars, bpb, notes, voices, { wet = 0.18, crackle = 0.6, lp = 11000, wobble = 0.5, seed = 5 } = {}) {
  R = rng(seed); const total = beat(bpm) * bars * bpb, b = buf(total + 2.5);
  for (const [st, m, len, vn, vel = 0.8] of notes) mix(b, voices[vn](m, Math.max(0.12, len * beat(bpm) * 1.05)), st * beat(bpm), vel);
  const o = new Float32Array(Math.round(total * SR)); for (let i = 0; i < o.length; i++) o[i] = b[i]; for (let i = o.length; i < b.length; i++) o[i - o.length] += b[i];
  return fade(norm(lofi(reverb(o, wet, 1.2), { crackle, lp, wobble, bits: 0 }), 0.88), 8);
}
const dr = (bpm, bars, bpb, pat, kit, seed) => drumLoop(bpm, 0.1, (bar, s) => pat(bar, s), kit, bars, seed);
// chord helper: minor / major triads and seventh stacks
const ch = (root, kind) => ({ m: [0, 3, 7], M: [0, 4, 7], m7: [0, 3, 7, 10], M7: [0, 4, 7, 11], d: [0, 3, 6], 7: [0, 4, 7, 10] }[kind].map((i) => root + i));
const V2 = { rhodes: (m, d) => V.rhodes(m, d), organ: (m, d) => V.organ(m, d), vibes: (m, d) => V.vibes(m, Math.min(2.5, d + 1)), twang: (m, d) => V.twang(m, Math.min(2.2, d + 0.6)), whistle: (m, d) => V.whistle(m, d, m - 2), upright: (m, d) => V.upright(m, d), fuzz: (m, d) => V.fuzz(m, d), pizz: (m, d) => V.pizz(m, d), harpsi: (m, d) => V.harpsi(m, d), strings: (m, d) => V.strings(m, d), flute: (m, d) => V.flute(m, d), accordion: (m, d) => V.accordion(m, d), clav: (m, d) => V.clav(m, d), brass: (m, d) => V.brass(m, d), choir: (m, d) => V.choir(m, d, "ah"), choirOh: (m, d) => V.choir(m, d, "oh"), bass: (m, d) => V.bass(m, d) };
const mix2 = (...bs) => { const n = Math.max(...bs.map((b) => b.length)), o = new Float32Array(n); for (const b of bs) for (let i = 0; i < b.length; i++) o[i] += b[i]; return o; };
const walk = (bpm, bars, roots) => { const n = []; roots.forEach((r, i) => { [0, 4, 7, 5].forEach((iv, k) => n.push([i * 4 + k, r + [0, 7, 10, 5][k] - 0, 1, "upright", 0.9])); }); return n; };

const cinema = [];
// 1 whistle theme in D minor, 6/8 feel (3 beats/bar compound)
{ const bpm = 108, notes = []; const mel = [[0, 74, 1.5], [1.5, 73, 0.5], [2, 74, 1], [3, 77, 2], [5, 76, 1], [6, 74, 1.5], [7.5, 72, 0.5], [8, 69, 2], [10, 70, 1], [11, 72, 1], [12, 74, 3]]; mel.forEach(([s, m, l]) => notes.push([s, m, l, "whistle", 0.8]));
  [0, 4, 8, 12].forEach((s, i) => { const r = [50, 46, 43, 45][i]; notes.push([s, r - 12, 3.8, "upright", 0.9]); ch(r + 12, i % 2 ? "M" : "m").forEach((m) => notes.push([s, m, 3.8, "twang", 0.35])); });
  cinema.push(["Il Fischio", bpm, "Dm", score(bpm, 4, 4, notes, V2, { wet: 0.28, seed: 41 })]); }
// 2 vibraphone arpeggio, A minor
{ const bpm = 96, notes = []; const prog = [[57, "m7"], [53, "M7"], [55, "7"], [52, "m7"]]; prog.forEach(([r, k], i) => ch(r + 12, k).forEach((m, j) => { for (let rep = 0; rep < 2; rep++) notes.push([i * 4 + rep * 2 + j * 0.5, m + (rep ? 12 : 0), 0.5, "vibes", 0.7]); notes.push([i * 4, r - 12, 3.5, "upright", 0.8]); }));
  cinema.push(["Notte a Roma", bpm, "Am", score(bpm, 4, 4, notes, V2, { wet: 0.3, seed: 42 })]); }
// 3 organ vamp, 6/8 waltz-ish in G minor
{ const bpm = 100, notes = []; [[55, "m"], [58, "M"], [60, "m"], [55, "m"]].forEach(([r, k], i) => { for (let s = 0; s < 6; s++) ch(r, k).forEach((m) => notes.push([i * 6 + s, m, 0.9, "organ", s % 3 === 0 ? 0.8 : 0.5])); notes.push([i * 6, r - 24, 5.5, "upright", 0.8]); });
  cinema.push(["Messa Domenicale", bpm, "Gm", score(bpm, 4, 6, notes, V2, { wet: 0.32, seed: 43 })]); }
// 4 funk heist: clav + fuzz bass + drums (E minor)
{ const bpm = 112, notes = []; const riff = [0, 3, 5, 7, 5, 3, 0, -2]; for (let bar = 0; bar < 4; bar++) riff.forEach((iv, i) => { notes.push([bar * 4 + i * 0.5, 40 + iv, 0.5, "fuzz", 0.85]); if (i % 2 === 0) notes.push([bar * 4 + i * 0.5, 64 + (bar % 2 ? 3 : 0), 0.25, "clav", 0.55]); });
  const main = score(bpm, 4, 4, notes, V2, { wet: 0.12, crackle: 0.4, seed: 44 }); const drums = drumLoop(bpm, 0.05, pats.bounce, kitPunch, 4 / 2, 44);
  const d4 = new Float32Array(main.length); for (let i = 0; i < d4.length; i++) d4[i] = drums[i % drums.length];
  cinema.push(["Il Colpo", bpm, "Em", fade(norm(mix2(main, gain(d4, 0.8)), 0.88), 8)]); }
// 5 bossa nylon + flute (D minor 7)
{ const bpm = 104, notes = []; [[50, "m7"], [55, "7"], [48, "M7"], [53, "M7"]].forEach(([r, k], i) => { const c = ch(r + 12, k); [0, 1.5, 2, 3.5].forEach((o, j) => c.slice(1).forEach((m) => notes.push([i * 4 + o, m, 0.7, "pizz", 0.5]))); notes.push([i * 4, r - 12, 1.4, "upright", 0.85], [i * 4 + 2, r - 5, 1.4, "upright", 0.8]); notes.push([i * 4 + 1, c[2] + 12, 1.8, "flute", 0.6]); });
  cinema.push(["Dolce Pomeriggio", bpm, "Dm7", score(bpm, 4, 4, notes, V2, { wet: 0.22, seed: 45 })]); }
// 6 strings pizzicato + harpsichord chase (C minor, fast)
{ const bpm = 132, notes = []; const line = [0, 3, 7, 3, 10, 7, 3, 7]; for (let bar = 0; bar < 4; bar++) line.forEach((iv, i) => { notes.push([bar * 4 + i * 0.5, 60 + iv + (bar % 2 ? 5 : 0), 0.5, "harpsi", 0.7]); notes.push([bar * 4 + i * 0.5, 36 + iv + (bar % 2 ? 5 : 0) - 12 * 0, 0.5, "pizz", 0.6]); });
  cinema.push(["L'Inseguimento", bpm, "Cm", score(bpm, 4, 4, notes, V2, { wet: 0.2, seed: 46 })]); }
// 7 choir pad lament (B minor)
{ const bpm = 70, notes = []; [[59, "m"], [55, "M"], [52, "m7"], [54, "7"]].forEach(([r, k], i) => ch(r, k).forEach((m, j) => notes.push([i * 4, m + (j === 0 ? 12 : 0), 4, j % 2 ? "choirOh" : "choir", 0.6]))); notes.push([0, 47, 16, "strings", 0.35]);
  cinema.push(["Coro Lontano", bpm, "Bm", score(bpm, 4, 4, notes, V2, { wet: 0.4, seed: 47 })]); }
// 8 accordion waltz (F major, 3/4)
{ const bpm = 118, notes = []; [[53, "M"], [50, "m"], [46, "M"], [48, "7"]].forEach(([r, k], i) => { notes.push([i * 3, r - 12, 0.9, "bass", 0.85]); [1, 2].forEach((b) => ch(r, k).forEach((m) => notes.push([i * 3 + b, m, 0.8, "accordion", 0.45]))); });
  [[0, 72, 1], [1, 74, 1], [2, 76, 1], [3, 77, 1.5], [4.5, 76, 0.5], [5, 74, 1], [6, 72, 3], [9, 74, 2], [11, 72, 1]].forEach(([s, m, l]) => notes.push([s, m, l, "accordion", 0.7]));
  cinema.push(["Valzer del Porto", bpm, "F", score(bpm, 4, 3, notes, V2, { wet: 0.2, seed: 48 })]); }
// 9 tremolo twang ride (A minor, slow)
{ const bpm = 84, notes = []; [[57, "m"], [53, "M"], [55, "M"], [52, "m"]].forEach(([r, k], i) => ch(r, k).concat([r + 12]).forEach((m, j) => notes.push([i * 4 + j * 0.5, m + 12, 3.5 - j * 0.5, "twang", 0.7]))); notes.push([0, 45, 15, "strings", 0.3]);
  cinema.push(["Cavalcata", bpm, "Am", score(bpm, 4, 4, notes, V2, { wet: 0.4, seed: 49 })]); }
// 10 walking bass + brass stabs (F minor)
{ const bpm = 120, notes = []; walk(bpm, 4, [41, 46, 43, 41]).forEach((n) => notes.push(n)); [3, 7, 11, 14.5].forEach((s) => ch(65, s % 8 < 4 ? "m7" : "7").forEach((m) => notes.push([s, m, 0.4, "brass", 0.7])));
  const main = score(bpm, 4, 4, notes, V2, { wet: 0.2, seed: 50 }); const dm = drumLoop(bpm, 0.2, pats.classic, kitDusty, 2, 50); const d4 = new Float32Array(main.length); for (let i = 0; i < d4.length; i++) d4[i] = dm[i % dm.length];
  cinema.push(["Passo Felpato", bpm, "Fm", fade(norm(mix2(main, gain(d4, 0.7)), 0.88), 8)]); }
// 11 rhodes lounge (Eb major 7)
{ const bpm = 90, notes = []; [[51, "M7"], [48, "m7"], [53, "M7"], [55, "7"]].forEach(([r, k], i) => { ch(r + 12, k).forEach((m, j) => notes.push([i * 4 + (j % 2) * 0.02, m, 3.8, "rhodes", 0.5])); notes.push([i * 4, r - 12, 3.6, "bass", 0.8]); notes.push([i * 4 + 2.5, ch(r + 24, k)[2], 1, "rhodes", 0.6]); });
  cinema.push(["Salotto Blu", bpm, "EbM7", score(bpm, 4, 4, notes, V2, { wet: 0.3, seed: 51 })]); }
// 12 flute pastorale (G major)
{ const bpm = 76, notes = []; [[0, 79, 2], [2, 83, 1], [3, 81, 1], [4, 79, 2], [6, 76, 2], [8, 74, 3], [11, 76, 1], [12, 79, 4]].forEach(([s, m, l]) => notes.push([s, m, l, "flute", 0.7])); [[55, "M"], [52, "m"], [50, "M"], [55, "M"]].forEach(([r, k], i) => ch(r, k).forEach((m) => notes.push([i * 4, m, 3.8, "strings", 0.3])));
  cinema.push(["Pastorale", bpm, "G", score(bpm, 4, 4, notes, V2, { wet: 0.4, seed: 52 })]); }
// 13 brass fanfare stabs (Bb)
{ const bpm = 124, notes = []; [[0, 0.5], [1, 0.5], [1.5, 1], [3, 0.5], [4, 0.5], [5, 0.5], [5.5, 1], [7, 0.5], [8, 1], [10, 0.5], [12, 2], [14, 0.5], [15, 0.5]].forEach(([s, l], i) => ch(58 + 12 + (i % 3 === 0 ? 5 : 0), i % 2 ? "M" : "7").forEach((m) => notes.push([s, m, l, "brass", 0.75])));
  cinema.push(["Fanfara", bpm, "Bb", score(bpm, 4, 4, notes, V2, { wet: 0.25, seed: 53 })]); }
// 14 vibes + strings tension (C# minor)
{ const bpm = 80, notes = []; [0, 2, 4, 6, 8, 10, 12, 14].forEach((s, i) => notes.push([s, [61, 64, 68, 66, 64, 61, 59, 61][i] + 12, 1.8, "vibes", 0.7])); [[49, "m"], [45, "M"], [47, "M"], [44, "d"]].forEach(([r, k], i) => ch(r + 12, k).forEach((m) => notes.push([i * 4, m, 3.9, "strings", 0.32])));
  cinema.push(["Sospetto", bpm, "C#m", score(bpm, 4, 4, notes, V2, { wet: 0.35, seed: 54 })]); }
// 15 organ + choir slow (A major, sunday)
{ const bpm = 66, notes = []; [[45, "M"], [50, "M"], [52, "M"], [45, "M"]].forEach(([r, k], i) => ch(r + 12, k).forEach((m) => { notes.push([i * 4, m, 3.9, "organ", 0.5]); notes.push([i * 4, m + 12, 3.9, "choir", 0.4]); }));
  cinema.push(["Chiesa di Campagna", bpm, "A", score(bpm, 4, 4, notes, V2, { wet: 0.5, seed: 55 })]); }
// 16 clav groove with drums (G minor funk)
{ const bpm = 100, notes = []; for (let bar = 0; bar < 4; bar++) [0, 0.75, 1.5, 2, 3, 3.5].forEach((o, i) => ch(67 + (bar === 3 ? 5 : 0), "m7").slice(0, 3).forEach((m) => notes.push([bar * 4 + o, m, 0.3, "clav", i === 0 ? 0.8 : 0.5]))); for (let bar = 0; bar < 4; bar++) [0, 0.75, 1.5, 2.5, 3].forEach((o) => notes.push([bar * 4 + o, bar === 3 ? 41 : 43, 0.4, "bass", 0.9]));
  const main = score(bpm, 4, 4, notes, V2, { wet: 0.1, seed: 56 }); const dm = drumLoop(bpm, 0.15, pats.bounce, kitDusty, 2, 56); const d4 = new Float32Array(main.length); for (let i = 0; i < d4.length; i++) d4[i] = dm[i % dm.length];
  cinema.push(["Poliziotto", bpm, "Gm", fade(norm(mix2(main, gain(d4, 0.75)), 0.88), 8)]); }
// 17 harpsichord + whistle western (E minor, slow)
{ const bpm = 72, notes = []; [[0, 76, 2], [2, 79, 1], [3, 83, 3], [6, 81, 1], [7, 79, 1], [8, 76, 4], [12, 74, 2], [14, 76, 2]].forEach(([s, m, l]) => notes.push([s, m, l, "whistle", 0.75])); [[52, "m"], [48, "M"], [50, "M"], [52, "m"]].forEach(([r, k], i) => { ch(r + 12, k).forEach((m, j) => notes.push([i * 4 + j * 0.5, m, 2, "harpsi", 0.5])); notes.push([i * 4, r - 12, 3.8, "upright", 0.85]); });
  cinema.push(["Polvere e Sole", bpm, "Em", score(bpm, 4, 4, notes, V2, { wet: 0.35, seed: 57 })]); }
// 18 rhodes + fuzz theme (D minor, medium)
{ const bpm = 98, notes = []; [[0, 62, 1], [1, 65, 1], [2, 69, 2], [4, 67, 1], [5, 65, 1], [6, 62, 2], [8, 60, 1], [9, 62, 1], [10, 65, 2], [12, 64, 4]].forEach(([s, m, l]) => notes.push([s, m, l, "fuzz", 0.8])); [[50, "m7"], [58, "M7"], [55, "7"], [57, "7"]].forEach(([r, k], i) => ch(r + 12, k).forEach((m) => notes.push([i * 4, m, 3.8, "rhodes", 0.4])));
  cinema.push(["Tema Nero", bpm, "Dm", score(bpm, 4, 4, notes, V2, { wet: 0.25, seed: 58 })]); }
// 19 pizzicato comic caper (C major)
{ const bpm = 140, notes = []; for (let bar = 0; bar < 4; bar++) [0, 1, 1.5, 2, 3, 3.5].forEach((o, i) => { notes.push([bar * 4 + o, [48, 55, 52, 53, 55, 59][i], 0.4, "pizz", 0.8]); notes.push([bar * 4 + o + 0.25, [72, 76, 79, 77, 76, 72][i], 0.25, "vibes", 0.5]); });
  cinema.push(["Furto in Via Veneto", bpm, "C", score(bpm, 4, 4, notes, V2, { wet: 0.15, seed: 59 })]); }
// 20 slow strings + upright mood (F# minor)
{ const bpm = 60, notes = []; [[42, "m"], [38, "M"], [40, "M"], [37, "d"]].forEach(([r, k], i) => { ch(r + 24, k).forEach((m) => notes.push([i * 4, m, 4, "strings", 0.4])); notes.push([i * 4, r - 12, 3.8, "upright", 0.7]); }); [0, 6, 8, 14].forEach((s, i) => notes.push([s + 1, 78 + (i % 2) * 2, 2, "flute", 0.45]));
  cinema.push(["Addio al Molo", bpm, "F#m", score(bpm, 4, 4, notes, V2, { wet: 0.45, seed: 60 })]); }
cinema.forEach(([name, bpm, key, data]) => save("Cinema Loops", `${name} ${key}`, data, bpm));

// ====== 4. instrument one-shots ======
R = rng(70);
const shots = [
  ["808 Bass C1", V.sub808(24, 1.6)], ["808 Bass F1", V.sub808(29, 1.4)], ["808 Bass G1", V.sub808(31, 1.4)], ["808 Bass A1", V.sub808(33, 1.2)],
  ["Upright Bass E1", V.upright(28, 1.2)], ["Fuzz Bass A1", V.fuzz(33, 0.9)],
  ["Rhodes Stab Cm7", mix2(...ch(60, "m7").map((m) => V.rhodes(m, 1.2)))], ["Rhodes Stab Fmaj7", mix2(...ch(65, "M7").map((m) => V.rhodes(m, 1.2)))], ["Organ Stab Am", mix2(...ch(57, "m").map((m) => V.organ(m, 0.6)))],
  ["Vibes C4", V.vibes(60, 2.4)], ["Vibes G4", V.vibes(67, 2.4)], ["Harpsichord E4", V.harpsi(64, 1)], ["Brass Stab Bb", mix2(...ch(58, "7").map((m) => V.brass(m, 0.5)))],
  ["Pizzicato C3", V.pizz(48, 0.7)], ["Twang Guitar E3", V.twang(52, 2)], ["Twang Guitar A3", V.twang(57, 2)], ["Flute D5", V.flute(74, 1.4)], ["Whistle A5", V.whistle(81, 1.2, 79)],
  ["Choir Ah A3", V.choir(57, 3, "ah")], ["Choir Oh D4", V.choir(62, 3, "oh")], ["Choir Oo F4", V.choir(65, 3, "oo")], ["Strings Swell Dm", mix2(...ch(50, "m").map((m) => V.strings(m, 3.2)))],
  ["Accordion A3", V.accordion(57, 1.2)], ["Clav E3", V.clav(52, 0.4)], ["Marimba Hit", V.vibes(55, 0.7)],
];
shots.forEach(([n, d]) => save("Instruments", n, fade(norm(d, 0.85), 3)));

// ====== 5. textures and effects ======
R = rng(80);
save("Textures", "Vinyl Crackle Loop A", V.crackle(6, 22, 0.8), 0);
save("Textures", "Vinyl Crackle Loop B", V.crackle(6, 9, 1), 0);
save("Textures", "Tape Hiss", V.hiss(5));
save("Textures", "Riser Noise", V.riser(3));
save("Textures", "Vinyl Stop", V.vinylStop(1.5));
save("Textures", "Room Tone Hum", (() => { const b = buf(4); for (let i = 0; i < b.length; i++) b[i] = Math.sin(TAU * 50 * i / SR) * 0.3 + Math.sin(TAU * 100 * i / SR) * 0.15 + noise() * 0.03; return fade(norm(filt(b, "lp", 600, 0.7), 0.5), 40); })());

// ====== write WAVs (mono, 16-bit, 44.1 kHz) ======
function wav(f32) {
  const n = f32.length, b = Buffer.alloc(44 + n * 2);
  b.write("RIFF", 0); b.writeUInt32LE(36 + n * 2, 4); b.write("WAVEfmt ", 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22);
  b.writeUInt32LE(SR, 24); b.writeUInt32LE(SR * 2, 28); b.writeUInt16LE(2, 32); b.writeUInt16LE(16, 34); b.write("data", 36); b.writeUInt32LE(n * 2, 40);
  for (let i = 0; i < n; i++) b.writeInt16LE(Math.max(-32768, Math.min(32767, Math.round(f32[i] * 32767))), 44 + i * 2);
  return b;
}
const manifest = [];
for (const dir of outDirs) {
  fs.rmSync(dir, { recursive: true, force: true });
  for (const s of out) {
    const d = path.join(dir, s.folder); fs.mkdirSync(d, { recursive: true });
    fs.writeFileSync(path.join(d, s.name + ".wav"), wav(s.data));
  }
}
for (const s of out) manifest.push({ folder: s.folder, name: s.name + ".wav", seconds: +(s.data.length / SR).toFixed(2) });
for (const dir of outDirs) fs.writeFileSync(path.join(dir, "samples.json"), JSON.stringify(manifest, null, 1));
const bytes = out.reduce((n, s) => n + s.data.length * 2, 0);
console.log(`${out.length} samples, ${(bytes / 1e6).toFixed(1)} MB -> ${outDirs.join(", ")}`);
