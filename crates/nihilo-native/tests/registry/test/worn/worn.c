/* worn.c - a flash whose pages are erased in turn, as a log does that goes round. */
#include "nh_model.h"

typedef struct state {
    uint32_t erased;
} state;

static void power(nh_part *p, void *memory, bool on) {
    (void)memory;
    if (on) {
        nh_wake_at(p, nh_now(p) + 10 * NH_US);
    }
}

static void wake(nh_part *p, void *memory) {
    state *s = memory;
    nh_wears(p, 4096 * (s->erased++ % (uint32_t)nh_param(p, PARAM_PAGES)), 4096, 1e5);
    nh_wake_at(p, nh_now(p) + 10 * NH_US);
}

const nh_model worn = {.name = "worn", .state_size = sizeof(state), .power = power, .wake = wake};
