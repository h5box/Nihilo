/* Sharp GP2Y0A21YK0F, E4-A00201EN: the voltage of figure 3 for the distance, a new one after each measurement.
 *
 * Left out: noise, the pulses of its lamp on the supply, sunlight, and that dark things look a little farther away.
 * What its output does before the first measurement is over the document calls unstable; here it is 0 V. */
#include "nh_model.h"

#define TO_OUTPUT (5 * NH_MS)

typedef struct sensor {
    double volts;
    bool shows; /* a result is on its way to the output */
} sensor;

typedef struct point {
    double inverse, volts; /* 1/cm */
} point;

/* Read from figure 3; what lies beyond 80 cm goes on straight. */
static const point CURVE[] = {{0, 0.06},        {1 / 80.0, 0.4},  {1 / 50.0, 0.59}, {1 / 40.0, 0.73}, {1 / 30.0, 0.91},
                              {1 / 25.0, 1.07}, {1 / 20.0, 1.31}, {1 / 15.0, 1.64}, {1 / 10.0, 2.32}, {1 / 8.0, 2.73},
                              {1 / 7.0, 2.98},  {1 / 6.0, 3.14},  {1 / 5.0, 3.09}};
#define COUNT ((int)(sizeof CURVE / sizeof CURVE[0]))

static double curve(double cm) {
    /* Figure 2: from 5 cm it falls straight to nothing. */
    if (cm <= 5)
        return CURVE[COUNT - 1].volts * cm / 5;
    int i = 1;
    while (i < COUNT - 1 && CURVE[i].inverse < 1 / cm)
        i++;
    const point *a = &CURVE[i - 1], *b = &CURVE[i];
    return a->volts + (b->volts - a->volts) * (1 / cm - a->inverse) / (b->inverse - a->inverse);
}

static nh_time takes(nh_part *p) {
    return (nh_time)((38.3 + 9.6 * nh_stimulus(p, STIM_SLOWNESS)) * NH_MS);
}

static void power(nh_part *p, void *state, bool on) {
    sensor *s = state;
    if (!on)
        return;
    s->shows = false;
    nh_wake_at(p, nh_now(p) + takes(p));
}

static void wake(nh_part *p, void *state) {
    sensor *s = state;
    if (s->shows) {
        nh_tune(p, ELEM_OUT_VOLTS, s->volts);
        nh_wake_at(p, nh_now(p) + takes(p) - TO_OUTPUT);
    } else {
        double typical = curve(nh_stimulus(p, STIM_DISTANCE) * 100);
        double volts =
            typical + 0.15 * nh_stimulus(p, STIM_OFFSET) + 0.25 * nh_stimulus(p, STIM_SPAN) * (typical - 0.4) / 1.9;
        s->volts = volts > 0 ? volts : 0;
        nh_wake_at(p, nh_now(p) + TO_OUTPUT);
    }
    s->shows = !s->shows;
}

const nh_model gp2y0a21 = {.name = "GP2Y0A21YK0F", .state_size = sizeof(sensor), .power = power, .wake = wake};
