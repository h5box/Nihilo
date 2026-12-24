/* TI DRV8837, SLVSBA4C. The trip level lies between 1.9 A and 3.5 A: the middle is an estimate. */
#include "h_bridge.h"
#define SUPPLY PIN_VCC
#define AWAKE 300e-6
#define ASLEEP 5e-9
#define WAKE (30 * NH_US)
static const kind KIND = {
    .legs = {{ELEM_H1_CLOSED, ELEM_L1_CLOSED, PIN_OUT1, PIN_VM, PIN_GND, 0.14, 0.14},
             {ELEM_H2_CLOSED, ELEM_L2_CLOSED, PIN_OUT2, PIN_VM, PIN_GND, 0.14, 0.14}},
    .delay = 160 * NH_NS,
    .dead = 100 * NH_NS, /* an estimate: the datasheet has none */
    .blank = 200 * NH_NS,
    .trip = 2.7,
    .deglitch = NH_US,
    .retry = NH_MS,
};
#include "in_in.c"
