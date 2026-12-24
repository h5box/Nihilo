/* Driver for the TM1637 on any hal.h. Both lines need a resistor to the supply: the driver only pulls down. */
#ifndef TM1637_DRV_H
#define TM1637_DRV_H

#include "hal.h"

typedef struct {
    hal_pin clk, dio;
} tm1637;

#define TM1637_NO_KEY (-1)

/* The segments of 0 to 9 and A to F, a in bit 0 and g in bit 6; bit 7 is the point. */
extern const uint8_t tm1637_digits[16];

/* All of these return 0 or a negative HAL_E* code; HAL_ENACK if nobody answers. */
int tm1637_start(const tm1637 *d);
/* `n` digits from GRID1 + `first` on, one bit for each segment, SEG1 in bit 0. */
int tm1637_show(const tm1637 *d, int first, const uint8_t *segments, int n);
/* 0 is off, 1 to 8 are 1/16, 2/16, 4/16 and 10/16 to 14/16 of the time. */
int tm1637_brightness(const tm1637 *d, int level);
/* 0 to 7: between SEG1 to SEG8 and K1; 8 to 15: and K2; or TM1637_NO_KEY. */
int tm1637_key(const tm1637 *d, int *key);

#endif
