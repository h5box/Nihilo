/* What surrounds the loop of model/boost in a step-up converter whose error amplifier leaves its current to a network
 * on the board, and whose resistors and capacitors set frequency, limit and soft start. model/boost asks for its
 * current by a gain and an integral of its own; here the gain is 0, and the integral is what the voltage at COMP asks
 * for.
 *
 * Elements of the package, besides those of model/boost:
 *     supply amplifier COMP GND          the output of the amplifier, a voltage behind its own resistance
 *     supply timer RT GND                with PARAM_SET_OHMS: 0.5 V behind PARAM_SET_OHMS, or, if the resistor leads to
 *                                        SW (PARAM_SET_TO_SW 1), 0 V behind them
 *     supply bound ILIM GND              with PARAM_BOUND_OHMS: 0.5 V behind them
 *     load slow VIN SS, resistor slow_drain SS GND       with PARAM_SLOW: the current into the capacitor there
 */
#ifndef STEP_UP_COMP_H
#define STEP_UP_COMP_H

#include "nh_model.h"

#if defined PIN_COMP
#define COMP_PIN PIN_COMP
#elif defined PIN_VC
#define COMP_PIN PIN_VC
#elif defined PIN_ITH
#define COMP_PIN PIN_ITH
#endif

/* Behind the pins whose resistor is measured. */
#define COMP_SETS_VOLTS 0.5
#define COMP_OPEN_OHMS 1e9
/* s: the resistors are measured so long after the enable, before the first pulse. */
#define COMP_LOOKS 20e-6
/* Ohms of the clamp, and volts by which it is reached. */
#define COMP_CLAMP_OHMS 100.0
#define COMP_CLAMPED 5e-3
#define COMP_DRAIN_OHMS 5e3

typedef struct comp_state {
    bool runs;
    bool set;  /* the resistors have been looked at */
    bool full; /* the capacitor of the soft start is, and nothing looks at it any more */
    int8_t held;
    double pushed; /* volts behind COMP */
    double most;   /* amperes of the peak */
    double hertz;
    double ramp[2]; /* V/s added to what the current gives: the part that goes with 1 / (1 - duty), and the rest */
    double asked;   /* amperes of the peak, as they follow what COMP asks for */
    double from;    /* volts at FB when the soft start inside began */
    nh_time start, looks;
} comp_state;

static inline double comp_between(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}

static inline void comp_stop(nh_part *p, comp_state *c) {
    *c = (comp_state){.hertz = nh_param(p, PARAM_HERTZ), .most = nh_param(p, PARAM_MOST)};
#ifdef PARAM_RAMP_SET
    c->ramp[0] = nh_param(p, PARAM_RAMP_SET);
    c->ramp[1] = nh_param(p, PARAM_RAMP_FIXED);
#endif
    nh_tune(p, ELEM_AMPLIFIER_VOLTS, 0);
    nh_tune(p, ELEM_AMPLIFIER_OHMS, COMP_CLAMP_OHMS);
#ifdef PARAM_SET_OHMS
    nh_tune(p, ELEM_TIMER_OHMS, COMP_OPEN_OHMS);
#endif
#ifdef PARAM_SLOW
    nh_tune(p, ELEM_SLOW_AMPS, 0);
    nh_tune(p, ELEM_SLOW_DRAIN_OHMS, COMP_DRAIN_OHMS);
#endif
}

static inline void comp_begin(nh_part *p, comp_state *c) {
    comp_stop(p, c);
    c->runs = true;
    c->start = nh_now(p);
    c->looks = c->start + (nh_time)(COMP_LOOKS * (double)NH_S);
#ifdef PARAM_SET_OHMS
    nh_tune(p, ELEM_TIMER_OHMS, nh_param(p, PARAM_SET_OHMS));
#endif
}

