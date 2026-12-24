/* The supply itself is a circuit element. This only watches for currents that no such device gives. */
#include "nh_model.h"

#define LOOK (1 * NH_MS)
#define MOST_AMPS 10.0
#define TIMES 3

typedef struct supply_state {
    int seen;
} supply_state;

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        nh_wake_at(p, nh_now(p) + LOOK);
}

static void wake(nh_part *p, void *state) {
    supply_state *s = state;
    double amps = nh_amps(p, ELEMENT_S);
    s->seen = amps > MOST_AMPS || amps < -MOST_AMPS ? s->seen + 1 : 0;
    if (s->seen == TIMES) {
        nh_note(p, "%.3g A for 3 ms: no such supply does that. Adapter of world/adapter stops where a real one would",
                amps);
        return; /* once is enough */
    }
    nh_wake_at(p, nh_now(p) + LOOK);
}

const nh_model bench_supply = {
    .name = "bench_supply",
    .state_size = sizeof(supply_state),
    .power = power,
    .wake = wake,
};
