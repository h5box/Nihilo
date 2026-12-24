/* LM386 after HGSEMI's sheet, V1.3: its equivalent circuit, page 2.
 *
 * The resistors are elements of the package. The two input transistors hold the ends of the
 * resistors between them at the voltage of their inputs, two diodes higher, and the output goes to
 * where the same current flows into both. Here it moves half of the way there each 20 us, which leaves
 * a bandwidth of 5.5 kHz. A resistor from pin 1 to pin 5 that is far below the 10 kohm the sheet
 * allows makes it oscillate, as it does the real one.
 *
 * By those resistors it amplifies 21 and 201 times where the sheet says 20 and 200, 39 times with 1.2 kohm between
 * pins 1 and 8 where the sheet has a heading of 50, and it rests 0.65 V above half of the supply,
 * so it is cut off at the top first: with 6 V it is as loud as the least that the sheet promises, 0.25 W.
 *
 * The limits of the output follow "Peak-to-Peak Output Voltage Swing vs Supply Voltage" on page 5.
 * Left out: the bandwidth above that, noise, distortion below the limits, and the 250 nA that
 * flow out of the inputs. */
#include "nh_model.h"

#include <math.h>

#define EACH (20 * NH_US)
#define SHARE 0.5
#define FEEDBACK 15e3
#define DIODES 1.3      /* V, estimate */
#define SATURATED 0.55  /* V at both ends without a load */
#define OUTPUT_OHMS 1.1 /* of the element `out` */
#define MOST_AMPS 0.43

typedef struct amplifier {
    double out, left, right; /* V */
} amplifier;

/* What nobody hears costs time to compute. */
static void set(nh_part *p, int element, double *is, double volts, double unheard) {
    if (fabs(volts - *is) < unheard)
        return;
    *is = volts;
    nh_tune(p, element, volts);
}

static void follow(nh_part *p, amplifier *c) {
    double vs = fmax(nh_volts(p, PIN_VS), 0), amps = nh_amps(p, ELEMENT_ON);
    /* What flows into the emitters is what leaves the elements that hold them. */
    double left = nh_amps(p, ELEMENT_R2) - nh_amps(p, ELEMENT_R3), right = nh_amps(p, ELEMENT_RIGHT);
    set(p, ELEM_LEFT_VOLTS, &c->left, nh_volts(p, PIN_INN) + DIODES, 5e-6);
    set(p, ELEM_RIGHT_VOLTS, &c->right, nh_volts(p, PIN_INP) + DIODES, 5e-6);
    double out = c->out + SHARE * FEEDBACK * (left - right);
    double high = vs - SATURATED, low = SATURATED;
    /* A step that brings the current to the limit even where only the output itself resists. */
    if (amps > MOST_AMPS)
        high = fmin(high, c->out - (amps - MOST_AMPS) * OUTPUT_OHMS);
    if (amps < -MOST_AMPS)
        low = fmax(low, c->out - (amps + MOST_AMPS) * OUTPUT_OHMS);
    high = high > 0 ? high : 0;
    low = low < vs ? low : vs;
    out = out < high ? out : high;
    out = out > low ? out : low;
    set(p, ELEM_OUT_VOLTS, &c->out, out, 1e-4);
    /* 3.5 mA at 4 V, 4.7 mA at 12 V. */
    nh_load(p, PIN_VS, 2.9e-3 + 0.15e-3 * vs + (amps > 0 ? amps : 0));
}

static void power(nh_part *p, void *state, bool on) {
    amplifier *c = state;
    if (!on)
        return;
    set(p, ELEM_OUT_VOLTS, &c->out, SATURATED, 0);
    nh_tune(p, ELEM_ON_CLOSED, 1);
    nh_wake_at(p, nh_now(p) + EACH);
}

static void wake(nh_part *p, void *state) {
    follow(p, state);
    nh_wake_at(p, nh_now(p) + EACH);
}

const nh_model lm386 = {
    .name = "lm386",
    .state_size = sizeof(amplifier),
    .power = power,
    .wake = wake,
};
