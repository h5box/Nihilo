/* Turns the gate of an outside transistor so that current passes from ANODE to CATHODE only. */
#include "nh_model.h"

#define ON_DELAY (1400 * NH_NS)
#define OFF_DELAY (450 * NH_NS)
#define ENABLE_DELAY (75 * NH_US)
/* How soon it is seen how far the pump has come. */
#define INTERVAL (100 * NH_US)
/* What a plug leaves ringing is over within WATCHED, and one swing of it takes a microsecond or more. */
#define WATCHED (100 * NH_US)
#define GLANCE (100 * NH_NS)
/* Absolute maximum of CATHODE above ANODE. */
#define MOST_ABOVE 75.0
#define PUMP_GOOD 6.6
#define PUMP_BAD 5.68
#define PUMP_AMPS 300e-6
/* It runs from this voltage at ANODE on, and down to that. The model itself always runs: without a supply the
 * chip still breaks when CATHODE is too far above ANODE. */
#define STARTS 3.5
#define STOPS 2.8
#define SELF_AMPS 80e-6
#define ASLEEP_AMPS 1e-6

typedef struct controller {
    nh_time change; /* when the gate follows; NH_NEVER while it is as it should be */
    nh_time ready;  /* EN has been high for long enough */
    nh_time calm;   /* until then somebody looks closely */
    bool runs;
    bool open;
    bool told;
} controller;

static double pump(nh_part *p) {
    return nh_volts(p, PIN_VCAP) - nh_volts(p, PIN_ANODE);
}

static void turn(nh_part *p, controller *s, bool open) {
    s->open = open;
    s->change = NH_NEVER;
    nh_tune(p, ELEM_SHUT_CLOSED, !open);
    nh_tune(p, ELEM_OPEN_CLOSED, open);
}

/* A swing that goes on for longer is still told, and later. */
static void watch(nh_part *p, controller *s) {
    double above = nh_volts(p, PIN_CATHODE) - nh_volts(p, PIN_ANODE);
    if (above <= MOST_ABOVE || s->told)
        return;
    s->told = true;
    nh_fault(p, "CATHODE is %.0f V above ANODE, it bears %.0f V", above, MOST_ABOVE);
}

static void enable(nh_part *p, controller *s) {
    bool on = s->runs && nh_level(p, PIN_EN);
    s->ready = nh_now(p) + ENABLE_DELAY;
    nh_tune(p, ELEM_CHARGE_AMPS, on ? PUMP_AMPS : 0);
    nh_tune(p, ELEM_SELF_AMPS, on ? SELF_AMPS : ASLEEP_AMPS);
}

static void decide(nh_part *p, controller *s) {
    nh_time now = nh_now(p);
    watch(p, s);
    double fed = nh_volts(p, PIN_ANODE) - nh_volts(p, PIN_GND);
    if (s->runs != (fed > (s->runs ? STOPS : STARTS))) {
        s->runs = !s->runs;
        enable(p, s);
    }
    bool pumped = pump(p) > (s->open ? PUMP_BAD : PUMP_GOOD);
    bool on = s->runs && nh_level(p, PIN_EN) && now >= s->ready;
    bool want = on && pumped && !nh_level(p, PIN_CATHODE);
    if (want == s->open)
        s->change = NH_NEVER;
    else if (s->change == NH_NEVER)
        s->change = now + (want ? ON_DELAY : OFF_DELAY);
    else if (s->change <= now)
        turn(p, s, want);
    nh_time next = now + (now < s->calm ? GLANCE : INTERVAL);
    nh_wake_at(p, s->change < next ? s->change : next);
}

static void power(nh_part *p, void *state, bool on) {
    controller *s = state;
    if (!on)
        return;
    s->change = NH_NEVER;
    enable(p, s);
    decide(p, s);
}

static void wake(nh_part *p, void *state) {
    decide(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    controller *s = state;
    (void)high;
    if (pin == PIN_EN)
        enable(p, s);
    else
        s->calm = nh_now(p) + WATCHED;
    decide(p, s);
}

const nh_model diode_controller = {
    .name = "diode_controller",
    .state_size = sizeof(controller),
    .power = power,
    .wake = wake,
    .edge = edge,
};
