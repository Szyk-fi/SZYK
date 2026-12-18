/* Offline reference renderer against exact source C translation units. */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include "soundpipe.h"
#define SK_ENVAR_PRIV
#include "envar.h"
#define SK_SHELF_PRIV
#include "shelf.h"
#include "gen.h"
#include "vowshape.h"
#include "swell.h"

/* Original allocator ABI, isolated harness implementation. Only initialization
 * uses it, and none of it is part of the ROVE runtime. */
int sp_auxdata_alloc(sp_auxdata *aux, size_t size) {
    aux->size = size;
    aux->ptr = calloc(1, size);
    return aux->ptr ? SP_OK : SP_NOT_OK;
}
int sp_auxdata_free(sp_auxdata *aux) {
    free(aux->ptr);
    aux->ptr = NULL;
    aux->size = 0;
    return SP_OK;
}

int main(void) {
    sp_data data = {0};
    data.sr = 48000;
    float reverse_memory[8] = {0};
    sp_reverse rev = {0};
    rev.buf.ptr = reverse_memory;
    rev.bufsize = 8;
    float sample[] = {0.0f, .125f, .25f, .375f, .5f, .625f, .75f, .875f};
    float markers[] = {0, 3, 5};
    sp_ftbl slices = {.size = 3, .tbl = markers};
    sp_ftbl buffer = {.size = 8, .tbl = sample};
    sp_slice slice = {0};
    sp_slice_init(&data, &slice, &slices, &buffer);
    float wave0[4] = {0, 1, 0, -1}, wave1[4] = {1, 0, -1, 0};
    sp_ftbl first = {.size = 4, .lobits = 22, .lomask = 0x3fffff, .lodiv = 1.0f/4194304.0f,
                    .sicvt = 16777216.0f/48000.0f, .tbl = wave0};
    sp_ftbl second = first;
    second.tbl = wave1;
    sp_ftbl *tables[] = {&first, &second};
    sp_oscmorph morph = {0};
    sp_oscmorph_init(&data, &morph, tables, 2, 0);
    morph.freq = 6000;
    morph.amp = 1;
    sp_panst pan = {0};
    sp_panst_init(&data, &pan);
    sk_envar gate = {0};
    sk_envar_init(&gate, 48000);
    sk_envar_attack(&gate, log(1000) / (-log(0.5) * 48000));
    sk_envar_release(&gate, log(1000) / (-log(0.75) * 48000));
    sk_shelf low = {0}, high = {0};
    sk_shelf_init(&low, 48000);
    sk_shelf_init(&high, 48000);
    sk_shelf_frequency(&low, 4800);
    sk_shelf_frequency(&high, 4800);
    sk_shelf_gain(&low, 6);
    sk_shelf_gain(&high, 6);
    float sine[32] = {0}, saw[32] = {0}, harmonic[32] = {0}, line[32] = {0}, profile[36] = {0};
    float diameters[] = {.25f,.5f,.75f,1,1.25f,1.5f,1.75f,2};
    sk_gen_sine(sine, 32);
    sk_gen_saw(saw, 32);
    sk_gen_sinesum(harmonic, 32, "1 0.5 0.25", 1);
    if(sk_gen_line(line, 32, "0 0 16 1 32 -1")) return 1;
    sk_vowshape_drm(profile, 36, diameters);
    for(int i = 0; i < 32; ++i) {
        float x = ((i % 9) - 4) * .125f;
        float r, sl, m, l, rr;
        float trig = i == 0 || i == 7 || i == 14;
        if(trig) slice.id = i / 7;
        sp_reverse_compute(&data, &rev, &x, &r);
        sp_slice_compute(&data, &slice, &trig, &sl);
        morph.wtpos = (i % 5) * .25f;
        sp_oscmorph_compute(&data, &morph, &x, &m);
        pan.pan = ((i % 9) - 4) * .25f;
        sp_panst_compute(&data, &pan, &x, &x, &l, &rr);
        float envelope = sk_envar_tick(&gate, i % 8 < 4);
        float lo = sk_shelf_low_tick(&low, x);
        float hi = sk_shelf_high_tick(&high, x);
        printf("%d,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g\n",
               i, r, sl, m, l, rr, envelope, lo, hi, sine[i], saw[i], harmonic[i], line[i], profile[i]);
    }
    return 0;
}
