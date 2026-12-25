/* Portable I2C driver for Honeywell MPRLS0025PA00001A (0..25 psi absolute, Transfer Function A). */
#ifndef MPRLS_DRV_H
#define MPRLS_DRV_H

#include "hal.h"

#define MPRLS_ADDR 0x18u

#define MPRLS_STATUS_POWER 0x40u
#define MPRLS_STATUS_BUSY 0x20u
#define MPRLS_STATUS_INTEGRITY 0x04u
#define MPRLS_STATUS_SAT 0x01u

/* Triggers one 24-bit pressure conversion, waits up to 10 ms for completion, checks status flags,
 * and writes the raw 24-bit count and absolute pressure in pascals (0..172369 Pa).
 * Returns HAL_OK or a negative HAL_E* code (HAL_EDATA on integrity/saturation/unpowered fault). */
int mprls_read_pa(hal_i2c bus, uint8_t addr, uint32_t *pressure_pa, uint32_t *raw24);

#endif
