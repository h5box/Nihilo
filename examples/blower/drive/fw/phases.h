/* phases.h - which phase is which: for main.c, and for test/control.c, which asks the driver of the converters whether
 * it is true. */
#pragma once

#include <stdint.h>

/* The channel of the timer that turns phase i of the drive, and the place of its current in the setup of main(). Those
 * are C, B and A, and here they are A, C and B: only one of the two converters hears the pin of B, and it takes C
 * before. So the last one that is seen is the third one of the drive, as drive.c wants it. */
static const uint8_t PHASE[3] = {2, 0, 1};

/* s from the middle of the pulses until that has been seen; main.c says why. */
#define THIRD_S 1.42e-6f
