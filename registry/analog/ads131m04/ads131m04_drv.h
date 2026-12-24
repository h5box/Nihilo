/* Driver for the ADS131M04 on any hal.h. It moves the wires itself, so any pins will do. */
#ifndef ADS131M04_DRV_H
#define ADS131M04_DRV_H

#include "hal.h"

typedef struct {
    hal_pin cs, sclk, din, dout, drdy;
} ads131m04;

/* The full scale is 1.2 V divided by the gain. */
enum {
    ADS131M04_X1,
    ADS131M04_X2,
    ADS131M04_X4,
    ADS131M04_X8,
    ADS131M04_X16,
    ADS131M04_X32,
    ADS131M04_X64,
    ADS131M04_X128
};
/* Results a second with 8.192 MHz at CLKIN; they go with the clock. */
enum {
    ADS131M04_32000SPS,
    ADS131M04_16000SPS,
    ADS131M04_8000SPS,
    ADS131M04_4000SPS,
    ADS131M04_2000SPS,
    ADS131M04_1000SPS,
    ADS131M04_500SPS,
    ADS131M04_250SPS
};
enum { ADS131M04_PINS, ADS131M04_SHORTED, ADS131M04_PLUS, ADS131M04_MINUS };

/* Waits until the chip has started and resets it. HAL_EDATA if something else answers. */
int ads131m04_start(const ads131m04 *d);
/* The rate, and one gain for each channel. The next result is a settled one. */
int ads131m04_set(const ads131m04 *d, uint8_t rate, const uint8_t gains[4]);
/* What a channel measures: its pins, nothing, or 2/15 of the full scale either way. */
int ads131m04_source(const ads131m04 *d, uint8_t channel, uint8_t source);
/* The next result of all channels, taken at the same moment, waiting `ms` at most. 8388607 is the full
 * scale. HAL_EDATA if the sum does not fit. After a pause the results may be up to two periods old. */
int ads131m04_read(const ads131m04 *d, uint32_t ms, int32_t results[4]);
/* 0.3 uA and 1 uA until ads131m04_wake(), if the clock is stopped as well. */
int ads131m04_sleep(const ads131m04 *d);
int ads131m04_wake(const ads131m04 *d);

#endif
