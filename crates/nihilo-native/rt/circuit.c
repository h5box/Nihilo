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
 * supply_to(). A cluster that answers its supply too strongly for this joins it for
 * a while: the two find each step together, see ask_members().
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
/* A net to which nothing is connected keeps its voltage for a while, too. */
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
/* What has died away becomes zero when this is added and taken away again. */
#define NOTHING 1e-30
/* So many forms of a net in closed form are kept. */
#define FORMS 4
/* Errors of many steps can add up. So each uses only this share of what is tolerated. */
#define FAST_SHARE 0.4
#define EXACT_SHARE 0.15
/* The mean of a current that runs away with a voltage may differ from that of a straight
 * line by this share of the current, and by GLIMMER, A. In steps shorter than BRIEF, s,
 * it is good enough anyway. */
#define FAST_CURVE 0.05
#define EXACT_CURVE 0.02
#define GLIMMER 1e-6
#define BRIEF 10e-9
/* Share of what the last step missed that counts for the next one. */
#define REMEMBERED 0.5
/* Second step after a jump as long as nothing better is known, s. */
#define FIRST_STEP 10e-12
/* Longest step of the supplies, s. */
#define SUPPLY_SECONDS 1e-3
/* Shorter steps, s, draw their mean current. */
#define LEAST_SLOPE 100e-9
/* How the current of a cluster answers the voltage of its supply is known for this
 * many times as long as the step that showed it, */
#define FARTHER 3
/* and what may be wrong about it later stays below this share of the capacitance. */
#define TRUST 1
/* A supply net counts with at least this capacitance, F. */
#define LEAST_TAP 10e-12
/* A cluster joins the supplies when it answers a volt with this share of the charge
 * that a tap itself takes up, or more, */
#define JOINS 0.1
/* and leaves them when it was less than this in so many steps in a row. */
#define LEAVES 0.02
#define LOOSE_STEPS 30
/* V by which a supply may be elsewhere than those who joined it thought. */
#define TOGETHER 1e-9
/* Most plans of the supplies for which a cluster that could not join stays away. */
#define LONGEST_WAIT 1000
/* With so many sudden changes between two exchanges only the mean of a current
 * matters. */
#define MANY_KICKS 3
/* A step of the supplies that was solved ahead is solved again when more than this
 * share of the charge that may be missing was wrong in it. */
#define WRONG 0.25
/* Share of the charge that may be missing for which no supply gets up. */
#define NEGLIGIBLE 1e-3
/* Share of the charge that may be missing which supplies at rest may still owe. */
#define SOON 0.125
/* The rest of the supplies does not end while their loads change by so little that no
 * supply can be off by more than the band. Such a window is tested at both ends, for
 * so many seconds, */
#define PRESSED 1e4
/* and made this much wider than needed, as a share of what is needed. */
#define HEADROOM 0.25
/* A current that the meters of the supplies have not seen is shown to them when it has
 * lasted so many ticks and differs by this share of itself and so many A. */
#define NOTICED ((nh_time)3000000)
#define UNSEEN 0.01
#define FAINT 1e-7
/* What rounding makes of a sum of currents, A. */
#define TRACE 1e-12
/* A supply whose loads answer it with this share of what holds it needs to be asked
 * again and again. */
#define TOUCHY 0.1
/* A supply that is this close to a level, V, has reached it. */
#define CLOSE_ENOUGH 20e-6
/* More than any voltage, for a level that is never reached, or always was. */
#define ALWAYS 1e30
/* Below that a supply, V, gives an input nothing to compare with. */
#define DEAD_VOLTS 0.1
/* Ticks for which a part stays off at least when it has lost its supply. Real ones keep
 * themselves in reset for longer. */
#define PAUSE ((nh_time)10000000)
/* A regulator that goes on and off so many times within so many ticks finds no rest. */
#define RESTLESS 1000
#define RESTLESS_TIME ((nh_time)100000)

/* Loops over rows of numbers, which are short. */
#ifdef __clang__
#define IN_PAIRS _Pragma("clang loop vectorize_width(2) interleave_count(1)")
#else
#define IN_PAIRS
#endif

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
    double goal, off, tau, per_tau, log_off;
    nh_time bend;            /* protection starts or stops to conduct */
    nh_time piece;           /* what the supply cluster knows about the current ends */
    int form, forms, oldest; /* number of its form, how many are kept, which goes next */
    /* Steps */
    double span1, span2, span3; /* lengths of the last three, s */
    double missed;              /* by which the last one missed its forecast, as a share of the tolerance */
    double step;                /* proposed for the next, s */
    double start;               /* that worked for the first real one after a jump, s */
    double rate, back;          /* of the step solved ahead */
    int patience, skipped;      /* steps to wait before it is asked again whether it rests */
    int order;                  /* how many points before the last one belong to the same curve */
    int fresh;                  /* steps since the last jump */
    int row, low_row;           /* 0 or nh_circuit.meters: where its present readings are */
    int paths;                  /* ways through its pins that conduct, or -1 when they have changed */
    int guards;                 /* protections that conduct */
    double lowest, highest;     /* closed form: V between which none has to start */
    bool closed, rest, stale;
    bool even;     /* the step solved ahead goes over a rest: its end shows the mean of it */
    bool joined;   /* takes its steps together with the supply cluster */
    int loose;     /* steps since it answered the supplies strongly */
    int shy, wait; /* joining failed: plans of the supplies until it tries again */
    bool jumped;   /* something in it was changed at once */
    bool moving;   /* parameters are ramping */
    bool driven;   /* a sine or a discharge acts on it */
    bool fed;      /* something is injected into it, or its meters still feel that */
    bool ideal;    /* no capacitor has series resistance or loses capacitance */
    bool still;    /* hardly moved in the last step */
    bool clamped;  /* protection conducts, or did at the last point */
} cluster_state;

/* The two halves of a pin's protection. Both conduct when the supply is far below
 * ground. */
enum { BELOW = 1, ABOVE = 2 };

/* The state of a pin has an output stage, a pull and both halves of its protection. */
#define PATHS 4

/* A way on which current flows into the net of a pin: g (v(to) + volts - v(at)). */
typedef struct path {
    double g;
    double volts;                /* of an ideal source, or across the diodes of the protection */
    int at, to;                  /* positions of the net and of the far end */
    int tie;                     /* if that is a free node of the same cluster, or -1 */
    int heat, amps, draw, stage; /* meters: of the part, of its supply pin, of the supply node, or -1 */
    int guard;                   /* pin whose protection this is, or -1 */
    int forward;                 /* the way its diode lets through: 1 into the net, -1 out of it */
} path;

/* What a net in closed form does as long as nothing around it changes: a meter
 * shows shape0 + shape1 u + shape2 u^2 when the net is u above `goal`. The pins of a
 * bus go to and fro between a few of these, so some are kept. */
typedef struct form_state {
    double goal, tau;
    double lag1, lag2; /* the low-pass keeps lag (e - ef) of u, and of u^2, see lagged() */
    double rise, fall; /* s it takes between 30 and 70 % of the supply */
    double farthest;   /* V: most it was away from its goal */
    bool bends;        /* protection will start or stop to conduct on the way */
} form_state;

/* What such a net takes from the supply behind one of its copies. */
typedef struct rail_state {
    double steady, swing;  /* A at the goal, and A for each volt above it */
    double at_once, later; /* as in piece_state */
} rail_state;

/* The levels of a watch, and the logarithms of their distances from the goal. */
typedef struct level_state {
    double up, down, to_up, to_down;
} level_state;

/* What several meters show together. */
typedef struct gauge_state {
    double peak;
    double tops;    /* sum of what each of them can show at most */
    nh_time looked; /* when the peak was compared with their sum the last time */
    nh_time crest;  /* not before that one of them turns on its way */
} gauge_state;

/* How the low-pass of a meter in closed form turned the last time. */
typedef struct turn_state {
    double start, input; /* from where, and what it was heading for then */
    double wait, height; /* s until it turned, and what it showed there */
} turn_state;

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
    double seen;                     /* voltage the others reckon with */
    double farads, limit;            /* capacitance, and the charge that may be missing */
    double gentle;                   /* s: nothing flows faster */
    nh_time at;                      /* moment of the next five */
    double drawn;                    /* C: announced and not yet lost at the last point of the supply cluster */
    double amps, slope;              /* what is drawn */
    double owed, delay;              /* C that still has to flow, and its time constant */
    double known, known_delay;       /* what was owed at the last point, */
    double late, late_delay;         /* and what was late there; it leaves as slowly as it came up */
    double assumed, assumed_slope;   /* A, A/s, what the supply cluster reckons with from there on */
    double step, answer;             /* C and F: it loses step + answer v in the step that ends at v, */
    double joint;                    /* C that those who take the step with it draw in it, */
    double joint_step, joint_answer; /* and what they would draw at another voltage, in the same way */
    double last;                     /* C: and that in the one before */
    double lost;                     /* C that left with the steps accepted since the last exchange */
    double begun, begun_volts;       /* `drawn` as it was there, and the voltage */
    double taken, span;              /* C and s of the last exchanges, for the mean current: */
    bool mean;                       /* it is what counts. Answers to the supply come on top. */
    int kicks;                       /* sudden changes since the last exchange */
    nh_time drift;                   /* when `seen` will be off by the band */
    /* While the supplies rest: */
    double low, high;   /* A: they stay where they are as long as each tap draws between these */
    double leak;        /* A by which charges that leave at once may add to that in the long run, */
    double heap;        /* C: and what of them has come faster */
    nh_time heaped;     /* when `heap` was brought up to date, */
    nh_time empty;      /* and when it was empty the last time */
    double give;        /* V by which a supply moves at most for each A here */
    double drew;        /* A: mean up to the last point of the supply cluster */
    double least, most; /* A between which their meters have seen everything since the last reset */
    nh_time beyond;     /* since when it is outside of that, or will be, or NH_NEVER */
} tap_state;

typedef struct pin_state {
    uint8_t out, pull;        /* nh_out */
    uint8_t guard;            /* the halves of its protection that conduct */
    double clamp, clamp_next; /* A through them now and at the end of the step */
    double over;              /* V above supply */
    double clamp_amps, clamp_low, clamp_sustained, clamp_coulombs;
    nh_time clamp_at; /* time of clamp_low */
    double doubtful;
} pin_state;

typedef struct watch_state {
    double up, down; /* levels, V */
    nh_time cross;   /* when it will switch, or NH_NEVER */
    nh_time since;   /* a regulator: it went on `times` times since then */
    int times;
    bool high, doubt;
} watch_state;

