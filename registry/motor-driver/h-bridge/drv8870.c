/* TI DRV8870, SLVSCY8. */
#include "h_bridge.h"
#define SUPPLY PIN_VM
#define AWAKE 3e-3
#define ASLEEP 10e-6
#define WAKE (40 * NH_US)
#define SLEEP_AFTER NH_MS
/* What stands on the resistor, tenfold, against VREF. */
static double share(nh_part *p) {
    double sense = nh_volts(p, PIN_ISEN) * 10, limit = nh_volts(p, PIN_VREF);
    return limit > 0.01 ? sense / limit : sense > 0.01 ? 1 : 0;
}
static const kind KIND = {
    .legs = {{ELEM_H1_CLOSED, ELEM_L1_CLOSED, PIN_OUT1, PIN_VM, PIN_ISEN, 0.307, 0.258},
             {ELEM_H2_CLOSED, ELEM_L2_CLOSED, PIN_OUT2, PIN_VM, PIN_ISEN, 0.307, 0.258}},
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
