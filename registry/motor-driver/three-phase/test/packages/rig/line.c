#include "nh_model.h"

static void wake(nh_part *p, void *state) {
    (void)state;
    nh_drive(p, PIN_X, nh_stimulus(p, STIM_HIGH) > 0.5 ? NH_HIGH : NH_LOW);
    nh_wake_at(p, nh_now(p) + 10 * NH_US);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model line_model = {.name = "line", .state_size = 1, .power = power, .wake = wake};
