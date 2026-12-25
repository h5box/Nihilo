/* Six switches of one row; the number is what they add up to. */
#include "nh_model.h"

typedef struct {
    int number;
} state;

static void set(nh_part *p, double value) {
    static const int closed[6] = {ELEM_S1_CLOSED, ELEM_S2_CLOSED, ELEM_S3_CLOSED,
                                  ELEM_S4_CLOSED, ELEM_S5_CLOSED, ELEM_S6_CLOSED};
    int number = (int)(value + 0.5);
    for (int i = 0; i < 6; i++)
        nh_tune(p, closed[i], number >> i & 1);
}

static void power(nh_part *p, void *v, bool on) {
    (void)v;
    if (on)
        set(p, nh_stimulus(p, STIM_NUMBER));
}

static void stimulus(nh_part *p, void *v, int index, double value) {
    (void)v;
    if (index == STIM_NUMBER)
        set(p, value);
}

const nh_model dip6 = {.name = "dip6", .state_size = sizeof(state), .power = power, .stimulus = stimulus};
