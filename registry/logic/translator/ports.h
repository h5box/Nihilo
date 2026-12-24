/* The pairs of pins of a translator: A and B, or A0 B0 to A7 B7, or A1 B1 up to A8 B8. */
#ifndef PORTS_H
#define PORTS_H

#include "nh_model.h"

typedef struct pair {
    int a, b;
} pair;

static const pair pairs[] = {
#ifdef PIN_A
    {PIN_A, PIN_B},
#endif
#ifdef PIN_A0
    {PIN_A0, PIN_B0},
#endif
#ifdef PIN_A1
    {PIN_A1, PIN_B1},
#endif
#ifdef PIN_A2
    {PIN_A2, PIN_B2},
#endif
#ifdef PIN_A3
    {PIN_A3, PIN_B3}, {PIN_A4, PIN_B4},
#endif
#ifdef PIN_A5
    {PIN_A5, PIN_B5}, {PIN_A6, PIN_B6}, {PIN_A7, PIN_B7},
#endif
#ifdef PIN_A8
    {PIN_A8, PIN_B8},
#endif
};
#define PAIRS ((int)(sizeof pairs / sizeof *pairs))

/* Both sides may have the same supply. */
#ifdef PIN_VCCA
#define SUPPLY_A PIN_VCCA
#define SUPPLY_B PIN_VCCB
#else
#define SUPPLY_A PIN_VCC
#define SUPPLY_B PIN_VCC
#endif

/* The runtime tells when the supply of `behavior` comes and goes. The other one has to be looked at,
 * more often while it is missing. */
#define OTHER_SUPPLY_ON 1.5
#define LOOK_WHILE_OFF (100 * NH_US)
#define LOOK_WHILE_ON (5 * NH_MS)

static inline nh_time ticks(double seconds) {
    return (nh_time)(seconds * 1e12 + 0.5);
}

#endif
