/* Sequence of a hot-swap controller: insertion time, in-rush, normal operation, faults. The limits
 * themselves are circuit elements, for they have to act within microseconds. */
#include "nh_model.h"
#include <math.h>

#define TICK (50 * NH_US)
#define TIMER_HIGH 4.0
#define TIMER_LOW 1.25
#define TIMER_EMPTY 0.3
#define INSERTION_AMPS 5.5e-6
#define EMPTYING_AMPS 1.5e-3
#define FAULT_AMPS 85e-6
#define RECOVERY_AMPS 2.5e-6
#define TURNS 8

#define GATE_UP_AMPS 16e-6
#define GATE_DOWN_AMPS 2e-3
#define HYSTERESIS_AMPS 21e-6
#define ENABLED_AMPS 1.3e-3
#define DISABLED_AMPS 480e-6

#define ENABLE_VOLTS 8.4
#define ENABLE_LOST_VOLTS 8.31
#define LIMIT 55e-3
/* `shift` when nothing is taken off the limit, see package.nhl. */
#define BALANCE 323e-3
/* So close to the limit it is limiting. */
#define MARGIN 3e-3
/* Equation 9 of the maker: ohms at PWR = 1.3e5 / V x (V sense x V transistor - 1.18 mV x V transistor). */
#define PWR_OHMS_PER_VOLT 1.3e5
#define PWR_OFFSET 1.18e-3

#define GOOD_VOLTS 1.25
#define BAD_VOLTS 2.5

typedef enum phase { INSERTION, EMPTYING, RUNNING, RESTING } phase;

typedef struct hotswap_state {
    phase phase;
    uint8_t turns; /* of TIMER while resting, down strokes */
    bool rising;   /* TIMER while resting */
    bool enabled;  /* VIN is high enough for all functions */
    bool good;
} hotswap_state;

static void timer(nh_part *p, double amps) {
    nh_tune(p, ELEM_TIMER_UP_AMPS, amps > 0 ? amps : 0);
    nh_tune(p, ELEM_TIMER_DOWN_AMPS, amps < 0 ? -amps : 0);
}

static void gate(nh_part *p, hotswap_state *s) {
    bool under = !nh_level(p, PIN_UVLO), over = nh_level(p, PIN_OVLO);
    bool open = s->phase == RUNNING && s->enabled && !under && !over;
    nh_tune(p, ELEM_UNDER_AMPS, under ? HYSTERESIS_AMPS : 0);
    nh_tune(p, ELEM_OVER_AMPS, over ? HYSTERESIS_AMPS : 0);
    nh_tune(p, ELEM_UP_AMPS, open ? GATE_UP_AMPS : 0);
    nh_tune(p, ELEM_DOWN_AMPS, open ? 0 : GATE_DOWN_AMPS);
    nh_tune(p, ELEM_SELF_AMPS, under || over ? DISABLED_AMPS : ENABLED_AMPS);
}

static double limit(nh_part *p, double across) {
    double set = nh_volts(p, PIN_PWR) / fmax(nh_amps(p, ELEMENT_PROBE), 1e-9) / PWR_OHMS_PER_VOLT;
    if (across * LIMIT <= set)
        return LIMIT;
    double volts = set / across + PWR_OFFSET;
    return volts < LIMIT ? volts : LIMIT;
}

static void rest(nh_part *p, hotswap_state *s, double volts) {
    if (s->rising && volts >= TIMER_HIGH) {
        s->rising = false;
        s->turns++;
    } else if (!s->rising && s->turns < TURNS && volts <= TIMER_LOW) {
        s->rising = true;
    } else if (!s->rising && volts <= TIMER_EMPTY) {
        s->phase = RUNNING;
        nh_note(p, "tries again");
    }
    timer(p, s->rising ? FAULT_AMPS : -RECOVERY_AMPS);
}

static void tick(nh_part *p, hotswap_state *s) {
    double in = nh_volts(p, PIN_VIN), sense = nh_volts(p, PIN_SENSE), clock = nh_volts(p, PIN_TIMER);
    double across = sense - nh_volts(p, PIN_OUT), most = limit(p, across);
    nh_tune(p, ELEM_SHIFT_VOLTS, BALANCE - most);
    s->enabled = in > (s->enabled ? ENABLE_LOST_VOLTS : ENABLE_VOLTS);

    switch (s->phase) {
    case INSERTION:
        timer(p, INSERTION_AMPS);
        if (clock >= TIMER_HIGH)
            s->phase = EMPTYING;
        break;
    case EMPTYING:
        timer(p, -EMPTYING_AMPS);
        if (clock <= TIMER_EMPTY)
            s->phase = RUNNING;
        break;
    case RUNNING:
        timer(p, in - sense > most - MARGIN ? FAULT_AMPS : -RECOVERY_AMPS);
        if (clock >= TIMER_HIGH) {
            nh_note(p, "the limit has lasted too long: the gate is shut");
            s->phase = RESTING;
            s->rising = false;
            s->turns = 1;
        }
        break;
    case RESTING:
        rest(p, s, clock);
        break;
    }
    gate(p, s);

    bool good = across < (s->good ? BAD_VOLTS : GOOD_VOLTS);
    s->good = good;
    nh_drive(p, PIN_PGD, good ? NH_Z : NH_LOW);
    nh_wake_at(p, nh_now(p) + TICK);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        tick(p, state);
}

static void wake(nh_part *p, void *state) {
    tick(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)high;
    if (pin == PIN_UVLO || pin == PIN_OVLO)
        gate(p, state);
}

const nh_model hotswap = {
    .name = "hotswap",
    .state_size = sizeof(hotswap_state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
