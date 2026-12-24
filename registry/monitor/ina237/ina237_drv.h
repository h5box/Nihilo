/* Driver for the TI INA237 on any hal.h. */
#ifndef INA237_DRV_H
#define INA237_DRV_H

#include "hal.h"

/* The largest voltage across the shunt. */
typedef enum { INA237_164MV, INA237_41MV } ina237_range;
/* How long one conversion lasts, and of how many samples a result is the mean. */
typedef enum {
    INA237_50US,
    INA237_84US,
    INA237_150US,
    INA237_280US,
    INA237_540US,
    INA237_1052US,
    INA237_2074US,
    INA237_4120US
} ina237_time;
typedef enum {
    INA237_MEAN_1,
    INA237_MEAN_4,
    INA237_MEAN_16,
    INA237_MEAN_64,
    INA237_MEAN_128,
    INA237_MEAN_256,
    INA237_MEAN_512,
    INA237_MEAN_1024
} ina237_mean;

/* All return 0 or a negative HAL_E* code, HAL_EDATA if something else answers. */

/* Resets the chip and has it measure its temperature, shunt and bus in turn from now on.
 * The first result comes after three times `time` for each sample. */
int ina237_start(hal_i2c bus, uint8_t address, ina237_range range, ina237_time time, ina237_mean mean);

/* The latest result. The current is `shunt_nanovolts` over the ohms of the shunt:
 * nanovolts over microohms are milliamperes. */
int ina237_read(hal_i2c bus, uint8_t address, ina237_range range, int32_t *bus_microvolts, int32_t *shunt_nanovolts);

/* The temperature of the chip in thousandths of a degree. */
int ina237_temperature(hal_i2c bus, uint8_t address, int32_t *millidegrees);

/* ALERT goes low as soon as one sample across the shunt is above this, and stays low
 * until ina237_alerted() is called. It costs no firmware and no time: tie it to what
 * shuts the load off. */
int ina237_alert_above(hal_i2c bus, uint8_t address, ina237_range range, int32_t shunt_microvolts);

/* 1 if there has been an alert, which is forgotten with this, 0 if not. */
int ina237_alerted(hal_i2c bus, uint8_t address);

#endif
