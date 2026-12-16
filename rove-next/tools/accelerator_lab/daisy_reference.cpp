#include "dsp.h"
#include "formantosc.h"
#include "vosim.h"
#include "sampleratereducer.h"
#include "crossfade.h"
#include "soap.h"
#include "fir.h"
#include "autowah.h"
#include "fractal_noise.h"
#include <cstdio>

int main() {
    using namespace daisysp;
    FormantOscillator formant;
    formant.Init(48000.f); formant.SetCarrierFreq(6000.f);
    formant.SetFormantFreq(9000.f); formant.SetPhaseShift(.125f);
    VosimOscillator vosim;
    vosim.Init(48000.f); vosim.SetFreq(6000.f); vosim.SetForm1Freq(9000.f);
    vosim.SetForm2Freq(3000.f); vosim.SetShape(.25f);
    SampleRateReducer reducer;
    reducer.Init(); reducer.SetFreq(.375f);
    Soap soap;
    soap.Init(48000.f); soap.SetCenterFreq(4000.f); soap.SetFilterBandwidth(1200.f);
    float taps[] = {.25f, .5f, -.125f, .375f};
    FIR<4,1> fir; fir.Init(taps, 4, true);
    for (int i=0; i<24; ++i) {
        float in = ((i % 7)-3)*.125f;
        soap.Process(i==0?1.f:0.f);
        std::printf("sample,%d,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g\n",i,
            formant.Process(),vosim.Process(),reducer.Process(in),
            soap.Bandpass(),soap.Bandreject(),fir.Process(i==0?1.f:0.f));
    }
    for (int law=0; law<4; ++law) {
        CrossFade fade; fade.Init(law);
        for (int i=0; i<=4; ++i) {
            fade.SetPos(.25f*i);
            float zero=0.f,one=1.f;
            std::printf("fade,%d,%d,%.9g,%.9g\n",law,i,fade.Process(one,zero),fade.Process(zero,one));
        }
    }
    Autowah wah; wah.Init(48000.f);
    wah.SetWah(.75f); wah.SetLevel(.6f); wah.SetDryWet(80.f);
    for (int i=0; i<4096; ++i) {
        const float input = i<2048 ? .5f : -.25f;
        float out = wah.Process(input);
        if (i==0 || i==63 || i==127 || i==255 || i==511 || i==1023 || i==2047 || i==2111 || i==4095)
            std::printf("wah,%d,%.9g\n",i,out);
    }
}
