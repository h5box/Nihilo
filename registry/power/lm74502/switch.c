/* Opens an outside transistor while EN is high, OV low and the pump has done its work. */
#include "nh_model.h"

#define ENABLE_DELAY (75 * NH_US)
#define DISABLE_DELAY (2 * NH_US)
#define OVER_DELAY (600 * NH_NS)
#define OVER_GONE_DELAY (5 * NH_US)
/* How soon it is seen how far the pump has come. */
#define INTERVAL (100 * NH_US)
#define PUMP_GOOD 6.5
#define PUMP_BAD 5.4
#define ASLEEP_VOLTS 0.64
#define PUMP_AMPS 300e-6
#define GATE_AMPS 60e-6
#define SELF_AMPS 45e-6
#define ASLEEP_AMPS 0.9e-6

typedef struct gate_state {
    nh_time change;
    bool allowed; /* by the inputs, without delay */
    bool counted; /* the same, with it */
    bool open, awake;
} gate_state;

static void awaken(nh_part *p, gate_state *s, bool awake) {
    if (awake == s->awake)
        return;
    s->awake = awake;
    nh_tune(p, ELEM_CHARGE_AMPS, awake ? PUMP_AMPS : 0);
    nh_tune(p, ELEM_SELF_AMPS, awake ? SELF_AMPS : ASLEEP_AMPS);
}

static void decide(nh_part *p, gate_state *s) {
    nh_time now = nh_now(p);
    awaken(p, s, nh_volts(p, PIN_EN_UVLO) > ASLEEP_VOLTS);
    if (s->change <= now) {
        s->counted = s->allowed;
        s->change = NH_NEVER;
    }
    bool pumped = nh_volts(p, PIN_VCAP) - nh_volts(p, PIN_VS) > (s->open ? PUMP_BAD : PUMP_GOOD);
    bool open = s->counted && pumped;
    if (open != s->open) {
        s->open = open;
        nh_tune(p, ELEM_SHUT_CLOSED, !open);
        nh_tune(p, ELEM_OPEN_AMPS, open ? GATE_AMPS : 0);
    }
    nh_time next = now + INTERVAL;
    nh_wake_at(p, s->change < next ? s->change : next);
}

static void look(nh_part *p, gate_state *s, nh_time delay) {
    s->allowed = nh_level(p, PIN_EN_UVLO) && !nh_level(p, PIN_OV);
    s->change = s->allowed == s->counted ? NH_NEVER : nh_now(p) + delay;
    decide(p, s);
}

static void power(nh_part *p, void *state, bool on) {
    gate_state *s = state;
    if (!on)
        return;
    look(p, s, ENABLE_DELAY);
}

static void wake(nh_part *p, void *state) {
    decide(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    if (pin == PIN_OV)
        look(p, state, high ? OVER_DELAY : OVER_GONE_DELAY);
    else
        look(p, state, high ? ENABLE_DELAY : DISABLE_DELAY);
}

const nh_model gate_switch = {
    .name = "gate_switch",
    .state_size = sizeof(gate_state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
