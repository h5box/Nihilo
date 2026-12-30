/* Control of a step-up converter whose two switches are the element `stage` of the part and whose coil lies on the
 * board between the input and SW. The element does the switching or its average; this decides, just before a period
 * begins, what share of it the high side is closed.
 *
 * Two loops, as in a chip with current mode: the error at FB asks for a current in the coil, and the share is set so
 * that the coil has it a few periods later. Between two periods the low side has half its time behind it and the coil
 * its mean current, so it reads the same with and without ripple.
 *
 * The output is cut off from the input while the part is off: the way from the high side to VOUT is the resistor
 * `pass`. While the output is below the input there is nothing to step up; then the high side is closed and `pass`
 * lets through what the maker allows for that voltage. That is how it starts, and what a short circuit gets.
 *
 * Light loads: when the current would have to flow backwards in a part of the period and FB has reached `rest`, both
 * switches open until FB is below it again.
 *
 * The package has pins VIN, SW, VOUT, FB and EN and the elements
 *     bridge stage INNER HALF GND, resistor sense SW HALF, resistor pass INNER VOUT, load self VIN GND, load held VOUT
 * GND before this file is read. */
#ifndef BOOST_H
#define BOOST_H

#include "nh_model.h"

typedef struct boost_numbers {
    double hertz;
    double volts;    /* at FB */
    double rest;     /* volts at FB: with more it stops when little is asked for */
    int pulses;      /* at least so many follow each other after a pause */
    double through;  /* share of `volts` above which the high side stays closed, while the input is above the output */
    double again;    /* and below which it steps up again */
    double too_much; /* volts at VOUT with which it stops */
    double enough;
    double gain;      /* amperes in the coil for each volt missing at FB */
    double lag;       /* s: after so long the integral has given as much as `gain` */
    double henries;   /* the coil the maker asks for */
    double most;      /* amperes: no new pulse while the coil has more */
    double shortest;  /* s: the low side is not closed for less */
    double least_off; /* s: nor the high side */

    double charge_low;  /* amperes to an output below `charge_from` */
    double charge_from; /* volts */
    double charge_more; /* amperes for each volt above */
    double weak;        /* volts at the output below which it goes back to that */
    double rise;        /* s: from the first pulse the current allowed grows from that of the charge to `most` */

    double quiet_in;  /* amperes from VIN */
    double quiet_out; /* and from VOUT while it does not switch */
    double off;
    double transition; /* s: with VOUT and the current of the coil this is lost in every period */
    double charge;     /* coulombs in every period for the gates */
} boost_numbers;

typedef enum boost_phase { BOOST_OFF, BOOST_CHARGES, BOOST_RUNS, BOOST_WAITS, BOOST_PASSES } boost_phase;

typedef struct boost_state {
    uint8_t phase;
    bool blocked; /* the output is too high */
    double share; /* that the high side is closed; below 0: not set */
    double from;  /* volts at the other end of the coil, less what the resistances take */
    double amps;  /* in the coil at the last decision */
    double integral;
    double drawn;
    double ohms; /* of `pass` */
    int pulses;
    int calm;      /* periods in a row in which little has changed */
    bool slept;    /* since the last decision */
    double before; /* amperes in the coil one before */
    double lacks;  /* and those that it had less than it was to have */
    nh_time start; /* of the stepping up */
} boost_state;

#define BOOST_CUT 1e9
#define BOOST_THROUGH 1e-3
/* As in converter.h: smaller changes wait, for each costs a new solution of the circuit. */
#define BOOST_CALM_VOLTS 0.001
#define BOOST_CALM_SHARE 0.002
#define BOOST_CALM_DRAWN 0.1
/* As there too: with a load that stays the same it need not look, in a circuit that tells when FB moves. */
#define BOOST_WAKES 0.006
#define BOOST_CALM_PERIODS 8
#define BOOST_SLEEPS (909 * NH_US)
/* V: by so little the output may be above the input that is let through to it. */
#define BOOST_LETS 0.01

static inline double boost_between(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}

static inline nh_time boost_period(const boost_numbers *k) {
    double ticks = 1e12 / k->hertz;
    nh_time whole = (nh_time)ticks;
    return whole + ((double)whole < ticks);
}

/* Just before a period begins, so that what is set now counts for all of it. */
static inline void boost_next(nh_part *p, const boost_numbers *k) {
    nh_time period = boost_period(k), early = period / 256;
    nh_wake_at(p, ((nh_now(p) + early) / period + 1) * period - early);
}

static inline void boost_draw(nh_part *p, boost_state *s, double amps) {
    double change = amps > s->drawn ? amps - s->drawn : s->drawn - amps;
    if (change <= BOOST_CALM_DRAWN * s->drawn)
        return;
    s->drawn = amps;
    nh_tune(p, ELEM_SELF_AMPS, amps);
}

