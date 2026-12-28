/* phases.h - which phase is which: for main.c, and for test/control.c, which asks the driver of the converters whether
 * it is true. */
#pragma once

#include <stdint.h>

/* The channel of the timer that turns phase i of the drive, and the place of its current in the setup of main(). Those
 * are C, B and A, and here they are A, C and B: only one of the two converters hears the pin of B, and it takes C
 * before. So the last one that is seen is the third one of the drive, as drive.c wants it. */
static const uint8_t PHASE[3] = {2, 0, 1};

/* s from the middle of the pulses until that has been seen; main.c says why. */
#define THIRD_SEEN_S 1.42e-6f
/* s for which its lower transistor has to be told to conduct after that, or the drive does not count on it. An
 * estimate: one clock of the converters, 0.03 us, by which they and the timer may differ, and the rest because nobody
 * promises that the gate driver takes any time to let go (0.15 us is typical) or says when the edge begins. */
#define THIRD_ROOM_S 0.2e-6f