typedef struct net_state {
    double min, max, integral, integral_ever;
    nh_time inside; /* since when a supply net is close to its nominal voltage */
    nh_time settled_at;
    double settled_min, settled_max;
    double level; /* voltage at which it left the last level, NAN: it says nothing */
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
    nh_time ready; /* it does not come on before, whatever its supply does */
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
static int form_meters(void) {
    return FORMS * nh_design.meters;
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
    X(int, member, nh_design.clusters)   /* those that joined */                                                       \
    X(double, x, nh_design.positions)    /* values at the last point, */                                               \
    X(double, x1, nh_design.positions)   /* at the one before, */                                                      \
    X(double, x2, nh_design.positions)   /* before that, */                                                            \
    X(double, x3, nh_design.positions)   /* and before that */                                                         \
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
    X(double, reading, 2 * meter_count()) /* of the meters, see now_of() */                                            \
    X(double, low, 2 * meter_count())     /* what the low-pass makes of them */                                        \
    X(double, last, meter_count())        /* integral over the last step, */                                           \
    X(double, ever, meter_count())        /* since the start, */                                                       \
    X(double, before, meter_count())      /* and from there to the last reset */                                       \
    X(double, peak, meter_count())        /* unless it shares its gauge */                                             \
    X(double, top, meter_count())         /* if it does: the low-pass stays below this for now */                      \
    X(nh_time, crest, meter_count())      /* when the low-pass turns, if that may make a peak */                       \
    X(gauge_state, gauge, nh_design.gauges)                                                                            \
    X(form_state, form, FORMS *nh_design.clusters)                                                                     \
    X(double, shape0, form_meters())                                                                                   \
    X(double, shape1, form_meters())                                                                                   \
    X(double, shape2, form_meters())                                                                                   \
    X(double, room, form_meters()) /* the peak is known to be above crests that start below this */                    \
    X(turn_state, turn, form_meters())                                                                                 \
    X(rail_state, rail, FORMS *nh_design.positions)                                                                    \
    X(level_state, level, FORMS *nh_design.watches)                                                                    \
    X(uint8_t, wiring, (FORMS + 1) * nh_design.pins) /* of the pins now, and in each form */                           \
    X(path, path, PATHS *nh_design.pins)                                                                               \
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

/* By how much a step may miss its forecast: V, and a share of where it ends. */
typedef struct tolerance {
    double volts, share;
} tolerance;

struct nh_circuit {
    nh_time now; /* last nh_circuit_advance() */
    double band; /* V, see "Clusters" in analog.md */
    tolerance signals, supplies;
    double steep; /* share of a steep current by which its curve may differ from a line */
    nh_ramp ambient;
    int leaves, meters, stale_count;
    int joined;     /* clusters that take their steps with the supplies */
    bool calm;      /* the supplies rest until a tap leaves its window */
    bool eased;     /* they did up to their last point, and the windows still hold */
    bool probed;    /* tap_state.give is known */
    double swing;   /* V by which a supply can move within the windows */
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

/* Looks at a cluster after something in it has changed. */
static void examine(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    s->forms = 0;
    s->paths = -1;
    s->corner = NH_NEVER;
    s->ideal = true;
    if (k == 0)
        c->probed = false;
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
        if (net < 0 || what->kind == NH_INJ_NONE)
            continue;
        s->fed = true;
        s->driven |= what->kind != NH_INJ_SOURCE;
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
    for (int p = 1; p < nh_design.positions; p++)
        if (nh_design.net_of[p] >= 0)
            farads[p] = at_least(farads[p], LEAST_FARADS);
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

static path way(const nh_pin_def *d, bool high, double g) {
    return (path){.g = g,
                  .volts = high ? d->high_volts : 0,
                  .at = d->at,
                  .to = high ? d->high : d->low,
                  .tie = high ? d->tie_high : d->tie_low,
                  .heat = d->heat,
                  .amps = high ? d->enters : -1,
                  .draw = high ? d->draw_high : d->draw_low,
                  .stage = -1,
                  .guard = -1};
}

/* One half of the protection of a pin. */
static path guard_way(int pin, int half) {
    const nh_pin_def *d = &nh_design.pin[pin];
    path w = way(d, half == ABOVE && d->guard_supply, GUARD_SIEMENS);
    w.volts = half == ABOVE ? d->ceiling : -GUARD_VOLTS;
    w.guard = pin;
    w.forward = half == ABOVE ? -1 : 1;
    return w;
}

/* Lists the output stages, pulls and protections of a cluster that conduct. Nothing
 * flows from a net to itself. */
static void find_paths(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    path *list = path_of(c) + PATHS * d->pins;
    int n = 0;
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        int pin = nh_design.cluster_pins[i];
        const nh_pin_def *q = &nh_design.pin[pin];
        const pin_state *p = &pin_of(c)[pin];
        if (q->harness && sparked(c, q->net))
            continue;
        if (p->out != NH_Z && !(q->open_drain && p->out == NH_HIGH)) {
            list[n] = way(q, p->out == NH_HIGH, q->drive);
            list[n].stage = q->stage;
            n += list[n].to != q->at;
        }
        if (p->pull != NH_Z) {
            list[n] = way(q, p->pull == NH_HIGH, q->pull);
            n += list[n].to != q->at;
        }
        for (int half = BELOW; half <= ABOVE; half++) {
            if (!(p->guard & half))
                continue;
            list[n] = guard_way(pin, half);
            n += list[n].to != q->at;
        }
    }
    cluster_of(c)[k].paths = n;
}

static const path *paths_of(nh_circuit *c, int k) {
    if (cluster_of(c)[k].paths < 0)
        find_paths(c, k);
    return path_of(c) + PATHS * nh_design.cluster[k].pins;
}

/* Voltage of a net at which one half of the protection of a pin starts to conduct. */
static double corner_of(const nh_pin_def *d, int half, const double *v) {
    if (half == BELOW)
        return v[d->low] - GUARD_VOLTS;
    return d->guard_supply ? v[d->high] + d->ceiling : d->guard_fixed ? v[d->low] + d->ceiling : ALWAYS;
}

/* The halves of the protection that conduct. One starts a microvolt after its corner
 * and ends `late` after it, so that rounding cannot keep it undecided. */
static int guard_at(const nh_pin_def *d, int now, const double *v, double late) {
    const double early = 1e-6;
    double under = corner_of(d, BELOW, v) - v[d->at], over = v[d->at] - corner_of(d, ABOVE, v);
    return (under > (now & BELOW ? -late : early) ? BELOW : 0) | (over > (now & ABOVE ? -late : early) ? ABOVE : 0);
}

/* The state of a pin has changed: everything derived from it has to be found anew. */
static void rewire(nh_circuit *c, int pin) {
    const nh_pin_def *d = &nh_design.pin[pin];
    const pin_state *p = &pin_of(c)[pin];
    if (d->place < 0)
        return;
    wiring_of(c)[d->place] = (uint8_t)(p->out | p->pull << 2 | p->guard << 4);
    cluster_of(c)[d->cluster].paths = -1;
}

static void set_guard(nh_circuit *c, int pin, int guard) {
    pin_state *p = &pin_of(c)[pin];
    cluster_of(c)[nh_design.pin[pin].cluster].guards += (guard != 0) - (p->guard != 0);
    p->guard = (uint8_t)guard;
    rewire(c, pin);
}

/* Protection that has to conduct, or not, at the present voltages. `late` as in
 * guard_at(): what it passes in the wrong direction is half of that in amperes,
 * and must be less than any leakage. */
#define LATE 1e-12
static bool settle_guards(nh_circuit *c, int k, const double *v, double late) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    bool moved = false;
    for (int i = d->pins; i < d->pins + d->guarded; i++) {
        int pin = nh_design.cluster_pins[i];
        const nh_pin_def *q = &nh_design.pin[pin];
        int now = pin_of(c)[pin].guard, guard = guard_at(q, now, v, late);
        if (guard == now)
            continue;
        set_guard(c, pin, guard);
        moved = true;
    }
    return moved;
}

/* ------------------------------------------------------------ measurements */

/* A meter takes the current or power of something, or a voltage. Its readings lie
 * in two rows, one for the last point of its cluster and one for the end of the
 * step solved ahead, and what the low-pass makes of them in two more. Everything
 * that happens in every step is a plain loop over a piece of such a row. */

static inline double *now_of(const nh_circuit *c, const cluster_state *s) {
    return reading_of(c) + s->row;
}
static inline double *next_of(const nh_circuit *c, const cluster_state *s) {
    return reading_of(c) + (c->meters - s->row);
}

/* The current of all supplies. */
static int supply_gauge(void) {
    return 2 * nh_design.parts;
}
static bool is_shared(int m) {
    return m >= nh_design.meters || nh_design.meter[m].shared;
}
static int gauge_index(int m) {
    if (m < nh_design.meters)
        return nh_design.meter[m].gauge;
    return (m - nh_design.meters) % 2 ? -1 : supply_gauge();
}
static int meter_cluster(int m) {
    return m < nh_design.meters ? nh_design.meter[m].cluster : nh_design.net[(m - nh_design.meters) / 2].cluster;
}
static double *low_now(const nh_circuit *c, int m) {
    int k = meter_cluster(m);
    return low_of(c) + (k < 0 ? 0 : cluster_of(c)[k].low_row) + m;
}
/* The meter stays below `top` until its cluster is planned again. */
static void set_top(nh_circuit *c, int m, double top) {
    if (top == top_of(c)[m])
        return;
    gauge_of(c)[gauge_index(m)].tops += top - top_of(c)[m];
    top_of(c)[m] = top;
}

/* What a meter shows on its way through some time: a parabola from a to b with a
 * known mean. */
typedef struct course {
    double a, b, mean;
} course;

/* What the low-pass makes of that within h seconds when it stood at y before:
 * from a + to b + mean mean + old y. */
typedef struct passage {
    double h, from, to, mean, old;
} passage;

static passage passage_of(double h) {
    double z = h * (1 / LAG);
    if (z < 0.1) {
        /* Differences of almost the same numbers, by their series. */
        double from = z * z * (-1. / 12 + z * (1. / 20 + z * (-1. / 60 + z / 252)));
        double to = z * z * (1. / 12 + z * (-1. / 30 + z * (1. / 120 - z / 630)));
        double mean = z * (1 + z * (-1. / 2 + z * (3. / 20 + z * (-1. / 30 + z / 168))));
        return (passage){h, from, to, mean, 1 - from - to - mean};
    }
    double old = decay(z), level = (1 - old) / z, mean = 6 / z * (1 + old - 2 * level);
    return (passage){h, level - old - mean / 2, 1 - level - mean / 2, mean, old};
}

static inline double passed(const passage *w, course p, double y) {
    return w->from * p.a + w->to * p.b + w->mean * p.mean + w->old * y;
}

/* The piece of it between two shares of the time. */
static course cut_out(course p, double from, double to) {
    double bulge = 6 * (p.mean - (p.a + p.b) / 2), rise = p.b - p.a + bulge, mid = (from + to) / 2;
    double a = p.a + (rise - bulge * from) * from, b = p.a + (rise - bulge * to) * to;
    return (course){a, b, (a + 4 * (p.a + (rise - bulge * mid) * mid) + b) / 6};
}

/* What the low-pass makes of e^(-t/tau) that has fallen to e, its own response
 * having fallen to ef. */
static double lagged(double tau, double e, double ef, double h, double lag) {
    double d = tau - lag;
    return fabs(d) < 1e-7 * lag ? h / lag * ef : tau * (e - ef) / d;
}

/* A stretch of a closed form that starts u above the goal: the integrals of u and of
 * its square, and what the low-pass makes of them. */
typedef struct stretch {
    double h, scale, u, e, ef;
    double once, twice, low1, low2;
} stretch;

static stretch stretch_of(const cluster_state *s, const form_state *f, nh_time from, nh_time to) {
    double h = seconds(from, to), e = decay(h * s->per_tau), ef = decay(h * (1 / LAG));
    double scale = from == s->at ? 1 : decay(seconds(s->at, from) * s->per_tau), u = s->off * scale;
    return (stretch){.h = h,
                     .scale = scale,
                     .u = u,
                     .e = e,
                     .ef = ef,
                     .once = u * s->tau * (1 - e),
                     .twice = u * u * (s->tau / 2) * (1 - e * e),
                     .low1 = u * f->lag1 * (e - ef),
                     .low2 = u * u * f->lag2 * (e * e - ef)};
}

/* What a cluster does while everything around it stays as it is. */
static form_state *form_now(const nh_circuit *c, int k) {
    return &form_of(c)[FORMS * k + cluster_of(c)[k].form];
}
/* A row for one of the kept forms, with an entry for each meter. */
static inline double *row_of(double *rows, int form) {
    return rows + form * nh_design.meters;
}

/* The integral of a current over the step solved ahead, by the same formula as the
 * voltages, so that charge is conserved to the last digit. */
static inline double step_charge(const nh_circuit *c, const cluster_state *s, int m) {
    return (next_of(c, s)[m] + s->back * last_of(c)[m]) / s->rate;
}

/* Power has no charge. Its mean over the step is that of a parabola through the point
 * before as well: (a + b) / 2 - before (last - a) - after (b - a). */
typedef struct curve {
    double before, after;
} curve;

static curve curve_of(const cluster_state *s, double h) {
    /* A jump comes right at the beginning of the first step, so that b counts, and the
     * power before it is no part of the curve. */
    if (s->order < 2 || s->even)
        return (curve){0, s->order && !s->even ? 0 : -0.5};
    double both = 6 * (s->span1 + h);
    return (curve){h * h / (s->span1 * both), h / both};
}

/* In a step that is long for what happens in it the parabola bends too much. The mean
 * over the crest of a wave is a little above both ends. */
static inline double mean_power(curve w, double last, double a, double b) {
    double mean = (a + b) / 2 - w.before * (last - a) - w.after * (b - a);
    return larger(0, smaller(1.125 * larger(a, b), mean));
}

/* The same for a current of either sign that runs away with a voltage. What the
 * formula of the voltages makes of an exponential is no measure of it. */
static inline double mean_current(curve w, double last, double a, double b) {
    double mean = (a + b) / 2 - w.before * (last - a) - w.after * (b - a);
    double lowest = smaller(0, 1.125 * smaller(a, b)), highest = larger(0, 1.125 * larger(a, b));
    return larger(lowest, smaller(highest, mean));
}

/* How a meter of a cluster that is solved in steps, or rests, goes on between two
 * moments. */
static course course_of(const nh_circuit *c, const cluster_state *s, int m, nh_time from, nh_time to) {
    double a = now_of(c, s)[m], b = next_of(c, s)[m];
    if (s->end == NH_NEVER)
        return (course){a, a, a};
    double h = seconds(s->at, s->end), mean = (a + b) / 2;
    int kind = m < nh_design.meters ? nh_design.meter[m].kind : NH_SOURCE;
    if (kind == NH_HEAT)
        mean = mean_power(curve_of(s, h), last_of(c)[m], a, b);
    else if (kind == NH_STEEP)
        mean = mean_current(curve_of(s, h), last_of(c)[m], a, b);
    else if (kind != NH_VOLTS)
        mean = step_charge(c, s, m) / h;
    course whole = {a, b, mean};
    return from == s->at && to == s->end ? whole : cut_out(whole, seconds(s->at, from) / h, seconds(s->at, to) / h);
}

/* What a net in closed form lets a meter show at time t: its input and its low-pass. */
typedef struct view {
    double input, low;
} view;

static view view_of(const nh_circuit *c, int k, int m, nh_time t) {
    const cluster_state *s = &cluster_of(c)[k];
    stretch w = stretch_of(s, form_now(c, k), s->counted, t > s->counted ? t : s->counted);
    double p0 = row_of(shape0_of(c), s->form)[m], p1 = row_of(shape1_of(c), s->form)[m];
    double p2 = row_of(shape2_of(c), s->form)[m], u = w.u * w.e;
    return (view){.input = p0 + (p1 + p2 * u) * u,
                  .low = p0 + (*low_now(c, m) - p0) * w.ef + p1 * w.low1 + p2 * w.low2};
}

/* The low-passed value of a meter, now or a little later. */
static double low_at(const nh_circuit *c, int m, nh_time t) {
    int k = meter_cluster(m);
    double low = *low_now(c, m);
    if (k < 0) {
        nh_time from = t;
        for (int i = 0; i < nh_design.loads; i++)
            if (nh_design.load[i].amps == m || nh_design.load[i].heat == m)
                from = load_of(c)[i].counted;
        double now = reading_of(c)[m];
        return t > from ? now + (low - now) * decay(seconds(from, t) * (1 / LAG)) : low;
    }
    const cluster_state *s = &cluster_of(c)[k];
    if (t <= s->counted)
        return low;
    if (s->closed)
        return m < nh_design.meters ? view_of(c, k, m, t).low : 0;
    t = earlier(t, s->end);
    passage w = passage_of(seconds(s->counted, t));
    return t > s->counted ? passed(&w, course_of(c, s, m, s->counted, t), low) : low;
}

/* What the meters that share a gauge with m show together without it at time t. */
static double others(const nh_circuit *c, int m, nh_time t) {
    int g = gauge_index(m);
    const nh_gauge_def *d = &nh_design.gauge[g];
    double sum = 0;
    for (int i = d->meters; i < d->meters + d->meter_count; i++) {
        int other = nh_design.gauge_meters[i];
        if (other != m && top_of(c)[other] != 0)
            sum += low_at(c, other, t);
    }
    for (int i = nh_design.meters; g == supply_gauge() && i < c->meters; i += 2)
        if (i != m && top_of(c)[i] != 0)
            sum += low_at(c, i, t);
    return sum;
}

/* Whether a shared gauge can have a new peak while meter m shows `own`. */
static bool may_peak(const nh_circuit *c, int m, double own) {
    const gauge_state *q = &gauge_of(c)[gauge_index(m)];
    return own + q->tops - top_of(c)[m] > q->peak * NOTABLE;
}

/* A meter stood at `own` at time t, which may make a new peak. What several show
 * together is the same for each of them, and is looked at once. */
static void notice(nh_circuit *c, int m, double own, nh_time t) {
    if (!is_shared(m)) {
        peak_of(c)[m] = larger(peak_of(c)[m], fabs(own));
        return;
    }
    gauge_state *q = &gauge_of(c)[gauge_index(m)];
    if (q->looked == t || !may_peak(c, m, fabs(own)))
        return;
    q->looked = t;
    q->peak = larger(q->peak, fabs(own + others(c, m, t)));
}

/* Meters in closed form turn between the moments at which they are counted. What they
 * show together with others is looked at there before any of them is counted further. */
static void catch_crests(nh_circuit *c, int m, nh_time to) {
    int g = gauge_index(m);
    if (g < 0 || gauge_of(c)[g].crest > to)
        return;
    gauge_state *q = &gauge_of(c)[g];
    const nh_gauge_def *d = &nh_design.gauge[g];
    nh_time *crest = crest_of(c);
    q->crest = NH_NEVER;
    for (int i = d->meters; i < d->meters + d->meter_count; i++) {
        int turns = nh_design.gauge_meters[i];
        if (crest[turns] > to) {
            q->crest = earlier(q->crest, crest[turns]);
            continue;
        }
        double own = low_at(c, turns, crest[turns]);
        q->peak = larger(q->peak, fabs(own + others(c, turns, crest[turns])));
        crest[turns] = NH_NEVER;
    }
}

/* The low-pass turns where it meets its input, which starts above it and ends below
 * it. */
static void notice_crest(nh_circuit *c, int m, course p, double y0, double h, nh_time from) {
    double lo = 0, hi = 1, low = y0;
    for (int i = 0; i < 10; i++) {
        double mid = (lo + hi) / 2;
        course first = cut_out(p, 0, mid);
        passage w = passage_of(mid * h);
        low = passed(&w, first, y0);
        if ((first.b - low) * (p.a < 0 ? -1 : 1) > 0)
            lo = mid;
        else
            hi = mid;
    }
    notice(c, m, low, after(from, lo * h));
}

/* Charge that counts for a magnitude when the current goes from a to b. */
static double magnitude(double a, double b, double charge, double h) {
    return a * b < 0 ? (a * a + b * b) / (2 * fabs(a - b)) * h : fabs(charge);
}

static bool is_magnitude(int m) {
    return m < nh_design.meters && (nh_design.meter[m].kind == NH_THROUGH || nh_design.meter[m].kind == NH_STEEP);
}

/* Its mean over a step is that of a curve, not a charge. */
static bool is_curved(int m) {
    return m < nh_design.meters && (nh_design.meter[m].kind == NH_HEAT || nh_design.meter[m].kind == NH_STEEP);
}

/* Meter m follows a course between two moments. */
static void count_course(nh_circuit *c, int m, course p, const passage *w, nh_time from, nh_time to) {
    double *low = low_now(c, m), y0 = *low, y1 = passed(w, p, y0), charge = p.mean * w->h;
    if (p.a == 0 && p.b == 0 && y0 == 0 && charge == 0)
        return;
    ever_of(c)[m] += is_magnitude(m) ? magnitude(p.a, p.b, charge, w->h) : charge;
    *low = (y1 + NOTHING) - NOTHING;
    if (gauge_index(m) < 0)
        return;
    if (fabs(p.a) > fabs(y0) && fabs(p.b) <= fabs(y1))
        notice_crest(c, m, p, y0, w->h, from);
    notice(c, m, y1, to);
}

/* Whether the low-pass may have been higher in between: it turned, and that matters. In
 * the end both may be zero. */
static inline int64_t is_crest(double a, double b, double y0, double y1, double peak) {
    return (fabs(a) > NOTABLE * peak) & (fabs(a) > fabs(y0)) & (fabs(b) <= fabs(y1));
}

/* n currents that stand in a row go through a whole step, from a to b. Returns whether
 * one of them needs a closer look, because it changed its sign or may have been higher
 * in between. */
static inline int64_t count_currents(int n, bool through, const passage *w, double back, double per_rate,
                                     const double *restrict a, const double *restrict b, const double *restrict last,
                                     const double *restrict y0, double *restrict y1, double *restrict ever,
                                     double *restrict peak) {
    double from = w->from, to = w->to, mean = w->mean / w->h, old = w->old;
    int64_t odd = 0;
    IN_PAIRS
    for (int i = 0; i < n; i++) {
        double charge = (b[i] + back * last[i]) * per_rate;
        double y = (from * a[i] + to * b[i] + mean * charge + old * y0[i] + NOTHING) - NOTHING;
        odd |= is_crest(a[i], b[i], y0[i], y, peak[i]);
        if (through)
            odd |= a[i] * b[i] < 0;
        ever[i] += through ? fabs(charge) : charge;
        y1[i] = y;
        peak[i] = larger(peak[i], fabs(y));
    }
    return odd;
}

/* The same for n powers. */
static inline int64_t count_powers(int n, const passage *w, curve v, const double *restrict a, const double *restrict b,
                                   const double *restrict last, const double *restrict y0, double *restrict y1,
                                   double *restrict ever, double *restrict peak) {
    double from = w->from, to = w->to, mean = w->mean, old = w->old, h = w->h;
    int64_t odd = 0;
    IN_PAIRS
    for (int i = 0; i < n; i++) {
        double watts = mean_power(v, last[i], a[i], b[i]);
        double y = (from * a[i] + to * b[i] + mean * watts + old * y0[i] + NOTHING) - NOTHING;
        odd |= is_crest(a[i], b[i], y0[i], y, peak[i]);
        ever[i] += watts * h;
        y1[i] = y;
        peak[i] = larger(peak[i], fabs(y));
    }
    return odd;
}

/* And for n currents that run away with a voltage. */
static inline int64_t count_steep(int n, const passage *w, curve v, const double *restrict a, const double *restrict b,
                                  const double *restrict last, const double *restrict y0, double *restrict y1,
                                  double *restrict ever, double *restrict peak) {
    int64_t odd = 0;
    for (int i = 0; i < n; i++) {
        course p = {a[i], b[i], mean_current(v, last[i], a[i], b[i])};
        double y = (passed(w, p, y0[i]) + NOTHING) - NOTHING;
        odd |= is_crest(a[i], b[i], y0[i], y, peak[i]) | (a[i] * b[i] < 0);
        ever[i] += fabs(p.mean) * w->h;
        y1[i] = y;
        peak[i] = larger(peak[i], fabs(y));
    }
    return odd;
}

static inline void highest_of(int n, const double *restrict a, const double *restrict b, double *restrict peak) {
    IN_PAIRS
    for (int i = 0; i < n; i++)
        peak[i] = larger(peak[i], larger(fabs(a[i]), fabs(b[i])));
}

/* What the rows could not tell. */
static void look_closer(nh_circuit *c, const cluster_state *s, int first, int n, const double *a, const double *b,
                        const double *y0, const double *y1, double h) {
    for (int m = first; m < first + n; m++) {
        if (is_magnitude(m) && a[m] * b[m] < 0) {
            bool steep = nh_design.meter[m].kind == NH_STEEP;
            double counted = steep ? course_of(c, s, m, s->at, s->end).mean * h : step_charge(c, s, m);
            ever_of(c)[m] += magnitude(a[m], b[m], 0, h) - fabs(counted);
        }
        if (is_crest(a[m], b[m], y0[m], y1[m], peak_of(c)[m]))
            notice_crest(c, m, course_of(c, s, m, s->at, s->end), y0[m], h, s->at);
    }
}

/* The meters of a cluster go through the whole step solved ahead. */
static void count_step(nh_circuit *c, int k, const passage *w) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double back = s->back, per_rate = 1 / s->rate, *ever = ever_of(c), *peak = peak_of(c);
    const double *a = now_of(c, s), *b = next_of(c, s), *last = last_of(c), *y0 = low_of(c) + s->low_row;
    double *y1 = low_of(c) + (c->meters - s->low_row);
    curve v = curve_of(s, w->h);
    int m = d->meters, n = d->magnitudes, volts = m + d->summed;
    int64_t odd =
        count_currents(n, true, w, back, per_rate, a + m, b + m, last + m, y0 + m, y1 + m, ever + m, peak + m);
    m += n;
    n = d->currents - n;
    odd |= count_currents(n, false, w, back, per_rate, a + m, b + m, last + m, y0 + m, y1 + m, ever + m, peak + m);
    m += n;
    n = d->powers - d->currents;
    odd |= count_powers(n, w, v, a + m, b + m, last + m, y0 + m, y1 + m, ever + m, peak + m);
    m += n;
    odd |= count_steep(volts - m, w, v, a + m, b + m, last + m, y0 + m, y1 + m, ever + m, peak + m);
    s->low_row = c->meters - s->low_row;
    if (odd)
        look_closer(c, s, d->meters, d->summed, a, b, y0, y1, w->h);
    for (int i = d->shared; i < d->shared + d->shared_count; i++) {
        m = nh_design.shared_meters[i];
        if (!may_peak(c, m, top_of(c)[m]))
            continue;
        if (fabs(a[m]) > fabs(y0[m]) && fabs(b[m]) <= fabs(y1[m]))
            notice_crest(c, m, course_of(c, s, m, s->at, s->end), y0[m], w->h, s->at);
        notice(c, m, y1[m], s->end);
    }
    highest_of(d->meter_count - d->rails - d->summed, a + volts, b + volts, peak + volts);
}

/* Meters first .. first + n go through a piece of a step, or stand still. */
static void count_piece(nh_circuit *c, int k, int first, int n, const passage *w, nh_time from, nh_time to) {
    const cluster_state *s = &cluster_of(c)[k];
    for (int m = first; m < first + n; m++) {
        course p = course_of(c, s, m, from, to);
        if (m < nh_design.meters && nh_design.meter[m].kind == NH_VOLTS)
            peak_of(c)[m] = larger(peak_of(c)[m], larger(fabs(p.a), fabs(p.b)));
        else
            count_course(c, m, p, w, from, to);
    }
}

/* ---------------------------------------------------- measurements of nets */

static bool is_active(const nh_circuit *c, int w) {
    const nh_watch_def *d = &nh_design.watch[w];
    return d->kind != NH_CELL || part_of(c)[nh_design.pin[d->index].part].on;
}

/* On its way up or down a supply takes its signals along. What they do meanwhile
 * says nothing about their drivers. */
static bool is_steady(const nh_circuit *c, int w) {
    const nh_watch_def *d = &nh_design.watch[w];
    return x_of(c)[d->supply] - x_of(c)[d->ground] >= d->steady;
}

/* The slowest way between 30 and 70 % of the supply of the first input. */
static void follow_edge(nh_circuit *c, int k, int p, int net, double from, double to) {
    const nh_net_def *d = &nh_design.net[net];
    double lo = 0.3 * d->swing, hi = 0.7 * d->swing;
    if (((from < lo) == (to < lo) && (from < hi) == (to < hi)) || !is_active(c, d->cell) || !is_steady(c, d->cell))
        return;
    net_state *n = &net_of(c)[net];
    const cluster_state *s = &cluster_of(c)[k];
    bool up = to > from;
    double near = up ? lo : hi, far = up ? hi : lo, *slowest = up ? &n->rise : &n->fall;
    bool enters = (from < near) != (to < near), leaves = (from < far) != (to < far);
    if (enters && leaves && s->closed) {
        const form_state *f = form_now(c, k);
        *slowest = larger(*slowest, up ? f->rise : f->fall);
        n->edge = 0;
        return;
    }
    if (enters) {
        n->edge = up ? 1 : -1;
        n->edge_at = s->at;
        n->edge_more = reach(c, k, p, near, near);
    }
    if (leaves) {
        if (n->edge == (up ? 1 : -1))
            *slowest = larger(*slowest, seconds(n->edge_at, s->at) + (reach(c, k, p, far, far) - n->edge_more));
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

static void follow_windows(nh_circuit *c, int net, double v) {
    for (int i = 0, left = net_of(c)[net].windows; left > 0; i++) {
        window_state *w = &c->window[i];
        if (!w->open || w->net != net)
            continue;
        w->min = smaller(w->min, v);
        w->max = larger(w->max, v);
        left--;
    }
}

/* Net at position p went from v0 to v1. */
static void follow_net(nh_circuit *c, int k, int p, int net, nh_time from, nh_time to, double v0, double v1,
                       double area) {
    const nh_net_def *d = &nh_design.net[net];
    net_state *n = &net_of(c)[net];
    n->min = smaller(n->min, v1);
    n->max = larger(n->max, v1);
    n->integral += area;
    if (d->cell >= 0)
        follow_edge(c, k, p, net, v0, v1);
    if (d->volts > 0)
        follow_supply(c, k, p, net, from, to, v0, v1);
    if (n->windows)
        follow_windows(c, net, v1);
    if (n->traced)
        trace_to(c, k, p, net, to);
}

/* The net starts to move. Remembers where, for the worst levels between edges. */
static void leave_level(nh_circuit *c, int p, double v, int way, bool jumped) {
    int net = nh_design.net_of[p], cell = net < 0 ? -1 : nh_design.net[net].cell;
    if (cell < 0 || way == 0)
        return;
    net_state *n = &net_of(c)[net];
    const watch_state *w = &watch_of(c)[cell];
    if (way != n->way || (jumped && (w->high ? v >= w->up : v <= w->down)))
        n->level = is_steady(c, cell) ? v : NAN;
    n->way = (int8_t)way;
}

/* How often an input was in doubt and came back without switching. */
static void doubt(nh_circuit *c, int w, double v) {
    watch_state *q = &watch_of(c)[w];
    bool sure = q->high ? v >= q->up : v <= q->down;
    if (sure != q->doubt)
        return;
    const nh_watch_def *d = &nh_design.watch[w];
    if (d->kind != NH_CELL || !is_active(c, w) || (!sure && !is_steady(c, w)))
        return;
    if (sure)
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
    return foreseen(q, h) + q->late - left_of(q->late, q->late_delay, h);
}

/* Clusters that take their steps together: k alone, or the supply cluster and those
 * that joined it. */
static int group_size(const nh_circuit *c, int k) {
    return k ? 1 : 1 + c->joined;
}
static int member(const nh_circuit *c, int k, int i) {
    return i ? member_of(c)[i - 1] : k;
}

static void count_steps(nh_circuit *c, int k, nh_time to);

/* The supplies and everybody with them rest until t. */
static void rest_until(nh_circuit *c, nh_time t) {
    for (int i = 0; i < group_size(c, 0); i++) {
        count_steps(c, member(c, 0, i), t);
        cluster_of(c)[member(c, 0, i)].at = t;
    }
}

/* While the supply cluster rests and everybody takes what is expected, its last
 * point moves along, so that a change counts from the time at which it happens. */
static void supply_follows(nh_circuit *c, nh_time t) {
    const cluster_state *s = &cluster_of(c)[0];
    if (!s->rest || c->calm || t <= s->at)
        return;
    for (int i = 0; i < nh_design.taps; i++) {
        const tap_state *q = &tap_of(c)[i];
        if (q->amps != q->assumed || q->slope != 0 || q->at != s->at)
            return;
    }
    rest_until(c, t);
    for (int i = 0; i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        q->owed = left_of(q->owed, q->delay, seconds(q->at, t));
        q->at = t;
    }
}

/* When that part will be as large as the limit. */
static nh_time missing_due(const nh_circuit *c, const tap_state *q) {
    const cluster_state *s = &cluster_of(c)[0];
    double a = q->amps - q->assumed - q->assumed_slope * seconds(s->at, q->at);
    double b = q->slope - q->assumed_slope, now = missing(c, q, q->at), best = 1e30;
    if (fabs(now) >= q->limit)
        return q->at;
    /* After the end of its step the supply cluster asks anew. */
    if (s->end != NH_NEVER) {
        double h = s->end > q->at ? seconds(q->at, s->end) : 0;
        if (fabs(now) + h * (fabs(a) + h / 2 * fabs(b)) < q->limit)
            return NH_NEVER;
    }
    if (b == 0)
        return a == 0 ? NH_NEVER : after(q->at, (q->limit - (a > 0 ? now : -now)) / fabs(a));
    /* now + a h + b/2 h^2 = +-limit */
    for (int sign = -1; sign <= 1; sign += 2) {
        double rest = now - sign * q->limit, inside = a * a - 2 * b * rest;
        if (inside < 0)
            continue;
        double w = -(a + (a < 0 ? -sqrt(inside) : sqrt(inside))), h1 = w / b, h2 = w != 0 ? 2 * rest / w : -1;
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

/* A supply at rest has shown its meters that much, V or A, so near is the same to them. */
static double blur(double x) {
    return UNSEEN * fabs(x) + FAINT;
}

/* When supplies at rest have to look at what a tap draws: as soon as it leaves its
 * window, and a while after it went beyond what their meters have seen. */
static nh_time calm_due(tap_state *q) {
    double a = q->amps, b = q->slope, most = q->most + blur(q->most), least = q->least - blur(q->least);
    if (a > most || a < least)
        q->beyond = earlier(q->beyond, q->at);
    else
        q->beyond = b == 0 ? NH_NEVER : after(q->at, ((b > 0 ? most : least) - a) / b);
    if (a < q->low || a > q->high || q->heap > SOON * q->limit)
        return q->at;
    nh_time leaves = b == 0 ? NH_NEVER : after(q->at, ((b > 0 ? q->high : q->low) - a) / b);
    return q->beyond < NH_NEVER - NOTICED ? earlier(leaves, q->beyond + NOTICED) : leaves;
}

static void set_tap_due(nh_circuit *c, int i) {
    const cluster_state *s = &cluster_of(c)[0];
    tap_state *q = &tap_of(c)[i];
    nh_time t = NH_NEVER;
    if (!s->stale)
        t = c->calm ? calm_due(q) : s->rest ? earlier(missing_due(c, q), debt_due(c, q)) : missing_due(c, q);
    set_due(c, nh_design.clusters + i, t);
}

/* A charge leaves a tap at once. In the long run that is a current of up to `leak`. */
static void heap_up(tap_state *q, nh_time t, double charge) {
    double left = q->heap - (t > q->heaped ? q->leak * seconds(q->heaped, t) : 0);
    if (left <= 0) {
        left = 0;
        q->empty = t;
    }
    q->heap = left + fabs(charge);
    q->heaped = t;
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
}

/* Time constant of two charges together. Their current is the sum of the single ones,
 * so that a net without any path, which takes hours, does not hold up the others. */
static double joint_delay(double charge, double delay, double more, double more_delay) {
    if (more == 0 || charge == 0)
        return more == 0 ? delay : more_delay;
    return (fabs(charge) + fabs(more)) / (fabs(charge) / delay + fabs(more) / more_delay);
}

/* A charge that was just announced flows with this time constant. */
static void owe(tap_state *q, double charge, double delay) {
    q->delay = joint_delay(q->owed, larger(q->delay, q->gentle), charge, larger(delay, q->gentle));
    q->owed += charge;
}

/* What should have left the tap by now. It comes from answers that were not quite as
 * expected in a step of h seconds. There it did no harm, but all at once it might. */
static void find_late(tap_state *q, double h) {
    double late = q->drawn - q->owed, slow = larger(h, q->gentle);
    q->late_delay = joint_delay(q->late, larger(q->late_delay, q->gentle), late - q->late, slow);
    q->late = late;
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
    int i = nh_design.tap_of[p];
    tap_state *r = &tap_of(c)[i];
    double more = amps - (q->amps + q->slope * seconds(q->at, t));
    if (more != 0 || slope != q->slope || lump != 0) {
        draw(c, i, t, more, slope - q->slope, lump);
        owe(r, lump, delay);
    }
    r->kicks += fabs(more) * 1e-6 + fabs(lump) > r->limit * 1e-3;
    if (c->calm && lump != 0)
        heap_up(r, t, lump);
    set_tap_due(c, i);
    q->at = t;
    q->amps = amps;
    q->slope = slope;
    q->lump = lump;
}

/* What really was taken up to t replaces what was announced. The cluster is about to
 * tell what comes next, and then it shows when that matters. */
static void settle_rail(nh_circuit *c, int p, nh_time from, nh_time to, double charge) {
    piece_state *q = &piece_of(c)[p];
    tap_state *r = &tap_of(c)[nh_design.tap_of[p]];
    double wrong = charge - told(q, from, to);
    r->drawn += wrong;
    if (q->lump != 0)
        r->owed += wrong; /* what has not flowed yet is not coming any more */
    q->amps += q->slope * seconds(q->at, to);
    q->at = to;
    q->lump = 0;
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

/* When a watch of a net in closed form is going to switch, which is at v at time t. */
static nh_time cross_closed(const nh_circuit *c, int k, int w, nh_time t, double v) {
    const cluster_state *s = &cluster_of(c)[k];
    const level_state *q = &level_of(c)[s->form * nh_design.watches + w];
    const watch_state *now = &watch_of(c)[w];
    if (switches(now, v, q->up, q->down))
        return t;
    if (!switches(now, s->goal, q->up, q->down))
        return NH_NEVER;
    nh_time cross = after(s->at, s->tau * (s->log_off - (now->high ? q->to_down : q->to_up)));
    return cross > t ? cross : t;
}

/* The same for a cluster that is solved in steps, whose nodes have the values x at
 * its last point and y at the end of its step. The levels move with the supply. */
static nh_time cross_step(const nh_circuit *c, int k, int w, const double *x, const double *y, nh_time t) {
    const cluster_state *s = &cluster_of(c)[k];
    const watch_state *q = &watch_of(c)[w];
    int at = nh_design.watch[w].at;
    double up, down;
    levels(c, w, x, t, &up, &down);
    if (s->end == NH_NEVER)
        return switches(q, x[at], up, down) ? t : NH_NEVER;
    double h = seconds(s->at, s->end), curve = bow(c, s, at, h), sign = q->high ? -1 : 1;
    double first = sign * (x[at] - (q->high ? down : up)), last = sign * (y[at] - (q->high ? q->down : q->up));
    if (larger(first, last) + fabs(curve) * (h * h / 4) < 0)
        return NH_NEVER;
    curve *= sign;
    double wait = first_rise(first, (last - first) / h - h * curve, curve, seconds(s->at, t), h);
    return wait < 0 ? NH_NEVER : earlier(after(s->at, wait), s->end);
}

/* The supply of this part is there, but it has been away a moment ago. */
static bool is_pausing(const nh_circuit *c, int w) {
    const nh_watch_def *d = &nh_design.watch[w];
    return d->kind == NH_POWERED && watch_of(c)[w].high && !part_of(c)[d->index].on;
}

/* Finds out when the watches of a cluster are going to switch, from time t on, and when
 * parts have paused long enough. Returns the first of these moments. */
static nh_time aim(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    const double *x = x_of(c), *y = s->closed || s->end == NH_NEVER ? x : y_of(c);
    double v = s->closed && t > s->at ? value_at(c, k, d->at, t) : x[d->at];
    nh_time first = NH_NEVER;
    for (int i = d->watches; i < d->watches + d->watch_count; i++) {
        watch_state *q = &watch_of(c)[i];
        q->cross = NH_NEVER;
        if (!is_active(c, i))
            continue;
        if (s->closed) {
            const level_state *l = &level_of(c)[s->form * nh_design.watches + i];
            q->up = l->up;
            q->down = l->down;
            q->cross = cross_closed(c, k, i, t, v);
        } else {
            levels(c, i, y, t, &q->up, &q->down);
            q->cross = cross_step(c, k, i, x, y, t);
        }
        if (is_pausing(c, i))
            q->cross = earlier(q->cross, part_of(c)[nh_design.watch[i].index].ready);
        first = earlier(first, q->cross);
    }
    return first;
}

/* The first moment that aim() has found and that has not passed yet. */
static nh_time next_cross(const nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    nh_time first = NH_NEVER;
    for (int i = d->watches; i < d->watches + d->watch_count; i++)
        first = earlier(first, watch_of(c)[i].cross);
    return first;
}

/* The halves of a pin's protection that start or stop to conduct when its net comes
 * close to v. */
static int bends_at(const nh_circuit *c, int pin, double v) {
    const nh_pin_def *d = &nh_design.pin[pin];
    int now = pin_of(c)[pin].guard;
    double under = corner_of(d, BELOW, x_of(c)) - v, over = v - corner_of(d, ABOVE, x_of(c));
    return ((now & BELOW ? under < 0 : under > 0) ? BELOW : 0) | ((now & ABOVE ? over < 0 : over > 0) ? ABOVE : 0);
}

/* When the protection of a pin starts or stops to conduct in closed form. With
 * `now` those whose time that is do it. */
static nh_time find_bend(nh_circuit *c, int k, nh_time now) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    nh_time first = NH_NEVER;
    for (int i = d->pins; i < d->pins + d->guarded; i++) {
        int pin = nh_design.cluster_pins[i], bends = bends_at(c, pin, s->goal);
        for (int half = BELOW; half <= ABOVE; half++) {
            if (!(bends & half))
                continue;
            double corner = corner_of(&nh_design.pin[pin], half, x_of(c));
            nh_time t = after(s->at, reach(c, k, d->at, corner, corner));
            if (t <= s->at)
                t = s->at + 1;
            if (t == now)
                set_guard(c, pin, pin_of(c)[pin].guard ^ half);
            first = earlier(first, t);
        }
    }
    return first;
}

static void set_cluster_due(nh_circuit *c, int k, nh_time crossing) {
    const cluster_state *s = &cluster_of(c)[k];
    nh_time t = earlier(crossing, s->end);
    set_due(c, k, s->closed ? earlier(t, earlier(s->bend, s->piece)) : t);
}

/* ------------------------------------------------------------- closed form */

/* Something with a straight characteristic between a net and a fixed voltage. */
typedef struct branch {
    double siemens, farads;
    double volts;                  /* of the far end */
    double drop;                   /* part of these that turns into heat */
    double counts;                 /* -1 when `amps` counts what leaves the net, else 1 */
    int amps, heat, across, stage; /* meters, or -1 */
    int to;                        /* position of the far end */
} branch;

/* Everything on the net of a cluster in closed form. */
static int branches(nh_circuit *c, int k, branch *out) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const double *x = x_of(c);
    int n = 0;
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        bool first = e->at[0] == d->at;
        int far = first ? e->at[1] : e->at[0];
        double value = card_of(c)[e->card];
        bool store = e->kind == NH_CAPACITOR;
        /* An element is measured from its first node to its second, a part with a supply
         * pin where current enters it, which is the far end. */
        bool leaves = first && e->amps >= 0 && nh_design.meter[e->amps].kind == NH_THROUGH;
        out[n++] = (branch){.siemens = store ? 0 : value,
                            .farads = store ? value : 0,
                            .volts = x[far],
                            .counts = leaves ? -1 : 1,
                            .amps = e->amps,
                            .heat = store ? -1 : e->heat,
                            .across = e->volts,
                            .stage = -1,
                            .to = far};
    }
    const path *w = paths_of(c, k);
    for (int i = 0; i < cluster_of(c)[k].paths; i++, w++)
        out[n++] = (branch){.siemens = w->g,
                            .volts = x[w->to] + w->volts,
                            .drop = w->guard >= 0 ? w->volts : 0,
                            .counts = 1,
                            .amps = w->amps,
                            .heat = w->heat,
                            .across = -1,
                            .stage = w->stage,
                            .to = w->to};
    return n;
}

/* A time constant like that of the low-pass, or twice as long, would leave nothing
 * to divide by. */
static double unlike(double tau) {
    for (int i = 1; i <= 2; i++)
        if (fabs(tau - i * LAG) < 1e-6 * LAG)
            tau = i * LAG + 1e-6 * LAG;
    return tau;
}

/* Works out what a net does while its pins and supplies are as they are now. */
static void shape_form(nh_circuit *c, int k, int form) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    form_state *f = &form_of(c)[FORMS * k + form];
    double *shape[3] = {row_of(shape0_of(c), form), row_of(shape1_of(c), form), row_of(shape2_of(c), form)};
    rail_state *rail = rail_of(c) + form * nh_design.positions;
    branch b[d->element_count + PATHS * d->pin_count + 1];
    int n = branches(c, k, b);
    double siemens = leak_of(c)[d->at], farads = farads_of(c)[d->at], amps = 0;
    for (int i = 0; i < n; i++) {
        siemens += b[i].siemens;
        farads += b[i].farads;
        amps += b[i].siemens * b[i].volts;
    }
    f->goal = amps / siemens;
    f->tau = unlike(farads / siemens);
    f->lag1 = f->tau / (f->tau - LAG);
    f->lag2 = f->tau / (f->tau - 2 * LAG);
    f->farthest = 0;
    for (int m = d->meters; m < d->meters + d->meter_count; m++) {
        shape[0][m] = shape[1][m] = shape[2][m] = 0;
        row_of(room_of(c), form)[m] = -ALWAYS;
        turn_of(c)[form * nh_design.meters + m] = (turn_state){-ALWAYS, 0, 0, 0};
    }
    for (int p = d->at; p < d->at + 1 + d->rails; p++)
        rail[p] = (rail_state){0, 0, 0, 0};
    for (int i = 0; i < n; i++) {
        double w = b[i].volts - f->goal, g = b[i].siemens, i0 = g * w, i1 = b[i].farads / f->tau - g;
        double shows[4][3] = {{i0 * b[i].counts, i1 * b[i].counts, 0},
                              {i0 * (w - b[i].drop), i1 * (w - b[i].drop) - i0, -i1},
                              {w, -1, 0},
                              {i0, i1, 0}};
        int meter[4] = {b[i].amps, b[i].heat, b[i].across, b[i].stage};
        for (int j = 0; j < 4; j++)
            for (int part = 0; meter[j] >= 0 && part < 3; part++)
                shape[part][meter[j]] += shows[j][part];
        if (b[i].to == 0)
            continue;
        rail[b[i].to].steady += i0;
        rail[b[i].to].swing += i1;
        rail[b[i].to].at_once += g;
    }
    for (int p = d->at + 1; p < d->at + 1 + d->rails; p++)
        rail[p].later = rail[p].at_once * (1 - rail[p].at_once / siemens);
    double swing = nh_design.net[nh_design.net_of[d->at]].swing, lo = 0.3 * swing, hi = 0.7 * swing;
    f->rise = f->goal > hi ? f->tau * nh_log((f->goal - lo) / (f->goal - hi)) : 0;
    f->fall = f->goal < lo ? f->tau * nh_log((hi - f->goal) / (lo - f->goal)) : 0;
    for (int i = d->watches; i < d->watches + d->watch_count; i++) {
        level_state *q = &level_of(c)[form * nh_design.watches + i];
        levels(c, i, x_of(c), cluster_of(c)[k].at, &q->up, &q->down);
        q->to_up = nh_log(f->goal - q->up);
        q->to_down = nh_log(q->down - f->goal);
    }
    f->bends = false;
    for (int i = d->pins; i < d->pins + d->guarded; i++)
        f->bends |= bends_at(c, nh_design.cluster_pins[i], f->goal) != 0;
}

/* Finds the voltages between which no protection of a net has to start. */
static void find_calm(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    const double *x = x_of(c);
    s->lowest = -ALWAYS;
    s->highest = ALWAYS;
    for (int i = d->pins; i < d->pins + d->guarded; i++) {
        const nh_pin_def *q = &nh_design.pin[nh_design.cluster_pins[i]];
        s->lowest = larger(s->lowest, corner_of(q, BELOW, x));
        s->highest = smaller(s->highest, corner_of(q, ABOVE, x));
    }
}

/* The form of a net with its pins as they are, one of those that are kept or a new
 * one in the place of the oldest. */
static int find_form(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    const uint8_t *now = wiring_of(c) + d->pins;
    for (int form = 0; form < s->forms; form++) {
        const uint8_t *kept = now + (form + 1) * nh_design.pins;
        int same = 0;
        while (same < d->pin_count && now[same] == kept[same])
            same++;
        if (same == d->pin_count)
            return form;
    }
    int form = s->forms < FORMS ? s->forms++ : s->oldest;
    s->oldest = (form + 1) % FORMS;
    for (int i = d->pins; i < d->pins + d->pin_count; i++)
        wiring_of(c)[(form + 1) * nh_design.pins + i] = wiring_of(c)[i];
    shape_form(c, k, form);
    return form;
}

/* Announces an exponential current. A small charge is owed; a large one is told in
 * pieces that are right at their ends. */
static void tell_decline(nh_circuit *c, int k, int p, const rail_state *r) {
    cluster_state *s = &cluster_of(c)[k];
    piece_state *q = &piece_of(c)[p];
    double swing = r->swing * s->off, rest = swing * s->tau, limit = tap_of(c)[nh_design.tap_of[p]].limit;
    if (fabs(rest) <= limit / 8) {
        tell(c, p, s->at, r->steady, 0, rest, s->tau);
    } else {
        nh_time end = after(s->at, s->tau / 2);
        double h = seconds(s->at, end), charge = r->steady * h + rest * (1 - decay(h * s->per_tau));
        /* What is over sooner than time can tell counts with its mean. */
        double first = h < s->tau ? r->steady + swing : charge / h;
        tell(c, p, s->at, first, 2 * (charge - first * h) / (h * h), 0, 0);
        s->piece = earlier(s->piece, end);
    }
    q->steady = r->steady;
    q->swing = rest;
    q->at_once = r->at_once;
    q->later = r->later;
    q->delay = s->tau;
    q->until = ALWAYS;
}

/* The current through protection and where it is heading. */
static void watch_guards(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    const path *w = paths_of(c, k);
    s->clamped = false;
    for (int i = d->pins; i < d->pins + d->guarded; i++) {
        pin_state *p = &pin_of(c)[nh_design.cluster_pins[i]];
        p->clamp = p->clamp_next = 0;
    }
    for (int i = 0; i < s->paths; i++, w++) {
        if (w->guard < 0)
            continue;
        double u = x_of(c)[w->to] + w->volts - s->goal;
        pin_of(c)[w->guard].clamp += w->forward * w->g * (u - s->off);
        pin_of(c)[w->guard].clamp_next += w->forward * w->g * u;
        s->clamped = true;
    }
}

/* Where a low-passed current y that starts at y0 meets its input p0 + p1 e + p2 e^2:
 * s after the start, and at most h. That is where it turns, so the moment need not be
 * found precisely. */
typedef struct meeting {
    double wait, low;
} meeting;

static meeting meeting_of(double p0, double p1, double p2, double tau, double y0, double h) {
    double lo = 0, hi = h, side = p0 + p1 + p2 - y0;
    meeting found = {h, y0};
    for (int i = 0; i < 60 && hi - lo > 0.03 * hi; i++) {
        double s = lo > 0 ? sqrt(lo * hi) : hi / 16;
        double e = decay(s / tau), ef = decay(s * (1 / LAG));
        double y = p0 + (y0 - p0) * ef + p1 * lagged(tau, e, ef, s, LAG) + p2 * lagged(tau / 2, e * e, ef, s, LAG);
        if ((p0 + (p1 + p2 * e) * e - y) * side > 0) {
            lo = s;
        } else {
            hi = s;
            found = (meeting){s, y};
        }
    }
    return found;
}

/* How much the start of the low-pass counts towards a peak, whose sign is that of
 * the input. */
static inline double towards(double input, double low) {
    return input < 0 ? -low : low;
}

/* Meters that share their gauge are looked at ahead: when the low-pass will turn on its
 * way, if that may make a new peak. A net that goes to and fro does the same again and
 * again, so the last turn is remembered. */
static void foresee_peaks(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    double u = s->counted == s->at ? s->off : s->off * decay(seconds(s->at, s->counted) * s->per_tau);
    for (int i = d->shared; i < d->shared + d->shared_count; i++) {
        int m = nh_design.shared_meters[i];
        gauge_state *g = &gauge_of(c)[gauge_index(m)];
        double p0 = row_of(shape0_of(c), s->form)[m], y0 = *low_now(c, m);
        double p1 = row_of(shape1_of(c), s->form)[m] * u, p2 = row_of(shape2_of(c), s->form)[m] * u * u;
        double input = p0 + p1 + p2, base = larger(fabs(y0), fabs(p0));
        double pulse = base + (fabs(p1) + fabs(p2) / 2) * s->tau * (1 / LAG);
        set_top(c, m, smaller(larger(base, fabs(input)), pulse));
        crest_of(c)[m] = NH_NEVER;
        double rest = g->tops - top_of(c)[m], enough = g->peak * NOTABLE;
        if (fabs(input) <= fabs(y0) || top_of(c)[m] + rest <= enough)
            continue;
        turn_state *q = &turn_of(c)[s->form * nh_design.meters + m];
        double start = towards(input, y0), close = 1e-3 * fabs(input);
        if (start <= q->start + close && fabs(input) <= q->input + close && q->height + rest <= enough)
            continue;
        if (fabs(start - q->start) > close || fabs(fabs(input) - q->input) > close) {
            meeting turn = meeting_of(p0, p1, p2, s->tau, y0, 10 * (LAG + s->tau));
            *q = (turn_state){start, fabs(input), turn.wait, fabs(turn.low)};
        }
        crest_of(c)[m] = after(s->counted, q->wait);
        g->crest = earlier(g->crest, crest_of(c)[m]);
    }
}

/* Meters of a net in closed form, as count_row(). */
static inline int64_t decline_row(int n, bool through, const stretch *w, const double *restrict p0,
                                  const double *restrict p1, const double *restrict p2, const double *restrict y0,
                                  double *restrict y1, double *restrict ever, double *restrict peak,
                                  const double *restrict room) {
    double u = w->u, v = w->u * w->e, h = w->h, once = w->once, twice = w->twice;
    double low1 = w->low1, low2 = w->low2, old = w->ef;
    int64_t odd = 0;
    IN_PAIRS
    for (int i = 0; i < n; i++) {
        double square = through ? 0 : p2[i];
        double first = p0[i] + (p1[i] + square * u) * u, last = p0[i] + (p1[i] + square * v) * v;
        double charge = p0[i] * h + p1[i] * once + square * twice;
        double y = (p0[i] * (1 - old) + p1[i] * low1 + square * low2 + y0[i] * old + NOTHING) - NOTHING;
        odd |= is_crest(first, last, y0[i], y, peak[i]) & (towards(first, y0[i]) > room[i] + 1e-3 * peak[i]);
        if (through)
            odd |= first * last < 0;
        ever[i] += through ? fabs(charge) : charge;
        y1[i] = y;
        peak[i] = larger(peak[i], fabs(y));
    }
    return odd;
}

/* What decline_row() could not tell. */
static void look_back(nh_circuit *c, int k, const stretch *w, const double *y0, const double *y1) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    double *room = row_of(room_of(c), s->form);
    for (int m = d->meters; m < d->meters + d->summed; m++) {
        double p0 = row_of(shape0_of(c), s->form)[m], p1 = row_of(shape1_of(c), s->form)[m];
        double p2 = row_of(shape2_of(c), s->form)[m], u = w->u, v = w->u * w->e;
        double first = p0 + (p1 + p2 * u) * u, last = p0 + (p1 + p2 * v) * v;
        if (nh_design.meter[m].kind == NH_THROUGH && first * last < 0) {
            double zero = -p0 / p1, charge = p0 * w->h + p1 * w->once;
            double before = p0 * s->tau * nh_log(u / zero) + p1 * s->tau * (u - zero);
            ever_of(c)[m] += fabs(before) + fabs(charge - before) - fabs(charge);
        }
        if (is_shared(m) || fabs(first) <= fabs(y0[m]) || fabs(last) > fabs(y1[m]))
            continue;
        notice(c, m, meeting_of(p0, p1 * u, p2 * u * u, s->tau, y0[m], w->h).low, s->counted);
        if (s->counted == s->at)
            room[m] = towards(first, y0[m]);
    }
}

/* What has gone through the protection of the pins. */
static void count_guards(nh_circuit *c, int k, const stretch *w, nh_time to) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    for (int i = d->pins; i < d->pins + d->guarded; i++) {
        pin_state *p = &pin_of(c)[nh_design.cluster_pins[i]];
        if (p->clamp == 0 && p->clamp_next == 0)
            continue;
        double last = p->clamp_next, more = (p->clamp - last) * w->scale;
        double ef = decay(w->h * (1 / SLOW_LAG));
        double low = last * (1 - ef) + more * lagged(s->tau, w->e, ef, w->h, SLOW_LAG);
        count_clamp(p, larger(last + more, last + more * w->e), last * w->h + more * s->tau * (1 - w->e), low, to);
    }
}

