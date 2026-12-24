/* Driver for the ADS1256 on any hal.h. It moves the wires itself, so any pins will do. The clock of the chip
 * has to have 6.25 MHz or more; SYNC and RESET go to the supply. */
#ifndef ADS1256_DRV_H
#define ADS1256_DRV_H

#include "hal.h"

typedef struct {
    hal_pin cs, sclk, din, dout, drdy;
} ads1256;

/* An input against another: ADS1256_PAIR(0, 1), or ADS1256_PAIR(2, ADS1256_COMMON). */
#define ADS1256_COMMON 8
#define ADS1256_PAIR(plus, minus) ((uint8_t)((plus) << 4 | (minus)))
/* The full scale is twice the reference divided by the gain. */
enum { ADS1256_X1, ADS1256_X2, ADS1256_X4, ADS1256_X8, ADS1256_X16, ADS1256_X32, ADS1256_X64 };
/* Results a second with 7.68 MHz. */
enum {
    ADS1256_30000SPS = 0xf0,
    ADS1256_15000SPS = 0xe0,
    ADS1256_7500SPS = 0xd0,
    ADS1256_3750SPS = 0xc0,
    ADS1256_2000SPS = 0xb0,
    ADS1256_1000SPS = 0xa1,
    ADS1256_500SPS = 0x92,
    ADS1256_100SPS = 0x82,
    ADS1256_60SPS = 0x72,
    ADS1256_50SPS = 0x63,
    ADS1256_30SPS = 0x53,
    ADS1256_25SPS = 0x43,
    ADS1256_15SPS = 0x33,
    ADS1256_10SPS = 0x23,
    ADS1256_5SPS = 0x13,
    ADS1256_2_5SPS = 0x03
};

/* Resets and calibrates; HAL_ETIMEOUT if no answer comes, HAL_EDATA if the registers do not keep what is
 * written. D0 gives no clock from here on. */
int ads1256_start(const ads1256 *d);
/* Sets gain and rate and calibrates for them, up to 1.3 s. With the buffer the inputs load nothing, but may
 * only go up to 2 V below the analog supply. */
int ads1256_set(const ads1256 *d, uint8_t gain, uint8_t rate, bool buffer);
/* One clean conversion of a pair, waiting `ms` at most. 8388607 is the full scale. */
int ads1256_read(const ads1256 *d, uint8_t pair, uint32_t ms, int32_t *result);
/* D0 to D3: a 1 in `outputs` makes an output, which goes to the level in `levels`. */
void ads1256_pins(const ads1256 *d, uint8_t outputs, uint8_t levels);
/* 20 uA and 95 uA until ads1256_read() or ads1256_set(). */
void ads1256_sleep(const ads1256 *d);

#endif
