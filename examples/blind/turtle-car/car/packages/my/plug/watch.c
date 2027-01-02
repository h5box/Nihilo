#include <math.h>

#include "nh_model.h"

/* 4 V, from which on the chip charges, behind either divider: both pass 0.68 of it. And a twentieth of the full
 * current. */
#define DIVIDED (4.0 * 0.68)
#define CHARGES 0.05

typedef struct {
    double told;
} watch;

static void look(nh_part *p, watch *w) {
    const bool fed =
        nh_volts(p, PIN_CHARGER) >= DIVIDED || nh_volts(p, PIN_GATE) >= DIVIDED || nh_volts(p, PIN_PROG) >= CHARGES;
    const double volts = fed ? nh_volts(p, PIN_SLEEP) : 0;
    if (fabs(volts - w->told) > 0.02 || (volts == 0 && w->told != 0)) {
        w->told = volts;
        nh_tune(p, ELEM_TOLD_VOLTS, volts);
    }
    nh_wake_at(p, nh_now(p) + 2 * NH_MS);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        look(p, state);
}
static void wake(nh_part *p, void *state) {
    look(p, state);
}

const nh_model watch_model = {.name = "watch", .state_size = sizeof(watch), .power = power, .wake = wake};
