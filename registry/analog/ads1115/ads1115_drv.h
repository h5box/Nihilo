/* Driver for the TI ADS1115 on any hal.h: one conversion at a time, asleep in between. */
#ifndef ADS1115_DRV_H
#define ADS1115_DRV_H

#include "hal.h"

/* An input against ground, or the difference of two. */
typedef enum {
    ADS1115_0_1,
    ADS1115_0_3,
    ADS1115_1_3,
    ADS1115_2_3,
    ADS1115_IN0,
    ADS1115_IN1,
    ADS1115_IN2,
    ADS1115_IN3,
} ads1115_input;

/* Full scale. No input may be above the supply, whatever this says. */
typedef enum { ADS1115_6V144, ADS1115_4V096, ADS1115_2V048, ADS1115_1V024, ADS1115_0V512, ADS1115_0V256 } ads1115_range;

/* Conversions per second: the slower, the less noise. 8 and 16 suppress 50 Hz and 60 Hz. */
typedef enum {
    ADS1115_8SPS,
    ADS1115_16SPS,
    ADS1115_32SPS,
    ADS1115_64SPS,
    ADS1115_128SPS,
    ADS1115_250SPS,
    ADS1115_475SPS,
    ADS1115_860SPS,
} ads1115_rate;

/* Starts a conversion, sleeps until it is done and gives microvolts, rounded. Returns 0 or a
 * negative HAL_E* code; HAL_ETIMEOUT if it does not come to an end. */
int ads1115_read(hal_i2c bus, uint8_t address, ads1115_input input, ads1115_range range, ads1115_rate rate,
                 int32_t *microvolts);

#endif