static inline void boost_pass(nh_part *p, boost_state *s, double ohms) {
    double change = ohms > s->ohms ? ohms - s->ohms : s->ohms - ohms;
    if (change <= 0.02 * s->ohms)
        return;
    s->ohms = ohms;
    nh_tune(p, ELEM_PASS_OHMS, ohms);
}

static inline void boost_share(nh_part *p, boost_state *s, double share) {
    double change = share > s->share ? share - s->share : s->share - share;
    if (change == 0 || (share != 1 && change < BOOST_CALM_SHARE))
        return;
    s->share = share;
    nh_tune(p, ELEM_STAGE_DUTY, share);
}

static inline void boost_switch(nh_part *p, bool on) {
    nh_tune(p, ELEM_STAGE_ON, on ? 1 : 0);
}

static inline void boost_charge(nh_part *p, const boost_numbers *k, boost_state *s) {
    s->phase = BOOST_CHARGES;
    s->integral = 0;
    s->share = -1;
    boost_share(p, s, 1);
    boost_switch(p, true);
    nh_tune(p, ELEM_HELD_AMPS, 0);
    boost_draw(p, s, k->quiet_in);
}

static inline void boost_begin(nh_part *p, const boost_numbers *k, boost_state *s) {
    *s = (boost_state){.drawn = -1, .ohms = -1, .from = nh_volts(p, PIN_VIN)};
    boost_pass(p, s, BOOST_CUT);
    boost_charge(p, k, s);
    boost_next(p, k);
}

/* The coil empties itself through the high side into the output before that is cut off. */
static inline void boost_stop(nh_part *p, const boost_numbers *k, boost_state *s) {
    bool flows = s->phase != BOOST_OFF && s->phase != BOOST_CHARGES;
    s->phase = BOOST_OFF;
    boost_switch(p, false);
    boost_draw(p, s, k->off);
    nh_tune(p, ELEM_HELD_AMPS, 0);
    if (flows) {
        nh_wake_at(p, nh_now(p) + 10 * boost_period(k));
        return;
    }
    boost_pass(p, s, BOOST_CUT);
    nh_wake_at(p, NH_NEVER);
}

/* `pass` in the place of a transistor that is not quite open. A coil that has more than it shall loses it with a volt.
 */
static inline void boost_charging(nh_part *p, const boost_numbers *k, boost_state *s, double in, double out) {
    double amps = nh_amps(p, ELEMENT_SENSE), across = in - out > 0.01 ? in - out : 0.01;
    double allowed = k->charge_low + (out > k->charge_from ? (out - k->charge_from) * k->charge_more : 0);
    double ohms = across / allowed;
    if (amps > allowed && amps * ohms > across + 1)
        ohms = (across + 1) / amps;
    if (out >= in - 0.1 * allowed) {
        /* The rest is stepped up. */
        s->phase = BOOST_RUNS;
        s->start = nh_now(p);
        s->amps = amps;
        s->integral = amps > 0 ? amps : 0;
        s->from = in;
        s->pulses = k->pulses;
        boost_pass(p, s, BOOST_THROUGH);
        return;
    }
    boost_pass(p, s, ohms > BOOST_THROUGH ? ohms : BOOST_THROUGH);
}

static inline void boost_open(nh_part *p, const boost_numbers *k, boost_state *s, boost_phase phase) {
    s->phase = phase;
    if (phase == BOOST_PASSES)
        boost_share(p, s, 1);
    boost_switch(p, phase == BOOST_PASSES);
    boost_draw(p, s, k->quiet_in);
}

static inline void boost_run(nh_part *p, const boost_numbers *k, boost_state *s, double in, double out, double back) {
    double step = 1 / k->hertz, amps = nh_amps(p, ELEMENT_SENSE);
    if (s->share >= 0 && !s->slept)
        s->from += 0.7 * (s->share * out + k->henries * (amps - s->amps) / step - s->from);
    s->from = boost_between(s->from, 0.5 * in, in);
    s->amps = amps;

    double calm = BOOST_CALM_VOLTS * k->volts, missing = k->volts - back;
    missing = missing > calm ? missing - calm : missing < -calm ? missing + calm : 0;
    double ripple = out > in ? in * (1 - in / out) / (k->henries * k->hertz) : 0;
    double least = ripple / 2, most = k->most + ripple / 2;
    double since = (double)(nh_now(p) - s->start) / (double)NH_S, first = k->charge_low + in * k->charge_more;
    if (since < k->rise && first < most)
        most = first + (most - first) * since / k->rise;
    double asked = k->gain * missing + s->integral;
    if ((asked < most || missing < 0) && (asked > least || missing > 0))
        s->integral = boost_between(s->integral + k->gain * missing * step / k->lag, 0, most);
    if (asked <= least && back > k->rest && s->pulses <= 0) {
        boost_open(p, k, s, BOOST_WAITS);
        return;
    }
    s->pulses -= s->pulses > 0;
    asked = boost_between(asked, least, most);
    s->lacks = asked - amps;
    double share = out > 0 ? (s->from - 0.6 * k->henries * (asked - amps) / step) / out : 1;
    /* The next pulse waits for the limit. */
    bool full = amps - ripple / 2 > k->most;
    boost_share(p, s, full ? 1 : boost_between(share, k->least_off * k->hertz, 1 - k->shortest * k->hertz));
    boost_draw(p, s, k->quiet_in + k->hertz * (k->charge + k->transition * (amps > 0 ? amps * out / in : 0)));
}

