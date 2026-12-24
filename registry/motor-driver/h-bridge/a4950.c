/* Allegro A4950, revision 4. The level of its protection against shorts is an estimate: above the
 * 6 A that it may carry for 500 ns. That the current stops at zero while it runs down is left out. */
#include "h_bridge.h"
#define SUPPLY PIN_VBB
#define AWAKE 10e-3
#define ASLEEP 10e-6
#define WAKE (30 * NH_US)
#define SLEEP_AFTER NH_MS
/* What stands on the resistor, tenfold, against VREF. */
static double share(nh_part *p) {
    double sense = nh_volts(p, PIN_LSS) * 10, limit = nh_volts(p, PIN_VREF);
    return limit > 0.01 ? sense / limit : sense > 0.01 ? 1 : 0;
}
static const kind KIND = {
    .legs = {{ELEM_H1_CLOSED, ELEM_L1_CLOSED, PIN_OUT1, PIN_VBB, PIN_LSS, 0.3, 0.3},
             {ELEM_H2_CLOSED, ELEM_L2_CLOSED, PIN_OUT2, PIN_VBB, PIN_LSS, 0.3, 0.3}},
    .delay = 100 * NH_NS, /* an estimate */
    .dead = 200 * NH_NS,  /* 50 to 500 */
    .blank = 3 * NH_US,
    .off = 25 * NH_US,
    .mixed = true,
    .trip = 7,
    .deglitch = NH_US, /* an estimate */
    .share = share,
};
#include "in_in.c"
