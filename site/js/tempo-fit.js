/* Browser WSOLA preparation/cache. The original decoded audio and pad boundaries remain untouched. */
(() => {
  "use strict";
  const R = window.ROVE,
    A = R.audio;
  let worker = null,
    next = 1;
  const pending = new Map(),
    cache = new WeakMap();
  R.tempoFit = (entry, rate) => {
    if (!Number.isFinite(rate) || rate < 0.125 || rate > 8)
      return Promise.reject(
        Error(
          "Set the sample BPM or original loop bars closer to the project tempo (⅛×–8×).",
        ),
      );
    if (Math.abs(rate - 1) < 0.0001)
      return Promise.resolve({ entry, factor: 1 });
    let c = cache.get(entry);
    if (!c) {
      c = new Map();
      cache.set(entry, c);
    }
    const key = rate.toFixed(5);
    if (c.has(key)) return c.get(key);
    if (!worker) {
      worker = new Worker("js/workers/stretch.js");
      worker.onmessage = ({ data: m }) => {
        const p = pending.get(m.id);
        if (!p) return;
        pending.delete(m.id);
        if (m.error) {
          p.reject(Error(m.error));
          return;
        }
        const b = A.ctx.createBuffer(
          m.channels.length,
          m.channels[0].length,
          p.source.buffer.sampleRate,
        );
        m.channels.forEach((x, n) => b.copyToChannel(x, n));
        p.resolve({
          entry: { ...p.source, buffer: b, duration: b.duration },
          factor: 1 / p.rate,
        });
      };
      worker.onerror = (e) => {
        pending.forEach((p) => p.reject(Error(e.message)));
        pending.clear();
        worker.terminate();
        worker = null;
      };
    }
    const promise = new Promise((resolve, reject) => {
      const id = next++,
        channels = Array.from(
          { length: entry.buffer.numberOfChannels },
          (_, n) => entry.buffer.getChannelData(n).slice(),
        );
      pending.set(id, { resolve, reject, source: entry, rate });
      worker.postMessage(
        { id, rate, channels },
        channels.map((x) => x.buffer),
      );
    });
    c.set(key, promise);
    promise.catch(() => c.delete(key));
    if (c.size > 4) c.delete(c.keys().next().value);
    return promise;
  };
})();
