/* TI UCC27211A, ZHCSBI9C. Nothing in it keeps both outputs from being high at once. */
#include "nh_model.h"
#define SUPPLY PIN_VDD
#define STANDBY 85e-6
#include "leg.h"
static const leg LEGS[] = {
    {{PIN_HI, PIN_LI}, {ELEM_H_UP_CLOSED, ELEM_L_UP_CLOSED}, {ELEM_H_DOWN_CLOSED, ELEM_L_DOWN_CLOSED}, PIN_HB, PIN_HS}};
static const timing TIMING = {.on = {20, 20}, .off = {16, 16}, .boot_on = 6.7, .boot_off = 5.6, .most = 20};
#include "half.c"
