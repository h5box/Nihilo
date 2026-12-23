/* circuit.c - every voltage and current of one simulated device.
 *
 * The equations and rules are those of analog.md, the tables and solvers those
 * of circuit_tables.h. The unknowns are taken apart into clusters that share
 * none, and every cluster has a time of its own: its last point lies in the past,
 * and what comes next is computed ahead, either in closed form or as one step of
 * the solver. nh_circuit_next() is the earliest moment at which something
 * computed ahead comes true.
 *
 * Cluster 0 holds the supply nodes. The others see copies of them, the taps, as
 * fixed voltages. How much each of them is about to draw is known as soon as its
 * step is solved; the supply cluster reckons with that, and when what was really
 * drawn is off by more than a tolerance the two exchange charge and voltages, see
 * supply_to().
 *
 * A change only marks clusters as stale. They are computed again when somebody
 * asks for the next moment.
 */
#include "circuit_tables.h"

#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* To ground from every node, so that one without any path has a solution. */
#define STRAY_SIEMENS 1e-12
/* Smallest capacitance of a net in closed form. */
#define LEAST_FARADS 1e-15
#define LEAST_OHMS 1e-3
#define GUARD_VOLTS 0.65
#define GUARD_SIEMENS 0.5
#define LOAD_VOLTS 0.5
/* Time constants of the low-passes before peaks are taken, s. */
#define LAG 1e-6
#define SLOW_LAG 1e-3
/* A cluster rests when it would move by less than NH_STILL within this time. */
#define REST_SECONDS 1.0
/* If not it is asked again after 1, 3, 7 and then every so many steps. */
#define MOST_PATIENCE 15
#define TICK 1e-12
/* A peak is worth a closer look when it may exceed the present one by this. */
#define NOTABLE 1.002
/* Second step after a jump as long as nothing better is known, s. */
#define FIRST_STEP 10e-12
/* Shorter steps, s, draw their mean current. */
#define LEAST_SLOPE 100e-9
/* A supply net counts with at least this capacitance, F. */
#define LEAST_TAP 100e-9
/* With so many sudden changes between two exchanges only the mean of a current
 * matters. */
#define MANY_KICKS 3
/* Share of the charge that may be missing for which no supply gets up. */
#define NEGLIGIBLE 1e-3
/* What nobody needs to know about a supply that does not move any more, V. */
#define STANDSTILL 1e-6
/* A supply that is this close to a level, V, has reached it. */
#define CLOSE_ENOUGH 20e-6
/* More than any voltage, for a level that is never reached, or always was. */
#define ALWAYS 1e30
/* Below that a supply, V, gives an input nothing to compare with. */
#define DEAD_VOLTS 0.1

typedef struct nh_ramp {
    double from, to;
    nh_time start, end;
} nh_ramp;

typedef struct param_state {
    nh_ramp given, tuned;
    bool covered; /* what the part's own model asked for counts */
} param_state;

typedef struct cluster_state {
    nh_time at;      /* last point */
    nh_time counted; /* measured up to here */
    nh_time end;     /* of the step solved ahead, or NH_NEVER */
    nh_time corner;  /* where a ramp or a spark ends */
    /* Closed form: v = goal + off exp(-(t - at) / tau). */
    double goal, off, tau, per_tau;
    nh_time bend;  /* protection starts or stops to conduct */
    nh_time piece; /* what the supply cluster knows about the current ends */
    /* Steps */
    double span1, span2;   /* lengths of the last two, s */
    double step;           /* proposed for the next, s */
    double start;          /* that worked for the first real one after a jump, s */
    double rate, back;     /* of the step solved ahead */
    int patience, skipped; /* steps to wait before it is asked again whether it rests */
    int order;             /* how many points before the last one belong to the same curve */
    int fresh;             /* steps since the last jump */
    bool closed, rest, stale;
    bool jumped;  /* something in it was changed at once */
    bool moving;  /* parameters are ramping */
    bool driven;  /* a sine or a discharge acts on it */
    bool ideal;   /* no capacitor has series resistance or loses capacitance */
    bool still;   /* hardly moved in the last step */
    bool clamped; /* closed form: protection conducts */
} cluster_state;

typedef struct meter_state {
    double low;        /* after the low-pass */
    double top;        /* it stays below this until the cluster is planned again */
    double sum, ever;  /* integral since the last reset, and since the start */
    double step, last; /* integral over the step solved ahead, and over the one before */
    double p0, p1, p2; /* closed form: p0 + p1 e + p2 e^2 with e = exp(-(t - at) / tau) */
} meter_state;

typedef struct gauge_state {
    double peak;
    double tops; /* sum over its meters */
} gauge_state;

/* What the supply cluster was told about the current into one copy of a tap. */
typedef struct piece_state {
    nh_time at;
    double amps, slope, lump; /* A, A/s, and a charge at once, C */
    double steady, swing;     /* closed form: the truth is steady t + swing (1 - e^-t) */
    /* How the current grows with the voltage of the tap, S: at once, later, and the
     * time constant in between. */
    double at_once, later, delay;
    double until; /* s for which that holds; beyond it is `later` at most */
} piece_state;

/* Charge on its way out of a supply node. A small amount that a net takes over its
 * time constant is announced at once, and then owed until it has flowed. What should
 * have left already is late. */
typedef struct tap_state {
    double seen;                   /* voltage the others reckon with */
    double farads, limit;          /* capacitance, and the charge that may be missing */
    double gentle;                 /* s: nothing flows faster */
    nh_time at;                    /* moment of the next five */
    double drawn;                  /* C: announced and not yet lost at the last point of the supply cluster */
    double amps, slope;            /* what is drawn */
    double owed, delay;            /* C that still has to flow, and its time constant */
    double known, known_delay;     /* what was owed at the last point, */
    double late;                   /* C, and what was late there */
    double assumed, assumed_slope; /* A, A/s, what the supply cluster reckons with from there on */
    double step, answer;           /* C and F: it loses step + answer v in the step that ends at v, */
    double last;                   /* C: and that in the one before */
    double lost;                   /* C that left with the steps accepted since the last exchange */
    double begun;                  /* `drawn` as it was there */
    double taken, span;            /* C and s of the last exchanges, for the mean current */
    int kicks;                     /* sudden changes since the last exchange */
    nh_time drift;                 /* when `seen` will be off by the band */
} tap_state;

typedef struct pin_state {
    uint8_t out, pull;        /* nh_out */
    int8_t guard;             /* protection conducts: -1 from below, 1 from above */
    double clamp, clamp_next; /* A now and at the end of the step */
    double over;              /* V above supply */
    double clamp_amps, clamp_low, clamp_sustained, clamp_coulombs;
    nh_time clamp_at; /* time of clamp_low */
    double doubtful;
} pin_state;

typedef struct watch_state {
    double up, down; /* levels, V */
    nh_time cross;   /* when it will switch, or NH_NEVER */
    bool high, doubt;
} watch_state;

typedef struct net_state {
    double min, max, integral, integral_ever;
    nh_time inside; /* since when a supply net is close to its nominal voltage */
    nh_time settled_at;
    double settled_min, settled_max;
    double level; /* voltage at which it left the last level */
    int8_t way;   /* it falls, rises, or 0 */
    double lowest_high, highest_low;
    int8_t edge; /* between 30 and 70 %: 1 from below, -1 from above */
    nh_time edge_at;
    double edge_more; /* s after edge_at */
    double rise, fall, rises, falls, rises_ever, falls_ever;
    int windows;
    bool traced;
    nh_time traced_until;
} net_state;

typedef struct part_state {
    bool on;
    double peak_volts;
} part_state;

typedef struct load_state {
    double asked, amps; /* A, what the model wants and what flows */
    nh_time counted;
    int zone;
} load_state;

typedef struct regulator_state {
    bool on;
    nh_time since;
} regulator_state;

typedef struct injection_state {
    nh_injection what;
    nh_time start, end;
    double siemens;
    double inner, took, inner_next, took_next; /* of the capacitor of a discharge */
} injection_state;

/* Events are sorted by their key. */
typedef struct queued {
    uint64_t key;
    nh_event event;
} queued;

typedef struct window_state {
    bool open;
    int net;
    double min, max;
} window_state;

/* Leaves of the tree of due times: the clusters, then the taps. */
static int leaves(void) {
    int n = 1;
    while (n < nh_design.clusters + nh_design.taps)
        n *= 2;
    return n;
}
/* Behind the meters of the tables stand two for each net: current and power of a
 * source injected there. */
static int meter_count(void) {
    return nh_design.meters + 2 * nh_design.nets;
}

/* Twice what can happen at one time. */
static int queue_length(void) {
    return 2 * (nh_design.parts + nh_design.pins);
}

/* Everything whose size depends on the design lies behind the struct. */
#define ARRAYS(X)                                                                                                      \
    X(cluster_state, cluster, nh_design.clusters)                                                                      \
    X(nh_time, due, 2 * leaves())                                                                                      \
    X(int, stale, nh_design.clusters)                                                                                  \
    X(double, x, nh_design.positions)    /* values at the last point, */                                               \
    X(double, x1, nh_design.positions)   /* at the one before, */                                                      \
    X(double, x2, nh_design.positions)   /* and before that */                                                         \
    X(double, y, nh_design.positions)    /* at the end of the step solved ahead */                                     \
    X(double, over, nh_design.positions) /* most V of a net above the copy of a supply */                              \
    X(double, farads, nh_design.positions)                                                                             \
    X(double, leak, nh_design.positions)                                                                               \
    X(double, inner, nh_design.stores) /* as in nh_step */                                                             \
    X(double, took, nh_design.stores)                                                                                  \
    X(double, inner_next, nh_design.stores)                                                                            \
    X(double, took_next, nh_design.stores)                                                                             \
    X(double, card, nh_design.cards)                                                                                   \
    X(nh_line, tie, nh_design.ties)                                                                                    \
    X(double, reading, meter_count())      /* of the meters at the last point */                                       \
    X(double, reading_next, meter_count()) /* and at the end of the step */                                            \
    X(meter_state, meter, meter_count())                                                                               \
    X(gauge_state, gauge, nh_design.gauges)                                                                            \
    X(piece_state, piece, nh_design.positions)                                                                         \
    X(tap_state, tap, nh_design.taps)                                                                                  \
    X(pin_state, pin, nh_design.pins)                                                                                  \
    X(watch_state, watch, nh_design.watches)                                                                           \
    X(net_state, net, nh_design.nets)                                                                                  \
    X(part_state, part, nh_design.parts)                                                                               \
    X(load_state, load, nh_design.loads)                                                                               \
    X(regulator_state, regulator, nh_design.regulators)                                                                \
    X(injection_state, injection, nh_design.nets)                                                                      \
    X(param_state, param, nh_design.params)                                                                            \
    X(int, switched, nh_design.parts)                                                                                  \
    X(queued, queue, queue_length())

struct nh_circuit {
    size_t size;
    nh_time now; /* last nh_circuit_advance() */
    nh_fidelity fidelity;
    double band;               /* V, see "Clusters" in analog.md */
    double absolute, relative; /* tolerance of a step */
    nh_ramp ambient;
    int leaves, stale_count, switched_count;
    int injections; /* that act now */
    int queued, polled;
    uint64_t solves; /* calls of a solver */
    bool failed;
    bool silent; /* a copy that is only measured: no curves */
    char error[400];
    window_state window[NH_WINDOWS];
    struct {
#define X(type, name, count) uint32_t name;
        ARRAYS(X)
#undef X
    } offset;
};

#define X(type, name, count)                                                                                           \
    static inline type *name##_of(const nh_circuit *c) {                                                               \
        return (type *)((char *)c + c->offset.name);                                                                   \
    }
ARRAYS(X)
#undef X

static size_t aligned(size_t n) {
    return (n + 15) & ~(size_t)15;
}

size_t nh_circuit_size(void) {
    size_t size = aligned(sizeof(nh_circuit));
#define X(type, name, count) size += aligned(sizeof(type) * (size_t)(count));
    ARRAYS(X)
#undef X
    return size;
}

/* ------------------------------------------------------------------- time */

static inline double seconds(nh_time from, nh_time to) {
    return (double)(to - from) * TICK;
}
/* First whole picosecond that lies `s` seconds or more after `from`. */
static nh_time after(nh_time from, double s) {
    double ticks = s * (1 / TICK);
    if (!(ticks < 9e18))
        return NH_NEVER;
    if (ticks <= 0)
        return from;
    nh_time whole = (nh_time)ticks;
    whole += (double)whole < ticks;
    return whole < NH_NEVER - from ? from + whole : NH_NEVER;
}
/* Whole picoseconds that fit into `s` seconds after `from`, but at least one. */
static nh_time within(nh_time from, double s) {
    double ticks = s * (1 / TICK);
    if (!(ticks < 9e18))
        return NH_NEVER;
    return from + (ticks < 1 ? 1 : (nh_time)ticks);
}
static inline nh_time earlier(nh_time a, nh_time b) {
    return a < b ? a : b;
}
static inline double larger(double a, double b) {
    return a > b ? a : b;
}
static inline double smaller(double a, double b) {
    return a < b ? a : b;
}
/* e^-u for u >= 0 */
static inline double decay(double u) {
    return u < 45 ? nh_exp(-u) : 0;
}

static double ramp_at(const nh_ramp *r, nh_time t) {
    if (t >= r->end)
        return r->to;
    if (t <= r->start)
        return r->from;
    return r->from + (r->to - r->from) * (seconds(r->start, t) / seconds(r->start, r->end));
}

static void set_due(nh_circuit *c, int leaf, nh_time t) {
    nh_time *due = due_of(c);
    int i = c->leaves + leaf;
    due[i] = t;
    while (i > 1) {
        t = earlier(due[i], due[i ^ 1]);
        i >>= 1;
        if (due[i] == t)
            return;
        due[i] = t;
    }
}

/* ----------------------------------------------------------------- errors */

/* The first reason counts. From then on every call returns at once. */
static void __attribute__((format(printf, 2, 3))) fail(nh_circuit *c, const char *format, ...) {
    if (c->failed)
        return;
    c->failed = true;
    va_list args;
    va_start(args, format);
    vsnprintf(c->error, sizeof c->error, format, args);
    va_end(args);
}

/* "VBUS, V3V3 and 3 more" */
static void name_nets(int k, char *out, size_t size) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    int nets = 0, shown = 0;
    for (int p = d->at; p < d->at + d->nodes; p++)
        nets += nh_design.net_of[p] >= 0;
    size_t used = 0;
    out[0] = 0;
    for (int p = d->at; p < d->at + d->nodes && shown < 4; p++) {
        if (nets && nh_design.net_of[p] < 0)
            continue;
        used += (size_t)snprintf(out + used, size - used, "%s%s", shown ? ", " : "", nh_design.node[p]);
        shown++;
        if (used >= size)
            return;
    }
    int more = (nets ? nets : d->nodes) - shown;
    if (more > 0)
        snprintf(out + used, size - used, " and %d more", more);
}

static void no_solution(nh_circuit *c, int k) {
    char nets[240];
    name_nets(k, nets, sizeof nets);
    fail(c,
         "the circuit around %s has no solution after %.9g s: its equations do not even hold for the next picosecond",
         nets, (double)cluster_of(c)[k].at * TICK);
}

/* ------------------------------------------------------ constants of elements */

static const nh_ramp *param_ramp(const nh_circuit *c, int i) {
    const param_state *p = &param_of(c)[i];
    return p->covered ? &p->tuned : &p->given;
}
static double param_at(const nh_circuit *c, int i, nh_time t) {
    return ramp_at(param_ramp(c, i), t);
}

static double at_least(double x, double least) {
    return x > least ? x : least;
}

static nh_junction junction(double is, double n, double rs) {
    if (!(is > 0))
        return (nh_junction){.shift = -1000};
    rs = at_least(rs, LEAST_OHMS);
    double volts = at_least(n, 1e-3) * NH_VT, u = is * rs / volts;
    return (nh_junction){
        .is = is, .per_volt = 1 / volts, .per_rs = 1 / rs, .scale = volts / rs, .shift = nh_log(u) + u};
}

/* A spark meets an open connector: what belongs to the harness is not there. */
static bool sparked(const nh_circuit *c, int net) {
    return net >= 0 && injection_of(c)[net].what.kind == NH_INJ_DISCHARGE;
}
static int net_at(int position) {
    if (nh_design.net_of[position] >= 0)
        return nh_design.net_of[position];
    int tap = nh_design.tap_of[position];
    return tap < 0 ? -1 : nh_design.net_of[nh_design.tap[tap].at];
}
static bool disconnected(const nh_circuit *c, const nh_element_def *e) {
    if (!e->harness)
        return false;
    for (int i = 0; i < 4; i++)
        if (sparked(c, net_at(e->at[i])))
            return true;
    return false;
}

/* Fraction of its voltage a starting regulator aims at. */
static double soft_start(const nh_circuit *c, const nh_element_def *e, nh_time t) {
    const regulator_state *r = &regulator_of(c)[e->slot];
    double length = param_at(c, e->param + 9, t);
    if (!r->on)
        return 0;
    double since = t > r->since ? seconds(r->since, t) : 0;
    return since < length ? since / length : 1;
}

