/* TI UCC27524, ZHCS502F. */
#include "nh_model.h"
#define SUPPLY PIN_VDD
#define STANDBY 110e-6
#define ENABLES PIN_ENA, PIN_ENB
#include "leg.h"
static const leg LEGS[] = {{{PIN_INA, PIN_INB},
                            {ELEM_H_UP_CLOSED, ELEM_L_UP_CLOSED},
                            {ELEM_H_DOWN_CLOSED, ELEM_L_DOWN_CLOSED},
                            GROUNDED,
                            GROUNDED}};
static const timing TIMING = {.on = {13, 13}, .off = {13, 13}};
#include "half.c"
