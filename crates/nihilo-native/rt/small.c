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
/* So much for each so many supplies that it touches: a line with many boards on it is held at its ends by as much as
 * one with two, and is as quick. */
#define QUICK_RAILS 8.0
/* s, and with a capacitor that takes longer than this through the resistors beside it, as in the network behind an
 * error amplifier, it is none for all that. */
#define QUICK_SECONDS 2e-6
/* To ground from every node, so that one without any path has a solution, and what a net has at least, as in circuit.c.
 */
#define STRAY_SIEMENS 1e-12
#define LEAST_FARADS 1e-15
/* s: of the first step after something has jumped. What is over by then nobody sees, unless a contact has closed: a
 * wire that rings with a small capacitance behind a diode can leave some volts there for milliseconds. And a coil
 * counts how long each transistor of a bridge is on, to some 10 ns. */
#define FIRST 1e-6
/* s: and then the first is so short that the rule of the first order is good to what is tolerated. At 5 ns it was not,
 * and what is taken all the same goes on with the first order for ever, which damps: 1.1 MHz in the wire of a plug lost
 * a tenth of its swing within 5 us. */
#define RINGING 1e-11
/* s: of the shortest that is tried, and of one after which a cluster may rest. */
#define SHORTEST 1e-12
#define RESTFUL 10e-3
/* The longest step, s. */
#define LONGEST 1.0
/* A step that somebody interrupts all the time is made this much longer than what is left of it: between the ends of a
 * far longer one lies no straight line, and whoever looks would have to solve it again. */
#define OFTEN 4
/* So many s after a jump a cluster may be said to be where it comes to rest, if that is what a step of this length
 * finds. */
#define SETTLED 1e-5
/* The longest step is so many for an electrical turn of a motor. */
#define ANGLES 32
/* What a step may be off, V and as a share, where nobody reads or listens: it only feeds what is held closer. */
#define OFF_VOLTS 25e-3
#define OFF_SHARE 5e-2
/* The same where somebody wants to hear when something moves, */
#define OFF_FINE 1e-3
#define OFF_FINE_SHARE 1e-3
/* and where a converter looks. One of 10 bits at 3.3 V has steps of 3 mV, and the errors of a few steps add up. */
#define OFF_READ 1e-3
#define OFF_READ_SHARE 1e-3
/* and where a resistor charges a capacitor until an input turns: of the enable pin of a module 5 mV are 60 us, by which
 * all comes later that the module does. */
#define OFF_TIMED 2e-4
#define OFF_TIMED_SHARE 2e-4
/* and where nothing but that is in the cluster, or where that is on its way beside supplies. Of the reset of a
 * controller 1 mV are 4 us, and when that ends decides which turn of its loop an event from outside meets. */
#define OFF_LONE 6e-5
#define OFF_LONE_SHARE 6e-5
/* As a share, and A: what the current of a coil beside a switch that has just turned may be off. */
#define OFF_COIL 2e-2
#define OFF_COIL_AMPS 1e-3
/* The same where a model reads that current at a resistor in its way: from two looks 40 ns apart a converter knows when
 * its pulse has to end, and 1 mA more or less made it end 200 ns early. */
#define OFF_FELT 1e-3
#define OFF_FELT_AMPS 3e-5
/* The same where a model reads it: what an eye sees of a light, or an ear of a loudspeaker. */
#define OFF_HEARD 5e-4
#define OFF_HEARD_AMPS 1e-7
/* F: with so much at its gate a transistor opens slowly on purpose. */
#define SLOW_GATE 1e-9
/* V, and as a share of itself, by which a supply moves before its loads hear of it. */
#define TOLD 3e-3
#define TOLD_SHARE 2e-3
/* The same for what a supply gives in a step. */
#define OFF_SUPPLY 5e-2
#define OFF_SUPPLY_AMPS 1e-6
/* V: no ripple and no load moves a supply so far. */
#define LEAP 0.3
/* What flows from one supply to another hangs on the little that lies between them: over 10 ohm and a diode the 50 mV
 * that a load at 24 V does not hear of are 4 mA. As a share, A and V: how far it may be off, and nobody hears of less
 * than the last. */
#define OFF_BETWEEN 2e-2
#define OFF_BETWEEN_AMPS 1e-5
#define LEAST_BETWEEN 1e-3
/* The same where a resistor fills a capacitor from it and an input there has not turned yet, as that of a reset. While
 * a supply comes up in some ms each word is late by half of what is tolerated, all in the same direction, and the
 * capacitor adds that up: 3 mV were 3 us by which the reset ended later. */
#define TOLD_LATE 2e-4
/* What goes in steps, such as the filter before a converter, hears after LATEST even of so many V: it adds up. */
#define LEFT 1e-4
/* The same where a pin tells microvolts apart, and at the other pins of its part, such as its reference: a bridge gives
 * thousandths of its supply, and what the reference is off by they are too. */
#define LEFT_FINE 1e-5
/* s in which a supply gives at most what it owes. Over as long as it has come together, which after a long step is a
 * millisecond, a chip that has gone to sleep would seem to take microamperes that it does not. */
#define OVER 2e-5
/* s: within that a node without a capacitor of its own is where it belongs, and a coil has what it had. */
#define JUMP 1e-9
/* s: what a closing switch takes from a supply for the charge of a track is gone after less, and is no low of it, as in
 * `circuit.c`. */
#define SPIKE 2e-11
/* s: the first step on an edge at which an input turns. The line from its beginning to its end is 0.05 ns off the curve
 * where that takes 10 ns, and with 10 ns half a nanosecond. */
#define SHARP 3e-9
/* A capacitor with less than this share of those of a supply does not move it. */
#define NOTABLE 0.01
/* F: between a supply and another node so much gives back what somebody would miss. */
#define PUMPED 1e-7
/* S from a supply to what is measured. Less than that is the leak of an input. */
#define LEAST_WAY_THERE 1e-8
/* s: a node that takes longer than this is still on its way when a converter looks, and one number does not say how it
 * goes there. */
#define DRAGS 2e-5
/* On a ramp a quick cluster is solved so many times: its currents bend where a diode begins to conduct. */
#define LOOKS 64
/* The supply hears from its loads at the latest after so many ps, and at the earliest after so many. */
#define LATEST 1000000000
#define EARLIEST 10000000
/* Nobody holds a supply so well that it hears more seldom than for so much of what its capacitors would bear alone. */
#define STIFFEST 0.05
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
/* What the voltage of a node is needed for: nobody asks, an input hears it, a converter reads it or what hangs on it,
 * and it tells by itself when something begins. */
enum { COARSE, HEARD, CLOSE, TIMED, LONE };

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
    int source;         /* the meter of what its supplies give, or -1 */
    nh_time pace;       /* a quick one on a ramp is looked at so often, ps */
    double span, span1; /* of the last two steps, s */
    double step;        /* s, to be tried next */
    double left;        /* s, of a step that will probably go on until its end */
    int order;          /* so many points before the last one belong to the same curve */
    int used;           /* so many of them the step ahead was solved with */
    int row;            /* 0 or nh_design.meters: where its present readings are */
    bool quick, stale;
    double drift; /* s over which its supplies have come to where they are now, or 0 */
    double by;    /* and the V that one of them moved meanwhile, */
    int mover;    /* this one; 0 V: several did */
    int copy;     /* where it is known here, */
    double path;  /* and the V s that it was meanwhile above that, */
    double above; /* and V that it is now */
    bool felt;    /* a model reads the current of a resistor beside its coils */
    bool drags;   /* it is not quick after all, see DRAGS */
    bool read;    /* somebody reads the volts of a node in a quick one, and not only whether it is high */
    bool asked;   /* a quick one may come to rest somewhere else than now */
    bool lasting; /* it holds a battery, which never rests */
    bool turning; /* what its motors induce changes by itself */
    bool arcs;
    bool regulates;       /* a linear regulator is in it */
    bool bent;            /* on the step ahead one reaches its voltage */
    bool rings;           /* a contact or a transistor beside a coil has turned, and that is not over yet */
    int next_kept, entry; /* the next to be given away, and the one of now, or -1 */
    int eyed;             /* pins in it of which somebody wants to hear when they move */
    nh_time strays;       /* when the first of them has */
    bool exact;           /* some of them must not have moved far */
    bool gently;          /* only a supply or a load has, and not by a jump */
    bool leant;           /* if not gently, it is only loads that have */
    bool rough;           /* the step ahead does not follow what moves in it, but ends where it ends */
    bool there;           /* and all of it has been there for nearly all of that time */
    bool jumped;          /* a supply has moved: what hangs on it by resistors alone moves with it */
    bool moved;           /* a load is no longer what the step reckons with */
    double least;         /* LEFT or LEFT_FINE */
    double soft;          /* V by which its supplies give way, for each that their capacitors alone would */
} cluster_state;

/* Where a quick cluster came to rest with its pins like that. It holds until something else in it changes. */
typedef struct kept {
    bool there;
    uint64_t pins, guards;
} kept;

typedef struct tap_state {
    nh_line line;    /* what its loads take, over its voltage, */
    nh_line assumed; /* what the step ahead reckons with, */
    nh_line counted; /* what the last solution did, */
    double debt;     /* C that were taken from it and that no step has reckoned with, */
    double spread;   /* the s over which they were, and are paid: at once they could be hundreds of amperes, */
    double pays;     /* and A of that in the last solution */
    nh_line taken;   /* and the integral of the first since the last point, up to `since` */
    nh_time since;
    double told; /* V that its loads know, */
    nh_time told_at;
    nh_time all_at; /* and since when all know it, */
    double area;    /* V s since then, up to the last point */
    double whole;   /* and since the start, as its net counts them */
    double close;   /* and the clusters that go in steps */
    double farads;
    double least;   /* LEFT or LEFT_FINE */
    double tight;   /* V that it may be off for somebody who wants to hear of little; 0: nobody does */
    double between; /* the same for what flows from one supply to another, see OFF_BETWEEN */
    bool slow;      /* some copy is in a cluster that goes in steps */
    bool late;      /* and some in one whose input is meant to turn late, see TOLD_LATE */
    bool judged;    /* somebody turns at a voltage of it that is no share of a supply, see turns_at() */
    nh_time due;    /* when its cluster has to hear of its loads */
    nh_time tell;
    nh_time leapt_at;        /* the first word after a time without any */
    nh_time opened, metered; /* an average of what is taken began, and goes to there */
    double coulombs, most;   /* since the first, and the most of all averages, A */
} tap_state;