static void refresh(nh_circuit *c, int element, nh_time t) {
    const nh_element_def *e = &nh_design.element[element];
    if (e->cluster < 0)
        return;
    double *card = card_of(c) + e->card, p[10] = {0};
    for (int i = e->param; i < nh_design.params && nh_design.param_element[i] == element; i++)
        p[i - e->param] = param_at(c, i, t);
    bool open = disconnected(c, e);
    double warmer = ramp_at(&c->ambient, t) - 25;
    switch ((nh_element_kind)e->kind) {
    case NH_RESISTOR:
        card[0] = open ? 0 : 1 / at_least(p[0] * (1 + p[1] * warmer), LEAST_OHMS);
        break;
    case NH_SWITCH:
        card[0] = open ? 0 : 1 / at_least(p[2] >= 0.5 ? p[0] : p[1], LEAST_OHMS);
        break;
    case NH_CAPACITOR:
        *(nh_store *)card = (nh_store){open ? 0 : at_least(p[0], 0), p[2] == 0 ? 0 : 1 / fabs(p[2]), at_least(p[1], 0)};
        break;
    case NH_INDUCTOR:
        *(nh_coil *)card = open ? (nh_coil){1e-12, 1e12} : (nh_coil){at_least(p[0], 1e-15), at_least(p[1], 0)};
        break;
    case NH_SUPPLY:
        *(nh_supply *)card = (nh_supply){p[0], open ? 0 : 1 / at_least(p[1], LEAST_OHMS)};
        break;
    case NH_LOAD:
        *(nh_sink *)card = (nh_sink){open ? 0 : p[0], 1 / at_least(p[1], 1e-3)};
        break;
    case NH_DIODE: {
        double is = p[0] > 0 && !open ? p[0] * nh_exp(-p[6] * warmer / (at_least(p[1], 1e-3) * NH_VT)) : 0;
        *(nh_diode *)card = (nh_diode){.forward = junction(is, p[1], p[2]),
                                       .cj = open ? 0 : at_least(p[3], 0),
                                       .bv = p[4] > 0 && !open ? p[4] : 1e30,
                                       .per_rbv = 1 / at_least(p[5], LEAST_OHMS)};
        break;
    }
    case NH_NMOS:
    case NH_PMOS:
        *(nh_fet *)card = open ? (nh_fet){.body = junction(0, 1, 1)}
                               : (nh_fet){.vto = p[0],
                                          .kp = at_least(p[1], 0),
                                          .lambda = at_least(p[2], 0),
                                          .rds = at_least(p[3], 0),
                                          .cgs = at_least(p[4], 0),
                                          .cgd = at_least(p[5], 0),
                                          .cds = at_least(p[6], 0),
                                          .body = junction(p[7], p[8], p[9])};
        break;
    case NH_LDO:
        *(nh_ldo *)card = (nh_ldo){.volts = p[0],
                                   .line = p[8],
                                   .per_out = 1 / at_least(p[7], LEAST_OHMS),
                                   .per_drop = 1 / at_least(p[1], LEAST_OHMS),
                                   .dropout_volts = p[2],
                                   .limit = open ? 0 : at_least(p[3], 0),
                                   .shorted = open ? 0 : at_least(p[4], 0),
                                   .per_volts = p[4] > 0 && p[0] > 0 ? 1 / p[0] : 0,
                                   .iq = open ? 0 : at_least(p[5], 0),
                                   .ramp = soft_start(c, e, t)};
        break;
    }
}

/* Whether temperature matters to it. */
static bool is_warm(const nh_circuit *c, const nh_element_def *e, nh_time t) {
    return (e->kind == NH_RESISTOR && param_at(c, e->param + 1, t) != 0) ||
           (e->kind == NH_DIODE && param_at(c, e->param + 6, t) != 0);
}

/* When the next ramp ends that an element follows; NH_NEVER if it follows none. */
static nh_time ramp_end(const nh_circuit *c, int element, nh_time t) {
    const nh_element_def *e = &nh_design.element[element];
    nh_time end = NH_NEVER;
    for (int i = e->param; i < nh_design.params && nh_design.param_element[i] == element; i++) {
        if (param_ramp(c, i)->end > t)
            end = earlier(end, param_ramp(c, i)->end);
    }
    if (c->ambient.end > t && is_warm(c, e, t))
        end = earlier(end, c->ambient.end);
    if (e->kind == NH_LDO && regulator_of(c)[e->slot].on) {
        nh_time full = after(regulator_of(c)[e->slot].since, param_at(c, e->param + 9, t));
        if (full > t)
            end = earlier(end, full);
    }
    return end;
}

/* Looks at the elements of a cluster after one of them has changed. */
static void examine(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    s->corner = NH_NEVER;
    s->ideal = true;
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        s->corner = earlier(s->corner, ramp_end(c, i, s->at));
        if (e->kind == NH_CAPACITOR) {
            const nh_store *store = (const nh_store *)(card_of(c) + e->card);
            s->ideal &= store->esr == 0 && store->per_half == 0;
        }
    }
    s->moving = s->corner != NH_NEVER;
    s->driven = false;
    for (int p = d->at; p < d->at + d->nodes; p++) {
        int net = nh_design.net_of[p];
        const nh_injection *what = &injection_of(c)[net < 0 ? 0 : net].what;
        if (net < 0 || (what->kind != NH_INJ_SINE && what->kind != NH_INJ_DISCHARGE))
            continue;
        s->driven = true;
        if (what->kind == NH_INJ_DISCHARGE)
            s->corner = earlier(s->corner, injection_of(c)[net].end);
    }
}

/* Moves everything that ramps to time t. */
static void follow_ramps(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = d->elements; i < d->elements + d->element_count; i++)
        refresh(c, i, t);
}

/* Pins, traces and leakage on every net. */
static void weigh_nets(nh_circuit *c) {
    double *farads = farads_of(c), *leak = leak_of(c);
    for (int p = 0; p < nh_design.positions; p++) {
        farads[p] = 0;
        leak[p] = STRAY_SIEMENS;
    }
    for (int i = 0; i < nh_design.pins; i++) {
        const nh_pin_def *d = &nh_design.pin[i];
        if (d->at == 0 || (d->harness && sparked(c, d->net)))
            continue;
        farads[d->at] += d->farads;
        leak[d->at] += d->leak;
    }
}

/* -------------------------------------------------- voltages between points */

/* Half the curvature of the parabola through the last two points and the end of
 * the step solved ahead, which is h long. */
static inline double bow(const nh_circuit *c, const cluster_state *s, int p, double h) {
    double x = x_of(c)[p];
    return s->order ? ((y_of(c)[p] - x) / h - (x - x1_of(c)[p]) / s->span1) / (h + s->span1) : 0;
}

/* Voltage, or current of a coil, at position p of cluster k. */
static double value_at(const nh_circuit *c, int k, int p, nh_time t) {
    const cluster_state *s = &cluster_of(c)[k];
    double x = x_of(c)[p];
    if (t <= s->at)
        return x;
    if (s->closed)
        return p == nh_design.cluster[k].at ? s->goal + s->off * decay(seconds(s->at, t) * s->per_tau) : x;
    if (s->end == NH_NEVER)
        return x;
    double y = y_of(c)[p];
    if (t >= s->end)
        return y;
    double h = seconds(s->at, s->end), dt = seconds(s->at, t);
    return x + dt * ((y - x) / h + (dt - h) * bow(c, s, p, h));
}

/* Where f0 + .. of the given curvature, which is f1 after h, passes 0. */
static double root(double f0, double f1, double h, double curve) {
    double straight = f0 == f1 ? h : f0 / (f0 - f1) * h;
    double b = (f1 - f0) / h - curve * h, inside = b * b - 4 * curve * f0;
    if (!(inside > 0))
        return straight;
    double q = -0.5 * (b + (b < 0 ? -sqrt(inside) : sqrt(inside)));
    if (q != 0 && f0 / q >= 0 && f0 / q <= h)
        return f0 / q;
    if (curve != 0 && q / curve >= 0 && q / curve <= h)
        return q / curve;
    return straight;
}

/* First s in [from, to] at which a + b s + c s^2 is no longer negative, or -1. */
static double first_rise(double a, double b, double c, double from, double to) {
    if (a + from * (b + c * from) >= 0)
        return from;
    double top = c < 0 ? -b / (2 * c) : to;
    if (!(top > from && top < to))
        top = to;
    if (a + top * (b + c * top) < 0)
        return -1;
    double inside = b * b - 4 * a * c, q = -0.5 * (b + (b < 0 ? -1 : 1) * sqrt(inside > 0 ? inside : 0));
    double s1 = c != 0 ? q / c : -1, s2 = q != 0 ? a / q : -1, low = smaller(s1, s2), high = larger(s1, s2);
    double s = low >= from ? low : high;
    return s >= from && s <= top ? s : top;
}

/* Seconds from the last point of cluster k until position p reaches a level that
 * itself moves from l0 to l1 during the step. The caller knows that it does. */
static double reach(const nh_circuit *c, int k, int p, double l0, double l1) {
    const cluster_state *s = &cluster_of(c)[k];
    if (s->closed) {
        double ratio = s->off / (l1 - s->goal);
        return ratio > 1 ? s->tau * nh_log(ratio) : 0;
    }
    double h = seconds(s->at, s->end);
    return root(x_of(c)[p] - l0, y_of(c)[p] - l1, h, bow(c, s, p, h));
}

/* -------------------------------------------------------------------- pins */

/* A way on which current flows into the net of a pin: g (v(to) + emf + drop - v). */
typedef struct path {
    double g;
    double emf;  /* V, of an ideal source */
    double drop; /* V, across the diodes of the protection */
    int to;      /* position of the far end */
    int tie;     /* when that is a free node of the same cluster, or -1 */
    int draw;    /* meter of what it takes from there, or -1 */
    bool enters; /* at the supply pin of the part */
    enum { STAGE, PULL, GUARD } what;
} path;

static path way(const nh_pin_def *d, bool high, double g, int what) {
    return (path){.g = g,
                  .emf = high ? d->high_volts : 0,
                  .to = high ? d->high : d->low,
                  .tie = high ? d->tie_high : d->tie_low,
                  .draw = high ? d->draw_high : d->draw_low,
                  .enters = high && d->enters >= 0,
                  .what = what};
}

/* Output stage, pull and protection of a pin, as far as they conduct. */
static int paths(const nh_circuit *c, int pin, path out[3]) {
    const nh_pin_def *d = &nh_design.pin[pin];
    const pin_state *p = &pin_of(c)[pin];
    int n = 0;
    if (p->out != NH_Z && !(d->open_drain && p->out == NH_HIGH))
        out[n++] = way(d, p->out == NH_HIGH, d->drive, STAGE);
    if (p->pull != NH_Z)
        out[n++] = way(d, p->pull == NH_HIGH, d->pull, PULL);
    if (p->guard) {
        out[n] = way(d, p->guard > 0 && d->guard_supply, GUARD_SIEMENS, GUARD);
        out[n].emf = 0;
        out[n++].drop = p->guard < 0 ? -GUARD_VOLTS : d->ceiling;
    }
    if (n && d->harness && sparked(c, d->net))
        return 0;
    return n;
}

/* Which side of the protection conducts at voltage v. It starts a microvolt after
 * its corner and ends `late` after it, so that rounding cannot keep it undecided. */
static int guard_at(const nh_pin_def *d, int now, double v, double low, double high, double late) {
    const double early = 1e-6;
    double floor = low - GUARD_VOLTS, ceiling = (d->guard_supply ? high : low) + d->ceiling;
    if (d->guard_low && floor - v > (now < 0 ? -late : early))
        return -1;
    if ((d->guard_supply || d->guard_fixed) && v - ceiling > (now > 0 ? -late : early))
        return 1;
    return 0;
}

/* ------------------------------------------------------------ measurements */

/* The current of all supplies. */
static int supply_gauge(void) {
    return 2 * nh_design.parts;
}
static int gauge_index(int m) {
    if (m < nh_design.meters)
        return nh_design.meter[m].gauge;
    return (m - nh_design.meters) % 2 ? -1 : supply_gauge();
}
static int meter_cluster(int m) {
    return m < nh_design.meters ? nh_design.meter[m].cluster : nh_design.net[(m - nh_design.meters) / 2].cluster;
}
static bool is_magnitude(int m) {
    return m < nh_design.meters && nh_design.meter[m].magnitude;
}
/* Any net may get a source, so the supply always counts as made of several. */
static bool is_alone(int gauge) {
    return nh_design.gauge[gauge].meter_count == 1 && gauge != supply_gauge();
}
static void set_top(nh_circuit *c, int m, double top) {
    int g = gauge_index(m);
    if (g < 0 || is_alone(g))
        return;
    meter_state *q = &meter_of(c)[m];
    gauge_of(c)[g].tops += top - q->top;
    q->top = top;
}

/* What the low-pass makes of e^(-t/tau) that has fallen to e, its own response
 * having fallen to ef. */
static double lagged(double tau, double e, double ef, double h, double lag) {
    double d = tau - lag;
    return fabs(d) < 1e-7 * lag ? h / lag * ef : tau * (e - ef) / d;
}

/* A stretch of a closed form: its exponential, the integrals of that and of its
 * square, and what the low-pass makes of them. */
typedef struct stretch {
    double h, tau, scale, e, ef;
    double once, twice, low1, low2;
} stretch;

static stretch stretch_of(const cluster_state *s, nh_time from, nh_time to) {
    double h = seconds(from, to), e = decay(h * s->per_tau), ef = decay(h * (1 / LAG));
    double scale = from == s->at ? 1 : decay(seconds(s->at, from) * s->per_tau);
    return (stretch){.h = h,
                     .tau = s->tau,
                     .scale = scale,
                     .e = e,
                     .ef = ef,
                     .once = scale * s->tau * (1 - e),
                     .twice = scale * scale * s->tau / 2 * (1 - e * e),
                     .low1 = scale * lagged(s->tau, e, ef, h, LAG),
                     .low2 = scale * scale * lagged(s->tau / 2, e * e, ef, h, LAG)};
}

/* The low-passed value of a meter, now or a little later. */
static double low_at(const nh_circuit *c, int m, nh_time t) {
    const meter_state *q = &meter_of(c)[m];
    int k = meter_cluster(m);
    double now = reading_of(c)[m];
    if (k < 0) {
        nh_time from = t;
        for (int i = 0; i < nh_design.loads; i++)
            if (nh_design.load[i].amps == m || nh_design.load[i].heat == m)
                from = load_of(c)[i].counted;
        return t > from ? now + (q->low - now) * decay(seconds(from, t) * (1 / LAG)) : q->low;
    }
    const cluster_state *s = &cluster_of(c)[k];
    if (t <= s->counted)
        return q->low;
    if (s->closed) {
        stretch w = stretch_of(s, s->counted, t);
        return q->p0 + (q->low - q->p0) * w.ef + q->p1 * w.low1 + q->p2 * w.low2;
    }
    double h = seconds(s->counted, t), slope = 0;
    if (s->end != NH_NEVER) {
        slope = (reading_next_of(c)[m] - now) / seconds(s->at, s->end);
        now += slope * seconds(s->at, s->counted);
    }
    return now + slope * (h - LAG) + (q->low - now + slope * LAG) * decay(h * (1 / LAG));
}

/* A meter stood at `own` at time t, which may make a new peak. */
static void notice(nh_circuit *c, int m, double own, nh_time t) {
    int g = gauge_index(m);
    gauge_state *q = &gauge_of(c)[g];
    if (is_alone(g)) {
        q->peak = larger(q->peak, fabs(own));
        return;
    }
    if (fabs(own) + q->tops - meter_of(c)[m].top <= q->peak * NOTABLE)
        return;
    const nh_gauge_def *d = &nh_design.gauge[g];
    double sum = own, tops = meter_of(c)[m].top;
    for (int i = d->meters; i < d->meters + d->meter_count; i++) {
        int other = nh_design.gauge_meters[i];
        if (other != m) {
            sum += low_at(c, other, t);
            tops += meter_of(c)[other].top;
        }
    }
    for (int i = nh_design.meters; g == supply_gauge() && i < meter_count(); i += 2)
        if (i != m && meter_of(c)[i].top != 0) {
            sum += low_at(c, i, t);
            tops += meter_of(c)[i].top;
        }
    q->tops = tops;
    q->peak = larger(q->peak, fabs(sum));
}

/* When a low-passed current y that starts at y0 meets its input p0 + p1 e + p2 e^2.
 * That is where it turns, so it need not be found precisely. */
static double meeting(double p0, double p1, double p2, double tau, double y0, double h) {
    double lo = 0, hi = h, side = p0 + p1 + p2 - y0;
    for (int i = 0; i < 60 && hi - lo > 1e-3 * hi; i++) {
        double s = lo > 0 ? sqrt(lo * hi) : hi / 16;
        double e = decay(s / tau), ef = decay(s * (1 / LAG));
        double y = p0 + (y0 - p0) * ef + p1 * lagged(tau, e, ef, s, LAG) + p2 * lagged(tau / 2, e * e, ef, s, LAG);
        if ((p0 + (p1 + p2 * e) * e - y) * side > 0)
            lo = s;
        else
            hi = s;
    }
    return hi;
}

