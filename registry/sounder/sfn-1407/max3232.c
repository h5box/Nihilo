/* max3232.c - two drivers and two receivers, all of them inverters, and the pump that feeds the drivers.
 *
 * What the pump delivers comes in gulps, after every edge of a driver, and is measured as it flows. The supply
 * feels the average over some milliseconds, since the capacitors at the pump take the gulps. */
#include "nh_model.h"

#define PUMP_VOLTS 5.5
#define REST_AMPS 1e-3
/* A gulp swells within microseconds and fades with the 30 ohm of the pump and the 1 uF behind it. */
#define SWELLS (12 * NH_US)
#define FADES (150 * NH_US)
#define FIRST (2 * NH_US)
#define FINE (10 * NH_US)
#define COARSE (1 * NH_MS)
#define AVERAGE 3e-3

typedef struct state {
    nh_time edge, looked;
    double amps, mean;
} state;

static double flowing(nh_part *p) {
    /* Backwards through a supply it is charge that the pump has made. */
    double up = -nh_amps(p, ELEMENT_UP), down = -nh_amps(p, ELEMENT_DOWN);
    return (up > 0 ? up : 0) + (down > 0 ? down : 0);
}

static void look(nh_part *p, state *s) {
    nh_time now = nh_now(p);
    double passed = (double)(now - s->looked) * 1e-12, amps = flowing(p);
    double share = passed / (AVERAGE + passed);
    s->mean += share * ((s->amps + amps) / 2 - s->mean);
    s->amps = amps;
    s->looked = now;
    nh_load(p, PIN_VCC, REST_AMPS + 2 * s->mean);
    nh_time since = now - s->edge;
    nh_wake_at(p, now + (since < SWELLS ? FIRST : since < FADES ? FINE : COARSE));
}

static void half(nh_part *p, int high, int low, bool up) {
    nh_tune(p, high, up);
    nh_tune(p, low, !up);
}
static void drivers(nh_part *p) {
    half(p, ELEM_HIGH1_CLOSED, ELEM_LOW1_CLOSED, !nh_level(p, PIN_DIN1));
    half(p, ELEM_HIGH2_CLOSED, ELEM_LOW2_CLOSED, !nh_level(p, PIN_DIN2));
}
static void receivers(nh_part *p) {
    nh_drive(p, PIN_ROUT1, nh_level(p, PIN_RIN1) ? NH_LOW : NH_HIGH);
    nh_drive(p, PIN_ROUT2, nh_level(p, PIN_RIN2) ? NH_LOW : NH_HIGH);
}

static void power(nh_part *p, void *memory, bool on) {
    state *s = memory;
    nh_tune(p, ELEM_UP_VOLTS, on ? PUMP_VOLTS : 0);
    nh_tune(p, ELEM_DOWN_VOLTS, on ? PUMP_VOLTS : 0);
    if (!on) {
        nh_tune(p, ELEM_HIGH1_CLOSED, 0);
        nh_tune(p, ELEM_LOW1_CLOSED, 0);
        nh_tune(p, ELEM_HIGH2_CLOSED, 0);
        nh_tune(p, ELEM_LOW2_CLOSED, 0);
        return;
    }
    s->edge = s->looked = nh_now(p);
    receivers(p);
    drivers(p);
    nh_load(p, PIN_VCC, REST_AMPS);
    nh_wake_at(p, nh_now(p) + FIRST);
}

static void edge(nh_part *p, void *memory, int pin, bool high) {
    state *s = memory;
    (void)high;
    if (pin == PIN_RIN1 || pin == PIN_RIN2) {
        receivers(p);
        return;
    }
    /* What flowed until now, before the next gulp begins. */
    look(p, s);
    drivers(p);
    s->edge = nh_now(p);
    s->amps = flowing(p);
    nh_wake_at(p, nh_now(p) + FIRST);
}

static void wake(nh_part *p, void *memory) {
    look(p, memory);
}

const nh_model max3232 = {.name = "max3232", .state_size = sizeof(state), .power = power, .wake = wake, .edge = edge};
