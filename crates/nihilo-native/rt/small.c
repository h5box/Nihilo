/* small.c - in the place of circuit.c: the circuit of a board that has passed, as its plugs, its firmware and people
 * see it.
 *
 * The equations are the same, those of the solvers in circuit_tables.h with the constants of nh_cards.h. What
 * differs is how often they are solved and what is written down about them; "The small form" in analog.md says of
 * each of these why nobody notices. Whether that was enough is not decided here: every scenario is played in full
 * as well, and compared. */
#include "nh_cards.h"

#include <stdarg.h>
#include <stdio.h>
#include <string.h>

/* ps from a change to its end in a quick cluster. Half a bit of the fastest bus is 6 ns. */
#define DELAY 1000
/* F on all nets of a cluster together: with the 10 kohm of a pull-up that is 10 us. */
#define QUICK_FARADS 1e-9
/* To ground from every node, so that one without any path has a solution, and what a net has at least, as in circuit.c.
 */
#define STRAY_SIEMENS 1e-12
#define LEAST_FARADS 1e-15
/* s: of the first step after something has jumped, */
#define FIRST 1e-6
/* of the shortest that is tried, and of one after which a cluster may rest. */
#define SHORTEST 1e-12
#define RESTFUL 10e-3
/* The longest step, s. */
#define LONGEST 1.0
/* What a step may be off, V and as a share. */
#define OFF_VOLTS 5e-3
#define OFF_SHARE 1e-2
/* The same where somebody wants to hear when something moves, */
#define OFF_FINE 1e-3
#define OFF_FINE_SHARE 1e-3
/* and where a converter looks. One of 10 bits at 3.3 V has steps of 3 mV, and the errors of a few steps add up. */
#define OFF_READ 4e-4
#define OFF_READ_SHARE 2e-4
/* V, and as a share of itself, by which a supply moves before its loads hear of it. */
#define TOLD 2e-3
#define TOLD_SHARE 1e-3
/* What goes in steps, such as the filter before a converter, hears after LATEST even of so many V: it adds up. */
#define LEFT 1e-4
/* S from a supply to what is measured. Less than that is the leak of an input. */
#define LEAST_WAY_THERE 1e-8
/* The supply hears from its loads at the latest after so many ps, and at the earliest after so many. */
#define LATEST 1000000000
#define EARLIEST 10000000
/* A step is solved again when a protection has turned, at most so often. */
#define TRIES 20
/* So many solutions of a quick cluster are kept: a line of a bus goes up and down between the same two all day. Of a
 * cluster with more pins than PACKED none is. */
#define KEPT 4
#define PACKED 16
/* and one more is put aside while a cluster is asked how fast it moves, by a step of so many s. */
#define SLOTS (KEPT + 1)
#define PROBE 100e-9
/* ps by which an input may hear of an edge too early. More than that is waited for. */
#define AT_ONCE 10000
/* As in circuit.c. */
#define GUARD_VOLTS 0.65
#define GUARD_SIEMENS 0.5
#define LOAD_VOLTS 1.0
#define LEAST_WAY 5e-3
#define DEAD_VOLTS 0.1
#define PAUSE ((nh_time)10000000)
#define LASTING ((nh_time)1000000000)
#define TICK 1e-12
/* What is taken from a supply is averaged over so many ps at least: what is shorter comes out of its capacitors. */
#define AVERAGE 1000000000

enum { BELOW = 1, ABOVE = 2 };

typedef struct ramp {
    double from, to;
    nh_time start, end;
} ramp;
typedef struct param_state {
    ramp given, tuned;
    bool covered;
} param_state;

typedef struct cluster_state {
    nh_time at;     /* the last point */
    nh_time end;    /* of the step solved ahead, or NH_NEVER while it rests */
    nh_time corner; /* a ramp ends */
    nh_time counted;
    double span, span1; /* of the last two steps, s */
    double step;        /* s, to be tried next */
    int order;          /* so many points before the last one belong to the same curve */
    int row;            /* 0 or nh_design.meters: where its present readings are */
    bool quick, stale;
    bool lasting;         /* it holds a battery, which never rests */
    int next_kept, entry; /* the next to be given away, and the one of now, or -1 */
    int eyed;             /* pins in it of which somebody wants to hear when they move */
    nh_time strays;       /* when the first of them has */
    bool gently;          /* it is only a supply that has, and not by a jump */
    bool jumped;          /* a supply has moved: what hangs on it by resistors alone moves with it */
    bool leans, measured; /* on a supply that is measured; what a converter looks at */
    bool moved;           /* a load is no longer what the step reckons with */
} cluster_state;

/* Where a quick cluster came to rest with its pins like that. It holds until something else in it changes. */
typedef struct kept {
    bool there;
    uint64_t pins, guards;
} kept;

typedef struct tap_state {
    nh_line line;    /* what its loads take, over its voltage, */
    nh_line assumed; /* what the step ahead reckons with, */
    nh_line taken;   /* and the integral of the first since the last point, up to `since` */
    nh_time since;
    double told; /* V that its loads know, */
    nh_time told_at;
    double area;  /* V s since then, up to the last point */
    double close; /* and the clusters that go in steps */
    double farads;
    bool slow;   /* some copy is in a cluster that goes in steps */
    nh_time due; /* when its cluster has to hear of its loads */
    nh_time tell;
    nh_time opened, metered; /* an average of what is taken began, and goes to there */
    double coulombs, most;   /* since the first, and the most of all averages, A */
} tap_state;

typedef struct watch_state {
    bool high;
    nh_time cross;
} watch_state;
typedef struct pin_state {
    uint8_t out, pull, guard;
    double from, by; /* whoever reads it wants to hear when it is `by` V away from there; 0: nobody does */
} pin_state;
typedef struct part_state {
    bool on;
    nh_time since, pause, ready;
} part_state;
typedef struct load_state {
    double asked;
    nh_line line; /* on a supply */
    int zone;     /* in a cluster */
    nh_time counted;
} load_state;
typedef struct regulator_state {
    bool on;
    nh_time since;
} regulator_state;
typedef struct net_state {
    double min, max, integral, rises, falls, rises_ever, falls_ever;
    nh_time counted;
    int windows;
    bool traced;
} net_state;
typedef struct window_state {
    bool open;
    int net;
    double min, max;
} window_state;
typedef struct queued {
    uint64_t key;
    nh_event event;
} queued;

#define QUEUE (3 * nh_design.parts + 2 * nh_design.pins + 1)
#define ARRAYS(X)                                                                                                      \
    X(cluster_state, cluster, nh_design.clusters)                                                                      \
    X(double, x, nh_design.positions)                                                                                  \
    X(double, x1, nh_design.positions)                                                                                 \
    X(double, x2, nh_design.positions)                                                                                 \
    X(double, y, nh_design.positions)                                                                                  \
    X(double, farads, nh_design.positions)                                                                             \
    X(double, leak, nh_design.positions)                                                                               \
    /* Of each copy of a supply what its cluster takes there: at the end of the step ahead, at the last point, and */  \
    /* what its supply reckons with. */                                                                                \
    X(nh_line, draw, nh_design.positions)                                                                              \
    X(nh_line, ended, nh_design.positions)                                                                             \
    X(nh_line, said, nh_design.positions)                                                                              \
    X(double, inner, nh_design.stores)                                                                                 \
    X(double, took, nh_design.stores)                                                                                  \
    X(double, inner_next, nh_design.stores)                                                                            \
    X(double, took_next, nh_design.stores)                                                                             \
    X(double, card, nh_design.cards)                                                                                   \
    X(nh_line, tie, nh_design.ties)                                                                                    \
    X(double, reading, 2 * nh_design.meters)                                                                           \
    X(double, ever, nh_design.meters)                                                                                  \
    X(double, before, nh_design.meters)                                                                                \
    X(tap_state, tap, nh_design.taps)                                                                                  \
    X(watch_state, watch, nh_design.watches)                                                                           \
    X(pin_state, pin, nh_design.pins)                                                                                  \
    X(load_state, load, nh_design.loads)                                                                               \
    X(part_state, part, nh_design.parts)                                                                               \
    X(regulator_state, regulator, nh_design.regulators)                                                                \
    X(param_state, param, nh_design.params)                                                                            \
    X(net_state, net, nh_design.nets)                                                                                  \
    X(kept, kept, SLOTS *nh_design.clusters)                                                                           \
    X(double, kept_y, SLOTS *nh_design.positions)                                                                      \
    X(nh_line, kept_draw, SLOTS *nh_design.positions)                                                                  \
    X(double, kept_reading, SLOTS *nh_design.meters)                                                                   \
    X(double, kept_lag, SLOTS *nh_design.positions)                                                                    \
    X(double, ended_at, nh_design.positions) /* the supplies of a cluster in the last step */                          \
    X(nh_within, range, nh_design.nets)                                                                                \
    X(double, lag, nh_design.positions) /* of a quick cluster at rest: how long each node takes there, s, or -1 */     \
    X(double, kept_inner, SLOTS *nh_design.stores)                                                                     \
    X(double, kept_took, SLOTS *nh_design.stores)                                                                      \
    X(int, line, nh_design.clusters)                                                                                   \
    X(int, eyed, nh_design.pins)        /* those pins, in no order that matters */                                     \
    X(nh_time, due, nh_design.clusters) /* when something happens in each */                                           \
    X(queued, queue, QUEUE)