/* Lets what has died away be zero. */
static double settled(double x) {
    return fabs(x) < 1e-30 ? 0 : x;
}

static void add_up(nh_circuit *c, int m, double charge) {
    meter_state *q = &meter_of(c)[m];
    q->sum += charge;
    q->ever += charge;
}

static void count_decline(nh_circuit *c, int m, const stretch *w, nh_time from, nh_time to) {
    meter_state *q = &meter_of(c)[m];
    double p0 = q->p0, p1 = q->p1 * w->scale, p2 = q->p2 * w->scale * w->scale, y0 = q->low;
    if (p0 == 0 && p1 == 0 && p2 == 0 && y0 == 0)
        return;
    double y1 = p0 + (y0 - p0) * w->ef + q->p1 * w->low1 + q->p2 * w->low2;
    double charge = p0 * w->h + q->p1 * w->once + q->p2 * w->twice;
    double i0 = p0 + p1 + p2, i1 = p0 + (p1 + p2 * w->e) * w->e;
    if (is_magnitude(m)) {
        if (i0 * i1 < 0) {
            double e = -p0 / p1, first = p0 * w->tau * -nh_log(e) + p1 * w->tau * (1 - e);
            charge = fabs(first) + fabs(charge - first);
        }
        charge = fabs(charge);
    }
    add_up(c, m, charge);
    y1 = settled(y1);
    q->low = y1;
    int g = gauge_index(m);
    if (g < 0)
        return;
    set_top(c, m, fabs(y1));
    if ((i0 - y0) * (i1 - y1) < 0) {
        /* It turns on the way. How high it can get at most: */
        double base = larger(fabs(y0), fabs(p0));
        double most = smaller(larger(fabs(i0), base), base + (fabs(p1) + fabs(p2) / 2) * w->tau / LAG);
        double over = fabs(i0) - fabs(y0);
        if (over > 0 && fabs(y0) > fabs(p0))
            most = smaller(most, fabs(y0) + over * over * w->tau / (2 * LAG * (fabs(y0) - fabs(p0))));
        if (most + gauge_of(c)[g].tops - (is_alone(g) ? gauge_of(c)[g].tops : q->top) > gauge_of(c)[g].peak * NOTABLE) {
            double s = meeting(p0, p1, p2, w->tau, y0, w->h), e = decay(s / w->tau);
            notice(c, m, p0 + (p1 + p2 * e) * e, after(from, s));
        }
    }
    notice(c, m, y1, to);
}

/* The current goes in a straight line from a to b within h. */
static void count_line(nh_circuit *c, int m, double a, double b, double h, double ef, double charge, nh_time from,
                       nh_time to) {
    meter_state *q = &meter_of(c)[m];
    double y0 = q->low;
    if (a == 0 && b == 0 && y0 == 0 && charge == 0)
        return;
    double rise = (b - a) * LAG / h, k = y0 - a + rise, y1 = b - rise + k * ef;
    if (is_magnitude(m))
        charge = a * b < 0 ? (a * a + b * b) / (2 * fabs(a - b)) * h : fabs(charge);
    add_up(c, m, charge);
    y1 = settled(y1);
    q->low = y1;
    if (gauge_index(m) < 0)
        return;
    set_top(c, m, fabs(y1));
    if ((a - y0) * (b - y1) < 0 && rise / k > 0)
        notice(c, m, a - rise * nh_log(rise / k), after(from, -LAG * nh_log(rise / k)));
    notice(c, m, y1, to);
}

/* ---------------------------------------------------- measurements of nets */

static bool is_active(const nh_circuit *c, int w) {
    const nh_watch_def *d = &nh_design.watch[w];
    return d->kind != NH_CELL || part_of(c)[nh_design.pin[d->index].part].on;
}

/* The slowest way between 30 and 70 % of the supply of the first input. */
static void follow_edge(nh_circuit *c, int k, int p, int net, double from, double to) {
    const nh_net_def *d = &nh_design.net[net];
    net_state *n = &net_of(c)[net];
    double lo = 0.3 * d->swing, hi = 0.7 * d->swing;
    if (((from < lo) == (to < lo) && (from < hi) == (to < hi)) || !is_active(c, d->cell))
        return;
    nh_time at = cluster_of(c)[k].at;
    bool up = to > from;
    double near = up ? lo : hi, far = up ? hi : lo;
    if ((from < near) != (to < near)) {
        n->edge = up ? 1 : -1;
        n->edge_at = at;
        n->edge_more = reach(c, k, p, near, near);
    }
    if ((from < far) != (to < far)) {
        if (n->edge == (up ? 1 : -1)) {
            double length = seconds(n->edge_at, at) + (reach(c, k, p, far, far) - n->edge_more);
            double *slowest = up ? &n->rise : &n->fall;
            *slowest = larger(*slowest, length);
        }
        n->edge = 0;
    }
}

static bool is_near(double v, double nominal) {
    return fabs(v - nominal) <= 0.05 * nominal;
}

/* A supply net has settled when it stayed within 5 % for 1 ms. */
static void follow_supply(nh_circuit *c, int k, int p, int net, nh_time from, nh_time to, double v0, double v1) {
    double nominal = nh_design.net[net].volts;
    net_state *n = &net_of(c)[net];
    if (n->settled_at == NH_NEVER) {
        if (!is_near(v1, nominal)) {
            n->inside = NH_NEVER;
            return;
        }
        if (n->inside == NH_NEVER) {
            double edge = nominal * (v0 < v1 ? 0.95 : 1.05);
            n->inside = is_near(v0, nominal) ? from : after(cluster_of(c)[k].at, reach(c, k, p, edge, edge));
        }
        if (to < n->inside || to - n->inside < NH_MS)
            return;
        n->settled_at = n->inside + NH_MS;
        n->settled_min = n->settled_max = value_at(c, k, p, n->settled_at);
    }
    n->settled_min = smaller(n->settled_min, v1);
    n->settled_max = larger(n->settled_max, v1);
}

static void send_point(nh_circuit *c, int net, nh_time t, double v) {
    net_state *n = &net_of(c)[net];
    if (t > n->traced_until || n->traced_until == NH_NEVER) {
        n->traced_until = t;
        if (!c->silent)
            nh_trace(c, net, t, v);
    }
}

/* Points close enough for straight lines between them. */
static void trace_to(nh_circuit *c, int k, int p, int net, nh_time to) {
    const cluster_state *s = &cluster_of(c)[k];
    net_state *n = &net_of(c)[net];
    double rough = larger(1e-3, 0.005 * (n->max - n->min));
    nh_time from = n->traced_until > s->at ? n->traced_until : s->at;
    if (s->closed) {
        /* The chord over a fifth of tau is off by 1/200 of what is left. */
        double left = fabs(s->off) * decay(seconds(s->at, from) * s->per_tau);
        for (int i = 1; i < 60 && left > rough; i++, left *= 0.8187) {
            nh_time t = after(from, 0.2 * i * s->tau);
            if (t >= to)
                break;
            send_point(c, net, t, value_at(c, k, p, t));
        }
    } else if (s->end != NH_NEVER) {
        double h = seconds(from, to), off = fabs(bow(c, s, p, seconds(s->at, s->end))) * h * h / 4;
        int pieces = off > rough ? (int)smaller(1 + sqrt(off / rough), 32) : 1;
        for (int i = 1; i < pieces; i++) {
            nh_time t = after(from, h * i / pieces);
            send_point(c, net, t, value_at(c, k, p, t));
        }
    }
    send_point(c, net, to, value_at(c, k, p, to));
}

/* Net at position p went from v0 to v1. */
static void follow_net(nh_circuit *c, int k, int p, nh_time from, nh_time to, double v0, double v1, double area) {
    int net = nh_design.net_of[p];
    if (net < 0)
        return;
    net_state *n = &net_of(c)[net];
    n->min = smaller(n->min, v1);
    n->max = larger(n->max, v1);
    n->integral += area;
    if (nh_design.net[net].cell >= 0)
        follow_edge(c, k, p, net, v0, v1);
    if (nh_design.net[net].volts > 0)
        follow_supply(c, k, p, net, from, to, v0, v1);
    for (int i = 0, left = n->windows; left > 0; i++) {
        window_state *w = &c->window[i];
        if (w->open && w->net == net) {
            w->min = smaller(w->min, v1);
            w->max = larger(w->max, v1);
            left--;
        }
    }
    if (n->traced)
        trace_to(c, k, p, net, to);
}

/* The net starts to move. Remembers where, for the worst levels between edges. */
static void leave_level(nh_circuit *c, int p, double v, int way, bool jumped) {
    int net = nh_design.net_of[p];
    if (net < 0 || nh_design.net[net].cell < 0 || way == 0)
        return;
    net_state *n = &net_of(c)[net];
    const watch_state *w = &watch_of(c)[nh_design.net[net].cell];
    bool sure = w->high ? v >= w->up : v <= w->down;
    if (way != n->way || (jumped && sure))
        n->level = v;
    n->way = (int8_t)way;
}

/* How often an input was in doubt and came back without switching. */
static void doubt(nh_circuit *c, int w, double v) {
    watch_state *q = &watch_of(c)[w];
    const nh_watch_def *d = &nh_design.watch[w];
    if (d->kind != NH_CELL || !is_active(c, w))
        return;
    bool sure = q->high ? v >= q->up : v <= q->down;
    if (sure && q->doubt)
        pin_of(c)[d->index].doubtful++;
    q->doubt = !sure;
}

/* What flowed through the protection of a pin: its peak, its charge, and what the
 * slow low-pass makes of it by time t. */
static void count_clamp(pin_state *p, double peak, double charge, double low, nh_time t) {
    p->clamp_amps = larger(p->clamp_amps, peak);
    p->clamp_coulombs += charge;
    p->clamp_low = p->clamp_low * decay(seconds(p->clamp_at, t) * (1 / SLOW_LAG)) + low;
    p->clamp_at = t;
    p->clamp_sustained = larger(p->clamp_sustained, p->clamp_low);
}

/* ------------------------------------------- what the supply cluster is told */

/* Charge announced since the last point of the supply cluster, with what was owed
 * there. */
static double drawn(const tap_state *q, nh_time t) {
    double h = seconds(q->at, t);
    return q->drawn + h * (q->amps + h / 2 * q->slope);
}

/* The part of it that the supply cluster does not know of. */
static double missing(const nh_circuit *c, const tap_state *q, nh_time t) {
    double h = seconds(cluster_of(c)[0].at, t);
    return drawn(q, t) - q->known - q->late - h * (q->assumed + h / 2 * q->assumed_slope);
}

/* What is left of a charge that flows for h seconds with a time constant. */
static double left_of(double charge, double delay, double h) {
    return charge == 0 || delay <= 0 ? 0 : charge * decay(h / delay);
}

/* Charge that leaves within h seconds as the supply cluster knew at its last point,
 * without what was late there. */
static double foreseen(const tap_state *q, double h) {
    return q->known - left_of(q->known, q->known_delay, h) + h * (q->assumed + h / 2 * q->assumed_slope);
}
/* With what it makes up for in that time. */
static double expected(const tap_state *q, double h) {
    return foreseen(q, h) + q->late - left_of(q->late, q->gentle, h);
}

static void count_steps(nh_circuit *c, int k, nh_time to);

/* While the supply cluster rests and everybody takes what is expected, its last
 * point moves along, so that a change counts from the time at which it happens. */
static void supply_follows(nh_circuit *c, nh_time t) {
    cluster_state *s = &cluster_of(c)[0];
    if (!s->rest || t <= s->at)
        return;
    for (int i = 0; i < nh_design.taps; i++) {
        const tap_state *q = &tap_of(c)[i];
        if (q->amps != q->assumed || q->slope != 0 || q->at != s->at)
            return;
    }
    count_steps(c, 0, t);
    for (int i = 0; i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        q->owed = left_of(q->owed, q->delay, seconds(q->at, t));
        q->at = t;
    }
    s->at = t;
}

/* When that part will be as large as the limit. */
static nh_time missing_due(const nh_circuit *c, const tap_state *q) {
    double a = q->amps - q->assumed - q->assumed_slope * seconds(cluster_of(c)[0].at, q->at);
    double b = q->slope - q->assumed_slope, now = missing(c, q, q->at), best = 1e30;
    if (fabs(now) >= q->limit)
        return q->at;
    /* now + a h + b/2 h^2 = +-limit */
    for (int sign = -1; sign <= 1; sign += 2) {
        double rest = now - sign * q->limit, inside = a * a - 2 * b * rest;
        if (inside < 0)
            continue;
        double w = -(a + (a < 0 ? -sqrt(inside) : sqrt(inside)));
        double h1 = b != 0 ? w / b : -1, h2 = w != 0 ? 2 * rest / w : -1;
        best = h1 > 0 ? smaller(best, h1) : best;
        best = h2 > 0 ? smaller(best, h2) : best;
    }
    return after(q->at, best);
}

/* When a supply cluster at rest has to get up for charge that has flowed since, or
 * will soon. */
static nh_time debt_due(const nh_circuit *c, const tap_state *q) {
    double least = NEGLIGIBLE * q->limit, open = least - fabs(missing(c, q, q->at) - q->owed);
    nh_time beat = cluster_of(c)[0].at + NH_MS, t = q->at;
    if (open > 0) {
        if (fabs(q->owed) <= open)
            return NH_NEVER;
        t = after(q->at, -q->delay * nh_log(1 - open / fabs(q->owed)));
    }
    return beat > t ? beat : t;
}

static void set_tap_due(nh_circuit *c, int i) {
    const cluster_state *s = &cluster_of(c)[0];
    const tap_state *q = &tap_of(c)[i];
    nh_time t = s->stale ? NH_NEVER : missing_due(c, q);
    if (!s->stale && s->rest)
        t = earlier(t, debt_due(c, q));
    set_due(c, nh_design.clusters + i, t);
}

static void tap_to(tap_state *q, nh_time t) {
    if (t <= q->at)
        return;
    q->drawn = drawn(q, t);
    q->amps += q->slope * seconds(q->at, t);
    q->owed = left_of(q->owed, q->delay, seconds(q->at, t));
    q->at = t;
}

/* From time t on `amps` more are drawn from a tap, rising by `slope`. Others may
 * already have reported something later. */
static void draw(nh_circuit *c, int i, nh_time t, double amps, double slope, double charge) {
    tap_state *q = &tap_of(c)[i];
    supply_follows(c, t);
    tap_to(q, t);
    double late = seconds(t, q->at);
    q->drawn += charge + late * (amps + late / 2 * slope);
    q->amps += amps + late * slope;
    q->slope += slope;
    set_tap_due(c, i);
}

/* A charge that was just announced flows with this time constant. The current of
 * everything owed is the sum of the single ones, so that a net without any path,
 * which takes hours, does not hold up the others. */
static void owe(tap_state *q, double charge, double delay) {
    double old = fabs(q->owed), more = fabs(charge);
    if (more == 0)
        return;
    delay = larger(delay, q->gentle);
    q->delay = old == 0 ? delay : (old + more) / (old / larger(q->delay, q->gentle) + more / delay);
    q->owed += charge;
}

/* What was announced for the time between two moments. */
static double told(const piece_state *q, nh_time from, nh_time to) {
    double a = seconds(q->at, from), b = seconds(q->at, to);
    return (b - a) * (q->amps + q->slope / 2 * (a + b)) + (from == q->at ? q->lump : 0);
}

/* A cluster announces the current it takes from the tap behind its copy at p, and
 * a charge that decays with the time constant `delay`. */
static void tell(nh_circuit *c, int p, nh_time t, double amps, double slope, double lump, double delay) {
    piece_state *q = &piece_of(c)[p];
    int tap = nh_design.tap_of[p];
    double now = q->amps + q->slope * seconds(q->at, t);
    if (amps != now || slope != q->slope || lump != 0)
        draw(c, tap, t, amps - now, slope - q->slope, lump);
    owe(&tap_of(c)[tap], lump, delay);
    if (fabs(amps - now) * 1e-6 + fabs(lump) > tap_of(c)[tap].limit * 1e-3)
        tap_of(c)[tap].kicks++;
    q->at = t;
    q->amps = amps;
    q->slope = slope;
    q->lump = lump;
}

/* What really was taken up to t replaces what was announced. */
static void settle_rail(nh_circuit *c, int p, nh_time from, nh_time to, double charge) {
    piece_state *q = &piece_of(c)[p];
    double wrong = charge - told(q, from, to);
    if (wrong != 0)
        draw(c, nh_design.tap_of[p], to, 0, 0, wrong);
    if (q->lump != 0)
        tap_of(c)[nh_design.tap_of[p]].owed += wrong; /* what has not flowed yet is not coming any more */
    q->amps += q->slope * seconds(q->at, to);
    q->at = to;
    q->lump = 0;
}

/* ------------------------------------------------------------- closed form */

/* Something with a straight characteristic between a net and a fixed voltage. */
typedef struct branch {
    double siemens, farads;
    double volts;                  /* of the far end */
    double drop;                   /* part of these that turns into heat */
    int amps, heat, across, stage; /* meters, or -1 */
    int rail;                      /* number of the copy behind it, or -1 */
} branch;

static int rail_number(const nh_cluster_def *d, int position) {
    return position ? position - d->at - 1 : -1;
}