typedef struct watch_state {
    bool high;
    nh_time cross;
    double began;    /* V at which the way to there began */
    double per_volt; /* V that it moves for each of the supply that moved last while nothing else did, */
    int by;          /* that supply; 0 per_volt: nobody knows */
} watch_state;
typedef struct pin_state {
    uint8_t out, pull, guard;
    double from, by; /* whoever reads it wants to hear when it is `by` V away from there; 0: nobody does */
    double tight;    /* V that the supplies in its cluster may be off for that; 0: as much as ever */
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
    double min, max, integral, integral_ever, rises, falls, rises_ever, falls_ever;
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

/* Clusters of which the earliest moment is kept beside each one's own. Sixty boards have a thousand, and to look
 * through all of them for the next one took longer than to solve it. */
#define TOGETHER 32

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
    /* The V s that a supply had when its copy heard of it last, and when that was. */                                 \
    X(double, whole_then, nh_design.positions)                                                                         \
    X(double, passes, nh_design.positions) /* V of a node for each that the supply went which moved it last */         \
    X(int, moved_by, nh_design.positions)  /* and the copy of that supply, or 0 */                                     \
    X(nh_time, heard_at, nh_design.positions)                                                                          \
    X(double, inner, nh_design.stores)                                                                                 \
    X(double, took, nh_design.stores)                                                                                  \
    X(double, inner_next, nh_design.stores)                                                                            \
    X(double, took_next, nh_design.stores)                                                                             \
    X(double, card, nh_design.cards)                                                                                   \
    X(nh_line, tie, nh_design.ties)                                                                                    \
    X(double, reading, 2 * nh_design.meters)                                                                           \
    X(double, ever, nh_design.meters)                                                                                  \
    X(double, amount, nh_design.meters) /* of the last step */                                                         \
    X(double, before, nh_design.meters)                                                                                \
    X(tap_state, tap, nh_design.taps)                                                                                  \
    X(watch_state, watch, nh_design.watches)                                                                           \
    X(pin_state, pin, nh_design.pins)                                                                                  \
    X(load_state, load, nh_design.loads)                                                                               \
    X(part_state, part, nh_design.parts)                                                                               \
    X(regulator_state, regulator, nh_design.regulators)                                                                \
    X(param_state, param, nh_design.params)                                                                            \
    X(nh_half, pair, nh_design.pairs) /* hertz 0: its gates say what conducts */                                       \
    X(motor_state, motor, nh_design.motors)                                                                            \
    X(net_state, net, nh_design.nets)                                                                                  \
    X(kept, kept, SLOTS *nh_design.clusters)                                                                           \
    X(double, kept_y, SLOTS *nh_design.positions)                                                                      \
    X(nh_line, kept_draw, SLOTS *nh_design.positions)                                                                  \
    X(double, kept_reading, SLOTS *nh_design.meters)                                                                   \
    X(double, kept_lag, SLOTS *nh_design.positions)                                                                    \
    X(double, ended_at, nh_design.positions) /* the supplies of a cluster in the last step */                          \
    X(uint8_t, care, nh_design.positions)    /* COARSE to LONE */                                                      \
    X(double, began_at, nh_design.positions) /* V from which a node of a quick cluster went to where it rests */       \
    X(double, between, nh_design.positions)  /* V that this copy of a supply may be off, or 0 */                       \
    X(bool, heard, nh_design.positions)      /* a model reads the current of this coil */                              \
    X(nh_within, range, nh_design.nets)                                                                                \
    X(double, lag, nh_design.positions) /* of a quick cluster at rest: how long each node takes there, s, or -1 */     \
    X(double, kept_inner, SLOTS *nh_design.stores)                                                                     \
    X(double, kept_took, SLOTS *nh_design.stores)                                                                      \
    X(int, line, nh_design.clusters)                                                                                   \
    X(int, eyed, nh_design.pins)                           /* those pins, in no order that matters */                  \
    X(nh_time, due, nh_design.clusters)                    /* when something happens in each */                        \
    X(nh_time, soonest, nh_design.clusters / TOGETHER + 1) /* the earliest of these, for so many at a time */          \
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
    int eyes;   /* pins in `eyed` */
    bool tight; /* for some of them supplies are told of more often */
    int stale;  /* clusters without a step ahead, in `line` */
    uint64_t solves;
    nh_left left;
    bool failed;
    bool patient; /* what a solution lacks is wanted, to go on from there */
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

static int block_end(int first) {
    return first + TOGETHER < nh_design.clusters ? first + TOGETHER : nh_design.clusters;
}
static void set_due(nh_circuit *c, int k, nh_time t) {
    nh_time *due = due_of(c), *soonest = &soonest_of(c)[k / TOGETHER], was = due[k];
    c->known = c->known && was > c->first;
    c->first = earlier(c->first, t);
    due[k] = t;
    if (t <= *soonest) {
        *soonest = t;
    } else if (was == *soonest) {
        *soonest = NH_NEVER;
        for (int i = k - k % TOGETHER, past = block_end(i); i < past; i++)
            *soonest = earlier(*soonest, due[i]);
    }
}
static void look_for_first(nh_circuit *c) {
    c->first = NH_NEVER;
    for (int i = 0; i <= nh_design.clusters / TOGETHER; i++)
        c->first = earlier(c->first, soonest_of(c)[i]);
    c->known = true;
}

/* --------------------------------------------------------------- elements */

#include "nh_bridges.h"

static void refresh(nh_circuit *c, int element, nh_time t) {
    const nh_element_def *e = &nh_design.element[element];
    if (e->cluster < 0)
        return;
    double p[PARAMS] = {0};
    int owner = owner_of(element);
    for (int i = e->param; i < nh_design.params && nh_design.param_element[i] == owner; i++)
        p[i - e->param] = param_at(c, i, t);
    double *card = card_of(c) + e->card;
    if (e->kind == NH_BRIDGE && e->stands >= 0)
        p[LEG_OHMS_LOW] = FOOT_OHMS;
    if (e->kind == NH_BRIDGE && e->pair < 0) {
        nh_leg l = p[LEG_ON] < 0.5 ? (nh_leg){0} : even_leg(c, e, t, p);
        leg_bodies(p, false, &l);
        *(nh_leg *)card = l;
        return;
    }
    if (e->kind == NH_BRIDGE) {
        const nh_half *now = &pair_of(c)[e->pair];
        if (now->hertz == 0)
            *(nh_duo *)card = (nh_duo){0};
        else if (!make_duo(c, e, t, now, (nh_duo *)card))
            fail(c, "both transistors at %s would conduct at the same time since one of them is not what it was",
                 nh_design.pin[nh_design.pair[e->pair].pin[0]].name);
        return;
    }
    nh_about how = {.even = e->pair >= 0 && pair_of(c)[e->pair].hertz > 0, .warmer = ramp_at(&c->ambient, t) - 25};
    if (e->kind == NH_LDO) {
        const regulator_state *r = &regulator_of(c)[e->slot];
        double since = t > r->since ? seconds(r->since, t) : 0;
        how.on = r->on;
        how.ramp = !r->on ? -1 : since < p[9] ? since / p[9] : 1;
    }
    if (!how.open && nh_leads_both_ways((nh_element_kind)e->kind, p, how.warmer))
        say_leads_both_ways(c, e, how.warmer);
    if (e->kind == NH_DIODE && e->stands >= 0)
        stand_below(c, e, t, true, p);
    nh_make_card((nh_element_kind)e->kind, p, &how, card);
    if (e->kind == NH_PMSM)
        induce(c, e, t, ((nh_star *)card)->volts);
    if (e->kind == NH_DCMOTOR)
        induce(c, e, t, &((nh_rotor *)card)->volts);
}

static bool is_warm(const nh_circuit *c, const nh_element_def *e, nh_time t) {
    return (e->kind == NH_RESISTOR && param_at(c, e->param + 1, t) != 0) ||
           (e->kind == NH_DIODE && param_at(c, e->param + 6, t) != 0);
}

/* When the next ramp ends that an element follows. */
static nh_time ramp_end(const nh_circuit *c, int element, nh_time t) {
    const nh_element_def *e = &nh_design.element[element];
    nh_time end = NH_NEVER;
    int owner = owner_of(element);
    for (int i = e->param; i < nh_design.params && nh_design.param_element[i] == owner; i++)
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

/* From one look at a quick cluster to the next, while an element of it is on a ramp. */
static nh_time pace_of(const nh_circuit *c, int element, nh_time t) {
    nh_time pace = LATEST;
    int owner = owner_of(element);
    for (int i = nh_design.element[element].param; i < nh_design.params && nh_design.param_element[i] == owner; i++) {
        const ramp *r = param_ramp(c, i);
        if (r->end > t && r->from != r->to)
            pace = earlier(pace, later((r->end - r->start) / LOOKS, DELAY));
    }
    return pace;
}

static void find_corner(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    s->corner = NH_NEVER;
    s->pace = LATEST;
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        s->corner = earlier(s->corner, ramp_end(c, i, t));
        s->pace = earlier(s->pace, pace_of(c, i, t));
    }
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
    /* The cards of coils and motors begin alike. */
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

#define AS_ONE 1e4
/* So many times forty rounds from one guess, before a step is given up. */
#define PATIENT 5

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
    double at_once[d->rails + 1], after_all[d->rails + 1], rounds[c->patient ? 2 * unknown : 1];
    double *y = y_of(c), *x = x_of(c), *x1 = x1_of(c), rate = 0, back = 0;
    if (order > 0) {
        double h = seconds(s->at, end);
        /* What two points tell that lie so close together is rounding, and a curve through them goes anywhere. */
        if (h > AS_ONE * s->span)
            order = 1;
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
    else if (s->turning)
        follow_motors(c, k, end);
    if (s->arcs)
        draw_out(c, k, end);
    nh_line *tie = tie_of(c);
    double *next = reading_of(c) + (s->row ? 0 : nh_design.meters);
    nh_step step = {.rate = rate,
                    .back = back,
                    .per_span = order > 1 ? 1 / s->span : 0,
                    .past = past,
                    .swing = c->patient ? rounds : NULL,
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
            tap_state *q = &tap_of(c)[j];
            nh_line l = past_loads ? mean_line(q, s->at, end) : q->line;
            q->counted = l;
            /* A load that has jumped on the way has taken its charge from the capacitors, and the curve up to there was
             * bent as before: over the second order only 1 / (rate h) of what is new would count. */
            if (past_loads && order > 1)
                l.k += (rate * seconds(s->at, end) - 1) * ((l.g - q->assumed.g) * q->told + l.k - q->assumed.k);
            q->pays = order > 0 ? q->debt / larger(seconds(s->at, end), larger(smaller(q->spread, OVER), FIRST)) : 0;
            int node = nh_design.tap[j].at - d->at;
            siemens[node] += l.g;
            amps[node] -= l.k + q->pays;
        }
        c->solves++;
        for (int j = 0; j < unknown && c->patient; j++)
            rounds[unknown + j] = y[d->at + j];
        if (!d->solve(&step)) {
            /* Where its rounds have got to, for whoever wants to go on from there. */
            for (int j = 0; j < unknown; j++)
                y[d->at + j] = step.swing ? rounds[unknown + j] : y[d->at + j];
            return false;
        }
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
    cluster_of(c)[k].used = order;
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

/* Charge taken from a supply since its average began, if that ends at t. */
static double taken_until(const tap_state *q, nh_time t) {
    return q->coulombs + (q->line.g * q->told + q->line.k) * seconds(q->metered, t);
}

/* To be called before what is taken from a supply changes. */
static void meter_tap(nh_circuit *c, int i, nh_time t) {
    tap_state *q = &tap_of(c)[i];
    int net = nh_design.net_of[nh_design.tap[i].at];
    q->coulombs = taken_until(q, t);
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
    bool there = cluster_of(c)[nh_design.cluster_of[p]].there;
    int net = nh_design.net_of[p];
    if (net < 0)
        return;
    net_state *n = &net_of(c)[net];
    double h = seconds(n->counted, t);
    n->integral += (jumps ? was : there ? now : (was + now) / 2) * h;
    n->counted = t;
    if (n->traced) {
        if (jumps)
            nh_trace(c, net, t, was);
        nh_trace(c, net, t, now);
    }
    if (nh_design.cluster_of[p] < nh_design.supplies && !jumps && h > 0 && h < SPIKE)
        return;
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
/* Whether the step ahead ends where it rests, and has been there for nearly all of its time. */
static bool ends_there(const nh_circuit *c, int k) {
    return cluster_of(c)[k].there && cluster_of(c)[k].end != NH_NEVER;
}
static double band_of(double told) {
    return larger(TOLD, TOLD_SHARE * fabs(told));
}
/* Whether an input that a capacitor holds back gets its volts from here and is still low. */
static bool waits_on(const nh_circuit *c, int tap) {
    const nh_tap_def *d = &nh_design.tap[tap];
    if (!tap_of(c)[tap].late)
        return false;
    for (int i = d->copies; i < d->copies + d->copy_count; i++) {
        const nh_cluster_def *q = &nh_design.cluster[nh_design.cluster_of[nh_design.tap_copies[i]]];
        for (int w = q->watches; w < q->watches + q->watch_count; w++) {
            const nh_watch_def *f = &nh_design.watch[w];
            if (f->kind == NH_CELL && care_of(c)[f->at] == LONE && !watch_of(c)[w].high)
                return true;
        }
    }
    return false;
}
/* V by which a supply may move before its copies hear of it. */
static double band_at(const tap_state *q, double told) {
    double band = smaller(band_of(told), q->between > 0 ? q->between : INFINITY);
    return q->tight > 0 ? smaller(q->tight, band) : band;
}

/* A load of a supply is different from now on. Returns whether its cluster may have something to do sooner or later
 * than was thought: whoever has several loads for one looks for that once. */
static bool lean(nh_circuit *c, int tap, nh_time t, nh_line was, nh_line now) {
    tap_state *q = &tap_of(c)[tap];
    int k = nh_design.tap[tap].cluster;
    cluster_state *s = &cluster_of(c)[k];
    if (was.g == now.g && was.k == now.k)
        return false;
    meter_tap(c, tap, t);
    double dt = seconds(q->since, t);
    q->taken.g += q->line.g * dt;
    q->taken.k += q->line.k * dt;
    q->since = t;
    q->line.g += now.g - was.g;
    q->line.k += now.k - was.k;
    double h = seconds(s->at, t), v = value_at(c, k, nh_design.tap[tap].at, t);
    /* The load may only have told how its current goes on from the volts that it has heard of. What bends the curve by
     * less than anybody reads within the next step is no kink, and the curve goes on. */
    double bend = fabs((q->line.g - q->assumed.g) * v + q->line.k - q->assumed.k) * s->step / q->farads;
    bool smooth = s->gently || !s->moved;
    s->leant |= smooth;
    s->gently = smooth && bend < LEFT;
    s->moved = true;
    if (s->stale)
        return false;
    double owed = fabs((q->taken.g - q->assumed.g * h) * v + q->taken.k - q->assumed.k * h);
    double off = fabs((q->line.g - q->assumed.g) * v + q->line.k - q->assumed.k),
           most = q->farads * band_of(v) / s->soft;
    nh_time due = off < 1e-9 && owed < most ? NH_NEVER : owed >= most ? t : after(t, (most - owed) / off);
    q->due = later(earlier(due, s->at + LATEST), later(s->at + EARLIEST, t));
    /* What held it until now may be gone: a chip behind a switch that has just opened took 1 A out of 0.2 uF, and its
     * supply was 0.8 V below where it switches off before anybody looked. */
    double alone = q->farads * LEAP;
    if (off > 1e-9 || owed >= alone)
        q->due = earlier(q->due, owed >= alone ? t : after(t, (alone - owed) / off));
    return true;
}
static void lean_on(nh_circuit *c, int tap, nh_time t, nh_line was, nh_line now) {
    if (lean(c, tap, t, was, now))
        set_due(c, nh_design.tap[tap].cluster, next_of(c, nh_design.tap[tap].cluster));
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

/* Whether a watch turns at volts of its own and at no share of a supply. */
static bool is_judged(const nh_watch_def *f) {
    return f->kind != NH_POWERED && f->up_ratio == 0;
}

/* When this supply comes to where an input in a quick cluster turns, or NH_NEVER: a protection that looks at a divider
 * of it, as it rises by a twentieth of a volt in each microsecond, was a microsecond late. */
static nh_time turns_at(const nh_circuit *c, int k, int i, nh_time t) {
    const cluster_state *s = &cluster_of(c)[k];
    const tap_state *q = &tap_of(c)[i];
    const nh_tap_def *d = &nh_design.tap[i];
    double now = value_at(c, k, d->at, t), way = y_of(c)[d->at] - now;
    nh_time next = NH_NEVER;
    if (!q->judged || way == 0 || s->end == NH_NEVER || s->end <= t)
        return next;
    for (int j = d->copies; j < d->copies + d->copy_count; j++) {
        int m = nh_design.cluster_of[nh_design.tap_copies[j]];
        const nh_cluster_def *g = &nh_design.cluster[m];
        for (int w = g->watches; cluster_of(c)[m].quick && w < g->watches + g->watch_count; w++) {
            const nh_watch_def *f = &nh_design.watch[w];
            const watch_state *e = &watch_of(c)[w];
            double up, down;
            if (!is_judged(f) || e->per_volt == 0 || e->by != i || e->cross != NH_NEVER ||
                beyond(c, w, x_of(c), t) >= 0)
                continue;
            levels(c, w, x_of(c), t, &up, &down);
            double part = (q->told + ((e->high ? down : up) - x_of(c)[f->at]) / e->per_volt - now) / way;
            if (part >= 0 && part < 1)
                next = earlier(next, after(t, part * seconds(t, s->end)) + DELAY);
        }
    }
    return next;
}

/* When a supply has moved so far that its loads have to hear of it, from t on. */
static void aim_tap(nh_circuit *c, int k, int i, nh_time t) {
    const cluster_state *s = &cluster_of(c)[k];
    tap_state *q = &tap_of(c)[i];
    int p = nh_design.tap[i].at;
    double told = q->slow ? q->close : q->told, band = band_at(q, told);
    if (band > TOLD_LATE && waits_on(c, i))
        band = TOLD_LATE;
    double first = value_at(c, k, p, t) - told;
    /* On its way up it would tell every few nanoseconds: what is over within FIRST is over before anybody looks. But
     * one that is plugged in is below the volts at an input meanwhile, and takes amperes from there: then it waits half
     * as long as it has been on its way. */
    bool leaps = larger(fabs(first), fabs(y_of(c)[p] - told)) > LEAP;
    double wait = leaps ? larger(JUMP, smaller(FIRST, seconds(q->leapt_at, q->told_at))) : FIRST;
    nh_time soonest = q->told_at > 0 ? later(after(q->told_at, wait), t) : t;
    q->tell = fabs(first) >= band ? soonest : NH_NEVER;
    if (q->tell != NH_NEVER || s->end == NH_NEVER || s->end <= t)
        return;
    double last = y_of(c)[p] - told, goal = last > 0 ? band : -band;
    if (fabs(last) >= band)
        q->tell = later(earlier(after(t, seconds(t, s->end) * ((goal - first) / (last - first))), s->end), soonest);
    if (q->slow && larger(fabs(first), fabs(last)) > q->least)
        q->tell = earlier(q->tell, later(q->told_at + LATEST, t));
    q->tell = earlier(q->tell, turns_at(c, k, i, t));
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

/* What a motor gives its shaft at t while its currents are those at `v`, by position. */
static double drives(const nh_circuit *c, const nh_element_def *e, nh_time t, const double *v) {
    double kt = param_at(c, e->param + 2, t), of[3], sum = 0;
    if (e->kind == NH_DCMOTOR)
        return kt * v[e->coil];
    phases_of(c, e, t, of);
    for (int i = 0; i < 3; i++)
        sum += of[i] * v[e->coil + i];
    return kt / 1.5 * sum;
}

/* The arcs of a cluster at its last point: those that have too little current left are out. */
static void burn(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    const double *x = x_of(c);
    s->arcs = false;
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        nh_throttle *q = (nh_throttle *)(card_of(c) + e->card);
        if (!has_arc(c, e))
            continue;
        if (goes_out(q, (e->at[0] ? x[e->at[0]] : 0) - (e->at[1] ? x[e->at[1]] : 0), seconds(0, s->at))) {
            q->arc = 0;
            s->order = 0;
            s->step = FIRST;
        } else {
            s->arcs = true;
        }
    }
}

/* C are taken from a supply that no step has reckoned with, over h s. */
static void owe(tap_state *q, double coulombs, double h) {
    double had = fabs(q->debt), more = fabs(coulombs);
    if (more > 0)
        q->spread = (had * q->spread + more * h) / (had + more);
    q->debt += coulombs;
}

/* The step solved ahead is true from now on. */
static void accept(nh_circuit *c, int k, nh_time end) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double h = seconds(s->at, end);
    /* What a meter has counted follows from the current at the end by the formula by which a capacitor's charge does:
     * so what a capacitor takes and gives back ends at nothing, and into each node goes what comes out of it. */
    double span = s->span, whole = s->used > 1 ? h * (h + span) / (2 * h + span) : h,
           last = s->used > 1 ? h * h / (span * (2 * h + span)) : 0;
    const double *was = reading_of(c) + s->row, *now = reading_of(c) + (s->row ? 0 : nh_design.meters);
    double *amount = amount_of(c);
    for (int m = d->meters; m < d->meters + d->summed; m++) {
        amount[m] = whole * now[m] + last * amount[m];
        /* A magnitude loses again what the formula has given it too much, so the sign is that of the current. */
        bool size = m < d->meters + d->magnitudes, turns = s->order > 0 && !s->rough && was[m] * now[m] < 0,
             back = was[m] + now[m] < 0;
        ever_of(c)[m] += !size ? amount[m] : turns ? h * size_of(was[m], now[m]) : back ? -amount[m] : amount[m];
    }
    /* A step that ends sooner than was thought has taken something else from the supplies than they were told. */
    for (int i = 0, m = d->meters + d->meter_count - d->rails; i < d->rails; i++, m++) {
        int p = d->at + d->nodes + d->coils + i;
        tap_state *q = &tap_of(c)[nh_design.tap_of[p]];
        const nh_line *said = &said_of(c)[p];
        amount[m] = whole * now[m] + last * amount[m];
        /* At the volts that it was solved with: they know others by now. */
        owe(q, amount[m] - (said->g * y_of(c)[p] + said->k) * h, h);
    }
    s->row = s->row ? 0 : nh_design.meters;
    double *x = x_of(c), *x1 = x1_of(c), *x2 = x2_of(c), *y = y_of(c);
    for (int i = d->elements; nh_design.motors > 0 && i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        if (e->kind == NH_PMSM || e->kind == NH_DCMOTOR)
            motor_of(c)[e->slot].impulse += h * (drives(c, e, s->at, x) + drives(c, e, end, y)) / 2;
    }
    for (int i = first_tap(k); i < past_tap(k); i++) {
        double mean = (x[nh_design.tap[i].at] + y[nh_design.tap[i].at]) / 2;
        tap_of(c)[i].area += h * mean;
        tap_of(c)[i].whole += h * (s->there ? y[nh_design.tap[i].at] : mean);
    }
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
    s->order = s->bent ? 0 : s->order < 1 || s->rough ? 1 : 2;
    s->bent = false;
    s->at = s->counted = end;
    s->end = NH_NEVER;
    s->moved = false;
    for (int i = first_tap(k); i < past_tap(k); i++) {
        /* What they took and this step did not reckon with is for the next one. */
        tap_state *q = &tap_of(c)[i];
        double dt = seconds(q->since, end), g = q->taken.g + q->line.g * dt - q->counted.g * h;
        q->debt -= q->pays * h;
        /* At the volts that the supply has. Those that its loads know lie some mV beside them, and behind the coil of a
         * converter that is some mA, always to the same side. */
        double v = (x1[nh_design.tap[i].at] + x[nh_design.tap[i].at]) / 2;
        owe(q, g * v + q->taken.k + q->line.k * dt - q->counted.k * h, h);
        q->taken = (nh_line){0, 0};
        q->since = end;
    }
    if (s->arcs)
        burn(c, k);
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

/* How closely a supply has to tell a quick cluster where it is. */
static void lie_between(nh_circuit *c, int p) {
    const nh_line *l = &said_of(c)[p];
    double off = larger(OFF_BETWEEN * fabs(l->g * x_of(c)[p] + l->k), OFF_BETWEEN_AMPS);
    double before = between_of(c)[p], now = l->g * TOLD > OFF_BETWEEN_AMPS ? larger(off / l->g, LEAST_BETWEEN) : 0;
    if (now == before)
        return;
    between_of(c)[p] = now;
    const nh_tap_def *d = &nh_design.tap[nh_design.tap_of[p]];
    double least = 0;
    for (int j = d->copies; j < d->copies + d->copy_count; j++) {
        double other = between_of(c)[nh_design.tap_copies[j]];
        least = other > 0 && (least == 0 || other < least) ? other : least;
    }
    tap_of(c)[nh_design.tap_of[p]].between = least;
}

/* Tells the supplies of a cluster what it takes from now on: along the step ahead the mean of both its ends, unless
 * something has jumped before it. */
static void tell_draws(nh_circuit *c, int k, nh_time t, bool ahead) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    int first = d->at + d->nodes + d->coils, other = -1;
    for (int p = first; p < first + d->rails; p++) {
        nh_line now = draw_of(c)[p], then = ended_of(c)[p];
        if (ahead)
            now.k = (now.k + then.k + (then.g - now.g) * x_of(c)[p]) / 2;
        int tap = nh_design.tap_of[p], home = nh_design.tap[tap].cluster;
        if (lean(c, tap, t, said_of(c)[p], now) && home != other) {
            if (other >= 0)
                set_due(c, other, next_of(c, other));
            other = home;
        }
        said_of(c)[p] = now;
    }
    if (other >= 0)
        set_due(c, other, next_of(c, other));
    for (int p = first; cluster_of(c)[k].quick && d->rails > 1 && p < first + d->rails; p++)
        lie_between(c, p);
}

/* V by which the supplies of a cluster are off at t because their loads take something else than the step reckons with.
 */
static double owed(const nh_circuit *c, int k, nh_time t) {
    double most = 0, h = seconds(cluster_of(c)[k].at, t);
    for (int i = first_tap(k); i < past_tap(k); i++) {
        const tap_state *q = &tap_of(c)[i];
        double dt = seconds(q->since, t), g = q->taken.g + q->line.g * dt - q->assumed.g * h;
        double coulombs = g * value_at(c, k, nh_design.tap[i].at, t) + q->taken.k + q->line.k * dt - q->assumed.k * h;
        most = larger(most, fabs(coulombs) / q->farads);
    }
    return most;
}

/* The rounds of Newton can go in a circle round the kink of a transistor from one guess, and end from another; and
 * where a motor hangs on transistors that are all but off they end, but slowly. */
static bool solve_anew(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    bool solved = false;
    c->patient = true;
    for (int i = 0; i < 2 * PATIENT && !solved; i++) {
        for (int p = d->at; p < d->at + d->nodes + d->coils && i % PATIENT == 0; p++)
            y_of(c)[p] = i ? 0 : x_of(c)[p];
        solved = solve(c, k, t, 1, true);
    }
    c->patient = false;
    return solved;
}

/* Brings a cluster that goes in steps to t, in the middle of a step too. */
static void bring(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    if (t <= s->at)
        return;
    if (s->end == t)
        s->left = smaller(s->left * 4, LONGEST);
    else if (s->end != NH_NEVER)
        s->left = larger(smaller(s->left, OFTEN * seconds(s->at, t)), larger(s->left / 2, FIRST));
    if (s->end != t || s->moved) {
        double *x = x_of(c), *y = y_of(c), share = s->end == NH_NEVER ? 0 : seconds(s->at, t) / seconds(s->at, s->end);
        for (int p = d->at; p < d->at + d->nodes + d->coils; p++)
            y[p] = s->end == NH_NEVER ? x[p] : x[p] + share * (y[p] - x[p]);
        /* After a rest the points before it are no part of the curve, and with another load it has a kink. */
        if (s->end == NH_NEVER || (s->moved && !s->gently && !s->leant))
            s->order = 0;
        double before[past_tap(k) - first_tap(k) + 1], alone = s->moved ? owed(c, k, t) : 0, gave = 0;
        for (int i = first_tap(k); i < past_tap(k); i++)
            before[i - first_tap(k)] = y[nh_design.tap[i].at];
        if (!solve(c, k, t, s->order > 1 ? 2 : 1, true) && !solve_anew(c, k, t)) {
            no_solution(c, k);
            return;
        }
        /* A regulator or a source holds a supply, and lets it give way by much less than its capacitors would. By how
         * much shows each time; twice that is reckoned with. */
        for (int i = first_tap(k); i < past_tap(k); i++)
            gave = larger(gave, fabs(y[nh_design.tap[i].at] - before[i - first_tap(k)]));
        if (alone > LEFT)
            s->soft = smaller(larger(larger(2 * gave / alone, s->soft / 2), STIFFEST), 1);
    }
    bool kink = s->moved && !s->gently;
    accept(c, k, t);
    if (kink)
        s->order = 0;
    tell_draws(c, k, t, false);
}

static void soon(nh_circuit *c, int k, nh_time t) {
    cluster_of(c)[k].asked = true;
    cluster_of(c)[k].drift = 0;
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
    s->soft = 1;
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
    cluster_state *s = &cluster_of(c)[k];
    refresh(c, element, t);
    /* If a ramp has been cut short its end stays in the plan, and is looked for anew there. */
    s->corner = earlier(s->corner, ramp_end(c, element, t));
    s->pace = earlier(s->pace, pace_of(c, element, t));
    /* Bridges with the same coil or motor share its ripple. */
    const nh_element_def *e = &nh_design.element[element];
    if (e->choke >= 0) {
        int first = e->kind == NH_BRIDGE ? element : e->choke, i = first;
        do {
            refresh(c, i, t);
            s->corner = earlier(s->corner, ramp_end(c, i, t));
            s->pace = earlier(s->pace, pace_of(c, i, t));
        } while ((i = nh_design.element[i].mate) != first);
    }
    for (int i = first_below(e); i >= 0; i = next_below(e, i))
        refresh(c, i, t);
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

/* How far off the supplies may be for those who want to hear when a pin moves. */
static void tighten(nh_circuit *c) {
    for (int i = 0; i < nh_design.taps; i++)
        tap_of(c)[i].tight = 0;
    c->tight = false;
    for (int e = 0; e < c->eyes; e++) {
        int pin = eyed_of(c)[e];
        double tight = pin_of(c)[pin].tight;
        const nh_cluster_def *d = &nh_design.cluster[nh_design.pin[pin].cluster];
        for (int i = d->at + d->nodes + d->coils; tight > 0 && i < d->at + d->nodes + d->coils + d->rails; i++) {
            tap_state *q = &tap_of(c)[nh_design.tap_of[i]];
            q->tight = q->tight > 0 ? smaller(q->tight, tight) : tight;
            c->tight = true;
        }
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
        cluster_of(c)[d->cluster].exact &= cluster_of(c)[d->cluster].eyed > 0;
        eyed[i] = eyed[--c->eyes];
    }
    if (c->tight)
        tighten(c);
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

/* So many steps at most lead to where a quick cluster rests. */
#define CREEPS 200
/* and the last one is no longer: what leaks through a transistor that is off takes seconds to charge its collector. */
#define LONGEST_CREEP (100000 * NH_S)

/* Where a quick cluster comes to rest, found by the way there: its capacitors hold it back in each step, less and less.
 * Newton's rounds alone go to and fro between two voltages for ever where a transistor that was off is told to carry
 * all that its load gives. */
static bool creep_to_rest(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double *x = x_of(c) + d->at, *y = y_of(c) + d->at, was[d->nodes + 1];
    nh_time at = s->at;
    memcpy(was, x, sizeof(double) * (size_t)d->nodes);
    s->at = t;
    nh_time h = NH_NS;
    for (int i = 0; i < CREEPS && h > 0 && h <= LONGEST_CREEP; i++) {
        memcpy(y, x, sizeof(double) * (size_t)d->nodes);
        bool solved = solve(c, k, t + h, 1, false);
        if (solved)
            memcpy(x, y, sizeof(double) * (size_t)d->nodes);
        h = solved ? 4 * h : h / 16;
    }
    memcpy(y, x, sizeof(double) * (size_t)d->nodes);
    memcpy(x, was, sizeof(double) * (size_t)d->nodes);
    s->at = at;
    return solve(c, k, t, 0, false);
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
        if (!solve(c, k, t, 0, false) && !creep_to_rest(c, k, t))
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
    double longest = 0;
    for (int i = 0; i < d->nodes; i++) {
        double way = rest[i] - x_of(c)[d->at + i], left = solved ? (rest[i] - y_of(c)[d->at + i]) / way : 0;
        lags[i] = fabs(way) < TOLD ? -1 : left > 0 && left < 1 ? PROBE * left / (1 - left) : 0;
        longest = larger(longest, lags[i]);
    }
    /* Some nodes stand still at first: on a line with many boards while the others go up and down, or until a
     * transistor has gone off. What goes along a curve of one time takes as long in the eyes of a second step, as long
     * as that is; for the others that one is nearer to the truth. */
    double again = smaller(longest, DRAGS);
    for (int i = 0; i < d->pin_count && again > 2 * PROBE; i++)
        pin_of(c)[pins[i]].guard = guards[i];
    if (again > 2 * PROBE && solve(c, k, after(t, again), 1, false))
        for (int i = 0; i < d->nodes; i++) {
            double left = (rest[i] - y_of(c)[d->at + i]) / (rest[i] - x_of(c)[d->at + i]),
                   lag = left <= 0  ? 0
                         : left < 1 ? again * left / (1 - left)
                                    : INFINITY;
            if (lags[i] > 2 * PROBE && lag < (lags[i] > DRAGS ? DRAGS : lags[i] / 2))
                lags[i] = lag;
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
        double *x = x_of(c), seen = x[f->at];
        double last = beyond(c, w, y_of(c), t), first = beyond(c, w, x, t);
        if (last < 0)
            q->cross = NH_NEVER;
        /* It may still be on its way, as a line that has been let go, and now somebody pulls. How far it has come
         * nobody knows: not at all is the least. */
        bool goes = first >= 0 && q->cross != NH_NEVER && q->cross > t + AT_ONCE;
        if (goes)
            x[f->at] = q->began, first = beyond(c, w, x, t);
        if (f->kind != NH_CELL || last < 0 || first >= 0) {
            x[f->at] = seen;
            continue;
        }
        q->began = x[f->at];
        if (lag_of(c)[f->at] < 0)
            probe(c, k, t);
        x[f->at] = seen;
        double lag = larger(lag_of(c)[f->at], 0), wait = lag * nh_log((last - first) / larger(last, 1e-9));
        /* Behind a supply that drifts it comes as much later as it drags behind. */
        double drift = cluster_of(c)[k].drift;
        if (drift > 0)
            wait = larger(0, lag * (lag > 0 ? 1 - nh_exp(-drift / lag) : 0) - drift * last / (last - first));
        q->cross = earlier(q->cross, after(t, wait));
    }
}

/* How long each node of a quick cluster takes from where it is, `began_at`, to where it will rest, which stands in `y`.
 */
static void find_lags(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    double *x = x_of(c), was[d->nodes + 1];
    for (int i = 0; i < d->nodes; i++) {
        was[i] = x[d->at + i];
        x[d->at + i] = began_at_of(c)[d->at + i];
    }
    probe(c, k, t);
    for (int i = 0; i < d->nodes; i++) {
        x[d->at + i] = was[i];
        cluster_of(c)[k].drags |= lag_of(c)[d->at + i] > DRAGS;
    }
}

/* A quick cluster whose nodes somebody reads while they are still on their way, as the foils of a touch panel that only
 * leaks hold, goes in steps from now on. */
static void slow_down(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    s->quick = s->asked = s->moved = false;
    s->at = s->counted = t;
    s->end = NH_NEVER;
    s->order = 0;
    s->step = FIRST;
    for (int p = d->at + d->nodes + d->coils; p < d->at + d->nodes + d->coils + d->rails; p++)
        tap_of(c)[nh_design.tap_of[p]].slow = true;
    for (int p = d->at; p < d->at + d->nodes; p++)
        care_of(c)[p] = care_of(c)[p] < CLOSE ? CLOSE : care_of(c)[p];
    for (int w = d->watches; w < d->watches + d->watch_count; w++) {
        watch_of(c)[w].cross = NH_NEVER;
        care_of(c)[nh_design.watch[w].at] = LONE;
    }
    mark(c, k);
}

/* Where a node of a quick cluster is at t. Inputs hear of an edge when it is at their level, and whoever reads the
 * voltage itself reads one that is on its way: the first number of a converter behind a foil or a pull-up is another
 * one than the next. */
static double on_its_way(nh_circuit *c, int k, int p, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double *x = x_of(c), *from = began_at_of(c);
    s->read = true;
    if (p < d->at || p >= d->at + d->nodes || fabs(from[p] - x[p]) < LEFT)
        return x[p];
    /* An edge is told as much too early. */
    double lag = lag_of(c)[p], left = lag > 0 ? nh_exp(-seconds(s->at, t + AT_ONCE) / lag) : 0;
    if (left < 1e-9)
        from[p] = x[p];
    return x[p] + (from[p] - x[p]) * left;
}

static void settle(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double *x = x_of(c), *y = y_of(c);
    /* On a ramp, with nothing else that has changed, its currents have gone in a straight line. */
    bool slides = s->corner != NH_NEVER && !s->asked;
    nh_time since = s->counted;
    s->asked = false;
    for (int p = d->at; p < d->at + d->nodes; p++) {
        double *from = &began_at_of(c)[p], lag = lag_of(c)[p];
        *from = lag > 0 && *from != x[p] && !slides ? x[p] + (*from - x[p]) * nh_exp(-seconds(s->at, t) / lag) : x[p];
    }
    if (!slides)
        count(c, k, t);
    if (!find_rest(c, k, t)) {
        no_solution(c, k);
        return;
    }
    bool moves = false;
    for (int p = d->at; s->read && !slides && p < d->at + d->nodes; p++)
        moves |= lag_of(c)[p] < 0 && fabs(began_at_of(c)[p] - y[p]) > TOLD;
    if (moves)
        find_lags(c, k, t);
    if (s->drags) {
        for (int p = d->at; p < d->at + d->nodes; p++)
            x[p] = began_at_of(c)[p];
        slow_down(c, k, t);
        return;
    }
    /* What drags behind a supply that has drifted there. */
    for (int p = d->at; s->drift > 0 && p < d->at + d->nodes; p++) {
        double *from = &began_at_of(c)[p], lag = lag_of(c)[p];
        if (lag > 0)
            *from += (y[p] - x[p]) * (1 - lag / s->drift * (1 - nh_exp(-s->drift / lag)));
    }
    for (int w = d->watches; s->drift > 0 && s->by != 0 && w < d->watches + d->watch_count; w++) {
        const nh_watch_def *f = &nh_design.watch[w];
        watch_of(c)[w].per_volt = (y[f->at] - x[f->at]) / s->by;
        watch_of(c)[w].by = s->mover;
        tap_of(c)[s->mover].judged |= is_judged(f);
    }
    if (slides) {
        const double *was = reading_of(c) + s->row, *now = reading_of(c) + (s->row ? 0 : nh_design.meters);
        for (int m = d->meters; m < d->meters + d->summed; m++)
            ever_of(c)[m] +=
                seconds(since, t) * (m < d->meters + d->magnitudes ? size_of(was[m], now[m]) : (was[m] + now[m]) / 2);
        s->counted = t;
    }
    wait_for_edges(c, k, t);
    bool goes = s->drift > 0 && s->by != 0;
    s->drift = 0;
    s->row = s->row ? 0 : nh_design.meters;
    s->at = t;
    size_t inside = (size_t)d->store_count * sizeof(double);
    memcpy(inner_of(c) + d->stores, inner_next_of(c) + d->stores, inside);
    memcpy(took_of(c) + d->stores, took_next_of(c) + d->stores, inside);
    for (int p = d->at; p < d->at + d->nodes; p++) {
        double before = x[p];
        x[p] = y[p];
        if (slides)
            began_at_of(c)[p] = x[p];
        /* It has gone with its supply all the while, and not stood still until now: across 5 mohm a supply of 12 V that
         * comes up without a word for 24 mV would be 5 A. */
        if (goes) {
            passes_of(c)[p] = (y[p] - before) / s->by;
            moved_by_of(c)[p] = s->copy;
        }
        if (s->path != 0 && nh_design.net_of[p] >= 0 && moved_by_of(c)[p] == s->copy)
            net_of(c)[nh_design.net_of[p]].integral +=
                passes_of(c)[p] * (s->path + s->above * seconds(heard_at_of(c)[s->copy], t));
        if (before != y[p] || slides)
            note(c, p, t, before, y[p], !slides);
    }
    s->path = 0;
    if (s->corner != NH_NEVER) {
        if (s->corner <= t)
            find_corner(c, k, t);
    }
    tell_draws(c, k, t, false);
}

/* The inputs of a quick cluster at rest hear one after the other of an edge, each when the edge is at its level. */
static void hear(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    set_due(c, k, s->corner == NH_NEVER ? NH_NEVER : earlier(t + s->pace, s->corner));
    for (int w = d->watches; w < d->watches + d->watch_count; w++) {
        const nh_watch_def *f = &nh_design.watch[w];
        if (beyond(c, w, x_of(c), t) < 0)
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

static void quicken(nh_circuit *c, int k, nh_time t) {
    const cluster_state *s = &cluster_of(c)[k];
    if (s->asked || s->corner != NH_NEVER)
        settle(c, k, t);
    if (!c->failed && s->quick)
        hear(c, k, t);
}

/* Where a pin tells smaller voltages apart than most, `still` of its cluster is less by this share at the least, and
 * all in it is held closer by as much and by SCALES: what a load of a scale leaves behind in the filter before a
 * converter of 24 bits was 64 of its steps off. */
#define TELLS 0.8
#define SCALES 0.3
/* V by which a node may be off, or a coil with its resistance. */
static double allowed(const nh_circuit *c, int k, int p, double v) {
    static const double VOLTS[] = {OFF_VOLTS, OFF_FINE, OFF_READ, OFF_TIMED, OFF_LONE},
                        SHARE[] = {OFF_SHARE, OFF_FINE_SHARE, OFF_READ_SHARE, OFF_TIMED_SHARE, OFF_LONE_SHARE};
    int care = cluster_of(c)[k].eyed > 0 && care_of(c)[p] == COARSE ? HEARD : care_of(c)[p];
    care = cluster_of(c)[k].exact && care < TIMED ? TIMED : care;
    double finer = nh_design.cluster[k].still / NH_STILL;
    return (VOLTS[care] + SHARE[care] * fabs(v)) * (care == COARSE ? 1 : finer < TELLS ? finer * SCALES : finer);
}

/* Whether two steps of different length end at the same voltages, `other` those of the first. */
static bool alike(const nh_circuit *c, int k, const double *other) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int p = d->at; p < d->at + d->nodes + d->coils; p++) {
        double ohms = p < d->at + d->nodes ? 1 : coil_ohms(c, p), y = y_of(c)[p];
        if (ohms * fabs(y - other[p - d->at]) > allowed(c, k, p, ohms * y) / 4)
            return false;
    }
    return true;
}

/* What the supplies of a cluster have given in this step is counted by the formula of the step, so that no charge is
 * lost. How far that is from the mean of their current at both ends, as a share of what is tolerated: a source that
 * comes down in a millisecond moves no voltage behind a clamp, but its current goes from all to nothing. After a jump
 * nobody knows where it began. */
static double error_of_supply(const nh_circuit *c, int k, double h) {
    const cluster_state *s = &cluster_of(c)[k];
    int m = s->source;
    if (m < 0 || s->order == 0)
        return 0;
    double span = s->span, whole = s->order > 1 ? h * (h + span) / (2 * h + span) : h,
           last = s->order > 1 ? h * h / (span * (2 * h + span)) : 0;
    double was = reading_of(c)[s->row + m], now = reading_of(c)[(s->row ? 0 : nh_design.meters) + m];
    double off = fabs(whole * now + last * amount_of(c)[m] - h * (was + now) / 2);
    return off / (h * (OFF_SUPPLY * larger(fabs(was), fabs(now)) + OFF_SUPPLY_AMPS));
}

/* The same for the capacitors that have a resistance: 1 mA that one of 50 ohm still gives is nothing to the node at
 * which a transistor has closed, but the model reads it with the current of the coil. */
static double error_of_felt(const nh_circuit *c, int k, double h) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const double *x = x_of(c), *y = y_of(c);
    double worst = 0, most = 0;
    for (int p = d->at + d->nodes; p < d->at + d->nodes + d->coils; p++)
        most = larger(most, larger(fabs(x[p]), fabs(y[p])));
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        const nh_store *q = (const nh_store *)(card_of(c) + e->card);
        if (e->kind != NH_CAPACITOR || q->per_half != 0 || q->esr <= 0)
            continue;
        double first = (x[e->at[0]] - x[e->at[1]] - inner_of(c)[e->slot]) / q->esr,
               last = (y[e->at[0]] - y[e->at[1]] - inner_next_of(c)[e->slot]) / q->esr, took = took_next_of(c)[e->slot],
               off = cluster_of(c)[k].order == 0 ? took / 4 : took - h * (first + last) / 2;
        worst = larger(worst, fabs(off) / (q->farads * q->esr));
    }
    return worst / (OFF_FELT * most + OFF_FELT_AMPS);
}

/* The largest error of the step to `end` as a share of what is tolerated. Of the curves through the last three points,
 * the last two and the last one the best counts: after a jump all but the last are wrong, on a slope that one is. */
static double error_of(const nh_circuit *c, int k, double h, double *moves) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    const double *x = x_of(c), *x1 = x1_of(c), *x2 = x2_of(c), *y = y_of(c);
    double worst = larger(error_of_supply(c, k, h), s->felt && s->rings ? error_of_felt(c, k, h) : 0), h1 = s->span,
           h2 = s->span1;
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
        worst = larger(worst, ohms * off / allowed(c, k, p, ohms * y[p]));
        /* What a coil has when a converter lets go of it still goes to the output: over some milliohms nobody sees that
         * it is gone, but the next pulse comes for it. */
        if (s->rings && p >= d->at + d->nodes && nh_design.element[nh_design.coil_at[p]].kind == NH_INDUCTOR) {
            double most = larger(fabs(x[p]), fabs(y[p]));
            worst = larger(worst, off / (s->felt ? OFF_FELT * most + OFF_FELT_AMPS : OFF_COIL * most + OFF_COIL_AMPS));
            *moves = larger(*moves, move);
        }
        if (heard_of(c)[p])
            worst = larger(worst, off / (OFF_HEARD * larger(fabs(x[p]), fabs(y[p])) + OFF_HEARD_AMPS));
        *moves = larger(*moves, ohms * move);
    }
    return worst;
}

/* Whether an input turns on the step ahead, and not on a slow edge. */
static bool an_input_turns(const nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    nh_time t = cluster_of(c)[k].at;
    for (int w = d->watches; w < d->watches + d->watch_count; w++) {
        const nh_watch_def *f = &nh_design.watch[w];
        if (f->kind == NH_CELL && care_of(c)[f->at] > COARSE && fabs(y_of(c)[f->at] - x_of(c)[f->at]) > LEAP &&
            beyond(c, w, x_of(c), t) < 0 && beyond(c, w, y_of(c), t) >= 0)
            return true;
    }
    return false;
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
    /* The current of a coil has no time to change: what it did within a microsecond would stand between two nodes with
     * some milliohms and be read there as that of the coil. Nor has an input that turns: the gate of a transistor was
     * at 11.5 V at once, and 30 ns early. */
    if (held || !solve(c, k, after(s->at, d->coils > 0 ? JUMP : FIRST), 1, false) ||
        (an_input_turns(c, k) && !solve(c, k, after(s->at, JUMP), 1, false)))
        return;
    for (int p = d->at; p < d->at + d->nodes; p++)
        if (farads_of(c)[p] <= QUICK_FARADS)
            x[p] = y[p];
}

/* The longest step of a cluster, s: what a motor induces is a sine, and an arc is as long as its gap is wide. */
static double longest(const nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    double most = s->arcs ? ARC_SECONDS / 200 : LONGEST;
    for (int i = d->elements; s->turning && i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        if (e->kind != NH_PMSM)
            continue;
        double turns = fabs(speed_of(&motor_of(c)[e->slot], s->at)) * pairs_of(c, e, s->at) / TURN;
        most = turns * most * ANGLES > 1 ? 1 / (ANGLES * turns) : most;
    }
    return most;
}

/* Whether a regulator that has given all it can reaches its voltage on the step ahead. */
static bool arrives(const nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const double *x = x_of(c), *y = y_of(c);
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        const nh_ldo *l = (const nh_ldo *)(card_of(c) + e->card);
        const int *at = e->at;
        if (e->kind != NH_LDO)
            continue;
        int from = nh_regulator_zone(l, x[at[0]] - x[at[2]], x[at[1]] - x[at[2]]),
            to = nh_regulator_zone(l, y[at[0]] - y[at[2]], y[at[1]] - y[at[2]]);
        if (from > NH_REG_ON && to <= NH_REG_ON)
            return true;
    }
    return false;
}

/* Whether the supply of a chip goes so far on the step ahead that its inputs are above it meanwhile, see aim_tap(). */
static bool a_supply_leaps(const nh_circuit *c, int k) {
    for (int i = first_tap(k); i < past_tap(k); i++) {
        int p = nh_design.tap[i].at;
        if (nh_design.tap[i].load_count > 0 && fabs(y_of(c)[p] - x_of(c)[p]) > LEAP)
            return true;
    }
    return false;
}

/* Solves the next step of a cluster ahead, and finds out what happens on its way. */
static void go_ahead(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    int first = d->at + d->nodes + d->coils;
    double *x = x_of(c), *y = y_of(c), moves = 0, shortest = s->rings ? RINGING : FIRST, least = shortest,
           other[first - d->at + 1];
    bool tried = false;
    double most = s->turning || s->arcs ? smaller(longest(c, k), s->left) : s->left;
    if (s->corner <= s->at)
        find_corner(c, k, s->at);
    if (s->jumped)
        follow_jump(c, k);
    for (;;) {
        double h = larger(smaller(s->step, most), least);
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
        s->bent = solved && s->regulates && arrives(c, k);
        /* The curve up to there says nothing of what follows. Over the second order a third of its slope would go on
         * where the regulator gives nothing any more, and what has no load stays there. */
        if (s->bent && s->order > 1) {
            s->order = 1;
            solved = solve(c, k, end, 1, false);
        }
        double off = !solved ? 1e30 : error_of(c, k, h, &moves);
        s->rough = off > 1;
        s->there = false;
        /* A shorter step that ends at the same voltages: they are where they come to rest long before its end. Whoever
         * looks meanwhile sees the line to there, so it is not for long. */
        if (solved && off > 1 && tried && !s->rings && alike(c, k, other)) {
            s->there = h <= SETTLED;
            off = s->there ? 1 : 1e3;
        }
        tried = solved;
        memcpy(other, y + d->at, sizeof(double) * (size_t)(first - d->at));
        /* What is over within that is over before anybody looks. But the inputs of a chip look at its supply, and one
         * that waits for a line of a bus hears of it when it is at its level: on a straight line half a microsecond too
         * late. */
        double brief = !solved                ? shortest
                       : a_supply_leaps(c, k) ? smaller(shortest, JUMP)
                       : an_input_turns(c, k) ? smaller(shortest, SHARP)
                                              : shortest;
        least = smaller(least, brief);
        if (solved && h <= brief * 1.2)
            off = smaller(off, 0.5);
        if (off <= 1) {
            s->end = end;
            s->rings &= h < 10 * FIRST;
            s->step = h * (off < 0.02 ? 3 : off < 0.07 ? 2.2 : off < 0.2 ? 1.6 : off < 0.4 ? 1.25 : 1);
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
    if (!s->lasting && !s->turning && !s->arcs && s->corner == NH_NEVER && moves < smaller(d->still, NH_STILL) &&
        seconds(s->at, s->end) >= RESTFUL) {
        s->end = NH_NEVER;
        /* What flows from now on is what this step found: a load that has come on moves no volts, and takes its
         * current. */
        s->row = s->row ? 0 : nh_design.meters;
    }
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

/* The same for what happens before t. Of several changes at one moment only what they are together is solved. */
static void plan_until(nh_circuit *c, nh_time t) {
    int *line = line_of(c), left = 0;
    for (int i = 0; i < c->stale; i++)
        left += cluster_of(c)[line[i]].at >= t;
    if (left == 0) {
        plan(c);
        return;
    }
    for (int i = c->stale - 1; i >= 0 && !c->failed; i--) {
        int k = line[i];
        if (cluster_of(c)[k].at >= t)
            continue;
        c->stale--;
        for (int j = i; j < c->stale; j++)
            line[j] = line[j + 1];
        go_ahead(c, k);
    }
}

/* V s of a supply since the start. */
static double whole_at(const nh_circuit *c, int i, nh_time t) {
    const nh_tap_def *d = &nh_design.tap[i];
    double v = value_at(c, d->cluster, d->at, t),
           mean = ends_there(c, d->cluster) ? y_of(c)[d->at] : (x_of(c)[d->at] + v) / 2;
    return tap_of(c)[i].whole + mean * seconds(cluster_of(c)[d->cluster].at, t);
}

/* `measured`: this copy of it is looked at now, or -1. */
static void tell_tap(nh_circuit *c, int i, nh_time t, int measured) {
    const nh_tap_def *d = &nh_design.tap[i];
    tap_state *q = &tap_of(c)[i];
    double v = value_at(c, d->cluster, d->at, t);
    /* At the edge of the band rounding decides. */
    bool all = !q->slow || fabs(v - q->told) >= 0.999 * band_at(q, q->told);
    double since = seconds(q->told_at, t), here = seconds(cluster_of(c)[d->cluster].at, t);
    double part = here * (x_of(c)[d->at] + v) / 2, mean = since > 0 ? (q->area + part) / since : v, was = q->close;
    /* A filter need not begin its curve anew for what a supply drifts: with steps of the first order each time, one of
     * 22 ms was 6 mV wrong. */
    bool gently = fabs(v - was) < band_of(was) && fabs(mean - was) < band_of(was);
    double beside = band_of(was);
    double whole = whole_at(c, i, t);
    double long_since = seconds(q->all_at, t);
    q->close = v;
    if (since >= FIRST)
        q->leapt_at = t;
    q->told_at = t;
    q->area = -part;
    for (int j = d->loads; all && j < d->loads + d->load_count; j++)
        count_load(c, nh_design.tap_loads[j], t);
    if (all) {
        meter_tap(c, i, t);
        q->told = v;
        q->all_at = t;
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
            /* A step of the supply that came out otherwise than it was told weighs on the mean, over a nanosecond with
             * thousands of volts. The supply itself has gone no further than its band without a word. */
            x_of(c)[p] = larger(smaller(x_of(c)[p], larger(was, v) + beside), smaller(was, v) - beside);
            cluster_of(c)[k].gently = gently && (!cluster_of(c)[k].moved || cluster_of(c)[k].gently);
            cluster_of(c)[k].leant &= gently;
            cluster_of(c)[k].moved = cluster_of(c)[k].jumped = true;
        }
        if (cluster_of(c)[k].gently && !cluster_of(c)[k].quick && cluster_of(c)[k].end != NH_NEVER) {
            bring(c, k, t);
            mark(c, k);
        } else {
            /* It need not have jumped there now: a divider that a converter reads would be behind by all of it. On a
             * straight line since its last word its mean lies in the middle, after a jump at the end where it was. */
            double share = v == was ? 0 : larger(0, smaller((mean - was) / (v - was), 1)), own = x_of(c)[p];
            bool alone = !cluster_of(c)[k].asked || cluster_of(c)[k].drift > 0;
            bool several = cluster_of(c)[k].drift > 0;
            touch(c, k, t, false);
            cluster_of(c)[k].by = several || !alone ? 0 : v - own;
            cluster_of(c)[k].mover = i;
            cluster_of(c)[k].copy = p;
            cluster_of(c)[k].above = v - own;
            cluster_of(c)[k].path = whole - whole_then_of(c)[p] - own * seconds(heard_at_of(c)[p], t);
            /* Who has not heard the last word, for that was for another alone, has the whole way since the one before.
             */
            cluster_of(c)[k].drift = !alone ? 0 : own == was ? 2 * share * since : long_since;
        }
        x_of(c)[p] = v;
        whole_then_of(c)[p] = whole;
        heard_at_of(c)[p] = t;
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
    for (int i = 0; i < nh_design.clusters; i += TOGETHER) {
        if (soonest_of(c)[i / TOGETHER] > t)
            continue;
        for (int k = i, past = block_end(i); k < past && !c->failed; k++) {
            if (due[k] > t)
                continue;
            if (cluster_of(c)[k].quick)
                quicken(c, k, t);
            else
                happen(c, k, t);
        }
    }
}

/* Whatever comes before t happens first. */
static void catch_up(nh_circuit *c, nh_time t) {
    while (!c->failed) {
        plan_until(c, t);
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

static void care_for(nh_circuit *c, int k, uint8_t care) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int p = d->at; p < d->at + d->nodes + d->coils; p++)
        care_of(c)[p] = care;
}

/* Whether a capacitor of the board lies there, F at least. */
static bool stores(const nh_circuit *c, int k, double farads) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        if (e->kind == NH_CAPACITOR && ((const nh_store *)(card_of(c) + e->card))->farads >= farads)
            return true;
    }
    return false;
}

/* Whether a capacitor of the board hangs at this input, and it is no supply: then resistors charge it, and until the
 * input turns it is on its way. */
static bool is_slow_input(const nh_circuit *c, const nh_watch_def *f) {
    const nh_cluster_def *d = &nh_design.cluster[f->cluster];
    for (int i = first_tap(f->cluster); i < past_tap(f->cluster); i++)
        if (nh_design.tap[i].at == f->at)
            return false;
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        if (e->kind == NH_CAPACITOR && (e->at[0] == f->at || e->at[1] == f->at) &&
            ((const nh_store *)(card_of(c) + e->card))->farads >= QUICK_FARADS)
            return true;
    }
    return false;
}

/* What each node is needed for, from the start: a filter remembers what went before the first look. */
static void find_care(nh_circuit *c) {
    for (int w = 0; w < nh_design.watches; w++) {
        const nh_watch_def *f = &nh_design.watch[w];
        /* Behind the gate of a transistor on a board there is nobody. */
        if (f->kind == NH_CELL && !nh_design.pin[f->index].harness &&
            nh_design.part[nh_design.pin[f->index].part].watch < 0)
            continue;
        care_of(c)[f->at] = care_of(c)[f->ground] = care_of(c)[f->supply] = HEARD;
    }
    /* What converters read, and the supplies of that. */
    for (int i = 0; i < nh_design.pins; i++) {
        const nh_pin_def *d = &nh_design.pin[i];
        if ((!d->lenient && !d->measured) || d->cluster < 0)
            continue;
        const nh_cluster_def *q = &nh_design.cluster[d->cluster];
        if (q->taps == 0)
            care_for(c, d->cluster, CLOSE);
        care_of(c)[d->at] = CLOSE;
        for (int j = q->at + q->nodes + q->coils; j < q->at + q->nodes + q->coils + q->rails; j++)
            care_of(c)[nh_design.tap[nh_design.tap_of[j]].at] = CLOSE;
    }
    /* The current of a motor is what its controller measures and what turns it. With some hundredths of an ohm in it a
     * volt that is a microsecond late is an ampere, and how late it is hangs on the gates of its bridge. */
    for (int i = 0; i < nh_design.pairs; i++) {
        const nh_pair_def *d = &nh_design.pair[i];
        for (int side = 0; side < 2; side++) {
            const nh_element_def *e = &nh_design.element[d->fet[side]];
            for (int end = 0; end < 3; end++)
                care_of(c)[e->at[end]] = CLOSE;
        }
    }
    for (int i = 0; i < nh_design.elements; i++) {
        const nh_element_def *e = &nh_design.element[i];
        for (int j = 0; j < 3 && e->kind == NH_PMSM && e->cluster >= 0; j++)
            care_of(c)[e->coil + j] = CLOSE;
        /* With 60 uA into 20 nF a gate that is off by 25 mV opens 9 us late, and all that it feeds comes as late. */
        if ((e->kind == NH_NMOS || e->kind == NH_PMOS) && e->cluster >= 0 && stores(c, e->cluster, SLOW_GATE))
            care_of(c)[e->at[1]] = TIMED;
    }
    /* A capacitor that hangs on such a supply gives back a charge, which is wrong if its voltage is. */
    for (int k = 0; k < nh_design.clusters; k++) {
        const nh_cluster_def *q = &nh_design.cluster[k];
        double least = INFINITY;
        for (int j = q->at + q->nodes + q->coils; j < q->at + q->nodes + q->coils + q->rails; j++)
            if (care_of(c)[nh_design.tap[nh_design.tap_of[j]].at] == CLOSE)
                least = smaller(least, tap_of(c)[nh_design.tap_of[j]].farads * NOTABLE);
        for (int i = q->elements; i < q->elements + q->element_count; i++) {
            const nh_element_def *e = &nh_design.element[i];
            if (e->kind != NH_CAPACITOR || ((const nh_store *)(card_of(c) + e->card))->farads < least)
                continue;
            for (int end = 0; end < 2; end++)
                care_of(c)[e->at[end]] = CLOSE;
        }
    }
    /* A pump stores its charge between two supplies. What that is off by the supply gives, and one microfarad off by a
     * twentieth of 24 V is what a chip that sleeps takes in a tenth of a second. */
    for (int i = 0; i < nh_design.elements; i++) {
        const nh_element_def *e = &nh_design.element[i];
        if (e->kind != NH_CAPACITOR || e->at[0] == 0 || e->at[1] == 0 ||
            ((const nh_store *)(card_of(c) + e->card))->farads < PUMPED)
            continue;
        bool stands = false;
        for (int j = 0; j < nh_design.taps; j++)
            stands |= nh_design.tap[j].at == e->at[0] || nh_design.tap[j].at == e->at[1];
        for (int end = 0; end < 2 && stands; end++)
            if (care_of(c)[e->at[end]] == COARSE)
                care_of(c)[e->at[end]] = HEARD;
    }
    for (int w = 0; w < nh_design.watches; w++) {
        const nh_watch_def *f = &nh_design.watch[w];
        const nh_cluster_def *q = f->cluster < 0 ? NULL : &nh_design.cluster[f->cluster];
        if (f->kind == NH_CELL && q && !cluster_of(c)[f->cluster].quick &&
            ((q->taps == 0 && q->coils == 0) || is_slow_input(c, f))) {
            care_of(c)[f->at] = LONE;
            /* See LATE_STILL in plan.rs. */
            for (int p = q->at + q->nodes + q->coils; p < q->at + q->nodes + q->coils + q->rails; p++)
                if (q->still < NH_STILL)
                    tap_of(c)[nh_design.tap_of[p]].late = true;
        }
        /* The current of a regulator that starts grows with its voltage, so what is off at first is off 25 times as
         * much when the part behind it wakes up. */
        if (f->kind == NH_POWERED && q)
            care_of(c)[f->at] = TIMED;
    }
}

/* A model reads the volts of a pin that has no input for high and low. */
static void find_readers(nh_circuit *c) {
    for (int i = 0; i < nh_design.pins; i++) {
        const nh_pin_def *d = &nh_design.pin[i];
        bool reads = d->cluster >= 0;
        for (int w = 0; reads && !d->lenient && w < nh_design.watches; w++)
            reads = nh_design.watch[w].kind != NH_CELL || nh_design.watch[w].index != i;
        if (reads)
            cluster_of(c)[d->cluster].read = true;
    }
}

/* Whether a part tells microvolts apart at this pin. */
static bool is_fine(int pin) {
    const nh_pin_def *d = &nh_design.pin[pin];
    return d->measured && d->cluster >= 0 && nh_design.cluster[d->cluster].still < NH_STILL;
}
/* Such a pin, the reference of its part, and all supplies up to where they come from. */
static void find_least(nh_circuit *c) {
    cluster_state *s = cluster_of(c);
    tap_state *q = tap_of(c);
    for (int k = 0; k < nh_design.clusters; k++)
        s[k].least = LEFT;
    for (int i = 0; i < nh_design.taps; i++)
        q[i].least = LEFT;
    for (int i = 0; i < nh_design.pins; i++)
        for (int j = 0; is_fine(i) && j < nh_design.pins; j++)
            if (nh_design.pin[j].part == nh_design.pin[i].part && nh_design.pin[j].measured &&
                nh_design.pin[j].cluster >= 0)
                s[nh_design.pin[j].cluster].least =
                    smaller(s[nh_design.pin[j].cluster].least,
                            smaller(LEFT_FINE, nh_design.cluster[nh_design.pin[i].cluster].still));
    for (bool more = true; more;) {
        more = false;
        for (int i = 0; i < nh_design.taps; i++) {
            const nh_tap_def *d = &nh_design.tap[i];
            double least = LEFT;
            for (int j = d->copies; j < d->copies + d->copy_count; j++)
                least = smaller(least, s[nh_design.cluster_of[nh_design.tap_copies[j]]].least);
            more |= least < q[i].least;
            q[i].least = least;
            s[d->cluster].least = smaller(s[d->cluster].least, least);
        }
    }
}

/* S of the resistors at a node of a cluster. A supply counts as at once, and so does what something else than resistors
 * holds. */
static double way_from(const nh_circuit *c, const nh_cluster_def *d, int p) {
    if (p < d->at || p >= d->at + d->nodes)
        return INFINITY;
    double sum = 0;
    bool more = false;
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        for (int n = 0; n < TERMINALS; n++)
            more |= e->at[n] == p && e->kind != NH_RESISTOR && e->kind != NH_CAPACITOR;
        if (e->kind == NH_RESISTOR && (e->at[0] == p || e->at[1] == p))
            sum += card_of(c)[e->card];
    }
    for (int i = d->pins; i < d->pins + d->pin_count; i++)
        more |= nh_design.pin[nh_design.cluster_pins[i]].at == p;
    /* What nothing but capacitors hold stays where they leave it. */
    return sum > 0 ? sum : more ? INFINITY : 0;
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
    soonest_of(c)[nh_design.clusters / TOGETHER] = NH_NEVER;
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
        bool slow = false;
        for (int p = d->at; p < d->at + d->nodes; p++)
            farads += farads_of(c)[p];
        for (int i = d->elements; i < d->elements + d->element_count; i++) {
            const nh_element_def *e = &nh_design.element[i];
            s->lasting |= e->kind == NH_BATTERY;
            /* A contact that may draw an arc: that goes on for a millisecond, and nothing rests meanwhile. */
            slow |= e->kind == NH_SWITCH && e->limited && param_at(c, e->param + 4, 0) > 0;
            if (e->kind != NH_CAPACITOR)
                continue;
            double own = ((const nh_store *)(card_of(c) + e->card))->farads;
            farads += own;
            slow |= own > QUICK_SECONDS * way_from(c, d, e->at[0]) || own > QUICK_SECONDS * way_from(c, d, e->at[1]);
        }
        s->quick = d->taps == 0 && d->coils == 0 && farads <= QUICK_FARADS * larger(1, d->rails / QUICK_RAILS) && !slow;
        s->end = due_of(c)[k] = NH_NEVER;
        if (k % TOGETHER == 0)
            soonest_of(c)[k / TOGETHER] = NH_NEVER;
        s->source = -1;
        for (int m = d->meters; m < d->meters + d->meter_count; m++)
            if (nh_design.meter[m].kind == NH_SOURCE)
                s->source = m;
        s->step = FIRST;
        s->pace = LATEST;
        s->left = LONGEST;
        s->rings = d->coils > 0;
        find_corner(c, k, 0);
        if (d->nodes == 0)
            continue;
        if (s->quick)
            soon(c, k, 0);
        else
            mark(c, k);
    }
    find_least(c);
    find_readers(c);
    for (int i = 0; i < nh_design.taps; i++) {
        const nh_tap_def *d = &nh_design.tap[i];
        tap_state *q = &tap_of(c)[i];
        q->due = q->tell = NH_NEVER;
        q->farads = farads_of(c)[d->at];
        cluster_of(c)[d->cluster].soft = 1;
        for (int j = d->copies; j < d->copies + d->copy_count; j++)
            q->slow |= !cluster_of(c)[nh_design.cluster_of[nh_design.tap_copies[j]]].quick;
        for (int j = d->stores; j < d->stores + d->store_count; j++) {
            const nh_element_def *e = &nh_design.element[nh_design.tap_stores[j]];
            q->farads += ((const nh_store *)(card_of(c) + e->card))->farads;
        }
    }
    for (int i = 0; i < nh_design.elements; i++)
        if (nh_design.element[i].kind == NH_LDO && nh_design.element[i].cluster >= 0)
            cluster_of(c)[nh_design.element[i].cluster].regulates = true;
    find_care(c);
    for (int i = 0; i < nh_design.parts; i++)
        if (nh_design.part[i].watch < 0)
            switch_on(c, i, 0);
}

