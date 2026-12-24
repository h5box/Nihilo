/* Plays the timer of a controller: centre-aligned pairs without dead time, 20 kHz. */
#include "nh_model.h"

typedef struct commander {
    nh_time start;
} commander;

static const int HIGH[3] = {PIN_INHA, PIN_INHB, PIN_INHC};
static const int LOW[3] = {PIN_INLA, PIN_INLB, PIN_INLC};

static void set(nh_part *p, commander *c) {
    static const int DUTY[3] = {STIM_DUTY_A, STIM_DUTY_B, STIM_DUTY_C};
    nh_time period = 50 * NH_US, at = nh_now(p) % period, next = period;
    bool on = nh_stimulus(p, STIM_ENABLE) >= 0.5;
    bool run = on && nh_stimulus(p, STIM_RUN) >= 0.5;
    nh_drive(p, PIN_ENABLE, on ? NH_HIGH : NH_LOW);
    (void)c;
    for (int k = 0; k < 3; k++) {
        nh_time half = (nh_time)(nh_stimulus(p, DUTY[k]) * (double)period / 2);
        nh_time up = period / 2 - half, down = period / 2 + half;
        bool high = run && at >= up && at < down;
        nh_drive(p, HIGH[k], high ? NH_HIGH : NH_LOW);
        nh_drive(p, LOW[k], run && !high ? NH_HIGH : NH_LOW);
        if (up > at && up < next)
            next = up;
        if (down > at && down < next)
            next = down;
    }
    nh_wake_at(p, nh_now(p) - at + next);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        set(p, state);
}
static void wake(nh_part *p, void *state) {
    set(p, state);
}
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    set(p, state);
}

const nh_model commander_model = {
    .name = "commander", .state_size = sizeof(commander), .power = power, .wake = wake, .stimulus = stimulus};
