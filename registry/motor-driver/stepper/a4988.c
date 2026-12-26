/* Allegro A4988, revision 5. */
#include "winding.h"
#define PIN_AWAKE PIN_SLEEP
#define PIN_CLEAR PIN_RESET
#define PIN_OFF PIN_ENABLE
#define PULLED_DOWN PIN_MS1, PIN_MS2, PIN_MS3
#define WAKE NH_MS
#define PULSE NH_US
#define SETUP (200 * NH_NS)
#define GRAIN 1e-4
#define STEPS_WHEN_OFF true
#define AFTER_SHORT runs /* stays off as long as this holds */
#define PUMP 7           /* V of VCP above VBB1 */
#define TELL(p, home, shorted) (void)0
static const kind KIND = {
    .legs = {{{ELEM_H1A_CLOSED, ELEM_L1A_CLOSED, PIN_OUT1A}, {ELEM_H1B_CLOSED, ELEM_L1B_CLOSED, PIN_OUT1B}},
             {{ELEM_H2A_CLOSED, ELEM_L2A_CLOSED, PIN_OUT2A}, {ELEM_H2B_CLOSED, ELEM_L2B_CLOSED, PIN_OUT2B}}},
    .supply = {PIN_VBB1, PIN_VBB2},
    .sense = {PIN_SENSE1, PIN_SENSE2},
    .dead = 475 * NH_NS,
    .blank = NH_US,
    .fast = 0.3125,
    .trip = 2.1,
    .deglitch = 500 * NH_NS, /* an estimate */
};
static double limit(nh_part *p, int which) {
    (void)which;
    return nh_volts(p, PIN_REF) / 8;
}
/* The pin stands on 1 V behind 10 kiloohms, which are this model's own way to measure. */
static nh_time time_off(nh_part *p) {
    double volts = nh_volts(p, PIN_ROSC);
    return volts < 0.02 || volts > 0.98 ? 30 * NH_US : (nh_time)(10e3 * volts / (1 - volts) / 825 * NH_US);
}
static int decay(nh_part *p, bool falls, int size) {
    if (nh_volts(p, PIN_ROSC) < 0.02)
        return MIXED;
    return falls && size != 32 ? MIXED : SLOW;
}
static int step_size(nh_part *p) {
    if (nh_level(p, PIN_MS3))
        return 2;
    return nh_level(p, PIN_MS2) ? (nh_level(p, PIN_MS1) ? 4 : 8) : (nh_level(p, PIN_MS1) ? 16 : 32);
}
static void rails(nh_part *p, bool on) {
    /* Page 4: asleep 10 uA at most from each. */
    nh_load(p, PIN_VDD, on ? 8e-3 : 10e-6);
    nh_load(p, PIN_VBB1, on ? 4e-3 : 10e-6);
    nh_tune(p, ELEM_VREG_VOLTS, on ? 7 : 0);
}
#include "step_dir.c"
