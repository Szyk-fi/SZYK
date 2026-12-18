/* Offline reference renderer, compiled against the pinned tangled sources. */
#include <stdio.h>
#define SK_BIRAMP_PRIV
#define SK_PHSCLK_PRIV
#define SK_REPHASOR_PRIV
#define SK_SPARSE_PRIV
#define SK_TSMP_PRIV
#define SK_CLKPHS_PRIV
#include "biramp.h"
#include "phsclk.h"
#include "phasewarp.h"
#include "bitosc.h"
#include "rephasor.h"
#include "sparse.h"
#include "tsmp.h"
#include "bezier.h"
#include "clkphs.h"

int main(void)
{
    float previous = 0, position = -1, flip_phase = 0;
    int flip = 0;
    sk_phsclk clock, one;
    sk_rephasor sync, free_run;
    sk_sparse sparse;
    sk_tsmp sample;
    sk_clkphs clock_phase;
    float table[] = {0, 0.75f, -0.5f, 1, -0.25f};
    sk_phsclk_init(&clock);
    sk_phsclk_init(&one);
    sk_phsclk_nticks(&one, 1);
    sk_rephasor_init(&sync);
    sk_rephasor_init(&free_run);
    sk_sparse_init(&sparse, 48000, 12345);
    sk_sparse_freq(&sparse, 18000);
    sk_tsmp_init(&sample, table, 5);
    sk_tsmp_rate(&sample, 0.5f);
    sk_clkphs_init(&clock_phase);
    for (int i = 0; i < 32; ++i) {
        float p = (i % 9) / 8.0f;
        float pos = ((i / 3) % 5) / 4.0f;
        float warp = ((i % 5) - 2) * 0.5f;
        float scale = i < 16 ? 1.5f : 0.75f;
        sk_rephasor_scale(&sync, scale);
        sk_rephasor_scale(&free_run, scale);
        /* width 31 avoids the original signed left shift into bit 31. */
        printf("%d,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g\n",
               i,
               sk_biramp_stateless(p, pos),
               sk_biramp_stateful(p, pos, &previous, &position),
               sk_biramp_flipper(p, &flip_phase, &flip),
               sk_phasewarp_tick(p, warp),
               sk_phsclk_tick(&clock, p),
               sk_phsclk_tick(&one, p),
               sk_bitosc_tick(p, 0x456789abUL, 31),
               sk_sparse_tick(&sparse),
               sk_rephasor_tick(&sync, p),
               sk_rephasor_tick_nosync(&free_run, p),
               sk_tsmp_tick(&sample, i == 2 || i == 15),
               sk_bezier_tick((i % 17) / 16.0f, 0.25f, 0.75f));
        /* Clock phase has intentional different semantics in ROVE. */
        (void)sk_clkphs_tick(&clock_phase, i % 8 == 0);
    }
    return 0;
}
