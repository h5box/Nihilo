/* LIN transceivers with one pin that wakes them and sends them to sleep, and no other.
 *
 * Characters that come as transfers pass from TXD to LIN and from LIN to RXD, what comes as edges does so edge
 * by edge. The slopes on the wire are not made, only their delay. */
#if !defined PIN_SLP_N
#define PIN_SLP_N PIN_EN
#endif
#if !defined PIN_VBAT
#define PIN_VBAT PIN_VSUP
#endif
#include "nh_model.h"

typedef enum { NORMAL, SLEEPS, STANDBY } mode;

typedef struct transceiver {
    mode mode;
    bool silent;            /* TXD was low when it should not, and has to go high first */
    bool showing;           /* the request to wake, at RXD */
    nh_time change;         /* of the mode, when SLP_N stays as it is */
    nh_time follows, hears; /* LIN goes where TXD is, RXD where LIN is */
    nh_time tired;          /* TXD was low for too long */
    nh_time dominant;       /* since when LIN is low, or NH_NEVER */
} transceiver;

static nh_time ticks(double seconds) {
    return (nh_time)(seconds * 1e12 + 0.5);
}

/* nh_pass() lets go of the pin it leads to, so both wires are told anew afterwards. */
static void join(nh_part *p, transceiver *t) {
    bool sends = t->mode == NORMAL && !t->silent;
    nh_time through = ticks(nh_param(p, PARAM_SEND)), back = ticks(nh_param(p, PARAM_RECEIVE));
    nh_pass(p, PORT_LINE, PORT_BUS, through, sends);
    /* Who sends hears himself. */
    nh_pass(p, PORT_LINE, PORT_TELLS, through + back, sends);
    nh_pass(p, PORT_BUS, PORT_TELLS, back, t->mode == NORMAL);
}

static void tell(nh_part *p, const transceiver *t) {
    nh_drive(p, PIN_RXD, t->showing || (t->mode == NORMAL && !nh_level(p, PIN_LIN)) ? NH_LOW : NH_Z);
}

static void show(nh_part *p, transceiver *t) {
    bool low = t->mode == NORMAL && !t->silent && !nh_level(p, PIN_TXD);
    nh_drive(p, PIN_LIN, low ? NH_LOW : NH_Z);
    tell(p, t);
    nh_tune(p, ELEM_SLAVE_OHMS, nh_param(p, t->mode == SLEEPS ? PARAM_SLAVE_ASLEEP : PARAM_SLAVE_AWAKE));
    /* What flows from VBAT to LIN is in the circuit. */
    nh_load(p, PIN_VBAT,
            nh_param(p, t->mode == SLEEPS    ? PARAM_AMPS_SLEEP
                        : t->mode == STANDBY ? PARAM_AMPS_STANDBY
                        : low                ? PARAM_AMPS_DOMINANT
                                             : PARAM_AMPS_RECESSIVE));
}

static void ask(nh_part *p, const transceiver *t) {
    const nh_time all[] = {t->change, t->follows, t->hears, t->tired};
    nh_time next = NH_NEVER;
    for (int i = 0; i < 4; i++)
        next = all[i] < next ? all[i] : next;
    nh_wake_at(p, next);
}

static void enter(nh_part *p, transceiver *t, mode m) {
    t->mode = m;
    t->change = t->follows = t->hears = t->tired = NH_NEVER;
    t->silent = m == NORMAL && !nh_level(p, PIN_TXD);
    join(p, t);
    show(p, t);
}

static void wakes(nh_part *p, transceiver *t) {
    t->showing = true;
    enter(p, t, STANDBY);
}

static nh_time change(nh_part *p, bool high) {
    return nh_now(p) + ticks(nh_param(p, high ? PARAM_NORMAL_AFTER : PARAM_SLEEP_AFTER));
}

static void power(nh_part *p, void *state, bool on) {
    transceiver *t = state;
    if (!on)
        return;
    t->dominant = nh_level(p, PIN_LIN) ? NH_NEVER : nh_now(p);
    nh_pull(p, PIN_SLP_N, NH_LOW);
    nh_pull(p, PIN_TXD, NH_LOW);
    if (nh_param(p, PARAM_WAITS) > 0)
        wakes(p, t);
    else
        enter(p, t, SLEEPS);
    if (nh_level(p, PIN_SLP_N))
        t->change = change(p, true);
    ask(p, t);
}

static void wake(nh_part *p, void *state) {
    transceiver *t = state;
    nh_time now = nh_now(p);
    if (t->follows <= now) {
        t->follows = NH_NEVER;
        if (nh_level(p, PIN_TXD) && t->silent) {
            t->silent = false;
            join(p, t);
        }
        show(p, t);
    }
    if (t->hears <= now) {
        t->hears = NH_NEVER;
        /* Not LIN: a character on its way through may be there, of which TXD shows nothing. */
        tell(p, t);
    }
    if (t->tired <= now) {
        t->tired = NH_NEVER;
        t->silent = true;
        nh_note(p, "TXD was low for %g ms: LIN is let go until it is high again", 1e3 * nh_param(p, PARAM_TIMEOUT));
        join(p, t);
        show(p, t);
    }
    if (t->change <= now) {
        t->showing = false;
        enter(p, t, nh_level(p, PIN_SLP_N) ? NORMAL : SLEEPS);
    }
    ask(p, t);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    transceiver *t = state;
    nh_time now = nh_now(p);
    switch (pin) {
    case PIN_SLP_N:
        t->change = high == (t->mode == NORMAL) || (!high && t->mode != NORMAL) ? NH_NEVER : change(p, high);
        break;
    case PIN_TXD:
        if (t->mode != NORMAL)
            break;
        t->tired =
            high || t->silent || nh_param(p, PARAM_TIMEOUT) <= 0 ? NH_NEVER : now + ticks(nh_param(p, PARAM_TIMEOUT));
        t->follows = now + ticks(nh_param(p, PARAM_SEND));
        break;
    case PIN_LIN:
        if (t->mode == NORMAL)
            t->hears = now + ticks(nh_param(p, PARAM_RECEIVE));
        else if (t->mode == SLEEPS && high && t->dominant != NH_NEVER &&
                 now - t->dominant >= ticks(nh_param(p, PARAM_REMOTE)))
            wakes(p, t);
        t->dominant = high ? NH_NEVER : now;
        break;
    default:
        break;
    }
    ask(p, t);
}

const nh_model lin_model = {
    .name = "lin",
    .state_size = sizeof(transceiver),
    .power = power,
    .wake = wake,
    .edge = edge,
};