/* Everything on the net of a cluster in closed form. */
static int branches(nh_circuit *c, int k, branch *out) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const double *x = x_of(c);
    int n = 0;
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        int far = e->at[0] == d->at ? e->at[1] : e->at[0];
        double value = card_of(c)[e->card];
        bool store = e->kind == NH_CAPACITOR;
        out[n++] = (branch){.siemens = store ? 0 : value,
                            .farads = store ? value : 0,
                            .volts = x[far],
                            .amps = e->amps,
                            .heat = store ? -1 : e->heat,
                            .across = e->volts,
                            .stage = -1,
                            .rail = rail_number(d, far)};
    }
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        int pin = nh_design.cluster_pins[i];
        const nh_pin_def *q = &nh_design.pin[pin];
        path way[3];
        for (int j = 0, count = paths(c, pin, way); j < count; j++)
            out[n++] = (branch){.siemens = way[j].g,
                                .volts = x[way[j].to] + way[j].emf + way[j].drop,
                                .drop = way[j].drop,
                                .amps = way[j].enters ? q->enters : -1,
                                .heat = q->heat,
                                .across = -1,
                                .stage = way[j].what == STAGE ? q->stage : -1,
                                .rail = rail_number(d, way[j].to)};
    }
    return n;
}

/* The current through protection and where it is heading. */
static void watch_guards(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    s->clamped = false;
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        int pin = nh_design.cluster_pins[i];
        pin_state *p = &pin_of(c)[pin];
        p->clamp = p->clamp_next = 0;
        path way[3];
        for (int j = 0, count = p->guard ? paths(c, pin, way) : 0; j < count; j++) {
            if (way[j].what != GUARD)
                continue;
            double u = x_of(c)[way[j].to] + way[j].emf + way[j].drop - s->goal;
            p->clamp = way[j].g * (u - s->off);
            p->clamp_next = way[j].g * u;
            s->clamped = true;
        }
    }
}

/* Sum of exponential currents in the meters of a cluster. */
static void add_shape(nh_circuit *c, int m, double p0, double p1, double p2) {
    if (m < 0)
        return;
    meter_state *q = &meter_of(c)[m];
    q->p0 += p0;
    q->p1 += p1;
    q->p2 += p2;
}

static void clear_shapes(nh_circuit *c, int first, int count) {
    for (int m = first; m < first + count; m++) {
        meter_state *q = &meter_of(c)[m];
        q->p0 = q->p1 = q->p2 = 0;
    }
}

static void bound_shapes(nh_circuit *c, const cluster_state *s, int first, int count) {
    for (int m = first; m < first + count; m++) {
        const meter_state *q = &meter_of(c)[m];
        double base = larger(fabs(q->low), fabs(q->p0)), start = fabs(q->p0 + q->p1 + q->p2);
        double pulse = base + (fabs(q->p1) + fabs(q->p2) / 2) * s->tau * (1 / LAG);
        set_top(c, m, smaller(larger(base, start), pulse));
    }
}

/* Announces an exponential current. A small charge is owed; a large one is told in
 * pieces that are right at their ends. */
static void tell_decline(nh_circuit *c, int k, int p, double steady, double swing) {
    cluster_state *s = &cluster_of(c)[k];
    piece_state *q = &piece_of(c)[p];
    double rest = swing * s->tau, limit = tap_of(c)[nh_design.tap_of[p]].limit;
    if (fabs(rest) <= limit / 8) {
        tell(c, p, s->at, steady, 0, rest, s->tau);
    } else {
        double h = s->tau / 2, first = steady + swing;
        double charge = steady * h + rest * (1 - nh_exp(-0.5));
        tell(c, p, s->at, first, 2 * (charge - first * h) / (h * h), 0, 0);
        s->piece = earlier(s->piece, after(s->at, h));
    }
    q->steady = steady;
    q->swing = rest;
}

/* What has gone through the protection of the pins. */
static void count_guards(nh_circuit *c, int k, const stretch *w, nh_time to) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        pin_state *p = &pin_of(c)[nh_design.cluster_pins[i]];
        if (p->guard == 0)
            continue;
        double last = fabs(p->clamp_next), more = (fabs(p->clamp) - last) * w->scale;
        double ef = decay(w->h * (1 / SLOW_LAG));
        double low = last * (1 - ef) + more * lagged(w->tau, w->e, ef, w->h, SLOW_LAG);
        count_clamp(p, larger(last + more, last + more * w->e), last * w->h + more * w->tau * (1 - w->e), low, to);
    }
}

static void count_closed(nh_circuit *c, int k, nh_time to) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    nh_time from = s->counted;
    if (to <= from)
        return;
    stretch w = stretch_of(s, from, to);
    double v0 = s->goal + s->off * w.scale, v1 = s->goal + s->off * w.scale * w.e;
    for (int m = d->meters; m < d->meters + d->summed; m++)
        count_decline(c, m, &w, from, to);
    int source = nh_design.meters + 2 * nh_design.net_of[d->at];
    count_decline(c, source, &w, from, to);
    count_decline(c, source + 1, &w, from, to);
    for (int m = d->meters + d->summed; m < d->meters + d->meter_count - d->rails; m++) {
        const meter_state *q = &meter_of(c)[m];
        part_state *part = &part_of(c)[nh_design.meter[m].part];
        double first = fabs(q->p0 + q->p1 * w.scale), last = fabs(q->p0 + q->p1 * w.scale * w.e);
        part->peak_volts = larger(part->peak_volts, larger(first, last));
    }
    follow_net(c, k, d->at, from, to, v0, v1, s->goal * w.h + s->off * w.once);
    for (int p = d->at + 1; p < d->at + 1 + d->rails; p++)
        over_of(c)[p] = larger(over_of(c)[p], larger(v0, v1) - x_of(c)[p]);
    for (int i = d->watches; i < d->watches + d->watch_count; i++)
        doubt(c, i, v1);
    if (s->clamped)
        count_guards(c, k, &w, to);
    s->counted = to;
}

/* ---------------------------------------------------------------- watches */

/* Levels of a watch while the nodes of its cluster have the values v. */
static void levels(const nh_circuit *c, int w, const double *v, nh_time t, double *up, double *down) {
    const nh_watch_def *d = &nh_design.watch[w];
    double low = v[d->ground], supply = v[d->supply] - low;
    if (d->kind == NH_ENABLE) {
        double volts = param_at(c, nh_design.element[d->index].param + 6, t);
        *up = volts > 0 ? low + volts : -ALWAYS;
        *down = volts > 0 ? low + 0.9 * volts : -ALWAYS;
        return;
    }
    if (d->up_ratio != 0 && supply < DEAD_VOLTS) {
        *up = *down = ALWAYS;
        return;
    }
    *up = low + d->up_ratio * supply + d->up_volts;
    *down = smaller(*up, low + d->down_ratio * supply + d->down_volts);
}

static bool switches(const watch_state *q, double v, double up, double down) {
    return q->high ? v <= down && v < up : v >= up;
}

/* Seconds after the last point until a voltage gets to the level at which a watch
 * switches, not before `from`; or -1. In a step the levels go from up0 and down0 to
 * those of the watch. */
static double cross_at(const nh_circuit *c, int k, int at, const watch_state *q, double up0, double down0,
                       double from) {
    const cluster_state *s = &cluster_of(c)[k];
    double x = x_of(c)[at];
    if (!s->closed && s->end != NH_NEVER) {
        double h = seconds(s->at, s->end), curve = bow(c, s, at, h);
        double sign = q->high ? -1 : 1, level = q->high ? down0 : up0, last = q->high ? q->down : q->up;
        double slope = (y_of(c)[at] - x - (last - level)) / h - h * curve;
        return first_rise(sign * (x - level), sign * slope, sign * curve, from, h);
    }
    double now = s->closed ? s->goal + s->off * decay(from * s->per_tau) : x;
    if (switches(q, now, q->up, q->down))
        return from;
    bool will = s->closed && switches(q, s->goal, q->up, q->down);
    return will ? larger(from, reach(c, k, at, up0, q->high ? q->down : q->up)) : -1;
}

/* Finds out when the watches of a cluster are going to switch, from time t on.
 * Returns the first of these moments. */
static nh_time aim(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    const double *x = x_of(c), *y = s->closed || s->end == NH_NEVER ? x : y_of(c);
    nh_time first = NH_NEVER;
    for (int i = d->watches; i < d->watches + d->watch_count; i++) {
        watch_state *q = &watch_of(c)[i];
        q->cross = NH_NEVER;
        if (!is_active(c, i))
            continue;
        double up, down;
        levels(c, i, x, t, &up, &down);
        levels(c, i, y, t, &q->up, &q->down);
        double wait = cross_at(c, k, nh_design.watch[i].at, q, up, down, seconds(s->at, t));
        if (wait >= 0)
            q->cross = earlier(after(s->at, wait), s->end);
        first = earlier(first, q->cross);
    }
    return first;
}

/* When the protection of a pin starts or stops to conduct in closed form. With
 * `now` those whose time that is do it. */
static nh_time find_bend(nh_circuit *c, int k, nh_time now) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    const double *x = x_of(c);
    nh_time first = NH_NEVER;
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        int pin = nh_design.cluster_pins[i];
        const nh_pin_def *q = &nh_design.pin[pin];
        pin_state *p = &pin_of(c)[pin];
        double floor = x[q->low] - GUARD_VOLTS, ceiling = x[q->guard_supply ? q->high : q->low] + q->ceiling, level;
        int next;
        if (p->guard < 0 ? s->goal > floor : q->guard_low && p->guard == 0 && s->goal < floor) {
            level = floor;
            next = p->guard < 0 ? 0 : -1;
        } else if (p->guard > 0 ? s->goal < ceiling
                                : (q->guard_supply || q->guard_fixed) && p->guard == 0 && s->goal > ceiling) {
            level = ceiling;
            next = p->guard > 0 ? 0 : 1;
        } else {
            continue;
        }
        nh_time t = after(s->at, reach(c, k, d->at, level, level));
        if (t <= s->at)
            t = s->at + 1;
        if (t == now)
            p->guard = (int8_t)next;
        first = earlier(first, t);
    }
    return first;
}

static void set_cluster_due(nh_circuit *c, int k, nh_time crossing) {
    const cluster_state *s = &cluster_of(c)[k];
    nh_time t = earlier(crossing, s->end);
    set_due(c, k, s->closed ? earlier(t, earlier(s->bend, s->piece)) : t);
}

/* Protection that has to conduct, or not, at the present voltages. `late` as in
 * guard_at(): what it passes in the wrong direction is half of that in amperes,
 * and must be less than any leakage. */
#define LATE 1e-12
static bool settle_guards(nh_circuit *c, int k, const double *v, double late) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    bool moved = false;
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        int pin = nh_design.cluster_pins[i];
        const nh_pin_def *q = &nh_design.pin[pin];
        pin_state *p = &pin_of(c)[pin];
        if (!q->guard_low)
            continue;
        int guard = guard_at(q, p->guard, v[q->at], v[q->low], v[q->high], late);
        moved |= guard != p->guard;
        p->guard = (int8_t)guard;
    }
    return moved;
}

static void plan_closed(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double *x = x_of(c);
    settle_guards(c, k, x, LATE);
    branch b[d->element_count + 3 * d->pin_count + 1];
    int n = branches(c, k, b), net = nh_design.net_of[d->at], source = nh_design.meters + 2 * net;
    double siemens = leak_of(c)[d->at], farads = farads_of(c)[d->at], amps = 0;
    const injection_state *in = &injection_of(c)[net];
    if (in->what.kind == NH_INJ_SOURCE)
        b[n++] = (branch){.siemens = in->siemens,
                          .volts = in->what.volts,
                          .amps = source,
                          .heat = -1,
                          .across = -1,
                          .stage = -1,
                          .rail = -1};
    for (int i = 0; i < n; i++) {
        siemens += b[i].siemens;
        farads += b[i].farads;
        amps += b[i].siemens * b[i].volts;
    }
    farads = at_least(farads, LEAST_FARADS);
    s->goal = amps / siemens;
    s->off = x[d->at] - s->goal;
    s->tau = farads / siemens;
    s->per_tau = siemens / farads;
    leave_level(c, d->at, x[d->at], s->off > 0 ? -1 : s->off < 0, s->jumped);
    s->jumped = false;

    double steady[d->rails + 1], swing[d->rails + 1], direct[d->rails + 1];
    for (int i = 0; i < d->rails; i++)
        steady[i] = swing[i] = direct[i] = 0;
    clear_shapes(c, d->meters, d->meter_count - d->rails);
    clear_shapes(c, source, 2);
    for (int i = 0; i < n; i++) {
        double w = b[i].volts - s->goal, i0 = b[i].siemens * w;
        double i1 = (b[i].farads * s->per_tau - b[i].siemens) * s->off, w0 = w - b[i].drop;
        add_shape(c, b[i].amps, i0, i1, 0);
        add_shape(c, b[i].heat, i0 * w0, i1 * w0 - i0 * s->off, -i1 * s->off);
        add_shape(c, b[i].across, w, -s->off, 0);
        add_shape(c, b[i].stage, i0, i1, 0);
        if (b[i].rail >= 0) {
            steady[b[i].rail] += i0;
            swing[b[i].rail] += i1;
            direct[b[i].rail] += b[i].siemens;
        }
        if (b[i].amps == source)
            add_shape(c, source + 1, s->goal * i0, s->goal * i1 + s->off * i0, s->off * i1);
    }
    bound_shapes(c, s, d->meters, d->summed);
    bound_shapes(c, s, source, 1);
    watch_guards(c, k);
    s->piece = NH_NEVER;
    for (int i = 0; i < d->rails; i++) {
        tell_decline(c, k, d->at + 1 + i, steady[i], swing[i]);
        piece_state *q = &piece_of(c)[d->at + 1 + i];
        q->at_once = direct[i];
        q->later = direct[i] * (1 - direct[i] / siemens);
        q->delay = s->tau;
        q->until = ALWAYS;
    }
    s->bend = find_bend(c, k, NH_NEVER);
    set_cluster_due(c, k, aim(c, k, s->at));
}

/* ------------------------------------------------------------------ steps */

static double source_volts(const injection_state *in, nh_time t) {
    if (in->what.kind != NH_INJ_SINE)
        return in->what.volts;
    double turns = seconds(in->start, t) * in->what.hertz;
    return in->what.volts + in->what.amplitude * nh_sin_turns(turns - (double)(int64_t)turns);
}

/* A source is or was injected into this net and is still felt in its meters. */
static bool is_fed(const nh_circuit *c, int net) {
    int m = nh_design.meters + 2 * net;
    return net >= 0 && (injection_of(c)[net].what.kind != NH_INJ_NONE || reading_of(c)[m] != 0 ||
                        meter_of(c)[m].low != 0 || meter_of(c)[m].last != 0 || meter_of(c)[m + 1].last != 0);
}

/* Voltage of a supply node at a time that may lie beyond what is computed. */
static double supply_ahead(const nh_circuit *c, int tap, nh_time t) {
    const cluster_state *s = &cluster_of(c)[0];
    int p = nh_design.tap[tap].at;
    double x = x_of(c)[p];
    if (s->rest || s->order == 0 || !s->stale)
        return value_at(c, 0, p, t);
    /* Only as fast as both of the last steps went, or noise would feed itself. */
    double x1 = x1_of(c)[p], slope = (x - x1) / s->span1;
    double before = s->order > 1 ? (x1 - x2_of(c)[p]) / s->span2 : 0;
    slope = slope * before <= 0 ? 0 : fabs(before) < fabs(slope) ? before : slope;
    double move = slope * seconds(s->at, t), most = 2 * c->band;
    return x + (move > most ? most : move < -most ? -most : move);
}

/* Continues the parabola through the last three points. */
static void forecast(const nh_circuit *c, int k, double h, double *out) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    const double *x = x_of(c) + d->at, *x1 = x1_of(c) + d->at, *x2 = x2_of(c) + d->at;
    double per1 = s->order > 0 ? 1 / s->span1 : 0, per2 = s->order > 1 ? 1 / s->span2 : 0;
    double curve = s->order > 1 ? h * (h + s->span1) / (s->span1 + s->span2) : 0;
    for (int i = 0; i < d->nodes + d->coils; i++) {
        double slope = (x[i] - x1[i]) * per1;
        out[i] = x[i] + h * slope + curve * (slope - (x1[i] - x2[i]) * per2);
    }
}

/* Adds pins, loads and injections to a cluster that is about to be solved: what
 * leads to a fixed voltage as a sum for each node, the rest as ties. */
