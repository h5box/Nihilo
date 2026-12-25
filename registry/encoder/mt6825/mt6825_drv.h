/* Driver for the MagnTek (Novosense) MT6825 18-bit magnetic encoder over SPI Mode 3 on any hal_spi.h. */
#ifndef MT6825_DRV_H
#define MT6825_DRV_H

#include "hal_spi.h"

/* Power-up time before first valid reading (datasheet p. 7: 16 ms typ). */
#define MT6825_START_MS 17

enum {
    MT6825_STATUS_OK = 0,
    MT6825_STATUS_NO_MAG = 1 << 0,
    MT6825_STATUS_OVERSPEED = 1 << 1,
};

typedef struct {
    uint32_t angle; /* 18-bit angle: 0..262143 (0..360 deg) */
    uint8_t status; /* bitmask of MT6825_STATUS_NO_MAG / MT6825_STATUS_OVERSPEED */
} mt6825_sample;

/* Configures SPI mode 3 with >= 100 ns CS setup gap and waits for startup. */
int mt6825_init(hal_spi bus, hal_pin cs, uint32_t hertz);

/* Performs a 32-bit SPI burst read of registers 0x03..0x05, verifies PC1 and PC2 even parity,
 * and fills *out with the 18-bit angle and warning flags. Returns HAL_OK or HAL_EDATA on parity error. */
int mt6825_read(hal_spi bus, hal_pin cs, mt6825_sample *out);

#endif
