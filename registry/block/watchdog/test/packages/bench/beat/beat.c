/* A pin of a program that runs, or does not. */
#include "nh_model.h"

typedef struct beat {
    bool high;
} beat;

static void go_on(nh_part *p, void *state) {
    beat *b = state;
    int stands = (int)nh_stimulus(p, STIM_STANDS);
    if (stands < 3) {
        nh_drive(p, PIN_PIN, stands == 0 ? NH_LOW : stands == 1 ? NH_HIGH : NH_Z);
        nh_wake_at(p, NH_NEVER);
        return;
    }
    b->high = !b->high;
    nh_drive(p, PIN_PIN, b->high ? NH_HIGH : NH_LOW);
    nh_wake_at(p, nh_now(p) + (nh_time)((double)NH_S / 2 / nh_stimulus(p, STIM_HERTZ)));
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        go_on(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    go_on(p, state);
}

const nh_model beat_model = {
    .name = "beat", .state_size = sizeof(beat), .power = power, .wake = go_on, .stimulus = stimulus};
