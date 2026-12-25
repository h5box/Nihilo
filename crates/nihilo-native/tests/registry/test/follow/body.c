#include "nh_model.h"

#define EVERY (2 * NH_MS)

static void push(nh_part *p, void *state, int which, double value) {
    (void)state;
    (void)which;
    nh_show(p, SHOW_TWICE, value);
    nh_show(p, SHOW_TWICE, 2 * value);
    nh_note(p, "pushed");
}
static void wake(nh_part *p, void *state) {
    (void)state;
    nh_show(p, SHOW_THRICE, 3 * nh_stimulus(p, STIM_PUSH));
    nh_wake_at(p, nh_now(p) + EVERY);
}
static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on) {
        nh_wake_at(p, nh_now(p) + EVERY);
    }
}
const nh_model body = {.name = "body", .power = power, .wake = wake, .stimulus = push};
