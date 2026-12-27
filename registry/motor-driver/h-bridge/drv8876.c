/* TI DRV8876, SLVSDS7B. Its trip level is given as at least 3.5 A and 5.5 A typically.
 *
 * Not in here: the turn-off when the chip is too hot (the check of the ratings tells of that), the
 * slopes of the outputs, the error of the current mirror. In its mode of two half
 * bridges each retries by its own clock. */
#include "h_bridge.h"
#include "model/flying/flying.h"

/* A larger sister defines these six and reads this file. */
#ifndef MIRROR
#define MIRROR 1e-3 /* amperes out of IPROPI for each through a transistor to ground */
#define TRIP_AMPS 5.5
#define DELAY (650 * NH_NS)
#define DEAD (300 * NH_NS)
#define BLANK (1700 * NH_NS) /* with the deglitch time */
#define MODEL drv8876_model
#endif
#define SENSES (1600 * NH_NS) /* tDELAY, from closing the transistor to its current at the pin */
#define SETTLES NH_MS
#define PUMP_LEAST 2.25         /* V of VCP above VM, VCPUV */
#define WEAK_LOOK (100 * NH_US) /* until the pump is looked at again */
/* A source that never rests keeps the simulation from taking long steps. */
#define SAME_VOLTS 1e-3
#define SAME_AMPS 0.5e-6 /* out of IPROPI: half a milliampere in the motor */

static double share(nh_part *p) {
    double seen = nh_volts(p, PIN_IPROPI), limit = nh_volts(p, PIN_VREF);
    return limit > 0.01 ? seen / limit : seen > 0.01 ? 1 : 0;
}

static const kind KIND = {
    .legs = {{ELEM_H1_CLOSED, ELEM_L1_CLOSED, PIN_OUT1, PIN_VM, PIN_PGND},
             {ELEM_H2_CLOSED, ELEM_L2_CLOSED, PIN_OUT2, PIN_VM, PIN_PGND}},
    .delay = DELAY,
    .dead = DEAD,
    .blank = BLANK,
    .off = 25 * NH_US,
    .look = 10 * NH_US,
    .trip = TRIP_AMPS,
    .deglitch = 3 * NH_US,
    .retry = 2 * NH_MS,
    .share = share,
};

/* What the pins say and no `kind`: that has the address of a function, and a state goes on in another program. */
typedef struct drv {
    bool cycle, latches;
    bridge b[2];
    bool powered, awake, halves, phase;
    nh_time wakes_at, sleeps_at;
    bool low[2];
    nh_time low_since[2];
    bool weak; /* the pump */
    flying flying;
    double top, mirror; /* what the sources at VREF and IPROPI are set to */
    ignored ignored;
} drv;

static const char *const WHY[] = {0, "it sleeps", "it is off after an overcurrent, until it has slept"};

static void rails(nh_part *p, drv *s, bool on) {
    nh_load(p, PIN_VM, on ? 3e-3 : 0.75e-6);
    nh_tune(p, ELEM_PUMP_VOLTS, 0);
    if (on)
        flying_begin(p, &s->flying, ELEM_LIFT_VOLTS);
    else
        flying_end(p, &s->flying, ELEM_LIFT_VOLTS);
    nh_tune(p, ELEM_THREE_VOLTS, on ? 5.0 * 44 / 200 : 0);
    nh_tune(p, ELEM_FOUR_VOLTS, on ? 5.0 * 136 / 204 : 0);
}

static void all_off(nh_part *p, drv *s) {
    bridge_off(p, &KIND, &s->b[0]);
    s->b[1] = s->b[0];
    s->awake = false;
    s->wakes_at = s->sleeps_at = 0;
    s->low[0] = s->low[1] = s->weak = false;
    s->mirror = 0;
    nh_tune(p, ELEM_MIRROR_AMPS, 0);
}

/* What stands at PMODE and IMODE counts once, when the chip wakes. */
static void set_up(nh_part *p, drv *s) {
    double mode = nh_volts(p, PIN_PMODE), response = nh_volts(p, PIN_IMODE);
    s->halves = mode > 0.8 && mode < 1.35;
    s->phase = mode <= 0.8;
    s->cycle = response > 0.6 && response < 2.2;
    s->latches = response > 1.5;
}

/* The second is used when the half bridges go their own ways. */
static void kinds(const drv *s, kind k[2]) {
    k[0] = KIND;
    k[0].cycle = s->cycle;
    if (s->latches)
        k[0].retry = 0;
    if (s->halves)
        k[0].share = 0;
    k[1] = k[0];
    if (s->halves) {
        k[1].legs[0] = KIND.legs[1];
        k[0].legs[1].out = k[1].legs[1].out = NONE;
    }
}

static double mirrored(nh_part *p, drv *s) {
    double amps = 0;
    for (int i = 0; i < 2; i++) {
        const leg *l = &KIND.legs[i];
        uint8_t is = s->halves ? s->b[i].is[0] : s->b[0].is[i];
        if ((is == LOW) != s->low[i])
            s->low_since[i] = nh_now(p);
        s->low[i] = is == LOW;
        if (is == LOW && nh_now(p) >= s->low_since[i] + SENSES)
            amps += fmax((nh_volts(p, l->out) - nh_volts(p, l->bottom)) / nh_param(p, PARAM_LOW_OHMS), 0);
    }
    return amps * MIRROR;
}

