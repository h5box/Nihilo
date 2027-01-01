/* Pulses until `to` steps are made, counted from the start; DIR tells which way. */
#include "nh_model.h"

typedef struct steps {
    int made;
    bool high;
} steps;

static void wake(nh_part *p, void *state) {
    steps *s = state;
    nh_time half = (nh_time)(NH_S / nh_stimulus(p, STIM_HERTZ) / 2);
    int to = (int)nh_stimulus(p, STIM_TO);
    if (s->high) {
        nh_drive(p, PIN_STEP, NH_LOW);
        s->high = false;
    } else if (s->made != to) {
        bool forward = to > s->made;
        if (nh_level(p, PIN_DIR) != forward) {
            nh_drive(p, PIN_DIR, forward ? NH_HIGH : NH_LOW);
        } else {
            nh_drive(p, PIN_STEP, NH_HIGH);
            s->high = true;
            s->made += forward ? 1 : -1;
        }
    }
    nh_wake_at(p, nh_now(p) + half);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    nh_drive(p, PIN_STEP, NH_LOW);
    nh_drive(p, PIN_DIR, NH_LOW);
    wake(p, state);
}

const nh_model steps_model = {.name = "steps", .state_size = sizeof(steps), .power = power, .wake = wake};