static void lump(nh_circuit *c, int k, nh_time end, double *siemens, double *amps, double *leads) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    const double *y = y_of(c);
    nh_line *tie = tie_of(c);
    for (int i = d->ties; i < d->ties + d->tie_count; i++) {
        const nh_tie_def *t = &nh_design.tie[i];
        int load = nh_design.pin[t->pin].load;
        tie[i] = (nh_line){0, 0};
        if (load >= 0 && nh_design.load[load].tie == i)
            tie[i] = nh_fade(load_of(c)[load].asked, 1 / LOAD_VOLTS, y[t->from] - y[t->to], &load_of(c)[load].zone);
    }
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        int pin = nh_design.cluster_pins[i], node = nh_design.pin[pin].at - d->at;
        path way[3];
        for (int j = 0, count = paths(c, pin, way); j < count; j++) {
            double volts = way[j].emf + way[j].drop;
            if (way[j].tie >= 0) {
                tie[way[j].tie].g += way[j].g;
                tie[way[j].tie].k -= way[j].g * volts;
            } else if (way[j].to != nh_design.pin[pin].at) {
                int rail = way[j].to - d->at - d->nodes - d->coils;
                siemens[node] += way[j].g;
                amps[node] += way[j].g * (y[way[j].to] + volts);
                if (way[j].to && rail >= 0)
                    leads[node * d->rails + rail] += way[j].g;
            }
        }
    }
    for (int i = 0; c->injections && i < d->nodes; i++) {
        int net = nh_design.net_of[d->at + i];
        const injection_state *in = net < 0 ? 0 : &injection_of(c)[net];
        if (!in || in->what.kind == NH_INJ_NONE)
            continue;
        if (in->what.kind == NH_INJ_DISCHARGE) {
            double g = s->rate * in->what.farads / (1 + s->rate * in->what.farads / in->siemens);
            siemens[i] += g;
            amps[i] += g * in->inner + s->back * in->took * g / (s->rate * in->what.farads);
        } else {
            siemens[i] += in->siemens;
            amps[i] += in->siemens * source_volts(in, end);
        }
    }
    for (int i = 0; k == 0 && i < nh_design.taps; i++) {
        const tap_state *q = &tap_of(c)[i];
        int node = nh_design.tap[i].at - d->at;
        siemens[node] += s->rate * q->answer;
        amps[node] -= s->rate * q->step - s->back * q->last;
    }
}

/* Loads that have to fade, or not, at the end of the step. */
static bool settle_loads(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const double *y = y_of(c);
    bool moved = false;
    for (int i = d->ties; i < d->ties + d->tie_count; i++) {
        const nh_tie_def *t = &nh_design.tie[i];
        int load = nh_design.pin[t->pin].load;
        if (load < 0 || nh_design.load[load].tie != i || load_of(c)[load].asked == 0)
            continue;
        moved |= nh_sink_zone(1 / LOAD_VOLTS, y[t->from] - y[t->to]) != load_of(c)[load].zone;
    }
    return moved;
}

/* Currents of pins, loads and injections at the end of the step. */
static void read_pins(nh_circuit *c, int k, nh_time end) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    const double *y = y_of(c);
    double *next = reading_next_of(c);
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        int pin = nh_design.cluster_pins[i];
        const nh_pin_def *q = &nh_design.pin[pin];
        pin_state *p = &pin_of(c)[pin];
        p->clamp_next = 0;
        path way[3];
        for (int j = 0, count = paths(c, pin, way); j < count; j++) {
            double u = y[way[j].to] + way[j].emf - y[q->at], amps = way[j].g * (u + way[j].drop);
            if (way[j].to == q->at)
                continue;
            next[q->heat] += amps * u;
            if (way[j].enters)
                next[q->enters] += amps;
            if (way[j].draw >= 0)
                next[way[j].draw] += amps;
            if (way[j].what == STAGE)
                next[q->stage] += amps;
            else if (way[j].what == GUARD)
                p->clamp_next = fabs(amps);
        }
    }
    for (int i = d->ties; i < d->ties + d->tie_count; i++) {
        const nh_tie_def *t = &nh_design.tie[i];
        int load = nh_design.pin[t->pin].load;
        if (load < 0 || nh_design.load[load].tie != i)
            continue;
        double v = y[t->from] - y[t->to], amps = tie_of(c)[i].g * v + tie_of(c)[i].k;
        next[nh_design.load[load].heat] += amps * v;
        if (nh_design.load[load].amps >= 0)
            next[nh_design.load[load].amps] += amps;
    }
    for (int i = 0; i < d->nodes; i++) {
        int net = nh_design.net_of[d->at + i], m = nh_design.meters + 2 * net;
        if (!is_fed(c, net))
            continue;
        injection_state *in = &injection_of(c)[net];
        double v = y[d->at + i], amps = 0;
        if (in->what.kind == NH_INJ_DISCHARGE) {
            double g = s->rate * in->what.farads / (1 + s->rate * in->what.farads / in->siemens);
            double into = g * (v - in->inner) - s->back * in->took * g / (s->rate * in->what.farads);
            in->inner_next = v - into / in->siemens;
            in->took_next = in->what.farads * (in->inner_next - in->inner);
        } else if (in->what.kind == NH_INJ_SOURCE) {
            amps = in->siemens * (source_volts(in, end) - v);
        }
        next[m] = amps;
        next[m + 1] = amps * v;
    }
}

/* Integrals over the step by the same formula as the voltages, so that charge is
 * conserved to the last digit. */
static void add_steps(nh_circuit *c, const cluster_state *s, int first, int count) {
    double per_rate = 1 / s->rate;
    for (int m = first; m < first + count; m++) {
        meter_state *q = &meter_of(c)[m];
        q->step = (reading_next_of(c)[m] + s->back * q->last) * per_rate;
    }
}

/* A step showed how the current answers the voltage of the tap: by `after` at its
 * end, which makes `h` times that of charge. */
static void set_answer(piece_state *q, double at_once, double after, double h) {
    after = larger(after, 0);
    q->at_once = larger(at_once, after);
    q->later = after;
    q->delay = q->at_once > after ? after * h / (q->at_once - after) : ALWAYS;
    q->until = h;
}

/* Solves cluster k for the time `end`. False when there is no solution. With
 * `hold` the supplies stay where they are at its last point. */
static bool solve(nh_circuit *c, int k, nh_time end, bool euler, bool hold, const double *guess) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double h = seconds(s->at, end), r = euler ? 0 : h / s->span1;
    s->rate = (1 + 2 * r) / (1 + r) / h;
    s->back = r * r / (1 + r) / h;
    int unknown = d->nodes + d->coils, all = unknown + d->rails;
    double past[all + 1], siemens[d->nodes + 1], amps[d->nodes + 1], leads[d->nodes * d->rails + 1];
    double at_once[d->rails + 1], after[d->rails + 1];
    double *y = y_of(c) + d->at;
    const double *x = x_of(c) + d->at, *x1 = x1_of(c) + d->at;
    for (int i = 0; i < unknown; i++)
        y[i] = guess[i];
    for (int i = unknown; i < all; i++)
        y[i] = supply_ahead(c, nh_design.tap_of[d->at + i], hold ? s->at : end);
    for (int i = 0; i < all; i++)
        past[i] = s->rate * x[i] + s->back * (x[i] - x1[i]);
    if (s->moving)
        follow_ramps(c, k, end);
    nh_step step = {.rate = s->rate,
                    .back = s->back,
                    .per_span = s->order ? 1 / s->span1 : 0,
                    .past = past,
                    .siemens = siemens,
                    .amps = amps,
                    .leads = leads,
                    .ties = tie_of(c) + d->ties,
                    .card = card_of(c) + d->card,
                    .inner = inner_of(c) + d->stores,
                    .took = took_of(c) + d->stores,
                    .y = y,
                    .inner_next = inner_next_of(c) + d->stores,
                    .took_next = took_next_of(c) + d->stores,
                    .meters = reading_next_of(c) + d->meters,
                    .at_once = at_once,
                    .after = after};
    bool moved = true;
    for (int i = 0; moved && i < NH_ROUNDS; i++) {
        for (int j = 0; j < d->nodes; j++) {
            siemens[j] = leak_of(c)[d->at + j] + s->rate * farads_of(c)[d->at + j];
            amps[j] = farads_of(c)[d->at + j] * past[j];
        }
        for (int j = 0; j < d->nodes * d->rails; j++)
            leads[j] = 0;
        lump(c, k, end, siemens, amps, leads);
        if (!d->solve(&step))
            return false;
        c->solves++;
        moved = settle_guards(c, k, y_of(c), i < NH_ROUNDS / 2 ? LATE : 1e-6);
        moved |= settle_loads(c, k);
    }
    double sum = 0;
    for (int i = 0; i < unknown; i++)
        sum += fabs(y[i]);
    if (moved || !(sum < 1e12))
        return false;
    read_pins(c, k, end);
    for (int i = 0; i < d->rails; i++)
        set_answer(&piece_of(c)[d->at + unknown + i], at_once[i], after[i], 1 / s->rate);
    add_steps(c, s, d->meters, d->meter_count);
    for (int i = 0; i < d->nodes; i++)
        if (is_fed(c, nh_design.net_of[d->at + i]))
            add_steps(c, s, nh_design.meters + 2 * nh_design.net_of[d->at + i], 2);
    return true;
}

static double coil_ohms(const nh_circuit *c, int position) {
    const nh_coil *coil = (const nh_coil *)(card_of(c) + nh_design.element[nh_design.coil_at[position]].card);
    return coil->dcr;
}

/* Charge that a cluster takes within h seconds for each volt by which its supply
 * rises, F. */
static double answer(const piece_state *q, double h) {
    if (h >= q->until)
        return h * q->later;
    double slow = q->until < ALWAYS ? 0 : q->later;
    return h * (slow + (q->at_once - slow) * q->delay / (h + q->delay));
}

/* How far the solution is from the forecast, as a share of what is tolerated. */
static double miss(const nh_circuit *c, int k, const double *guess) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const double *y = y_of(c) + d->at;
    double absolute = k ? c->absolute : 200e-6, relative = k ? c->relative : 0.05e-2, worst = 0;
    for (int i = 0; i < d->nodes + d->coils; i++) {
        double ohms = i < d->nodes ? 1 : coil_ohms(c, d->at + i);
        double off = ohms * fabs(y[i] - guess[i]) / (absolute + relative * ohms * fabs(y[i]));
        worst = off > worst || off != off ? off : worst;
    }
    return worst;
}

/* A sine needs points, and a spark small steps however smooth it looks. */
static double longest_step(const nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    double most = k ? REST_SECONDS : 1e-3;
    for (int i = 0; c->injections && i < d->nodes; i++) {
        int net = nh_design.net_of[d->at + i];
        const injection_state *in = net < 0 ? 0 : &injection_of(c)[net];
        if (in && in->what.kind == NH_INJ_SINE)
            most = smaller(most, 1 / (16 * in->what.hertz));
        if (in && in->what.kind == NH_INJ_DISCHARGE)
            most = smaller(most, in->what.farads / (50 * in->siemens));
    }
    return most;
}

/* Voltage of a tap at time t with which the cluster of a copy reckons. */
static double thought(const nh_circuit *c, int p, nh_time t) {
    const cluster_state *s = &cluster_of(c)[nh_design.cluster_of[p]];
    double x = x_of(c)[p];
    if (s->closed || s->end == NH_NEVER || t <= s->at)
        return x;
    double y = y_of(c)[p];
    return t < s->end ? x + (y - x) * seconds(s->at, t) / seconds(s->at, s->end) : y;
}

/* Charge expected to leave the supply cluster until `end`. The others learn the new
 * voltage only afterwards. What they will answer is taken into account at once and
 * owed to them until then, or else a strong transistor and a supply behind a weak
 * capacitor would throw a charge to and fro for ever. */
static void reckon(nh_circuit *c, nh_time end) {
    double h = seconds(cluster_of(c)[0].at, end);
    for (int i = 0; i < nh_design.taps; i++) {
        const nh_tap_def *d = &nh_design.tap[i];
        tap_state *q = &tap_of(c)[i];
        q->step = expected(q, h);
        q->answer = 0;
        for (int j = d->copies; j < d->copies + d->copy_count; j++) {
            int p = nh_design.tap_copies[j];
            double farads = answer(&piece_of(c)[p], h);
            q->answer += farads;
            q->step -= farads * thought(c, p, end);
        }
    }
}

/* Solves one step ahead, as long as accuracy allows but not beyond `limit`. */
static void step_ahead(nh_circuit *c, int k, nh_time limit) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double guess[d->nodes + d->coils + 1];
    bool first = s->order == 0;
    double wanted = first ? TICK : smaller(s->step, longest_step(c, k));
    limit = earlier(limit, s->corner);
    for (;;) {
        nh_time end = earlier(within(s->at, wanted), limit);
        double h = seconds(s->at, end);
        forecast(c, k, h, guess);
        if (k == 0)
            reckon(c, end);
        bool solved = solve(c, k, end, first, false, guess);
        double off = !solved ? 1e30 : first ? 0 : miss(c, k, guess);
        if (solved && (off <= 1 || end - s->at == 1)) {
            s->end = end;
            double power = s->order > 1 ? -1.0 / 3 : -0.5, most = s->fresh < 4 ? 10 : 2;
            double grow = off > 0 ? 0.9 * nh_exp(power * nh_log(off)) : most;
            grow = grow > most ? most : grow < 0.3 ? 0.3 : grow;
            if (first)
                s->step = s->start;
            else
                s->step = end == limit && h * grow < wanted ? wanted : h * grow;
            if (s->fresh == 1)
                s->start = at_least(h * smaller(grow, 2), 2 * TICK);
            return;
        }
        if (end - s->at == 1) {
            no_solution(c, k);
            return;
        }
        double power = s->order > 1 ? -1.0 / 3 : -0.5;
        double shrink = solved ? 0.9 * nh_exp(power * nh_log(off)) : 0.2;
        wanted = h * (shrink > 0.7 ? 0.7 : shrink < 0.05 ? 0.05 : shrink);
    }
}

static void count_step(nh_circuit *c, int m, double a, double b, double whole, double h, double ef, nh_time from,
                       nh_time to) {
    double now = reading_of(c)[m], first = now, last = now, charge = now * h;
    if (whole > 0) {
        /* The charge taken up runs along a parabola to what the step took. */
        double rise = reading_next_of(c)[m] - now, more = meter_of(c)[m].step - now * whole;
        first = now + rise * a;
        last = now + rise * b;
        charge = now * h + more * (b - a) * (a + b);
    }
    count_line(c, m, first, last, h, ef, charge, from, to);
}

/* Measures a cluster that is solved in steps, or rests, up to a time that is not
 * after the end of its step. */
static void count_steps(nh_circuit *c, int k, nh_time to) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    nh_time from = s->counted;
    if (to <= from)
        return;
    double whole = s->end == NH_NEVER ? 0 : seconds(s->at, s->end), h = seconds(from, to), ef = decay(h * (1 / LAG));
    double a = whole > 0 ? seconds(s->at, from) / whole : 0, b = whole > 0 ? seconds(s->at, to) / whole : 0;
    b = to == s->end ? 1 : b;
    for (int m = d->meters; m < d->meters + d->summed; m++)
        count_step(c, m, a, b, whole, h, ef, from, to);
    for (int m = d->meters + d->summed; m < d->meters + d->meter_count - d->rails; m++) {
        double now = reading_of(c)[m], rise = whole > 0 ? reading_next_of(c)[m] - now : 0;
        part_state *part = &part_of(c)[nh_design.meter[m].part];
        part->peak_volts = larger(part->peak_volts, larger(fabs(now + rise * a), fabs(now + rise * b)));
    }
    for (int p = d->at; p < d->at + d->nodes; p++) {
        int net = nh_design.net_of[p];
        if (net < 0)
            continue;
        double v0 = value_at(c, k, p, from), v1 = value_at(c, k, p, to), area = v0 * h;
        if (whole > 0)
            area = (v0 + v1 + 4 * value_at(c, k, p, from + (to - from) / 2)) / 6 * h;
        follow_net(c, k, p, from, to, v0, v1, area);
        for (int m = nh_design.meters + 2 * net; is_fed(c, net) && m < nh_design.meters + 2 * net + 2; m++)
            count_step(c, m, a, b, whole, h, ef, from, to);
    }
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        int pin = nh_design.cluster_pins[i];
        const nh_pin_def *q = &nh_design.pin[pin];
        pin_state *p = &pin_of(c)[pin];
        if (q->supplied) {
            p->over = larger(p->over, value_at(c, k, q->at, from) - value_at(c, k, q->high, from));
            p->over = larger(p->over, value_at(c, k, q->at, to) - value_at(c, k, q->high, to));
        }
        if (p->clamp == 0 && (whole == 0 || p->clamp_next == 0))
            continue;
        double first = p->clamp + (whole > 0 ? (p->clamp_next - p->clamp) * a : 0);
        double last = p->clamp + (whole > 0 ? (p->clamp_next - p->clamp) * b : 0);
        double e = decay(h * (1 / SLOW_LAG)), rise = (last - first) * SLOW_LAG / h;
        count_clamp(p, larger(first, last), (first + last) / 2 * h, last - rise - (first - rise) * e, to);
    }
    for (int i = d->watches; i < d->watches + d->watch_count; i++)
        doubt(c, i, value_at(c, k, nh_design.watch[i].at, to));
    s->counted = to;
}

static void accept_readings(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int m = d->meters; m < d->meters + d->meter_count; m++) {
        reading_of(c)[m] = reading_next_of(c)[m];
        meter_of(c)[m].last = meter_of(c)[m].step;
    }
    for (int i = 0; i < d->nodes; i++) {
        int net = nh_design.net_of[d->at + i], first = nh_design.meters + 2 * net;
        for (int m = first; is_fed(c, net) && m < first + 2; m++) {
            reading_of(c)[m] = reading_next_of(c)[m];
            meter_of(c)[m].last = meter_of(c)[m].step;
        }
    }
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        pin_state *p = &pin_of(c)[nh_design.cluster_pins[i]];
        p->clamp = p->clamp_next;
    }
}

