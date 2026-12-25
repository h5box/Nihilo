/* Control of a step-down converter whose two switches are the element `stage` of the part and whose
 * coil lies on the board. The element does the switching or its average; this decides, once in
 * `every` periods and just before one begins, what share of it the high side is closed.
 *
 * Two loops, as in a chip with current mode: the error at FB asks for a current, and the share is
 * set so that the coil has it a few periods later. Between two periods the low side has half its
 * time behind it and the coil its mean current, so it reads the same with and without ripple. The voltage the coil
 * works against is not known to the chip; it follows from what the last share did to the current.
 *
 * Light loads: when less than `least` amperes are asked for, both switches open, the coil empties
 * itself through the diode of the low side, and pulses come again when more is asked for.
 *
 * The package has pins VIN, SW, FB and EN and the elements
 *     bridge stage VIN HALF GND, resistor sense HALF SW, load self VIN GND, supply enable_pull EN GND
 * before this file is read. */
#ifndef CONVERTER_H
#define CONVERTER_H

/* A model whose part tells with an open drain that the output is good defines CONVERTER_GOOD as the
 * number of that pin before it reads this file, and one whose feedback is not called FB that of it as
 * CONVERTER_FB. CONVERTER_EN is the pin that switches it on, if that is not EN, and CONVERTER_EN_LEVEL is false
 * where a low level does.
 *
 * CONVERTER_DIODE is for a part that has no low side: the coil empties itself through a diode on the
 * board. An average knows nothing of that diode, so the low side of the bridge stands for its ohms, and it
 * ends below ground by the volts of the diode: `supply catch GND FOOT`. Where the switching itself is
 * computed, or while the part rests, it stays open and the diode of the board carries the current. The
 * `vf` of the bridge is so high that SW goes as low as no chip bears where that diode is missing.
 *
 * CONVERTER_COMP is the pin where the error amplifier leaves its current to a network on the board,
 * behind `supply amplifier COMP GND` with the ohms of the amplifier. What the voltage there asks for
 * is the peak in the coil, and `gain` and `lag` have no meaning.
 *
 * CONVERTER_SHARES is for a chip that has more in it than a converter: its model asks to be woken itself, no later
 * than at `due`, and then calls converter_wake() if converter_due().
 *
 * CONVERTER_SS is the pin whose capacitor sets the soft start in place of `rise`: `load slow VIN SS`
 * charges it and `resistor slow_drain SS GND` empties it. FB follows CONVERTER_SS_SHARE of the voltage there, all of
 * it if nothing is said. */
#ifndef CONVERTER_FB
#define CONVERTER_FB PIN_FB
#endif
#ifndef CONVERTER_EN
#define CONVERTER_EN PIN_EN
#endif
#ifndef CONVERTER_SS_SHARE
#define CONVERTER_SS_SHARE 1.0
#endif
#ifndef CONVERTER_EN_LEVEL
#define CONVERTER_EN_LEVEL true
#endif

#include "nh_model.h"

/* An estimate: makers name the current out of EN, not where it comes from. */
#define CONVERTER_PULL_VOLTS 4.0

typedef struct converter_numbers {
    double hertz;
    int every;      /* periods between two decisions */
    double volts;   /* at FB */
    double gain;    /* amperes in the coil for each volt missing at FB */
    double lag;     /* s: after so long the integral has given as much as `gain` */
    double henries; /* the coil the maker's table asks for: until the first pulse has shown the real one */

    double most;       /* amperes: limit of the peak in the high side; 0: only the next one holds */
    double most_after; /* amperes: no new pulse while the low side has more; 0: no such limit */
    double least;      /* amperes on the average of a pulse, below which pulses are left out; 0: when the
                        * valleys of the current reach zero. With CONVERTER_DIODE those of its peak */
    int pulses;        /* at least so many follow each other after a pause */
    double rise;       /* s of the soft start */
    double too_much;   /* share of `volts` above which the high side stays open; 0: it never does */
    double enough;     /* and below which it may close again */
    double patience;   /* s at the limit before it gives up; 0: never */
    double lost;       /* share of `volts`: with more at FB the limit does not count; 0: it always does */
    double grace;      /* s after a start in which it does not give up */
    double rest;       /* s before it tries again */
    double swift;      /* share of what the current lacks that one decision makes up for; 0: 0.6. With it the
                        * voltage at CONVERTER_COMP is taken as it will be a period later: for a chip whose
                        * network may be quicker than a tenth of `hertz` */
    double shortest;   /* s: the high side cannot be closed for less */
    double widest;     /* share of the period */

    double quiet;      /* amperes drawn while it does not switch */
    double off;        /* amperes drawn while EN is low */
    double transition; /* s: with VIN and the current of the coil this is lost in every period */
    double charge;     /* coulombs taken from VIN in every period for the gates */
    /* That charge was read from a curve of the efficiency and contains what SW takes, which its capacitors take
     * themselves where every pulse is simulated. */
    bool charge_of_node;
    double high, low; /* ohms of the two sides, with CONVERTER_DIODE: see `busy` in converter_run() */
    double amplifier; /* volts behind the ohms of CONVERTER_COMP for each volt missing at FB */
    double amplifier_ohms;
    double hurry;     /* volts missing at FB: with more its current stays the same */
    double comp_low;  /* volts at CONVERTER_COMP: it stops there, and pulses are left out */
    double comp_none; /* volts there that stand for no current */
    double comp_amps; /* amperes of the peak for each volt above */
    double slow;      /* amperes out of CONVERTER_SS */

    double good[4]; /* shares of `volts` for CONVERTER_GOOD: too low below the first, enough from the
                     * second, enough again below the third, too high from the fourth */

    double pull;      /* ohms behind EN to CONVERTER_PULL_VOLTS; 0: EN has no pull-up */
    double pull_more; /* the same once it is on */
} converter_numbers;

