/* motor_heat.h - how warm the motor is, by counting: nothing in it measures that, and the wheel of plastic sits on its
 * bell. It counts how far the motor is above the thermistor of the board, from what current and speed make and the air
 * takes. */
#pragma once

#include <stdbool.h>

typedef struct motor_heat {
    float above; /* K of the motor over the thermistor */
    bool known;  /* there was a first value since the chip got its supply */
} motor_heat;

/* A start. `ohms` is what the winding with all in its way was measured to have, or 0 if the rotor turned already and
 * nothing could be measured; `board` is the thermistor in C. */
void motor_heat_starts(motor_heat *h, float ohms, float board);
/* `amps2` is the mean square of the current, as its peak in a phase; `rad_s` that of the shaft. Also while nothing
 * turns. */
void motor_heat_step(motor_heat *h, float amps2, float rad_s, float seconds);
/* The greatest speed that this warmth allows, turns a minute. */
float motor_heat_allows(const motor_heat *h, float board);
