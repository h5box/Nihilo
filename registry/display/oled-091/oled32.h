/* Start of a display with 128 x 32 pixels and an SSD1306. All else is that of oled.h, with four pages instead of eight:
 * what is written below them is not seen. */
#ifndef OLED32_H
#define OLED32_H

#include "oled.h"

#define OLED32_PAGES 4

/* As oled_init(), and instead of it. */
int oled32_init(hal_i2c bus, uint8_t address);

#endif
