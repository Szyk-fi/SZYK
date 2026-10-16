/* Audio sink only: native DSP and UI work run in the dedicated native worker. */
// 256-frame blocks (5.3 ms): short enough that a pad press is heard within a couple of blocks.
const BLOCK = 256;
class RoveNativeOutput extends AudioWorkletProcessor {
  constructor() {
    super();
    this.queue = [];
    this.offset = 0;
    this.muted = false;
    this.input = new Float32Array(BLOCK);
    this.inputAt = 0;
    this.underruns = 0;
    this.started = false;
    this.port.onmessage = ({ data: m }) => {
      if (m.type === "mute") this.muted = m.value;
      if (m.type === "pcm") {
        this.queue.push(m.data);
        this.started = true;
      }
      if (m.type === "flush") {
        this.queue = [];
        this.started = false;
      }
    };
  }
  process(inputs, outputs) {
    const first = outputs[0]?.[0];
    if (!first) return true;
    const frames = first.length;
    for (let i = 0; i < frames; i++) {
      const block = this.queue[0];
      for (let n = 0; n < outputs.length; n++) {
        const out = outputs[n];
        if (out[0])
          out[0][i] = this.muted ? 0 : block?.[n]?.[this.offset * 2] || 0;
        if (out[1])
          out[1][i] = this.muted ? 0 : block?.[n]?.[this.offset * 2 + 1] || 0;
      }
      this.input[this.inputAt++] = inputs[0]?.[0]?.[i] || 0;
      if (block) {
        this.offset++;
        if (this.offset === BLOCK) {
          this.queue.shift();
          this.offset = 0;
        }
      } else if (this.started) this.underruns++;
      if (this.inputAt === BLOCK) {
        const input = this.input;
        this.input = new Float32Array(BLOCK);
        this.inputAt = 0;
        this.port.postMessage(
          { type: "need", input, underruns: this.underruns },
          [input.buffer],
        );
      }
    }
    return true;
  }
}
registerProcessor("rove-native-output", RoveNativeOutput);
// Same final soft limiter as the desktop MixBus; no compressor over the apps.
class RoveNativeMaster extends AudioWorkletProcessor {
  process(inputs, outputs) {
    for (let c = 0; c < outputs[0].length; c++) {
      const out = outputs[0][c],
        input = inputs[0]?.[c];
      for (let n = 0; n < out.length; n++) out[n] = Math.tanh(input?.[n] || 0);
    }
    return true;
  }
}
registerProcessor("rove-native-master", RoveNativeMaster);
