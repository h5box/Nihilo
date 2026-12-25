/* Lite-On LTV-817 series, document BNS-OD-C131/A4 of September 2013. The current of the light makes one in the
 * phototransistor: figure 5 says how the ratio changes with it, figure 7 how with the warmth.
 *
 * Figure 5 was drawn from a piece of a lower rank; its shape is taken for all ranks. Not in here: the current that
 * grows by a quarter from 1 to 9 V (figure 6), and the 1 pF from one side to the other. */
#include "nh_math.h"
#include "nh_model.h"
#include <math.h>

/* The light is looked at so often. The document allows 18 us for an edge at 100 ohm, 4 us is typical. */
#define LOOK (10 * NH_US)
#define MOST_LIGHT 50e-3
#define MOST_AMPS 50e-3
#define MOST_VOLTS 35.0
#define MOST_WATTS 150e-3
#define BACKWARDS 6.0 /* of either */

typedef struct coupler {
    double amps;
    bool beyond, told;
} coupler;

typedef struct point {
    double x, y;
} point;

/* mA in the light, percent */
static const point RATIO[] = {{1, 75}, {2, 98}, {5, 118}, {10, 131}, {15, 135}, {20, 135}, {30, 128}, {50, 108}};
#define AT_5MA 118.0
/* degrees, share of the ratio at 25 */
static const point WARMTH[] = {{-30, 1.03}, {0, 1.06}, {25, 1}, {50, 0.9}, {75, 0.77}, {110, 0.57}};
/* degrees, decades of the current in the dark at 20 V: figure 9, a straight line */
static const point DARK[] = {{-25, -10.9}, {110, -5.4}};

static double line(const point *p, int count, double x) {
    if (x <= p[0].x)
        return p[0].y;
    for (int i = 1; i < count; i++)
        if (x <= p[i].x)
            return p[i - 1].y + (p[i].y - p[i - 1].y) * (x - p[i - 1].x) / (p[i].x - p[i - 1].x);
    return p[count - 1].y;
}

#define LINE(table, x) line(table, (int)(sizeof(table) / sizeof(table)[0]), x)

/* Below 1 mA the ratio goes on falling as it does from 2 to 1 mA. */
static double ratio(double milliamps) {
    if (milliamps <= 0)
        return 0;
    double share = LINE(RATIO, milliamps) / AT_5MA;
    return milliamps < 1 ? share * nh_pow(milliamps, 0.386) : share;
}

static void guard(nh_part *p, coupler *s, double light) {
    if (s->told)
        return;
    double led = nh_volts(p, PIN_A) - nh_volts(p, PIN_K), out = nh_volts(p, PIN_C) - nh_volts(p, PIN_E);
    double amps = nh_amps(p, ELEMENT_BODY);
    /* An edge is no overload: only what is still there at the next look. */
    bool beyond = light > MOST_LIGHT || amps > MOST_AMPS || amps * out > MOST_WATTS;
    s->told = true;
    if (led < -BACKWARDS)
        nh_fault(p, "%.1f V backwards at the light, it bears 6 V", -led);
    else if (out > MOST_VOLTS || out < -BACKWARDS)
        nh_fault(p, "%.1f V from collector to emitter, it bears 35 V, and 6 V backwards", out);
    else if (beyond && s->beyond && light > MOST_LIGHT)
        nh_fault(p, "%.0f mA through the light, it bears 50 mA", light * 1000);
    else if (beyond && s->beyond)
        nh_fault(p, "%.0f mA at %.1f V in the transistor, it bears 50 mA and 150 mW", amps * 1000, out);
    else
        s->told = false;
    s->beyond = beyond;
}

static void wake(nh_part *p, void *state) {
    coupler *s = state;
    double light = nh_amps(p, ELEMENT_LIGHT), air = nh_ambient(p);
    guard(p, s, light);
    double amps =
        light * ratio(light * 1000) * nh_stimulus(p, STIM_RATIO) * LINE(WARMTH, air) + nh_pow(10, LINE(DARK, air));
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

const nh_model ltv817_model = {.name = "ltv817", .state_size = sizeof(coupler), .power = power, .wake = wake};
