/* A chip that watches a supply: RESET is low until the supply has been above its threshold for a
 * while, goes low with it, on request at MR, and when WDI has not gone low for too long. A pulse at WDI,
 * up and down, while RESET is low keeps it there until the supply has been away.
 *
 * The threshold is the `supply` of the behaviour, so this model is on while the supply is good.
 * RESET is held low by the switch `low`, which is closed without the model too. A part without MR or
 * WDI leaves the pin out. */
#include "nh_model.h"

typedef struct supervisor {
    nh_time release; /* when RESET goes high; NH_NEVER while that is not in sight */
    nh_time bite;    /* when the watchdog has waited too long */
    nh_time swing;   /* when the oscillator behind WDI turns */
    nh_time probe;   /* the next step of telling an open WDI from a driven one */
    bool swung;
    bool low;                           /* RESET */
    bool rose;                          /* WDI, since RESET is low */
    bool stuck;                         /* RESET stays low */
    enum { QUIET, AGAINST, BACK } step; /* of the probe */
} supervisor;

static nh_time seconds(double s) {
    return (nh_time)(s * (double)NH_S);
}

static void plan(nh_part *p, const supervisor *s) {
    nh_time t = s->release < s->bite ? s->release : s->bite;
    t = t < s->swing ? t : s->swing;
    nh_wake_at(p, t < s->probe ? t : s->probe);
}

static void assert_reset(nh_part *p, supervisor *s) {
    nh_drive(p, PIN_RESET, NH_LOW);
    nh_tune(p, ELEM_LOW_CLOSED, 1);
    s->release = s->stuck ? NH_NEVER : nh_now(p) + seconds(nh_stimulus(p, STIM_DELAY));
    s->bite = NH_NEVER;
    s->low = true;
    s->rose = false;
    s->probe = NH_NEVER;
    s->step = QUIET;
}

static void feed(nh_part *p, supervisor *s) {
#ifdef PIN_WDI
    if (!s->low)
        s->bite = nh_now(p) + seconds(nh_stimulus(p, STIM_TIMEOUT));
#else
    (void)p, (void)s;
#endif
}

#ifdef PIN_WDI
/* Its own 40 kohm move the capacitance of an open pin in less than this. */
#define PROBE (10 * NH_US)

static void stick(nh_part *p, supervisor *s) {
    if (!s->stuck)
        nh_note(p, "a pulse at WDI while RESET is low keeps RESET low from now on");
    s->stuck = true;
    s->release = NH_NEVER;
}

/* A pin that is let go of rises by the oscillator, which is no pulse. So it pulls against what has risen: who holds it
 * is driven. What has gone low by then is either open and comes back with the oscillator, or a short pulse has ended.
 */
static void probe(nh_part *p, supervisor *s) {
    bool high = nh_level(p, PIN_WDI);
    s->probe = NH_NEVER;
    if (s->step == AGAINST) {
        nh_pull(p, PIN_WDI, NH_HIGH);
        s->rose = high;
        s->step = high ? QUIET : BACK;
        if (!high)
            s->probe = nh_now(p) + PROBE;
        return;
    }
    s->step = QUIET;
    if (!high)
        stick(p, s);
}

static void moved(nh_part *p, supervisor *s, bool high) {
    if (!s->low) {
        if (!high)
            feed(p, s);
        return;
    }
    if (s->step != QUIET)
        return;
    if (!high) {
        if (s->rose)
            stick(p, s);
    } else if (s->swung) {
        nh_pull(p, PIN_WDI, NH_LOW);
        s->step = AGAINST;
        s->probe = nh_now(p) + PROBE;
    } else {
        s->rose = true;
    }
}
#endif

static void power(nh_part *p, void *state, bool on) {
    supervisor *s = state;
    if (!on)
        return;
    s->swing = NH_NEVER;
    s->swung = false;
    s->stuck = false;
    assert_reset(p, s);
#ifdef PIN_MR
    if (!nh_level(p, PIN_MR))
        s->release = NH_NEVER;
#endif
#ifdef PIN_WDI
    nh_pull(p, PIN_WDI, NH_LOW);
    s->swing = nh_now(p) + 500 * NH_MS;
#endif
    plan(p, s);
}

static void wake(nh_part *p, void *state) {
    supervisor *s = state;
    nh_time now = nh_now(p);
    if (s->release <= now) {
        s->release = NH_NEVER;
        s->low = false;
        nh_tune(p, ELEM_LOW_CLOSED, 0);
        nh_drive(p, PIN_RESET, NH_HIGH);
        feed(p, s);
    }
    if (s->bite <= now) {
        nh_note(p, "the watchdog has waited too long and resets");
        assert_reset(p, s);
    }
#ifdef PIN_WDI
    /* Through its own 40 kohm, so that only a pin that nobody drives follows and feeds the dog. */
    if (s->probe <= now)
        probe(p, s);
    if (s->swing <= now && s->step != QUIET)
        s->swing = now + PROBE;
    if (s->swing <= now) {
        s->swung = !s->swung;
        nh_pull(p, PIN_WDI, s->swung ? NH_HIGH : NH_LOW);
        s->swing = now + (s->swung ? 440 : 60) * NH_MS;
    }
#endif
    plan(p, s);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    supervisor *s = state;
#ifdef PIN_MR
    if (pin == PIN_MR) {
        assert_reset(p, s);
        if (!high)
            s->release = NH_NEVER;
    }
#endif
#ifdef PIN_WDI
    if (pin == PIN_WDI)
        moved(p, s, high);
#endif
    (void)pin, (void)high;
    plan(p, s);
}

const nh_model supervisor_model = {
    .name = "supervisor",
    .state_size = sizeof(supervisor),
    .power = power,
    .wake = wake,
    .edge = edge,
};