/* Follows what a source has to give, but not every microvolt of it. */
static void follow(nh_part *p, int param, double *is, double wanted, double same) {
    if (fabs(wanted - *is) < same && (wanted != 0 || *is == 0))
        return;
    *is = wanted;
    nh_tune(p, param, wanted);
}

/* [7.3.4.2]: without the pump all transistors are off. */
static bool pump_fails(nh_part *p, drv *s) {
    double above = nh_volts(p, PIN_VCP) - nh_volts(p, PIN_VM);
    bool weak = above < PUMP_LEAST;
    if (weak && !s->weak)
        nh_note(p, "VCP is %.1f V above VM: the outputs are off below %.2f V", above, PUMP_LEAST);
    return s->weak = weak;
}

static void go_on(nh_part *p, drv *s) {
    nh_time now = nh_now(p), next = NH_NEVER;
    if (!s->powered)
        return;
    if (nh_level(p, PIN_NSLEEP)) {
        s->sleeps_at = 0;
        if (!s->awake && !s->wakes_at) {
            s->wakes_at = now + SETTLES;
            rails(p, s, true);
        } else if (!s->awake && now >= s->wakes_at) {
            s->awake = true;
            set_up(p, s);
        }
    } else if (s->awake && !s->sleeps_at) {
        s->sleeps_at = now + SETTLES;
    } else if (!s->awake || now >= s->sleeps_at) {
        all_off(p, s);
        rails(p, s, false);
    }
    /* After the lift, which may have come just now: the next look is 4 us later. */
    if (s->flying.at != FLYING_DONE) {
        next = flying_look(p, &s->flying, ELEM_LIFT_VOLTS, PIN_CPL, "CPH and CPL");
        if (s->flying.good)
            nh_tune(p, ELEM_PUMP_VOLTS, 5);
    }
    if (s->awake) {
        bool one = nh_level(p, PIN_EN_IN1), two = nh_level(p, PIN_PH_IN2), fault, weak = pump_fails(p, s);
        kind k[2];
        kinds(s, k);
        if (s->halves) {
            bridge_ask(p, &k[0], &s->b[0], weak ? OFF : one ? HIGH : LOW, OFF);
            bridge_ask(p, &k[1], &s->b[1], weak ? OFF : two ? HIGH : LOW, OFF);
            next = earlier(next, earlier(bridge_step(p, &k[0], &s->b[0]), bridge_step(p, &k[1], &s->b[1])));
        } else {
            if (weak)
                bridge_ask(p, &k[0], &s->b[0], OFF, OFF);
            else if (s->phase)
                bridge_ask(p, &k[0], &s->b[0], one && two ? HIGH : LOW, one && !two ? HIGH : LOW);
            else
                bridge_ask(p, &k[0], &s->b[0],
                           one   ? (two ? LOW : HIGH)
                           : two ? LOW
                                 : OFF,
                           two   ? (one ? LOW : HIGH)
                           : one ? LOW
                                 : OFF);
            next = earlier(next, bridge_step(p, &k[0], &s->b[0]));
        }
        if (weak)
            next = earlier(next, now + WEAK_LOOK);
        fault = weak || s->b[0].shorted || s->b[1].shorted || (s->cycle && s->b[0].chopping);
        nh_drive(p, PIN_NFAULT, fault ? NH_LOW : NH_Z);
        follow(p, ELEM_MIRROR_AMPS, &s->mirror, mirrored(p, s), SAME_AMPS);
        follow(p, ELEM_TOP_VOLTS, &s->top, fmax(nh_volts(p, PIN_VREF), 0), SAME_VOLTS);
        if (s->sleeps_at)
            next = earlier(next, s->sleeps_at);
    } else {
        nh_drive(p, PIN_NFAULT, NH_Z);
        if (s->wakes_at)
            next = earlier(next, s->wakes_at);
    }
    bool one = nh_level(p, PIN_EN_IN1), two = nh_level(p, PIN_PH_IN2), stuck = s->latches && s->awake;
    stuck = stuck && (s->b[0].shorted || s->b[1].shorted);
    bool asks = s->phase ? one : one != two;
    next = earlier(next, ignored_ask(p, &s->ignored, asks, !nh_level(p, PIN_NSLEEP) ? 1 : stuck ? 2 : 0, WHY));
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    drv *s = state;
    *s = (drv){.powered = on};
    all_off(p, s);
    nh_drive(p, PIN_NFAULT, NH_Z);
    if (!on)
        return;
    static const int DOWN[] = {PIN_NSLEEP, PIN_EN_IN1, PIN_PH_IN2};
    for (unsigned i = 0; i < sizeof DOWN / sizeof *DOWN; i++)
        nh_pull(p, DOWN[i], NH_LOW);
    rails(p, s, false);
    go_on(p, s);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    go_on(p, state);
}

const nh_model MODEL = {.name = "drv8876", .state_size = sizeof(drv), .power = power, .wake = wake, .edge = edge};