typedef enum converter_phase { CONVERTER_OFF, CONVERTER_RUNS, CONVERTER_WAITS, CONVERTER_RESTS } converter_phase;

typedef struct converter_state {
    uint8_t phase;
    bool blocked;   /* the output is too high */
    bool good;      /* neither too low nor too high */
    bool limited;   /* since `since` */
    nh_time since;  /* the limit has been reached, or the rest has begun */
    nh_time start;  /* of the soft start */
    double share;   /* that the high side is closed */
    double against; /* volts at the other end of the coil */
    double back;    /* volts at FB when `against` was last known */
    double amps;    /* in the coil at the last decision */
    double henries; /* of the coil */
    double sure;    /* the most that is known about it: 1 when nothing worked against the coil */
    double least;   /* amperes below which pulses were left out at the last decision */
    bool first;     /* pulse after a pause, which began without current */
    int pulses;     /* that still have to come before the next pause */
    double integral;
    double drawn, draws; /* amperes: what the circuit has been told, and the mean of what is wanted */
    double ripple;       /* amperes from the lowest to the highest in a period, where the coil never empties itself */
    double pushed;       /* volts behind CONVERTER_COMP */
    double comp;         /* volts at it at the last decision; 0: it asked for nothing */
    int held;            /* 1 and -1: at its highest and at its lowest voltage */
    bool switches;       /* seen at SW: this is no average */
    bool even;           /* seen at SW: this is one. With CONVERTER_DIODE it counts as one until it switches */
    bool half;           /* the next look is into the middle of a pulse */
    double seen;         /* amperes there */
    double peak;         /* amperes when that pulse ended, */
    nh_time ended;       /* and when that was */
    nh_time rest;        /* since then both switches have been open */
    double ratio;        /* volts at the other end of the coil for each at FB */
#ifdef CONVERTER_SHARES
    nh_time due; /* the next call of converter_wake() */
#endif
} converter_state;

static inline double converter_between(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}

/* The mean voltage at SW, and the share that makes it. */
#ifdef CONVERTER_DIODE
#define CONVERTER_DROP CONVERTER_DIODE
#else
#define CONVERTER_DROP 0.0
#endif
static inline double converter_mean(double share, double in) {
    return share * in - (1 - share) * CONVERTER_DROP;
}
static inline double converter_duty(double mean, double in) {
    return in > 0 ? (mean + CONVERTER_DROP) / (in + CONVERTER_DROP) : 0;
}

/* As the solver counts them. */
static inline nh_time converter_period(const converter_numbers *k) {
    double ticks = 1e12 / k->hertz;
    nh_time whole = (nh_time)ticks;
    return whole + ((double)whole < ticks);
}

static inline void converter_later(nh_part *p, converter_state *s, nh_time at) {
#ifdef CONVERTER_SHARES
    (void)p;
    s->due = at;
#else
    (void)s;
    nh_wake_at(p, at);
#endif
}

/* Just before a period begins, so that what is set now counts for all of it. */
static inline void converter_next(nh_part *p, const converter_numbers *k, converter_state *s) {
    nh_time period = converter_period(k), early = period / 256, n = (nh_now(p) + early) / period + (nh_time)k->every;
    converter_later(p, s, n * period - early);
}

