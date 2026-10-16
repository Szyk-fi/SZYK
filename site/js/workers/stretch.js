/* WSOLA equations ported from src/apps/sample_drum_stretch.rs. Runs off the UI/audio threads. */
function stretchChannel(data, timeRate) {
  const GRAIN = 2048,
    HOP = 512,
    SEARCH = 384,
    SEARCH_STEP = 4,
    MATCH = 384,
    n = Math.max(1, Math.round(data.length / timeRate)),
    out = new Float32Array(n),
    win = Float32Array.from(
      { length: GRAIN },
      (_, k) => 0.5 - 0.5 * Math.cos((Math.PI * 2 * k) / GRAIN),
    ),
    grains = Array.from({ length: 4 }, () => ({ live: false }));
  let next = 1,
    until = HOP,
    last = -1024;
  grains[0] = { live: true, start: -1024, age: 1024 };
  const read = (p) => {
    if (p < 0 || p > data.length - 1 || data.length < 2) return 0;
    const k = Math.min(Math.floor(p), data.length - 2),
      f = Math.max(0, Math.min(1, p - k));
    return data[k] + (data[k + 1] - data[k]) * f;
  };
  for (let k = 0; k < n; k++) {
    if (until === 0) {
      const pos = k * timeRate,
        heading = last + HOP;
      let best = -Infinity,
        shift = 0;
      for (let d = -SEARCH; d <= SEARCH; d += SEARCH_STEP) {
        let dot = 0,
          energy = 1e-6;
        for (let j = 0; j < MATCH; j += 2) {
          const a = read(heading + j),
            b = read(pos + d + j);
          dot += a * b;
          energy += b * b;
        }
        const score = dot / Math.sqrt(energy) - Math.abs(d) * 1e-5;
        if (score > best) {
          best = score;
          shift = d;
        }
      }
      last = pos + shift;
      grains[next] = { live: true, start: last, age: 0 };
      next = (next + 1) % 4;
      until = HOP;
    }
    until--;
    let sum = 0,
      weights = 0;
    for (const g of grains) {
      if (!g.live) continue;
      const w = win[g.age];
      sum += w * read(g.start + g.age);
      weights += w;
      g.age++;
      if (g.age >= GRAIN) g.live = false;
    }
    out[k] = sum / Math.max(1e-3, weights);
  }
  return out;
}
if (typeof self !== "undefined")
  self.onmessage = ({ data: m }) => {
    try {
      const channels = m.channels.map((x) => stretchChannel(x, m.rate));
      self.postMessage(
        { id: m.id, channels },
        channels.map((x) => x.buffer),
      );
    } catch (e) {
      self.postMessage({ id: m.id, error: e.message });
    }
  };
if (typeof module !== "undefined") module.exports = stretchChannel;
