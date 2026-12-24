/* Driver for chains of WS2812B lamps, on every chip whose hal.h can do pulses. They need an
 * output of a timer, so with `mcu.pwm(strip) -- first.DIN` in the hardware source:
 *
 *     static ws2812b_color colors[8] = {{255, 0, 0}, {0, 255, 0}, {0, 0, 255}};
 *     ws2812b_show(BOARD_STRIP, colors, 8, 100);
 */
#ifndef WS2812B_H
#define WS2812B_H

#include "hal.h"

typedef struct {
    uint8_t red, green, blue;
} ws2812b_color;

/* Shows colors[0] on the lamp next to the chip, colors[1] on the one behind it, and so on.
 * `brightness` dims all of them on their way out, so `colors` stays as it is: 255 sends them
 * unchanged, 0 is dark. A lamp that is not reached keeps its colour.
 *
 * Takes 0.4 ms and 31 us for each lamp, and 0.3 ms after that the lamps change, all at once.
 * Returns 0 or a negative HAL_E* code: HAL_ERANGE if the chip cannot make such short pulses,
 * and HAL_ELATE if interrupts have spoilt three attempts, see hal_pulses(). A spoilt one can
 * show wrong colours until the next, and the third until the next call. */
int ws2812b_show(hal_pwm out, const ws2812b_color *colors, size_t n, uint8_t brightness);

#endif
