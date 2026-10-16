/* Isolated original firmware images, with Asyncify replacing the desktop thread. */
import {
  WASI,
  File,
  OpenFile,
  ConsoleStdout,
  PreopenDirectory,
} from "../vendor/wasi/index.js";
export class OcHost {
  constructor() {
    this.modules = [];
    this.handles = new Map();
    this.next = 1;
    this.native = null;
  }
  imports() {
    const H = this,
      mem = () => new Uint8Array(H.native.exports.memory.buffer),
      get = (h) => {
        const f = H.handles.get(h);
        if (!f) throw Error("Unknown O&C instance");
        return f;
      };
    return {
      load(v) {
        const module = H.modules[v];
        if (!module) return -1;
        const f = {
          e: null,
          data: 0,
          suspended: false,
          allow: false,
          buffer: 0,
          lastResume: 0,
        };
        const wasi = new WASI(
          ["oc"],
          [],
          [
            new OpenFile(new File([])),
            ConsoleStdout.lineBuffered(() => {}),
            ConsoleStdout.lineBuffered((x) => console.warn("O&C", x)),
            new PreopenDirectory("/", []),
          ],
        );
        const inst = new WebAssembly.Instance(module, {
          wasi_snapshot_preview1: wasi.wasiImport,
          env: {
            oc_yield() {
              if (!f.allow) return;
              const state = f.e.asyncify_get_state();
              if (state === 0) f.e.asyncify_start_unwind(f.data);
              else if (state === 2) f.e.asyncify_stop_rewind();
            },
          },
        });
        wasi.initialize(inst);
        f.e = inst.exports;
        f.data = f.e.malloc(262152);
        const view = new DataView(f.e.memory.buffer);
        view.setUint32(f.data, f.data + 8, true);
        view.setUint32(f.data + 4, f.data + 262152, true);
        f.buffer = f.e.malloc(8192);
        f.resume = () => {
          if (performance.now() - f.lastResume < 1) return;
          f.lastResume = performance.now();
          f.allow = true;
          if (f.suspended) f.e.asyncify_start_rewind(f.data);
          f.e.ocfw_start();
          if (f.e.asyncify_get_state() === 1) {
            f.e.asyncify_stop_unwind();
            f.suspended = true;
          } else f.suspended = false;
          f.allow = false;
        };
        const h = H.next++;
        H.handles.set(h, f);
        return h;
      },
      start(h) {
        get(h).resume();
      },
      stop(h) {
        H.handles.delete(h);
      },
      timers(h) {
        const f = get(h);
        f.resume();
        return f.e.ocfw_timers_running();
      },
      isrs(h, c, u) {
        const f = get(h);
        f.e.ocfw_run_isrs(c, u);
        f.resume();
      },
      pin(h, p, v) {
        get(h).e.ocfw_set_pin(p, v);
      },
      cv(h, c, v) {
        get(h).e.ocfw_set_cv_millivolts(c, v);
      },
      dac(h, c) {
        return get(h).e.ocfw_dac_millivolts(c);
      },
      frame(h, p) {
        const f = get(h);
        f.resume();
        const n = f.e.ocfw_frame(f.buffer);
        mem().set(new Uint8Array(f.e.memory.buffer, f.buffer, 1024), p);
        return n;
      },
      read(h, p) {
        const f = get(h);
        f.e.ocfw_eeprom_read(f.buffer);
        mem().set(new Uint8Array(f.e.memory.buffer, f.buffer, 8192), p);
      },
      write(h, p) {
        const f = get(h);
        new Uint8Array(f.e.memory.buffer, f.buffer, 8192).set(
          mem().subarray(p, p + 8192),
        );
        f.e.ocfw_eeprom_write(f.buffer);
      },
      name(h, p) {
        const f = get(h),
          ptr = f.e.ocfw_app_name(),
          data = new Uint8Array(f.e.memory.buffer);
        let n = 0;
        while (n < 255 && data[ptr + n]) n++;
        mem().set(data.subarray(ptr, ptr + n), p);
        return n;
      },
    };
  }
}
