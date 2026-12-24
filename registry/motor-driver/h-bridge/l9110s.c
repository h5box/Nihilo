/* L9110S, REV 1.0. It has no current limit and no protection against shorts, and no times are given. */
#define BOTH OFF
#include "h_bridge.h"
#define SUPPLY PIN_VCC
#define AWAKE 100e-9
#define ASLEEP 100e-9
#define WAKE NH_US /* an estimate */
#define PIN_IN1 PIN_IA
#define PIN_IN2 PIN_IB
static const kind KIND = {
    .legs = {{ELEM_H1_CLOSED, ELEM_L1_CLOSED, PIN_OA, PIN_VCC, PIN_GND, 1, 1},
             {ELEM_H2_CLOSED, ELEM_L2_CLOSED, PIN_OB, PIN_VCC, PIN_GND, 1, 1}},
    .delay = 200 * NH_NS, /* an estimate, as is the next */
    .dead = 200 * NH_NS,
};
#include "in_in.c"
