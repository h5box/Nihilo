/* Driver for chains of SK6812 RGB LEDs on any MCU whose hal.h provides hal_pulses_from().
 * Wire a timer PWM output to the first LED's DIN pin:
 *
 *     static const sk6812_color colors[2] = {{255, 0, 0}, {0, 128, 255}};
 *     sk6812_show(BOARD_STRIP, colors, 2, 255);
 */
#ifndef SK6812_H
#define SK6812_H

#include "hal.h"

typedef struct {
    uint8_t red, green, blue;
} sk6812_color;

/* Shifts `n` GRB 24-bit colours into an SK6812 chain and latches them with a reset pause.
 * `brightness` scales every channel by brightness / 255 (255 = full, 0 = off).
 * Returns HAL_OK (0) or a negative HAL_E* error (HAL_ERANGE if the timer cannot generate
 * 300 ns pulses, HAL_ELATE if interrupts spoilt three attempts). */
int sk6812_show(hal_pwm out, const sk6812_color *colors, size_t n, uint8_t brightness);

#endif
