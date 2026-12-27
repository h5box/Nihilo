/* An electronic fuse: it closes with a slope, holds the current at a limit, and opens when it is too hot, or when its
 * supply is too low or too high.
 *
 * Pins, by the names of their makers: IN or VIN; OUT; EN, ENUV or EN_UVLO; ILIM, ILM or ISET; if they are there SS,
 * DVDT or DV_DT; OVP or OVLO; NFLT, FLT, NFAULT or FAULT; IMON. Elements: `ldo pass`, `supply on` at its enable, `load
 * probe` into the pin of the limit, `load self`, and with a pin for the slope `load charge` and `switch empty`, with
 * IMON `load monitor`. Params:
 *
 *   ohms_1 amps_1 .. ohms_4 amps_4   lines of the maker's table, resistances rising; 0: no line
 *   open_amps                        the limit with nothing at that pin; 0: it stays open
 *   slope_open slope_gain slope_amps V/s without a capacitor; slope of the output over that at the pin; its current
 *   target                           volts at which the output ends, which is `volts` of `pass`
 *   over over_back                   volts at the pin, without one at the input, at which it opens and closes; 0: never
 *   hot cool rest                    degrees at which it opens and at which it is well; seconds until it tries again,
 *                                    0: it stays off until it is switched off
 *   theta                            degrees for each watt that lasts
 *   flow                             ohms of the resistor `flow`, over which `mean` holds what flows, for `tap` to tell
 *   busy                             its own current while it is closed, without what `self` always takes
 *   monitor                          amperes out of IMON for each through the switch */
#include "nh_math.h"
#include "nh_model.h"
#include <math.h>

#if defined PIN_VIN
#define FROM PIN_VIN
#else
#define FROM PIN_IN
#endif

#if defined PIN_ENUV
#define ENABLE PIN_ENUV
#elif defined PIN_EN_UVLO
#define ENABLE PIN_EN_UVLO
#else
#define ENABLE PIN_EN
#endif

#if defined PIN_ILM
#define SET PIN_ILM
#elif defined PIN_ISET
#define SET PIN_ISET
#else
#define SET PIN_ILIM
#endif

#if defined PIN_SS
#define SLOPE PIN_SS
#elif defined PIN_DVDT
#define SLOPE PIN_DVDT
#elif defined PIN_DV_DT
#define SLOPE PIN_DV_DT
#endif

#if defined PIN_OVP
#define OVER PIN_OVP
#elif defined PIN_OVLO
#define OVER PIN_OVLO
#else
#define OVER FROM
#endif

#if defined PIN_NFLT
#define TELLS PIN_NFLT
#elif defined PIN_FLT
#define TELLS PIN_FLT
#elif defined PIN_NFAULT
#define TELLS PIN_NFAULT
#elif defined PIN_FAULT
#define TELLS PIN_FAULT
#endif

#define PROBE_AMPS 5e-6
/* So long it looks at both pins before it closes: what the known current has done there tells resistor and capacitor.
 */
#define LEARNS (100 * NH_US)
#define BUSY_TICK (50 * NH_US)
#define CALM_TICK (500 * NH_US)
/* With less than this the chip gets no hotter than some degrees. */
#define CALM_WATTS 0.2
/* What `tap` has. While the output rises, its steps come as short pulses at the limit: the mean of 0.1 ms, which `mean`
 * holds over the resistor `flow`, is what heats the chip. */
#define TAP_OHMS 1e6
/* Of the pin itself, F: so little counts as nothing. */
#define OWN 100e-12
#define LINES 4

/* How fast a chip gets warm, of the TPS25940 in 38.1 K/W (SLVSDJ0E, figure 7-31). A smaller chip has a larger
 * resistance to the air and to what is around it; that each stage grows with the root of the first is an estimate. With
 * it the TPS25921, in 120.8 K/W, opens after 0.12 s, 48 ms and 1.02 s where its document (SLVSCE1C, page 22) has 0.17
 * s, 60 ms and 1 s. The rest up to the resistance to the air is the board. */
