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
 * itself through the diode of the low side, and pulses come again when more is asked for. Only where the pulses
 * themselves are computed: their average goes on, and draws what the pulses would.
 *
 * The package has pins VIN, SW, FB and EN and the elements
 *     bridge stage VIN HALF GND, resistor sense HALF SW, load self VIN GND, supply enable_pull EN GND
 * before this file is read. */
#ifndef CONVERTER_H
#define CONVERTER_H

/* A model whose part tells with an open drain that the output is good defines CONVERTER_GOOD as the
 * number of that pin before it reads this file, and one whose feedback is not called FB that of it as
 * CONVERTER_FB. CONVERTER_ALWAYS is for a part without a pin that switches it. CONVERTER_EN is the pin that switches it
 * on, if that is not EN, and CONVERTER_EN_LEVEL is false where a low level does.
 *
 * CONVERTER_DIODE is for a part that has no low side: the coil empties itself through a diode on the
 * board. In an average the low side of the bridge ends below ground at `supply catch GND FOOT`. The
 * simulator puts the diode of the board in the place of that source, with the mean of its current; only
 * where there is none do the volts of the source and the ohms of the low side count. Where the switching
 * itself is computed, or while the part rests, the low side stays open and the diode of the board carries
 * the current by itself. That happens once after each start, too, however steady the average is. The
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
    double henries; /* the coil the maker's table asks for, if the circuit knows of none */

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
    double high,
        low; /* ohms of the two sides, with CONVERTER_DIODE only of the first: see `heat` in converter_draws() */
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

/* The middle of the two switches: a module that does not lead it out has to measure it inside. */
#ifndef CONVERTER_NODE_VOLTS
#define CONVERTER_NODE_VOLTS(p) nh_volts(p, PIN_SW)
#endif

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
    double coil;    /* H, as the circuit has it; 0 if it knows of none */
    double henries; /* of it, as the current rises */
#ifdef CONVERTER_DIODE
    double fed;    /* V at the input at the last decision */
    double trough; /* V at FB in the middle of the last pulse */
    double unseen; /* share of a pulse that was taken for an average, before the one that tells the inductance */
#endif
    double least; /* amperes below which pulses were left out at the last decision */
    bool first;   /* pulse after a pause, which began without current */
    int pulses;   /* that still have to come before the next pause */
    double integral;
    double drawn;
    double fewest; /* amperes in the coil on the mean, with less of which it leaves out pulses */
    double ripple; /* amperes from the lowest to the highest in a period, where the coil never empties itself */
    double pushed; /* volts behind CONVERTER_COMP */
    double comp;   /* volts at it at the last decision; 0: it asked for nothing */
    int held;      /* 1 and -1: at its highest and at its lowest voltage */
    bool switches; /* seen at SW: this is no average */
    bool averaged; /* seen at SW, without CONVERTER_DIODE: this is one */
    double flows;  /* amperes in the coil on the mean of some ten periods */
    bool steady;   /* the last two decisions are a period apart */
    double flow;   /* amperes in the coil on the mean between them */
    double climb;  /* volts by which FB rose meanwhile */
    double moved;  /* sums over the last periods: how much `flow` changed, squared, */
    double lifted; /* and times how much `climb` did */
    double caught; /* amperes in the coil with which the switch has been open for a period */
    bool half;     /* the next look is into the middle of a pulse */
#ifdef CONVERTER_DIODE
    bool between; /* the next look is at the time before a pulse in which the coil may be empty */
#endif
    double seen;   /* amperes there */
    double peak;   /* amperes when that pulse ended, */
    nh_time ended; /* and when that was */
    nh_time rest;  /* since then both switches have been open */
    double ratio;  /* volts at the other end of the coil for each at FB, */
    double still;  /* and without current in the coil */
    int calm;      /* periods in a row in which nothing happened */
    double before; /* amperes in the coil a period ago, */
    double input;  /* and volts at the input */
    bool slept;    /* the last decision is longer ago than a period */
    nh_time lay;   /* since then */
    int sleeps;    /* so many in a row, up to some, that nothing cut short, */
    double rested; /* and the mean of the amperes at their ends */
    int restless;  /* periods without a sleep, up to some */
#ifdef CONVERTER_SHARES
    nh_time due; /* the next call of converter_wake() */
#endif
} converter_state;

static inline double converter_between(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}

