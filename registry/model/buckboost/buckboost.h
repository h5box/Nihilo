/* Control of a converter with four switches around one coil: the element `down` sits between VIN and ground at one end
 * of the coil, the element `up` between VOUT and ground at the other. With more at the input than at the output `up`
 * keeps its high side closed and `down` switches; with less it is the other way round. The elements do the switching or
 * its average; this decides, just before a period begins, what share of it each high side is closed.
 *
 * Two loops: the error at FB asks for the mean current of the coil, and the shares are set so that the coil has it a
 * few periods later. Between two periods the low side has half its time behind it and the coil its mean current, so it
 * reads the same with and without ripple.
 *
 * With `saves` it sends bursts when little is asked for: all switches open above `rest_high` at FB, and below
 * `rest_low` it lifts the output again.
 *
 * The package has pins VIN, L1, L2, VOUT and FB and the elements
 *     bridge down VIN HALF GND, resistor sense HALF L1, bridge up VOUT L2 GND, load self VIN GND, load held VOUT GND
 * before this file is read. */
#ifndef BUCKBOOST_H
#define BUCKBOOST_H

#include "nh_model.h"

typedef struct buckboost_numbers {
    double hertz;
    double volts;     /* at FB */
    double rest_low;  /* volts at FB */
    double rest_high; /* volts at FB */
    double burst;     /* amperes in the coil while a burst lasts */
    double small;     /* amperes: with less it goes to bursts */
    double back;      /* amperes that may flow back while it makes none */
    double gain;      /* amperes in the coil for each volt missing at FB */
    double lag;       /* s: after so long the integral has given as much as `gain` */
    double henries;   /* the coil the maker asks for */
    double most_down; /* mean amperes of the coil with an input of `clear` times the output */
    double most_up;   /* and with one no higher than the output */
    double clear;
    double short_amps; /* the same without any output */
    double short_from; /* volts at the output from which there is no such limit */
    double weak_amps;  /* the same with an input of `weak_low` */
    double weak_low;
    double weak_from; /* volts at the input from which there is no such limit */
    double rise;      /* amperes each second that the limit grows by after the start */
    double too_much;  /* volts at VOUT that it does not go beyond */
    double quiet_in;  /* amperes from VIN */
    double quiet_out; /* and from VOUT */
    double off;
    double gates;           /* farads that are charged to the higher of the two voltages in each period */
    double transition_down; /* s: with the voltage at the end that switches and the current this is lost in a period */
    double transition_up;
} buckboost_numbers;

typedef enum buckboost_phase { BUCKBOOST_OFF, BUCKBOOST_RUNS, BUCKBOOST_BURST, BUCKBOOST_WAITS } buckboost_phase;

typedef struct buckboost_state {
    uint8_t phase;
    bool limited;    /* it would like more current than it may */
    bool ends;       /* the burst has lifted the output */
    double down, up; /* shares that the high sides are closed */
    double lost;     /* volts that the resistances take */
    double amps;     /* in the coil at the last decision */
    double integral;
    double drawn;
    nh_time start;
} buckboost_state;

/* As in converter.h: smaller changes wait, for each costs a new solution of the circuit. */
#define BUCKBOOST_CALM_VOLTS 0.001
#define BUCKBOOST_CALM_SHARE 0.002
#define BUCKBOOST_CALM_DRAWN 0.1

static inline double buckboost_between(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}

static inline double buckboost_least(double a, double b) {
    return a < b ? a : b;
}

static inline nh_time buckboost_period(const buckboost_numbers *k) {
    double ticks = 1e12 / k->hertz;
    nh_time whole = (nh_time)ticks;
    return whole + ((double)whole < ticks);
}

/* Just before a period begins, so that what is set now counts for all of it. */
static inline void buckboost_next(nh_part *p, const buckboost_numbers *k) {
    nh_time period = buckboost_period(k), early = period / 256;
    nh_wake_at(p, ((nh_now(p) + early) / period + 1) * period - early);
}

static inline void buckboost_draw(nh_part *p, buckboost_state *s, double amps) {
    double change = amps > s->drawn ? amps - s->drawn : s->drawn - amps;
    if (change <= BUCKBOOST_CALM_DRAWN * s->drawn)
        return;
    s->drawn = amps;
    nh_tune(p, ELEM_SELF_AMPS, amps);
}

static inline void buckboost_share(nh_part *p, double *held, int element, double share) {
    double change = share > *held ? share - *held : *held - share;
    if (change == 0 || (share != 1 && change < BUCKBOOST_CALM_SHARE))
        return;
    *held = share;
    nh_tune(p, element, share);
}

static inline void buckboost_switch(nh_part *p, bool on) {
    nh_tune(p, ELEM_DOWN_ON, on ? 1 : 0);
    nh_tune(p, ELEM_UP_ON, on ? 1 : 0);
}

static inline void buckboost_start(nh_part *p, buckboost_state *s, buckboost_phase phase) {
    s->phase = phase;
    s->ends = false;
    s->lost = 0;
    s->amps = s->integral = nh_amps(p, ELEMENT_SENSE);
    buckboost_switch(p, true);
}

static inline void buckboost_wait(nh_part *p, const buckboost_numbers *k, buckboost_state *s) {
    s->phase = BUCKBOOST_WAITS;
    s->limited = false;
    buckboost_switch(p, false);
    buckboost_draw(p, s, k->quiet_in);
}

