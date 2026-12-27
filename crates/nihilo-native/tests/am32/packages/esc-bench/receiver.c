#include "nh_model.h"

typedef struct receiver {
    bool high;
} receiver;

static void wake(nh_part *p, void *state) {
    receiver *r = state;
    double micros = nh_stimulus(p, STIM_MICROS);
    r->high = !r->high && micros > 0;
    nh_tune(p, ELEM_OUT_VOLTS, r->high ? 3.3 : 0);
    double length = r->high ? micros : 20000 - micros;
    nh_wake_at(p, nh_now(p) + (nh_time)(length * NH_US));
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        nh_wake_at(p, nh_now(p) + 1);
}

const nh_model receiver_model = {.name = "receiver", .state_size = sizeof(receiver), .power = power, .wake = wake};
