/* The pin TEMP follows the warmth of the chip, taken as that of the air. */
#include "nh_model.h"

#define AT_25 0.575        /* V */
#define PER_DEGREE 2.64e-3 /* V */
#define INTERVAL (10 * NH_MS)

static void follow(nh_part *p) {
    nh_tune(p, ELEM_TEMP_VOLTS, AT_25 + PER_DEGREE * (nh_ambient(p) - 25));
    nh_wake_at(p, nh_now(p) + INTERVAL);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        follow(p);
}

static void wake(nh_part *p, void *state) {
    (void)state;
    follow(p);
}

const nh_model ref5025 = {
    .name = "ref5025",
    .power = power,
    .wake = wake,
};