static void count_closed(nh_circuit *c, int k, nh_time to) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    nh_time from = s->counted;
    if (to <= from)
        return;
    for (int i = d->shared; i < d->shared + d->shared_count; i++)
        catch_crests(c, nh_design.shared_meters[i], to);
    stretch w = stretch_of(s, form_now(c, k), from, to);
    double v0 = s->goal + w.u, v1 = s->goal + w.u * w.e, *ever = ever_of(c), *peak = peak_of(c);
    const double *p0 = row_of(shape0_of(c), s->form), *p1 = row_of(shape1_of(c), s->form);
    const double *p2 = row_of(shape2_of(c), s->form), *room = row_of(room_of(c), s->form);
    const double *y0 = low_of(c) + s->low_row;
    double *y1 = low_of(c) + (c->meters - s->low_row);
    int m = d->meters, n = d->magnitudes;
    int64_t odd = decline_row(n, true, &w, p0 + m, p1 + m, p2 + m, y0 + m, y1 + m, ever + m, peak + m, room + m);
    m += n;
    n = d->summed - n;
    odd |= decline_row(n, false, &w, p0 + m, p1 + m, p2 + m, y0 + m, y1 + m, ever + m, peak + m, room + m);
    s->low_row = c->meters - s->low_row;
    if (odd)
        look_back(c, k, &w, y0, y1);
    for (int i = d->shared; i < d->shared + d->shared_count; i++)
        notice(c, nh_design.shared_meters[i], y1[nh_design.shared_meters[i]], to);
    for (m = d->meters + d->summed; m < d->meters + d->meter_count - d->rails; m++)
        peak[m] = larger(peak[m], larger(fabs(p0[m] + p1[m] * w.u), fabs(p0[m] + p1[m] * w.u * w.e)));
    follow_net(c, k, d->at, nh_design.net_of[d->at], from, to, v0, v1, s->goal * w.h + w.once);
    for (int p = d->at + 1; p < d->at + 1 + d->rails; p++)
        over_of(c)[p] = larger(over_of(c)[p], larger(v0, v1) - x_of(c)[p]);
    for (int i = d->watches; i < d->watches + d->watch_count; i++)
        doubt(c, i, v1);
    if (s->clamped)
        count_guards(c, k, &w, to);
    s->counted = to;
}

