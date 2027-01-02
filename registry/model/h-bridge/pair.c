/* Two full bridges on one chip of which every number is a parameter, each with two inputs, AIN1 and AIN2, BIN1 and
 * BIN2: the output follows that is high, both high brake at ground, and both low let go, as the tables of TI's DRV8411A
 * (8-2) and DRV8848 (1) have it. What `bridge.c` says of its one bridge holds for both.
 *
 * The limit of the current: a shunt at AISEN and BISEN (PARAM_SENSE_GAIN), or a mirror at AIPROPI and BIPROPI
 * (PARAM_MIRROR), both against the one VREF. A short at one bridge lets go that one alone; nFAULT is low until it is
 * tried again. */
#include "motor-driver/h-bridge/h_bridge.h"

/* Out of a mirror: a source that never rests keeps the simulation from taking long steps. */
#define SAME_AMPS 0.5e-6

typedef struct chip {
    bridge b[2];
    bool powered, awake;
    nh_time wakes_at, idle_since;
    double mirror[2];
    bool low[2][2];
    nh_time low_since[2][2];
    ignored ignored;
} chip;

static const char *const WHY[] = {0, "it sleeps"};
static const int IN[2][2] = {{PIN_AIN1, PIN_AIN2}, {PIN_BIN1, PIN_BIN2}};
static const int OUT[2][2] = {{PIN_AOUT1, PIN_AOUT2}, {PIN_BOUT1, PIN_BOUT2}};
#ifdef PARAM_MIRROR
static const int SENSE[2] = {PIN_AIPROPI, PIN_BIPROPI}, FOOT[2] = {PIN_GND, PIN_GND};
static const int MIRROR[2] = {ELEM_MIRROR_A_AMPS, ELEM_MIRROR_B_AMPS};
#else
static const int SENSE[2] = {PIN_AISEN, PIN_BISEN}, FOOT[2] = {PIN_AISEN, PIN_BISEN};
#endif

static double share(nh_part *p, int side) {
    double sense = nh_volts(p, SENSE[side]), limit = nh_volts(p, PIN_VREF);
#ifndef PARAM_MIRROR
    sense *= nh_param(p, PARAM_SENSE_GAIN);
#endif
    return limit > 0.01 ? sense / limit : sense > 0.01 ? 1 : 0;
}

static double share_a(nh_part *p) {
    return share(p, 0);
}

static double share_b(nh_part *p) {
    return share(p, 1);
}

static nh_time ticks(nh_part *p, int param) {
    return (nh_time)(nh_param(p, param) * (double)NH_S);
}

static kind numbers(nh_part *p, int side) {
    static const int HIGHS[2][2] = {{ELEM_HA1_CLOSED, ELEM_HA2_CLOSED}, {ELEM_HB1_CLOSED, ELEM_HB2_CLOSED}};
    static const int LOWS[2][2] = {{ELEM_LA1_CLOSED, ELEM_LA2_CLOSED}, {ELEM_LB1_CLOSED, ELEM_LB2_CLOSED}};
    return (kind){
        .legs = {{HIGHS[side][0], LOWS[side][0], OUT[side][0], PIN_VM, FOOT[side]},
                 {HIGHS[side][1], LOWS[side][1], OUT[side][1], PIN_VM, FOOT[side]}},
        .delay = ticks(p, PARAM_DELAY),
        .dead = ticks(p, PARAM_DEAD),
        .blank = ticks(p, PARAM_BLANK),
        .off = ticks(p, PARAM_OFF),
        .trip = nh_param(p, PARAM_TRIP),
        .deglitch = ticks(p, PARAM_DEGLITCH),
        .retry = ticks(p, PARAM_RETRY),
        .share = side ? share_b : share_a,
    };
}

/* Follows the current through the lower switches, but no switch that has only just closed: what stands across it then
 * is the voltage of before. Tells when to look again. */
