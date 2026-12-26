/* An electronic fuse: waits, lets the output rise, watches current and voltages, tries again. */
#include "nh_model.h"
#include <math.h>

#define TICK (50 * NH_US)
#define ON_DELAY (250 * NH_US)
#define TIMEOUT (4 * NH_MS)
#define RETRY (540 * NH_MS)
#define LIMIT_FLAG_DELAY (875 * NH_US)
/* After reverse current: page 34 and the timing table. */
#define FORWARD_DELAY (40 * NH_US)
#define FORWARD_FLAG_DELAY (70 * NH_US)
#define AT_ONCE 1e-6 /* s, for a slope that DVDT does not set */

#define CHOICE_VOLTS 0.2 /* below it the chip's own threshold counts */
#define UNDER_RISING 14.9
#define UNDER_FALLING 13.8
#define OVER_RISING 32.6
#define OVER_FALLING 30.3
#define REVERSE_VOLTS -10e-3
#define FORWARD_VOLTS 96e-3

#define LIMIT_FACTOR 12e3
#define LEAST_OHMS 5360.0
#define MOST_OHMS 120e3
#define OPEN_AMPS 0.055
#define SHORT_AMPS 0.095
#define FAST_FACTOR 1.87
#define FAST_OFFSET 0.015

#define ON_OHMS 0.15
#define BEHIND_VOLTS 0.5
#define TARGET_VOLTS 65.0 /* `volts` of the element `pass` */
#define RAMP_AMPS 4.7e-6
#define RAMP_GAIN 24.6
#define OWN_FARADS 1e-9   /* as the element `own` has it */
#define OPEN_SLOPE 14.9e3 /* V/s at the output, nothing at DVDT */
/* MODE open, with 5 uA into it */
#define OPEN_VOLTS 3.0
#define MONITOR_GAIN 78.28e-6
#define MONITOR_OFFSET 2e-6
#define RUN_AMPS 300e-6
#define SHUTDOWN_AMPS 20e-6
#define LEAK_AMPS 11e-6 /* into OUT while it is off, at 24 V */

static double seconds(nh_time t) {
    return (double)t * 1e-12;
}

static nh_time after(double seconds) {
    return (nh_time)(seconds * 1e12);
}

/* BLOCKED: the output is above the input, and DVDT keeps its charge. */
typedef enum phase { IDLE, WAITING, MEASURED, RISING, RUNNING, BLOCKED, TRIPPED } phase;

typedef struct efuse_state {
    phase phase;
    nh_time until;    /* the end of WAITING, MEASURED, BLOCKED or TRIPPED */
    nh_time overload; /* since when, or NH_NEVER */
    nh_time begun;    /* when the output began to rise, */
    double slope;     /* V/s, as fast as DVDT lets it */
    nh_time good;     /* when the output counts as good, or NH_NEVER */
    double farads;
    double amps;  /* the limit */
    bool outside; /* a capacitor sits at DVDT */
    bool under, over, reversed, limited;
} efuse_state;

static double limit(nh_part *p) {
    double ohms = nh_volts(p, PIN_ILIM) / fmax(nh_amps(p, ELEMENT_PROBE), 1e-9),
           amps = LIMIT_FACTOR / (ohms > 1 ? ohms : 1);
    if (ohms > 0.98 * LEAST_OHMS && ohms < 1.02 * MOST_OHMS)
        return amps * nh_stimulus(p, STIM_SHARE);
    nh_fault(p, "%.0f ohm at ILIM set no limit between 0.1 and 2.23 A", ohms);
    return ohms < LEAST_OHMS ? SHORT_AMPS : OPEN_AMPS;
}

static bool beyond(double volts, bool was, double rising, double falling) {
    return volts > (was ? falling : rising);
}

static void look(nh_part *p, efuse_state *s) {
    double in = nh_volts(p, PIN_IN), ahead = in - nh_volts(p, PIN_OUT);
    s->under = nh_volts(p, PIN_UVLO) < CHOICE_VOLTS ? !beyond(in, !s->under, UNDER_RISING, UNDER_FALLING)
                                                    : !nh_level(p, PIN_UVLO);
    s->over =
        nh_volts(p, PIN_OVP) < CHOICE_VOLTS ? beyond(in, s->over, OVER_RISING, OVER_FALLING) : nh_level(p, PIN_OVP);
    s->reversed = ahead < (s->reversed ? FORWARD_VOLTS : REVERSE_VOLTS);
}

static void enter(nh_part *p, efuse_state *s, phase phase, nh_time wait) {
    bool on = phase == RISING || phase == RUNNING;
    s->phase = phase;
    s->until = nh_now(p) + wait;
    s->overload = s->good = NH_NEVER;
    s->limited = false;
    nh_tune(p, ELEM_ON_VOLTS, on ? 2 : 0);
    nh_tune(p, ELEM_EMPTY_CLOSED, phase == IDLE || phase == TRIPPED);
    nh_tune(p, ELEM_CHARGE_AMPS, phase == IDLE || phase == TRIPPED ? 0 : RAMP_AMPS);
    nh_tune(p, ELEM_MONITOR_AMPS, 0);
}

/* Counts how long the limit is reached. The breaker opens after 4 ms, also while the output rises. */
static void count(nh_part *p, efuse_state *s, bool at_limit) {
    nh_time now = nh_now(p);
    if (!at_limit)
        s->overload = NH_NEVER;
    else if (s->overload == NH_NEVER)
        s->overload = now;
    if (nh_volts(p, PIN_MODE) > OPEN_VOLTS && s->overload != NH_NEVER && now >= s->overload + TIMEOUT) {
        nh_note(p, "more than %.2f A for 4 ms: off for 540 ms", s->amps);
        enter(p, s, TRIPPED, RETRY);
    }
}

