/* One full bridge of which every number is a parameter: what the maker's table says and, where it says nothing, the
 * estimates that the package names.
 *
 * Two inputs, IN1 and IN2: the output follows that is high, both high brake at ground, and both low let go; or a phase
 * PH and an enable EN: low brakes at ground, high drives in the direction of PH; or a pin MODE that chooses, high for
 * the phase. A pin nFAULT is low from a short until the outputs are tried again. As the tables of TI's DRV8231 (8-2),
 * DRV8838 (7-2) and DRV8212 (8-3 and 8-4) have it.
 *
 * The limit of the current: a shunt at ISEN against VREF (PARAM_SENSE_GAIN) or a voltage of its own
 * (PARAM_LIMIT_CONSTANT), a resistor at ILIM (PARAM_LIMIT_CONSTANT),
 * a mirror at IPROPI against VREF (PARAM_MIRROR), or none.
 *
 * Not in here: the turn-off when the chip is too hot (the check of the ratings tells of that), the slopes of the
 * outputs, the charge pump. */
#include "motor-driver/h-bridge/h_bridge.h"

/* Makers have other names for the supply of the motor and for the shunt. */
#ifdef PIN_VBB
#define PIN_VM PIN_VBB
#endif
#if defined PIN_LSS
#define PIN_ISEN PIN_LSS
#elif defined PIN_RS
#define PIN_ISEN PIN_RS
#endif

#if defined PIN_PH && defined PIN_EN
#define ONE PIN_PH
#define TWO PIN_EN
#define PHASE(p) true
#elif defined PIN_MODE
#define ONE PIN_IN1_PH
#define TWO PIN_IN2_EN
#define PHASE(p) nh_level(p, PIN_MODE)
#else
#define PHASE(p) false
#define ONE PIN_IN1
#define TWO PIN_IN2
#endif
#ifdef PARAM_AHEAD
/* Whether the phase is high to drive from OUT1 to OUT2: makers have it either way. */
#define AHEAD(p) (nh_param(p, PARAM_AHEAD) > 0)
#else
#define AHEAD(p) true
#endif
#if defined PIN_ISEN
#define BOTTOM PIN_ISEN
#elif defined PIN_PGND
#define BOTTOM PIN_PGND
#else
#define BOTTOM PIN_GND
#endif

/* Out of IPROPI: a source that never rests keeps the simulation from taking long steps. */
#define SAME_AMPS 0.5e-6

typedef struct chip {
    bridge b;
    bool powered, awake;
    nh_time wakes_at, idle_since;
    double mirror;
    bool low[2];
    nh_time low_since[2];
    ignored ignored;
} chip;

static const char *const WHY[] = {0, "it sleeps"};

#if defined PARAM_LIMIT_CONSTANT && defined PIN_ISEN
static double share(nh_part *p) {
    return nh_volts(p, PIN_ISEN) / nh_param(p, PARAM_LIMIT_CONSTANT);
}
#elif defined PARAM_LIMIT_CONSTANT
/* What the pin does is not said: here it stands on 1 V behind 10 kiloohms while its resistor is measured. */
static double share(nh_part *p) {
    double volts = nh_volts(p, PIN_ILIM), ohms = volts < 0.999 ? 10e3 * volts / (1 - volts) : 1e7;
    double low = fmin(nh_volts(p, PIN_OUT1), nh_volts(p, PIN_OUT2)) - nh_volts(p, BOTTOM);
    return low / nh_param(p, PARAM_LOW_OHMS) * ohms / nh_param(p, PARAM_LIMIT_CONSTANT);
}
#elif defined PARAM_SENSE_GAIN || defined PARAM_MIRROR
static double share(nh_part *p) {
#ifdef PARAM_MIRROR
    double sense = nh_volts(p, PIN_IPROPI), limit = nh_volts(p, PIN_VREF);
#else
    double sense = nh_volts(p, PIN_ISEN) * nh_param(p, PARAM_SENSE_GAIN), limit = nh_volts(p, PIN_VREF);
#endif
    return limit > 0.01 ? sense / limit : sense > 0.01 ? 1 : 0;
}
#else
#define NO_LIMIT
#endif

static nh_time ticks(nh_part *p, int param) {
    return (nh_time)(nh_param(p, param) * (double)NH_S);
}

static kind numbers(nh_part *p) {
    return (kind){
        .legs = {{ELEM_H1_CLOSED, ELEM_L1_CLOSED, PIN_OUT1, PIN_VM, BOTTOM},
                 {ELEM_H2_CLOSED, ELEM_L2_CLOSED, PIN_OUT2, PIN_VM, BOTTOM}},
        .delay = ticks(p, PARAM_DELAY),
        .dead = ticks(p, PARAM_DEAD),
        .blank = ticks(p, PARAM_BLANK),
        .off = ticks(p, PARAM_OFF),
        .trip = nh_param(p, PARAM_TRIP),
        .deglitch = ticks(p, PARAM_DEGLITCH),
        .retry = ticks(p, PARAM_RETRY),
#ifndef NO_LIMIT
        .share = share,
#endif
    };
}

