/* Once it is asked for, 12 V one way for 10 ms and the other way for the next: 50 Hz with corners. */
#include "nh_model.h"

typedef struct turns {
    bool back;
} turns;

static void wake(nh_part *p, void *state) {
    turns *t = state;
    t->back = !t->back;
    double volts = nh_stimulus(p, STIM_ASKED) > 0 ? 12 : 0;
    nh_tune(p, ELEM_SOURCE_VOLTS, t->back ? -volts : volts);
    nh_wake_at(p, nh_now(p) + 10 * NH_MS);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        nh_wake_at(p, nh_now(p) + 1);
}

const nh_model turns_model = {.name = "turns", .state_size = sizeof(turns), .power = power, .wake = wake};
