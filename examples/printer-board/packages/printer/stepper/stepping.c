/* Pulses until `to` steps are made, faster and slower by a ramp; DIR tells which way. */
#include "nh_math.h"
#include "nh_model.h"

typedef struct stepper {
    int made, run; /* `run`: steps since it stood */
    bool high, forward;
} stepper;

static void wake(nh_part *p, void *state) {
    stepper *s = state;
    int left = (int)nh_stimulus(p, STIM_TO) - s->made;
    if (left < 0)
        left = -left;
    if (s->high) {
        nh_drive(p, PIN_STEP, NH_LOW);
        s->high = false;
    } else if (left == 0) {
        s->run = 0;
        nh_wake_at(p, nh_now(p) + NH_MS);
        return;
    } else if (s->run == 0 && s->forward != ((int)nh_stimulus(p, STIM_TO) > s->made)) {
        s->forward = !s->forward;
        nh_drive(p, PIN_DIR, s->forward ? NH_HIGH : NH_LOW);
    } else {
        nh_drive(p, PIN_STEP, NH_HIGH);
        s->high = true;
        s->made += s->forward ? 1 : -1;
        s->run++;
    }
    int ramp = s->run < left ? s->run : left;
    double hertz = __builtin_sqrt(2 * nh_stimulus(p, STIM_RAMP) * (ramp + 0.5));
    hertz = hertz < nh_stimulus(p, STIM_HERTZ) ? hertz : nh_stimulus(p, STIM_HERTZ);
    nh_wake_at(p, nh_now(p) + (nh_time)(NH_S / hertz / 2));
}

static void power(nh_part *p, void *state, bool on) {
    stepper *s = state;
    if (!on)
        return;
    s->made = s->run = 0;
    s->high = false;
    s->forward = true;
    nh_drive(p, PIN_STEP, NH_LOW);
    nh_drive(p, PIN_DIR, NH_HIGH);
    nh_wake_at(p, nh_now(p) + 100 * NH_MS);
}

const nh_model stepping = {.name = "stepping", .state_size = sizeof(stepper), .power = power, .wake = wake};
