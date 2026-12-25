#include "nh_model.h"

#define EVERY (20 * NH_US)
#define LOSS_WATTS 0.5

static void look(nh_part *p, void *state) {
    (void)state;
    double torque = nh_stimulus(p, STIM_TORQUE), work = torque * nh_speed(p, PIN_SHAFT);
    nh_torque(p, PIN_SHAFT, torque);
    nh_tune(p, ELEM_L_AMPS, (work + LOSS_WATTS) / nh_volts(p, PIN_VM));
    nh_wake_at(p, nh_now(p) + EVERY);
}
static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        nh_wake_at(p, nh_now(p) + EVERY);
}
const nh_model drives = {.name = "drives", .power = power, .wake = look};
