/* Executes ROVE's unchanged Lua prelude/musicutil/scripts in an isolated Lua VM.
   Sources: src/apps/norns/{host.rs,lua/*}, assets/norns/code. Lua never runs on the UI thread. */
self.window = self;
importScripts("../vendor/fengari-web-0.1.4.js");
const { lua, lauxlib, lualib, to_luastring: S, to_jsstring: J } = fengari;
let grid = new Uint8Array(128),
  arc = new Uint8Array(256),
  gridDirty = false,
  arcDirty = false,
  rotation = 0;
let L = null,
  origin = 0,
  commands = [],
  frame = [],
  published = null,
  frames = 0,
  notes = 0,
  started = false,
  failed = false,
  clockTimer = null,
  lastFlush = 0;
function gridPoint(x, y) {
  let p =
    rotation === 1
      ? [15 - y, x]
      : rotation === 2
        ? [15 - x, 7 - y]
        : rotation === 3
          ? [y, 7 - x]
          : [x, y];
  return p[0] >= 0 && p[0] < 16 && p[1] >= 0 && p[1] < 8 ? p : null;
}
function gridScriptPoint(x, y) {
  return rotation === 1
    ? [y, 15 - x]
    : rotation === 2
      ? [15 - x, 7 - y]
      : rotation === 3
        ? [7 - y, x]
        : [x, y];
}
function push(v) {
  if (v == null) lua.lua_pushnil(L);
  else if (typeof v === "number") {
    if (Number.isInteger(v) && Math.abs(v) < 2147483648)
      lua.lua_pushinteger(L, v);
    else lua.lua_pushnumber(L, v);
  } else if (typeof v === "boolean") lua.lua_pushboolean(L, v);
  else if (typeof v === "string") lua.lua_pushstring(L, S(v));
  else if (Array.isArray(v)) {
    lua.lua_newtable(L);
    v.forEach((x, n) => {
      push(x);
      lua.lua_rawseti(L, -2, n + 1);
    });
  }
}
function val(n) {
  const t = lua.lua_type(L, n);
  if (t === lua.LUA_TNUMBER) return lua.lua_tonumber(L, n);
  if (t === lua.LUA_TBOOLEAN) return !!lua.lua_toboolean(L, n);
  if (t === lua.LUA_TSTRING) return J(lua.lua_tostring(L, n));
  if (t === lua.LUA_TTABLE) {
    const out = [];
    for (let k = 1; k <= lua.lua_rawlen(L, n); k++) {
      lua.lua_rawgeti(L, n, k);
      out.push(val(-1));
      lua.lua_pop(L, 1);
    }
    return out;
  }
  return null;
}
function table(name, entries) {
  lua.lua_newtable(L);
  Object.entries(entries).forEach(([key, fn]) => {
    lua.lua_pushjsfunction(L, (state) => {
      const main = L;
      L = state;
      try {
        const a = [];
        for (let k = 1; k <= lua.lua_gettop(L); k++) a.push(val(k));
        const v = fn(...a);
        if (v === undefined) return 0;
        if (v?.multi) {
          v.multi.forEach(push);
          return v.multi.length;
        }
        push(v);
        return 1;
      } finally {
        L = main;
      }
    });
    lua.lua_setfield(L, -2, S(key));
  });
  lua.lua_setglobal(L, S(name));
}
function error(message) {
  failed = true;
  postMessage({ type: "error", message: String(message) });
}
function exec(code, name = "browser-host") {
  const bytes = S(code);
  if (
    lauxlib.luaL_loadbuffer(L, bytes, bytes.length, S("@" + name)) !==
      lua.LUA_OK ||
    lua.lua_pcall(L, 0, 0, 0) !== lua.LUA_OK
  ) {
    const e = J(lua.lua_tostring(L, -1));
    lua.lua_pop(L, 1);
    throw Error(e);
  }
}
function call(name, ...args) {
  if (!L || failed) return;
  lua.lua_getglobal(L, S(name));
  if (lua.lua_type(L, -1) !== lua.LUA_TFUNCTION) {
    lua.lua_pop(L, 1);
    return;
  }
  args.forEach(push);
  if (lua.lua_pcall(L, args.length, 0, 0) !== lua.LUA_OK) {
    const e = J(lua.lua_tostring(L, -1));
    lua.lua_pop(L, 1);
    throw Error(e);
  }
}
function params() {
  lua.lua_getglobal(L, S("_px_params_list"));
  if (lua.lua_pcall(L, 0, 1, 0) !== lua.LUA_OK)
    throw Error("Parameters unavailable");
  const rows = val(-1);
  lua.lua_pop(L, 1);
  postMessage({ type: "params", rows });
}
function flush() {
  if (gridDirty) {
    postMessage({ type: "gridFrame", leds: Array.from(grid) });
    gridDirty = false;
  }
  if (arcDirty) {
    postMessage({ type: "arcFrame", leds: Array.from(arc) });
    arcDirty = false;
  }
  if (commands.length) {
    postMessage({ type: "commands", commands });
    commands = [];
  }
  if (published && performance.now() - lastFlush > 30) {
    postMessage({ type: "frame", commands: published, frames, notes });
    published = null;
    lastFlush = performance.now();
  }
}
function stop() {
  clearInterval(clockTimer);
  clockTimer = null;
  if (L) {
    try {
      call("cleanup");
    } catch (_) {}
    lua.lua_close(L);
    L = null;
  }
  postMessage({ type: "commands", commands: [["reset"]] });
  started = false;
}
async function load(m) {
  stop();
  failed = false;
  origin = performance.now();
  commands = [];
  frame = [];
  published = null;
  frames = notes = 0;
  grid.fill(0);
  arc.fill(0);
  gridDirty = arcDirty = true;
  rotation = 0;
  lastFlush = -Infinity;
  L = lauxlib.luaL_newstate();
  lualib.luaL_openlibs(L);
  // Bound Lua work per host call; an accidental infinite loop stops the script rather than freezing the device.
  lua.lua_sethook(
    L,
    (state) => {
      lauxlib.luaL_error(state, S("Lua instruction budget exceeded"));
    },
    lua.LUA_MASKCOUNT,
    50000000,
  );
  table("_px", {
    now: () => (performance.now() - origin) / 1000,
    print: (s) => postMessage({ type: "log", message: s }),
    error: (s) => error(s),
    engine: (name, ...a) => {
      if (name === "hz") notes++;
      commands.push(["engine", name, ...a]);
    },
    softcut: (name, ...a) => commands.push(["softcut", name, ...a]),
    audio: (name, ...a) => commands.push(["audio", name, ...a]),
    midi_out: (_port, data) => commands.push(["midi", ...data]),
    grid_connect: () => ({
      multi:
        rotation % 2
          ? [8, 16, "ROVE browser grid"]
          : [16, 8, "ROVE browser grid"],
    }),
    grid_led: (x, y, l) => {
      const point = gridPoint(x - 1, y - 1);
      if (point)
        grid[point[1] * 16 + point[0]] = Math.max(0, Math.min(15, l || 0));
      gridDirty = true;
    },
    grid_all: (level) => {
      grid.fill(level || 0);
      gridDirty = true;
    },
    grid_refresh: () => (gridDirty = true),
    grid_rotation: (r) => {
      rotation = (((r || 0) % 4) + 4) % 4;
      return { multi: rotation % 2 ? [8, 16] : [16, 8] };
    },
    arc_connect: () => ({ multi: [4, "ROVE browser arc"] }),
    arc_led: (n, x, l) => {
      if (n >= 1 && n <= 4)
        arc[(n - 1) * 64 + ((((x - 1) % 64) + 64) % 64)] = Math.max(
          0,
          Math.min(15, l || 0),
        );
      arcDirty = true;
    },
    arc_all: (level) => {
      arc.fill(level || 0);
      arcDirty = true;
    },
    arc_segment: (n, from, to, level) => {
      if (n < 1 || n > 4) return;
      while (to < from) to += Math.PI * 2;
      for (
        let k = Math.floor((from / (Math.PI * 2)) * 64);
        k <= Math.ceil((to / (Math.PI * 2)) * 64);
        k++
      )
        arc[(n - 1) * 64 + (((k % 64) + 64) % 64)] = level || 0;
      arcDirty = true;
    },
    arc_refresh: () => (arcDirty = true),
  });
  const methods = {};
  [
    "level",
    "line_width",
    "move",
    "move_rel",
    "line",
    "line_rel",
    "rect",
    "circle",
    "arc",
    "curve",
    "curve_rel",
    "close",
    "stroke",
    "fill",
    "pixel",
    "text",
    "text_right",
    "text_center",
  ].forEach((name) => (methods[name] = (...a) => frame.push([name, ...a])));
  methods.clear = () => {
    frame = [["clear"]];
  };
  methods.update = () => {
    published = frame.slice();
    frames++;
  };
  table("screen", methods);
  exec("_px.search_dirs = {}");
  exec(m.data.prelude, "ROVE/prelude.lua");
  exec(
    `package.preload['musicutil']=function() ${m.data.musicutil}\n end;package.preload['lib/musicutil']=package.preload['musicutil'];for n,g in pairs({util=util,controlspec=controlspec,paramset=paramset,tabutil=tab}) do package.preload[n]=function()return g end;package.preload['lib/'..n]=package.preload[n] end;_px_system_params(); function _web_midi(data) local d=midi.vports[1];if d and d.event then d.event(data) end end; function _web_param(n,d) params:delta(n,d) end;function _web_bang()params:bang()end;`,
  );
  exec(m.data.scripts[m.name], m.name + ".lua");
  call("init");
  call("redraw");
  started = true;
  params();
  flush();
  postMessage({ type: "ready", name: m.name });
  clockTimer = setInterval(() => {
    try {
      call("_px_tick", (performance.now() - origin) / 1000);
      flush();
    } catch (e) {
      error(e.message);
      clearInterval(clockTimer);
    }
  }, 5);
}
onmessage = async ({ data: m }) => {
  try {
    if (m.type === "load") await load(m);
    else if (m.type === "stop") stop();
    else if (m.type === "gridKey") {
      const p = gridScriptPoint(m.x - 1, m.y - 1);
      call("_px_grid_key", p[0] + 1, p[1] + 1, m.z);
    } else if (m.type === "arcDelta") call("_px_arc_delta", m.n, m.delta);
    else if (m.type === "arcKey") call("_px_arc_key", m.n, m.z);
    else if (m.type === "params") params();
    else if (m.type === "enc") {
      call("enc", m.n, m.delta);
      call("redraw");
      params();
      flush();
    } else if (m.type === "key") {
      call("key", m.n, m.z);
      flush();
    } else if (m.type === "midi") {
      call("_web_midi", m.data);
      flush();
    } else if (m.type === "param") {
      call("_web_param", m.n, m.delta);
      call("redraw");
      params();
      flush();
    }
  } catch (e) {
    error(e.message);
  }
};