/* What is smaller is left as it is, for every change costs a new solution of the circuit: the error at
 * FB, as a share of its value, which is far less than the makers promise; the share of a period; what
 * the converter draws for itself, as a share of it, and in an average, where that can be next to nothing,
 * as a share of what the coil takes from the input as well. An average never rests if the steps of its share are
 * coarser than the error that is let pass, so they are a third of that there. */
#define CONVERTER_CALM_VOLTS 0.0015
#define CONVERTER_CALM_SHARE 0.003
#define CONVERTER_CALM_DRAWN 0.1
#define CONVERTER_CALM_INPUT 0.003
/* Periods in which what the converter draws for itself comes to a new mean. */
#define CONVERTER_DRAWS 16
/* Amperes in the coil that are not worth a step of the share: an average that chased them would never
 * rest. With a share that stays the resistances let the coil find the current of the load by itself. Where the
 * network at CONVERTER_COMP opens the switches when little is needed there is no such rest. */
#ifdef CONVERTER_COMP
#define CONVERTER_CALM_AMPS 0.0
#else
#define CONVERTER_CALM_AMPS 3e-3
#endif

/* Whether what the coil has is the mean of the pulses. */
static inline bool converter_is_even(const converter_state *s) {
#ifdef CONVERTER_DIODE
    return !s->switches;
#else
    return s->even;
#endif
}

/* In an average this follows what is asked for only in the mean of some periods, for nobody sees the
 * charge of a gate from one to the next. */
static inline void converter_draw(nh_part *p, converter_state *s, double amps) {
    double calm = CONVERTER_CALM_DRAWN * (s->drawn < 0 ? -s->drawn : s->drawn);
    if (s->phase == CONVERTER_RUNS && s->share > 0 && s->amps > 0 && converter_is_even(s)) {
        /* That is no noise any more: a band as wide as for a single value would only be an error. */
        calm = CONVERTER_CALM_INPUT * s->share * s->amps;
        s->draws += (amps - s->draws) / CONVERTER_DRAWS;
        amps = s->draws;
    } else {
        s->draws = amps;
    }
    double change = amps - s->drawn;
    if (change <= calm && change >= -calm)
        return;
    s->drawn = amps;
    nh_tune(p, ELEM_SELF_AMPS, amps);
}

/* Amperes that the coil shall have more, without what is not worth it while FB has what it shall have. */
static inline double converter_lacks(const converter_numbers *k, const converter_state *s, double missing,
                                     double lacks) {
    bool rests = missing <= CONVERTER_CALM_VOLTS * k->volts && missing >= -CONVERTER_CALM_VOLTS * k->volts;
    double calm = converter_is_even(s) && rests ? CONVERTER_CALM_AMPS : 0;
    return lacks > calm ? lacks - calm : lacks < -calm ? lacks + calm : 0;
}

static inline void converter_share(nh_part *p, const converter_numbers *k, converter_state *s, double share) {
#ifndef CONVERTER_DIODE
    (void)k;
#endif
    double change = share - s->share, calm = CONVERTER_CALM_SHARE;
    if (converter_is_even(s))
        calm = CONVERTER_CALM_VOLTS / 3 * share;
    if (share != 0 && share != 1 && change < calm && change > -calm)
        return;
    if (change != 0) {
#ifdef CONVERTER_DIODE
        /* The low side would begin a gap after the high side ends and end a gap before that begins. With gaps
         * as long as this it never closes; the hundredth is for the rounding. */
        double gap = s->switches && share > 0 ? 0.505 * (1 - share) : 0;
        nh_tune(p, ELEM_STAGE_DUTY, share + gap);
        nh_tune(p, ELEM_STAGE_DEAD, gap / k->hertz);
#else
        nh_tune(p, ELEM_STAGE_DUTY, share);
#endif
    }
    s->share = share;
}

static inline void converter_tell(nh_part *p, const converter_numbers *k, converter_state *s, double back) {
#ifdef CONVERTER_GOOD
    double low = k->good[s->good ? 0 : 1], high = k->good[s->good ? 3 : 2];
    s->good =
        s->phase != CONVERTER_OFF && s->phase != CONVERTER_RESTS && back > low * k->volts && back < high * k->volts;
    nh_drive(p, CONVERTER_GOOD, s->good ? NH_Z : NH_LOW);
#else
    (void)p, (void)k, (void)s, (void)back;
#endif
}

static inline void converter_open(nh_part *p, const converter_numbers *k, converter_state *s, converter_phase phase) {
    s->phase = phase;
    s->rest = nh_now(p);
    s->limited = false;
    nh_tune(p, ELEM_STAGE_ON, 0);
    converter_draw(p, s, phase == CONVERTER_OFF ? k->off : k->quiet);
}

