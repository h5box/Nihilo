/* circuit_tables.h - what src/circuit.rs generates for one design, and the
 * element models its solvers are made of. The equations are those of analog.md.
 *
 * Every unknown has a position in one long vector, cluster after cluster: first
 * the free nodes in the order in which they are eliminated, then the currents of
 * the coils, then a copy of every supply node the cluster sees as a fixed
 * voltage. Position 0 is ground and always holds 0. The first clusters are those
 * of the supplies.
 */
#ifndef NH_CIRCUIT_TABLES_H
#define NH_CIRCUIT_TABLES_H

#include "nh_circuit.h"
#include "nh_math.h"

/* ------------------------------------------------------- one implicit step */

/* A straight piece of a characteristic: i = g v + k. */
typedef struct nh_line {
    double g, k;
} nh_line;
/* The same over two voltages: i = g1 v1 + g2 v2 + k. */
typedef struct nh_plane {
    double g1, g2, k;
} nh_plane;

/* Everything a solver works on starts at the first entry of its own cluster. The
 * time derivative at the end of the step is rate (y - x) - back (x - x1), where x
 * and x1 are the values at the last two points. */
typedef struct nh_step {
    double rate, back;     /* 1/s */
    double per_span;       /* 1 / length of the step before, 1/s */
    const double *past;    /* rate x + back (x - x1) */
    const double *siemens; /* from each free node to fixed voltages through pins .. */
    const double *amps;    /* .. and what flows into it from there at 0 V */
    const double *leads;   /* from each free node to each supply through pins, S, row by row */
    const nh_line *ties;   /* paths between two nodes of the cluster */
    const double *card;    /* constants of the elements */
    const double *inner;   /* voltage inside each capacitor at the last point */
    const double *took;    /* charge it took in the step before */
    double *y;             /* in: forecast, out: solution */
    double *inner_next, *took_next;
    double *meters; /* what is measured, at the end of the step */
    /* For each supply how its current grows with its voltage, S: at once, and at the
     * end of the step. */
    double *at_once, *after;
    double *mutual; /* and how much it falls with that of each other one, row by row; or NULL */
    double *
        swing; /* where the nodes were in the last round but one, and in the last, when there is no solution; or NULL */
} nh_step;

/* Newton's rounds, 0 when they did not get anywhere. */
typedef int nh_solver(const nh_step *s);

#define NH_ROUNDS (13 * NH_PATIENCE) /* the last goes all its way: it tells what does not settle */
/* Every so many rounds one goes half its way: two points on both sides of a bend could send it to
 * each other for ever. Few steps take that long. */
#define NH_PATIENCE 6
/* After so many it is the other way round: all go half their way but every NH_PATIENCE-th, which says whether that was
 * all. What goes round in a circle of NH_PATIENCE rounds, the half one among them, would do so for ever: a regulator at
 * its limit that wakes up in front of a transistor did in a quarter of all cases (registry/isolator/adum1201). Not
 * sooner: a junction that starts with too much voltage loses 25.7 mV of it with each round, from 0.6 V that takes 23,
 * and more with the halves (registry/battery/bq76952/test, registry/battery/bq76920/test). */
#define NH_ENDLESS 40
/* Solved when no node moves by more than this, V. */
#define NH_STILL 10e-6
/* The curvature of a junction is 1/(2 n Vt), so after a move below 400 uV the next
 * one stays below NH_STILL and need not be computed. */
#define NH_NEAR 400e-6
/* No solution has more volts and amperes than this in all. */
#define NH_ABSURD 1e12

/* One try of the next step of a cluster that goes its own way. */
typedef struct nh_stride {
    nh_step step;                 /* but for `past`, `siemens` and `amps`, */
    const double *farads, *leak;  /* which these make: what each node has against ground, */
    const double *siemens, *amps; /* and what its pins do, as in nh_step */
    const double *x, *x1, *x2;    /* values at the last three points */
    double w1, w2;                /* weights of the two before the last in the forecast */
    double *guess;                /* the forecast */
    double part;                  /* of what the solution is off from it that is the error of the step */
    const double *ohms;           /* of each coil */
    const double *volts;          /* what is tolerated of each unknown, V, */
    double share;                 /* and as a share of the value */
} nh_stride;

/* Solves it, and returns the error as a share of what is tolerated, or NAN if there is no
 * solution. */
typedef double nh_strider(nh_stride *r);

static inline double nh_miss(double y, double guess, double ohms, double volts, double share) {
    return ohms * fabs(y - guess) / (volts + share * ohms * fabs(y));
}

/* The loops of a step are short, so that much of the work would be in the counting. Therefore
 * the generated tables have this function once for each kind of cluster, with the numbers filled
 * in and rows of the right length. */
static inline __attribute__((always_inline)) double
nh_go_on(nh_stride *r, nh_solver *solve, double *past, double *siemens, double *amps, int nodes, int coils, int rails) {
    const double *x = r->x, *x1 = r->x1, *x2 = r->x2;
    double *y = r->step.y, *guess = r->guess, rate = r->step.rate, back = r->step.back, sum = 0, worst = 0;
    for (int i = 0; i < nodes + coils; i++)
        y[i] = guess[i] = x[i] + r->w1 * (x1[i] - x[i]) + r->w2 * (x2[i] - x[i]);
    for (int i = 0; i < nodes + coils + rails; i++)
        past[i] = rate * x[i] + back * (x[i] - x1[i]);
    for (int i = 0; i < nodes; i++) {
        siemens[i] = r->leak[i] + rate * r->farads[i] + r->siemens[i];
        amps[i] = r->farads[i] * past[i] + r->amps[i];
    }
    r->step.past = past;
    r->step.siemens = siemens;
    r->step.amps = amps;
    if (!solve(&r->step))
        return NAN;
    for (int i = 0; i < nodes + coils; i++) {
        double off = nh_miss(y[i], guess[i], i < nodes ? 1 : r->ohms[i - nodes], r->volts[i], r->share);
        worst = off > worst ? off : worst;
        sum += fabs(y[i]);
    }
    return sum < NH_ABSURD ? worst * r->part : NAN;
}

/* ----------------------------------------------------------- element models */

/* Constants of the elements, prepared from parameters and temperature. */
typedef struct nh_junction {
    double is;       /* A */
    double per_volt; /* 1 / (n Vt) */
    double per_rs;   /* 1 / rs */
    double scale;    /* n Vt / rs */
    double shift;    /* ln(is / scale) + is / scale */
} nh_junction;
typedef struct nh_diode {
    nh_junction forward;
    double cj;
    double bv, per_rbv; /* bv is huge without a breakdown */
    double least, most; /* V between which it blocks */
} nh_diode;
typedef struct nh_fet {
    double vto, kp, lambda, rds;
    double cgs, cgd, cds;
    nh_junction body;
} nh_fet;
typedef struct nh_bjt {
    double is, bf, br, per_vaf, rb;
    double cbe, cbc;
} nh_bjt;
typedef struct nh_ldo {
    double volts, line;
    double per_out, per_drop; /* 1 / out_ohms, 1 / dropout_ohms */
    double dropout_volts;
    double limit, shorted, per_volts; /* per_volts is 0 without foldback */
    double iq;
    double per_waking; /* 1 / V from half of NH_IQ_VOLTS to where it can give all */
    double ramp;       /* 0..1, set for every step; below 0: off, see nh_regulator_zone() */
} nh_ldo;
typedef struct nh_store {
    double farads, per_half, esr; /* per_half is 0 for a constant capacitance */
    double floor;                 /* share of `farads` that is left at any voltage */
} nh_store;
typedef struct nh_coil {
    double henries, dcr;
} nh_coil;
typedef struct nh_supply {
    double volts, siemens;
} nh_supply;
typedef struct nh_sink {
    double amps, per_volt;
} nh_sink;
typedef struct nh_leg {
    double even;            /* 1: the mean over a period, 0: what is closed at the moment */
    double high, low, dead; /* shares of a period: closed, closed, neither */
    double ohms;            /* the mean of the resistances */
    double rest;            /* share of the voltage at which the middle floats without a current */
    double swing;           /* half of the ripple for each volt between high and low, A */
    double slip;            /* by how much the current changes while neither is closed, the same */
    double per_high, per_low;
    nh_junction body_high, body_low;
} nh_leg;
/* Two transistors that a bridge stands for, whose own diodes and channels are beside it. First the
 * upper one, then the lower one. A gate takes `begins` until its transistor starts to conduct and
 * `ends` until it stops; the root of the current times `slow` is the charge between that
 * and the voltage at which it carries the current. */
