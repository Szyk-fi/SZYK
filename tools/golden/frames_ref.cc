// Reference run for the Frames golden test (src/apps/frames.rs): the vendored frames::Keyframer and
// frames::PolyLfo driven DIRECTLY (no vendor/bridge wrapper, no UI code), from the scenario in
// tests/golden/frames_cases.in:
//   K t v0 v1 v2 v3   AddKeyframe(timestamp t, values)
//   E c v             channel c easing = (EasingCurve)(v * 6 >> 16)      (what the easing edit mode stores)
//   R c v             channel c response = v >> 8                       (what the response edit mode stores)
//   S                 sweep: Evaluate(f) for f = 0, 97, 194 ... 65535, hash dac codes + levels
//   P shape spread shape_spread coupling frequency n    poly LFO: n renders, hash the dac codes
// Output: one line per S / P.  Build: tools/golden/make_golden.sh
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <new>
#include "frames/keyframer.h"
#include "frames/poly_lfo.h"
using namespace frames;
static uint64_t mix(uint64_t h, uint32_t v) { h ^= v & 0xffff; return h * 1099511628211ULL; }
int main() {
  alignas(Keyframer) static unsigned char kstorage[sizeof(Keyframer)];
  memset(kstorage, 0, sizeof(kstorage));  // a firmware global: zeroed
  Keyframer& k = *new (kstorage) Keyframer();
  k.Init();  // -DTEST: no storage; set up what Keyframer::Init does for a fresh module
  for (int i = 0; i < 4; ++i) { k.mutable_settings(i)->easing_curve = EASING_CURVE_LINEAR; k.mutable_settings(i)->response = 0; }
  k.Clear();
  char op;
  while (scanf(" %c", &op) == 1) {
    if (op == 'K') {
      unsigned t, v[4];
      scanf("%u %u %u %u %u", &t, &v[0], &v[1], &v[2], &v[3]);
      uint16_t vals[4] = {(uint16_t)v[0], (uint16_t)v[1], (uint16_t)v[2], (uint16_t)v[3]};
      k.AddKeyframe(t, vals);
    } else if (op == 'E') {
      unsigned c, v; scanf("%u %u", &c, &v);
      k.mutable_settings(c)->easing_curve = static_cast<EasingCurve>(v * 6 >> 16);
    } else if (op == 'R') {
      unsigned c, v; scanf("%u %u", &c, &v);
      k.mutable_settings(c)->response = v >> 8;
    } else if (op == 'S') {
      uint64_t h = 1469598103934665603ULL;
      int fired = 0;
      int16_t prev_pos = -2, prev_near = -2; bool can = false;
      for (int f = 0; f <= 65535; f += 97) {
        k.Evaluate(f);
        for (int i = 0; i < 4; ++i) { h = mix(h, k.dac_code(i)); h = mix(h, k.level(i)); }
        for (int i = 0; i < 3; ++i) h = mix(h, k.color()[i]);
        if (prev_pos != k.position()) { prev_pos = k.position(); if (can) { ++fired; can = false; } }
        if (prev_near != k.nearest_keyframe()) { prev_near = k.nearest_keyframe(); can = true; }
      }
      printf("S %zu %d %016llx\n", (size_t)k.num_keyframes(), fired, (unsigned long long)h);
    } else if (op == 'P') {
      unsigned shape, spread, ss, coupling; int freq, n;
      scanf("%u %u %u %u %d %d", &shape, &spread, &ss, &coupling, &freq, &n);
      // Firmware globals start zeroed and Init() leaves some state alone: start every run from zeroes.
      alignas(PolyLfo) static unsigned char storage[sizeof(PolyLfo)];
      memset(storage, 0, sizeof(storage));
      PolyLfo& p = *new (storage) PolyLfo();
      p.Init();
      p.set_shape(shape); p.set_spread(spread); p.set_shape_spread(ss); p.set_coupling(coupling);
      uint64_t h = 1469598103934665603ULL;
      for (int i = 0; i < n; ++i) { p.Render(freq); for (int c = 0; c < 4; ++c) h = mix(h, p.dac_code(c)); h = mix(h, p.level(0)); }
      printf("P %016llx\n", (unsigned long long)h);
    }
  }
}
