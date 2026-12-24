/* Driver for the MAX7219 on any hal.h. It moves the three wires itself, so any pins will do. */
#ifndef MAX7219_DRV_H
#define MAX7219_DRV_H

#include "hal.h"

typedef struct {
    hal_pin din, clk, load;
} max7219;

/* Codes for max7219_digit() beyond 0 to 9; MAX7219_POINT is added to any of them. */
enum { MAX7219_DASH = 10, MAX7219_E, MAX7219_H, MAX7219_L, MAX7219_P, MAX7219_BLANK, MAX7219_POINT = 0x80 };

/* Dark, with `digits` (1 to 8) in turn. `decode` has a bit for each digit that shows codes; the others show
 * their bits: point, A, B, C, D, E, F, G from the highest on. Else HAL_ERANGE. */
int max7219_start(const max7219 *d, int digits, uint8_t decode);
/* 0 to 15: 1/32 to 31/32 of the time. */
int max7219_brightness(const max7219 *d, int level);
/* Digit 0 to 7. */
int max7219_digit(const max7219 *d, int digit, uint8_t value);
/* What is shown stays in the chip. */
void max7219_on(const max7219 *d, bool on);

#endif