typedef struct nh_duo {
    double even;       /* 0: their gates say what they do */
    double high;       /* share of a period in which the upper gate is driven */
    double hertz, gap; /* s that neither is, at each edge */
    double ohms[2], shunt;
    double swing;                         /* half of the ripple for each volt, A */
    double plate;                         /* F that follow the middle */
    double begins[2], ends[2], slow[2];   /* s, s, C / A^0.5 */
    double miller[2], gives[2], takes[2]; /* F; A into the gate and out of it while the middle moves */
    nh_junction body[2];
} nh_duo;
typedef struct nh_cell {
    double volts[6]; /* empty to full */
    double charge, coulombs;
    double ohms, r1, c1;
    double both; /* 0: it takes no current */
} nh_cell;
typedef struct nh_amp {
    double fast, leak;                /* rad/s: of the bandwidth at gain 1, and of the pole */
    double slew, vos, sinks, sources; /* currents of the inputs into it and out of it */
    double per_ohm, low, high, amps, iq;
    double half; /* share of its supply at which it rests, where nothing refers it */
} nh_amp;
typedef struct nh_rotor {
    double henries, ohms;
    double volts; /* that turning induces, set for every step */
} nh_rotor;
typedef struct nh_star {
    double henries, ohms;
    double volts[3];
} nh_star;

#define NH_VT 25.69e-3
#define NH_BREAKDOWN 50e-3
#define NH_CHANNEL 39e-3
/* From here on a regulator works and draws its own current. */
#define NH_IQ_VOLTS 1.0

/* i = is (exp((v - rs i) / (n Vt)) - 1) */
static inline nh_line nh_forward(const nh_junction *d, double v) {
    double z = d->shift + v * d->per_volt;
    /* A small junction with next to no resistance is there at 0 V already: cut off there, its current would jump by all
     * of `is`, and a pin that hangs on nothing but a clamp would find no rest. */
    if (z < -40 && v * d->per_volt < -20)
        return (nh_line){0, -d->is};
    double w = nh_omega(z), g = w / (1 + w) * d->per_rs;
    return (nh_line){g, w * d->scale - d->is - g * v};
}

/* Without the junction capacitance. */
static inline nh_line nh_conduct(const nh_diode *d, double v) {
    nh_line l = nh_forward(&d->forward, v);
    double u = (-v - d->bv) / NH_BREAKDOWN;
    if (u > -40) {
        double slope, i = -NH_BREAKDOWN * d->per_rbv * nh_softplus(u, &slope), g = d->per_rbv * slope;
        l.g += g;
        l.k += i - g * v;
    }
    return l;
}

/* Current from drain to source of an n-channel transistor over vgs and vds.
 * `side` is where it saturated the last time: Newton's method would jump back and
 * forth between the two flat ends for ever, so between them it looks at the steep
 * middle first. */
static inline nh_plane nh_channel(const nh_fet *m, double vgs, double vds, int *side) {
    if (*side * vds < 0) {
        vgs -= vds;
        vds = 0;
    }
    bool swapped = vds < 0;
    double g = vgs, d = vds;
    if (swapped) {
        g = vgs - vds;
        d = -vds;
    }
    *side = 0;
    double u = (g - m->vto) / (2 * NH_CHANNEL);
    if (u < -17)
        return (nh_plane){0, 0, 0};
    double slope, vov = 2 * NH_CHANNEL * nh_softplus(u, &slope), up = 1 + m->lambda * d;
    double s, s_vov, s_d; /* conductance of the channel and its derivatives */
    if (d < vov) {
        s = m->kp * (vov - d / 2) * up;
        s_vov = m->kp * up;
        s_d = m->kp * (m->lambda * (vov - d / 2) - up / 2);
    } else {
        double half = m->kp / 2 * vov, per = 1 / d;
        s = half * vov * up * per;
        s_vov = 2 * half * up * per;
        s_d = -half * vov * per * per;
        *side = swapped ? -1 : 1;
    }
    double share = 1 / (1 + m->rds * s), by_s = d * share * share;
    double i = s * d * share, gm = by_s * s_vov * slope, gds = s * share + by_s * s_d;
    double k = i - gm * g - gds * d;
    if (swapped)
        return (nh_plane){-gm, gm + gds, -k};
    return (nh_plane){gm, gds, k};
}

/* Output current of a regulator over vin and vout. Its straight pieces are joined
 * without rounding. */
enum { NH_REG_OFF, NH_REG_ON, NH_REG_DROPOUT, NH_REG_LIMIT, NH_REG_FOLDED, NH_REG_SHORTED, NH_REG_FAINT };
static inline int nh_regulator_zone(const nh_ldo *l, double vin, double vout) {
    /* The small form says so of one that is off: by what a long step is off its output lies 0.1 uV below 0 V, and to
     * hold it there would take microamperes. */
    if (l->ramp < 0)
        return NH_REG_OFF;
    double i = (l->ramp * (l->volts + l->line * (vin - l->volts)) - vout) * l->per_out;
    int zone = NH_REG_ON;
    double drop = (vin - l->dropout_volts - vout) * l->per_drop;
    if (drop < i) {
        i = drop;
        zone = NH_REG_DROPOUT;
    }
    double share = vout * l->per_volts; /* of the way from `shorted` to `limit` */
    if (l->per_volts == 0 || share > 1) {
        if (l->limit < i) {
            i = l->limit;
            zone = NH_REG_LIMIT;
        }
    } else if (share < 0) {
        if (l->shorted < i) {
            i = l->shorted;
            zone = NH_REG_SHORTED;
        }
    } else if (l->shorted + (l->limit - l->shorted) * share < i) {
        i = l->shorted + (l->limit - l->shorted) * share;
        zone = NH_REG_FOLDED;
    }
    /* Whatever its enable pin says: no chip that lives on its input conducts with so little, see nh_fade(). One that
     * draws nothing there has a supply of its own. */
    double faint = l->limit * (vin - NH_IQ_VOLTS / 2) * l->per_waking;
    if (l->iq > 0 && faint < i) {
        i = faint;
        zone = NH_REG_FAINT;
    }
    return i > 0 ? zone : NH_REG_OFF;
}
/* A piece and a point on it, from one round to the next. */
typedef struct nh_footing {
    int zone; /* -1 before the first round */
    double vin, vout;
} nh_footing;
static inline nh_plane nh_regulate(const nh_ldo *l, double vin, double vout, nh_footing *at) {
    int z = nh_regulator_zone(l, vin, vout);
    if (at->zone >= 0 && z != at->zone) {
        /* Newton would jump to and fro over a short piece for ever, so it goes on
         * with the first one that is found on the way. Where nothing else takes the current
         * the way leads over 1e10 V, and the piece is some millivolts long. */
        double from = 0, to = 1, in = at->vin, out = at->vout;
        bool passes = false;
        for (int i = 0; i < 60; i++) {
            double half = (from + to) / 2, vin_half = in + half * (vin - in), vout_half = out + half * (vout - out);
            int between = nh_regulator_zone(l, vin_half, vout_half);
            if (between == at->zone) {
                from = half;
            } else {
                passes |= between != z;
                z = between;
                to = half;
            }
        }
        /* A longer way would lead over this piece, too, and end behind it. */
        if (passes) {
            vin = in + to * (vin - in);
            vout = out + to * (vout - out);
        }
    }
    *at = (nh_footing){z, vin, vout};
    switch (z) {
    case NH_REG_ON:
        return (nh_plane){l->ramp * l->line * l->per_out, -l->per_out, l->ramp * l->volts * (1 - l->line) * l->per_out};
    case NH_REG_DROPOUT:
        return (nh_plane){l->per_drop, -l->per_drop, -l->dropout_volts * l->per_drop};
    case NH_REG_LIMIT:
        return (nh_plane){0, 0, l->limit};
    case NH_REG_FOLDED:
        return (nh_plane){0, (l->limit - l->shorted) * l->per_volts, l->shorted};
    case NH_REG_SHORTED:
        return (nh_plane){0, 0, l->shorted};
    case NH_REG_FAINT:
        return (nh_plane){l->limit * l->per_waking, 0, -l->limit * l->per_waking * NH_IQ_VOLTS / 2};
    default:
        return (nh_plane){0, 0, 0};
    }
}

