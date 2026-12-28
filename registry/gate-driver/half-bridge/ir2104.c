/* IR2104(S), PD60046-S. Only VCC is watched, not the floating supply. */
#include "nh_model.h"
#define SINGLE
#define SUPPLY PIN_VCC
#define STANDBY 150e-6
#include "leg.h"
static const leg LEGS[] = {{.in = {PIN_IN, PIN_SD},
                            SWITCHES(H, L),
                            .boot = PIN_VB,
                            .source = PIN_VS,
                            .out = {PIN_HO, PIN_LO},
                            .takes = ELEM_Q_AMPS}};
static const timing TIMING = {.on = {680, 680}, .off = {150, 150}, .most = 25};
#include "half.c"