struct nh_circuit {
    nh_time now;
    nh_time began; /* the present measurement */
    nh_time first; /* the earliest `due`, if that is known */
    bool known;
    ramp ambient;
    int queued, polled;
    int reads; /* the part that has read an input last, and when */
    nh_time reads_at;
    int eyes;  /* pins in `eyed` */
    int stale; /* clusters without a step ahead, in `line` */
    uint64_t solves;
    nh_left left;
    bool failed;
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
void nh_circuit_changed(void) {}

static void __attribute__((format(printf, 2, 3))) fail(nh_circuit *c, const char *format, ...) {
    if (c->failed)
        return;
    c->failed = true;
    va_list args;
    va_start(args, format);
    vsnprintf(c->error, sizeof c->error, format, args);
    va_end(args);
}

/* ------------------------------------------------------------------- time */

static inline double seconds(nh_time from, nh_time to) {
    return (double)(to - from) * TICK;
}
static nh_time after(nh_time from, double s) {
    double ticks = s / TICK;
    if (!(ticks < 9e18))
        return NH_NEVER;
    nh_time whole = ticks <= 0 ? 0 : (nh_time)ticks;
    whole += (double)whole < ticks;
    return whole < NH_NEVER - from ? from + whole : NH_NEVER;
}
static inline nh_time earlier(nh_time a, nh_time b) {
    return a < b ? a : b;
}
static inline nh_time later(nh_time a, nh_time b) {
    return a > b ? a : b;
}
static double ramp_at(const ramp *r, nh_time t) {
    if (t >= r->end)
        return r->to;
    if (t <= r->start)
        return r->from;
    return r->from + (r->to - r->from) * (seconds(r->start, t) / seconds(r->start, r->end));
}
static const ramp *param_ramp(const nh_circuit *c, int i) {
    const param_state *p = &param_of(c)[i];
    return p->covered ? &p->tuned : &p->given;
}
static double param_at(const nh_circuit *c, int i, nh_time t) {
    return ramp_at(param_ramp(c, i), t);
}

static void set_due(nh_circuit *c, int k, nh_time t) {
    c->known = c->known && due_of(c)[k] > c->first;
    c->first = earlier(c->first, t);
    due_of(c)[k] = t;
}
static void look_for_first(nh_circuit *c) {
    const nh_time *due = due_of(c);
    c->first = NH_NEVER;
    for (int k = 0; k < nh_design.clusters; k++)
        c->first = earlier(c->first, due[k]);
    c->known = true;
}

/* --------------------------------------------------------------- elements */

static void refresh(nh_circuit *c, int element, nh_time t) {
    const nh_element_def *e = &nh_design.element[element];
    if (e->cluster < 0)
        return;
    double p[PARAMS] = {0};
    for (int i = e->param; i < nh_design.params && nh_design.param_element[i] == element; i++)
        p[i - e->param] = param_at(c, i, t);
    nh_about how = {.warmer = ramp_at(&c->ambient, t) - 25};
    if (e->kind == NH_LDO) {
        const regulator_state *r = &regulator_of(c)[e->slot];
        double since = t > r->since ? seconds(r->since, t) : 0;
        how.on = r->on;
        how.ramp = !r->on ? 0 : since < p[9] ? since / p[9] : 1;
    }
    nh_make_card((nh_element_kind)e->kind, p, &how, card_of(c) + e->card);
}

static bool is_warm(const nh_circuit *c, const nh_element_def *e, nh_time t) {
    return (e->kind == NH_RESISTOR && param_at(c, e->param + 1, t) != 0) ||
           (e->kind == NH_DIODE && param_at(c, e->param + 6, t) != 0);
}

/* When the next ramp ends that an element follows. */
static nh_time ramp_end(const nh_circuit *c, int element, nh_time t) {
    const nh_element_def *e = &nh_design.element[element];
    nh_time end = NH_NEVER;
    for (int i = e->param; i < nh_design.params && nh_design.param_element[i] == element; i++)
        if (param_ramp(c, i)->end > t)
            end = earlier(end, param_ramp(c, i)->end);
    if (c->ambient.end > t && is_warm(c, e, t))
        end = earlier(end, c->ambient.end);
    if (e->kind == NH_LDO && regulator_of(c)[e->slot].on) {
        nh_time full = after(regulator_of(c)[e->slot].since, param_at(c, e->param + 9, t));
        if (full > t)
            end = earlier(end, full);
    }
    return end;
}

static void find_corner(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    s->corner = NH_NEVER;
    for (int i = d->elements; i < d->elements + d->element_count; i++)
        s->corner = earlier(s->corner, ramp_end(c, i, t));
}

static void follow_ramps(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = d->elements; i < d->elements + d->element_count; i++)
        refresh(c, i, t);
}

/* What tells the voltage of a coil from that of a node: ohms by which its current counts. */
static double coil_ohms(const nh_circuit *c, int position) {
    const nh_element_def *e = &nh_design.element[nh_design.coil_at[position]];
    const double *card = card_of(c) + e->card;
    if (e->kind == NH_OPAMP || e->kind == NH_SENSE || (e->kind == NH_BATTERY && position == e->coil))
        return 1;
    if (e->kind == NH_BATTERY)
        return ((const nh_cell *)card)->volts[5] / ((const nh_cell *)card)->coulombs;
    return larger(((const nh_coil *)card)->dcr, 1e-3);
}

/* ------------------------------------------------------- pins and solving */

/* A way through a pin into its net: `g` from what is `volts` above the position `to`. */
typedef struct way {
    double g, volts;
    int to, tie;
    int draw, amps, heat;
} way;

static int ways_of(const nh_circuit *c, int pin, way out[4]) {
    const nh_pin_def *d = &nh_design.pin[pin];
    const pin_state *p = &pin_of(c)[pin];
    int n = 0;
    bool drives = p->out != NH_Z && !(d->open_drain && p->out == NH_HIGH);
    const double g[] = {d->drive, d->pull, GUARD_SIEMENS, GUARD_SIEMENS};
    const bool conducts[] = {drives, p->pull != NH_Z, p->guard & BELOW, p->guard & ABOVE};
    const bool high[] = {p->out == NH_HIGH, p->pull == NH_HIGH, false, d->guard_supply};
    const double volts[] = {d->high_volts, d->high_volts, -GUARD_VOLTS, d->ceiling};
    for (int i = 0; i < 4; i++) {
        int to = high[i] ? d->high : d->low;
        if (!conducts[i] || to == d->at)
            continue;
        out[n++] = (way){.g = g[i],
                         .volts = i >= 2 || high[i] ? volts[i] : 0,
                         .to = to,
                         .tie = high[i] ? d->tie_high : d->tie_low,
                         .draw = high[i] ? d->draw_high : d->draw_low,
                         .amps = high[i] ? d->enters : -1,
                         .heat = d->heat};
    }
    return n;
}

static double corner_of(const nh_pin_def *d, int half, const double *v) {
    if (half == BELOW)
        return v[d->low] - GUARD_VOLTS;
    return d->guard_supply ? v[d->high] + d->ceiling : d->guard_fixed ? v[d->low] + d->ceiling : ALWAYS;
}

static bool settle_guards(nh_circuit *c, const nh_cluster_def *d, const double *v, double late) {
    const double soon = 1e-6;
    bool moved = false;
    for (int i = d->pins; i < d->pins + d->guarded; i++) {
        int pin = nh_design.cluster_pins[i];
        const nh_pin_def *q = &nh_design.pin[pin];
        pin_state *p = &pin_of(c)[pin];
        double under = corner_of(q, BELOW, v) - v[q->at], over = v[q->at] - corner_of(q, ABOVE, v);
        int guard = (under > (p->guard & BELOW ? -late : soon) ? BELOW : 0) |
                    (over > (p->guard & ABOVE ? -late : soon) ? ABOVE : 0);
        moved |= guard != p->guard;
        p->guard = (uint8_t)guard;
    }
    return moved;
}

/* Taps that lie in a cluster. */
static inline int first_tap(int k) {
    return nh_design.cluster[k].tap;
}
static inline int past_tap(int k) {
    return nh_design.cluster[k].tap + nh_design.cluster[k].taps;
}

/* What the loads of a supply took on the average since the last point of its cluster. */
static nh_line mean_line(const tap_state *q, nh_time from, nh_time to) {
    if (to <= from)
        return q->line;
    double dt = seconds(q->since, to), h = seconds(from, to);
    return (nh_line){(q->taken.g + q->line.g * dt) / h, (q->taken.k + q->line.k * dt) / h};
}

/* Solves a cluster for the time `end`; order 0 is where it comes to rest. The guess is in `y`, and so is the solution.
 */
static bool solve(nh_circuit *c, int k, nh_time end, int order, bool past_loads) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    int unknown = d->nodes + d->coils, all = unknown + d->rails;
    double past[all + 1], siemens[d->nodes + 1], amps[d->nodes + 1], leads[d->nodes * d->rails + 1];
    double at_once[d->rails + 1], after_all[d->rails + 1];
    double *y = y_of(c), *x = x_of(c), *x1 = x1_of(c), rate = 0, back = 0;
    if (order > 0) {
        double h = seconds(s->at, end);
        rate = 1 / h;
        if (order > 1) {
            rate = (2 * h + s->span) / (h * (h + s->span));
            back = h / (s->span * (h + s->span));
        }
    }
    /* Between a gate and its supply lies a capacitance too, and `x` is where that supply is by now. */
    for (int i = 0; i < all; i++) {
        double last = i < unknown ? x[d->at + i] : ended_at_of(c)[d->at + i];
        past[i] = rate * last + back * (last - x1[d->at + i]);
    }
    for (int i = unknown; i < all; i++)
        y[d->at + i] = x[d->at + i];
    if (s->corner != NH_NEVER)
        follow_ramps(c, k, end);
    nh_line *tie = tie_of(c);
    double *next = reading_of(c) + (s->row ? 0 : nh_design.meters);
    nh_step step = {.rate = rate,
                    .back = back,
                    .per_span = order > 1 ? 1 / s->span : 0,
                    .past = past,
                    .siemens = siemens,
                    .amps = amps,
                    .leads = leads,
                    .ties = tie + d->ties,
                    .card = card_of(c) + d->card,
                    .inner = inner_of(c) + d->stores,
                    .took = took_of(c) + d->stores,
                    .y = y + d->at,
                    .inner_next = inner_next_of(c) + d->stores,
                    .took_next = took_next_of(c) + d->stores,
                    .meters = next + d->meters,
                    .at_once = at_once,
                    .after = after_all};
    bool moved = true;
    for (int i = 0; moved; i++) {
        if (i == TRIES)
            return false;
        for (int j = 0; j < d->nodes; j++) {
            siemens[j] = leak_of(c)[d->at + j] + rate * farads_of(c)[d->at + j];
            amps[j] = farads_of(c)[d->at + j] * past[j];
        }
        for (int j = 0; j < d->nodes * d->rails; j++)
            leads[j] = 0;
        for (int j = d->ties; j < d->ties + d->tie_count; j++) {
            const nh_tie_def *q = &nh_design.tie[j];
            if (q->pin < 0)
                continue;
            int load = nh_design.pin[q->pin].load;
            tie[j] = (nh_line){0, 0};
            if (load >= 0 && nh_design.load[load].tie == j) {
                load_state *l = &load_of(c)[load];
                tie[j] = nh_fade(l->asked, 1 / LOAD_VOLTS, y[q->from] - y[q->to], &l->zone);
            }
        }
        for (int j = d->pins; j < d->pins + d->pin_count; j++) {
            int pin = nh_design.cluster_pins[j];
            way w[4];
            int n = ways_of(c, pin, w), node = nh_design.pin[pin].at - d->at;
            for (int o = 0; o < n; o++) {
                if (w[o].tie >= 0) {
                    tie[w[o].tie].g += w[o].g;
                    tie[w[o].tie].k -= w[o].g * w[o].volts;
                    continue;
                }
                int rail = w[o].to - d->at - unknown;
                siemens[node] += w[o].g;
                amps[node] += w[o].g * (y[w[o].to] + w[o].volts);
                if (rail >= 0 && rail < d->rails)
                    leads[node * d->rails + rail] += w[o].g;
            }
        }
        for (int j = first_tap(k); j < past_tap(k); j++) {
            const tap_state *q = &tap_of(c)[j];
            nh_line l = past_loads ? mean_line(q, s->at, end) : q->line;
            int node = nh_design.tap[j].at - d->at;
            siemens[node] += l.g;
            amps[node] -= l.k;
        }
        c->solves++;
        if (!d->solve(&step))
            return false;
        moved = d->guarded && settle_guards(c, d, y, i < TRIES / 2 ? 1e-12 : 1e-6);
        for (int j = d->ties; j < d->ties + d->tie_count; j++) {
            const nh_tie_def *q = &nh_design.tie[j];
            int load = q->pin < 0 ? -1 : nh_design.pin[q->pin].load;
            if (load >= 0 && nh_design.load[load].tie == j && load_of(c)[load].asked != 0)
                moved |= nh_sink_zone(1 / LOAD_VOLTS, y[q->from] - y[q->to]) != load_of(c)[load].zone;
        }
    }
    double sum = 0;
    for (int i = 0; i < unknown; i++)
        sum += fabs(y[d->at + i]);
    if (!(sum < NH_ABSURD))
        return false;
    /* What flows through the pins is no part of the solver. */
    for (int j = d->pins; j < d->pins + d->pin_count; j++) {
        int pin = nh_design.cluster_pins[j];
        way w[4];
        int n = ways_of(c, pin, w);
        for (int o = 0; o < n; o++) {
            double u = y[w[o].to] + w[o].volts - y[nh_design.pin[pin].at], through = w[o].g * u;
            next[w[o].heat] += through * u;
            if (w[o].amps >= 0)
                next[w[o].amps] += through;
            if (w[o].draw >= 0)
                next[w[o].draw] += through;
        }
    }
    for (int j = d->ties; j < d->ties + d->tie_count; j++) {
        const nh_tie_def *q = &nh_design.tie[j];
        int load = q->pin < 0 ? -1 : nh_design.pin[q->pin].load;
        if (load < 0 || nh_design.load[load].tie != j)
            continue;
        const nh_load_def *l = &nh_design.load[load];
        double v = y[q->from] - y[q->to], through = tie[j].g * v + tie[j].k;
        next[l->heat] += through * v;
        if (l->amps >= 0)
            next[l->amps] += through;
    }
    /* How its supplies are loaded from now on. */
    int m = d->meters + d->meter_count - d->rails;
    for (int i = 0; i < d->rails; i++) {
        double g = larger(after_all[i], 0), v = y[d->at + unknown + i];
        draw_of(c)[d->at + unknown + i] = (nh_line){g, next[m + i] - g * v};
    }
    return true;
}