/* A switch that lets no more than `limit` through in either direction: a resistor, and beyond that
 * a straight line that does not rise. While an arc burns between its contacts, `arc` is the voltage of
 * that, and beyond it in either direction the line is steep: the voltage hardly depends on the current. */
typedef struct nh_throttle {
    double siemens, limit, arc;
    double since; /* s of the run when the contacts parted */
} nh_throttle;
#define NH_ARC_SIEMENS 20
enum { NH_FRESH = 2 }; /* no piece yet: these are -1, 0 and 1 */
static inline int nh_throttle_zone(const nh_throttle *e, double v) {
    if (e->arc > 0)
        return v > e->arc ? 1 : v < -e->arc ? -1 : 0;
    double i = e->siemens * v;
    return i > e->limit ? 1 : i < -e->limit ? -1 : 0;
}
static inline nh_line nh_throttled(const nh_throttle *e, double v, int *at) {
    int z = nh_throttle_zone(e, v);
    /* From one end to the other the way leads over the resistor. */
    if (*at != NH_FRESH && *at * z < 0)
        z = 0;
    *at = z;
    if (z && e->arc > 0)
        return (nh_line){NH_ARC_SIEMENS, z * e->arc * (e->siemens - NH_ARC_SIEMENS)};
    return z ? (nh_line){0, z * e->limit} : (nh_line){e->siemens, 0};
}

/* Currents through the two switches of a bridge into its middle, over the voltages of `high` and
 * of the middle above `low`. */
typedef struct nh_twin {
    nh_plane high, low;
} nh_twin;
/* What a round goes out from: at first a guess of the current out of the middle, then the
 * plane of the round before. A coil lets the current change little and the voltage much. */
typedef struct nh_tread {
    double amps;
    nh_plane mean;
    int zone; /* -1 before the first round */
    bool cut; /* this round went less far than the plane before it says */
    /* Rounds so far, and the last currents below and above the one that is looked for. */
    int rounds;
    double below, above;
} nh_tread;
static inline double nh_trod(const nh_tread *at, double high, double middle) {
    return at->zone < 0 ? at->amps : at->mean.g1 * high + at->mean.g2 * middle + at->mean.k;
}

/* Where the middle is while both switches are open and `amps` flow out of it: above `low` by
 * the share `at` of the voltage of `high`, and `more` volts. With much of it the lower diode
 * conducts, with much into it the upper one. In between the coil brings it to zero before the next
 * switch closes, and then the middle is where the coil has no voltage. */
typedef struct nh_gap {
    double at, more; /* and how both change, 1/A and ohms: */
    double steep, rises;
    int zone;
} nh_gap;
static inline double nh_rise(const nh_junction *d, double i) {
    return nh_log(1 + i / d->is) / d->per_volt + i / d->per_rs;
}
static inline nh_gap nh_open(const nh_leg *l, double high, double amps) {
    bool out = amps > 0;
    double i = fabs(amps), wide = high > 0 ? high * l->slip * (out ? l->rest : 1 - l->rest) : 0, sign = out ? -1 : 1;
    const nh_junction *d = out ? &l->body_low : &l->body_high;
    if (i >= wide)
        return (nh_gap){.at = !out,
                        .more = sign * nh_rise(d, i),
                        .rises = -(1 / (d->per_volt * (d->is + i)) + 1 / d->per_rs),
                        .zone = out ? 3 : 0};
    double way = i / wide, volts = nh_rise(d, wide);
    return (nh_gap){.at = l->rest + way * (!out - l->rest),
                    .more = sign * way * volts,
                    .steep = -fabs(!out - l->rest) / wide,
                    .rises = -volts / wide,
                    .zone = out ? 2 : 1};
}

/* Both switches are open twice in a period: at the lowest and at the highest point of the
 * ripple. The current out of `high` is what makes the energies agree. */
static inline int nh_leg_zone(const nh_leg *l, double high, double middle, const nh_tread *at) {
    if (l->even == 0 || l->dead == 0)
        return 0;
    double amps = nh_trod(at, high, middle), half = high > 0 ? high * l->swing : 0;
    return 4 * nh_open(l, high, amps - half).zone + nh_open(l, high, amps + half).zone;
}
/* A round goes no further than to the next bend of the curve. Otherwise two rounds could throw
 * each other from one side of a steep piece to the other for ever. */
static inline double nh_next_tread(const nh_leg *l, double high, double half, double from, double to) {
    double wide = high > 0 ? high * l->slip : 0, way = to > from ? 1 : -1, least = way * (to - from);
    for (int edge = 0; edge < 2; edge++) {
        double at = edge ? -half : half;
        const double bends[] = {at - wide * (1 - l->rest), at, at + wide * l->rest};
        for (int i = 0; i < 3; i++) {
            /* A little behind it, so that it is not met again. */
            double far = way * (bends[i] - from) + 1e-9;
            if (far > 1e-9 && far < least)
                least = far;
        }
    }
    return from + way * least;
}

