/* gather.c - what nh_volt_seconds() says, at times that fall on no step of the circuit. */
#include "nh_model.h"

static void wake(nh_part *p, void *memory) {
    (void)memory;
    nh_note(p, "%.17g", nh_volt_seconds(p, PIN_X));
    nh_wake_at(p, nh_now(p) + 100 * NH_US + 7);
}

static void power(nh_part *p, void *memory, bool on) {
    if (on)
        wake(p, memory);
}

const nh_model gather = {.name = "gather", .power = power, .wake = wake};
