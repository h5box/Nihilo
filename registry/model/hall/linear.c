/* A Hall sensor whose voltage follows the field through the chip.
 *
 * Any part can use this model with pins VCC and OUT, an element `level` that is a supply at OUT, stimuli `field` in mT
 * (positive: a south pole at the marked side), `gain_error` and `rest_error`, and these parameters:
 *
 *   sense sense-least sense-most   mV for each mT: the usual piece and the ends of the range, where `gain_error` leads
 *   rest rest-least rest-most      volts without a field, where `rest_error` leads
 *   lowest highest                 volts between which the output stays; `highest` counts from VCC downwards if it is
 *                                  negative or zero
 *   delay starts takes             as in hall.c
 *
 * One whose output goes with the supply has the numbers above for the supply `at`, and beside them, for a second range:
 *
 *   low-at                         the supply of a second line of the table,
 *   low-sense -least -most         and the same numbers there
 *   gap-from gap-to                supplies between which it promises nothing
 *   low-rest -least -most          where the rest goes with the supply as well: the rest there
 *   warms                          share by which the sensitivity climbs for each degree above 25, with a stimulus
 * `temperature` bare                           1: its document forbids a capacitor straight at the output */
#include "nh_model.h"
#include <math.h>

/* A net without a capacitor is there at once behind the ohms of the output; one of more than 2 nF is not. */
#define SETTLED (50 * NH_NS)

typedef struct linear {
    bool runs, told, looks;
    double level;
} linear;

static nh_time ticks(double seconds) {
    return (nh_time)(seconds * (double)NH_S);
}

/* What of the range the stimulus from -1 to 1 asks for. */
static double within(double least, double usual, double most, double at) {
    return usual + at * (at < 0 ? usual - least : most - usual);
}

static double sense(nh_part *p, linear *s, double vcc) {
    double error = nh_stimulus(p, STIM_GAIN_ERROR);
    double volts =
        within(nh_param(p, PARAM_SENSE_LEAST), nh_param(p, PARAM_SENSE), nh_param(p, PARAM_SENSE_MOST), error);
#ifdef PARAM_LOW_AT
    double at = nh_param(p, PARAM_AT), from = nh_param(p, PARAM_GAP_FROM), to = nh_param(p, PARAM_GAP_TO);
    if (vcc > from && vcc < to && !s->told) {
        nh_fault(p, "%.2f V at VCC are between its two ranges, up to %.2f V and from %.2f V on", vcc, from, to);
        s->told = true;
    }
    if (vcc < (from + to) / 2) {
        at = nh_param(p, PARAM_LOW_AT);
        volts = within(nh_param(p, PARAM_LOW_SENSE_LEAST), nh_param(p, PARAM_LOW_SENSE),
                       nh_param(p, PARAM_LOW_SENSE_MOST), error);
    }
    volts *= vcc / at;
#else
    (void)s, (void)vcc;
#endif
#ifdef PARAM_WARMS
    volts *= 1 + nh_param(p, PARAM_WARMS) * (nh_stimulus(p, STIM_TEMPERATURE) - 25);
#endif
    return 1e-3 * volts;
}

static double rest_at(nh_part *p, double vcc) {
    double error = nh_stimulus(p, STIM_REST_ERROR);
    double rest = within(nh_param(p, PARAM_REST_LEAST), nh_param(p, PARAM_REST), nh_param(p, PARAM_REST_MOST), error);
#ifdef PARAM_LOW_REST
    if (vcc < (nh_param(p, PARAM_GAP_FROM) + nh_param(p, PARAM_GAP_TO)) / 2)
        return within(nh_param(p, PARAM_LOW_REST_LEAST), nh_param(p, PARAM_LOW_REST), nh_param(p, PARAM_LOW_REST_MOST),
                      error) *
               vcc / nh_param(p, PARAM_LOW_AT);
    return rest * vcc / nh_param(p, PARAM_AT);
#else
    (void)vcc;
    return rest;
#endif
}

static void follow(nh_part *p, linear *s) {
    double vcc = nh_volts(p, PIN_VCC), highest = nh_param(p, PARAM_HIGHEST);
    double rest = rest_at(p, vcc);
    double out = rest + sense(p, s, vcc) * nh_stimulus(p, STIM_FIELD);
#ifdef PARAM_ONE_POLE
    out = fmax(out, rest);
#endif
    s->level = fmin(fmax(out, nh_param(p, PARAM_LOWEST)), highest > 0 ? highest : vcc + highest);
    nh_tune(p, ELEM_LEVEL_VOLTS, s->level);
    /* The supply may move, and the output with it. */
    nh_wake_at(p, nh_now(p) + 100 * NH_US);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    nh_tune(p, ELEM_LEVEL_VOLTS, 0);
    if (!on)
        return;
    nh_load(p, PIN_VCC, nh_param(p, PARAM_TAKES));
    nh_wake_at(p, nh_now(p) + ticks(nh_param(p, PARAM_STARTS)));
}

static void wake(nh_part *p, void *state) {
    linear *s = state;
    bool first = !s->runs;
#ifdef PARAM_BARE
    if (s->looks && fabs(nh_volts(p, PIN_OUT) - s->level) > 0.1 * s->level)
        nh_fault(p, "a capacitor straight at OUT: the datasheet wants a resistor between them");
#endif
    s->looks = first;
    s->runs = true;
    follow(p, s);
    if (first)
        nh_wake_at(p, nh_now(p) + SETTLED);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    linear *s = state;
    (void)index, (void)value;
    if (s->runs)
        nh_wake_at(p, nh_now(p) + ticks(nh_param(p, PARAM_DELAY)));
}

const nh_model linear_hall_model = {
    .name = "linear-hall", .state_size = sizeof(linear), .power = power, .wake = wake, .stimulus = stimulus};
