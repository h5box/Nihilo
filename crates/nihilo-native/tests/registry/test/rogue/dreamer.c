/* dreamer.c - has forgotten its wake(). */
#include "nh_model.h"

static void power(nh_part *p, void *memory, bool on) {
    (void)memory;
    (void)on;
    nh_wake_at(p, nh_now(p) + NH_US);
}

const nh_model dreamer = {.name = "dreamer", .power = power};
