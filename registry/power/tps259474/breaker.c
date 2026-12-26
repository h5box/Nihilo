/* An electronic circuit breaker: waits, lets the output rise, watches current and voltages,
 * and stays open once it has tripped. */
#include "nh_math.h"
#include "nh_model.h"

#include <math.h>

#define TICK (50 * NH_US)
#define ON_DELAY (100 * NH_US)

#define SHUTDOWN_VOLTS 0.45 /* at EN_UVLO: forgets that it has tripped */
#define REVERSE_VOLTS -29.3e-3
#define FORWARD_VOLTS -1e-3 /* with no load the two are the same */

#define PROBE_AMPS 10e-6
#define LIMIT_FACTOR 3334.0
#define LEAST_OHMS 549.0
#define MOST_OHMS 6650.0
#define OPEN_AMPS 0.1
#define SHORT_AMPS 1.1
#define FAST_FACTOR 2.01
#define FASTEST_AMPS 22.2
#define TIMER_AMPS 1.8e-6
#define TIMER_VOLTS (2.57 - 1.51)

#define LAG_VOLTS 1.0
#define ON_OHMS 28.2e-3
#define TARGET_VOLTS 30.0 /* `volts` of the element `pass` */
#define RAMP_AMPS 2.21e-6
#define OWN_FARADS 100e-12 /* as the element `own` has it */
#define MONITOR_GAIN 182e-6
#define RUN_AMPS 428e-6
#define OFF_AMPS 73e-6
#define SHUTDOWN_AMPS 4.4e-6
/* What OUT takes: off, at 12 V without a supply; 1 V above IN while it is on, and while OVLO is high. */
#define LEAK_AMPS 4.86e-6
#define REVERSED_AMPS 193e-6
#define REVERSED_LEAK_AMPS 234e-6
#define OVER_AMPS 190e-6
#define OVER_LEAK_AMPS 319e-6

/* Thermal impedance from the junction to the air as three stages in a row, so that a steady heat takes as long to the
 * shutdown as in figure 6-37 at 25 C: 1 s at 4 W, 55 ms at 10 W, 7 ms at 23 W. Together they are theta-ja. */
#define STAGES 3
#define SHUTDOWN_CELSIUS 154.0
static const double STAGE_KELVIN[STAGES] = {5.5, 13, 56}; /* K/W */
static const double STAGE_SECONDS[STAGES] = {5e-3, 60e-3, 3};

static double seconds(nh_time t) {
    return (double)t * 1e-12;
}

static nh_time after(double seconds) {
    return (nh_time)(seconds * 1e12);
}

typedef enum phase { IDLE, WAITING, MEASURED, RISING, RUNNING, TRIPPED } phase;

typedef struct breaker_state {
    phase phase;
    nh_time until; /* the end of WAITING or MEASURED */
    double farads;
    double amps;  /* what trips it */
    bool outside; /* a capacitor sits at DVDT */
    bool reversed, limited;
    double slope; /* V/s */
    nh_time rises;
    double flows;          /* A, at the last look */
    double warmer[STAGES]; /* K */
    nh_time heated;
} breaker_state;

/* The maker gives the ramp at 2.7, 12 and 23 V. */
static double at_supply(double volts, const double three[3]) {
    static const double VOLTS[3] = {2.7, 12, 23};
    int i = volts > VOLTS[1];
    double share = (volts - VOLTS[i]) / (VOLTS[i + 1] - VOLTS[i]);
    share = share < 0 ? 0 : share > 1 ? 1 : share;
    return three[i] + share * (three[i + 1] - three[i]);
}

static double limit(nh_part *p) {
    double ohms = nh_volts(p, PIN_ILM) / PROBE_AMPS;
    if (ohms > 0.98 * LEAST_OHMS && ohms < 1.02 * MOST_OHMS)
        return LIMIT_FACTOR / ohms * nh_stimulus(p, STIM_SHARE);
    nh_fault(p, "%.0f ohm at ILM set no limit between 0.5 and 6.07 A", ohms);
    return ohms < LEAST_OHMS ? SHORT_AMPS : OPEN_AMPS;
}

