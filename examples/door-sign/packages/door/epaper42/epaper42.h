/* Electronic paper with an SSD1683 behind any controller for SPI: Waveshare's 4.2 inch, version 2, 400 x 300 pixels.
 *
 * A picture is 15000 bytes, more than a small controller has. So the program is asked for it row by row, from the top:
 *
 *     static void row(void *context, int y, uint8_t bits[EPAPER42_ROW_BYTES]);
 *
 * gets 50 bytes that are all white, 8 pixels in each from the left, the highest bit first, and clears the bits that
 * are to be black. It is asked once for each.
 *
 * epaper42_show() returns when the glass has begun to work: that lasts 3 s, in which it flickers. The picture stays
 * without a supply. The maker wants a new one within 24 hours, and sleep in between. */
#ifndef EPAPER42_H
#define EPAPER42_H

#include "hal_spi.h"

#define EPAPER42_WIDTH 400
#define EPAPER42_HEIGHT 300
#define EPAPER42_ROW_BYTES 50

typedef struct epaper42 {
    hal_spi bus;
    hal_pin cs, dc, reset, busy;
} epaper42;

typedef void (*epaper42_row)(void *context, int y, uint8_t bits[EPAPER42_ROW_BYTES]);

/* Sets the pins so that a glass that sleeps goes on sleeping. First of all, once. */
void epaper42_init(const epaper42 *e);
/* Wakes the glass, gives it the picture and starts it. HAL_ETIMEOUT: it does not answer. */
int epaper42_show(const epaper42 *e, epaper42_row row, void *context);
/* It still works at the picture, and the program may do something else. */
bool epaper42_busy(const epaper42 *e);
/* Waits for the end, the core asleep, and sends the glass to sleep. HAL_ETIMEOUT after 20 s: at 0 C it may take longer
 * than at 25, the document does not say how much. */
int epaper42_finish(const epaper42 *e);

#endif
