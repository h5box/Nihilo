/* A timer by itself, as ST's STWD100. It runs from the moment at which the supply is there. Each edge at WDI begins it
 * anew; after `timeout` without one nWDO is low for `active`, whatever WDI does meanwhile, and the timer begins again.
 * While nEN is high nothing runs and nWDO is let go, but never sooner than SHORTEST after it went low.
 *
 * nWDO is held low by the switch `low`. */
#include "nh_model.h"

#define SHORTEST (10 * NH_US)

typedef struct watchdog {
    nh_time bites, ends, since;
    bool low;
} watchdog;

static nh_time after(nh_part *p, int stimulus) {
    return nh_now(p) + (nh_time)(nh_stimulus(p, stimulus) * (double)NH_S);
}

static void put(nh_part *p, watchdog *s, bool low) {
    nh_drive(p, PIN_NWDO, low ? NH_LOW : NH_Z);
    nh_tune(p, ELEM_LOW_CLOSED, low);
    s->low = low;
}

/* Lets go, and waits again unless it is switched off. */
static void begin(nh_part *p, watchdog *s) {
    put(p, s, false);
    s->ends = NH_NEVER;
    s->bites = nh_level(p, PIN_NEN) ? NH_NEVER : after(p, STIM_TIMEOUT);
}

static void plan(nh_part *p, const watchdog *s) {
    nh_wake_at(p, s->bites < s->ends ? s->bites : s->ends);
}

static void power(nh_part *p, void *state, bool on) {
    watchdog *s = state;
    if (!on)
        return;
    begin(p, s);
    plan(p, s);
}

static void wake(nh_part *p, void *state) {
    watchdog *s = state;
    nh_time now = nh_now(p);
    if (s->low && s->ends <= now) {
        begin(p, s);
    } else if (!s->low && s->bites <= now) {
        nh_note(p, "the watchdog has waited too long");
        put(p, s, true);
        s->since = now;
        s->bites = NH_NEVER;
        s->ends = after(p, STIM_ACTIVE);
    }
    plan(p, s);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    watchdog *s = state;
    if (pin == PIN_NEN && s->low && high)
        s->ends = s->since + SHORTEST;
    else if ((pin == PIN_NEN || pin == PIN_WDI) && !s->low)
        begin(p, s);
    plan(p, s);
}

const nh_model watchdog_model = {
    .name = "watchdog", .state_size = sizeof(watchdog), .power = power, .wake = wake, .edge = edge};
