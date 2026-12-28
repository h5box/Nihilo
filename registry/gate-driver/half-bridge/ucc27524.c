/* TI UCC27524, ZHCS502F. */
#include "nh_model.h"
#define SUPPLY PIN_VDD
#define STANDBY 110e-6
#define ENABLES PIN_ENA, PIN_ENB
#include "leg.h"
static const leg LEGS[] = {{.in = {PIN_INA, PIN_INB}, SWITCHES(H, L), .boot = GROUNDED, .source = GROUNDED}};
static const timing TIMING = {.on = {13, 13}, .off = {13, 13}};
#include "half.c"