/* The end of the step solved ahead becomes the last point. */
static void accept(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    count_steps(c, k, s->end);
    double *x = x_of(c), *x1 = x1_of(c), *x2 = x2_of(c);
    const double *y = y_of(c);
    s->still = true;
    for (int p = d->at; p < d->at + d->nodes + d->coils + d->rails; p++) {
        double move = y[p] - x[p];
        if (p < d->at + d->nodes) {
            s->still &= fabs(move) < NH_STILL;
            leave_level(c, p, x[p], move > NH_STILL ? 1 : move < -NH_STILL ? -1 : 0, s->fresh == 0);
        } else if (p < d->at + d->nodes + d->coils) {
            s->still &= fabs(move) * coil_ohms(c, p) < NH_STILL;
        }
        x2[p] = x1[p];
        x1[p] = x[p];
        x[p] = y[p];
    }
    for (int i = d->stores; i < d->stores + d->store_count; i++) {
        /* What a spark has disconnected keeps its charge. */
        if (c->injections && card_of(c)[nh_design.element[nh_design.store[i]].card] == 0)
            continue;
        inner_of(c)[i] = inner_next_of(c)[i];
        took_of(c)[i] = took_next_of(c)[i];
    }
    for (int i = 0; i < d->nodes; i++) {
        int net = nh_design.net_of[d->at + i];
        if (net < 0 || injection_of(c)[net].what.kind != NH_INJ_DISCHARGE)
            continue;
        injection_of(c)[net].inner = injection_of(c)[net].inner_next;
        injection_of(c)[net].took = injection_of(c)[net].took_next;
    }
    accept_readings(c, k);
    for (int i = 0; k == 0 && i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        q->last = q->step + q->answer * x[nh_design.tap[i].at];
        q->lost += q->last;
    }
    s->span2 = s->span1;
    s->span1 = seconds(s->at, s->end);
    s->at = s->end;
    s->end = NH_NEVER;
    s->order += s->order < 2;
    s->fresh++;
}

/* Lets the points before the last one lie on a level line, on which a cluster
 * that rested goes on when its surroundings move a little. */
static void flatten(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double *x = x_of(c), *x1 = x1_of(c), *x2 = x2_of(c);
    for (int p = d->at; p < d->at + d->nodes + d->coils + d->rails; p++)
        x1[p] = x2[p] = x[p];
    for (int i = d->stores; i < d->stores + d->store_count; i++)
        took_of(c)[i] = 0;
    for (int m = d->meters; m < d->meters + d->meter_count; m++)
        meter_of(c)[m].last = reading_of(c)[m] * s->span1;
    for (int i = 0; i < d->nodes; i++) {
        int net = nh_design.net_of[d->at + i];
        for (int m = nh_design.meters + 2 * net; is_fed(c, net) && m < nh_design.meters + 2 * net + 2; m++)
            meter_of(c)[m].last = reading_of(c)[m] * s->span1;
    }
    for (int i = 0; k == 0 && i < nh_design.taps; i++)
        tap_of(c)[i].last = tap_of(c)[i].assumed * s->span1;
    s->span2 = s->span1;
    s->order = 2;
}

/* Voltage of a supply node at the end of its step solved ahead. */
static double supply_goal(const nh_circuit *c, int tap) {
    return value_at(c, 0, nh_design.tap[tap].at, NH_NEVER);
}

/* Whether a cluster that hardly moves stays where it is while the supplies stay
 * where they are now. If so its meters show the currents that go on for ever. */
static bool rests(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    if (!s->still || s->moving || s->driven || s->order == 0)
        return false;
    for (int p = d->at + d->nodes + d->coils; p < d->at + d->nodes + d->coils + d->rails; p++) {
        int tap = nh_design.tap_of[p];
        if (fabs(supply_goal(c, tap) - supply_ahead(c, tap, s->at)) > c->band / 2)
            return false;
    }
    if (s->skipped < s->patience) {
        s->skipped++;
        return false;
    }
    for (int i = 0; k == 0 && i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        double soon = q->known - left_of(q->known, q->known_delay, 1e-3);
        if (q->assumed_slope != 0 || fabs(soon) + fabs(q->late) > NEGLIGIBLE * q->limit)
            return false;
        q->step = REST_SECONDS * q->assumed;
        q->answer = 0;
    }
    double *x = x_of(c) + d->at;
    const double *y = y_of(c) + d->at;
    bool quiet = solve(c, k, after(s->at, REST_SECONDS), true, true, x);
    for (int i = 0; quiet && i < d->nodes + d->coils; i++)
        quiet = fabs(y[i] - x[i]) * (i < d->nodes ? 1 : coil_ohms(c, d->at + i)) < NH_STILL;
    s->skipped = 0;
    s->patience = quiet ? 0 : s->patience < MOST_PATIENCE ? 2 * s->patience + 1 : MOST_PATIENCE;
    if (!quiet)
        return false;
    accept_readings(c, k);
    for (int i = d->nodes + d->coils; i < d->nodes + d->coils + d->rails; i++)
        x[i] = y[i];
    return true;
}

static void bound_meter(nh_circuit *c, int m, bool resting) {
    double most = larger(fabs(meter_of(c)[m].low), fabs(reading_of(c)[m]));
    set_top(c, m, resting ? most : larger(most, fabs(reading_next_of(c)[m])));
}

/* Limits what the meters of a cluster can show until it is planned again. */
static void bound_steps(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    bool resting = cluster_of(c)[k].end == NH_NEVER;
    for (int m = d->meters; m < d->meters + d->summed; m++)
        bound_meter(c, m, resting);
    for (int i = 0; i < d->nodes; i++)
        if (is_fed(c, nh_design.net_of[d->at + i]))
            bound_meter(c, nh_design.meters + 2 * nh_design.net_of[d->at + i], resting);
}

/* Meter of what cluster k takes from the supply behind its copy at p. */
static int draw_meter(const nh_cluster_def *d, int p) {
    return d->meters + d->meter_count - d->rails + (p - d->at - d->nodes - d->coils);
}

/* Announces the currents of the step solved ahead. */
static void tell_steps(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    double h = s->end == NH_NEVER ? 0 : seconds(s->at, s->end);
    for (int p = d->at + d->nodes + d->coils; p < d->at + d->nodes + d->coils + d->rails; p++) {
        int m = draw_meter(d, p);
        double a = reading_of(c)[m], b = reading_next_of(c)[m], charge = meter_of(c)[m].step;
        if (h == 0)
            tell(c, p, s->at, a, 0, 0, 0);
        else if (h < LEAST_SLOPE)
            tell(c, p, s->at, charge / h, 0, 0, 0);
        else
            tell(c, p, s->at, charge / h - (b - a) / 2, (b - a) / h, 0, 0);
    }
}

/* ------------------------------------------------ bringing clusters to a time */

static void mark(nh_circuit *c, int k) {
    cluster_state *s = &cluster_of(c)[k];
    if (s->stale)
        return;
    s->stale = true;
    if (k)
        stale_of(c)[c->stale_count++] = k;
    set_due(c, k, NH_NEVER);
    for (int i = 0; k == 0 && i < nh_design.taps; i++)
        set_tap_due(c, i);
}

/* Solves from the last point to t, which lies within the step solved ahead. */
static void solve_to(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double guess[d->nodes + d->coils + 1];
    for (int i = 0; i < d->nodes + d->coils; i++)
        guess[i] = value_at(c, k, d->at + i, t);
    if (k == 0)
        reckon(c, t);
    if (solve(c, k, t, s->order == 0, false, guess)) {
        s->end = t;
        accept(c, k);
        return;
    }
    while (s->at < t && !c->failed) {
        step_ahead(c, k, t);
        if (!c->failed)
            accept(c, k);
    }
}

/* Moves the last point of a signal cluster to t, with everything that is counted
 * and drawn until then. What was solved ahead is gone. */
static void bring(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    int first = d->at + d->nodes + d->coils;
    nh_time from = s->at;
    if (s->stale)
        return;
    if (s->closed) {
        double h = seconds(from, t), gone = 1 - decay(h * s->per_tau);
        count_closed(c, k, t);
        x_of(c)[d->at] = value_at(c, k, d->at, t);
        s->at = t;
        for (int p = first; p < first + d->rails; p++)
            settle_rail(c, p, from, t, piece_of(c)[p].steady * h + piece_of(c)[p].swing * gone);
        return;
    }
    bool resting = s->end == NH_NEVER;
    if (resting) {
        count_steps(c, k, t);
        s->at = t;
    } else if (t == s->end) {
        accept(c, k);
    } else if (t > from) {
        solve_to(c, k, t);
    }
    s->end = NH_NEVER;
    for (int p = first; p < first + d->rails; p++) {
        const meter_state *m = &meter_of(c)[draw_meter(d, p)];
        settle_rail(c, p, from, t,
                    t == from ? 0
                    : resting ? reading_of(c)[draw_meter(d, p)] * seconds(from, t)
                              : m->last);
    }
}

/* Something in the cluster changes at once: what comes next has nothing to do with
 * the points before. */
static void jump(nh_circuit *c, int k) {
    cluster_state *s = &cluster_of(c)[k];
    s->order = s->fresh = 0;
    s->patience = s->skipped = 0;
    s->jumped = true;
    s->rest = s->still = false;
}

/* --------------------------------------------------------- supply cluster */

/* Loads that lie on a supply node are not part of any solver. */
static void count_load(nh_circuit *c, int i, nh_time t) {
    const nh_load_def *d = &nh_design.load[i];
    load_state *q = &load_of(c)[i];
    if (d->tap < 0 || t <= q->counted)
        return;
    double h = seconds(q->counted, t), ef = decay(h * (1 / LAG)), watts = q->amps * tap_of(c)[d->tap].seen;
    if (d->amps >= 0)
        count_line(c, d->amps, q->amps, q->amps, h, ef, q->amps * h, q->counted, t);
    count_line(c, d->heat, watts, watts, h, ef, watts * h, q->counted, t);
    q->counted = t;
}

/* The load draws what is asked, or less from a supply that is almost gone. */
static void set_load(nh_circuit *c, int i, nh_time t) {
    const nh_load_def *d = &nh_design.load[i];
    load_state *q = &load_of(c)[i];
    double volts = tap_of(c)[d->tap].seen, share = volts * (1 / LOAD_VOLTS), amps;
    amps = q->asked * (share > 1 ? 1 : share < 0 ? 0 : share);
    if (amps != q->amps) {
        draw(c, d->tap, t, amps - q->amps, 0, 0);
        tap_of(c)[d->tap].kicks++;
    }
    q->amps = amps;
    if (d->amps >= 0) {
        reading_of(c)[d->amps] = amps;
        bound_meter(c, d->amps, true);
    }
    reading_of(c)[d->heat] = amps * volts;
    bound_meter(c, d->heat, true);
}

/* From time t on everybody reckons with v volts on a tap. */
static void publish(nh_circuit *c, int i, double v, nh_time t) {
    const nh_tap_def *d = &nh_design.tap[i];
    for (int j = d->loads; j < d->loads + d->load_count; j++)
        count_load(c, nh_design.tap_loads[j], t);
    tap_of(c)[i].seen = v;
    for (int j = d->loads; j < d->loads + d->load_count; j++)
        set_load(c, nh_design.tap_loads[j], t);
    for (int j = d->copies; j < d->copies + d->copy_count; j++) {
        int p = nh_design.tap_copies[j], k = nh_design.cluster_of[p];
        if (!cluster_of(c)[k].closed)
            continue;
        bring(c, k, t);
        x_of(c)[p] = v;
        mark(c, k);
    }
}

/* Clusters that are solved in steps follow the supply by themselves, unless it
 * goes another way than they thought. Those at rest know its voltage up to
 * `slack`. */
static void warn_followers(nh_circuit *c, int i, nh_time t, double slack) {
    const nh_tap_def *d = &nh_design.tap[i];
    for (int j = d->copies; j < d->copies + d->copy_count; j++) {
        int p = nh_design.tap_copies[j], k = nh_design.cluster_of[p];
        const cluster_state *s = &cluster_of(c)[k];
        if (s->closed || s->stale)
            continue;
        double thought = s->rest ? x_of(c)[p] : y_of(c)[p];
        double now = s->rest ? supply_goal(c, i) : value_at(c, 0, d->at, s->end);
        if (fabs(thought - now) > (s->rest ? slack : c->band)) {
            bring(c, k, t);
            cluster_of(c)[k].rest = false;
            mark(c, k);
        }
    }
}

/* What a copy of a tap is going to draw: its present current and slope, and when
 * that ends. */
static nh_time piece_end(const nh_circuit *c, int p) {
    const cluster_state *s = &cluster_of(c)[nh_design.cluster_of[p]];
    return s->closed ? s->piece : s->end;
}

/* The charge that may be missing from a tap before the supply cluster has to know,
 * and how long it takes at least to get out of the capacitors without a drop across
 * their series resistance. */
static void weigh_tap(nh_circuit *c, int i) {
    const nh_tap_def *d = &nh_design.tap[i];
    tap_state *q = &tap_of(c)[i];
    double farads = farads_of(c)[d->at], slowest = 0;
    for (int j = d->stores; j < d->stores + d->store_count; j++) {
        const nh_element_def *e = &nh_design.element[nh_design.tap_stores[j]];
        const nh_store *store = (const nh_store *)(card_of(c) + e->card);
        double u = inner_of(c)[e->slot] * store->per_half, now = store->farads / (1 + u * u);
        farads += now;
        slowest = larger(slowest, now * store->esr);
    }
    q->farads = farads;
    q->gentle = slowest;
    q->limit = c->band * at_least(farads, LEAST_TAP);
}

/* Decides which currents the supply cluster reckons with for a step of about h
 * seconds from its last point on. Returns when they end. */
static nh_time assume(nh_circuit *c, double h) {
    nh_time t = cluster_of(c)[0].at, limit = NH_NEVER;
    for (int i = 0; i < nh_design.taps; i++) {
        const nh_tap_def *d = &nh_design.tap[i];
        tap_state *q = &tap_of(c)[i];
        double amps = 0, slope = 0, rises = 0, now = 0;
        for (int j = d->loads; j < d->loads + d->load_count; j++)
            amps += load_of(c)[nh_design.tap_loads[j]].amps;
        now = amps;
        for (int j = d->copies; j < d->copies + d->copy_count; j++) {
            int p = nh_design.tap_copies[j];
            const piece_state *r = &piece_of(c)[p];
            double a = r->amps + r->slope * seconds(r->at, t), left;
            now += r->amps + r->slope * seconds(r->at, q->at);
            slope += r->slope;
            if (r->slope != 0) {
                nh_time end = piece_end(c, p);
                left = end > t ? seconds(t, end) : 0;
                if (left >= h / 4) {
                    rises += r->slope;
                    limit = earlier(limit, end);
                } else {
                    a += r->slope * left;
                }
            }
            amps += a;
        }
        /* Added up anew, because differences leave a trace of rounding. */
        q->amps = now;
        q->slope = slope;
        bool steady = q->kicks < MANY_KICKS || q->span == 0;
        double before = q->assumed;
        q->assumed = steady ? amps : q->taken / q->span;
        q->assumed_slope = steady ? rises : 0;
        double change = fabs(q->assumed - before);
        if (change > 0)
            cluster_of(c)[0].step = smaller(cluster_of(c)[0].step, larger(1e-9, 1e-3 * q->farads / change));
    }
    return limit;
}

/* The next moment after t at which the voltage of a tap is off by the band from
 * what the others reckon with. */
static void set_drift(nh_circuit *c, int i, nh_time t) {
    const cluster_state *s = &cluster_of(c)[0];
    tap_state *q = &tap_of(c)[i];
    int p = nh_design.tap[i].at;
    q->drift = NH_NEVER;
    if (s->end == NH_NEVER)
        return;
    double h = seconds(s->at, s->end), from = seconds(s->at, t), x = x_of(c)[p], curve = bow(c, s, p, h);
    double slope = (y_of(c)[p] - x) / h - h * curve, first = -1;
    for (int sign = -1; sign <= 1; sign += 2) {
        double wait = first_rise(sign * (x - q->seen) - c->band, sign * slope, sign * curve, from, h);
        if (wait >= 0 && (first < 0 || wait < first))
            first = wait;
    }
    if (first >= 0)
        q->drift = after(s->at, first);
}

static void set_supply_due(nh_circuit *c, nh_time crossing) {
    nh_time t = earlier(crossing, cluster_of(c)[0].end);
    for (int i = 0; i < nh_design.taps; i++)
        t = earlier(t, tap_of(c)[i].drift);
    set_due(c, 0, t);
}