static inline nh_twin nh_share(const nh_leg *l, double high, double middle, nh_tread *at) {
    double goal = nh_trod(at, high, middle), half = high > 0 ? high * l->swing : 0, amps = goal;
    if (l->dead > 0 && at->zone >= 0)
        amps = nh_next_tread(l, high, half, at->amps, goal);
    double share = l->high, bends = 0, volts = 0, slope = l->ohms, lost = l->ohms * half * half / 3;
    int zone = 0;
    if (l->dead > 0) {
        nh_gap a = nh_open(l, high, amps - half), b = nh_open(l, high, amps + half);
        double each = l->dead / 2;
        share += each * (a.at + b.at);
        bends = each * (a.steep + b.steep);
        volts = each * (a.more + b.more);
        slope -= high * bends + each * (a.rises + b.rises);
        lost += each * half * (a.more - b.more);
        zone = 4 * a.zone + b.zone;
    }
    double g = 1 / slope;
    nh_plane i = {g * share, -g, amps + g * (volts - l->ohms * amps)};
    double grows = share + bends * amps, from = -bends * amps * amps, more = high > NH_NEAR ? lost / high : 0;
    *at = (nh_tread){.amps = amps, .mean = i, .zone = zone, .cut = amps != goal};
    return (nh_twin){.high = {grows * i.g1, grows * i.g2, grows * i.k + from + more},
                     .low = {(1 - grows) * i.g1, (1 - grows) * i.g2, (1 - grows) * i.k - from - more}};
}

static inline nh_twin nh_switch(const nh_leg *l, double high, double middle, nh_tread *at) {
    nh_twin t;
    if (l->even != 0)
        t = nh_share(l, high, middle, at);
    else
        t = (nh_twin){{l->per_high, -l->per_high, 0}, {0, -l->per_low, 0}};
    nh_line up = nh_forward(&l->body_high, middle - high), down = nh_forward(&l->body_low, -middle);
    t.high.g1 += up.g;
    t.high.g2 -= up.g;
    t.high.k -= up.k;
    t.low.g2 -= down.g;
    t.low.k += down.k;
    return t;
}

/* One of the two edges in a period of such a pair: `side` closes after the other one has opened. */
typedef struct nh_edge {
    double moves;         /* s from when the gate of `side` is driven until the middle has moved */
    double closes, opens; /* J in `side` and in the other one */
    double diode, charge; /* s for which one conducts, and what it carries then, C */
} nh_edge;
/* `amps` flow the way in which `side` conducts. Then the diode of the other one conducts until
 * `side` has taken over the current under the whole voltage. That grows with the square of the
 * voltage of the gate, so a third of the time counts; while the voltage falls, half of it. What is
 * stored between the terminals of both ends as heat. With a current the other way the coil moves
 * the middle by itself as soon as the other one lets it, if it has the time.
 *
 * At 0 A both ways give the same. The root and the share of the diode start there in a straight line
 * instead of upright, which below some 10 mA changes the middle by less than a millivolt: Newton's
 * method goes to and fro around a point where a curve is upright. */
static inline nh_edge nh_hand_over(const nh_duo *l, double high, double amps, int side) {
    nh_edge e = {0};
    int other = 1 - side;
    double size = fabs(amps), root = size / sqrt(size + 0.01);
    double falls = l->miller[side] * high / l->gives[side], also = l->plate * l->gives[side] / l->miller[side];
    if (amps > 0) {
        /* To move the terminals as well it has to carry more than the coil. */
        double takes = l->slow[side] * root / l->gives[side];
        double more = l->slow[side] * (sqrt(size + also) - root) / l->gives[side];
        double open = l->gap + l->begins[side] + takes - l->ends[other];
        e.moves = l->begins[side] + takes + falls / 2 + more;
        /* First the terminals have to follow by about 1 V. */
        e.diode = open > 0 ? open * size / (size + l->plate / open) : 0;
        e.charge = size * (e.diode > takes / 3 ? e.diode - takes / 3 : 0);
        e.closes = high * size * (takes / 3 + falls / 2 + more) + l->plate * high * high / 2;
        return e;
    }
    double fades = l->slow[other] * root / l->takes[other], rises = l->miller[other] * high / l->takes[other];
    double from = l->ends[other] - fades, room = l->gap + l->begins[side] - from, charge = l->plate * high;
    double carried = size * rises - charge; /* by the channel, beside what the terminals take */
    double time = carried > 0 ? rises : size > 0 ? charge / size : 1e30;
    e.opens = high * (size * fades / 3 + (carried > 0 ? carried / 2 : 0));
    if (time < room) {
        e.moves = from + time / 2 - l->gap;
        e.diode = room - time;
    } else {
        /* The rest of the way it goes with the gate. */
        double left = 1 - room / time;
        e.moves = from + room * (1 + left) / 2 - l->gap;
        e.moves += left * (falls * left / 2 + l->slow[side] * sqrt(also * left) / l->gives[side]);
        e.closes = l->plate * high * left * high * left / 2;
    }
    e.charge = size * e.diode;
    return e;
}

/* The mean over a period with `amps` out of the middle. */
typedef struct nh_mean {
    double share;            /* of `high` at the middle */
    double middle;           /* V above `low` */
    double lost;             /* W more than the mean current through the mean of the resistances takes */
    double high, low, shunt; /* W in each */
    /* The most that flows in each, from drain to source, and the most volts across it beyond the
     * mean voltage. */
    double high_amps, low_amps, high_volts, low_volts;
    double high_idle, low_idle; /* A less on the average than the most */
} nh_mean;
static inline nh_mean nh_weigh(const nh_duo *l, double high, double amps) {
    double half = high > 0 ? high * l->swing : 0, square = amps * amps + half * half / 3;
    nh_mean m = {.share = l->high};
    double volts = 0, extra[2] = {0, 0};
    if (l->hertz > 0 && high > 0) {
        /* The lowest current flows when the upper one closes, the highest when it opens. */
        double at[2] = {amps - half, -amps - half};
        nh_edge e[2] = {nh_hand_over(l, high, at[0], 0), nh_hand_over(l, high, at[1], 1)};
        m.share += l->hertz * (l->gap + e[1].moves - e[0].moves);
        for (int side = 0; side < 2; side++) {
            /* Of the transistor whose diode conducts at this edge. */
            int of = at[side] > 0 ? 1 - side : side;
            double i = fabs(at[side]), above = nh_rise(&l->body[of], i) - l->ohms[of] * i;
            extra[side] += l->hertz * e[side].closes;
            extra[1 - side] += l->hertz * e[side].opens;
            extra[of] += l->hertz * e[side].charge * above;
            volts += l->hertz * e[side].diode * (of ? -above : above);
        }
    }
    m.share = m.share < 0 ? 0 : m.share > 1 ? 1 : m.share;
    double between = l->shunt * m.share * (1 - m.share);
    double ohms = m.share * l->ohms[0] + (1 - m.share) * l->ohms[1] + between;
    m.middle = m.share * high - ohms * amps + volts;
    m.high = m.share * l->ohms[0] * square + extra[0];
    m.low = (1 - m.share) * l->ohms[1] * square + extra[1];
    /* What the mean current through that resistor does not show. */
    m.shunt = between * amps * amps + (1 - m.share) * l->shunt * half * half / 3;
    m.lost = m.high + m.low + m.shunt - ohms * amps * amps + volts * amps;
    double most = amps < 0 ? amps - half : amps + half;
    /* The magnitude of a triangle, which may have parts on both sides of zero. */
    double flows = fabs(amps) >= half ? fabs(amps) : (amps * amps + half * half) / (2 * half);
    if (m.share > 0) {
        m.high_amps = most;
        m.high_idle = fabs(most) - m.share * flows;
        m.low_volts = high - m.middle;
    }
    if (m.share < 1) {
        m.low_amps = -most;
        m.low_idle = fabs(most) - (1 - m.share) * flows;
        m.high_volts = m.middle;
    }
    return m;
}

/* Steepest is the mean where the current is zero at one of the edges, and least steep in the
 * middle between them. A round goes no further than there, see nh_next_tread(). */
