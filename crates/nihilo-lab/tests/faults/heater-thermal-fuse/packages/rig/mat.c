/* A mat that a current warms, a thermistor that follows it and a fuse that melts. */
#include "nh_model.h"
#include <math.h>

#define STEP (20 * NH_MS)

typedef struct mat {
    double celsius;
} mat;

static void tell(nh_part *p, const mat *m) {
    double sensed = nh_stimulus(p, STIM_LOST) > 0.5 ? nh_ambient(p) : m->celsius;
    double ohms = 10e3 * exp(nh_param(p, PARAM_BETA) * (1 / (sensed + 273.15) - 1 / 298.15));
    nh_tune(p, ELEM_NTC_OHMS, ohms);
    nh_tune(p, ELEM_SAYS_VOLTS, m->celsius / 10);
    nh_tell(p, NH_TEMPERATURE, m->celsius);
}

static void on_power(nh_part *p, void *state, bool on) {
    mat *m = state;
    if (on) {
        m->celsius = nh_ambient(p);
        tell(p, m);
        nh_wake_at(p, nh_now(p) + STEP);
    }
}

static void on_wake(nh_part *p, void *state) {
    mat *m = state;
    double amps = nh_amps(p, ELEMENT_HEAT), seconds = (double)STEP / (double)NH_S;
    double watts = amps * amps * nh_param(p, PARAM_HEATS);
    m->celsius +=
        (watts - (m->celsius - nh_ambient(p)) / nh_param(p, PARAM_ESCAPE)) / nh_param(p, PARAM_STORE) * seconds;
    if (m->celsius > nh_param(p, PARAM_OPENS) && nh_stimulus(p, STIM_STUCK) < 0.5) {
        nh_tune(p, ELEM_FUSE_CLOSED, 0);
    }
    tell(p, m);
    nh_wake_at(p, nh_now(p) + STEP);
}

const nh_model mat_model = {.name = "mat", .state_size = sizeof(mat), .power = on_power, .wake = on_wake};