/* ------------------------------------------------------------------ steps */

static double source_volts(const injection_state *in, nh_time t) {
    if (in->what.kind != NH_INJ_SINE)
        return in->what.volts;
    double turns = seconds(in->start, t) * in->what.hertz;
    return in->what.volts + in->what.amplitude * nh_sin_turns(turns - (double)(int64_t)turns);
}

/* Meters of the current and the power of a source at a net. */
static int source_meter(int net) {
    return nh_design.meters + 2 * net;
}
/* A source is or was injected into this net and is still felt in its meters. */
static bool is_fed(const nh_circuit *c, int net) {
    const double *now = reading_of(c), *low = low_of(c);
    int m = source_meter(net), other = m + c->meters;
    return injection_of(c)[net].what.kind != NH_INJ_NONE || now[m] != 0 || now[other] != 0 || now[m + 1] != 0 ||
           now[other + 1] != 0 || low[m] != 0 || low[other] != 0 || last_of(c)[m] != 0 || last_of(c)[m + 1] != 0;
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

static inline void extend(int n, double w1, double w2, double w3, const double *restrict x, const double *restrict x1,
                          const double *restrict x2, const double *restrict x3, double *restrict out) {
    IN_PAIRS
    for (int i = 0; i < n; i++)
        out[i] = x[i] + w1 * (x1[i] - x[i]) + w2 * (x2[i] - x[i]) + w3 * (x3[i] - x[i]);
}

/* Continues the curve through the last points, four of them if they belong to it. */
static void forecast(const nh_circuit *c, int k, double h, double *out) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    /* Lagrange's weights of the points t1, t2 and t3 seconds before the last one. */
    double t1 = s->span1, t2 = t1 + s->span2, t3 = t2 + s->span3, w1 = 0, w2 = 0, w3 = 0;
    if (s->order == 1) {
        w1 = -h / t1;
    } else if (s->order == 2) {
        w1 = -h * (h + t2) / (t1 * s->span2);
        w2 = h * (h + t1) / (t2 * s->span2);
    } else if (s->order == 3) {
        double span = s->span2 + s->span3;
        w1 = -h * (h + t2) * (h + t3) / (t1 * s->span2 * span);
        w2 = h * (h + t1) * (h + t3) / (t2 * s->span2 * s->span3);
        w3 = -h * (h + t1) * (h + t2) / (t3 * span * s->span3);
    }
    extend(d->nodes + d->coils, w1, w2, w3, x_of(c) + d->at, x1_of(c) + d->at, x2_of(c) + d->at, x3_of(c) + d->at, out);
}

