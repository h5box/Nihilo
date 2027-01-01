/* What the tip does: how hot it is, how hot it is to be, and the way there. Everything in here happens ten times a
 * second, and only the end of a pulse of heat comes from an interrupt: a program that stands heats for less than a
 * tenth of a second more. */
#ifndef HEAT_H
#define HEAT_H

#include <stdbool.h>
#include <stdint.h>

enum { HEAT_TURN_MS = 100 };

typedef enum heat_state {
    HEAT_FINE,
    HEAT_NO_TIP,  /* none there, or its wire has broken */
    HEAT_WEAK,    /* the charger gives too little for any tip */
    HEAT_SWITCH,  /* one of the two transistors does not open */
    HEAT_BLIND,   /* it heats and nothing gets warm, or what the thermocouple says jumps */
    HEAT_CUT_OFF, /* the circuit beside this program has ended it */
} heat_state;

typedef struct heat_view {
    heat_state state;
    int16_t celsius; /* of the tip */
    uint8_t watts;   /* mean of the last second */
    uint8_t volts;   /* that the charger gives */
} heat_view;

/* Looks at charger, tip and both transistors, and agrees on a voltage. Up to two seconds. */
void heat_init(void);
/* One tenth of a second: begins the next pulse and returns; the heater is off when it is called again. 0 C: no heat. */
heat_view heat_turn(int16_t wanted);

#endif
