/* Start of a display with 128 x 32 pixels and an SSD1306. Everything else is in oled.h, which this includes: the pages
 * 0 to 3 are on this glass, and what is written below them stays in the memory of the controller. */
#ifndef OLED_32_H
#define OLED_32_H

#include "oled.h"

#define OLED_32_PAGES 4 /* of 8 rows each */

/* As oled_init(), and then what this glass needs: nothing of it is seen, for the display lights up 100 ms later. */
int oled_32_init(hal_i2c bus, uint8_t address);

#endif