/* The capacitor of a discharge as a source behind a resistor, for a step. */
static nh_line spark_line(const cluster_state *s, const injection_state *in) {
    double held = s->rate * in->what.farads, g = held / (1 + held / in->siemens);
    return (nh_line){g, g * in->inner + s->back * in->took * g / held};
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
        if (t->pin < 0)
            continue;
        int load = nh_design.pin[t->pin].load;
        tie[i] = (nh_line){0, 0};
        if (load >= 0 && nh_design.load[load].tie == i)
            tie[i] = nh_fade(load_of(c)[load].asked, 1 / LOAD_VOLTS, y[t->from] - y[t->to], &load_of(c)[load].zone);
    }
    const path *w = paths_of(c, k);
    for (int i = 0; i < s->paths; i++, w++) {
        if (w->tie >= 0) {
            tie[w->tie].g += w->g;
            tie[w->tie].k -= w->g * w->volts;
            continue;
        }
        int node = w->at - d->at, rail = w->to - d->at - d->nodes - d->coils;
        siemens[node] += w->g;
        amps[node] += w->g * (y[w->to] + w->volts);
        if (rail >= 0)
            leads[node * d->rails + rail] += w->g;
    }
    for (int i = 0; s->fed && i < d->nodes; i++) {
        int net = nh_design.net_of[d->at + i];
        const injection_state *in = net < 0 ? 0 : &injection_of(c)[net];
        if (!in || in->what.kind == NH_INJ_NONE)
            continue;
        nh_line l = {in->siemens, in->siemens * source_volts(in, end)};
        if (in->what.kind == NH_INJ_DISCHARGE)
            l = spark_line(s, in);
        siemens[i] += l.g;
        amps[i] += l.k;
    }
    for (int i = 0; k == 0 && i < nh_design.taps; i++) {
        const tap_state *q = &tap_of(c)[i];
        int node = nh_design.tap[i].at - d->at;
        siemens[node] += s->rate * (q->answer + q->joint_answer);
        amps[node] -= s->rate * (q->step + q->joint_step) - s->back * q->last;
    }
}

/* Loads that have to fade, or not, at the end of the step. */
static bool settle_loads(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const double *y = y_of(c);
    bool moved = false;
    for (int i = d->ties; i < d->ties + d->tie_count; i++) {
        const nh_tie_def *t = &nh_design.tie[i];
        int load = t->pin < 0 ? -1 : nh_design.pin[t->pin].load;
        if (load < 0 || nh_design.load[load].tie != i || load_of(c)[load].asked == 0)
            continue;
        moved |= nh_sink_zone(1 / LOAD_VOLTS, y[t->from] - y[t->to]) != load_of(c)[load].zone;
    }
    return moved;
}

/* Current and power of the sources in a cluster at the end of the step. */
static void read_sources(nh_circuit *c, int k, nh_time end, double *next) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    for (int p = d->at; p < d->at + d->nodes; p++) {
        int net = nh_design.net_of[p];
        if (net < 0)
            continue;
        injection_state *in = &injection_of(c)[net];
        double v = y_of(c)[p], amps = 0;
        if (in->what.kind == NH_INJ_DISCHARGE) {
            nh_line l = spark_line(s, in);
            in->inner_next = v - (l.g * v - l.k) / in->siemens;
            in->took_next = in->what.farads * (in->inner_next - in->inner);
        } else if (in->what.kind == NH_INJ_SOURCE) {
            amps = in->siemens * (source_volts(in, end) - v);
        }
        next[source_meter(net)] = amps;
        next[source_meter(net) + 1] = amps * v;
    }
}

/* Currents of pins, loads and injections at the end of the step. */
static void read_pins(nh_circuit *c, int k, nh_time end) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    const double *y = y_of(c);
    double *next = next_of(c, s);
    for (int i = d->pins; s->clamped && i < d->pins + d->guarded; i++)
        pin_of(c)[nh_design.cluster_pins[i]].clamp_next = 0;
    const path *w = paths_of(c, k);
    for (int i = 0; i < s->paths; i++, w++) {
        double u = y[w->to] + w->volts - y[w->at], amps = w->g * u;
        if (w->guard >= 0) {
            /* What drops across its diode turns into heat as well. */
            u -= w->volts;
            pin_of(c)[w->guard].clamp_next += w->forward * amps;
            s->clamped = true;
        }
        next[w->heat] += amps * u;
        if (w->amps >= 0)
            next[w->amps] += amps;
        if (w->draw >= 0)
            next[w->draw] += amps;
        if (w->stage >= 0)
            next[w->stage] += amps;
    }
    for (int i = d->ties; i < d->ties + d->tie_count; i++) {
        const nh_tie_def *t = &nh_design.tie[i];
        int load = t->pin < 0 ? -1 : nh_design.pin[t->pin].load;
        if (load < 0 || nh_design.load[load].tie != i)
            continue;
        double v = y[t->from] - y[t->to], amps = tie_of(c)[i].g * v + tie_of(c)[i].k;
        next[nh_design.load[load].heat] += amps * v;
        if (nh_design.load[load].amps >= 0)
            next[nh_design.load[load].amps] += amps;
    }
    if (s->fed)
        read_sources(c, k, end, next);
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

/* Meter of what cluster k takes from the supply behind its copy at p. */
static int draw_meter(const nh_cluster_def *d, int p) {
    return d->meters + d->meter_count - d->rails + (p - d->at - d->nodes - d->coils);
}

/* Where a cluster finds the voltages of its supplies at the end of a step. */
typedef enum rails { AS_FORESEEN, AS_THEY_ARE, AS_TRIED } rails;

static bool solve(nh_circuit *c, int k, nh_time end, bool euler, rails from, const double *guess);

/* Nobody answers the supplies within their step. */
static void forget_answers(nh_circuit *c) {
    const nh_cluster_def *d = &nh_design.cluster[0];
    for (int i = 0; i < nh_design.taps; i++)
        tap_of(c)[i].joint = tap_of(c)[i].joint_step = tap_of(c)[i].joint_answer = 0;
    for (int i = d->ties; i < d->ties + d->tie_count; i++)
        if (nh_design.tie[i].pin < 0)
            tie_of(c)[i] = (nh_line){0, 0};
}

/* Everybody who joined answers the voltages that the supplies have in this round: with
 * a charge, and with how that changes. */
static bool ask_members(nh_circuit *c, nh_time end, bool euler) {
    forget_answers(c);
    for (int i = 0; i < c->joined; i++) {
        int k = member_of(c)[i];
        const nh_cluster_def *d = &nh_design.cluster[k];
        const cluster_state *s = &cluster_of(c)[k];
        if (!solve(c, k, end, euler || s->order == 0, AS_TRIED, y_of(c) + d->at))
            return false;
        for (int p = d->at + d->nodes + d->coils; p < d->at + d->nodes + d->coils + d->rails; p++) {
            tap_state *q = &tap_of(c)[nh_design.tap_of[p]];
            double charge = step_charge(c, s, draw_meter(d, p)), farads = piece_of(c)[p].later * piece_of(c)[p].until;
            q->joint += charge;
            q->joint_answer += farads;
            q->joint_step += charge - farads * y_of(c)[p];
        }
    }
    return true;
}

/* What one supply does to another through cluster k, which took its step with them: as
 * much as both feel is a path between them. */
static void link_supplies(nh_circuit *c, int k, const double *mutual) {
    const nh_cluster_def *d = &nh_design.cluster[k], *supplies = &nh_design.cluster[0];
    for (int t = supplies->ties; t < supplies->ties + supplies->tie_count; t++) {
        const nh_tie_def *tie = &nh_design.tie[t];
        int from = -1, to = -1, first = d->at + d->nodes + d->coils;
        for (int i = 0; tie->pin < 0 && i < d->rails; i++) {
            int at = nh_design.tap[nh_design.tap_of[first + i]].at;
            from = at == tie->from ? i : from;
            to = at == tie->to ? i : to;
        }
        if (from < 0 || to < 0)
            continue;
        double both = smaller(mutual[from * d->rails + to], mutual[to * d->rails + from]);
        double farads = at_least(both, 0) / cluster_of(c)[k].rate;
        tap_state *a = &tap_of(c)[nh_design.tap_of[first + from]], *b = &tap_of(c)[nh_design.tap_of[first + to]];
        tie_of(c)[t].g += farads * cluster_of(c)[0].rate;
        a->joint_answer -= farads;
        b->joint_answer -= farads;
        a->joint_step += farads * y_of(c)[first + to];
        b->joint_step += farads * y_of(c)[first + from];
    }
}

/* Whether a supply is not where those who joined it thought. */
static bool surprises_members(const nh_circuit *c, double most) {
    bool found = false;
    for (int i = 0; i < c->joined; i++) {
        const nh_cluster_def *d = &nh_design.cluster[member_of(c)[i]];
        for (int p = d->at + d->nodes + d->coils; p < d->at + d->nodes + d->coils + d->rails; p++)
            found |= fabs(y_of(c)[p] - y_of(c)[nh_design.tap[nh_design.tap_of[p]].at]) > most;
    }
    return found;
}

static double supply_from(const nh_circuit *c, int tap, nh_time t, rails from) {
    return from == AS_TRIED ? y_of(c)[nh_design.tap[tap].at] : supply_ahead(c, tap, t);
}

/* Solves cluster k for the time `end`, the supply cluster with everybody who joined
 * it. Of these the forecast is in `y`. False when there is no solution. */
static bool solve(nh_circuit *c, int k, nh_time end, bool euler, rails from, const double *guess) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double h = seconds(s->at, end), r = euler ? 0 : h / s->span1;
    s->rate = (1 + 2 * r) / (1 + r) / h;
    s->back = r * r / (1 + r) / h;
    int unknown = d->nodes + d->coils, all = unknown + d->rails;
    double past[all + 1], siemens[d->nodes + 1], amps[d->nodes + 1], leads[d->nodes * d->rails + 1];
    double at_once[d->rails + 1], after[d->rails + 1], mutual[d->rails * d->rails + 1];
    double *y = y_of(c) + d->at;
    const double *x = x_of(c) + d->at, *x1 = x1_of(c) + d->at;
    for (int i = 0; i < unknown; i++)
        y[i] = guess[i];
    for (int i = unknown; i < all; i++)
        y[i] = supply_from(c, nh_design.tap_of[d->at + i], from == AS_THEY_ARE ? s->at : end, from);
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
                    .meters = next_of(c, s) + d->meters,
                    .at_once = at_once,
                    .after = after,
                    .mutual = from == AS_TRIED && d->rails > 1 ? mutual : 0};
    bool moved = true;
    for (int i = 0; moved && i < NH_ROUNDS; i++) {
        if (k == 0 && c->joined && !ask_members(c, end, euler))
            return false;
        for (int j = 0; j < d->nodes; j++) {
            siemens[j] = leak_of(c)[d->at + j] + s->rate * farads_of(c)[d->at + j];
            amps[j] = farads_of(c)[d->at + j] * past[j];
        }
        for (int j = 0; j < d->nodes * d->rails; j++)
            leads[j] = 0;
        lump(c, k, end, siemens, amps, leads);
        c->solves++;
        if (!d->solve(&step))
            return false;
        moved = d->guarded && settle_guards(c, k, y_of(c), i < NH_ROUNDS / 2 ? LATE : 1e-6);
        moved |= settle_loads(c, k);
        moved |= k == 0 && c->joined && surprises_members(c, i < NH_ROUNDS / 2 ? TOGETHER : NH_STILL);
    }
    double sum = 0;
    for (int i = 0; i < unknown; i++)
        sum += fabs(y[i]);
    if (moved || !(sum < 1e12))
        return false;
    read_pins(c, k, end);
    for (int i = 0; i < d->rails; i++)
        set_answer(&piece_of(c)[d->at + unknown + i], at_once[i], after[i], 1 / s->rate);
    if (step.mutual)
        link_supplies(c, k, mutual);
    return true;
}

/* The same for a group. `guess` goes by position. */
static bool solve_group(nh_circuit *c, int k, nh_time end, bool euler, rails from, const double *guess) {
    for (int i = 1; i < group_size(c, k); i++) {
        const nh_cluster_def *d = &nh_design.cluster[member(c, k, i)];
        for (int p = d->at; p < d->at + d->nodes + d->coils; p++)
            y_of(c)[p] = guess[p];
    }
    return solve(c, k, end, euler, from, guess + nh_design.cluster[k].at);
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

/* How far the solution is from the forecast, as a share of what is tolerated. With
 * four points to start from that is the error of the step itself. */
static double miss(const nh_circuit *c, int k, const double *guess) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const double *y = y_of(c) + d->at;
    const tolerance *most = k ? &c->signals : &c->supplies;
    double worst = 0;
    for (int i = 0; i < d->nodes + d->coils; i++) {
        double ohms = i < d->nodes ? 1 : coil_ohms(c, d->at + i);
        double off = ohms * fabs(y[i] - guess[i]) / (most->volts + most->share * ohms * fabs(y[i]));
        worst = off > worst || off != off ? off : worst;
    }
    return worst;
}

/* Voltages may go in straight lines while a current follows them exponentially. How far
 * its curve over a step of h seconds is from a line, as a share of what is tolerated.
 * That grows with the square of the length and a miss with the fourth power, so this is
 * the square of the share. */
static double stray(const nh_circuit *c, int k, double h) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    const double *a = now_of(c, s), *b = next_of(c, s), *last = last_of(c);
    curve w = curve_of(s, h);
    double worst = 0;
    for (int m = d->meters + d->powers; h > BRIEF && m < d->meters + d->summed; m++) {
        double bulge = w.before * (last[m] - a[m]) + w.after * (b[m] - a[m]);
        double off = bulge / (c->steep * larger(fabs(a[m]), fabs(b[m])) + GLIMMER);
        worst = larger(worst, off * off);
    }
    return worst;
}

/* Seconds since the last point of the supplies in which the cluster of a copy did not
 * look at their voltage: whatever is before its own last point is done. */
static double settled(const nh_circuit *c, int p) {
    nh_time from = cluster_of(c)[0].at, own = cluster_of(c)[nh_design.cluster_of[p]].at;
    return own > from ? seconds(from, own) : 0;
}

/* For so long, h at most, the answers to the voltages of the supplies are known well
 * enough. */
static double foreseeable(const nh_circuit *c, double h) {
    for (int i = 0; i < nh_design.taps; i++) {
        const nh_tap_def *d = &nh_design.tap[i];
        double siemens = 1, room = 0;
        while (siemens > 0) {
            siemens = 0;
            room = TRUST * tap_of(c)[i].farads;
            for (int j = d->copies; j < d->copies + d->copy_count; j++) {
                int p = nh_design.tap_copies[j];
                const piece_state *q = &piece_of(c)[p];
                double known = settled(c, p) + FARTHER * q->until;
                if (known >= h || cluster_of(c)[nh_design.cluster_of[p]].joined)
                    continue;
                siemens += q->later;
                room += q->later * known;
            }
            if (siemens * h <= room * (1 + 1e-9))
                break;
            h = room / siemens;
        }
    }
    return h;
}

/* A sine needs points, and a spark small steps however smooth it looks. */
static double longest_step(const nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    double most = k ? REST_SECONDS : SUPPLY_SECONDS;
    for (int i = 0; cluster_of(c)[k].fed && i < d->nodes; i++) {
        int net = nh_design.net_of[d->at + i];
        const injection_state *in = net < 0 ? 0 : &injection_of(c)[net];
        if (in && in->what.kind == NH_INJ_SINE)
            most = smaller(most, 1 / (16 * in->what.hertz));
        if (in && in->what.kind == NH_INJ_DISCHARGE)
            most = smaller(most, in->what.farads / (50 * in->siemens));
    }
    return most;
}

/* Whether the cluster of a copy learns the voltage of its supply only when it is told. */
static bool is_waiting(const nh_circuit *c, int p) {
    const cluster_state *s = &cluster_of(c)[nh_design.cluster_of[p]];
    return s->closed || s->rest;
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

/* Charge that those who go their own way take from a tap within h seconds for each
 * volt by which it rises, F. */
static double answer_of(const nh_circuit *c, int tap, double h) {
    const nh_tap_def *d = &nh_design.tap[tap];
    double sum = 0;
    for (int j = d->copies; j < d->copies + d->copy_count; j++) {
        int p = nh_design.tap_copies[j];
        sum += cluster_of(c)[nh_design.cluster_of[p]].joined ? 0 : answer(&piece_of(c)[p], h);
    }
    return sum;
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
        if (c->eased)
            continue; /* it moves by less than anybody has to know */
        if (q->mean) {
            q->answer = answer_of(c, i, h);
            q->step -= q->answer * x_of(c)[d->at];
            continue;
        }
        for (int j = d->copies; j < d->copies + d->copy_count; j++) {
            int p = nh_design.tap_copies[j];
            if (cluster_of(c)[nh_design.cluster_of[p]].joined)
                continue;
            /* Nobody hears of less than half the band. What is left of that is no
             * change that could be answered. */
            double farads = answer(&piece_of(c)[p], at_least(h - settled(c, p), 0));
            double hidden = is_waiting(c, p) ? x_of(c)[d->at] - x_of(c)[p] : 0;
            q->answer += farads;
            q->step -= farads * (thought(c, p, end) + (fabs(hidden) > c->band / 2 ? 0 : hidden));
        }
    }
}

/* How much longer a step may be when this one missed the forecast by `off` of what
 * is tolerated. That grows with the third to the fourth power of the length, or the
 * second as long as there are only two points to start from. */
static double stretch_by(double off, int order) {
    double root = sqrt(off);
    return 0.9 / (order > 1 ? sqrt(root) : root);
}

/* Decides how long the next step will be. This one, which was wanted a little longer
 * or cut off by something else, was accepted. */
static void set_step(cluster_state *s, double h, double wanted, bool cut, double off) {
    /* Right after a jump there is not much to go by, but a long way to go. */
    bool young = s->fresh < 4;
    /* A miss that passes through zero is no sign of calm. */
    double seen = young ? off : larger(off, REMEMBERED * s->missed), most = young ? 10 : 2;
    double grow = seen * most * most * most * most > 0.6 ? stretch_by(seen, s->order) : most;
    grow = grow > most ? most : grow < 0.3 ? 0.3 : grow;
    s->missed = off;
    if (s->order == 0)
        s->step = s->start;
    else
        s->step = at_least(!cut ? wanted * grow : larger(wanted, h * grow), TICK);
    if (s->fresh == 1)
        s->start = at_least(h * smaller(grow, 2), 2 * TICK);
}

