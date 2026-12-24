/* NXP TJA1021, after its data sheet rev. 7, figure 3 and tables 4, 7 and 8, typical times.
 *
 * Characters that come as transfers pass from TXD to LIN and from LIN to RXD, what comes as edges does so edge
 * by edge. The slopes on the wire are not made, only their delay. */
#include "nh_model.h"

#define NORMAL_AFTER (5 * NH_US)
#define SLEEP_AFTER (5 * NH_US)
#define DOMINANT_MOST (55 * NH_MS)
#define REMOTE (80 * NH_US)
#define LOCAL (30 * NH_US)
#define WEAK 4.4 /* V at VBAT, below which nothing is sent */

typedef enum { STARTED, NORMAL, SLEEPS, STANDBY } mode;

typedef struct transceiver {
    mode mode;
    bool local;             /* WAKE_N has done it */
    bool silent;            /* TXD was low when it should not, and has to go high first */
    bool showing;           /* the request to wake, at RXD */
    nh_time change;         /* of the mode, when SLP_N stays as it is */
    nh_time follows, hears; /* LIN goes where TXD is, RXD where LIN is */
    nh_time tired;          /* TXD was low for too long */
    nh_time pressed;        /* WAKE_N was low for long enough */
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
    nh_drive(p, PIN_INH, t->mode == SLEEPS ? NH_Z : NH_HIGH);
    nh_tune(p, ELEM_SLAVE_OHMS, t->mode == SLEEPS ? 160e3 : 30e3);
    nh_tune(p, ELEM_LOCAL_CLOSED, t->mode == STANDBY && t->local);
    /* What flows from VBAT to LIN is in the circuit. */
    nh_load(p, PIN_VBAT, t->mode == SLEEPS ? 7e-6 : t->mode != NORMAL ? 450e-6 : low ? 1.6e-3 : 800e-6);
}

static void ask(nh_part *p, const transceiver *t) {
    const nh_time all[] = {t->change, t->follows, t->hears, t->tired, t->pressed};
    nh_time next = NH_NEVER;
    for (int i = 0; i < 5; i++)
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

static void power(nh_part *p, void *state, bool on) {
    transceiver *t = state;
    if (!on)
        return;
    t->pressed = NH_NEVER;
    t->dominant = nh_level(p, PIN_LIN) ? NH_NEVER : nh_now(p);
    nh_pull(p, PIN_SLP_N, NH_LOW);
    nh_pull(p, PIN_TXD, NH_LOW);
    nh_pull(p, PIN_WAKE_N, NH_HIGH);
    enter(p, t, STARTED);
}

static void wakes(nh_part *p, transceiver *t, bool local) {
    t->local = local;
    t->showing = true;
    enter(p, t, STANDBY);
}

static void wake(nh_part *p, void *state) {
    transceiver *t = state;
    nh_time now = nh_now(p);
    if (t->pressed <= now) {
        t->pressed = NH_NEVER;
        if (t->mode == SLEEPS)
            wakes(p, t, true);
    }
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
        nh_note(p, "TXD was low for 55 ms: LIN is let go until it is high again");
        join(p, t);
        show(p, t);
    }
    if (t->change <= now)
        enter(p, t, nh_level(p, PIN_SLP_N) ? NORMAL : SLEEPS);
    ask(p, t);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    transceiver *t = state;
    nh_time now = nh_now(p);
    switch (pin) {
    case PIN_SLP_N:
        t->change = high == (t->mode == NORMAL) || (!high && t->mode != NORMAL)
                        ? NH_NEVER
                        : now + (high ? NORMAL_AFTER : SLEEP_AFTER);
        if (high && t->mode == STANDBY) {
            t->local = t->showing = false;
            show(p, t);
        }
        break;
    case PIN_TXD:
        if (t->mode != NORMAL)
            break;
        if (!high && !t->silent && nh_volts(p, PIN_VBAT) < WEAK) {
            t->silent = true;
            join(p, t);
        }
        t->tired = high || t->silent ? NH_NEVER : now + DOMINANT_MOST;
        t->follows = now + ticks(nh_param(p, PARAM_SEND));
        break;
    case PIN_LIN:
        if (t->mode == NORMAL)
            t->hears = now + ticks(nh_param(p, PARAM_RECEIVE));
        else if (t->mode == SLEEPS && high && t->dominant != NH_NEVER && now - t->dominant >= REMOTE)
            wakes(p, t, false);
        t->dominant = high ? NH_NEVER : now;
        break;
    case PIN_WAKE_N:
        t->pressed = high ? NH_NEVER : now + LOCAL;
        break;
    default:
        break;
    }
    ask(p, t);
}

const nh_model tja1021 = {
    .name = "tja1021",
    .state_size = sizeof(transceiver),
    .power = power,
    .wake = wake,
    .edge = edge,
};