#define STAGES 5
#define THETA_THERE 38.1
static const double THETA[STAGES - 1] = {1.5, 4, 7.5, 11.3}, TAU[STAGES] = {0.5e-3, 5e-3, 60e-3, 0.6, 20};

typedef enum phase { OPEN, LEARNING, RISING, CLOSED, TOO_HOT } phase;

typedef struct efuse {
    phase phase;
    nh_time until, last;
    bool over;
    double warm[STAGES]; /* K above the air */
    double watts;
} efuse;

static nh_time after(double seconds) {
    return (nh_time)(seconds * (double)NH_S);
}

static double limit_of(nh_part *p) {
    static const int OHMS[LINES] = {PARAM_OHMS_1, PARAM_OHMS_2, PARAM_OHMS_3, PARAM_OHMS_4};
    static const int AMPS[LINES] = {PARAM_AMPS_1, PARAM_AMPS_2, PARAM_AMPS_3, PARAM_AMPS_4};
    int count = 0;
    while (count < LINES && nh_param(p, OHMS[count]) > 0)
        count++;
    double ohms = nh_volts(p, SET) / PROBE_AMPS, least = nh_param(p, OHMS[0]), most = nh_param(p, OHMS[count - 1]);
    if (ohms > 3 * most)
        return nh_param(p, PARAM_OPEN_AMPS);
    if (ohms < 0.9 * least || ohms > 1.1 * most)
        nh_fault(p, "%.0f ohm set its limit: the table of its maker has %.0f to %.0f ohm", ohms, least, most);
    ohms = fmin(fmax(ohms, least), most);
    int i = 1;
    while (i < count - 1 && ohms > nh_param(p, OHMS[i]))
        i++;
    double from = nh_param(p, OHMS[i - 1]), to = nh_param(p, OHMS[i]);
    double first = nh_param(p, AMPS[i - 1]), second = nh_param(p, AMPS[i]);
    return first * nh_exp(nh_log(second / first) * nh_log(ohms / from) / nh_log(to / from));
}

static double slope_of(nh_part *p) {
#ifdef SLOPE
    double gives = nh_param(p, PARAM_SLOPE_AMPS), farads = gives * 1e-4 / fmax(nh_volts(p, SLOPE), 1e-9);
    if (farads > 2 * OWN)
        return nh_param(p, PARAM_SLOPE_GAIN) * gives / farads;
#endif
    return nh_param(p, PARAM_SLOPE_OPEN);
}

static void enter(nh_part *p, efuse *s, phase phase, nh_time wait) {
    bool closed = phase == RISING || phase == CLOSED, off = phase == OPEN || phase == TOO_HOT;
    s->phase = phase;
    s->until = nh_now(p) + wait;
    nh_tune(p, ELEM_ON_VOLTS, closed ? 2 : 0);
    nh_tune(p, ELEM_PROBE_AMPS, phase == LEARNING ? PROBE_AMPS : 0);
    nh_load(p, FROM, phase == OPEN ? 0 : nh_param(p, PARAM_BUSY));
#ifdef SLOPE
    nh_tune(p, ELEM_EMPTY_CLOSED, off);
    nh_tune(p, ELEM_CHARGE_AMPS, off ? 0 : nh_param(p, PARAM_SLOPE_AMPS));
#else
    (void)off;
#endif
}

static double celsius(nh_part *p, efuse *s) {
    double passed = (double)(nh_now(p) - s->last) / (double)NH_S, sum = nh_ambient(p);
    double grows = sqrt(nh_param(p, PARAM_THETA) / THETA_THERE), left = nh_param(p, PARAM_THETA);
    s->last = nh_now(p);
    for (int i = 0; i < STAGES; i++) {
        double theta = i < STAGES - 1 ? THETA[i] * grows : fmax(left, 0.0);
        left -= theta;
        /* The implicit step is stable however long it is. */
        s->warm[i] = (s->warm[i] + passed / TAU[i] * theta * s->watts) / (1 + passed / TAU[i]);
        sum += s->warm[i];
    }
    return sum;
}