/* Follows the current through the lower switches, but no switch that has only just closed: what stands across it then
 * is the voltage of before. Tells when to look again. */
static nh_time mirror(nh_part *p, chip *s) {
#ifdef PARAM_MIRROR
    static const int OUT[] = {PIN_OUT1, PIN_OUT2};
    double amps = 0;
    nh_time now = nh_now(p), after = ticks(p, PARAM_BLANK), next = NH_NEVER;
    for (int i = 0; i < 2; i++) {
        bool low = s->b.is[i] == LOW;
        if (low != s->low[i])
            s->low_since[i] = now;
        s->low[i] = low;
        if (low && now < s->low_since[i] + after)
            next = earlier(next, s->low_since[i] + after);
        else if (low)
            amps += fmax((nh_volts(p, OUT[i]) - nh_volts(p, BOTTOM)) / nh_param(p, PARAM_LOW_OHMS), 0);
    }
    amps *= nh_param(p, PARAM_MIRROR);
    if (fabs(amps - s->mirror) < SAME_AMPS && (amps != 0 || s->mirror == 0))
        return next;
    s->mirror = amps;
    nh_tune(p, ELEM_MIRROR_AMPS, amps);
    return next;
#else
    (void)p, (void)s;
    return NH_NEVER;
#endif
}

static void go_on(nh_part *p, chip *s) {
    nh_time now = nh_now(p), told, next;
    if (!s->powered)
        return;
    kind k = numbers(p);
    bool one = nh_level(p, ONE), two = nh_level(p, TWO), phase = PHASE(p);
    bool asks = phase ? two : one != two;
#ifdef PIN_NSLEEP
    bool wants = nh_level(p, PIN_NSLEEP), sleeps = !wants;
#else
    nh_time after = ticks(p, PARAM_SLEEPS_AFTER);
    bool idle = !two && (phase || !one);
    if (!idle)
        s->idle_since = 0;
    else if (!s->idle_since)
        s->idle_since = now;
    bool wants = !idle, sleeps = s->idle_since && now >= s->idle_since + after;
#endif
    if (sleeps && (s->awake || s->wakes_at)) {
        s->awake = false;
        s->wakes_at = 0;
        bridge_off(p, &k, &s->b);
#ifdef PIN_NFAULT
        nh_drive(p, PIN_NFAULT, NH_Z);
#endif
        mirror(p, s);
        nh_load(p, PIN_VM, nh_param(p, PARAM_ASLEEP));
    } else if (wants && !s->awake && !s->wakes_at) {
        s->wakes_at = now + ticks(p, PARAM_WAKE);
    } else if (!s->awake && s->wakes_at && now >= s->wakes_at) {
        s->awake = true;
        nh_load(p, PIN_VM, nh_param(p, PARAM_AWAKE));
    }
    told = ignored_ask(p, &s->ignored, asks, sleeps, WHY);
    if (!s->awake) {
        nh_wake_at(p, s->wakes_at ? s->wakes_at : told);
        return;
    }
    bool ahead = AHEAD(p);
    if (phase)
        bridge_ask(p, &k, &s->b, two && one == ahead ? HIGH : LOW, two && one != ahead ? HIGH : LOW);
    else if (one == two)
        bridge_ask(p, &k, &s->b, one ? LOW : OFF, one ? LOW : OFF);
    else
        bridge_ask(p, &k, &s->b, one ? HIGH : LOW, two ? HIGH : LOW);
    next = bridge_step(p, &k, &s->b);
#ifdef PIN_NFAULT
    nh_drive(p, PIN_NFAULT, s->b.shorted ? NH_LOW : NH_Z);
#endif
    next = earlier(next, mirror(p, s));
#ifndef PIN_NSLEEP
    if (s->idle_since)
        next = earlier(next, s->idle_since + after);
#endif
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    chip *s = state;
    kind k = numbers(p);
    *s = (chip){.powered = on};
    bridge_off(p, &k, &s->b);
#ifdef PARAM_MIRROR
    nh_tune(p, ELEM_MIRROR_AMPS, 0);
#endif
    if (!on)
        return;
    nh_pull(p, ONE, NH_LOW);
    nh_pull(p, TWO, NH_LOW);
#ifdef PIN_NSLEEP
    nh_pull(p, PIN_NSLEEP, NH_LOW);
#endif
    nh_load(p, PIN_VM, nh_param(p, PARAM_ASLEEP));
    go_on(p, s);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    go_on(p, state);
}

const nh_model h_bridge_model = {
    .name = "h-bridge", .state_size = sizeof(chip), .power = power, .wake = wake, .edge = edge};
