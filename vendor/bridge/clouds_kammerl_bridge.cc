// C ABI wrapper around Julius Kammerl's Clouds (Beat-Repeat + Spectral Clouds, 2017; MIT, (c) Emilie Gillet and Julius
// Kammerl; vendored in vendor/alt/kammerl/kclouds with its own 2017 stmlib, namespace `clouds` renamed `kclouds` by -D so it
// links beside the stock engine). Same shape as clouds_bridge.cc. What it adds on top of the stock bridge is the mapping the
// firmware's cv_scaler.cc does from the panel to the Kammerl-specific parameters (probability, clock divider, pitch mode,
// distortion, slice selection and modulation, size modulation, pitch); it has no DSP of its own.
// (stock text follows) wrapper around Clouds, so it
// can be called from Rust via a plain extern "C" boundary.
//
// Buffer sizes (118784 + 65536-128 bytes) and the Process()-then-Prepare() call order are the firmware's (clouds/clouds.cc).

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <vector>

// Read-only access to the granular player's grains for the screen's
// visualiser (nothing here writes to the DSP's state).
#define private public
#define protected public
#include "kclouds/dsp/granular_processor.h"
#undef private
#undef protected

#include "kstmlib/utils/random.h"

namespace {

const size_t kLargeBufferSize = 118784;
const size_t kSmallBufferSize = 65536 - 128;

struct Handle {
  clouds::GranularProcessor processor;
  std::vector<uint8_t> large_buffer;
  std::vector<uint8_t> small_buffer;
};

}  // namespace

extern "C" {

// Seeds the firmware's random generator (one per thread: see vendor/alt/PATCHES.md), for the reference test.
void cloudsk_seed(uint32_t seed) { stmlib::Random::Seed(seed); }

void* cloudsk_processor_create() {
  Handle* h = new Handle();
  h->large_buffer.resize(kLargeBufferSize);
  h->small_buffer.resize(kSmallBufferSize);
  h->processor.Init(
      h->large_buffer.data(), h->large_buffer.size(),
      h->small_buffer.data(), h->small_buffer.size());
  h->processor.set_num_channels(2);
  h->processor.set_low_fidelity(false);
  h->processor.set_playback_mode(clouds::PLAYBACK_MODE_GRANULAR);
  h->processor.Prepare();
  return h;
}

void cloudsk_processor_destroy(void* handle) {
  delete static_cast<Handle*>(handle);
}

// `in`/`out` are interleaved stereo float (L, R, L, R, ...), -1..1
// range, `num_frames` frames long, at Clouds' fixed internal 32kHz --
// the Rust side resamples to the device's actual rate. `num_frames` may
// be any length; internally chunked into kMaxBlockSize (32) pieces,
// since GranularProcessor's own scratch buffers are sized for exactly
// that.
void cloudsk_processor_render(
    void* handle,
    int playback_mode,
    float position,
    float size,
    float pitch,
    float density,
    float texture,
    float dry_wet,
    float stereo_spread,
    float feedback,
    float reverb,
    int freeze,
    int trigger,
    int reverse,
    const float* in_interleaved,
    float* out_interleaved,
    int num_frames) {
  Handle* h = static_cast<Handle*>(handle);

  clouds::PlaybackMode mode = static_cast<clouds::PlaybackMode>(
      playback_mode < 0 || playback_mode >= clouds::PLAYBACK_MODE_LAST
          ? 0
          : playback_mode);
  h->processor.set_playback_mode(mode);

  clouds::Parameters* p = h->processor.mutable_parameters();
  p->position = position;
  p->size = size;
  p->pitch = pitch;
  p->density = density;
  p->texture = texture;
  p->dry_wet = dry_wet;
  p->stereo_spread = stereo_spread;
  p->feedback = feedback;
  p->reverb = reverb;
  (void)reverse;  // the 2017 Clouds has no grain Reverse
  // cv_scaler.cc: the four blend parameters feed the Kammerl player, the texture pot is the slice modulation, the density pot
  // the size modulation and the pitch pot (centred) the playback pitch. The texture CV (slice selection) has no jack here.
  p->kammerl.probability = dry_wet;
  p->kammerl.clock_divider = stereo_spread;
  p->kammerl.pitch_mode = feedback;
  p->kammerl.distortion = reverb;
  p->kammerl.slice_selection = 0.0f;
  p->kammerl.slice_modulation = std::min(1.0f, std::max(0.0f, texture));
  p->kammerl.size_modulation = std::min(1.0f, std::max(0.0f, density));
  p->kammerl.pitch = std::min(1.0f, std::max(0.0f, (pitch + 48.0f) / 96.0f));
  p->granular.use_deterministic_seed = false;
  p->freeze = freeze != 0;
  p->trigger = trigger != 0;
  p->gate = trigger != 0;

  int remaining = num_frames;
  const float* src = in_interleaved;
  float* dst = out_interleaved;
  while (remaining > 0) {
    int chunk = remaining > static_cast<int>(clouds::kMaxBlockSize)
        ? static_cast<int>(clouds::kMaxBlockSize)
        : remaining;
    clouds::ShortFrame in_frames[clouds::kMaxBlockSize];
    clouds::ShortFrame out_frames[clouds::kMaxBlockSize];
    for (int i = 0; i < chunk; i++) {
      in_frames[i].l = static_cast<short>(src[i * 2 + 0] * 32767.0f);
      in_frames[i].r = static_cast<short>(src[i * 2 + 1] * 32767.0f);
    }
    h->processor.Process(in_frames, out_frames, chunk);
    h->processor.Prepare();
    for (int i = 0; i < chunk; i++) {
      dst[i * 2 + 0] = out_frames[i].l / 32768.0f;
      dst[i * 2 + 1] = out_frames[i].r / 32768.0f;
    }
    src += chunk * 2;
    dst += chunk * 2;
    remaining -= chunk;
  }
}

// What the granular player is doing right now, for the screen. Writes up to
// `max_grains` grains of 5 floats each into `out`:
//   position in the buffer 0..1, length as a fraction of the buffer,
//   age 0..1, pan 0 (left)..1 (right), gain.
// Returns how many. Only the Granular mode plays grains; the other modes
// report none.
int cloudsk_processor_grains(void* handle, float* out, int max_grains) {
  Handle* h = static_cast<Handle*>(handle);
  if (h->processor.playback_mode() != clouds::PLAYBACK_MODE_GRANULAR) return 0;
  float size = static_cast<float>(h->processor.buffer_16_[0].size());
  if (size < 1.0f) return 0;
  int n = 0;
  for (int i = 0; i < clouds::kMaxNumGrains && n < max_grains; ++i) {
    const clouds::Grain& g = h->processor.player_.grains_[i];
    if (!g.active_) continue;
    float total = g.gain_l_ + g.gain_r_;
    float* o = out + n * 5;
    o[0] = std::min(1.0f, std::max(0.0f, g.first_sample_ / size));
    o[1] = std::min(1.0f, std::max(0.0f, (g.envelope_phase_increment_ > 0.0f ? 2.0f / g.envelope_phase_increment_ : 0.0f) / size));
    o[2] = std::min(1.0f, std::max(0.0f, g.envelope_phase_ * 0.5f));
    o[3] = total > 0.0f ? g.gain_r_ / total : 0.5f;
    o[4] = std::max(g.gain_l_, g.gain_r_);
    ++n;
  }
  return n;
}

}  // extern "C"
