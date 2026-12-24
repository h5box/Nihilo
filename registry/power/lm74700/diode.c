/* Turns the gate of an outside transistor so that current passes from ANODE to CATHODE only. */
#include "nh_model.h"

#define ON_DELAY (1400 * NH_NS)
#define OFF_DELAY (450 * NH_NS)
#define ENABLE_DELAY (75 * NH_US)
/* How soon it is seen how far the pump has come. */
#define INTERVAL (100 * NH_US)
#define PUMP_GOOD 6.6
#define PUMP_BAD 5.68
#define PUMP_AMPS 300e-6
#define SELF_AMPS 80e-6
#define ASLEEP_AMPS 1e-6

typedef struct controller {
    nh_time change; /* when the gate follows; NH_NEVER while it is as it should be */
    nh_time ready;  /* EN has been high for long enough */
    bool open;
} controller;

static double pump(nh_part *p) {
    return nh_volts(p, PIN_VCAP) - nh_volts(p, PIN_ANODE);
}

static void turn(nh_part *p, controller *s, bool open) {
    s->open = open;
    s->change = NH_NEVER;
    nh_tune(p, ELEM_SHUT_CLOSED, !open);
    nh_tune(p, ELEM_OPEN_CLOSED, open);
}

static void decide(nh_part *p, controller *s) {
    nh_time now = nh_now(p);
    if (!nh_level(p, PIN_EN)) {
        turn(p, s, false);
        nh_wake_at(p, NH_NEVER);
        return;
    }
    bool pumped = pump(p) > (s->open ? PUMP_BAD : PUMP_GOOD);
    bool want = pumped && now >= s->ready && !nh_level(p, PIN_CATHODE);
    if (want == s->open)
        s->change = NH_NEVER;
    else if (s->change == NH_NEVER)
        s->change = now + (want ? ON_DELAY : OFF_DELAY);
    else if (s->change <= now)
        turn(p, s, want);
    nh_time next = now + INTERVAL;
    nh_wake_at(p, s->change < next ? s->change : next);
}

static void enable(nh_part *p, controller *s) {
    bool on = nh_level(p, PIN_EN);
    s->ready = nh_now(p) + ENABLE_DELAY;
    nh_tune(p, ELEM_CHARGE_AMPS, on ? PUMP_AMPS : 0);
    nh_tune(p, ELEM_SELF_AMPS, on ? SELF_AMPS : ASLEEP_AMPS);
}

static void power(nh_part *p, void *state, bool on) {
    controller *s = state;
    if (!on)
        return;
    s->change = NH_NEVER;
    enable(p, s);
    decide(p, s);
}

static void wake(nh_part *p, void *state) {
    decide(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    controller *s = state;
    (void)high;
    if (pin == PIN_EN)
        enable(p, s);
    decide(p, s);
}

const nh_model diode_controller = {
    .name = "diode_controller",
    .state_size = sizeof(controller),
    .power = power,
    .wake = wake,
    .edge = edge,
};
