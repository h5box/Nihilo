/* Gate drivers. The part has these params:
 *     on, off     time      from an input to its output, turning on and off
 *     dead        time      from one output of a half bridge going low to the other going high; 0: it adds none
 *     locks       number    1: both inputs high, both outputs low
 *     boot_on, boot_off, boot_most  voltage   where the floating supply lets the high side start and stops it, 0:
 * nobody watches it; and what it bears standby     current   of the main supply and for each output two switches: h_up,
 * h_down, l_up, l_down of one half bridge or of two low sides, h1_up to l3_down of three half bridges. */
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
        {PIN_HIN##n, PIN_LIN##n}, {ELEM_H##n##_UP_CLOSED, ELEM_L##n##_UP_CLOSED},                                      \
            {ELEM_H##n##_DOWN_CLOSED, ELEM_L##n##_DOWN_CLOSED}, PIN_VB##n, PIN_VS##n                                   \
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
#define BOOT PIN_HB
#define SOURCE PIN_HS
#elif defined PIN_VB
#define BOOT PIN_VB
#define SOURCE PIN_VS
#else
#define BOOT GROUNDED
#define SOURCE GROUNDED
#endif

static const leg LEGS[] = {
    {{UPPER, LOWER}, {ELEM_H_UP_CLOSED, ELEM_L_UP_CLOSED}, {ELEM_H_DOWN_CLOSED, ELEM_L_DOWN_CLOSED}, BOOT, SOURCE}};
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