/* Volts at the other end of the coil now, by what FB has now: a divider makes less of them, never more. */
static inline double converter_across(const converter_state *s, double back) {
    return s->ratio > 0 ? s->ratio * back : s->against > back ? s->against : back;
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

/* Ohms by which the current may lower an average: more than the high side and the diode together, an estimate. */
#define CONVERTER_LOWERS 0.1
/* What is smaller is left as it is, for every change costs a new solution of the circuit: the error at
 * FB, as a share of its value, which is far less than the makers promise; the share of a period, and
 * that of the mean of many, which would swing about a small load with larger steps; what the converter
 * draws for itself, as a share of it. */
#define CONVERTER_CALM_VOLTS 0.0015
#define CONVERTER_CALM_SHARE 0.003
#define CONVERTER_CALM_MEAN 0.001
#define CONVERTER_CALM_DRAWN 0.1

static inline void converter_draw(nh_part *p, converter_state *s, double amps) {
    double change = amps - s->drawn, calm = CONVERTER_CALM_DRAWN * (s->drawn < 0 ? -s->drawn : s->drawn);
    if (change <= calm && change >= -calm)
        return;
    s->drawn = amps;
    nh_tune(p, ELEM_SELF_AMPS, amps);
}

static inline void converter_set(nh_part *p, const converter_numbers *k, converter_state *s, double share) {
#ifndef CONVERTER_DIODE
    (void)k;
#endif
    if (share != s->share) {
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

static inline void converter_share(nh_part *p, const converter_numbers *k, converter_state *s, double share) {
    double change = share - s->share, calm = s->switches ? CONVERTER_CALM_SHARE : CONVERTER_CALM_MEAN;
    if (share == 0 || share == 1 || change >= calm || change <= -calm)
        converter_set(p, k, s, share);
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
#ifndef CONVERTER_DIODE
    /* On the average nothing swings. */
    if (s->averaged && s->first)
        out = nh_volts(p, PIN_SW);
#else
    /* SW swings around the voltage of the output for some time after the last current. The divider at FB stays what it
     * is, so what is known of it is not given up for a swing. */
    if (s->still > 0 || s->ratio > 0)
        out = (s->still > 0 ? s->still : s->ratio) * back;
    /* While the diode carries a current SW says nothing of the output. After an average it hardly swings. */
    nh_time calms = (s->switches ? 20 : 1) * converter_period(k);
    if (s->first && (nh_now(p) - s->rest >= calms || s->ratio == 0)) {
        out = nh_volts(p, PIN_SW);
        if (back > 0.05 * k->volts)
            s->still = s->ratio = converter_between(out / back, 1, in / k->volts);
    }
#endif
    s->against = converter_between(out, 0, in);
    s->share = -1;
    s->pulses = k->pulses;
    s->first = s->first && s->amps < 1e-3 && s->amps > -1e-3;
    if (s->henries == 0) {
        s->coil = nh_henries(p, ELEMENT_STAGE);
        s->henries = s->coil > 0 ? s->coil : k->henries;
    }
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

/* Amperes in the coil that show whether a diode takes them. With so few the voltage at SW does not get far, so while
 * the output comes up there is a second look with more. The first waits until the output is nearly there: before that a
 * chip may have an eighth of its pulses, and a period without current took 20 mV from an output of 0.5 V. */
#define CONVERTER_CAUGHT 0.1
#define CONVERTER_CAUGHT_MORE 0.5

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
/* Whether an average that is asked for nothing stays closed: the coil is brought to nothing, and the load empties the
 * output. One that opened with FB just above what is left as it is brought some milliamperes with every new beginning,
 * more than a small load takes, and opened and closed every few periods with SW swinging by volts. */
static inline bool converter_stays(const converter_numbers *k, const converter_state *s, double missing) {
#ifdef CONVERTER_DIODE
    return !s->switches && missing > -2 * CONVERTER_CALM_VOLTS * k->volts;
#else
    (void)k, (void)s, (void)missing;
    return false;
#endif
}

/* The current asked for by what FB lacks; its integral waits while more than `most` is asked for, or less than
 * `s->least` but for converter_stays(), as neither comes. */
static inline double converter_ask(nh_part *p, const converter_numbers *k, converter_state *s, double missing,
                                   double most) {
    (void)p;
    double calm = CONVERTER_CALM_VOLTS * k->volts;
#ifdef CONVERTER_DIODE
    double half = s->ripple / 2; /* the peak is asked for */
#else
    double half = 0;
#endif
    bool stays = converter_stays(k, s, missing);
    missing = missing > calm ? missing - calm : missing < -calm ? missing + calm : 0;
    double asked = k->gain * missing + s->integral - half, step = k->every / k->hertz;
    if ((asked < most || missing < 0) && (asked > s->least || missing > 0 || stays))
        s->integral = converter_between(s->integral + k->gain * missing * step / k->lag, 0, most + half);
    return asked;
}
#endif

#if defined(CONVERTER_DIODE) && !defined(CONVERTER_COMP)
/* Amperes for each volt missing at FB. The loop of a chip needs some periods to answer (LMR14050, section 7.2.2.4:
 * three or more). With much less capacitance at the output than its maker asks for the same amperes would lift FB
 * within one, and what looks once in a period would swing between nothing and the limit. So FB is not made to come back
 * in less than two periods; in the circuits of the makers it takes longer by itself. What the capacitance is, is seen:
 * more current for a period lets FB climb by so much more. */
#define CONVERTER_QUICKEST 2.0
#define CONVERTER_FORGETS 0.95
#define CONVERTER_MOVED 0.05 /* square of the amperes that tell enough */
static inline double converter_gain(const converter_numbers *k, converter_state *s, double amps, double back) {
    if (s->share >= 0 && !s->first && !s->slept) {
        double flow = (amps + s->amps) / 2, climb = back - s->back;
        if (s->steady) {
            s->moved = CONVERTER_FORGETS * s->moved + (flow - s->flow) * (flow - s->flow);
            s->lifted = CONVERTER_FORGETS * s->lifted + (flow - s->flow) * (climb - s->climb);
        }
        s->steady = true;
        s->flow = flow;
        s->climb = climb;
    } else
        s->steady = false;
    double lift = s->moved > CONVERTER_MOVED ? s->lifted / s->moved : 0;
    return lift * k->gain * CONVERTER_QUICKEST > 1 ? 1 / (lift * CONVERTER_QUICKEST) : k->gain;
}
#endif

/* An average need not look at a load that stays the same in a circuit that tells when FB moves: its share stays too.
 * Volts at FB that wake it, as a share of its value, and at the input, of which the same share goes on. Periods that
 * have to be calm before, and the longest time without a look: no multiple of the 40, 50, 62.5 or 100 us of a loop that
 * controls something, or each look would meet the load at the same place of it. */
#define CONVERTER_WAKES 0.002
#define CONVERTER_CALM_PERIODS 8
#define CONVERTER_SLEEPS (909 * NH_US)
/* The mean is that of so many sleeps, and with fewer than the least of them that of the last periods. */
#define CONVERTER_SLEEPS_COUNT 32
#define CONVERTER_SLEEPS_LEAST 8
/* Periods without rest after which the load is another one, and the mean of the sleeps before says nothing of it, if
 * the coil has this much more or less of its amperes. A controller that works and waits in turn does not rest either,
 * and for what it takes only the mean over many looks is right. */
#define CONVERTER_RESTLESS (4 * CONVERTER_CALM_PERIODS)
#define CONVERTER_OTHER 0.25

/* Less than this share of the coil's own: something bridges it. */
#define CONVERTER_BRIDGED 0.125

/* Henries to go on with after a pulse that looked like so many. What is at the other end of the coil is not known well
 * then, so the coil's own are better, unless they cannot be meant. */
static inline double converter_rises(const converter_numbers *k, const converter_state *s, double looks) {
    if (s->coil > 0)
        return looks < CONVERTER_BRIDGED * s->coil ? converter_between(looks, s->coil / 100, s->coil) : s->coil;
    return converter_between(looks, k->henries / 10, k->henries * 10);
}

/* A real chip compares the current at every moment and need not know the coil. This looks once in a period and has to:
 * the first pulse after a pause, which starts from nothing, tells whether the coil is what the circuit has. */
static inline void converter_learn(nh_part *p, const converter_numbers *k, converter_state *s, double in, double back,
                                   double amps, double step) {
    double mean = converter_mean(s->share, in);
#ifdef CONVERTER_DIODE
    /* The diode on the board drops less than is counted on while hardly anything flows. An average shows it. */
    if (!s->switches)
        mean = nh_volts(p, PIN_SW);
#else
    (void)p;
#endif
    double across = mean - s->against;
    /* With less than this the resistances decide what flows. And if the output has fallen within the pulse, as in a
     * short circuit, more has flowed than its voltage before explains: the coil would seem to be a small one. An
     * average can begin with almost nothing across the coil. */
    if (across > (s->averaged ? 0.05 : 0.02) * in && amps > 5e-3 && back > s->back - 0.05 * k->volts)
        s->henries = converter_rises(k, s, across * step / amps);
    s->first = false;
}

#ifdef CONVERTER_DIODE
/* The diode is not in the part, which knows the current only while the high side is closed. In the middle of that it
 * is the mean, if the coil never empties itself. The first pulse after a pause begins with nothing and tells the
 * inductance. The very first is taken for an average until it is over, so the next one finds a current in the coil. */
static inline double converter_seen(const converter_numbers *k, converter_state *s, double in, bool empty) {
    double step = 1 / k->hertz;
    if (s->first && s->share > 0 && s->seen > 5e-3 && in > s->against) {
        /* The volt-seconds of both pulses, without what the coil lost between them. */
        double lost = s->unseen > 0 ? (s->against + CONVERTER_DROP) * (1 - (s->unseen + s->share) / 2) * step : 0,
               gained = (in - s->against) * (s->unseen + s->share / 2) * step - lost;
        if (gained > 0)
            s->henries = converter_rises(k, s, gained / s->seen);
    }
    s->unseen = 0;
    if (empty)
        return 0;
    double amps = s->seen + (converter_mean(s->share, in) - s->against) * step / 2 / s->henries;
    return amps > 0 ? amps : 0;
}
#endif

/* Amperes that it takes for itself while so much flows, and on the average `mean`. */
static inline double converter_draws(const converter_numbers *k, converter_state *s, double in, double carries,
                                     double mean) {
    double busy = s->share > 0 ? 1 : 0, heat = 0, ripple = s->ripple, fewest = s->fewest;
#ifdef CONVERTER_DIODE
    /* The part of the time in which there are pulses. For the rest the average counts the heat of a ripple that
     * is not there. */
    if (!s->switches && mean < fewest) {
        carries = mean;
        busy *= mean / fewest;
        /* That of the other half is the diode's. */
        heat = (1 - busy) * ripple * ripple / 12 * s->share * k->high;
    }
#else
    (void)mean;
    if (s->averaged && carries < fewest) {
        busy *= carries / fewest;
        carries = fewest;
        heat = (1 - busy) * ripple * ripple / 12 * (s->share * k->high + (1 - s->share) * k->low);
    }
#endif
    double charge = k->charge_of_node && s->switches ? 0 : k->charge;
    double drawn = k->quiet + busy * k->hertz * (charge + k->transition * carries);
    /* Below nothing, if the average has counted more heat than the part itself needs. */
    return drawn - (in > 0 ? heat / in : 0);
}

static inline void converter_run(nh_part *p, const converter_numbers *k, converter_state *s, double missing, double in,
                                 double back) {
    double step = k->every / k->hertz, amps = nh_amps(p, ELEMENT_SENSE);
    double swift = k->swift > 0 ? k->swift : 0.6;
    double climbs = 0, rises = 0; /* V: the input and the output in a period, where an average has to know it */
#ifdef CONVERTER_DIODE
    /* With a share of 1 the high side is still closed. */
    bool closed = s->switches && amps > 5e-3 && nh_volts(p, PIN_SW) > in / 2;
    bool empty = s->switches && !closed && nh_volts(p, PIN_SW) > -0.1;
    double mean = converter_mean(s->share, in);
    if (!s->switches && s->share > 0 && mean > -0.05 &&
        nh_volts(p, PIN_SW) < mean / 2 - 0.1 - CONVERTER_LOWERS * amps) {
        /* An average is at that mean. Between two pulses the diode has SW below ground, or the coil is empty and SW
         * where the output is. Amperes in the coil bring also an average of a small share below ground. */
        s->switches = true;
        /* What was learned while the pulses were taken for an average is wrong by a multiple. */
        s->ratio = s->still;
        s->unseen = s->share;
        s->share = -1;
    } else if (s->switches && s->share >= 0) {
        double seen = converter_seen(k, s, in, empty);
        amps = closed ? amps : seen;
    } else if (!s->first && !closed && (s->switches ? !empty : s->share < 0 && nh_volts(p, PIN_SW) < -0.1)) {
        /* The diode carries what the coil had when the last pulse ended. */
        amps = s->amps;
        if (s->switches && s->ended > 0) {
            amps = s->peak -
                   (converter_across(s, back) + CONVERTER_DROP) * converter_seconds(s->ended, nh_now(p)) / s->henries;
            amps = amps > 0 ? amps : 0;
        }
    } else if (!s->switches && s->share == 0) {
        /* The diode on the board took a part of it. */
        amps = s->amps - (converter_across(s, back) + CONVERTER_DROP) * step / s->henries;
        amps = amps > 0 ? amps : 0;
    }
#endif
#ifdef CONVERTER_DIODE
    bool again = s->caught < CONVERTER_CAUGHT_MORE && amps > CONVERTER_CAUGHT_MORE && back < 0.9 * k->volts;
    if (!s->switches && s->share > 0 &&
        (again || (s->caught == 0 && amps > CONVERTER_CAUGHT && back > 0.75 * k->volts))) {
        s->caught = amps;
        s->amps = amps;
        converter_open(p, k, s, CONVERTER_WAITS);
        return;
    }
#endif
#ifndef CONVERTER_DIODE
    /* At the end of a period the low side is closed, unless the high side was all the time, and an average of that
     * share is far above ground. */
    if (s->share * in > 1 && s->share < 0.9)
        s->averaged = CONVERTER_NODE_VOLTS(p) > s->share * in / 2;
#endif
#ifdef CONVERTER_DIODE
    bool measured = false;
    if (s->share >= 0 && (s->switches ? s->first || empty || s->seen < 0.55 * s->ripple : s->share == 0 && !s->first)) {
        /* The coil has emptied itself or is about to: what the last share did to the current tells nothing. */
        s->first = false;
        s->against = converter_across(s, back);
    } else
#endif
        if (s->share >= 0 && s->first)
        converter_learn(p, k, s, in, back, amps, step);
    else if (s->share >= 0 && !s->slept) {
#ifdef CONVERTER_DIODE
        measured = true;
        /* While the input rises too, as behind a plug, that period had half of the rise. */
        climbs = s->switches ? 0 : in - s->fed;
#endif
        s->against +=
            0.7 * (converter_mean(s->share, in - climbs / 2) - s->henries * (amps - s->amps) / step - s->against);
#ifdef CONVERTER_DIODE
        /* That was so in the last period. While the output rises the coil has more against it in the next one, and
         * would carry less than is asked for as long as that lasts. The mean of SW is where the output is, but for what
         * the coil drops. With a short behind it FB has next to nothing, and its share of a change tells nothing. */
        if (!s->switches && back > 0.1 * k->volts)
            rises = nh_volts(p, PIN_SW) * (back - s->back) / back;
#endif
    }
    s->against = converter_between(s->against, 0, in);
#ifdef CONVERTER_DIODE
    /* Also while the output is far too low: what the first pulses let believe may be wrong by a multiple, and the limit
     * would then end each pulse too soon for the output ever to come up. Not while it breaks down: `against` lags. */
    if (measured && back > (back < s->back ? 0.9 : 0.1) * k->volts)
        s->ratio += (s->ratio > 0 ? 0.05 : 1) * (s->against / back - s->ratio);
#endif
#if defined(CONVERTER_DIODE) && !defined(CONVERTER_COMP)
    converter_numbers calmer = *k;
    calmer.gain = converter_gain(k, s, amps, back);
    k = &calmer;
#endif
    s->amps = amps;

    /* The mean is half the ripple below the peak. */
    double ripple = in > 0 ? (in - s->against) * converter_duty(s->against, in) / (s->henries * k->hertz) : 0;
    s->ripple = ripple;
    /* An average has no pulses to leave out: it goes on with the little that is asked for, and what the pauses
     * save is taken off below. To open and close the switches in each period would be the slowest way to the
     * same mean. */
#ifdef CONVERTER_DIODE
#ifdef CONVERTER_COMP
    double lowest = k->comp_amps * (k->comp_low - k->comp_none);
#else
    double lowest = k->least;
#endif
    double fewest = lowest - ripple / 2 > lowest * lowest / (2 * ripple) || ripple <= 0
                        ? lowest - ripple / 2
                        : lowest * lowest / (2 * ripple);
    double least = s->least = s->switches ? k->least - ripple / 2 : -ripple / 2;
#else
    double fewest = k->least > 0 ? k->least : ripple / 2, least = s->least = s->averaged ? -ripple / 2 : fewest;
#endif
    double most = k->most > 0 ? k->most - ripple / 2 : k->most_after + ripple / 2;
#ifndef CONVERTER_DIODE
    /* A pulse that waits until the low side has less comes as soon as it does, so the valleys stay there. An average
     * that left out whole periods instead would carry less. */
    if (s->averaged && k->most_after > 0 && k->most_after + ripple / 2 < most)
        most = k->most_after + ripple / 2;
#endif
    double asked = converter_ask(p, k, s, missing, most);
    /* Where the coil just empties itself the next pulse is due before it has stopped. */
#ifdef CONVERTER_COMP
    if (asked == CONVERTER_NOTHING) {
#elif defined(CONVERTER_DIODE)
    if (asked < least && !converter_stays(k, s, missing) && s->pulses <= 0) {
#else
    if (((s->averaged && asked < 0 && amps > ripple / 2) ||
         asked < (k->least > 0 || s->averaged ? least : least / 2)) &&
        missing < 0 && s->pulses <= 0) {
#endif
#ifdef CONVERTER_DIODE
        /* No diode lets an average have less than nothing, and to open it then would lift SW above VIN: it ends that
         * first. */
        if (!s->switches && amps < -1e-3) {
            converter_share(p, k, s,
                            converter_between(converter_duty(s->against - s->henries * amps / step, in), 0, k->widest));
            return;
        }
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
    double share = peak < ripple && s->switches
                       ? converter_duty(s->against, in) * peak / ripple
                       : converter_duty(s->against + rises + swift * s->henries * (peak - ripple / 2 - amps) / step,
                                        in + climbs / 2);
#else
    asked = converter_between(asked, s->averaged ? 0 : least, most);
    double share = converter_duty(s->against + swift * s->henries * (asked - amps) / step, in);
    /* When the output breaks down the pulse ends at the limit all the same: from the middle of the time without
     * a pulse the coil loses half of that before the pulse, and must not get more in it than is missing. */
    if (!s->averaged && k->most > 0 && s->back > 0.1 * k->volts && back < 0.95 * s->back) {
        double out = s->against * back / s->back,
               top = ((k->most - amps) * s->henries * k->hertz + out / 2) / (in - out / 2);
        if (in > out && share > top)
            share = top > 0 ? top : 0;
    }
#endif
    if (share < k->shortest * k->hertz)
        share = share < k->shortest * k->hertz / 2 ? 0 : k->shortest * k->hertz;
#ifdef CONVERTER_DIODE
    bool waits_for_less = k->most_after > 0 && amps - ripple / 2 > k->most_after;
#else
    bool waits_for_less = !s->averaged && k->most_after > 0 && amps - ripple / 2 > k->most_after;
#endif
    if (waits_for_less || s->blocked)
        share = 0;
#ifdef CONVERTER_DIODE
    /* The pulse ends at the limit, wherever the output has gone since the last one. */
    double across = in - converter_across(s, back), valley = amps > ripple / 2 ? amps - ripple / 2 : 0;
    if (s->switches && s->ended > 0) {
        /* The ripple is that of the output before. When that breaks down it is far too large, and the coil would climb
         * past the limit. What the last pulse left has fallen until the next one begins, which ends the period but a
         * quarter. */
        double waits = 0.75 * (1 - converter_between(share, 0, 1)) * step;
        if (nh_now(p) > s->ended)
            waits += converter_seconds(s->ended, nh_now(p));
        valley = s->peak - (converter_across(s, back) + CONVERTER_DROP) * waits / s->henries;
        valley = valley > 0 ? valley : 0;
    }
    if (s->switches && k->most > 0 && across > 0 && share * across * step > (k->most - valley) * s->henries)
        share = (k->most - valley) * s->henries / (across * step);
    /* With a short behind it hardly more than the resistances on the way are against the current. FB does not show
     * them, and without them the current would stay an ampere below the limit. While the output falls `against` lags.
     */
    double holds = converter_across(s, back);
    if (measured && back >= 0.98 * s->back && s->against > holds)
        holds = s->against;
    double top = converter_duty(holds + s->henries * (k->most - ripple / 2 - amps) / step, in);
    if (!s->switches && k->most > 0 && s->ratio > 0 && share > top)
        share = top;
    /* On the average the part itself carries what flows through the diode, until that ends. */
    if (share <= 0 && (s->switches || amps <= ripple / 2)) {
        converter_open(p, k, s, CONVERTER_WAITS);
        return;
    }
#endif
    /* A start against the limit lives on what little the limit leaves: the output stood still below the volts at which
     * the pulses come faster. */
    if (!s->switches && k->most > 0 && asked >= most)
        converter_set(p, k, s, converter_between(share, 0, k->widest));
    else
        converter_share(p, k, s, converter_between(share, 0, k->widest));
    double carries = amps > 0 ? amps : 0;
    s->fewest = fewest;
#ifdef CONVERTER_DIODE
    /* What flows in one period is not steady enough to tell. */
    s->flows += 0.1 * (carries - s->flows);
#endif
    if (s->slept) {
        /* It falls asleep when little changes, so where a load comes and goes its last looks all meet the same part of
         * that. What it finds when it wakes is at any place. */
        if (nh_now(p) - s->lay >= CONVERTER_SLEEPS) {
            s->sleeps += s->sleeps < CONVERTER_SLEEPS_COUNT;
            s->rested += (carries - s->rested) / s->sleeps;
        } else if (s->sleeps > CONVERTER_SLEEPS_LEAST) /* the load may be another one now */
            s->sleeps = CONVERTER_SLEEPS_LEAST;
    }
    converter_draw(p, s, converter_draws(k, s, in, carries, s->flows));
}

/* A chip goes slower while its output is too low, so that the coil can lose what it got: at a quarter of the voltage by
 * an eighth, at a half by a fourth. `back` and `slower`, what it is slower by now, decide by what it is next. That it
 * waits for 4 % less before it goes slower again is an estimate: without that it would change to and fro in each
 * period. */
#define CONVERTER_STEP_BACK 0.04
static inline int converter_slower(double back, int slower) {
    static const double from[] = {0.75, 0.5, 0.25};
    for (int i = 0; i < 3; i++)
        if (back >= from[i] - (slower <= 1 << i ? CONVERTER_STEP_BACK : 0))
            return 1 << i;
    return 8;
}

/* A new frequency, that of `k`, begins with a period of its own: what is decided in the middle of one would count for
 * less time than it was made for, and what the coil does until then would be taken for the work of a whole period.
 * Until then both switches are open. */
static inline void converter_paces(nh_part *p, const converter_numbers *k, converter_state *s) {
    nh_tune(p, ELEM_STAGE_HERTZ, k->hertz);
    if (s->phase == CONVERTER_RUNS && !s->switches && !s->first) {
        /* An average has no pulse to cut short. It holds the current until then, against what the output is now. */
        double in = nh_volts(p, PIN_VIN), out = converter_across(s, nh_volts(p, CONVERTER_FB));
        converter_share(p, k, s, converter_between(converter_duty(out, in), 0, k->widest));
        s->share = -1;
    } else if (s->phase == CONVERTER_RUNS)
        converter_open(p, k, s, CONVERTER_WAITS);
    /* No sooner than after half of one: a pause of some ns would not even show whose diode takes the current. */
    nh_time period = converter_period(k), early = period / 256, n = (nh_now(p) + early + period / 2) / period + 1;
    converter_later(p, s, n * period - early);
}

static inline bool converter_sleeps(nh_part *p, const converter_numbers *k, converter_state *s, double missing,
                                    double in) {
#if defined(CONVERTER_COMP) || defined(CONVERTER_SS)
    (void)p, (void)k, (void)s, (void)missing, (void)in;
    return false;
#else
#ifdef CONVERTER_DIODE
    bool averaged = !s->switches && s->caught > 0;
#else
    bool averaged = s->averaged;
#endif
    double most = CONVERTER_WAKES / 2 * k->volts, change = s->amps - s->before, size = s->amps < 0 ? -s->amps : s->amps,
           slides = CONVERTER_RESTLESS * (in - s->input);
    bool calm = averaged && s->phase == CONVERTER_RUNS && s->share > 0 && !s->first && !s->limited && !s->blocked &&
                missing < most && missing > -most && change < 0.02 * size + 2e-3 && -change < 0.02 * size + 2e-3 &&
                slides < CONVERTER_WAKES * in && -slides < CONVERTER_WAKES * in &&
                converter_seconds(s->start, nh_now(p)) > k->rise;
    s->before = s->amps;
    s->input = in;
    s->calm = calm ? s->calm + 1 : 0;
    s->restless = s->slept ? 0 : s->restless + (s->restless <= CONVERTER_RESTLESS);
#ifdef CONVERTER_DIODE
    double flows = s->flows;
#else
    double flows = s->amps > 0 ? s->amps : 0;
#endif
    double other = CONVERTER_OTHER * s->rested + 2e-3;
    if (s->restless > CONVERTER_RESTLESS && (flows - s->rested > other || s->rested - flows > other))
        s->sleeps = 0;
    s->slept = s->calm > CONVERTER_CALM_PERIODS && nh_call_when(p, CONVERTER_FB, CONVERTER_WAKES * k->volts) &&
               nh_call_when(p, PIN_VIN, CONVERTER_WAKES * in);
    if (s->slept) {
        double mean = s->sleeps < CONVERTER_SLEEPS_LEAST ? flows : s->rested;
        /* No period comes that could be a little off to the other side. */
        s->drawn = converter_draws(k, s, in, mean, mean);
        nh_tune(p, ELEM_SELF_AMPS, s->drawn);
        s->lay = nh_now(p);
        converter_later(p, s, s->lay + CONVERTER_SLEEPS);
    }
    return s->slept;
#endif
}

/* The middle of the pulse of this period. The gaps push it out of the middle of the period. */
static inline nh_time converter_middle(const converter_numbers *k, const converter_state *s, nh_time begins,
                                       bool pulse) {
    return begins + (nh_time)((0.75 - (pulse ? 0.25 * s->share : 0)) * (double)converter_period(k));
}

static inline void converter_wake(nh_part *p, const converter_numbers *k, converter_state *s) {
    nh_time now = nh_now(p);
#ifdef CONVERTER_DIODE
    if (s->between) {
        s->between = false;
        if (s->phase == CONVERTER_RUNS && s->switches) {
            /* With nothing in the coil SW is where the output is, which tells what divides it for FB. */
            double out = nh_volts(p, PIN_SW), back = nh_volts(p, CONVERTER_FB);
            if (back > 0.01 * k->volts && out >= back && out < nh_volts(p, PIN_VIN) / 2)
                s->ratio = out / back;
            converter_later(p, s, converter_middle(k, s, now / converter_period(k) * converter_period(k), true));
            return;
        }
    }
#endif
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
#ifdef CONVERTER_DIODE
        s->trough = nh_volts(p, CONVERTER_FB);
#endif
        double rest = s->share / k->hertz / 2,
               across = nh_volts(p, PIN_VIN) - converter_across(s, nh_volts(p, CONVERTER_FB));
        s->peak = s->seen + (across > 0 ? across * rest / s->henries : 0);
        s->ended = now + (nh_time)(rest * (double)NH_S);
        converter_next(p, k, s);
        return;
    }
    /* What wakes it comes at any time. A decision in the middle of a period would be followed by the next one sooner
     * than after a period, and what the coil did in between would be taken for the work of a whole one. */
    nh_time period = converter_period(k), early = period / 256;
    if (s->slept && s->phase == CONVERTER_RUNS && (now + early) % period != 0) {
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
    double level = back;
#ifdef CONVERTER_DIODE
    /* The amplifier answers to the mean: what the pulse has brought is there by now, and was not in its middle. */
    if (s->phase == CONVERTER_RUNS && s->switches && s->share > 0)
        level = (back + s->trough) / 2;
#endif
    if (s->phase == CONVERTER_RUNS)
        converter_run(p, k, s, aim - level, in, back);
    if (s->phase == CONVERTER_RUNS) {
        s->back = back;
#ifdef CONVERTER_DIODE
        s->fed = in;
#endif
    }
    converter_tell(p, k, s, back);
    bool pulse = s->phase == CONVERTER_RUNS && s->switches && s->share > 0;
#ifdef CONVERTER_COMP
    if (pulse || (k->swift > 0 && s->phase != CONVERTER_RESTS)) {
#else
    if (pulse) {
#endif
        s->half = true;
        nh_time begins = (now + early) / period * period;
#ifdef CONVERTER_DIODE
        s->between = pulse && s->ratio == 0 && back > 0.01 * k->volts && s->share < 0.3;
        if (s->between)
            converter_later(p, s, begins + period / 2);
        else
#endif
            converter_later(p, s, converter_middle(k, s, begins, pulse));
    } else if (s->phase != CONVERTER_RESTS) {
        if (!converter_sleeps(p, k, s, aim - back, in))
            converter_next(p, k, s);
    } else
        converter_later(p, s, s->since + (nh_time)(k->rest * (double)NH_S));
}

static inline bool converter_asked(nh_part *p) {
#ifdef CONVERTER_ALWAYS
    (void)p;
    return true;
#else
    return nh_level(p, CONVERTER_EN) == CONVERTER_EN_LEVEL;
#endif
}

static inline void converter_power(nh_part *p, const converter_numbers *k, converter_state *s, bool on) {
    if (!on)
        return;
    s->drawn = -1;
    converter_stop(p, k, s);
    if (converter_asked(p))
        converter_begin(p, k, s);
}

static inline void converter_edge(nh_part *p, const converter_numbers *k, converter_state *s, int pin, bool high) {
#ifdef CONVERTER_ALWAYS
    (void)p, (void)k, (void)s, (void)pin, (void)high;
#else
    bool on = high == CONVERTER_EN_LEVEL;
    if (pin != CONVERTER_EN || on == (s->phase != CONVERTER_OFF))
        return;
    if (on)
        converter_begin(p, k, s);
    else
        converter_stop(p, k, s);
#endif
}

#ifdef CONVERTER_SHARES
/* How often a converter that is wanted and has no supply looks whether that has come. */
#define CONVERTER_LOOK (100 * NH_US)

/* Whether something has moved by which one that sleeps has to wake. The other halves of the part are called at times of
 * their own, and each call ends what was asked of the circuit: then it asks again, for what is left. */
static inline bool converter_stirs(nh_part *p, const converter_numbers *k, const converter_state *s) {
    if (!s->slept || s->phase != CONVERTER_RUNS)
        return false;
    double in = nh_volts(p, PIN_VIN) - s->input, back = nh_volts(p, CONVERTER_FB) - s->back,
           left_in = CONVERTER_WAKES * s->input - (in < 0 ? -in : in),
           left = CONVERTER_WAKES * k->volts - (back < 0 ? -back : back);
    return left_in < 0.1 * CONVERTER_WAKES * s->input || left < 0.1 * CONVERTER_WAKES * k->volts ||
           !nh_call_when(p, CONVERTER_FB, left) || !nh_call_when(p, PIN_VIN, left_in);
}

/* Begins and ends with the supply, of which it needs `volts`, and with CONVERTER_EN. True if converter_wake() is due.
 */
static inline bool converter_due(nh_part *p, const converter_numbers *k, converter_state *s, double volts) {
    bool asked = converter_asked(p), runs = asked && nh_volts(p, PIN_VIN) > volts;
    if (runs && s->phase == CONVERTER_OFF) {
        converter_begin(p, k, s);
    } else if (!runs) {
        if (s->phase != CONVERTER_OFF)
            converter_stop(p, k, s);
        s->due = asked ? nh_now(p) + CONVERTER_LOOK : NH_NEVER;
    }
    return runs && (s->due <= nh_now(p) || converter_stirs(p, k, s));
}
#endif

#endif
