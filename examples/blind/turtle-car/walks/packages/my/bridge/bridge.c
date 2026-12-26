/* DRV8837 for whoever drives it with one input high and pulses at the other, or with levels.
 *
 *   IN1 IN2   OUT1 OUT2
 *    0   0     open          coasts
 *    1   0     VM   GND
 *    0   1     GND  VM
 *    1   1     GND  GND      brakes
 *
 * While IN2 is high for the share h of a period and IN1 always, OUT1 is at VM for 1 - h and at ground for the rest, and
 * OUT2 at ground. The coil of the motor takes the mean of that, so OUT1 is a supply of (1 - h) VM behind the resistance
 * of the switches, and what it delivers times (1 - h) is drawn from VM. Left out: the ripple of the current, the losses
 * at the edges, and the current that a braking motor would push back into VM. The share comes from the edges at the
 * inputs, so a new one counts a period later than in the chip. Pulses against a low input leave the outputs open in
 * between, which has no such mean: those go through edge by edge. */
#include <math.h>

#include "nh_model.h"

#define LOOK (1000 * NH_US)
/* Slower pulses than these are levels. */
#define SLOWEST (400 * NH_US)

typedef struct {
    nh_time rose[2], fell[2];        /* the last edges of IN1 and IN2 */
    double share[2];                 /* of the last period */
    double duty[2], volts[2], drawn; /* what the circuit knows */
    bool pulsing[2], level[2], on;
    nh_time until; /* off after a short until then */
    bool awake;
} bridge;

static void say(nh_part *p, int param, double *was, double now, double least) {
    if (fabs(now - *was) < least && (now != 0 || *was == 0))
        return;
    *was = now;
    nh_tune(p, param, now);
}

/* The supplies follow VM and the duty, and VM is drawn from as the motor takes. */
static void follow(nh_part *p, bridge *b) {
    const double vm = nh_volts(p, PIN_VM);
    say(p, ELEM_ONE_VOLTS, &b->volts[0], b->on ? b->duty[0] * vm : 0, 2e-3);
    say(p, ELEM_TWO_VOLTS, &b->volts[1], b->on ? b->duty[1] * vm : 0, 2e-3);
    double amps = b->on ? b->duty[0] * nh_amps(p, ELEMENT_S1) + b->duty[1] * nh_amps(p, ELEMENT_S2) : 0;
    say(p, ELEM_TAKEN_AMPS, &b->drawn, fmax(amps, 0), 1e-3);
}

static void put(nh_part *p, bridge *b) {
    double high[2], duty[2] = {0, 0};
    bool on = false;
    for (int i = 0; i < 2; i++)
        high[i] = b->pulsing[i] ? b->share[i] : b->level[i];
    if (b->awake && nh_now(p) >= b->until) {
        if (high[0] >= 1)
            duty[0] = 1 - high[1], on = true;
        else if (high[1] >= 1)
            duty[1] = 1 - high[0], on = true;
        else if (b->level[0] || b->level[1])
            duty[0] = b->level[0], duty[1] = b->level[1], on = true;
    }
    if (on == b->on && fabs(duty[0] - b->duty[0]) < 1e-3 && fabs(duty[1] - b->duty[1]) < 1e-3)
        return;
    b->duty[0] = duty[0];
    b->duty[1] = duty[1];
    if (on != b->on) {
        b->on = on;
        nh_tune(p, ELEM_S1_CLOSED, on);
        nh_tune(p, ELEM_S2_CLOSED, on);
    }
    follow(p, b);
}

/* From the datasheet: 0.7 mA at VCC and 0.8 mA at VM while it switches, 5 nA asleep at most. The 120 nA of VM asleep
 * are in package.nhl. */
static void draw(nh_part *p, bool awake) {
    nh_load(p, PIN_VCC, awake ? 0.7e-3 : 5e-9);
    nh_load(p, PIN_VM, awake ? 0.8e-3 : 0);
}

static void power(nh_part *p, void *state, bool on) {
    bridge *b = state;
    if (!on)
        return;
    b->awake = nh_level(p, PIN_NSLEEP);
    b->level[0] = nh_level(p, PIN_IN1);
    b->level[1] = nh_level(p, PIN_IN2);
    draw(p, b->awake);
    put(p, b);
    if (b->awake)
        nh_wake_at(p, nh_now(p) + LOOK);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    bridge *b = state;
    nh_time now = nh_now(p);
    if (pin == PIN_NSLEEP) {
        b->awake = high;
        draw(p, high);
        nh_wake_at(p, high ? now + LOOK : NH_NEVER);
        put(p, b);
        return;
    }
    if (pin != PIN_IN1 && pin != PIN_IN2)
        return;
    int i = pin == PIN_IN2;
    b->level[i] = high;
    if (!high) {
        b->fell[i] = now;
        if (!b->pulsing[i])
            put(p, b);
        return;
    }
    nh_time period = now - b->rose[i];
    if (b->rose[i] && period <= SLOWEST && b->fell[i] > b->rose[i]) {
        b->share[i] = (double)(b->fell[i] - b->rose[i]) / (double)period;
        b->pulsing[i] = true;
    }
    b->rose[i] = now;
    put(p, b);
}

/* 1.9 A at least and 3.5 A at most switch it off for a millisecond. */
static void wake(nh_part *p, void *state) {
    bridge *b = state;
    const double one = fabs(nh_amps(p, ELEMENT_S1)), two = fabs(nh_amps(p, ELEMENT_S2));
    if (b->until && nh_now(p) >= b->until)
        b->until = 0;
    else if (!b->until && fmax(one, two) > 2.7)
        b->until = nh_now(p) + NH_MS;
    for (int i = 0; i < 2; i++) {
        nh_time last = b->rose[i] > b->fell[i] ? b->rose[i] : b->fell[i];
        if (nh_now(p) - last > SLOWEST)
            b->pulsing[i] = false;
    }
    put(p, b);
    if (b->on || b->drawn > 0)
        follow(p, b);
    nh_wake_at(p, nh_now(p) + LOOK);
}

const nh_model bridge_model = {
    .name = "drv8837m", .state_size = sizeof(bridge), .power = power, .edge = edge, .wake = wake};
