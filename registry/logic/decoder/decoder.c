/* 74HC138: three address lines pull one of eight outputs low, while E1 and E2 are low and E3 is high.
 *
 * Every change of an input is seen by all outputs a delay later, so an address whose bits do not
 * change together selects the outputs in between, too. As a select line for memories or converters
 * the part therefore needs an enable that comes after the address. Left out: that the time through
 * the address lines is a little shorter than that through the enable lines (the one used is the
 * longer one, if an enable changed), and what the changes inside take from the supply. */
#include "nh_model.h"

static const int outputs[8] = {PIN_Y0, PIN_Y1, PIN_Y2, PIN_Y3, PIN_Y4, PIN_Y5, PIN_Y6, PIN_Y7};

#define NOBODY 8

typedef struct decoder {
    nh_time due; /* NH_NEVER: nothing is on its way */
    uint8_t shown, coming;
} decoder;

static uint8_t selected(nh_part *p) {
    if (nh_level(p, PIN_E1) || nh_level(p, PIN_E2) || !nh_level(p, PIN_E3))
        return NOBODY;
    return (uint8_t)(nh_level(p, PIN_A0) | nh_level(p, PIN_A1) << 1 | nh_level(p, PIN_A2) << 2);
}

/* Given at 4.5 V and at 2 V; in between it goes with 1 / volts. */
static nh_time delay(nh_part *p, int at_4v5, int at_2v) {
    double share = (1 / nh_volts(p, PIN_VCC) - 1 / 4.5) / (1 / 2.0 - 1 / 4.5);
    share = share < 0 ? 0 : share > 1 ? 1 : share;
    return (nh_time)((nh_param(p, at_4v5) * (1 - share) + nh_param(p, at_2v) * share) * 1e12 + 0.5);
}

static void power(nh_part *p, void *state, bool on) {
    decoder *s = state;
    if (!on)
        return;
    s->due = NH_NEVER;
    s->shown = s->coming = selected(p);
    nh_load(p, PIN_VCC, nh_param(p, PARAM_QUIET));
    for (int i = 0; i < 8; i++)
        nh_drive(p, outputs[i], i == s->shown ? NH_LOW : NH_HIGH);
}

static void wake(nh_part *p, void *state) {
    decoder *s = state;
    s->due = NH_NEVER;
    if (s->shown != NOBODY)
        nh_drive(p, outputs[s->shown], NH_HIGH);
    if (s->coming != NOBODY)
        nh_drive(p, outputs[s->coming], NH_LOW);
    s->shown = s->coming;
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    decoder *s = state;
    bool address = pin == PIN_A0 || pin == PIN_A1 || pin == PIN_A2;
    uint8_t now = selected(p);
    (void)high;
    if (now == s->coming)
        return;
    s->coming = now;
    s->due = now == s->shown ? NH_NEVER
             : address       ? nh_now(p) + delay(p, PARAM_ADDRESS_4V5, PARAM_ADDRESS_2V)
                             : nh_now(p) + delay(p, PARAM_ENABLE_4V5, PARAM_ENABLE_2V);
    nh_wake_at(p, s->due);
}

const nh_model decode = {
    .name = "decode",
    .state_size = sizeof(decoder),
    .power = power,
    .wake = wake,
    .edge = edge,
};
