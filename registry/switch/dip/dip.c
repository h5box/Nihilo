/* A row of slide switches; the number is what the levers at ON add up to. */
#include "nh_model.h"

typedef struct {
    int number;
} state;

static void set(nh_part *p, state *s, double value) {
    static const int closed[] = {
        ELEM_S1_CLOSED, ELEM_S2_CLOSED, ELEM_S3_CLOSED, ELEM_S4_CLOSED,
#ifdef ELEM_S5_CLOSED
        ELEM_S5_CLOSED, ELEM_S6_CLOSED,
#endif
#ifdef ELEM_S7_CLOSED
        ELEM_S7_CLOSED, ELEM_S8_CLOSED,
#endif
    };
    int number = (int)(value + 0.5);
    for (unsigned i = 0; i < sizeof closed / sizeof *closed; i++)
        if ((number ^ s->number) >> i & 1)
            nh_tune(p, closed[i], number >> i & 1);
    s->number = number;
}

static void power(nh_part *p, void *v, bool on) {
    if (on)
        set(p, v, nh_stimulus(p, STIM_NUMBER));
}

static void stimulus(nh_part *p, void *v, int index, double value) {
    if (index == STIM_NUMBER)
        set(p, v, value);
}

const nh_model dip = {.name = "dip", .state_size = sizeof(state), .power = power, .stimulus = stimulus};
