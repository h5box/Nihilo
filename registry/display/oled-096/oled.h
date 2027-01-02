/* Driver for 128 x 64 monochrome displays with an SSD1306 or SSD1315.
 *
 * Nothing is buffered: a frame would take half the memory of a small
 * microcontroller. Text goes straight to the display. All functions return 0
 * or a negative HAL_E* code.
 *
 * The bus has to be begun before all of them: hal_i2c_init(BOARD_BUS, 400000) for a display at
 * `mcu.i2c(bus)`. Otherwise nothing gets to the display. */
#ifndef OLED_H
#define OLED_H

#include "hal.h"

#define OLED_WIDTH 128
#define OLED_PAGES 8 /* of 8 rows each */

/* In a text: "23.5" OLED_DEGREE "C". */
#define OLED_DEGREE "\x7f"

/* Starts the display with an empty picture, whatever it did before; it lights up
 * 100 ms later. Takes about 30 ms at 400 kHz, up to 25 ms more right after
 * power-up, and as long until it gives up when there is no display. */
int oled_init(hal_i2c bus, uint8_t address);

/* Fills a rectangle of whole pages with one 8-row pattern; 0 clears it. */
int oled_fill(hal_i2c bus, uint8_t address, uint8_t x, uint8_t page, uint8_t width, uint8_t pages, uint8_t pattern);

/* Prints ASCII, clipped at the right and the lower edge. A character takes
 * 8 * scale columns and `scale` pages; scale is 1 to 4.
 * A scenario, `expect oled "23.5"`, reads these letters alone, wherever they stand: each
 * 8 * scale columns after the last, and enlarged as here, with the stairs of slopes smoothed.
 * Letters of another font, or enlarged by the program itself, are a picture to it. */
int oled_text(hal_i2c bus, uint8_t address, uint8_t x, uint8_t page, uint8_t scale, const char *text);

/* Shows pixels as they are, for other alphabets and for pictures: `pages` rows of
 * `width` columns, 8 pixels each with the lowest bit at the top. */
int oled_draw(hal_i2c bus, uint8_t address, uint8_t x, uint8_t page, uint8_t width, uint8_t pages,
              const uint8_t *columns);

/* Off the display is dark and takes a few microamperes. It keeps its picture, can be
 * drawn on, and lights up 100 ms after it was switched on again. */
int oled_power(hal_i2c bus, uint8_t address, bool on);

/* 0 to 255. */
int oled_contrast(hal_i2c bus, uint8_t address, uint8_t level);

#endif
