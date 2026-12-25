/* A field-effect transistor as a circuit element does whatever its typical curve says.
 * This says what the piece on the board may do instead: its threshold lies anywhere between
 * `least` and `most`, and its gate stands `highest`, either way.
 *
 * Neither voltage nor current between drain and source: it is in a line of a signal, held at one level from both
 * sides, and nothing depends on whether it conducts. A gate at 5 V rests like that on a bus of 3.3 V.
 *
 * Nor where the source moves along, as in a source follower or before an amplifier that measures the current: the piece
 * with the highest threshold conducts there, too. Whether that is so, a transistor finds out by itself. It lowers its
 * threshold by TRIAL for a while: how far the source follows, and how much more current comes, say how far the source
 * falls once no current flows, and so how much there is at most for a gate that needs more.
 *
 * The file of a part defines TRANSISTORS and includes this one. All voltages there are
 * positive, also for a P-channel transistor. */
#include <math.h>

#include "nh_model.h"

typedef struct limits {
    int element, vto, typical, drain, gate, source;
    double sign, highest, least, most;
} limits;

#define N_CHANNEL(element, drain, gate, source, highest, least, most)                                                  \
    { ELEMENT_##element, ELEM_##element##_VTO, PARAM_##element##_VTO, drain, gate, source, 1, highest, least, most }
#define P_CHANNEL(element, drain, gate, source, highest, least, most)                                                  \
    { ELEMENT_##element, ELEM_##element##_VTO, PARAM_##element##_VTO, drain, gate, source, -1, highest, least, most }

static const limits PIECES[] = {TRANSISTORS};
enum { COUNT = sizeof PIECES / sizeof *PIECES };

/* An edge, however slow, is no rest. The intervals differ, and none is a multiple of a
 * usual switching period: a gate that is switched is seen at another moment each time. */
static const nh_time INTERVALS[] = {10007013 * NH_NS, 11003019 * NH_NS, 9001037 * NH_NS};
#define RESTS 2
#define SAME_VOLTS 0.02
#define TRIAL 0.002 /* V; the source of a follower is seen to jump by four times that for a microsecond */
#define TRIALS 3    /* of a gate that never stands still enough to say */
/* What a transistor with a load shows: voltage while it is closed, current while it conducts. Two
 * levels of 3.3 V differ by less, and a pull-up of a signal gives more. */
#define LOAD_VOLTS 0.3
#define LOAD_AMPS 50e-6
/* The first look at a gate that a supply rises with. */
#define SOON (101 * NH_US)

typedef struct gate {
    double volts[COUNT];
    uint8_t rests[COUNT]; /* intervals in which it has stayed there */
    enum { UNKNOWN, LOWERED, RAISED, FOLLOWS, STANDS } source[COUNT];
    uint8_t trials[COUNT];
    double before[COUNT], fell[COUNT], amps[COUNT], more[COUNT]; /* V and A, in a trial */
    uint8_t turn;
} gate;

static double drive(nh_part *p, const limits *l) {
    return l->sign * (nh_volts(p, l->gate) - nh_volts(p, l->source));
}

static bool loaded(nh_part *p, const limits *l) {
    double volts = nh_volts(p, l->drain) - nh_volts(p, l->source);
    return fabs(volts) > LOAD_VOLTS || fabs(nh_amps(p, l->element)) > LOAD_AMPS;
}

/* One step of the trial at each look. */
static void try_source(nh_part *p, gate *g, int i, double volts) {
    const limits *l = &PIECES[i];
    double typical = nh_param(p, l->typical), amps = fabs(nh_amps(p, l->element));
    if (g->source[i] == UNKNOWN) {
        g->before[i] = volts;
        g->amps[i] = amps;
        nh_tune(p, l->vto, typical - TRIAL);
        g->source[i] = LOWERED;
    } else if (g->source[i] == LOWERED) {
        g->fell[i] = volts;
        g->more[i] = amps;
        nh_tune(p, l->vto, typical);
        g->source[i] = RAISED;
    } else if (g->source[i] == RAISED) {
        /* What drifts evenly drops out. */
        double fell = (g->before[i] + volts) / 2 - g->fell[i], more = g->more[i] - (g->amps[i] + amps) / 2;
        double most = more > 0 ? volts + amps * fell / more : INFINITY;
        bool still = fabs(volts - g->before[i]) < TRIAL / 4;
        g->source[i] = fell > TRIAL / 4 && most > l->most ? FOLLOWS : STANDS;
        if (!still && ++g->trials[i] < TRIALS)
            g->source[i] = UNKNOWN;
        else if (!still)
            g->source[i] = STANDS;
    }
}

static void forget_source(nh_part *p, gate *g, int i) {
    if (g->source[i] == LOWERED)
        nh_tune(p, PIECES[i].vto, nh_param(p, PIECES[i].typical));
    g->source[i] = UNKNOWN;
    g->trials[i] = 0;
}

static void look(nh_part *p, gate *g, int i) {
    const limits *l = &PIECES[i];
    double volts = drive(p, l), change = volts - g->volts[i];
    bool between = volts > l->least && volts < l->most;
    bool same = change < SAME_VOLTS && change > -SAME_VOLTS;
    g->volts[i] = volts;
    g->rests[i] = !between || !same ? 0 : g->rests[i] < RESTS ? g->rests[i] + 1 : RESTS;
    if (volts > l->highest || volts < -l->highest)
        nh_fault(p, "%.1f V between gate and source: more than %.0f V break the oxide", l->sign * volts, l->highest);
    if (!g->rests[i])
        forget_source(p, g, i);
    else if (loaded(p, l) || g->source[i] == LOWERED)
        try_source(p, g, i, volts);
    if (g->rests[i] == RESTS && g->source[i] == STANDS && loaded(p, l))
        nh_fault(p,
                 "the gate rests at %.2f V: the threshold is anywhere from %.2f V to %.2f V, so one piece is on there "
                 "and another off",
                 l->sign * volts, l->sign * l->least, l->sign * l->most);
}

static void power(nh_part *p, void *state, bool on) {
    gate *g = state;
    if (!on)
        return;
    for (int i = 0; i < COUNT; i++)
        g->volts[i] = drive(p, &PIECES[i]);
    nh_wake_at(p, nh_now(p) + SOON);
}

static void wake(nh_part *p, void *state) {
    gate *g = state;
    for (int i = 0; i < COUNT; i++)
        look(p, g, i);
    g->turn = (uint8_t)((g->turn + 1) % 3);
    nh_wake_at(p, nh_now(p) + INTERVALS[g->turn]);
}

const nh_model gate_model = {
    .name = "gate",
    .state_size = sizeof(gate),
    .power = power,
    .wake = wake,
};
