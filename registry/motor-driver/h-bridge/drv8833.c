/* TI DRV8833, SLVSAR1D. Its protection against shorts trips at 3.3 A, and at 2 A in the worst piece. */
#include "h_bridge.h"
#define SUPPLY PIN_VM
#define AWAKE 1.7e-3
#define ASLEEP 1.6e-6
#define WAKE NH_MS
#define PULLED_DOWN PIN_AIN1, PIN_AIN2, PIN_BIN1, PIN_BIN2, PIN_NSLEEP
#define ENABLE PIN_NSLEEP
#define FAULT PIN_NFAULT
#define VINT_VOLTS ELEM_INSIDE_VOLTS
#define VCP_VOLTS ELEM_PUMP_VOLTS
/* 200 mV on the resistor. */
static double share_a(nh_part *p) {
    return nh_volts(p, PIN_AISEN) / 0.2;
}
static double share_b(nh_part *p) {
    return nh_volts(p, PIN_BISEN) / 0.2;
}
static const kind KIND[2] = {
    {
        .legs = {{ELEM_HA1_CLOSED, ELEM_LA1_CLOSED, PIN_AOUT1, PIN_VM, PIN_AISEN, 0.2, 0.16},
                 {ELEM_HA2_CLOSED, ELEM_LA2_CLOSED, PIN_AOUT2, PIN_VM, PIN_AISEN, 0.2, 0.16}},
        .delay = 1100 * NH_NS,
        .dead = 450 * NH_NS,
        .blank = 3750 * NH_NS,
        .clock = 20 * NH_US,
        .trip = 3.3,
        .deglitch = 4 * NH_US,
        .retry = 1350 * NH_US,
        .share = share_a,
    },
    {
        .legs = {{ELEM_HB1_CLOSED, ELEM_LB1_CLOSED, PIN_BOUT1, PIN_VM, PIN_BISEN, 0.2, 0.16},
                 {ELEM_HB2_CLOSED, ELEM_LB2_CLOSED, PIN_BOUT2, PIN_VM, PIN_BISEN, 0.2, 0.16}},
        .delay = 1100 * NH_NS,
        .dead = 450 * NH_NS,
        .blank = 3750 * NH_NS,
        .clock = 20 * NH_US,
        .trip = 3.3,
        .deglitch = 4 * NH_US,
        .retry = 1350 * NH_US,
        .share = share_b,
    },
};
static void inputs(nh_part *p, uint8_t to[2][2]) {
    static const int IN[2][2] = {{PIN_AIN1, PIN_AIN2}, {PIN_BIN1, PIN_BIN2}};
    for (int i = 0; i < 2; i++) {
        bool one = nh_level(p, IN[i][0]), two = nh_level(p, IN[i][1]);
        to[i][0] = one ? (two ? LOW : HIGH) : two ? LOW : OFF;
        to[i][1] = two ? (one ? LOW : HIGH) : one ? LOW : OFF;
    }
}
#include "two.c"