/* ------------------------------------------------------------ measurements */

/* The mean magnitude of what goes from a to b in a straight line. A current through a part counts whichever way it
 * flows. */
static double size_of(double a, double b) {
    return a * b < 0 ? (a * a + b * b) / (2 * (fabs(a) + fabs(b))) : fabs(a + b) / 2;
}

/* The readings of a cluster that rests, or of what is quick, up to t. */
static void count(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double dt = seconds(s->counted, t);
    if (dt <= 0)
        return;
    const double *now = reading_of(c) + s->row;
    for (int m = d->meters; m < d->meters + d->summed; m++)
        ever_of(c)[m] += (m < d->meters + d->magnitudes ? fabs(now[m]) : now[m]) * dt;
    s->counted = t;
}

/* A net has been at `was` up to t, and is at `now` from then on. */
static void leave(nh_circuit *c, int net, nh_time t, bool taken, double number) {
    if (!c->left.there)
        c->left = (nh_left){true, taken, net, t, number};
}

/* To be called before what is taken from a supply changes. */
static void meter_tap(nh_circuit *c, int i, nh_time t) {
    tap_state *q = &tap_of(c)[i];
    int net = nh_design.net_of[nh_design.tap[i].at];
    q->coulombs += (q->line.g * q->told + q->line.k) * seconds(q->metered, t);
    q->metered = t;
    if (net < 0 || t - q->opened < AVERAGE)
        return;
    double amps = q->coulombs / seconds(q->opened, t);
    q->most = larger(q->most, amps);
    q->coulombs = 0;
    q->opened = t;
    if (amps > range_of(c)[net].amps)
        leave(c, net, t, true, amps);
}

static void note(nh_circuit *c, int p, nh_time t, double was, double now, bool jumps) {
    int net = nh_design.net_of[p];
    if (net < 0)
        return;
    net_state *n = &net_of(c)[net];
    n->integral += (jumps ? was : (was + now) / 2) * seconds(n->counted, t);
    n->counted = t;
    n->min = smaller(n->min, now);
    n->max = larger(n->max, now);
    if (now < range_of(c)[net].low || now > range_of(c)[net].high)
        leave(c, net, t, false, now);
    for (int i = 0; n->windows > 0 && i < NH_WINDOWS; i++) {
        window_state *w = &c->window[i];
        if (!w->open || w->net != net)
            continue;
        w->min = smaller(w->min, now);
        w->max = larger(w->max, now);
    }
    if (n->traced) {
        if (jumps)
            nh_trace(c, net, t, was);
        nh_trace(c, net, t, now);
    }
}

static void count_load(nh_circuit *c, int i, nh_time t) {
    const nh_load_def *d = &nh_design.load[i];
    load_state *q = &load_of(c)[i];
    double dt = seconds(q->counted, t), v = tap_of(c)[d->tap].told, amps = q->line.g * v + q->line.k;
    q->counted = t;
    if (d->amps >= 0)
        ever_of(c)[d->amps] += amps * dt;
    ever_of(c)[d->heat] += amps * v * dt;
}

/* ---------------------------------------------------------------- supplies */

/* When something happens in a cluster that goes in steps. */
static nh_time next_of(const nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    nh_time next = earlier(cluster_of(c)[k].end, cluster_of(c)[k].strays);
    for (int w = d->watches; w < d->watches + d->watch_count; w++)
        next = earlier(next, watch_of(c)[w].cross);
    for (int i = first_tap(k); i < past_tap(k); i++)
        next = earlier(next, earlier(tap_of(c)[i].tell, tap_of(c)[i].due));
    return next;
}

/* V by which a supply may move before anybody hears of it. */
static double band_of(double told) {
    return larger(TOLD, TOLD_SHARE * fabs(told));
}

/* A load of a supply is different from now on. */
static void lean_on(nh_circuit *c, int tap, nh_time t, nh_line was, nh_line now) {
    tap_state *q = &tap_of(c)[tap];
    int k = nh_design.tap[tap].cluster;
    cluster_state *s = &cluster_of(c)[k];
    if (was.g == now.g && was.k == now.k)
        return;
    meter_tap(c, tap, t);
    double dt = seconds(q->since, t);
    q->taken.g += q->line.g * dt;
    q->taken.k += q->line.k * dt;
    q->since = t;
    q->line.g += now.g - was.g;
    q->line.k += now.k - was.k;
    s->moved = true;
    s->gently = false;
    if (s->stale)
        return;
    double h = seconds(s->at, t), v = q->told;
    double owed = fabs((q->taken.g - q->assumed.g * h) * v + q->taken.k - q->assumed.k * h);
    double off = fabs((q->line.g - q->assumed.g) * v + q->line.k - q->assumed.k), most = q->farads * band_of(v);
    nh_time due = off < 1e-9 && owed < most ? NH_NEVER : owed >= most ? t : after(t, (most - owed) / off);
    q->due = later(earlier(due, s->at + LATEST), later(s->at + EARLIEST, t));
    set_due(c, k, next_of(c, k));
}

/* -------------------------------------------------------------- changes in a cluster */

static void name_cluster(int k, char *out, size_t size) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    size_t used = 0;
    out[0] = 0;
    for (int p = d->at, shown = 0; p < d->at + d->nodes && shown < 4 && used < size; p++, shown++)
        used += (size_t)snprintf(out + used, size - used, "%s%s", shown ? ", " : "", nh_design.node[p]);
}

static void no_solution(nh_circuit *c, int k) {
    char name[200];
    name_cluster(k, name, sizeof name);
    fail(c, "the small form finds no voltages for %s at %.9g s", name, (double)c->now * TICK);
}

static void levels(const nh_circuit *c, int w, const double *v, nh_time t, double *up, double *down) {
    const nh_watch_def *d = &nh_design.watch[w];
    double low = v[d->ground], supply = v[d->supply] - low;
    if (d->kind == NH_ENABLE) {
        double volts = param_at(c, nh_design.element[d->index].param + 6, t);
        volts = volts > 0 ? volts : NH_IQ_VOLTS;
        *up = low + volts;
        *down = low + 0.9 * volts;
        return;
    }
    if (d->up_ratio != 0 && supply < DEAD_VOLTS) {
        *up = *down = ALWAYS;
        return;
    }
    *up = low + d->up_ratio * supply + d->up_volts;
    *down = smaller(*up - (d->kind == NH_CELL ? LEAST_WAY : 0), low + d->down_ratio * supply + d->down_volts);
}

/* By how much a watch is beyond the level at which it turns, at the voltages v. */
static double beyond(const nh_circuit *c, int w, const double *v, nh_time t) {
    const nh_watch_def *f = &nh_design.watch[w];
    if (f->kind == NH_CELL && !part_of(c)[nh_design.pin[f->index].part].on)
        return -1; /* Nobody listens. */
    double up, down;
    levels(c, w, v, t, &up, &down);
    double at = v[nh_design.watch[w].at];
    return watch_of(c)[w].high ? down - at : at - up;
}

/* The share of the step ahead after which a watch turns: where the parabola through its last three points is, `first`
 * and `last` at both ends of the step. A straight line is a microsecond off while a supply comes up, and that is when
 * all clocks start. */
static double share_until(const nh_circuit *c, int k, int w, double first, double last) {
    const cluster_state *s = &cluster_of(c)[k];
    double share = first / (first - last);
    if (s->order == 0)
        return share;
    double h = seconds(s->at, s->end), before = beyond(c, w, x1_of(c), s->at);
    double bend = h * h * ((last - first) / h - (first - before) / s->span) / (h + s->span);
    for (int i = 0; i < 4; i++) {
        double off = first + share * (last - first) - share * (1 - share) * bend;
        double slope = last - first - (1 - 2 * share) * bend;
        if (!(slope > 0))
            break;
        share = smaller(larger(share - off / slope, 0), 1);
    }
    return share;
}

/* Of the watches of a cluster the next one that turns. The voltages go in straight lines from x to y. */
static nh_time aim(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    nh_time next = NH_NEVER;
    for (int w = d->watches; w < d->watches + d->watch_count; w++) {
        watch_state *q = &watch_of(c)[w];
        const nh_watch_def *f = &nh_design.watch[w];
        q->cross = NH_NEVER;
        double first = beyond(c, w, x_of(c), s->at);
        if (first >= 0) {
            q->cross = s->at;
        } else if (s->end != NH_NEVER) {
            double last = beyond(c, w, y_of(c), s->end);
            if (last >= 0)
                q->cross = earlier(after(s->at, seconds(s->at, s->end) * share_until(c, k, w, first, last)), s->end);
        }
        if (q->cross != NH_NEVER && f->kind == NH_POWERED && !part_of(c)[f->index].on)
            q->cross = later(q->cross, part_of(c)[f->index].ready);
        next = earlier(next, q->cross);
    }
    return next;
}

