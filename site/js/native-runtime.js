/* One native runtime, one shared set of the original AudioBus/NoteBus/ModBus. */
(() => {
  const R = window.ROVE,
    A = R.audio;
  const apps = [
    ["chop", "Chop"],
    ["turing_machine", "Turing Machine"],
    ["voltage", "Voltage"],
    ["bebot", "Wisp"],
    ["vector_filter", "Vector Filter"],
    ["orbit", "Orbit"],
    ["constellation", "Constellation"],
    ["dream", "Dream"],
    ["scope", "Scope"],
    ["radio", "Radio"],
    ["plaits", "Plaits"],
    ["bloom", "Anemone"],
    ["nebula", "Nebula"],
    ["beads", "Beads"],
    ["clouds", "Clouds"],
    ["chordsmith", "Chordsmith"],
    ["vistas", "Vistas"],
    ["black-hole", "Umbra"],
    ["dexed", "Dexed"],
    ["pulsar", "Pulsar"],
    ["sorter", "Sorter"],
    ["timbre-map", "Timbre Map"],
    ["teletype", "Teletype"],
    ["norns", "Norns", true],
    ["oc", "O&C"],
  ];
  const N = (R.native = {
    apps,
    states: new Map(),
    listeners: new Set(),
    status: "Loading native ROVE engine…",
    selected: 0,
    node: null,
    worker: null,
    pending: null,
    source: null,
    underruns: 0,
  });
  N.start = () =>
    N.pending ||
    (N.pending = (async () => {
      A.init();
      if (A.ctx.sampleRate !== 48000)
        throw Error("Native preview needs a 48 kHz browser audio context");
      const meta = await fetch("assets/native/meta.json", {
        cache: "no-cache",
      }).then((r) => {
        if (!r.ok) throw Error("Native engine manifest is unavailable");
        return r.json();
      });
      const bytes = await fetch(`assets/native/rove.wasm?v=${meta.hash}`).then(
        (r) => {
          if (!r.ok) throw Error("Native engine could not load");
          return r.arrayBuffer();
        },
      );
      const module = await WebAssembly.compile(bytes);
      const ocModules = await Promise.all(
        ["stock", "hemi", "phaz"].map(async (id) =>
          WebAssembly.compile(
            await fetch(`assets/native/oc-${id}.wasm?v=${meta.hash}`).then(
              (r) => {
                if (!r.ok) throw Error("O&C firmware unavailable");
                return r.arrayBuffer();
              },
            ),
          ),
        ),
      );
      await A.ctx.audioWorklet.addModule("js/worklets/native-output.js");
      const master = new AudioWorkletNode(A.ctx, "rove-native-master", {
        outputChannelCount: [2],
      });
      A.master.disconnect();
      A.master.connect(master);
      master.connect(A.analyser);
      N.master = master;
      const node = (N.node = new AudioWorkletNode(A.ctx, "rove-native-output", {
        numberOfInputs: 1,
        numberOfOutputs: apps.length,
        outputChannelCount: apps.map(() => 2),
      }));
      apps.forEach(([, name], n) => {
        const ch = A.channel(name);
        ch.setSend(0);
        node.connect(ch.input, n, 0);
      });
      const list = await fetch("assets/native/files.json", {
        cache: "no-cache",
      }).then((r) => r.json());
      const bundled = await Promise.all(
        list.map(async (f) => ({
          name: f.name,
          data: new Uint8Array(await fetch(f.url).then((r) => r.arrayBuffer())),
        })),
      );
      const restored = await N.restore();
      const worker = (N.worker = new Worker("js/workers/native-host.js", {
        type: "module",
      }));
      await new Promise((resolve, reject) => {
        worker.onerror = (e) => {
          N.status = e.message;
          reject(Error(e.message));
        };
        worker.onmessage = ({ data: m }) => {
          if (m.type === "ready") {
            N.status = "Native ROVE engine";
            resolve();
          }
          if (m.type === "pcm")
            node.port.postMessage(
              m,
              m.data.map((x) => x.buffer),
            );
          if (m.type === "state") {
            N.states.set(
              apps.findIndex(([id]) => id === m.state.id),
              m,
            );
            N.listeners.forEach((f) => f(m));
          }
          if (m.type === "error") {
            N.status = m.message;
            console.error("Native ROVE:", m.message);
            reject(Error(m.message));
          }
          if (m.type === "imported")
            N.status = `Imported ${m.count} file${m.count === 1 ? "" : "s"} into the native library`;
          if (m.type === "files") N.downloadFiles(m.files);
          if (m.type === "snapshot") N.persist(m.files);
        };
        worker.postMessage({
          type: "init",
          module,
          ocModules,
          restored,
          bundled,
        });
      });
      node.port.onmessage = ({ data: m }) => {
        if (m.type === "need") {
          N.underruns = m.underruns;
          worker.postMessage(m, [m.input.buffer]);
        }
      };
      worker.postMessage({ type: "start" });
      return N;
    })().catch((e) => {
      N.status = e.message;
      throw e;
    }));
  N.command = (fn, ...args) =>
    N.worker?.postMessage({ type: "command", fn, args });
  N.resume = () => {
    if (N.silenced) {
      N.node?.port.postMessage({ type: "mute", value: false });
      N.silenced = false;
    }
  };
  N.silence = () => {
    N.silenced = true;
    N.node?.port.postMessage({ type: "mute", value: true });
    if (N.mic) {
      N.mic.getTracks().forEach((t) => t.stop());
      N.mic = null;
      N.connectAudio("");
    }
  };
  N.open = async (index) => {
    await N.start();
    N.node.port.postMessage({ type: "mute", value: false });
    N.selected = index;
    N.worker.postMessage({ type: "open", index });
  };
  // The ROVE sample pack (about 100 original loops and one-shots, ~30 MB) is only fetched the first time an app
  // that uses a sample library (Chop, Sorter) is opened, then handed to the engine in small batches.
  N.packState = { started: false, done: 0, total: 0 };
  N.loadSamplePack = async () => {
    const P = N.packState;
    if (P.started) return;
    P.started = true;
    try {
      const list = await fetch("assets/samples/samples.json").then((r) => r.json());
      P.total = list.length;
      let next = 0;
      const batch = [];
      const flush = async () => {
        if (!batch.length) return;
        const files = batch.splice(0);
        await N.start();
        N.worker.postMessage({ type: "import", files }, files.map((f) => f.data.buffer));
      };
      const pump = async () => {
        while (next < list.length) {
          const e = list[next++];
          const data = new Uint8Array(await fetch(`assets/samples/${encodeURIComponent(e.folder)}/${encodeURIComponent(e.name)}`).then((r) => r.arrayBuffer()));
          batch.push({ name: e.name, data, pack: true });
          P.done++;
          if (batch.length >= 6) await flush();
        }
      };
      await Promise.all([pump(), pump(), pump()]);
      await flush();
    } catch (e) {
      P.started = false;
      N.status = "Sample pack unavailable: " + e.message;
    }
  };
  N.import = async (files) => {
    await N.start();
    for (const f of files) {
      if (/\.lua$/i.test(f.name))
        window.dispatchEvent(
          new CustomEvent("rove-script-import", {
            detail: {
              name: "user/" + f.name.replace(/\.lua$/i, ""),
              code: await f.text(),
            },
          }),
        );
    }
    const data = await Promise.all(
      [...files].map(async (f) => ({
        name: f.name,
        data: new Uint8Array(await f.arrayBuffer()),
      })),
    );
    N.worker.postMessage(
      { type: "import", files: data },
      data.map((f) => f.data.buffer),
    );
  };
  N.chooseFiles = () => {
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = true;
    input.accept =
      ".wav,.wave,.flac,.mp3,.ogg,.oga,.m4a,.aac,.aif,.aiff,.syx,.txt,.lua";
    input.onchange = () =>
      N.import(input.files).catch((e) => (N.status = e.message));
    input.click();
  };
  N.connectAudio = (name) => {
    if (N.source) {
      N.source.disconnect(N.node);
      N.source = null;
    }
    if (name) {
      const ch = A.channels.get(name);
      if (ch?.input) {
        ch.input.connect(N.node);
        N.source = ch.input;
      }
    }
    N.sourceName = name || "None";
  };
  N.downloadFiles = (files) => {
    const parts = [],
      encoder = new TextEncoder();
    for (const f of files) {
      const h = new Uint8Array(512),
        put = (s, n, len) => h.set(encoder.encode(s).subarray(0, len), n);
      put(f.name, 0, 100);
      put("0000644\0", 100, 8);
      put("0000000\0", 108, 8);
      put("0000000\0", 116, 8);
      put(f.data.length.toString(8).padStart(11, "0") + "\0", 124, 12);
      put("00000000000\0", 136, 12);
      h.fill(32, 148, 156);
      h[156] = 48;
      put("ustar\0", 257, 6);
      put("00", 263, 2);
      const sum = h.reduce((a, b) => a + b, 0);
      put(sum.toString(8).padStart(6, "0") + "\0 ", 148, 8);
      parts.push(
        h,
        f.data,
        new Uint8Array((512 - (f.data.length % 512)) % 512),
      );
    }
    parts.push(new Uint8Array(1024));
    const url = URL.createObjectURL(
        new Blob(parts, { type: "application/x-tar" }),
      ),
      a = document.createElement("a");
    a.href = url;
    a.download = "ROVE-backup.tar";
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 3000);
  };
})();
