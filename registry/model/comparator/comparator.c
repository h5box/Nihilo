/* Comparators whose numbers stand in the package. The model looks at its inputs, for a comparator cannot wait for an
 * edge: a slow input is expected at the time where its last slope leads, and looked at then and once half-way before;
 * one that rests, every LONGEST. So a jump out of rest is seen up to LONGEST late, which comes on top of the delay of
 * the part. While a change of the output is on its way, it looks every SHORTEST: an input that goes back within the
 * delay leaves the output as it was. Where the circuit tells when a voltage has moved, it does not look at all while
 * its inputs are far from where they switch. Two inputs that are too high are told of when the supply no longer rises:
 * while a board comes on they often are for a moment, and nobody looks at the output then.
 *
 * Pins: OUT1 IN1P IN1N, or OUTA INAP INAN and B, or 1 to 4; an output is `open-drain` or `output`. Parameters: `slow`
 * and `fast`, the delays with a hardly enough difference and with a large one (more than `plenty`); `headroom`, how far
 * below the supply the inputs work, below 0 for those that go beyond it; `inside`, the hysteresis: how much further
 * apart the inputs are when it goes up than when it goes down; `quiet`, the supply current. The stimulus `offset` is
 * the error at the inputs of all channels.
 *
 * Left out: the input currents, which are those of the pins (`leakage`), noise, and that a comparator with a slow input
 * and no positive feedback chatters. */
#include "nh_model.h"

static const struct {
    int plus, minus, out;
} channels[] = {
#ifdef PIN_OUTA
    {PIN_INAP, PIN_INAN, PIN_OUTA}, {PIN_INBP, PIN_INBN, PIN_OUTB},
#else
    {PIN_IN1P, PIN_IN1N, PIN_OUT1},
#endif
#ifdef PIN_OUT4
    {PIN_IN2P, PIN_IN2N, PIN_OUT2}, {PIN_IN3P, PIN_IN3N, PIN_OUT3}, {PIN_IN4P, PIN_IN4N, PIN_OUT4},
#endif
};
#define CHANNELS ((int)(sizeof channels / sizeof channels[0]))

#define SHORTEST (200 * NH_NS)
#define LONGEST (5 * NH_US)
/* Estimates: a supply that has been within a hundredth of its highest value for so long has come up. */
#define COMES_UP (100 * NH_US)
#define RISES 1.01

typedef struct comparator {
    struct {
        double last;    /* how far the inputs are past where the output changes, V */
        nh_time change; /* when the output follows; NH_NEVER: it has */
        bool high, wants, noted;
    } of[CHANNELS];
    nh_time looked;
    double highest; /* the supply, V */
    nh_time is_up;  /* since then it has not risen */
} comparator;

static double size(double x) {
    return x < 0 ? -x : x;
}

/* Whether somebody else says when anything can change. Three voltages that all move by less than half the way between
 * two of them leave the order of those two as it is. */
static bool can_rest(nh_part *p, const comparator *c, double range) {
    double supply = 1e30;
    for (int i = 0; i < CHANNELS; i++) {
        double plus = nh_volts(p, channels[i].plus), minus = nh_volts(p, channels[i].minus);
        double lower = plus < minus ? plus : minus, apart = size(c->of[i].last);
        double room = size(range - lower), half = (apart < room ? apart : room) / 2;
        /* Both at one net never leave each other, and nothing is to be seen there. */
        if (plus != minus && (c->of[i].change != NH_NEVER || !nh_call_when(p, channels[i].plus, half) ||
                              !nh_call_when(p, channels[i].minus, half)))
            return false;
        supply = plus != minus && room / 2 < supply ? room / 2 : supply;
    }
    return supply == 1e30 || nh_call_when(p, PIN_VCC, supply);
}

static void look(nh_part *p, comparator *c, bool first) {
    nh_time now = nh_now(p), next = LONGEST;
    double supply = nh_volts(p, PIN_VCC), range = supply - nh_param(p, PARAM_HEADROOM);
    double elapsed = (double)(now - c->looked);
    if (first || supply > RISES * c->highest) {
        c->highest = supply;
        c->is_up = now + COMES_UP;
    }
    bool untold = false;
    for (int i = 0; i < CHANNELS; i++) {
        double plus = nh_volts(p, channels[i].plus), minus = nh_volts(p, channels[i].minus);
        double apart = plus - minus + nh_stimulus(p, STIM_OFFSET), half_way = nh_param(p, PARAM_INSIDE) / 2;
        /* It goes up half the hysteresis above, and down half of it below. */
        double above = first ? apart : c->of[i].wants ? apart + half_way : apart - half_way;
        double moved = above - c->of[i].last;
        c->of[i].last = above;
        bool both = plus > range && minus > range;
        bool tells = both && !c->of[i].noted && plus != minus;
        if (tells && now >= c->is_up)
            nh_note(p, "both inputs of channel %d are above %.2f V, where this comparator does not work", i + 1, range);
        untold |= tells && now < c->is_up;
        c->of[i].noted = both && (c->of[i].noted || now >= c->is_up);
        bool wants = both ? false : above == 0 ? c->of[i].wants : above > 0;
        if (first) {
            c->of[i].high = c->of[i].wants = wants;
            c->of[i].change = NH_NEVER;
            nh_drive(p, channels[i].out, wants ? NH_HIGH : NH_LOW);
            continue;
        }
        if (wants != c->of[i].wants) {
            c->of[i].wants = wants;
            /* From now on the other end of the hysteresis counts. */
            c->of[i].last = wants ? apart + half_way : apart - half_way;
            bool plenty = size(apart) > nh_param(p, PARAM_PLENTY);
            c->of[i].change = wants == c->of[i].high
                                  ? NH_NEVER
                                  : now + (nh_time)(1e12 * nh_param(p, plenty ? PARAM_FAST : PARAM_SLOW));
        } else if (moved * above < 0 && elapsed > 0) {
            double half = elapsed * above / -moved / 2;
            next = half < (double)next ? (nh_time)half : next;
        }
        /* Only now, with the inputs of this moment: what has gone back in the meantime takes its change with it. */
        if (c->of[i].change <= now) {
            c->of[i].change = NH_NEVER;
            c->of[i].high = c->of[i].wants;
            nh_drive(p, channels[i].out, c->of[i].high ? NH_HIGH : NH_LOW);
        } else if (c->of[i].change != NH_NEVER) {
            next = next < SHORTEST ? next : SHORTEST;
        }
    }
    c->looked = now;
    next = now + (next < SHORTEST ? SHORTEST : next);
    for (int i = 0; i < CHANNELS; i++)
        next = c->of[i].change < next ? c->of[i].change : next;
    bool rests = !first && can_rest(p, c, range);
    nh_wake_at(p, !rests ? next : untold ? c->is_up : NH_NEVER);
}

static void wake(nh_part *p, void *state) {
    look(p, state, false);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    nh_load(p, PIN_VCC, nh_param(p, PARAM_QUIET));
    look(p, state, true);
}

/* The offset has changed. */
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    look(p, state, false);
}

const nh_model comparator_model = {
    .name = "comparator",
    .state_size = sizeof(comparator),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