/* After a pause the output has moved, and FB with it. Before the first pulse the coil has no current
 * and so the same voltage at both ends. */
static inline void converter_close(nh_part *p, const converter_numbers *k, converter_state *s, double in, double back) {
    s->phase = CONVERTER_RUNS;
    s->first = nh_volts(p, PIN_SW) > -0.1;
    if (CONVERTER_DROP == 0 || s->first)
        s->amps = nh_amps(p, ELEMENT_SENSE);
    double out = s->back > 0.1 * k->volts ? s->against * back / s->back : nh_volts(p, PIN_SW);
#ifdef CONVERTER_DIODE
    /* SW swings around the voltage of the output for some time after the last current. */
    if (nh_now(p) - s->rest >= 3 * converter_period(k) || s->ratio == 0) {
        out = nh_volts(p, PIN_SW);
        if (back > 0.05 * k->volts)
            s->ratio = converter_between(out / back, 1, in / k->volts);
    }
#else
    /* An empty coil shows the output at SW. What the last share told is wrong by the load that has changed since. */
    if (s->even && s->first && s->amps < 1e-3 && s->amps > -1e-3)
        out = nh_volts(p, PIN_SW);
#endif
    s->against = converter_between(out, 0, in);
    s->share = -1;
    s->pulses = k->pulses;
    s->first = s->first && s->amps < 1e-3 && s->amps > -1e-3;
    if (s->henries == 0)
        s->henries = k->henries;
    nh_tune(p, ELEM_STAGE_ON, 1);
}

static inline void converter_pull(nh_part *p, double ohms) {
#ifdef ELEM_ENABLE_PULL_VOLTS
    nh_tune(p, ELEM_ENABLE_PULL_VOLTS, CONVERTER_PULL_VOLTS);
    nh_tune(p, ELEM_ENABLE_PULL_OHMS, ohms);
#else
    (void)p, (void)ohms;
#endif
}

/* Volts that FB shall have now. */
static inline double converter_aim(nh_part *p, const converter_numbers *k, const converter_state *s) {
#ifdef CONVERTER_SS
    double slow = CONVERTER_SS_SHARE * nh_volts(p, CONVERTER_SS);
    /* Its current ends above what counts, or it would go on to the voltage of VIN. */
    nh_tune(p, ELEM_SLOW_AMPS, slow < 1.5 * k->volts ? k->slow : 0);
    return slow < k->volts ? slow : k->volts;
#else
    double since = (double)(nh_now(p) - s->start) / (double)NH_S;
    return since < k->rise ? k->volts * since / k->rise : k->volts;
#endif
}

static inline void converter_begin(nh_part *p, const converter_numbers *k, converter_state *s) {
    *s = (converter_state){.phase = CONVERTER_WAITS, .start = nh_now(p), .drawn = -1};
    converter_draw(p, s, k->quiet);
    converter_pull(p, k->pull_more);
#ifdef CONVERTER_SS
    nh_tune(p, ELEM_SLOW_DRAIN_OHMS, 1e9);
#endif
    converter_next(p, k, s);
}

static inline void converter_stop(nh_part *p, const converter_numbers *k, converter_state *s) {
    converter_open(p, k, s, CONVERTER_OFF);
    converter_tell(p, k, s, 0);
    converter_pull(p, k->pull);
#ifdef CONVERTER_SS
    nh_tune(p, ELEM_SLOW_AMPS, 0);
    nh_tune(p, ELEM_SLOW_DRAIN_OHMS, CONVERTER_SS_OHMS);
#endif
#ifdef CONVERTER_COMP
    nh_tune(p, ELEM_AMPLIFIER_VOLTS, 0);
    nh_tune(p, ELEM_AMPLIFIER_OHMS, k->amplifier_ohms);
    s->pushed = s->held = 0;
#endif
    converter_later(p, s, NH_NEVER);
}

static inline double converter_seconds(nh_time from, nh_time to) {
    return (double)(to - from) / (double)NH_S;
}

/* Amperes, less than any: no pulse is asked for. */
#define CONVERTER_NOTHING (-1e9)

#ifdef CONVERTER_COMP
/* Ohms of the clamp, and volts by which it is reached. */
#define CONVERTER_CLAMP_OHMS 100.0
#define CONVERTER_CLAMPED 5e-3

/* The volts at CONVERTER_COMP that ask for `most`: the highest there. */
static inline double converter_top(const converter_numbers *k) {
    return k->comp_none + k->most / k->comp_amps;
}