/* Whether the limit holds the output back while it rises: then it stays behind the slope of DVDT. The current itself
 * says nothing, as a few millivolts between two steps make it leap. */
static bool held(nh_part *p, const efuse_state *s) {
    double in = nh_volts(p, PIN_IN), asked = s->slope * seconds(nh_now(p) - s->begun);
    return nh_volts(p, PIN_OUT) < (asked < in ? asked : in) - ON_OHMS * s->amps - BEHIND_VOLTS;
}

/* The fuse is closed: how much flows, and for how long already? */
static void run(nh_part *p, efuse_state *s) {
    double ahead = nh_volts(p, PIN_IN) - nh_volts(p, PIN_OUT);
    bool breaker = nh_volts(p, PIN_MODE) > OPEN_VOLTS;
    double fast = FAST_FACTOR * s->amps + FAST_OFFSET;
    double most = breaker && !s->limited ? fast : s->amps;
    double amps = ahead / ON_OHMS;
    amps = amps < 0 ? 0 : amps > most ? most : amps;
    if (breaker && amps >= fast)
        s->limited = true; /* as after a restart */
    else if (amps < 0.98 * s->amps)
        s->limited = false;
    nh_tune(p, ELEM_PASS_LIMIT, breaker && !s->limited ? fast : s->amps);
    nh_tune(p, ELEM_MONITOR_AMPS, amps * MONITOR_GAIN + MONITOR_OFFSET);

    count(p, s, amps >= 0.98 * s->amps);
}

static void step(nh_part *p, efuse_state *s) {
    nh_time now = nh_now(p);
    double pin = nh_volts(p, PIN_DVDT);
    if (s->reversed && (s->phase == RUNNING || s->phase == BLOCKED)) {
        if (s->phase == RUNNING)
            enter(p, s, BLOCKED, 0);
        s->until = now + FORWARD_DELAY;
    }
    /* What resets the breaker is SHDN and the supply of the chip (page 23), nothing else: its wait goes on. */
    bool off = s->under || s->over || (s->reversed && s->phase != IDLE && s->phase != BLOCKED);
    if (!nh_level(p, PIN_SHDN) || (off && s->phase != TRIPPED)) {
        if (s->phase != IDLE)
            enter(p, s, IDLE, 0);
        return;
    }
    switch (s->phase) {
    case IDLE:
        if (nh_volts(p, PIN_IN) - nh_volts(p, PIN_OUT) > FORWARD_VOLTS)
            enter(p, s, WAITING, ON_DELAY);
        break;
    case WAITING:
        if (now < s->until)
            break;
        /* What the current of the pin has done so far says how large the capacitor is. */
        s->farads = RAMP_AMPS * seconds(ON_DELAY) / (pin > 1e-6 ? pin : 1e-6);
        s->amps = limit(p);
        s->outside = s->farads > 2 * OWN_FARADS;
        s->phase = MEASURED;
        s->until = now + (s->outside ? after(14.5e3 * s->farads) : 0);
        break;
    case MEASURED:
        if (now < s->until)
            break;
        s->begun = now;
        s->slope = s->outside ? RAMP_AMPS * RAMP_GAIN / s->farads : OPEN_SLOPE;
        nh_tune(p, ELEM_PASS_SOFT_START, TARGET_VOLTS / s->slope);
        nh_tune(p, ELEM_PASS_LIMIT, s->amps);
        enter(p, s, RISING, 0);
        break;
    case RISING:
        if (nh_volts(p, PIN_IN) - nh_volts(p, PIN_OUT) > ON_OHMS * s->amps) {
            count(p, s, held(p, s));
            break;
        }
        enter(p, s, RUNNING, 0);
        s->good = now + (s->outside ? 875 * NH_US + after(20e3 * s->farads) : 1400 * NH_US);
        break;
    case RUNNING:
        run(p, s);
        break;
    case BLOCKED:
        if (now < s->until)
            break;
        nh_tune(p, ELEM_PASS_SOFT_START, AT_ONCE);
        nh_tune(p, ELEM_PASS_LIMIT, s->amps);
        enter(p, s, RUNNING, 0);
        s->limited = true; /* the capacitors behind it get no more than the limit */
        s->good = now + FORWARD_FLAG_DELAY - FORWARD_DELAY;
        break;
    case TRIPPED:
        if (now >= s->until)
            enter(p, s, IDLE, 0);
        break;
    }
}

static void tick(nh_part *p, efuse_state *s) {
    nh_time now = nh_now(p);
    look(p, s);
    step(p, s);
    nh_tune(p, ELEM_SELF_AMPS, nh_level(p, PIN_SHDN) ? RUN_AMPS : SHUTDOWN_AMPS);
    nh_tune(p, ELEM_LEAK_AMPS, s->phase == RISING || s->phase == RUNNING ? 0 : LEAK_AMPS);
    bool good =
        s->phase == RUNNING && now >= s->good && (s->overload == NH_NEVER || now < s->overload + LIMIT_FLAG_DELAY);
    nh_drive(p, PIN_FLT, good ? NH_Z : NH_LOW);
    nh_wake_at(p, now + TICK);
}

static void power(nh_part *p, void *state, bool on) {
    efuse_state *s = state;
    if (!on) {
        nh_tune(p, ELEM_SELF_AMPS, SHUTDOWN_AMPS);
        nh_tune(p, ELEM_LEAK_AMPS, LEAK_AMPS);
        return;
    }
    s->under = true;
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

const nh_model efuse = {
    .name = "efuse",
    .state_size = sizeof(efuse_state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
