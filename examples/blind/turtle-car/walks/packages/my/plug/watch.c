#include <math.h>

#include "nh_model.h"

#define CHARGES 4.0 /* V at the socket */

typedef struct {
    double told;
} watch;

static void look(nh_part *p, watch *w) {
    const double volts = nh_volts(p, PIN_VBUS) >= CHARGES ? nh_volts(p, PIN_SLEEP) : 0;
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
