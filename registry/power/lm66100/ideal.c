/* A comparator holds CE against VIN and turns a transistor on or off. ST is low while it is off. */
#include "nh_model.h"

#define ON_DELAY (10 * NH_US)
#define OFF_DELAY (2 * NH_US)

#define GATE_VOLTS 5.0
#define CHANNEL_OHMS 25e-3 /* what `kp` leaves at that voltage */
/* The gate opens within 40 us, delay included, and shuts at once. */
#define OPENING_OHMS 2e3
#define SHUTTING_OHMS 100.0
/* How soon the resistance follows a supply that moves. */
#define INTERVAL NH_MS

typedef struct ideal {
    double rds;
    bool on, want;
} ideal;

/* On-resistance over the supply: 141 mohm at 1.8 V, 91 at 3.6 V, 79 at 5 V. */
static double resistance(double volts) {
    double r = volts < 3.6 ? 0.141 + (volts - 1.8) * (0.091 - 0.141) / (3.6 - 1.8)
                           : 0.091 + (volts - 3.6) * (0.079 - 0.091) / (5.0 - 3.6);
    return r > 0.075 ? r : 0.075;
}

static void conduct(nh_part *p, ideal *s) {
    double rds = resistance(nh_volts(p, PIN_VIN)) - CHANNEL_OHMS;
    if (rds > 1.01 * s->rds || rds < 0.99 * s->rds) {
        s->rds = rds;
        nh_tune(p, ELEM_PASS_RDS, rds);
    }
}

static void decide(nh_part *p, ideal *s) {
    s->want = !nh_level(p, PIN_CE);
    if (s->want != s->on)
        nh_wake_at(p, nh_now(p) + (s->want ? ON_DELAY : OFF_DELAY));
    else
        nh_wake_at(p, s->on ? nh_now(p) + INTERVAL : NH_NEVER);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    nh_drive(p, PIN_ST, NH_LOW);
    decide(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    decide(p, state);
}

static void wake(nh_part *p, void *state) {
    ideal *s = state;
    if (s->want != s->on) {
        s->on = s->want;
        nh_tune(p, ELEM_DRIVE_OHMS, s->on ? OPENING_OHMS : SHUTTING_OHMS);
        nh_tune(p, ELEM_DRIVE_VOLTS, s->on ? GATE_VOLTS : 0);
        nh_drive(p, PIN_ST, s->on ? NH_Z : NH_LOW);
    }
    if (s->on)
        conduct(p, s);
    decide(p, s);
}

const nh_model ideal_diode = {
    .name = "ideal_diode",
    .state_size = sizeof(ideal),
    .power = power,
    .wake = wake,
    .edge = edge,
};