static inline double nh_next_bend(double from, double to, double half) {
    const double bends[] = {-half, 0, half};
    double way = to > from ? 1 : -1, least = way * (to - from);
    for (int i = 0; i < 3; i++) {
        double far = way * (bends[i] - from) + 1e-9;
        if (far > 1e-9 && far < least)
            least = far;
    }
    return from + way * least;
}

/* On both sides of a bend the tangents can lead to the other side for ever, as each says nothing of the bend. After
 * NH_PATIENCE rounds the current lies between the last ones from which the way led up and down, and one that would
 * leave them goes to their middle. Where that has shut and the way still leads out, the voltages have moved meanwhile.
 */
static inline double nh_between(nh_tread *at, double goal, double amps) {
    double near = 1e-6 * (1 + fabs(amps));
    if (++at->rounds <= NH_PATIENCE)
        return amps;
    if (goal > at->amps)
        at->below = at->amps;
    else
        at->above = at->amps;
    if (at->above - at->below < near) {
        at->below = -INFINITY;
        at->above = INFINITY;
    }
    bool shut = at->below > -INFINITY && at->above < INFINITY;
    return shut && (amps <= at->below || amps >= at->above) ? (at->below + at->above) / 2 : amps;
}

/* When the middle is so low in a period that the diode of a floating supply on it conducts, and by how much it lies
 * below `low` then: while the lower one conducts, and while its diode has the current because neither does. Where
 * nobody takes a mean that is always, and the middle shows it itself. */
typedef struct nh_refill {
    double low, dead;     /* shares of a period */
    double drop, forward; /* V */
} nh_refill;
static inline nh_refill nh_refills(const nh_duo *l, double high, double amps) {
    if (l->even == 0)
        return (nh_refill){.low = 1};
    nh_refill r = {.drop = l->ohms[1] * amps};
    double half = high > 0 ? high * l->swing : 0, share = l->high;
    if (l->hertz > 0 && high > 0) {
        double at[2] = {amps - half, -amps - half};
        nh_edge e[2] = {nh_hand_over(l, high, at[0], 0), nh_hand_over(l, high, at[1], 1)};
        share += l->hertz * (l->gap + e[1].moves - e[0].moves);
        for (int side = 0; side < 2; side++)
            if ((at[side] > 0) == (side == 0)) {
                r.dead += l->hertz * e[side].diode;
                r.forward = nh_rise(&l->body[1], fabs(at[side]));
            }
    }
    r.low = 1 - share - r.dead > 0 ? 1 - share - r.dead : 0;
    return r;
}
/* What that diode carries on the mean, over the voltage that it would see with the middle at `low`. */
static inline nh_line nh_filled(const nh_diode *d, const nh_refill *r, double v) {
    nh_line low = nh_conduct(d, v + r->drop), dead = {0, 0};
    if (r->dead > 0)
        dead = nh_conduct(d, v + r->forward);
    return (nh_line){r->low * low.g + r->dead * dead.g,
                     r->low * (low.k + low.g * r->drop) + r->dead * (dead.k + dead.g * r->forward)};
}

/* and what turns into heat in it, W. */
static inline double nh_filling(const nh_diode *d, const nh_refill *r, double v) {
    double low = v + r->drop, dead = v + r->forward, watts = 0;
    nh_line l = nh_conduct(d, low), f = nh_conduct(d, dead);
    watts += r->low * low * (l.g * low + l.k);
    return r->dead > 0 ? watts + r->dead * dead * (f.g * dead + f.k) : watts;
}

static inline nh_twin nh_pair(const nh_duo *l, double high, double middle, nh_tread *at) {
    if (l->even == 0)
        return (nh_twin){{0, 0, 0}, {0, 0, 0}};
    double goal = nh_trod(at, high, middle), half = high > 0 ? high * l->swing : 0, amps = goal;
    if (at->zone >= 0)
        amps = nh_between(at, goal, nh_next_bend(at->amps, goal, half));
    else
        at->below = -INFINITY, at->above = INFINITY;
    double wide = 1e-3 * (1 + fabs(amps));
    nh_mean m = nh_weigh(l, high, amps);
    /* So close to the last round the slope is still the same. */
    double g = at->zone == 0 && fabs(amps - at->amps) < wide
                   ? -at->mean.g2
                   : wide / (m.middle - nh_weigh(l, high, amps + wide).middle);
    double lost = high > NH_NEAR ? m.lost / high : 0;
    nh_plane i = {g * m.share, -g, amps + g * (m.middle - m.share * high)};
    *at = (nh_tread){amps, i, 0, amps != goal, at->rounds, at->below, at->above};
    return (nh_twin){.high = {m.share * i.g1, m.share * i.g2, m.share * i.k + lost},
                     .low = {(1 - m.share) * i.g1, (1 - m.share) * i.g2, (1 - m.share) * i.k - lost}};
}

/* Share of its current that a load draws at v: all of it from 1 / per_volt on, nothing up to
 * half of that. No chip conducts at the 0.2 V of a meter. */
static inline double nh_awake(double per_volt, double v) {
    return 2 * v * per_volt - 1;
}

/* amps clamp(nh_awake(per_volt, v), 0, 1) */
enum { NH_SINK_NONE, NH_SINK_SLOPE, NH_SINK_FULL };
static inline int nh_sink_zone(double per_volt, double v) {
    double share = nh_awake(per_volt, v);
    return share <= 0 ? NH_SINK_NONE : share < 1 ? NH_SINK_SLOPE : NH_SINK_FULL;
}
static inline nh_line nh_fade(double amps, double per_volt, double v, int *zone) {
    int z = nh_sink_zone(per_volt, v);
    if (*zone >= 0 && z + *zone == NH_SINK_FULL && z != *zone)
        z = NH_SINK_SLOPE;
    *zone = z;
    return z == NH_SINK_SLOPE ? (nh_line){2 * amps * per_volt, -amps} : (nh_line){0, z == NH_SINK_FULL ? amps : 0};
}

/* Collector and base current of an npn transistor over vbe and vce, after Ebers and Moll. Both
 * junctions share the inner base, so together they are one exponential of its voltage, and the
 * resistance before it leads to the omega function as in a diode. */
typedef struct nh_two {
    nh_plane c, b;
} nh_two;
static inline nh_two nh_transport(const nh_bjt *q, double vb, double vc) {
    double least = vc < 0 ? vc : 0, per = 1 / NH_VT;
    double fe = q->is / q->bf * nh_exp(least * per), fc = q->is / q->br * nh_exp((least - vc) * per);
    double all = fe + fc, idle = q->is / q->bf + q->is / q->br;
    fe /= all;
    fc /= all;
    /* w: base current without the constant part of the junctions; it and its slope */
    double w = nh_omega(nh_log(all * q->rb * per) + (vb - least + q->rb * idle) * per) * NH_VT / q->rb;
    double g = w / (NH_VT + q->rb * w), shifts = fe * fc * w * per;
    double u = vb - q->rb * (w - idle);
    double f = q->bf * fe * w, r = q->br * fc * w;
    double f_b = q->bf * fe * g, r_b = q->br * fc * g;
    double f_c = q->bf * (shifts - fe * fc * g), r_c = -q->br * (shifts + fc * fc * g);
    double early = 1 - (u - vc) * q->per_vaf;
    double early_b = -(1 - q->rb * g) * q->per_vaf, early_c = (1 - q->rb * fc * g) * q->per_vaf;
    double ic = (f - r) * early - (r - q->is) / q->br, ib = w - idle;
    double c_b = (f_b - r_b) * early + (f - r) * early_b - r_b / q->br;
    double c_c = (f_c - r_c) * early + (f - r) * early_c - r_c / q->br;
    return (nh_two){.c = {c_b, c_c, ic - c_b * vb - c_c * vc}, .b = {g, -fc * g, ib - g * vb + fc * g * vc}};
}

