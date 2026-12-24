/* Driver for the TI INA228 on any hal.h. */
#ifndef INA228_DRV_H
#define INA228_DRV_H

#include "hal.h"

/* The largest voltage across the shunt. */
typedef enum { INA228_164MV, INA228_41MV } ina228_range;
/* How long one conversion lasts, and of how many samples a result is the mean. */
typedef enum {
    INA228_50US,
    INA228_84US,
    INA228_150US,
    INA228_280US,
    INA228_540US,
    INA228_1052US,
    INA228_2074US,
    INA228_4120US
} ina228_time;
typedef enum {
    INA228_MEAN_1,
    INA228_MEAN_4,
    INA228_MEAN_16,
    INA228_MEAN_64,
    INA228_MEAN_128,
    INA228_MEAN_256,
    INA228_MEAN_512,
    INA228_MEAN_1024
} ina228_mean;

/* All return 0 or a negative HAL_E* code, HAL_EDATA if something else answers. */

/* Resets the chip and has it measure its temperature, shunt and bus in turn from now on.
 * The first result comes after three times `time` for each sample. */
int ina228_start(hal_i2c bus, uint8_t address, ina228_range range, ina228_time time, ina228_mean mean);

/* The latest result. The current is `shunt_nanovolts` over the ohms of the shunt:
 * nanovolts over microohms are milliamperes. */
int ina228_read(hal_i2c bus, uint8_t address, ina228_range range, int32_t *bus_microvolts, int32_t *shunt_nanovolts);

/* The temperature of the chip in thousandths of a degree. */
int ina228_temperature(hal_i2c bus, uint8_t address, int32_t *millidegrees);

/* Makes one step of current `step_nanoamps` with this shunt: at least the largest current
 * over 2 to the power of 19. HAL_ERANGE if the chip cannot scale by that. */
int ina228_scale(hal_i2c bus, uint8_t address, ina228_range range, uint32_t step_nanoamps, uint32_t shunt_microohms);

/* Charge and energy since the start or ina228_clear_sums(), if ina228_scale() was called:
 * `charge` in steps times seconds, `energy` in 51.2 steps times volts times seconds.
 * They start over at 2 to the power of 39 and 40. */
int ina228_read_sums(hal_i2c bus, uint8_t address, int64_t *charge, int64_t *energy);
int ina228_clear_sums(hal_i2c bus, uint8_t address, ina228_range range);

/* ALERT goes low as soon as one sample across the shunt is above this, and stays low
 * until ina228_alerted() is called. It costs no firmware and no time: tie it to what
 * shuts the load off. */
int ina228_alert_above(hal_i2c bus, uint8_t address, ina228_range range, int32_t shunt_microvolts);

/* 1 if there has been an alert, which is forgotten with this, 0 if not. */
int ina228_alerted(hal_i2c bus, uint8_t address);

#endif
