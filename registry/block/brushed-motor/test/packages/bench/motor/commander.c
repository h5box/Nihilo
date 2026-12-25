/* Plays the timer of a controller: 20 kHz at one of two pins. */
#include "nh_model.h"

static void set(nh_part *p) {
    nh_time period = 50 * NH_US, at = nh_now(p) % period;
    nh_time down = (nh_time)(nh_stimulus(p, STIM_DUTY) * (double)period);
    nh_drive(p, PIN_AWAKE, nh_stimulus(p, STIM_AWAKE) >= 0.5 ? NH_HIGH : NH_LOW);
    bool forward = nh_stimulus(p, STIM_PHASE) >= 0.5;
    nh_drive(p, PIN_FORWARD, at < down && forward ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_BACKWARD, at < down && !forward ? NH_HIGH : NH_LOW);
    nh_wake_at(p, nh_now(p) - at + (at < down && down < period ? down : period));
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        set(p);
}
static void wake(nh_part *p, void *state) {
    (void)state;
    set(p);
}
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    set(p);
}

const nh_model commander_model = {.name = "commander", .power = power, .wake = wake, .stimulus = stimulus};