static double value_at(const nh_circuit *c, int k, int p, nh_time t) {
    const cluster_state *s = &cluster_of(c)[k];
    double x = x_of(c)[p];
    if (p == 0 || s->end == NH_NEVER || s->stale || t <= s->at)
        return x;
    return x + (y_of(c)[p] - x) * smaller(seconds(s->at, t) / seconds(s->at, s->end), 1);
}

/* When a supply has moved so far that its loads have to hear of it, from t on. */
static void aim_tap(nh_circuit *c, int k, int i, nh_time t) {
    const cluster_state *s = &cluster_of(c)[k];
    tap_state *q = &tap_of(c)[i];
    int p = nh_design.tap[i].at;
    double told = q->slow ? q->close : q->told, band = band_of(told);
    double first = value_at(c, k, p, t) - told;
    /* On its way up it would tell every few nanoseconds: what is over within FIRST is over before anybody looks. */
    nh_time soonest = q->told_at > 0 ? later(after(q->told_at, FIRST), t) : t;
    q->tell = fabs(first) >= band ? soonest : NH_NEVER;
    if (q->tell != NH_NEVER || s->end == NH_NEVER || s->end <= t)
        return;
    double last = y_of(c)[p] - told, goal = last > 0 ? band : -band;
    if (fabs(last) >= band)
        q->tell = later(earlier(after(t, seconds(t, s->end) * ((goal - first) / (last - first))), s->end), soonest);
    if (q->slow && larger(fabs(first), fabs(last)) > LEFT)
        q->tell = earlier(q->tell, later(q->told_at + LATEST, t));
}

static nh_time aim_taps(nh_circuit *c, int k) {
    nh_time next = NH_NEVER;
    for (int i = first_tap(k); i < past_tap(k); i++) {
        tap_of(c)[i].due = NH_NEVER;
        aim_tap(c, k, i, cluster_of(c)[k].at);
        next = earlier(next, tap_of(c)[i].tell);
    }
    return next;
}

/* The step solved ahead is true from now on. */
static void accept(nh_circuit *c, int k, nh_time end) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double h = seconds(s->at, end);
    const double *was = reading_of(c) + s->row, *now = reading_of(c) + (s->row ? 0 : nh_design.meters);
    for (int m = d->meters; m < d->meters + d->summed; m++)
        ever_of(c)[m] += h * (m < d->meters + d->magnitudes ? size_of(s->order > 0 ? was[m] : now[m], now[m])
                                                            : (s->order > 0 ? (was[m] + now[m]) / 2 : now[m]));
    s->row = s->row ? 0 : nh_design.meters;
    double *x = x_of(c), *x1 = x1_of(c), *x2 = x2_of(c), *y = y_of(c);
    for (int i = first_tap(k); i < past_tap(k); i++)
        tap_of(c)[i].area += h * (x[nh_design.tap[i].at] + y[nh_design.tap[i].at]) / 2;
    for (int p = d->at; p < d->at + d->nodes + d->coils; p++) {
        x2[p] = x1[p];
        x1[p] = x[p];
        x[p] = y[p];
        if (p < d->at + d->nodes)
            note(c, p, end, x1[p], x[p], false);
    }
    memcpy(inner_of(c) + d->stores, inner_next_of(c) + d->stores, (size_t)d->store_count * sizeof(double));
    memcpy(took_of(c) + d->stores, took_next_of(c) + d->stores, (size_t)d->store_count * sizeof(double));
    int first = d->at + d->nodes + d->coils;
    for (int p = first; p < first + d->rails; p++) {
        x1[p] = ended_at_of(c)[p];
        ended_at_of(c)[p] = y[p];
    }
    memcpy(ended_of(c) + first, draw_of(c) + first, (size_t)d->rails * sizeof(nh_line));
    s->span1 = s->span;
    s->span = h;
    s->order = s->order < 2 ? s->order + 1 : 2;
    s->at = s->counted = end;
    s->end = NH_NEVER;
    s->moved = false;
    for (int i = first_tap(k); i < past_tap(k); i++) {
        tap_state *q = &tap_of(c)[i];
        q->taken = (nh_line){0, 0};
        q->since = end;
    }
}

/* Its next step has to be solved. Loads come first, so that a supply knows what they take. */
static void mark(nh_circuit *c, int k) {
    if (cluster_of(c)[k].stale)
        return;
    cluster_of(c)[k].stale = true;
    set_due(c, k, NH_NEVER);
    int *line = line_of(c), i = c->stale++;
    for (; i > 0 && line[i - 1] > k; i--)
        line[i] = line[i - 1];
    line[i] = k;
}

/* Tells the supplies of a cluster what it takes from now on: along the step ahead the mean of both its ends, unless
 * something has jumped before it. */
static void tell_draws(nh_circuit *c, int k, nh_time t, bool ahead) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    int first = d->at + d->nodes + d->coils;
    for (int p = first; p < first + d->rails; p++) {
        nh_line now = draw_of(c)[p], then = ended_of(c)[p];
        if (ahead)
            now.k = (now.k + then.k + (then.g - now.g) * x_of(c)[p]) / 2;
        lean_on(c, nh_design.tap_of[p], t, said_of(c)[p], now);
        said_of(c)[p] = now;
    }
}

/* Brings a cluster that goes in steps to t, in the middle of a step too. */
static void bring(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    if (t <= s->at)
        return;
    if (s->end != t || s->moved) {
        double *x = x_of(c), *y = y_of(c), share = s->end == NH_NEVER ? 0 : seconds(s->at, t) / seconds(s->at, s->end);
        for (int p = d->at; p < d->at + d->nodes + d->coils; p++)
            y[p] = s->end == NH_NEVER ? x[p] : x[p] + share * (y[p] - x[p]);
        /* After a rest the points before it are no part of the curve, and with another load it has a kink. */
        if (s->end == NH_NEVER || (s->moved && !s->gently))
            s->order = 0;
        if (!solve(c, k, t, s->order > 1 ? 2 : 1, true)) {
            no_solution(c, k);
            return;
        }
    }
    bool kink = s->moved && !s->gently;
    accept(c, k, t);
    if (kink)
        s->order = 0;
    tell_draws(c, k, t, false);
}

static void soon(nh_circuit *c, int k, nh_time t) {
    if (due_of(c)[k] > t + DELAY)
        set_due(c, k, t + DELAY);
}

/* Something in a cluster is about to change. `jumps`: at once, and not only what a load takes. */
static void touch(nh_circuit *c, int k, nh_time t, bool jumps) {
    cluster_state *s = &cluster_of(c)[k];
    if (s->quick) {
        for (int i = 0; i < KEPT; i++)
            kept_of(c)[SLOTS * k + i].there = false;
        soon(c, k, t);
        return;
    }
    bool rested = !s->stale && s->end == NH_NEVER;
    bring(c, k, t);
    s->order = 0;
    if (jumps || rested)
        s->step = FIRST;
    mark(c, k);
}

/* ----------------------------------------------------------------- events */

static void enqueue(nh_circuit *c, int class, int major, int minor, nh_event event) {
    queued *q = queue_of(c);
    uint64_t key = (uint64_t) class << 60 | (uint64_t)major << 30 | (uint64_t)minor;
    if (c->queued == QUEUE) {
        fail(c, "%d events of the circuit were never collected", c->queued - c->polled);
        return;
    }
    int i = c->queued++;
    for (; i > c->polled && q[i - 1].key > key; i--)
        q[i] = q[i - 1];
    q[i].key = key;
    q[i].event = event;
}
enum { GOES_OFF, COMES_ON, EDGE, MOVED };

static void change_element(nh_circuit *c, int element, nh_time t) {
    int k = nh_design.element[element].cluster;
    if (k < 0)
        return;
    refresh(c, element, t);
    find_corner(c, k, t);
}

static void set_pin(nh_circuit *c, int pin, nh_time t, nh_out out, nh_out pull) {
    pin_state *p = &pin_of(c)[pin];
    int k = nh_design.pin[pin].cluster;
    if (p->out == out && p->pull == pull)
        return;
    if (k >= 0 && cluster_of(c)[k].quick)
        soon(c, k, t);
    else if (k >= 0)
        touch(c, k, t, true);
    p->out = (uint8_t)out;
    p->pull = (uint8_t)pull;
}

/* A load on a supply over the voltage around the present one. */
static nh_line load_line(const nh_circuit *c, int i) {
    const load_state *q = &load_of(c)[i];
    int zone = -1;
    return nh_fade(q->asked, 1 / LOAD_VOLTS, tap_of(c)[nh_design.load[i].tap].told, &zone);
}
static void set_load(nh_circuit *c, int i, nh_time t, double amps) {
    const nh_load_def *d = &nh_design.load[i];
    load_state *q = &load_of(c)[i];
    if (d->tap >= 0) {
        count_load(c, i, t);
        nh_line was = q->line;
        q->asked = amps;
        q->line = load_line(c, i);
        lean_on(c, d->tap, t, was, q->line);
    } else {
        if (d->tie >= 0 && q->asked != amps)
            touch(c, nh_design.pin[d->pin].cluster, t, false);
        q->asked = amps;
    }
}

static void look_away(nh_circuit *c, int part) {
    int *eyed = eyed_of(c);
    for (int i = c->eyes - 1; i >= 0; i--) {
        const nh_pin_def *d = &nh_design.pin[eyed[i]];
        if (d->part != part)
            continue;
        pin_of(c)[eyed[i]].by = 0;
        cluster_of(c)[d->cluster].eyed--;
        eyed[i] = eyed[--c->eyes];
    }
}

/* When this pin has moved as far as somebody wants to hear of, or NH_NEVER. The voltages go in straight lines from x to
 * y. */
static nh_time strays_at(const nh_circuit *c, int pin) {
    const nh_pin_def *d = &nh_design.pin[pin];
    const pin_state *q = &pin_of(c)[pin];
    const cluster_state *s = &cluster_of(c)[d->cluster];
    int p = nh_design.net[d->net].at;
    double first = x_of(c)[p] - q->from;
    if (fabs(first) >= q->by)
        return s->at;
    if (s->quick || s->end == NH_NEVER)
        return NH_NEVER;
    double last = y_of(c)[p] - q->from, goal = last > 0 ? q->by : -q->by;
    return fabs(last) < q->by
               ? NH_NEVER
               : earlier(after(s->at, seconds(s->at, s->end) * ((goal - first) / (last - first))), s->end);
}

/* Tells the readers of the pins of a cluster what has moved until t, and finds the next time. */
static void watch_out(nh_circuit *c, int k, nh_time t) {
    cluster_state *s = &cluster_of(c)[k];
    s->strays = NH_NEVER;
    for (int i = 0; s->eyed > 0 && i < c->eyes; i++) {
        const nh_pin_def *d = &nh_design.pin[eyed_of(c)[i]];
        if (d->cluster != k)
            continue;
        nh_time at = strays_at(c, eyed_of(c)[i]);
        if (at > t) {
            s->strays = earlier(s->strays, at);
            continue;
        }
        int part = d->part;
        look_away(c, part);
        enqueue(c, MOVED, part, 0, (nh_event){NH_EV_MOVED, part, false});
        s->strays = NH_NEVER;
        i = -1;
    }
}

