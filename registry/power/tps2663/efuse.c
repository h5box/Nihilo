/* An electronic fuse for 6 A: waits, lets the output rise, watches current, power and voltages, tries again or stays
 * off. With PLIM it bounds the power and holds the output below 33 V; with OVP it cuts off. */
#include "nh_model.h"

#define TICK (50 * NH_US)
#define ON_DELAY (742 * NH_US)
#define FAST_DELAY (150 * NH_US)
#define LIMIT_TIMEOUT (162 * NH_MS)
#define PULSE_TIMEOUT (25500 * NH_US)
#define RISE_TIMEOUT (2540 * NH_MS)
#define GOOD_DELAY (1300 * NH_US)
#define FLAG_DELAY (617 * NH_US)
#define SETTLE (100 * NH_US)
#define FORWARD_DELAY (870 * NH_US)
#ifdef PIN_PLIM
#define LIMIT_FLAG_DELAY (1300 * NH_US)
#define RETRY (648 * NH_MS)
#define FAST_LIMIT 1.0 /* times the limit, while the output comes back after a gap (page 19) */
#else
#define LIMIT_FLAG_DELAY PULSE_TIMEOUT
#define RETRY (670 * NH_MS)
#define FAST_LIMIT 2.0
#endif

#define CHOICE_VOLTS 0.21 /* below it the threshold inside counts, or none at PLIM */
#define REVERSE_VOLTS -15e-3
#define FORWARD_VOLTS 57e-3
#define UNDER_RISING 15.46
#define UNDER_FALLING 14.47
#define OVER_RISING 34.33
#define OVER_FALLING 33.89

#define LIMIT_FACTOR 18e3 /* V, over the resistor at ILIM */
#define PROBE_AMPS 10e-6  /* as the element `probe` has it */
#define LEAST_OHMS 3e3
#define MOST_OHMS 30e3
#define PULSE 2.0
#define WATTS_PER_VOLT (1e-3 / 5.02e-6) /* 1 W for 1 kohm, which 5.02 uA read */

#define ON_OHMS 30.44e-3
#define BEHIND_VOLTS 0.5
#define TOP_VOLTS nh_param(p, PARAM_TOP) /* `volts` of the element `pass` */
#define RAMP_AMPS 2e-6
#define RAMP_GAIN 25.0
/* Of the pin, as the element `own` has it: 24 V rise from 10 % to 90 % in 495 us with nothing at DVDT. */
#define OWN_FARADS 1.29e-9
#define DELAY_PER_FARAD 49.5e3
#define AT_ONCE 1e-5 /* s: DVDT does not count after a short gap */
#define LATCH_VOLTS 1.0
#define MONITOR_GAIN 27.9e-6
#define RUN_AMPS 1.38e-3
#define SHUTDOWN_AMPS 21e-6
#define GATE_AMPS 19.4e-6

typedef enum phase { IDLE, WAITING, MEASURED, RISING, RUNNING, TRIPPED } phase;

typedef struct efuse_state {
    phase phase;
    nh_time until;    /* the end of WAITING, MEASURED or TRIPPED */
    nh_time begun;    /* when the output began to rise */
    nh_time overload; /* since when the limit is reached, or NH_NEVER */
    nh_time clamped;  /* since when the output is held below the input, or NH_NEVER */
    nh_time backward; /* since when current would flow back, or NH_NEVER */
    nh_time forward;  /* when the transistor before the chip may close again */
    nh_time good;     /* since when PGTH is high while the fuse is closed, or NH_NEVER */
    nh_time healthy;  /* since when nothing is wrong, or NH_NEVER */
    nh_time settled;  /* when the pins have the voltages that the chip gives them */
    double amps;      /* the limit that ILIM asks for */
    double bound;     /* the one that counts now */
    bool under, over, reversed, fast, unset, told;
} efuse_state;

static double seconds(nh_time t) {
    return (double)t * 1e-12;
}

static nh_time after(double seconds) {
    return (nh_time)(seconds * 1e12);
}

static bool since(nh_part *p, nh_time begun, nh_time wait) {
    return begun != NH_NEVER && nh_now(p) >= begun + wait;
}

static nh_time follow(nh_part *p, nh_time begun, bool now) {
    return !now ? NH_NEVER : begun == NH_NEVER ? nh_now(p) : begun;
}

/* ILIM open or shorted: the fuse stays open until the resistor is there. */
static void read_limit(nh_part *p, efuse_state *s) {
    double ohms = nh_volts(p, PIN_ILIM) / PROBE_AMPS;
    bool unset = ohms < 0.98 * LEAST_OHMS || ohms > 1.02 * MOST_OHMS;
    /* The first looks are at pins that the supply did not reach yet. */
    if (unset && !s->told && nh_now(p) >= s->settled)
        nh_fault(p, "%.0f ohm at ILIM sets no limit between 0.6 and 6 A", ohms);
    s->told = unset && nh_now(p) >= s->settled;
    s->unset = unset;
    if (!unset)
        s->amps = LIMIT_FACTOR / ohms * nh_stimulus(p, STIM_SHARE);
}