/* Every change behind the pin is a new solution of the circuit, so small ones wait. */
static inline void converter_amplify(nh_part *p, const converter_numbers *k, converter_state *s, double missing) {
    double comp = nh_volts(p, CONVERTER_COMP), top = converter_top(k);
    double push = k->amplifier * converter_between(missing, -k->hurry, k->hurry), change;
    double flows = s->held ? -nh_amps(p, ELEMENT_AMPLIFIER) : 0, wanted = (push - comp) / k->amplifier_ohms;
    /* The clamp takes what the amplifier has too much, until it has less than the network takes. */
    int held = (s->held >= 0 && comp >= top - CONVERTER_CLAMPED && wanted > flows)           ? 1
               : (s->held <= 0 && comp <= k->comp_low + CONVERTER_CLAMPED && wanted < flows) ? -1
                                                                                             : 0;
    if (held != 0)
        push = held > 0 ? top : k->comp_low;
    if (held != s->held) {
        s->held = held;
        nh_tune(p, ELEM_AMPLIFIER_OHMS, held ? CONVERTER_CLAMP_OHMS : k->amplifier_ohms);
        s->pushed = push;
        nh_tune(p, ELEM_AMPLIFIER_VOLTS, push);
    }
    change = push - s->pushed;
    if (change > CONVERTER_CALM_VOLTS * k->volts * k->amplifier ||
        change < -CONVERTER_CALM_VOLTS * k->volts * k->amplifier) {
        s->pushed = push;
        nh_tune(p, ELEM_AMPLIFIER_VOLTS, push);
    }
}

/* The mean of the current whose peak the voltage at the pin asks for. */
static inline double converter_ask(nh_part *p, const converter_numbers *k, converter_state *s, double missing,
                                   double most) {
    (void)most;
    double comp = nh_volts(p, CONVERTER_COMP);
    converter_amplify(p, k, s, missing);
    if (comp <= k->comp_low + 1e-4) {
        s->comp = 0;
        return CONVERTER_NOTHING;
    }
    /* The chip compares until the pulse ends, this looks before it begins: where will the voltage be? */
    double ahead = k->swift > 0 && s->comp > 0 ? 2 * comp - s->comp : comp;
    s->comp = comp;
    return k->comp_amps * (converter_between(ahead, k->comp_low, converter_top(k)) - k->comp_none) - s->ripple / 2;
}
#else
/* The current asked for by what FB lacks; its integral waits while more than `most` or less than
 * `s->least` is asked for, as neither comes. */
static inline double converter_ask(nh_part *p, const converter_numbers *k, converter_state *s, double missing,
                                   double most) {
    (void)p;
    double calm = CONVERTER_CALM_VOLTS * k->volts;
#ifdef CONVERTER_DIODE
    double half = s->ripple / 2; /* the peak is asked for */
#else
    double half = 0;
#endif
    missing = missing > calm ? missing - calm : missing < -calm ? missing + calm : 0;
    double asked = k->gain * missing + s->integral - half, step = k->every / k->hertz;
    if ((asked < most || missing < 0) && (asked > s->least || missing > 0))
        s->integral = converter_between(s->integral + k->gain * missing * step / k->lag, 0, most + half);
    return asked;
}
#endif

/* A real chip compares the current at every moment and need not know the coil. This looks once in a
 * period and has to: the first pulse after a pause tells, for it starts from nothing. */
static inline void converter_learn(const converter_numbers *k, converter_state *s, double in, double back, double amps,
                                   double step) {
    double given = converter_mean(s->share, in), across = given - s->against, moved = back - s->back;
    /* With less than this the resistances decide what flows, and a mean, which can begin with almost nothing across the
     * coil, has to have more. `against` is an estimate that can be wrong by half: the smaller its part in what is
     * given, the surer the answer, and what an output near ground has told at the start is not forgotten for less. And
     * a short or a load that comes within the pulse lets the current rise as if the coil were a small one. */
    double sure = given > 0 ? across / given : 0, least = converter_is_even(s) ? 0.1 : 0.02;
    if (across > least * in && sure > 0.8 * s->sure && amps > 5e-3 && moved > -0.05 * k->volts) {
        s->sure = sure > s->sure ? sure : s->sure;
        s->henries = converter_between(across * step / amps, k->henries / 10, k->henries * 10);
    }
    s->first = false;
}

#ifdef CONVERTER_DIODE
/* The diode is not in the part, which knows the current only while the high side is closed. In the middle of that it
 * is the mean, if the coil never empties itself. The first pulse after a pause begins with nothing and tells the
 * inductance. */