/* ----------------------------------------------------------------- changes */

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

/* The mean of a bridge goes by those of its transistors, and the level at which a regulator turns by its own. */
static void look_again(nh_circuit *c, int element) {
    for (int i = 0; i < nh_design.pairs; i++) {
        const nh_pair_def *d = &nh_design.pair[i];
        bool of = d->fet[0] == element || d->fet[1] == element || d->resistor[0] == element ||
                  d->resistor[1] == element || d->shunt == element;
        if (of && pair_of(c)[i].hertz > 0) {
            touch(c, nh_design.element[d->bridge].cluster, c->now, true);
            change_element(c, d->bridge, c->now);
        }
    }
    for (int i = 0; nh_design.element[element].kind == NH_LDO && i < nh_design.watches; i++) {
        const nh_watch_def *d = &nh_design.watch[i];
        if (d->kind == NH_ENABLE && d->index == element && d->cluster >= 0)
            touch(c, d->cluster, c->now, false);
    }
}

/* The current of a driver into a gate or out of it. When a transistor beside a coil turns decides what flows there. */
static bool moves_gate(const nh_element_def *e) {
    const nh_cluster_def *d = &nh_design.cluster[e->cluster];
    if (e->kind != NH_LOAD)
        return false;
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *f = &nh_design.element[i];
        if ((f->kind == NH_NMOS || f->kind == NH_PMOS) && f->at[1] && (f->at[1] == e->at[0] || f->at[1] == e->at[1]))
            return true;
    }
    return false;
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
    if (!hidden && !same && e->cluster >= 0) {
        cluster_state *s = &cluster_of(c)[e->cluster];
        /* The model of a motor tells a voltage behind a coil in small stairs: the curve goes on. */
        bool slight = e->behind >= 0 && param == e->param && end <= t && fabs(value - next.from) < SLIGHT_JUMP;
        if (slight && !s->quick && (s->stale || s->end != NH_NEVER)) {
            bring(c, e->cluster, t);
            mark(c, e->cluster);
        } else {
            touch(c, e->cluster, t, (e->kind != NH_LOAD && e->behind < 0) || end > t);
            /* Somebody turns a supply on, and it is there after some ns: with steps of FIRST the first microseconds
             * would see one supply before the other. A regulator takes its time, and so do the steps to where it holds.
             */
            bool comes = e->kind == NH_SUPPLY && !tuned && end <= t && !s->regulates;
            s->rings |= e->kind == NH_SWITCH || comes ||
                        (nh_design.cluster[e->cluster].coils > 0 && (e->kind == NH_BRIDGE || moves_gate(e)));
        }
    }
    if (e->kind == NH_SWITCH && e->limited && e->cluster >= 0 && !hidden && next.from >= 0.5 && value < 0.5) {
        part_contacts(c, e, t, (e->at[0] ? x_of(c)[e->at[0]] : 0) - (e->at[1] ? x_of(c)[e->at[1]] : 0));
        cluster_of(c)[e->cluster].arcs |= has_arc(c, e);
    }
    *(tuned ? &q->tuned : &q->given) = next;
    q->covered |= tuned;
    if (hidden || same)
        return;
    change_element(c, element, t);
    look_again(c, element);
}

