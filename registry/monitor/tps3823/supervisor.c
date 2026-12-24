/* A chip that watches a supply: RESET is low until the supply has been above its threshold for a
 * while, goes low with it, on request at MR, and when WDI has not moved for too long.
 *
 * The threshold is the `supply` of the behaviour, so this model is on while the supply is good.
 * RESET is held low by the switch `low`, which is closed without the model too. A part without MR or
 * WDI leaves the pin out. */
#include "nh_model.h"

typedef struct supervisor {
    nh_time release; /* when RESET goes high; NH_NEVER while that is not in sight */
    nh_time bite;    /* when the watchdog has waited too long */
    nh_time swing;   /* when the oscillator behind WDI turns */
    bool swung;
    bool low; /* RESET */
} supervisor;

static nh_time seconds(double s) {
    return (nh_time)(s * (double)NH_S);
}

static void plan(nh_part *p, const supervisor *s) {
    nh_time t = s->release < s->bite ? s->release : s->bite;
    nh_wake_at(p, t < s->swing ? t : s->swing);
}

static void assert_reset(nh_part *p, supervisor *s) {
    nh_drive(p, PIN_RESET, NH_LOW);
    nh_tune(p, ELEM_LOW_CLOSED, 1);
    s->release = nh_now(p) + seconds(nh_stimulus(p, STIM_DELAY));
    s->bite = NH_NEVER;
    s->low = true;
}

static void feed(nh_part *p, supervisor *s) {
#ifdef PIN_WDI
    if (!s->low)
        s->bite = nh_now(p) + seconds(nh_stimulus(p, STIM_TIMEOUT));
#else
    (void)p, (void)s;
#endif
}

static void power(nh_part *p, void *state, bool on) {
    supervisor *s = state;
    if (!on)
        return;
    s->swing = NH_NEVER;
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
    (void)high;
#ifdef PIN_MR
    if (pin == PIN_MR) {
        assert_reset(p, s);
        if (!high)
            s->release = NH_NEVER;
    }
#endif
#ifdef PIN_WDI
    if (pin == PIN_WDI)
        feed(p, s);
#endif
    (void)pin;
    plan(p, s);
}

const nh_model supervisor_model = {
    .name = "supervisor",
    .state_size = sizeof(supervisor),
    .power = power,
    .wake = wake,
    .edge = edge,
};
