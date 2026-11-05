// Reference run for the qiemem Stages golden test (src/apps/stages.rs). It drives the vendored qstages::SegmentGenerator
// (qiemem's Stages firmware, MIT) directly, the way stages/stages.cc and chain_state.cc do (zeroed generator, Init with
// the mode, Configure for the group, set_segment_parameters per segment, Process in blocks of 8 gate flags), WITHOUT
// vendor/bridge/qstages_bridge.cc, so the test compares the Rust app's path with an independent build.
// Build + regenerate: tools/golden/qstages_make.sh
// Input (stdin), one case per line:
//   advanced trig n  then per segment: type loop bipolar range scale reset slider_milli pot_milli cv_milli   then period width blocks
// (gate high for the first `width` of every `period` samples). Output: the same line, then "|", min, max (as 1e-4 integers)
// and the FNV-1a hash of every value sample's bits.
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <new>
#include "qstages/qstmlib/utils/random.h"
#include "qstages/segment_generator.h"
#include "stmlib/dsp/hysteresis_quantizer.h"
#include "stmlib/utils/gate_flags.h"

static float Clamp(float v, float lo, float hi) { return v < lo ? lo : (v > hi ? hi : v); }

int main() {
  int advanced, trig, n;
  while (scanf("%d %d %d", &advanced, &trig, &n) == 3) {
    int v[8][9];
    for (int i = 0; i < n; ++i)
      for (int k = 0; k < 9; ++k) scanf("%d", &v[i][k]);
    int period, width, blocks;
    scanf("%d %d %d", &period, &width, &blocks);
    alignas(stages::SegmentGenerator) static unsigned char storage[sizeof(stages::SegmentGenerator)];
    static stmlib::HysteresisQuantizer2 quant[stages::kMaxNumSegments + 8];
    memset(storage, 0, sizeof(storage));
    memset(quant, 0, sizeof(quant));
    stmlib::Random::Seed(1);
    stages::SegmentGenerator* g = new (storage) stages::SegmentGenerator();
    g->Init(advanced ? stages::MULTI_MODE_STAGES_ADVANCED : stages::MULTI_MODE_STAGES, quant);
    stages::segment::Configuration cfg[8];
    for (int i = 0; i < n; ++i) {
      cfg[i].type = static_cast<stages::segment::Type>(v[i][0]);
      cfg[i].loop = v[i][1] != 0;
      cfg[i].bipolar = v[i][2] != 0;
      cfg[i].range = static_cast<stages::segment::FreqRange>(v[i][3]);
      cfg[i].quant_scale = v[i][4];
      cfg[i].reset_on_gate = v[i][5] != 0;
    }
    g->Configure(trig != 0, cfg, n);
    for (int i = 0; i < n; ++i) {
      float slider = v[i][6] / 1000.0f, pot = v[i][7] / 1000.0f, cv = v[i][8] / 1000.0f;
      // chain_state.h: only a looping Step segment that attenuates (advanced mode) scales its CV by the pot.
      bool att = i == 0 && g->needs_attenuation();
      float primary = (cfg[i].type != stages::segment::TYPE_RAMP && cfg[i].type != stages::segment::TYPE_TURING && att)
                          ? Clamp(pot * cv + slider, -1.0f, 1.999995f)
                          : Clamp(cv + slider, -1.0f, 1.999995f);
      g->set_segment_parameters(i, primary, pot, cv, slider);
    }
    stmlib::GateFlags previous = stmlib::GATE_FLAG_LOW;
    uint64_t hash = 1469598103934665603ULL;
    float mn = 1e9f, mx = -1e9f;
    long t = 0;
    for (int b = 0; b < blocks; ++b) {
      stmlib::GateFlags flags[8];
      for (int i = 0; i < 8; ++i, ++t) {
        previous = stmlib::ExtractGateFlags(previous, period > 0 && (t % period) < width);
        flags[i] = previous;
      }
      stages::SegmentGenerator::Output out[8];
      g->Process(flags, out, 8);
      for (int i = 0; i < 8; ++i) {
        uint32_t bits;
        memcpy(&bits, &out[i].value, 4);
        for (int k = 0; k < 4; ++k) { hash ^= (bits >> (8 * k)) & 0xff; hash *= 1099511628211ULL; }
        if (out[i].value < mn) mn = out[i].value;
        if (out[i].value > mx) mx = out[i].value;
      }
    }
    printf("%d %d %d", advanced, trig, n);
    for (int i = 0; i < n; ++i) { printf(" "); for (int k = 0; k < 9; ++k) printf(k ? " %d" : "%d", v[i][k]); }
    printf(" %d %d %d | %d %d %016llx\n", period, width, blocks, (int)lrintf(mn * 10000), (int)lrintf(mx * 10000), (unsigned long long)hash);
  }
  return 0;
}