double nh_circuit_given(const nh_circuit *c, nh_time t, int param) {
    return ramp_at(&param_of(c)[param].given, t);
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
static void look(nh_circuit *c, int k, int p, nh_time t, double left) {
    cluster_state *s = &cluster_of(c)[k];
    if (s->quick || s->stale || t <= s->at || (s->end == NH_NEVER && !s->moved))
        return;
    /* Comparators look every few microseconds. Most of the time the line is as good as the curve through its ends and
     * the point before: between them they are apart by no more than this. */
    double way = y_of(c)[p] - x_of(c)[p], h = s->end == NH_NEVER ? 0 : seconds(s->at, s->end), apart = fabs(way);
    bool moved = s->moved && (first_tap(k) == past_tap(k) || s->soft * owed(c, k, t) > left / 2);
    if (s->order > 0) {
        double bend = fabs(way - h / s->span * (x_of(c)[p] - x1_of(c)[p]));
        apart = smaller(apart, bend * h / (4 * (h + s->span)));
        /* Until t it has not turned away further from where it was going. */
        apart = smaller(apart, bend * seconds(s->at, t) / h);
    }
    if (!moved && apart < left)
        return;
    bring(c, k, t);
    mark(c, k);
}

/* A converter looks at this supply, or at what gets it from the copy at p. */
static void measure(nh_circuit *c, int i, int p, nh_time t) {
    tap_state *q = &tap_of(c)[i];
    int k = nh_design.tap[i].cluster;
    look(c, k, nh_design.tap[i].at, t, q->least);
    double v = value_at(c, k, nh_design.tap[i].at, t);
    /* Models look at their pins before there is a supply, and some never again. */
    if (fabs(v) < DEAD_VOLTS || c->failed)
        return;
    /* A filter may have heard of it, and a divider beside it not. And whoever tells microvolts apart across a
     * resistor reads one end of it here and the other where this copy counts. */
    double own = nh_design.cluster[nh_design.cluster_of[p]].still, near = own < NH_STILL ? own : q->least;
    if (fabs(v - q->close) < q->least && fabs(v - x_of(c)[p]) < near)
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

/* What a pin has, or in a quick cluster will have. */
static double read_at_rest(nh_circuit *c, nh_time t, int pin) {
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
            look(c, d->cluster, nh_design.net[d->net].at, t, cluster_of(c)[d->cluster].least);
        for (int i = q->at + q->nodes + q->coils; i < q->at + q->nodes + q->coils + q->rails; i++)
            if (draw_of(c)[i].g > LEAST_WAY_THERE)
                measure(c, nh_design.tap_of[i], i, t);
        if (cluster_of(c)[d->cluster].quick && due_of(c)[d->cluster] <= t + DELAY)
            quicken(c, d->cluster, t);
        plan(c);
    }
    return nh_circuit_volts(c, t, d->net);
}

double nh_circuit_read(nh_circuit *c, nh_time t, int pin) {
    double v = read_at_rest(c, t, pin);
    const nh_pin_def *d = pin < 0 || pin >= nh_design.pins ? NULL : &nh_design.pin[pin];
    return d && d->cluster >= 0 && cluster_of(c)[d->cluster].quick && !c->failed
               ? on_its_way(c, d->cluster, nh_design.net[d->net].at, t)
               : v;
}

/* Volts of a cluster for each of its supply, if it only divides that between ground and it, and else 1. */
static double divides(const nh_circuit *c, int k, double v) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    double supply = x_of(c)[d->at + d->nodes + d->coils];
    bool plain = d->rails == 1 && d->tie_count == 0 && fabs(supply) > fabs(v);
    for (int i = d->elements; plain && i < d->elements + d->element_count; i++)
        plain = nh_design.element[i].kind == NH_RESISTOR || nh_design.element[i].kind == NH_CAPACITOR;
    for (int i = d->pins; plain && i < d->pins + d->pin_count; i++) {
        const pin_state *p = &pin_of(c)[nh_design.cluster_pins[i]];
        plain = p->out == NH_Z && p->pull == NH_Z && p->guard == 0;
    }
    return plain ? fabs(v / supply) : 1;
}

