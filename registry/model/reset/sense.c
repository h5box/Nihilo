/* A chip that watches a pin of its own, SENSE, and not its supply. The reset stays for the time of the stimulus `delay`
 * after SENSE is above the threshold, nobody presses the button at MR, and the supply is there. The thresholds are the
 * levels of SENSE. */
#include "names.h"

typedef struct watcher {
    nh_time release; /* NH_NEVER while that is not in sight */
} watcher;

static bool good(nh_part *p) {
#ifdef PIN_MR
    if (!nh_level(p, PIN_MR))
        return false;
#endif
    return nh_level(p, PIN_SENSE);
}

static void hold(nh_part *p, watcher *s) {
    nh_drive(p, PIN_RESET, NH_LOW);
    nh_tune(p, ELEM_LOW_CLOSED, 1);
    s->release = good(p) ? nh_now(p) + (nh_time)(nh_stimulus(p, STIM_DELAY) * (double)NH_S) : NH_NEVER;
    nh_wake_at(p, s->release);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        hold(p, state);
}

static void wake(nh_part *p, void *state) {
    watcher *s = state;
    if (s->release > nh_now(p))
        return;
    s->release = NH_NEVER;
    nh_wake_at(p, NH_NEVER);
    nh_tune(p, ELEM_LOW_CLOSED, 0);
    nh_drive(p, PIN_RESET, NH_HIGH);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)high;
    /* RESET is a pin that tells of its edges, too. */
    if (pin != PIN_RESET)
        hold(p, state);
}

const nh_model watcher_model = {
    .name = "watcher", .state_size = sizeof(watcher), .power = power, .wake = wake, .edge = edge};
