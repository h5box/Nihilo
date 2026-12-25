/* Colour screens with an ST7735S or ST7789V, on a controller for SPI.
 *
 * Nothing is buffered: a picture of the larger one takes 64800 bytes. All of it goes over the wire in 35 ms.
 * Colours have 16 bits: 5 of red at the top, 6 of green, 5 of blue. */
#ifndef TFT_H
#define TFT_H

#include "hal_spi.h"

#define TFT_RGB(red, green, blue) ((uint16_t)((red) >> 3 << 11 | (green) >> 2 << 5 | (blue) >> 3))
#define TFT_BLACK 0x0000
#define TFT_WHITE 0xffff
#define TFT_RED 0xf800
#define TFT_GREEN 0x07e0
#define TFT_BLUE 0x001f

/* In a text: "23.5" TFT_DEGREE "C". */
#define TFT_DEGREE "\x7f"

/* What the makers of the screens do not say is an estimate: `left` and `top`, `blue_first` and `negative`. If a
 * strip at an edge stays noisy the first two are wrong; if red is blue the third; if black is white the last.
 * Then copy the glass, repair it, and give your own to tft_init(). */
typedef struct tft_glass {
    uint16_t columns, rows, ram_columns, ram_rows, left, top;
    bool blue_first, negative;
} tft_glass;
extern const tft_glass TFT_096, TFT_114;

typedef struct tft {
    /* To be filled in. */
    hal_spi bus;
    hal_pin cs, rs, reset;
    const tft_glass *glass;
    uint8_t turned; /* the picture, clockwise, by so many quarters */
    /* What tft_init() finds out: the size of the picture, turned as it is. */
    uint16_t width, height, x0, y0;
} tft;

/* Starts the screen with a black picture. Takes 0.3 s. The light is not its business. The bus is set to 15 MHz,
 * mode 0: whoever shares it with a part that wants something else calls hal_spi_init() before each change.
 * HAL_ERANGE if the chip cannot do that. */
int tft_init(tft *t);

/* All of these are clipped at the edges. */
void tft_fill(const tft *t, int x, int y, int width, int height, uint16_t color);
/* ASCII in 8 x 8 pixels, each `scale` pixels wide and high. Characters that do not fit whole are left out. */
void tft_text(const tft *t, int x, int y, int scale, uint16_t color, uint16_t behind, const char *text);

/* Pixels as they are, row by row. HAL_ERANGE if they do not fit. */
int tft_draw(const tft *t, int x, int y, int width, int height, const uint16_t *pixels);

/* Off it is dark and takes some 20 uA; it keeps its picture. Takes 125 ms either way. Turn the light off, too. */
void tft_power(const tft *t, bool on);

#endif