/* How long the members of a group want the next step to be. */
static double wish_for(nh_circuit *c, int k) {
    const cluster_state *s = &cluster_of(c)[k];
    if (s->order == 0)
        return TICK;
    double h = smaller(s->step, longest_step(c, k));
    if (k)
        return h;
    return foreseeable(c, h);
}

/* Solves one step ahead for k and its group, as long as accuracy allows but not beyond
 * `limit`. False when there is no solution even for a picosecond. */
static bool step_ahead(nh_circuit *c, int k, nh_time limit) {
    int n = group_size(c, k);
    double guess[nh_design.positions], wish[n], off[n], wanted = REST_SECONDS;
    for (int i = 0; i < n; i++) {
        wish[i] = wish_for(c, member(c, k, i));
        wanted = smaller(wanted, wish[i]);
        limit = earlier(limit, cluster_of(c)[member(c, k, i)].corner);
    }
    nh_time at = cluster_of(c)[k].at;
    for (;;) {
        nh_time end = earlier(within(at, wanted), limit);
        double h = seconds(at, end), worst = 0;
        for (int i = 0; i < n; i++)
            forecast(c, member(c, k, i), h, guess + nh_design.cluster[member(c, k, i)].at);
        if (k == 0)
            reckon(c, end);
        bool solved = solve_group(c, k, end, cluster_of(c)[k].order == 0, AS_FORESEEN, guess);
        for (int i = 0; i < n; i++) {
            int m = member(c, k, i);
            bool first = cluster_of(c)[m].order == 0;
            off[i] = !solved ? 1e30 : first ? 0 : miss(c, m, guess + nh_design.cluster[m].at);
            double strays = solved && !first ? stray(c, m, h) : 0;
            off[i] = strays > off[i] ? strays : off[i];
            worst = off[i] > worst || off[i] != off[i] ? off[i] : worst;
        }
        if (solved && (worst <= 1 || end - at == 1)) {
            for (int i = 0; i < n; i++) {
                cluster_state *s = &cluster_of(c)[member(c, k, i)];
                s->end = end;
                set_step(s, h, wish[i], end == limit || wish[i] > wanted, off[i]);
            }
            return true;
        }
        if (end - at == 1)
            return false;
        double shrink = solved ? stretch_by(worst, cluster_of(c)[k].order) : 0.2;
        wanted = h * (shrink > 0.7 ? 0.7 : shrink < 0.05 ? 0.05 : shrink);
        for (int i = 0; i < n; i++)
            wish[i] = off[i] > 1 ? smaller(wish[i], wanted) : wish[i];
    }
}

/* Voltages of a cluster within its step, by their place in the cluster. */
static const double *values_at(const nh_circuit *c, int k, nh_time t, double *out) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = 0; i < d->nodes + d->coils + d->rails; i++)
        out[i] = value_at(c, k, d->at + i, t);
    return out;
}

/* Nets on the way from one moment to another. `a` and `b` hold the voltages of the
 * cluster at these. */
static void follow_nets(nh_circuit *c, int k, nh_time from, nh_time to, const double *a, const double *b) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    double h = seconds(from, to);
    for (int i = 0; i < d->nodes; i++) {
        int p = d->at + i, net = nh_design.net_of[p];
        if (net < 0)
            continue;
        double area = a[i] * h;
        if (from == s->at && to == s->end)
            area = h * ((a[i] + b[i]) / 2 - bow(c, s, p, h) * (h * h / 6));
        else if (s->end != NH_NEVER)
            area = (a[i] + b[i] + 4 * value_at(c, k, p, from + (to - from) / 2)) / 6 * h;
        follow_net(c, k, p, net, from, to, a[i], b[i], area);
    }
}

/* Share of the way from the voltages x to y after which one half of the protection of a
 * pin starts or stops to conduct, or 1 when it does not. */
static double turn_of_guard(const nh_circuit *c, const nh_pin_def *d) {
    const double *x = x_of(c), *y = y_of(c);
    for (int half = BELOW; half <= ABOVE; half++) {
        double sign = half == BELOW ? -1 : 1;
        double first = sign * (x[d->at] - corner_of(d, half, x)), last = sign * (y[d->at] - corner_of(d, half, y));
        if ((first > 0) != (last > 0))
            return first / (first - last);
    }
    return 1;
}

/* What goes through the protection of a pin between two moments of a step, whole seconds
 * long. It goes in a straight line, from or to the point where the protection turns. */
static void count_clamp_step(const nh_circuit *c, const cluster_state *s, int pin, double whole, nh_time from,
                             nh_time to) {
    pin_state *p = &pin_of(c)[pin];
    double a = seconds(s->at, from), b = seconds(s->at, to), start = 0, end = whole;
    if (whole > 0 && (p->clamp == 0) != (p->clamp_next == 0)) {
        double turn = whole * turn_of_guard(c, &nh_design.pin[pin]);
        start = p->clamp == 0 && turn < whole ? turn : 0;
        end = p->clamp == 0 ? whole : turn;
    }
    double rate = whole > 0 ? (p->clamp_next - p->clamp) / (end - start) : 0;
    double early = larger(a, start), late = smaller(b, end);
    if (whole == 0)
        late = b;
    if (late <= early) {
        count_clamp(p, 0, 0, 0, to);
        return;
    }
    double h = late - early, first = p->clamp + rate * (early - start), last = first + rate * h, rise = rate * SLOW_LAG;
    double low = last - rise - (first - rise) * decay(h * (1 / SLOW_LAG));
    count_clamp(p, larger(first, last), (first + last) / 2 * h, low * decay((b - late) * (1 / SLOW_LAG)), to);
}

/* What happens above the supplies and in the protection of the pins. */
static void follow_pins(nh_circuit *c, int k, nh_time from, nh_time to, const double *a, const double *b) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    double whole = s->end == NH_NEVER ? 0 : seconds(s->at, s->end);
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        int pin = nh_design.cluster_pins[i];
        const nh_pin_def *q = &nh_design.pin[pin];
        pin_state *p = &pin_of(c)[pin];
        if (q->supplied) {
            int at = q->at - d->at, high = q->high - d->at;
            double over = q->high ? larger(a[at] - a[high], b[at] - b[high]) : larger(a[at], b[at]);
            p->over = larger(p->over, over);
        }
        if (s->clamped && i < d->pins + d->guarded && (p->clamp != 0 || (whole > 0 && p->clamp_next != 0)))
            count_clamp_step(c, s, pin, whole, from, to);
    }
}

/* Measures a cluster that is solved in steps, or rests, up to a time that is not
 * after the end of its step. */
static void count_steps(nh_circuit *c, int k, nh_time to) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    nh_time from = s->counted;
    if (to <= from)
        return;
    for (int i = d->shared; i < d->shared + d->shared_count; i++)
        catch_crests(c, nh_design.shared_meters[i], to);
    for (int p = d->at; s->fed && p < d->at + d->nodes; p++)
        if (nh_design.net_of[p] >= 0)
            catch_crests(c, source_meter(nh_design.net_of[p]), to);
    int all = d->nodes + d->coils + d->rails;
    double early[all + 1], late[all + 1];
    const double *a = x_of(c) + d->at, *b = s->end == NH_NEVER ? a : y_of(c) + d->at;
    if (s->end != NH_NEVER && from > s->at)
        a = values_at(c, k, from, early);
    if (s->end != NH_NEVER && to < s->end)
        b = values_at(c, k, to, late);
    passage w = passage_of(seconds(from, to));
    if (from == s->at && to == s->end)
        count_step(c, k, &w);
    else
        count_piece(c, k, d->meters, d->meter_count - d->rails, &w, from, to);
    for (int p = d->at; s->fed && p < d->at + d->nodes; p++)
        if (nh_design.net_of[p] >= 0)
            count_piece(c, k, source_meter(nh_design.net_of[p]), 2, &w, from, to);
    follow_nets(c, k, from, to, a, b);
    follow_pins(c, k, from, to, a, b);
    for (int i = d->watches; i < d->watches + d->watch_count; i++)
        doubt(c, i, b[nh_design.watch[i].at - d->at]);
    s->counted = to;
}

/* What the meters show at the end of the step is what they show now. */
static void accept_readings(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    s->row = c->meters - s->row;
    if (!s->clamped)
        return;
    s->clamped = false;
    for (int i = d->pins; i < d->pins + d->guarded; i++) {
        pin_state *p = &pin_of(c)[nh_design.cluster_pins[i]];
        p->clamp = p->clamp_next;
        s->clamped |= p->clamp != 0;
    }
}

/* Charges that went through n meters within the step. */
static inline void keep_charges(int n, double back, double per_rate, const double *restrict next,
                                double *restrict last) {
    IN_PAIRS
    for (int i = 0; i < n; i++)
        last[i] = (next[i] + back * last[i]) * per_rate;
}

/* What the meters of a cluster have to remember of the step. */
static void keep_readings(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    double back = s->back, per_rate = 1 / s->rate, *last = last_of(c);
    const double *now = now_of(c, s), *next = next_of(c, s);
    int powers = d->meters + d->currents, draws = d->meters + d->meter_count - d->rails;
    keep_charges(d->currents, back, per_rate, next + d->meters, last + d->meters);
    for (int m = powers; m < d->meters + d->summed; m++)
        last[m] = now[m];
    keep_charges(d->rails, back, per_rate, next + draws, last + draws);
    for (int p = d->at; s->fed && p < d->at + d->nodes; p++)
        if (nh_design.net_of[p] >= 0) {
            int m = source_meter(nh_design.net_of[p]);
            keep_charges(2, back, per_rate, next + m, last + m);
        }
}

static inline void shift(int n, double *restrict x3, double *restrict x2, double *restrict x1, double *restrict x,
                         const double *restrict y) {
    IN_PAIRS
    for (int i = 0; i < n; i++) {
        x3[i] = x2[i];
        x2[i] = x1[i];
        x1[i] = x[i];
        x[i] = y[i];
    }
}

/* The end of the step solved ahead becomes the last point. */
static void accept(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    int unknown = d->nodes + d->coils;
    count_steps(c, k, s->end);
    keep_readings(c, k);
    const double *x = x_of(c), *y = y_of(c);
    s->still = true;
    for (int p = d->at; p < d->at + d->nodes; p++) {
        double move = y[p] - x[p];
        s->still &= fabs(move) < NH_STILL;
        leave_level(c, p, x[p], move > NH_STILL ? 1 : move < -NH_STILL ? -1 : 0, s->fresh == 0);
    }
    for (int p = d->at + d->nodes; p < d->at + unknown; p++)
        s->still &= fabs(y[p] - x[p]) * coil_ohms(c, p) < NH_STILL;
    shift(unknown + d->rails, x3_of(c) + d->at, x2_of(c) + d->at, x1_of(c) + d->at, x_of(c) + d->at, y + d->at);
    for (int i = d->stores; i < d->stores + d->store_count; i++) {
        /* What a spark has disconnected keeps its charge and takes none. */
        if (c->injections && card_of(c)[nh_design.element[nh_design.store[i]].card] == 0) {
            took_of(c)[i] = 0;
            continue;
        }
        inner_of(c)[i] = inner_next_of(c)[i];
        took_of(c)[i] = took_next_of(c)[i];
    }
    for (int p = d->at; s->fed && p < d->at + d->nodes; p++) {
        int net = nh_design.net_of[p];
        if (net < 0 || injection_of(c)[net].what.kind != NH_INJ_DISCHARGE)
            continue;
        injection_of(c)[net].inner = injection_of(c)[net].inner_next;
        injection_of(c)[net].took = injection_of(c)[net].took_next;
    }
    accept_readings(c, k);
    for (int i = 0; k == 0 && i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        double v = x[nh_design.tap[i].at], lost = q->step + q->answer * v;
        q->last = lost + q->joint;
        q->lost += lost;
    }
    s->span3 = s->span2;
    s->span2 = s->span1;
    s->span1 = seconds(s->at, s->end);
    s->at = s->end;
    s->end = NH_NEVER;
    s->order += s->order < 3;
    s->fresh++;
}

static void accept_group(nh_circuit *c, int k) {
    for (int i = 0; i < group_size(c, k); i++)
        accept(c, member(c, k, i));
}

/* Lets the points before the last one lie on a level line, on which a cluster
 * that rested goes on when its surroundings move a little. */
static void flatten(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double *x = x_of(c), *x1 = x1_of(c), *x2 = x2_of(c), *x3 = x3_of(c), *last = last_of(c);
    const double *now = now_of(c, s);
    for (int p = d->at; p < d->at + d->nodes + d->coils + d->rails; p++)
        x1[p] = x2[p] = x3[p] = x[p];
    for (int i = d->stores; i < d->stores + d->store_count; i++)
        took_of(c)[i] = 0;
    for (int m = d->meters; m < d->meters + d->meter_count; m++)
        last[m] = is_curved(m) ? now[m] : now[m] * s->span1;
    for (int p = d->at; s->fed && p < d->at + d->nodes; p++)
        for (int net = nh_design.net_of[p], i = 0; net >= 0 && i < 2; i++)
            last[source_meter(net) + i] = now[source_meter(net) + i] * s->span1;
    for (int i = 0; k == 0 && i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        q->last = (q->assumed + q->joint / REST_SECONDS) * s->span1;
    }
    s->span2 = s->span3 = s->span1;
    s->order = 3;
}

/* Voltage of a supply node at the end of its step solved ahead. */
static double supply_goal(const nh_circuit *c, int tap) {
    return value_at(c, 0, nh_design.tap[tap].at, NH_NEVER);
}

/* Charge that still has to leave a tap within the next millisecond. */
static double due_soon(const tap_state *q) {
    return fabs(q->known - left_of(q->known, q->known_delay, 1e-3)) + fabs(q->late);
}

/* Whether the supplies follow the currents out of them without overshoot. Then they stay
 * between two voltages while these stay between two values. */
static bool is_plain(const nh_circuit *c) {
    const nh_cluster_def *d = &nh_design.cluster[0];
    return !c->joined && d->nodes > 0 && d->coils == 0 && cluster_of(c)[0].guards == 0;
}

/* Whether what is drawn from a tap changes by itself. */
static bool is_sloping(const nh_circuit *c) {
    bool found = false;
    for (int i = 0; i < nh_design.taps; i++)
        found |= tap_of(c)[i].slope != 0 || tap_of(c)[i].assumed_slope != 0;
    return found;
}

static bool starts_calm(nh_circuit *c);

/* Whether a group that hardly moves stays where it is while the supplies stay where
 * they are now. If so its meters show the currents that go on for ever. */
static bool rests(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    int n = group_size(c, k);
    for (int i = 0; i < n; i++) {
        const cluster_state *q = &cluster_of(c)[member(c, k, i)];
        if (!q->still || q->moving || q->driven || q->order == 0)
            return false;
    }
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
        const tap_state *q = &tap_of(c)[i];
        if (due_soon(q) > (is_plain(c) ? SOON : NEGLIGIBLE) * q->limit)
            return false;
    }
    /* They stay for ever only if the windows say so. */
    bool quiet = k || !is_sloping(c) || starts_calm(c);
    for (int i = 0; k == 0 && i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        q->step = REST_SECONDS * q->assumed;
        q->answer = 0;
    }
    const double *x = x_of(c), *y = y_of(c);
    quiet = quiet && solve_group(c, k, after(s->at, REST_SECONDS), true, AS_THEY_ARE, x);
    for (int i = 0; quiet && i < n; i++) {
        const nh_cluster_def *m = &nh_design.cluster[member(c, k, i)];
        for (int p = m->at; quiet && p < m->at + m->nodes + m->coils; p++)
            quiet = fabs(y[p] - x[p]) * (p < m->at + m->nodes ? 1 : coil_ohms(c, p)) < NH_STILL;
    }
    s->skipped = 0;
    s->patience = quiet ? 0 : s->patience < MOST_PATIENCE ? 2 * s->patience + 1 : MOST_PATIENCE;
    for (int i = 0; quiet && i < n; i++) {
        const nh_cluster_def *m = &nh_design.cluster[member(c, k, i)];
        accept_readings(c, member(c, k, i));
        for (int p = m->at + m->nodes + m->coils; p < m->at + m->nodes + m->coils + m->rails; p++)
            x_of(c)[p] = y[p];
    }
    return quiet;
}

/* In a short step the low-pass goes only a short way towards its input. */
static void bound_meter(nh_circuit *c, int k, int m) {
    const cluster_state *s = &cluster_of(c)[k];
    double low = fabs(low_of(c)[s->low_row + m]), input = fabs(now_of(c, s)[m]), way = 1;
    if (s->end != NH_NEVER) {
        /* A parabola goes beyond its ends by less than 3/2 of what its mean is off. */
        course p = course_of(c, s, m, s->at, s->end);
        input = larger(input, fabs(p.b)) + 1.5 * fabs(p.mean - (p.a + p.b) / 2);
        way = smaller(1, seconds(s->counted, s->end) * (1 / LAG));
    }
    set_top(c, m, input > low ? low + (input - low) * way : low);
}

/* Limits what the meters of a cluster that share their gauge with others can show
 * until it is planned again. */
static void bound_steps(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = d->shared; i < d->shared + d->shared_count; i++)
        bound_meter(c, k, nh_design.shared_meters[i]);
    for (int p = d->at; cluster_of(c)[k].fed && p < d->at + d->nodes; p++)
        if (nh_design.net_of[p] >= 0)
            bound_meter(c, k, source_meter(nh_design.net_of[p]));
}

/* Announces the currents of the step solved ahead: the charge exactly, and a slope
 * where that makes a difference in between. */
static void tell_steps(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    double h = s->end == NH_NEVER ? 0 : seconds(s->at, s->end);
    for (int p = d->at + d->nodes + d->coils; p < d->at + d->nodes + d->coils + d->rails; p++) {
        int m = draw_meter(d, p);
        double amps = now_of(c, s)[m], slope = 0;
        if (h > 0) {
            double rise = next_of(c, s)[m] - amps;
            if (h > LEAST_SLOPE && fabs(rise) * h > NEGLIGIBLE * tap_of(c)[nh_design.tap_of[p]].limit)
                slope = rise / h;
            amps = step_charge(c, s, m) / h - slope * h / 2;
        }
        tell(c, p, s->at, amps, slope, 0, 0);
    }
}

