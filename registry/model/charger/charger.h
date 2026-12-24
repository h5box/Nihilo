/* A linear charger for one lithium cell: trickle, constant current, constant voltage, end, and again
 * when the cell has lost some. A part that includes this has a regulator `pass` with `run` as its
 * enable, and at PROG a source `prog` behind CHARGER_OHMS; it defines CHARGER_IN and CHARGER_OUT, the
 * pins of the input and of the cell.
 *
 * The part itself holds PROG at a voltage in proportion to the current. The resistance there is
 * found from what the source has to give for that, so it may change at any time.
 *
 * The die is as warm as it would become if everything stayed as it is: heating up takes no time. */
#ifndef CHARGER_H
#define CHARGER_H

#include "nh_model.h"

#define CHARGER_OHMS 1000.0
#define CHARGER_POLL (600 * NH_US) /* the comparators' filter is three of them */
#define CHARGER_FILTER 3
#define CHARGER_LEAST 0.02 /* V, so that PROG can still be measured without a current */

typedef struct charger_kind {
    double volts;                    /* at which the cell is full */
    double again;                    /* below it a new cycle begins */
    double trickle, hysteresis;      /* V */
    double trickle_share, end_share; /* of the current that is set */
    double above, above_off;         /* V that the input has to be above the cell */
    double amp_ohms, prog_volts;     /* the current is the first over the resistance */
    double most_ohms;                /* more is an open pin */
    double least_ohms;               /* less sets more than the part may give */
    double out_ohms;                 /* the voltage falls with the current */
    double theta;                    /* C/W */
    double hot[7][2];                /* share of the current over the temperature of the die, C */
} charger_kind;

enum { CHARGER_OFF, CHARGER_ON, CHARGER_DONE };

typedef struct charger {
    uint8_t mode, count;
    bool trickling, above;
    double source; /* V behind PROG */
    double ohms;   /* there */
    double amps;   /* now, about */
} charger;

/* What is left of the current at this temperature. */
static double charger_share(const charger_kind *k, double celsius) {
    if (celsius <= k->hot[0][0])
        return 1;
    for (int i = 1; i < 7; i++) {
        double from = k->hot[i - 1][0], to = k->hot[i][0];
        if (celsius < to)
            return k->hot[i - 1][1] + (celsius - from) / (to - from) * (k->hot[i][1] - k->hot[i - 1][1]);
    }
    return 0;
}

/* The current at which the warmth and what it leaves of `amps` agree. */
static double charger_warm(const charger_kind *k, double ambient, double drop, double amps) {
    double low = 0, high = amps;
    if (charger_share(k, ambient + k->theta * drop * amps) >= 1)
        return amps;
    for (int i = 0; i < 30; i++) {
        double middle = (low + high) / 2;
        if (charger_share(k, ambient + k->theta * drop * middle) * amps > middle)
            low = middle;
        else
            high = middle;
    }
    return low;
}

static void charger_go(nh_part *p, charger *c, uint8_t mode) {
    c->mode = mode;
    c->count = 0;
    c->trickling = false;
    c->amps = 0;
    nh_tune(p, ELEM_RUN_VOLTS, mode == CHARGER_ON ? 2 : 0);
}

static void charger_power(nh_part *p, charger *c) {
    c->above = false;
    c->source = CHARGER_LEAST;
    c->ohms = 1e9;
    nh_tune(p, ELEM_PROG_VOLTS, c->source);
    charger_go(p, c, CHARGER_OFF);
}

/* Once in every CHARGER_POLL. `allowed` is what else the part asks for. */
static void charger_step(nh_part *p, charger *c, const charger_kind *k, bool allowed) {
    double cell = nh_volts(p, CHARGER_OUT), drop = nh_volts(p, CHARGER_IN) - cell, at = nh_volts(p, PIN_PROG);
    double rest = c->source - at;
    c->ohms = rest > 1e-6 ? CHARGER_OHMS * at / rest : 1e9;
    c->ohms = c->ohms > 1 ? c->ohms : 1; /* PROG on ground */
    if (c->ohms < k->least_ohms)
        nh_fault(p, "%.0f ohm at PROG: below %.0f ohm it sets more than the chip may give", c->ohms, k->least_ohms);
    c->above = drop > (c->above ? k->above_off : k->above);
    bool open = c->ohms > k->most_ohms;
    double set = k->amp_ohms / c->ohms;
    if (!allowed || open || !c->above) {
        if (c->mode != CHARGER_OFF)
            charger_go(p, c, CHARGER_OFF);
    } else if (c->mode == CHARGER_OFF) {
        charger_go(p, c, CHARGER_ON);
    }
    if (c->mode == CHARGER_ON) {
        c->trickling = cell < k->trickle - (c->trickling ? 0 : k->hysteresis);
        double wanted = c->trickling ? set * k->trickle_share : set;
        double limit = charger_warm(k, nh_ambient(p), drop, wanted);
        nh_tune(p, ELEM_PASS_LIMIT, limit);
        double amps = (k->volts - cell) / k->out_ohms;
        c->amps = amps < 0 ? 0 : amps < limit ? amps : limit;
        bool end = !c->trickling && c->amps < limit && c->amps < set * k->end_share;
        c->count = end ? c->count + 1 : 0;
        if (c->count >= CHARGER_FILTER)
            charger_go(p, c, CHARGER_DONE);
    } else if (c->mode == CHARGER_DONE) {
        c->count = cell < k->again ? c->count + 1 : 0;
        if (c->count >= CHARGER_FILTER)
            charger_go(p, c, CHARGER_ON);
    }
    double prog = open ? CHARGER_LEAST : k->prog_volts * c->amps / set * (1 + CHARGER_OHMS / c->ohms);
    c->source = prog > CHARGER_LEAST ? prog : CHARGER_LEAST;
    nh_tune(p, ELEM_PROG_VOLTS, c->source);
}

#endif