/* V by which what is read there may be off, as long as nobody looks: the step, and the supply that has not been told.
 */
static double doubt_of(const nh_circuit *c, int k, double v) {
    const cluster_state *s = &cluster_of(c)[k];
    double share = divides(c, k, v);
    return (s->quick ? 0 : OFF_FINE + OFF_FINE_SHARE * fabs(v)) + 2 * share * band_of(share > 0 ? v / share : 0);
}

/* V that the supplies of a cluster may be off if a pin in it is to be heard of when it has moved by so many `volts`;
 * not more than 0 if that is too little to be told from the errors of the steps. */
static double tight_for(const nh_circuit *c, int k, double v, double volts) {
    double own = cluster_of(c)[k].quick ? 0 : OFF_TIMED + OFF_TIMED_SHARE * fabs(v);
    return (volts / 2 - own) / (2 * divides(c, k, v));
}

bool nh_circuit_is_small(void) {
    return true;
}

/* What nobody hears may be off by a twentieth, but not where a promise is about it: from the start, for a supply
 * without a load stays where it was left. */
void nh_circuit_look_at(nh_circuit *c, int net) {
    if (net < 0) {
        memset(care_of(c), COARSE, (size_t)nh_design.positions * sizeof *care_of(c));
        find_care(c);
        return;
    }
    if (net >= nh_design.nets || nh_design.net[net].cluster < 0)
        return;
    uint8_t *care = &care_of(c)[nh_design.net[net].at];
    if (*care < HEARD)
        *care = HEARD;
}