/* ------------------------------------------------ bringing clusters to a time */

static void mark(nh_circuit *c, int k) {
    if (cluster_of(c)[k].stale)
        return;
    for (int i = 0; i < group_size(c, k); i++) {
        cluster_of(c)[member(c, k, i)].stale = true;
        set_due(c, member(c, k, i), NH_NEVER);
    }
    if (k)
        stale_of(c)[c->stale_count++] = k;
    else
        c->calm = false;
    for (int i = 0; k == 0 && i < nh_design.taps; i++)
        set_tap_due(c, i);
}

/* Solves from the last point to t, which lies within the step solved ahead. Where the
 * supplies rested, only the mean of what they gave is known: it is what the step ends
 * with. */
static void solve_to(nh_circuit *c, int k, nh_time t) {
    cluster_state *s = &cluster_of(c)[k];
    double guess[nh_design.positions], h = seconds(s->at, t);
    for (int i = 0; i < group_size(c, k); i++) {
        const nh_cluster_def *d = &nh_design.cluster[member(c, k, i)];
        for (int p = d->at; p < d->at + d->nodes + d->coils; p++)
            guess[p] = value_at(c, member(c, k, i), p, t);
    }
    bool rested = k == 0 && c->eased, whole = k > 0 || rested || foreseeable(c, h) == h;
    if (k == 0)
        reckon(c, t);
    if (whole && solve_group(c, k, t, rested || s->order == 0, AS_FORESEEN, guess)) {
        for (int i = 0; i < group_size(c, k); i++)
            cluster_of(c)[member(c, k, i)].end = t;
        s->even = rested;
        accept_group(c, k);
        s->even = false;
        return;
    }
    while (s->at < t && !c->failed)
        if (step_ahead(c, k, t))
            accept_group(c, k);
        else
            no_solution(c, k);
}

/* Moves the last point of a signal cluster on its own to t, with everything that is
 * counted and drawn until then. What was solved ahead is gone. */
static void bring(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    int first = d->at + d->nodes + d->coils;
    nh_time from = s->at;
    if (s->closed) {
        double h = seconds(from, t), left = decay(h * s->per_tau), gone = 1 - left;
        count_closed(c, k, t);
        s->off *= left;
        x_of(c)[d->at] = s->goal + s->off;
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
    for (int p = first; t > from && p < first + d->rails; p++) {
        int m = draw_meter(d, p);
        settle_rail(c, p, from, t, resting ? now_of(c, s)[m] * seconds(from, t) : last_of(c)[m]);
    }
}

/* What comes next has nothing to do with the points before. */
static void start_anew(cluster_state *s) {
    s->order = s->fresh = 0;
    s->patience = s->skipped = 0;
    s->jumped = true;
    s->rest = s->still = false;
}

/* From its last point on, which is that of the supplies as well, a cluster goes its own
 * way again. */
static void leave(nh_circuit *c, int k) {
    int n = 0;
    for (int i = 0; i < c->joined; i++)
        if (member_of(c)[i] != k)
            member_of(c)[n++] = member_of(c)[i];
    c->joined = n;
    if (n == 0)
        forget_answers(c);
    cluster_of(c)[k].joined = false;
    stale_of(c)[c->stale_count++] = k;
}

/* Something in the cluster changes at once. */
static void jump(nh_circuit *c, int k) {
    start_anew(&cluster_of(c)[k]);
    if (k == 0)
        c->eased = false;
    if (cluster_of(c)[k].joined)
        leave(c, k);
}

/* --------------------------------------------------------- supply cluster */

/* Loads that lie on a supply node are not part of any solver. Their meters have one
 * row only. */
static void count_load(nh_circuit *c, int i, nh_time t) {
    const nh_load_def *d = &nh_design.load[i];
    load_state *q = &load_of(c)[i];
    if (d->tap < 0 || t <= q->counted)
        return;
    if (d->amps >= 0)
        catch_crests(c, d->amps, t);
    catch_crests(c, d->heat, t);
    passage w = passage_of(seconds(q->counted, t));
    double watts = q->amps * tap_of(c)[d->tap].seen;
    if (d->amps >= 0)
        count_course(c, d->amps, (course){q->amps, q->amps, q->amps}, &w, q->counted, t);
    count_course(c, d->heat, (course){watts, watts, watts}, &w, q->counted, t);
    q->counted = t;
}

static void set_load_meter(nh_circuit *c, int m, double now) {
    reading_of(c)[m] = now;
    if (is_shared(m))
        set_top(c, m, larger(fabs(now), fabs(low_of(c)[m])));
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
        set_tap_due(c, d->tap);
    }
    q->amps = amps;
    if (d->amps >= 0)
        set_load_meter(c, d->amps, amps);
    set_load_meter(c, d->heat, amps * volts);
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
        if (!cluster_of(c)[k].stale)
            bring(c, k, t);
        x_of(c)[p] = v;
        cluster_of(c)[k].forms = 0;
        mark(c, k);
    }
}

/* How far off the voltages may be with which everybody reckons. Supplies at rest are
 * known as well as they stay where they are. */
static double nearness(const nh_circuit *c) {
    return !cluster_of(c)[0].rest ? c->band / 2 : c->calm ? larger(NH_STILL, c->swing / 2) : NH_STILL;
}

/* Clusters that are solved in steps follow the supply by themselves, unless it
 * goes another way than they thought. Those at rest know only what they are told. */
