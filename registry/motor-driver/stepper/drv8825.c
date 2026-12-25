/* TI DRV8825, SLVSA73F. */
#include "winding.h"
#define PIN_AWAKE PIN_NSLEEP
#define PIN_CLEAR PIN_NRESET
#define PIN_OFF PIN_NENBL
#define PULLED_DOWN PIN_NRESET, PIN_NSLEEP, PIN_DIR, PIN_NENBL, PIN_STEP, PIN_MODE0, PIN_MODE1, PIN_MODE2
#define WAKE (1700 * NH_US)
#define PULSE (1900 * NH_NS)
#define SETUP (650 * NH_NS)
#define GRAIN 1e-2
#define STEPS_WHEN_OFF false
#define AFTER_SHORT clear /* stays off as long as this holds */
#define TELL tell
static const kind KIND = {
    .legs = {{{ELEM_HA1_CLOSED, ELEM_LA1_CLOSED, PIN_AOUT1}, {ELEM_HA2_CLOSED, ELEM_LA2_CLOSED, PIN_AOUT2}},
             {{ELEM_HB1_CLOSED, ELEM_LB1_CLOSED, PIN_BOUT1}, {ELEM_HB2_CLOSED, ELEM_LB2_CLOSED, PIN_BOUT2}}},
    .supply = {PIN_VMA, PIN_VMB},
    .sense = {PIN_ISENA, PIN_ISENB},
    .high_ohms = 0.2,
    .low_ohms = 0.2,
    .dead = 400 * NH_NS, /* an estimate */
    .blank = 3750 * NH_NS,
    .beat = NH_S / 30000,
    .fast = 0.75,
    .trip = 3,
    .deglitch = 3 * NH_US,
};
static double limit(nh_part *p, int which) {
    return nh_volts(p, which ? PIN_BVREF : PIN_AVREF) / 5;
}
static nh_time time_off(nh_part *p) {
    (void)p;
    return 0;
}
static int decay(nh_part *p, bool falls, int size) {
    (void)size;
    double volts = nh_volts(p, PIN_DECAY);
    return volts < 0.8 ? SLOW : volts > 2 ? FAST : falls ? MIXED : SLOW;
}
static int step_size(nh_part *p) {
    static const uint8_t SIZES[8] = {32, 16, 8, 4, 2, 1, 1, 1};
    return SIZES[nh_level(p, PIN_MODE2) << 2 | nh_level(p, PIN_MODE1) << 1 | nh_level(p, PIN_MODE0)];
}
static void rails(nh_part *p, bool on) {
    nh_load(p, PIN_VMA, on ? 5e-3 : 10e-6);
    nh_tune(p, ELEM_THREE_VOLTS, on ? 3.3 : 0);
    nh_tune(p, ELEM_PUMP_VOLTS, on ? 5 : 0);
}
static void tell(nh_part *p, bool home, bool shorted) {
    nh_drive(p, PIN_NHOME, home ? NH_LOW : NH_Z);
    nh_drive(p, PIN_NFAULT, shorted ? NH_LOW : NH_Z);
}
#include "step_dir.c"
