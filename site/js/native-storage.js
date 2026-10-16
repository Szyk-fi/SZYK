/* Local-only filesystem persistence. Audio and settings never leave this browser. */
(() => {
  const N = window.ROVE.native;
  let dbPromise;
  const db = () =>
    dbPromise ||
    (dbPromise = new Promise((resolve, reject) => {
      const r = indexedDB.open("rove-native-files", 1);
      r.onupgradeneeded = () => r.result.createObjectStore("files");
      r.onsuccess = () => resolve(r.result);
      r.onerror = () => reject(r.error);
    }));
  N.restore = async () => {
    try {
      const d = await db();
      return await new Promise((resolve, reject) => {
        const r = d.transaction("files").objectStore("files").get("filesystem");
        r.onsuccess = () => resolve(r.result || []);
        r.onerror = () => reject(r.error);
      });
    } catch (e) {
      console.warn("ROVE local storage unavailable", e);
      return [];
    }
  };
  N.persist = async (files) => {
    try {
      const d = await db();
      await new Promise((resolve, reject) => {
        const t = d.transaction("files", "readwrite");
        t.objectStore("files").put(files, "filesystem");
        t.oncomplete = resolve;
        t.onerror = () => reject(t.error);
      });
      N.saved = true;
    } catch (e) {
      N.status =
        "Local storage is full or unavailable; download your saves before closing.";
    }
  };
  N.microphone = async () => {
    await N.start();
    if (N.mic) {
      N.mic.getTracks().forEach((t) => t.stop());
      N.mic = null;
      N.connectAudio("");
      return;
    }
    const stream = await navigator.mediaDevices.getUserMedia({
      audio: {
        echoCancellation: false,
        noiseSuppression: false,
        autoGainControl: false,
      },
    });
    N.mic = stream;
    if (N.source) {
      N.source.disconnect(N.node);
      N.source = null;
    }
    N.micNode = window.ROVE.audio.ctx.createMediaStreamSource(stream);
    N.micNode.connect(N.node);
    N.source = N.micNode;
    N.sourceName = "Microphone / line input";
  };
})();