/* The table has two resistances with the period of each, and the period grows evenly between and beyond them. */
#ifdef PARAM_SET_OHMS
static inline void comp_times(nh_part *p, comp_state *c) {
    double at = nh_volts(p, PIN_RT), own = nh_param(p, PARAM_SET_OHMS), ohms = 0;
    double slowest = nh_param(p, PARAM_SLOWEST), fastest = nh_param(p, PARAM_FASTEST);
    if (nh_param(p, PARAM_SET_TO_SW) > 0) {
        double sw = nh_volts(p, PIN_SW);
        ohms = at > 1e-4 * sw && at > 0 ? own * (sw - at) / at : COMP_OPEN_OHMS;
    } else {
        ohms = at < 0.9999 * COMP_SETS_VOLTS ? own * at / (COMP_SETS_VOLTS - at) : COMP_OPEN_OHMS;
    }
    double period = nh_param(p, PARAM_SET_DELAY) + (ohms > 0 ? ohms : 0) * nh_param(p, PARAM_SET_SLOPE);
#ifdef PARAM_RAMP_SET
    /* One current sets the clock and this part of the ramp. */
    c->ramp[0] = ohms > 0.01 * own ? c->ramp[0] * own / ohms : 100 * c->ramp[0];
#endif
    c->hertz = period > 1 / fastest ? comp_between(1 / period, slowest, fastest) : fastest;
    nh_tune(p, ELEM_TIMER_OHMS, COMP_OPEN_OHMS);
}
#endif

/* The limit goes with the inverse of the resistance, up to twice that of the table. */
static inline void comp_bounds(nh_part *p, comp_state *c) {
    (void)p;
#ifdef PARAM_BOUND_OHMS
    double at = nh_volts(p, PIN_BOUND), most = nh_param(p, PARAM_MOST);
    double share = at > 0.01 * COMP_SETS_VOLTS ? (COMP_SETS_VOLTS - at) / at : 2;
    c->most = most * comp_between(share, 0.01, 2);
#else
    (void)c;
#endif
}

/* True as soon as the converter may begin: what its resistors say has been read. */
static inline bool comp_ready(nh_part *p, comp_state *c) {
    if (c->set)
        return true;
    if (nh_now(p) < c->looks) {
        nh_wake_at(p, c->looks);
        return false;
    }
    c->set = true;
#ifdef PARAM_SET_OHMS
    comp_times(p, c);
    nh_tune(p, ELEM_STAGE_HERTZ, c->hertz);
#endif
    comp_bounds(p, c);
    c->start = nh_now(p);
    c->from = nh_volts(p, PIN_FB);
    nh_tune(p, ELEM_AMPLIFIER_OHMS, nh_param(p, PARAM_COMP_OHMS));
#ifdef PARAM_SLOW
    nh_tune(p, ELEM_SLOW_DRAIN_OHMS, COMP_OPEN_OHMS);
    nh_tune(p, ELEM_SLOW_AMPS, nh_param(p, PARAM_SLOW));
#endif
    return true;
}

/* Whether the soft start is on its way. */
static inline bool comp_rises(nh_part *p, const comp_state *c) {
#ifdef PARAM_SLOW
    (void)p;
    return !c->full;
#else
    return (double)(nh_now(p) - c->start) / (double)NH_S < nh_param(p, PARAM_RISE);
#endif
}

/* The volts at FB that it wants now. */
static inline double comp_aim(nh_part *p, const comp_state *c) {
    double volts = nh_param(p, PARAM_FEEDBACK);
#ifdef PARAM_SLOW
    double slow = nh_volts(p, PIN_SS);
    /* Where SS holds down COMP, the voltage wanted is there from the beginning. */
    return nh_param(p, PARAM_SLOW_CLAMPS) > 0 || c->full || slow > volts ? volts : slow > 1e-3 ? slow : 1e-3;
#else
    double share = (double)(nh_now(p) - c->start) / (double)NH_S / nh_param(p, PARAM_RISE);
    return share >= 1 || c->from >= volts ? volts : c->from + (volts - c->from) * share;
#endif
}

/* What the power stage looks like to the comparator: volts at the input and behind the coil, and the coil. */
typedef struct comp_stage {
    double in, high, henries;
} comp_stage;

/* The volts that the ramp has gained until a pulse with this peak ends. A current that empties itself needs a shorter
 * one. */
static inline double comp_ramp(const comp_state *c, const comp_stage *k, double amps) {
    double wide = k->high > k->in ? comp_between(1 - k->in / k->high, 0, 0.95) : 0;
    double ripple = k->in * wide / (k->henries * c->hertz), share = amps < ripple ? wide * amps / ripple : wide;
    return (c->ramp[0] / (1 - wide) + c->ramp[1]) * share / c->hertz;
}

