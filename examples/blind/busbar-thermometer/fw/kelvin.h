/* What the bar has, from what the sensor says. */
#ifndef KELVIN_H
#define KELVIN_H

#include <stdint.h>

/* Both in hundredths of a degree as the driver returns them. The sensor takes the bar for a black body that fills its
 * view; `black` thousandths of the signal are the bar, the rest is as warm as the sensor itself. */
int32_t bar_centi(int32_t seen_centi, int32_t own_centi, uint32_t black);

#endif
