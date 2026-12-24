/* TI DRV5032FA, datasheet of February 2022: looks 20 times a second and pulls its output low near
 * either pole of a magnet. */
#include "nh_model.h"
#include <math.h>

#define STARTS (55 * NH_US)
#define PERIOD (50 * NH_MS)

typedef struct hall {
    bool near;
} hall;

/* The least, the usual or the most of a range, as the stimulus from -1 to 1 asks. */
static double within(double least, double usual, double most, double at) {
    return at < 0 ? usual + at * (usual - least) : usual + at * (most - usual);
}

static void wake(nh_part *p, void *state) {
    hall *h = state;
    double at = nh_stimulus(p, STIM_THRESHOLD), field = fabs(nh_stimulus(p, STIM_FIELD));
    double operates = within(1.5, 3, 4.8, at), releases = within(0.5, 1.5, 3, at);
    h->near = field > operates || (h->near && field >= releases);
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
