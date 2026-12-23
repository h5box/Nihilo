/* witness.c - a line for every callback: what, and nh_now() in picoseconds. */
#include "nh_model.h"

typedef struct state {
    uint32_t wakes;
} state;

#define SAY(format, ...) nh_note(p, format " @%llu", __VA_ARGS__, (unsigned long long)nh_now(p))

static nh_time period(nh_part *p) {
    return (nh_time)(nh_param(p, PARAM_PERIOD) * 1e12 + 0.5);
}

static void power(nh_part *p, void *memory, bool on) {
    (void)memory;
    SAY("power %d", on);
    if (on) {
        nh_wake_at(p, nh_now(p) + period(p));
    }
}

static void wake(nh_part *p, void *memory) {
    state *s = memory;
    nh_wake_at(p, nh_now(p) + period(p));
    s->wakes++;
    if (nh_param(p, PARAM_QUIET) == 0) {
        SAY("wake %u", (unsigned)s->wakes);
        nh_drive(p, PIN_OUT, s->wakes % 2 ? NH_HIGH : NH_LOW);
    }
}

static void edge(nh_part *p, void *memory, int pin, bool high) {
    (void)memory;
    SAY("edge %d %d", pin, high);
}

static void stimulus(nh_part *p, void *memory, int index, double value) {
    (void)memory;
    SAY("stimulus %d %.9g %.9g", index, value, nh_stimulus(p, index));
}

const nh_model witness = {
    .name = "witness",
    .state_size = sizeof(state),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
};