/* Without load a battery has k - g used volts after `used` coulombs, around there. One that is
 * more than empty loses the rest within a hundredth of what it held. */
static inline nh_line nh_hold(const nh_cell *b, double used) {
    double share = b->charge - used / b->coulombs;
    if (share < 0)
        return (nh_line){100 * b->volts[0] / b->coulombs, b->volts[0] * (1 + 100 * b->charge)};
    int i = share < 0.8 ? (int)(share * 5) : 4;
    double slope = (b->volts[i + 1] - b->volts[i]) * 5;
    return (nh_line){slope / b->coulombs, b->volts[i] + slope * (b->charge - i * 0.2)};
}
static inline int nh_blocks(const nh_cell *b, nh_line l, double v) {
    return b->both == 0 && l.g * v + l.k > 0;
}

/* A sum over the voltages of an amplifier: between its inputs, of its supply, its output and its
 * reference, the last three above vee. */
typedef struct nh_sum {
    double g[4], k;
} nh_sum;
static inline double nh_total(const nh_sum *s, const double v[4]) {
    return s->g[0] * v[0] + s->g[1] * v[1] + s->g[2] * v[2] + s->g[3] * v[3] + s->k;
}
typedef struct nh_push {
    nh_sum inner;    /* what it wants to put out */
    nh_sum up, down; /* currents from vcc and from vee into the output */
    int zone;
} nh_push;
typedef struct nh_stand {
    int zone; /* -1 before the first round */
    double v[4];
} nh_stand;

/* A step of an amplifier: `rate` y - `past` is how fast the inner voltage changes. */
static inline nh_push nh_amplify(const nh_amp *a, double rate, double past, const double v[4]) {
    double whole = 1 / (rate + a->leak);
    nh_push p = {
        .inner = {{a->fast * whole, a->half * a->leak * whole, 0, a->leak * whole}, (past + a->fast * a->vos) * whole}};
    double x = nh_total(&p.inner, v), moves = rate * x - past, most = v[1] - a->high;
    if (fabs(moves) > a->slew) {
        x = (past + (moves > 0 ? a->slew : -a->slew)) / rate;
        p.inner = (nh_sum){{0}, x};
        p.zone = moves > 0 ? 1 : 2;
    }
    if (x < a->low || most < a->low) {
        x = a->low;
        p.inner = (nh_sum){{0}, x};
        p.zone = 3;
    } else if (x > most) {
        x = most;
        p.inner = (nh_sum){{0, 1, 0, 0}, -a->high};
        p.zone = 4;
    }
    nh_sum i = p.inner;
    double amps = (x - v[2]) * a->per_ohm;
    if (fabs(amps) > a->amps) {
        p.zone += 8;
        i = (nh_sum){{0}, amps > 0 ? a->amps : -a->amps};
    } else {
        i.g[2] -= 1;
        for (int j = 0; j < 4; j++)
            i.g[j] *= a->per_ohm;
        i.k *= a->per_ohm;
    }
    p.zone += amps > 0 ? 16 : 0;
    *(amps > 0 ? &p.up : &p.down) = i;
    return p;
}
static inline int nh_amp_zone(const nh_amp *a, double rate, double past, const double v[4]) {
    return nh_amplify(a, rate, past, v).zone;
}
/* With large gain the straight pieces are short, and Newton would jump across them for ever. So
 * it goes on with the first other one that it meets on its way. */
static inline nh_push nh_push_on(const nh_amp *a, double rate, double past, const double v[4], nh_stand *at) {
    nh_push p = nh_amplify(a, rate, past, v);
    double to[4] = {v[0], v[1], v[2], v[3]};
    if (at->zone >= 0 && p.zone != at->zone) {
        double near = 0, far = 1;
        for (int i = 0; i < 40; i++) {
            double way = (near + far) / 2, w[4];
            for (int j = 0; j < 4; j++)
                w[j] = at->v[j] + way * (v[j] - at->v[j]);
            nh_push q = nh_amplify(a, rate, past, w);
            if (q.zone == at->zone) {
                near = way;
            } else {
                far = way;
                if (q.zone != p.zone) {
                    p = q;
                    memcpy(to, w, sizeof to);
                }
            }
        }
    }
    at->zone = p.zone;
    memcpy(at->v, to, sizeof to);
    return p;
}

/* Charge that flows into a capacitor while the voltage inside it goes from `from`
 * to v, and its capacitance there. */
typedef struct nh_charge {
    double coulombs, farads;
} nh_charge;
static inline nh_charge nh_fill(const nh_store *c, double from, double v) {
    if (c->per_half == 0)
        return (nh_charge){c->farads * (v - from), c->farads};
    double a = v * c->per_half, b = from * c->per_half, d = a - b, one = 1 + a * b, angle;
    if (fabs(d) < 0.05 * one) {
        /* atan a - atan b = atan((a - b) / (1 + a b)) */
        double t = d / one, t2 = t * t;
        angle = t * (1 - t2 * (1.0 / 3 - t2 * (0.2 - t2 * (1.0 / 7))));
    } else {
        angle = nh_atan(a) - nh_atan(b);
    }
    double fades = c->farads * (1 - c->floor), stays = c->farads * c->floor;
    return (nh_charge){stays * (v - from) + fades / c->per_half * angle, stays + fades / (1 + a * a)};
}
/* Where the next round looks at a capacitor. From far away an arc tangent sends Newton's method to
 * the other side and further, for ever. From 0, where it bends the other way, it does not. */
static inline double nh_look(double was, double to) {
    return was * to < 0 ? 0 : to;
}

/* Numbers of a matrix that are not 0, row by row: those of row i begin at `from[i]`, each stands in column `at`. */
typedef struct nh_sparse {
    const int *from, *at;
    const double *a, *b; /* what is straight, and what bends; or NULL */
} nh_sparse;
/* What `nh_answer` needs of a cluster that is solved: the factors of its matrix, and for each supply what a volt there
 * pushes into each node, what a volt at each node and at each other supply draws from there, and what one at itself
 * draws at once. `reach` are the nodes that a supply touches, itself or through pins, and those that are eliminated
 * after one of these and because of it: what a volt there does to one of the others nobody asks. */
typedef struct nh_answers {
    int nodes, rails;
    nh_sparse below, above, push, draw, direct, reach;
    const double *own, *pivot;
} nh_answers;
/* What the solver of a cluster with few supplies writes out: how the current drawn from each supply answers its voltage
 * at once, at the end of the step when the nodes have followed, and how it answers that of each other supply. */
