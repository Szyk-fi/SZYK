/* The browser platform around the original ROVE apps. No app/DSP algorithms here. */
import {
  WASI,
  File,
  Directory,
  OpenFile,
  ConsoleStdout,
  PreopenDirectory,
} from "../vendor/wasi/index.js";
import { OcHost } from "./oc-host.js";
const oc = new OcHost();
let e,
  root,
  selected = -1,
  started = false,
  credit = 0,
  lastUnder = 0,
  extra = 0,
  drawMs = 4,
  lastState = 0,
  tickFrames = 0,
  ready = false;
const frames = 256,
  inputs = [];
const log = [];
// the bundled sample pack is re-fetched on each visit, so it is not written to the browser's saved snapshot
const ephemeral = new WeakSet();
let persistTimer;
function snapshot() {
  const files = [];
  function walk(dir, path) {
    for (const [name, node] of dir.contents) {
      if (node instanceof Directory) walk(node, path + "/" + name);
      else if (!ephemeral.has(node)) files.push({ name: path + "/" + name, data: node.data.slice() });
    }
  }
  for (const [dir, node] of root.dir.contents)
    if (node instanceof Directory) walk(node, dir);
  postMessage(
    { type: "snapshot", files },
    files.map((f) => f.data.buffer),
  );
}
function dirty() {
  clearTimeout(persistTimer);
  persistTimer = setTimeout(snapshot, 900);
}
const write = OpenFile.prototype.fd_write;
OpenFile.prototype.fd_write = function (data) {
  const result = write.call(this, data);
  if (root) dirty();
  return result;
};
function restore(files) {
  for (const f of files || []) {
    const parts = f.name.split("/");
    let dir = root.dir;
    for (const name of parts.slice(0, -1)) {
      if (!dir.contents.has(name)) dir.contents.set(name, new Directory([]));
      dir = dir.contents.get(name);
    }
    dir.contents.set(parts.at(-1), new File(f.data));
  }
}

