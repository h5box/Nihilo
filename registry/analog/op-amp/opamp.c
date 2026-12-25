/* What the elements of the amplifiers do not see: whether the inputs are where the amplifier works,
 * and whether the supply from rail to rail is one that it bears. The model looks every LOOK, and
 * judges once the supply has rested for STEADY, for on the way up nothing is in its place.
 *
 * Columns: `floor` and `headroom`, how far above the lower and below the upper supply the inputs work;
 * `least` and `most`, the supply from rail to rail. An amplifier of which one input is in reach is not
 * blamed: it drives its output to the right end. */
#include "nh_model.h"

#include <math.h>

#ifdef PIN_VEE
#define LOWER(p) nh_volts(p, PIN_VEE)
#else
#define LOWER(p) 0.0
#endif

static const struct {
    int plus, minus;
} channels[] = {
#ifdef PIN_OUTA
    {PIN_INAP, PIN_INAN}, {PIN_INBP, PIN_INBN},
#elif defined PIN_RG1
    /* An instrumentation amplifier wants each of its inputs in reach. */
    {PIN_INP, PIN_INP},
    {PIN_INN, PIN_INN},
#else
    {PIN_IN1P, PIN_IN1N},
#endif
#ifdef PIN_OUT4
    {PIN_IN2P, PIN_IN2N}, {PIN_IN3P, PIN_IN3N}, {PIN_IN4P, PIN_IN4N},
#endif
};
#ifdef PIN_RG1
#define CHANNEL "input %d of plus and minus is at"
#else
#define CHANNEL "the nearer input of channel %d is at"
#endif
#define CHANNELS ((int)(sizeof channels / sizeof channels[0]))

#define LOOK (100 * NH_US)
#define STEADY (1 * NH_MS)
#define MOVES 0.02 /* share of the supply that it may change within LOOK */
#define ERROR 2e-3 /* V: what drops on the way to the pins */

typedef struct opamp {
    double supply; /* V, at the last look */
    nh_time since; /* when it came to rest */
} opamp;

static void look(nh_part *p, void *state) {
    opamp *a = state;
    nh_wake_at(p, nh_now(p) + LOOK);
    double lower = LOWER(p), upper = nh_volts(p, PIN_VCC), supply = upper - lower;
    if (fabs(supply - a->supply) > MOVES * supply)
        a->since = nh_now(p);
    a->supply = supply;
    if (nh_now(p) - a->since < STEADY)
        return;
    if (supply < nh_param(p, PARAM_LEAST) - ERROR || supply > nh_param(p, PARAM_MOST) + ERROR) {
        nh_fault(p, "%.1f V between its supplies: this amplifier works with %.1f V to %.1f V", supply,
                 nh_param(p, PARAM_LEAST), nh_param(p, PARAM_MOST));
        return;
    }
    double low = lower + nh_param(p, PARAM_FLOOR) - ERROR, high = upper - nh_param(p, PARAM_HEADROOM) + ERROR;
    for (int i = 0; i < CHANNELS; i++) {
        double plus = nh_volts(p, channels[i].plus), minus = nh_volts(p, channels[i].minus);
        if ((plus > high && minus > high) || (plus < low && minus < low))
            nh_fault(p, CHANNEL " %.2f V: it works from %.2f V to %.2f V", i + 1, plus, low + ERROR, high - ERROR);
    }
}

static void power(nh_part *p, void *state, bool on) {
    opamp *a = state;
    if (!on)
        return;
    a->since = nh_now(p);
    a->supply = 0;
    look(p, state);
}

const nh_model opamp_model = {
    .name = "op-amp",
    .state_size = sizeof(opamp),
    .power = power,
    .wake = look,
};
