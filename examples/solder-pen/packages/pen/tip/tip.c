/* A heater, the tip that it warms, and the air or the joint that takes the heat away. */
#include "nh_model.h"

/* Joules for a degree, and watts for a degree between the two and into the air; see package.nhl. */
#define HEATER 0.8
#define TIP 1.0
/* Of the tip that they were fitted to. */
#define GRAMS 10.5
#define BETWEEN 0.2
#define INTO_AIR 0.025
#define INTO_JOINT 0.25
#define JOINT_C 25.0
/* Its handle is as warm as the air. Above 550 C the iron coat of a tip is gone within minutes, and plastic that it
 * touches burns: an estimate. */
#define BEARS_C 550.0
#define LOOK (2 * NH_MS)
/* After an edge the voltage is on its way; what it gets to counts from the edge on. */
#define SETTLED (5 * NH_US)
#define STEP 0.02

typedef struct tip {
    double heater, tip; /* C */
    double watts;       /* since `since`; not known yet while `unsettled` */
    nh_time since;
    bool unsettled, burnt;
} tip;

static double watts(nh_part *p) {
    double amps = nh_amps(p, ELEMENT_WIRE);
    return amps * amps * nh_param(p, PARAM_OHMS);
}

static void warm(nh_part *p, tip *t, double heat) {
    nh_time now = nh_now(p);
    double left = (double)(now - t->since) / (double)NH_S, air = nh_stimulus(p, STIM_TEMPERATURE);
    double joint = nh_stimulus(p, STIM_SOLDER) * INTO_JOINT;
    double heavy = nh_param(p, PARAM_GRAMS) / GRAMS;
    t->since = now;
    while (left > 0) {
        double dt = left < STEP ? left : STEP, over = BETWEEN * (t->heater - t->tip);
        t->heater += (heat - over) / (HEATER * heavy) * dt;
        t->tip += (over - INTO_AIR * (t->tip - air) - joint * (t->tip - JOINT_C)) / (TIP * heavy) * dt;
        left -= dt;
    }
}

static void show(nh_part *p, tip *t) {
    bool blind = nh_stimulus(p, STIM_BLIND) > 0.5;
    nh_tune(p, ELEM_COUPLE_VOLTS,
            blind ? 0 : (t->tip - nh_stimulus(p, STIM_TEMPERATURE)) * nh_param(p, PARAM_UV_PER_DEGREE) * 1e-6);
    nh_tell(p, NH_TEMPERATURE, t->tip);
    if (t->tip > BEARS_C && !t->burnt) {
        t->burnt = true;
        nh_fault(p, "the tip gets hotter than %g C", BEARS_C);
    }
}

static void wire(nh_part *p) {
    nh_tune(p, ELEM_WHOLE_CLOSED, nh_stimulus(p, STIM_AWAY) <= 0.5 && nh_stimulus(p, STIM_BROKEN) <= 0.5);
}

static void power(nh_part *p, void *state, bool on) {
    tip *t = state;
    if (!on)
        return;
    t->heater = t->tip = nh_stimulus(p, STIM_BEGINS);
    t->since = nh_now(p);
    t->unsettled = true;
    wire(p);
    show(p, t);
    nh_wake_at(p, nh_now(p) + SETTLED);
}

static void wake(nh_part *p, void *state) {
    tip *t = state;
    double now = watts(p);
    warm(p, t, t->unsettled ? now : (t->watts + now) / 2);
    t->watts = now;
    t->unsettled = false;
    show(p, t);
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    tip *t = state;
    (void)pin, (void)high;
    if (!t->unsettled)
        warm(p, t, t->watts);
    t->unsettled = true;
    nh_wake_at(p, nh_now(p) + SETTLED);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)value;
    if (index == STIM_AWAY || index == STIM_BROKEN)
        wire(p);
    edge(p, state, PIN_HEAT, false);
}

const nh_model iron_tip = {
    .name = "iron_tip",
    .state_size = sizeof(tip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
};
