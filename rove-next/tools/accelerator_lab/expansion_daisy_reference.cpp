/* Offline reference renderer for reviewed native DaisySP modules. */
#include <cstdio>
#include "decimator.h"
#include "wavefolder.h"
#include "limiter.h"
#include "tremolo.h"

int main() {
    daisysp::Decimator dec;
    dec.Init();
    dec.SetDownsampleFactor(0.25f);
    dec.SetBitsToCrush(6);
    daisysp::Wavefolder folder;
    folder.Init();
    folder.SetGain(-3.0f);
    folder.SetOffset(0.25f);
    daisysp::Limiter limiter;
    limiter.Init();
    daisysp::Tremolo tremolo;
    tremolo.Init(48000);
    tremolo.SetFreq(6000);
    tremolo.SetDepth(0.75f);
    for (int i = 0; i < 32; ++i) {
        float x = ((i % 9) - 4) * 0.125f;
        float limited = x;
        limiter.ProcessBlock(&limited, 1, 4.0f);
        std::printf("%d,%.9g,%.9g,%.9g,%.9g\n", i, dec.Process(x), folder.Process(x),
                    limited, tremolo.Process(x));
    }
}
