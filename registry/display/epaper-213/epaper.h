/* Electronic paper with an SSD1680 behind any controller for SPI: Waveshare's 2.13 inch of 122 x 250 pixels.
 *
 * What is drawn goes to the memory of the display and shows only when epaper_show() is called; then the display works
 * for 3 s and flickers. A picture stays without a supply. The maker wants 180 s from one to the next, and sleep in
 * between. */
#ifndef EPAPER_H
#define EPAPER_H

#include "hal_spi.h"

/* In a text: "23.5" EPAPER_DEGREE "C". */
#define EPAPER_DEGREE "\x7f"
#define EPAPER_SHOWS_MS 3000

typedef struct epaper {
    /* To be filled in. */
    hal_spi bus;
    hal_pin cs, dc, reset, busy;
    bool wide; /* 250 x 120 with the picture turned, not 122 x 250; two rows at the top stay white */
    /* What epaper_init() finds out: the size of the picture. */
    uint16_t width, height;
} epaper;

/* Wakes the display, also from its sleep, with a white picture in its memory: all that is to be seen has to be drawn
 * anew. Takes some 40 ms. Sets the bus to 10 MHz, mode 0. HAL_ERANGE if the chip cannot do that, HAL_ETIMEOUT if there
 * is no display. */
int epaper_init(epaper *e);

/* Clipped at the edges. The memory has 8 pixels in a byte, side by side, or for `wide` one above the other, and cannot
 * be asked for them. So in this direction what is filled grows to whole bytes, and a text moves by up to 7 pixels
 * unless x, or y for `wide`, is a multiple of 8. */
void epaper_fill(const epaper *e, int x, int y, int width, int height, bool black);
/* ASCII in 8 x 8 pixels, each `scale` pixels wide and high, black on white. Characters that do not fit whole are left
 * out. */
void epaper_text(const epaper *e, int x, int y, int scale, const char *text);

/* Begins to show what was drawn and returns; epaper_busy() says when it is done. */
void epaper_show(const epaper *e);
bool epaper_busy(const epaper *e);
/* Waits for the end, the core asleep. HAL_ETIMEOUT after 10 s. */
int epaper_wait(const epaper *e);

/* Sleep, and then the board without its supply: RST stays low, which must not change while the controller sleeps, too.
 * The picture stays. Not before the display is done. epaper_init() wakes it. */
void epaper_sleep(const epaper *e);

#endif