bool nh_circuit_eye(nh_circuit *c, nh_time t, int pin, double volts) {
    const nh_pin_def *d = &nh_design.pin[pin];
    if (d->cluster < 0)
        return true;
    double v = read_at_rest(c, t, pin);
    if (c->failed)
        return false;
    pin_state *q = &pin_of(c)[pin];
    cluster_state *s = &cluster_of(c)[d->cluster];
    double tight = 0, seen = s->quick ? on_its_way(c, d->cluster, nh_design.net[d->net].at, t) : v;
    /* It is there already for the circuit and not yet for who has just read it: nothing would move any more. */
    if (fabs(seen - v) >= volts / 2)
        return false;
    if (!(volts >= 2 * doubt_of(c, d->cluster, v))) {
        tight = tight_for(c, d->cluster, v, volts);
        if (!(tight >= LEFT))
            return false;
    }
    /* The step ahead was made for nobody, and between its ends is a line: who waits at an input that charges a
     * capacitor would hear of it 50 us late. */
    if (!s->quick && !s->stale && s->end != NH_NEVER && (s->eyed == 0 || (tight > 0 && !s->exact))) {
        bring(c, d->cluster, t);
        mark(c, d->cluster);
    }
    if (q->by == 0) {
        eyed_of(c)[c->eyes++] = pin;
        s->eyed++;
    }
    bool before = q->tight > 0;
    q->tight = tight;
    if (tight > 0) {
        s->exact |= !s->quick;
        tighten(c);
        const nh_cluster_def *k = &nh_design.cluster[d->cluster];
        for (int i = k->at + k->nodes + k->coils; i < k->at + k->nodes + k->coils + k->rails; i++) {
            int tap = nh_design.tap_of[i], from = nh_design.tap[tap].cluster;
            if (!cluster_of(c)[from].stale) {
                aim_tap(c, from, tap, t);
                set_due(c, from, next_of(c, from));
            }
        }
    } else if (before) {
        tighten(c);
    }
    q->from = seen;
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
double nh_circuit_amps(nh_circuit *c, nh_time t, int param) {
    if (param < 0 || param >= nh_design.params)
        return 0;
    int element = nh_design.param_element[param];
    const nh_element_def *e = &nh_design.element[element];
    if (e->cluster < 0) {
        double p[PARAMS] = {0};
        for (int i = e->param; i < nh_design.params && nh_design.param_element[i] == element; i++)
            p[i - e->param] = param_at(c, i, t);
        nh_about how = {.warmer = ramp_at(&c->ambient, t) - 25};
        return nh_flow_in_ground((nh_element_kind)e->kind, p, &how);
    }
    double v[TERMINALS] = {0};
    for (int i = 0; i < TERMINALS; i++)
        v[i] = e->at[i] ? value_at(c, e->cluster, e->at[i], t) : 0;
    const double *card = card_of(c) + e->card;
    double coil = e->coil < 0 ? 0 : value_at(c, e->cluster, e->coil, t);
    switch ((nh_element_kind)e->kind) {
    case NH_INDUCTOR:
        heard_of(c)[e->coil] = true;
        return coil;
    case NH_RESISTOR:
        cluster_of(c)[e->cluster].felt = nh_design.cluster[e->cluster].coils > 0;
        /* An amplifier hears through it. Of 10 kohm with a tenth of a volt a twentieth of the 2.5 V at both ends is all
         * there is. */
        for (int i = 0; i < 2; i++)
            if (care_of(c)[e->at[i]] < CLOSE)
                care_of(c)[e->at[i]] = CLOSE;
        return nh_flow(NH_RESISTOR, card, v);
    case NH_PMSM:
    case NH_DCMOTOR:
        return coil;
    case NH_BRIDGE:
        return bridge_flow(c, t, e, v);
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
    bool size = m < nh_design.cluster[k].meters + nh_design.cluster[k].magnitudes;
    double dt = seconds(s->counted, t), now = reading_of(c)[s->row + m];
    if (s->end == NH_NEVER || s->stale)
        return sum + (size ? fabs(now) : now) * dt;
    double then = reading_of(c)[(s->row ? 0 : nh_design.meters) + m];
    double until = s->order > 0 ? now + (then - now) * dt / seconds(s->at, s->end) : then;
    now = s->order > 0 ? now : then;
    return sum + dt * (size ? size_of(now, until) : (now + until) / 2);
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

/* V s since the last reset. */
static double held(const nh_circuit *c, int net, nh_time t) {
    const net_state *n = &net_of(c)[net];
    int k = nh_design.net[net].cluster, p = nh_design.net[net].at;
    double now = nh_circuit_volts(c, t, net), was = k < 0 || cluster_of(c)[k].quick ? now : x_of(c)[p];
    if (k >= 0 && !cluster_of(c)[k].quick && ends_there(c, k))
        was = now = y_of(c)[p];
    return n->integral + (was + now) / 2 * seconds(n->counted, t);
}

double nh_circuit_volt_seconds(nh_circuit *c, nh_time t, int pin) {
    int net = nh_design.pin[pin].net;
    if (net < 0 || nh_design.net[net].cluster < 0)
        return 0;
    read_at_rest(c, t, pin);
    double sum = net_of(c)[net].integral_ever + held(c, net, t);
    int at = nh_design.net[net].at, copy = moved_by_of(c)[at];
    if (cluster_of(c)[nh_design.net[net].cluster].quick && copy > 0)
        sum += passes_of(c)[at] * (whole_at(c, nh_design.tap_of[copy], t) - whole_then_of(c)[copy] -
                                   x_of(c)[copy] * seconds(heard_at_of(c)[copy], t));
    return sum;
}

void nh_circuit_reset_stats(nh_circuit *c, nh_time t) {
    catch_up(c, t);
    c->began = t;
    for (int m = 0; m < nh_design.meters; m++)
        before_of(c)[m] = nh_design.meter[m].kind <= NH_IDLE ? sum_of(c, m, t) : 0;
    for (int i = 0; i < nh_design.nets; i++) {
        net_state *n = &net_of(c)[i];
        n->min = n->max = nh_circuit_volts(c, t, i);
        n->integral_ever += held(c, i, t);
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

/* The average that has not ended yet, A, or 0 while it is too short for one: a current that never changes again has no
 * other. */
static double open_average(const nh_circuit *c, int i, nh_time t) {
    const tap_state *q = &tap_of(c)[i];
    return t < q->opened || t - q->opened < AVERAGE ? 0 : taken_until(q, t) / seconds(q->opened, t);
}

nh_left nh_circuit_left(const nh_circuit *c, nh_time t) {
    for (int i = 0; !c->left.there && i < nh_design.taps; i++) {
        int net = nh_design.net_of[nh_design.tap[i].at];
        double amps = open_average(c, i, t);
        if (net >= 0 && amps > range_of(c)[net].amps)
            return (nh_left){true, true, net, t, amps};
    }
    return c->left;
}

double nh_circuit_taken(const nh_circuit *c, nh_time t, int net) {
    for (int i = 0; i < nh_design.taps; i++)
        if (nh_design.net_of[nh_design.tap[i].at] == net)
            return larger(tap_of(c)[i].most, open_average(c, i, t));
    return NAN;
}

void nh_circuit_stats(const nh_circuit *c, nh_time t, nh_net_stats *nets, nh_pin_stats *pins, nh_part_stats *parts,
                      nh_supply_stats *supply) {
    for (int i = 0; nets && i < nh_design.nets; i++) {
        const net_state *n = &net_of(c)[i];
        double v = nh_circuit_volts(c, t, i);
        nets[i] = (nh_net_stats){.min = smaller(n->min, v),
                                 .max = larger(n->max, v),
                                 .volt_seconds = held(c, i, t),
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

/* What a transistor bears the full run says: the steps are too coarse here for that. */
int nh_circuit_strained(void) {
    return 0;
}

void nh_circuit_strains(const nh_circuit *c, nh_time t, nh_strain *out) {
    (void)c, (void)t, (void)out;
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

/* ------------------------------------------------------ bridges and motors */

bool nh_circuit_half(nh_circuit *c, nh_time t, int high, int low, const nh_half *how) {
    int pair = pair_at(high);
    if (!is_sane(how)) {
        fail(c, "%s is told to switch with values that make no sense", nh_design.pin[high].name);
        return false;
    }
    bool off = how->hertz == 0;
    if (pair < 0 || nh_design.pair[pair].pin[1] != low || (!off && !has_mean(c, pair, t, how)))
        return false;
    catch_up(c, t);
    if (c->failed || !part_of(c)[nh_design.pin[high].part].on)
        return false;
    const nh_pair_def *d = &nh_design.pair[pair];
    const nh_element_def *e = &nh_design.element[d->bridge];
    nh_half *now = &pair_of(c)[pair], next = off ? (nh_half){0} : *how;
    nh_duo duo;
    if (!off && !make_duo(c, e, t, how, &duo))
        return false;
    if (!memcmp(now, &next, sizeof next))
        return true;
    /* Another share is a kink in the current of the coil and no jump. */
    bool goes_on = !off && now->hertz > 0;
    touch(c, e->cluster, t, !goes_on);
    if (!off && now->hertz == 0)
        begin_even(c, d, how);
    *now = next;
    for (int side = 0; side < 2 && !goes_on; side++)
        refresh(c, d->fet[side], t);
    change_element(c, d->bridge, t);
    return true;
}

bool nh_circuit_half_now(const nh_circuit *c, nh_time t, int high, nh_half_now *now) {
    int pair = pair_at(high);
    *now = (nh_half_now){0};
    if (pair < 0 || pair_of(c)[pair].hertz == 0)
        return false;
    look_at_pair(c, t, pair, now);
    return true;
}

void nh_circuit_turn(nh_circuit *c, nh_time t, int param, double angle, double speed, double acceleration) {
    const nh_element_def *e = motor_named(c, param);
    if (!e || e->cluster < 0)
        return;
    if (!is_number(angle) || !is_number(speed) || !is_number(acceleration)) {
        fail(c, "a motor cannot turn at %g rad/s", speed);
        return;
    }
    catch_up(c, t);
    motor_state *q = &motor_of(c)[e->slot];
    cluster_state *s = &cluster_of(c)[e->cluster];
    double was = speed_of(q, t);
    motor_state next = {t, angle, speed, acceleration, 0};
    if (c->failed || (speed == 0 && acceleration == 0 && was == 0 && fabs(angle_of(q, t) - angle) < 1e-9))
        return;
    if (fabs(speed - was) * param_at(c, e->param + 2, t) < SLIGHT_JUMP && s->end != NH_NEVER) {
        /* What a shaft with some inertia induces has corners at most, and too slight ones to begin anew. */
        bring(c, e->cluster, t);
        mark(c, e->cluster);
    } else {
        touch(c, e->cluster, t, true);
    }
    next.impulse = q->impulse;
    *q = next;
    s->turning = false;
    const nh_cluster_def *d = &nh_design.cluster[e->cluster];
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *o = &nh_design.element[i];
        if (o->kind != NH_PMSM && o->kind != NH_DCMOTOR)
            continue;
        const motor_state *m = &motor_of(c)[o->slot];
        s->turning |= m->speed != 0 || m->acceleration != 0;
    }
    refresh(c, nh_design.param_element[param], t);
}

double nh_circuit_torque(const nh_circuit *c, nh_time t, int param) {
    if (param < 0 || param >= nh_design.params)
        return 0;
    const nh_element_def *e = &nh_design.element[nh_design.param_element[param]];
    return (e->kind != NH_PMSM && e->kind != NH_DCMOTOR) || e->cluster < 0 ? 0 : torque_at(c, e, t);
}

double nh_circuit_impulse(nh_circuit *c, nh_time t, int param) {
    const nh_element_def *e = motor_named(c, param);
    if (!e || e->cluster < 0)
        return 0;
    catch_up(c, t);
    if (c->failed)
        return 0;
    motor_state *q = &motor_of(c)[e->slot];
    nh_time at = cluster_of(c)[e->cluster].at;
    double sum = q->impulse + seconds(at, t) * (torque_at(c, e, at) + torque_at(c, e, t)) / 2;
    /* Part of that is counted again when the step under way is over. */
    q->impulse -= sum;
    return sum;
}

void nh_circuit_every_pulse(nh_circuit *c, nh_time t) {
    (void)t;
    fail(c, "the small form of a board knows its bridges by the mean of their pulses only");
}
