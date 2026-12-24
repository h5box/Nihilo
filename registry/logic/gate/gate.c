/* Gates, inverters and buffers: every output is a function of up to four inputs, a little later.
 *
 * Any part can use this model whose pins have these names:
 *
 *   one gate       A B C D -> Y, enabled by OE
 *   several gates  1A 1B 1C 1D -> 1Y, enabled by 1OE, and so on up to 8
 *
 * Inputs that a part does not have are left out from the end. A gate without a pin OE of its own
 * follows the common one, if there is one. What the gate does are columns of its catalog:
 *
 *   truth        number: bit (A + 2 B + 4 C + 8 D) is the level of Y
 *   delay        from an input to Y; a shorter pulse does not get through
 *   delay_at     the supply for which that holds, and another pair of `slow` and `slow_at` at a lower
 *                one: in between it goes with 1 / volts. Without them it is the same everywhere
 *   enable       number, 0 if missing: bit n - 1 is set if OE of gate n enables when it is high
 *   quiet        supply current with all inputs at the supply or at ground
 *   uneasy       what each input adds that is high, but `uneasy_drop` or more below the supply;
 *   uneasy_drop  less, if it is closer
 *
 * Left out: the charge that each change of a node inside takes from the supply, and that turning
 * an output on or off takes a little longer or shorter than changing its level. */
#include "gate_pins.h"
#include "nh_model.h"

#define INPUTS 4
#define GATES 8

typedef struct cell {
    int in[INPUTS], out, enable;
} cell;

#define NUMBERED(n)                                                                                                    \
    { {PIN_##n##A, PIN_##n##B, PIN_##n##C, PIN_##n##D}, PIN_##n##Y, PIN_##n##OE }

static const cell gates[GATES] = {
#if PIN_Y != NONE
    {{PIN_A, PIN_B, PIN_C, PIN_D}, PIN_Y, NONE},
#else
    NUMBERED(1), NUMBERED(2), NUMBERED(3), NUMBERED(4), NUMBERED(5), NUMBERED(6), NUMBERED(7), NUMBERED(8),
#endif
};

/* Slow inputs have arrived by then. */
#define SETTLED NH_US
/* The supply may change while the inputs stay high. */
#define LOOK_AGAIN (10 * NH_MS)

typedef struct pack {
    nh_time due[GATES];   /* when `coming` reaches the output, or NH_NEVER */
    nh_time look;         /* at the voltages of the inputs */
    uint8_t shown[GATES]; /* nh_out */
    uint8_t coming[GATES];
} pack;

static bool exists(const cell *g) {
    return g->in[0] != g->out; /* the rest of the table is all NONE or all zero */
}

static nh_time delay(nh_part *p) {
    double seconds = nh_param(p, PARAM_DELAY);
#ifdef PARAM_SLOW
    double fast_at = 1 / nh_param(p, PARAM_DELAY_AT), slow_at = 1 / nh_param(p, PARAM_SLOW_AT);
    double share = (1 / nh_volts(p, PIN_VCC) - fast_at) / (slow_at - fast_at);
    share = share < 0 ? 0 : share > 1 ? 1 : share;
    seconds += (nh_param(p, PARAM_SLOW) - seconds) * share;
#endif
    return (nh_time)(seconds * 1e12 + 0.5);
}

static bool enabled(nh_part *p, int n) {
    int pin = gates[n].enable != NONE ? gates[n].enable : PIN_OE;
    if (pin == NONE)
        return true;
    unsigned when_high = 0;
#ifdef PARAM_ENABLE
    when_high = (unsigned)nh_param(p, PARAM_ENABLE) >> n & 1;
#endif
    return nh_level(p, pin) == (when_high != 0);
}

static nh_out answer(nh_part *p, int n) {
    if (!enabled(p, n))
        return NH_Z;
    unsigned row = 0;
    for (int i = 0; i < INPUTS; i++) {
        int pin = gates[n].in[i];
        if (pin != NONE && nh_level(p, pin))
            row |= 1u << i;
    }
    return (unsigned)nh_param(p, PARAM_TRUTH) >> row & 1 ? NH_HIGH : NH_LOW;
}

/* An input that is high, but not as high as the supply, keeps both transistors of the first stage
 * half open. Returns whether an input is high at all. */
static bool set_load(nh_part *p) {
    double amps = 0;
    bool high = false;
#ifdef PARAM_QUIET
    amps = nh_param(p, PARAM_QUIET);
#endif
#ifdef PARAM_UNEASY
    double supply = nh_volts(p, PIN_VCC), worst = nh_param(p, PARAM_UNEASY_DROP);
    for (int n = 0; n < GATES && exists(&gates[n]); n++) {
        for (int i = 0; i < INPUTS; i++) {
            int pin = gates[n].in[i];
            if (pin == NONE || !nh_level(p, pin))
                continue;
            double drop = supply - nh_volts(p, pin);
            high = true;
            amps += nh_param(p, PARAM_UNEASY) * (drop <= 0 ? 0 : drop >= worst ? 1 : drop / worst);
        }
    }
#endif
    nh_load(p, PIN_VCC, amps);
    return high;
}

static void ask(nh_part *p, const pack *s) {
    nh_time next = s->look;
    for (int n = 0; n < GATES; n++) {
        if (s->due[n] < next)
            next = s->due[n];
    }
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    pack *s = state;
    if (!on)
        return;
    for (int n = 0; n < GATES; n++) {
        s->due[n] = NH_NEVER;
        if (!exists(&gates[n]))
            continue;
        s->shown[n] = s->coming[n] = (uint8_t)answer(p, n);
        nh_drive(p, gates[n].out, (nh_out)s->shown[n]);
    }
    s->look = set_load(p) ? nh_now(p) + SETTLED : NH_NEVER;
    ask(p, s);
}

static void wake(nh_part *p, void *state) {
    pack *s = state;
    for (int n = 0; n < GATES; n++) {
        if (s->due[n] <= nh_now(p)) {
            s->due[n] = NH_NEVER;
            s->shown[n] = s->coming[n];
            nh_drive(p, gates[n].out, (nh_out)s->shown[n]);
        }
    }
    if (s->look <= nh_now(p))
        s->look = set_load(p) ? nh_now(p) + LOOK_AGAIN : NH_NEVER;
    ask(p, s);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    pack *s = state;
    (void)pin; /* cheaper to ask for all than to find out whose it is */
    (void)high;
    for (int n = 0; n < GATES && exists(&gates[n]); n++) {
        nh_out now = answer(p, n);
        if (now == s->shown[n]) {
            s->coming[n] = (uint8_t)now;
            s->due[n] = NH_NEVER;
        } else if (now != s->coming[n]) {
            s->coming[n] = (uint8_t)now;
            s->due[n] = nh_now(p) + delay(p);
        }
    }
    s->look = nh_now(p) + SETTLED;
    ask(p, s);
}

const nh_model gate = {
    .name = "gate",
    .state_size = sizeof(pack),
    .power = power,
    .wake = wake,
    .edge = edge,
};
