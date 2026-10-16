import { WASI } from "node:wasi";
import { OcHost } from "../../js/workers/oc-host.js";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import assert from "node:assert/strict";
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "rove-native-"));
for (const d of ["media", "samples", "saves"]) fs.mkdirSync(path.join(dir, d));
const frames = 48000,
  wav = Buffer.alloc(44 + frames * 2);
wav.write("RIFF");
wav.writeUInt32LE(wav.length - 8, 4);
wav.write("WAVEfmt ", 8);
wav.writeUInt32LE(16, 16);
wav.writeUInt16LE(1, 20);
wav.writeUInt16LE(1, 22);
wav.writeUInt32LE(48000, 24);
wav.writeUInt32LE(96000, 28);
wav.writeUInt16LE(2, 32);
wav.writeUInt16LE(16, 34);
wav.write("data", 36);
wav.writeUInt32LE(frames * 2, 40);
for (let n = 0; n < frames; n++)
  wav.writeInt16LE(
    Math.sin((n * 2 * Math.PI * 440) / 48000) * 10000,
    44 + n * 2,
  );
fs.writeFileSync(path.join(dir, "media", "Tone.wav"), wav);
const oc = new OcHost();
oc.modules = ["stock", "hemi", "phaz"].map(
  (id) =>
    new WebAssembly.Module(fs.readFileSync(`assets/native/oc-${id}.wasm`)),
);
const wasi = new WASI({
  version: "preview1",
  args: ["rove"],
  env: { PORTAMAX_MEDIA_DIR: "/rove/media" },
  preopens: { "/rove": dir },
});
const { instance } = await WebAssembly.instantiate(
  fs.readFileSync("assets/native/rove.wasm"),
  { wasi_snapshot_preview1: wasi.wasiImport, rove_oc: oc.imports() },
);
oc.native = instance;
wasi.initialize(instance);
const e = instance.exports;
e.rove_init();
const state = () => {
  const p = e.rove_state(),
    n = e.rove_state_len();
  return JSON.parse(
    new TextDecoder().decode(new Uint8Array(e.memory.buffer, p, n)),
  );
};
const act = (n, v = 0) => e.rove_touch(n, v);
const render = (n = 30) => {
  let energy = 0;
  for (let j = 0; j < n; j++) {
    e.rove_tick();
    e.rove_render(128);
    for (let slot = 0; slot < 25; slot++) {
      const p = e.rove_audio(slot);
      if (p)
        for (const x of new Float32Array(e.memory.buffer, p, 256)) {
          assert(Number.isFinite(x), "finite native audio");
          energy += x * x;
        }
    }
  }
  return energy;
};
e.rove_open(0);
let s = state().extra.Chop;
assert.equal(s.library_files.length, 1);
act(2049, 0);
act(2004);
act(2005);
act(2018);
s = state().extra.Chop;
assert(s.loaded.some(Boolean));
e.rove_pad(0, 1);
assert(render() > 0);
e.rove_pad(0, 0);
console.log("PASS original Chop scans, decodes, slices and plays native audio");
act(2047);
assert(state().extra.Chop.loaded_backing);
act(2041);
assert(render() > 0);
act(2041);
act(2010);
assert(state().extra.Chop.armed);
e.rove_pad(1, 1);
render();
assert(state().extra.Chop.recording);
e.rove_pad(1, 0);
act(2010);
render();
assert(state().extra.Chop.looping);
console.log(
  "PASS native backing loop, first-hit armed recording and performance loop",
);
for (let n = 1; n < 23; n++) {
  e.rove_open(n);
  let s = state();
  assert(s.rows.length > 0, s.id + " controls");
  e.rove_draw();
  e.rove_pad(0, 1);
  render(3);
  e.rove_pad(0, 0);
  render(2);
  console.log("PASS original native app opens, renders and processes: " + s.id);
}
// Exercise the original buses, not a JavaScript routing simulation.
e.rove_open(0);
e.rove_stop();
e.rove_open(23);
const send = (commands) => {
  const d = new TextEncoder().encode(JSON.stringify(commands));
  new Uint8Array(e.memory.buffer, e.rove_message(), d.length).set(d);
  e.rove_norns_commands(d.length);
};
let ns = state(),
  source = ns.noteSources.findIndex(([name]) => name === "Norns"),
  target = ns.instruments.find(([, name]) => name === "Voltage")[0];
e.rove_route(source, target);
send([["reset"], ["midi", 144, 60, 110]]);
function slotEnergy(slot, count = 60) {
  let sum = 0;
  for (let n = 0; n < count; n++) {
    e.rove_tick();
    e.rove_render(128);
    const p = e.rove_audio(slot);
    if (p)
      for (const x of new Float32Array(e.memory.buffer, p, 256)) sum += x * x;
  }
  return sum;
}
assert(slotEnergy(2) > 0.01, "Norns MIDI should play native Voltage");
console.log("PASS native NoteBus: Norns MIDI drives Voltage off screen");
e.rove_open(1);
let controls = state().controls,
  index = controls.findIndex((c) => c.label.endsWith("/ CV App"));
assert(index >= 0);
for (let n = 0; n < 50 && state().controls[index].value !== "Voltage"; n++)
  e.rove_adjust(index, 1);
assert.equal(state().controls[index].value, "Voltage");
render(200);
const mod = state().modNames.indexOf("Voltage: Filter Cutoff");
assert(mod >= 0 && e.rove_mod_value(mod) > 0.001);
console.log("PASS native ModBus: Turing CV modulates Voltage cutoff");
e.rove_open(0);
act(2040);
act(2001, 16);
act(2002, 16);
act(2000, 2);
for (let n = 0; n < 50 && state().extra.Chop.values[0] !== "Voltage"; n++)
  act(2020, 1);
assert.equal(state().extra.Chop.values[0], "Voltage");
act(2045);
render(80);
act(2045);
render(2);
e.rove_tick();
assert(state().extra.Chop.loaded[0]);
send([["midi", 128, 60, 0]]);
render(500);
e.rove_pad(0, 1);
assert(slotEnergy(0, 30) > 0.01);
e.rove_pad(0, 0);
console.log("PASS native AudioBus: Chop records and replays Voltage output");
e.rove_open(24);
for (let n = 0; n < 200; n++) {
  render(1);
  await new Promise((r) => setTimeout(r, 10));
}
const fw = [...oc.handles.values()][0];
assert(fw);
const fp = fw.e.ocfw_frame(fw.buffer);
assert(fp > 0n, "original O&C firmware should publish real OLED frames");
console.log("PASS original O&C firmware boots and publishes OLED frames");
console.log("PASS native WASM acceptance");
fs.rmSync(dir, { recursive: true });
