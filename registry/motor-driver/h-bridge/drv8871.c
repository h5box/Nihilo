/* TI DRV8871, SLVSCY9B. */
#include "h_bridge.h"
#define SUPPLY PIN_VM
#define AWAKE 3e-3
#define ASLEEP 10e-6
#define WAKE (40 * NH_US)
#define SLEEP_AFTER NH_MS
/* What the pin does is not said: here it stands on 1 V behind 10 kiloohms while its resistor is
 * measured. */
static double ilim_ohms(nh_part *p) {
    double volts = nh_volts(p, PIN_ILIM);
    return volts < 0.999 ? 10e3 * volts / (1 - volts) : 1e7;
}
/* Equation 1 of the datasheet. While it drives, the lower output is the one that is closed to
 * ground, and what stands there is the current through its transistor. */
static double share(nh_part *p) {
    double low = fmin(nh_volts(p, PIN_OUT1), nh_volts(p, PIN_OUT2)) - nh_volts(p, PIN_PGND);
    return low / 0.258 * ilim_ohms(p) / 64e3;
}
static void check(nh_part *p) {
    if (ilim_ohms(p) < 14.9e3)
        nh_fault(p, "ILIM has %.1f kiloohms to ground: the datasheet wants at least 15", ilim_ohms(p) / 1e3);
}
#define CHECK check
static const kind KIND = {
    .legs = {{ELEM_H1_CLOSED, ELEM_L1_CLOSED, PIN_OUT1, PIN_VM, PIN_PGND, 0.307, 0.258},
             {ELEM_H2_CLOSED, ELEM_L2_CLOSED, PIN_OUT2, PIN_VM, PIN_PGND, 0.307, 0.258}},
    .delay = 700 * NH_NS,
    .dead = 220 * NH_NS,
    .blank = 2 * NH_US,
    .off = 25 * NH_US,
    .trip = 4.5,
    .deglitch = 1500 * NH_NS,
    .retry = 3 * NH_MS,
    .share = share,
};
#include "in_in.c"