static inline double converter_seen(const converter_numbers *k, converter_state *s, double in, bool empty) {
    double step = 1 / k->hertz;
    if (s->first && s->share > 0 && s->seen > 5e-3 && in > s->against)
        s->henries =
            converter_between((in - s->against) * s->share * step / 2 / s->seen, k->henries / 10, k->henries * 10);
    if (empty)
        return 0;
    double amps = s->seen + (converter_mean(s->share, in) - s->against) * step / 2 / s->henries;
    return amps > 0 ? amps : 0;
}
#endif

static inline void converter_run(nh_part *p, const converter_numbers *k, converter_state *s, double missing, double in,
                                 double back) {
    double step = k->every / k->hertz, amps = nh_amps(p, ELEMENT_SENSE);
#if !defined(CONVERTER_DIODE) && !defined(CONVERTER_HIDDEN)
    /* Just before a period begins the low side is closed and SW at ground, but for an average. A part that hides SW
     * and says so with CONVERTER_HIDDEN counts as one that switches. */
    if (s->share > 0 && s->share < 0.9 && s->share * in > 1)
        s->even = nh_volts(p, PIN_SW) > s->share * in / 2;
#endif
    double swift = k->swift > 0 ? k->swift : 0.6;
#ifdef CONVERTER_DIODE
    /* With a share of 1 the high side is still closed. */
    bool closed = s->switches && amps > 5e-3 && nh_volts(p, PIN_SW) > in / 2;
    bool empty = s->switches && !closed && nh_volts(p, PIN_SW) > -0.1;
    if (!s->switches && s->share * in > 1 && nh_volts(p, PIN_SW) < -0.1) {
        /* An average of that share is above ground. */
        s->switches = true;
        s->share = -1;
    } else if (s->switches && s->share >= 0) {
        double seen = converter_seen(k, s, in, empty);
        amps = closed ? amps : seen;
    } else if (!s->first && !closed && (s->switches ? !empty : s->share < 0 && nh_volts(p, PIN_SW) < -0.1)) {
        /* The diode carries what the coil had when the last pulse ended. */
        amps = s->amps;
        if (s->switches && s->ended > 0) {
            amps = s->peak - (s->ratio * back + CONVERTER_DROP) * converter_seconds(s->ended, nh_now(p)) / s->henries;
            amps = amps > 0 ? amps : 0;
        }
    } else if (!s->switches && s->share == 0) {
        /* The diode on the board took a part of it. */
        amps = s->amps - (s->ratio * back + CONVERTER_DROP) * step / s->henries;
        amps = amps > 0 ? amps : 0;
    }
#endif
#ifdef CONVERTER_DIODE
    if (s->share >= 0 && (s->switches ? s->first || empty || s->seen < 0.55 * s->ripple : s->share == 0 && !s->first)) {
        /* The coil has emptied itself or is about to: what the last share did to the current tells nothing. */
        s->first = false;
        s->against = s->ratio * back;
    } else
#endif
        if (s->share >= 0 && s->first)
        converter_learn(k, s, in, back, amps, step);
    else if (s->share >= 0) {
        double off = converter_mean(s->share, in) - s->henries * (amps - s->amps) / step - s->against;
        double small = CONVERTER_CALM_AMPS * s->henries / step;
        s->against += (converter_is_even(s) && off < small && off > -small ? 0.05 : 0.7) * off;
    }
    s->against = converter_between(s->against, 0, in);
#ifdef CONVERTER_DIODE
    if ((!s->switches || s->seen > s->ripple) && back > 0.9 * k->volts)
        s->ratio += 0.05 * (s->against / back - s->ratio);
#endif
    s->amps = amps;

    /* The mean is half the ripple below the peak. */
    double ripple = in > 0 ? (in - s->against) * converter_duty(s->against, in) / (s->henries * k->hertz) : 0;
    s->ripple = ripple;
    /* An average has no pulses to leave out: it goes on with the little that is asked for, and what the pauses
     * save is taken off below. To open and close the switches in each period would be the slowest way to the
     * same mean. `fewest` is the mean of pulses without a pause. */
#ifdef CONVERTER_DIODE
    double fewest = k->least - ripple / 2 > k->least * k->least / (2 * ripple) || ripple <= 0
                        ? k->least - ripple / 2
                        : k->least * k->least / (2 * ripple);
    double least = s->least = s->switches ? k->least - ripple / 2 : -ripple / 2;
#else
    double fewest = k->least > 0 ? k->least : ripple / 2;
    double least = s->least = s->even ? -ripple / 2 : fewest;
#endif
    double most = k->most > 0 ? k->most - ripple / 2 : k->most_after + ripple / 2,
           asked = converter_ask(p, k, s, missing, most);
    /* Where the coil just empties itself the next pulse is due before it has stopped. */
#ifdef CONVERTER_COMP
    if (asked == CONVERTER_NOTHING) {
#elif defined(CONVERTER_DIODE)
    /* An average can ask for nothing without opening the switches, unless there is clearly too much. */
    if (asked < least && s->pulses <= 0 && (s->switches || missing < -2 * CONVERTER_CALM_VOLTS * k->volts)) {
#else
    /* As above: an average opens the switches only if there is clearly too much. */
    bool open = s->even ? asked < fewest / 2 && missing < -2 * CONVERTER_CALM_VOLTS * k->volts
                        : asked < (k->least > 0 ? least : least / 2) && missing < 0;
    if (open && s->pulses <= 0) {
#endif
        converter_open(p, k, s, CONVERTER_WAITS);
        return;
    }
    s->pulses -= s->pulses > 0;
    bool counts = (k->lost == 0 || back < k->lost * k->volts) && converter_seconds(s->start, nh_now(p)) >= k->grace;
    /* Too little input also leaves more to be asked for than ever flows. */
    double flows = k->most_after > 0 && k->most_after + ripple / 2 < most ? k->most_after + ripple / 2 : most;
    bool limited = asked >= most && amps >= 0.8 * flows && counts;
    if (limited && !s->limited)
        s->since = nh_now(p);
    s->limited = limited;
    if (limited && k->patience > 0 && converter_seconds(s->since, nh_now(p)) >= k->patience) {
        nh_note(p, "the limit of the current has lasted too long: it rests");
        converter_open(p, k, s, CONVERTER_RESTS);
        s->since = nh_now(p);
        return;
    }
#ifdef CONVERTER_DIODE
    /* A peak below the ripple: the coil empties itself in every period, and each pulse begins with nothing. */
    double peak = converter_between(asked + ripple / 2, s->switches ? k->least : 0, k->most);
    /* On the average it has the same mean without. */
    if (peak < ripple && !s->switches)
        peak = ripple / 2 + peak * peak / (2 * ripple);
    double share =
        peak < ripple && s->switches
            ? converter_duty(s->against, in) * peak / ripple
            : converter_duty(s->against +
                                 swift * s->henries * converter_lacks(k, s, missing, peak - ripple / 2 - amps) / step,
                             in);
#else
    asked = converter_between(asked, s->even ? 0 : least, most);
    double share =
        converter_duty(s->against + swift * s->henries * converter_lacks(k, s, missing, asked - amps) / step, in);
#endif
    if (share < k->shortest * k->hertz)
        share = share < k->shortest * k->hertz / 2 ? 0 : k->shortest * k->hertz;
    if ((k->most_after > 0 && amps - ripple / 2 > k->most_after) || s->blocked)
        share = 0;
#ifdef CONVERTER_DIODE
    /* The pulse ends at the limit, wherever the output has gone since the last one. */
    double across = in - s->ratio * back, valley = amps > ripple / 2 ? amps - ripple / 2 : 0;
    if (s->switches && k->most > 0 && across > 0 && share * across * step > (k->most - valley) * s->henries)
        share = (k->most - valley) * s->henries / (across * step);
    double top = converter_duty(s->ratio * back + s->henries * (k->most - ripple / 2 - amps) / step, in);
    if (!s->switches && k->most > 0 && s->ratio > 0 && share > top)
        share = top;
    /* On the average the part itself carries what flows through the diode, until that ends. */
    if (share <= 0 && (s->switches || amps <= ripple / 2)) {
        converter_open(p, k, s, CONVERTER_WAITS);
        return;
    }
#endif
    converter_share(p, k, s, converter_between(share, 0, k->widest));
    double busy = s->share > 0 ? 1 : 0, heat = 0, carries = amps > 0 ? amps : 0;
    /* The part of the time in which there are pulses. For the rest the average counts the heat of a ripple that
     * is not there. What is asked for is steadier than what flows. */
#ifdef CONVERTER_DIODE
    double mean = peak - ripple / 2;
#else
    double mean = asked;
#endif
    if (converter_is_even(s) && mean < fewest) {
        carries = mean;
        busy *= mean / fewest;
        heat = (1 - busy) * ripple * ripple / 12 * (s->share * k->high + (1 - s->share) * k->low);
    }
    double charge = k->charge_of_node && s->switches ? 0 : k->charge;
    double drawn = k->quiet + busy * k->hertz * (charge + k->transition * carries);
    drawn -= in > 0 ? heat / in : 0;
    /* Below nothing, if the average has counted more heat than the part itself needs. */
    converter_draw(p, s, drawn);
}

static inline void converter_wake(nh_part *p, const converter_numbers *k, converter_state *s) {
    nh_time now = nh_now(p);
    if (s->half) {
        s->half = false;
#ifdef CONVERTER_COMP
        /* What the network makes of it is then there when the period begins. */
        if (k->swift > 0)
            converter_amplify(p, k, s, converter_aim(p, k, s) - nh_volts(p, CONVERTER_FB));
#endif
        if (!s->switches || s->phase != CONVERTER_RUNS) {
            converter_next(p, k, s);
            return;
        }
        s->seen = nh_amps(p, ELEMENT_SENSE);
        double rest = s->share / k->hertz / 2, across = nh_volts(p, PIN_VIN) - s->ratio * nh_volts(p, CONVERTER_FB);
        s->peak = s->seen + (across > 0 ? across * rest / s->henries : 0);
        s->ended = now + (nh_time)(rest * (double)NH_S);
        converter_next(p, k, s);
        return;
    }
    if (s->phase == CONVERTER_RESTS && converter_seconds(s->since, now) >= k->rest) {
        nh_note(p, "tries again");
        s->phase = CONVERTER_WAITS;
        s->start = now;
        s->integral = s->back = 0;
    }
    if (s->phase == CONVERTER_RESTS) {
        converter_later(p, s, s->since + (nh_time)(k->rest * (double)NH_S));
        return;
    }
    double in = nh_volts(p, PIN_VIN), back = nh_volts(p, CONVERTER_FB), aim = converter_aim(p, k, s);
    s->blocked = k->too_much > 0 && back > (s->blocked ? k->enough : k->too_much) * k->volts;
    if (s->phase == CONVERTER_WAITS) {
        double asked = converter_ask(p, k, s, aim - back, k->most + k->most_after);
        if (!s->blocked && asked > (k->amplifier > 0 ? CONVERTER_NOTHING : s->least))
            converter_close(p, k, s, in, back);
    }
    if (s->phase == CONVERTER_RUNS)
        converter_run(p, k, s, aim - back, in, back);
    if (s->phase == CONVERTER_RUNS)
        s->back = back;
    converter_tell(p, k, s, back);
    bool pulse = s->phase == CONVERTER_RUNS && s->switches && s->share > 0;
#ifdef CONVERTER_COMP
    if (pulse || (k->swift > 0 && s->phase != CONVERTER_RESTS)) {
#else
    if (pulse) {
#endif
        nh_time period = converter_period(k);
        s->half = true;
        /* The gaps push the pulse out of the middle of the period. */
        converter_later(p, s,
                        (now + period / 256) / period * period +
                            (nh_time)((0.75 - (pulse ? 0.25 * s->share : 0)) * (double)period));
    } else if (s->phase != CONVERTER_RESTS)
        converter_next(p, k, s);
    else
        converter_later(p, s, s->since + (nh_time)(k->rest * (double)NH_S));
}

static inline void converter_power(nh_part *p, const converter_numbers *k, converter_state *s, bool on) {
    if (!on)
        return;
    s->drawn = -1;
    converter_stop(p, k, s);
    if (nh_level(p, CONVERTER_EN) == CONVERTER_EN_LEVEL)
        converter_begin(p, k, s);
}

static inline void converter_edge(nh_part *p, const converter_numbers *k, converter_state *s, int pin, bool high) {
    bool on = high == CONVERTER_EN_LEVEL;
    if (pin != CONVERTER_EN || on == (s->phase != CONVERTER_OFF))
        return;
    if (on)
        converter_begin(p, k, s);
    else
        converter_stop(p, k, s);
}

#ifdef CONVERTER_SHARES
/* How often a converter that is wanted and has no supply looks whether that has come. */
#define CONVERTER_LOOK (100 * NH_US)

/* Begins and ends with the supply, of which it needs `volts`, and with CONVERTER_EN. True if converter_wake() is due.
 */
static inline bool converter_due(nh_part *p, const converter_numbers *k, converter_state *s, double volts) {
    bool asked = nh_level(p, CONVERTER_EN) == CONVERTER_EN_LEVEL, runs = asked && nh_volts(p, PIN_VIN) > volts;
    if (runs && s->phase == CONVERTER_OFF) {
        converter_begin(p, k, s);
    } else if (!runs) {
        if (s->phase != CONVERTER_OFF)
            converter_stop(p, k, s);
        s->due = asked ? nh_now(p) + CONVERTER_LOOK : NH_NEVER;
    }
    return runs && s->due <= nh_now(p);
}
#endif

#endif
