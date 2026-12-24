/* The buck converter in the DRV8323RS, a chip of its own in the same case, the LMR16006X: 700 kHz, peak current mode
 * with the loop inside, diode outside. Typical values of SLVSDJ3D, 7.5, and of SNVSA24. How the loop is made is not
 * said: `gain` and `lag` are such that the step of figure 11 there comes out, `rise` is from figure 14.
 *
 * Not in here: the thermal shutdown, the pauses in which CB is charged again. */
#ifndef BUCK_H
#define BUCK_H

#define CONVERTER_EN PIN_NSHDN
#define CONVERTER_DIODE 0.4
#define CONVERTER_SHARES
#include "model/converter/converter.h"

#define BUCK_LEAST 3.16 /* volts of VIN */

static const converter_numbers BUCK = {
    .hertz = 700e3,
    .every = 1,
    .volts = 0.765,
    .gain = 40,
    .lag = 55e-6,
    .henries = 22e-6,
    .most = 1.2,
    .least = 0.08,
    .rise = 3e-3,
    .too_much = 1.08,
    .enough = 1.075,
    .shortest = 80e-9,
    .widest = 0.96,
    .quiet = 28e-6,
    .off = 1e-6,
    .transition = 30e-9, /* with `charge` from figure 2 */
    .charge = 1e-9,
    .high = 0.9,
    .low = 0.05,
    .pull = 3.1e6,        /* 1 uA at 0.9 V */
    .pull_more = 0.405e6, /* 4.2 uA at 2.3 V */
};

static void buck_off(nh_part *p, converter_state *s) {
    s->drawn = -1;
    converter_stop(p, &BUCK, s);
}

/* Whatever is due now. Tells when to call again. */
static nh_time buck_go_on(nh_part *p, converter_state *s) {
    if (converter_due(p, &BUCK, s, BUCK_LEAST))
        converter_wake(p, &BUCK, s);
    return s->due;
}

#endif