// Three apps were renamed after the compiled engine was built; show their new names (JSON keys are left alone).
const NAMES = [
  [/\bBlack Hole\b(?!":)/g, "Umbra"], [/\bBLACK HOLE\b/g, "UMBRA"],
  [/\bBloom\b(?!":)/g, "Anemone"], [/\bBLOOM\b/g, "ANEMONE"],
  [/\bBebot\b(?!":)/g, "Wisp"], [/\bBEBOT\b/g, "WISP"],
];
const rename = (t) => (/Bloom|BLOOM|Bebot|BEBOT|Black Hole|BLACK HOLE/.test(t) ? NAMES.reduce((a, [re, to]) => a.replace(re, to), t) : t);
let perfAt = 0, stateMs = 0, stateN = 0, renderMs = 0, renderN = 0;
function state(draw = true) {
  if (selected < 0) return;
  const t0 = performance.now();
  const p = e.rove_state(),
    n = e.rove_state_len(),
    s = JSON.parse(
      rename(new TextDecoder().decode(new Uint8Array(e.memory.buffer, p, n))),
    );
  let image = null;
  if (draw) {
    const p = e.rove_draw();
    image = new Uint8ClampedArray(e.memory.buffer, p, 640 * 360 * 4).slice();
  }
  postMessage({ type: "state", state: s, image }, image ? [image.buffer] : []);
  stateMs += performance.now() - t0;
  stateN++;
}
function render() {
  if (!ready || !started || credit <= 0) return;
  credit--;
  const r0 = performance.now();
  const input = inputs.shift();
  const data = Array.from({ length: 25 }, () => new Float32Array(frames * 2));
  for (let b = 0; b < frames; b += 128) {
    const p = e.rove_input();
    new Float32Array(e.memory.buffer, p, 128).set(
      input ? input.subarray(b, b + 128) : new Float32Array(128),
    );
    tickFrames += 128;
    if (tickFrames >= 800) {
      tickFrames -= 800;
      e.rove_tick();
    }
    e.rove_render(128);
    for (let n = 0; n < data.length; n++) {
      const p = e.rove_audio(n);
      if (p) data[n].set(new Float32Array(e.memory.buffer, p, 256), b * 2);
    }
  }
  postMessage(
    { type: "pcm", data },
    data.map((x) => x.buffer),
  );
  renderMs += performance.now() - r0;
  renderN++;
  if (r0 - perfAt > 2000) {
    postMessage({ type: "perf", state: stateMs / Math.max(1, stateN), render: renderMs / Math.max(1, renderN), stateN, renderN });
    perfAt = r0; stateMs = stateN = renderMs = renderN = 0;
  }
  const now = performance.now();
  // Draw only as often as it costs: audio shares this thread, so a slow frame must not starve it.
  if (now - lastState > Math.max(22, drawMs * 2.5)) {
    lastState = now;
    state();
    drawMs = drawMs * 0.8 + (performance.now() - now) * 0.2;
  }
  if (credit > 0) setTimeout(render, 0);
}
self.onmessage = async ({ data: m }) => {
  try {
    if (m.type === "init") {
      const media = new Directory([]),
        samples = new Directory([]),
        saves = new Directory([]);
      root = new PreopenDirectory("/rove", [
        ["media", media],
        ["samples", samples],
        ["saves", saves],
      ]);
      restore(m.bundled);
      restore(m.restored);
      const wasi = new WASI(
        ["rove"],
        ["PORTAMAX_MEDIA_DIR=/rove/media"],
        [
          new OpenFile(new File([])),
          ConsoleStdout.lineBuffered((x) => log.push(x)),
          ConsoleStdout.lineBuffered((x) => log.push(x)),
          root,
        ],
      );
      oc.modules = m.ocModules;
      const inst = await WebAssembly.instantiate(m.module, {
        wasi_snapshot_preview1: wasi.wasiImport,
        rove_oc: oc.imports(),
      });
      oc.native = inst;
      wasi.initialize(inst);
      e = inst.exports;
      e.rove_init();
      ready = true;
      postMessage({ type: "ready" });
      return;
    }
    if (!ready) return;
    if (m.type === "hide") {
      selected = -1;
      return;
    }
    if (m.type === "open") {
      selected = m.index;
      e.rove_open(selected);
      state();
    }
    if (m.type === "norns") {
      const data = new TextEncoder().encode(JSON.stringify(m.commands));
      if (data.length > 65536)
        throw Error("Native Norns command batch exceeds limit");
      const p = e.rove_message();
      new Uint8Array(e.memory.buffer, p, data.length).set(data);
      e.rove_norns_commands(data.length);
    }
    if (m.type === "command") {
      if (m.index != null) e.rove_target(m.index);
      const f = e[m.fn];
      if (!f) throw Error("Unknown native host command");
      f(...m.args);
      if (selected >= 0) e.rove_target(selected);
      if (m.fn !== "rove_surface") state(false);
    }
    if (m.type === "start") {
      started = true;
      credit = 2; // blocks in flight; grows below if the browser underruns
      render();
    }
    if (m.type === "need") {
      credit++;
      // Slow device: keep one more block buffered rather than crackle (max 4 in flight).
      if (m.underruns > lastUnder && extra < 2) {
        extra++;
        credit++;
      }
      lastUnder = m.underruns;
      if (m.input) inputs.push(m.input);
      render();
    }
    if (m.type === "import") {
      for (const f of m.files) {
        let folder = /\.syx$/i.test(f.name)
          ? "dx7_presets"
          : /\.txt$/i.test(f.name)
            ? "teletype/scenes"
            : /\.lua$/i.test(f.name)
              ? "saves/norns/dust/code/Imported"
              : "media";
        let dir = root.dir;
        for (const part of folder.split("/")) {
          if (!dir.contents.has(part))
            dir.contents.set(part, new Directory([]));
          dir = dir.contents.get(part);
        }
        const files = dir.contents;
        const safe = f.name.replace(/[\x00/\\]/g, "_");
        // the same sample pack file arriving again (a second visit restored from the snapshot) is not a new file
        if (f.pack && files.has(safe) && files.get(safe).data?.length === f.data.length) continue;
        let name = safe,
          n = 2;
        while (files.has(name)) name = `${n++}-${safe}`;
        const file = new File(f.data);
        if (f.pack) ephemeral.add(file);
        files.set(name, file);
        if (folder === "media")
          root.dir.contents.get("samples").contents.set(name, file);
      }
      e.rove_files_changed();
      state();
      postMessage({ type: "imported", count: m.files.length });
      dirty();
    }
    if (m.type === "export") {
      const files = [];
      function walk(dir, path) {
        for (const [name, node] of dir.contents) {
          if (node instanceof Directory) walk(node, path + "/" + name);
          else files.push({ name: path + "/" + name, data: node.data.slice() });
        }
      }
      for (const [dir, node] of root.dir.contents)
        if (node instanceof Directory) walk(node, dir);
      postMessage(
        { type: "files", files },
        files.map((f) => f.data.buffer),
      );
    }
  } catch (err) {
    postMessage({ type: "error", message: String(err?.stack || err), log });
  }
};