static void switch_off(nh_circuit *c, int part, nh_time t) {
    const nh_part_def *d = &nh_design.part[part];
    part_state *p = &part_of(c)[part];
    p->on = false;
    p->pause = p->pause == 0 || t - p->since >= LASTING ? PAUSE : earlier(2 * p->pause, LASTING);
    p->ready = t + p->pause;
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        set_pin(c, i, t, NH_Z, NH_Z);
        if (nh_design.pin[i].load >= 0)
            set_load(c, nh_design.pin[i].load, t, 0);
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
            touch(c, nh_design.element[element].cluster, t, true);
        param_of(c)[i].covered = false;
        change_element(c, element, t);
    }
    look_away(c, part);
    enqueue(c, GOES_OFF, part, 0, (nh_event){NH_EV_POWER, part, false});
}

static void switch_on(nh_circuit *c, int part, nh_time t) {
    const nh_part_def *d = &nh_design.part[part];
    part_of(c)[part].on = true;
    part_of(c)[part].since = t;
    enqueue(c, COMES_ON, part, 0, (nh_event){NH_EV_POWER, part, true});
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        int w = nh_design.pin[i].watch;
        if (w < 0)
            continue;
        const nh_watch_def *f = &nh_design.watch[w];
        /* It listens from now on, and not from where the step under way has begun. */
        if (!cluster_of(c)[f->cluster].quick)
            bring(c, f->cluster, t);
        double up, down;
        levels(c, w, x_of(c), t, &up, &down);
        watch_of(c)[w].high = value_at(c, f->cluster, f->at, t) >= up;
        watch_of(c)[w].cross = NH_NEVER;
        if (watch_of(c)[w].high)
            enqueue(c, COMES_ON, part, 1 + i - d->pins, (nh_event){NH_EV_EDGE, i, true});
        if (!cluster_of(c)[f->cluster].quick)
            mark(c, f->cluster);
    }
}

static void flip(nh_circuit *c, int w, nh_time t) {
    const nh_watch_def *d = &nh_design.watch[w];
    watch_state *q = &watch_of(c)[w];
    if (d->kind == NH_POWERED) {
        q->high = !part_of(c)[d->index].on;
        if (q->high)
            switch_on(c, d->index, t);
        else
            switch_off(c, d->index, t);
        return;
    }
    q->high = !q->high;
    if (d->kind == NH_ENABLE) {
        const nh_element_def *e = &nh_design.element[d->index];
        touch(c, e->cluster, t, true);
        regulator_of(c)[e->slot] = (regulator_state){q->high, t};
        change_element(c, d->index, t);
        return;
    }
    int net = nh_design.pin[d->index].net;
    enqueue(c, EDGE, d->index, 0, (nh_event){NH_EV_EDGE, d->index, q->high});
    if (nh_design.net[net].cell != w)
        return;
    net_state *n = &net_of(c)[net];
    *(q->high ? &n->rises : &n->falls) += 1;
    *(q->high ? &n->rises_ever : &n->falls_ever) += 1;
}

/* ------------------------------------------------------------------- steps */

static void copy_solution(nh_circuit *c, int k, int entry, bool back) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    int all = d->nodes + d->coils + d->rails;
    double *next = reading_of(c) + (cluster_of(c)[k].row ? 0 : nh_design.meters) + d->meters;
    size_t inside = (size_t)d->store_count * sizeof(double);
    struct {
        void *now, *kept;
        size_t size;
    } what[] = {
        {y_of(c) + d->at, kept_y_of(c) + SLOTS * d->at + entry * all, (size_t)all * sizeof(double)},
        {draw_of(c) + d->at, kept_draw_of(c) + SLOTS * d->at + entry * all, (size_t)all * sizeof(nh_line)},
        {next, kept_reading_of(c) + SLOTS * d->meters + entry * d->meter_count,
         (size_t)d->meter_count * sizeof(double)},
        {lag_of(c) + d->at, kept_lag_of(c) + SLOTS * d->at + entry * all, (size_t)d->nodes * sizeof(double)},
        {inner_next_of(c) + d->stores, kept_inner_of(c) + SLOTS * d->stores + entry * d->store_count, inside},
        {took_next_of(c) + d->stores, kept_took_of(c) + SLOTS * d->stores + entry * d->store_count, inside},
    };
    for (int i = 0; i < 6; i++)
        memcpy(back ? what[i].now : what[i].kept, back ? what[i].kept : what[i].now, what[i].size);
}

/* The solution of a quick cluster at t goes to `y`. */
static bool find_rest(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    const int *pins = nh_design.cluster_pins + d->pins;
    bool keeps = d->pin_count <= PACKED && s->corner == NH_NEVER;
    s->entry = -1;
    kept now = {.there = true}, *all = kept_of(c) + SLOTS * k;
    for (int i = 0; keeps && i < d->pin_count; i++)
        now.pins |= (uint64_t)(pin_of(c)[pins[i]].out | pin_of(c)[pins[i]].pull << 2) << (4 * i);
    for (int e = 0; keeps && e < KEPT; e++) {
        if (!all[e].there || all[e].pins != now.pins)
            continue;
        copy_solution(c, k, e, true);
        s->entry = e;
        for (int i = 0; i < d->pin_count; i++)
            pin_of(c)[pins[i]].guard = all[e].guards >> (4 * i) & 3;
        return true;
    }
    double *x = x_of(c), *y = y_of(c);
    for (int p = d->at; p < d->at + d->nodes; p++)
        y[p] = x[p];
    if (!solve(c, k, t, 0, false)) {
        /* From nothing the diodes find another way. */
        for (int p = d->at; p < d->at + d->nodes; p++)
            y[p] = 0;
        if (!solve(c, k, t, 0, false))
            return false;
    }
    for (int p = d->at; p < d->at + d->nodes; p++)
        lag_of(c)[p] = -1;
    if (keeps) {
        for (int i = 0; i < d->pin_count; i++)
            now.guards |= (uint64_t)pin_of(c)[pins[i]].guard << (4 * i);
        int e = s->next_kept;
        s->next_kept = (e + 1) % KEPT;
        s->entry = e;
        all[e] = now;
        copy_solution(c, k, e, false);
    }
    return true;
}

/* How long the nodes of a quick cluster take to where they come to rest, which stands in `y`; where they come from is
 * still in `x`. One step says it, for a single capacitance and a resistance exactly: (rest - y) / (rest - x) = 1 / (1 +
 * step / time). */
static void probe(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    const int *pins = nh_design.cluster_pins + d->pins;
    uint8_t guards[d->pin_count + 1];
    double lags[d->nodes];
    for (int i = 0; i < d->pin_count; i++)
        guards[i] = pin_of(c)[pins[i]].guard;
    copy_solution(c, k, KEPT, false);
    const double *rest = kept_y_of(c) + SLOTS * d->at + KEPT * (d->nodes + d->coils + d->rails);
    s->at = t;
    bool solved = solve(c, k, after(t, PROBE), 1, false);
    for (int i = 0; i < d->nodes; i++) {
        double way = rest[i] - x_of(c)[d->at + i], left = solved ? (rest[i] - y_of(c)[d->at + i]) / way : 0;
        lags[i] = fabs(way) < TOLD ? -1 : left > 0 && left < 1 ? PROBE * left / (1 - left) : 0;
    }
    copy_solution(c, k, KEPT, true);
    for (int i = 0; i < d->pin_count; i++)
        pin_of(c)[pins[i]].guard = guards[i];
    memcpy(lag_of(c) + d->at, lags, sizeof lags);
    if (s->entry >= 0)
        copy_solution(c, k, s->entry, false);
}

/* When the inputs of a quick cluster hear that it goes from x to y. A bus with a pull-up is slow enough for that to
 * count: who drives its clock waits until it is up. */
static void wait_for_edges(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int w = d->watches; w < d->watches + d->watch_count; w++) {
        const nh_watch_def *f = &nh_design.watch[w];
        watch_state *q = &watch_of(c)[w];
        double last = beyond(c, w, y_of(c), t), first = beyond(c, w, x_of(c), t);
        if (last < 0)
            q->cross = NH_NEVER;
        if (f->kind != NH_CELL || last < 0 || first >= 0)
            continue;
        if (lag_of(c)[f->at] < 0)
            probe(c, k, t);
        double wait = larger(lag_of(c)[f->at], 0) * nh_log((last - first) / larger(last, 1e-9));
        q->cross = earlier(q->cross, after(t, wait));
    }
}

static void settle(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double *x = x_of(c), *y = y_of(c);
    count(c, k, t);
    if (!find_rest(c, k, t)) {
        no_solution(c, k);
        return;
    }
    wait_for_edges(c, k, t);
    s->row = s->row ? 0 : nh_design.meters;
    s->at = t;
    size_t inside = (size_t)d->store_count * sizeof(double);
    memcpy(inner_of(c) + d->stores, inner_next_of(c) + d->stores, inside);
    memcpy(took_of(c) + d->stores, took_next_of(c) + d->stores, inside);
    for (int p = d->at; p < d->at + d->nodes; p++) {
        double before = x[p];
        x[p] = y[p];
        if (before != y[p])
            note(c, p, t, before, y[p], true);
    }
    set_due(c, k, NH_NEVER);
    if (s->corner != NH_NEVER) {
        if (s->corner <= t)
            find_corner(c, k, t);
        if (s->corner != NH_NEVER)
            set_due(c, k, earlier(t + LATEST, s->corner));
    }
    tell_draws(c, k, t, false);
    for (int w = d->watches; w < d->watches + d->watch_count; w++) {
        const nh_watch_def *f = &nh_design.watch[w];
        if (beyond(c, w, x, t) < 0)
            continue;
        if (f->kind == NH_POWERED && !part_of(c)[f->index].on && part_of(c)[f->index].ready > t)
            set_due(c, k, earlier(due_of(c)[k], part_of(c)[f->index].ready));
        else if (watch_of(c)[w].cross != NH_NEVER && watch_of(c)[w].cross > t + AT_ONCE)
            set_due(c, k, earlier(due_of(c)[k], watch_of(c)[w].cross));
        else {
            watch_of(c)[w].cross = NH_NEVER;
            flip(c, w, t);
        }
    }
    if (s->eyed > 0)
        watch_out(c, k, t);
}

/* The largest error of the step to `end` as a share of what is tolerated. Of the curves through the last three points,
 * the last two and the last one the best counts: after a jump all but the last are wrong, on a slope that one is. */
