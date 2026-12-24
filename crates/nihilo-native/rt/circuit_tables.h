/* circuit_tables.h - what src/circuit.rs generates for one design, and the
 * element models its solvers are made of. The equations are those of analog.md.
 *
 * Every unknown has a position in one long vector, cluster after cluster: first
 * the free nodes in the order in which they are eliminated, then the currents of
 * the coils, then a copy of every supply node the cluster sees as a fixed
 * voltage. Position 0 is ground and always holds 0. Cluster 0 is the supply
 * cluster.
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
} nh_step;

/* Newton's rounds, 0 when they did not get anywhere. */
typedef int nh_solver(const nh_step *s);

#define NH_ROUNDS 20
/* Solved when no node moves by more than this. */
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
    double volts, share;          /* what is tolerated: V, and as a share of the value */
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
        double off = nh_miss(y[i], guess[i], i < nodes ? 1 : r->ohms[i - nodes], r->volts, r->share);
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
typedef struct nh_ldo {
    double volts, line;
    double per_out, per_drop; /* 1 / out_ohms, 1 / dropout_ohms */
    double dropout_volts;
    double limit, shorted, per_volts; /* per_volts is 0 without foldback */
    double iq;
    double ramp; /* 0..1, set for every step */
} nh_ldo;
typedef struct nh_store {
    double farads, per_half, esr; /* per_half is 0 for a constant capacitance */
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

#define NH_VT 25.69e-3
#define NH_BREAKDOWN 50e-3
#define NH_CHANNEL 39e-3
/* From here on a regulator works and draws its own current. */
#define NH_IQ_VOLTS 1.0

/* i = is (exp((v - rs i) / (n Vt)) - 1) */
static inline nh_line nh_forward(const nh_junction *d, double v) {
    double z = d->shift + v * d->per_volt;
    if (z < -40)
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
enum { NH_REG_OFF, NH_REG_ON, NH_REG_DROPOUT, NH_REG_LIMIT, NH_REG_FOLDED, NH_REG_SHORTED };
static inline int nh_regulator_zone(const nh_ldo *l, double vin, double vout) {
    double i = (l->ramp * (l->volts + l->line * (vin - l->volts)) - vout) * l->per_out;
    int zone = NH_REG_ON;
    double drop = (vin - l->dropout_volts - vout) * l->per_drop;
    if (drop < i) {
        i = drop;
        zone = NH_REG_DROPOUT;
    }
    double share = vout * l->per_volts; /* of the way from `shorted` to `limit` */
    if (l->per_volts == 0 || share > 1) {
        if (l->limit < i)
            zone = NH_REG_LIMIT;
    } else if (share < 0) {
        if (l->shorted < i)
            zone = NH_REG_SHORTED;
    } else if (l->shorted + (l->limit - l->shorted) * share < i) {
        zone = NH_REG_FOLDED;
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
         * with the first one that is found on the way. */
        double from = 0, to = 1, in = at->vin, out = at->vout;
        for (int i = 0; i < 30; i++) {
            double half = (from + to) / 2, vin_half = in + half * (vin - in), vout_half = out + half * (vout - out);
            int between = nh_regulator_zone(l, vin_half, vout_half);
            if (between == at->zone) {
                from = half;
            } else if (between == z) {
                to = half;
            } else {
                z = between;
                vin = vin_half;
                vout = vout_half;
                break;
            }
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
    default:
        return (nh_plane){0, 0, 0};
    }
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
    return (nh_charge){c->farads / c->per_half * angle, c->farads / (1 + a * a)};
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
    NH_LOAD
} nh_element_kind;

typedef struct nh_element_def {
    uint8_t kind;
    bool harness;
    int part;
    int param;   /* number of its first parameter */
    int card;    /* first of its constants */
    int cluster; /* -1: between fixed nodes, never used */
    int at[4];   /* positions of its nodes */
    int slot;    /* number among the capacitors or among the regulators, or -1 */
    /* For clusters in closed form: meters for its current, the voltage across it
     * and its heat, or -1. */
    int amps, volts, heat;
} nh_element_def;

/* What is measured in a cluster. The meters of a cluster stand in this order; the
 * first seven kinds are added up over time. */
typedef enum {
    NH_THROUGH, /* A, magnitude of the current through the first element of the part */
    NH_AMPS,    /* A, all that enters the supply pin of the part */
    NH_STAGE,   /* A, through the output stage of a pin into its net */
    NH_SOURCE,  /* A, delivered by supplies */
    NH_POWER,   /* W, delivered by supplies: such a current times their voltage */
    NH_HEAT,    /* W, in the part */
    NH_STEEP,   /* A, magnitude of the current through a diode or a transistor */
    NH_VOLTS,   /* V, across the first element of the part, or its supply */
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
#define NH_STATES 4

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
    bool lenient;            /* of an I2C port or a converter: doubts do not count */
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
    int at;
    int copies, copy_count;  /* in nh_design.tap_copies: positions of the copies */
    int stores, store_count; /* in nh_design.tap_stores: capacitors on it, as elements */
    int loads, load_count;   /* in nh_design.tap_loads */
} nh_tap_def;

typedef struct nh_circuit_def {
    int positions, clusters, elements, cards, stores, meters, gauges, ties, watches, pins, loads, nets, parts, taps;
    int params, regulators, modals, terms;
    const nh_cluster_def *cluster;
    const nh_element_def *element;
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
    const int *param_element; /* element each parameter belongs to */
    const int *store;         /* element of each capacitor */
    const int *net_of;        /* net at each position, or -1 */
    const int *cluster_of;    /* cluster of each position */
    const int *tap_of;        /* tap behind each copy, or -1 */
    const int *coil_at;       /* element whose current lies at each position, or -1 */
    const char *const *node;  /* name of each position, for messages */
} nh_circuit_def;

extern const nh_circuit_def nh_design;

/* How often a solver was called since the start, to judge speed. */
uint64_t nh_circuit_solves(const nh_circuit *c);

#endif
