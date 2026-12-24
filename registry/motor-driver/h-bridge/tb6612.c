/* Toshiba TB6612FNG, 1 October 2014. It has no current limit and no protection against shorts. */
#include "h_bridge.h"
#define SUPPLY PIN_VCC
#define AWAKE 1.1e-3
#define ASLEEP 1e-6
#define WAKE NH_US /* an estimate */
#define PULLED_DOWN PIN_PWMA, PIN_AIN1, PIN_AIN2, PIN_PWMB, PIN_BIN1, PIN_BIN2, PIN_STBY
#define ENABLE PIN_STBY
static const kind KIND[2] = {
    {
        .legs = {{ELEM_HA1_CLOSED, ELEM_LA1_CLOSED, PIN_AO1, PIN_VM1, PIN_PGND1, 0.25, 0.25},
                 {ELEM_HA2_CLOSED, ELEM_LA2_CLOSED, PIN_AO2, PIN_VM1, PIN_PGND1, 0.25, 0.25}},
        .delay = 100 * NH_NS, /* an estimate */
        .dead = 230 * NH_NS,
        .blank = NH_US,
    },
    {
        .legs = {{ELEM_HB1_CLOSED, ELEM_LB1_CLOSED, PIN_BO1, PIN_VM2, PIN_PGND2, 0.25, 0.25},
                 {ELEM_HB2_CLOSED, ELEM_LB2_CLOSED, PIN_BO2, PIN_VM2, PIN_PGND2, 0.25, 0.25}},
        .delay = 100 * NH_NS, /* an estimate */
        .dead = 230 * NH_NS,
        .blank = NH_US,
    },
};
static void inputs(nh_part *p, uint8_t to[2][2]) {
    static const int IN[2][3] = {{PIN_AIN1, PIN_AIN2, PIN_PWMA}, {PIN_BIN1, PIN_BIN2, PIN_PWMB}};
    for (int i = 0; i < 2; i++) {
        bool one = nh_level(p, IN[i][0]), two = nh_level(p, IN[i][1]), pwm = nh_level(p, IN[i][2]);
        to[i][0] = one && !two && pwm ? HIGH : LOW;
        to[i][1] = two && !one && pwm ? HIGH : LOW;
        /* Its table has a stop with PWM at H only; with PWM at L that row is missing. */
        if (!one && !two)
            to[i][0] = to[i][1] = OFF;
    }
}
#include "two.c"
