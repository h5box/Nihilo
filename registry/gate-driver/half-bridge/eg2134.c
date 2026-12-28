/* EG Micro EG2134, V1.0. It names no supervision of its supplies. */
#include "nh_model.h"
#define SUPPLY PIN_VCC
#define STANDBY 1e-6
#include "leg.h"
static const leg LEGS[] = {{.in = {PIN_HIN1, PIN_LIN1},
                            SWITCHES(H1, L1),
                            .boot = PIN_VB1,
                            .source = PIN_VS1,
                            .out = {PIN_HO1, PIN_LO1},
                            .takes = ELEM_Q1_AMPS},
                           {.in = {PIN_HIN2, PIN_LIN2},
                            SWITCHES(H2, L2),
                            .boot = PIN_VB2,
                            .source = PIN_VS2,
                            .out = {PIN_HO2, PIN_LO2},
                            .takes = ELEM_Q2_AMPS},
                           {.in = {PIN_HIN3, PIN_LIN3},
                            SWITCHES(H3, L3),
                            .boot = PIN_VB3,
                            .source = PIN_VS3,
                            .out = {PIN_HO3, PIN_LO3},
                            .takes = ELEM_Q3_AMPS}};
static const timing TIMING = {.on = {220, 300}, .off = {200, 100}, .locks = true, .most = 25};
#include "half.c"
