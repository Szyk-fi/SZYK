// Reference run for the Kammerl Clouds golden test (src/apps/clouds.rs). It drives the vendored kclouds::GranularProcessor
// (Julius Kammerl's Clouds, MIT) the way the firmware's clouds/clouds.cc does (Init with the two buffers, Process then
// Prepare in blocks of 32, parameters written into mutable_parameters() from the panel as clouds/cv_scaler.cc does for the
// Kammerl player) WITHOUT vendor/bridge/clouds_kammerl_bridge.cc, so the test compares the app's path with an independent
// build. Build + regenerate: tools/golden/clouds_kammerl_make.sh
// Input (stdin), one case per line: mode position size pitch_semitones density texture dry_wet spread feedback reverb
//   (all x1000 except mode) freeze calls
// The input is a fixed integer-derived sawtooth; the trigger is high for the first 4 of every 16 calls. Output: the line,
// "|", min, max (x1e4) and the FNV-1a hash of every output sample's bits.
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <vector>
#include "kclouds/dsp/granular_processor.h"
#include "kstmlib/utils/random.h"

int main() {
  int mode, v[9], freeze, calls;
  while (scanf("%d %d %d %d %d %d %d %d %d %d %d %d", &mode, &v[0], &v[1], &v[2], &v[3], &v[4], &v[5], &v[6], &v[7], &v[8], &freeze, &calls) == 12) {
    std::vector<uint8_t> large(118784), small(65536 - 128);
    stmlib::Random::Seed(1);
    static clouds::GranularProcessor proc;
    memset(&proc, 0, sizeof(proc));
    new (&proc) clouds::GranularProcessor();
    proc.Init(large.data(), large.size(), small.data(), small.size());
    proc.set_num_channels(2);
    proc.set_low_fidelity(false);
    proc.set_playback_mode(clouds::PLAYBACK_MODE_GRANULAR);
    proc.Prepare();
    proc.set_playback_mode(static_cast<clouds::PlaybackMode>(mode));
    uint64_t hash = 1469598103934665603ULL;
    float mn = 1e9f, mx = -1e9f;
    long t = 0;
    for (int c = 0; c < calls; ++c) {
      float position = v[0] / 1000.0f, size = v[1] / 1000.0f, pitch = v[2] / 1000.0f, density = v[3] / 1000.0f, texture = v[4] / 1000.0f;
      float dry_wet = v[5] / 1000.0f, spread = v[6] / 1000.0f, feedback = v[7] / 1000.0f, reverb = v[8] / 1000.0f;
      bool trigger = (c % 16) < 4;
      clouds::Parameters* p = proc.mutable_parameters();
      p->position = position; p->size = size; p->pitch = pitch; p->density = density; p->texture = texture;
      p->dry_wet = dry_wet; p->stereo_spread = spread; p->feedback = feedback; p->reverb = reverb;
      p->freeze = freeze != 0; p->trigger = trigger; p->gate = trigger;
      p->kammerl.probability = dry_wet; p->kammerl.clock_divider = spread; p->kammerl.pitch_mode = feedback; p->kammerl.distortion = reverb;
      p->kammerl.slice_selection = 0.0f;
      p->kammerl.slice_modulation = std::min(1.0f, std::max(0.0f, texture));
      p->kammerl.size_modulation = std::min(1.0f, std::max(0.0f, density));
      p->kammerl.pitch = std::min(1.0f, std::max(0.0f, (pitch + 48.0f) / 96.0f));
      p->granular.use_deterministic_seed = false;
      clouds::ShortFrame in[32], out[32];
      for (int i = 0; i < 32; ++i, ++t) {
        float x = (static_cast<int>((t * 37) % 200) - 100) / 200.0f;
        in[i].l = static_cast<short>(x * 32767.0f);
        in[i].r = static_cast<short>(x * 32767.0f);
      }
      proc.Process(in, out, 32);
      proc.Prepare();
      for (int i = 0; i < 32; ++i) {
        for (int ch = 0; ch < 2; ++ch) {
          float y = (ch ? out[i].r : out[i].l) / 32768.0f;
          uint32_t bits; memcpy(&bits, &y, 4);
          for (int k = 0; k < 4; ++k) { hash ^= (bits >> (8 * k)) & 0xff; hash *= 1099511628211ULL; }
          mn = std::min(mn, y); mx = std::max(mx, y);
        }
      }
    }
    printf("%d", mode);
    for (int k = 0; k < 9; ++k) printf(" %d", v[k]);
    printf(" %d %d | %d %d %016llx\n", freeze, calls, (int)lrintf(mn * 10000), (int)lrintf(mx * 10000), (unsigned long long)hash);
  }
  return 0;
}
