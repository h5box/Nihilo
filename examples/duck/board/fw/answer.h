/* What the computer reads over SPI: 24 bytes whenever it pulls the select line low, mode 0, at most 150 kHz.
 *
 * The computer gives the clock. This chip has a unit that could follow it, but the board is meant to be tried out
 * completely before it is built, and that unit cannot be; so two interrupts put out the bits one by one. */
#ifndef ANSWER_H
#define ANSWER_H

#include <stdint.h>

#define ANSWER_BYTES 24

void answer_start(void);
/* What the next question gets. Not more often than every 2 ms: a transfer that has begun ends with what it began with.
 */
void answer_give(const uint8_t frame[ANSWER_BYTES]);

#endif
