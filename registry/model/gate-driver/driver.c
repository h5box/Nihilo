/* Gate drivers. The part has these params:
 *   - on, off (time): from an input to its output, turning on and off
 *   - dead (time): from one output of a half bridge going low to the other going high; 0: it adds none
 *   - locks (number): 1: both inputs high, both outputs low
 *   - boot_on, boot_off, boot_most (voltage): where the floating supply lets the high side start and stops it, 0:
 *     nobody watches it; and what it bears
 *   - standby (current): of the main supply
 *
 * For each output there are two switches: h_up, h_down, l_up, l_down of one half bridge or of two low sides, h1_up to
 * l3_down of three half bridges. A floating supply has a load, q or q1 to q3, that draws from it. */
#include "nh_model.h"

#ifdef PIN_VCC
#define SUPPLY PIN_VCC
#else
#define SUPPLY PIN_VDD
#endif
#define STANDBY nh_param(p, PARAM_STANDBY)
#include "gate-driver/half-bridge/leg.h"

#if defined PIN_HIN1
#define LEG(n)                                                                                                         \
    {                                                                                                                  \
        .in = {PIN_HIN##n, PIN_LIN##n}, SWITCHES(H##n, L##n), .boot = PIN_VB##n, .source = PIN_VS##n,                  \
        .out = {PIN_HO##n, PIN_LO##n}, .takes = ELEM_Q##n##_AMPS                                                       \
    }
static const leg LEGS[] = {LEG(1), LEG(2), LEG(3)};
#else

#if defined PIN_HI
#define UPPER PIN_HI
#define LOWER PIN_LI
#elif defined PIN_HIN
#define UPPER PIN_HIN
#define LOWER PIN_LIN
#elif defined PIN_INA
#define UPPER PIN_INA
#define LOWER PIN_INB
#endif

#if defined PIN_HB
#define FLOATS .boot = PIN_HB, .source = PIN_HS, .out = {PIN_HO, PIN_LO}, .takes = ELEM_Q_AMPS
#elif defined PIN_VB
#define FLOATS .boot = PIN_VB, .source = PIN_VS, .out = {PIN_HO, PIN_LO}, .takes = ELEM_Q_AMPS
#else
#define FLOATS .boot = GROUNDED, .source = GROUNDED
#endif

static const leg LEGS[] = {{.in = {UPPER, LOWER}, SWITCHES(H, L), FLOATS}};
#endif

#if defined PIN_ENA
#define ENABLES PIN_ENA, PIN_ENB
#elif defined PIN_ENBA
#define ENABLES PIN_ENBA, PIN_ENBB
#elif defined PIN_EN
#define ENABLES PIN_EN, PIN_EN
#endif

#ifdef PARAM_LOWER_TURNED
/* 1: a lower output is high while its input is low. */
#define LOWER_TURNED (nh_param(p, PARAM_LOWER_TURNED) > 0)
#endif

static timing timing_of(nh_part *p) {
    double on = nh_param(p, PARAM_ON) * 1e9, off = nh_param(p, PARAM_OFF) * 1e9;
    return (timing){.on = {on, on},
                    .off = {off, off},
                    .dead = nh_param(p, PARAM_DEAD) * 1e9,
                    .locks = nh_param(p, PARAM_LOCKS) > 0,
                    .boot_on = nh_param(p, PARAM_BOOT_ON),
                    .boot_off = nh_param(p, PARAM_BOOT_OFF),
                    .most = nh_param(p, PARAM_BOOT_MOST)};
}
#define TIMING timing_of(p)
#include "gate-driver/half-bridge/half.c"
