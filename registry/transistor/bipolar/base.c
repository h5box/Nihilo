/* What the circuit elements of a bipolar transistor do not know: a base that is pulled below its emitter breaks
 * through from a few volts on, and its gain is worse from then on.
 *
 * The file of a part defines PNP if it is one, VEBO, the most that its datasheet allows, and CROWD, the saturation
 * current of the diode that takes gain away at high currents, if pieces differ in it. */
#include "nh_model.h"

/* The intervals differ, and none is a multiple of a usual switching period: a base that is switched is seen at
 * another moment each time. */
static const nh_time INTERVALS[] = {1000703 * NH_NS, 1100309 * NH_NS, 900107 * NH_NS};

typedef struct base {
    uint8_t turn;
} base;

static void wake(nh_part *p, void *state) {
    base *b = state;
#ifdef PNP
    double back = nh_volts(p, PIN_B) - nh_volts(p, PIN_E);
#else
    double back = nh_volts(p, PIN_E) - nh_volts(p, PIN_B);
#endif
    if (back > VEBO)
        nh_fault(p, "%.1f V backwards between base and emitter: it bears %.0f V", back, VEBO);
    b->turn = (uint8_t)((b->turn + 1) % 3);
    nh_wake_at(p, nh_now(p) + INTERVALS[b->turn]);
}

static void droop(nh_part *p) {
#ifdef CROWD
    nh_tune(p, ELEM_CROWD_IS, CROWD * nh_stimulus(p, STIM_DROOP));
#else
    (void)p;
#endif
}

static void power(nh_part *p, void *state, bool on) {
    base *b = state;
    droop(p);
    if (on)
        nh_wake_at(p, nh_now(p) + INTERVALS[b->turn]);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    droop(p);
}

const nh_model base_model = {
    .name = "base",
    .state_size = sizeof(base),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