/* The highest voltage at COMP: that of the limit, and while SS is lower and holds it down, that of SS. */
static inline double comp_top(nh_part *p, const comp_state *c, const comp_stage *k) {
    double top = nh_param(p, PARAM_COMP_NONE) + c->most / nh_param(p, PARAM_COMP_AMPS) + comp_ramp(c, k, c->most);
#ifdef PARAM_SLOW
    double slow = nh_volts(p, PIN_SS);
    if (nh_param(p, PARAM_SLOW_CLAMPS) > 0 && !c->full && slow < top)
        return slow;
#endif
    return top;
}

/* The peak of the current with which it and the ramp together reach so many volts. */
static inline double comp_peak(nh_part *p, const comp_state *c, const comp_stage *k, double volts) {
    double amps = nh_param(p, PARAM_COMP_AMPS), wide = k->high > k->in ? 1 - k->in / k->high : 0;
    double ripple = k->in * wide / (k->henries * c->hertz), whole = comp_ramp(c, k, ripple);
    if (ripple > 0 && volts < ripple / amps + whole)
        return volts / (1 / amps + whole / ripple);
    return amps * (volts - whole);
}

/* After so many periods the current has come most of the way to what COMP asks for: a ramp that is much steeper than
 * what the current gives lets the pulse change little for it. That is He(s) of the makers' application notes,
 * ((1 + Se / Sn) (1 - D) - 1/2) / f. A coil that empties itself in every period knows nothing of the one before. */
static inline double comp_periods(nh_part *p, const comp_state *c, const comp_stage *k, double amps) {
    double wide = k->high > k->in ? comp_between(1 - k->in / k->high, 0, 0.95) : 0;
    if (wide <= 0 || amps < k->in * wide / (k->henries * c->hertz))
        return 1;
    double gives = k->in / k->henries / nh_param(p, PARAM_COMP_AMPS), ramp = c->ramp[0] / (1 - wide) + c->ramp[1];
    return comp_between((1 + ramp / gives) * (1 - wide) - 0.5, 1, 1000);
}

/* What the amplifier does until the next look, and the peak of the current that COMP asks for. Every change behind the
 * pin is a new solution of the circuit, so small ones wait. */
static inline double comp_asks(nh_part *p, comp_state *c, const comp_stage *k, double aim, double back) {
#ifdef PARAM_SLOW
    if (!c->full && nh_volts(p, PIN_SS) >= nh_param(p, PARAM_SLOW_VOLTS)) {
        c->full = true;
        nh_tune(p, ELEM_SLOW_AMPS, 0);
    }
#endif
    double comp = nh_volts(p, COMP_PIN), top = comp_top(p, c, k), low = nh_param(p, PARAM_COMP_LOW);
    double gain = nh_param(p, PARAM_COMP_GAIN), ohms = nh_param(p, PARAM_COMP_OHMS),
           hurry = nh_param(p, PARAM_COMP_HURRY);
    low = low < top ? low : top;
    double push = gain * comp_between(aim - back, -hurry, hurry), flows = c->held ? -nh_amps(p, ELEMENT_AMPLIFIER) : 0;
    double wanted = (push - comp) / ohms, calm = 5e-4 * aim * gain;
    /* The clamp takes what the amplifier has too much, until it has less than the network takes. */
    int8_t held = (c->held >= 0 && comp >= top - COMP_CLAMPED && wanted > flows)   ? 1
                  : (c->held <= 0 && comp <= low + COMP_CLAMPED && wanted < flows) ? -1
                                                                                   : 0;
    if (held != 0) {
        push = held > 0 ? top : low;
        calm = 1e-3;
    }
    if (held != c->held) {
        c->held = held;
        nh_tune(p, ELEM_AMPLIFIER_OHMS, held ? COMP_CLAMP_OHMS : ohms);
        calm = -1;
    }
    if (push - c->pushed > calm || c->pushed - push > calm) {
        c->pushed = push;
        nh_tune(p, ELEM_AMPLIFIER_VOLTS, push);
    }
    /* There it stops, and pulses are left out. */
    if (comp <= low + 1e-4)
        return c->asked = 0;
    double amps = comp_peak(p, c, k, comp_between(comp, low, top) - nh_param(p, PARAM_COMP_NONE));
    c->asked += (amps - c->asked) / comp_periods(p, c, k, amps);
    return c->asked > 0 ? c->asked : 0;
}

#endif
