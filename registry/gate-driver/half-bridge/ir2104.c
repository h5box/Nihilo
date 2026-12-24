/* IR2104(S), PD60046-S. Only VCC is watched, not the floating supply. */
#include "nh_model.h"
#define SINGLE
#define SUPPLY PIN_VCC
#define STANDBY 150e-6
#include "leg.h"
static const leg LEGS[] = {
    {{PIN_IN, PIN_SD}, {ELEM_H_UP_CLOSED, ELEM_L_UP_CLOSED}, {ELEM_H_DOWN_CLOSED, ELEM_L_DOWN_CLOSED}, PIN_VB, PIN_VS}};
static const timing TIMING = {.on = {680, 680}, .off = {150, 150}, .most = 25};
#include "half.c"