static inline void buckboost_begin(nh_part *p, const buckboost_numbers *k, buckboost_state *s) {
    *s = (buckboost_state){.drawn = -1, .down = -1, .up = -1, .limited = true, .start = nh_now(p)};
    nh_tune(p, ELEM_HELD_AMPS, k->quiet_out);
    buckboost_start(p, s, BUCKBOOST_RUNS);
    buckboost_share(p, &s->down, ELEM_DOWN_DUTY, 0);
    buckboost_share(p, &s->up, ELEM_UP_DUTY, 1);
    buckboost_next(p, k);
}

static inline void buckboost_stop(nh_part *p, const buckboost_numbers *k, buckboost_state *s) {
    *s = (buckboost_state){.drawn = -1};
    buckboost_switch(p, false);
    nh_tune(p, ELEM_HELD_AMPS, 0);
    buckboost_draw(p, s, k->off);
    nh_wake_at(p, NH_NEVER);
}

static inline double buckboost_most(nh_part *p, const buckboost_numbers *k, const buckboost_state *s, double in,
                                    double out) {
    double over = out > 0 ? (in / out - 1) / (k->clear - 1) : 1;
    double most = k->most_up + (k->most_down - k->most_up) * buckboost_between(over, 0, 1);
    double shorted = buckboost_between(out / k->short_from, 0, 1);
    double weak = buckboost_between((in - k->weak_low) / (k->weak_from - k->weak_low), 0, 1);
    double since = (double)(nh_now(p) - s->start) / (double)NH_S;
    double allowed = buckboost_least(k->short_amps + (most - k->short_amps) * shorted, k->short_amps + k->rise * since);
    return buckboost_least(allowed, k->weak_amps + (most - k->weak_amps) * weak);
}

static inline void buckboost_wake(nh_part *p, const buckboost_numbers *k, buckboost_state *s, bool saves) {
    if (s->phase == BUCKBOOST_OFF)
        return;
    double in = nh_volts(p, PIN_VIN), out = nh_volts(p, PIN_VOUT), back = nh_volts(p, PIN_FB);
    double step = 1 / k->hertz;
    if (s->phase == BUCKBOOST_WAITS) {
        if (saves && back > k->rest_low) {
            buckboost_next(p, k);
            return;
        }
        buckboost_start(p, s, saves && back > k->volts ? BUCKBOOST_BURST : BUCKBOOST_RUNS);
    }
    double amps = nh_amps(p, ELEMENT_SENSE);
    if (s->down >= 0) {
        double lost = s->down * in - s->up * out - k->henries * (amps - s->amps) / step;
        s->lost = buckboost_between(s->lost + 0.5 * (lost - s->lost), -0.1 * in, 0.4 * in);
    }
    s->amps = amps;

    double most = buckboost_most(p, k, s, in, out), least = saves ? 0 : -k->back, asked;
    if (s->phase == BUCKBOOST_BURST) {
        s->ends |= back > k->rest_high;
        if (s->ends && amps < k->small) {
            buckboost_wait(p, k, s);
            buckboost_next(p, k);
            return;
        }
        asked = s->ends ? 0 : buckboost_least(k->burst, most);
        s->integral = amps;
        if (back < k->volts || !saves)
            s->phase = BUCKBOOST_RUNS;
    } else {
        double calm = BUCKBOOST_CALM_VOLTS * k->volts, missing = k->volts - back;
        missing = missing > calm ? missing - calm : missing < -calm ? missing + calm : 0;
        if (out > k->too_much)
            missing = buckboost_least(missing, (k->too_much - out) * k->volts / out);
        asked = k->gain * missing + s->integral;
        s->limited = asked >= most;
        if ((asked < most || missing < 0) && (asked > least || missing > 0))
            s->integral = buckboost_between(s->integral + k->gain * missing * step / k->lag, least, most);
        s->integral = buckboost_least(s->integral, most);
        if (saves && asked < k->small && back >= k->volts) {
            buckboost_wait(p, k, s);
            buckboost_next(p, k);
            return;
        }
        asked = buckboost_between(asked, least, most);
    }
    double across = 0.6 * k->henries * (asked - amps) / step + s->lost;
    double down = in > 0 ? (across + out) / in : 0, up = 1;
    if (down > 1) {
        down = 1;
        up = in > across ? (in - across) / out : 0;
    }
    down = buckboost_between(down, 0, 1);
    up = buckboost_between(up, 0.1, 1);
    buckboost_share(p, &s->down, ELEM_DOWN_DUTY, down);
    buckboost_share(p, &s->up, ELEM_UP_DUTY, up);
    double high = in > out ? in : out, size = amps > 0 ? amps : -amps;
    double edges = down < 1 ? k->transition_down * in : k->transition_up * out;
    if (in > 0.5)
        buckboost_draw(p, s, k->quiet_in + k->hertz * (k->gates * high * high + edges * size) / in);
    buckboost_next(p, k);
}

static inline void buckboost_power(nh_part *p, const buckboost_numbers *k, buckboost_state *s, bool on, bool enabled) {
    if (!on)
        return;
    buckboost_stop(p, k, s);
    if (enabled)
        buckboost_begin(p, k, s);
}

static inline void buckboost_enable(nh_part *p, const buckboost_numbers *k, buckboost_state *s, bool high) {
    if (high == (s->phase != BUCKBOOST_OFF))
        return;
    if (high)
        buckboost_begin(p, k, s);
    else
        buckboost_stop(p, k, s);
}

#endif
