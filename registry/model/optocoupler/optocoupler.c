/* An optocoupler with a transistor. The current of the element `light`, a resistor, since both ends of
 * a coupler that nobody uses may be on one net, makes one in the base of the element `pass`, by
 * way of the element `photo`; saturation and slowness are those of the transistor and its capacitances.
 *
 * `ratio`, a stimulus, is the collector current for each ampere in the light, at the light and the warmth at which the
 * document tells it. The params share-..ma and share-..c have what is left of it with other light and at other
 * temperatures, `gain` is that of the transistor, `dark` its collector current at 25 C without light.
 * What a document tells besides may be params too: `most-light` and `most-amps`, amperes in the light and at the
 * collector, `backwards`, volts from emitter to collector, and `burns`, the watts of the transistor alone. Its current
 * shows at the element `series`. */
#include "nh_math.h"
#include "nh_model.h"
#include <math.h>

/* The light is looked at so often: an edge comes over up to that much later. */
#define LOOK (10 * NH_US)
/* Decades of the current in the dark for each degree: three makers' curves lie between 0.040 and 0.042. */
#define DARK_SLOPE 0.041
/* What is exactly at its limit is within it, whatever the solver leaves in the last digits. */
#define ROUND 1.001

typedef struct coupler {
    double amps;
    bool told, beyond;
} coupler;

typedef struct point {
    double x;
    int param;
} point;

/* mA in the light */
static const point LIGHT[] = {
    {0.5, PARAM_SHARE_500UA}, {1, PARAM_SHARE_1MA},   {2, PARAM_SHARE_2MA},   {5, PARAM_SHARE_5MA},
    {10, PARAM_SHARE_10MA},   {20, PARAM_SHARE_20MA}, {50, PARAM_SHARE_50MA},
};
/* degrees; at 25 it is 1 */
static const point WARMTH[] = {{-40, PARAM_SHARE_M40C}, {0, PARAM_SHARE_0C},   {25, -1},
                               {50, PARAM_SHARE_50C},   {75, PARAM_SHARE_75C}, {100, PARAM_SHARE_100C}};
#define COUNT(table) ((int)(sizeof(table) / sizeof(table)[0]))

static double at(nh_part *p, const point *one) {
    return one->param < 0 ? 1 : nh_param(p, one->param);
}

/* Straight between two points of the logarithms, and on in the same direction below the first. */
static double by_light(nh_part *p, double amps) {
    double milliamps = amps * 1000;
    if (milliamps <= 0)
        return 0;
    if (milliamps >= LIGHT[COUNT(LIGHT) - 1].x)
        return at(p, &LIGHT[COUNT(LIGHT) - 1]);
    int i = 1;
    while (milliamps > LIGHT[i].x)
        i++;
    double low = nh_log(at(p, &LIGHT[i - 1])), high = nh_log(at(p, &LIGHT[i]));
    return nh_exp(low + (high - low) * nh_log(milliamps / LIGHT[i - 1].x) / nh_log(LIGHT[i].x / LIGHT[i - 1].x));
}

static double by_warmth(nh_part *p, double celsius) {
    int i = 1;
    while (i < COUNT(WARMTH) - 1 && celsius > WARMTH[i].x)
        i++;
    double low = at(p, &WARMTH[i - 1]), high = at(p, &WARMTH[i]);
    return fmax(low + (high - low) * (celsius - WARMTH[i - 1].x) / (WARMTH[i].x - WARMTH[i - 1].x), 0.0);
}

static void wake(nh_part *p, void *state) {
    coupler *s = state;
    double back = nh_volts(p, PIN_K) - nh_volts(p, PIN_A), across = nh_volts(p, PIN_C) - nh_volts(p, PIN_E);
    if (!s->told && back > nh_param(p, PARAM_LIGHT_REVERSE)) {
        s->told = true;
        nh_fault(p, "%.1f V backwards at the light, it bears %.3g V", back, nh_param(p, PARAM_LIGHT_REVERSE));
    } else if (!s->told && across > nh_param(p, PARAM_BEARS)) {
        s->told = true;
        nh_fault(p, "%.1f V from collector to emitter, it bears %.3g V", across, nh_param(p, PARAM_BEARS));
    }
#ifdef PARAM_BACKWARDS
    if (!s->told && -across > nh_param(p, PARAM_BACKWARDS)) {
        s->told = true;
        nh_fault(p, "%.1f V from emitter to collector, it bears %.3g V", -across, nh_param(p, PARAM_BACKWARDS));
    }
#endif
    double light = nh_amps(p, ELEMENT_LIGHT), air = nh_ambient(p), passes = nh_amps(p, ELEMENT_SERIES);
    const char *what = NULL;
    double has = 0, most = 0;
#ifdef PARAM_MOST_LIGHT
    if (light > ROUND * nh_param(p, PARAM_MOST_LIGHT))
        what = "%.0f mA through the light, it bears %.0f mA", has = light, most = nh_param(p, PARAM_MOST_LIGHT);
#endif
#ifdef PARAM_MOST_AMPS
    if (passes > ROUND * nh_param(p, PARAM_MOST_AMPS))
        what = "%.0f mA through the transistor, it bears %.0f mA", has = passes, most = nh_param(p, PARAM_MOST_AMPS);
#endif
#ifdef PARAM_BURNS
    if (passes * across > ROUND * nh_param(p, PARAM_BURNS))
        what = "%.0f mW in the transistor, it bears %.0f mW", has = passes * across, most = nh_param(p, PARAM_BURNS);
#endif
    /* An edge is no overload: only what is still there at the next look. */
    if (what && s->beyond && !s->told) {
        s->told = true;
        nh_fault(p, what, has * 1000, most * 1000);
    }
    s->beyond = what != NULL;
    double out = light * by_light(p, light) * nh_stimulus(p, STIM_RATIO) * by_warmth(p, air) +
                 nh_param(p, PARAM_DARK) * nh_pow(10, DARK_SLOPE * (air - 25));
    double amps = out / nh_param(p, PARAM_GAIN);
    if (fabs(amps - s->amps) > 1e-3 * s->amps) {
        s->amps = amps;
        nh_tune(p, ELEM_PHOTO_AMPS, amps);
    }
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model optocoupler_model = {
    .name = "optocoupler",
    .state_size = sizeof(coupler),
    .power = power,
    .wake = wake,
};
