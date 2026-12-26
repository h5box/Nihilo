/* Closes the switches some time after the supply has come, and opens both as soon as one line is too high. */
#include "nh_model.h"

#define STARTS (500 * NH_US)
#define ENABLES (150 * NH_US)
#define DISABLES (5 * NH_US)
/* Page 1. Until the voltage behind has gone it is 2 us with 5 V at the line, of which most is the
 * recovery of the load. */
#define OPENS (200 * NH_NS)
#define RECOVERS (32 * NH_MS)
#define TELLS (18 * NH_MS)
/* Page 7: the undervoltage lockout of VREF. How soon a supply that comes or goes is noticed. */
#define REFERENCE 2.7
#define REFERENCE_GONE 2.575
#define LOOKS NH_MS
/* Page 7, the largest: for most of them it names no typical one. */
#define POWER_AMPS 250e-6
#define POWER_AMPS_OFF 110e-6
#define REFERENCE_AMPS 20e-6
#define REFERENCE_AMPS_OFF 10e-6

typedef struct guard {
    bool closed, high, reference;
    nh_time turns; /* when the switches do what they should */
    nh_time tells; /* when FLT goes low */
    nh_time looks;
} guard;

static bool should(nh_part *p, const guard *g) {
    return g->reference && !nh_level(p, PIN_EN) && !g->high;
}

static void plan(nh_part *p, const guard *g) {
    nh_time t = g->turns < g->tells ? g->turns : g->tells;
    nh_wake_at(p, t < g->looks ? t : g->looks);
}

static void decide(nh_part *p, guard *g, nh_time to_close, nh_time to_open) {
    bool want = should(p, g);
    g->turns = want == g->closed ? NH_NEVER : nh_now(p) + (want ? to_close : to_open);
}

static void draw(nh_part *p) {
    bool off = nh_level(p, PIN_EN);
    nh_load(p, PIN_VPWR, off ? POWER_AMPS_OFF : POWER_AMPS);
    nh_load(p, PIN_VREF, off ? REFERENCE_AMPS_OFF : REFERENCE_AMPS);
}

static void power(nh_part *p, void *state, bool on) {
    guard *g = state;
    if (!on)
        return;
    draw(p);
    g->reference = nh_volts(p, PIN_VREF) > REFERENCE;
    g->high = nh_level(p, PIN_VDM) || nh_level(p, PIN_VDP);
    g->tells = NH_NEVER;
    g->looks = nh_now(p) + LOOKS;
    nh_tune(p, ELEM_QM_CLOSED, 0);
    nh_tune(p, ELEM_QP_CLOSED, 0);
    decide(p, g, STARTS, 0);
    plan(p, g);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    guard *g = state;
    (void)high;
    if (pin == PIN_EN) {
        draw(p);
        decide(p, g, ENABLES, DISABLES);
    } else if ((nh_level(p, PIN_VDM) || nh_level(p, PIN_VDP)) != g->high) {
        g->high = !g->high;
        decide(p, g, RECOVERS, OPENS);
        if (g->high)
            g->tells = nh_now(p) + TELLS;
        else if (g->tells != NH_NEVER)
            g->tells = NH_NEVER;
    }
    plan(p, g);
}

static void wake(nh_part *p, void *state) {
    guard *g = state;
    nh_time now = nh_now(p);
    if (g->looks <= now) {
        g->looks = now + LOOKS;
        double volts = nh_volts(p, PIN_VREF);
        if (g->reference ? volts < REFERENCE_GONE : volts > REFERENCE) {
            g->reference = !g->reference;
            decide(p, g, STARTS, 0);
        }
    }
    if (g->turns <= now) {
        g->turns = NH_NEVER;
        g->closed = should(p, g);
        nh_tune(p, ELEM_QM_CLOSED, g->closed);
        nh_tune(p, ELEM_QP_CLOSED, g->closed);
        if (g->closed)
            nh_drive(p, PIN_FLT, NH_Z);
    }
    if (g->tells <= now) {
        g->tells = NH_NEVER;
        nh_drive(p, PIN_FLT, NH_LOW);
    }
    plan(p, g);
}

const nh_model guard_switch = {
    .name = "guard_switch",
    .state_size = sizeof(guard),
    .power = power,
    .wake = wake,
    .edge = edge,
};