static void enter(nh_part *p, breaker_state *s, phase phase, nh_time wait) {
    bool on = phase == RISING || phase == RUNNING, off = phase == IDLE || phase == TRIPPED;
    s->phase = phase;
    s->flows = 0;
    s->until = nh_now(p) + wait;
    s->limited = false;
    nh_tune(p, ELEM_ON_VOLTS, on ? 2 : 0);
    nh_tune(p, ELEM_EMPTY_CLOSED, off);
    nh_tune(p, ELEM_CHARGE_AMPS, off ? 0 : RAMP_AMPS);
    nh_tune(p, ELEM_PROBE_AMPS, phase == WAITING ? PROBE_AMPS : 0);
    nh_tune(p, ELEM_REFILL_CLOSED, true);
    nh_tune(p, ELEM_DRAIN_AMPS, 0);
}

/* The breaker is closed: how much flows, and for how long already? */
static void run(nh_part *p, breaker_state *s) {
    double amps = (nh_volts(p, PIN_IN) - nh_volts(p, PIN_OUT)) / ON_OHMS;
    double fast = FAST_FACTOR * s->amps < FASTEST_AMPS ? FAST_FACTOR * s->amps : FASTEST_AMPS;
    double most = s->limited || s->phase == RISING ? s->amps : fast;
    amps = amps < 0 ? 0 : amps > most ? most : amps;
    /* As the output rises on its slope a load may take anything; if it lags behind, it takes all there is. */
    bool lags = nh_volts(p, PIN_OUT) + LAG_VOLTS < s->slope * seconds(nh_now(p) - s->rises);
    s->flows = s->phase == RUNNING || lags ? amps : 0;
    if (s->phase == RUNNING && amps >= fast)
        s->limited = true; /* cut, and then as after a start */
    else if (amps < 0.98 * s->amps)
        s->limited = false;
    bool over = s->phase == RUNNING && !s->limited && amps >= s->amps;
    nh_tune(p, ELEM_PASS_LIMIT, s->phase == RUNNING && !s->limited ? fast : s->amps);
    nh_tune(p, ELEM_PROBE_AMPS, amps * MONITOR_GAIN);
    nh_tune(p, ELEM_REFILL_CLOSED, !over);
    nh_tune(p, ELEM_DRAIN_AMPS, over ? TIMER_AMPS : 0);
    if (over && nh_volts(p, PIN_ITIMER) < TIMER_VOLTS) {
        nh_note(p, "more than %.2f A for as long as ITIMER allows: off until EN_UVLO or IN resets it", s->amps);
        enter(p, s, TRIPPED, 0);
    }
}

/* Above 154 C it opens until it is reset, as after an overload. */
static void heat(nh_part *p, breaker_state *s) {
    nh_time now = nh_now(p);
    double wait = seconds(now - s->heated), ahead = nh_volts(p, PIN_IN) - nh_volts(p, PIN_OUT), celsius = nh_ambient(p);
    bool on = s->phase == RISING || s->phase == RUNNING;
    double watts = on && ahead > 0 ? ahead * s->flows : 0;
    s->heated = now;
    for (int i = 0; i < STAGES; i++) {
        double left = nh_exp(-wait / STAGE_SECONDS[i]);
        s->warmer[i] = s->warmer[i] * left + watts * STAGE_KELVIN[i] * (1 - left);
        celsius += s->warmer[i];
    }
    if (on && celsius > SHUTDOWN_CELSIUS) {
        nh_note(p, "too hot after %.1f W: off until EN_UVLO or IN resets it", watts);
        enter(p, s, TRIPPED, 0);
    }
}