static double error_of(const nh_circuit *c, int k, double h, double *moves) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    const double *x = x_of(c), *x1 = x1_of(c), *x2 = x2_of(c), *y = y_of(c);
    /* Finer where a pin tells smaller voltages apart than most. */
    double finer = d->still / NH_STILL;
    bool fine = s->eyed > 0 || d->watch_count > 0;
    double volts = (s->measured ? OFF_READ : fine ? OFF_FINE : OFF_VOLTS) * (s->measured || fine ? finer : 1);
    double share = (s->measured ? OFF_READ_SHARE
                    : fine      ? OFF_FINE_SHARE
                                : OFF_SHARE) *
                   (s->measured || fine ? finer : 1);
    double worst = 0, h1 = s->span, h2 = s->span1;
    *moves = 0;
    for (int p = d->at; p < d->at + d->nodes + d->coils; p++) {
        double ohms = p < d->at + d->nodes ? 1 : coil_ohms(c, p), move = fabs(y[p] - x[p]), off = move / 4;
        if (s->order > 0) {
            double line = x[p] + h / h1 * (x[p] - x1[p]);
            off = smaller(off, fabs(y[p] - line) * h / (h + h1));
        }
        if (s->order > 1) {
            double w1 = -h * (h + h1 + h2) / (h1 * h2), w2 = h * (h + h1) / ((h1 + h2) * h2);
            double curve = x[p] + w1 * (x1[p] - x[p]) + w2 * (x2[p] - x[p]);
            double a = h * (h + h1) / (2 * h + h1);
            off = smaller(off, fabs(y[p] - curve) * a / (a + h + h1 + h2));
        }
        worst = larger(worst, ohms * off / (volts + share * ohms * fabs(y[p])));
        *moves = larger(*moves, ohms * move);
    }
    return worst;
}

/* Moves what no capacitor holds to where it belongs at once: a comparator must not see one divider before the jump of
 * their supply and the other after it. */
static void follow_jump(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double *x = x_of(c), *y = y_of(c);
    s->jumped = false;
    bool held = true;
    for (int p = d->at; p < d->at + d->nodes; p++)
        held &= farads_of(c)[p] > QUICK_FARADS;
    for (int p = d->at; p < d->at + d->nodes + d->coils; p++)
        y[p] = x[p];
    if (held || !solve(c, k, after(s->at, FIRST), 1, false))
        return;
    for (int p = d->at; p < d->at + d->nodes; p++)
        if (farads_of(c)[p] <= QUICK_FARADS)
            x[p] = y[p];
}

/* Solves the next step of a cluster ahead, and finds out what happens on its way. */
static void go_ahead(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double *x = x_of(c), *y = y_of(c), moves = 0, least = FIRST;
    int first = d->at + d->nodes + d->coils;
    if (s->corner <= s->at)
        find_corner(c, k, s->at);
    if (s->jumped)
        follow_jump(c, k);
    for (;;) {
        double h = larger(smaller(s->step, LONGEST), least);
        nh_time end = after(s->at, h);
        if (s->corner < end || (s->corner != NH_NEVER && s->corner - end < (end - s->at) / 8))
            end = s->corner;
        h = seconds(s->at, end);
        for (int p = d->at; p < first; p++)
            y[p] = x[p] + (s->order > 0 && h < 2 * s->span ? h / s->span * (x[p] - x1_of(c)[p]) : 0);
        bool solved = solve(c, k, end, s->order > 1 ? 2 : 1, false);
        if (!solved) {
            for (int p = d->at; p < first; p++)
                y[p] = x[p];
            solved = solve(c, k, end, 1, false);
        }
        double off = !solved ? 1e30 : error_of(c, k, h, &moves);
        /* What is over within FIRST is over before anybody looks. */
        if (solved && h <= FIRST * 1.2)
            off = smaller(off, 0.5);
        if (off <= 1) {
            s->end = end;
            s->step = h * (off < 0.07 ? 2.4 : off < 0.3 ? 1.4 : 1);
            break;
        }
        s->step = h * (off > 100 ? 0.1 : 0.4);
        if (!solved)
            least = 0;
        if (s->step < SHORTEST) {
            no_solution(c, k);
            return;
        }
    }
    s->stale = false;
    s->moved = false;
    if (!s->lasting && s->corner == NH_NEVER && moves < NH_STILL && seconds(s->at, s->end) >= RESTFUL)
        s->end = NH_NEVER;
    for (int i = first_tap(k); i < past_tap(k); i++)
        tap_of(c)[i].assumed = tap_of(c)[i].line;
    s->strays = NH_NEVER;
    for (int i = 0; s->eyed > 0 && i < c->eyes; i++)
        if (nh_design.pin[eyed_of(c)[i]].cluster == k)
            s->strays = earlier(s->strays, strays_at(c, eyed_of(c)[i]));
    set_due(c, k, earlier(earlier(aim(c, k), aim_taps(c, k)), earlier(s->end, s->strays)));
    tell_draws(c, k, s->at, s->order > 0);
}

static void plan(nh_circuit *c) {
    while (c->stale > 0 && !c->failed)
        go_ahead(c, line_of(c)[--c->stale]);
}

/* `measured`: this copy of it is looked at now, or -1. */
static void tell_tap(nh_circuit *c, int i, nh_time t, int measured) {
    const nh_tap_def *d = &nh_design.tap[i];
    tap_state *q = &tap_of(c)[i];
    double v = value_at(c, d->cluster, d->at, t);
    /* At the edge of the band rounding decides. */
    bool all = !q->slow || fabs(v - q->told) >= 0.999 * band_of(q->told);
    double since = seconds(q->told_at, t), here = seconds(cluster_of(c)[d->cluster].at, t);
    double part = here * (x_of(c)[d->at] + v) / 2, mean = since > 0 ? (q->area + part) / since : v, was = q->close;
    /* A filter need not begin its curve anew for what a supply drifts: with steps of the first order each time, one of
     * 22 ms was 6 mV wrong. */
    bool gently = fabs(v - was) < band_of(was) && fabs(mean - was) < band_of(was);
    q->close = v;
    q->told_at = t;
    q->area = -part;
    for (int j = d->loads; all && j < d->loads + d->load_count; j++)
        count_load(c, nh_design.tap_loads[j], t);
    if (all) {
        meter_tap(c, i, t);
        q->told = v;
    }
    for (int j = d->copies; j < d->copies + d->copy_count; j++) {
        int p = nh_design.tap_copies[j], k = nh_design.cluster_of[p];
        if (!all && p != measured && cluster_of(c)[k].quick)
            continue;
        if (!cluster_of(c)[k].quick) {
            /* It has not jumped there. The mean until now is what adds up in a filter, also of a time that has been
             * computed without. */
            double left = seconds(cluster_of(c)[k].at, t);
            x_of(c)[p] = was + (mean - was) * (left > 0 ? smaller(since / left, 2) : 1);
            cluster_of(c)[k].gently = gently && (!cluster_of(c)[k].moved || cluster_of(c)[k].gently);
            cluster_of(c)[k].moved = cluster_of(c)[k].jumped = true;
        }
        if (cluster_of(c)[k].gently && !cluster_of(c)[k].quick && cluster_of(c)[k].end != NH_NEVER) {
            bring(c, k, t);
            mark(c, k);
        } else {
            touch(c, k, t, false);
        }
        x_of(c)[p] = v;
    }
    for (int j = d->loads; all && j < d->loads + d->load_count; j++) {
        int load = nh_design.tap_loads[j];
        nh_line was = load_of(c)[load].line;
        load_of(c)[load].line = load_line(c, load);
        lean_on(c, i, t, was, load_of(c)[load].line);
    }
}

/* A step need not end where an input turns or where somebody hears of a supply: only what changes the cluster itself
 * marks it, and what a supply owes its loads. */
static void happen(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    bool owes = false;
    for (int i = first_tap(k); i < past_tap(k); i++) {
        tap_state *q = &tap_of(c)[i];
        owes |= q->due <= t;
        if (q->tell > t)
            continue;
        tell_tap(c, i, t, -1);
        aim_tap(c, k, i, t);
    }
    for (int w = d->watches; w < d->watches + d->watch_count; w++) {
        if (watch_of(c)[w].cross > t)
            continue;
        watch_of(c)[w].cross = NH_NEVER;
        flip(c, w, t);
    }
    if (s->strays <= t)
        watch_out(c, k, t);
    if (s->stale)
        return;
    if (s->end <= t || owes) {
        bool rested = s->end == NH_NEVER;
        bring(c, k, t);
        s->step = rested ? larger(FIRST, smaller(s->step, RESTFUL)) : s->step;
        mark(c, k);
        return;
    }
    set_due(c, k, next_of(c, k));
}

static void run(nh_circuit *c, nh_time t) {
    const nh_time *due = due_of(c);
    for (int k = 0; k < nh_design.clusters && !c->failed; k++) {
        if (due[k] > t)
            continue;
        if (cluster_of(c)[k].quick)
            settle(c, k, t);
        else
            happen(c, k, t);
    }
}

/* Whatever comes before t happens first. */
static void catch_up(nh_circuit *c, nh_time t) {
    while (!c->failed) {
        plan(c);
        if (!c->known)
            look_for_first(c);
        if (c->first >= t || c->failed)
            break;
        run(c, c->first);
    }
    c->now = t;
}

nh_time nh_circuit_next(nh_circuit *c) {
    if (c->polled < c->queued)
        return c->now;
    plan(c);
    if (!c->known)
        look_for_first(c);
    return c->failed ? NH_NEVER : later(c->first, c->now);
}

void nh_circuit_advance(nh_circuit *c, nh_time t) {
    if (c->polled == c->queued)
        c->polled = c->queued = 0;
    catch_up(c, t);
    run(c, t);
}

bool nh_circuit_event(nh_circuit *c, nh_event *e) {
    if (c->polled == c->queued)
        return false;
    *e = queue_of(c)[c->polled++].event;
    return true;
}

