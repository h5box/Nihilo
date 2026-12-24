/* Driver for the Melexis MLX90614 on any hal.h. The bus runs at 100 kHz at most, and at 10 kHz or
 * more: the sensor takes a clock that is high for 45 us for the end of a transfer. */
#ifndef MLX90614_DRV_H
#define MLX90614_DRV_H

#include "hal.h"

/* Temperature of the surface and of the sensor itself, in hundredths of a degree, in steps of 0.02.
 * The first result is there 0.25 s after the supply, a new one each 0.1 s. Returns 0 or a
 * negative HAL_E* code: HAL_EDATA if a checksum is wrong or there is no result yet. Then nothing
 * is changed. */
int mlx90614_read(hal_i2c bus, uint8_t address, int32_t *surface_centi, int32_t *own_centi);

/* Keeps the emissivity of the surface in the sensor, in thousandths, 100 to 1000. Counts only after its
 * supply has been off and on, and the cell bears 100 000 changes: one that is right already is
 * left alone. Asleep for 30 ms. */
int mlx90614_emissivity(hal_i2c bus, uint8_t address, uint32_t thousandths);

#endif