static void step(nh_part *p, efuse *s) {
    double degrees = celsius(p, s), over = nh_param(p, PARAM_OVER);
    double ahead = nh_volts(p, FROM) - nh_volts(p, PIN_OUT);
    bool closed = s->phase == RISING || s->phase == CLOSED;
    double amps = closed ? fmax(nh_amps(p, ELEMENT_TAP) * TAP_OHMS / nh_param(p, PARAM_FLOW), 0.0) : 0;
    s->watts = amps * fmax(ahead, 0.0);
#ifdef ELEM_MONITOR_AMPS
    nh_tune(p, ELEM_MONITOR_AMPS, amps * nh_param(p, PARAM_MONITOR));
#endif
    s->over = over > 0 && nh_volts(p, OVER) > (s->over ? nh_param(p, PARAM_OVER_BACK) : over);
    bool enabled = nh_level(p, ENABLE);
    if (!enabled || (s->over && s->phase != TOO_HOT)) {
        if (s->phase != OPEN)
            enter(p, s, OPEN, 0);
        s->watts = 0;
        return;
    }
    switch (s->phase) {
    case OPEN:
        enter(p, s, LEARNING, LEARNS);
        break;
    case LEARNING:
        if (nh_now(p) < s->until)
            break;
        double limit = limit_of(p) * nh_stimulus(p, STIM_SHARE);
        nh_tune(p, ELEM_PASS_LIMIT, fmax(limit, 1e-6));
        nh_tune(p, ELEM_PASS_SOFT_START, nh_param(p, PARAM_TARGET) / slope_of(p));
        enter(p, s, RISING, 0);
        break;
    case RISING:
    case CLOSED:
        if (degrees >= nh_param(p, PARAM_HOT)) {
            nh_note(p, "the chip has %.0f C and opens", degrees);
            enter(p, s, TOO_HOT, 0);
            s->watts = 0;
        } else if (s->phase == RISING && ahead < 0.05 * nh_volts(p, FROM)) {
            nh_tune(p, ELEM_PASS_SOFT_START, 1e-6); /* only once */
            enter(p, s, CLOSED, 0);
        }
        break;
    case TOO_HOT:
        s->watts = 0;
        if (degrees > nh_param(p, PARAM_COOL))
            s->until = nh_now(p) + after(nh_param(p, PARAM_REST));
        else if (nh_param(p, PARAM_REST) > 0 && nh_now(p) >= s->until)
            enter(p, s, LEARNING, LEARNS);
        break;
    }
}

static void tick(nh_part *p, efuse *s) {
    step(p, s);
#ifdef TELLS
    nh_drive(p, TELLS, s->phase == OPEN || s->phase == TOO_HOT ? NH_LOW : NH_Z);
#endif
    /* A pin that is too high calls by itself, the supply does not. */
    bool watches = nh_param(p, PARAM_OVER) > 0 && OVER == FROM;
    bool calm = !watches && (s->phase == OPEN || (s->phase == CLOSED && s->watts < CALM_WATTS));
    nh_wake_at(p, nh_now(p) + (calm ? CALM_TICK : BUSY_TICK));
}

static void power(nh_part *p, void *state, bool on) {
    efuse *s = state;
    if (!on)
        return;
    *s = (efuse){.last = nh_now(p)};
    enter(p, s, OPEN, 0);
    tick(p, s);
}

static void wake(nh_part *p, void *state) {
    tick(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    tick(p, state);
}

const nh_model efuse_model = {
    .name = "efuse",
    .state_size = sizeof(efuse),
    .power = power,
    .wake = wake,
    .edge = edge,
};
