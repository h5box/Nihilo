#include "nh_model.h"

static void wake(nh_part *p, void *state) {
    (void)state;
    nh_time period = (nh_time)(NH_S / nh_stimulus(p, STIM_HERTZ));
    nh_tune(p, ELEM_HA_VOLTS, nh_volts(p, PIN_A));
    nh_tune(p, ELEM_HB_VOLTS, nh_volts(p, PIN_B));
    nh_tune(p, ELEM_HC_VOLTS, nh_volts(p, PIN_C));
    nh_wake_at(p, (nh_now(p) / period + 1) * period);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model sampler_model = {.name = "sampler", .state_size = 1, .power = power, .wake = wake};
