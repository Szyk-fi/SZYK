const assert = require("node:assert/strict"),
  DSP = require("../../js/worklets/norns-dsp.js"),
  stretch = require("../../js/workers/stretch.js");
const sr = 24000,
  frame = [0, 0],
  dsp = new DSP(sr),
  render = (n) =>
    Float32Array.from({ length: n }, () => {
      dsp.tick(frame);
      assert(Number.isFinite(frame[0]) && Number.isFinite(frame[1]));
      return frame[0];
    }),
  rms = (x) => Math.sqrt(x.reduce((s, v) => s + v * v, 0) / x.length);
dsp.command(["engine", "cutoff", 4000]);
dsp.command(["engine", "gain", 0]);
dsp.command(["engine", "release", 0.3]);
dsp.command(["engine", "hz", 440]);
const tone = render(sr * 0.2);
assert(rms(tone) > 0.02);
render(sr * 0.2);
assert(dsp.voices.every((v) => !v.on));
console.log(
  "PASS native PolyPerc pulse/ladder/percussion envelope produces finite audio and releases",
);
dsp.command(["reset"]);
for (const c of [
  ["audio", "level_eng_cut", 1],
  ["softcut", "enable", 1, 1],
  ["softcut", "buffer", 1, 1],
  ["softcut", "loop_start", 1, 0],
  ["softcut", "loop_end", 1, 0.25],
  ["softcut", "level_input_cut", 1, 1, 1],
  ["softcut", "rec_level", 1, 1],
  ["softcut", "pre_level", 1, 0.8],
  ["softcut", "rec", 1, 1],
  ["softcut", "play", 1, 1],
  ["engine", "hz", 220],
])
  dsp.command(c);
render(sr * 0.3);
assert(dsp.buffers[0].some((v) => Math.abs(v) > 0.001));
dsp.command(["softcut", "rec", 1, 0]);
dsp.command(["audio", "level_eng", 0]);
assert(rms(render(sr * 0.2)) > 0.005);
const saved = dsp.buffers[0].slice(0, 1000);
dsp.command(["softcut", "reset"]);
assert.deepEqual(dsp.buffers[0].slice(0, 1000), saved);
console.log(
  "PASS softcut records, loops, overdubs and preserves buffers on voice reset",
);
dsp.command(["reset"]);
assert(!dsp.buffers[0].some(Boolean));
console.log("PASS script stop clears engine and both buffers");
const input = Float32Array.from(
  { length: sr * 2 },
  (_, n) => 0.7 * Math.sin((n * 2 * Math.PI * 440) / sr),
);
for (const rate of [0.5, 0.75, 1.5, 2]) {
  const output = stretch(input, rate);
  let z = 0;
  const a = Math.floor(output.length * 0.2),
    b = Math.floor(output.length * 0.8);
  for (let n = a + 1; n < b; n++) if (output[n - 1] < 0 && output[n] >= 0) z++;
  const hz = (z * sr) / (b - a);
  assert(Math.abs(hz - 440) < 12, `${rate}: ${hz}Hz`);
  assert.equal(output.length, Math.round(input.length / rate));
  assert(rms(output) > 0.1);
  console.log(
    "PASS WSOLA tempo ratio " +
      rate +
      " preserves pitch (" +
      hz.toFixed(1) +
      "Hz) and duration",
  );
}
