/* across.c - the integrals at both ends of a shunt, as a current monitor takes them. */
#include "nh_model.h"

static void wake(nh_part *p, void *memory) {
    (void)memory;
    nh_note(p, "%.17g %.17g", nh_volt_seconds(p, PIN_P), nh_volt_seconds(p, PIN_N));
    nh_wake_at(p, nh_now(p) + 1100 * NH_US);
}

static void power(nh_part *p, void *memory, bool on) {
    if (on)
        wake(p, memory);
}

const nh_model across = {.name = "across", .power = power, .wake = wake};
