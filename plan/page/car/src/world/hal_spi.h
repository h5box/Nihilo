#include "hal.h"
int hal_spi_init(hal_spi spi, uint32_t hertz, int mode);
int hal_spi_exchange(hal_spi spi, hal_pin cs, const uint8_t *out, uint8_t *in, size_t n);