void nh_circuit_start(nh_circuit *c, nh_fidelity f, const double *param, double ambient_c) {
    (void)f;
    memset(c, 0, nh_circuit_size());
    uint32_t at = (uint32_t)aligned(sizeof(nh_circuit));
#define X(type, name, count)                                                                                           \
    c->offset.name = at;                                                                                               \
    at += (uint32_t)aligned(sizeof(type) * (size_t)(count));
    ARRAYS(X)
#undef X
    c->ambient.from = c->ambient.to = ambient_c;
    c->known = false;
    nh_circuit_within(c, 0, 0, NULL);
    for (int i = 0; i < nh_design.params; i++)
        param_of(c)[i].given.from = param_of(c)[i].given.to = param[i];
    for (int p = 0; p < nh_design.positions; p++)
        leak_of(c)[p] = STRAY_SIEMENS;
    for (int i = 0; i < nh_design.pins; i++) {
        const nh_pin_def *d = &nh_design.pin[i];
        if (d->at == 0)
            continue;
        farads_of(c)[d->at] += d->farads;
        leak_of(c)[d->at] += d->leak;
    }
    for (int p = 1; p < nh_design.positions; p++)
        if (nh_design.net_of[p] >= 0)
            farads_of(c)[p] = at_least(farads_of(c)[p], LEAST_FARADS);
    for (int i = 0; i < nh_design.elements; i++)
        refresh(c, i, 0);
    for (int i = 0; i < nh_design.watches; i++)
        watch_of(c)[i].cross = NH_NEVER;
    for (int k = 0; k < nh_design.clusters; k++) {
        const nh_cluster_def *d = &nh_design.cluster[k];
        cluster_state *s = &cluster_of(c)[k];
        double farads = 0;
        for (int p = d->at; p < d->at + d->nodes; p++)
            farads += farads_of(c)[p];
        for (int i = d->elements; i < d->elements + d->element_count; i++) {
            const nh_element_def *e = &nh_design.element[i];
            s->lasting |= e->kind == NH_BATTERY;
            if (e->kind == NH_CAPACITOR)
                farads += ((const nh_store *)(card_of(c) + e->card))->farads;
        }
        s->quick = d->taps == 0 && d->coils == 0 && farads <= QUICK_FARADS;
        s->end = due_of(c)[k] = NH_NEVER;
        s->step = FIRST;
        find_corner(c, k, 0);
        if (d->nodes == 0)
            continue;
        if (s->quick)
            due_of(c)[k] = DELAY;
        else
            mark(c, k);
    }
    for (int i = 0; i < nh_design.taps; i++) {
        const nh_tap_def *d = &nh_design.tap[i];
        tap_state *q = &tap_of(c)[i];
        q->due = q->tell = NH_NEVER;
        q->farads = farads_of(c)[d->at];
        for (int j = d->copies; j < d->copies + d->copy_count; j++)
            q->slow |= !cluster_of(c)[nh_design.cluster_of[nh_design.tap_copies[j]]].quick;
        for (int j = d->stores; j < d->stores + d->store_count; j++) {
            const nh_element_def *e = &nh_design.element[nh_design.tap_stores[j]];
            q->farads += ((const nh_store *)(card_of(c) + e->card))->farads;
        }
    }
    /* What a converter will look at, and the supplies of that, are followed closely from the start: a filter
     * remembers what went before the first look. */
    for (int i = 0; i < nh_design.pins; i++) {
        const nh_pin_def *d = &nh_design.pin[i];
        if (!d->lenient || d->cluster < 0)
            continue;
        cluster_of(c)[d->cluster].measured = true;
        const nh_cluster_def *q = &nh_design.cluster[d->cluster];
        for (int j = q->at + q->nodes + q->coils; j < q->at + q->nodes + q->coils + q->rails; j++)
            cluster_of(c)[nh_design.tap[nh_design.tap_of[j]].cluster].measured = true;
    }
    /* So is what lives on such a supply with capacitors of its own: a wrong voltage there is a charge that the supply
     * misses. */
    for (int k = 0; k < nh_design.clusters; k++) {
        const nh_cluster_def *q = &nh_design.cluster[k];
        for (int j = q->at + q->nodes + q->coils; j < q->at + q->nodes + q->coils + q->rails; j++)
            cluster_of(c)[k].leans |= cluster_of(c)[nh_design.tap[nh_design.tap_of[j]].cluster].measured;
    }
    for (int k = 0; k < nh_design.clusters; k++)
        cluster_of(c)[k].measured |= cluster_of(c)[k].leans;
    for (int i = 0; i < nh_design.parts; i++)
        if (nh_design.part[i].watch < 0)
            switch_on(c, i, 0);
}

/* ----------------------------------------------------------------- changes */

static bool is_number(double x) {
    return x - x == 0;
}

/* Whether a pin can be told something now. */
static bool listens(nh_circuit *c, nh_time t, int pin) {
    if (pin < 0 || pin >= nh_design.pins || !part_of(c)[nh_design.pin[pin].part].on)
        return false;
    catch_up(c, t);
    return !c->failed;
}
void nh_circuit_drive(nh_circuit *c, nh_time t, int pin, nh_out out) {
    if (!listens(c, t, pin))
        return;
    if (nh_design.pin[pin].drive == 0 && out != NH_Z)
        fail(c, "%s is driven but has no output stage", nh_design.pin[pin].name);
    else
        set_pin(c, pin, t, out, (nh_out)pin_of(c)[pin].pull);
}
void nh_circuit_pull(nh_circuit *c, nh_time t, int pin, nh_out pull) {
    if (!listens(c, t, pin))
        return;
    if (nh_design.pin[pin].pull == 0 && pull != NH_Z)
        fail(c, "%s is pulled but is no digital pin", nh_design.pin[pin].name);
    else
        set_pin(c, pin, t, (nh_out)pin_of(c)[pin].out, pull);
}
void nh_circuit_load(nh_circuit *c, nh_time t, int pin, double amps) {
    if (!listens(c, t, pin))
        return;
    if (nh_design.pin[pin].load < 0 || !is_number(amps))
        fail(c, "%s cannot draw %g A", nh_design.pin[pin].name, amps);
    else if (load_of(c)[nh_design.pin[pin].load].asked != amps)
        set_load(c, nh_design.pin[pin].load, t, amps);
}

/* The level at which a regulator turns goes by its parameters too. */
static void look_again(nh_circuit *c, int element) {
    for (int i = 0; nh_design.element[element].kind == NH_LDO && i < nh_design.watches; i++) {
        const nh_watch_def *d = &nh_design.watch[i];
        if (d->kind == NH_ENABLE && d->index == element && d->cluster >= 0)
            touch(c, d->cluster, c->now, false);
    }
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
    const ramp *now = param_ramp(c, param);
    bool hidden = q->covered && !tuned, same = now->end <= t && now->to == value;
    ramp next = {hidden ? ramp_at(&q->given, t) : ramp_at(now, t), value, t, end > t ? end : t};
    if (!hidden && !same && e->cluster >= 0)
        touch(c, e->cluster, t, e->kind != NH_LOAD || end > t);
    *(tuned ? &q->tuned : &q->given) = next;
    q->covered |= tuned;
    if (hidden || same)
        return;
    change_element(c, element, t);
    look_again(c, element);
}

void nh_circuit_lean(nh_circuit *c, nh_time t, int param, double by) {
    if (param < 0 || param >= nh_design.params || !is_number(by)) {
        fail(c, "element parameter %d of %d cannot be moved by %g", param, nh_design.params, by);
        return;
    }
    param_state *q = &param_of(c)[param];
    if (by != 0) {
        nh_circuit_param(c, t, param, ramp_at(&q->given, t) + by, t, true);
        return;
    }
    catch_up(c, t);
    if (!q->covered || c->failed)
        return;
    int element = nh_design.param_element[param];
    if (nh_design.element[element].cluster >= 0)
        touch(c, nh_design.element[element].cluster, t, true);
    q->covered = false;
    change_element(c, element, t);
    look_again(c, element);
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
            touch(c, nh_design.element[i].cluster, t, false);
    c->ambient = (ramp){ramp_at(&c->ambient, t), celsius, t, end > t ? end : t};
    for (int i = 0; i < nh_design.elements; i++)
        if (is_warm(c, &nh_design.element[i], t))
            change_element(c, i, t);
}

void nh_circuit_inject(nh_circuit *c, nh_time t, int net, const nh_injection *what) {
    (void)t, (void)net, (void)what;
    fail(c, "nothing can be injected into the small form of a board: attacks are played on the whole one");
}

/* --------------------------------------------------------------- questions */

bool nh_circuit_level(const nh_circuit *c, int pin) {
    return pin >= 0 && pin < nh_design.pins && nh_design.pin[pin].watch >= 0 &&
           watch_of(c)[nh_design.pin[pin].watch].high;
}
double nh_circuit_volts(const nh_circuit *c, nh_time t, int net) {
    if (net < 0 || net >= nh_design.nets || nh_design.net[net].cluster < 0)
        return 0;
    return value_at(c, nh_design.net[net].cluster, nh_design.net[net].at, t);
}
/* Solves a cluster up to t, so that what is read there is no point on a line between two others. */
static void look(nh_circuit *c, int k, int p, nh_time t) {
    cluster_state *s = &cluster_of(c)[k];
    if (s->quick || s->stale || t <= s->at || (s->end == NH_NEVER && !s->moved))
        return;
    /* Comparators look every few microseconds. Most of the time the line is as good as the curve through its ends and
     * the point before: between them they are apart by no more than this. */
    double way = y_of(c)[p] - x_of(c)[p], h = s->end == NH_NEVER ? 0 : seconds(s->at, s->end), apart = fabs(way);
    if (s->order > 0) {
        double bend = fabs(way - h / s->span * (x_of(c)[p] - x1_of(c)[p]));
        apart = smaller(apart, bend * h / (4 * (h + s->span)));
        /* Until t it has not turned away further from where it was going. */
        apart = smaller(apart, bend * seconds(s->at, t) / h);
    }
    if (!s->moved && apart < LEFT)
        return;
    bring(c, k, t);
    mark(c, k);
}

/* A converter looks at this supply, or at what gets it from the copy at p. */
static void measure(nh_circuit *c, int i, int p, nh_time t) {
    tap_state *q = &tap_of(c)[i];
    int k = nh_design.tap[i].cluster;
    look(c, k, nh_design.tap[i].at, t);
    double v = value_at(c, k, nh_design.tap[i].at, t);
    /* Models look at their pins before there is a supply, and some never again. */
    if (fabs(v) < DEAD_VOLTS || c->failed)
        return;
    /* A filter may have heard of it, and a divider beside it not. */
    if (fabs(v - q->close) < LEFT && fabs(v - x_of(c)[p]) < LEFT)
        return;
    tell_tap(c, i, t, p);
    if (cluster_of(c)[k].stale)
        return;
    aim_tap(c, k, i, t);
    set_due(c, k, next_of(c, k));
}

/* Whether other pins of its part live on this one. */
static bool is_own_supply(int pin) {
    const nh_pin_def *d = &nh_design.pin[pin];
    const nh_part_def *part = &nh_design.part[d->part];
    for (int i = part->pins; i < part->pins + part->pin_count; i++)
        if (i != pin && nh_design.pin[i].high == nh_design.net[d->net].at)
            return true;
    return false;
}

double nh_circuit_read(nh_circuit *c, nh_time t, int pin) {
    if (pin < 0 || pin >= nh_design.pins)
        return 0;
    const nh_pin_def *d = &nh_design.pin[pin];
    if (d->cluster >= 0) {
        catch_up(c, t);
        const nh_cluster_def *q = &nh_design.cluster[d->cluster];
        /* Mostly a chip asks for its own supply to know what it takes, and does not mind a millivolt. A converter does:
         * it has read its input at the same moment. */
        bool own = is_own_supply(pin);
        if (!own) {
            c->reads = d->part;
            c->reads_at = t;
        }
        if (!own || (c->reads == d->part && c->reads_at == t))
            look(c, d->cluster, nh_design.net[d->net].at, t);
        for (int i = q->at + q->nodes + q->coils; i < q->at + q->nodes + q->coils + q->rails; i++)
            if (draw_of(c)[i].g > LEAST_WAY_THERE)
                measure(c, nh_design.tap_of[i], i, t);
        if (cluster_of(c)[d->cluster].quick && due_of(c)[d->cluster] <= t + DELAY)
            settle(c, d->cluster, t);
        plan(c);
    }
    return nh_circuit_volts(c, t, d->net);
}

