/* A switch from the supply to a load that lets a small share of its current out of another pin, while a second input
 * asks for it. In the circuit of the part stand `switch pass SUPPLY OUTPUT` and `load mirror SUPPLY SENSE`; no `ldo`,
 * which would hold an output at ground that a coil draws below it. Where a resistor sets the limit of the current,
 * `supply set LIMIT GND` measures it.
 *
 * The parameters: quiet      current  its own while it is on
 *                 mirror     number   the current of the pin for each ampere of the output
 *                 fault      current  out of the pin while the limit holds the output
 *                 most       current  the limit of the part itself
 *                 set_volts  voltage, where a resistor sets the limit: what stands there behind
 *                 set_ohms   resistance of the same pin while it is measured, and
 *                 set_share  number   the limit times its resistor, in volts */
#include <math.h>

#include "nh_model.h"

#if defined PIN_INPUT
#define INPUT PIN_INPUT
#else
#define INPUT PIN_IN
#endif

#if defined PIN_VS
#define SUPPLY PIN_VS
#else
#define SUPPLY PIN_VCC
#endif

#if defined PIN_DIAG_EN
#define ASKS PIN_DIAG_EN
#elif defined PIN_DEN
#define ASKS PIN_DEN
#elif defined PIN_SEN
#define ASKS PIN_SEN
#endif

/* How often it looks at the current, and which difference is none: a source that never rests keeps the simulation
 * from taking long steps. */
#define LOOK (50 * NH_US)
#define SAME 0.002
#define LEAST_AMPS 0.1e-6

typedef struct high {
    double mirror, limit;
    bool on;
} high;

static void lets(nh_part *p, high *s, double amps) {
    if (amps > 0 && fabs(amps - s->mirror) <= SAME * s->mirror)
        return;
    if (amps != s->mirror)
        nh_tune(p, ELEM_MIRROR_AMPS, amps);
    s->mirror = amps;
}

static void follow(nh_part *p, high *s) {
    bool on = nh_level(p, INPUT);
#ifdef PARAM_SET_SHARE
    double at = nh_volts(p, PIN_CL), volts = nh_param(p, PARAM_SET_VOLTS);
    double ohms = at < 0.999 * volts ? nh_param(p, PARAM_SET_OHMS) * at / (volts - at) : INFINITY;
    double limit = ohms > 0 ? nh_param(p, PARAM_SET_SHARE) / ohms : INFINITY;
    limit = fmin(limit, nh_param(p, PARAM_MOST));
#else
    double limit = nh_param(p, PARAM_MOST);
#endif
    if (on && fabs(limit - s->limit) > SAME * s->limit) {
        s->limit = limit;
        nh_tune(p, ELEM_PASS_LIMIT, limit);
    }
    if (on != s->on) {
        s->on = on;
        nh_tune(p, ELEM_PASS_CLOSED, on);
        nh_load(p, SUPPLY, on ? nh_param(p, PARAM_QUIET) : 0);
    }
    if (on && nh_level(p, ASKS)) {
        double amps = nh_amps(p, ELEMENT_PASS);
        double told = amps > 0.98 * s->limit ? nh_param(p, PARAM_FAULT) : amps * nh_param(p, PARAM_MIRROR);
        lets(p, s, told > LEAST_AMPS ? told : 0);
    } else
        lets(p, s, 0);
    nh_wake_at(p, on ? nh_now(p) + LOOK : NH_NEVER);
}

static void power(nh_part *p, void *state, bool on) {
    high *s = state;
    *s = (high){.mirror = 0, .limit = nh_param(p, PARAM_MOST)};
    nh_tune(p, ELEM_MIRROR_AMPS, 0);
    nh_tune(p, ELEM_PASS_CLOSED, 0);
    if (on)
        follow(p, s);
}

static void edge(nh_part *p, void *state, int pin, bool high_) {
    (void)pin, (void)high_;
    follow(p, state);
}

static void wake(nh_part *p, void *state) {
    follow(p, state);
}

const nh_model high_side = {
    .name = "high_side",
    .state_size = sizeof(high),
    .power = power,
    .edge = edge,
    .wake = wake,
};
