/* TPS7A4700: what its eight pins ask for, and how fast NR gets there. Typical values of SBVS204F. */
#include "nh_model.h"

#define GAP 1.1977 /* that 1.4 V come out with all pins open */
#define FEEDBACK 265.5e3
#define TO_GROUND 1.572e6
#define FAST_AMPS 52e-6 /* with what comes through 100 kohm: figure 21, 65 ms to 5 V with 1 uF */
#define THERE 0.998
#define INTERVAL (100 * NH_US)
#define RUN_AMPS 0.58e-3
#define DOWN_AMPS 2.55e-6

typedef struct reference_state {
    bool on;
    double wanted; /* 0 while it is off, and until the pins have settled */
} reference_state;

static double asked(nh_part *p) {
    static const struct {
        uint8_t pin;
        double ohms;
    } STEPS[] = {
        {PIN_P0V1, 3.2e6}, {PIN_P0V2, 1.6e6}, {PIN_P0V4, 800e3},  {PIN_P0V8, 400e3},
        {PIN_P1V6, 200e3}, {PIN_P3V2, 100e3}, {PIN_P6V4_1, 50e3}, {PIN_P6V4_2, 50e3},
    };
    double amps = GAP / TO_GROUND;
    for (unsigned i = 0; i < sizeof STEPS / sizeof STEPS[0]; i++)
        amps += (GAP - nh_volts(p, STEPS[i].pin)) / STEPS[i].ohms;
    double volts = GAP + amps * FEEDBACK;
    return volts > 0 ? volts : 0;
}

static void decide(nh_part *p, reference_state *s, bool on, bool settled) {
    if (!on || !s->on)
        s->wanted = 0;
    else if (s->wanted == 0 && settled)
        s->wanted = asked(p);
    s->on = on;
    bool charges = on && nh_volts(p, PIN_NR) < THERE * s->wanted;
    nh_tune(p, ELEM_RUNS_CLOSED, on);
    nh_tune(p, ELEM_STOPS_CLOSED, !on);
    nh_tune(p, ELEM_TARGET_VOLTS, s->wanted);
    nh_tune(p, ELEM_CHARGE_AMPS, charges ? FAST_AMPS : 0);
    nh_load(p, PIN_IN_A, on ? RUN_AMPS : DOWN_AMPS);
    nh_wake_at(p, (on && s->wanted == 0) || charges ? nh_now(p) + INTERVAL : NH_NEVER);
}

static void power(nh_part *p, void *state, bool on) {
    decide(p, state, on && nh_level(p, PIN_EN), false);
}

static void wake(nh_part *p, void *state) {
    decide(p, state, nh_level(p, PIN_EN), true);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    if (pin == PIN_EN)
        decide(p, state, high, false);
}

const nh_model reference = {
    .name = "reference",
    .state_size = sizeof(reference_state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
