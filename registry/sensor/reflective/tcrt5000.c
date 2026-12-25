/* Vishay TCRT5000L, document 83760, rev. 1.7. The current of the emitter makes one in the phototransistor: figure 6
 * says how much with a mirror 5 mm away, figure 9 how it changes with the distance and figure 5 with the warmth.
 *
 * Not in here: how fast it is, of which the document says nothing; daylight, which its filter blocks in part; the
 * current that grows by a seventh from 1 to 30 V (figure 7). */
#include "nh_math.h"
#include "nh_model.h"
#include <math.h>

/* The emitter is looked at so often: the light follows its current within this time, an estimate. */
#define LOOK (20 * NH_US)
#define MOST_AMPS 60e-3
#define MOST_VOLTS 70.0
#define BACKWARDS 5.0 /* of either */
#define DARK 10e-9    /* typical, at 20 V */

typedef struct sensor {
    double amps;
    bool beyond, told;
} sensor;

typedef struct point {
    double x, y;
} point;

/* mA in the emitter, mA in the collector */
static const point CURRENT[] = {{0.2, 0.005}, {0.3, 0.01}, {1, 0.057}, {2, 0.145}, {5, 0.45},
                                {10, 1},      {20, 2.1},   {50, 5.4},  {100, 9.7}};
/* mm, share of the most */
static const point DISTANCE[] = {{0.2, 0},    {0.5, 0.62}, {1, 0.83},   {1.5, 0.93}, {2.4, 1},
                                 {3, 0.975},  {4, 0.89},   {5, 0.775},  {6, 0.665},  {8, 0.475},
                                 {10, 0.355}, {12, 0.27},  {14, 0.215}, {15.6, 0.19}};
#define MIRROR 0.775 /* the 5 mm of figure 3 */
/* degrees, share of the current at 25 */
static const point WARMTH[] = {{-25, 0.855}, {-10, 0.91}, {0, 0.94},   {10, 0.97}, {25, 1},
                               {40, 1.01},   {60, 0.985}, {70, 0.965}, {85, 0.915}};

static double line(const point *p, int count, double x) {
    if (x <= p[0].x)
        return p[0].y;
    for (int i = 1; i < count; i++)
        if (x <= p[i].x)
            return p[i - 1].y + (p[i].y - p[i - 1].y) * (x - p[i - 1].x) / (p[i].x - p[i - 1].x);
    return p[count - 1].y;
}

#define COUNT(a) ((int)(sizeof(a) / sizeof(a)[0]))

/* A straight line on the logarithmic paper of figure 6, and as its square below it. */
static double collector(double milliamps) {
    const point *c = CURRENT;
    if (milliamps <= c[0].x)
        return milliamps > 0 ? c[0].y * milliamps * milliamps / (c[0].x * c[0].x) : 0;
    int i = 1;
    while (i < COUNT(CURRENT) - 1 && milliamps > c[i].x)
        i++;
    double slope = nh_log(c[i].y / c[i - 1].y) / nh_log(c[i].x / c[i - 1].x);
    return c[i].y * nh_exp(slope * nh_log(milliamps / c[i].x));
}

static double light(nh_part *p) {
    double far = nh_stimulus(p, STIM_DISTANCE) * 1000, last = DISTANCE[COUNT(DISTANCE) - 1].x;
    double share = line(DISTANCE, COUNT(DISTANCE), far) * (far > last ? last * last / (far * far) : 1);
    return share / MIRROR * nh_stimulus(p, STIM_REFLECT) * nh_stimulus(p, STIM_GAIN) *
           line(WARMTH, COUNT(WARMTH), nh_stimulus(p, STIM_TEMPERATURE));
}

static void guard(nh_part *p, sensor *s, double emitter) {
    if (s->told)
        return;
    double led = nh_volts(p, PIN_A) - nh_volts(p, PIN_K), out = nh_volts(p, PIN_C) - nh_volts(p, PIN_E);
    s->told = true;
    if (led < -BACKWARDS)
        nh_fault(p, "%.1f V backwards at the emitter, it bears 5 V", -led);
    else if (out > MOST_VOLTS || out < -BACKWARDS)
        nh_fault(p, "%.1f V from collector to emitter, it bears 70 V, and 5 V backwards", out);
    else if (emitter > MOST_AMPS && s->beyond)
        nh_fault(p, "%.0f mA through the emitter, it bears 60 mA for longer than 10 us", emitter * 1000);
    else
        s->told = false;
    s->beyond = emitter > MOST_AMPS;
}

static void wake(nh_part *p, void *state) {
    sensor *s = state;
    double emitter = nh_amps(p, ELEMENT_LED);
    guard(p, s, emitter);
    double amps = DARK + collector(emitter * 1000) / 1000 * light(p);
    if (fabs(amps - s->amps) > 1e-3 * s->amps) {
        s->amps = amps;
        nh_tune(p, ELEM_DETECTOR_AMPS, amps);
    }
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model tcrt5000_model = {.name = "tcrt5000", .state_size = sizeof(sensor), .power = power, .wake = wake};
