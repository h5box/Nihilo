/* Switches of one row; the number is what those that are ON add up to. */
#include "nh_model.h"

static const int CLOSED[] = {
    ELEM_S1_CLOSED, ELEM_S2_CLOSED, ELEM_S3_CLOSED, ELEM_S4_CLOSED,
#ifdef ELEM_S5_CLOSED
    ELEM_S5_CLOSED,
#endif
#ifdef ELEM_S6_CLOSED
    ELEM_S6_CLOSED,
#endif
#ifdef ELEM_S7_CLOSED
    ELEM_S7_CLOSED,
#endif
#ifdef ELEM_S8_CLOSED
    ELEM_S8_CLOSED,
#endif
};

static void set(nh_part *p) {
    unsigned number = (unsigned)(nh_stimulus(p, STIM_NUMBER) + 0.5);
    for (unsigned i = 0; i < sizeof CLOSED / sizeof *CLOSED; i++)
        nh_tune(p, CLOSED[i], number >> i & 1);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        set(p);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    set(p);
}

const nh_model dip = {.name = "dip", .power = power, .stimulus = stimulus};
