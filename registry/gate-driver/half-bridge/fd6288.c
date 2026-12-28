/* Fortior FD6288, V1.6. */
#include "nh_model.h"
#define SUPPLY PIN_VCC
#define STANDBY 330e-6
#include "leg.h"
static const leg LEGS[] = {{{PIN_HIN1, PIN_LIN1},
                            {ELEM_H1_UP_CLOSED, ELEM_L1_UP_CLOSED},
                            {ELEM_H1_DOWN_CLOSED, ELEM_L1_DOWN_CLOSED},
                            PIN_VB1,
                            PIN_VS1},
                           {{PIN_HIN2, PIN_LIN2},
                            {ELEM_H2_UP_CLOSED, ELEM_L2_UP_CLOSED},
                            {ELEM_H2_DOWN_CLOSED, ELEM_L2_DOWN_CLOSED},
                            PIN_VB2,
                            PIN_VS2},
                           {{PIN_HIN3, PIN_LIN3},
                            {ELEM_H3_UP_CLOSED, ELEM_L3_UP_CLOSED},
                            {ELEM_H3_DOWN_CLOSED, ELEM_L3_DOWN_CLOSED},
                            PIN_VB3,
                            PIN_VS3}};
static const timing TIMING = {
    .on = {300, 300}, .off = {100, 100}, .locks = true, .boot_on = 4.6, .boot_off = 4.3, .most = 25};
#include "half.c"
