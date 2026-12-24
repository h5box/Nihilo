/* hal.h for a driver that moves the pins of one part itself. A hal_pin is the number of a pin of the
 * part, PIN_x. */
#ifndef PINS_H
#define PINS_H

#include "bench.h"
#include "hal.h"

/* From now on time passes for this part: its clock is `fast` too fast, and hal_sleep_ms() ends up to
 * `hurry_ms` too early. */
void pins_of(bench *b, double fast, double hurry_ms);

#endif
