/* Control of a step-up converter that has only the low side: the element `stage` closes it around the bounds of the
 * periods, the coil lies on the board between the input and SW, and a diode there leads on to the output. The part has
 * no pin at the output, so there is no average of this: every pulse is computed, in `fast` as in `exact`.
 *
 * A look just before a period begins is a look into the middle of a pulse, where the current is its mean if the coil
 * never empties itself, and half of its peak if it does. The voltage at the output follows from SW while the diode
 * leads, once for the divider at FB.
 *
 * The package has pins VIN, SW, FB and EN and the elements
 *     bridge stage NOTHING HALF GND, resistor sense SW HALF, load self VIN GND
 * before this file is read. */
#ifndef BOOST_DIODE_H
#define BOOST_DIODE_H

#include "nh_model.h"

typedef struct boost_numbers {
    double hertz;
    double volts;    /* at FB */
    double gain;     /* amperes in the coil for each volt missing at FB */
    double lag;      /* s: after so long the integral has given as much as `gain` */
    double henries;  /* the coil the maker asks for */
    double most;     /* amperes of the peak */
    double least;    /* amperes of the peak: when less is asked for, pulses are left out */
    double widest;   /* share of the period that the low side is closed */
    double rise;     /* s of the soft start */
    double diode;    /* volts */
    double too_much; /* volts at SW with which it stops */

    double quiet; /* amperes from VIN while it does not switch */
    double off;
    double running;    /* amperes more while it does */
    double transition; /* s: with the voltage at SW and the current of the coil this is lost in every period */
} boost_numbers;

typedef struct boost_state {
    bool runs, open; /* `open`: pulses are left out */
    bool looks;      /* the next look is into the middle of the time in which the diode leads */
    double share;    /* that the low side is closed */
    double from;     /* volts at the other end of the coil, less what the resistances take */
    double amps;     /* in the middle of the last pulse */
    double integral;
    double drawn;
    double ratio; /* volts at the output for each at FB; 0: not known yet */
    int until;    /* periods until the next look at that */
    nh_time start;
} boost_state;

/* As in converter.h: smaller changes wait, for each costs a new solution of the circuit. */
#define BOOST_CALM_VOLTS 0.0015
#define BOOST_CALM_SHARE 0.003
#define BOOST_CALM_DRAWN 0.1
#define BOOST_LOOKS 50

static inline double boost_between(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}

static inline nh_time boost_period(const boost_numbers *k) {
    double ticks = 1e12 / k->hertz;
    nh_time whole = (nh_time)ticks;
    return whole + ((double)whole < ticks);
}

/* Just before a period begins, in the middle of a pulse. */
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

static inline void boost_rest(nh_part *p, const boost_numbers *k, boost_state *s) {
    s->open = true;
    s->share = 0;
    nh_tune(p, ELEM_STAGE_ON, 0);
    boost_draw(p, s, k->quiet);
}

static inline void boost_begin(nh_part *p, const boost_numbers *k, boost_state *s) {
    *s = (boost_state){.runs = true, .open = true, .drawn = -1, .start = nh_now(p)};
    boost_draw(p, s, k->quiet);
    boost_next(p, k);
}

static inline void boost_stop(nh_part *p, const boost_numbers *k, boost_state *s) {
    *s = (boost_state){.open = true, .drawn = -1};
    nh_tune(p, ELEM_STAGE_ON, 0);
    boost_draw(p, s, k->off);
    nh_wake_at(p, NH_NEVER);
}

static inline void boost_wake(nh_part *p, const boost_numbers *k, boost_state *s) {
    double in = nh_volts(p, PIN_VIN), back = nh_volts(p, PIN_FB), step = 1 / k->hertz;
    if (s->looks) {
        double at = nh_volts(p, PIN_SW);
        s->looks = false;
        if (at > in + 0.5 && back > 0.02)
            s->ratio = (at - k->diode) / back;
        if (at > k->too_much)
            boost_rest(p, k, s);
        boost_next(p, k);
        return;
    }
    /* Before the first pulse the output is a diode below the input. */
    double out = s->ratio > 0 ? s->ratio * back : in - k->diode, high = out + k->diode;
    double amps = s->open ? 0 : nh_amps(p, ELEMENT_SENSE), half = in * s->share * step / 2 / k->henries;
    bool emptied = amps < 1.05 * half;
    if (s->open || emptied || s->from == 0)
        s->from = in;
    else
        s->from +=
            0.7 * (boost_between((1 - s->share) * high + k->henries * (amps - s->amps) / step, 0.7 * in, in) - s->from);
    s->amps = amps;

    double since = (double)(nh_now(p) - s->start) / (double)NH_S;
    double aim = since < k->rise ? k->volts * since / k->rise : k->volts;
    double calm = BOOST_CALM_VOLTS * k->volts, missing = aim - back;
    missing = missing > calm ? missing - calm : missing < -calm ? missing + calm : 0;
    double wide = high > s->from ? 1 - s->from / high : 0;
    double ripple = in * wide * step / k->henries;
    double asked = k->gain * missing + s->integral; /* of the peak */
    if ((asked < k->most || missing < 0) && (asked > k->least || missing > 0))
        s->integral = boost_between(s->integral + k->gain * missing * step / k->lag, 0, k->most);
    if (asked < k->least || high > k->too_much) {
        if (!s->open)
            boost_rest(p, k, s);
        boost_next(p, k);
        return;
    }
    asked = asked < k->most ? asked : k->most;
    double share = asked < ripple ? wide * asked / ripple
                                  : 1 - (s->from - 0.6 * k->henries * (asked - ripple / 2 - amps) / step) / high;
    if (amps + half > k->most * 1.02)
        share = 0;
    share = boost_between(share, 0, k->widest);
    double change = share > s->share ? share - s->share : s->share - share;
    if (s->open || change >= BOOST_CALM_SHARE) {
        s->share = share;
        nh_tune(p, ELEM_STAGE_DUTY, 1 - share);
    }
    if (s->open)
        nh_tune(p, ELEM_STAGE_ON, 1);
    s->open = false;
    boost_draw(p, s, k->quiet + k->running + k->hertz * k->transition * amps * high / in);
    if (share > 0 && --s->until <= 0) {
        s->until = s->ratio > 0 ? BOOST_LOOKS : 1;
        s->looks = true;
        nh_wake_at(p, nh_now(p) + boost_period(k) / 256 + boost_period(k) * 45 / 100);
        return;
    }
    boost_next(p, k);
}

static inline void boost_power(nh_part *p, const boost_numbers *k, boost_state *s, bool on) {
    if (!on)
        return;
    boost_stop(p, k, s);
    if (nh_level(p, PIN_EN))
        boost_begin(p, k, s);
}

static inline void boost_edge(nh_part *p, const boost_numbers *k, boost_state *s, int pin, bool high) {
    if (pin != PIN_EN || high == s->runs)
        return;
    if (high)
        boost_begin(p, k, s);
    else
        boost_stop(p, k, s);
}

#endif