static nh_time mirror(nh_part *p, chip *s, int side) {
#ifdef PARAM_MIRROR
    double amps = 0;
    nh_time now = nh_now(p), after = ticks(p, PARAM_BLANK), next = NH_NEVER;
    for (int i = 0; i < 2; i++) {
        bool low = s->b[side].is[i] == LOW;
        if (low != s->low[side][i])
            s->low_since[side][i] = now;
        s->low[side][i] = low;
        if (low && now < s->low_since[side][i] + after)
            next = earlier(next, s->low_since[side][i] + after);
        else if (low)
            amps += fmax((nh_volts(p, OUT[side][i]) - nh_volts(p, FOOT[side])) / nh_param(p, PARAM_LOW_OHMS), 0);
    }
    amps *= nh_param(p, PARAM_MIRROR);
    if (fabs(amps - s->mirror[side]) < SAME_AMPS && (amps != 0 || s->mirror[side] == 0))
        return next;
    s->mirror[side] = amps;
    nh_tune(p, MIRROR[side], amps);
    return next;
#else
    (void)p, (void)s, (void)side;
    return NH_NEVER;
#endif
}

static void go_on(nh_part *p, chip *s) {
    nh_time now = nh_now(p), told, next = NH_NEVER;
    if (!s->powered)
        return;
    bool in[2][2], asks = false, idle = true;
    for (int i = 0; i < 2; i++) {
        in[i][0] = nh_level(p, IN[i][0]);
        in[i][1] = nh_level(p, IN[i][1]);
        asks |= in[i][0] != in[i][1];
        idle &= !in[i][0] && !in[i][1];
    }
#ifdef PIN_NSLEEP
    (void)idle;
    bool wants = nh_level(p, PIN_NSLEEP), sleeps = !wants;
#else
    nh_time after = ticks(p, PARAM_SLEEPS_AFTER);
    if (!idle)
        s->idle_since = 0;
    else if (!s->idle_since)
        s->idle_since = now;
    bool wants = !idle, sleeps = s->idle_since && now >= s->idle_since + after;
#endif
    if (sleeps && (s->awake || s->wakes_at)) {
        s->awake = false;
        s->wakes_at = 0;
        for (int i = 0; i < 2; i++) {
            kind k = numbers(p, i);
            bridge_off(p, &k, &s->b[i]);
            mirror(p, s, i);
        }
        nh_drive(p, PIN_NFAULT, NH_Z);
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
    for (int i = 0; i < 2; i++) {
        kind k = numbers(p, i);
        bool one = in[i][0], two = in[i][1];
        uint8_t both = one ? LOW : OFF;
        bridge_ask(p, &k, &s->b[i], one == two ? both : one ? HIGH : LOW, one == two ? both : two ? HIGH : LOW);
        next = earlier(next, bridge_step(p, &k, &s->b[i]));
        next = earlier(next, mirror(p, s, i));
    }
    nh_drive(p, PIN_NFAULT, s->b[0].shorted || s->b[1].shorted ? NH_LOW : NH_Z);
#ifndef PIN_NSLEEP
    if (s->idle_since)
        next = earlier(next, s->idle_since + after);
#endif
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    chip *s = state;
    *s = (chip){.powered = on};
    for (int i = 0; i < 2; i++) {
        kind k = numbers(p, i);
        bridge_off(p, &k, &s->b[i]);
#ifdef PARAM_MIRROR
        nh_tune(p, MIRROR[i], 0);
#endif
    }
#ifdef ELEM_INSIDE_VOLTS
    nh_tune(p, ELEM_INSIDE_VOLTS, on ? nh_param(p, PARAM_INSIDE) : 0);
#endif
    if (!on)
        return;
    for (int i = 0; i < 2; i++) {
        nh_pull(p, IN[i][0], NH_LOW);
        nh_pull(p, IN[i][1], NH_LOW);
    }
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

const nh_model h_bridge_pair_model = {
    .name = "h-bridge-pair", .state_size = sizeof(chip), .power = power, .wake = wake, .edge = edge};
