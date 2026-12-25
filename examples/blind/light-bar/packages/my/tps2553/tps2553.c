/* TPS2553: on and off by EN and by its supply; the limit itself is a transistor in package.nhl, which holds back at
 * once (the real one within 2 us). Two things are missing: the ramp of 0.7 to 1.1 ms with which the real one starts,
 * so that this one starts at its limit, which asks more of the supply in front of it; and that it switches off when
 * it gets too hot. FAULT stays open. */
#include "nh_model.h"

#define OVERDRIVE 0.0207     /* vov in volts, see package.nhl */
#define ON_AMPS 100e-6       /* table 6.5, RILIM = 210k */
#define ON_DELAY (1 * NH_MS) /* figure 6-1; 3 ms at the most */

typedef struct {
    bool on;
} tps2553_state;

static void off(nh_part *p, tps2553_state *s) {
    s->on = false;
    nh_tune(p, ELEM_PASS_CLOSED, 0);
    nh_load(p, PIN_IN, 0);
    nh_wake_at(p, NH_NEVER);
}

static void wake(nh_part *p, void *state) { /* the delay is over */
    tps2553_state *s = state;
    s->on = true;
    nh_load(p, PIN_IN, ON_AMPS);
    nh_tune(p, ELEM_LIM_KP, 2 * nh_stimulus(p, STIM_LIMIT) / (OVERDRIVE * OVERDRIVE));
    nh_tune(p, ELEM_PASS_CLOSED, 1);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    if (pin != PIN_EN)
        return;
    if (high)
        nh_wake_at(p, nh_now(p) + ON_DELAY);
    else
        off(p, state);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        off(p, state);
    else if (nh_level(p, PIN_EN))
        nh_wake_at(p, nh_now(p) + ON_DELAY);
}

const nh_model tps2553 = {
    .name = "tps2553",
    .state_size = sizeof(tps2553_state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
