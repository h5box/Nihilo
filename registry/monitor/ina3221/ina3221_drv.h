/* Driver for the TI INA3221 on any hal.h. Channels count from 1. */
#ifndef INA3221_DRV_H
#define INA3221_DRV_H

#include "hal.h"

/* How long one conversion lasts, and which part of the way to a new sample a result goes. */
typedef enum {
    INA3221_140US,
    INA3221_204US,
    INA3221_332US,
    INA3221_588US,
    INA3221_1100US,
    INA3221_2116US,
    INA3221_4156US,
    INA3221_8244US
} ina3221_time;
typedef enum {
    INA3221_MEAN_1,
    INA3221_MEAN_4,
    INA3221_MEAN_16,
    INA3221_MEAN_64,
    INA3221_MEAN_128,
    INA3221_MEAN_256,
    INA3221_MEAN_512,
    INA3221_MEAN_1024
} ina3221_mean;

/* All return 0 or a negative HAL_E* code, HAL_EDATA if something else answers or an argument cannot be. */

/* Resets the chip and has it measure shunt and bus of the channels in turn from now on. Bit 0 of `channels` is
 * channel 1. A round takes twice `time` for each of them. */
int ina3221_start(hal_i2c bus, uint8_t address, unsigned channels, ina3221_time time, ina3221_mean mean);

/* The latest result of a channel. The current is `shunt_microvolts` over the ohms of its shunt. */
int ina3221_read(hal_i2c bus, uint8_t address, unsigned channel, int32_t *bus_millivolts, int32_t *shunt_microvolts);

/* CRITICAL goes low as soon as one conversion across the shunt of the channel is above this, and stays low until
 * ina3221_alerts() is called. It costs no firmware and no time: tie it to what shuts the load off. */
int ina3221_critical_above(hal_i2c bus, uint8_t address, unsigned channel, int32_t shunt_microvolts);

/* PV goes high once all three rails are above `good`, and low as soon as one is below `bad`. */
int ina3221_rails_valid(hal_i2c bus, uint8_t address, int32_t good_millivolts, int32_t bad_millivolts);

/* Which channels have been critical since the last call, bit 0 for channel 1. They are forgotten with this. */
int ina3221_alerts(hal_i2c bus, uint8_t address);

#endif
