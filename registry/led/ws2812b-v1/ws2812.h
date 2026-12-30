/* Driver for lamps of the family WS2812 of whichever version, on every chip whose hal.h can do pulses. They need an
 * output of a timer, so with `mcu.pwm(strip) -- ring.DI` in the hardware source:
 *
 *     static ws2812_color colors[24] = {{255, 0, 0}, {0, 255, 0}, {0, 0, 255}};
 *     ws2812_show(BOARD_STRIP, colors, 24, 40);
 */
#ifndef WS2812_H
#define WS2812_H

#include "hal.h"

typedef struct {
    uint8_t red, green, blue;
} ws2812_color;

/* Shows colors[0] on the lamp next to the chip, colors[1] on the one behind it, and so on. `brightness` dims all of
 * them on their way out: 255 sends them unchanged, 0 is dark. All lamps white at 255 take 56 mA each.
 *
 * Takes 0.4 ms and 32 us for each lamp, and 0.3 ms after that at the latest the lamps change. Returns 0 or a negative
 * HAL_E* code: HAL_ERANGE if the chip cannot make such short pulses, and HAL_ELATE if interrupts have spoilt three
 * attempts, see hal_pulses(). */
int ws2812_show(hal_pwm out, const ws2812_color *colors, size_t n, uint8_t brightness);

#endif
