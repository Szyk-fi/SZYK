/* Browser-local audio library. Files stay in this tab; no uploads or server sample access. */
(() => {
  "use strict";
  const R = window.ROVE,
    A = R.audio;
  R.library = {
    entries: [],
    pending: false,
    status: "Load audio from your device",
    seen: new Set(),
    version: 0,
    choose(callback) {
      const input = document.createElement("input");
      input.type = "file";
      input.accept = "audio/*,.wav,.aif,.aiff,.flac,.mp3,.ogg,.m4a";
      input.multiple = true;
      input.addEventListener("change", async () => {
        this.pending = true;
        let added = 0,
          duplicates = 0,
          errors = 0;
        try {
          for (const f of input.files) {
            try {
              if (f.size > 100 * 1024 * 1024)
                throw Error("File exceeds 100 MB");
              const bytes = await f.arrayBuffer();
              const hash = Array.from(
                new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)),
              )
                .map((x) => x.toString(16).padStart(2, "0"))
                .join("");
              if (this.seen.has(hash)) {
                duplicates++;
                continue;
              }
              if (!A.ctx) A.init();
              const buffer = await A.ctx.decodeAudioData(bytes);
              this.seen.add(hash);
              const e = {
                name: f.name,
                buffer,
                id: hash,
                duration: buffer.duration,
              };
              this.entries.push(e);
              this.version++;
              added++;
              if (callback) callback(e);
            } catch (e) {
              errors++;
              console.warn("Audio import:", f.name, e.message);
            }
          }
        } finally {
          this.pending = false;
          this.status = `${added} added · ${duplicates} duplicates · ${errors} unsupported`;
          input.remove();
        }
      });
      input.click();
    },
    play(e, dest, options = {}) {
      if (!e || !A.ctx) return null;
      const s = A.ctx.createBufferSource(),
        g = A.gain(options.level ?? 0.75);
      s.buffer = e.buffer;
      s.loop = !!options.loop;
      s.playbackRate.value = options.rate ?? 1;
      s.connect(g);
      g.connect(dest);
      s.start(
        options.when ?? A.T() + 0.003,
        options.start ?? 0,
        options.duration,
      );
      let ended = false;
      s.onended = () => {
        ended = true;
        g.disconnect();
        s.disconnect();
      };
      return {
        stop() {
          if (ended) return;
          try {
            s.stop();
          } catch (_) {}
        },
        setLevel(v){g.gain.setTargetAtTime(v,A.T(),.02);},
        source: s,
      };
    },
  };
})();