/* V by which what is read there may be off, as long as nobody looks: the step, and the supply that has not been told.
 */
static double doubt_of(const nh_circuit *c, int k, double v) {
    const cluster_state *s = &cluster_of(c)[k];
    return (s->quick ? 0 : OFF_FINE + OFF_FINE_SHARE * fabs(v)) + 2 * band_of(v);
}

bool nh_circuit_eye(nh_circuit *c, nh_time t, int pin, double volts) {
    const nh_pin_def *d = &nh_design.pin[pin];
    if (d->cluster < 0)
        return true;
    double v = nh_circuit_read(c, t, pin);
    if (!(volts >= 2 * doubt_of(c, d->cluster, v)) || c->failed)
        return false;
    pin_state *q = &pin_of(c)[pin];
    cluster_state *s = &cluster_of(c)[d->cluster];
    if (q->by == 0) {
        eyed_of(c)[c->eyes++] = pin;
        s->eyed++;
    }
    q->from = v;
    q->by = volts;
    if (!s->quick && !s->stale) {
        s->strays = NH_NEVER;
        for (int i = 0; i < c->eyes; i++)
            if (nh_design.pin[eyed_of(c)[i]].cluster == d->cluster)
                s->strays = earlier(s->strays, strays_at(c, eyed_of(c)[i]));
        set_due(c, d->cluster, next_of(c, d->cluster));
    }
    return true;
}
double nh_circuit_ambient_now(const nh_circuit *c, nh_time t) {
    return ramp_at(&c->ambient, t);
}
double nh_circuit_param_now(const nh_circuit *c, nh_time t, int param) {
    return param < 0 || param >= nh_design.params ? 0 : param_at(c, param, t);
}
double nh_circuit_charge(const nh_circuit *c, nh_time t, int param) {
    const nh_element_def *e =
        param < 0 || param >= nh_design.params ? NULL : &nh_design.element[nh_design.param_element[param]];
    if (!e || e->kind != NH_BATTERY || e->cluster < 0)
        return 0;
    return param_at(c, e->param + 10, t) - value_at(c, e->cluster, e->coil + 1, t) / param_at(c, e->param + 9, t);
}
double nh_circuit_amps(const nh_circuit *c, nh_time t, int param) {
    if (param < 0 || param >= nh_design.params)
        return 0;
    int element = nh_design.param_element[param];
    const nh_element_def *e = &nh_design.element[element];
    if (e->cluster < 0)
        return 0;
    double v[TERMINALS] = {0};
    for (int i = 0; i < TERMINALS; i++)
        v[i] = e->at[i] ? value_at(c, e->cluster, e->at[i], t) : 0;
    const double *card = card_of(c) + e->card;
    double coil = e->coil < 0 ? 0 : value_at(c, e->cluster, e->coil, t);
    switch ((nh_element_kind)e->kind) {
    case NH_INDUCTOR:
        return coil;
    case NH_BATTERY: {
        const nh_cell *b = (const nh_cell *)card;
        double used = value_at(c, e->cluster, e->coil + 1, t);
        nh_line held = nh_hold(b, used);
        double amps = (v[0] - v[1] - held.k + held.g * used + coil) / b->ohms;
        return b->both ? amps : smaller(amps, 0);
    }
    case NH_OPAMP:
    case NH_SENSE: {
        const nh_amp *a = (const nh_amp *)card;
        double amps = (coil - v[2] + v[e->kind == NH_SENSE ? 5 : 4]) * a->per_ohm;
        return smaller(larger(amps, -a->amps), a->amps);
    }
    default:
        return nh_flow((nh_element_kind)e->kind, card, v);
    }
}

/* What one meter has added up to until t. */
static double sum_of(const nh_circuit *c, int m, nh_time t) {
    double sum = ever_of(c)[m];
    int k = nh_design.meter[m].cluster;
    if (k < 0) {
        for (int i = 0; i < nh_design.loads; i++) {
            const nh_load_def *d = &nh_design.load[i];
            const load_state *q = &load_of(c)[i];
            if (d->tap < 0 || (d->amps != m && d->heat != m))
                continue;
            double v = tap_of(c)[d->tap].told, amps = q->line.g * v + q->line.k;
            sum += (d->amps == m ? amps : amps * v) * seconds(q->counted, t);
        }
        return sum;
    }
    const cluster_state *s = &cluster_of(c)[k];
    double dt = seconds(s->counted, t), now = reading_of(c)[s->row + m];
    if (s->end == NH_NEVER || s->stale)
        return sum + now * dt;
    double then = reading_of(c)[(s->row ? 0 : nh_design.meters) + m];
    return sum + dt * (s->order > 0 ? now + (then - now) * dt / seconds(s->at, s->end) / 2 : then);
}
static double total(const nh_circuit *c, int gauge, nh_time t, bool ever) {
    const nh_gauge_def *d = &nh_design.gauge[gauge];
    double sum = 0;
    for (int i = d->meters; i < d->meters + d->meter_count; i++)
        sum += sum_of(c, nh_design.gauge_meters[i], t) - (ever ? 0 : before_of(c)[nh_design.gauge_meters[i]]);
    return sum;
}
double nh_circuit_coulombs(const nh_circuit *c, nh_time t, int part) {
    return part < 0 || part >= nh_design.parts ? 0 : total(c, 2 * part, t, true);
}
double nh_circuit_joules(const nh_circuit *c, nh_time t, int part) {
    return part < 0 || part >= nh_design.parts ? 0 : total(c, 2 * part + 1, t, false);
}
void nh_circuit_count(const nh_circuit *c, int net, double *rises, double *falls) {
    bool known = net >= 0 && net < nh_design.nets;
    *rises = known ? net_of(c)[net].rises_ever : 0;
    *falls = known ? net_of(c)[net].falls_ever : 0;
}

void nh_circuit_reset_stats(nh_circuit *c, nh_time t) {
    catch_up(c, t);
    c->began = t;
    for (int m = 0; m < nh_design.meters; m++)
        before_of(c)[m] = nh_design.meter[m].kind <= NH_IDLE ? sum_of(c, m, t) : 0;
    for (int i = 0; i < nh_design.nets; i++) {
        net_state *n = &net_of(c)[i];
        n->min = n->max = nh_circuit_volts(c, t, i);
        n->integral = n->rises = n->falls = 0;
        n->counted = t;
    }
    for (int i = 0; i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        q->opened = q->metered = t;
        q->coulombs = q->most = 0;
    }
}

bool nh_circuit_within(nh_circuit *c, nh_time t, int count, const nh_within *range) {
    c->left.there = false;
    for (int i = 0; i < nh_design.nets; i++)
        range_of(c)[i] = (nh_within){i, -NH_ABSURD, NH_ABSURD, NH_ABSURD};
    for (int i = 0; i < count; i++) {
        range_of(c)[range[i].net] = range[i];
        double v = nh_circuit_volts(c, t, range[i].net);
        if (v < range[i].low || v > range[i].high)
            leave(c, range[i].net, t, false, v);
    }
    return true;
}

nh_left nh_circuit_left(const nh_circuit *c) {
    return c->left;
}

double nh_circuit_taken(const nh_circuit *c, int net) {
    for (int i = 0; i < nh_design.taps; i++)
        if (nh_design.net_of[nh_design.tap[i].at] == net)
            return tap_of(c)[i].most;
    return NAN;
}
void nh_circuit_stats(const nh_circuit *c, nh_time t, nh_net_stats *nets, nh_pin_stats *pins, nh_part_stats *parts,
                      nh_supply_stats *supply) {
    for (int i = 0; nets && i < nh_design.nets; i++) {
        const net_state *n = &net_of(c)[i];
        double v = nh_circuit_volts(c, t, i);
        nets[i] = (nh_net_stats){.min = smaller(n->min, v),
                                 .max = larger(n->max, v),
                                 .volt_seconds = n->integral + v * seconds(n->counted, t),
                                 .last = v,
                                 .held_min = smaller(n->min, v),
                                 .held_max = larger(n->max, v),
                                 .settled_at = NAN,
                                 .lowest_high = NAN,
                                 .highest_low = NAN,
                                 .rises = n->rises,
                                 .falls = n->falls};
    }
    for (int i = 0; pins && i < nh_design.pins; i++) {
        double v = nh_design.pin[i].net < 0 ? 0 : nh_circuit_volts(c, t, nh_design.pin[i].net);
        pins[i] = (nh_pin_stats){.min = v, .max = v, .over_supply = -ALWAYS, .apart_from = -1};
    }
    for (int i = 0; parts && i < nh_design.parts; i++)
        parts[i] = (nh_part_stats){.coulombs = total(c, 2 * i, t, false), .joules = total(c, 2 * i + 1, t, false)};
    if (!supply)
        return;
    *supply = (nh_supply_stats){.coulombs = total(c, 2 * nh_design.parts, t, false), .peak_at = c->began};
    for (int m = 0; m < nh_design.meters; m++)
        supply->joules += nh_design.meter[m].kind == NH_POWER ? sum_of(c, m, t) - before_of(c)[m] : 0;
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
    double v = nh_circuit_volts(c, t, net);
    *w = (window_state){true, net, v, v};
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
    (void)t;
    if (net >= 0 && net < nh_design.nets)
        net_of(c)[net].traced = on;
}
void nh_circuit_rest(const nh_circuit *c, nh_time t, int net, void (*point)(void *to, nh_time t, double volts),
                     void *to) {
    point(to, t, nh_circuit_volts(c, t, net));
}

/* A solve is some two hundred instructions, and as many go into what stands around it. */
uint64_t nh_circuit_work(const nh_circuit *c) {
    return 4 * c->solves;
}
uint64_t nh_circuit_solves(const nh_circuit *c) {
    return c->solves;
}
const char *nh_circuit_error(const nh_circuit *c) {
    return c->failed ? c->error : NULL;
}

/* ------------------------------------- what a board without bridges and motors has not */

void nh_circuit_turn(nh_circuit *c, nh_time t, int param, double angle, double speed, double acceleration) {
    (void)c, (void)t, (void)param, (void)angle, (void)speed, (void)acceleration;
}
double nh_circuit_torque(const nh_circuit *c, nh_time t, int param) {
    return (void)c, (void)t, (void)param, 0;
}
double nh_circuit_impulse(nh_circuit *c, nh_time t, int param) {
    return (void)c, (void)t, (void)param, 0;
}
bool nh_circuit_half(nh_circuit *c, nh_time t, int high, int low, const nh_half *how) {
    return (void)c, (void)t, (void)high, (void)low, (void)how, false;
}
bool nh_circuit_half_now(const nh_circuit *c, nh_time t, int high, nh_half_now *now) {
    return (void)c, (void)t, (void)high, (void)now, false;
}
void nh_circuit_every_pulse(nh_circuit *c, nh_time t) {
    (void)c, (void)t;
}
