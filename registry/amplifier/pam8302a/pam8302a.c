/* Diodes PAM8302A after its datasheet DS41333, revision 6: a bridge whose outputs are the mean of
 * their pulses, looked at each 16 us: a tone of 6 kHz still has ten steps.
 *
 * Left out: the pulses themselves with their disturbance, noise, distortion below the limit of the
 * supply, how gain falls towards 20 kHz, and the time it needs to wake. What the sheet does not
 * say, and is an estimate: that the chip follows its losses within 0.1 s, that its protection trips at 3 A and tries
 * again after 10 ms, and the share of the losses by switching, 2 % of what it delivers, which brings the efficiency to
 * the typical 85 %. */
#include "nh_math.h"
#include "nh_model.h"

#include <math.h>

#define EACH (16 * NH_US)
#define FEEDBACK 150e3
#define ON_AMPS 4e-3
#define OFF_AMPS 1e-6
#define SWITCHING 1.02
#define UNHEARD 1e-3 /* V */
#define TRIPS 3.0
#define AGAIN (10 * NH_MS)
#define THETA 180.0 /* K/W */
#define TOO_HOT 135.0
#define COOL_ENOUGH 105.0
#define OHMS 0.525   /* of an output */
#define WARMS_IN 0.1 /* s */

typedef struct bridge {
    double mid, half; /* V, as the outputs have them */
    double warmer;    /* K, than the air */
    nh_time felt;
    bool on, tripped;
} bridge;

/* The chip after it has lost so many watts since it was looked at last. */
static double celsius(nh_part *p, bridge *c, double watts) {
    double gone = (double)(nh_now(p) - c->felt) / (double)NH_S, end = watts * THETA;
    c->warmer = end + (c->warmer - end) * nh_exp(-gone / WARMS_IN);
    c->felt = nh_now(p);
    return nh_ambient(p) + c->warmer;
}

static void output(nh_part *p, bridge *c, bool on) {
    c->on = on;
    nh_tune(p, ELEM_ONP_CLOSED, on);
    nh_tune(p, ELEM_ONN_CLOSED, on);
    if (!on)
        nh_load(p, PIN_VDD, OFF_AMPS);
    nh_wake_at(p, on ? nh_now(p) + EACH : c->tripped ? nh_now(p) + AGAIN : NH_NEVER);
}

static void follow(nh_part *p, bridge *c) {
    double vdd = fmax(nh_volts(p, PIN_VDD), 0), mid = vdd / 2;
    double ip = nh_amps(p, ELEMENT_ONP), in = nh_amps(p, ELEMENT_ONN);
    if (fabs(ip) > TRIPS || fabs(in) > TRIPS) {
        nh_note(p, "more than %.0f A at an output: it switches off for a while", TRIPS);
        c->tripped = true;
        output(p, c, false);
        return;
    }
    double given = (mid + c->half) * ip + (mid - c->half) * in;
    double lost = OHMS * (ip * ip + in * in) + (SWITCHING - 1) * fmax(given, 0) + ON_AMPS * vdd;
    if (celsius(p, c, lost) > TOO_HOT) {
        nh_note(p, "the chip is hotter than %.0f C: it switches off until it has cooled", TOO_HOT);
        c->tripped = true;
        output(p, c, false);
        return;
    }
    double half = FEEDBACK * (nh_amps(p, ELEMENT_RIP) - nh_amps(p, ELEMENT_RIN)) / 2;
    half = half > mid ? mid : half < -mid ? -mid : half;
    /* What nobody hears costs time to compute. */
    if (fabs(mid - c->mid) > UNHEARD)
        nh_tune(p, ELEM_HALF_VOLTS, mid);
    if (fabs(mid - c->mid) + fabs(half - c->half) > UNHEARD) {
        nh_tune(p, ELEM_HALFP_VOLTS, mid + half);
        nh_tune(p, ELEM_HALFN_VOLTS, mid - half);
        c->mid = mid;
        c->half = half;
    }
    /* From the supply comes the current of an output as long as its pulse is high. */
    double amps = vdd > 0 ? ((mid + half) * ip + (mid - half) * in) / vdd * SWITCHING : 0;
    nh_load(p, PIN_VDD, ON_AMPS + (amps > 0 ? amps : 0));
}

static void power(nh_part *p, void *state, bool on) {
    bridge *c = state;
    if (!on)
        return;
    celsius(p, c, 0);
    nh_tune(p, ELEM_HALF_VOLTS, fmax(nh_volts(p, PIN_VDD), 0) / 2);
    output(p, c, nh_level(p, PIN_SD));
}

static void wake(nh_part *p, void *state) {
    bridge *c = state;
    if (c->on) {
        follow(p, c);
        if (c->on)
            nh_wake_at(p, nh_now(p) + EACH);
    } else if (celsius(p, c, 0) > COOL_ENOUGH && c->tripped) {
        nh_wake_at(p, nh_now(p) + AGAIN);
    } else {
        c->tripped = false;
        output(p, c, nh_level(p, PIN_SD));
    }
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    bridge *c = state;
    if (pin != PIN_SD || c->on == high)
        return;
    celsius(p, c, 0);
    c->tripped = false;
    output(p, c, high);
}

const nh_model pam8302a = {
    .name = "pam8302a",
    .state_size = sizeof(bridge),
    .power = power,
    .wake = wake,
    .edge = edge,
};
