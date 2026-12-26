/* TPS25940A: an electronic fuse that limits the current until it is too hot, and tries again. Typical values of
 * SLVSDJ0E. */
#include "nh_model.h"

#define TICK (50 * NH_US)
#define ON_DELAY (100 * NH_US)
#define DELAY_FACTOR 150e3 /* s for each farad at DVDT */
#define DEGLITCH (540 * NH_US)
#define GOOD_FACTOR 3.5e6 /* s for each farad, if that is longer */

#define PROBE_AMPS 5e-6
#define LIMIT_FACTOR 89e3
#define LEAST_OHMS 16.9e3
#define MOST_OHMS 150e3
#define SHORT_AMPS 0.67
#define OPEN_AMPS 0.45
#define SLEEP_AMPS 0.67
#define FAST_FACTOR 1.5
#define FAST_AMPS 0.375

#define REVERSE_VOLTS -66e-3
#define FORWARD_VOLTS 100e-3
#define MONITOR_GAIN 52.3e-6
#define MONITOR_AMPS 0.8e-6

#define ON_OHMS 42e-3
#define TARGET_VOLTS 30.0 /* `volts` of the element */
#define RAMP_AMPS 1e-6
#define RAMP_GAIN 12.0
#define OPEN_SLOPE 30e3 /* V/s */
#define OWN_FARADS 100e-12

#define SHUTDOWN_VOLTS 0.47
#define RUN_AMPS 199e-6
#define REST_AMPS 95e-6 /* with DEVSLP high */
#define SHUTDOWN_AMPS 15e-6
#define LEAK_AMPS 13e-6 /* into OUT while it is off, at 18 V */

/* Figure 7-31 at 25 C: 100 W last 0.5 ms, 50 W 1.2 ms, 20 W 10 ms, 10 W 0.1 s, 7 W 0.4 s, 5.5 W for ever. */
#define HOT 160.0
#define COOL 148.0
#define RETRY (128 * NH_MS)
static const double THETA[4] = {1.5, 4, 7.5, 11.3}, TAU[4] = {0.5e-3, 5e-3, 60e-3, 0.6};

typedef enum phase { IDLE, WAITING, MEASURED, RISING, RUNNING, TOO_HOT } phase;

typedef struct breaker_state {
    phase phase;
    nh_time until; /* the end of WAITING, MEASURED or the rest */
    nh_time last;
    nh_time better; /* since then PGOOD has been due to change */
    double farads;
    double set;     /* amperes, by the resistor at ILIM */
    double warm[4]; /* K above the ambience */
    double amps;
    bool outside; /* a capacitor sits at DVDT */
    bool reversed, limited, good;
} breaker_state;

static nh_time after(double seconds) {
    return (nh_time)(seconds * (double)NH_S);
}

static double limit(nh_part *p) {
    double ohms = nh_volts(p, PIN_ILIM) / PROBE_AMPS;
    if (ohms > 0.98 * LEAST_OHMS && ohms < 1.02 * MOST_OHMS)
        return LIMIT_FACTOR / ohms;
    nh_fault(p, "%.1f kohm at ILIM set no limit between 0.59 and 5.3 A", ohms / 1e3);
    return ohms < LEAST_OHMS ? SHORT_AMPS : OPEN_AMPS;
}

static void enter(nh_part *p, breaker_state *s, phase phase, nh_time wait) {
    bool on = phase == RISING || phase == RUNNING, off = phase == IDLE || phase == TOO_HOT;
    s->phase = phase;
    s->until = nh_now(p) + wait;
    nh_tune(p, ELEM_ON_VOLTS, on ? 2 : 0);
    nh_tune(p, ELEM_EMPTY_CLOSED, off);
    nh_tune(p, ELEM_CHARGE_AMPS, off ? 0 : RAMP_AMPS);
    nh_tune(p, ELEM_PROBE_AMPS, phase == IDLE || phase == TOO_HOT ? 0 : PROBE_AMPS);
    if (!on)
        s->limited = false;
}

/* The breaker is closed. An ldo at its limit has a voltage across it that says nothing about the current. */
static void run(nh_part *p, breaker_state *s, double ahead) {
    double most = nh_level(p, PIN_DEVSLP) ? SLEEP_AMPS : s->set, fast = FAST_FACTOR * most + FAST_AMPS;
    double now = s->limited ? most : fast;
    s->amps = ahead <= 0 ? 0 : ahead / ON_OHMS < now ? ahead / ON_OHMS : now;
    /* Between the two its amplifier is quick enough. */
    s->limited = s->phase == RISING || s->amps > most || (s->limited && s->amps > 0.98 * most);
    if (s->limited && s->amps > most)
        s->amps = most;
    nh_tune(p, ELEM_PASS_LIMIT, s->limited ? most : fast);
}

static double heat(nh_part *p, breaker_state *s, double watts) {
    double passed = (double)(nh_now(p) - s->last) / (double)NH_S, celsius = nh_ambient(p);
    s->last = nh_now(p);
    for (int i = 0; i < 4; i++) {
        /* The implicit step is stable however long it is. */
        s->warm[i] = (s->warm[i] + passed / TAU[i] * THETA[i] * watts) / (1 + passed / TAU[i]);
        celsius += s->warm[i];
    }
    return celsius;
}