/* Whether the next look can wait until FB moves. Between two bursts that is until it has fallen to `rest`, and the
 * rest is looked at now and then. */
static inline bool boost_sleeps(nh_part *p, const boost_numbers *k, boost_state *s, double in, double out,
                                double back) {
    double change = s->amps - s->before, little = 0.02 * (s->amps < 0 ? -s->amps : s->amps) + 2e-3,
           volts = BOOST_WAKES * k->volts, missing = k->volts - back,
           since = (double)(nh_now(p) - s->start) / (double)NH_S;
    /* What the coil still lacks would come at once with the next look, and lift the output by some 30 mV. */
    bool calm = s->phase == BOOST_RUNS && s->share > 0 && !s->blocked && s->pulses <= 0 && missing < volts / 2 &&
                missing > -volts / 2 && change < little && -change < little && s->lacks < little &&
                -s->lacks < little && since > k->rise;
    s->before = s->amps;
    s->calm = calm ? s->calm + 1 : 0;
    if (s->phase == BOOST_WAITS && !s->blocked) {
        /* An input above the output it shall have is let through as soon as the output has come down to it. */
        double level = out > 0 ? back * (in + BOOST_LETS / 2) / out : 0;
        volts = back - (level > k->through * k->volts && level > k->rest ? level : k->rest);
        s->slept = volts > BOOST_CALM_VOLTS * k->volts / 10 && nh_call_when(p, PIN_FB, volts);
    } else {
        s->slept = s->calm > BOOST_CALM_PERIODS && nh_call_when(p, PIN_FB, volts);
    }
    if (s->slept)
        nh_wake_at(p, nh_now(p) + BOOST_SLEEPS);
    return s->slept;
}

static inline void boost_wake(nh_part *p, const boost_numbers *k, boost_state *s) {
    if (s->phase == BOOST_OFF) {
        boost_pass(p, s, BOOST_CUT);
        nh_wake_at(p, NH_NEVER);
        return;
    }
    double in = nh_volts(p, PIN_VIN), out = nh_volts(p, PIN_VOUT), back = nh_volts(p, PIN_FB);
    s->blocked = out > (s->blocked ? k->enough : k->too_much);
    if (s->phase != BOOST_CHARGES && (out < k->weak || (out < 0.8 * in && s->phase != BOOST_PASSES)))
        boost_charge(p, k, s);
    if (s->phase == BOOST_CHARGES) {
        boost_charging(p, k, s, in, out);
        if (s->phase == BOOST_RUNS)
            nh_tune(p, ELEM_HELD_AMPS, k->quiet_out);
    } else if (s->phase == BOOST_PASSES) {
        if (back < k->again * k->volts || in < out - 0.02) {
            s->phase = BOOST_RUNS;
            s->share = -1;
            s->amps = nh_amps(p, ELEMENT_SENSE);
            s->from = in;
            s->integral = s->amps > 0 ? s->amps : 0;
        }
    } else if (s->phase == BOOST_WAITS && !s->blocked && back < k->rest) {
        s->phase = BOOST_RUNS;
        s->pulses = k->pulses;
        s->share = -1;
        s->amps = 0;
        s->from = in;
        boost_switch(p, true);
    }
    if (s->phase == BOOST_RUNS || s->phase == BOOST_WAITS) {
        if (back > k->through * k->volts && in > out - BOOST_LETS)
            boost_open(p, k, s, BOOST_PASSES);
        else if (s->blocked && s->phase == BOOST_RUNS)
            boost_open(p, k, s, BOOST_WAITS);
        else if (s->phase == BOOST_RUNS)
            boost_run(p, k, s, in, out, back);
    }
    if (!boost_sleeps(p, k, s, in, out, back))
        boost_next(p, k);
}

static inline void boost_power(nh_part *p, const boost_numbers *k, boost_state *s, bool on) {
    if (!on)
        return;
    *s = (boost_state){.drawn = -1, .ohms = -1};
    boost_stop(p, k, s);
    if (nh_level(p, PIN_EN))
        boost_begin(p, k, s);
}

static inline void boost_edge(nh_part *p, const boost_numbers *k, boost_state *s, int pin, bool high) {
    if (pin != PIN_EN || high == (s->phase != BOOST_OFF))
        return;
    if (high)
        boost_begin(p, k, s);
    else
        boost_stop(p, k, s);
}

#endif