static void look(nh_part *p, efuse_state *s) {
    double in = nh_volts(p, PIN_IN_SYS);
    s->under =
        nh_volts(p, PIN_UVLO) < CHOICE_VOLTS ? in < (s->under ? UNDER_RISING : UNDER_FALLING) : !nh_level(p, PIN_UVLO);
#ifdef PIN_OVP
    s->over = nh_volts(p, PIN_OVP) < CHOICE_VOLTS ? in > (s->over ? OVER_FALLING : OVER_RISING) : nh_level(p, PIN_OVP);
#endif
    s->reversed = in - nh_volts(p, PIN_OUT) < (s->reversed ? FORWARD_VOLTS : REVERSE_VOLTS);
    s->backward = follow(p, s->backward, s->reversed);
    if (s->reversed)
        s->forward = nh_now(p) + FORWARD_DELAY;
    read_limit(p, s);
}

static void enter(nh_part *p, efuse_state *s, phase phase, nh_time wait) {
    bool on = phase == RISING || phase == RUNNING;
    s->phase = phase;
    s->until = nh_now(p) + wait;
    s->begun = nh_now(p);
    s->overload = s->clamped = NH_NEVER;
    nh_tune(p, ELEM_ON_VOLTS, on ? 2 : 0);
    nh_tune(p, ELEM_EMPTY_CLOSED, phase == IDLE || phase == TRIPPED);
    nh_tune(p, ELEM_CHARGE_AMPS, phase == IDLE || phase == TRIPPED ? 0 : RAMP_AMPS);
    nh_tune(p, ELEM_MONITOR_AMPS, 0);
}

static void bind(nh_part *p, efuse_state *s, double amps) {
    s->bound = amps;
    nh_tune(p, ELEM_PASS_LIMIT, amps);
}

static double flows(nh_part *p, const efuse_state *s) {
    double amps = (nh_volts(p, PIN_IN) - nh_volts(p, PIN_OUT)) / ON_OHMS;
    return amps < 0 ? 0 : amps > s->bound ? s->bound : amps;
}

static void trip(nh_part *p, efuse_state *s, const char *why) {
    bool latch = nh_volts(p, PIN_MODE) > LATCH_VOLTS;
    nh_note(p, "%s: off %s", why, latch ? "until SHDN, UVLO or the supply was low" : "for a while");
    enter(p, s, TRIPPED, RETRY);
}

/* What the fuse lets through: the limit; for 25.5 ms twice as much where the chip has that; or what the power allows.
 * Half of the way at each step, for with a resistor behind it the output moves along with the current. */
static double allowed(nh_part *p, const efuse_state *s) {
#ifdef PIN_PLIM
    double set = nh_volts(p, PIN_PLIM), out = nh_volts(p, PIN_OUT);
    double watts = set * WATTS_PER_VOLT;
    if (set > CHOICE_VOLTS && out * s->amps > watts)
        return (s->bound + watts / out) / 2;
    return s->amps;
#else
    bool pulse = since(p, s->good, GOOD_DELAY) && !since(p, s->overload, PULSE_TIMEOUT);
    return pulse ? PULSE * s->amps : s->amps;
#endif
}

static void run(nh_part *p, efuse_state *s) {
    double amps = flows(p, s);
    s->overload = follow(p, s->overload, amps >= 0.98 * (s->bound < s->amps ? s->bound : s->amps));
    bind(p, s, allowed(p, s));
    nh_tune(p, ELEM_MONITOR_AMPS, amps * MONITOR_GAIN);
#ifdef PIN_PLIM
    s->clamped = follow(p, s->clamped, nh_volts(p, PIN_IN) > TOP_VOLTS + ON_OHMS * s->amps);
    if (since(p, s->clamped, LIMIT_TIMEOUT))
        trip(p, s, "more than 33 V for 162 ms");
    else if (since(p, s->overload, LIMIT_TIMEOUT))
        trip(p, s, "current or power at its limit for 162 ms");
#else
    if (since(p, s->overload, PULSE_TIMEOUT + LIMIT_TIMEOUT))
        trip(p, s, "current at its limit for 162 ms");
#endif
}

