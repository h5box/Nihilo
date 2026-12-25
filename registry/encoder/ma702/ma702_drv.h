/* Driver for the MPS MagAlpha MA702 contactless angle sensor over SPI on any hal_spi.h. */
#ifndef MA702_DRV_H
#define MA702_DRV_H

#include "hal_spi.h"

/* Power-up time before first valid reading (datasheet p. 5: 12 ms max). */
#define MA702_START_MS 12
/* NVM write burn time between write request and verify frame (datasheet p. 12: 20 ms min). */
#define MA702_NVM_WAIT_MS 21

enum {
    MA702_REG_Z_LOW = 0x00,
    MA702_REG_Z_HIGH = 0x01,
    MA702_REG_BCT = 0x02,
    MA702_REG_ET = 0x03,
    MA702_REG_PPT_ILIP = 0x04,
    MA702_REG_PPT_HIGH = 0x05,
    MA702_REG_MAG_TH = 0x06,
    MA702_REG_RD = 0x09,
    MA702_REG_STATUS = 0x1b,
};

enum {
    MA702_FIELD_OK = 0,
    MA702_FIELD_LOW = 1 << 0,
    MA702_FIELD_HIGH = 1 << 1,
};

/* Configures SPI mode 3 and raises CS. Sleeps MA702_START_MS so the sensor is ready. */
int ma702_init(hal_spi bus, hal_pin cs, uint32_t hertz);

/* Returns the 12-bit angle (0..4095) from a single 16-bit SPI read. */
uint16_t ma702_read_angle(hal_spi bus, hal_pin cs);

/* Reads one 8-bit configuration or status register (two 16-bit frames with >= 750 ns gap). */
int ma702_read_reg(hal_spi bus, hal_pin cs, uint8_t reg, uint8_t *out);

/* Writes one 8-bit NVM register, sleeps MA702_NVM_WAIT_MS, and verifies the echoed value.
 * Returns HAL_OK or HAL_EDATA if the readback does not match. */
int ma702_write_reg(hal_spi bus, hal_pin cs, uint8_t reg, uint8_t value);

/* Reads register 27 and returns a bitmask of MA702_FIELD_LOW / MA702_FIELD_HIGH using
 * the datasheet's MG1L/MG2L workaround for MGL (p. 22). */
int ma702_field_status(hal_spi bus, hal_pin cs);

#endif
