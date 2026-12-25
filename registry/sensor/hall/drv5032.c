/* TI DRV5032FA: looks 20 times a second and pulls its output low near either pole of a magnet. */
#include "drv5032.h"

static void wake(nh_part *p, void *state) {
    static const thresholds FA = {{1.5, 3, 4.8}, {0.5, 1.5, 3}};
    hall *h = state;
    look(h, &FA, nh_stimulus(p, STIM_THRESHOLD), nh_stimulus(p, STIM_FIELD));
    nh_drive(p, PIN_OUT, h->near ? NH_LOW : NH_HIGH);
    nh_wake_at(p, nh_now(p) + PERIOD);
}

static void power(nh_part *p, void *state, bool on) {
    hall *h = state;
    h->near = false;
    if (!on)
        return;
    nh_load(p, PIN_VCC, 1.6e-6);
    nh_wake_at(p, nh_now(p) + STARTS);
}

const nh_model drv5032_model = {.name = "drv5032", .state_size = sizeof(hall), .power = power, .wake = wake};
