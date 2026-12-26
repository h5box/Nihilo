/* The buck converter in the DRV8301 and DRV8302, which has a supply and pins of its own: 100 kHz to 2.5 MHz set by a
 * resistor, peak current mode with the network outside, diode outside. Their document has a table for it (6.7) and
 * names the TPS54160 for the rest: SLVSB56C, 7.5, 8.3 and 9.2. Typical values.
 *
 * Not in here: the slope compensation, a clock at RT_CLK, the 45 mV between SS_TR and VSENSE, the weaker amplifier
 * during the start, a new start after an overload, the thermal shutdown, the pauses in which BST_BK is charged again.
 */
#ifndef BUCK_H
#define BUCK_H

#define PIN_VIN PIN_PVDD2
#define PIN_SW PIN_PH
#define CONVERTER_FB PIN_VSENSE
#define CONVERTER_EN PIN_EN_BUCK
#define CONVERTER_COMP PIN_COMP
#define CONVERTER_SS PIN_SS_TR
#define CONVERTER_SS_OHMS 3.6e3 /* 112 uA at 0.4 V */
#define CONVERTER_GOOD PIN_PWRGD
#define CONVERTER_DIODE 0.4
#define CONVERTER_SHARES
#include "model/converter/converter.h"
#include "nh_math.h"

/* Behind the pin, and 0.5 V: see `timer`. */
#define RT_VOLTS 0.5
#define RT_OHMS 1e3
#define SLOWEST 100e3
#define FASTEST 2.5e6
#define BUCK_LEAST 2.5 /* volts of PVDD2 */

typedef struct buck {
    converter_state control;
    double full, hertz; /* what the resistor says, and what it is */
    int slower;         /* so many times; 0: not known yet */
} buck;

static converter_numbers buck_numbers(const buck *b) {
    return (converter_numbers){
        .hertz = b->hertz,
        .every = 1,
        .volts = 0.8,
        .henries = 10e-6,
        .most = 2.7,
        .too_much = 1.09,
        .enough = 1.07,
        .shortest = 130e-9,
        .widest = 0.97,
        .good = {0.92, 0.94, 1.07, 1.09},
        .quiet = 116e-6,
        .off = 1.3e-6,
        .transition = 15e-9, /* with `charge` from figure 62 of the TPS54160 */
        .charge = 3e-9,
        .high = 0.2,
        .low = 0.05,
        .pull = 3.06e6,      /* 0.9 uA at 1.25 V */
        .pull_more = 0.72e6, /* 3.8 uA */
        .amplifier = 10000,
        .amplifier_ohms = 103e6, /* 97 uA/V */
        .hurry = 72e-3,          /* 7 uA */
        .comp_low = 0.5,
        .comp_none = 0.4917, /* 50 mA at 0.5 V */
        .comp_amps = 6,
        .slow = 2e-6,
    };
}

/* Equation 11: kohm are 206033 over the 1.0888th power of kHz. */
static double buck_resistor(nh_part *p) {
    double at = nh_volts(p, PIN_RT_CLK);
    if (at < 1e-3 || at > 0.999 * RT_VOLTS)
        return at < 1e-3 ? FASTEST : SLOWEST;
    double kohm = RT_OHMS * at / (RT_VOLTS - at) / 1e3;
    return converter_between(1e3 * nh_exp(nh_log(206033 / kohm) / 1.0888), SLOWEST, FASTEST);
}

/* Slower while the output is too low, so that the coil can lose what it got. */
static bool buck_time_pulses(nh_part *p, buck *b) {
    int slower = converter_slower(nh_volts(p, PIN_VSENSE) / 0.8, b->slower);
    if (slower == b->slower || b->control.first)
        return false;
    b->slower = slower;
    b->hertz = b->full / slower;
    converter_numbers k = buck_numbers(b);
    converter_paces(p, &k, &b->control);
    return true;
}

static void buck_off(nh_part *p, buck *b) {
    b->full = b->hertz = 500e3; /* RT_CLK is read before the first pulse */
    b->slower = 0;
    b->control.drawn = -1;
    converter_numbers k = buck_numbers(b);
    converter_stop(p, &k, &b->control);
}

/* Whatever is due now. Tells when to call again. */
static nh_time buck_go_on(nh_part *p, buck *b) {
    converter_state *s = &b->control;
    converter_numbers k = buck_numbers(b);
    if (!converter_due(p, &k, s, BUCK_LEAST))
        return s->due;
    if (s->back == 0)
        b->full = buck_resistor(p);
    if (!s->half && buck_time_pulses(p, b))
        return s->due;
    k = buck_numbers(b);
    converter_wake(p, &k, s);
    return s->due;
}

#endif
