/* Distance from the voltage of Sharp's GP2Y0A21YK0F, on any chip. */
#ifndef GP2Y0A21_DRV_H
#define GP2Y0A21_DRV_H

#include <stdint.h>

/* Millimetres for the voltage at its output, 100 to 800; 0: nothing within 80 cm. By the typical curve of the
 * datasheet: at 10 cm a piece may be 2 cm off, at 80 cm half of the way, so measure two distances for what matters.
 * Something nearer than 10 cm looks farther away than it is. The sensor has a new voltage every 48 ms at the latest,
 * and none in the first 53 ms. */
uint16_t gp2y0a21_mm(uint32_t millivolts);

#endif
