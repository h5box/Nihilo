/* Driver for the TI INA226 on any hal.h. */
#ifndef INA226_DRV_H
#define INA226_DRV_H

#include "hal.h"

/* How long one conversion lasts, and of how many samples a result is the mean. */
typedef enum {
    INA226_140US,
    INA226_204US,
    INA226_332US,
    INA226_588US,
    INA226_1100US,
    INA226_2116US,
    INA226_4156US,
    INA226_8244US
} ina226_time;
typedef enum {
    INA226_MEAN_1,
    INA226_MEAN_4,
    INA226_MEAN_16,
    INA226_MEAN_64,
    INA226_MEAN_128,
    INA226_MEAN_256,
    INA226_MEAN_512,
    INA226_MEAN_1024
} ina226_mean;

/* All return 0 or a negative HAL_E* code, HAL_EDATA if something else answers. */

/* Resets the chip and has it measure shunt and bus in turn from now on. The first
 * result comes after twice `time` for each sample. */
int ina226_start(hal_i2c bus, uint8_t address, ina226_time time, ina226_mean mean);

/* The latest result. The current is `shunt_nanovolts` over the ohms of the shunt:
 * nanovolts over microohms are milliamperes. */
int ina226_read(hal_i2c bus, uint8_t address, int32_t *bus_millivolts, int32_t *shunt_nanovolts);

/* ALERT goes low as soon as one sample across the shunt is above this, and stays low
 * until ina226_alerted() is called. It costs no firmware and no time: tie it to what
 * shuts the load off. */
int ina226_alert_above(hal_i2c bus, uint8_t address, int32_t shunt_nanovolts);

/* 1 if ALERT would still go low above this, 0 if the chip has forgotten it with its supply. */
int ina226_guards(hal_i2c bus, uint8_t address, int32_t shunt_nanovolts);

/* 1 if there has been an alert, which is forgotten with this, 0 if not. */
int ina226_alerted(hal_i2c bus, uint8_t address);

#endif