static void plan_supply(nh_circuit *c) {
    cluster_state *s = &cluster_of(c)[0];
    s->stale = false;
    s->jumped = false;
    if (nh_design.cluster[0].nodes == 0)
        return;
    nh_time limit = assume(c, s->step);
    s->rest = false;
    for (int i = 0; i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        weigh_tap(c, i);
        q->known = q->owed;
        q->known_delay = larger(q->delay, q->gentle);
        q->late = q->drawn - q->owed;
    }
    if (rests(c, 0)) {
        s->rest = true;
        flatten(c, 0);
        for (int i = 0; i < nh_design.taps; i++)
            tap_of(c)[i].known = tap_of(c)[i].late = 0;
    } else {
        step_ahead(c, 0, limit);
        if (c->failed)
            return;
    }
    bound_steps(c, 0);
    for (int i = 0; i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        q->kicks = 0;
        int p = nh_design.tap[i].at;
        double v = x_of(c)[p], off = fabs(v - q->seen);
        /* Where the supply comes to a standstill the others get its voltage to the
         * last digit, or what they would answer to the rest stays owed for ever. */
        bool calm = s->still && off > 32 * fabs(v - x1_of(c)[p]);
        double slack = calm ? STANDSTILL : c->band / 2;
        if (off > slack)
            publish(c, i, v, s->at);
        warn_followers(c, i, s->at, slack);
        set_drift(c, i, s->at);
    }
    set_supply_due(c, aim(c, 0, s->at));
    for (int i = 0; i < nh_design.taps; i++)
        set_tap_due(c, i);
}

/* The last point of the supply cluster has moved by h seconds. */
static void close_books(nh_circuit *c, double h) {
    for (int i = 0; i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        q->taken = q->taken / 2 + (q->drawn - q->begun);
        q->span = q->span / 2 + h;
        q->drawn -= q->lost;
        q->begun = q->drawn;
        q->lost = 0;
    }
}

/* Moves the last point of the supply cluster to t, with the charge that really was
 * drawn until then. */
static void supply_to(nh_circuit *c, nh_time t) {
    cluster_state *s = &cluster_of(c)[0];
    if (s->stale)
        return;
    double h = seconds(s->at, t), news = 0;
    for (int i = 0; i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        tap_to(q, t);
        news = larger(news, fabs(q->drawn - q->owed - foreseen(q, h) - q->late) / q->limit);
    }
    if (t == s->at) {
        s->end = NH_NEVER;
    } else if (s->rest && news < NEGLIGIBLE) {
        count_steps(c, 0, t);
        s->at = t;
        for (int i = 0; i < nh_design.taps; i++)
            tap_of(c)[i].lost = expected(&tap_of(c)[i], h);
        close_books(c, h);
    } else if (t == s->end && news < 0.125) {
        accept(c, 0);
        close_books(c, h);
    } else {
        s->rest = false;
        for (int i = 0; i < nh_design.taps; i++) {
            tap_state *q = &tap_of(c)[i];
            double sure = foreseen(q, h), more = q->drawn - q->owed - sure;
            q->assumed = (sure + more - left_of(more, q->gentle, h)) / h;
            q->known = q->late = q->assumed_slope = 0;
        }
        solve_to(c, 0, t);
        close_books(c, h);
    }
    mark(c, 0);
}

/* ------------------------------------------------------- planning everything */

/* One net can leave the closed form for a while, and come back. */
static void choose_form(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    bool closed = d->simple && s->ideal && !s->moving && !s->driven;
    if (closed == s->closed)
        return;
    s->closed = closed;
    s->end = s->bend = s->piece = NH_NEVER;
    jump(c, k);
    double *x = x_of(c);
    for (int p = d->at + 1; closed && p < d->at + 1 + d->rails; p++)
        x[p] = tap_of(c)[nh_design.tap_of[p]].seen;
    for (int i = d->stores; !closed && i < d->stores + d->store_count; i++) {
        const nh_element_def *e = &nh_design.element[nh_design.store[i]];
        inner_of(c)[i] = x[e->at[0]] - x[e->at[1]];
        took_of(c)[i] = 0;
    }
}

static void plan_steps(nh_circuit *c, int k) {
    cluster_state *s = &cluster_of(c)[k];
    const cluster_state *supply = &cluster_of(c)[0];
    s->end = NH_NEVER;
    s->jumped = false;
    s->rest = rests(c, k);
    if (s->rest) {
        flatten(c, k);
    } else {
        bool known = !supply->stale && supply->end != NH_NEVER && supply->end > s->at;
        step_ahead(c, k, known ? supply->end : NH_NEVER);
        if (c->failed)
            return;
    }
    bound_steps(c, k);
    tell_steps(c, k);
    set_cluster_due(c, k, aim(c, k, s->at));
}

static void pass_corner(nh_circuit *c, int k);

/* Computes ahead everything that was changed. */
static void plan(nh_circuit *c) {
    while ((c->stale_count || cluster_of(c)[0].stale) && !c->failed) {
        int k = c->stale_count ? stale_of(c)[--c->stale_count] : 0;
        cluster_state *s = &cluster_of(c)[k];
        if (s->corner <= s->at)
            pass_corner(c, k);
        if (k == 0) {
            plan_supply(c);
            continue;
        }
        s->stale = false;
        choose_form(c, k);
        if (s->closed)
            plan_closed(c, k);
        else
            plan_steps(c, k);
    }
}

/* ----------------------------------------------------------------- events */

enum { GOES_OFF, COMES_ON, EDGE };

static void enqueue(nh_circuit *c, int class, int major, int minor, nh_event event) {
    queued *q = queue_of(c);
    uint64_t key = (uint64_t) class << 60 | (uint64_t)major << 30 | (uint64_t)minor;
    if (c->queued == queue_length()) {
        fail(c, "%d events of the circuit were never collected", c->queued - c->polled);
        return;
    }
    int i = c->queued++;
    for (; i > c->polled && q[i - 1].key > key; i--)
        q[i] = q[i - 1];
    q[i].key = key;
    q[i].event.kind = event.kind;
    q[i].event.index = event.index;
    q[i].event.high = event.high;
}

static void flip_cell(nh_circuit *c, int w) {
    watch_state *q = &watch_of(c)[w];
    int pin = nh_design.watch[w].index, net = nh_design.pin[pin].net;
    q->high = !q->high;
    q->doubt = false;
    enqueue(c, EDGE, pin, 0, (nh_event){NH_EV_EDGE, pin, q->high});
    if (nh_design.net[net].cell != w)
        return;
    net_state *n = &net_of(c)[net];
    if (q->high) {
        n->rises++;
        n->rises_ever++;
        n->highest_low = larger(n->highest_low, n->level);
    } else {
        n->falls++;
        n->falls_ever++;
        n->lowest_high = smaller(n->lowest_high, n->level);
    }
}

/* Cells whose net crosses their level now. */
static void flip_cells(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = d->watches; i < d->watches + d->watch_count; i++)
        if (nh_design.watch[i].kind == NH_CELL && watch_of(c)[i].cross <= t) {
            watch_of(c)[i].cross = NH_NEVER;
            flip_cell(c, i);
        }
}

/* Looks again when the cells of a cluster will switch, whose voltages go on as
 * they were. */
static void aim_again(nh_circuit *c, int k, nh_time t) {
    if (cluster_of(c)[k].stale)
        return;
    nh_time crossing = aim(c, k, t);
    if (k)
        set_cluster_due(c, k, crossing);
    else
        set_supply_due(c, crossing);
}

/* What is known of a cluster ends at t; everything behind is computed again. */
static void interrupt(nh_circuit *c, int k, nh_time t) {
    if (k) {
        bring(c, k, t);
        mark(c, k);
    } else {
        supply_to(c, t);
    }
}

/* Something in the cluster is about to change at once. */
static void disturb(nh_circuit *c, int k, nh_time t) {
    interrupt(c, k, t);
    jump(c, k);
}

static void set_part_load(nh_circuit *c, int i, nh_time t, double amps) {
    const nh_load_def *d = &nh_design.load[i];
    load_state *q = &load_of(c)[i];
    if (q->asked == amps)
        return;
    if (d->tap >= 0) {
        count_load(c, i, t);
        q->asked = amps;
        set_load(c, i, t);
    } else if (d->tie >= 0) {
        disturb(c, nh_design.pin[d->pin].cluster, t);
        q->asked = amps;
    } else {
        q->asked = amps;
    }
}

static void set_pin(nh_circuit *c, int pin, nh_time t, nh_out out, nh_out pull) {
    pin_state *p = &pin_of(c)[pin];
    if (p->out == out && p->pull == pull)
        return;
    if (nh_design.pin[pin].cluster >= 0)
        disturb(c, nh_design.pin[pin].cluster, t);
    p->out = (uint8_t)out;
    p->pull = (uint8_t)pull;
}

static void change_element(nh_circuit *c, int element, nh_time t) {
    int k = nh_design.element[element].cluster;
    if (k < 0)
        return;
    refresh(c, element, t);
    examine(c, k);
}

static void switch_off(nh_circuit *c, int part, nh_time t) {
    const nh_part_def *d = &nh_design.part[part];
    part_of(c)[part].on = false;
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        set_pin(c, i, t, NH_Z, NH_Z);
        if (nh_design.pin[i].load >= 0)
            set_part_load(c, nh_design.pin[i].load, t, 0);
        if (nh_design.pin[i].watch >= 0) {
            watch_of(c)[nh_design.pin[i].watch].high = false;
            watch_of(c)[nh_design.pin[i].watch].cross = NH_NEVER;
        }
    }
    for (int i = d->params; i < d->params + d->param_count; i++) {
        if (!param_of(c)[i].covered)
            continue;
        int element = nh_design.param_element[i];
        if (nh_design.element[element].cluster >= 0)
            disturb(c, nh_design.element[element].cluster, t);
        param_of(c)[i].covered = false;
        change_element(c, element, t);
    }
    enqueue(c, GOES_OFF, part, 0, (nh_event){NH_EV_POWER, part, false});
}

static void switch_on(nh_circuit *c, int part, nh_time t) {
    const nh_part_def *d = &nh_design.part[part];
    part_of(c)[part].on = true;
    enqueue(c, COMES_ON, part, 0, (nh_event){NH_EV_POWER, part, true});
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        int w = nh_design.pin[i].watch;
        if (w < 0)
            continue;
        const nh_watch_def *f = &nh_design.watch[w];
        watch_state *q = &watch_of(c)[w];
        levels(c, w, x_of(c), t, &q->up, &q->down);
        q->high = value_at(c, f->cluster, f->at, t) >= q->up;
        q->doubt = false;
        if (q->high)
            enqueue(c, COMES_ON, part, 1 + i - d->pins, (nh_event){NH_EV_EDGE, i, true});
        aim_again(c, f->cluster, t);
    }
}

static void switch_regulator(nh_circuit *c, int element, bool on, nh_time t) {
    int slot = nh_design.element[element].slot;
    disturb(c, 0, t);
    regulator_of(c)[slot].on = on;
    regulator_of(c)[slot].since = t;
    change_element(c, element, t);
}

/* Regulators and parts whose level is reached now. The voltages at t are solved
 * with the charge that really was drawn, so that the moment does not depend on
 * when the clusters met the last time. */
static void flip_supplies(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    bool due = false;
    for (int i = d->watches; i < d->watches + d->watch_count; i++)
        due |= nh_design.watch[i].kind != NH_CELL && watch_of(c)[i].cross <= t;
    if (!due)
        return;
    interrupt(c, k, t);
    int *part = switched_of(c), count = 0;
    for (int i = d->watches; i < d->watches + d->watch_count; i++) {
        const nh_watch_def *f = &nh_design.watch[i];
        watch_state *q = &watch_of(c)[i];
        if (f->kind == NH_CELL || q->cross > t)
            continue;
        q->cross = NH_NEVER;
        levels(c, i, x_of(c), t, &q->up, &q->down);
        double v = x_of(c)[f->at];
        if (q->high ? v > q->down + CLOSE_ENOUGH : v < q->up - CLOSE_ENOUGH)
            continue; /* not yet: it goes on from here */
        q->high = !q->high;
        if (f->kind == NH_POWERED)
            part[count++] = f->index;
        else
            switch_regulator(c, f->index, q->high, t);
    }
    for (int i = 0; i < count; i++)
        if (part_of(c)[part[i]].on)
            switch_off(c, part[i], t);
        else
            switch_on(c, part[i], t);
}

/* A spark at a net cuts off what the harness has there, or gives it back. */
static void touch_harness(nh_circuit *c, int net, nh_time t) {
    weigh_nets(c);
    for (int i = 0; i < nh_design.elements; i++) {
        const nh_element_def *e = &nh_design.element[i];
        bool touches = false;
        for (int j = 0; e->harness && e->cluster >= 0 && j < 4; j++)
            touches |= e->at[j] && net_at(e->at[j]) == net;
        if (!touches)
            continue;
        disturb(c, e->cluster, t);
        change_element(c, i, t);
    }
}

static void set_injection(nh_circuit *c, int net, const nh_injection *what, nh_time t) {
    injection_state *q = &injection_of(c)[net];
    bool spark = q->what.kind == NH_INJ_DISCHARGE || what->kind == NH_INJ_DISCHARGE;
    c->injections += (what->kind != NH_INJ_NONE) - (q->what.kind != NH_INJ_NONE);
    q->what.kind = what->kind;
    q->what.volts = q->inner = what->volts;
    q->what.amplitude = what->amplitude;
    q->what.hertz = what->hertz;
    q->what.farads = what->farads;
    q->what.ohms = what->ohms;
    q->siemens = 1 / at_least(what->ohms, LEAST_OHMS);
    q->took = 0;
    q->start = t;
    q->end = what->kind == NH_INJ_DISCHARGE ? after(t, 20 * what->farads / q->siemens) : NH_NEVER;
    if (spark)
        touch_harness(c, net, t);
    examine(c, nh_design.net[net].cluster);
}

/* What ramped has arrived, or a spark is over. */
static void pass_corner(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    nh_time t = cluster_of(c)[k].at;
    jump(c, k);
    follow_ramps(c, k, t);
    for (int p = d->at; p < d->at + d->nodes; p++) {
        int net = nh_design.net_of[p];
        if (net >= 0 && injection_of(c)[net].what.kind == NH_INJ_DISCHARGE && injection_of(c)[net].end <= t)
            set_injection(c, net, &(nh_injection){.kind = NH_INJ_NONE}, t);
    }
    examine(c, k);
}

/* ------------------------------------------------------------- what is due */

static bool supply_is_due(const nh_circuit *c, nh_time t) {
    const nh_time *due = due_of(c) + c->leaves;
    bool found = due[0] <= t;
    for (int i = 0; i < nh_design.taps; i++)
        found |= due[nh_design.clusters + i] <= t;
    return found;
}

static void run_supply(nh_circuit *c, nh_time t) {
    const nh_time *due = due_of(c) + c->leaves;
    const cluster_state *s = &cluster_of(c)[0];
    flip_cells(c, 0, t);
    flip_supplies(c, 0, t);
    if (s->stale)
        return;
    bool exchange = s->end <= t;
    for (int i = 0; i < nh_design.taps; i++)
        exchange |= due[nh_design.clusters + i] <= t;
    if (exchange) {
        supply_to(c, t);
        return;
    }
    for (int i = 0; i < nh_design.taps; i++)
        if (tap_of(c)[i].drift <= t) {
            publish(c, i, value_at(c, 0, nh_design.tap[i].at, t), t);
            set_drift(c, i, t);
        }
    set_supply_due(c, aim(c, 0, t));
}

static void run_signal(nh_circuit *c, int k, nh_time t) {
    cluster_state *s = &cluster_of(c)[k];
    flip_cells(c, k, t);
    flip_supplies(c, k, t);
    if (s->stale)
        return;
    if (s->closed && s->bend <= t)
        find_bend(c, k, t);
    if (s->closed ? earlier(s->bend, s->piece) <= t : s->end <= t)
        interrupt(c, k, t);
    else
        set_cluster_due(c, k, aim(c, k, t));
}

/* Everything that happens at time t. */
static void run(nh_circuit *c, nh_time t) {
    while (due_of(c)[1] <= t && !c->failed) {
        if (supply_is_due(c, t)) {
            run_supply(c, t);
            continue;
        }
        int i = 1;
        while (i < c->leaves)
            i = due_of(c)[2 * i] <= t ? 2 * i : 2 * i + 1;
        run_signal(c, i - c->leaves, t);
    }
}

/* Changes come at times up to which everything is known. Whoever did not ask before
 * is brought there now. */
static void catch_up(nh_circuit *c, nh_time t) {
    if (t < c->now)
        fail(c, "the circuit was asked to go back from %.12g s to %.12g s", (double)c->now * TICK, (double)t * TICK);
    while (!c->failed) {
        bool behind = cluster_of(c)[0].stale && cluster_of(c)[0].at < t;
        for (int i = 0; i < c->stale_count; i++)
            behind |= cluster_of(c)[stale_of(c)[i]].at < t;
        if (behind)
            plan(c);
        if (due_of(c)[1] >= t)
            return;
        run(c, due_of(c)[1]);
    }
}

/* ------------------------------------------------------------------- time */

static void start_measuring(nh_circuit *c, nh_time t);