static void rise(nh_part *p, efuse_state *s) {
    double in = nh_volts(p, PIN_IN), out = nh_volts(p, PIN_OUT), end = in < TOP_VOLTS ? in : TOP_VOLTS;
    nh_tune(p, ELEM_MONITOR_AMPS, 0);
    if (end - out < ON_OHMS * s->amps)
        enter(p, s, RUNNING, 0);
    else if (since(p, s->begun, RISE_TIMEOUT))
        trip(p, s, "the output did not rise in 2.5 s");
}

static void step(nh_part *p, efuse_state *s) {
    nh_time now = nh_now(p);
    if (!nh_level(p, PIN_SHDN) || s->under) {
        if (s->phase != IDLE)
            enter(p, s, IDLE, 0);
        s->fast = nh_level(p, PIN_SHDN) && nh_level(p, PIN_PGTH);
        return;
    }
    if ((s->over || s->unset) && s->phase != TRIPPED) {
        if (s->phase != IDLE)
            enter(p, s, IDLE, 0);
        s->fast = nh_level(p, PIN_PGTH);
        return;
    }
    switch (s->phase) {
    case IDLE:
        s->fast = s->fast && nh_level(p, PIN_PGTH);
        enter(p, s, WAITING, s->fast ? FAST_DELAY : ON_DELAY);
        break;
    case WAITING:
        if (now < s->until)
            break;
        s->phase = MEASURED;
        s->until = now;
        if (s->fast) {
            nh_tune(p, ELEM_PASS_SOFT_START, AT_ONCE);
            break;
        }
        /* What the current of the pin has done so far says how large the capacitor is. */
        double pin = nh_volts(p, PIN_DVDT);
        double farads = RAMP_AMPS * seconds(ON_DELAY) / (pin > 1e-6 ? pin : 1e-6), outside = farads - OWN_FARADS;
        if (outside > OWN_FARADS) {
            farads = outside;
            s->until += after(DELAY_PER_FARAD * farads);
        }
        nh_tune(p, ELEM_PASS_SOFT_START, TOP_VOLTS * farads / (RAMP_AMPS * RAMP_GAIN));
        break;
    case MEASURED:
        if (now < s->until)
            break;
        bind(p, s, s->fast ? FAST_LIMIT * s->amps : s->amps);
        enter(p, s, RISING, 0);
        break;
    case RISING:
        rise(p, s);
        break;
    case RUNNING:
        run(p, s);
        break;
    case TRIPPED:
        if (nh_volts(p, PIN_MODE) < LATCH_VOLTS && now >= s->until)
            enter(p, s, IDLE, 0);
        break;
    }
}

/* The gate of the transistor before the chip that blocks a reversed supply and current back. */
static void block(nh_part *p, const efuse_state *s) {
    bool open = !nh_level(p, PIN_SHDN) || s->reversed || nh_now(p) < s->forward;
    nh_tune(p, ELEM_GATE_AMPS, open ? 0 : GATE_AMPS);
    nh_tune(p, ELEM_KICK_CLOSED, open);
}

static void tell(nh_part *p, efuse_state *s) {
    bool wrong = s->under || s->over || s->unset || s->phase == TRIPPED || since(p, s->backward, FLAG_DELAY) ||
                 since(p, s->overload, LIMIT_FLAG_DELAY) || since(p, s->clamped, FLAG_DELAY);
    s->healthy = follow(p, s->healthy, !wrong);
    s->good = follow(p, s->good, s->phase == RUNNING && nh_level(p, PIN_PGTH));
    nh_drive(p, PIN_FLT, since(p, s->healthy, FLAG_DELAY) ? NH_Z : NH_LOW);
    nh_drive(p, PIN_PGOOD, since(p, s->good, GOOD_DELAY) ? NH_Z : NH_LOW);
}

static void tick(nh_part *p, efuse_state *s) {
    look(p, s);
    step(p, s);
    block(p, s);
    tell(p, s);
    nh_tune(p, ELEM_SELF_AMPS, nh_level(p, PIN_SHDN) ? RUN_AMPS : SHUTDOWN_AMPS);
    nh_wake_at(p, nh_now(p) + TICK);
}

static void power(nh_part *p, void *state, bool on) {
    efuse_state *s = state;
    *s = (efuse_state){.under = true,
                       .settled = nh_now(p) + SETTLE,
                       .backward = NH_NEVER,
                       .good = NH_NEVER,
                       .healthy = NH_NEVER,
                       .amps = LIMIT_FACTOR / MOST_OHMS,
                       .bound = LIMIT_FACTOR / MOST_OHMS};
    enter(p, s, IDLE, 0);
    if (on) {
        tick(p, s);
        return;
    }
    nh_tune(p, ELEM_SELF_AMPS, SHUTDOWN_AMPS);
    nh_tune(p, ELEM_GATE_AMPS, 0);
    nh_tune(p, ELEM_KICK_CLOSED, 0);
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