static inline void nh_answer(const nh_step *s, const nh_answers *a) {
    int n = a->nodes, rails = a->rails;
    double h[n];
    for (int i = 0; i < n; i++)
        h[i] = 0;
    for (int r = 0; r < rails; r++) {
        const int *from = a->reach.at + a->reach.from[r], *past = a->reach.at + a->reach.from[r + 1];
        double once = a->own[r];
        for (const int *i = from; i < past; i++) {
            h[*i] = s->leads[*i * rails + r];
            once += h[*i];
        }
        s->at_once[r] = once;
        for (int e = a->push.from[r]; e < a->push.from[r + 1]; e++)
            h[a->push.at[e]] = a->push.a[e] + h[a->push.at[e]];
        for (const int *i = from; i < past; i++)
            for (int e = a->below.from[*i]; e < a->below.from[*i + 1]; e++)
                h[*i] -= a->below.a[e] * h[a->below.at[e]];
        /* The others are touched by what the other supplies draw. */
        for (int p = s->mutual ? n - 1 : (int)(past - from) - 1; p >= 0; p--) {
            int i = s->mutual ? p : from[p];
            for (int e = a->above.from[i]; e < a->above.from[i + 1]; e++)
                h[i] -= a->above.a[e] * h[a->above.at[e]];
            h[i] *= a->pivot[i];
        }
        int e = a->draw.from[r];
        for (const int *i = from; i < past; i++) {
            bool drawn = e < a->draw.from[r + 1] && a->draw.at[e] == *i;
            double known = drawn ? a->draw.a[e] + a->draw.b[e] : 0;
            e += drawn;
            once += (known - s->leads[*i * rails + r]) * h[*i];
        }
        s->after[r] = once;
        /* This one is the other of each of them. */
        for (int o = 0; o < rails && s->mutual; o++) {
            if (o == r)
                continue;
            double less = 0;
            for (e = a->direct.from[o]; e < a->direct.from[o + 1]; e++)
                if (a->direct.at[e] == r)
                    less = less - a->direct.a[e] - a->direct.b[e];
            e = a->draw.from[o];
            for (int j = a->reach.from[o]; j < a->reach.from[o + 1]; j++) {
                int i = a->reach.at[j];
                bool drawn = e < a->draw.from[o + 1] && a->draw.at[e] == i;
                double lead = s->leads[i * rails + o];
                if (drawn)
                    lead = lead - a->draw.a[e] - a->draw.b[e];
                e += drawn;
                if (lead != 0)
                    less += lead * h[i];
            }
            s->mutual[o * rails + r] = less;
        }
        if (s->mutual)
            for (int i = 0; i < n; i++)
                h[i] = 0;
        else
            for (const int *i = from; i < past; i++)
                h[*i] = 0;
    }
}

/* Takes the matrix m of n nodes, row by row, apart, and solves it for `known`. What is left of m: above the diagonal
 * the rows as they were taken from those below, and below it how often. */
static inline void nh_take_apart(int n, double *m, double *pivot, double *known, double *volts) {
    for (int p = 0; p < n; p++) {
        const double *row = m + p * n;
        pivot[p] = 1 / row[p];
        for (int i = p + 1; i < n; i++) {
            double *other = m + i * n, share = other[p] * pivot[p];
            other[p] = share;
            for (int j = p + 1; j < n; j++)
                other[j] -= share * row[j];
            known[i] -= share * known[p];
        }
    }
    for (int p = n - 1; p >= 0; p--) {
        double left = known[p];
        for (int j = p + 1; j < n; j++)
            left -= m[p * n + j] * volts[j];
        volts[p] = left * pivot[p];
    }
}

/* ----------------------------------------------------------------- tables */

typedef enum {
    NH_RESISTOR,
    NH_CAPACITOR,
    NH_INDUCTOR,
    NH_DIODE,
    NH_NMOS,
    NH_PMOS,
    NH_LDO,
    NH_SWITCH,
    NH_SUPPLY,
    NH_LOAD,
    NH_NPN,
    NH_PNP,
    NH_OPAMP,
    NH_SENSE,
    NH_BRIDGE,
    NH_BATTERY,
    NH_PMSM,
    NH_DCMOTOR
} nh_element_kind;

typedef struct nh_element_def {
    uint8_t kind;
    bool harness;
    int part;
    int param;   /* number of its first parameter */
    int card;    /* first of its constants */
    int cluster; /* -1: between fixed nodes, never used */
    int at[6];   /* positions of its nodes */
    int slot;    /* number among the capacitors, the regulators, the bridges, the motors or the batteries, or -1 */
    int coil;    /* position of its first current, or -1 */
    int choke;   /* of a bridge: element that keeps its current flowing, of that: one of its
                  * bridges, or -1 */
    int near;    /* terminal of the choke on the side of the bridge */
    int arms;    /* of a bridge whose coil meets others in a star: how many they are, or 0 */
    int behind;  /* of a supply: the coil between it and everything else, or -1 */
    int mate;    /* of a bridge: the next one with the same choke or star, round in a ring */
    int pair;    /* of a bridge that is in no design: the transistors it stands for; of these too; or -1 */
    /* A diode in no design carries on the average what one on the board carries while a converter does not. `stands` of
     * a bridge is the first of them below its low side, of that the bridge, and `mate` the next one; `like` of it is
     * the diode on the board, whose parameters it has, and of that the one that stands for it. -1 for all others. */
    int stands, like;
    /* For clusters in closed form: meters for its current, the voltage across it
     * and its heat, or -1. */
    int amps, volts, heat;
    bool backwards; /* NH_THROUGH counts what flows from its second node to its first */
    bool limited;   /* a switch that lets no more than some current through, or whose contacts draw an arc */
} nh_element_def;

enum { NH_CONTACTS = 4 }; /* CONTACTS in plan.rs */
/* Two transistors between a supply and something with a coil or a motor at their middle. First the
 * upper one, then the lower one. */
typedef struct nh_pair_def {
    int bridge, fet[2];       /* elements */
    int pin[2];               /* of the driver */
    int resistor[2];          /* element between that and the gate, or -1 */
    int shunt;                /* element between the lower one and ground, or -1 */
    int contact[NH_CONTACTS]; /* switches that lead to further coils, or -1 */
    int series[NH_CONTACTS];  /* those between the middle and its coil, of which one has to be closed, or -1 */
    int idle[2];              /* the meters NH_IDLE of the two, or -1 */
    int gauge[2];             /* and the gauges of their current, or -1 */
    int boots;                /* the diode that charges a floating supply on their middle, or -1 */
} nh_pair_def;

/* Another transistor, diode or contact beside the first of its part, which has the same limits. */
typedef struct nh_beside_def {
    int part, gauge, volts; /* the gauge of its current, and its meter or -1 */
} nh_beside_def;

/* A transistor whose gate no resistor holds. Its net may be held through a pin, a switch or what a
 * model draws: these follow one another in nh_design.gate_items, after them the positions that are held always. */
typedef struct nh_gate_def {
    int element, items, links, pins, anchors;
} nh_gate_def;

/* A field-effect transistor of the board that is no part of a chip, and which element of its part it is. */
typedef struct nh_strain_def {
    int element, index;
} nh_strain_def;

/* Two transistors one above the other between a supply and ground, whoever drives them. */
typedef struct nh_stack_def {
    int fet[2]; /* elements of one cluster, the upper one first */
} nh_stack_def;

/* What is measured in a cluster. The meters of a cluster stand in this order; the
 * first eight kinds are added up over time. */
