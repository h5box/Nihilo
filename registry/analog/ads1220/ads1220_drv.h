/* Driver for the ADS1220 on any hal.h. It moves the wires itself, so any pins will do. */
#ifndef ADS1220_DRV_H
#define ADS1220_DRV_H

#include "hal.h"

typedef struct {
    hal_pin cs, sclk, din, dout, drdy;
} ads1220;

/* The choice of inputs, plus one of the gains; ALONE: without the amplifier, gains 1 to 4 only. */
enum {
    ADS1220_IN01 = 0x00,
    ADS1220_IN02 = 0x10,
    ADS1220_IN03 = 0x20,
    ADS1220_IN12 = 0x30,
    ADS1220_IN13 = 0x40,
    ADS1220_IN23 = 0x50,
    ADS1220_IN10 = 0x60,
    ADS1220_IN32 = 0x70,
    ADS1220_IN0 = 0x80,
    ADS1220_IN1 = 0x90,
    ADS1220_IN2 = 0xa0,
    ADS1220_IN3 = 0xb0,
    ADS1220_REFERENCE_4 = 0xc0,
    ADS1220_SUPPLY_4 = 0xd0,
    ADS1220_SHORT = 0xe0,
    ADS1220_GAIN1 = 0x00,
    ADS1220_GAIN2 = 0x02,
    ADS1220_GAIN4 = 0x04,
    ADS1220_GAIN8 = 0x06,
    ADS1220_GAIN16 = 0x08,
    ADS1220_GAIN32 = 0x0a,
    ADS1220_GAIN64 = 0x0c,
    ADS1220_GAIN128 = 0x0e,
    ADS1220_ALONE = 0x01
};
/* The rate in normal mode, plus what else register 1 holds. */
enum {
    ADS1220_20SPS = 0x00,
    ADS1220_45SPS = 0x20,
    ADS1220_90SPS = 0x40,
    ADS1220_175SPS = 0x60,
    ADS1220_330SPS = 0x80,
    ADS1220_600SPS = 0xa0,
    ADS1220_1000SPS = 0xc0,
    ADS1220_TURBO = 0x10, /* twice the rate */
    ADS1220_THERMOMETER = 0x02,
    ADS1220_BURN_OUT = 0x01
};
/* The reference, plus what else register 2 holds. */
enum {
    ADS1220_REF_2V048 = 0x00,
    ADS1220_REF0 = 0x40,
    ADS1220_REF1 = 0x80,
    ADS1220_REF_SUPPLY = 0xc0,
    ADS1220_NO_50_60HZ = 0x10, /* at 20 results a second */
    ADS1220_SWITCH = 0x08,
    ADS1220_10UA = 1,
    ADS1220_50UA,
    ADS1220_100UA,
    ADS1220_250UA,
    ADS1220_500UA,
    ADS1220_1000UA,
    ADS1220_1500UA
};

/* HAL_EDATA: the registers do not keep what is written. */
int ads1220_start(const ads1220 *d);
/* The four registers; `routes` is the third one, which leads the two currents to pins. */
void ads1220_set(const ads1220 *d, uint8_t inputs, uint8_t rate, uint8_t reference, uint8_t routes);
/* One conversion with these settings, waiting for it for `ms` at most, else HAL_ETIMEOUT. 8388608 is the
 * reference divided by the gain. */
int ads1220_read(const ads1220 *d, uint32_t ms, int32_t *result);
/* Of a result with ADS1220_THERMOMETER, in 1/100 of a degree Celsius. */
int32_t ads1220_centidegrees(int32_t result);
void ads1220_sleep(const ads1220 *d);

#endif