void nh_circuit_start(nh_circuit *c, nh_fidelity f, const double *param, double ambient_c) {
    memset(c, 0, nh_circuit_size());
    uint32_t at = (uint32_t)aligned(sizeof(nh_circuit));
#define X(type, name, count)                                                                                           \
    c->offset.name = at;                                                                                               \
    at += (uint32_t)aligned(sizeof(type) * (size_t)(count));
    ARRAYS(X)
#undef X
    c->fidelity = f;
    c->band = f == NH_FAST ? 1e-3 : 0.1e-3;
    c->absolute = f == NH_FAST ? 1e-3 : 200e-6;
    c->relative = f == NH_FAST ? 0.2e-2 : 0.05e-2;
    c->ambient.from = c->ambient.to = ambient_c;
    c->leaves = leaves();
    for (int i = 0; i < 2 * c->leaves; i++)
        due_of(c)[i] = NH_NEVER;
    for (int i = 0; i < nh_design.params; i++)
        param_of(c)[i].given.from = param_of(c)[i].given.to = param[i];
    for (int i = 0; i < nh_design.watches; i++) {
        const nh_watch_def *d = &nh_design.watch[i];
        if (d->kind != NH_ENABLE || param_at(c, nh_design.element[d->index].param + 6, 0) > 0)
            continue;
        watch_of(c)[i].high = true;
        regulator_of(c)[nh_design.element[d->index].slot].on = true;
    }
    weigh_nets(c);
    for (int i = 0; i < nh_design.elements; i++)
        refresh(c, i, 0);
    for (int k = 0; k < nh_design.clusters; k++) {
        cluster_state *s = &cluster_of(c)[k];
        s->end = s->bend = s->piece = NH_NEVER;
        s->closed = nh_design.cluster[k].simple;
        s->start = FIRST_STEP;
        examine(c, k);
        jump(c, k);
        mark(c, k);
    }
    for (int i = 0; i < nh_design.taps; i++) {
        weigh_tap(c, i);
        tap_of(c)[i].drift = NH_NEVER;
    }
    start_measuring(c, 0);
    for (int i = 0; i < nh_design.parts; i++)
        if (nh_design.part[i].watch < 0)
            switch_on(c, i, 0);
}

nh_time nh_circuit_next(nh_circuit *c) {
    if (c->polled < c->queued)
        return c->now;
    plan(c);
    return c->failed ? NH_NEVER : due_of(c)[1];
}

void nh_circuit_advance(nh_circuit *c, nh_time t) {
    if (c->polled == c->queued)
        c->polled = c->queued = 0;
    catch_up(c, t);
    c->now = t;
    run(c, t);
}

bool nh_circuit_event(nh_circuit *c, nh_event *e) {
    if (c->polled == c->queued)
        return false;
    *e = queue_of(c)[c->polled++].event;
    return true;
}

/* ---------------------------------------------------------------- changes */

static bool is_number(double x) {
    return x - x == 0;
}

static const nh_pin_def *pin_named(nh_circuit *c, int pin) {
    if (pin >= 0 && pin < nh_design.pins)
        return &nh_design.pin[pin];
    fail(c, "the circuit has %d pins, there is no number %d", nh_design.pins, pin);
    return 0;
}

void nh_circuit_drive(nh_circuit *c, nh_time t, int pin, nh_out out) {
    const nh_pin_def *d = pin_named(c, pin);
    if (!d || !part_of(c)[d->part].on)
        return;
    if (d->drive == 0 && out != NH_Z) {
        fail(c, "%s is driven but has no output stage", d->name);
        return;
    }
    catch_up(c, t);
    if (!c->failed)
        set_pin(c, pin, t, out, (nh_out)pin_of(c)[pin].pull);
}

void nh_circuit_pull(nh_circuit *c, nh_time t, int pin, nh_out pull) {
    const nh_pin_def *d = pin_named(c, pin);
    if (!d || !part_of(c)[d->part].on)
        return;
    if (d->pull == 0 && pull != NH_Z) {
        fail(c, "%s is pulled but is no digital pin", d->name);
        return;
    }
    catch_up(c, t);
    if (!c->failed)
        set_pin(c, pin, t, (nh_out)pin_of(c)[pin].out, pull);
}

void nh_circuit_load(nh_circuit *c, nh_time t, int pin, double amps) {
    const nh_pin_def *d = pin_named(c, pin);
    if (!d || !part_of(c)[d->part].on)
        return;
    if (d->load < 0 || !is_number(amps)) {
        fail(c, "%s cannot draw %g A: %s", d->name, amps, d->load < 0 ? "it is no supply pin" : "that is no number");
        return;
    }
    catch_up(c, t);
    if (!c->failed)
        set_part_load(c, d->load, t, amps);
}

void nh_circuit_param(nh_circuit *c, nh_time t, int param, double value, nh_time end, bool tuned) {
    if (param < 0 || param >= nh_design.params || !is_number(value)) {
        fail(c, "element parameter %d of %d cannot be set to %g", param, nh_design.params, value);
        return;
    }
    int element = nh_design.param_element[param];
    const nh_element_def *e = &nh_design.element[element];
    if (tuned && !part_of(c)[e->part].on)
        return;
    catch_up(c, t);
    if (c->failed)
        return;
    param_state *q = &param_of(c)[param];
    const nh_ramp *now = param_ramp(c, param);
    bool hidden = q->covered && !tuned, same = now->end <= t && now->to == value;
    nh_ramp next = {
        .from = hidden ? ramp_at(&q->given, t) : ramp_at(now, t), .to = value, .start = t, .end = end > t ? end : t};
    if (!hidden && !same && e->cluster >= 0)
        disturb(c, e->cluster, t);
    *(tuned ? &q->tuned : &q->given) = next;
    q->covered |= tuned;
    if (hidden || same)
        return;
    change_element(c, element, t);
    for (int i = 0; e->kind == NH_LDO && i < nh_design.watches; i++)
        if (nh_design.watch[i].kind == NH_ENABLE && nh_design.watch[i].index == element &&
            nh_design.watch[i].cluster >= 0)
            aim_again(c, nh_design.watch[i].cluster, t);
}

void nh_circuit_ambient(nh_circuit *c, nh_time t, double celsius, nh_time end) {
    if (!is_number(celsius)) {
        fail(c, "the ambient temperature is no number");
        return;
    }
    catch_up(c, t);
    if (c->failed)
        return;
    for (int i = 0; i < nh_design.elements; i++)
        if (nh_design.element[i].cluster >= 0 && is_warm(c, &nh_design.element[i], t))
            disturb(c, nh_design.element[i].cluster, t);
    c->ambient = (nh_ramp){.from = ramp_at(&c->ambient, t), .to = celsius, .start = t, .end = end > t ? end : t};
    for (int i = 0; i < nh_design.elements; i++)
        if (is_warm(c, &nh_design.element[i], t))
            change_element(c, i, t);
}

void nh_circuit_inject(nh_circuit *c, nh_time t, int net, const nh_injection *what) {
    bool known = net >= 0 && net < nh_design.nets;
    bool sane = is_number(what->volts) && is_number(what->amplitude) && is_number(what->ohms);
    sane &= what->kind != NH_INJ_SINE || (what->hertz > 0 && what->hertz <= 1e10);
    sane &= what->kind != NH_INJ_DISCHARGE || (what->farads > 0 && is_number(what->farads));
    if (!known || (what->kind != NH_INJ_NONE && !sane)) {
        fail(c, "nothing can be injected into %s with these values",
             known ? nh_design.net[net].name : "a net that is not there");
        return;
    }
    int k = nh_design.net[net].cluster;
    catch_up(c, t);
    if (c->failed || k < 0)
        return;
    disturb(c, k, t);
    set_injection(c, net, what, t);
}

/* -------------------------------------------------------------- questions */

bool nh_circuit_level(const nh_circuit *c, int pin) {
    return pin >= 0 && pin < nh_design.pins && nh_design.pin[pin].watch >= 0 &&
           watch_of(c)[nh_design.pin[pin].watch].high;
}

/* Questions about what is not computed yet are answered by a copy. */
static nh_circuit *planned_copy(const nh_circuit *c) {
    size_t size = nh_circuit_size();
    nh_circuit *copy = malloc(size);
    if (!copy) {
        fputs("out of memory\n", stderr);
        abort();
    }
    memcpy(copy, c, size);
    copy->silent = true;
    plan(copy);
    return copy;
}

static double net_volts(const nh_circuit *c, nh_time t, int net) {
    const nh_net_def *d = &nh_design.net[net];
    return d->cluster < 0 ? 0 : value_at(c, d->cluster, d->at, t);
}

double nh_circuit_volts(const nh_circuit *c, nh_time t, int net) {
    if (net < 0 || net >= nh_design.nets)
        return 0;
    int k = nh_design.net[net].cluster;
    if (k < 0 || !cluster_of(c)[k].stale || cluster_of(c)[k].at >= t)
        return net_volts(c, t, net);
    nh_circuit *copy = planned_copy(c);
    double v = net_volts(copy, t, net);
    free(copy);
    return v;
}

double nh_circuit_ambient_now(const nh_circuit *c, nh_time t) {
    return ramp_at(&c->ambient, t);
}

/* ----------------------------------------------------------- measurements */

/* Counts everything up to t without touching what is computed ahead. */
static void count_all(nh_circuit *c, nh_time t) {
    for (int k = 0; k < nh_design.clusters; k++) {
        const cluster_state *s = &cluster_of(c)[k];
        if (nh_design.cluster[k].nodes == 0)
            continue;
        if (s->closed)
            count_closed(c, k, t);
        else
            count_steps(c, k, earlier(t, s->end));
    }
    for (int i = 0; i < nh_design.loads; i++)
        count_load(c, i, t);
}

/* What a gauge shows after everything is counted. */
static double level_of(const nh_circuit *c, int gauge) {
    const nh_gauge_def *d = &nh_design.gauge[gauge];
    double sum = 0;
    for (int i = d->meters; i < d->meters + d->meter_count; i++)
        sum += meter_of(c)[nh_design.gauge_meters[i]].low;
    for (int m = nh_design.meters; gauge == supply_gauge() && m < meter_count(); m += 2)
        sum += meter_of(c)[m].low;
    return sum;
}

static void start_measuring(nh_circuit *c, nh_time t) {
    for (int m = 0; m < meter_count(); m++)
        meter_of(c)[m].sum = 0;
    for (int g = 0; g < nh_design.gauges; g++)
        gauge_of(c)[g].peak = fabs(level_of(c, g));
    for (int i = 0; i < nh_design.nets; i++) {
        net_state *n = &net_of(c)[i];
        double v = net_volts(c, t, i);
        n->min = n->max = v;
        n->integral = n->rise = n->fall = n->rises = n->falls = 0;
        n->settled_at = n->inside = NH_NEVER;
        n->lowest_high = ALWAYS;
        n->highest_low = -ALWAYS;
        n->edge = 0;
    }
    for (int i = 0; i < nh_design.pins; i++) {
        pin_state *p = &pin_of(c)[i];
        p->over = -ALWAYS;
        p->clamp_amps = p->clamp_sustained = p->clamp_coulombs = p->doubtful = 0;
    }
    for (int p = 0; p < nh_design.positions; p++)
        over_of(c)[p] = -ALWAYS;
    for (int i = 0; i < nh_design.parts; i++)
        part_of(c)[i].peak_volts = 0;
}

void nh_circuit_reset_stats(nh_circuit *c, nh_time t) {
    catch_up(c, t);
    if (c->failed)
        return;
    count_all(c, t);
    start_measuring(c, t);
}

static nh_circuit *counted_copy(const nh_circuit *c, nh_time t) {
    nh_circuit *copy = planned_copy(c);
    count_all(copy, t);
    return copy;
}

static double or_never(double x) {
    return fabs(x) < ALWAYS ? x : NAN;
}

static void net_stats(const nh_circuit *c, nh_time t, int i, nh_net_stats *out) {
    const net_state *n = &net_of(c)[i];
    bool settled = n->settled_at != NH_NEVER;
    *out = (nh_net_stats){.min = n->min,
                          .max = n->max,
                          .volt_seconds = n->integral,
                          .last = net_volts(c, t, i),
                          .settled_at = settled ? (double)n->settled_at * TICK : NAN,
                          .settled_min = settled ? n->settled_min : 0,
                          .settled_max = settled ? n->settled_max : 0,
                          .lowest_high = or_never(n->lowest_high),
                          .highest_low = or_never(n->highest_low),
                          .rise = n->rise,
                          .fall = n->fall,
                          .rises = n->rises,
                          .falls = n->falls};
}

static void pin_stats(const nh_circuit *c, int i, nh_pin_stats *out) {
    const nh_pin_def *d = &nh_design.pin[i];
    const pin_state *p = &pin_of(c)[i];
    const net_state *n = &net_of(c)[d->net];
    double over = d->supplied ? larger(p->over, over_of(c)[d->high]) : 0;
    *out = (nh_pin_stats){.min = n->min,
                          .max = n->max,
                          .over_supply = over > -ALWAYS ? over : 0,
                          .drive_amps = gauge_of(c)[supply_gauge() + 1 + i].peak,
                          .clamp_amps = p->clamp_amps,
                          .clamp_sustained_amps = p->clamp_sustained,
                          .clamp_coulombs = p->clamp_coulombs,
                          .doubtful = d->bus ? 0 : p->doubtful};
}

/* Integral of a quantity made of several meters. */
static double total(const nh_circuit *c, int gauge, bool ever) {
    const nh_gauge_def *d = &nh_design.gauge[gauge];
    double sum = 0;
    for (int i = d->meters; i < d->meters + d->meter_count; i++) {
        const meter_state *m = &meter_of(c)[nh_design.gauge_meters[i]];
        sum += ever ? m->ever : m->sum;
    }
    return sum;
}

void nh_circuit_stats(const nh_circuit *live, nh_time t, nh_net_stats *nets, nh_pin_stats *pins, nh_part_stats *parts,
                      nh_supply_stats *supply) {
    nh_circuit *c = counted_copy(live, t);
    for (int i = 0; nets && i < nh_design.nets; i++)
        net_stats(c, t, i, &nets[i]);
    for (int i = 0; pins && i < nh_design.pins; i++)
        pin_stats(c, i, &pins[i]);
    for (int i = 0; parts && i < nh_design.parts; i++)
        parts[i] = (nh_part_stats){.coulombs = total(c, 2 * i, false),
                                   .peak_amps = gauge_of(c)[2 * i].peak,
                                   .peak_volts = part_of(c)[i].peak_volts,
                                   .joules = total(c, 2 * i + 1, false),
                                   .peak_watts = gauge_of(c)[2 * i + 1].peak};
    if (supply) {
        *supply = (nh_supply_stats){.coulombs = total(c, 2 * nh_design.parts, false),
                                    .peak_amps = gauge_of(c)[2 * nh_design.parts].peak};
        for (int m = 0; m < nh_design.meters; m++)
            supply->joules += nh_design.meter[m].kind == NH_POWER ? meter_of(c)[m].sum : 0;
        for (int m = nh_design.meters; m < meter_count(); m += 2) {
            supply->coulombs += meter_of(c)[m].sum;
            supply->joules += meter_of(c)[m + 1].sum;
        }
    }
    free(c);
}

double nh_circuit_coulombs(const nh_circuit *live, nh_time t, int part) {
    if (part < 0 || part >= nh_design.parts)
        return 0;
    nh_circuit *c = counted_copy(live, t);
    double sum = total(c, 2 * part, true);
    free(c);
    return sum;
}

void nh_circuit_count(const nh_circuit *c, int net, double *rises, double *falls) {
    bool known = net >= 0 && net < nh_design.nets;
    *rises = known ? net_of(c)[net].rises_ever : 0;
    *falls = known ? net_of(c)[net].falls_ever : 0;
}

void nh_circuit_open(nh_circuit *c, nh_time t, int slot, int net) {
    if (slot < 0 || slot >= NH_WINDOWS || net < 0 || net >= nh_design.nets) {
        fail(c, "there is no window %d on net %d", slot, net);
        return;
    }
    window_state *w = &c->window[slot];
    if (w->open)
        net_of(c)[w->net].windows--;
    net_of(c)[net].windows++;
    w->open = true;
    w->net = net;
    w->min = w->max = nh_circuit_volts(c, t, net);
}

void nh_circuit_close(nh_circuit *c, nh_time t, int slot, double *min, double *max) {
    *min = *max = NAN;
    if (slot < 0 || slot >= NH_WINDOWS || !c->window[slot].open)
        return;
    window_state *w = &c->window[slot];
    double v = nh_circuit_volts(c, t, w->net);
    *min = smaller(w->min, v);
    *max = larger(w->max, v);
    w->open = false;
    net_of(c)[w->net].windows--;
}

void nh_circuit_trace(nh_circuit *c, nh_time t, int net, bool on) {
    if (net < 0 || net >= nh_design.nets || net_of(c)[net].traced == on)
        return;
    int k = nh_design.net[net].cluster;
    catch_up(c, t);
    if (c->failed)
        return;
    if (!on && k >= 0 && cluster_of(c)[k].closed)
        count_closed(c, k, t);
    else if (!on && k >= 0)
        count_steps(c, k, earlier(t, cluster_of(c)[k].end));
    net_of(c)[net].traced = on;
    if (on)
        net_of(c)[net].traced_until = NH_NEVER;
    send_point(c, net, t, net_volts(c, t, net));
}

uint64_t nh_circuit_solves(const nh_circuit *c) {
    return c->solves;
}

const char *nh_circuit_error(const nh_circuit *c) {
    return c->failed ? c->error : 0;
}