typedef enum {
    NH_THROUGH, /* A, magnitude of the current through the first element of the part or one beside it, or all that
                   enters one with two ends */
    NH_AMPS,    /* A, all that enters the supply pin of the part */
    NH_STAGE,   /* A, through the output stage of a pin into its net */
    NH_SOURCE,  /* A, delivered by supplies */
    NH_POWER,   /* W, delivered by supplies: such a current times their voltage */
    NH_HEAT,    /* W, in the part */
    NH_IDLE,    /* A, that NH_STEEP shows of a transistor in a mean and that flows in its pulse only */
    NH_STEEP,   /* A, magnitude of the current through a diode or a transistor */
    NH_VOLTS,   /* V, across the first element of the part or one beside it, or its supply */
    NH_GATE,    /* V, between gate and source of a transistor */
    NH_DRAW     /* A, leaves a supply node into this cluster; one for each of its rails */
} nh_meter_kind;
typedef struct nh_meter_def {
    uint8_t kind;
    bool shared; /* its gauge shows the sum of several */
    int part;
    int gauge;   /* or -1 */
    int cluster; /* -1: a load on a supply node */
} nh_meter_def;

/* A quantity whose peak is reported: the sum of some meters. Two for each part,
 * amperes and heat, then the current of all supplies, then one for the output stage
 * of each pin. */
typedef struct nh_gauge_def {
    int meters, meter_count; /* in nh_design.gauge_meters */
} nh_gauge_def;

/* Most voltages that have a closed solution together. */
#define NH_STATES 8

typedef struct nh_cluster_def {
    nh_solver *solve;
    nh_strider *stride;          /* NULL for one that never takes steps on its own */
    int at, nodes, coils, rails; /* first position, and how many of each */
    int card;
    int elements, element_count;
    int stores, store_count;
    int meters, meter_count;
    int magnitudes;           /* the first are NH_THROUGH, */
    int currents, powers;     /* so many come before NH_HEAT, so many before NH_STEEP, */
    int summed;               /* so many are added up over time */
    int shared, shared_count; /* in nh_design.shared_meters: those of them whose gauge has others */
    int ties, tie_count;
    int watches, watch_count;
    int pins, pin_count; /* in nh_design.cluster_pins */
    int guarded;         /* the first so many of them have protection */
    bool simple;         /* one net whose equation has a closed solution */
    int states;          /* several voltages that have one together, at most so many, or 0 */
    int modal;           /* its number among those of this kind */
    int terms;           /* and the first entry for its meters, see terms_of() */
    int home; /* the supply cluster with which it may take its steps, itself for one, or -1 if it draws from several */
    int tap, taps; /* of a supply cluster, */
    int members;   /* and how many clusters have a home before it */
    double still;  /* V, NH_STILL or less where a pin tells smaller voltages apart */
    int stacks, stack_count;
    int gates, gate_count;
    int strains, strain_count;
} nh_cluster_def;

/* Something that switches when a voltage crosses a level: an input cell, the
 * power-up of a part, the enable of a regulator. The voltage is that at `at` above
 * `ground`, the levels are ratio (supply - ground) + volts. */
typedef enum { NH_CELL, NH_POWERED, NH_ENABLE } nh_watch_kind;
typedef struct nh_watch_def {
    uint8_t kind;
    int index; /* pin, part or element */
    int cluster;
    int at, ground, supply;
    double up_ratio, up_volts, down_ratio, down_volts;
    double steady; /* of a cell: its levels count while its supply is above this */
} nh_watch_def;

/* A path between two nodes of one cluster, through a pin. Or between two supplies,
 * through a cluster that takes its steps with them. */
typedef struct nh_tie_def {
    int pin;      /* or -1 */
    int from, to; /* positions */
} nh_tie_def;

typedef struct nh_pin_def {
    const char *name; /* with the path of its part */
    int part, net, cluster;
    int place;                /* in nh_design.cluster_pins, or -1 */
    int at;                   /* position of its net */
    int high, low;            /* positions of the nets of its supply and ground pins */
    double high_volts;        /* of the ideal source without a supply pin, else 0 */
    double drive, pull, leak; /* S */
    double farads;            /* pin and its share of the trace */
    double ceiling;           /* protection starts this much above `high` or `low` */
    bool guard_low, guard_supply, guard_fixed;
    bool harness, digital, open_drain;
    bool supplied;           /* `high` is a supply pin: tell how far above it goes */
    bool lenient;            /* of an I2C port, a converter or a comparator: doubts do not count */
    bool measured;           /* its part tells less than 100 uV apart there, or has its reference there */
    int tie_high, tie_low;   /* or -1 */
    int heat, stage, enters; /* meters: heat of the part, output stage, current into its supply pin; or -1 */
    int draw_high, draw_low; /* meters of what it takes from there, or -1 */
    int watch;               /* its input cell, or -1 */
    int load;                /* or -1 */
} nh_pin_def;

/* A supply pin that a model may load. */
typedef struct nh_load_def {
    int pin, part;
    int tap;        /* number of the supply node it draws from, or -1 */
    int tie;        /* or -1 */
    int amps, heat; /* meters or -1 */
} nh_load_def;

typedef struct nh_net_def {
    const char *name;
    int at, cluster; /* cluster -1: ground */
    double volts;    /* nominal voltage of a supply net, else 0 */
    int cell;        /* watch of the first pin with an input, or -1 */
    double swing;    /* nominal voltage of that pin */
    double hold;     /* s that a voltage has to last to count at a pin that nothing protects */
} nh_net_def;

typedef struct nh_part_def {
    const char *name;
    int pins, pin_count;
    int watch; /* its power-up, or -1 for parts that are always on */
    int params, param_count;
    int volts; /* meter, or -1 */
} nh_part_def;

/* A supply node that signal clusters or loads draw from. */
typedef struct nh_tap_def {
    int at, cluster;
    int copies, copy_count;  /* in nh_design.tap_copies: positions of the copies */
    int stores, store_count; /* in nh_design.tap_stores: capacitors on it, as elements */
    int loads, load_count;   /* in nh_design.tap_loads */
    int sag;                 /* where its row in the table of the sags begins */
} nh_tap_def;

typedef struct nh_circuit_def {
    int positions, clusters, supplies, elements, cards, stores, meters, gauges, ties, watches, pins, loads, nets, parts,
        taps;
    int params, regulators, legs, pairs, besides, stacks, gates, strains, motors, batteries, modals, terms;
    const nh_cluster_def *cluster;
    const nh_element_def *element;
    const nh_pair_def *pair;
    const nh_beside_def *beside;
    const nh_stack_def *stack;
    const nh_gate_def *gate;
    const nh_strain_def *strain;
    const int *gate_items;
    const nh_meter_def *meter;
    const nh_gauge_def *gauge;
    const nh_tie_def *tie;
    const nh_watch_def *watch;
    const nh_pin_def *pin;
    const nh_load_def *load;
    const nh_net_def *net;
    const nh_part_def *part;
    const nh_tap_def *tap;
    const int *gauge_meters, *cluster_pins, *shared_meters, *tap_copies, *tap_stores, *tap_loads;
    /* Capacitors between each position p and ground, as elements: to_ground from first_to_ground[p] to that of p + 1.
     */
    const int *first_to_ground, *to_ground;
    const int *param_element; /* element each parameter belongs to */
    const int *store;         /* element of each capacitor */
    const int *net_of;        /* net at each position, or -1 */
    const int *cluster_of;    /* cluster of each position */
    const int *tap_of;        /* tap behind each copy, or -1 */
    const int *coil_at;       /* element whose current lies at each position, or -1 */
    const int *rings;         /* 1 for a node of nothing but the end of a coil and what every net has against ground */
    const char *const *node;  /* name of each position, for messages */
} nh_circuit_def;

extern const nh_circuit_def nh_design;

/* How often a solver was called since the start, to judge speed. */
uint64_t nh_circuit_solves(const nh_circuit *c);

#endif
