/* TI NE555, after SLFS022K. TRIG counts before THRES, and RESET before both.
 *
 * It looks at TRIG and THRES when their last slopes say that they reach their levels, and at least
 * every LONGEST: a pulse at TRIG that is shorter can be missed. The voltages from which on it works
 * are an estimate. Left out: the current that it draws at each change. */
#include "nh_model.h"

/* Figure 5-8. */
#define DELAY (250 * NH_NS)
#define SHORTEST (200 * NH_NS)
#define LONGEST (2 * NH_US)

typedef struct timer {
    double trigger, threshold; /* above their levels at the last look, V */
    nh_time looked, change;    /* change: when the output follows, or NH_NEVER */
    bool high, wants;
} timer;

static void show(nh_part *p, const timer *t) {
    double volts = nh_volts(p, PIN_VCC);
    nh_tune(p, ELEM_LIFT_CLOSED, t->high);
    nh_drive(p, PIN_OUT, t->high ? NH_Z : NH_LOW);
    nh_tune(p, ELEM_EMPTY_CLOSED, !t->high);
    /* Section 5.5 without load, less the divider, which is an element. */
    nh_load(p, PIN_VCC, (t->high ? 2e-3 : 3e-3) + (volts - 5) * 0.7e-3 - volts / 15e3);
}

/* Half the time until `now` has gone the way to 0 that it had last. */
static void sooner(nh_time *next, double before, double now, double elapsed) {
    double moved = now - before;
    if (moved * now < 0 && elapsed > 0 && elapsed * now / -moved / 2 < (double)*next)
        *next = (nh_time)(elapsed * now / -moved / 2);
}

static void look(nh_part *p, timer *t) {
    nh_time now = nh_now(p), next = LONGEST;
    double level = nh_volts(p, PIN_CONT), elapsed = (double)(now - t->looked);
    double trigger = nh_volts(p, PIN_TRIG) - level / 2, threshold = nh_volts(p, PIN_THRES) - level;
    bool wants = nh_level(p, PIN_RESET) && (trigger < 0 || (t->wants && threshold < 0));
    if (wants != t->wants) {
        t->wants = wants;
        t->change = wants == t->high ? NH_NEVER : now + DELAY;
    }
    sooner(&next, t->trigger, trigger, elapsed);
    sooner(&next, t->threshold, threshold, elapsed);
    t->trigger = trigger;
    t->threshold = threshold;
    t->looked = now;
    next = now + (next < SHORTEST ? SHORTEST : next);
    nh_wake_at(p, t->change < next ? t->change : next);
}

static void power(nh_part *p, void *state, bool on) {
    timer *t = state;
    if (!on) {
        return;
    }
    t->change = NH_NEVER;
    show(p, t);
    look(p, t);
}

static void wake(nh_part *p, void *state) {
    timer *t = state;
    if (t->change <= nh_now(p)) {
        t->change = NH_NEVER;
        t->high = t->wants;
        show(p, t);
    }
    look(p, t);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    look(p, state);
}

const nh_model ne555 = {
    .name = "ne555",
    .state_size = sizeof(timer),
    .power = power,
    .wake = wake,
    .edge = edge,
};
