/* Panasonic EKMC1601111 and EKMC1601112 after their reference specification, version 6.4: a transistor to the supply.
 *
 * It sees 7 m at 8 K and 5 m at 4 K, and in between and beyond as far as the root of the warmth goes. The sheet
 * shows an output that follows who walks there and gives no times. Estimated: eight zones side by side
 * over 94 degrees, and in each the output is on for half of the way. In the time before it has settled the sheet
 * calls the output undefined; here it goes on and off every half second.
 *
 * Left out: which way somebody goes, false alarms, and all the sun and warm air do to it. */
#include "nh_model.h"

#include <math.h>

#define REACH (7 / sqrt(8.0)) /* m, at 1 K */
#define ZONES 8
#define HALF_WIDTH 1.0724 /* tan 47 degrees */
#define SPEED 1.0         /* m/s */
#define UNSETTLED (NH_S / 2)

typedef struct eye {
    nh_time ready;
    bool on;
} eye;

static void put(nh_part *p, eye *e, bool on) {
    if (on != e->on)
        nh_tune(p, ELEM_SEEN_CLOSED, on);
    e->on = on;
}
static bool sees(nh_part *p) {
    return nh_stimulus(p, STIM_WALKS) >= 0.5 &&
           nh_stimulus(p, STIM_METRES) <= REACH * sqrt(nh_stimulus(p, STIM_WARMER));
}
static void go_on(nh_part *p, eye *e) {
    if (nh_now(p) < e->ready) {
        put(p, e, !e->on);
        nh_time next = nh_now(p) + UNSETTLED;
        nh_wake_at(p, next < e->ready ? next : e->ready);
    } else if (sees(p)) {
        put(p, e, !e->on);
        double zone = 2 * HALF_WIDTH * nh_stimulus(p, STIM_METRES) / ZONES;
        nh_wake_at(p, nh_now(p) + (nh_time)(zone / SPEED / 2 * (double)NH_S));
    } else {
        put(p, e, false);
        nh_wake_at(p, NH_NEVER);
    }
}

static void power(nh_part *p, void *state, bool on) {
    eye *e = state;
    if (!on) {
        put(p, e, false);
        nh_wake_at(p, NH_NEVER);
        return;
    }
    nh_load(p, PIN_VDD, 170e-6);
    e->ready = nh_now(p) + (nh_time)(nh_stimulus(p, STIM_SETTLES) * (double)NH_S);
    go_on(p, e);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    eye *e = state;
    (void)value;
    /* Whoever begins to walk is seen at once; what goes on goes on until its next change. */
    if (index != STIM_SETTLES && nh_now(p) >= e->ready && !e->on && sees(p))
        go_on(p, e);
}

const nh_model ekmc1601 = {
    .name = "ekmc1601",
    .state_size = sizeof(eye),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
