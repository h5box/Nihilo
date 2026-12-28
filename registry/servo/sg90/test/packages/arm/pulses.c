#include "nh_model.h"

static void wake(nh_part *p, void *state) {
    (void)state;
    nh_time at = nh_now(p) % (20 * NH_MS), width = (nh_time)nh_stimulus(p, STIM_WIDTH) * NH_US;
    nh_drive(p, PIN_OUT, at < width ? NH_HIGH : NH_LOW);
    nh_wake_at(p, nh_now(p) - at + (at < width ? width : 20 * NH_MS));
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model pulses = {.name = "pulses", .state_size = 1, .power = power, .wake = wake};
