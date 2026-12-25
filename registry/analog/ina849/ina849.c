/* TI INA849 (SBOS945B) operating-window monitor: checks total supply span (8 V..36 V)
 * and input common-mode range ((VEE + 2.5 V) to (VCC - 2.5 V)) after supply settles. */
#include "nh_model.h"

#include <math.h>

#define LOOK (100 * NH_US)
#define STEADY (1 * NH_MS)
#define MOVES 0.02
#define TOL 2e-3

typedef struct ina_watch {
    double supply;
    nh_time since;
    bool told;
} ina_watch;

static void look(nh_part *p, void *state) {
    ina_watch *w = state;
    nh_wake_at(p, nh_now(p) + LOOK);
    double lower = nh_volts(p, PIN_VEE);
    double upper = nh_volts(p, PIN_VCC);
    double supply = upper - lower;
    if (fabs(supply - w->supply) > MOVES * fabs(supply) + 0.05)
        w->since = nh_now(p);
    w->supply = supply;
    if (nh_now(p) - w->since < STEADY || w->told)
        return;
    double least = nh_param(p, PARAM_LEAST);
    double most = nh_param(p, PARAM_MOST);
    if (supply < least - TOL || supply > most + TOL) {
        w->told = true;
        nh_fault(p, "INA849 supply span is %.2f V: requires %.1f V to %.1f V (SBOS945B p. 4)", supply, least, most);
        return;
    }
    double low = lower + nh_param(p, PARAM_FLOOR) - TOL;
    double high = upper - nh_param(p, PARAM_HEADROOM) + TOL;
    double inp = nh_volts(p, PIN_INP);
    double inn = nh_volts(p, PIN_INN);
    if (inp < low || inp > high) {
        w->told = true;
        nh_fault(p, "INA849 INP is %.2f V: input common-mode range is %.2f V to %.2f V (SBOS945B p. 5)", inp, low + TOL,
                 high - TOL);
    } else if (inn < low || inn > high) {
        w->told = true;
        nh_fault(p, "INA849 INN is %.2f V: input common-mode range is %.2f V to %.2f V (SBOS945B p. 5)", inn, low + TOL,
                 high - TOL);
    }
}

static void power(nh_part *p, void *state, bool on) {
    ina_watch *w = state;
    if (!on)
        return;
    *w = (ina_watch){.since = nh_now(p)};
    look(p, state);
}

const nh_model ina849_model = {
    .name = "ina849",
    .state_size = sizeof(ina_watch),
    .power = power,
    .wake = look,
};