static void warn_followers(nh_circuit *c, int i, nh_time t) {
    const nh_tap_def *d = &nh_design.tap[i];
    for (int j = d->copies; j < d->copies + d->copy_count; j++) {
        int p = nh_design.tap_copies[j], k = nh_design.cluster_of[p];
        const cluster_state *s = &cluster_of(c)[k];
        if (s->closed || s->stale || s->joined)
            continue;
        double thought = s->rest ? x_of(c)[p] : y_of(c)[p];
        double now = s->rest ? supply_goal(c, i) : value_at(c, 0, d->at, s->end);
        if (fabs(thought - now) > (s->rest ? nearness(c) : c->band)) {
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

/* Charge that a capacitor of the supply cluster takes up within h seconds for each
 * volt, F. What lies behind series resistance needs its time. */
static double store_takes(const nh_circuit *c, const nh_element_def *e, double h) {
    const nh_store *store = (const nh_store *)(card_of(c) + e->card);
    double u = inner_of(c)[e->slot] * store->per_half, farads = store->farads / (1 + u * u);
    return farads * h / (h + farads * store->esr);
}

/* The same for everything between position p of the supply cluster and ground. */
static double grounded(const nh_circuit *c, int p, double h) {
    const nh_cluster_def *d = &nh_design.cluster[0];
    double farads = farads_of(c)[p];
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        if (e->kind == NH_CAPACITOR && e->at[0] + e->at[1] == p && (e->at[0] == 0 || e->at[1] == 0))
            farads += store_takes(c, e, h);
    }
    return farads;
}

/* The same for a tap. A capacitor to another supply holds no more than what holds
 * that one. */
static double takes_up(const nh_circuit *c, int i, double h) {
    const nh_tap_def *d = &nh_design.tap[i];
    double farads = farads_of(c)[d->at];
    for (int j = d->stores; j < d->stores + d->store_count; j++) {
        const nh_element_def *e = &nh_design.element[nh_design.tap_stores[j]];
        int far = e->at[0] == d->at ? e->at[1] : e->at[0];
        double own = store_takes(c, e, h), other = far ? grounded(c, far, h) : ALWAYS;
        farads += own / (1 + own / other);
    }
    return farads;
}

/* The charge that may be missing from a tap before the supply cluster has to know,
 * and how long it takes at least to get out of the capacitors without a drop across
 * their series resistance. */
static void weigh_tap(nh_circuit *c, int i) {
    const nh_tap_def *d = &nh_design.tap[i];
    tap_state *q = &tap_of(c)[i];
    q->gentle = 0;
    for (int j = d->stores; j < d->stores + d->store_count; j++) {
        const nh_element_def *e = &nh_design.element[nh_design.tap_stores[j]];
        const nh_store *store = (const nh_store *)(card_of(c) + e->card);
        q->gentle = larger(q->gentle, store_takes(c, e, ALWAYS) * store->esr);
    }
    q->farads = takes_up(c, i, ALWAYS);
    q->limit = c->band * at_least(q->farads, LEAST_TAP);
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
        q->mean = !steady;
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

static void pass_corner(nh_circuit *c, int k);

/* One net can leave the closed form for a while, and come back. */
static void choose_way(nh_circuit *c, int k);

/* From the last point of the supplies on cluster k takes its steps with them. The
 * books of the taps have nothing to do with it any more. */
static void join(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    nh_time t = cluster_of(c)[0].at;
    bring(c, k, t);
    for (int p = d->at + d->nodes + d->coils; p < d->at + d->nodes + d->coils + d->rails; p++) {
        piece_state *q = &piece_of(c)[p];
        draw(c, nh_design.tap_of[p], t, -q->amps, -q->slope, 0);
        tap_of(c)[nh_design.tap_of[p]].assumed -= q->amps;
        q->amps = q->slope = 0;
    }
    s->joined = s->stale = true;
    s->loose = 0;
    member_of(c)[c->joined++] = k;
    choose_way(c, k);
}

/* The charge with which cluster k answers a volt at one of its supplies within h
 * seconds, as a multiple of what is taken up there. */
static double bond(const nh_circuit *c, int k, double h) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    double most = 0;
    for (int p = d->at + d->nodes + d->coils; p < d->at + d->nodes + d->coils + d->rails; p++)
        most = larger(most, answer(&piece_of(c)[p], h) / takes_up(c, nh_design.tap_of[p], h));
    return most;
}

/* Everybody whose answers would keep the steps of the supplies short takes his with
 * them. Who changes at once, or hardly answers any more, goes his own way again. */
static void choose_members(nh_circuit *c) {
    double h = smaller(cluster_of(c)[0].step, SUPPLY_SECONDS);
    for (int i = c->joined - 1; i >= 0; i--) {
        int k = member_of(c)[i];
        cluster_state *s = &cluster_of(c)[k];
        s->loose = bond(c, k, h) < LEAVES ? s->loose + 1 : 0;
        if (s->corner <= s->at)
            pass_corner(c, k);
        else if (s->loose > LOOSE_STEPS)
            leave(c, k);
    }
    bool bound = false;
    for (int i = 0; i < nh_design.taps; i++)
        bound |= tap_of(c)[i].answer > JOINS * takes_up(c, i, at_least(cluster_of(c)[0].span1, TICK));
    for (int k = 1; bound && !c->stale_count && k < nh_design.clusters; k++) {
        cluster_state *s = &cluster_of(c)[k];
        if (s->joined || bond(c, k, h) < JOINS)
            continue;
        if (s->wait)
            s->wait--;
        else
            join(c, k);
    }
}

/* The steps of these clusters cannot be found together: everybody goes his own way
 * for a while. */
static void part_company(nh_circuit *c) {
    while (c->joined) {
        cluster_state *s = &cluster_of(c)[member_of(c)[c->joined - 1]];
        s->shy = 2 * s->shy + 10 < LONGEST_WAIT ? 2 * s->shy + 10 : LONGEST_WAIT;
        s->wait = s->shy;
        leave(c, member_of(c)[c->joined - 1]);
    }
}

/* Where the supplies would come to rest with other currents out of the taps. The answer
 * lies in `y`, and nothing else has to be kept there while they rest. */
static bool press(nh_circuit *c, const double *amps) {
    for (int i = 0; i < nh_design.taps; i++) {
        tap_of(c)[i].step = PRESSED * amps[i];
        tap_of(c)[i].answer = 0;
    }
    nh_time end = after(cluster_of(c)[0].at, PRESSED);
    return solve(c, 0, end, true, AS_THEY_ARE, x_of(c) + nh_design.cluster[0].at);
}

/* By how much a supply can move, V, while every tap draws between `low` and `high`. More
 * current out of any of them lowers all of them, so both ends tell. ALWAYS if they are
 * not between these now. */
static double spread(nh_circuit *c, const double *low, const double *high) {
    const nh_cluster_def *d = &nh_design.cluster[0];
    const double *x = x_of(c) + d->at, *y = y_of(c) + d->at, near = SOON * c->band + NH_STILL;
    double other[d->nodes + 1], worst = 0;
    if (!press(c, high))
        return ALWAYS;
    for (int i = 0; i < d->nodes; i++)
        other[i] = y[i];
    if (!press(c, low))
        return ALWAYS;
    for (int i = 0; i < d->nodes; i++) {
        double least = smaller(y[i], other[i]), most = larger(y[i], other[i]);
        if (x[i] < least - near || x[i] > most + near)
            return ALWAYS;
        worst = larger(worst, most - least);
    }
    return cluster_of(c)[0].guards ? ALWAYS : worst;
}

/* How far each tap pulls the supplies down. */
static bool probe(nh_circuit *c) {
    const nh_cluster_def *d = &nh_design.cluster[0];
    const double *y = y_of(c) + d->at;
    int n = nh_design.taps;
    double amps[n + 1], base[d->nodes + 1];
    for (int i = 0; i < n; i++)
        amps[i] = tap_of(c)[i].assumed;
    if (!press(c, amps))
        return false;
    for (int j = 0; j < d->nodes; j++)
        base[j] = y[j];
    for (int i = 0; i < n; i++) {
        tap_state *q = &tap_of(c)[i];
        double more = q->limit * 1e5, worst = 0;
        amps[i] += more;
        if (!press(c, amps))
            return false;
        amps[i] = q->assumed;
        for (int j = 0; j < d->nodes; j++)
            worst = larger(worst, fabs(y[j] - base[j]));
        q->give = worst / more;
    }
    c->probed = true;
    return true;
}

/* Whether everybody else answers the voltage of a supply so strongly that it does not
 * just follow what they draw. */
static bool is_touchy(const nh_circuit *c) {
    bool found = false;
    for (int i = 0; i < nh_design.taps; i++) {
        const nh_tap_def *d = &nh_design.tap[i];
        double siemens = 0;
        for (int j = d->copies; j < d->copies + d->copy_count; j++)
            siemens += piece_of(c)[nh_design.tap_copies[j]].later;
        found |= siemens * tap_of(c)[i].give > TOUCHY;
    }
    return found;
}

/* Tries windows of which only one may be wider than before, by `more` A in all. */
static bool try_windows(nh_circuit *c, const double *low, const double *high, const double *leak, double head,
                        int wider, double more) {
    int n = nh_design.taps;
    double least[n + 1], most[n + 1];
    for (int i = 0; i < n; i++) {
        double extra = i == wider ? head * (high[i] - low[i]) : 0;
        least[i] = low[i] - extra - leak[i] - TRACE;
        most[i] = high[i] + extra + leak[i] + TRACE;
        more += 2 * extra;
    }
    double swing = spread(c, least, most);
    if (wider >= 0 && more > 0 && swing < ALWAYS)
        tap_of(c)[wider].give = larger(0, swing - c->swing) / more;
    if (swing > c->band)
        return false;
    c->swing = swing;
    for (int i = 0; i < n; i++) {
        tap_state *q = &tap_of(c)[i];
        q->low = least[i] + leak[i];
        q->high = most[i] - leak[i];
        q->leak = leak[i];
        q->heap = 0;
        q->heaped = q->empty = q->at;
    }
    return true;
}

/* What a tap draws now and within the longest step from now on. */
typedef struct range {
    double low, high;
} range;

static range draws(const tap_state *q) {
    double later = q->amps + q->slope * SUPPLY_SECONDS;
    return (range){smaller(q->amps, later), larger(q->amps, later)};
}

/* A tap has left its window at time t, or charges leave it at once faster than thought.
 * If the supplies stay where they are with that, too, the window gets wider. */
static bool widen(nh_circuit *c, nh_time t) {
    int n = nh_design.taps, wider = -1, count = 0;
    double low[n + 1], high[n + 1], leak[n + 1], more = 0, swing = c->swing;
    for (int i = 0; i < n; i++) {
        tap_state *q = &tap_of(c)[i];
        tap_to(q, t);
        if (q->beyond < NH_NEVER - NOTICED && q->beyond + NOTICED <= t)
            return false;
        low[i] = smaller(q->low, draws(q).low);
        high[i] = larger(q->high, draws(q).high);
        leak[i] = q->leak;
        if (q->heap > SOON * q->limit) {
            double span = seconds(q->empty, t);
            if (span <= 0)
                return false;
            leak[i] = 2 * (q->leak + q->heap / span);
        }
        double add = high[i] - low[i] + 2 * leak[i] - (q->high - q->low + 2 * q->leak);
        if (add <= 0)
            continue;
        wider = count++ ? -1 : i;
        more += add;
        swing += add * q->give;
    }
    if (count == 0 || swing > c->band || is_touchy(c))
        return false;
    if (!(wider >= 0 && try_windows(c, low, high, leak, HEADROOM, wider, more)) &&
        !try_windows(c, low, high, leak, 0, wider, more))
        return false;
    for (int i = 0; i < n; i++)
        set_tap_due(c, i);
    return true;
}

/* The meters of the supplies show what is drawn with these currents. Only what comes
 * together makes a peak, so all of them count or none. */
static void see(nh_circuit *c) {
    bool more = false, less = false;
    for (int i = 0; i < nh_design.taps; i++) {
        more |= tap_of(c)[i].assumed > tap_of(c)[i].most;
        less |= tap_of(c)[i].assumed < tap_of(c)[i].least;
    }
    for (int i = 0; i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        q->most = more ? q->assumed : q->most;
        q->least = less ? q->assumed : q->least;
    }
}

/* After an exchange in the middle of their rest the supplies rest on if what is drawn
 * from now on moves them by less than the band. */
static bool rests_on(nh_circuit *c) {
    const nh_cluster_def *d = &nh_design.cluster[0];
    const cluster_state *s = &cluster_of(c)[0];
    int n = nh_design.taps;
    double amps[n + 1], low[n + 1], high[n + 1], leak[n + 1];
    bool inside = true;
    if (!c->eased || s->moving || s->driven || s->order == 0 || !is_plain(c) || is_touchy(c))
        return false;
    for (int i = 0; i < n; i++) {
        const tap_state *q = &tap_of(c)[i];
        if (due_soon(q) > SOON * q->limit)
            return false;
        /* A pulse that is shorter than that is no peak. */
        bool lasts = q->beyond < NH_NEVER - NOTICED && q->beyond + NOTICED <= s->at;
        amps[i] = lasts ? q->amps : smaller(q->most, larger(q->least, q->amps));
        range r = draws(q);
        inside &= r.low >= q->low && r.high <= q->high;
        low[i] = smaller(q->drew, r.low);
        high[i] = larger(q->drew, r.high);
        leak[i] = 0;
    }
    c->swing = inside ? c->swing : 0;
    if ((!inside && !try_windows(c, low, high, leak, 0, -1, 0)) || !press(c, amps))
        return false;
    for (int p = d->at; p < d->at + d->nodes; p++)
        if (!(fabs(y_of(c)[p] - x_of(c)[p]) <= c->band))
            return false;
    for (int i = 0; i < n; i++)
        tap_of(c)[i].assumed = amps[i];
    accept_readings(c, 0);
    return true;
}

/* The supplies have come to rest. Without windows they are asked again every now and
 * then. */
static bool starts_calm(nh_circuit *c) {
    int n = nh_design.taps;
    double low[n + 1], high[n + 1], leak[n + 1];
    bool same = true;
    if (!is_plain(c) || (!c->probed && !probe(c)) || is_touchy(c))
        return false;
    for (int i = 0; i < n; i++) {
        tap_state *q = &tap_of(c)[i];
        range r = draws(q);
        low[i] = smaller(q->assumed, r.low);
        high[i] = larger(q->assumed, r.high);
        same &= high[i] - low[i] <= TRACE;
        q->drew = q->assumed;
        leak[i] = 0;
        q->beyond = NH_NEVER;
        q->heap = 0;
        q->heaped = q->empty = q->at;
        q->low = low[i] - TRACE;
        q->high = high[i] + TRACE;
        q->leak = 0;
    }
    c->swing = 0;
    return same || try_windows(c, low, high, leak, 0, -1, 0);
}

static void plan_supply(nh_circuit *c) {
    cluster_state *s = &cluster_of(c)[0];
    choose_members(c);
    if (c->stale_count)
        return; /* who goes his own way first tells what he is going to draw */
    s->jumped = false;
    if (nh_design.cluster[0].nodes == 0) {
        s->stale = false;
        return;
    }
    nh_time limit = assume(c, s->step);
    s->rest = false;
    for (int i = 0; i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        weigh_tap(c, i);
        q->known = q->owed;
        q->known_delay = larger(q->delay, q->gentle);
        find_late(q, s->span1);
    }
    bool on = rests_on(c);
    c->eased = false;
    if (on || rests(c, 0)) {
        s->rest = true;
        for (int i = 0; i < group_size(c, 0); i++)
            flatten(c, member(c, 0, i));
        for (int i = 0; i < nh_design.taps; i++)
            tap_of(c)[i].known = tap_of(c)[i].late = 0;
        c->calm = on || starts_calm(c);
        see(c);
    } else if (!step_ahead(c, 0, limit)) {
        if (c->joined)
            part_company(c);
        else
            no_solution(c, 0);
        return;
    }
    s->stale = false;
    for (int i = 0; i < c->joined; i++) {
        int k = member_of(c)[i];
        cluster_state *q = &cluster_of(c)[k];
        q->stale = q->jumped = false;
        q->rest = s->rest;
        q->shy = 0;
        bound_steps(c, k);
        set_cluster_due(c, k, aim(c, k, s->at));
    }
    bound_steps(c, 0);
    for (int i = 0; i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        q->kicks = 0;
        int p = nh_design.tap[i].at;
        double v = x_of(c)[p];
        if (fabs(v - q->seen) > nearness(c))
            publish(c, i, v, s->at);
        warn_followers(c, i, s->at);
        set_drift(c, i, s->at);
    }
    set_supply_due(c, aim(c, 0, s->at));
    for (int i = 0; i < nh_design.taps; i++)
        set_tap_due(c, i);
}

/* The last point of the supply cluster has moved by h seconds. `late` is what is left
 * of what was late before. */
static void close_books(nh_circuit *c, double h, const double *late) {
    for (int i = 0; i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        double v = x_of(c)[nh_design.tap[i].at];
        q->taken = q->taken / 2 + (q->drawn - q->begun) - answer_of(c, i, h) * (v - q->begun_volts);
        q->span = q->span / 2 + h;
        q->drawn -= q->lost;
        q->late = late[i];
        q->begun = q->drawn;
        q->begun_volts = v;
        q->lost = 0;
    }
}

/* Moves the last point of the supply cluster to t, with the charge that really was
 * drawn until then. */
static void supply_to(nh_circuit *c, nh_time t) {
    cluster_state *s = &cluster_of(c)[0];
    if (s->stale)
        return;
    c->eased = c->calm;
    double h = seconds(s->at, t), news = 0, wrong = 0, late[nh_design.taps + 1];
    for (int i = 0; i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        tap_to(q, t);
        double left = q->step + q->answer * y_of(c)[nh_design.tap[i].at];
        news = larger(news, fabs(q->drawn - q->owed - foreseen(q, h) - q->late) / q->limit);
        wrong = larger(wrong, fabs(q->drawn - q->owed - left) / q->limit);
        late[i] = left_of(q->late, q->late_delay, h);
    }
    if (t == s->at) {
        for (int i = 0; i < group_size(c, 0); i++)
            cluster_of(c)[member(c, 0, i)].end = NH_NEVER;
    } else if (s->rest && news < NEGLIGIBLE) {
        rest_until(c, t);
        for (int i = 0; i < nh_design.taps; i++)
            tap_of(c)[i].lost = expected(&tap_of(c)[i], h);
        close_books(c, h, late);
    } else if (t == s->end && wrong < WRONG) {
        accept_group(c, 0);
        close_books(c, h, late);
    } else {
        for (int i = 0; i < group_size(c, 0); i++)
            cluster_of(c)[member(c, 0, i)].rest = false;
        for (int i = 0; i < nh_design.taps; i++) {
            tap_state *q = &tap_of(c)[i];
            double sure = expected(q, h), more = q->drawn - q->owed - foreseen(q, h) - q->late;
            q->assumed = (sure + more - left_of(more, q->gentle, h)) / h;
            q->known = q->late = q->assumed_slope = 0;
            q->mean = false;
            q->drew = q->assumed;
        }
        solve_to(c, 0, t);
        close_books(c, h, late);
    }
    mark(c, 0);
}

/* ------------------------------------------------------- planning everything */

static void choose_way(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    if (s->fed) {
        s->fed = false;
        for (int p = d->at; p < d->at + d->nodes; p++)
            s->fed |= nh_design.net_of[p] >= 0 && is_fed(c, nh_design.net_of[p]);
    }
    bool closed = d->simple && s->ideal && !s->moving && !s->fed && !s->joined;
    if (closed == s->closed)
        return;
    s->closed = closed;
    s->forms = 0;
    for (int m = d->meters; m < d->meters + d->meter_count; m++)
        reading_of(c)[m] = reading_of(c)[c->meters + m] = 0;
    s->end = s->bend = s->piece = NH_NEVER;
    start_anew(s);
    double *x = x_of(c);
    for (int p = d->at + 1; closed && p < d->at + 1 + d->rails; p++)
        x[p] = tap_of(c)[nh_design.tap_of[p]].seen;
    for (int i = d->stores; !closed && i < d->stores + d->store_count; i++) {
        const nh_element_def *e = &nh_design.element[nh_design.store[i]];
        inner_of(c)[i] = x[e->at[0]] - x[e->at[1]];
        took_of(c)[i] = 0;
    }
}

static void plan_closed(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double v = x_of(c)[d->at];
    if (s->forms == 0)
        find_calm(c, k);
    if (s->guards || v < s->lowest || v > s->highest)
        settle_guards(c, k, x_of(c), LATE);
    s->form = find_form(c, k);
    form_state *f = form_now(c, k);
    s->goal = f->goal;
    s->tau = f->tau;
    s->per_tau = 1 / f->tau;
    s->off = v - f->goal;
    s->log_off = nh_log(fabs(s->off));
    if (fabs(s->off) > 1.0005 * f->farthest) {
        f->farthest = fabs(s->off);
        for (int m = d->meters; m < d->meters + d->summed; m++)
            row_of(room_of(c), s->form)[m] = -ALWAYS;
    }
    leave_level(c, d->at, v, s->off > 0 ? -1 : s->off < 0, s->jumped);
    s->jumped = false;
    s->piece = NH_NEVER;
    for (int p = d->at + 1; p < d->at + 1 + d->rails; p++)
        tell_decline(c, k, p, &rail_of(c)[s->form * nh_design.positions + p]);
    if (s->guards || s->clamped)
        watch_guards(c, k);
    foresee_peaks(c, k);
    s->bend = f->bends ? find_bend(c, k, NH_NEVER) : NH_NEVER;
    set_cluster_due(c, k, aim(c, k, s->at));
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
        if (!step_ahead(c, k, known ? supply->end : NH_NEVER)) {
            no_solution(c, k);
            return;
        }
    }
    bound_steps(c, k);
    tell_steps(c, k);
    set_cluster_due(c, k, aim(c, k, s->at));
}

static bool is_planned(const nh_circuit *c) {
    return (!c->stale_count && !cluster_of(c)[0].stale) || c->failed;
}

/* Computes ahead everything that was changed. */
static void plan(nh_circuit *c) {
    while (!is_planned(c)) {
        int k = c->stale_count ? stale_of(c)[--c->stale_count] : 0;
        cluster_state *s = &cluster_of(c)[k];
        if (s->corner <= s->at)
            pass_corner(c, k);
        if (k == 0) {
            plan_supply(c);
            continue;
        }
        s->stale = false;
        choose_way(c, k);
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
        n->highest_low = n->level > n->highest_low ? n->level : n->highest_low;
    } else {
        n->falls++;
        n->falls_ever++;
        n->lowest_high = n->level < n->lowest_high ? n->level : n->lowest_high;
    }
}

/* Cells whose net crosses their level now. Returns whether something else in the
 * cluster crosses its own. */
static bool flip_cells(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    bool more = false;
    for (int i = d->watches; i < d->watches + d->watch_count; i++) {
        if (watch_of(c)[i].cross > t)
            continue;
        if (nh_design.watch[i].kind != NH_CELL) {
            more = true;
            continue;
        }
        watch_of(c)[i].cross = NH_NEVER;
        flip_cell(c, i);
    }
    return more;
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
    if (cluster_of(c)[k].stale)
        return;
    if (k == 0 || cluster_of(c)[k].joined) {
        supply_to(c, t);
    } else {
        bring(c, k, t);
        mark(c, k);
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
    rewire(c, pin);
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
    part_of(c)[part].ready = t + PAUSE;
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

/* A regulator comes on once more. */
static void count_start(nh_circuit *c, int w, nh_time t) {
    const nh_watch_def *d = &nh_design.watch[w];
    watch_state *q = &watch_of(c)[w];
    if (t - q->since > RESTLESS_TIME) {
        q->since = t;
        q->times = 0;
    }
    if (++q->times < RESTLESS)
        return;
    fail(c,
         "the regulator %s goes on and off without end, %d times within the %.3g s up to %.9g s: %s keeps crossing "
         "%.3g V and %.3g V",
         nh_design.part[nh_design.element[d->index].part].name, q->times, seconds(q->since, t), (double)t * TICK,
         nh_design.node[d->at], q->down, q->up);
}

/* Regulators and parts whose level is reached now. The voltages at t are solved
 * with the charge that really was drawn, so that the moment does not depend on
 * when the clusters met the last time. */
static void flip_supplies(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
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
        bool turns = q->high ? v <= q->down + CLOSE_ENOUGH : v >= q->up - CLOSE_ENOUGH;
        q->high ^= turns;
        if (f->kind == NH_POWERED) {
            const part_state *p = &part_of(c)[f->index];
            if (p->on ? !q->high : q->high && t >= p->ready)
                part[count++] = f->index;
        } else if (turns) {
            if (q->high)
                count_start(c, i, t);
            switch_regulator(c, f->index, q->high, t);
        }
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
    if (flip_cells(c, 0, t))
        flip_supplies(c, 0, t);
    for (int i = 0; i < c->joined && !s->stale; i++)
        if (due[member_of(c)[i]] <= t && flip_cells(c, member_of(c)[i], t))
            flip_supplies(c, member_of(c)[i], t);
    if (s->stale)
        return;
    bool exchange = s->end <= t;
    for (int i = 0; i < nh_design.taps; i++)
        exchange |= due[nh_design.clusters + i] <= t;
    if (exchange) {
        if (!c->calm || !widen(c, t))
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
    if (flip_cells(c, k, t))
        flip_supplies(c, k, t);
    if (s->stale)
        return;
    if (s->closed && s->bend <= t)
        find_bend(c, k, t);
    if (s->closed ? earlier(s->bend, s->piece) <= t : s->end <= t)
        interrupt(c, k, t);
    else
        /* On its way to a goal a net crosses each level once. */
        set_cluster_due(c, k, s->closed ? next_cross(c, k) : aim(c, k, t));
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
    c->band = f == NH_FAST ? 1e-3 : 0.1e-3;
    double share = f == NH_FAST ? FAST_SHARE : EXACT_SHARE;
    c->supplies = (tolerance){200e-6 * share, 0.05e-2 * share};
    c->signals = f == NH_FAST ? (tolerance){1e-3 * share, 0.2e-2 * share} : c->supplies;
    c->steep = f == NH_FAST ? FAST_CURVE : EXACT_CURVE;
    c->ambient.from = c->ambient.to = ambient_c;
    c->leaves = leaves();
    c->meters = meter_count();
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
    for (int m = 0; m < c->meters; m++)
        crest_of(c)[m] = NH_NEVER;
    for (int i = 0; i < nh_design.pins; i++)
        rewire(c, i);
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
    if (!is_planned(c))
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
    for (int i = 0; e->kind == NH_LDO && i < nh_design.watches; i++) {
        const nh_watch_def *d = &nh_design.watch[i];
        if (d->kind != NH_ENABLE || d->index != element || d->cluster < 0)
            continue;
        interrupt(c, d->cluster, t);
        cluster_of(c)[d->cluster].forms = 0;
    }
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

/* Supplies at rest do not know what has been drawn meanwhile. */
static void settle_up(nh_circuit *c, nh_time t) {
    if (c->calm)
        supply_to(c, t);
}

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
static double shown_by(const nh_circuit *c, int gauge) {
    const nh_gauge_def *d = &nh_design.gauge[gauge];
    double sum = 0;
    for (int i = d->meters; i < d->meters + d->meter_count; i++)
        sum += *low_now(c, nh_design.gauge_meters[i]);
    for (int m = nh_design.meters; gauge == supply_gauge() && m < c->meters; m += 2)
        sum += *low_now(c, m);
    return sum;
}

static void start_measuring(nh_circuit *c, nh_time t) {
    for (int i = 0; i < nh_design.taps; i++)
        tap_of(c)[i].least = tap_of(c)[i].most = tap_of(c)[i].assumed;
    for (int m = 0; m < c->meters; m++) {
        before_of(c)[m] = ever_of(c)[m];
        /* The rows are worked through as if none of them shared its gauge. */
        bool volts = m < nh_design.meters && nh_design.meter[m].kind == NH_VOLTS;
        peak_of(c)[m] = volts ? 0 : is_shared(m) ? ALWAYS : fabs(*low_now(c, m));
    }
    for (int g = 0; g < nh_design.gauges; g++)
        gauge_of(c)[g].peak = fabs(shown_by(c, g));
    for (int i = 0; i < form_meters(); i++)
        room_of(c)[i] = -ALWAYS;
    for (int k = 0; k < nh_design.clusters; k++)
        if (cluster_of(c)[k].closed && !cluster_of(c)[k].stale)
            foresee_peaks(c, k);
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
}

void nh_circuit_reset_stats(nh_circuit *c, nh_time t) {
    catch_up(c, t);
    if (c->failed)
        return;
    settle_up(c, t);
    count_all(c, t);
    start_measuring(c, t);
}

static nh_circuit *counted_copy(const nh_circuit *c, nh_time t) {
    nh_circuit *copy = planned_copy(c);
    settle_up(copy, t);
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

static double gauge_peak(const nh_circuit *c, int gauge) {
    const nh_gauge_def *d = &nh_design.gauge[gauge];
    int m = d->meter_count == 1 ? nh_design.gauge_meters[d->meters] : -1;
    return m < 0 || is_shared(m) ? gauge_of(c)[gauge].peak : peak_of(c)[m];
}

static void pin_stats(const nh_circuit *c, int i, nh_pin_stats *out) {
    const nh_pin_def *d = &nh_design.pin[i];
    const pin_state *p = &pin_of(c)[i];
    const net_state *n = &net_of(c)[d->net];
    double over = d->supplied ? larger(p->over, over_of(c)[d->high]) : 0;
    *out = (nh_pin_stats){.min = n->min,
                          .max = n->max,
                          .over_supply = over > -ALWAYS ? over : 0,
                          .drive_amps = gauge_peak(c, supply_gauge() + 1 + i),
                          .clamp_amps = p->clamp_amps,
                          .clamp_sustained_amps = p->clamp_sustained,
                          .clamp_coulombs = p->clamp_coulombs,
                          .doubtful = d->lenient ? 0 : p->doubtful};
}

/* Integral of a quantity made of several meters. */
static double total(const nh_circuit *c, int gauge, bool ever) {
    const nh_gauge_def *d = &nh_design.gauge[gauge];
    double sum = 0;
    for (int i = d->meters; i < d->meters + d->meter_count; i++) {
        int m = nh_design.gauge_meters[i];
        sum += ever_of(c)[m] - (ever ? 0 : before_of(c)[m]);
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
                                   .peak_amps = gauge_peak(c, 2 * i),
                                   .peak_volts = nh_design.part[i].volts < 0 ? 0 : peak_of(c)[nh_design.part[i].volts],
                                   .joules = total(c, 2 * i + 1, false),
                                   .peak_watts = gauge_peak(c, 2 * i + 1)};
    if (supply) {
        *supply =
            (nh_supply_stats){.coulombs = total(c, supply_gauge(), false), .peak_amps = gauge_peak(c, supply_gauge())};
        for (int m = 0; m < nh_design.meters; m++)
            supply->joules += nh_design.meter[m].kind == NH_POWER ? ever_of(c)[m] - before_of(c)[m] : 0;
        for (int m = nh_design.meters; m < c->meters; m += 2) {
            supply->coulombs += ever_of(c)[m] - before_of(c)[m];
            supply->joules += ever_of(c)[m + 1] - before_of(c)[m + 1];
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
