/* A body with a heater and a thermistor: one heat capacity, one way out for the heat. */
#include "nh_math.h"
#include "nh_model.h"

#include <math.h>

#define KELVIN 273.15
#define NOMINAL_C 25.0
#define VOLTS_PER_DEGREE 0.01
/* Heat hardly changes meanwhile, unless somebody switches it, and that is an edge. */
#define LOOK (5 * NH_MS)
/* After an edge the voltage is on its way; what it gets to counts from the edge on. */
#define SETTLED (5 * NH_US)

typedef struct body {
    double body, sensor; /* C */
    double watts;        /* since `since`; not known yet while `unsettled` */
    nh_time since;
    bool unsettled, scorched;
} body;

static double watts(nh_part *p) {
    double amps = nh_amps(p, ELEMENT_WIRE);
    return amps * amps * nh_param(p, PARAM_OHMS);
}

/* The air, or what the thermistor touches, once more after `seconds` at the same power. */
static void warm(nh_part *p, body *b, double watts) {
    nh_time now = nh_now(p);
    double seconds = (double)(now - b->since) / (double)NH_S;
    b->since = now;
    if (seconds <= 0)
        return;
    double theta = nh_param(p, PARAM_KELVIN_PER_WATT) / nh_stimulus(p, STIM_DRAUGHT);
    double air = nh_stimulus(p, STIM_TEMPERATURE), end = air + watts * theta, was = b->body;
    b->body = end + (was - end) * nh_exp(-seconds / (theta * nh_param(p, PARAM_JOULES_PER_KELVIN)));
    double touched = nh_stimulus(p, STIM_LOOSE) > 0.5 ? air : (was + b->body) / 2;
    double lag = nh_param(p, PARAM_LAG);
    b->sensor = lag > 0 ? touched + (b->sensor - touched) * nh_exp(-seconds / lag) : touched;
}

static void show(nh_part *p, body *b) {
    double x = 1 / (b->sensor + KELVIN) - 1 / (NOMINAL_C + KELVIN);
    nh_tune(p, ELEM_SENSOR_OHMS, nh_param(p, PARAM_SENSOR_OHMS) * nh_exp(nh_param(p, PARAM_BETA) * x));
    nh_tune(p, ELEM_METER_VOLTS, b->body * VOLTS_PER_DEGREE);
    nh_tell(p, NH_TEMPERATURE, b->body);
    double bears = nh_param(p, PARAM_BEARS);
    if (b->body > bears && !b->scorched) {
        b->scorched = true;
        nh_fault(p, "the body gets hotter than the %g C that it bears", bears);
    }
}

static void power(nh_part *p, void *state, bool on) {
    body *b = state;
    if (!on)
        return;
    b->body = b->sensor = nh_stimulus(p, STIM_TEMPERATURE);
    b->since = nh_now(p);
    b->unsettled = true;
    show(p, b);
    nh_wake_at(p, nh_now(p) + SETTLED);
}

static void wake(nh_part *p, void *state) {
    body *b = state;
    double now = watts(p);
    /* Between two looks without an edge it goes in a straight line. */
    warm(p, b, b->unsettled ? now : (b->watts + now) / 2);
    b->watts = now;
    b->unsettled = false;
    show(p, b);
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    body *b = state;
    (void)pin, (void)high;
    /* Until here it was as at the last look. */
    if (!b->unsettled)
        warm(p, b, b->watts);
    b->unsettled = true;
    nh_wake_at(p, nh_now(p) + SETTLED);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    if (index == STIM_BURNT) {
        nh_tune(p, ELEM_WHOLE_CLOSED, value <= 0.5);
        edge(p, state, PIN_H1, false);
    }
}

const nh_model heated_body = {
    .name = "heated_body",
    .state_size = sizeof(body),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
};