static void step(nh_part *p, breaker_state *s) {
    static const double OPEN_SLOPE[3] = {12.14e3, 28.1e3, 44.78e3}; /* V/s, nothing at DVDT */
    static const double SLOPE[3] = {1.6e-6, 2e-6, 2.3e-6};          /* V/s times farads */
    static const double DELAY[3] = {0.275e6, 0.68e6, 1.07e6};       /* s over farads */
    nh_time now = nh_now(p);
    double in = nh_volts(p, PIN_IN), ahead = in - nh_volts(p, PIN_OUT);
    s->reversed = ahead < (s->reversed ? FORWARD_VOLTS : REVERSE_VOLTS);
    if (nh_volts(p, PIN_EN_UVLO) < SHUTDOWN_VOLTS && s->phase == TRIPPED)
        enter(p, s, IDLE, 0);
    if (!nh_level(p, PIN_EN_UVLO) || nh_level(p, PIN_OVLO)) {
        if (s->phase != IDLE && s->phase != TRIPPED)
            enter(p, s, IDLE, 0);
        return;
    }
    switch (s->phase) {
    case IDLE:
        enter(p, s, WAITING, ON_DELAY);
        break;
    case WAITING: {
        if (now < s->until)
            break;
        /* What the current of the pin has done so far says how large the capacitor is. */
        double pin = nh_volts(p, PIN_DVDT);
        s->farads = RAMP_AMPS * seconds(ON_DELAY) / (pin > 1e-6 ? pin : 1e-6);
        s->outside = s->farads > 2 * OWN_FARADS;
        s->amps = limit(p);
        enter(p, s, MEASURED, s->outside ? after(at_supply(in, DELAY) * s->farads) : 0);
        break;
    }
    case MEASURED:
        if (now < s->until)
            break;
        double slope = s->outside ? at_supply(in, SLOPE) / s->farads : at_supply(in, OPEN_SLOPE);
        nh_tune(p, ELEM_PASS_SOFT_START, TARGET_VOLTS / slope);
        nh_tune(p, ELEM_PASS_LIMIT, s->amps);
        s->slope = slope;
        s->rises = now;
        enter(p, s, RISING, 0);
        break;
    case RISING:
        run(p, s);
        if (ahead < ON_OHMS * s->amps)
            enter(p, s, RUNNING, 0);
        break;
    case RUNNING:
        run(p, s);
        break;
    case TRIPPED:
        break;
    }
}

static void draw(nh_part *p, const breaker_state *s) {
    double self = SHUTDOWN_AMPS, leak = LEAK_AMPS;
    if (s->phase == RISING || s->phase == RUNNING) {
        self = s->reversed ? REVERSED_AMPS : RUN_AMPS;
        leak = s->reversed ? REVERSED_LEAK_AMPS : 0;
    } else if (nh_level(p, PIN_EN_UVLO) && nh_level(p, PIN_OVLO)) {
        self = OVER_AMPS;
        leak = s->reversed ? OVER_LEAK_AMPS : LEAK_AMPS;
    } else if (nh_volts(p, PIN_EN_UVLO) > SHUTDOWN_VOLTS) {
        self = OFF_AMPS;
    }
    nh_tune(p, ELEM_SELF_AMPS, self);
    nh_tune(p, ELEM_LEAK_AMPS, leak);
}

static void tick(nh_part *p, breaker_state *s) {
    heat(p, s);
    step(p, s);
    draw(p, s);
    nh_drive(p, PIN_PG, s->phase == RUNNING && !s->reversed && nh_level(p, PIN_PGTH) ? NH_Z : NH_LOW);
    nh_wake_at(p, nh_now(p) + TICK);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on) {
        nh_tune(p, ELEM_SELF_AMPS, SHUTDOWN_AMPS);
        nh_tune(p, ELEM_LEAK_AMPS, LEAK_AMPS);
        return;
    }
    ((breaker_state *)state)->heated = nh_now(p);
    enter(p, state, IDLE, 0);
    tick(p, state);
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
