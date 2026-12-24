/* Buffers whose direction a pin decides: 74HC245, SN74LVC1T45, SN74LVC8T245. DIR high goes from A
 * to B. With two supplies each side has the levels of its own, and if one is missing, all outputs
 * let go. The model expects `supply VCCA` (or VCC).
 *
 * Columns: `delay_1` to `delay_4` at the supplies `volts_1` to `volts_4` of the output, the lowest
 * supplies first; `input_slow` is what an input side at `volts_1` adds; turning an output on or off
 * takes `on` or `off` times as long; `quiet` is the current from each supply.
 *
 * Left out: what each change takes from the supplies, and the current of inputs that are high, but
 * more than 0.6 V below their supply. */
#include "ports.h"

typedef enum { NOBODY, TO_A, TO_B } side;

typedef struct transceiver {
    nh_time due[PAIRS]; /* NH_NEVER: nothing is on its way */
    nh_time release, begin, look;
    uint8_t shown[PAIRS], coming[PAIRS];
    uint8_t side, next;
    bool other;
} transceiver;

/* The time goes with 1 / volts between two points of the table. */
static double delay_at(nh_part *p, double volts) {
    static const int at[] = {PARAM_VOLTS_1, PARAM_VOLTS_2, PARAM_VOLTS_3, PARAM_VOLTS_4};
    static const int is[] = {PARAM_DELAY_1, PARAM_DELAY_2, PARAM_DELAY_3, PARAM_DELAY_4};
    if (volts <= nh_param(p, at[0]))
        return nh_param(p, is[0]);
    for (int i = 1; i < 4; i++) {
        double low = nh_param(p, at[i - 1]), high = nh_param(p, at[i]);
        if (volts <= high) {
            double share = (1 / volts - 1 / high) / (1 / low - 1 / high);
            return nh_param(p, is[i]) + share * (nh_param(p, is[i - 1]) - nh_param(p, is[i]));
        }
    }
    return nh_param(p, is[3]);
}

static double delay(nh_part *p, int to) {
    double in = nh_volts(p, to == TO_B ? SUPPLY_A : SUPPLY_B), out = nh_volts(p, to == TO_B ? SUPPLY_B : SUPPLY_A);
    double low = nh_param(p, PARAM_VOLTS_1), high = nh_param(p, PARAM_VOLTS_4);
    double share = (1 / (in > 0.1 ? in : 0.1) - 1 / high) / (1 / low - 1 / high);
    return delay_at(p, out) + nh_param(p, PARAM_INPUT_SLOW) * (share < 0 ? 0 : share > 1 ? 1 : share);
}

static int input(int side, int i) {
    return side == TO_B ? pairs[i].a : pairs[i].b;
}

static int output(int side, int i) {
    return side == TO_B ? pairs[i].b : pairs[i].a;
}

static uint8_t wanted(nh_part *p, bool other) {
#ifdef PIN_OE
    if (nh_level(p, PIN_OE))
        return NOBODY;
#endif
    return !other ? NOBODY : nh_level(p, PIN_DIR) ? TO_B : TO_A;
}

static void begin(nh_part *p, transceiver *s) {
    s->side = s->next;
    s->begin = NH_NEVER;
    for (int i = 0; i < PAIRS && s->side != NOBODY; i++) {
        s->shown[i] = s->coming[i] = nh_level(p, input(s->side, i)) ? NH_HIGH : NH_LOW;
        nh_drive(p, output(s->side, i), (nh_out)s->shown[i]);
    }
}

static void release(nh_part *p, transceiver *s) {
    s->release = NH_NEVER;
    for (int i = 0; i < PAIRS; i++) {
        s->due[i] = NH_NEVER;
        if (s->side != NOBODY)
            nh_drive(p, output(s->side, i), NH_Z);
    }
    s->side = NOBODY;
}

static void set_loads(nh_part *p, bool other) {
    nh_load(p, SUPPLY_A, nh_param(p, PARAM_QUIET));
    if (SUPPLY_B != SUPPLY_A)
        nh_load(p, SUPPLY_B, other ? nh_param(p, PARAM_QUIET) : 0);
}

static bool other_supply(nh_part *p) {
    return SUPPLY_B == SUPPLY_A || nh_volts(p, SUPPLY_B) >= OTHER_SUPPLY_ON;
}

static void ask(nh_part *p, const transceiver *s) {
    nh_time next = s->release < s->begin ? s->release : s->begin;
    if (s->look < next)
        next = s->look;
    for (int i = 0; i < PAIRS; i++) {
        if (s->due[i] < next)
            next = s->due[i];
    }
    nh_wake_at(p, next);
}

static nh_time next_look(nh_part *p, bool other) {
    return SUPPLY_B == SUPPLY_A ? NH_NEVER : nh_now(p) + (other ? LOOK_WHILE_ON : LOOK_WHILE_OFF);
}

static void power(nh_part *p, void *state, bool on) {
    transceiver *s = state;
    if (!on)
        return;
    s->other = other_supply(p);
    s->look = next_look(p, s->other);
    set_loads(p, s->other);
    release(p, s);
    s->next = wanted(p, s->other);
    begin(p, s);
    ask(p, s);
}

/* First those let go that drive now, then the others begin with what they see by then. */
static void turn(nh_part *p, transceiver *s, uint8_t next, bool at_once) {
    if (next == s->next)
        return;
    nh_time now = nh_now(p);
    s->next = next;
    if (next == s->side) { /* changed its mind before anything happened */
        s->release = s->begin = NH_NEVER;
        return;
    }
    if (s->side != NOBODY && s->release == NH_NEVER)
        s->release = at_once ? now : now + ticks(delay(p, s->side) * nh_param(p, PARAM_OFF));
    nh_time free = s->side == NOBODY ? now : s->release;
    s->begin = next == NOBODY ? NH_NEVER : free + ticks(delay(p, next) * nh_param(p, PARAM_ON));
}

static void wake(nh_part *p, void *state) {
    transceiver *s = state;
    nh_time now = nh_now(p);
    if (s->look <= now) {
        bool other = other_supply(p);
        if (other != s->other)
            set_loads(p, other);
        s->other = other;
        s->look = next_look(p, other);
        turn(p, s, wanted(p, other), !other);
    }
    for (int i = 0; i < PAIRS; i++) {
        if (s->due[i] <= now) {
            s->due[i] = NH_NEVER;
            s->shown[i] = s->coming[i];
            nh_drive(p, output(s->side, i), (nh_out)s->shown[i]);
        }
    }
    if (s->release <= now)
        release(p, s);
    if (s->begin <= now)
        begin(p, s);
    ask(p, s);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    transceiver *s = state;
    uint8_t level = high ? NH_HIGH : NH_LOW;
    for (int i = 0; i < PAIRS && s->side != NOBODY; i++) {
        if (pin != input(s->side, i) || level == s->coming[i])
            continue;
        s->coming[i] = level;
        /* A shorter pulse does not get through. */
        s->due[i] = level == s->shown[i] ? NH_NEVER : nh_now(p) + ticks(delay(p, s->side));
    }
    turn(p, s, wanted(p, s->other), false);
    ask(p, s);
}

const nh_model transceiver_model = {
    .name = "transceiver",
    .state_size = sizeof(transceiver),
    .power = power,
    .wake = wake,
    .edge = edge,
};
