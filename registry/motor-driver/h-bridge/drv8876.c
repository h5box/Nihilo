/* TI DRV8876, SLVSDS7B. Its trip level is given as at least 3.5 A and 5.5 A typically.
 *
 * Not in here: the turn-off when the chip is too hot (the check of the ratings tells of that), the
 * slopes of the outputs, the charge pump, the error of the current mirror. In its mode of two half
 * bridges each retries by its own clock. */
#include "h_bridge.h"

#define MIRROR 1e-3           /* amperes out of IPROPI for each through a transistor to ground */
#define SENSES (1600 * NH_NS) /* tDELAY, from closing the transistor to its current at the pin */
#define SETTLES NH_MS

static double share(nh_part *p) {
    double seen = nh_volts(p, PIN_IPROPI), limit = nh_volts(p, PIN_VREF);
    return limit > 0.01 ? seen / limit : seen > 0.01 ? 1 : 0;
}

static const kind KIND = {
    .legs = {{ELEM_H1_CLOSED, ELEM_L1_CLOSED, PIN_OUT1, PIN_VM, PIN_PGND},
             {ELEM_H2_CLOSED, ELEM_L2_CLOSED, PIN_OUT2, PIN_VM, PIN_PGND}},
    .delay = 650 * NH_NS,
    .dead = 300 * NH_NS,
    .blank = 1700 * NH_NS, /* with the deglitch time */
    .off = 25 * NH_US,
    .look = 10 * NH_US,
    .trip = 5.5,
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
    ignored ignored;
} drv;

static const char *const WHY[] = {0, "it sleeps", "it is off after an overcurrent, until it has slept"};

static void rails(nh_part *p, bool on) {
    nh_load(p, PIN_VM, on ? 3e-3 : 0.75e-6);
    nh_tune(p, ELEM_PUMP_VOLTS, on ? 5 : 0);
    nh_tune(p, ELEM_THREE_VOLTS, on ? 5.0 * 44 / 200 : 0);
    nh_tune(p, ELEM_FOUR_VOLTS, on ? 5.0 * 136 / 204 : 0);
}

static void all_off(nh_part *p, drv *s) {
    bridge_off(p, &KIND, &s->b[0]);
    s->b[1] = s->b[0];
    s->awake = false;
    s->wakes_at = s->sleeps_at = 0;
    s->low[0] = s->low[1] = false;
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

static void go_on(nh_part *p, drv *s) {
    nh_time now = nh_now(p), next = NH_NEVER;
    if (!s->powered)
        return;
    if (nh_level(p, PIN_NSLEEP)) {
        s->sleeps_at = 0;
        if (!s->awake && !s->wakes_at) {
            s->wakes_at = now + SETTLES;
            rails(p, true);
        } else if (!s->awake && now >= s->wakes_at) {
            s->awake = true;
            set_up(p, s);
        }
    } else if (s->awake && !s->sleeps_at) {
        s->sleeps_at = now + SETTLES;
    } else if (!s->awake || now >= s->sleeps_at) {
        all_off(p, s);
        rails(p, false);
    }
    if (s->awake) {
        bool one = nh_level(p, PIN_EN_IN1), two = nh_level(p, PIN_PH_IN2), fault;
        kind k[2];
        kinds(s, k);
        if (s->halves) {
            bridge_ask(p, &k[0], &s->b[0], one ? HIGH : LOW, OFF);
            bridge_ask(p, &k[1], &s->b[1], two ? HIGH : LOW, OFF);
            next = earlier(bridge_step(p, &k[0], &s->b[0]), bridge_step(p, &k[1], &s->b[1]));
        } else {
            if (s->phase)
                bridge_ask(p, &k[0], &s->b[0], one && two ? HIGH : LOW, one && !two ? HIGH : LOW);
            else
                bridge_ask(p, &k[0], &s->b[0],
                           one   ? (two ? LOW : HIGH)
                           : two ? LOW
                                 : OFF,
                           two   ? (one ? LOW : HIGH)
                           : one ? LOW
                                 : OFF);
            next = bridge_step(p, &k[0], &s->b[0]);
        }
        fault = s->b[0].shorted || s->b[1].shorted || (s->cycle && s->b[0].chopping);
        nh_drive(p, PIN_NFAULT, fault ? NH_LOW : NH_Z);
        nh_tune(p, ELEM_MIRROR_AMPS, mirrored(p, s));
        nh_tune(p, ELEM_TOP_VOLTS, fmax(nh_volts(p, PIN_VREF), 0));
        if (s->sleeps_at)
            next = earlier(next, s->sleeps_at);
    } else {
        nh_drive(p, PIN_NFAULT, NH_Z);
        if (s->wakes_at)
            next = s->wakes_at;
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
    rails(p, false);
    go_on(p, s);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    go_on(p, state);
}

const nh_model drv8876_model = {
    .name = "drv8876", .state_size = sizeof(drv), .power = power, .wake = wake, .edge = edge};
