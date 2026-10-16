const vm = require("node:vm"),
  fs = require("node:fs"),
  path = require("node:path");
const root = path.resolve(__dirname, "../.."),
  pack = JSON.parse(fs.readFileSync(root + "/assets/norns/scripts.json"));
let now = 0,
  tick = null,
  messages = [];
const sandbox = {
  console,
  TextDecoder,
  TextEncoder,
  Uint8Array,
  Int32Array,
  Float64Array,
  Float32Array,
  ArrayBuffer,
  DataView,
  performance: { now: () => now },
  postMessage: (m) => messages.push(m),
  setInterval: (fn) => {
    tick = fn;
    return 1;
  },
  clearInterval: () => (tick = null),
};
sandbox.self = sandbox;
vm.createContext(sandbox);
sandbox.importScripts = (p) =>
  vm.runInContext(
    fs.readFileSync(path.resolve(root + "/js/norns", p), "utf8"),
    sandbox,
  );
vm.runInContext(fs.readFileSync(root + "/js/norns/worker.js", "utf8"), sandbox);
(async () => {
  const names = process.argv.slice(2).length
    ? process.argv.slice(2)
    : Object.keys(pack.scripts);
  let failures = 0;
  for (const name of names) {
    now = 0;
    messages = [];
    await sandbox.onmessage({ data: { type: "load", name, data: pack } });
    for (let j = 1; j <= 200; j++) {
      now = j * 10;
      if (tick) tick();
    }
    for (const n of [1, 2, 3]) {
      await sandbox.onmessage({ data: { type: "enc", n, delta: 1 } });
      await sandbox.onmessage({ data: { type: "key", n, z: 1 } });
      await sandbox.onmessage({ data: { type: "key", n, z: 0 } });
    }
    const errors = messages.filter((m) => m.type === "error"),
      frames = messages.filter((m) => m.type === "frame").length,
      commands = messages
        .filter((m) => m.type === "commands")
        .flatMap((m) => m.commands).length;
    console.log(
      errors.length ? "FAIL" : "PASS",
      name,
      "frames=" + frames,
      "commands=" + commands,
      errors.map((e) => e.message).join(";"),
    );
    if (errors.length || !frames) failures++;
    await sandbox.onmessage({ data: { type: "stop" } });
  }
  console.log(names.length + " scripts, " + failures + " failures");
  process.exitCode = failures ? 1 : 0;
})();
