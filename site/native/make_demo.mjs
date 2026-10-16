// Original demo material rendered by the actual native Pulsar drum engine.
import { WASI } from "node:wasi";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { OcHost } from "../js/workers/oc-host.js";
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "rove-demo-"));
for (const d of ["media", "samples", "saves"]) fs.mkdirSync(path.join(dir, d));
const oc = new OcHost(),
  wasi = new WASI({
    version: "preview1",
    args: ["rove"],
    env: { PORTAMAX_MEDIA_DIR: "/rove/media" },
    preopens: { "/rove": dir },
  }),
  { instance } = await WebAssembly.instantiate(
    fs.readFileSync("assets/native/rove.wasm"),
    { wasi_snapshot_preview1: wasi.wasiImport, rove_oc: oc.imports() },
  );
oc.native = instance;
wasi.initialize(instance);
const e = instance.exports;
e.rove_init();
e.rove_open(19);
const p = e.rove_state(),
  s = JSON.parse(
    new TextDecoder().decode(
      new Uint8Array(e.memory.buffer, p, e.rove_state_len()),
    ),
  ),
  tempo = parseFloat(s.controls.find((c) => /tempo/i.test(c.label)).value),
  n = Math.round(((8 * 60) / tempo) * 48000),
  data = new Float32Array(n * 2);
e.rove_control(7, 0);
for (let i = 0; i < n; i += 128) {
  e.rove_tick();
  e.rove_render(128);
  data.set(
    new Float32Array(
      e.memory.buffer,
      e.rove_audio(19),
      Math.min(128, n - i) * 2,
    ),
    i * 2,
  );
}
const peak = data.reduce((a, b) => Math.max(a, Math.abs(b)), 0);
if (peak < 0.01) throw Error("Native demo is silent");
const wav = Buffer.alloc(44 + n * 4);
wav.write("RIFF");
wav.writeUInt32LE(wav.length - 8, 4);
wav.write("WAVEfmt ", 8);
wav.writeUInt32LE(16, 16);
wav.writeUInt16LE(1, 20);
wav.writeUInt16LE(2, 22);
wav.writeUInt32LE(48000, 24);
wav.writeUInt32LE(192000, 28);
wav.writeUInt16LE(4, 32);
wav.writeUInt16LE(16, 34);
wav.write("data", 36);
wav.writeUInt32LE(n * 4, 40);
for (let i = 0; i < data.length; i++)
  wav.writeInt16LE(
    Math.round(Math.max(-1, Math.min(1, data[i])) * 32767),
    44 + i * 2,
  );
const filename = `ROVE Pulsar ${tempo} BPM.wav`,
  target = "assets/native/bundled/" + filename;
fs.writeFileSync(target, wav);
const manifest = JSON.parse(fs.readFileSync("assets/native/files.json"));
manifest.push({ name: "media/" + filename, url: target });
manifest.push({ name: "samples/" + filename, url: target });
fs.writeFileSync(
  "assets/native/files.json",
  JSON.stringify(manifest, null, 2) + "\n",
);
console.log(
  "Native Pulsar demo",
  tempo,
  "BPM",
  n / 48000,
  "seconds, peak",
  peak,
);
fs.rmSync(dir, { recursive: true });