static void step(nh_part *p, breaker_state *s) {
    nh_time now = nh_now(p);
    double in = nh_volts(p, PIN_IN), ahead = in - nh_volts(p, PIN_OUT);
    double celsius = heat(p, s, s->phase >= RISING && s->phase != TOO_HOT ? ahead * s->amps : 0);
    s->amps = 0;
    bool reversed = !nh_level(p, PIN_DEVSLP) && ahead < (s->reversed ? FORWARD_VOLTS : REVERSE_VOLTS);
    if (reversed != s->reversed && s->phase == RUNNING)
        nh_tune(p, ELEM_ON_VOLTS, reversed ? 0 : 2);
    s->reversed = reversed && s->phase == RUNNING;
    if (!nh_level(p, PIN_EN_UVLO) || nh_level(p, PIN_OVP)) {
        if (s->phase != IDLE)
            enter(p, s, IDLE, 0);
        return;
    }
    switch (s->phase) {
    case IDLE:
        enter(p, s, WAITING, ON_DELAY);
        break;
    case WAITING:
        if (now < s->until)
            break;
        /* What the current of the pin has done so far says how large the capacitor is. */
        double pin = nh_volts(p, PIN_DVDT);
        s->farads = RAMP_AMPS * (double)ON_DELAY / (double)NH_S / (pin > 1e-6 ? pin : 1e-6);
        s->outside = s->farads > 2 * OWN_FARADS;
        s->set = limit(p);
        enter(p, s, MEASURED, s->outside ? after(DELAY_FACTOR * s->farads) : 0);
        break;
    case MEASURED:
        if (now < s->until)
            break;
        double slope = s->outside ? RAMP_GAIN * RAMP_AMPS / s->farads : OPEN_SLOPE;
        nh_tune(p, ELEM_PASS_SOFT_START, TARGET_VOLTS / slope);
        nh_tune(p, ELEM_PASS_LIMIT, s->set);
        enter(p, s, RISING, 0);
        s->limited = true;
        break;
    case RISING:
    case RUNNING:
        if (!s->reversed)
            run(p, s, ahead);
        if (celsius >= HOT) {
            nh_note(p, "the die has %.0f C: it opens and tries again after it has cooled", celsius);
            enter(p, s, TOO_HOT, RETRY);
        } else if (s->phase == RISING && ahead < 1.02 * ON_OHMS * s->set) {
            nh_tune(p, ELEM_PASS_SOFT_START, 1e-6); /* only once */
            enter(p, s, RUNNING, 0);
        }
        break;
    case TOO_HOT:
        if (celsius > COOL)
            s->until = now + RETRY;
        else if (now >= s->until)
            enter(p, s, WAITING, ON_DELAY);
        break;
    }
}

static void tell(nh_part *p, breaker_state *s) {
    nh_time now = nh_now(p), wait = after(GOOD_FACTOR * (s->outside ? s->farads : 0));
    bool good = s->phase == RUNNING && nh_level(p, PIN_PGTH);
    if (good == s->good)
        s->better = now;
    if (now - s->better >= (good && wait > DEGLITCH ? wait : DEGLITCH))
        s->good = good;
    nh_drive(p, PIN_PGOOD, s->good ? NH_Z : NH_LOW);
    nh_drive(p, PIN_FLT, s->phase == IDLE || s->phase == TOO_HOT || s->reversed ? NH_LOW : NH_Z);
}

static void tick(nh_part *p, breaker_state *s) {
    step(p, s);
    bool sleeps = nh_level(p, PIN_DEVSLP), on = s->phase == RUNNING && !s->reversed;
    nh_tune(p, ELEM_LEAK_AMPS, s->phase == RISING || s->phase == RUNNING ? 0 : LEAK_AMPS);
    nh_tune(p, ELEM_SELF_AMPS,
            nh_volts(p, PIN_EN_UVLO) < SHUTDOWN_VOLTS ? SHUTDOWN_AMPS
            : sleeps                                  ? REST_AMPS
                                                      : RUN_AMPS);
    nh_tune(p, ELEM_MONITOR_AMPS, on && !sleeps ? MONITOR_AMPS + MONITOR_GAIN * s->amps : 0);
    tell(p, s);
    nh_wake_at(p, nh_now(p) + TICK);
}

static void power(nh_part *p, void *state, bool on) {
    breaker_state *s = state;
    if (!on) {
        nh_tune(p, ELEM_SELF_AMPS, SHUTDOWN_AMPS);
        nh_tune(p, ELEM_LEAK_AMPS, LEAK_AMPS);
        return;
    }
    *s = (breaker_state){.last = nh_now(p), .better = nh_now(p)};
    enter(p, s, IDLE, 0);
    tick(p, s);
}

static void wake(nh_part *p, void *state) {
    tick(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    tick(p, state);
}

const nh_model breaker = {
    .name = "breaker",
    .state_size = sizeof(breaker_state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
