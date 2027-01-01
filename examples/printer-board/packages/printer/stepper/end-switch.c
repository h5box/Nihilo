/* A switch that a carriage presses. */
#include "nh_model.h"

#define LOOK NH_MS
#define VOLTS_PER_MM 0.01
#define ZERO_VOLTS 1.5

static void wake(nh_part *p, void *state) {
    (void)state;
    double mm = (nh_volts(p, PIN_PLACE) - ZERO_VOLTS) / VOLTS_PER_MM;
    nh_tune(p, ELEM_CONTACT_CLOSED, mm < nh_param(p, PARAM_AT) && nh_stimulus(p, STIM_LOOSE) < 0.5);
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model end_switch = {.name = "end-switch", .state_size = 1, .power = power, .wake = wake};
