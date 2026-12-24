#include "nh_model.h"

typedef struct watch {
    nh_time from;
} watch;

static void edge(nh_part *p, void *state, int pin, bool high) {
    watch *w = state;
    if (pin == PIN_FROM)
        w->from = nh_now(p);
    else if (w->from)
        nh_tune(p, high ? ELEM_UP_VOLTS : ELEM_DOWN_VOLTS, (double)(nh_now(p) - w->from) / (double)NH_US);
}

const nh_model watch_model = {.name = "watch", .state_size = sizeof(watch), .edge = edge};
